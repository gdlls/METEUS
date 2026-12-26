//! Quest progress, parkour best times and stat counters (`quest_progress`, `parkour_best`,
//! `stat_counter`, `bw_level`). The Java services ran these as interactive transactions
//! (`QuestRepository`, `ParkourRepository`, `StatsRepository`); the v7 runtime keeps the
//! authoritative state in memory (see `meteus-hub`) and queues the same rows on the [`Writer`]
//! so the PostgreSQL tables stay in the shape the Java schema defines.

use crate::economy::CounterOp;
use crate::{Db, DbError, Value, Write, Writer};
use uuid::Uuid;

/// Adds progress capped at the goal (`QuestRepository.add` / `flush`).
pub const QUEST_ADD_SQL: &str = "\
INSERT INTO quest_progress (uuid, quest, period, progress) \
VALUES ($1, $2, $3, LEAST($4::int, $5::int)) \
ON CONFLICT (uuid, quest, period) DO UPDATE \
SET progress = LEAST(quest_progress.progress + EXCLUDED.progress, $5::int)";

/// Marks a quest completed exactly once (`completed_at IS NULL` guard).
pub const QUEST_COMPLETE_SQL: &str = "\
UPDATE quest_progress SET completed_at = now() \
WHERE uuid = $1 AND quest = $2 AND period = $3 AND completed_at IS NULL AND progress >= $4::int";

/// Counts one completed per-game challenge against the day's limit (`QuestRepository.challenge`).
pub const QUEST_CHALLENGE_SQL: &str = "\
INSERT INTO quest_progress (uuid, quest, period, progress) \
SELECT $1, 'challenges', $2, 1 \
WHERE 1 <= $3::int \
ON CONFLICT (uuid, quest, period) DO UPDATE \
SET progress = quest_progress.progress + 1 \
WHERE quest_progress.progress < $4::int";

/// Stores a parkour best time; a slower time never overwrites a faster one.
pub const PARKOUR_BEST_SQL: &str = "\
INSERT INTO parkour_best (uuid, course, millis) VALUES ($1, $2, $3::int) \
ON CONFLICT (uuid, course) DO UPDATE SET millis = EXCLUDED.millis, achieved_at = now() \
WHERE EXCLUDED.millis < parkour_best.millis";

pub const STAT_COUNTER_ADD_SQL: &str = "\
INSERT INTO stat_counter (uuid, mode, stat, value) VALUES ($1, $2, $3, $4) \
ON CONFLICT (uuid, mode, stat) DO UPDATE SET value = stat_counter.value + EXCLUDED.value";

pub const STAT_COUNTER_MAX_SQL: &str = "\
INSERT INTO stat_counter (uuid, mode, stat, value) VALUES ($1, $2, $3, $4) \
ON CONFLICT (uuid, mode, stat) DO UPDATE SET value = GREATEST(stat_counter.value, EXCLUDED.value)";

pub const STAT_COUNTER_MIN_SQL: &str = "\
INSERT INTO stat_counter (uuid, mode, stat, value) VALUES ($1, $2, $3, $4) \
ON CONFLICT (uuid, mode, stat) DO UPDATE SET value = LEAST(stat_counter.value, EXCLUDED.value)";

pub const STAT_COUNTER_SET_SQL: &str = "\
INSERT INTO stat_counter (uuid, mode, stat, value) VALUES ($1, $2, $3, $4) \
ON CONFLICT (uuid, mode, stat) DO UPDATE SET value = EXCLUDED.value";

/// Adds BedWars experience from quest rewards (`BedWars.getLevelSupport().addXp(OTHER)`).
pub const BW_LEVEL_ADD_XP_SQL: &str = "\
INSERT INTO bw_level (uuid, xp) VALUES ($1, $2::int) \
ON CONFLICT (uuid) DO UPDATE SET xp = LEAST(bw_level.xp::bigint + EXCLUDED.xp, 2147483647)::int";

/// A player's quest rows of the given periods.
pub const LOAD_QUESTS_SQL: &str = "\
SELECT quest, period, progress, completed_at IS NOT NULL FROM quest_progress \
WHERE uuid = $1 AND period = ANY($2)";

pub const LOAD_RATINGS_SQL: &str = "SELECT uuid, mode, elo, games FROM rating";
pub const LOAD_COUNTERS_SQL: &str = "SELECT uuid, mode, stat, value FROM stat_counter";
pub const LOAD_PARKOUR_SQL: &str = "SELECT uuid, course, millis FROM parkour_best";
pub const LOAD_BW_XP_SQL: &str = "SELECT uuid, xp FROM bw_level WHERE xp > 0";
/// Names of everyone who can appear on a leaderboard.
pub const LOAD_BOARD_NAMES_SQL: &str = "\
SELECT p.uuid, p.name FROM players p \
WHERE EXISTS (SELECT 1 FROM rating r WHERE r.uuid = p.uuid) \
   OR EXISTS (SELECT 1 FROM stat_counter s WHERE s.uuid = p.uuid) \
   OR EXISTS (SELECT 1 FROM parkour_best b WHERE b.uuid = p.uuid)";

/// One `quest_progress` row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuestRow {
    pub quest: String,
    pub period: String,
    pub progress: i32,
    pub completed: bool,
}

/// Everything the leaderboards show, read once at startup; afterwards the hub's memory follows
/// the same changes it queues for the database.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BoardData {
    pub names: Vec<(Uuid, String)>,
    /// `(uuid, mode, elo, games)`
    pub ratings: Vec<(Uuid, String, i32, i32)>,
    /// `(uuid, mode, stat, value)`
    pub counters: Vec<(Uuid, String, String, i64)>,
    /// `(uuid, course, millis)`
    pub parkour: Vec<(Uuid, String, i32)>,
    /// `(uuid, xp)`
    pub bedwars_xp: Vec<(Uuid, i32)>,
}

pub async fn load_quests(db: &Db, uuid: Uuid, periods: &[String]) -> Result<Vec<QuestRow>, DbError> {
    let rows = db.client().query(LOAD_QUESTS_SQL, &[&uuid, &periods]).await?;
    Ok(rows
        .iter()
        .map(|r| QuestRow {
            quest: r.get(0),
            period: r.get(1),
            progress: r.get(2),
            completed: r.get(3),
        })
        .collect())
}

pub async fn load_boards(db: &Db) -> Result<BoardData, DbError> {
    let c = db.client();
    let (names, ratings, counters, parkour, bedwars_xp) = tokio::try_join!(
        c.query(LOAD_BOARD_NAMES_SQL, &[]),
        c.query(LOAD_RATINGS_SQL, &[]),
        c.query(LOAD_COUNTERS_SQL, &[]),
        c.query(LOAD_PARKOUR_SQL, &[]),
        c.query(LOAD_BW_XP_SQL, &[]),
    )?;
    Ok(BoardData {
        names: names.iter().map(|r| (r.get(0), r.get(1))).collect(),
        ratings: ratings
            .iter()
            .map(|r| (r.get(0), r.get(1), r.get(2), r.get(3)))
            .collect(),
        counters: counters
            .iter()
            .map(|r| (r.get(0), r.get(1), r.get(2), r.get(3)))
            .collect(),
        parkour: parkour.iter().map(|r| (r.get(0), r.get(1), r.get(2))).collect(),
        bedwars_xp: bedwars_xp.iter().map(|r| (r.get(0), r.get(1))).collect(),
    })
}

/// Queues a capped quest progress increase.
pub fn write_quest_progress(writer: &Writer, uuid: Uuid, quest: &str, period: &str, delta: i32, goal: i32) {
    writer.write(
        QUEST_ADD_SQL,
        vec![
            Value::Uuid(uuid),
            Value::Text(quest.to_owned()),
            Value::Text(period.to_owned()),
            Value::Int(delta.max(0)),
            Value::Int(goal.max(0)),
        ],
    );
}

/// Queues the one-time completion of a quest.
pub fn write_quest_completed(writer: &Writer, uuid: Uuid, quest: &str, period: &str, goal: i32) {
    writer.write(
        QUEST_COMPLETE_SQL,
        vec![
            Value::Uuid(uuid),
            Value::Text(quest.to_owned()),
            Value::Text(period.to_owned()),
            Value::Int(goal.max(0)),
        ],
    );
}

/// Queues a per-game challenge count against the day's limit.
pub fn write_quest_challenge(writer: &Writer, uuid: Uuid, day: &str, daily_limit: i32) {
    writer.write(
        QUEST_CHALLENGE_SQL,
        vec![
            Value::Uuid(uuid),
            Value::Text(day.to_owned()),
            Value::Int(daily_limit.max(0)),
            Value::Int(daily_limit.max(0)),
        ],
    );
}

/// Queues a parkour course time (only improves the stored best).
pub fn write_parkour_best(writer: &Writer, uuid: Uuid, course: &str, millis: i32) {
    writer.write(
        PARKOUR_BEST_SQL,
        vec![
            Value::Uuid(uuid),
            Value::Text(course.to_owned()),
            Value::Int(millis.max(1)),
        ],
    );
}

/// Queues a stat counter operation outside a match (parkour endless bests).
pub fn write_stat_counter(writer: &Writer, uuid: Uuid, mode: &str, stat: &str, op: CounterOp, value: i64) {
    writer.write_atomic(vec![stat_counter_write(uuid, mode, stat, op, value)]);
}

pub(crate) fn stat_counter_write(uuid: Uuid, mode: &str, stat: &str, op: CounterOp, value: i64) -> Write {
    let sql = match op {
        CounterOp::Add => STAT_COUNTER_ADD_SQL,
        CounterOp::Max => STAT_COUNTER_MAX_SQL,
        CounterOp::Min => STAT_COUNTER_MIN_SQL,
        CounterOp::Set => STAT_COUNTER_SET_SQL,
    };
    Write::new(
        sql,
        vec![
            Value::Uuid(uuid),
            Value::Text(mode.to_owned()),
            Value::Text(stat.to_owned()),
            Value::BigInt(value),
        ],
    )
}

/// Queues a BedWars experience reward.
pub fn write_bw_level_xp(writer: &Writer, uuid: Uuid, xp: i64) {
    writer.write(
        BW_LEVEL_ADD_XP_SQL,
        vec![
            Value::Uuid(uuid),
            Value::Int(i32::try_from(xp).unwrap_or(i32::MAX)),
        ],
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn writer_helpers_queue_the_java_contract_rows() {
        let (w, mut rx) = crate::writer::Queued::writer();
        let u = Uuid::from_u128(42);

        write_quest_progress(&w, u, "bw_bed_removal", "W:2026-10-16", 1, 2);
        let add = rx.try_recv().unwrap();
        assert_eq!(add.sql, QUEST_ADD_SQL);
        assert_eq!(
            add.args,
            vec![
                Value::Uuid(u),
                Value::Text("bw_bed_removal".into()),
                Value::Text("W:2026-10-16".into()),
                Value::Int(1),
                Value::Int(2),
            ]
        );

        write_quest_completed(&w, u, "bw_bed_removal", "W:2026-10-16", 2);
        assert_eq!(rx.try_recv().unwrap().sql, QUEST_COMPLETE_SQL);

        write_quest_challenge(&w, u, "2026-10-17", 10);
        let chal = rx.try_recv().unwrap();
        assert_eq!(chal.sql, QUEST_CHALLENGE_SQL);
        assert_eq!(chal.args.last(), Some(&Value::Int(10)));

        write_parkour_best(&w, u, "hub", 0);
        let best = rx.try_recv().unwrap();
        assert_eq!(best.sql, PARKOUR_BEST_SQL);
        assert_eq!(best.args.last(), Some(&Value::Int(1)), "millis > 0 check");

        write_stat_counter(&w, u, "parkour", "endless", CounterOp::Max, 12);
        assert_eq!(rx.try_recv().unwrap().sql, STAT_COUNTER_MAX_SQL);
        write_stat_counter(&w, u, "parkour", "endless_games", CounterOp::Add, 1);
        assert_eq!(rx.try_recv().unwrap().sql, STAT_COUNTER_ADD_SQL);

        write_bw_level_xp(&w, u, 250);
        assert_eq!(rx.try_recv().unwrap().sql, BW_LEVEL_ADD_XP_SQL);
    }

    #[test]
    fn quest_statements_match_the_v002_columns() {
        for sql in [
            QUEST_ADD_SQL,
            QUEST_COMPLETE_SQL,
            QUEST_CHALLENGE_SQL,
            PARKOUR_BEST_SQL,
            STAT_COUNTER_ADD_SQL,
            STAT_COUNTER_MAX_SQL,
            STAT_COUNTER_MIN_SQL,
            STAT_COUNTER_SET_SQL,
            BW_LEVEL_ADD_XP_SQL,
        ] {
            assert!(
                crate::RUNTIME_SQL.contains(&sql),
                "missing from RUNTIME_SQL: {sql}"
            );
        }
    }
}
