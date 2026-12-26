//! PostgreSQL access for METEUS.
//!
//! - [`migrate`]: embedded SQL migrations applied in order at startup under a PostgreSQL
//!   advisory lock (several processes may start at once), each in its own transaction, with a
//!   checksum so an edited, already applied migration is refused instead of silently skipped.
//! - [`Writer`]: fire-and-forget writes from the game, batched into one transaction per
//!   flush (every 50 ms or 256 writes). When the database is unreachable the batch goes to a
//!   spool file and is replayed once it is back, so match results are never lost (the Java
//!   `MatchRecorder` behaviour). The game never waits on the database.
//!
//! Statements are validated at startup with [`Db::check`] (prepared against the live schema),
//! which catches SQL errors before any game runs.

use std::sync::Arc;
use std::time::Duration;
use tokio_postgres::types::ToSql;
use tokio_postgres::{Client, NoTls};

pub mod economy;
pub mod profiles;
pub mod progress;
pub mod pvp;
pub mod ranks;
pub mod social;
pub mod writer;

pub use writer::{Durability, Write, Writer, start_writer};

/// Connection settings. The password is never logged.
#[derive(Clone)]
pub struct DbConfig {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub password: String,
    pub dbname: String,
    /// Schema all tables live in (`search_path`).
    pub schema: String,
}

impl std::fmt::Debug for DbConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "DbConfig({}@{}:{}/{} schema {})",
            self.user, self.host, self.port, self.dbname, self.schema
        )
    }
}

#[derive(Debug)]
pub struct DbError(pub String);

impl std::fmt::Display for DbError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "database: {}", self.0)
    }
}

impl std::error::Error for DbError {}

impl From<tokio_postgres::Error> for DbError {
    fn from(e: tokio_postgres::Error) -> Self {
        DbError(e.to_string())
    }
}

/// A migration compiled into the binary.
pub struct Migration {
    pub version: i32,
    pub name: &'static str,
    pub sql: &'static str,
}

/// The migrations of this build, in order.
pub const MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        name: "core",
        sql: include_str!("../migrations/V001__core.sql"),
    },
    Migration {
        version: 2,
        name: "platform",
        sql: include_str!("../migrations/V002__platform.sql"),
    },
    Migration {
        version: 3,
        name: "writer",
        sql: include_str!("../migrations/V003__writer.sql"),
    },
    Migration {
        version: 10,
        name: "pvp_state",
        sql: include_str!("../migrations/V010__pvp_state.sql"),
    },
];

/// FNV-1a over the SQL text: detects edits to applied migrations.
fn checksum(sql: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in sql.replace("\r\n", "\n").bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

fn quote_ident(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "\"\""))
}

/// A connected client.
pub struct Db {
    client: Client,
    cfg: DbConfig,
}

impl Db {
    pub async fn connect(cfg: &DbConfig) -> Result<Db, DbError> {
        let mut pg = tokio_postgres::Config::new();
        pg.host(&cfg.host)
            .port(cfg.port)
            .user(&cfg.user)
            .password(&cfg.password)
            .dbname(&cfg.dbname)
            .application_name("meteus")
            .connect_timeout(Duration::from_secs(5))
            .keepalives_idle(Duration::from_secs(30));
        let (client, connection) = pg.connect(NoTls).await?;
        tokio::spawn(async move {
            if let Err(e) = connection.await {
                tracing::warn!("database connection ended: {e}");
            }
        });
        let schema = quote_ident(&cfg.schema);
        // `CREATE SCHEMA IF NOT EXISTS` needs the CREATE privilege even when the schema is there,
        // and two processes starting at once can both try to create it.
        let exists = "SELECT 1 FROM pg_namespace WHERE nspname = $1";
        if client.query_opt(exists, &[&cfg.schema]).await?.is_none()
            && let Err(e) = client
                .batch_execute(&format!("CREATE SCHEMA IF NOT EXISTS {schema}"))
                .await
            && client.query_opt(exists, &[&cfg.schema]).await?.is_none()
        {
            return Err(e.into());
        }
        client
            .batch_execute(&format!("SET search_path TO {schema}"))
            .await?;
        Ok(Db {
            client,
            cfg: cfg.clone(),
        })
    }

    pub(crate) fn client_mut(&mut self) -> &mut Client {
        &mut self.client
    }

    pub fn client(&self) -> &Client {
        &self.client
    }

    pub fn is_closed(&self) -> bool {
        self.client.is_closed()
    }

    /// Prepares every statement against the live schema; the first broken one is an error.
    pub async fn check(&self, statements: &[&str]) -> Result<(), DbError> {
        for s in statements {
            self.client
                .prepare(s)
                .await
                .map_err(|e| DbError(format!("{e} in: {s}")))?;
        }
        Ok(())
    }
}

/// Every statement the game runtime prepares, validated at startup with [`Db::check`].
pub const RUNTIME_SQL: &[&str] = &[
    profiles::LOGIN_UPSERT_SQL,
    profiles::PROFILE_SQL,
    profiles::FIND_PLAYER_SQL,
    profiles::ENSURE_PLAYER_SQL,
    profiles::MERGE_SETTINGS_SQL,
    profiles::LOGIN_RANKS_SQL,
    profiles::LOGIN_OWNED_COSMETICS_SQL,
    profiles::LOGIN_EQUIPPED_COSMETICS_SQL,
    profiles::LOGIN_BLOCKS_SQL,
    profiles::LOGIN_GAME_XP_SQL,
    profiles::FIND_PLAYER_BY_NAME_SQL,
    profiles::SET_RANK_SQL,
    profiles::ACTIVE_PUNISHMENT_SQL,
    profiles::INSERT_PUNISHMENT_SQL,
    profiles::REVOKE_PUNISHMENT_SQL,
    profiles::UPDATE_SETTINGS_SQL,
    profiles::UPDATE_NICK_SQL,
    profiles::RECORD_RULES_AGREED_SQL,
    profiles::CLEAR_RULES_AGREED_SQL,
    profiles::UPSERT_RANK_SQL,
    profiles::REVOKE_RANK_SQL,
    profiles::INSERT_BLOCK_SQL,
    profiles::DELETE_BLOCK_SQL,
    profiles::INSERT_COSMETIC_OWNED_SQL,
    profiles::UPSERT_COSMETIC_EQUIPPED_SQL,
    profiles::DELETE_COSMETIC_EQUIPPED_SQL,
    economy::ENSURE_WALLET_SQL,
    economy::APPLY_COIN_CHANGE_SQL,
    economy::PURCHASE_COSMETIC_SQL,
    economy::EQUIP_OWNED_COSMETIC_SQL,
    economy::UPSERT_RATING_SQL,
    economy::INSERT_MATCH_SQL,
    economy::INSERT_MATCH_PARTICIPANT_SQL,
    progress::QUEST_ADD_SQL,
    progress::QUEST_COMPLETE_SQL,
    progress::QUEST_CHALLENGE_SQL,
    progress::PARKOUR_BEST_SQL,
    progress::STAT_COUNTER_ADD_SQL,
    progress::STAT_COUNTER_MAX_SQL,
    progress::STAT_COUNTER_MIN_SQL,
    progress::STAT_COUNTER_SET_SQL,
    progress::BW_LEVEL_ADD_XP_SQL,
    progress::LOAD_QUESTS_SQL,
    progress::LOAD_RATINGS_SQL,
    progress::LOAD_COUNTERS_SQL,
    progress::LOAD_PARKOUR_SQL,
    progress::LOAD_BW_XP_SQL,
    progress::LOAD_BOARD_NAMES_SQL,
    social::LOAD_FRIENDS_SQL,
    social::LOAD_REQUESTS_SQL,
    social::INSERT_REQUEST_SQL,
    social::DELETE_REQUEST_SQL,
    social::DELETE_REQUESTS_BETWEEN_SQL,
    social::INSERT_FRIEND_SQL,
    social::DELETE_FRIEND_SQL,
    social::INSERT_REPORT_SQL,
    social::OPEN_REPORTS_SQL,
    social::HANDLE_REPORT_SQL,
    pvp::LOAD_GLICKO_SQL,
    pvp::LOAD_PLAYERS_SQL,
    pvp::LOAD_LAYOUTS_SQL,
    pvp::LOAD_VANILLA_SQL,
    pvp::PRUNE_KILLS_SQL,
    pvp::LOAD_KILLS_SQL,
    pvp::LOAD_HISTORY_SQL,
    pvp::LOAD_STATE_SQL,
    pvp::LOAD_NAMES_SQL,
    pvp::UPSERT_GLICKO_SQL,
    pvp::UPSERT_STATS_SQL,
    pvp::UPSERT_SELECTED_KIT_SQL,
    pvp::INSERT_KILL_SQL,
    pvp::UPSERT_LAYOUT_SQL,
    pvp::UPSERT_VANILLA_SQL,
    pvp::DELETE_VANILLA_SQL,
    pvp::DELETE_LAYOUT_SQL,
    pvp::DELETE_GLICKO_SQL,
    pvp::UPSERT_STATE_SQL,
];

/// Read/write PostgreSQL handle shared by the server runtime: login reads use a [`Db`] that is
/// reconnected when it drops, while gameplay writes go through the non-blocking [`Writer`].
pub struct DbHandle {
    cfg: DbConfig,
    reader: tokio::sync::Mutex<Reader>,
    writer: Writer,
    /// The runtime the handle was made on, for reads started from simulation threads.
    runtime: tokio::runtime::Handle,
}

struct Reader {
    db: Option<Arc<Db>>,
    failed_at: Option<tokio::time::Instant>,
}

/// A database outage must not make every login wait for its own connection timeout.
const RECONNECT_AFTER: Duration = Duration::from_secs(2);
const READ_TIMEOUT: Duration = Duration::from_secs(5);

impl DbHandle {
    /// Must be called inside the tokio runtime.
    pub fn new(db: Db, writer: Writer) -> Self {
        Self {
            cfg: db.cfg.clone(),
            reader: tokio::sync::Mutex::new(Reader {
                db: Some(Arc::new(db)),
                failed_at: None,
            }),
            writer,
            runtime: tokio::runtime::Handle::current(),
        }
    }

    pub fn writer(&self) -> &Writer {
        &self.writer
    }

    /// Runs a read in the background from a thread outside the async runtime.
    pub fn spawn(&self, work: impl Future<Output = ()> + Send + 'static) {
        self.runtime.spawn(work);
    }

    /// Makes every queued write durable (database, or disk spool during an outage).
    pub async fn flush(&self) -> Result<Durability, DbError> {
        self.writer.flush().await
    }

    /// Clean shutdown: flushes every queued write and stops the writer. See [`Writer::close`].
    pub async fn close(&self) -> Result<Durability, DbError> {
        self.writer.close().await
    }

    /// The open read connection, reconnecting when the server dropped the previous one.
    pub async fn reader(&self) -> Result<Arc<Db>, DbError> {
        let mut reader = self.reader.lock().await;
        if let Some(db) = reader.db.as_ref().filter(|db| !db.is_closed()) {
            return Ok(db.clone());
        }
        if reader.failed_at.is_some_and(|t| t.elapsed() < RECONNECT_AFTER) {
            return Err(DbError("unreachable".into()));
        }
        match Db::connect(&self.cfg).await {
            Ok(db) => {
                let db = Arc::new(db);
                *reader = Reader {
                    db: Some(db.clone()),
                    failed_at: None,
                };
                Ok(db)
            }
            Err(e) => {
                *reader = Reader {
                    db: None,
                    failed_at: Some(tokio::time::Instant::now()),
                };
                Err(e)
            }
        }
    }

    /// Runs a read on the shared connection. A connection the server closed meanwhile is replaced
    /// once, and one that does not answer is given up so the next read opens a new one.
    pub async fn read<T, F>(&self, query: impl Fn(Arc<Db>) -> F) -> Result<T, DbError>
    where
        F: Future<Output = Result<T, DbError>>,
    {
        let mut retried = false;
        loop {
            let db = self.reader().await?;
            match tokio::time::timeout(READ_TIMEOUT, query(db.clone())).await {
                Ok(Ok(v)) => return Ok(v),
                Ok(Err(e)) => {
                    // The driver may notice the closed socket a moment after the failed query.
                    if !db.is_closed() {
                        tokio::time::sleep(Duration::from_millis(20)).await;
                    }
                    if retried || !db.is_closed() {
                        return Err(e);
                    }
                    retried = true;
                }
                Err(_) => {
                    let mut reader = self.reader.lock().await;
                    if reader.db.as_ref().is_some_and(|cur| Arc::ptr_eq(cur, &db)) {
                        reader.db = None;
                    }
                    return Err(DbError("read timed out".into()));
                }
            }
        }
    }

    /// Reads every leaderboard row. Runs once at startup, so it may take longer than a login.
    pub async fn load_boards(&self) -> Result<progress::BoardData, DbError> {
        progress::load_boards(&*self.reader().await?).await
    }

    /// Everything a login needs, including writes this process queued moments ago (a player who
    /// reconnects at once must not get the balance from before their last match).
    pub async fn load_login(&self, login: &profiles::Login<'_>) -> Result<profiles::LoginData, DbError> {
        self.reader().await?;
        let settled = matches!(
            tokio::time::timeout(READ_TIMEOUT, self.flush()).await,
            Ok(Ok(Durability::Database))
        );
        let mut data = self
            .read(|db| async move { profiles::load_login(&db, login).await })
            .await?;
        data.settled = settled;
        Ok(data)
    }
}

/// Applies the pending migrations; returns the versions applied now.
pub async fn migrate(db: &mut Db, migrations: &[Migration]) -> Result<Vec<i32>, DbError> {
    let c = &mut db.client;
    c.execute("SELECT pg_advisory_lock(hashtext('meteus_migrations'))", &[])
        .await?;
    let result = async {
        c.batch_execute(
            "CREATE TABLE IF NOT EXISTS schema_migrations (
                version    integer     PRIMARY KEY,
                name       text        NOT NULL,
                checksum   text        NOT NULL,
                applied_at timestamptz NOT NULL DEFAULT now()
            )",
        )
        .await?;
        let mut applied = Vec::new();
        for m in migrations {
            let sum = checksum(m.sql);
            let row = c
                .query_opt(
                    "SELECT checksum FROM schema_migrations WHERE version = $1",
                    &[&m.version],
                )
                .await?;
            match row {
                Some(r) => {
                    let have: String = r.get(0);
                    if have != sum {
                        return Err(DbError(format!(
                            "migration V{:03} ({}) was changed after it was applied",
                            m.version, m.name
                        )));
                    }
                }
                None => {
                    let tx = c.transaction().await?;
                    tx.batch_execute(m.sql)
                        .await
                        .map_err(|e| DbError(format!("V{:03} {}: {e}", m.version, m.name)))?;
                    tx.execute(
                        "INSERT INTO schema_migrations (version, name, checksum) VALUES ($1, $2, $3)",
                        &[&m.version, &m.name, &sum],
                    )
                    .await?;
                    tx.commit().await?;
                    tracing::info!("applied migration V{:03} {}", m.version, m.name);
                    applied.push(m.version);
                }
            }
        }
        Ok(applied)
    }
    .await;
    let _ = c
        .execute("SELECT pg_advisory_unlock(hashtext('meteus_migrations'))", &[])
        .await;
    result
}

/// A parameter of a queued write.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Int(i32),
    BigInt(i64),
    Double(f64),
    Text(String),
    Uuid(uuid::Uuid),
    Json(serde_json::Value),
}

#[derive(Debug)]
struct NullParam;

impl ToSql for NullParam {
    fn to_sql(
        &self,
        _ty: &tokio_postgres::types::Type,
        _out: &mut tokio_postgres::types::private::BytesMut,
    ) -> Result<tokio_postgres::types::IsNull, Box<dyn std::error::Error + Sync + Send>> {
        Ok(tokio_postgres::types::IsNull::Yes)
    }

    fn accepts(_ty: &tokio_postgres::types::Type) -> bool {
        true
    }

    tokio_postgres::types::to_sql_checked!();
}

static NULL_PARAM: NullParam = NullParam;

impl Value {
    fn as_sql(&self) -> &(dyn ToSql + Sync) {
        match self {
            Value::Null => &NULL_PARAM,
            Value::Bool(v) => v,
            Value::Int(v) => v,
            Value::BigInt(v) => v,
            Value::Double(v) => v,
            Value::Text(v) => v,
            Value::Uuid(v) => v,
            Value::Json(v) => v,
        }
    }

    fn to_json(&self) -> serde_json::Value {
        use serde_json::json;
        match self {
            Value::Null => json!({"null": null}),
            Value::Bool(v) => json!({"bool": v}),
            Value::Int(v) => json!({"int": v}),
            Value::BigInt(v) => json!({"bigint": v}),
            Value::Double(v) => json!({"double": v}),
            Value::Text(v) => json!({"text": v}),
            Value::Uuid(v) => json!({"uuid": v.to_string()}),
            Value::Json(v) => json!({"json": v}),
        }
    }

    fn from_json(v: &serde_json::Value) -> Option<Value> {
        let (k, x) = v.as_object()?.iter().next()?;
        Some(match k.as_str() {
            "null" => Value::Null,
            "bool" => Value::Bool(x.as_bool()?),
            "int" => Value::Int(x.as_i64()? as i32),
            "bigint" => Value::BigInt(x.as_i64()?),
            "double" => Value::Double(x.as_f64()?),
            "text" => Value::Text(x.as_str()?.to_owned()),
            "uuid" => Value::Uuid(x.as_str()?.parse().ok()?),
            "json" => Value::Json(x.clone()),
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    fn test_spool_path(test: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("meteus-spool-{test}-{}", std::process::id()))
    }

    #[test]
    fn checksum_ignores_line_endings() {
        assert_eq!(checksum("a;\nb;"), checksum("a;\r\nb;"));
        assert_ne!(checksum("a;"), checksum("b;"));
    }

    #[test]
    fn rank_expiration_revokes_rank_and_free_cosmetics() {
        use profiles::{PlayerProfile, PlayerSettings};
        use ranks::{Rank, RankGrant};

        let uid = uuid::Uuid::from_u128(42);
        let mut prof = PlayerProfile::new(uid, "Tester");
        prof.ranks.push(RankGrant {
            rank: Rank::Youtuber,
            source: "purchase".into(),
            granted_by: None,
            expires_at_ms: Some(1_000),
        });
        prof.equipped_cosmetics
            .insert("kill_message".into(), "msg_creator".into());
        prof.equipped_cosmetics
            .insert("trail".into(), "trail_hearts".into());
        prof.owned_cosmetics.insert("trail_hearts".into());

        let catalog = |id: &str| match id {
            "msg_creator" => Some((0, Rank::Youtuber, true)),
            "trail_hearts" => Some((100, Rank::Default, true)),
            _ => None,
        };

        assert_eq!(prof.active_rank(500), Rank::Youtuber);
        assert_eq!(
            prof.effective_equipped("kill_message", &catalog, 500),
            Some("msg_creator")
        );

        // After expiry, active rank reverts to Default and free creator cosmetic drops while purchased stays.
        assert_eq!(prof.active_rank(1_000), Rank::Default);
        assert_eq!(prof.effective_equipped("kill_message", &catalog, 1_000), None);
        assert_eq!(
            prof.prune_expired_cosmetics(&catalog, 1_000),
            vec!["kill_message"]
        );
        assert_eq!(
            prof.effective_equipped("trail", &catalog, 1_000),
            Some("trail_hearts")
        );

        // Settings omit removed show_guild key and default first_seen/is_first_join cleanly.
        let s = PlayerSettings::from_json(&serde_json::json!({
            "show_guild": true,
            "duel_requests": "friends",
            "chat_filter": false
        }));
        assert_eq!(s.duel_requests, profiles::Audience::Friends);
        assert!(!s.chat_filter);
        assert!(!s.to_json().as_object().unwrap().contains_key("show_guild"));
        assert!(!prof.is_first_join);
    }

    #[test]
    fn idempotent_ledger_prevents_duplicate_match_and_bulk_payouts() {
        use economy::{CoinChange, CoinLedger, LedgerOutcome};
        let mut ledger = CoinLedger::default();
        let a = uuid::Uuid::from_u128(1);
        let b = uuid::Uuid::from_u128(2);
        let mid = uuid::Uuid::from_u128(999);

        assert_eq!(ledger.record_match_rewards(mid, &[(a, 100), (b, 50)]), 2);
        // Replaying the same spooled match credits nothing twice.
        assert_eq!(ledger.record_match_rewards(mid, &[(a, 100), (b, 50)]), 0);
        assert_eq!(ledger.balance(a), 100);
        assert_eq!(ledger.balance(b), 50);

        // Spending checks balance atomically.
        assert_eq!(
            ledger.apply(CoinChange {
                uuid: b,
                delta: -60,
                reason: "shop".into(),
                reference: "item1".into(),
            }),
            LedgerOutcome::InsufficientFunds
        );
        assert_eq!(
            ledger.apply(CoinChange {
                uuid: b,
                delta: -40,
                reason: "shop".into(),
                reference: "item1".into(),
            }),
            LedgerOutcome::Applied(10)
        );
        // Duplicate debit ref is rejected as Duplicate without double charging.
        assert_eq!(
            ledger.apply(CoinChange {
                uuid: b,
                delta: -40,
                reason: "shop".into(),
                reference: "item1".into(),
            }),
            LedgerOutcome::Duplicate
        );
        assert_eq!(ledger.balance(b), 10);
    }

    /// Runs against a real PostgreSQL when `METEUS_TEST_DB` is set
    /// (`host:port:user:dbname`, password in `METEUS_TEST_DB_PASSWORD`). Uses a scratch
    /// schema and drops it afterwards.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn migrate_and_write_against_postgres() {
        let Ok(spec) = std::env::var("METEUS_TEST_DB") else {
            return;
        };
        let parts: Vec<&str> = spec.split(':').collect();
        let cfg = DbConfig {
            host: parts[0].into(),
            port: parts[1].parse().unwrap(),
            user: parts[2].into(),
            password: std::env::var("METEUS_TEST_DB_PASSWORD").unwrap_or_default(),
            dbname: parts[3].into(),
            schema: format!("meteus_v7_test_{}", std::process::id()),
        };
        let mut db = Db::connect(&cfg).await.unwrap();
        let versions: Vec<i32> = MIGRATIONS.iter().map(|m| m.version).collect();
        assert_eq!(migrate(&mut db, MIGRATIONS).await.unwrap(), versions);
        assert!(
            migrate(&mut db, MIGRATIONS).await.unwrap().is_empty(),
            "second run applies nothing"
        );
        let upsert = "INSERT INTO players (uuid, name) VALUES ($1, $2) \
                      ON CONFLICT (uuid) DO UPDATE SET name = EXCLUDED.name, last_seen = now()";
        db.check(&[upsert]).await.unwrap();
        assert!(db.check(&["SELECT nope FROM players"]).await.is_err());

        let spool = test_spool_path("postgres");
        let writer = start_writer(cfg.clone(), spool.clone());
        for i in 0..500u128 {
            writer.write(
                upsert,
                vec![
                    Value::Uuid(uuid::Uuid::from_u128(i)),
                    Value::Text(format!("p{i}")),
                ],
            );
        }
        let mut n = 0i64;
        for _ in 0..50 {
            tokio::time::sleep(Duration::from_millis(100)).await;
            n = db
                .client()
                .query_one("SELECT count(*) FROM players", &[])
                .await
                .unwrap()
                .get(0);
            if n == 500 {
                break;
            }
        }
        assert_eq!(n, 500);
        assert!(!spool.exists());
        db.client()
            .batch_execute(&format!("DROP SCHEMA {} CASCADE", quote_ident(&cfg.schema)))
            .await
            .unwrap();
    }

    /// PvP rows survive a restart: everything written through the writer comes back from `load`.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn pvp_state_round_trips_through_postgres() {
        let Ok(spec) = std::env::var("METEUS_TEST_DB") else {
            return;
        };
        let parts: Vec<&str> = spec.split(':').collect();
        let cfg = DbConfig {
            host: parts[0].into(),
            port: parts[1].parse().unwrap(),
            user: parts[2].into(),
            password: std::env::var("METEUS_TEST_DB_PASSWORD").unwrap_or_default(),
            dbname: parts[3].into(),
            schema: format!("meteus_v7_pvp_{}", std::process::id()),
        };
        let mut db = Db::connect(&cfg).await.unwrap();
        migrate(&mut db, MIGRATIONS).await.unwrap();
        // The server falls back to memory when any of these does not prepare.
        db.check(RUNTIME_SQL).await.unwrap();
        let (a, b) = (uuid::Uuid::from_u128(1), uuid::Uuid::from_u128(2));
        for (u, n) in [(a, "Alpha"), (b, "Beta")] {
            db.client()
                .execute("INSERT INTO players (uuid, name) VALUES ($1, $2)", &[&u, &n])
                .await
                .unwrap();
        }
        let spool = test_spool_path("pvp-postgres");
        let writer = start_writer(cfg.clone(), spool.clone());
        let row = pvp::GlickoRow {
            uuid: a,
            kit: "SWORD".into(),
            rating: 1612.25,
            rd: 88.5,
            volatility: 0.0601,
            wins: 9,
            losses: 3,
            streak: 2,
            best_streak: 5,
            last_played_ms: 1_700_000_000_123,
            tier_state: 2,
            peak_tier: 3,
            peak_rating: 1650.0,
        };
        pvp::write_glicko(&writer, &row, 5);
        pvp::write_stats(&writer, a, serde_json::json!({"kills": 4}));
        pvp::write_selected_kit(&writer, a, "AXE");
        pvp::write_layout(&writer, a, "SWORD", serde_json::json!({"0": 1}));
        let preset = serde_json::json!({"name": "내 킷", "items": {}});
        pvp::write_vanilla(&writer, a, 1, "내 킷", preset.clone());
        pvp::write_vanilla(&writer, a, 2, "지울 킷", preset.clone());
        pvp::delete_vanilla(&writer, a, 2);
        pvp::write_layout(&writer, a, "AXE", serde_json::json!({"0": 1}));
        pvp::delete_layout(&writer, a, "AXE");
        pvp::write_glicko(
            &writer,
            &pvp::GlickoRow {
                kit: "BOW".into(),
                ..row.clone()
            },
            5,
        );
        pvp::delete_glicko(&writer, a, "BOW");
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as i64;
        let kill = uuid::Uuid::from_u128(77);
        pvp::write_kill(&writer, kill, now, a, b, 3);
        // A replayed spool line must not count twice; a kill past the longest board is pruned.
        pvp::write_kill(&writer, kill, now, a, b, 3);
        pvp::write_kill(
            &writer,
            uuid::Uuid::from_u128(78),
            now - 400 * 86_400_000,
            a,
            b,
            9,
        );
        economy::write_match(
            &writer,
            &economy::MatchRecord {
                match_id: uuid::Uuid::from_u128(5),
                mode: "pvp:sword".into(),
                map: None,
                server: "pvp_ffa".into(),
                started_at_ms: now - 1_000,
                ended_at_ms: now,
                data: serde_json::json!({"winner": a.to_string(), "loser": b.to_string()}),
                participants: Vec::new(),
            },
        );
        pvp::write_state(&writer, "calibration", serde_json::json!({"day": 7}));
        let mut data = pvp::PvpData::default();
        for _ in 0..50 {
            tokio::time::sleep(Duration::from_millis(100)).await;
            data = pvp::load(&db).await.unwrap();
            if !data.state.is_empty() {
                break;
            }
        }
        assert_eq!(data.glicko, vec![row]);
        assert_eq!(
            data.players,
            vec![(a, serde_json::json!({"kills": 4}), Some("AXE".into()))]
        );
        assert_eq!(
            data.layouts,
            vec![(a, "SWORD".into(), serde_json::json!({"0": 1}))]
        );
        assert_eq!(data.vanilla.len(), 1);
        assert_eq!(data.kills, vec![(a, now.div_euclid(3_600_000), 1, 3)]);
        assert_eq!(data.history.len(), 1);
        assert!((data.history[0].ended_at_ms - now).abs() <= 1);
        assert_eq!(data.names.get(&a).map(String::as_str), Some("Alpha"));
        db.client()
            .batch_execute(&format!("DROP SCHEMA {} CASCADE", quote_ident(&cfg.schema)))
            .await
            .unwrap();
        let _ = std::fs::remove_file(spool);
    }

    #[test]
    fn runtime_sql_list_covers_connected_statements() {
        assert!(RUNTIME_SQL.iter().all(|s| !s.trim().is_empty()));
        for sql in [
            profiles::LOGIN_UPSERT_SQL,
            profiles::LOGIN_RANKS_SQL,
            profiles::ACTIVE_PUNISHMENT_SQL,
            profiles::INSERT_PUNISHMENT_SQL,
            profiles::REVOKE_PUNISHMENT_SQL,
            profiles::UPDATE_SETTINGS_SQL,
            profiles::UPDATE_NICK_SQL,
            profiles::RECORD_RULES_AGREED_SQL,
            profiles::UPSERT_RANK_SQL,
            profiles::REVOKE_RANK_SQL,
            profiles::INSERT_BLOCK_SQL,
            profiles::DELETE_BLOCK_SQL,
            profiles::INSERT_COSMETIC_OWNED_SQL,
            profiles::UPSERT_COSMETIC_EQUIPPED_SQL,
            profiles::DELETE_COSMETIC_EQUIPPED_SQL,
            economy::ENSURE_WALLET_SQL,
            economy::APPLY_COIN_CHANGE_SQL,
            economy::INSERT_MATCH_SQL,
            economy::INSERT_MATCH_PARTICIPANT_SQL,
        ] {
            assert!(RUNTIME_SQL.contains(&sql), "missing from RUNTIME_SQL: {sql}");
        }
        let fresh = profiles::PlayerProfile::new(uuid::Uuid::from_u128(1), "Fresh");
        assert!(fresh.active_ban.is_none() && fresh.active_mute.is_none());
    }

    #[test]
    fn writer_helpers_queue_bound_statements_and_arguments() {
        let (writer, mut rx) = writer::Queued::writer();
        let u = uuid::Uuid::from_u128(7);
        let q = uuid::Uuid::from_u128(8);

        profiles::write_punishment(&writer, u, "ban", "rules", Some(q), 1_000, Some(2_000));
        let w = rx.try_recv().unwrap();
        assert_eq!(w.sql, profiles::INSERT_PUNISHMENT_SQL);
        assert_eq!(
            w.args,
            vec![
                Value::Uuid(u),
                Value::Text("ban".into()),
                Value::Text("rules".into()),
                Value::Uuid(q),
                Value::BigInt(1_000),
                Value::BigInt(2_000),
            ]
        );

        profiles::write_punishment_revoke(&writer, u, "mute", None, "해제");
        let w = rx.try_recv().unwrap();
        assert_eq!(w.sql, profiles::REVOKE_PUNISHMENT_SQL);
        assert_eq!(w.args[1], Value::Text("mute".into()));
        assert_eq!(w.args[2], Value::Null);

        let settings = profiles::PlayerSettings {
            chat_filter: false,
            ..Default::default()
        };
        profiles::write_settings(&writer, u, &settings);
        let w = rx.try_recv().unwrap();
        assert_eq!(w.sql, profiles::UPDATE_SETTINGS_SQL);
        assert_eq!(w.args[1], Value::Json(settings.to_json()));

        profiles::write_nick(&writer, u, None);
        let w = rx.try_recv().unwrap();
        assert_eq!(w.sql, profiles::UPDATE_NICK_SQL);
        assert_eq!(w.args[1], Value::Null);

        let grant = ranks::RankGrant {
            rank: ranks::Rank::Admin,
            source: "console".into(),
            granted_by: None,
            expires_at_ms: None,
        };
        profiles::write_rank_grant(&writer, u, &grant);
        let w = rx.try_recv().unwrap();
        assert_eq!(w.sql, profiles::UPSERT_RANK_SQL);
        assert_eq!(w.args[1], Value::Text("admin".into()));
        assert_eq!(w.args[4], Value::Null);

        profiles::write_rank_revoke(&writer, u, ranks::Rank::Admin);
        let w = rx.try_recv().unwrap();
        assert_eq!(w.sql, profiles::REVOKE_RANK_SQL);

        profiles::write_rules_agreed(&writer, u);
        social::write_block(&writer, u, q);
        profiles::write_unblock(&writer, u, q);
        assert_eq!(rx.try_recv().unwrap().sql, profiles::RECORD_RULES_AGREED_SQL);
        // A block also ends the friendship and the open requests, like `SocialRepository.block`.
        assert_eq!(rx.try_recv().unwrap().sql, social::DELETE_FRIEND_SQL);
        assert_eq!(rx.try_recv().unwrap().sql, social::DELETE_REQUESTS_BETWEEN_SQL);
        assert_eq!(rx.try_recv().unwrap().sql, profiles::INSERT_BLOCK_SQL);
        assert_eq!(rx.try_recv().unwrap().sql, profiles::DELETE_BLOCK_SQL);

        economy::write_coin_change(
            &writer,
            &economy::CoinChange {
                uuid: u,
                delta: 50,
                reason: "match".into(),
                reference: "m-1".into(),
            },
        );
        let ensure = rx.try_recv().unwrap();
        assert_eq!(ensure.sql, economy::ENSURE_WALLET_SQL);
        let apply = rx.try_recv().unwrap();
        assert_eq!(apply.sql, economy::APPLY_COIN_CHANGE_SQL);
        assert_eq!(
            apply.args,
            vec![
                Value::Uuid(u),
                Value::BigInt(50),
                Value::Text("match".into()),
                Value::Text("m-1".into()),
            ]
        );

        profiles::write_cosmetic_owned(&writer, u, "trail_hearts", "purchase");
        let owned = rx.try_recv().unwrap();
        assert_eq!(owned.sql, profiles::INSERT_COSMETIC_OWNED_SQL);
        assert_eq!(
            owned.args,
            vec![
                Value::Uuid(u),
                Value::Text("trail_hearts".into()),
                Value::Text("purchase".into()),
            ]
        );

        profiles::write_cosmetic_equipped(&writer, u, "trail", "trail_hearts");
        let equipped = rx.try_recv().unwrap();
        assert_eq!(equipped.sql, profiles::UPSERT_COSMETIC_EQUIPPED_SQL);
        assert_eq!(
            equipped.args,
            vec![
                Value::Uuid(u),
                Value::Text("trail".into()),
                Value::Text("trail_hearts".into()),
            ]
        );

        profiles::write_cosmetic_unequipped(&writer, u, "trail");
        let unequipped = rx.try_recv().unwrap();
        assert_eq!(unequipped.sql, profiles::DELETE_COSMETIC_EQUIPPED_SQL);
        assert_eq!(unequipped.args, vec![Value::Uuid(u), Value::Text("trail".into())]);

        let match_id = uuid::Uuid::from_u128(99);
        let data = serde_json::json!({"kit": "SWORD", "score": [2, 0]});
        economy::write_match(
            &writer,
            &economy::MatchRecord {
                match_id,
                mode: "SWORD".into(),
                map: None,
                server: "pvp_ffa".into(),
                started_at_ms: 1_000,
                ended_at_ms: 2_000,
                data: data.clone(),
                participants: vec![
                    economy::MatchParticipant {
                        uuid: u,
                        team: None,
                        placement: 1,
                        elo_before: Some(1500),
                        elo_after: Some(1516),
                        won: true,
                        coins: 0,
                        counters: Vec::new(),
                    },
                    economy::MatchParticipant {
                        uuid: q,
                        team: Some("red".into()),
                        placement: 2,
                        elo_before: None,
                        elo_after: None,
                        won: false,
                        coins: 0,
                        counters: Vec::new(),
                    },
                ],
            },
        );
        let match_row = rx.try_recv().unwrap();
        assert_eq!(match_row.sql, economy::INSERT_MATCH_SQL);
        assert_eq!(
            match_row.args,
            vec![
                Value::Uuid(match_id),
                Value::Text("SWORD".into()),
                Value::Null,
                Value::Text("pvp_ffa".into()),
                Value::BigInt(1_000),
                Value::BigInt(2_000),
                Value::Json(data),
            ]
        );
        let winner_row = rx.try_recv().unwrap();
        assert_eq!(winner_row.sql, economy::INSERT_MATCH_PARTICIPANT_SQL);
        assert_eq!(
            winner_row.args,
            vec![
                Value::Uuid(match_id),
                Value::Uuid(u),
                Value::Null,
                Value::Int(1),
                Value::Int(1500),
                Value::Int(1516),
            ]
        );
        let loser_row = rx.try_recv().unwrap();
        assert_eq!(loser_row.sql, economy::INSERT_MATCH_PARTICIPANT_SQL);
        assert_eq!(
            loser_row.args,
            vec![
                Value::Uuid(match_id),
                Value::Uuid(q),
                Value::Text("red".into()),
                Value::Int(2),
                Value::Null,
                Value::Null,
            ]
        );
        // Only the rated player gets a `rating` row.
        let rating = rx.try_recv().unwrap();
        assert_eq!(rating.sql, economy::UPSERT_RATING_SQL);
        assert_eq!(
            rating.args,
            vec![
                Value::Uuid(u),
                Value::Text("SWORD".into()),
                Value::Int(1516),
                Value::Int(1),
            ]
        );
        assert!(rx.try_recv().is_err());
    }
}
