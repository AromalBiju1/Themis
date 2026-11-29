use serenity::{all::*, framework::standard::{macros::{command, group}, Args, CommandResult}};

#[group]
#[commands(poll)]
pub struct PollCmds;

const EMOJIS: [&str; 10] = ["1️⃣","2️⃣","3️⃣","4️⃣","5️⃣","6️⃣","7️⃣","8️⃣","9️⃣","🔟"];

#[command]
#[description = "Create a poll: $poll \"Question\" option1 | option2 | option3  (or yes/no)"]
pub async fn poll(ctx: &Context, msg: &Message, args: Args) -> CommandResult {
    let raw = args.rest().trim().to_string();
    if raw.is_empty() { msg.reply(&ctx.http, "Usage: `$poll \"Question\" a | b | c`").await?; return Ok(()); }

    // Parse optional quoted question.
    let (question, rest) = if let Some(stripped) = raw.strip_prefix('"') {
        match stripped.find('"') { Some(end) => (stripped[..end].to_string(), stripped[end+1..].trim().to_string()), None => (raw.clone(), String::new()) }
    } else {
        // first token = question if there's a `|`, else whole = yes/no question
        match raw.find('|') { Some(p) => (raw[..p].trim().to_string(), raw[p+1..].trim().to_string()), None => (raw.clone(), String::new()) }
    };

    let mut options: Vec<String> = rest.split('|').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
    if options.is_empty() {
        // yes/no poll
        options = vec!["Yes".into(), "No".into()];
    }
    options.truncate(10);

    let mut body = format!("**{}**\n", question);
    for (i, o) in options.iter().enumerate() { body.push_str(&format!("{} {}\n", EMOJIS[i], o)); }

    let sent = msg.channel_id.say(&ctx.http, body).await?;
    for i in 0..options.len() {
        let _ = sent.react(&ctx.http, ReactionType::Unicode(EMOJIS[i].to_string())).await;
    }
    Ok(())
}
