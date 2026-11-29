use serenity::all::*;
use sqlx::{SqlitePool, Row};

pub async fn add_reminder(pool: &SqlitePool, guild_id: i64, channel_id: i64, user_id: i64, remind_at: i64, content: &str) -> anyhow::Result<i64> {
    let res = sqlx::query("INSERT INTO reminders (guild_id, channel_id, user_id, remind_at, content) VALUES (?, ?, ?, ?, ?) RETURNING id")
        .bind(guild_id).bind(channel_id).bind(user_id).bind(remind_at).bind(content)
        .fetch_one(pool).await?;
    Ok(res.get::<i64, _>("id"))
}

/// Parse a duration like `10m`, `1h`, `2d`, `30s`, `1h30m`.
pub fn parse_duration(s: &str) -> Option<i64> {
    let s = s.trim().to_lowercase();
    if s.is_empty() { return None; }
    if let Ok(n) = s.parse::<i64>() { return Some(n * 60); } // bare number = minutes
    let mut total = 0i64; let mut num = String::new(); let mut matched = false;
    for c in s.chars() {
        if c.is_ascii_digit() { num.push(c); }
        else {
            let n: i64 = num.parse().ok()?; num.clear(); matched = true;
            total += match c {
                's' => n,
                'm' => n * 60,
                'h' => n * 3600,
                'd' => n * 86400,
                'w' => n * 604800,
                _ => return None,
            };
        }
    }
    if !num.is_empty() { let n: i64 = num.parse().ok()?; total += n * 60; matched = true; }
    if matched && total > 0 { Some(total) } else { None }
}

/// Background task: deliver due reminders every 15 seconds.
pub fn start_reminder_loop(http: std::sync::Arc<Http>, pool: SqlitePool) {
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(15)).await;
            let now = chrono::Utc::now().timestamp();
            let due = sqlx::query("SELECT id, channel_id, user_id, content FROM reminders WHERE remind_at<=?")
                .bind(now).fetch_all(&pool).await.unwrap_or_default();
            for r in due {
                let id: i64 = r.get("id");
                let ch = ChannelId::new(r.get::<i64, _>("channel_id") as u64);
                let user: i64 = r.get("user_id");
                let content: String = r.get("content");
                let _ = ch.say(&http, format!("⏰ <@{user}> reminder: {content}")).await;
                let _ = sqlx::query("DELETE FROM reminders WHERE id=?").bind(id).execute(&pool).await;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::parse_duration;
    #[test]
    fn durations() {
        assert_eq!(parse_duration("30s"), Some(30));
        assert_eq!(parse_duration("10m"), Some(600));
        assert_eq!(parse_duration("1h"), Some(3600));
        assert_eq!(parse_duration("1d"), Some(86400));
        assert_eq!(parse_duration("1h30m"), Some(5400));
        assert_eq!(parse_duration("5"), Some(300));
        assert_eq!(parse_duration(""), None);
        assert_eq!(parse_duration("abc"), None);
    }
}
