//! Leaderboard definitions (`content/leaderboards.json`) and entry formatting.

use crate::cosmetics::{format_coins, sky_wars_level};
use crate::lang::Messages;
use crate::table::Row;
use mc_text::Component;
use mc_text::minimessage::Placeholder;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeaderboardDef {
    pub id: String,
    pub game: String,
    pub title: String,
    pub mode: String,
    #[serde(default)]
    pub stat: Option<String>,
    #[serde(default)]
    pub unit: String,
}

impl LeaderboardDef {
    /// Best course times, `mode = "parkour:<course>"` (lower is better, shown in seconds).
    pub fn is_parkour(&self) -> bool {
        self.mode.starts_with("parkour:")
    }

    /// The course id of a parkour time board.
    pub fn course(&self) -> &str {
        self.mode.strip_prefix("parkour:").unwrap_or("")
    }

    /// `stat == null && !parkour`: the rating board of `mode` (shown with tiers).
    pub fn is_rating(&self) -> bool {
        self.stat.is_none() && !self.is_parkour()
    }
}

/// `Tier.of(elo).label()` (platform/common `Tier`: LT5 below 1000, then a step every 200 up to
/// HT1 at 2600).
pub fn tier_label(elo: i32) -> String {
    let (color, name) = if elo >= 2600 {
        ("<dark_red>", "HT1")
    } else if elo >= 2400 {
        ("<red>", "LT1")
    } else if elo >= 2200 {
        ("<gold>", "HT2")
    } else if elo >= 2000 {
        ("<yellow>", "LT2")
    } else if elo >= 1800 {
        ("<dark_aqua>", "HT3")
    } else if elo >= 1600 {
        ("<aqua>", "LT3")
    } else if elo >= 1400 {
        ("<dark_green>", "HT4")
    } else if elo >= 1200 {
        ("<green>", "LT4")
    } else if elo >= 1000 {
        ("<white>", "HT5")
    } else {
        ("<gray>", "LT5")
    };
    format!("{color}<bold>{name}</bold>")
}

/// Parkour millisecond value rendered like `String.format("%d.%03d", value / 1000, value % 1000)`.
pub fn format_seconds_value(value: f64) -> String {
    let millis = value.round() as i64;
    format!("{}.{:03}", millis / 1000, millis.rem_euclid(1000))
}

#[derive(Clone, Debug, Deserialize)]
struct RawBoards {
    boards: Vec<LeaderboardDef>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LeaderboardRow {
    pub rank: usize,
    pub player_name: String,
    pub value: f64,
}

#[derive(Clone, Debug)]
pub struct LeaderboardRegistry {
    ordered: Vec<LeaderboardDef>,
    by_id: HashMap<String, usize>,
}

impl LeaderboardRegistry {
    pub fn load_file(path: &Path) -> Result<Self, String> {
        let src = std::fs::read_to_string(path).map_err(|e| format!("reading {}: {e}", path.display()))?;
        Self::from_json_str(&src)
    }

    pub fn from_json_str(src: &str) -> Result<Self, String> {
        let raw: RawBoards =
            serde_json::from_str(src).map_err(|e| format!("parsing leaderboards json: {e}"))?;
        let mut reg = Self {
            ordered: Vec::with_capacity(raw.boards.len()),
            by_id: HashMap::with_capacity(raw.boards.len()),
        };
        for b in raw.boards {
            reg.register(b);
        }
        Ok(reg)
    }

    pub fn register(&mut self, board: LeaderboardDef) {
        if let Some(&idx) = self.by_id.get(&board.id) {
            self.ordered[idx] = board;
        } else {
            let idx = self.ordered.len();
            self.by_id.insert(board.id.clone(), idx);
            self.ordered.push(board);
        }
    }

    pub fn ordered(&self) -> &[LeaderboardDef] {
        &self.ordered
    }

    pub fn get(&self, id: &str) -> Option<&LeaderboardDef> {
        self.by_id.get(id).map(|&i| &self.ordered[i])
    }

    pub fn by_game(&self, game: &str) -> Vec<&LeaderboardDef> {
        self.ordered.iter().filter(|b| b.game == game).collect()
    }

    /// Every board, the home game's boards first (`Leaderboards.ordered`).
    pub fn ordered_for(&self, home: &str) -> Vec<&LeaderboardDef> {
        let mut list: Vec<&LeaderboardDef> = self.ordered.iter().filter(|b| b.game == home).collect();
        list.extend(self.ordered.iter().filter(|b| b.game != home));
        list
    }

    /// One board row in the Java line format (`Leaderboards.line`):
    /// ` <colour><bold>1.</bold> <white>name</white> [TIER ]<yellow>value</yellow><gray>unit`.
    /// Parkour values are `%d.%03d` seconds, every other value uses `%,d` grouping.
    pub fn format_line(
        &self,
        board: &LeaderboardDef,
        row: &LeaderboardRow,
        messages: &Messages,
    ) -> Component {
        let color = match row.rank {
            1 => "<gold>",
            2 => "<white>",
            3 => "<#CD7F32>",
            _ => "<gray>",
        };
        let tier = if board.is_rating() {
            format!("{} ", tier_label(row.value.round() as i32))
        } else {
            String::new()
        };
        let value = if board.is_parkour() {
            format_seconds_value(row.value)
        } else {
            format_coins(row.value.round() as i64)
        };
        let unit = if board.is_parkour() {
            "초".to_owned()
        } else {
            board.unit.clone()
        };
        messages.parse(
            &format!(
                " {color}<bold><rank>.</bold> <white><name></white> {tier}<yellow><value></yellow><gray><unit>"
            ),
            &[
                ("rank", Placeholder::Text(row.rank.to_string())),
                ("name", Placeholder::Text(row.player_name.clone())),
                ("value", Placeholder::Text(value)),
                ("unit", Placeholder::Text(unit)),
            ],
        )
    }

    /// One board row for [`crate::table`], with the same value as [`Self::format_line`].
    pub fn table_row(&self, board: &LeaderboardDef, row: &LeaderboardRow, messages: &Messages) -> Row {
        let points = row.value.round() as i64;
        let out = Row::new(row.rank, &row.player_name);
        if board.is_parkour() {
            return out.value(messages, format!("{}초", format_seconds_value(row.value)));
        }
        if board.id == "skywars:xp" {
            return out.value(messages, format!("Lv.{}", sky_wars_level(points)));
        }
        let mut out = out.value(messages, format!("{}{}", format_coins(points), board.unit));
        if board.is_rating() {
            out.values
                .insert(0, messages.parse(&tier_label(points as i32), &[]));
        }
        out
    }

    pub fn format_row(&self, board: &LeaderboardDef, row: &LeaderboardRow, messages: &Messages) -> Component {
        let formatted_val = if row.value.fract().abs() < 1e-6 {
            format!("{}", row.value.round() as i64)
        } else {
            format!("{:.1}", row.value)
        };
        let suffix = if board.unit.is_empty() {
            formatted_val
        } else {
            format!("{formatted_val}{}", board.unit)
        };
        messages.parse(
            "<gold>#<rank></gold> <white><name></white> <dark_gray>-</dark_gray> <yellow><value></yellow>",
            &[
                ("rank", Placeholder::Text(row.rank.to_string())),
                ("name", Placeholder::Text(row.player_name.clone())),
                ("value", Placeholder::Text(suffix)),
            ],
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn messages() -> Messages {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../content/lang");
        Messages::load_dir(&dir).expect("load lang")
    }

    #[test]
    fn tiers_follow_the_java_thresholds() {
        assert_eq!(tier_label(0), "<gray><bold>LT5</bold>");
        assert_eq!(tier_label(999), "<gray><bold>LT5</bold>");
        assert_eq!(tier_label(1000), "<white><bold>HT5</bold>");
        assert_eq!(tier_label(1200), "<green><bold>LT4</bold>");
        assert_eq!(tier_label(1400), "<dark_green><bold>HT4</bold>");
        assert_eq!(tier_label(1600), "<aqua><bold>LT3</bold>");
        assert_eq!(tier_label(1800), "<dark_aqua><bold>HT3</bold>");
        assert_eq!(tier_label(2000), "<yellow><bold>LT2</bold>");
        assert_eq!(tier_label(2200), "<gold><bold>HT2</bold>");
        assert_eq!(tier_label(2400), "<red><bold>LT1</bold>");
        assert_eq!(tier_label(2599), "<red><bold>LT1</bold>");
        assert_eq!(tier_label(2600), "<dark_red><bold>HT1</bold>");
    }

    #[test]
    fn board_lines_and_home_order_match_java_formatting() {
        assert_eq!(format_seconds_value(0.0), "0.000");
        assert_eq!(format_seconds_value(9_000.0), "9.000");
        assert_eq!(format_seconds_value(61_234.0), "61.234");

        let msgs = messages();
        let reg = LeaderboardRegistry::from_json_str(
            r#"{"boards":[
                {"id":"pvp:sword","game":"pvp","title":"PvP SWORD","mode":"pvp:sword"},
                {"id":"pvp:kills","game":"pvp","title":"PvP 처치","mode":"pvp","stat":"kills","unit":"킬"},
                {"id":"parkour:hub","game":"parkour","title":"로비 파쿠르 기록","mode":"parkour:hub"}
            ]}"#,
        )
        .expect("parse boards");
        let rating = reg.get("pvp:sword").unwrap();
        let kills = reg.get("pvp:kills").unwrap();
        let parkour = reg.get("parkour:hub").unwrap();
        assert!(rating.is_rating());
        assert!(!kills.is_rating());
        assert!(parkour.is_parkour());
        assert_eq!(parkour.course(), "hub");

        // Rating row: ` 1. Steve HT4 1,500` (rank colour + tier label).
        let rating_line = reg
            .format_line(
                rating,
                &LeaderboardRow {
                    rank: 1,
                    player_name: "Steve".into(),
                    value: 1500.0,
                },
                &msgs,
            )
            .plain();
        assert_eq!(rating_line, " 1. Steve HT4 1,500");
        // Counter row: no tier, grouped value with the configured unit.
        let kills_line = reg
            .format_line(
                kills,
                &LeaderboardRow {
                    rank: 4,
                    player_name: "Alex".into(),
                    value: 12345.0,
                },
                &msgs,
            )
            .plain();
        assert_eq!(kills_line, " 4. Alex 12,345킬");
        // Parkour row: lower-is-better time in seconds with the `초` unit.
        let parkour_line = reg
            .format_line(
                parkour,
                &LeaderboardRow {
                    rank: 2,
                    player_name: "Steve".into(),
                    value: 61_234.0,
                },
                &msgs,
            )
            .plain();
        assert_eq!(parkour_line, " 2. Steve 61.234초");

        // Home game's boards come first, the rest keeps the registry order.
        let pvp_order: Vec<&str> = reg.ordered_for("pvp").iter().map(|b| b.id.as_str()).collect();
        assert_eq!(pvp_order, vec!["pvp:sword", "pvp:kills", "parkour:hub"]);
        let bedwars_order: Vec<&str> = reg.ordered_for("bedwars").iter().map(|b| b.id.as_str()).collect();
        assert_eq!(bedwars_order, vec!["pvp:sword", "pvp:kills", "parkour:hub"]);
        let parkour_order: Vec<&str> = reg.ordered_for("parkour").iter().map(|b| b.id.as_str()).collect();
        assert_eq!(parkour_order, vec!["parkour:hub", "pvp:sword", "pvp:kills"]);
    }
}
