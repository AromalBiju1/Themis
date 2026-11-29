use serenity::all::*;
use crate::BotData;
use sqlx::SqlitePool;

pub async fn list_filters(pool: &SqlitePool, guild_id: i64) -> Vec<String> {
    sqlx::query("SELECT word FROM word_filters WHERE guild_id=? ORDER BY word")
        .bind(guild_id).fetch_all(pool).await.unwrap_or_default()
        .into_iter().map(|r| sqlx::Row::get::<String, _>(&r, "word")).collect()
}

pub async fn add_filter(pool: &SqlitePool, guild_id: i64, word: &str) -> anyhow::Result<()> {
    sqlx::query("INSERT INTO word_filters (guild_id, word) VALUES (?, ?) ON CONFLICT DO NOTHING")
        .bind(guild_id).bind(word.to_lowercase()).execute(pool).await?;
    Ok(())
}

pub async fn remove_filter(pool: &SqlitePool, guild_id: i64, word: &str) -> anyhow::Result<()> {
    sqlx::query("DELETE FROM word_filters WHERE guild_id=? AND word=?")
        .bind(guild_id).bind(word.to_lowercase()).execute(pool).await?;
    Ok(())
}

/// On every message, delete messages containing banned words. Admins/bots immune.
pub async fn handle_message(ctx: &Context, msg: &Message) {
    if msg.author.bot || msg.guild_id.is_none() || msg.content.is_empty() {
        return;
    }
    let guild_id = msg.guild_id.unwrap().get() as i64;
    let pool = { let d = ctx.data.read().await; d.get::<BotData>().unwrap().db.clone() };
    let filters = list_filters(&pool, guild_id).await;
    if filters.is_empty() {
        return;
    }

    let content = msg.content.to_lowercase();
    let hit = filters.iter().any(|w| !w.is_empty() && content.contains(w.as_str()));
    if !hit {
        return;
    }

    // Admins and immune roles are not filtered.
    let (cfg,) = { let d = ctx.data.read().await; (d.get::<BotData>().unwrap().config.clone(),) };
    if crate::utils::check_user_immune(ctx, msg, &cfg).await {
        return;
    }

    let _ = msg.delete(&ctx.http).await;
    if let Ok(m) = msg.channel_id.say(&ctx.http, format!("{} that word isn't allowed here.", msg.author.mention())).await {
        let http = ctx.http.clone();
        tokio::spawn(async move { tokio::time::sleep(std::time::Duration::from_secs(4)).await; let _ = m.delete(&http).await; });
    }
}
