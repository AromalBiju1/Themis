use serenity::{all::*, framework::standard::{macros::{command, group}, Args, CommandResult}};
use crate::{BotData, utils::check_user_mod};

#[group]
#[commands(filter)]
pub struct FilterCmds;

#[command]
#[description = "[Mod] Banned-word filter: $filter add <word> | remove <word> | list"]
pub async fn filter(ctx: &Context, msg: &Message, mut args: Args) -> CommandResult {
    let (cfg, pool) = { let d = ctx.data.read().await; let b = d.get::<BotData>().unwrap(); (b.config.clone(), b.db.clone()) };
    if !check_user_mod(ctx, msg, &cfg).await { msg.reply(&ctx.http, "❌ No permission.").await?; return Ok(()); }
    let guild_id = match msg.guild_id { Some(g) => g.get() as i64, None => return Ok(()) };

    let sub = args.single::<String>().unwrap_or_default().to_lowercase();
    match sub.as_str() {
        "add" => {
            let word = args.rest().trim().to_lowercase();
            if word.is_empty() { msg.reply(&ctx.http, "❌ Provide a word/phrase.").await?; return Ok(()); }
            crate::handlers::filters::add_filter(&pool, guild_id, &word).await?;
            msg.reply(&ctx.http, format!("✅ Added filter: `{word}`")).await?;
        }
        "remove" | "delete" => {
            let word = args.rest().trim().to_lowercase();
            if word.is_empty() { msg.reply(&ctx.http, "❌ Provide a word/phrase.").await?; return Ok(()); }
            crate::handlers::filters::remove_filter(&pool, guild_id, &word).await?;
            msg.reply(&ctx.http, format!("✅ Removed filter: `{word}`")).await?;
        }
        "list" | "show" => {
            let words = crate::handlers::filters::list_filters(&pool, guild_id).await;
            if words.is_empty() { msg.reply(&ctx.http, "No filters set.").await?; }
            else { msg.reply(&ctx.http, format!("Filtered words: `{}`", words.join("`, `"))).await?; }
        }
        _ => { msg.reply(&ctx.http, "Usage: `$filter add <word>` | `$filter remove <word>` | `$filter list`").await?; }
    }
    Ok(())
}
