#![allow(deprecated)]

/*!
ThemisBot — Rust edition
========================
Security-first Discord moderation bot.

Features:
  - honeypot   : softban + 24hr message wipe on honeypot trigger
  - antispam   : rate-limit spam, anti-invite, anti-raid
  - modcmds    : ban, kick, softban, mute, unmute, purge, slowmode, unban
  - warns      : persistent warn system with escalation (mute → kick → ban)
  - logging    : join/leave/edit/delete/ban events
  - autorole   : assign role on member join
  - health     : HTTP /health endpoint

Required env vars:
  DISCORD_TOKEN, GUILD_ID, MOD_LOG_CHANNEL_ID

Discord privileged intents required:
  - MESSAGE CONTENT INTENT
  - SERVER MEMBERS INTENT
*/

mod config;
mod db;
mod utils;
mod handlers;

use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
};

use axum::{routing::get, Router};
use dashmap::DashMap;
use serenity::{
    all::*,
    async_trait,
    framework::standard::{
        macros::group, Configuration, StandardFramework,
    },
    prelude::*,
};
use sqlx::{SqlitePool, sqlite::SqliteConnectOptions};
use tracing::info;

use config::Config;
use handlers::{
    antispam::{self, RaidState, SpamTracker, RAIDOFF_COMMAND},
    autorole, goodbye, honeypot, logging, reaction_roles, welcome, youtube,
    commands::{
        embed::EMBEDCMDS_GROUP,
        goodbye::GOODBYECMDS_GROUP,
        modcmds::MODCMDS_GROUP,
        rr::RRCMDS_GROUP,
        utility::UTILITYCMDS_GROUP,
        warns::WARNCMDS_GROUP,
        welcome::{self as welcome_cmd, WELCOMECMDS_GROUP},
        youtube::{self as youtube_cmd, YOUTUBECMDS_GROUP},
        leveling::LEVELCMDS_GROUP,
        filter::FILTERCMDS_GROUP,
        custom::CUSTOMCMDS_GROUP,
        ask::AICMDS_GROUP,
        poll::POLLCMDS_GROUP,
        remind::REMINDCMDS_GROUP,
        snipe::SNIPECMDS_GROUP,
    },
};

// ── Raidoff command group ─────────────────────────────────────────────────────

#[group]
#[commands(raidoff)]
struct Raid;

// ── Help command ──────────────────────────────────────────────────────────────
use std::collections::HashSet;
use serenity::framework::standard::{help_commands, macros::help, Args, CommandGroup, CommandResult, HelpOptions};

#[help]
#[command_not_found_text = "Could not find command: `{}`."]
#[max_levenshtein_distance(3)]
async fn my_help(
    context: &Context,
    msg: &Message,
    args: Args,
    help_options: &'static HelpOptions,
    groups: &[&'static CommandGroup],
    owners: HashSet<UserId>,
) -> CommandResult {
    let _ = help_commands::with_embeds(context, msg, args, help_options, groups, owners).await;
    Ok(())
}

// ── Shared data stored in serenity's TypeMap ─────────────────────────────────

pub struct BotData {
    pub config: Config,
    pub db:     SqlitePool,
}

impl TypeMapKey for BotData {
    type Value = BotData;
}

// ── Unrecognised-command hook → custom commands ───────────────────────────────

fn unrecognised_command<'a>(ctx: &'a Context, msg: &'a Message, name: &'a str) -> serenity::futures::future::BoxFuture<'a, ()> {
    Box::pin(async move { handlers::custom::handle_unrecognised(ctx, msg, name).await })
}

// ── Event handler ─────────────────────────────────────────────────────────────

struct Handler;

#[async_trait]
impl EventHandler for Handler {
    async fn ready(&self, ctx: Context, ready: Ready) {
        info!("Logged in as {} (ID: {})", ready.user.name, ready.user.id);
        // `ready` fires once per shard and again on reconnects; registering
        // global slash commands repeatedly wastes rate-limit budget (slowness)
        // and can leave commands in a transient state. Register exactly once.
        static REGISTERED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if !REGISTERED.swap(true, std::sync::atomic::Ordering::SeqCst) {
            handlers::commands::register_all_slash_commands(&ctx).await;
        }
    }

    async fn interaction_create(&self, ctx: Context, interaction: Interaction) {
        welcome_cmd::handle_interaction(&ctx, interaction.clone()).await;
        youtube_cmd::handle_interaction(&ctx, interaction).await;
    }

    async fn reaction_add(&self, ctx: Context, reaction: Reaction) {
        reaction_roles::handle_reaction_add(&ctx, &reaction).await;
    }

    async fn reaction_remove(&self, ctx: Context, reaction: Reaction) {
        reaction_roles::handle_reaction_remove(&ctx, &reaction).await;
    }

    async fn message(&self, ctx: Context, msg: Message) {
        // Run independent handlers concurrently to reduce per-message latency.
        let (a, b) = (&ctx, &msg);
        tokio::join!(
            honeypot::handle_message(a, b),
            antispam::handle_message(a, b),
            handlers::filters::handle_message(a, b),
            handlers::leveling::handle_message(a, b),
            handlers::ai::handle_mention(a, b),
        );
        // Persist for reliable deleted-message logging + custom commands cache.
        handlers::logging::cache_message(a, b).await;
    }

    async fn guild_member_addition(&self, ctx: Context, member: Member) {
        logging::handle_member_join(&ctx, &member).await;
        autorole::handle_member_join(&ctx, &member).await;
        antispam::handle_member_join(&ctx, &member).await;
        welcome::handle_member_join(&ctx, &member).await;
    }

    async fn guild_member_removal(
        &self,
        ctx:         Context,
        guild_id:    GuildId,
        user:        User,
        member_data: Option<Member>,
    ) {
        logging::handle_member_leave(&ctx, guild_id, &user, &member_data).await;
        goodbye::handle_member_leave(&ctx, guild_id, &user, &member_data).await;
    }

    async fn message_update(
        &self,
        ctx:   Context,
        old:   Option<Message>,
        new:   Option<Message>,
        event: MessageUpdateEvent,
    ) {
        logging::handle_message_edit(&ctx, &old, &new, &event).await;
    }

    async fn message_delete(
        &self,
        ctx:        Context,
        channel_id: ChannelId,
        deleted_id: MessageId,
        guild_id:   Option<GuildId>,
    ) {
        logging::handle_message_delete(&ctx, channel_id, deleted_id, guild_id).await;
    }

    async fn message_delete_bulk(
        &self,
        ctx: Context,
        channel_id: ChannelId,
        multiple_deleted_messages_ids: Vec<MessageId>,
        guild_id: Option<GuildId>,
    ) {
        for id in multiple_deleted_messages_ids {
            logging::handle_message_delete(&ctx, channel_id, id, guild_id).await;
        }
    }

    async fn guild_ban_addition(&self, ctx: Context, guild_id: GuildId, user: User) {
        logging::handle_ban(&ctx, guild_id, &user).await;
    }

    async fn guild_ban_removal(&self, ctx: Context, guild_id: GuildId, user: User) {
        logging::handle_unban(&ctx, guild_id, &user).await;
    }
}

// ── Health & Webhook server ──────────────────────────────────────────────────

async fn health_handler() -> &'static str {
    "OK"
}

async fn start_health_server(port: u16, pool: SqlitePool, http: Arc<Http>) {
    let app = Router::new()
        .route("/health", get(health_handler))
        .merge(youtube::youtube_webhooks_router(pool, http));

    let addr = format!("0.0.0.0:{port}");
    info!("Health & Webhook server on :{port}");
    let listener = tokio::net::TcpListener::bind(&addr).await.unwrap();
    axum::serve(listener, app).await.unwrap();
}

// ── main ──────────────────────────────────────────────────────────────────────

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Initialise structured logging
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "themisbot=info,serenity=warn".into()),
        )
        .init();

    // Load config from .env / environment
    let cfg = Config::load()?;

    // Open SQLite connection pool — create_if_missing so the file is created on first run
    let pool = SqlitePool::connect_with(
        SqliteConnectOptions::new()
            .filename(&cfg.db_path)
            .create_if_missing(true)
            // WAL + busy timeout: readers don't block writers; concurrent
            // handlers don't stall on a locked database (response speed).
            .journal_mode(sqlx::sqlite::SqliteJournalMode::Wal)
            .synchronous(sqlx::sqlite::SqliteSynchronous::Normal)
            .busy_timeout(std::time::Duration::from_secs(5)),
    )
    .await?;
    db::init_db(&pool).await?;
    db::auto_seed_welcome_config(&pool, cfg.guild_id).await?;
    info!("Database ready at {}", cfg.db_path);

    // Set up the serenity framework with prefix commands
    let framework = StandardFramework::new()
        .help(&MY_HELP)
        .unrecognised_command(unrecognised_command)
        .group(&MODCMDS_GROUP)
        .group(&WARNCMDS_GROUP)
        .group(&WELCOMECMDS_GROUP)
        .group(&GOODBYECMDS_GROUP)
        .group(&RRCMDS_GROUP)
        .group(&UTILITYCMDS_GROUP)
        .group(&EMBEDCMDS_GROUP)
        .group(&YOUTUBECMDS_GROUP)
        .group(&LEVELCMDS_GROUP)
        .group(&FILTERCMDS_GROUP)
        .group(&CUSTOMCMDS_GROUP)
        .group(&AICMDS_GROUP)
        .group(&POLLCMDS_GROUP)
        .group(&REMINDCMDS_GROUP)
        .group(&SNIPECMDS_GROUP)
        .group(&RAID_GROUP);

    framework.configure(Configuration::new().prefixes(vec!["$", "!"]).case_insensitivity(true));

    // Build intents
    let intents = GatewayIntents::GUILDS
        | GatewayIntents::GUILD_MEMBERS
        | GatewayIntents::GUILD_MESSAGES
        | GatewayIntents::MESSAGE_CONTENT
        | GatewayIntents::GUILD_MODERATION
        | GatewayIntents::GUILD_MESSAGE_REACTIONS;

    // Build client
    let token = cfg.discord_token.clone();
    
    let mut cache_settings = serenity::cache::Settings::default();
    cache_settings.max_messages = 500; // Cache 500 messages per channel to retrieve deleted message content

    let mut client = Client::builder(&token, intents)
        .cache_settings(cache_settings)
        .event_handler(Handler)
        .framework(framework)
        .await?;

    // Insert shared data into TypeMap
    {
        let mut data = client.data.write().await;
        data.insert::<BotData>(BotData { config: cfg, db: pool.clone() });
        data.insert::<SpamTracker>(SpamTracker(Arc::new(DashMap::new())));
        data.insert::<RaidState>(RaidState(Arc::new(Mutex::new((VecDeque::new(), false)))));
    }

    // Spawn background reminder delivery.
    handlers::reminders::start_reminder_loop(client.http.clone(), pool.clone());

    // Spawn background YouTube poller
    youtube::start_youtube_poller(pool.clone(), client.http.clone());

    // Spawn HTTP health & WebSub webhook server if PORT is defined (e.g., on Render)
    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(8085);
    let pool_clone = pool.clone();
    let http_clone = client.http.clone();
    tokio::spawn(async move {
        start_health_server(port, pool_clone, http_clone).await;
    });

    // Start bot (auto-sharded)
    info!("Starting ThemisBot…");
    client.start_autosharded().await?;
    Ok(())
}
