//! Economy ledger (idempotent rewards/purchases), stat counters, and match recording.

use crate::{Value, Write, Writer};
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
    seen: HashMap<Uuid, HashSet<(String, String)>>,
    recorded_matches: HashSet<Uuid>,
}

impl CoinLedger {
    pub fn balance(&self, uuid: Uuid) -> i64 {
        self.balances.get(&uuid).copied().unwrap_or(0)
    }

    pub fn set_balance(&mut self, uuid: Uuid, coins: i64) {
        self.balances.insert(uuid, coins.max(0));
    }

    /// Drops everything held for a player whose state is stored in PostgreSQL.
    pub fn forget(&mut self, uuid: Uuid) {
        self.balances.remove(&uuid);
        self.seen.remove(&uuid);
    }

    /// Applies one debit or credit keyed by `(uuid, reason, reference)`.
    pub fn apply(&mut self, change: CoinChange) -> LedgerOutcome {
        let key = (change.reason, change.reference);
        if self
            .seen
            .get(&change.uuid)
            .is_some_and(|keys| keys.contains(&key))
        {
            return LedgerOutcome::Duplicate;
        }
        let cur = self.balance(change.uuid);
        let next = cur.saturating_add(change.delta);
        if next < 0 {
            return LedgerOutcome::InsufficientFunds;
        }
        self.seen.entry(change.uuid).or_default().insert(key);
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

pub const INSERT_MATCH_SQL: &str = "\
INSERT INTO match_record (match_id, mode, map, server, started_at, ended_at, data) \
VALUES ($1, $2, $3, $4, to_timestamp($5::bigint::double precision / 1000.0), \
to_timestamp($6::bigint::double precision / 1000.0), $7) \
ON CONFLICT (match_id) DO NOTHING RETURNING match_id";

pub const INSERT_MATCH_PARTICIPANT_SQL: &str = "\
INSERT INTO match_player (match_id, uuid, team, placement, elo_before, elo_after) \
VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT DO NOTHING";

/// Rating after a match: `peak`, `games` (the placement count) and `wins` follow
/// `StatsRepository.record`.
pub const UPSERT_RATING_SQL: &str = "\
INSERT INTO rating (uuid, mode, elo, peak, games, wins) VALUES ($1, $2, $3::int, $3::int, 1, $4::int) \
ON CONFLICT (uuid, mode) DO UPDATE SET elo = EXCLUDED.elo, \
    peak = GREATEST(rating.peak, EXCLUDED.elo), \
    games = rating.games + 1, \
    wins = rating.wins + EXCLUDED.wins";

/// Ensures a wallet row exists before a ledger change (queue before [`APPLY_COIN_CHANGE_SQL`]).
pub const ENSURE_WALLET_SQL: &str = "INSERT INTO wallet (uuid) VALUES ($1) ON CONFLICT (uuid) DO NOTHING";

/// Idempotent, atomic coin change: `coin_ledger`'s `UNIQUE (uuid, reason, ref)` deduplicates
/// replays, negative balances are rejected, and the wallet is updated only when a ledger row
/// was actually inserted. The wallet row is locked first, so a change made elsewhere (a web shop)
/// at the same moment is not overwritten.
pub const APPLY_COIN_CHANGE_SQL: &str = "\
WITH w AS MATERIALIZED ( \
    SELECT uuid, coins FROM wallet WHERE uuid = $1 FOR UPDATE \
), ins AS ( \
    INSERT INTO coin_ledger (uuid, delta, balance, reason, ref) \
    SELECT w.uuid, $2::bigint, w.coins + $2::bigint, $3, $4 FROM w \
    WHERE w.coins + $2::bigint >= 0 \
    ON CONFLICT (uuid, reason, ref) DO NOTHING \
    RETURNING uuid, balance \
) \
UPDATE wallet SET coins = ins.balance \
FROM ins WHERE wallet.uuid = ins.uuid";

/// A cosmetic purchase (`CosmeticRepository.buy`) as one statement: the ledger row keyed
/// `(uuid, 'cosmetic', id)`, the wallet and the ownership change together. Without enough coins
/// nothing changes. A purchase that was paid earlier but lost its ownership row gets the row back
/// without a second charge.
pub const PURCHASE_COSMETIC_SQL: &str = "\
WITH w AS MATERIALIZED ( \
    SELECT uuid, coins FROM wallet WHERE uuid = $1 FOR UPDATE \
), paid_before AS ( \
    SELECT 1 FROM coin_ledger WHERE uuid = $1 AND reason = 'cosmetic' AND ref = $2 \
), owned_before AS ( \
    SELECT 1 FROM cosmetic_owned WHERE uuid = $1 AND cosmetic = $2 \
), paid AS ( \
    INSERT INTO coin_ledger (uuid, delta, balance, reason, ref) \
    SELECT w.uuid, -$3::bigint, w.coins - $3::bigint, 'cosmetic', $2 FROM w \
    WHERE w.coins >= $3::bigint AND $3::bigint > 0 \
      AND NOT EXISTS (SELECT 1 FROM owned_before) \
    ON CONFLICT (uuid, reason, ref) DO NOTHING \
    RETURNING uuid, balance \
), charged AS ( \
    UPDATE wallet SET coins = paid.balance FROM paid WHERE wallet.uuid = paid.uuid \
) \
INSERT INTO cosmetic_owned (uuid, cosmetic, source) \
SELECT $1, $2, 'purchase' \
WHERE $3::bigint <= 0 OR EXISTS (SELECT 1 FROM paid) OR EXISTS (SELECT 1 FROM paid_before) \
ON CONFLICT (uuid, cosmetic) DO NOTHING";

/// Equips a cosmetic only when the player owns it (the second half of a purchase).
pub const EQUIP_OWNED_COSMETIC_SQL: &str = "\
INSERT INTO cosmetic_equipped (uuid, type, cosmetic) \
SELECT uuid, $2, cosmetic FROM cosmetic_owned WHERE uuid = $1 AND cosmetic = $3 \
ON CONFLICT (uuid, type) DO UPDATE SET cosmetic = EXCLUDED.cosmetic";

fn ensure_wallet(uuid: Uuid) -> Write {
    Write::new(ENSURE_WALLET_SQL, vec![Value::Uuid(uuid)])
}

/// Queues an idempotent coin change on the background writer.
pub fn write_coin_change(writer: &Writer, change: &CoinChange) {
    writer.write_atomic(vec![
        ensure_wallet(change.uuid),
        Write::new(
            APPLY_COIN_CHANGE_SQL,
            vec![
                Value::Uuid(change.uuid),
                Value::BigInt(change.delta),
                Value::Text(change.reason.clone()),
                Value::Text(change.reference.clone()),
            ],
        ),
    ]);
}

/// Queues a cosmetic purchase: coins, ownership and the equipped slot in one transaction.
pub fn write_cosmetic_purchase(writer: &Writer, uuid: Uuid, kind: &str, cosmetic: &str, price: i64) {
    writer.write_atomic(vec![
        ensure_wallet(uuid),
        Write::new(
            PURCHASE_COSMETIC_SQL,
            vec![
                Value::Uuid(uuid),
                Value::Text(cosmetic.to_owned()),
                Value::BigInt(price),
            ],
        ),
        Write::new(
            EQUIP_OWNED_COSMETIC_SQL,
            vec![
                Value::Uuid(uuid),
                Value::Text(kind.to_owned()),
                Value::Text(cosmetic.to_owned()),
            ],
        ),
    ]);
}

/// Queues a completed match (`StatsRepository.record`) as one guarded unit: `match_record` first,
/// then every `match_player`, `rating` and `stat_counter` row. A match id that is already recorded
/// changes nothing, so a retried or replayed result never adds its counters twice. The order
/// matters: `match_player.match_id` references `match_record.match_id`.
pub fn write_match(writer: &Writer, record: &MatchRecord) {
    let mut writes = vec![Write::new(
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
    )];
    for p in &record.participants {
        writes.push(Write::new(
            INSERT_MATCH_PARTICIPANT_SQL,
            vec![
                Value::Uuid(record.match_id),
                Value::Uuid(p.uuid),
                p.team.clone().map(Value::Text).unwrap_or(Value::Null),
                Value::Int(p.placement),
                p.elo_before.map(Value::Int).unwrap_or(Value::Null),
                p.elo_after.map(Value::Int).unwrap_or(Value::Null),
            ],
        ));
    }
    for p in &record.participants {
        if let Some(elo) = p.elo_after {
            writes.push(Write::new(
                UPSERT_RATING_SQL,
                vec![
                    Value::Uuid(p.uuid),
                    Value::Text(record.mode.clone()),
                    // `rating.elo` has a range check.
                    Value::Int(elo.clamp(0, 5000)),
                    Value::Int(i32::from(p.won)),
                ],
            ));
        }
        for (mode, stat, op, value) in &p.counters {
            writes.push(crate::progress::stat_counter_write(
                p.uuid, mode, stat, *op, *value,
            ));
        }
    }
    writer.write_guarded(writes);
}
