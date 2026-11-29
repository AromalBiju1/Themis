use serenity::{
    all::*,
    builder::{CreateEmbed, CreateMessage},
};
use chrono::Utc;

/// Build a standardised mod-action embed.
pub fn mod_embed(title: &str, color: Color, fields: &[(&str, &str)]) -> CreateEmbed {
    let mut embed = CreateEmbed::new()
        .title(title)
        .color(color)
        .timestamp(Utc::now())
        .footer(CreateEmbedFooter::new("Themis"));

    for (name, value) in fields {
        embed = embed.field(*name, *value, false);
    }
    embed
}

/// Send an embed to the mod-log channel.
pub async fn log_action(
    http:            &Http,
    mod_log_channel: u64,
    embed:           CreateEmbed,
) {
    if mod_log_channel == 0 {
        return;
    }
    let ch = ChannelId::new(mod_log_channel);
    let msg = CreateMessage::new().embed(embed);
    if let Err(e) = ch.send_message(http, msg).await {
        tracing::error!("log_action failed: {e}");
    }
}

/// Robustly parse a user ID from a raw string or a Discord mention (`<@id>` or `<@!id>`).
pub fn parse_target(s: &str) -> Option<u64> {
    let s = s.trim();
    if let Ok(id) = s.parse::<u64>() {
        return Some(id);
    }
    if s.starts_with("<@") && s.ends_with('>') {
        let clean = s.trim_start_matches("<@").trim_start_matches('!').trim_end_matches('>');
        if let Ok(id) = clean.parse::<u64>() {
            return Some(id);
        }
    }
    None
}

/// Helper to parse a target ID from command arguments.
pub fn parse_target_from_args(args: &mut serenity::framework::standard::Args) -> Result<u64, ()> {
    if let Ok(s) = args.single::<String>() {
        parse_target(&s).ok_or(())
    } else {
        Err(())
    }
}

/// Robustly parse a channel ID from command arguments.
/// Supports <#channel_id>, raw numeric channel ID, cache name lookup, or HTTP API channel search.
pub async fn parse_channel_from_args(
    ctx: &Context,
    guild_id: GuildId,
    args: &mut serenity::framework::standard::Args,
) -> Option<ChannelId> {
    if let Ok(ch) = args.single::<ChannelId>() {
        return Some(ch);
    }
    if let Ok(raw) = args.single::<String>() {
        let trimmed = raw.trim_start_matches('<').trim_start_matches('#').trim_end_matches('>');
        if let Ok(id) = trimmed.parse::<u64>() {
            return Some(ChannelId::new(id));
        }

        // Cache lookup
        if let Some(guild) = ctx.cache.guild(guild_id) {
            if let Some(ch) = guild.channels.values().find(|c| {
                c.name.eq_ignore_ascii_case(trimmed) || c.name.eq_ignore_ascii_case(&raw)
            }) {
                return Some(ch.id);
            }
        }

        // HTTP API fallback (handles emojis/symbols like ✨-welcome)
        if let Ok(channels) = guild_id.channels(&ctx.http).await {
            if let Some(ch) = channels.values().find(|c| {
                c.name.eq_ignore_ascii_case(trimmed)
                    || c.name.eq_ignore_ascii_case(&raw)
                    || c.name.contains(trimmed)
                    || trimmed.contains(&c.name)
            }) {
                return Some(ch.id);
            }
        }
    }
    None
}

/// Robustly check if a message author is immune (cache -> partial member -> HTTP fetch).
///
/// Immune = bot, guild administrator (resolved against guild roles), guild
/// owner, or holder of an `IMMUNE_ROLE_IDS` role. We never rely on
/// `member.permissions` being populated — serenity leaves it `None` on cached
/// members — so administrators are always detected correctly.
pub async fn check_user_immune(ctx: &Context, msg: &Message, cfg: &crate::config::Config) -> bool {
    if msg.author.bot {
        return true;
    }
    let guild_id = match msg.guild_id {
        Some(g) => g,
        None => return false,
    };

    // 1. Cached guild + cached member: full role resolution, no network.
    //    Compute synchronously and drop cache refs before any `.await`.
    enum Cached { Decision(bool), Unknown }
    let cached_decision = {
        let cached = ctx.cache.guild(guild_id);
        match cached.as_ref() {
            Some(guild) => {
                if guild.owner_id == msg.author.id {
                    Cached::Decision(true)
                } else if let Some(member) = guild.members.get(&msg.author.id) {
                    // Cached member present — trust it (no need for network),
                    // but cross-check the event's partial member too.
                    let pm = msg.member.as_deref();
                    let immune = cfg.member_is_immune(guild, member)
                        || pm.map(|pm| pm.roles.iter().any(|r| cfg.immune_role_ids.contains(&r.get()))).unwrap_or(false)
                        || pm.map(|pm| cfg.partial_is_admin(guild, msg.author.id, pm)).unwrap_or(false);
                    Cached::Decision(immune)
                } else { Cached::Unknown }
            }
            None => Cached::Unknown,
        }
    };
    if let Cached::Decision(d) = cached_decision {
        return d;
    }

    // 2. PartialMember attached to the message event.
    if let Some(pm) = msg.member.as_deref() {
        if cfg.is_immune_partial(&msg.author, Some(pm)) {
            return true;
        }
        // Resolve admin from partial roles against cached guild (sync).
        let partial_admin = ctx.cache.guild(guild_id).as_ref()
            .map(|guild| cfg.partial_is_admin(guild, msg.author.id, pm)
                || pm.roles.iter().any(|r| cfg.immune_role_ids.contains(&r.get())))
            .unwrap_or(false);
        if partial_admin {
            return true;
        }
    }

    // 3. Fallback to HTTP fetch.
    if let Ok(member) = guild_id.member(&ctx.http, msg.author.id).await {
        let cached = ctx.cache.guild(guild_id);
        if let Some(guild) = cached.as_ref() {
            return cfg.member_is_immune(guild, &member);
        }
        return cfg.is_immune(&member);
    }

    false
}

/// Robustly check if a message author is a moderator (cache -> partial member -> HTTP fetch).
pub async fn check_user_mod(ctx: &Context, msg: &Message, cfg: &crate::config::Config) -> bool {
    let guild_id = match msg.guild_id {
        Some(g) => g,
        None => return false,
    };
    check_user_mod_parts(ctx, guild_id, msg.author.id, msg.member.as_deref(), cfg).await
}

/// Same as [`check_user_mod`] but for any user (e.g. slash-command interactions).
pub async fn check_user_mod_parts(
    ctx: &Context,
    guild_id: GuildId,
    user_id: UserId,
    partial: Option<&PartialMember>,
    cfg: &crate::config::Config,
) -> bool {
    // 1. Cached guild + cached member: full role resolution, no network.
    enum Cached { Decision(bool), Unknown }
    let cached_decision = {
        let cached = ctx.cache.guild(guild_id);
        match cached.as_ref() {
            Some(guild) => {
                if guild.owner_id == user_id { Cached::Decision(true) }
                else if let Some(member) = guild.members.get(&user_id) {
                    let mut is_mod = cfg.member_is_mod(guild, member);
                    if !is_mod { if let Some(pm) = partial { is_mod = cfg.partial_is_admin(guild, user_id, pm) || pm.roles.iter().any(|r| cfg.mod_role_ids.contains(&r.get())); } }
                    Cached::Decision(is_mod)
                } else { Cached::Unknown }
            }
            None => Cached::Unknown,
        }
    };
    if let Cached::Decision(d) = cached_decision { return d; }

    // 2. PartialMember attached to the event.
    if let Some(pm) = partial {
        if cfg.is_mod_partial(Some(pm)) { return true; }
        let partial_mod = ctx.cache.guild(guild_id).as_ref()
            .map(|guild| cfg.partial_is_admin(guild, user_id, pm)
                || pm.roles.iter().any(|r| cfg.mod_role_ids.contains(&r.get())))
            .unwrap_or(false);
        if partial_mod { return true; }
    }

    // 3. Fallback to HTTP fetch.
    if let Ok(member) = guild_id.member(&ctx.http, user_id).await {
        let cached = ctx.cache.guild(guild_id);
        if let Some(guild) = cached.as_ref() { return cfg.member_is_mod(guild, &member); }
        return cfg.is_mod(&member);
    }

    false
}

/// Fetch image bytes from a URL, sending Discord bot auth where needed.
///
/// Discord CDN attachment URLs are pre-signed but newer deployments require an
/// `Authorization: Bot <token>` header; we try authenticated first, then plain,
/// and only return bytes for a successful, non-empty response.
pub async fn fetch_image_bytes(url: &str, bot_token: &str) -> Option<Vec<u8>> {
    if url.is_empty() {
        return None;
    }
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .ok()?;

    for use_auth in [true, false] {
        let mut req = client.get(url).header("User-Agent", "ThemisBot");
        if use_auth && !bot_token.is_empty() {
            req = req.header("Authorization", format!("Bot {bot_token}"));
        }
        if let Ok(resp) = req.send().await {
            if resp.status().is_success() {
                if let Ok(bytes) = resp.bytes().await {
                    if !bytes.is_empty() {
                        return Some(bytes.to_vec());
                    }
                }
            }
        }
    }
    None
}
