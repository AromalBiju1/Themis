use serenity::{all::*, framework::standard::{macros::{command, group}, Args, CommandResult}};
use crate::{BotData, utils::check_user_mod};

#[group]
#[commands(rank, leaderboard, levelrole, levels)]
pub struct LevelCmds;

fn pool_of(data: &serenity::prelude::TypeMap) -> sqlx::SqlitePool { data.get::<BotData>().unwrap().db.clone() }

#[command]
#[description = "Show your (or another member's) XP, level and rank."]
pub async fn rank(ctx: &Context, msg: &Message, mut args: Args) -> CommandResult {
    let guild_id = match msg.guild_id { Some(g) => g.get() as i64, None => return Ok(()) };
    let target = crate::utils::parse_target_from_args(&mut args).map(|u| u as i64).unwrap_or(msg.author.id.get() as i64);
    let pool = { let d = ctx.data.read().await; pool_of(&d) };
    let (xp, level, cur, need) = crate::handlers::leveling::get_rank(&pool, guild_id, target).await;
    let embed = CreateEmbed::new()
        .title(format!("📊 Rank — <@{target}>"))
        .color(Color::BLURPLE)
        .field("Level", level.to_string(), true)
        .field("Total XP", xp.to_string(), true)
        .field("Progress", format!("{cur}/{need}"), true);
    msg.channel_id.send_message(&ctx.http, CreateMessage::new().embed(embed)).await?;
    Ok(())
}

#[command]
#[aliases("lb", "top", "leaderboard")]
#[description = "Show the server XP leaderboard."]
pub async fn leaderboard(ctx: &Context, msg: &Message) -> CommandResult {
    let guild_id = match msg.guild_id { Some(g) => g.get() as i64, None => return Ok(()) };
    let pool = { let d = ctx.data.read().await; pool_of(&d) };
    let rows = crate::handlers::leveling::top_members(&pool, guild_id, 10).await;
    let mut embed = CreateEmbed::new().title("🏆 Leaderboard").color(Color::GOLD);
    if rows.is_empty() { embed = embed.description("No XP earned yet. Start chatting!"); }
    for (i, (uid, xp, level)) in rows.iter().enumerate() {
        embed = embed.field(format!("{}. <@{uid}>", i + 1), format!("Level {level} • {xp} XP"), false);
    }
    msg.channel_id.send_message(&ctx.http, CreateMessage::new().embed(embed)).await?;
    Ok(())
}

#[command]
#[description = "[Mod] Set a role reward for reaching a level: $levelrole add <level> @role | remove <level> | list"]
pub async fn levelrole(ctx: &Context, msg: &Message, mut args: Args) -> CommandResult {
    let (cfg, pool) = { let d = ctx.data.read().await; let b = d.get::<BotData>().unwrap(); (b.config.clone(), b.db.clone()) };
    if !check_user_mod(ctx, msg, &cfg).await { msg.reply(&ctx.http, "❌ No permission.").await?; return Ok(()); }
    let guild_id = match msg.guild_id { Some(g) => g.get() as i64, None => return Ok(()) };

    let sub = args.single::<String>().unwrap_or_default().to_lowercase();
    match sub.as_str() {
        "add" => {
            let level: i64 = match args.single::<i64>() { Ok(l) if l >= 1 => l, _ => { msg.reply(&ctx.http, "❌ Provide a level (>=1).").await?; return Ok(()); } };
            let role = match args.single::<RoleId>() { Ok(r) => r, Err(_) => { msg.reply(&ctx.http, "❌ Provide a role mention or ID.").await?; return Ok(()); } };
            sqlx::query("INSERT INTO level_roles (guild_id, level, role_id) VALUES (?, ?, ?) ON CONFLICT(guild_id,level) DO UPDATE SET role_id=EXCLUDED.role_id")
                .bind(guild_id).bind(level).bind(role.get() as i64).execute(&pool).await?;
            msg.reply(&ctx.http, format!("✅ Level {level} now grants <@&{role}>.")).await?;
        }
        "remove" | "delete" => {
            let level: i64 = match args.single::<i64>() { Ok(l) => l, Err(_) => { msg.reply(&ctx.http, "❌ Provide a level.").await?; return Ok(()); } };
            sqlx::query("DELETE FROM level_roles WHERE guild_id=? AND level=?").bind(guild_id).bind(level).execute(&pool).await?;
            msg.reply(&ctx.http, format!("✅ Removed reward for level {level}.")).await?;
        }
        _ => {
            let rows = sqlx::query("SELECT level, role_id FROM level_roles WHERE guild_id=? ORDER BY level").bind(guild_id).fetch_all(&pool).await?;
            if rows.is_empty() { msg.reply(&ctx.http, "No level rewards set. `$levelrole add <level> @role`").await?; }
            else {
                let mut s = String::new();
                for r in rows { s.push_str(&format!("Level {} → <@&{}>\n", sqlx::Row::get::<i64,_>(&r,"level"), sqlx::Row::get::<i64,_>(&r,"role_id"))); }
                msg.reply(&ctx.http, s).await?;
            }
        }
    }
    Ok(())
}

#[command]
#[description = "[Mod] Toggle leveling, set announce channel, or view settings: $levels on|off|status"]
pub async fn levels(ctx: &Context, msg: &Message, mut args: Args) -> CommandResult {
    let (cfg, pool) = { let d = ctx.data.read().await; let b = d.get::<BotData>().unwrap(); (b.config.clone(), b.db.clone()) };
    if !check_user_mod(ctx, msg, &cfg).await { msg.reply(&ctx.http, "❌ No permission.").await?; return Ok(()); }
    let guild_id = match msg.guild_id { Some(g) => g.get() as i64, None => return Ok(()) };

    let sub = args.single::<String>().unwrap_or_else(|_| "status".to_string()).to_lowercase();
    match sub.as_str() {
        "on" | "enable" => { sqlx::query("INSERT INTO leveling_config (guild_id, enabled) VALUES (?,1) ON CONFLICT(guild_id) DO UPDATE SET enabled=1").bind(guild_id).execute(&pool).await?; msg.reply(&ctx.http, "✅ Leveling enabled.").await?; }
        "off" | "disable" => { sqlx::query("INSERT INTO leveling_config (guild_id, enabled) VALUES (?,0) ON CONFLICT(guild_id) DO UPDATE SET enabled=0").bind(guild_id).execute(&pool).await?; msg.reply(&ctx.http, "✅ Leveling disabled.").await?; }
        "announce" => {
            let ch = match args.single::<ChannelId>() { Ok(c) => c.get() as i64, Err(_) => msg.channel_id.get() as i64 };
            sqlx::query("INSERT INTO leveling_config (guild_id, announce_channel) VALUES (?,?) ON CONFLICT(guild_id) DO UPDATE SET announce_channel=excluded.announce_channel").bind(guild_id).bind(ch).execute(&pool).await?;
            msg.reply(&ctx.http, format!("✅ Level-up announcements go to <#{ch}>.")).await?;
        }
        _ => {
            let lc = crate::handlers::leveling::get_level_cfg(&pool, guild_id).await;
            msg.reply(&ctx.http, format!("Leveling: **{}**\nAnnounce: **{}**\nAnnounce channel: {}\nXP/msg: {}-{} (cooldown {}s)",
                if lc.enabled {"on"} else {"off"}, if lc.announce {"on"} else {"off"},
                if lc.announce_channel>0 { format!("<#{}>", lc.announce_channel) } else { "current".into() },
                lc.xp_min, lc.xp_max, lc.cooldown_secs)).await?;
        }
    }
    Ok(())
}
