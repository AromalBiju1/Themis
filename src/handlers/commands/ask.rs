use serenity::{all::*, framework::standard::{macros::{command, group}, Args, CommandResult}};
use crate::BotData;

#[group]
#[commands(ask)]
pub struct AiCmds;

#[command]
#[aliases("ai", "chat", "gpt")]
#[description = "Ask the AI a question: $ask <prompt>"]
pub async fn ask(ctx: &Context, msg: &Message, args: Args) -> CommandResult {
    let prompt = args.rest().trim().to_string();
    if prompt.is_empty() { msg.reply(&ctx.http, "❌ Ask me something: `$ask <question>`").await?; return Ok(()); }

    let cfg = { let d = ctx.data.read().await; d.get::<BotData>().unwrap().config.clone() };

    // Show typing while we wait on the model.
    let _ = msg.channel_id.broadcast_typing(&ctx.http).await;

    match crate::handlers::ai::chat(&cfg, &prompt, &[]).await {
        Ok(reply) => {
            for chunk in crate::handlers::ai::chunk_message(&reply, 1900) {
                let _ = msg.reply(&ctx.http, chunk).await;
            }
        }
        Err(e) => { msg.reply(&ctx.http, format!("❌ AI error: {}", crate::handlers::ai::redact(&e.to_string()))).await?; }
    }
    Ok(())
}
