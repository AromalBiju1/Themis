use std::env;
use serenity::all::*;

/// Loaded once at startup from environment variables / .env
#[derive(Debug, Clone)]
pub struct Config {
    pub discord_token:     String,
    pub guild_id:          u64,
    pub mod_log_channel:   u64,
    pub immune_role_ids:   Vec<u64>,
    pub mod_role_ids:      Vec<u64>,

    // Honeypot
    pub honeypot_channel:  u64,

    // Antispam
    pub spam_msg_limit:    usize,
    pub spam_window_secs:  u64,
    pub anti_invite:       bool,
    pub raid_join_limit:   usize,
    pub raid_window_secs:  u64,

    // Warns
    pub warn_mute_at:      u32,
    pub warn_kick_at:      u32,
    pub warn_ban_at:       u32,
    pub mute_role_id:      u64,

    // Autorole
    pub autorole_id:       u64,

    // AI chat (OpenAI-compatible)
    pub ai_enabled:        bool,
    pub ai_api_key:        String,
    pub ai_base_url:       String,
    pub ai_model:          String,
    pub ai_system_prompt:  String,
    pub ai_max_tokens:     u32,
    pub ai_mention_reply:  bool,
    pub ai_chat_channels:  Vec<u64>,

    // DB
    pub db_path:           String,
}

impl Config {
    pub fn load() -> anyhow::Result<Self> {
        dotenvy::dotenv().ok();

        Ok(Self {
            discord_token:    require("DISCORD_TOKEN")?,
            guild_id:         parse_int("GUILD_ID", 0),
            mod_log_channel:  parse_int("MOD_LOG_CHANNEL_ID", 0),
            immune_role_ids:  parse_set("IMMUNE_ROLE_IDS"),
            mod_role_ids:     parse_set("MOD_ROLE_IDS"),

            honeypot_channel: parse_int("HONEYPOT_CHANNEL_ID", 0),

            spam_msg_limit:   parse_int("SPAM_MSG_LIMIT", 5)   as usize,
            spam_window_secs: parse_int("SPAM_WINDOW_SECS", 5),
            anti_invite:      parse_bool("ANTI_INVITE", true),
            raid_join_limit:  parse_int("RAID_JOIN_LIMIT", 10) as usize,
            raid_window_secs: parse_int("RAID_WINDOW_SECS", 10),

            warn_mute_at:     parse_int("WARN_MUTE_AT", 3)     as u32,
            warn_kick_at:     parse_int("WARN_KICK_AT", 5)     as u32,
            warn_ban_at:      parse_int("WARN_BAN_AT", 7)      as u32,
            mute_role_id:     parse_int("MUTE_ROLE_ID", 0),

            autorole_id:      parse_int("AUTOROLE_ID", 0),

            ai_enabled:       parse_bool("AI_ENABLED", true),
            ai_api_key:       env::var("OPENAI_API_KEY").ok().filter(|s| !s.trim().is_empty())
                                .or_else(|| env::var("AI_API_KEY").ok().filter(|s| !s.trim().is_empty()))
                                .unwrap_or_default(),
            ai_base_url:      env::var("AI_BASE_URL").unwrap_or_else(|_| "https://api.openai.com/v1".to_string()),
            ai_model:         env::var("AI_MODEL").unwrap_or_else(|_| "gpt-4o-mini".to_string()),
            ai_system_prompt: env::var("AI_SYSTEM_PROMPT").unwrap_or_else(|_| "You are a friendly, helpful AI assistant chatting inside a Discord server. Keep replies concise and conversational. Never claim to be human.".to_string()),
            ai_max_tokens:    parse_int("AI_MAX_TOKENS", 800) as u32,
            ai_mention_reply: parse_bool("AI_MENTION_REPLY", true),
            ai_chat_channels: parse_set("AI_CHAT_CHANNELS"),

            db_path:          env::var("DB_PATH").unwrap_or_else(|_| "/data/modbot.db".to_string()),
        })
    }

    pub fn is_immune(&self, member: &Member) -> bool {
        if member.user.bot {
            return true;
        }
        // `member.permissions` is frequently `None` on cached members, so also
        // honour any explicitly-supplied permissions. Guild-level admin checks
        // that need role resolution are done by callers that have the guild.
        if member.permissions.map(|p| p.administrator()).unwrap_or(false) {
            return true;
        }
        member.roles.iter().any(|r| self.immune_role_ids.contains(&r.get()))
    }

    pub fn is_immune_partial(&self, author: &User, member: Option<&PartialMember>) -> bool {
        if author.bot {
            return true;
        }
        if let Some(m) = member {
            if m.permissions.map(|p| p.administrator()).unwrap_or(false) {
                return true;
            }
            if m.roles.iter().any(|r| self.immune_role_ids.contains(&r.get())) {
                return true;
            }
        }
        false
    }

    pub fn is_mod(&self, member: &Member) -> bool {
        if member.permissions.map(|p| p.administrator()).unwrap_or(false) {
            return true;
        }
        member.roles.iter().any(|r| self.mod_role_ids.contains(&r.get()))
    }

    pub fn is_mod_partial(&self, member: Option<&PartialMember>) -> bool {
        if let Some(m) = member {
            if m.permissions.map(|p| p.administrator()).unwrap_or(false) {
                return true;
            }
            if m.roles.iter().any(|r| self.mod_role_ids.contains(&r.get())) {
                return true;
            }
        }
        false
    }

    /// Admin check that resolves roles against a cached guild.
    ///
    /// serenity never populates `member.permissions` from gateway cache events,
    /// so `member.permissions.administrator()` is always false on cached
    /// members. Compute effective permissions from the guild's roles instead.
    pub fn member_is_admin(&self, guild: &Guild, member: &Member) -> bool {
        if guild.owner_id == member.user.id {
            return true;
        }
        if member.permissions.map(|p| p.administrator()).unwrap_or(false) {
            return true;
        }
        guild.member_permissions(member).administrator()
    }

    pub fn partial_is_admin(&self, guild: &Guild, user_id: UserId, member: &PartialMember) -> bool {
        if guild.owner_id == user_id {
            return true;
        }
        if member.permissions.map(|p| p.administrator()).unwrap_or(false) {
            return true;
        }
        guild.partial_member_permissions(user_id, member).administrator()
    }

    pub fn member_is_immune(&self, guild: &Guild, member: &Member) -> bool {
        self.is_immune(member) || self.member_is_admin(guild, member)
    }

    pub fn member_is_mod(&self, guild: &Guild, member: &Member) -> bool {
        self.is_mod(member) || self.member_is_admin(guild, member)
    }
}

fn require(key: &str) -> anyhow::Result<String> {
    env::var(key).map_err(|_| anyhow::anyhow!("Missing required env var: {}", key))
}

fn parse_int<T: std::str::FromStr + Default>(key: &str, default: T) -> T {
    env::var(key)
        .ok()
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(default)
}

fn parse_bool(key: &str, default: bool) -> bool {
    env::var(key)
        .map(|v| matches!(v.to_lowercase().trim(), "1" | "true" | "yes"))
        .unwrap_or(default)
}

fn parse_set(key: &str) -> Vec<u64> {
    env::var(key)
        .unwrap_or_default()
        .split(',')
        .filter_map(|s| s.trim().parse::<u64>().ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serenity::all::{Guild, Member, Permissions, Role, RoleId, User, UserId};

    fn cfg() -> Config {
        Config {
            discord_token: String::new(), guild_id: 1, mod_log_channel: 0,
            immune_role_ids: vec![], mod_role_ids: vec![99], honeypot_channel: 0,
            spam_msg_limit: 5, spam_window_secs: 5, anti_invite: true,
            raid_join_limit: 10, raid_window_secs: 10,
            warn_mute_at: 3, warn_kick_at: 5, warn_ban_at: 7, mute_role_id: 0, autorole_id: 0,
            ai_enabled: true, ai_api_key: String::new(), ai_base_url: String::new(), ai_model: String::new(),
            ai_system_prompt: String::new(), ai_max_tokens: 0, ai_mention_reply: true, ai_chat_channels: vec![],
            db_path: String::new(),
        }
    }

    fn member_with_roles(id: u64, roles: Vec<RoleId>) -> Member {
        let mut m = Member::default();
        let mut u = User::default();
        u.id = UserId::new(id);
        m.user = u;
        m.roles = roles;
        m
    }

    #[test]
    fn admin_detected_without_cached_permissions() {
        // Admin via role even though member.permissions is None (serenity cache).
        let mut guild = Guild::default();
        guild.id = GuildId::new(1);
        guild.owner_id = UserId::new(500);
        let mut admin_role = Role::default();
        admin_role.id = RoleId::new(42);
        admin_role.permissions = Permissions::ADMINISTRATOR;
        guild.roles.insert(RoleId::new(42), admin_role);

        let admin = member_with_roles(7, vec![RoleId::new(42)]);
        assert!(admin.permissions.is_none());
        assert!(cfg().member_is_admin(&guild, &admin), "admin role should be detected");
        assert!(cfg().member_is_immune(&guild, &admin));
        assert!(cfg().member_is_mod(&guild, &admin));

        let owner = member_with_roles(500, vec![]);
        assert!(cfg().member_is_admin(&guild, &owner), "guild owner is admin");

        let regular = member_with_roles(8, vec![]);
        assert!(!cfg().member_is_admin(&guild, &regular));
        assert!(!cfg().member_is_mod(&guild, &regular));
    }

    #[test]
    fn mod_role_detected() {
        let mut guild = Guild::default();
        guild.id = GuildId::new(1);
        guild.owner_id = UserId::new(500);
        let m = member_with_roles(7, vec![RoleId::new(99)]);
        assert!(cfg().member_is_mod(&guild, &m));
        assert!(!cfg().member_is_admin(&guild, &m));
    }
}
