use serenity::{
    all::*,
    framework::standard::{macros::{command, group}, Args, CommandResult},
};
use crate::{BotData, db, utils::check_user_mod, handlers::welcome::send_welcome_embed};

#[group]
#[commands(welcome, welcometest)]
pub struct WelcomeCmds;

#[command]
#[description = "Configure welcome settings: $welcome channel #ch | text <msg> | image <url> | toggle | status"]
pub async fn welcome(ctx: &Context, msg: &Message, mut args: Args) -> CommandResult {
    let (cfg, pool) = {
        let data = ctx.data.read().await;
        let bot_data = data.get::<BotData>().unwrap();
        (bot_data.config.clone(), bot_data.db.clone())
    };

    if !check_user_mod(ctx, msg, &cfg).await {
        msg.reply(&ctx.http, "❌ No permission.").await?;
        return Ok(());
    }

    let guild_id = match msg.guild_id {
        Some(g) => g,
        None => return Ok(()),
    };

    let mut sub = args.single::<String>().unwrap_or_default().to_lowercase();
    if sub == "set" {
        sub = args.single::<String>().unwrap_or_default().to_lowercase();
    }
    let pool = &pool;

    match sub.as_str() {
        "channel" | "ch" | "set_channel" | "setchannel" => {
            if let Some(ch_id) = crate::utils::parse_channel_from_args(ctx, guild_id, &mut args).await {
                db::set_welcome_channel(pool, guild_id.get() as i64, ch_id.get() as i64).await?;
                msg.reply(&ctx.http, format!("✅ Welcome channel set to <#{}>.", ch_id)).await?;
            } else {
                msg.reply(&ctx.http, "❌ Please specify a valid channel (e.g. `$welcome channel #welcome-channel` or `$welcome channel 123456789`).").await?;
            }
        }
        "text" | "msg" | "set_text" | "settext" => {
            let text = args.rest().trim();
            if text.is_empty() {
                msg.reply(&ctx.http, "❌ Please provide welcome text.").await?;
                return Ok(());
            }
            db::set_welcome_text(pool, guild_id.get() as i64, text).await?;
            msg.reply(&ctx.http, "✅ Welcome message text updated.").await?;
        }
        "image" | "img" | "set_image" | "setimage" => {
            let url = if let Some(att) = msg.attachments.first() {
                att.url.clone()
            } else {
                args.single::<String>().unwrap_or_default()
            };
            if url.is_empty() {
                msg.reply(&ctx.http, "❌ Please attach an image file or provide an image URL.").await?;
                return Ok(());
            }

            // Prefer a serenity attachment download (handles Discord CDN auth),
            // then fall back to authenticated URL fetch. Never cache error bodies.
            let mut image_bytes: Option<Vec<u8>> = None;
            if let Some(att) = msg.attachments.first() {
                image_bytes = att.download().await.ok().filter(|b| !b.is_empty());
            }
            if image_bytes.is_none() {
                image_bytes = crate::utils::fetch_image_bytes(&url, &cfg.discord_token).await;
            }

            // If the download failed we pass `None`, and `set_welcome_image`
            // keeps any previously cached bytes (it never wipes them).
            db::set_welcome_image(pool, guild_id.get() as i64, &url, image_bytes.as_deref()).await?;
            let cached = image_bytes.is_some();
            msg.reply(&ctx.http, format!(
                "✅ Welcome banner image updated{}.",
                if cached { " and permanently cached! (It will no longer expire)" } else { " (URL saved; couldn't cache bytes, it may expire)" }
            )).await?;
        }
        "toggle" => {
            let enabled = db::toggle_welcome(pool, guild_id.get() as i64).await?;
            let status = if enabled { "enabled" } else { "disabled" };
            msg.reply(&ctx.http, format!("✅ Welcome messages are now **{}**.", status)).await?;
        }
        "status" | "show" => {
            let config = db::get_welcome_config(pool, guild_id.get() as i64).await?;
            if let Some(c) = config {
                let status_str = if c.enabled { "Enabled" } else { "Disabled" };
                let ch_str = if c.channel_id > 0 { format!("<#{}>", c.channel_id) } else { "Not set".to_string() };
                let img_str = c.image_url.unwrap_or_else(|| "None".to_string());

                let embed = CreateEmbed::new()
                    .title("⚙️ Welcome Settings")
                    .color(Color::BLURPLE)
                    .field("Status", status_str, true)
                    .field("Channel", ch_str, true)
                    .field("Image Banner", img_str, false)
                    .field("Text Template", format!("```\n{}\n```", c.message), false);

                msg.channel_id.send_message(&ctx.http, CreateMessage::new().embed(embed)).await?;
            } else {
                msg.reply(&ctx.http, "⚠️ No welcome configuration set yet. Use `$welcome channel #ch` to start.").await?;
            }
        }
        _ => {
            msg.reply(
                &ctx.http,
                "ℹ️ Usage:\n• `$welcome channel #channel` - Set welcome channel\n• `$welcome text <message>` - Set welcome text\n• `$welcome image <url>` - Set banner image URL\n• `$welcome toggle` - Enable/Disable\n• `$welcome status` - View settings\n• `$welcometest` - Send preview",
            ).await?;
        }
    }

    Ok(())
}

#[command]
#[description = "Send a test welcome message embed in the configured channel."]
pub async fn welcometest(ctx: &Context, msg: &Message) -> CommandResult {
    let (cfg, pool) = {
        let data = ctx.data.read().await;
        let bot_data = data.get::<BotData>().unwrap();
        (bot_data.config.clone(), bot_data.db.clone())
    };

    if !check_user_mod(ctx, msg, &cfg).await {
        msg.reply(&ctx.http, "❌ No permission.").await?;
        return Ok(());
    }

    let guild_id = match msg.guild_id {
        Some(g) => g,
        None => return Ok(()),
    };

    let welcome_cfg = db::get_welcome_config(&pool, guild_id.get() as i64).await?;
    let welcome_cfg = match welcome_cfg {
        Some(c) => c,
        None => {
            msg.reply(&ctx.http, "❌ Welcome channel is not set yet. Use `$welcome channel #channel` first.").await?;
            return Ok(());
        }
    };

    let target_ch = if welcome_cfg.channel_id > 0 {
        ChannelId::new(welcome_cfg.channel_id as u64)
    } else {
        msg.channel_id
    };

    send_welcome_embed(ctx, guild_id, &msg.author, target_ch, &welcome_cfg).await;
    msg.reply(&ctx.http, format!("✅ Sent test welcome message to <#{}>.", target_ch)).await?;
    Ok(())
}

/// Handle Slash Command Interactions
pub async fn handle_interaction(ctx: &Context, interaction: Interaction) {
    let command = match interaction.as_command() {
        Some(cmd) => cmd,
        None => return,
    };

    // Snapshot config + db handle, then drop the lock before any await.
    let (cfg, pool) = {
        let data = ctx.data.read().await;
        let bot_data = data.get::<BotData>().unwrap();
        (bot_data.config.clone(), bot_data.db.clone())
    };

    let guild_id = match command.guild_id {
        Some(g) => g,
        None => return,
    };

    match command.data.name.as_str() {
        "welcometest" => {
            if !slash_is_mod(ctx, &command, &cfg).await { return; }
            let _ = command.defer_ephemeral(&ctx.http).await;
            let welcome_cfg = match db::get_welcome_config(&pool, guild_id.get() as i64).await {
                Ok(Some(c)) => c,
                _ => {
                    let _ = command.edit_response(&ctx.http, EditInteractionResponse::new().content("❌ Welcome settings not configured yet. Use `/welcome set_channel` first.")).await;
                    return;
                }
            };
            let target_ch = if welcome_cfg.channel_id > 0 { ChannelId::new(welcome_cfg.channel_id as u64) } else { command.channel_id };
            send_welcome_embed(ctx, guild_id, &command.user, target_ch, &welcome_cfg).await;
            let _ = command.edit_response(&ctx.http, EditInteractionResponse::new().content(format!("✅ Test welcome message sent to <#{}>!", target_ch))).await;
        }
        "welcome" => {
            if !slash_is_mod(ctx, &command, &cfg).await { return; }
            let options = &command.data.options;
            if let Some(sub) = options.first() {
                match sub.name.as_str() {
                    "set_channel" => {
                        let ch_id = sub.value.as_channel_id().or_else(|| {
                            // In Serenity 0.12, suboptions may be inside sub.options or ResolvedOption
                            None
                        });
                        let ch = if let CommandDataOptionValue::SubCommand(ref sub_opts) = sub.value {
                            sub_opts.iter().find_map(|o| match &o.value {
                                CommandDataOptionValue::Channel(c) => Some(*c),
                                _ => None,
                            })
                        } else {
                            ch_id
                        };

                        if let Some(c) = ch {
                            let _ = db::set_welcome_channel(&pool, guild_id.get() as i64, c.get() as i64).await;
                            respond_ephemeral(ctx, &command, &format!("✅ Welcome channel set to <#{}>.", c)).await;
                        } else {
                            respond_ephemeral(ctx, &command, "❌ Please select a valid channel.").await;
                        }
                    }
                    "set_text" => {
                        let msg_text = if let CommandDataOptionValue::SubCommand(ref sub_opts) = sub.value {
                            sub_opts.iter().find_map(|o| match &o.value {
                                CommandDataOptionValue::String(s) => Some(s.as_str()),
                                _ => None,
                            })
                        } else {
                            None
                        };

                        if let Some(text) = msg_text {
                            let _ = db::set_welcome_text(&pool, guild_id.get() as i64, text).await;
                            respond_ephemeral(ctx, &command, "✅ Welcome message text updated.").await;
                        } else {
                            respond_ephemeral(ctx, &command, "❌ Please provide welcome message text.").await;
                        }
                    }
                    "set_image" => {
                        // Defer first: downloading + caching can exceed Discord's 3s window.
                        let _ = command.defer_ephemeral(&ctx.http).await;

                        let mut img_url = None;
                        let mut attachment = None;
                        if let CommandDataOptionValue::SubCommand(ref sub_opts) = sub.value {
                            for o in sub_opts {
                                match &o.value {
                                    CommandDataOptionValue::Attachment(att_id) => {
                                        if let Some(att) = command.data.resolved.attachments.get(att_id) {
                                            img_url = Some(att.url.clone());
                                            attachment = Some(att.clone());
                                            break;
                                        }
                                    }
                                    CommandDataOptionValue::String(s) => {
                                        if img_url.is_none() {
                                            img_url = Some(s.clone());
                                        }
                                    }
                                    _ => {}
                                }
                            }
                        }

                        if let Some(url) = img_url {
                            // Prefer serenity attachment download; else authenticated fetch.
                            let mut image_bytes: Option<Vec<u8>> = None;
                            if let Some(att) = attachment.as_ref() {
                                image_bytes = att.download().await.ok().filter(|b| !b.is_empty());
                            }
                            if image_bytes.is_none() {
                                image_bytes = crate::utils::fetch_image_bytes(&url, &cfg.discord_token).await;
                            }

                            let _ = db::set_welcome_image(&pool, guild_id.get() as i64, &url, image_bytes.as_deref()).await;
                            let cached = image_bytes.is_some();
                            let _ = command.edit_response(&ctx.http, EditInteractionResponse::new().content(format!(
                                "✅ Welcome banner image updated{}.",
                                if cached { " and permanently cached! (It will no longer expire)" } else { " (URL saved; couldn't cache bytes, it may expire)" }
                            ))).await;
                        } else {
                            let _ = command.edit_response(&ctx.http, EditInteractionResponse::new().content("❌ Please upload an image file or provide an image URL.")).await;
                        }
                    }
                    "toggle" => {
                        let enabled = db::toggle_welcome(&pool, guild_id.get() as i64).await.unwrap_or(false);
                        let status = if enabled { "enabled" } else { "disabled" };
                        respond_ephemeral(ctx, &command, &format!("✅ Welcome messages are now **{}**.", status)).await;
                    }
                    "status" => {
                        if let Ok(Some(c)) = db::get_welcome_config(&pool, guild_id.get() as i64).await {
                            let embed = CreateEmbed::new()
                                .title("⚙️ Welcome Settings")
                                .color(Color::BLURPLE)
                                .field("Status", if c.enabled { "Enabled" } else { "Disabled" }, true)
                                .field("Channel", if c.channel_id > 0 { format!("<#{}>", c.channel_id) } else { "Not set".to_string() }, true)
                                .field("Image Banner", c.image_url.clone().unwrap_or_else(|| "None".to_string()), false)
                                .field("Cached Image", if c.image_data.is_some() { "Yes (never expires)" } else { "No" }, true)
                                .field("Text Template", format!("```\n{}\n```", c.message), false);

                            respond_ephemeral_embed(ctx, &command, embed).await;
                        } else {
                            respond_ephemeral(ctx, &command, "⚠️ No welcome settings configured.").await;
                        }
                    }
                    _ => {
                        respond_ephemeral(ctx, &command, "⚠️ Unknown welcome subcommand.").await;
                    }
                }
            }
        }
        _ => {}
    }
}

async fn slash_is_mod(ctx: &Context, command: &CommandInteraction, cfg: &crate::config::Config) -> bool {
    let Some(guild_id) = command.guild_id else { return false; };
    let member: Option<PartialMember> = command.member.as_deref().map(|m| PartialMember::from(m.clone()));
    if crate::utils::check_user_mod_parts(ctx, guild_id, command.user.id, member.as_ref(), cfg).await {
        return true;
    }
    let _ = command.create_response(&ctx.http, CreateInteractionResponse::Message(
        CreateInteractionResponseMessage::new().content("❌ No permission.").ephemeral(true)
    )).await;
    false
}

async fn respond_ephemeral(ctx: &Context, command: &CommandInteraction, content: &str) {
    let _ = command.create_response(&ctx.http, CreateInteractionResponse::Message(
        CreateInteractionResponseMessage::new().content(content).ephemeral(true)
    )).await;
}

async fn respond_ephemeral_embed(ctx: &Context, command: &CommandInteraction, embed: CreateEmbed) {
    let _ = command.create_response(&ctx.http, CreateInteractionResponse::Message(
        CreateInteractionResponseMessage::new().embed(embed).ephemeral(true)
    )).await;
}
