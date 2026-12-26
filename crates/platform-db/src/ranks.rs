//! Network ranks (`kr.meteus.common.rank.Rank`) and expiry-aware rank grants.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Network titles are granted administratively. They are independent of PvP skill tiers.
/// Legacy purchases remain readable as ordinary accounts but cannot be issued again.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rank {
    #[default]
    #[serde(
        alias = "DEFAULT",
        alias = "vip",
        alias = "VIP",
        alias = "mvp",
        alias = "MVP",
        alias = "diamond",
        alias = "DIAMOND",
        alias = "elite",
        alias = "ELITE",
        alias = "master",
        alias = "MASTER"
    )]
    Default,
    #[serde(alias = "YOUTUBER")]
    Youtuber,
    #[serde(alias = "MODERATOR")]
    Moderator,
    #[serde(alias = "ADMIN")]
    Admin,
    #[serde(alias = "OWNER")]
    Owner,
}

impl Rank {
    pub const ALL: [Rank; 5] = [
        Self::Default,
        Self::Youtuber,
        Self::Moderator,
        Self::Admin,
        Self::Owner,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Youtuber => "youtuber",
            Self::Moderator => "moderator",
            Self::Admin => "admin",
            Self::Owner => "owner",
        }
    }

    pub fn from_id(s: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|r| r.id().eq_ignore_ascii_case(s.trim()))
    }

    /// Historical rows are never interpreted as grants of elevated permissions.
    pub fn from_storage(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "vip" | "mvp" | "diamond" | "elite" | "master" => Some(Self::Default),
            _ => Self::from_id(s),
        }
    }

    pub fn parse_alias(s: &str) -> Option<Self> {
        let key = s
            .trim()
            .strip_prefix('@')
            .unwrap_or(s.trim())
            .to_ascii_lowercase();
        match key.as_str() {
            "none" | "reset" | "normal" | "user" | "일반" | "유저" | "해제" => Some(Self::Default),
            "yt" | "youtube" | "유튜버" | "유투버" | "크리에이터" => Some(Self::Youtuber),
            "mod" | "모더레이터" | "운영진" | "매니저" => Some(Self::Moderator),
            "관리자" | "어드민" => Some(Self::Admin),
            "오너" | "소유자" | "총괄" | "최고관리자" => Some(Self::Owner),
            _ => Self::from_id(&key),
        }
    }

    /// MiniMessage prefix shown before the player's name (empty for `Default`).
    pub fn prefix(self) -> &'static str {
        match self {
            Rank::Default => "",
            Rank::Youtuber => "<gradient:#FF1A1A:#FF7070><bold>YOUTUBER</bold></gradient>",
            Rank::Moderator => "<gradient:#33FF55:#B8FFC4><bold>MODERATOR</bold></gradient>",
            Rank::Admin => "<gradient:#3DB8FF:#D6F1FF><bold>ADMIN</bold></gradient>",
            Rank::Owner => "<gradient:#FFEB84:#FFB908><bold>OWNER</bold></gradient>",
        }
    }

    /// MiniMessage open tag for the player's name colour.
    pub fn name_color(self) -> &'static str {
        match self {
            Rank::Default => "<gray>",
            Rank::Youtuber => "<red>",
            Rank::Moderator => "<dark_green>",
            Rank::Admin | Rank::Owner => "<dark_red>",
        }
    }

    /// No network title can be purchased or confer a social quota.
    pub const fn purchasable(self) -> bool {
        false
    }

    pub const fn max_friends(self) -> usize {
        usize::MAX
    }

    pub const fn max_party_members(self) -> usize {
        usize::MAX
    }

    pub const fn shop_discount(self) -> i32 {
        0
    }

    pub const fn coin_multiplier(self) -> u32 {
        1
    }

    pub fn can_nickname(self) -> bool {
        self != Self::Default
    }

    pub fn can_rank_color(self) -> bool {
        self != Self::Default
    }

    pub fn can_fly(self) -> bool {
        self != Self::Default
    }

    pub fn precedence(self) -> u8 {
        (self as u8) * 10
    }

    pub fn is_at_least(self, other: Rank) -> bool {
        self.precedence() >= other.precedence()
    }

    pub fn is_staff(self) -> bool {
        self.is_at_least(Rank::Moderator)
    }

    /// Permission node name (`meteus.rank.<id>`), plus staff/admin nodes when applicable.
    pub fn permission_level(self) -> i32 {
        if self.is_at_least(Rank::Admin) {
            4
        } else if self.is_staff() {
            2
        } else {
            0
        }
    }
}

/// One persisted rank row from `player_rank`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RankGrant {
    pub rank: Rank,
    pub source: String,
    pub granted_by: Option<Uuid>,
    /// Unix epoch milliseconds when the grant expires (`None` = permanent).
    pub expires_at_ms: Option<i64>,
}

impl RankGrant {
    /// True at `now_ms` if permanent or expiry is strictly in the future.
    pub fn is_active(&self, now_ms: i64) -> bool {
        self.expires_at_ms.is_none_or(|exp| exp > now_ms)
    }
}

/// Resolves the highest currently active rank from a player's grants.
pub fn highest_active(grants: &[RankGrant], now_ms: i64) -> Rank {
    grants
        .iter()
        .filter(|g| g.is_active(now_ms))
        .map(|g| g.rank)
        .max()
        .unwrap_or(Rank::Default)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn administrative_titles_and_historical_grants_are_separate() {
        assert_eq!(Rank::ALL.map(Rank::permission_level), [0, 0, 2, 4, 4]);
        assert_eq!(Rank::parse_alias("@유튜버"), Some(Rank::Youtuber));
        assert!(!Rank::Youtuber.is_staff());
        assert!(Rank::Moderator.is_staff());
        for rank in Rank::ALL {
            assert!(!rank.purchasable());
            assert_eq!(
                (rank.max_friends(), rank.max_party_members()),
                (usize::MAX, usize::MAX)
            );
            assert_eq!(Rank::from_id(rank.id()), Some(rank));
        }
        for id in ["VIP", "MVP", "DIAMOND", "ELITE", "MASTER"] {
            assert_eq!(Rank::parse_alias(id), None);
            assert_eq!(Rank::from_storage(id), Some(Rank::Default));
            let grant: RankGrant = serde_json::from_value(serde_json::json!({
                "rank":id, "source":"legacy", "granted_by":null, "expires_at_ms":null
            }))
            .unwrap();
            assert_eq!(grant.rank, Rank::Default);
            let admin = RankGrant {
                rank: Rank::Admin,
                ..grant.clone()
            };
            assert_eq!(highest_active(&[grant, admin], 1), Rank::Admin);
        }
    }
}
