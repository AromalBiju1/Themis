use serde_json::json;
use crate::config::Config;

/// Ask an OpenAI-compatible chat completions endpoint.
///
/// Works with any provider exposing `POST {base}/chat/completions`
/// (e.g. `AI_BASE_URL=https://api.openai.com/v1`, `AI_MODEL=gpt-4o-mini`,
/// `AI_API_KEY=...`). Returns `Err` if not configured or the call fails.
pub async fn chat(cfg: &Config, user_prompt: &str, history: &[(String, String)]) -> anyhow::Result<String> {
    if !cfg.ai_enabled {
        anyhow::bail!("AI feature is disabled.");
    }
    if cfg.ai_api_key.trim().is_empty() {
        anyhow::bail!("AI is not configured. Set AI_API_KEY (and optionally AI_BASE_URL / AI_MODEL).");
    }
    let base = cfg.ai_base_url.trim_end_matches('/');
    let url = format!("{base}/chat/completions");

    let mut messages = vec![json!({ "role": "system", "content": cfg.ai_system_prompt })];
    for (role, content) in history {
        messages.push(json!({ "role": role, "content": content }));
    }
    messages.push(json!({ "role": "user", "content": user_prompt }));

    let body = json!({
        "model": cfg.ai_model,
        "messages": messages,
        "max_tokens": cfg.ai_max_tokens,
        "temperature": 0.7,
    });

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(60))
        .build()?;

    let resp = client.post(&url)
        .bearer_auth(cfg.ai_api_key.trim())
        .json(&body)
        .send().await?;

    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        // NEVER surface raw provider error bodies to Discord: some providers
        // echo request details (including the API key). Log redacted server-side
        // only; return a generic message.
        tracing::warn!("AI provider {status}: {}", redact(&truncate(&text, 300)));
        anyhow::bail!("AI provider request failed ({status}). Check server logs; nothing sensitive was posted.");
    }

    let v: serde_json::Value = serde_json::from_str(&text)?;
    let content = v.get("choices")
        .and_then(|c| c.get(0))
        .and_then(|c| c.get("message"))
        .and_then(|m| m.get("content"))
        .and_then(|c| c.as_str())
        .ok_or_else(|| anyhow::anyhow!("AI provider returned no message content"))?;

    let content = content.trim();
    if content.is_empty() {
        anyhow::bail!("AI provider returned empty content");
    }
    Ok(content.to_string())
}

fn truncate(s: &str, max: usize) -> String {
    if s.len() <= max { s.to_string() } else { format!("{}…", &s[..max]) }
}

/// Redact common secret formats (Gemini `AIza…`, OpenAI `sk-…`, bearer tokens,
/// `key=`/`api_key=`, `Authorization`) from any string before logging/output.
pub fn redact(s: &str) -> String {
    let mut out = s.to_string();
    // Gemini / Google API keys start with AIza
    out = redact_pattern(out, "AIza", &[' ', '"', '\'', ',', '}', '\n', '&', '\\']);
    // OpenAI-style keys
    out = redact_prefix_token(out, "sk-");
    // bearer / auth headers
    let lower = out.to_lowercase();
    for needle in ["bearer ", "authorization:", "authorization=", "x-goog-api-key", "x-api-key", "api_key=", "apikey=", "key="] {
        if lower.contains(needle) { /* handled below by token redaction */ }
    }
    out = redact_kv(out, "key");
    out = redact_kv(out, "api_key");
    out = redact_kv(out, "apikey");
    out = redact_kv(out, "x-goog-api-key");
    out = redact_kv(out, "x-api-key");
    out = redact_kv(out, "authorization");
    out
}

fn redact_pattern(mut s: String, prefix: &str, stops: &[char]) -> String {
    let mut search_from = 0;
    while let Some(pos) = s[search_from..].find(prefix) {
        let abs = search_from + pos;
        let after = abs + prefix.len();
        let rest = &s[after..];
        let mut end = rest.len();
        for (i, c) in rest.char_indices() {
            if stops.contains(&c) { end = i; break; }
        }
        // include prefix length of token body; redact whole token
        let token_end = after + end;
        // only redact if there's actually a token body after the prefix
        if token_end > after {
            s.replace_range(abs..token_end, "[REDACTED]");
            search_from = abs + "[REDACTED]".len();
        } else { search_from = after; }
    }
    s
}

fn redact_prefix_token(s: String, prefix: &str) -> String { redact_pattern(s, prefix, &[' ', '"', '\'', ',', '}', '\n', '&', '\\']) }

fn redact_kv(mut s: String, key: &str) -> String {
    let mut search_from = 0;
    let needle = format!("{key}=");
    loop {
        let hay = s.to_lowercase();
        match hay[search_from..].find(&needle) {
            None => break,
            Some(pos) => {
                let abs = search_from + pos;
                let val_start = abs + needle.len();
                let rest = &s[val_start..];
                let mut end = rest.len();
                for (i, c) in rest.char_indices() { if [' ', '"', '\'', ',', '}', '\n', '&', '\\', ';'].contains(&c) { end = i; break; } }
                if val_start + end > val_start { s.replace_range(val_start..val_start+end, "[REDACTED]"); }
                search_from = val_start + "[REDACTED]".len().min(s.len()-val_start);
            }
        }
    }
    s
}

/// Split a long reply into Discord-safe chunks (<=1900 chars, prefer newline/space breaks).
pub fn chunk_message(s: &str, max: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = s.trim();
    while rest.len() > max {
        let slice = &rest[..max];
        let cut = slice.rfind('\n').or_else(|| slice.rfind(' ')).unwrap_or(max);
        let cut = if cut == 0 { max } else { cut };
        out.push(rest[..cut].trim_end().to_string());
        rest = rest[cut..].trim_start();
    }
    if !rest.is_empty() {
        out.push(rest.to_string());
    }
    if out.is_empty() { out.push(String::new()); }
    out
}

use serenity::all::*;
use crate::BotData;

/// Auto-reply when the bot is @mentioned (or in an `AI_CHAT_CHANNELS` channel).
pub async fn handle_mention(ctx: &Context, msg: &Message) {
    if msg.author.bot || msg.guild_id.is_none() {
        return;
    }
    let cfg = { let d = ctx.data.read().await; d.get::<BotData>().unwrap().config.clone() };
    if !cfg.ai_enabled || cfg.ai_api_key.trim().is_empty() {
        return;
    }

    let bot_id = ctx.cache.current_user().id;
    let mentioned = msg.mentions.iter().any(|u| u.id == bot_id);
    let in_chat_channel = cfg.ai_chat_channels.contains(&msg.channel_id.get());
    let trigger_mention = cfg.ai_mention_reply && mentioned;

    if !trigger_mention && !in_chat_channel {
        return;
    }

    // Build prompt: strip the bot mention.
    let mut prompt = msg.content.clone();
    prompt = prompt.replace(&format!("<@{bot_id}>"), "").replace(&format!("<@!{bot_id}>"), "").trim().to_string();
    if prompt.is_empty() && !in_chat_channel {
        return;
    }
    if prompt.is_empty() { prompt = "Hello!".to_string(); }

    // Don't double-respond to our own `$ask`/`$ai` commands.
    if prompt.starts_with('$') || prompt.starts_with('!') { return; }

    let _ = msg.channel_id.broadcast_typing(&ctx.http).await;
    match chat(&cfg, &prompt, &[]).await {
        Ok(reply) => {
            for chunk in chunk_message(&reply, 1900) {
                let _ = msg.reply(&ctx.http, chunk).await;
            }
        }
        Err(e) => { let _ = msg.reply(&ctx.http, format!("❌ AI error: {}", redact(&e.to_string()))).await; }
    }
}
