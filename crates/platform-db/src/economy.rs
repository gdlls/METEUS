//! Economy ledger (idempotent rewards/purchases), stat counters, and match recording.

use crate::{Value, Writer};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

/// Outcome of an idempotent wallet mutation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LedgerOutcome {
    /// Applied cleanly; carries the updated coin balance.
    Applied(i64),
    /// This `(uuid, reason, reference)` key was already recorded previously.
    Duplicate,
    /// Player could not afford a negative delta.
    InsufficientFunds,
}

/// One coin change in a transaction.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoinChange {
    pub uuid: Uuid,
    pub delta: i64,
    pub reason: String,
    pub reference: String,
}

/// In-memory transactional ledger mirroring `coin_ledger` + `wallet` semantics
/// (`UNIQUE (uuid, reason, ref)` + `coins >= 0` guard + true batched reward credits).
#[derive(Default)]
pub struct CoinLedger {
    balances: HashMap<Uuid, i64>,
    seen: HashSet<(Uuid, String, String)>,
    recorded_matches: HashSet<Uuid>,
}

impl CoinLedger {
    pub fn balance(&self, uuid: Uuid) -> i64 {
        self.balances.get(&uuid).copied().unwrap_or(0)
    }

    pub fn set_balance(&mut self, uuid: Uuid, coins: i64) {
        self.balances.insert(uuid, coins.max(0));
    }

    /// Applies one debit or credit keyed by `(uuid, reason, reference)`.
    pub fn apply(&mut self, change: CoinChange) -> LedgerOutcome {
        let key = (change.uuid, change.reason, change.reference);
        if self.seen.contains(&key) {
            return LedgerOutcome::Duplicate;
        }
        let cur = self.balance(change.uuid);
        let next = cur.saturating_add(change.delta);
        if next < 0 {
            return LedgerOutcome::InsufficientFunds;
        }
        self.seen.insert(key);
        self.balances.insert(change.uuid, next);
        LedgerOutcome::Applied(next)
    }

    /// Batch-credits a completed match atomically (`match_id` deduplication + per-player ledger
    /// deduplication). Duplicate match deliveries change zero balances and write zero duplicate rows.
    pub fn record_match_rewards(&mut self, match_id: Uuid, payouts: &[(Uuid, i64)]) -> usize {
        if !self.recorded_matches.insert(match_id) {
            return 0;
        }
        let match_ref = match_id.to_string();
        let mut applied = 0usize;
        for &(uuid, delta) in payouts {
            if delta <= 0 {
                continue;
            }
            if matches!(
                self.apply(CoinChange {
                    uuid,
                    delta,
                    reason: "match".into(),
                    reference: match_ref.clone(),
                }),
                LedgerOutcome::Applied(_)
            ) {
                applied += 1;
            }
        }
        applied
    }
}

/// Match result payload persisted by `match_record` + `match_player` + `stat_counter`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MatchRecord {
    pub match_id: Uuid,
    pub mode: String,
    pub map: Option<String>,
    pub server: String,
    pub started_at_ms: i64,
    pub ended_at_ms: i64,
    pub data: serde_json::Value,
    pub participants: Vec<MatchParticipant>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MatchParticipant {
    pub uuid: Uuid,
    pub team: Option<String>,
    pub placement: i32,
    pub elo_before: Option<i32>,
    pub elo_after: Option<i32>,
    pub won: bool,
    pub coins: i64,
    pub counters: Vec<(String, String, CounterOp, i64)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CounterOp {
    Add,
    Max,
    Min,
    Set,
}

pub const INSERT_LEDGER_SQL: &str = "\
INSERT INTO coin_ledger (uuid, delta, balance, reason, ref) \
VALUES ($1, $2, $3, $4, $5) \
ON CONFLICT (uuid, reason, ref) DO NOTHING RETURNING id";

pub const INSERT_MATCH_SQL: &str = "\
INSERT INTO match_record (match_id, mode, map, server, started_at, ended_at, data) \
VALUES ($1, $2, $3, $4, to_timestamp($5::bigint::double precision / 1000.0), \
to_timestamp($6::bigint::double precision / 1000.0), $7) \
ON CONFLICT (match_id) DO NOTHING RETURNING match_id";

pub const INSERT_MATCH_PARTICIPANT_SQL: &str = "\
INSERT INTO match_player (match_id, uuid, team, placement, elo_before, elo_after) \
VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT DO NOTHING";

/// Ensures a wallet row exists before a ledger change (queue before [`APPLY_COIN_CHANGE_SQL`]).
pub const ENSURE_WALLET_SQL: &str = "INSERT INTO wallet (uuid) VALUES ($1) ON CONFLICT (uuid) DO NOTHING";

/// Idempotent, atomic coin change: `coin_ledger`'s `UNIQUE (uuid, reason, ref)` deduplicates
/// replays, negative balances are rejected, and the wallet is updated only when a ledger row
/// was actually inserted.
pub const APPLY_COIN_CHANGE_SQL: &str = "\
WITH ins AS ( \
    INSERT INTO coin_ledger (uuid, delta, balance, reason, ref) \
    SELECT w.uuid, $2, w.coins + $2, $3, $4 FROM wallet w \
    WHERE w.uuid = $1 AND w.coins + $2 >= 0 \
    ON CONFLICT (uuid, reason, ref) DO NOTHING \
    RETURNING uuid, balance \
) \
UPDATE wallet w SET coins = ins.balance \
FROM ins WHERE w.uuid = ins.uuid";

/// Queues an idempotent coin change on the background writer.
pub fn write_coin_change(writer: &Writer, change: &CoinChange) {
    writer.write(ENSURE_WALLET_SQL, vec![Value::Uuid(change.uuid)]);
    writer.write(
        APPLY_COIN_CHANGE_SQL,
        vec![
            Value::Uuid(change.uuid),
            Value::BigInt(change.delta),
            Value::Text(change.reason.clone()),
            Value::Text(change.reference.clone()),
        ],
    );
}

/// Queues a completed match (`match_record` followed by every `match_player` and the per-player
/// `stat_counter` rows, `StatsRepository.record`) on the background writer. The row order matters:
/// `match_player.match_id` references `match_record.match_id`.
pub fn write_match(writer: &Writer, record: &MatchRecord) {
    writer.write(
        INSERT_MATCH_SQL,
        vec![
            Value::Uuid(record.match_id),
            Value::Text(record.mode.clone()),
            record.map.clone().map(Value::Text).unwrap_or(Value::Null),
            Value::Text(record.server.clone()),
            Value::BigInt(record.started_at_ms),
            Value::BigInt(record.ended_at_ms),
            Value::Json(record.data.clone()),
        ],
    );
    for p in &record.participants {
        writer.write(
            INSERT_MATCH_PARTICIPANT_SQL,
            vec![
                Value::Uuid(record.match_id),
                Value::Uuid(p.uuid),
                p.team.clone().map(Value::Text).unwrap_or(Value::Null),
                Value::Int(p.placement),
                p.elo_before.map(Value::Int).unwrap_or(Value::Null),
                p.elo_after.map(Value::Int).unwrap_or(Value::Null),
            ],
        );
    }
    for p in &record.participants {
        for (mode, stat, op, value) in &p.counters {
            crate::progress::write_stat_counter(writer, p.uuid, mode, stat, *op, *value);
        }
    }
}
