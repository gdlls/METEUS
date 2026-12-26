//! PvP persistence: Glicko-2 ratings, kill statistics, the kill log, kit layouts and
//! calibration state. The game keeps the whole population in memory (seats and leaderboards
//! need it), so everything is loaded once at boot and written through [`Writer`] afterwards.

use crate::{Db, DbError, Value, Writer};
use std::collections::HashMap;
use uuid::Uuid;

/// Finished matches kept in memory for the history menu.
pub const HISTORY_LIMIT: i64 = 5_000;

#[derive(Clone, Debug, PartialEq)]
pub struct GlickoRow {
    pub uuid: Uuid,
    pub kit: String,
    pub rating: f64,
    pub rd: f64,
    pub volatility: f64,
    pub wins: i32,
    pub losses: i32,
    pub streak: i32,
    pub best_streak: i32,
    pub last_played_ms: i64,
    pub tier_state: i32,
    pub peak_tier: i32,
    pub peak_rating: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MatchRow {
    pub data: serde_json::Value,
    pub ended_at_ms: i64,
}

/// Everything [`load`] returns.
#[derive(Clone, Debug, Default)]
pub struct PvpData {
    pub glicko: Vec<GlickoRow>,
    /// `(player, stats, selected kit)`.
    pub players: Vec<(Uuid, serde_json::Value, Option<String>)>,
    /// `(player, kit, layout)`; the caller validates and must not overwrite broken rows.
    pub layouts: Vec<(Uuid, String, serde_json::Value)>,
    /// `(player, preset 1..=6, contents)`; 0 is a kit of the first editor.
    pub vanilla: Vec<(Uuid, i32, serde_json::Value)>,
    /// `(killer, epoch hour, kills, best streak)` of the last 366 days.
    pub kills: Vec<(Uuid, i64, i64, i32)>,
    /// Oldest first.
    pub history: Vec<MatchRow>,
    pub state: HashMap<String, serde_json::Value>,
    pub names: HashMap<Uuid, String>,
}

pub const LOAD_GLICKO_SQL: &str = "\
SELECT uuid, kit, rating, rd, volatility, wins, losses, streak, best_streak, last_played_ms, \
tier_state, peak_tier, peak_rating FROM pvp_glicko";
pub const LOAD_PLAYERS_SQL: &str = "SELECT uuid, stats, selected_kit FROM pvp_player";
pub const LOAD_LAYOUTS_SQL: &str = "SELECT uuid, kit, layout FROM pvp_kit_layout";
pub const LOAD_VANILLA_SQL: &str = "SELECT uuid, slot, contents FROM custom_kit";
pub const PRUNE_KILLS_SQL: &str = "DELETE FROM pvp_kill_log WHERE at < now() - interval '366 days'";
pub const LOAD_KILLS_SQL: &str = "\
SELECT killer, floor(extract(epoch FROM at) / 3600)::bigint AS hour, count(*) AS kills, \
max(streak) AS streak FROM pvp_kill_log GROUP BY 1, 2";
pub const LOAD_HISTORY_SQL: &str = "\
SELECT data, (extract(epoch FROM ended_at) * 1000)::bigint AS ended_at_ms FROM match_record \
WHERE server = 'pvp_ffa' AND data ? 'winner' ORDER BY ended_at DESC LIMIT $1";
pub const LOAD_STATE_SQL: &str = "SELECT key, value FROM pvp_state";
pub const LOAD_NAMES_SQL: &str = "\
SELECT p.uuid, p.name FROM players p WHERE EXISTS (SELECT 1 FROM pvp_player s WHERE s.uuid = p.uuid) \
OR EXISTS (SELECT 1 FROM pvp_glicko g WHERE g.uuid = p.uuid)";

pub const UPSERT_GLICKO_SQL: &str = "\
INSERT INTO pvp_glicko (uuid, kit, rating, rd, volatility, placements, games, wins, losses, streak, \
best_streak, last_played_ms, tier_state, peak_tier, peak_rating) \
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15) \
ON CONFLICT (uuid, kit) DO UPDATE SET rating = EXCLUDED.rating, rd = EXCLUDED.rd, \
volatility = EXCLUDED.volatility, placements = EXCLUDED.placements, games = EXCLUDED.games, \
wins = EXCLUDED.wins, losses = EXCLUDED.losses, streak = EXCLUDED.streak, \
best_streak = EXCLUDED.best_streak, last_played_ms = EXCLUDED.last_played_ms, \
tier_state = EXCLUDED.tier_state, peak_tier = EXCLUDED.peak_tier, peak_rating = EXCLUDED.peak_rating";
pub const UPSERT_STATS_SQL: &str = "\
INSERT INTO pvp_player (uuid, stats) VALUES ($1, $2) \
ON CONFLICT (uuid) DO UPDATE SET stats = EXCLUDED.stats";
pub const UPSERT_SELECTED_KIT_SQL: &str = "\
INSERT INTO pvp_player (uuid, selected_kit) VALUES ($1, $2) \
ON CONFLICT (uuid) DO UPDATE SET selected_kit = EXCLUDED.selected_kit";
pub const INSERT_KILL_SQL: &str = "\
INSERT INTO pvp_kill_log (kill_id, at, killer, victim, streak) \
VALUES ($1, to_timestamp($2::bigint::double precision / 1000.0), $3, $4, $5) \
ON CONFLICT (kill_id) DO NOTHING";
pub const UPSERT_LAYOUT_SQL: &str = "\
INSERT INTO pvp_kit_layout (uuid, kit, layout) VALUES ($1, $2, $3) \
ON CONFLICT (uuid, kit) DO UPDATE SET layout = EXCLUDED.layout";
pub const UPSERT_VANILLA_SQL: &str = "\
INSERT INTO custom_kit (uuid, slot, name, contents) VALUES ($1, $2, $3, $4) \
ON CONFLICT (uuid, slot) DO UPDATE SET name = EXCLUDED.name, contents = EXCLUDED.contents, \
updated_at = now()";
pub const DELETE_VANILLA_SQL: &str = "DELETE FROM custom_kit WHERE uuid = $1 AND slot = $2";
pub const DELETE_LAYOUT_SQL: &str = "DELETE FROM pvp_kit_layout WHERE uuid = $1 AND kit = $2";
pub const DELETE_GLICKO_SQL: &str = "DELETE FROM pvp_glicko WHERE uuid = $1 AND kit = $2";
pub const UPSERT_STATE_SQL: &str = "\
INSERT INTO pvp_state (key, value) VALUES ($1, $2) \
ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value";

pub async fn load(db: &Db) -> Result<PvpData, DbError> {
    let c = db.client();
    c.execute(PRUNE_KILLS_SQL, &[]).await?;
    let mut out = PvpData::default();
    for r in c.query(LOAD_GLICKO_SQL, &[]).await? {
        out.glicko.push(GlickoRow {
            uuid: r.get(0),
            kit: r.get(1),
            rating: r.get(2),
            rd: r.get(3),
            volatility: r.get(4),
            wins: r.get(5),
            losses: r.get(6),
            streak: r.get(7),
            best_streak: r.get(8),
            last_played_ms: r.get(9),
            tier_state: r.get(10),
            peak_tier: r.get(11),
            peak_rating: r.get(12),
        });
    }
    for r in c.query(LOAD_PLAYERS_SQL, &[]).await? {
        out.players.push((r.get(0), r.get(1), r.get(2)));
    }
    for r in c.query(LOAD_LAYOUTS_SQL, &[]).await? {
        out.layouts.push((r.get(0), r.get(1), r.get(2)));
    }
    for r in c.query(LOAD_VANILLA_SQL, &[]).await? {
        out.vanilla.push((r.get(0), r.get(1), r.get(2)));
    }
    for r in c.query(LOAD_KILLS_SQL, &[]).await? {
        out.kills.push((r.get(0), r.get(1), r.get(2), r.get(3)));
    }
    for r in c.query(LOAD_HISTORY_SQL, &[&HISTORY_LIMIT]).await? {
        out.history.push(MatchRow {
            data: r.get(0),
            ended_at_ms: r.get(1),
        });
    }
    out.history.reverse();
    for r in c.query(LOAD_STATE_SQL, &[]).await? {
        out.state.insert(r.get(0), r.get(1));
    }
    for r in c.query(LOAD_NAMES_SQL, &[]).await? {
        out.names.insert(r.get(0), r.get(1));
    }
    Ok(out)
}

pub fn write_glicko(writer: &Writer, row: &GlickoRow, placement_matches: i32) {
    let games = row.wins + row.losses;
    writer.write(
        UPSERT_GLICKO_SQL,
        vec![
            Value::Uuid(row.uuid),
            Value::Text(row.kit.clone()),
            Value::Double(row.rating),
            Value::Double(row.rd),
            Value::Double(row.volatility),
            Value::Int(games.min(placement_matches)),
            Value::Int(games),
            Value::Int(row.wins),
            Value::Int(row.losses),
            Value::Int(row.streak),
            Value::Int(row.best_streak),
            Value::BigInt(row.last_played_ms),
            Value::Int(row.tier_state),
            Value::Int(row.peak_tier),
            Value::Double(row.peak_rating),
        ],
    );
}

pub fn write_stats(writer: &Writer, player: Uuid, stats: serde_json::Value) {
    writer.write(UPSERT_STATS_SQL, vec![Value::Uuid(player), Value::Json(stats)]);
}

pub fn write_selected_kit(writer: &Writer, player: Uuid, kit: &str) {
    writer.write(
        UPSERT_SELECTED_KIT_SQL,
        vec![Value::Uuid(player), Value::Text(kit.to_owned())],
    );
}

pub fn write_kill(writer: &Writer, kill_id: Uuid, at_ms: i64, killer: Uuid, victim: Uuid, streak: i32) {
    writer.write(
        INSERT_KILL_SQL,
        vec![
            Value::Uuid(kill_id),
            Value::BigInt(at_ms),
            Value::Uuid(killer),
            Value::Uuid(victim),
            Value::Int(streak),
        ],
    );
}

pub fn write_layout(writer: &Writer, player: Uuid, kit: &str, layout: serde_json::Value) {
    writer.write(
        UPSERT_LAYOUT_SQL,
        vec![
            Value::Uuid(player),
            Value::Text(kit.to_owned()),
            Value::Json(layout),
        ],
    );
}

pub fn write_vanilla(writer: &Writer, player: Uuid, slot: i32, name: &str, contents: serde_json::Value) {
    writer.write(
        UPSERT_VANILLA_SQL,
        vec![
            Value::Uuid(player),
            Value::Int(slot),
            Value::Text(name.to_owned()),
            Value::Json(contents),
        ],
    );
}

pub fn delete_vanilla(writer: &Writer, player: Uuid, slot: i32) {
    writer.write(DELETE_VANILLA_SQL, vec![Value::Uuid(player), Value::Int(slot)]);
}

pub fn delete_layout(writer: &Writer, player: Uuid, kit: &str) {
    writer.write(
        DELETE_LAYOUT_SQL,
        vec![Value::Uuid(player), Value::Text(kit.to_owned())],
    );
}

pub fn delete_glicko(writer: &Writer, player: Uuid, kit: &str) {
    writer.write(
        DELETE_GLICKO_SQL,
        vec![Value::Uuid(player), Value::Text(kit.to_owned())],
    );
}

pub fn write_state(writer: &Writer, key: &str, value: serde_json::Value) {
    writer.write(
        UPSERT_STATE_SQL,
        vec![Value::Text(key.to_owned()), Value::Json(value)],
    );
}
