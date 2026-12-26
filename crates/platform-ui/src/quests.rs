//! Quest and challenge definitions (`content/quests.json`), Seoul-timezone daily/weekly
//! period key calculation, and progress tracking.

use crate::cosmetics::format_coins;
use crate::display::civil_from_days;
use crate::lang::Messages;
use mc_text::Component;
use mc_text::minimessage::Placeholder;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuestPeriod {
    Daily,
    Weekly,
    Game,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuestKind {
    Quest,
    Challenge,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuestRewards {
    #[serde(default)]
    pub coins: i64,
    #[serde(default)]
    pub bedwars_exp: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuestDef {
    pub id: String,
    pub game: String,
    pub kind: QuestKind,
    pub period: QuestPeriod,
    pub event: String,
    pub goal: i32,
    pub title: String,
    pub description: String,
    pub rewards: QuestRewards,
}

#[derive(Clone, Debug, Deserialize)]
struct RawQuests {
    #[serde(default = "default_zone")]
    zone: String,
    #[serde(default = "default_reset_day", rename = "weeklyResetDay")]
    weekly_reset_day: String,
    #[serde(default, rename = "dailyChallenges")]
    daily_challenges: i32,
    quests: Vec<QuestDef>,
}

fn default_zone() -> String {
    "Asia/Seoul".into()
}
fn default_reset_day() -> String {
    "FRIDAY".into()
}

#[derive(Clone, Debug)]
pub struct QuestCatalog {
    pub zone: String,
    pub weekly_reset_day: String,
    pub daily_challenges: i32,
    pub quests: Vec<QuestDef>,
}

impl QuestCatalog {
    pub fn load_file(path: &Path) -> Result<Self, String> {
        let src = std::fs::read_to_string(path).map_err(|e| format!("reading {}: {e}", path.display()))?;
        Self::from_json_str(&src)
    }

    pub fn from_json_str(src: &str) -> Result<Self, String> {
        let raw: RawQuests = serde_json::from_str(src).map_err(|e| format!("parsing quests json: {e}"))?;
        Ok(Self {
            zone: raw.zone,
            weekly_reset_day: raw.weekly_reset_day,
            daily_challenges: raw.daily_challenges,
            quests: raw.quests,
        })
    }

    pub fn by_id(&self, id: &str) -> Option<&QuestDef> {
        self.quests.iter().find(|q| q.id == id)
    }

    /// Computes the Asia/Seoul period key (`YYYY-MM-DD` for daily, `W:<friday_date>` for weekly,
    /// `game:<match_id>` for per-match challenges).
    pub fn period_key(&self, period: QuestPeriod, now_ms: i64, match_id: Option<&str>) -> String {
        let seoul_days = (now_ms.div_euclid(1000) + 9 * 3600).div_euclid(86_400);
        match period {
            QuestPeriod::Daily => {
                let (y, m, d) = civil_from_days(seoul_days);
                format!("{y:04}-{m:02}-{d:02}")
            }
            QuestPeriod::Weekly => {
                // 1970-01-01 was a Thursday -> day_of_week: 0=Thu, 1=Fri, ..., 6=Wed.
                let dow_thu0 = seoul_days.rem_euclid(7);
                let target_thu0 = match self.weekly_reset_day.to_ascii_uppercase().as_str() {
                    "THURSDAY" => 0,
                    "FRIDAY" => 1,
                    "SATURDAY" => 2,
                    "SUNDAY" => 3,
                    "MONDAY" => 4,
                    "TUESDAY" => 5,
                    "WEDNESDAY" => 6,
                    _ => 1,
                };
                let delta = (dow_thu0 - target_thu0).rem_euclid(7);
                let (y, m, d) = civil_from_days(seoul_days - delta);
                format!("W:{y:04}-{m:02}-{d:02}")
            }
            QuestPeriod::Game => format!("game:{}", match_id.unwrap_or("current")),
        }
    }

    /// Advances progress for all quests matching `event`; returns newly completed quest rewards.
    pub fn record_event<'a>(
        &'a self,
        progress: &mut HashMap<(String, String), (i32, bool)>,
        event: &str,
        delta: i32,
        now_ms: i64,
        match_id: Option<&str>,
    ) -> Vec<&'a QuestDef> {
        let mut completed = Vec::new();
        let daily_key = self.period_key(QuestPeriod::Daily, now_ms, match_id);
        let daily_cap_key = ("__daily_challenges".to_owned(), daily_key);
        for q in &self.quests {
            if q.event != event {
                continue;
            }
            // A limit of zero turns challenges off (`QuestRepository.challenge`).
            if q.kind == QuestKind::Challenge
                && progress.get(&daily_cap_key).map_or(0, |e| e.0) >= self.daily_challenges
            {
                continue;
            }
            let pkey = self.period_key(q.period, now_ms, match_id);
            let entry = progress.entry((q.id.clone(), pkey)).or_insert((0, false));
            if entry.1 {
                continue;
            }
            entry.0 = (entry.0 + delta).min(q.goal);
            if entry.0 >= q.goal {
                entry.1 = true;
                completed.push(q);
                if q.kind == QuestKind::Challenge {
                    let cap = progress.entry(daily_cap_key.clone()).or_insert((0, false));
                    cap.0 += 1;
                }
            }
        }
        completed
    }
}

/// `(quest, period) -> (progress, completed)` rows of one player.
type QuestProgress = HashMap<(String, String), (i32, bool)>;

/// Per-player progress on top of [`QuestCatalog`]: the in-memory authority of `Quests.java`
/// (`Quests.progress` / `Quests.games` / `Quests.dailyChallenges`). Progress is keyed by
/// `(quest, period)` exactly like the `quest_progress` table, and per-match challenges use the
/// `game:<match_id>` period so each game counts once.
#[derive(Debug, Default)]
pub struct QuestTracker {
    progress: HashMap<Uuid, QuestProgress>,
}

impl QuestTracker {
    /// Counts one game event and returns the quests and challenges this event completed.
    pub fn record(
        &mut self,
        catalog: &QuestCatalog,
        player: Uuid,
        event: &str,
        delta: i32,
        now_ms: i64,
        match_id: Option<&str>,
    ) -> Vec<QuestDef> {
        let map = self.progress.entry(player).or_default();
        // Rows of past days, weeks and matches are never read again.
        let current = [QuestPeriod::Daily, QuestPeriod::Weekly, QuestPeriod::Game]
            .map(|p| catalog.period_key(p, now_ms, match_id));
        map.retain(|(_, period), _| current.contains(period));
        catalog
            .record_event(map, event, delta, now_ms, match_id)
            .into_iter()
            .cloned()
            .collect()
    }

    /// The stored periods a player's progress is read for at login.
    pub fn stored_periods(catalog: &QuestCatalog, now_ms: i64) -> Vec<String> {
        [QuestPeriod::Daily, QuestPeriod::Weekly]
            .map(|p| catalog.period_key(p, now_ms, None))
            .to_vec()
    }

    /// Replaces the daily and weekly progress with `quest_progress` rows. The counts of a match
    /// the player is still in exist only here and stay.
    pub fn restore(&mut self, player: Uuid, rows: &[platform_db::progress::QuestRow]) {
        let map = self.progress.entry(player).or_default();
        map.retain(|(_, period), _| period.starts_with("game:"));
        for r in rows {
            let quest = match r.quest.as_str() {
                "challenges" => "__daily_challenges",
                other => other,
            };
            map.insert((quest.to_owned(), r.period.clone()), (r.progress, r.completed));
        }
        if map.is_empty() {
            self.progress.remove(&player);
        }
    }

    /// `(progress, completed)` of one quest in `period` (`Quests.open`).
    pub fn progress_of(&self, player: Uuid, quest_id: &str, period: &str) -> Option<(i32, bool)> {
        self.progress
            .get(&player)?
            .get(&(quest_id.to_owned(), period.to_owned()))
            .copied()
    }

    /// Challenges completed today (`Repository.challengesDone`), capped at `dailyChallenges`.
    pub fn challenges_done(&self, player: Uuid, catalog: &QuestCatalog, now_ms: i64) -> i32 {
        let key = catalog.period_key(QuestPeriod::Daily, now_ms, None);
        self.progress
            .get(&player)
            .and_then(|m| m.get(&("__daily_challenges".to_owned(), key)))
            .map_or(0, |e| e.0)
    }

    /// A game ended: its per-match challenge rows are no longer needed (`Quests.gameOver`).
    pub fn game_over(&mut self, player: Uuid, match_id: &str) {
        let suffix = format!("game:{match_id}");
        if let Some(map) = self.progress.get_mut(&player) {
            map.retain(|(quest, period), _| quest == "__daily_challenges" || period != &suffix);
        }
    }

    /// Forgets everything held for a player (quit).
    pub fn remove_player(&mut self, player: Uuid) {
        self.progress.remove(&player);
    }
}

/// `quest.period.<daily|weekly|game>` label.
pub fn period_label(quest: &QuestDef, messages: &Messages) -> Component {
    let key = match quest.period {
        QuestPeriod::Daily => "quest.period.daily",
        QuestPeriod::Weekly => "quest.period.weekly",
        QuestPeriod::Game => "quest.period.game",
    };
    messages.get(key, &[])
}

/// `quest.rewards` + `quest.reward.<type>` lines joined with `", "` (`Quests.rewardLine`).
pub fn reward_line(quest: &QuestDef, messages: &Messages) -> Component {
    let mut parts: Vec<Component> = Vec::new();
    if quest.rewards.coins > 0 {
        parts.push(messages.get(
            "quest.reward.coins",
            &[("amount", Placeholder::Text(format_coins(quest.rewards.coins)))],
        ));
    }
    if quest.rewards.bedwars_exp > 0 {
        parts.push(messages.get(
            "quest.reward.bedwars_exp",
            &[(
                "amount",
                Placeholder::Text(format_coins(quest.rewards.bedwars_exp)),
            )],
        ));
    }
    let mut list = Component::empty();
    for (i, part) in parts.into_iter().enumerate() {
        if i > 0 {
            list = list.append(Component::text(", "));
        }
        list = list.append(part);
    }
    messages.get("quest.rewards", &[("list", Placeholder::Component(list))])
}

/// `quest.entry.active` / `quest.entry.done` for one quest of the quest screen (`Quests.open`).
pub fn entry_text(quest: &QuestDef, progress: i32, completed: bool, messages: &Messages) -> Component {
    let rewards = reward_line(quest, messages);
    let period = period_label(quest, messages);
    let key = if completed {
        "quest.entry.done"
    } else {
        "quest.entry.active"
    };
    messages.get(
        key,
        &[
            ("title", Placeholder::Text(quest.title.clone())),
            ("description", Placeholder::Text(quest.description.clone())),
            ("progress", Placeholder::Text(progress.to_string())),
            ("goal", Placeholder::Text(quest.goal.to_string())),
            ("rewards", Placeholder::Component(rewards)),
            ("period", Placeholder::Component(period)),
        ],
    )
}

/// `quest.challenge` line of the challenge section (`Quests.open`).
pub fn challenge_text(quest: &QuestDef, messages: &Messages) -> Component {
    let rewards = reward_line(quest, messages);
    messages.get(
        "quest.challenge",
        &[
            ("title", Placeholder::Text(quest.title.clone())),
            ("description", Placeholder::Text(quest.description.clone())),
            ("rewards", Placeholder::Component(rewards)),
        ],
    )
}

/// `quest.challenges` header with today's remaining challenge count.
pub fn challenges_header(remaining: i32, messages: &Messages) -> Component {
    messages.get(
        "quest.challenges",
        &[("left", Placeholder::Text(remaining.max(0).to_string()))],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// 2026-10-16 12:00:00 Asia/Seoul (a Friday, inside the week starting that Friday).
    const NOW: i64 = 1_792_119_600_000;

    fn content_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../content")
    }

    fn catalog() -> QuestCatalog {
        QuestCatalog::from_json_str(
            r#"{
              "zone": "Asia/Seoul", "weeklyResetDay": "FRIDAY", "dailyChallenges": 2,
              "quests": [
                {"id":"daily_win","game":"bedwars","kind":"quest","period":"daily","event":"bedwars:win","goal":2,"title":"일일","description":"두 번 승리","rewards":{"coins":100}},
                {"id":"weekly_win","game":"bedwars","kind":"quest","period":"weekly","event":"bedwars:win","goal":4,"title":"주간","description":"네 번 승리","rewards":{"bedwars_exp":500}},
                {"id":"challenge_bed","game":"bedwars","kind":"challenge","period":"game","event":"bedwars:bed_break","goal":2,"title":"도전","description":"침대 둘","rewards":{"coins":50,"bedwars_exp":25}}
              ]}"#,
        )
        .expect("parse inline quests")
    }

    #[test]
    fn tracker_counts_daily_weekly_and_per_game_challenges() {
        let cat = catalog();
        let mut t = QuestTracker::default();
        let p = Uuid::from_u128(7);
        let daily = cat.period_key(QuestPeriod::Daily, NOW, None);
        let weekly = cat.period_key(QuestPeriod::Weekly, NOW, None);
        let game1 = "game:m1";

        assert!(t.record(&cat, p, "bedwars:win", 1, NOW, Some("m1")).is_empty());
        assert_eq!(t.progress_of(p, "daily_win", &daily), Some((1, false)));
        assert_eq!(t.progress_of(p, "weekly_win", &weekly), Some((1, false)));

        let done = t.record(&cat, p, "bedwars:win", 1, NOW, Some("m1"));
        assert_eq!(
            done.iter().map(|q| q.id.as_str()).collect::<Vec<_>>(),
            vec!["daily_win"]
        );

        // Daily completes exactly once per period (progress is capped at the goal).
        assert!(t.record(&cat, p, "bedwars:win", 1, NOW, Some("m1")).is_empty());
        assert_eq!(t.progress_of(p, "daily_win", &daily), Some((2, true)));

        // Weekly completes on the third win; the next day starts a new daily period.
        let next_day = NOW + 86_400_000;
        let done = t.record(&cat, p, "bedwars:win", 1, next_day, Some("m1"));
        assert_eq!(
            done.iter().map(|q| q.id.as_str()).collect::<Vec<_>>(),
            vec!["weekly_win"]
        );
        let next_daily = cat.period_key(QuestPeriod::Daily, next_day, None);
        assert_ne!(next_daily, daily);
        assert_eq!(t.progress_of(p, "daily_win", &next_daily), Some((1, false)));

        // Challenges count inside one match, complete once per match and respect `dailyChallenges` (2).
        assert!(
            t.record(&cat, p, "bedwars:bed_break", 1, NOW, Some("m1"))
                .is_empty()
        );
        let done = t.record(&cat, p, "bedwars:bed_break", 1, NOW, Some("m1"));
        assert_eq!(done[0].id, "challenge_bed");
        assert_eq!(t.progress_of(p, "challenge_bed", game1), Some((2, true)));
        assert_eq!(t.challenges_done(p, &cat, NOW), 1);
        assert!(
            t.record(&cat, p, "bedwars:bed_break", 5, NOW, Some("m1"))
                .is_empty()
        );

        // `game_over` drops the match's challenge rows: the next match counts from zero.
        t.game_over(p, "m1");
        assert_eq!(t.progress_of(p, "challenge_bed", game1), None);
        assert_eq!(t.challenges_done(p, &cat, NOW), 1);
        let done = t.record(&cat, p, "bedwars:bed_break", 2, NOW, Some("m2"));
        assert_eq!(done[0].id, "challenge_bed");
        assert_eq!(t.challenges_done(p, &cat, NOW), 2);
        // The second completion reached the daily limit: a third match gets no challenge.
        assert!(
            t.record(&cat, p, "bedwars:bed_break", 2, NOW, Some("m3"))
                .is_empty()
        );
        assert_eq!(t.challenges_done(p, &cat, NOW), 2);

        t.remove_player(p);
        assert_eq!(t.progress_of(p, "daily_win", &daily), None);
    }

    #[test]
    fn quest_texts_use_the_content_messages() {
        let msgs = Messages::load_dir(&content_dir().join("lang")).expect("load lang");
        let cat = catalog();
        let daily = &cat.quests[0];
        let active = entry_text(daily, 1, false, &msgs).plain();
        assert!(active.contains("일일"), "{active}");
        assert!(active.contains("두 번 승리"), "{active}");
        assert!(active.contains("(1/2)"), "{active}");
        assert!(active.contains("100 코인"), "{active}");
        assert!(active.contains("매일 초기화"), "{active}");
        let done = entry_text(daily, 2, true, &msgs).plain();
        assert!(done.contains("(완료)"), "{done}");
        assert!(!done.contains("(2/2)"), "{done}");
        let challenge = &cat.quests[2];
        let line = challenge_text(challenge, &msgs).plain();
        assert!(line.contains("도전") && line.contains("침대 둘"), "{line}");
        assert!(
            line.contains("50 코인") && line.contains("25 배드워즈 경험치"),
            "{line}"
        );
        assert_eq!(
            reward_line(challenge, &msgs).plain(),
            "보상: 50 코인, 25 배드워즈 경험치"
        );
        let header = challenges_header(-1, &msgs).plain();
        assert!(header.contains("0"), "{header}");
        assert_eq!(period_label(challenge, &msgs).plain(), "한 게임 안에서");
    }
}
