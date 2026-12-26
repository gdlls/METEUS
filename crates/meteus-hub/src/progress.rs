//! In-memory authority for quests, parkour bests, stat counters, ratings and leaderboards.
//!
//! The Java network kept these in PostgreSQL and queried them asynchronously (`Quests`,
//! `ParkourRepository`, `StatsRepository`, `Leaderboards`). The v7 runtime has no synchronous
//! database read path, so the hub keeps the same rows in memory and queues the identical writes on
//! the platform [`platform_db::Writer`]. Functions that read the database in Java (offline
//! leaderboard rows, players who never joined this process) therefore only see data of this
//! process; that gap is reported as a known limitation.

use crate::HubService;
use mc_text::Component;
use platform_db::economy::{CoinChange, CounterOp, MatchRecord};
use platform_db::progress as db_progress;
use platform_ui::cosmetics::sky_wars_level;
use platform_ui::leaderboards::{LeaderboardDef, LeaderboardRegistry, LeaderboardRow};
use platform_ui::parkour::ParkourService;
use platform_ui::quests::{QuestCatalog, QuestDef, QuestKind, QuestPeriod, QuestTracker};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use uuid::Uuid;

/// `Elo.PLACEMENT_GAMES`: rating boards only list players who finished ten games.
const PLACEMENT_GAMES: i64 = 10;

/// `ParkourRepository.Result`: the best before this run and whether this run improved it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParkourSubmit {
    pub previous: Option<i64>,
    pub millis: i64,
    pub improved: bool,
}

/// `Endless.end`: the best score before the run and whether this run set a new one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EndlessOutcome {
    pub previous_best: i32,
    pub new_best: bool,
}

/// One line of the quest screen (`Quests.open`).
#[derive(Clone, Debug)]
pub enum QuestScreenEntry {
    Quest {
        quest: QuestDef,
        progress: i32,
        completed: bool,
    },
    ChallengesHeader {
        remaining: i32,
    },
    Challenge {
        quest: QuestDef,
    },
}

pub(crate) fn find_content_dir() -> PathBuf {
    if let Ok(p) = std::env::var("METEUS_CONTENT") {
        let pb = PathBuf::from(p);
        if pb.join("quests.json").exists() {
            return pb;
        }
    }
    let direct = PathBuf::from("content");
    if direct.join("quests.json").exists() {
        return direct;
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../content")
}

/// In-memory mirrors of `quest_progress`, `parkour_best`, `stat_counter`, `rating` and `bw_level`.
#[derive(Debug, Default)]
pub struct ProgressStore {
    pub quests: Option<QuestCatalog>,
    pub tracker: QuestTracker,
    pub leaderboards: Option<LeaderboardRegistry>,
    pub parkour: Option<ParkourService>,
    /// `(uuid, course) -> best millis`
    course_bests: HashMap<(Uuid, String), i64>,
    /// `(uuid, mode) -> elo`
    ratings: HashMap<(Uuid, String), i32>,
    /// `(uuid, mode) -> rated games` (`rating.games`; `Elo.PLACEMENT_GAMES` hides unplaced players)
    rating_games: HashMap<(Uuid, String), i64>,
    /// `(uuid, mode, stat) -> value`
    counters: HashMap<(Uuid, String, String), i64>,
    /// Best endless score seen on this process (`Endless.serverBest`).
    server_endless_best: i32,
    /// BedWars experience granted by quest rewards (`bw_level.xp`).
    bw_bonus_xp: HashMap<Uuid, i64>,
}

impl ProgressStore {
    /// Loads `quests.json`, `leaderboards.json` and `parkour.json` (plus the course/endless
    /// boards) from `content_dir`. Missing files degrade to an empty store.
    pub fn load(content_dir: &Path) -> Self {
        let mut store = Self::default();
        match QuestCatalog::load_file(&content_dir.join("quests.json")) {
            Ok(c) => store.quests = Some(c),
            Err(e) => tracing::warn!("quests.json not loaded: {e}"),
        }
        let mut reg = match LeaderboardRegistry::load_file(&content_dir.join("leaderboards.json")) {
            Ok(r) => Some(r),
            Err(e) => {
                tracing::warn!("leaderboards.json not loaded: {e}");
                None
            }
        };
        match ParkourService::load(content_dir) {
            Ok(p) => {
                if let Some(r) = &mut reg {
                    p.register_leaderboards(r);
                }
                store.parkour = Some(p);
            }
            Err(e) => tracing::warn!("parkour.json not loaded: {e}"),
        }
        store.leaderboards = reg;
        store
    }

    pub fn load_default() -> Self {
        Self::load(&find_content_dir())
    }

    fn apply_counter(&mut self, player: Uuid, mode: &str, stat: &str, op: CounterOp, value: i64) {
        let key = (player, mode.to_owned(), stat.to_owned());
        let current = self.counters.get(&key).copied();
        let next = match op {
            CounterOp::Add => current.unwrap_or(0).saturating_add(value),
            CounterOp::Max => current.map_or(value, |c| c.max(value)),
            CounterOp::Min => current.map_or(value, |c| c.min(value)),
            CounterOp::Set => value,
        };
        self.counters.insert(key, next);
    }

    fn counter(&self, player: Uuid, mode: &str, stat: &str) -> Option<i64> {
        self.counters
            .get(&(player, mode.to_owned(), stat.to_owned()))
            .copied()
    }

    /// Projects a finished match into ratings and counters (`StatsRepository.record`).
    pub fn apply_match(&mut self, record: &MatchRecord) {
        for p in &record.participants {
            if let Some(elo) = p.elo_after {
                self.ratings.insert((p.uuid, record.mode.clone()), elo);
                *self
                    .rating_games
                    .entry((p.uuid, record.mode.clone()))
                    .or_insert(0) += 1;
            }
            for (mode, stat, op, value) in &p.counters {
                self.apply_counter(p.uuid, mode, stat, *op, *value);
            }
        }
    }

    /// Raises a counter to the persisted value read at login. Keeps the larger one: a write of
    /// this process may still be queued.
    fn restore_counter(&mut self, player: Uuid, mode: &str, stat: &str, value: i64) {
        self.apply_counter(player, mode, stat, CounterOp::Max, value);
    }

    /// `rating.games`: whether the player finished the mode's placement games.
    fn placed(&self, player: Uuid, mode: &str) -> bool {
        self.rating_games
            .get(&(player, mode.to_owned()))
            .is_some_and(|&games| games >= PLACEMENT_GAMES)
    }

    /// Sorted entries of one board (`Leaderboards.top`): parkour times ascending, every other
    /// board descending. Ties fall back to the player id (the database ordered by name).
    fn sorted_entries(&self, board: &LeaderboardDef) -> Vec<(Uuid, i64)> {
        let mut out: Vec<(Uuid, i64)> = if board.is_parkour() {
            let course = board.course();
            self.course_bests
                .iter()
                .filter(|((_, c), _)| c == course)
                .map(|((u, _), &m)| (*u, m))
                .collect()
        } else if board.is_rating() {
            self.ratings
                .iter()
                .filter(|((u, mode), _)| mode == &board.mode && self.placed(*u, mode))
                .map(|((u, _), &elo)| (*u, i64::from(elo)))
                .collect()
        } else {
            let stat = board.stat.as_deref().unwrap_or("");
            self.counters
                .iter()
                .filter(|((_, mode, s), _)| mode == &board.mode && s == stat)
                .map(|((u, _, _), &v)| (*u, v))
                .collect()
        };
        if board.is_parkour() {
            out.sort_by(|a, b| a.1.cmp(&b.1).then(a.0.cmp(&b.0)));
        } else {
            out.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        }
        out
    }

    /// A player's `(value, 1-based place)` on a board (`StatsRepository.standing`).
    fn standing(&self, board: &LeaderboardDef, player: Uuid) -> Option<(i64, usize)> {
        if board.is_parkour() {
            let course = board.course();
            let value = *self.course_bests.get(&(player, course.to_owned()))?;
            let better = self
                .course_bests
                .iter()
                .filter(|entry| entry.0.1 == course && *entry.1 < value)
                .count();
            Some((value, 1 + better))
        } else if board.is_rating() {
            if !self.placed(player, &board.mode) {
                return None;
            }
            let value = i64::from(*self.ratings.get(&(player, board.mode.clone()))?);
            let better = self
                .ratings
                .iter()
                .filter(|entry| {
                    entry.0.1 == board.mode
                        && self.placed(entry.0.0, &entry.0.1)
                        && i64::from(*entry.1) > value
                })
                .count();
            Some((value, 1 + better))
        } else {
            let stat = board.stat.as_deref().unwrap_or("");
            let value = self.counter(player, &board.mode, stat)?;
            let better = self
                .counters
                .iter()
                .filter(|entry| entry.0.1 == board.mode && entry.0.2 == stat && *entry.1 > value)
                .count();
            Some((value, 1 + better))
        }
    }
}

impl HubService {
    /// Seeds the level experience loaded with the login profile (`Cosmetics.onProfile`).
    pub(crate) fn restore_game_xp(&mut self, player: Uuid, xp: &HashMap<String, i64>) {
        for (mode, &value) in xp {
            self.progress.restore_counter(player, mode, "xp", value);
        }
    }

    /// The player's level per game, for level-locked cosmetics.
    pub fn game_levels(&self, player: Uuid) -> HashMap<String, i32> {
        let xp = self.progress.counter(player, "skywars", "xp").unwrap_or(0);
        HashMap::from([("skywars".to_owned(), sky_wars_level(xp))])
    }

    fn display_name(&self, player: Uuid) -> String {
        self.profiles
            .get(&player)
            .map(|profile| profile.name.clone())
            .or_else(|| self.friends.known_name(player).map(str::to_owned))
            .unwrap_or_else(|| "알 수 없음".to_owned())
    }

    fn find_player_by_name(&self, name: &str) -> Option<Uuid> {
        let lower = name.to_ascii_lowercase();
        if let Some(&uuid) = self.snapshot.read().by_name_lower.get(&lower) {
            return Some(uuid);
        }
        self.profiles
            .iter()
            .find(|(_, profile)| profile.name.to_ascii_lowercase() == lower)
            .map(|(uuid, _)| *uuid)
    }

    /// One game event for a player (`Quests.progress`): plain quests are counted per period and
    /// complete once, per-game challenges are counted against the match and the daily limit.
    /// Returns the quests this event completed so the game can hand out its own reward types.
    pub fn quest_event(
        &mut self,
        player: Uuid,
        event: &str,
        amount: i32,
        match_id: &str,
        now_ms: i64,
    ) -> Vec<QuestDef> {
        let Some(catalog) = self.progress.quests.clone() else {
            return Vec::new();
        };
        let completed = self
            .progress
            .tracker
            .record(&catalog, player, event, amount, now_ms, Some(match_id));
        let db = self.db.clone();
        if let Some(db) = &db {
            // Progress alone is written for every quest of this event (capped by the statement).
            for quest in catalog
                .quests
                .iter()
                .filter(|q| q.event == event && q.kind == QuestKind::Quest)
            {
                let period = catalog.period_key(quest.period, now_ms, Some(match_id));
                db_progress::write_quest_progress(
                    db.writer(),
                    player,
                    &quest.id,
                    &period,
                    amount,
                    quest.goal,
                );
            }
        }
        let daily_key = catalog.period_key(QuestPeriod::Daily, now_ms, Some(match_id));
        for quest in &completed {
            if quest.kind == QuestKind::Challenge {
                if catalog.daily_challenges <= 0 {
                    continue;
                }
                if let Some(db) = &db {
                    db_progress::write_quest_challenge(
                        db.writer(),
                        player,
                        &daily_key,
                        catalog.daily_challenges,
                    );
                }
                if quest.rewards.coins > 0 {
                    self.apply_coin_change(CoinChange {
                        uuid: player,
                        delta: quest.rewards.coins,
                        reason: "challenge".into(),
                        reference: format!("{}:{match_id}", quest.id),
                    });
                }
            } else {
                let period = catalog.period_key(quest.period, now_ms, Some(match_id));
                if let Some(db) = &db {
                    db_progress::write_quest_completed(db.writer(), player, &quest.id, &period, quest.goal);
                }
                if quest.rewards.coins > 0 {
                    self.apply_coin_change(CoinChange {
                        uuid: player,
                        delta: quest.rewards.coins,
                        reason: "quest".into(),
                        reference: format!("{}:{period}", quest.id),
                    });
                }
            }
        }
        completed
    }

    /// The quest screen of a game (`Quests.open`): quests with progress, then the challenge
    /// header with today's remaining count, then the challenges.
    pub fn quest_screen(&self, player: Uuid, game: &str, now_ms: i64) -> Vec<QuestScreenEntry> {
        let Some(catalog) = self.progress.quests.as_ref() else {
            return Vec::new();
        };
        let list: Vec<&QuestDef> = catalog.quests.iter().filter(|q| q.game == game).collect();
        let mut entries = Vec::new();
        for quest in &list {
            if quest.kind == QuestKind::Challenge {
                continue;
            }
            let period = catalog.period_key(quest.period, now_ms, None);
            let (progress, completed) = self
                .progress
                .tracker
                .progress_of(player, &quest.id, &period)
                .unwrap_or((0, false));
            entries.push(QuestScreenEntry::Quest {
                quest: (*quest).clone(),
                progress,
                completed,
            });
        }
        let done = self.progress.tracker.challenges_done(player, catalog, now_ms);
        entries.push(QuestScreenEntry::ChallengesHeader {
            remaining: catalog.daily_challenges - done,
        });
        for quest in &list {
            if quest.kind != QuestKind::Challenge {
                continue;
            }
            entries.push(QuestScreenEntry::Challenge {
                quest: (*quest).clone(),
            });
        }
        entries
    }

    /// A player left (`Quests.onQuit`): drop their in-memory state.
    pub fn quest_forget(&mut self, player: Uuid) {
        self.progress.tracker.remove_player(player);
    }

    /// A game ended (`Quests.gameOver`): drop the per-match challenge counts.
    pub fn quest_game_over(&mut self, player: Uuid, match_id: &str) {
        self.progress.tracker.game_over(player, match_id);
    }

    /// `bedwars_exp` quest reward handler: adds BedWars experience (`bw_level.xp`).
    pub fn bedwars_add_xp(&mut self, player: Uuid, xp: i64) {
        if xp <= 0 {
            return;
        }
        *self.progress.bw_bonus_xp.entry(player).or_insert(0) += xp;
        if let Some(db) = self.db.clone() {
            db_progress::write_bw_level_xp(db.writer(), player, xp);
        }
    }

    /// Total BedWars quest experience granted to a player on this process.
    pub fn bedwars_bonus_xp(&self, player: Uuid) -> i64 {
        self.progress.bw_bonus_xp.get(&player).copied().unwrap_or(0)
    }

    /// Records a finished parkour course run (`ParkourRepository.submit`): the best time per
    /// course wins, a slower run leaves it untouched.
    pub fn parkour_submit(&mut self, player: Uuid, course: &str, millis: i64) -> ParkourSubmit {
        let millis = millis.max(1);
        let key = (player, course.to_owned());
        let previous = self.progress.course_bests.get(&key).copied();
        if previous.is_some_and(|best| best <= millis) {
            return ParkourSubmit {
                previous,
                millis,
                improved: false,
            };
        }
        self.progress.course_bests.insert(key, millis);
        if let Some(db) = self.db.clone() {
            let millis_i32 = i32::try_from(millis).unwrap_or(i32::MAX);
            db_progress::write_parkour_best(db.writer(), player, course, millis_i32);
        }
        ParkourSubmit {
            previous,
            millis,
            improved: true,
        }
    }

    /// A player's best time on a course, if any.
    pub fn parkour_best(&self, player: Uuid, course: &str) -> Option<i64> {
        self.progress
            .course_bests
            .get(&(player, course.to_owned()))
            .copied()
    }

    /// A player's best endless parkour score (`stats.counters(uuid, "parkour").endless`).
    pub fn endless_best(&self, player: Uuid) -> i32 {
        self.progress.counter(player, "parkour", "endless").unwrap_or(0) as i32
    }

    /// The highest endless score seen on this process (`Endless.serverBest`).
    pub fn endless_server_best(&self) -> i32 {
        self.progress.server_endless_best
    }

    /// Ends an endless parkour run (`Endless.end`): best score, per-area best and game count.
    pub fn endless_finish(&mut self, player: Uuid, area_id: &str, score: i32) -> EndlessOutcome {
        let previous_best = self.endless_best(player);
        let new_best = score > previous_best;
        if new_best {
            self.progress
                .apply_counter(player, "parkour", "endless", CounterOp::Max, i64::from(score));
            self.progress.server_endless_best = self.progress.server_endless_best.max(score);
        }
        if score > 0 {
            let area_stat = format!("endless:{area_id}");
            self.progress
                .apply_counter(player, "parkour", &area_stat, CounterOp::Max, i64::from(score));
            self.progress
                .apply_counter(player, "parkour", "endless_games", CounterOp::Add, 1);
            if let Some(db) = self.db.clone() {
                let writer = db.writer();
                db_progress::write_stat_counter(
                    writer,
                    player,
                    "parkour",
                    "endless",
                    CounterOp::Max,
                    i64::from(score),
                );
                db_progress::write_stat_counter(
                    writer,
                    player,
                    "parkour",
                    &area_stat,
                    CounterOp::Max,
                    i64::from(score),
                );
                db_progress::write_stat_counter(
                    writer,
                    player,
                    "parkour",
                    "endless_games",
                    CounterOp::Add,
                    1,
                );
            }
        }
        EndlessOutcome {
            previous_best,
            new_best,
        }
    }

    /// Every board, the home game's boards first (`Leaderboards.ordered`).
    pub fn leaderboard_ordered(&self, home: &str) -> Vec<LeaderboardDef> {
        self.progress
            .leaderboards
            .as_ref()
            .map(|r| r.ordered_for(home).into_iter().cloned().collect())
            .unwrap_or_default()
    }

    /// The boards of one game (`Leaderboards.boards(game)`).
    pub fn leaderboard_by_game(&self, game: &str) -> Vec<LeaderboardDef> {
        self.progress
            .leaderboards
            .as_ref()
            .map(|r| r.by_game(game).into_iter().cloned().collect())
            .unwrap_or_default()
    }

    /// Top `limit` rows of a board (`Leaderboards.top`, cached 60 s in Java).
    pub fn leaderboard_rows(&self, board: &LeaderboardDef, limit: usize) -> Vec<LeaderboardRow> {
        self.progress
            .sorted_entries(board)
            .into_iter()
            .take(limit)
            .enumerate()
            .map(|(i, (uuid, value))| LeaderboardRow {
                rank: i + 1,
                player_name: self.display_name(uuid),
                value: value as f64,
            })
            .collect()
    }

    /// One board row in the Java line format (`Leaderboards.line`).
    pub fn leaderboard_line(&self, board: &LeaderboardDef, row: &LeaderboardRow) -> Component {
        self.progress
            .leaderboards
            .as_ref()
            .map(|reg| reg.format_line(board, row, &self.messages))
            .unwrap_or_else(Component::empty)
    }

    /// Where a player stands on a board (`StatsRepository.standing`).
    pub fn leaderboard_standing(&self, board: &LeaderboardDef, player: Uuid) -> Option<LeaderboardRow> {
        let (value, place) = self.progress.standing(board, player)?;
        Some(LeaderboardRow {
            rank: place,
            player_name: self.display_name(player),
            value: value as f64,
        })
    }

    /// Searches a player's line on a board by name (case-insensitive, known players only).
    pub fn leaderboard_find(&self, board: &LeaderboardDef, name: &str) -> Option<LeaderboardRow> {
        let player = self.find_player_by_name(name)?;
        self.leaderboard_standing(board, player)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use platform_db::economy::{MatchParticipant, MatchRecord};
    use platform_db::profiles::PlayerProfile;

    /// 2026-10-16 12:00:00 Asia/Seoul.
    const NOW: i64 = 1_792_119_600_000;

    fn content_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../content")
    }

    fn test_hub(players: &[(Uuid, &str)]) -> HubService {
        let msgs = std::sync::Arc::new(
            platform_ui::lang::Messages::load_dir(&content_dir().join("lang")).expect("load lang"),
        );
        let mut hub = HubService::new(msgs);
        let mut store = ProgressStore::load(&content_dir());
        if let Some(cat) = store.quests.as_mut() {
            // Keep the daily challenge limit small so the limit path is exercised.
            cat.daily_challenges = 2;
        }
        hub.progress = store;
        for &(uuid, name) in players {
            hub.cache_profile(PlayerProfile::new(uuid, name));
        }
        hub
    }

    #[test]
    fn quest_events_complete_quests_pay_coins_and_limit_challenges() {
        let p1 = Uuid::from_u128(11);
        let mut hub = test_hub(&[(p1, "Alice")]);

        // First win: daily first win (bedwars exp only) and weekly weekly win (5000 coins).
        let done = hub.quest_event(p1, "bedwars:win", 1, "m1", NOW);
        let ids: Vec<&str> = done.iter().map(|q| q.id.as_str()).collect();
        assert!(ids.contains(&"bw_first_win"), "{ids:?}");
        assert!(ids.contains(&"bw_sleep_tight"), "{ids:?}");
        assert_eq!(hub.profile(p1).unwrap().coins, 5000);
        for q in &done {
            hub.bedwars_add_xp(p1, q.rewards.bedwars_exp);
        }
        assert_eq!(hub.bedwars_bonus_xp(p1), 250 + 5000);

        // Quests complete once per period.
        assert!(hub.quest_event(p1, "bedwars:win", 1, "m1", NOW).is_empty());
        assert_eq!(hub.profile(p1).unwrap().coins, 5000);

        // Bed breaks: first counts towards the weekly quest and the per-game challenge.
        assert!(hub.quest_event(p1, "bedwars:bed_break", 1, "m1", NOW).is_empty());
        let done = hub.quest_event(p1, "bedwars:bed_break", 1, "m1", NOW);
        let ids: Vec<&str> = done.iter().map(|q| q.id.as_str()).collect();
        assert!(ids.contains(&"bw_bed_removal"), "{ids:?}");
        assert!(ids.contains(&"bw_offensive"), "{ids:?}");
        // 5000 (weekly quest coins) + 100 (challenge coins).
        assert_eq!(hub.profile(p1).unwrap().coins, 5000 + 5000 + 100);
        assert!(hub.quest_event(p1, "bedwars:bed_break", 2, "m1", NOW).is_empty());

        // The same challenge completes again in a new match (second and last of the daily limit).
        hub.quest_game_over(p1, "m1");
        let done = hub.quest_event(p1, "bedwars:bed_break", 2, "m2", NOW);
        assert_eq!(
            done.iter().map(|q| q.id.as_str()).collect::<Vec<_>>(),
            vec!["bw_offensive"]
        );
        assert_eq!(hub.profile(p1).unwrap().coins, 5000 + 5000 + 100 + 100);

        // The daily challenge limit (2) stops a third completion.
        hub.quest_game_over(p1, "m2");
        assert!(hub.quest_event(p1, "bedwars:bed_break", 2, "m3", NOW).is_empty());
        assert_eq!(hub.profile(p1).unwrap().coins, 5000 + 5000 + 100 + 100);

        // Quest screen: 7 quests, the challenge header, then 4 challenges.
        let screen = hub.quest_screen(p1, "bedwars", NOW);
        assert_eq!(screen.len(), 7 + 1 + 4);
        assert!(matches!(
            screen[7],
            QuestScreenEntry::ChallengesHeader { remaining: 0 }
        ));
        match &screen[0] {
            QuestScreenEntry::Quest {
                quest,
                progress,
                completed,
            } => {
                assert_eq!(quest.id, "bw_first_win");
                assert_eq!((*progress, *completed), (1, true));
            }
            other => panic!("expected quest first, got {other:?}"),
        }
        assert!(matches!(screen[11], QuestScreenEntry::Challenge { .. }));

        // Quitting drops the tracked progress (the daily screen starts over).
        hub.quest_forget(p1);
        let screen = hub.quest_screen(p1, "bedwars", NOW);
        match &screen[0] {
            QuestScreenEntry::Quest {
                progress, completed, ..
            } => assert_eq!((*progress, *completed), (0, false)),
            other => panic!("expected quest first, got {other:?}"),
        }
        assert!(matches!(
            screen[7],
            QuestScreenEntry::ChallengesHeader { remaining: 2 }
        ));
    }

    #[test]
    fn parkour_and_endless_records_feed_the_boards() {
        let p1 = Uuid::from_u128(21);
        let p2 = Uuid::from_u128(22);
        let mut hub = test_hub(&[(p1, "Alice"), (p2, "Bob")]);

        // Parkour best time: only a faster run improves it.
        let first = hub.parkour_submit(p1, "hub", 12_345);
        assert_eq!((first.previous, first.improved), (None, true));
        let slower = hub.parkour_submit(p1, "hub", 15_000);
        assert_eq!((slower.previous, slower.improved), (Some(12_345), false));
        let faster = hub.parkour_submit(p1, "hub", 10_000);
        assert_eq!((faster.previous, faster.improved), (Some(12_345), true));
        assert_eq!(hub.parkour_best(p1, "hub"), Some(10_000));
        hub.parkour_submit(p2, "hub", 9_000);
        assert_eq!(hub.parkour_best(p2, "hub"), Some(9_000));

        // Endless best score is a `parkour.endless` MAX counter and the server best is tracked.
        let end = hub.endless_finish(p1, "lobby", 12);
        assert_eq!((end.previous_best, end.new_best), (0, true));
        let end = hub.endless_finish(p1, "lobby", 5);
        assert_eq!((end.previous_best, end.new_best), (12, false));
        let end = hub.endless_finish(p1, "lobby", 20);
        assert_eq!((end.previous_best, end.new_best), (12, true));
        assert_eq!(hub.endless_best(p1), 20);
        assert_eq!(hub.endless_server_best(), 20);

        let boards = hub.leaderboard_by_game("parkour");
        let ids: Vec<&str> = boards.iter().map(|b| b.id.as_str()).collect();
        assert_eq!(
            ids,
            vec![
                "parkour:hub",
                "parkour:buildbattle",
                "parkour:bedwars",
                "parkour:skywars",
                "parkour:endless"
            ]
        );
        let hub_board = boards.iter().find(|b| b.id == "parkour:hub").unwrap();
        let rows = hub.leaderboard_rows(hub_board, 10);
        assert_eq!(rows.len(), 2);
        // Lower time ranks first.
        assert_eq!(
            (rows[0].rank, rows[0].player_name.as_str(), rows[0].value),
            (1, "Bob", 9000.0)
        );
        assert_eq!(
            (rows[1].rank, rows[1].player_name.as_str(), rows[1].value),
            (2, "Alice", 10000.0)
        );
        assert_eq!(
            hub.leaderboard_line(hub_board, &rows[0]).plain(),
            " 1. Bob 9.000초"
        );
        assert_eq!(
            hub.leaderboard_standing(hub_board, p1).map(|r| (r.rank, r.value)),
            Some((2, 10000.0))
        );
        assert_eq!(hub.leaderboard_find(hub_board, "alice").map(|r| r.rank), Some(2));
        assert!(hub.leaderboard_find(hub_board, "Nobody").is_none());

        let endless_board = boards.iter().find(|b| b.id == "parkour:endless").unwrap();
        let rows = hub.leaderboard_rows(endless_board, 10);
        assert_eq!(rows.len(), 1);
        assert_eq!((rows[0].player_name.as_str(), rows[0].value), ("Alice", 20.0));
        assert_eq!(
            hub.leaderboard_line(endless_board, &rows[0]).plain(),
            " 1. Alice 20점"
        );

        // Home game's boards come first; every configured board is still listed.
        let all = hub.leaderboard_ordered("");
        assert_eq!(all.len(), 41 + 5);
        let bedwars_first = hub.leaderboard_ordered("bedwars");
        assert_eq!(bedwars_first.len(), 46);
        assert!(bedwars_first[..8].iter().all(|b| b.game == "bedwars"));
        assert_ne!(bedwars_first[8].game, "bedwars");
    }

    fn rating_record(mode: &str, player: Uuid, elo: i32, id: u128) -> MatchRecord {
        MatchRecord {
            match_id: Uuid::from_u128(id),
            mode: mode.into(),
            map: None,
            server: "test".into(),
            started_at_ms: 0,
            ended_at_ms: 1_000,
            data: serde_json::json!({}),
            participants: vec![MatchParticipant {
                uuid: player,
                team: None,
                placement: 1,
                elo_before: Some(elo),
                elo_after: Some(elo),
                won: true,
                coins: 0,
                counters: Vec::new(),
            }],
        }
    }

    #[test]
    fn rating_boards_require_ten_placement_games_and_counters_project() {
        let p1 = Uuid::from_u128(31);
        let p2 = Uuid::from_u128(32);
        let mut hub = test_hub(&[(p1, "Alice"), (p2, "Bob")]);
        let board = hub
            .leaderboard_ordered("pvp")
            .into_iter()
            .find(|b| b.id == "pvp:sword")
            .expect("pvp:sword board");

        for i in 0..9 {
            assert!(!hub.record_match(&rating_record("pvp:sword", p1, 1000, 100 + i)));
        }
        // 9 games: still in placement, so neither the board nor `standing` shows the player.
        assert!(hub.leaderboard_rows(&board, 10).is_empty());
        assert!(hub.leaderboard_standing(&board, p1).is_none());
        // Bob has 9 games at a higher rating too: unplaced players must not change Alice's place.
        for i in 0..9 {
            hub.record_match(&rating_record("pvp:sword", p2, 1200, 200 + i));
        }
        assert!(hub.leaderboard_standing(&board, p1).is_none());
        // 10th game for both: now both are ranked, Bob first.
        hub.record_match(&rating_record("pvp:sword", p1, 1000, 199));
        let rows = hub.leaderboard_rows(&board, 10);
        assert_eq!(rows.len(), 1);
        assert_eq!((rows[0].player_name.as_str(), rows[0].value), ("Alice", 1000.0));
        assert_eq!(
            hub.leaderboard_line(&board, &rows[0]).plain(),
            " 1. Alice HT5 1,000"
        );
        hub.record_match(&rating_record("pvp:sword", p2, 1200, 299));
        let rows = hub.leaderboard_rows(&board, 10);
        assert_eq!(rows.len(), 2);
        assert_eq!((rows[0].player_name.as_str(), rows[0].value), ("Bob", 1200.0));
        assert_eq!(
            hub.leaderboard_standing(&board, p1).map(|r| (r.rank, r.value)),
            Some((2, 1000.0))
        );

        // Match counters (`bedwars` wins / kills) accumulate into the stat boards.
        let mut record = rating_record("bedwars:1v1", p1, 0, 300);
        record.participants[0].elo_after = None;
        record.participants[0].elo_before = None;
        record.participants[0].counters = vec![
            ("bedwars".into(), "wins".into(), CounterOp::Add, 1),
            ("bedwars".into(), "kills".into(), CounterOp::Add, 3),
        ];
        hub.record_match(&record);
        record.match_id = Uuid::from_u128(301);
        record.participants[0].counters = vec![
            ("bedwars".into(), "wins".into(), CounterOp::Add, 1),
            ("bedwars".into(), "kills".into(), CounterOp::Add, 3),
        ];
        hub.record_match(&record);
        let wins = hub
            .leaderboard_by_game("bedwars")
            .into_iter()
            .find(|b| b.id == "bedwars:wins")
            .unwrap();
        let rows = hub.leaderboard_rows(&wins, 10);
        assert_eq!(rows.len(), 1);
        assert_eq!((rows[0].player_name.as_str(), rows[0].value), ("Alice", 2.0));
        assert_eq!(hub.leaderboard_line(&wins, &rows[0]).plain(), " 1. Alice 2승");
        let kills = hub
            .leaderboard_by_game("bedwars")
            .into_iter()
            .find(|b| b.id == "bedwars:kills")
            .unwrap();
        assert_eq!(hub.leaderboard_rows(&kills, 10)[0].value, 6.0);
    }
}
