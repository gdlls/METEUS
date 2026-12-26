//! Quest progress, parkour best times and stat counters (`quest_progress`, `parkour_best`,
//! `stat_counter`, `bw_level`). The Java services ran these as interactive transactions
//! (`QuestRepository`, `ParkourRepository`, `StatsRepository`); the v7 runtime keeps the
//! authoritative state in memory (see `meteus-hub`) and queues the same rows on the [`Writer`]
//! so the PostgreSQL tables stay in the shape the Java schema defines.

use crate::economy::CounterOp;
use crate::{Value, Writer};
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
ON CONFLICT (uuid) DO UPDATE SET xp = bw_level.xp + EXCLUDED.xp";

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

/// Queues a stat counter operation (parkour endless bests and match counters).
pub fn write_stat_counter(writer: &Writer, uuid: Uuid, mode: &str, stat: &str, op: CounterOp, value: i64) {
    let sql = match op {
        CounterOp::Add => STAT_COUNTER_ADD_SQL,
        CounterOp::Max => STAT_COUNTER_MAX_SQL,
        CounterOp::Min => STAT_COUNTER_MIN_SQL,
        CounterOp::Set => STAT_COUNTER_SET_SQL,
    };
    writer.write(
        sql,
        vec![
            Value::Uuid(uuid),
            Value::Text(mode.to_owned()),
            Value::Text(stat.to_owned()),
            Value::BigInt(value),
        ],
    );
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
    use tokio::sync::mpsc;

    fn writer() -> (Writer, mpsc::UnboundedReceiver<crate::Write>) {
        let (tx, rx) = mpsc::unbounded_channel();
        (Writer { tx }, rx)
    }

    #[test]
    fn writer_helpers_queue_the_java_contract_rows() {
        let (w, mut rx) = writer();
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
