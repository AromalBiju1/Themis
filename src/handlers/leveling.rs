use serenity::all::*;
use crate::BotData;
use sqlx::{SqlitePool, Row};

/// XP required to advance FROM `level` to `level + 1`. MEE6-style curve.
pub fn xp_for_level(level: i64) -> i64 {
    5 * level * level + 50 * level + 100
}

pub struct LevelCfg {
    pub enabled: bool,
    pub announce_channel: i64,
    pub announce: bool,
    pub xp_min: i64,
    pub xp_max: i64,
    pub cooldown_secs: i64,
    pub message: String,
}

pub async fn get_level_cfg(pool: &SqlitePool, guild_id: i64) -> LevelCfg {
    let row = sqlx::query(
        "SELECT enabled, announce_channel, announce, xp_min, xp_max, cooldown_secs, message FROM leveling_config WHERE guild_id=?"
    ).bind(guild_id).fetch_optional(pool).await.ok().flatten();

    match row {
        Some(r) => LevelCfg {
            enabled: r.get::<i64, _>("enabled") != 0,
            announce_channel: r.get("announce_channel"),
            announce: r.get::<i64, _>("announce") != 0,
            xp_min: r.get("xp_min"),
            xp_max: r.get("xp_max"),
            cooldown_secs: r.get("cooldown_secs"),
            message: r.get("message"),
        },
        None => LevelCfg { enabled: true, announce_channel: 0, announce: true, xp_min: 15, xp_max: 25, cooldown_secs: 60, message: "🎉 {user} reached level **{level}**!".into() },
    }
}

/// Called on every (non-bot) guild message. Grants XP with a per-user cooldown,
/// announces level-ups, and assigns level roles.
pub async fn handle_message(ctx: &Context, msg: &Message) {
    if msg.author.bot || msg.guild_id.is_none() {
        return;
    }
    let guild_id = msg.guild_id.unwrap().get() as i64;
    let user_id = msg.author.id.get() as i64;

    let pool = { let d = ctx.data.read().await; d.get::<BotData>().unwrap().db.clone() };
    let cfg = get_level_cfg(&pool, guild_id).await;
    if !cfg.enabled {
        return;
    }

    let now = chrono::Utc::now().timestamp();

    // Cheap random in [xp_min, xp_max] without pulling in the rand crate.
    let span = (cfg.xp_max - cfg.xp_min).max(0) as u64 + 1;
    let jitter = ((now as u64).wrapping_mul(2654435761) % span) as i64;
    let gained = cfg.xp_min + jitter;

    // Atomic upsert respecting cooldown.
    let res = sqlx::query(
        "INSERT INTO xp (guild_id, user_id, xp, level, last_xp_ts, total_msgs)
         VALUES (?, ?, ?, 0, ?, 1)
         ON CONFLICT(guild_id, user_id) DO UPDATE SET
            xp = CASE WHEN ? - xp.last_xp_ts >= ? THEN xp.xp + ? ELSE xp.xp END,
            last_xp_ts = CASE WHEN ? - xp.last_xp_ts >= ? THEN ? ELSE xp.last_xp_ts END,
            total_msgs = xp.total_msgs + 1
         RETURNING xp, level"
    )
    .bind(guild_id).bind(user_id).bind(gained).bind(now)
    .bind(now).bind(cfg.cooldown_secs).bind(gained)
    .bind(now).bind(cfg.cooldown_secs).bind(now)
    .fetch_one(&pool).await;

    let (xp, old_level) = match res { Ok(r) => (r.get::<i64, _>("xp"), r.get::<i64, _>("level")), Err(_) => return };

    // Compute new level from total XP.
    let mut new_level = 0i64;
    let mut acc = 0i64;
    while xp >= acc + xp_for_level(new_level) { acc += xp_for_level(new_level); new_level += 1; }

    if new_level == old_level {
        return;
    }

    let _ = sqlx::query("UPDATE xp SET level=? WHERE guild_id=? AND user_id=?")
        .bind(new_level).bind(guild_id).bind(user_id).execute(&pool).await;

    if new_level > old_level {
        // Assign level roles up to the new level.
        if let Some(gid) = msg.guild_id {
            let roles = sqlx::query("SELECT level, role_id FROM level_roles WHERE guild_id=? AND level<=?")
                .bind(guild_id).bind(new_level).fetch_all(&pool).await.unwrap_or_default();
            for row in roles {
                let role = RoleId::new(row.get::<i64, _>("role_id") as u64);
                let _ = ctx.http.add_member_role(gid, msg.author.id, role, Some("Level reward")).await;
            }
        }

        if cfg.announce {
            let text = cfg.message
                .replace("{user}", &msg.author.mention().to_string())
                .replace("{username}", &msg.author.name)
                .replace("{level}", &new_level.to_string())
                .replace("{server}", "");
            let chan = if cfg.announce_channel > 0 { ChannelId::new(cfg.announce_channel as u64) } else { msg.channel_id };
            let _ = chan.say(&ctx.http, text).await;
        }
    }
}

pub async fn get_rank(pool: &SqlitePool, guild_id: i64, user_id: i64) -> (i64, i64, i64, i64) {
    let row = sqlx::query("SELECT xp, level, total_msgs FROM xp WHERE guild_id=? AND user_id=?")
        .bind(guild_id).bind(user_id).fetch_optional(pool).await.ok().flatten();
    match row {
        Some(r) => {
            let xp = r.get::<i64, _>("xp");
            let level = r.get::<i64, _>("level");
            let _total = r.get::<i64, _>("total_msgs");
            // xp within current level / needed
            let mut acc = 0i64; let mut l = 0i64;
            while xp >= acc + xp_for_level(l) { acc += xp_for_level(l); l += 1; }
            let cur = xp - acc; let need = xp_for_level(level.max(l));
            (xp, level.max(l), cur, need)
        }
        None => (0, 0, 0, xp_for_level(0)),
    }
}

pub async fn top_members(pool: &SqlitePool, guild_id: i64, limit: i64) -> Vec<(i64, i64, i64)> {
    sqlx::query("SELECT user_id, xp, level FROM xp WHERE guild_id=? ORDER BY xp DESC LIMIT ?")
        .bind(guild_id).bind(limit).fetch_all(pool).await.unwrap_or_default()
        .into_iter().map(|r| (r.get::<i64,_>("user_id"), r.get::<i64,_>("xp"), r.get::<i64,_>("level"))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level_curve() {
        assert_eq!(xp_for_level(0), 100);
        assert!(xp_for_level(1) > xp_for_level(0));
        assert!(xp_for_level(5) > xp_for_level(4));
    }
}
