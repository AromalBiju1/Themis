use serenity::all::*;
use chrono::Utc;
use crate::{BotData, utils::log_action};

fn utcnow() -> Timestamp {
    Timestamp::from(Utc::now())
}

/// on_guild_member_addition
pub async fn handle_member_join(ctx: &Context, member: &Member) {
    let mod_log_channel = {
        let data = ctx.data.read().await;
        data.get::<BotData>().unwrap().config.mod_log_channel
    };

    let account_created = format!("<t:{}:R>", member.user.created_at().unix_timestamp());

    // Get member count from cache (no await needed)
    let member_count = ctx.cache
        .guild(member.guild_id)
        .map(|g| g.member_count)
        .unwrap_or(0);

    let avatar_url = member.user.face();
    let user_tag   = member.user.tag();
    let user_id    = member.user.id;

    let embed = CreateEmbed::new()
        .title("📥 Member Joined")
        .color(Color::DARK_GREEN)
        .timestamp(utcnow())
        .thumbnail(avatar_url)
        .field("User",            format!("{user_tag} (`{user_id}`)"), false)
        .field("Account Created", account_created, false)
        .footer(CreateEmbedFooter::new(format!("Member count: {member_count}")));

    log_action(&ctx.http, mod_log_channel, embed).await;
}

/// on_guild_member_removal
pub async fn handle_member_leave(ctx: &Context, _guild_id: GuildId, user: &User, member_data: &Option<Member>) {
    let mod_log_channel = {
        let data = ctx.data.read().await;
        data.get::<BotData>().unwrap().config.mod_log_channel
    };

    let roles_str = member_data
        .as_ref()
        .map(|m| {
            let r: Vec<String> = m.roles.iter().map(|rid| format!("<@&{}>", rid)).collect();
            if r.is_empty() { "None".to_string() } else { r.join(", ") }
        })
        .unwrap_or_else(|| "Unknown".to_string());

    let embed = CreateEmbed::new()
        .title("📤 Member Left")
        .color(Color::LIGHT_GREY)
        .timestamp(utcnow())
        .field("User",  format!("{} (`{}`)", user.tag(), user.id), false)
        .field("Roles", roles_str, false);

    log_action(&ctx.http, mod_log_channel, embed).await;
}

/// on_message_update
pub async fn handle_message_edit(
    ctx:    &Context,
    old:    &Option<Message>,
    new:    &Option<Message>,
    _event: &MessageUpdateEvent,
) {
    let (before, after) = match (old, new) {
        (Some(b), Some(a)) => (b, a),
        _ => return,
    };
    if before.author.bot || before.guild_id.is_none() {
        return;
    }
    if before.content == after.content {
        return;
    }

    let mod_log_channel = {
        let data = ctx.data.read().await;
        data.get::<BotData>().unwrap().config.mod_log_channel
    };

    let embed = CreateEmbed::new()
        .title("✏️ Message Edited")
        .color(Color::BLUE)
        .timestamp(utcnow())
        .field("Author",  format!("{} (`{}`)", before.author.tag(), before.author.id), false)
        .field("Channel", format!("<#{}>", before.channel_id), false)
        .field("Before",  truncate(&before.content, 1024), false)
        .field("After",   truncate(&after.content, 1024), false)
        .field("Jump",    format!("[Link]({})", after.link()), false);

    log_action(&ctx.http, mod_log_channel, embed).await;
}

/// Cache a message so we can log its contents if it's later deleted.
pub async fn cache_message(ctx: &Context, msg: &Message) {
    let pool = { let data = ctx.data.read().await; data.get::<BotData>().unwrap().db.clone() };
    let _ = crate::db::cache_message(
        &pool,
        msg.id.get() as i64,
        msg.guild_id.map(|g| g.get() as i64),
        msg.channel_id.get() as i64,
        msg.author.id.get() as i64,
        &msg.author.tag(),
        msg.author.bot,
        &msg.content,
        msg.timestamp.unix_timestamp(),
    ).await;
}

/// on_message_delete
pub async fn handle_message_delete(
    ctx:        &Context,
    channel_id: ChannelId,
    deleted_id: MessageId,
    guild_id:   Option<GuildId>,
) {
    if guild_id.is_none() {
        return;
    }

    let (mod_log_channel, pool) = {
        let data = ctx.data.read().await;
        let b = data.get::<BotData>().unwrap();
        (b.config.mod_log_channel, b.db.clone())
    };

    // 1. serenity cache
    let mut author_str: Option<String> = None;
    let mut content_str: Option<String> = None;
    let mut author_bot = false;
    if let Some(msg) = ctx.cache.message(channel_id, deleted_id) {
        author_str = Some(format!("{} (`{}`)", msg.author.tag(), msg.author.id));
        content_str = Some(truncate(&msg.content, 1024));
        author_bot = msg.author.bot;
    }

    // 2. own persistent message cache (survives serenity cache misses / admin deletes)
    if content_str.is_none() {
        if let Some(c) = crate::db::get_cached_message(&pool, deleted_id.get() as i64).await {
            author_str = Some(format!("{} (`{}`)", c.author_tag, c.author_id));
            content_str = Some(truncate(&c.content, 1024));
            author_bot = c.author_bot;
        }
    }

    let author_str = author_str.unwrap_or_else(|| format!("Unknown (msg `{deleted_id}`)"));
    let content_str = content_str.filter(|s| !s.is_empty()).unwrap_or_else(|| "*not in cache*".to_string());

    // Record for `$snipe`, skipping bots.
    if !author_bot {
        let _ = crate::db::record_deleted_message(&pool, channel_id.get() as i64, &author_str, &content_str).await;
    }

    let embed = CreateEmbed::new()
        .title("🗑️ Message Deleted")
        .color(Color::RED)
        .timestamp(utcnow())
        .field("Author",  author_str, false)
        .field("Channel", format!("<#{channel_id}>"), false)
        .field("Content", content_str, false);

    log_action(&ctx.http, mod_log_channel, embed).await;
}

/// on_guild_ban_addition
pub async fn handle_ban(ctx: &Context, _guild_id: GuildId, user: &User) {
    let mod_log_channel = {
        let data = ctx.data.read().await;
        data.get::<BotData>().unwrap().config.mod_log_channel
    };

    let embed = CreateEmbed::new()
        .title("🔨 Member Banned")
        .color(Color::DARK_RED)
        .timestamp(utcnow())
        .field("User", format!("{} (`{}`)", user.tag(), user.id), false);

    log_action(&ctx.http, mod_log_channel, embed).await;
}

/// on_guild_ban_removal
pub async fn handle_unban(ctx: &Context, _guild_id: GuildId, user: &User) {
    let mod_log_channel = {
        let data = ctx.data.read().await;
        data.get::<BotData>().unwrap().config.mod_log_channel
    };

    let embed = CreateEmbed::new()
        .title("✅ Member Unbanned")
        .color(Color::DARK_GREEN)
        .timestamp(utcnow())
        .field("User", format!("{} (`{}`)", user.tag(), user.id), false);

    log_action(&ctx.http, mod_log_channel, embed).await;
}

fn truncate(s: &str, max: usize) -> String {
    if s.len() <= max {
        s.to_string()
    } else {
        format!("{}…", &s[..max.saturating_sub(1)])
    }
}
