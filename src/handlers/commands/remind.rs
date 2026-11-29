use serenity::{all::*, framework::standard::{macros::{command, group}, Args, CommandResult}};
use crate::BotData;

#[group]
#[commands(remind)]
pub struct RemindCmds;

#[command]
#[description = "Set a reminder: $remind <10m|1h|1d|...> <message>"]
pub async fn remind(ctx: &Context, msg: &Message, mut args: Args) -> CommandResult {
    let when = match args.single::<String>() { Ok(w) => w, Err(_) => { msg.reply(&ctx.http, "Usage: `$remind <10m|1h|1d> <message>`").await?; return Ok(()); } };
    let secs = match crate::handlers::reminders::parse_duration(&when) { Some(s) => s, None => { msg.reply(&ctx.http, "❌ Invalid duration. Try `10m`, `1h`, `1d`, `1h30m`.").await?; return Ok(()); } };
    let content = args.rest().trim();
    if content.is_empty() { msg.reply(&ctx.http, "❌ What should I remind you about?").await?; return Ok(()); }

    let guild_id = msg.guild_id.map(|g| g.get() as i64).unwrap_or(0);
    let remind_at = chrono::Utc::now().timestamp() + secs;
    let pool = { let d = ctx.data.read().await; d.get::<BotData>().unwrap().db.clone() };
    crate::handlers::reminders::add_reminder(&pool, guild_id, msg.channel_id.get() as i64, msg.author.id.get() as i64, remind_at, content).await?;
    msg.reply(&ctx.http, format!("⏰ Got it! I'll remind you <t:{remind_at}:R>.")).await?;
    Ok(())
}
