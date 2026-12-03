# Themis — Multipurpose Discord Moderation Bot (Rust)

Production bot is the **Rust (serenity + sqlx/SQLite)** app in `src/`. Command prefix is **`$`**. (A legacy Python/discord.py bot also lives in `legacy/main.py` + `legacy/cogs/`, and local RPC utility in `scripts/presence.py`.)

## Features
| Area | What it does |
|-----|-------------|
| 🍯 Honeypot | Softban anyone who posts in the trap channel, wipes 24hr messages server-wide (admins/bots immune) |
| 🚫 Antispam | Rate-limit spam → auto timeout, **invite-link blocking (admins/mods/immune roles exempt)**, raid detection → lockdown |
| 🛑 Word filter | Auto-delete messages containing banned words/phrases (`$filter`) |
| ⚠️ Warns | Persistent warn system with auto-escalation (mute → kick → ban) |
| 🔨 Mod Commands | `$ban $kick $softban $mute $unmute $purge $slowmode $unban $raidoff` (admins always allowed) |
| 🎉 Leveling (MEE6-style) | XP per message, level-up announcements, **level roles**, `$rank`, `$leaderboard` |
| ✨ Custom commands | `$custom add <name> <response>`, then `$name` |
| 📣 Polls | `$poll "Question" a | b | c` |
| ⏰ Reminders | `$remind 10m <message>` |
| 🗑️ Snipe | `$snipe` shows the last deleted message in a channel |
| 👋 Welcome / 👋 Goodbye | Templates `{user}` `{server}` `{member_count}`, **permanently cached welcome image** (`/welcome`, `$welcome`) |
| 🎭 Reaction roles | `$rr add/remove` |
| 🔔 YouTube | New-upload notifications (`$youtube`, `/youtube`) |
| 📋 Logging | Join/leave/edit/delete (incl. bulk + admin deletes, content cached)/ban logs; `$snipe` |
| 🔒 Lock/unlock, embeds, utility | `$lock $unlock $embed $userinfo $serverinfo $avatar $roleinfo` |
| 👋 Autorole | Auto-assign a role to new members |
| 🤖 AI chat | `$ask <prompt>`, **replies when you @mention the bot**, optional always-on channels. OpenAI-compatible. |

## AI feature
Set `OPENAI_API_KEY` (or `AI_API_KEY`). Works with any OpenAI-compatible endpoint:
```
AI_ENABLED=true
OPENAI_API_KEY=...
AI_BASE_URL=https://api.openai.com/v1
AI_MODEL=gpt-4o-mini
AI_MENTION_REPLY=true            # reply when @mentioned
AI_CHAT_CHANNELS=123,456         # optional always-on chat channels
AI_SYSTEM_PROMPT=You are a helpful Discord assistant.
```
`$ask what is the capital of France?` — or just `@Themis hello!`. The bot never claims to be human.

## Setup (Docker / Render)
Required env: `DISCORD_TOKEN`, `GUILD_ID`, `MOD_LOG_CHANNEL_ID`.
Privileged intents: **MESSAGE CONTENT** + **SERVER MEMBERS**. Permissions: Administrator (or Ban/Kick/Manage Roles/Manage Messages/Read History).
`DB_PATH=/data/modbot.db` with a persistent disk. `PORT` for `/health`.

## Commands (prefix `$`, admins always count as mods)
| Command | Description |
|---------|-------------|
| `$ban @user [reason]` | Ban a member |
| `$kick @user [reason]` | Kick a member |
| `$softban @user [reason]` | Softban (ban+unban, wipes 24hr messages) |
| `$mute @user [minutes] [reason]` | Timeout (default 60min) |
| `$unmute @user` | Remove timeout |
| `$purge [1-100] [@user]` | Purge messages |
| `$slowmode [seconds]` | Slowmode (0 disables) |
| `$unban [user_id]` | Unban |
| `$raidoff` | Disable raid mode |
| `$warn @user [reason]` / `$warns @user` / `$unwarn [id]` / `$clearwarns @user` | Warns + escalation |
| `$rank [@user]` / `$leaderboard` / `$levelrole add <lvl> @role` / `$levels on\|off\|status` | Leveling |
| `$custom add <name> <resp>` / `$custom remove <name>` / `$custom list` | Custom commands |
| `$filter add <word>` / `$filter remove <word>` / `$filter list` | Word filter |
| `$poll ...` / `$remind <10m\|1h\|1d> <msg>` / `$snipe` | Polls / reminders / snipe |
| `$ask <prompt>` / `@bot <msg>` | AI chat |
| `$welcome ...` / `/welcome` / `$welcometest` | Welcome config (channel/text/image/toggle/status) |
| `$goodbye ...` / `$goodbyetest` | Goodbye config |
| `$rr add\|remove ...` | Reaction roles |
| `$youtube add\|remove\|list\|test ...` / `/youtube` | YouTube notifications |
| `$lock` / `$unlock` / `$embed ...` / `$userinfo` / `$serverinfo` / `$avatar` / `$roleinfo` | Utility |
| `$help` | List commands |

## Hosting (Render + UptimeRobot)
1. Push to GitHub → Web Service (Docker) → set env vars
2. Add UptimeRobot → `https://your-render-url/health` every 5 mins
