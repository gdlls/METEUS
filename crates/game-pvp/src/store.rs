//! What PvP keeps across restarts, and the kill log behind the period leaderboards.

use crate::kits::{KitDef, KitRegistry, canonical_kit_id, validate_layout};
use crate::network::{MatchRecord, PvpNetwork, Stats};
use crate::ranked::{DAY_MS, KitRating, Tier};
use crate::vanilla::{PRESETS, Preset, from_changes};
use platform_db::Writer;
use platform_db::pvp::{self as db, GlickoRow, PvpData};
use std::collections::{BTreeMap, HashMap};
use uuid::Uuid;

const HOUR_MS: i64 = 3_600_000;
/// Longest leaderboard period (`1년`).
const KEEP_HOURS: i64 = 365 * 24;
/// Period boards are re-aggregated at most this often.
const BOARD_CACHE_MS: i64 = 10_000;
const HISTORY_MAX: usize = db::HISTORY_LIMIT as usize;

type Board = Vec<(Uuid, u64)>;

/// Kills per player and hour: `(kills, best streak reached in that hour)`.
#[derive(Default)]
pub struct KillLog {
    hours: HashMap<Uuid, BTreeMap<i64, (u32, u32)>>,
    cache: HashMap<(i64, bool), (i64, Board)>,
    pruned_hour: i64,
}

impl KillLog {
    pub fn add(&mut self, killer: Uuid, at_ms: i64, streak: u64) {
        self.merge(killer, at_ms.div_euclid(HOUR_MS), 1, streak as u32);
    }

    fn merge(&mut self, killer: Uuid, hour: i64, kills: u32, streak: u32) {
        let slot = self
            .hours
            .entry(killer)
            .or_default()
            .entry(hour)
            .or_insert((0, 0));
        slot.0 = slot.0.saturating_add(kills);
        slot.1 = slot.1.max(streak);
        self.prune(hour);
    }

    fn prune(&mut self, hour: i64) {
        if hour < self.pruned_hour + 24 {
            return;
        }
        self.pruned_hour = hour;
        let first = hour - KEEP_HOURS;
        self.hours.retain(|_, h| {
            *h = h.split_off(&first);
            !h.is_empty()
        });
    }

    /// The best `limit` players of the last `days` days, by kills or by longest streak.
    pub fn top(&mut self, days: i64, by_streak: bool, limit: usize, now_ms: i64) -> Board {
        if let Some((at, rows)) = self.cache.get(&(days, by_streak))
            && (0..BOARD_CACHE_MS).contains(&(now_ms - at))
        {
            return rows.iter().take(limit).copied().collect();
        }
        let first = now_ms.div_euclid(HOUR_MS) - days * 24 + 1;
        let rows: Board = self
            .hours
            .iter()
            .filter_map(|(&u, hours)| {
                let mut range = hours.range(first..).map(|(_, &v)| v);
                let value = if by_streak {
                    range.map(|v| u64::from(v.1)).max().unwrap_or(0)
                } else {
                    range.by_ref().map(|v| u64::from(v.0)).sum()
                };
                (value > 0).then_some((u, value))
            })
            .collect();
        let rows = top_rows(rows, limit);
        self.cache.insert((days, by_streak), (now_ms, rows.clone()));
        rows
    }
}

/// Highest values first; equal values keep a stable order between refreshes.
pub(crate) fn top_rows(mut rows: Board, limit: usize) -> Board {
    rows.sort_unstable_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    rows.truncate(limit);
    rows
}

fn glicko_row(uuid: Uuid, kit: &str, r: &KitRating) -> GlickoRow {
    GlickoRow {
        uuid,
        kit: kit.to_owned(),
        rating: r.rating,
        rd: r.rd,
        volatility: r.volatility,
        wins: r.wins,
        losses: r.losses,
        streak: r.streak,
        best_streak: r.best_streak,
        last_played_ms: r.last_played_ms,
        tier_state: r.tier_state,
        peak_tier: r.peak_tier.index(),
        peak_rating: r.peak_rating,
    }
}

fn layout_from_json(value: &serde_json::Value) -> Option<BTreeMap<usize, usize>> {
    let map: BTreeMap<usize, usize> = serde_json::from_value(value.clone()).ok()?;
    validate_layout(&map).then_some(map)
}

impl PvpNetwork {
    /// Restores the state of the previous run and starts writing through `writer`.
    ///
    /// Broken rows are left in the database: the player keeps playing with the default kit and
    /// [`PvpNetwork::invalid_layouts`] refuses to overwrite what could not be read.
    pub fn restore(&mut self, data: PvpData, writer: Writer, now_ms: i64) {
        if let Some(kits) = data.state.get("kits") {
            self.restore_kits(kits);
        }
        for row in data.glicko {
            let sane = [row.rating, row.rd, row.volatility, row.peak_rating]
                .iter()
                .all(|v| v.is_finite())
                && row.rd > 0.0
                && row.volatility > 0.0
                && row.wins >= 0
                && row.losses >= 0;
            if !sane {
                tracing::error!("ignoring a broken pvp_glicko row for {} {}", row.uuid, row.kit);
                continue;
            }
            self.ranked.profiles.entry(row.uuid).or_default().insert(
                row.kit,
                KitRating {
                    rating: row.rating,
                    rd: row.rd,
                    volatility: row.volatility,
                    wins: row.wins,
                    losses: row.losses,
                    streak: row.streak,
                    best_streak: row.best_streak,
                    last_played_ms: row.last_played_ms,
                    tier_state: row.tier_state,
                    peak_tier: Tier::from_index(row.peak_tier),
                    peak_rating: row.peak_rating,
                },
            );
        }
        for (player, stats, selected) in data.players {
            match serde_json::from_value::<Stats>(stats) {
                Ok(stats) => {
                    self.ranked.overall.insert(player, stats.overall);
                    self.stats.insert(player, stats);
                }
                Err(e) => tracing::error!("ignoring broken pvp_player stats for {player}: {e}"),
            }
            if let Some(kit) = selected.filter(|k| self.kits.get(k).is_some()) {
                self.selected.insert(player, kit);
            }
        }
        for (player, kit, value) in data.layouts {
            if let Some(map) = layout_from_json(&value) {
                self.layouts
                    .entry(player)
                    .or_default()
                    .insert(canonical_kit_id(&kit), map);
            } else {
                tracing::error!("broken pvp_kit_layout row for {player} {kit}");
                self.invalid_layouts.insert(player);
            }
        }
        let mut old_editor = Vec::new();
        if let Some(kit) = self.kits.get("VANILLA").cloned() {
            for (player, slot, value) in data.vanilla {
                if slot == 0 {
                    old_editor.extend(from_changes(&value, &kit).map(|preset| (player, preset)));
                    continue;
                }
                let index = usize::try_from(slot - 1).ok().filter(|i| *i < PRESETS);
                let preset = serde_json::from_value::<Preset>(value).ok();
                if let (Some(index), Some(preset)) = (index, preset.filter(|p| p.valid(&kit))) {
                    self.vanilla.entry(player).or_default().insert(index, preset);
                } else {
                    tracing::error!("broken custom_kit row {slot} for {player}");
                    self.invalid_layouts.insert(player);
                }
            }
        }
        for (killer, hour, kills, streak) in data.kills {
            self.kill_log.merge(
                killer,
                hour,
                u32::try_from(kills).unwrap_or(u32::MAX),
                streak.max(0) as u32,
            );
        }
        let window = self.ranked.config.anti_abuse.pair_window_hours * HOUR_MS;
        for row in data.history {
            let Some(record) = history_record(&row.data, row.ended_at_ms) else {
                continue;
            };
            if record.ranked && now_ms - record.at <= window {
                self.ranked
                    .anti_abuse
                    .restore_pair(record.winner, record.loser, record.at);
            }
            self.history.push(record);
        }
        if let Some(state) = data.state.get("calibration") {
            self.last_calibration = state["day"].as_i64();
            if let Ok(map) = serde_json::from_value::<HashMap<String, [f64; 6]>>(state["thresholds"].clone())
            {
                self.ranked
                    .thresholds
                    .extend(map.into_iter().filter(|(_, t)| t.iter().all(|v| v.is_finite())));
            }
        }
        self.ranked.refresh_seats(now_ms);
        self.names.extend(data.names);
        self.writer = Some(writer);
        for (player, preset) in old_editor {
            if !self.vanilla.get(&player).is_some_and(|p| p.contains_key(&0)) {
                self.save_preset(player, 0, preset);
            }
            if let Some(w) = &self.writer {
                db::delete_vanilla(w, player, 0);
            }
        }
    }

    pub(crate) fn push_history(&mut self, record: MatchRecord) {
        self.history.push(record);
        // Trim in blocks so a full log does not shift on every match.
        if self.history.len() > HISTORY_MAX + HISTORY_MAX / 5 {
            self.history.drain(..self.history.len() - HISTORY_MAX);
        }
    }

    pub(crate) fn save_rating(&self, player: Uuid, kit: &str) {
        if let Some(w) = &self.writer
            && let Some(r) = self.ranked.profiles.get(&player).and_then(|m| m.get(kit))
        {
            db::write_glicko(
                w,
                &glicko_row(player, kit, r),
                self.ranked.config.placement_matches,
            );
        }
    }

    pub(crate) fn save_stats(&self, player: Uuid) {
        if let Some(w) = &self.writer
            && let Some(stats) = self.stats.get(&player)
            && let Ok(json) = serde_json::to_value(Stats {
                overall: self.ranked.overall.get(&player).copied().unwrap_or_default(),
                ..stats.clone()
            })
        {
            db::write_stats(w, player, json);
        }
    }

    pub(crate) fn save_kill(&self, killer: Uuid, victim: Uuid, at_ms: i64, streak: u64) {
        if let Some(w) = &self.writer {
            db::write_kill(w, Uuid::new_v4(), at_ms, killer, victim, streak as i32);
        }
    }

    /// Kits an administrator made or changed; the rest follow the program.
    pub(crate) fn save_kits(&self) {
        let Some(w) = &self.writer else {
            return;
        };
        let usual = KitRegistry::new();
        let changed: Vec<_> = self
            .kits
            .all()
            .iter()
            .filter(|k| usual.get(&k.id) != Some(k))
            .collect();
        match serde_json::to_value(changed) {
            Ok(value) => db::write_state(w, "kits", value),
            Err(e) => tracing::error!("cannot store the kits: {e}"),
        }
    }

    fn restore_kits(&mut self, value: &serde_json::Value) {
        for kit in value.as_array().into_iter().flatten() {
            match serde_json::from_value::<KitDef>(kit.clone()) {
                Ok(kit) if kit.items.len() == 36 && validate_layout(&kit.layout) => self.kits.register(kit),
                Ok(kit) => tracing::error!("ignoring the broken kit {}", kit.id),
                Err(e) => tracing::error!("ignoring a broken kit: {e}"),
            }
        }
        self.kits_version += 1;
    }

    pub(crate) fn save_calibration(&self) {
        if let (Some(w), Some(day)) = (&self.writer, self.last_calibration) {
            let value = serde_json::json!({ "day": day, "thresholds": self.ranked.thresholds });
            db::write_state(w, "calibration", value);
        }
    }

    /// Remembers the kit a player picked for the practice hub and the POT arena.
    pub fn select(&mut self, player: Uuid, kit: &str) {
        let changed = self.selected.insert(player, kit.to_owned()).as_deref() != Some(kit);
        if changed && let Some(w) = &self.writer {
            db::write_selected_kit(w, player, kit);
        }
    }

    /// Stores an edited layout. Refused while the player's saved data could not be read.
    pub fn save_layout(&mut self, player: Uuid, kit: &str, layout: BTreeMap<usize, usize>) -> bool {
        if self.invalid_layouts.contains(&player) || !validate_layout(&layout) {
            return false;
        }
        if let Some(w) = &self.writer
            && let Ok(json) = serde_json::to_value(&layout)
        {
            db::write_layout(w, player, kit, json);
        }
        self.layouts
            .entry(player)
            .or_default()
            .insert(kit.to_owned(), layout);
        true
    }

    /// Back to the kit's common layout.
    pub fn clear_layout(&mut self, player: Uuid, kit: &str) {
        if let Some(layouts) = self.layouts.get_mut(&player) {
            layouts.remove(kit);
        }
        if let Some(w) = &self.writer {
            db::delete_layout(w, player, kit);
        }
    }

    /// Stores a `VANILLA` preset. Refused while the player's saved data could not be read.
    pub fn save_preset(&mut self, player: Uuid, index: usize, preset: Preset) -> bool {
        let valid = self.kits.get("VANILLA").is_some_and(|kit| preset.valid(kit));
        if index >= PRESETS || !valid || self.invalid_layouts.contains(&player) {
            return false;
        }
        let known = self.vanilla.entry(player).or_default();
        if known.get(&index) == Some(&preset) {
            return true;
        }
        if let Some(w) = &self.writer
            && let Ok(json) = serde_json::to_value(&preset)
        {
            db::write_vanilla(w, player, index as i32 + 1, &preset.name, json);
        }
        known.insert(index, preset);
        true
    }

    pub fn delete_preset(&mut self, player: Uuid, index: usize) -> Option<Preset> {
        let gone = self.vanilla.get_mut(&player)?.remove(&index)?;
        if let Some(w) = &self.writer {
            db::delete_vanilla(w, player, index as i32 + 1);
        }
        Some(gone)
    }

    /// The preset the player fights with; without one it is the kit itself.
    pub fn active_preset(&self, player: Uuid) -> Option<(usize, &Preset)> {
        let index = self.stats.get(&player).map_or(0, |s| s.vanilla_active);
        Some((index, self.vanilla.get(&player)?.get(&index)?))
    }

    pub fn activate_preset(&mut self, player: Uuid, index: usize) {
        let stats = self.stats.entry(player).or_default();
        if index < PRESETS && stats.vanilla_active != index {
            stats.vanilla_active = index;
            self.save_stats(player);
        }
    }

    pub(crate) fn delete_rating(&self, player: Uuid, kit: &str) {
        if let Some(w) = &self.writer {
            db::delete_glicko(w, player, kit);
        }
    }

    /// Rows of the kill boards. `days == None` is the all-time board.
    pub fn kill_board(&mut self, days: Option<i64>, by_streak: bool, limit: usize, now_ms: i64) -> Board {
        if let Some(days) = days {
            return self.kill_log.top(days, by_streak, limit, now_ms);
        }
        let rows = self
            .stats
            .iter()
            .map(|(&u, s)| (u, if by_streak { s.best_streak } else { s.kills }))
            .filter(|r| r.1 > 0)
            .collect();
        top_rows(rows, limit)
    }
}

fn history_record(data: &serde_json::Value, at: i64) -> Option<MatchRecord> {
    let id = |key: &str| data[key].as_str()?.parse::<Uuid>().ok();
    let score = |i: usize| data["score"][i].as_i64().and_then(|v| i32::try_from(v).ok());
    Some(MatchRecord {
        winner: id("winner")?,
        loser: id("loser")?,
        kit: data["kit"].as_str()?.to_owned(),
        score: [score(0)?, score(1)?],
        ranked: data["ranked"].as_bool()?,
        at,
    })
}

/// Days covered by a lobby leaderboard filter; `None` is the all-time board.
pub fn period_days(filter: &str) -> Option<i64> {
    match filter {
        "1일" => Some(1),
        "1달" => Some(30),
        "1년" => Some(365),
        _ => None,
    }
}

const _: () = assert!(DAY_MS == 24 * HOUR_MS);

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_790_000_000_000;

    #[test]
    fn period_boards_only_count_kills_inside_the_period() {
        let mut g = PvpNetwork::default();
        let (a, b) = (Uuid::from_u128(1), Uuid::from_u128(2));
        // `a`: many old kills. `b`: few recent ones.
        for i in 0..5 {
            g.kill_log.add(a, NOW - 40 * DAY_MS, i + 1);
        }
        g.kill_log.add(b, NOW - 2 * DAY_MS, 1);
        g.kill_log.add(b, NOW - HOUR_MS, 2);
        assert_eq!(g.kill_board(Some(1), false, 10, NOW), vec![(b, 1)]);
        assert_eq!(g.kill_board(Some(30), false, 10, NOW), vec![(b, 2)]);
        assert_eq!(g.kill_board(Some(365), false, 10, NOW), vec![(a, 5), (b, 2)]);
        assert_eq!(g.kill_board(Some(365), true, 10, NOW), vec![(a, 5), (b, 2)]);
        assert_eq!(g.kill_board(Some(30), true, 1, NOW), vec![(b, 2)]);
    }

    #[test]
    fn restore_keeps_ratings_and_refuses_to_overwrite_broken_layouts() {
        let (tx_dir, player, broken) = (
            std::env::temp_dir().join(format!("meteus-pvp-store-{}", std::process::id())),
            Uuid::from_u128(1),
            Uuid::from_u128(2),
        );
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let _guard = rt.enter();
        // Never polled: the writes of this test only have to be accepted.
        let writer = platform_db::start_writer(
            platform_db::DbConfig {
                host: "127.0.0.1".into(),
                port: 1,
                user: String::new(),
                password: String::new(),
                dbname: String::new(),
                schema: String::new(),
            },
            tx_dir,
        );
        let mut old = PvpNetwork::default();
        old.ranked
            .record_match(player, broken, "SWORD", 2, 0, NOW - HOUR_MS);
        let rating = old.ranked.kit_rating(player, "SWORD");
        let data = PvpData {
            glicko: vec![glicko_row(player, "SWORD", &rating)],
            players: vec![(
                player,
                serde_json::json!({"kills": 7, "best_streak": 3}),
                Some("AXE".into()),
            )],
            layouts: vec![
                (player, "SWORD".into(), serde_json::json!({"0": 1, "1": 0})),
                (broken, "SWORD".into(), serde_json::json!({"0": 1, "2": 1})),
            ],
            vanilla: Vec::new(),
            kills: vec![(player, NOW.div_euclid(HOUR_MS), 7, 3)],
            history: vec![db::MatchRow {
                data: serde_json::json!({
                    "winner": player.to_string(), "loser": broken.to_string(),
                    "kit": "SWORD", "score": [2, 0], "ranked": true,
                }),
                ended_at_ms: NOW - HOUR_MS,
            }],
            state: HashMap::from([(
                "calibration".to_owned(),
                serde_json::json!({"day": 9, "thresholds": {"SWORD": [1.0, 2.0, 3.0, 4.0, 5.0, 6.0]}}),
            )]),
            names: HashMap::from([(player, "Alpha".to_owned())]),
        };
        let mut g = PvpNetwork::default();
        g.restore(data, writer, NOW);
        assert_eq!(g.ranked.kit_rating(player, "SWORD"), rating);
        assert_eq!(g.stats[&player].kills, 7);
        assert_eq!(g.selected[&player], "AXE");
        assert_eq!(g.layouts[&player]["SWORD"], BTreeMap::from([(0, 1), (1, 0)]));
        assert_eq!(g.kill_board(Some(1), false, 10, NOW), vec![(player, 7)]);
        assert_eq!(g.history.len(), 1);
        assert_eq!(g.last_calibration, Some(9));
        assert_eq!(g.ranked.thresholds_for("SWORD")[0], 1.0);
        // The pair limit continues where it was: the 4th match of the day is damped.
        let cfg = g.ranked.config.anti_abuse.clone();
        for expected in [1.0, 1.0, 0.5] {
            let m = g
                .ranked
                .anti_abuse
                .record_and_multiplier(player, broken, NOW, &cfg);
            assert_eq!(m, expected);
        }
        // Two sources on one slot: unreadable, so saving must not replace the stored row.
        assert!(!g.save_layout(broken, "SWORD", BTreeMap::new()));
        assert!(g.save_layout(player, "SWORD", BTreeMap::new()));
    }
}
