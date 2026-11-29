use sqlx::{SqlitePool, Row};

/// Initialise the SQLite database and ensure the tables exist.
pub async fn init_db(pool: &SqlitePool) -> anyhow::Result<()> {
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS warns (
            id       INTEGER PRIMARY KEY AUTOINCREMENT,
            guild_id INTEGER NOT NULL,
            user_id  INTEGER NOT NULL,
            mod_id   INTEGER NOT NULL,
            reason   TEXT    NOT NULL,
            ts       TEXT    NOT NULL
        )"
    )
    .execute(pool)
    .await?;

    sqlx::query(
        "CREATE TABLE IF NOT EXISTS welcome_config (
            guild_id   INTEGER PRIMARY KEY,
            channel_id INTEGER NOT NULL,
            title      TEXT,
            message    TEXT NOT NULL,
            image_url  TEXT,
            enabled    INTEGER NOT NULL DEFAULT 1
        )"
    )
    .execute(pool)
    .await?;

    sqlx::query(
        "CREATE TABLE IF NOT EXISTS reaction_roles (
            guild_id   INTEGER NOT NULL,
            channel_id INTEGER NOT NULL,
            message_id INTEGER NOT NULL,
            emoji      TEXT    NOT NULL,
            role_id    INTEGER NOT NULL,
            PRIMARY KEY (guild_id, message_id, emoji)
        )"
    )
    .execute(pool)
    .await?;

    sqlx::query(
        "CREATE TABLE IF NOT EXISTS goodbye_config (
            guild_id   INTEGER PRIMARY KEY,
            channel_id INTEGER NOT NULL,
            title      TEXT,
            message    TEXT NOT NULL,
            image_url  TEXT,
            enabled    INTEGER NOT NULL DEFAULT 1
        )"
    )
    .execute(pool)
    .await?;

    sqlx::query(
        "CREATE TABLE IF NOT EXISTS youtube_subscriptions (
            id                 INTEGER PRIMARY KEY AUTOINCREMENT,
            guild_id           INTEGER NOT NULL,
            youtube_channel_id TEXT NOT NULL,
            discord_channel_id INTEGER NOT NULL,
            ping_role_id       INTEGER,
            last_video_id      TEXT,
            etag               TEXT,
            UNIQUE(guild_id, youtube_channel_id)
        )"
    )
    .execute(pool)
    .await?;

    sqlx::query(
        "CREATE TABLE IF NOT EXISTS youtube_seen_videos (
            guild_id           INTEGER NOT NULL,
            youtube_channel_id TEXT NOT NULL,
            video_id           TEXT NOT NULL,
            created_at         TIMESTAMP DEFAULT CURRENT_TIMESTAMP,
            PRIMARY KEY (guild_id, youtube_channel_id, video_id)
        )"
    )
    .execute(pool)
    .await?;

    // Migration: add image_data BLOB to welcome_config if not exists
    let _ = sqlx::query("ALTER TABLE welcome_config ADD COLUMN image_data BLOB")
        .execute(pool)
        .await;

    // ── MEE6-style extras ───────────────────────────────────────────────────
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS xp (
            guild_id     INTEGER NOT NULL,
            user_id      INTEGER NOT NULL,
            xp           INTEGER NOT NULL DEFAULT 0,
            level        INTEGER NOT NULL DEFAULT 0,
            last_xp_ts   INTEGER NOT NULL DEFAULT 0,
            total_msgs   INTEGER NOT NULL DEFAULT 0,
            PRIMARY KEY (guild_id, user_id)
        )"
    ).execute(pool).await?;

    sqlx::query(
        "CREATE TABLE IF NOT EXISTS level_roles (
            guild_id INTEGER NOT NULL,
            level    INTEGER NOT NULL,
            role_id  INTEGER NOT NULL,
            PRIMARY KEY (guild_id, level)
        )"
    ).execute(pool).await?;

    sqlx::query(
        "CREATE TABLE IF NOT EXISTS leveling_config (
            guild_id         INTEGER PRIMARY KEY,
            enabled          INTEGER NOT NULL DEFAULT 1,
            announce_channel INTEGER NOT NULL DEFAULT 0,
            announce         INTEGER NOT NULL DEFAULT 1,
            xp_min           INTEGER NOT NULL DEFAULT 15,
            xp_max           INTEGER NOT NULL DEFAULT 25,
            cooldown_secs    INTEGER NOT NULL DEFAULT 60,
            message          TEXT NOT NULL DEFAULT '🎉 {user} reached level **{level}**!'
        )"
    ).execute(pool).await?;

    sqlx::query(
        "CREATE TABLE IF NOT EXISTS custom_commands (
            guild_id INTEGER NOT NULL,
            name     TEXT    NOT NULL,
            response TEXT    NOT NULL,
            PRIMARY KEY (guild_id, name)
        )"
    ).execute(pool).await?;

    sqlx::query(
        "CREATE TABLE IF NOT EXISTS word_filters (
            guild_id INTEGER NOT NULL,
            word     TEXT    NOT NULL,
            PRIMARY KEY (guild_id, word)
        )"
    ).execute(pool).await?;

    sqlx::query(
        "CREATE TABLE IF NOT EXISTS reminders (
            id         INTEGER PRIMARY KEY AUTOINCREMENT,
            guild_id   INTEGER NOT NULL,
            channel_id INTEGER NOT NULL,
            user_id    INTEGER NOT NULL,
            remind_at  INTEGER NOT NULL,
            content    TEXT    NOT NULL
        )"
    ).execute(pool).await?;

    // Own message cache so we can log deleted message contents reliably
    // (serenity's cache can miss messages; e.g. admin-deleted messages).
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS message_cache (
            message_id INTEGER PRIMARY KEY,
            guild_id   INTEGER,
            channel_id INTEGER NOT NULL,
            author_id  INTEGER NOT NULL,
            author_tag TEXT    NOT NULL,
            author_bot INTEGER NOT NULL DEFAULT 0,
            content    TEXT    NOT NULL,
            ts         INTEGER NOT NULL
        )"
    ).execute(pool).await?;

    Ok(())
}

pub async fn add_reaction_role(
    pool: &SqlitePool,
    guild_id: i64,
    channel_id: i64,
    message_id: i64,
    emoji: &str,
    role_id: i64,
) -> anyhow::Result<()> {
    sqlx::query(
        "INSERT INTO reaction_roles (guild_id, channel_id, message_id, emoji, role_id) VALUES (?, ?, ?, ?, ?)
         ON CONFLICT(guild_id, message_id, emoji) DO UPDATE SET role_id=EXCLUDED.role_id"
    )
    .bind(guild_id)
    .bind(channel_id)
    .bind(message_id)
    .bind(emoji)
    .bind(role_id)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn remove_reaction_role(
    pool: &SqlitePool,
    guild_id: i64,
    message_id: i64,
    emoji: &str,
) -> anyhow::Result<()> {
    sqlx::query("DELETE FROM reaction_roles WHERE guild_id=? AND message_id=? AND emoji=?")
        .bind(guild_id)
        .bind(message_id)
        .bind(emoji)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn get_reaction_role(
    pool: &SqlitePool,
    guild_id: i64,
    message_id: i64,
    emoji: &str,
) -> anyhow::Result<Option<i64>> {
    let row = sqlx::query(
        "SELECT role_id FROM reaction_roles WHERE guild_id=? AND message_id=? AND emoji=?"
    )
    .bind(guild_id)
    .bind(message_id)
    .bind(emoji)
    .fetch_optional(pool)
    .await?;

    Ok(row.map(|r| r.get::<i64, _>("role_id")))
}

#[derive(Debug, Clone)]
pub struct GoodbyeConfig {
    pub guild_id: i64,
    pub channel_id: i64,
    pub title: Option<String>,
    pub message: String,
    pub image_url: Option<String>,
    pub enabled: bool,
}

pub async fn get_goodbye_config(pool: &SqlitePool, guild_id: i64) -> anyhow::Result<Option<GoodbyeConfig>> {
    let row = sqlx::query(
        "SELECT guild_id, channel_id, title, message, image_url, enabled FROM goodbye_config WHERE guild_id=?"
    )
    .bind(guild_id)
    .fetch_optional(pool)
    .await?;

    if let Some(r) = row {
        Ok(Some(GoodbyeConfig {
            guild_id: r.get("guild_id"),
            channel_id: r.get("channel_id"),
            title: r.get("title"),
            message: r.get("message"),
            image_url: r.get("image_url"),
            enabled: r.get::<i64, _>("enabled") != 0,
        }))
    } else {
        Ok(None)
    }
}

pub async fn set_goodbye_channel(pool: &SqlitePool, guild_id: i64, channel_id: i64) -> anyhow::Result<()> {
    let default_msg = "👋 Goodbye {user}! We hope to see you again soon in {server}.";
    sqlx::query(
        "INSERT INTO goodbye_config (guild_id, channel_id, message, enabled) VALUES (?, ?, ?, 1)
         ON CONFLICT(guild_id) DO UPDATE SET channel_id=EXCLUDED.channel_id"
    )
    .bind(guild_id)
    .bind(channel_id)
    .bind(default_msg)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn set_goodbye_text(pool: &SqlitePool, guild_id: i64, text: &str) -> anyhow::Result<()> {
    sqlx::query(
        "INSERT INTO goodbye_config (guild_id, channel_id, message, enabled) VALUES (?, 0, ?, 1)
         ON CONFLICT(guild_id) DO UPDATE SET message=EXCLUDED.message"
    )
    .bind(guild_id)
    .bind(text)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn toggle_goodbye(pool: &SqlitePool, guild_id: i64) -> anyhow::Result<bool> {
    let current = get_goodbye_config(pool, guild_id).await?.map(|c| c.enabled).unwrap_or(true);
    let new_val = if current { 0 } else { 1 };
    sqlx::query("UPDATE goodbye_config SET enabled=? WHERE guild_id=?")
        .bind(new_val)
        .bind(guild_id)
        .execute(pool)
        .await?;
    Ok(new_val == 1)
}

#[derive(Debug, Clone)]
pub struct WelcomeConfig {
    pub guild_id:   i64,
    pub channel_id: i64,
    pub title:      Option<String>,
    pub message:    String,
    pub image_url:  Option<String>,
    pub image_data: Option<Vec<u8>>,
    pub enabled:    bool,
}

pub async fn get_welcome_config(pool: &SqlitePool, guild_id: i64) -> anyhow::Result<Option<WelcomeConfig>> {
    let row = sqlx::query(
        "SELECT guild_id, channel_id, title, message, image_url, image_data, enabled FROM welcome_config WHERE guild_id=?"
    )
    .bind(guild_id)
    .fetch_optional(pool)
    .await?;

    if let Some(r) = row {
        let mut img_data: Option<Vec<u8>> = r.try_get("image_data").ok();
        if img_data.is_none() {
            img_data = tokio::fs::read(format!("banners/welcome_{guild_id}.png")).await.ok();
        }

        Ok(Some(WelcomeConfig {
            guild_id:   r.get("guild_id"),
            channel_id: r.get("channel_id"),
            title:      r.get("title"),
            message:    r.get("message"),
            image_url:  r.get("image_url"),
            image_data: img_data,
            enabled:    r.get::<i64, _>("enabled") != 0,
        }))
    } else {
        Ok(None)
    }
}

pub async fn set_welcome_channel(pool: &SqlitePool, guild_id: i64, channel_id: i64) -> anyhow::Result<()> {
    let default_msg = "💠 • There is no rules so feel free to say anything .\n💠 • BTW don't say too much cringe things 👀\n\n💠 • If you have any more questions then dm one of our staff, mods, and admins.\n\n• ﾟ. 🌟 ﾟ. 🌟 Please Enjoy your Stay! 🌟 ﾟ. 🌟 ﾟ.";
    sqlx::query(
        "INSERT INTO welcome_config (guild_id, channel_id, message, enabled) VALUES (?, ?, ?, 1)
         ON CONFLICT(guild_id) DO UPDATE SET channel_id=EXCLUDED.channel_id"
    )
    .bind(guild_id)
    .bind(channel_id)
    .bind(default_msg)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn set_welcome_text(pool: &SqlitePool, guild_id: i64, text: &str) -> anyhow::Result<()> {
    let clean_text = crate::handlers::welcome::sanitize_welcome_text(text);
    sqlx::query(
        "INSERT INTO welcome_config (guild_id, channel_id, message, enabled) VALUES (?, 0, ?, 1)
         ON CONFLICT(guild_id) DO UPDATE SET message=EXCLUDED.message"
    )
    .bind(guild_id)
    .bind(clean_text)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn set_welcome_image(
    pool: &SqlitePool,
    guild_id: i64,
    image_url: &str,
    image_data: Option<&[u8]>,
) -> anyhow::Result<()> {
    sqlx::query(
        // COALESCE: a NULL image_data never wipes previously cached bytes.
        "INSERT INTO welcome_config (guild_id, channel_id, message, image_url, image_data, enabled) VALUES (?, 0, '', ?, ?, 1)
         ON CONFLICT(guild_id) DO UPDATE SET image_url=EXCLUDED.image_url, image_data=COALESCE(EXCLUDED.image_data, welcome_config.image_data)"
    )
    .bind(guild_id)
    .bind(image_url)
    .bind(image_data)
    .execute(pool)
    .await?;

    if let Some(bytes) = image_data {
        let _ = tokio::fs::create_dir_all("banners").await;
        let _ = tokio::fs::write(format!("banners/welcome_{guild_id}.png"), bytes).await;
    }

    Ok(())
}

pub async fn auto_seed_welcome_config(pool: &SqlitePool, guild_id: u64) -> anyhow::Result<()> {
    if guild_id == 0 {
        return Ok(());
    }

    let channel_env = std::env::var("WELCOME_CHANNEL_ID")
        .ok()
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(0);
    let text_env = std::env::var("WELCOME_TEXT").ok();
    let img_env = std::env::var("WELCOME_IMAGE").ok();

    if channel_env <= 0 && text_env.is_none() && img_env.is_none() {
        return Ok(());
    }

    let existing = get_welcome_config(pool, guild_id as i64).await?;
    if let Some(cfg) = existing {
        if channel_env > 0 && cfg.channel_id <= 0 {
            set_welcome_channel(pool, guild_id as i64, channel_env).await?;
        }
        if let Some(ref text) = text_env {
            if cfg.message.is_empty() {
                set_welcome_text(pool, guild_id as i64, text).await?;
            }
        }
        if let Some(ref img) = img_env {
            if cfg.image_url.is_none() {
                set_welcome_image(pool, guild_id as i64, img, None).await?;
            }
        }
    } else {
        let msg = text_env.unwrap_or_else(|| "💠 • Welcome to the server, {user}! 🌟".to_string());
        sqlx::query(
            "INSERT INTO welcome_config (guild_id, channel_id, message, image_url, enabled) VALUES (?, ?, ?, ?, 1)"
        )
        .bind(guild_id as i64)
        .bind(channel_env)
        .bind(msg)
        .bind(img_env)
        .execute(pool)
        .await?;
    }
    Ok(())
}

pub async fn toggle_welcome(pool: &SqlitePool, guild_id: i64) -> anyhow::Result<bool> {
    let current = get_welcome_config(pool, guild_id).await?.map(|c| c.enabled).unwrap_or(true);
    let new_val = if current { 0 } else { 1 };
    sqlx::query(
        "UPDATE welcome_config SET enabled=? WHERE guild_id=?"
    )
    .bind(new_val)
    .bind(guild_id)
    .execute(pool)
    .await?;
    Ok(new_val == 1)
}

pub async fn add_warn(
    pool:     &SqlitePool,
    guild_id: i64,
    user_id:  i64,
    mod_id:   i64,
    reason:   &str,
    ts:       &str,
) -> anyhow::Result<()> {
    sqlx::query(
        "INSERT INTO warns (guild_id, user_id, mod_id, reason, ts) VALUES (?,?,?,?,?)"
    )
    .bind(guild_id)
    .bind(user_id)
    .bind(mod_id)
    .bind(reason)
    .bind(ts)
    .execute(pool)
    .await?;
    Ok(())
}

#[derive(Debug)]
pub struct WarnRow {
    pub id:     i64,
    pub mod_id: i64,
    pub reason: String,
    pub ts:     String,
}

pub async fn get_warns(
    pool:     &SqlitePool,
    guild_id: i64,
    user_id:  i64,
) -> anyhow::Result<Vec<WarnRow>> {
    let rows = sqlx::query(
        "SELECT id, mod_id, reason, ts FROM warns WHERE guild_id=? AND user_id=? ORDER BY id"
    )
    .bind(guild_id)
    .bind(user_id)
    .fetch_all(pool)
    .await?;

    Ok(rows
        .iter()
        .map(|r| WarnRow {
            id:     r.get::<i64, _>("id"),
            mod_id: r.get::<i64, _>("mod_id"),
            reason: r.get::<String, _>("reason"),
            ts:     r.get::<String, _>("ts"),
        })
        .collect())
}

pub async fn count_warns(pool: &SqlitePool, guild_id: i64, user_id: i64) -> anyhow::Result<u32> {
    let row = sqlx::query(
        "SELECT COUNT(*) as cnt FROM warns WHERE guild_id=? AND user_id=?"
    )
    .bind(guild_id)
    .bind(user_id)
    .fetch_one(pool)
    .await?;
    Ok(row.get::<i64, _>("cnt") as u32)
}

pub async fn clear_warns(pool: &SqlitePool, guild_id: i64, user_id: i64) -> anyhow::Result<()> {
    sqlx::query("DELETE FROM warns WHERE guild_id=? AND user_id=?")
        .bind(guild_id)
        .bind(user_id)
        .execute(pool)
        .await?;
    Ok(())
}

// ── YouTube Subscriptions ─────────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct YoutubeSub {
    pub id:                 i64,
    pub guild_id:           i64,
    pub youtube_channel_id: String,
    pub discord_channel_id: i64,
    pub ping_role_id:       Option<i64>,
    pub last_video_id:      Option<String>,
    pub etag:               Option<String>,
}

pub async fn add_youtube_sub(
    pool: &SqlitePool,
    guild_id: i64,
    youtube_channel_id: &str,
    discord_channel_id: i64,
    ping_role_id: Option<i64>,
) -> anyhow::Result<()> {
    sqlx::query(
        "INSERT INTO youtube_subscriptions (guild_id, youtube_channel_id, discord_channel_id, ping_role_id)
         VALUES (?, ?, ?, ?)
         ON CONFLICT(guild_id, youtube_channel_id) DO UPDATE SET
             discord_channel_id = EXCLUDED.discord_channel_id,
             ping_role_id = EXCLUDED.ping_role_id"
    )
    .bind(guild_id)
    .bind(youtube_channel_id)
    .bind(discord_channel_id)
    .bind(ping_role_id)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn remove_youtube_sub(
    pool: &SqlitePool,
    guild_id: i64,
    youtube_channel_id: &str,
) -> anyhow::Result<bool> {
    let res = sqlx::query(
        "DELETE FROM youtube_subscriptions WHERE guild_id=? AND youtube_channel_id=?"
    )
    .bind(guild_id)
    .bind(youtube_channel_id)
    .execute(pool)
    .await?;
    Ok(res.rows_affected() > 0)
}

pub async fn list_youtube_subs(
    pool: &SqlitePool,
    guild_id: i64,
) -> anyhow::Result<Vec<YoutubeSub>> {
    let rows = sqlx::query(
        "SELECT id, guild_id, youtube_channel_id, discord_channel_id, ping_role_id, last_video_id, etag
         FROM youtube_subscriptions WHERE guild_id=?"
    )
    .bind(guild_id)
    .fetch_all(pool)
    .await?;

    Ok(rows
        .iter()
        .map(|r| YoutubeSub {
            id:                 r.get("id"),
            guild_id:           r.get("guild_id"),
            youtube_channel_id: r.get("youtube_channel_id"),
            discord_channel_id: r.get("discord_channel_id"),
            ping_role_id:       r.get("ping_role_id"),
            last_video_id:      r.get("last_video_id"),
            etag:               r.get("etag"),
        })
        .collect())
}

pub async fn get_all_youtube_subs(
    pool: &SqlitePool,
) -> anyhow::Result<Vec<YoutubeSub>> {
    let rows = sqlx::query(
        "SELECT id, guild_id, youtube_channel_id, discord_channel_id, ping_role_id, last_video_id, etag
         FROM youtube_subscriptions"
    )
    .fetch_all(pool)
    .await?;

    Ok(rows
        .iter()
        .map(|r| YoutubeSub {
            id:                 r.get("id"),
            guild_id:           r.get("guild_id"),
            youtube_channel_id: r.get("youtube_channel_id"),
            discord_channel_id: r.get("discord_channel_id"),
            ping_role_id:       r.get("ping_role_id"),
            last_video_id:      r.get("last_video_id"),
            etag:               r.get("etag"),
        })
        .collect())
}

pub async fn update_youtube_sub_last_video(
    pool: &SqlitePool,
    id: i64,
    last_video_id: &str,
    etag: Option<&str>,
) -> anyhow::Result<()> {
    sqlx::query(
        "UPDATE youtube_subscriptions SET last_video_id=?, etag=? WHERE id=?"
    )
    .bind(last_video_id)
    .bind(etag)
    .bind(id)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn update_youtube_sub_channel_id(
    pool: &SqlitePool,
    id: i64,
    new_channel_id: &str,
) -> anyhow::Result<()> {
    let res = sqlx::query(
        "UPDATE OR IGNORE youtube_subscriptions SET youtube_channel_id=? WHERE id=?"
    )
    .bind(new_channel_id)
    .bind(id)
    .execute(pool)
    .await?;
    if res.rows_affected() == 0 {
        // If updating failed due to duplicate UNIQUE(guild_id, youtube_channel_id), remove the duplicate old row
        let _ = sqlx::query("DELETE FROM youtube_subscriptions WHERE id=?").bind(id).execute(pool).await;
    }
    Ok(())
}


pub async fn remove_warn(pool: &SqlitePool, warn_id: i64) -> anyhow::Result<()> {
    sqlx::query("DELETE FROM warns WHERE id=?")
        .bind(warn_id)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn is_youtube_video_seen(
    pool: &SqlitePool,
    guild_id: i64,
    youtube_channel_id: &str,
    video_id: &str,
) -> anyhow::Result<bool> {
    let row = sqlx::query(
        "SELECT 1 FROM youtube_seen_videos WHERE guild_id=? AND youtube_channel_id=? AND video_id=?"
    )
    .bind(guild_id)
    .bind(youtube_channel_id)
    .bind(video_id)
    .fetch_optional(pool)
    .await?;

    Ok(row.is_some())
}

pub async fn mark_youtube_video_seen(
    pool: &SqlitePool,
    guild_id: i64,
    youtube_channel_id: &str,
    video_id: &str,
) -> anyhow::Result<()> {
    sqlx::query(
        "INSERT OR IGNORE INTO youtube_seen_videos (guild_id, youtube_channel_id, video_id) VALUES (?, ?, ?)"
    )
    .bind(guild_id)
    .bind(youtube_channel_id)
    .bind(video_id)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn get_seen_video_count(
    pool: &SqlitePool,
    guild_id: i64,
    youtube_channel_id: &str,
) -> anyhow::Result<i64> {
    let row = sqlx::query(
        "SELECT COUNT(*) as cnt FROM youtube_seen_videos WHERE guild_id=? AND youtube_channel_id=?"
    )
    .bind(guild_id)
    .bind(youtube_channel_id)
    .fetch_one(pool)
    .await?;

    Ok(row.get::<i64, _>("cnt"))
}


// ── Message cache (reliable deleted-message logging) ─────────────────────────

pub async fn cache_message(
    pool: &SqlitePool,
    message_id: i64, guild_id: Option<i64>, channel_id: i64,
    author_id: i64, author_tag: &str, author_bot: bool, content: &str, ts: i64,
) -> anyhow::Result<()> {
    sqlx::query(
        "INSERT INTO message_cache (message_id, guild_id, channel_id, author_id, author_tag, author_bot, content, ts)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT(message_id) DO UPDATE SET content=EXCLUDED.content"
    )
    .bind(message_id).bind(guild_id).bind(channel_id).bind(author_id).bind(author_tag).bind(author_bot as i64).bind(content).bind(ts)
    .execute(pool).await?;
    Ok(())
}

pub struct CachedMessage { pub author_id: i64, pub author_tag: String, pub author_bot: bool, pub content: String }

pub async fn get_cached_message(pool: &SqlitePool, message_id: i64) -> Option<CachedMessage> {
    let r = sqlx::query("SELECT author_id, author_tag, author_bot, content FROM message_cache WHERE message_id=?")
        .bind(message_id).fetch_optional(pool).await.ok().flatten()?;
    Some(CachedMessage {
        author_id: r.get::<i64, _>("author_id"),
        author_tag: r.get::<String, _>("author_tag"),
        author_bot: r.get::<i64, _>("author_bot") != 0,
        content: r.get::<String, _>("content"),
    })
}

pub async fn record_deleted_message(pool: &SqlitePool, channel_id: i64, author: &str, content: &str) -> anyhow::Result<()> {
    sqlx::query("CREATE TABLE IF NOT EXISTS deleted_messages (id INTEGER PRIMARY KEY AUTOINCREMENT, channel_id INTEGER NOT NULL, author TEXT NOT NULL, content TEXT NOT NULL, ts INTEGER NOT NULL)").execute(pool).await?;
    sqlx::query("INSERT INTO deleted_messages (channel_id, author, content, ts) VALUES (?, ?, ?, ?)")
        .bind(channel_id).bind(author).bind(content).bind(chrono::Utc::now().timestamp()).execute(pool).await?;
    Ok(())
}

pub async fn last_deleted_message(pool: &SqlitePool, channel_id: i64) -> Option<(String, String)> {
    sqlx::query("CREATE TABLE IF NOT EXISTS deleted_messages (id INTEGER PRIMARY KEY AUTOINCREMENT, channel_id INTEGER NOT NULL, author TEXT NOT NULL, content TEXT NOT NULL, ts INTEGER NOT NULL)").execute(pool).await.ok()?;
    let r = sqlx::query("SELECT author, content FROM deleted_messages WHERE channel_id=? ORDER BY id DESC LIMIT 1")
        .bind(channel_id).fetch_optional(pool).await.ok().flatten()?;
    Some((r.get::<String, _>("author"), r.get::<String, _>("content")))
}

#[cfg(test)]
mod welcome_image_tests {
    #[tokio::test]
    async fn set_welcome_image_does_not_wipe_cached_bytes() {
        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .connect("sqlite::memory:").await.unwrap();
        crate::db::init_db(&pool).await.unwrap();

        // First set WITH bytes (cache an image).
        crate::db::set_welcome_image(&pool, 1, "http://x/y.png", Some(b"PNGBYTES".as_slice())).await.unwrap();
        let c = crate::db::get_welcome_config(&pool, 1).await.unwrap().unwrap();
        assert_eq!(c.image_data.as_deref(), Some(b"PNGBYTES".as_slice()), "bytes should be cached");

        // Re-set with None (e.g. download failed) must NOT wipe cached bytes.
        crate::db::set_welcome_image(&pool, 1, "http://x/z.png", None).await.unwrap();
        let c = crate::db::get_welcome_config(&pool, 1).await.unwrap().unwrap();
        assert_eq!(c.image_data.as_deref(), Some(b"PNGBYTES".as_slice()), "cached bytes must survive a NULL update");
        assert_eq!(c.image_url.as_deref(), Some("http://x/z.png"));
    }
}
