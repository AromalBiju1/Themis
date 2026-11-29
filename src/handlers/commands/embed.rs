use serenity::{
    all::*,
    framework::standard::{macros::{command, group}, Args, CommandResult},
};
use crate::utils::check_user_mod;

#[group]
#[commands(embed)]
pub struct EmbedCmds;

#[command]
#[description = "Send a custom embed: $embed #channel title=\"Rules\" desc=\"Welcome!\" color=\"#FFB6C1\" image=\"url\""]
pub async fn embed(ctx: &Context, msg: &Message, mut args: Args) -> CommandResult {
    let cfg = {
        let data = ctx.data.read().await;
        data.get::<crate::BotData>().unwrap().config.clone()
    };

    if !check_user_mod(ctx, msg, &cfg).await {
        msg.reply(&ctx.http, "❌ No permission.").await?;
        return Ok(());
    }

    let target_ch = match args.single::<ChannelId>() {
        Ok(ch) => ch,
        Err(_) => msg.channel_id,
    };

    let rest = args.rest().trim();
    if rest.is_empty() {
        msg.reply(&ctx.http, "ℹ️ Usage: `$embed #channel title=\"Rules\" desc=\"Welcome!\" color=\"#FFB6C1\"`").await?;
        return Ok(());
    }

    let mut title = String::new();
    let mut desc = String::new();
    let mut color_hex = String::new();
    let mut image_url = String::new();

    // Tokenize respecting quoted values: key="value with spaces".
    let mut matched_any = false;
    for (key, val) in parse_kv_pairs(rest) {
        match key.as_str() {
            "title" => { title = val; matched_any = true; }
            "desc" | "description" | "body" => { desc = val; matched_any = true; }
            "color" => { color_hex = val; matched_any = true; }
            "image" | "img" | "image_url" => { image_url = val; matched_any = true; }
            _ => {}
        }
    }

    if !matched_any && desc.is_empty() && title.is_empty() {
        desc = rest.to_string();
    }

    let color = if color_hex.starts_with('#') {
        u32::from_str_radix(&color_hex[1..], 16).map(Color::new).unwrap_or(Color::BLURPLE)
    } else {
        Color::BLURPLE
    };

    let mut embed = CreateEmbed::new().color(color);
    if !title.is_empty() { embed = embed.title(title); }
    if !desc.is_empty() { embed = embed.description(desc); }
    if !image_url.is_empty() { embed = embed.image(image_url); }

    target_ch.send_message(&ctx.http, CreateMessage::new().embed(embed)).await?;
    msg.reply(&ctx.http, format!("✅ Sent custom embed to <#{}>.", target_ch)).await?;
    Ok(())
}

/// Parse `key="value with spaces"` / `key=value` pairs from a string.
fn parse_kv_pairs(s: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        // skip whitespace
        while i < chars.len() && chars[i].is_whitespace() { i += 1; }
        if i >= chars.len() { break; }
        // read key
        let kstart = i;
        while i < chars.len() && chars[i] != '=' && !chars[i].is_whitespace() { i += 1; }
        let key: String = chars[kstart..i].iter().collect();
        // skip spaces before '='
        while i < chars.len() && chars[i].is_whitespace() { i += 1; }
        if i >= chars.len() || chars[i] != '=' { 
            // not a k=v token; skip it
            while i < chars.len() && !chars[i].is_whitespace() { i += 1; }
            continue;
        }
        i += 1; // skip '='
        // read value
        let value = if i < chars.len() && chars[i] == '"' {
            i += 1; let vstart = i;
            while i < chars.len() && chars[i] != '"' { i += 1; }
            let v: String = chars[vstart..i].iter().collect();
            if i < chars.len() { i += 1; } // closing quote
            v
        } else {
            let vstart = i;
            while i < chars.len() && !chars[i].is_whitespace() { i += 1; }
            chars[vstart..i].iter().collect()
        };
        if !key.is_empty() { out.push((key.to_lowercase(), value)); }
    }
    out
}
