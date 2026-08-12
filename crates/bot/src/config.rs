//! Bot configuration read from the environment, plus the access allowlist.
//!
//! Env:
//!   * `TELOXIDE_TOKEN`   — bot token from @BotFather (required)
//!   * `DATABASE_URL`     — Postgres URL; unset -> in-memory (dev)
//!   * `ALLOWED_USER_IDS` — comma-separated Telegram user ids allowed to use
//!                          the bot. If unset/empty, the bot refuses everyone
//!                          (fail-closed) so your data can't be queried by
//!                          strangers who find the bot.

/// Parsed allowlist of Telegram user ids.
#[derive(Debug, Clone, Default)]
pub struct Allowlist {
    ids: Vec<i64>,
}

impl Allowlist {
    /// Parse from a comma/space-separated string. Non-numeric tokens are
    /// ignored. Empty input yields an empty (deny-all) list.
    pub fn parse(raw: &str) -> Self {
        let ids = raw
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter_map(|t| t.trim().parse::<i64>().ok())
            .collect();
        Allowlist { ids }
    }

    /// True if this user id may use the bot.
    pub fn allows(&self, user_id: i64) -> bool {
        self.ids.contains(&user_id)
    }

    /// Whether the list is empty (deny-all).
    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }

    pub fn len(&self) -> usize {
        self.ids.len()
    }
}

#[cfg(test)]
mod tests {
    use super::Allowlist;

    #[test]
    fn parses_and_matches() {
        let a = Allowlist::parse("111, 222 333");
        assert_eq!(a.len(), 3);
        assert!(a.allows(111));
        assert!(a.allows(333));
        assert!(!a.allows(444));
    }

    #[test]
    fn empty_denies_all() {
        let a = Allowlist::parse("   ");
        assert!(a.is_empty());
        assert!(!a.allows(111));
    }

    #[test]
    fn ignores_garbage() {
        let a = Allowlist::parse("111, abc, ,222");
        assert_eq!(a.len(), 2);
    }
}
