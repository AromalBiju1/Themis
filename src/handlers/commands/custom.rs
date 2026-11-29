use serenity::{all::*, framework::standard::{macros::{command, group}, Args, CommandResult}};
use crate::{BotData, utils::check_user_mod};

#[group]
#[commands(custom)]
pub struct CustomCmds;

#[command]
#[description = "[Mod] Custom commands: $custom add <name> <response> | remove <name> | list"]
pub async fn custom(ctx: &Context, msg: &Message, mut args: Args) -> CommandResult {
    let (cfg, pool) = { let d = ctx.data.read().await; let b = d.get::<BotData>().unwrap(); (b.config.clone(), b.db.clone()) };
    if !check_user_mod(ctx, msg, &cfg).await { msg.reply(&ctx.http, "❌ No permission.").await?; return Ok(()); }
    let guild_id = match msg.guild_id { Some(g) => g.get() as i64, None => return Ok(()) };

    let sub = args.single::<String>().unwrap_or_default().to_lowercase();
    match sub.as_str() {
        "add" | "set" => {
            let name = match args.single::<String>() { Ok(n) => n.to_lowercase(), Err(_) => { msg.reply(&ctx.http, "❌ Provide a command name.").await?; return Ok(()); } };
            if crate::handlers::custom::BUILTINS.contains(&name.as_str()) { msg.reply(&ctx.http, "❌ That name is a built-in command.").await?; return Ok(()); }
            let response = args.rest().trim();
            if response.is_empty() { msg.reply(&ctx.http, "❌ Provide a response.").await?; return Ok(()); }
            crate::handlers::custom::set_custom(&pool, guild_id, &name, response).await?;
            msg.reply(&ctx.http, format!("✅ Custom command `${name}` added. Try `${name}`.")).await?;
        }
        "remove" | "delete" => {
            let name = match args.single::<String>() { Ok(n) => n.to_lowercase(), Err(_) => { msg.reply(&ctx.http, "❌ Provide a command name.").await?; return Ok(()); } };
            crate::handlers::custom::remove_custom(&pool, guild_id, &name).await?;
            msg.reply(&ctx.http, format!("✅ Removed custom command `${name}`.")).await?;
        }
        "list" | "show" => {
            let list = crate::handlers::custom::list_custom(&pool, guild_id).await;
            if list.is_empty() { msg.reply(&ctx.http, "No custom commands.").await?; }
            else { let mut s = String::new(); for (n, _) in list { s.push_str(&format!("`${n}` ")); } msg.reply(&ctx.http, s).await?; }
        }
        _ => { msg.reply(&ctx.http, "Usage: `$custom add <name> <response>` | `$custom remove <name>` | `$custom list`").await?; }
    }
    Ok(())
}
