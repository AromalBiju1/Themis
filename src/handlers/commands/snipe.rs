use serenity::{all::*, framework::standard::{macros::{command, group}, CommandResult}};
use crate::BotData;

#[group]
#[commands(snipe)]
pub struct SnipeCmds;

#[command]
#[description = "Show the last deleted message in this channel."]
pub async fn snipe(ctx: &Context, msg: &Message) -> CommandResult {
    let pool = { let d = ctx.data.read().await; d.get::<BotData>().unwrap().db.clone() };
    let row = crate::db::last_deleted_message(&pool, msg.channel_id.get() as i64).await;
    match row {
        Some((author, content)) => {
            let embed = CreateEmbed::new().title("🗑️ Sniped").color(Color::RED).field("Author", author, true).field("Content", if content.is_empty() { "*empty*".into() } else { content }, false);
            msg.channel_id.send_message(&ctx.http, CreateMessage::new().embed(embed)).await?;
        }
        None => { msg.reply(&ctx.http, "Nothing to snipe.").await?; }
    }
    Ok(())
}
