use serenity::all::*;
use crate::BotData;
use sqlx::SqlitePool;

pub async fn list_custom(pool: &SqlitePool, guild_id: i64) -> Vec<(String, String)> {
    sqlx::query("SELECT name, response FROM custom_commands WHERE guild_id=? ORDER BY name")
        .bind(guild_id).fetch_all(pool).await.unwrap_or_default()
        .into_iter().map(|r| (sqlx::Row::get::<String,_>(&r,"name"), sqlx::Row::get::<String,_>(&r,"response"))).collect()
}

pub async fn get_custom(pool: &SqlitePool, guild_id: i64, name: &str) -> Option<String> {
    sqlx::query("SELECT response FROM custom_commands WHERE guild_id=? AND name=?")
        .bind(guild_id).bind(name.to_lowercase()).fetch_optional(pool).await.ok().flatten()
        .map(|r| sqlx::Row::get::<String, _>(&r, "response"))
}

pub async fn set_custom(pool: &SqlitePool, guild_id: i64, name: &str, response: &str) -> anyhow::Result<()> {
    sqlx::query("INSERT INTO custom_commands (guild_id, name, response) VALUES (?, ?, ?) ON CONFLICT(guild_id,name) DO UPDATE SET response=EXCLUDED.response")
        .bind(guild_id).bind(name.to_lowercase()).bind(response).execute(pool).await?;
    Ok(())
}

pub async fn remove_custom(pool: &SqlitePool, guild_id: i64, name: &str) -> anyhow::Result<()> {
    sqlx::query("DELETE FROM custom_commands WHERE guild_id=? AND name=?")
        .bind(guild_id).bind(name.to_lowercase()).execute(pool).await?;
    Ok(())
}

/// Names of built-in commands so custom commands can't shadow them.
pub const BUILTINS: &[&str] = &[
    "ban","kick","softban","mute","unmute","purge","slowmode","unban","raidoff",
    "warn","warns","unwarn","clearwarns","welcome","welcometest","goodbye","goodbyetest",
    "rr","userinfo","serverinfo","avatar","roleinfo","lock","unlock","embed","youtube",
    "help","custom","filter","rank","leaderboard","levelrole","levels","ask","ai","poll","remind","snipe",
];

/// Invoked for unrecognised `$name` commands (serenity `unrecognised_command`).
pub async fn handle_unrecognised(ctx: &Context, msg: &Message, name: &str) {
    if msg.guild_id.is_none() {
        return;
    }
    let guild_id = msg.guild_id.unwrap().get() as i64;
    let name = name.to_lowercase();
    if BUILTINS.contains(&name.as_str()) {
        return;
    }
    let pool = { let d = ctx.data.read().await; d.get::<BotData>().unwrap().db.clone() };
    if let Some(response) = get_custom(&pool, guild_id, &name).await {
        // Light placeholder substitution, MEE6-style.
        let text = response
            .replace("{user}", &msg.author.mention().to_string())
            .replace("{username}", &msg.author.name)
            .replace("{server}", &msg.guild_id.map(|_| "").unwrap_or_default());
        let _ = msg.channel_id.say(&ctx.http, text).await;
    }
}
