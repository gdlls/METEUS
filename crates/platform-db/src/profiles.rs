//! Player profiles, settings (`settings` jsonb), active punishments, and expiry-safe
//! cosmetic ownership checks.

use crate::ranks::{Rank, RankGrant, highest_active};
use crate::{Db, DbError, Value, Writer};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

/// Who can contact or invite the player.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Audience {
    #[default]
    All,
    Friends,
    None,
}

impl Audience {
    pub fn cycle(self) -> Self {
        match self {
            Audience::All => Audience::Friends,
            Audience::Friends => Audience::None,
            Audience::None => Audience::All,
        }
    }
}

fn default_true() -> bool {
    true
}

/// Per-player settings persisted in `players.settings` (drops the unused `show_guild` key).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerSettings {
    #[serde(default)]
    pub private_messages: Audience,
    #[serde(default)]
    pub friend_requests: Audience,
    #[serde(default)]
    pub party_invites: Audience,
    #[serde(default)]
    pub duel_requests: Audience,
    /// Shared by friend/party invitations, duels and team challenges. False opens the anvil.
    #[serde(default)]
    pub request_head_selection: bool,
    #[serde(default = "default_true")]
    pub chat_filter: bool,
    #[serde(default = "default_true")]
    pub mention_sound: bool,
    #[serde(default = "default_true")]
    pub show_tier: bool,
    #[serde(default = "default_true")]
    pub sound_effects: bool,
    #[serde(default = "default_true")]
    pub bow_hit_sound: bool,
    #[serde(default = "default_true")]
    pub chat_sound: bool,
    #[serde(default = "default_true")]
    pub particles: bool,
    #[serde(default = "default_true")]
    pub scoreboard: bool,
    #[serde(default)]
    pub hide_players: bool,
    #[serde(default = "default_true")]
    pub lobby_fly: bool,
    #[serde(default = "default_true")]
    pub only_same_kit: bool,
    #[serde(default = "default_true")]
    pub friend_join_notice: bool,
    /// Unknown keys from other/future versions are preserved on round-trip.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

impl Default for PlayerSettings {
    fn default() -> Self {
        Self {
            private_messages: Audience::All,
            friend_requests: Audience::All,
            party_invites: Audience::All,
            duel_requests: Audience::All,
            request_head_selection: false,
            chat_filter: true,
            mention_sound: true,
            show_tier: true,
            sound_effects: true,
            bow_hit_sound: true,
            chat_sound: true,
            particles: true,
            scoreboard: true,
            hide_players: false,
            lobby_fly: true,
            only_same_kit: true,
            friend_join_notice: true,
            extra: serde_json::Map::new(),
        }
    }
}

impl PlayerSettings {
    /// Parses `jsonb` settings safely, ignoring removed keys (`show_guild`) while falling back
    /// missing keys to METEUS defaults.
    pub fn from_json(v: &serde_json::Value) -> Self {
        let mut s: Self = serde_json::from_value(v.clone()).unwrap_or_default();
        s.extra.remove("show_guild");
        s
    }

    pub fn to_json(&self) -> serde_json::Value {
        serde_json::to_value(self).unwrap_or_else(|_| serde_json::json!({}))
    }
}

/// Active punishment record (`ban` or `mute`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivePunishment {
    pub id: i64,
    pub kind: String,
    pub reason: String,
    pub issued_by: Option<Uuid>,
    pub issued_at_ms: i64,
    pub expires_at_ms: Option<i64>,
}

impl ActivePunishment {
    pub fn is_active(&self, now_ms: i64) -> bool {
        self.expires_at_ms.is_none_or(|exp| exp > now_ms)
    }
}

/// Live profile loaded at login (`LOGIN_SQL`) and held in hub/instance memory.
#[derive(Clone, Debug)]
pub struct PlayerProfile {
    pub uuid: Uuid,
    pub name: String,
    pub nick: Option<String>,
    pub skin_value: Option<String>,
    pub skin_signature: Option<String>,
    pub settings: PlayerSettings,
    pub ranks: Vec<RankGrant>,
    pub coins: i64,
    /// Persisted `first_seen` timestamp in Unix ms (`None` only when unavailable).
    pub first_seen_ms: Option<i64>,
    /// True strictly when the PostgreSQL upsert created a brand-new row (`xmax = 0`).
    /// Prevents false-positive first-join fireworks when `first_seen` fails to read.
    pub is_first_join: bool,
    pub rules_agreed_at_ms: Option<i64>,
    pub blocked: HashSet<Uuid>,
    /// Active `ban` punishment loaded from `punishment` (`None` when not banned).
    pub active_ban: Option<ActivePunishment>,
    pub active_mute: Option<ActivePunishment>,
    pub owned_cosmetics: HashSet<String>,
    /// `type_key` (e.g. `"trail"`) -> `cosmetic_id`.
    pub equipped_cosmetics: HashMap<String, String>,
    /// Level experience per game (`stat_counter`, stat `xp`), read at login.
    pub game_xp: HashMap<String, i64>,
}

/// Cosmetic requirement resolver: returns `(price, required_rank, level_met)` for a cosmetic id.
pub type CosmeticLookup<'a> = dyn Fn(&str) -> Option<(i32, Rank, bool)> + 'a;

impl PlayerProfile {
    pub fn new(uuid: Uuid, name: impl Into<String>) -> Self {
        Self {
            uuid,
            name: name.into(),
            nick: None,
            skin_value: None,
            skin_signature: None,
            settings: PlayerSettings::default(),
            ranks: Vec::new(),
            coins: 0,
            first_seen_ms: None,
            is_first_join: false,
            rules_agreed_at_ms: None,
            blocked: HashSet::new(),
            active_ban: None,
            active_mute: None,
            owned_cosmetics: HashSet::new(),
            equipped_cosmetics: HashMap::new(),
            game_xp: HashMap::new(),
        }
    }

    pub fn active_rank(&self, now_ms: i64) -> Rank {
        highest_active(&self.ranks, now_ms)
    }

    pub fn display_name(&self) -> &str {
        self.nick
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&self.name)
    }

    /// Unified cosmetic ownership check:
    /// - Paid cosmetics (`price > 0`) require a persisted purchase (`owned_cosmetics`).
    /// - Free rank cosmetics (`price <= 0`) depend on the *currently active* rank at `now_ms`,
    ///   so expired ranks immediately stop granting them.
    pub fn owns_cosmetic(
        &self,
        cosmetic_id: &str,
        price: i32,
        required_rank: Rank,
        level_ok: bool,
        now_ms: i64,
    ) -> bool {
        if price <= 0 {
            self.active_rank(now_ms).is_at_least(required_rank) && level_ok
        } else {
            self.owned_cosmetics.contains(cosmetic_id)
        }
    }

    /// Returns the currently equipped cosmetic id for `kind` only if the player still owns
    /// (or holds the active rank for) that cosmetic at `now_ms`.
    pub fn effective_equipped(&self, kind: &str, lookup: &CosmeticLookup<'_>, now_ms: i64) -> Option<&str> {
        let id = self.equipped_cosmetics.get(kind)?;
        let (price, required_rank, level_ok) = lookup(id)?;
        self.owns_cosmetic(id, price, required_rank, level_ok, now_ms)
            .then_some(id.as_str())
    }

    /// Unequips any cosmetic whose rank requirement expired; returns removed type keys.
    pub fn prune_expired_cosmetics(&mut self, lookup: &CosmeticLookup<'_>, now_ms: i64) -> Vec<String> {
        let stale: Vec<String> = self
            .equipped_cosmetics
            .iter()
            .filter(|(_, id)| {
                lookup(id).is_none_or(|(price, rank, lvl)| !self.owns_cosmetic(id, price, rank, lvl, now_ms))
            })
            .map(|(k, _)| k.clone())
            .collect();
        for k in &stale {
            self.equipped_cosmetics.remove(k);
        }
        stale
    }
}

/// Login upsert returning `(xmax = 0)` as `is_first_join`, ensuring missing `first_seen` reads
/// never re-trigger first-join celebrations.
pub const LOGIN_UPSERT_SQL: &str = "\
WITH upserted AS ( \
    INSERT INTO players (uuid, name, skin_value, skin_signature, last_ip, last_seen) \
    VALUES ($1, $2, $3, $4, $5::inet, now()) \
    ON CONFLICT (uuid) DO UPDATE SET \
        name = EXCLUDED.name, \
        skin_value = COALESCE(EXCLUDED.skin_value, players.skin_value), \
        skin_signature = COALESCE(EXCLUDED.skin_signature, players.skin_signature), \
        last_ip = EXCLUDED.last_ip, \
        last_seen = now() \
    RETURNING uuid, name, nick, skin_value, skin_signature, settings, \
        (extract(epoch FROM first_seen) * 1000)::bigint AS first_seen_ms, \
        (xmax = 0) AS is_first_join, \
        (extract(epoch FROM rules_agreed_at) * 1000)::bigint AS rules_agreed_at_ms \
), wallet_row AS ( \
    INSERT INTO wallet (uuid) SELECT u.uuid FROM upserted u ON CONFLICT DO NOTHING \
) \
SELECT p.uuid, p.name, p.nick, p.skin_value, p.skin_signature, p.settings, \
       p.first_seen_ms, p.is_first_join, p.rules_agreed_at_ms, \
       coalesce((SELECT w.coins FROM wallet w WHERE w.uuid = p.uuid), 0) AS coins \
FROM upserted p";

pub const UPDATE_SETTINGS_SQL: &str = "UPDATE players SET settings = $2 WHERE uuid = $1";
pub const UPDATE_NICK_SQL: &str = "UPDATE players SET nick = $2 WHERE uuid = $1";
pub const RECORD_RULES_AGREED_SQL: &str =
    "UPDATE players SET rules_agreed_at = COALESCE(rules_agreed_at, now()) WHERE uuid = $1";
pub const UPSERT_RANK_SQL: &str = "\
INSERT INTO player_rank (uuid, rank, source, granted_by, expires_at) \
VALUES ($1, $2, $3, $4, CASE WHEN $5::bigint IS NULL THEN NULL ELSE to_timestamp($5::double precision / 1000.0) END) \
ON CONFLICT (uuid, rank) DO UPDATE SET \
    source = EXCLUDED.source, \
    granted_by = EXCLUDED.granted_by, \
    granted_at = now(), \
    expires_at = EXCLUDED.expires_at";
/// Makes `$2` the player's only network title in one statement (`default` = none). Historical
/// purchase rows (`vip`, ...) are kept; they grant nothing.
pub const SET_RANK_SQL: &str = "\
WITH gone AS ( \
    DELETE FROM player_rank WHERE uuid = $1::uuid AND rank <> $2::text \
      AND rank IN ('youtuber', 'moderator', 'admin', 'owner') \
) \
INSERT INTO player_rank (uuid, rank, source, granted_by) \
SELECT $1::uuid, $2::text, $3::text, $4::uuid WHERE $2::text <> 'default' \
ON CONFLICT (uuid, rank) DO UPDATE SET \
    source = EXCLUDED.source, \
    granted_by = EXCLUDED.granted_by, \
    granted_at = now(), \
    expires_at = NULL";
pub const REVOKE_RANK_SQL: &str = "DELETE FROM player_rank WHERE uuid = $1 AND rank = $2";

/// Ranks of a player loaded at login.
pub const LOGIN_RANKS_SQL: &str = "\
SELECT rank, source, granted_by, \
       (extract(epoch FROM expires_at) * 1000)::bigint AS expires_at_ms \
FROM player_rank WHERE uuid = $1";

/// Purchased cosmetics owned by a player loaded at login.
pub const LOGIN_OWNED_COSMETICS_SQL: &str = "SELECT cosmetic FROM cosmetic_owned WHERE uuid = $1";

/// Equipped cosmetics (`type` -> `cosmetic`) loaded at login.
pub const LOGIN_EQUIPPED_COSMETICS_SQL: &str = "SELECT type, cosmetic FROM cosmetic_equipped WHERE uuid = $1";

/// Records a cosmetic purchase (`cosmetic_owned`), idempotently.
pub const INSERT_COSMETIC_OWNED_SQL: &str = "\
INSERT INTO cosmetic_owned (uuid, cosmetic, source) VALUES ($1, $2, $3) \
ON CONFLICT (uuid, cosmetic) DO NOTHING";

/// Equips a cosmetic for its category (`cosmetic_equipped`), replacing any previous choice.
pub const UPSERT_COSMETIC_EQUIPPED_SQL: &str = "\
INSERT INTO cosmetic_equipped (uuid, type, cosmetic) VALUES ($1, $2, $3) \
ON CONFLICT (uuid, type) DO UPDATE SET cosmetic = EXCLUDED.cosmetic";

/// Clears the equipped cosmetic of one category.
pub const DELETE_COSMETIC_EQUIPPED_SQL: &str = "\
DELETE FROM cosmetic_equipped WHERE uuid = $1 AND type = $2";

/// Level experience per game loaded at login (level-locked cosmetics).
pub const LOGIN_GAME_XP_SQL: &str = "SELECT mode, value FROM stat_counter WHERE uuid = $1 AND stat = 'xp'";

/// The player who used a name (any case) most recently.
pub const FIND_PLAYER_BY_NAME_SQL: &str =
    "SELECT uuid, name FROM players WHERE lower(name) = lower($1) ORDER BY last_seen DESC LIMIT 1";

/// Players blocked by a player loaded at login.
pub const LOGIN_BLOCKS_SQL: &str = "SELECT blocked FROM block WHERE blocker = $1";

/// Active (`revoked_at IS NULL`, not expired) punishment of `kind` (`ban` or `mute`).
pub const ACTIVE_PUNISHMENT_SQL: &str = "\
SELECT id, kind, reason, issued_by, \
       (extract(epoch FROM issued_at) * 1000)::bigint AS issued_at_ms, \
       (extract(epoch FROM expires_at) * 1000)::bigint AS expires_at_ms \
FROM punishment \
WHERE uuid = $1 AND kind = $2 AND revoked_at IS NULL \
  AND (expires_at IS NULL OR expires_at > now()) \
ORDER BY issued_at DESC LIMIT 1";

/// Records a punishment (`ban`, `mute`, `kick`, `warn`) for a player UUID.
pub const INSERT_PUNISHMENT_SQL: &str = "\
INSERT INTO punishment (uuid, kind, reason, issued_by, issued_at, expires_at) \
VALUES ($1, $2, $3, $4, to_timestamp($5::bigint::double precision / 1000.0), \
CASE WHEN $6::bigint IS NULL THEN NULL ELSE to_timestamp($6::bigint::double precision / 1000.0) END)";

/// Revokes every active punishment of `kind` for a player.
pub const REVOKE_PUNISHMENT_SQL: &str = "\
UPDATE punishment SET revoked_at = now(), revoked_by = $3, revoke_reason = $4 \
WHERE uuid = $1 AND kind = $2 AND revoked_at IS NULL";

/// Persists a block relationship.
pub const INSERT_BLOCK_SQL: &str =
    "INSERT INTO block (blocker, blocked) VALUES ($1, $2) ON CONFLICT DO NOTHING";

/// Removes a block relationship.
pub const DELETE_BLOCK_SQL: &str = "DELETE FROM block WHERE blocker = $1 AND blocked = $2";

/// A player found by name for an offline rank change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KnownPlayer {
    pub uuid: Uuid,
    pub name: String,
    pub ranks: Vec<RankGrant>,
}

/// Finds the player who used `name` (any case) most recently, with their rank rows.
pub async fn find_player_by_name(db: &Db, name: &str) -> Result<Option<KnownPlayer>, DbError> {
    let client = db.client();
    let Some(row) = client.query_opt(FIND_PLAYER_BY_NAME_SQL, &[&name]).await? else {
        return Ok(None);
    };
    let mut player = KnownPlayer {
        uuid: row.get(0),
        name: row.get(1),
        ranks: Vec::new(),
    };
    for r in client.query(LOGIN_RANKS_SQL, &[&player.uuid]).await? {
        player.ranks.push(rank_grant_from_row(&r));
    }
    Ok(Some(player))
}

fn rank_grant_from_row(r: &tokio_postgres::Row) -> RankGrant {
    let raw: String = r.get(0);
    RankGrant {
        rank: Rank::from_storage(&raw).unwrap_or(Rank::Default),
        source: r.get(1),
        granted_by: r.get(2),
        expires_at_ms: r.get(3),
    }
}

/// Loads (upserting first) the complete live profile: settings, ranks, cosmetics, blocks,
/// wallet coins, and active ban/mute punishments.
pub async fn load_login_profile(
    db: &Db,
    uuid: Uuid,
    name: &str,
    skin_value: Option<&str>,
    skin_signature: Option<&str>,
    ip: std::net::IpAddr,
) -> Result<PlayerProfile, DbError> {
    let client = db.client();
    let params: [&(dyn tokio_postgres::types::ToSql + Sync); 5] =
        [&uuid, &name, &skin_value, &skin_signature, &ip];
    let row = client.query_one(LOGIN_UPSERT_SQL, &params).await?;
    let mut profile = PlayerProfile::new(uuid, row.get::<_, String>(1));
    profile.nick = row.get(2);
    profile.skin_value = row.get(3);
    profile.skin_signature = row.get(4);
    let settings: serde_json::Value = row.get(5);
    profile.settings = PlayerSettings::from_json(&settings);
    profile.first_seen_ms = row.get(6);
    profile.is_first_join = row.get(7);
    profile.rules_agreed_at_ms = row.get(8);
    profile.coins = row.get(9);

    for r in client.query(LOGIN_RANKS_SQL, &[&uuid]).await? {
        profile.ranks.push(rank_grant_from_row(&r));
    }
    for r in client.query(LOGIN_OWNED_COSMETICS_SQL, &[&uuid]).await? {
        profile.owned_cosmetics.insert(r.get(0));
    }
    for r in client.query(LOGIN_EQUIPPED_COSMETICS_SQL, &[&uuid]).await? {
        profile.equipped_cosmetics.insert(r.get(0), r.get(1));
    }
    for r in client.query(LOGIN_GAME_XP_SQL, &[&uuid]).await? {
        profile.game_xp.insert(r.get(0), r.get(1));
    }
    for r in client.query(LOGIN_BLOCKS_SQL, &[&uuid]).await? {
        profile.blocked.insert(r.get(0));
    }
    profile.active_ban = active_punishment(client, uuid, "ban").await?;
    profile.active_mute = active_punishment(client, uuid, "mute").await?;
    Ok(profile)
}

async fn active_punishment(
    client: &tokio_postgres::Client,
    uuid: Uuid,
    kind: &str,
) -> Result<Option<ActivePunishment>, DbError> {
    let row = client.query_opt(ACTIVE_PUNISHMENT_SQL, &[&uuid, &kind]).await?;
    Ok(row.map(|r| ActivePunishment {
        id: r.get(0),
        kind: r.get(1),
        reason: r.get(2),
        issued_by: r.get(3),
        issued_at_ms: r.get(4),
        expires_at_ms: r.get(5),
    }))
}

/// Queues a punishment insert on the background writer.
pub fn write_punishment(
    writer: &Writer,
    target: Uuid,
    kind: &str,
    reason: &str,
    issued_by: Option<Uuid>,
    issued_at_ms: i64,
    expires_at_ms: Option<i64>,
) {
    writer.write(
        INSERT_PUNISHMENT_SQL,
        vec![
            Value::Uuid(target),
            Value::Text(kind.to_owned()),
            Value::Text(reason.to_owned()),
            issued_by.map(Value::Uuid).unwrap_or(Value::Null),
            Value::BigInt(issued_at_ms),
            expires_at_ms.map(Value::BigInt).unwrap_or(Value::Null),
        ],
    );
}

/// Queues a punishment revoke on the background writer.
pub fn write_punishment_revoke(
    writer: &Writer,
    target: Uuid,
    kind: &str,
    revoked_by: Option<Uuid>,
    reason: &str,
) {
    writer.write(
        REVOKE_PUNISHMENT_SQL,
        vec![
            Value::Uuid(target),
            Value::Text(kind.to_owned()),
            revoked_by.map(Value::Uuid).unwrap_or(Value::Null),
            Value::Text(reason.to_owned()),
        ],
    );
}

/// Queues a settings update on the background writer.
pub fn write_settings(writer: &Writer, uuid: Uuid, settings: &PlayerSettings) {
    writer.write(
        UPDATE_SETTINGS_SQL,
        vec![Value::Uuid(uuid), Value::Json(settings.to_json())],
    );
}

/// Queues a nickname update on the background writer.
pub fn write_nick(writer: &Writer, uuid: Uuid, nick: Option<&str>) {
    writer.write(
        UPDATE_NICK_SQL,
        vec![
            Value::Uuid(uuid),
            nick.map(|n| Value::Text(n.to_owned())).unwrap_or(Value::Null),
        ],
    );
}

/// Queues the rules-agreed timestamp update on the background writer.
pub fn write_rules_agreed(writer: &Writer, uuid: Uuid) {
    writer.write(RECORD_RULES_AGREED_SQL, vec![Value::Uuid(uuid)]);
}

/// Queues a rank grant on the background writer.
pub fn write_rank_grant(writer: &Writer, uuid: Uuid, grant: &RankGrant) {
    writer.write(
        UPSERT_RANK_SQL,
        vec![
            Value::Uuid(uuid),
            Value::Text(grant.rank.id().to_owned()),
            Value::Text(grant.source.clone()),
            grant.granted_by.map(Value::Uuid).unwrap_or(Value::Null),
            grant.expires_at_ms.map(Value::BigInt).unwrap_or(Value::Null),
        ],
    );
}

/// Queues [`SET_RANK_SQL`]: `rank` replaces every other network title of the player.
pub fn write_rank_set(writer: &Writer, uuid: Uuid, rank: Rank, source: &str, granted_by: Option<Uuid>) {
    writer.write(
        SET_RANK_SQL,
        vec![
            Value::Uuid(uuid),
            Value::Text(rank.id().to_owned()),
            Value::Text(source.to_owned()),
            granted_by.map(Value::Uuid).unwrap_or(Value::Null),
        ],
    );
}

/// Queues a rank revoke on the background writer.
pub fn write_rank_revoke(writer: &Writer, uuid: Uuid, rank: Rank) {
    writer.write(
        REVOKE_RANK_SQL,
        vec![Value::Uuid(uuid), Value::Text(rank.id().to_owned())],
    );
}

/// Queues a block insert on the background writer.
pub fn write_block(writer: &Writer, blocker: Uuid, blocked: Uuid) {
    writer.write(INSERT_BLOCK_SQL, vec![Value::Uuid(blocker), Value::Uuid(blocked)]);
}

/// Queues a block delete on the background writer.
pub fn write_unblock(writer: &Writer, blocker: Uuid, blocked: Uuid) {
    writer.write(DELETE_BLOCK_SQL, vec![Value::Uuid(blocker), Value::Uuid(blocked)]);
}

/// Queues a cosmetic ownership grant on the background writer.
pub fn write_cosmetic_owned(writer: &Writer, uuid: Uuid, cosmetic: &str, source: &str) {
    writer.write(
        INSERT_COSMETIC_OWNED_SQL,
        vec![
            Value::Uuid(uuid),
            Value::Text(cosmetic.to_owned()),
            Value::Text(source.to_owned()),
        ],
    );
}

/// Queues a cosmetic equip on the background writer.
pub fn write_cosmetic_equipped(writer: &Writer, uuid: Uuid, kind: &str, cosmetic: &str) {
    writer.write(
        UPSERT_COSMETIC_EQUIPPED_SQL,
        vec![
            Value::Uuid(uuid),
            Value::Text(kind.to_owned()),
            Value::Text(cosmetic.to_owned()),
        ],
    );
}

/// Queues a cosmetic unequip on the background writer.
pub fn write_cosmetic_unequipped(writer: &Writer, uuid: Uuid, kind: &str) {
    writer.write(
        DELETE_COSMETIC_EQUIPPED_SQL,
        vec![Value::Uuid(uuid), Value::Text(kind.to_owned())],
    );
}
