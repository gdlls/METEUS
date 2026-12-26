//! Background writer: fire-and-forget writes, batched into transactions, with a disk spool.
//!
//! The unit of work is a [`WriteUnit`]: one or more statements that belong together (a coin
//! purchase, a finished match). Each unit carries an id recorded in `applied_write` by the same
//! transaction, so replaying a unit that already reached the database is a no-op. That covers a
//! commit whose reply was lost, a crash between the commit and the spool removal, and a spool
//! append that failed half way and was retried.
//!
//! Failures are split in two. Transient ones (connection, server shutdown, deadlock, disk full)
//! keep the units, in order, in the spool. Permanent ones (bad SQL, constraint violations) set
//! only the offending unit aside in `<spool>.rejected` so a poisoned row cannot block the rest.

use crate::{Db, DbConfig, DbError, Value};
use std::collections::{HashMap, HashSet};
use std::io::{Read as _, Seek as _, Write as _};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::sync::{mpsc, oneshot};
use tokio::time::Instant;
use tokio_postgres::types::ToSql;
use tokio_postgres::{Statement, Transaction};
use uuid::Uuid;

/// One queued statement.
#[derive(Clone, Debug, PartialEq)]
pub struct Write {
    pub sql: String,
    pub args: Vec<Value>,
}

impl Write {
    pub fn new(sql: &str, args: Vec<Value>) -> Self {
        Self {
            sql: sql.to_owned(),
            args,
        }
    }
}

/// How the statements of a [`WriteUnit`] depend on each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnitMode {
    /// All statements apply or none does.
    Atomic,
    /// The first statement decides: when it changes no row the rest is skipped (a match that was
    /// already recorded). A later statement that can never succeed is set aside alone.
    Guarded,
}

/// Statements that are applied exactly once, in one transaction.
#[derive(Clone, Debug, PartialEq)]
pub struct WriteUnit {
    pub id: Uuid,
    pub mode: UnitMode,
    pub writes: Vec<Write>,
}

impl WriteUnit {
    pub fn new(mode: UnitMode, writes: Vec<Write>) -> Self {
        Self {
            id: Uuid::new_v4(),
            mode,
            writes,
        }
    }
}

/// Where the writes queued before a [`Writer::flush`] or [`Writer::close`] ended up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Durability {
    /// Committed to PostgreSQL.
    Database,
    /// PostgreSQL is unreachable; the writes are in the disk spool and replayed later.
    Spooled,
}

pub(crate) enum Msg {
    Unit(WriteUnit),
    Flush {
        close: bool,
        done: oneshot::Sender<Result<Durability, DbError>>,
    },
}

/// Sends writes to the writer task. Cheap to clone; never blocks.
#[derive(Clone)]
pub struct Writer {
    pub(crate) tx: mpsc::UnboundedSender<Msg>,
}

impl Writer {
    pub fn write(&self, sql: &str, args: Vec<Value>) {
        self.write_atomic(vec![Write::new(sql, args)]);
    }

    /// Queues statements that apply together or not at all.
    pub fn write_atomic(&self, writes: Vec<Write>) {
        self.queue(WriteUnit::new(UnitMode::Atomic, writes));
    }

    /// Queues statements that are skipped when the first one changes no row.
    pub fn write_guarded(&self, writes: Vec<Write>) {
        self.queue(WriteUnit::new(UnitMode::Guarded, writes));
    }

    fn queue(&self, unit: WriteUnit) {
        if let Err(mpsc::error::SendError(Msg::Unit(unit))) = self.tx.send(Msg::Unit(unit)) {
            let sql = unit.writes.first().map_or("", |w| w.sql.as_str());
            tracing::error!("database writer is closed; lost a write: {sql}");
        }
    }

    /// Waits until everything queued before this call is durable, in the database or, when it is
    /// unreachable, in the spool file. `Err` means neither worked (the writer keeps retrying).
    pub async fn flush(&self) -> Result<Durability, DbError> {
        self.sync(false).await
    }

    /// Flushes like [`Writer::flush`], then stops the writer task. Call it once on shutdown,
    /// after the last game tick and before the async runtime stops.
    pub async fn close(&self) -> Result<Durability, DbError> {
        self.sync(true).await
    }

    async fn sync(&self, close: bool) -> Result<Durability, DbError> {
        let (done, wait) = oneshot::channel();
        let gone = || DbError("the writer task has stopped".into());
        self.tx.send(Msg::Flush { close, done }).map_err(|_| gone())?;
        wait.await.map_err(|_| gone())?
    }
}

const BATCH: usize = 256;
const FLUSH_EVERY: Duration = Duration::from_millis(50);
const RETRY_EVERY: Duration = Duration::from_secs(5);
/// A batch that takes longer counts as a dead connection (network partition).
const BATCH_TIMEOUT: Duration = Duration::from_secs(30);
/// How long `applied_write` ids are kept; a spool older than this is not expected.
const KEEP_IDS_SQL: &str = "DELETE FROM applied_write WHERE applied_at < now() - interval '30 days'";
const PRUNE_EVERY: Duration = Duration::from_secs(24 * 3600);
const CLAIM_SQL: &str = "INSERT INTO applied_write (id) SELECT unnest($1::uuid[]) \
     ON CONFLICT (id) DO NOTHING RETURNING id";

/// Starts the writer task. `spool` is where batches wait while the database is down.
pub fn start_writer(cfg: DbConfig, spool: PathBuf) -> Writer {
    let (tx, rx) = mpsc::unbounded_channel();
    tokio::spawn(Worker::new(cfg, spool).run(rx));
    Writer { tx }
}

/// A failure while applying units.
enum Failure {
    /// Worth retrying later (connection, shutdown, deadlock, disk full ...).
    Transient(String),
    /// Retrying the same statement can never succeed.
    Permanent(String),
}

impl From<tokio_postgres::Error> for Failure {
    fn from(e: tokio_postgres::Error) -> Self {
        let text = describe(&e);
        let permanent = match e.code() {
            Some(code) => {
                let code = code.code();
                // Data, integrity, cardinality, syntax and feature errors. A missing privilege is
                // an operator mistake that gets fixed, so those rows are kept.
                matches!(&code[..2], "0A" | "21" | "22" | "23" | "42") && code != "42501"
            }
            // The driver refused the arguments before sending anything.
            None => {
                let text = e.to_string();
                !e.is_closed()
                    && (text.starts_with("error serializing parameter") || text.starts_with("expected "))
            }
        };
        if permanent {
            Failure::Permanent(text)
        } else {
            Failure::Transient(text)
        }
    }
}

fn describe(e: &tokio_postgres::Error) -> String {
    e.as_db_error().map_or_else(
        || e.to_string(),
        |d| format!("{} ({})", d.message(), d.code().code()),
    )
}

/// An open connection with its prepared statements (the runtime uses a fixed set of SQL texts).
struct Conn {
    db: Db,
    prepared: HashMap<String, Statement>,
}

async fn execute(
    tx: &Transaction<'_>,
    prepared: &mut HashMap<String, Statement>,
    w: &Write,
) -> Result<u64, Failure> {
    let statement = match prepared.get(&w.sql) {
        Some(s) => s.clone(),
        None => {
            let s = tx.prepare(&w.sql).await?;
            if prepared.len() < 256 {
                prepared.insert(w.sql.clone(), s.clone());
            }
            s
        }
    };
    let args: Vec<&(dyn ToSql + Sync)> = w.args.iter().map(Value::as_sql).collect();
    Ok(tx.execute(&statement, &args).await?)
}

/// Records the unit ids and returns those that were not applied before. Any error here says
/// nothing about the units themselves, so it is always transient.
async fn claim(tx: &Transaction<'_>, ids: &[Uuid]) -> Result<HashSet<Uuid>, Failure> {
    let rows = tx
        .query(CLAIM_SQL, &[&ids])
        .await
        .map_err(|e| Failure::Transient(describe(&e)))?;
    Ok(rows.iter().map(|r| r.get(0)).collect())
}

/// Applies all units in one transaction.
async fn run_batch(conn: &mut Conn, units: &[WriteUnit]) -> Result<(), Failure> {
    let tx = conn.db.client_mut().transaction().await?;
    let ids: Vec<Uuid> = units.iter().map(|u| u.id).collect();
    let mut fresh = claim(&tx, &ids).await?;
    for unit in units {
        // The same unit may be in the spool twice (an append that failed half way).
        if !fresh.remove(&unit.id) {
            continue;
        }
        for (i, w) in unit.writes.iter().enumerate() {
            let changed = execute(&tx, &mut conn.prepared, w).await?;
            if i == 0 && changed == 0 && unit.mode == UnitMode::Guarded {
                break;
            }
        }
    }
    tx.commit().await?;
    Ok(())
}

/// Applies the statements of a guarded unit that can succeed; returns the others with their
/// errors. A failing first statement fails the unit.
async fn run_guarded(conn: &mut Conn, unit: &WriteUnit) -> Result<Vec<(Write, String)>, Failure> {
    let mut bad = Vec::new();
    let mut tx = conn.db.client_mut().transaction().await?;
    if claim(&tx, &[unit.id]).await?.is_empty() {
        return Ok(bad);
    }
    for (i, w) in unit.writes.iter().enumerate() {
        let sp = tx.transaction().await?;
        match execute(&sp, &mut conn.prepared, w).await {
            Ok(changed) => {
                sp.commit().await?;
                if i == 0 && changed == 0 {
                    break;
                }
            }
            Err(Failure::Permanent(e)) if i > 0 => {
                sp.rollback().await?;
                bad.push((w.clone(), e));
            }
            Err(e) => return Err(e),
        }
    }
    tx.commit().await?;
    Ok(bad)
}

struct Worker {
    cfg: DbConfig,
    spool: PathBuf,
    conn: Option<Conn>,
    /// Units not yet in the database or the spool.
    pending: Vec<WriteUnit>,
    /// No connection attempt or replay before this moment (after a transient failure).
    retry_at: Option<Instant>,
    pruned_at: Option<Instant>,
}

impl Worker {
    fn new(cfg: DbConfig, spool: PathBuf) -> Self {
        Self {
            cfg,
            spool,
            conn: None,
            pending: Vec::new(),
            retry_at: None,
            pruned_at: None,
        }
    }

    async fn run(mut self, mut rx: mpsc::UnboundedReceiver<Msg>) {
        loop {
            // Idle: sleep until a message arrives, or until a retry is due.
            let first = if !self.pending.is_empty() || self.spool.exists() {
                let due = self.retry_at.unwrap_or_else(Instant::now);
                match tokio::time::timeout_at(due, rx.recv()).await {
                    Ok(None) => break,
                    Ok(msg) => msg,
                    Err(_) => None,
                }
            } else {
                match rx.recv().await {
                    None => break,
                    msg => msg,
                }
            };
            let mut flush = None;
            let mut next = first;
            let deadline = Instant::now() + FLUSH_EVERY;
            while let Some(msg) = next.take() {
                match msg {
                    Msg::Unit(unit) => self.pending.push(unit),
                    Msg::Flush { close, done } => {
                        flush = Some((close, done));
                        break;
                    }
                }
                if self.pending.len() >= BATCH {
                    break;
                }
                // A closed channel ends the batch; the next `recv` sees it again.
                next = tokio::time::timeout_at(deadline, rx.recv()).await.ok().flatten();
            }
            let outcome = self.store(flush.is_some()).await;
            if let Some((close, done)) = flush {
                let lost = close && outcome.is_err();
                let _ = done.send(outcome);
                if close {
                    if lost {
                        self.report_lost();
                    }
                    // Late writers get an error log from `Writer::queue`.
                    rx.close();
                    while let Ok(msg) = rx.try_recv() {
                        if let Msg::Unit(unit) = msg {
                            self.pending.push(unit);
                        }
                    }
                    if !self.pending.is_empty() && self.store(false).await.is_err() {
                        self.report_lost();
                    }
                    return;
                }
            }
        }
        // Every `Writer` was dropped.
        if self.store(true).await.is_err() {
            self.report_lost();
        }
    }

    fn report_lost(&self) {
        tracing::error!(
            "database writer closed with {} unsaved writes",
            self.pending.len()
        );
    }

    /// Makes `pending` durable: the database when possible, the spool otherwise. `force` ignores
    /// the retry delay.
    async fn store(&mut self, force: bool) -> Result<Durability, DbError> {
        if self.pending.is_empty() && !self.spool.exists() {
            return Ok(Durability::Database);
        }
        if force || self.retry_at.is_none_or(|t| Instant::now() >= t) {
            match self.drain().await {
                Ok(()) => {
                    self.retry_at = None;
                    return Ok(Durability::Database);
                }
                Err(e) => {
                    tracing::warn!("database write failed ({e}); spooling");
                    self.conn = None;
                    self.retry_at = Some(Instant::now() + RETRY_EVERY);
                }
            }
        }
        if let Err(error) = spool_append(&self.spool, &self.pending) {
            tracing::error!(
                "cannot append the database spool {}: {error}; retaining {} writes for retry",
                self.spool.display(),
                self.pending.len()
            );
            return Err(DbError(format!("spool {}: {error}", self.spool.display())));
        }
        self.pending.clear();
        Ok(Durability::Spooled)
    }

    /// Spooled units first, in order, then the pending ones.
    async fn drain(&mut self) -> Result<(), DbError> {
        self.connect().await?;
        if self.spool.exists() {
            let (units, corrupt) = spool_read(&self.spool)
                .map_err(|e| DbError(format!("reading spool {}: {e}", self.spool.display())))?;
            for chunk in units.chunks(BATCH) {
                self.apply(chunk).await?;
            }
            if !corrupt.is_empty() {
                tracing::error!(
                    "{} unreadable lines in the database spool set aside",
                    corrupt.len()
                );
                append_lines(&side_file(&self.spool, "corrupt"), &corrupt)
                    .map_err(|e| DbError(format!("setting corrupt spool lines aside: {e}")))?;
            }
            std::fs::remove_file(&self.spool)
                .map_err(|e| DbError(format!("removing spool {}: {e}", self.spool.display())))?;
            tracing::info!("replayed {} spooled database writes", units.len());
        }
        let pending = std::mem::take(&mut self.pending);
        for (i, chunk) in pending.chunks(BATCH).enumerate() {
            if let Err(e) = self.apply(chunk).await {
                self.pending = pending[i * BATCH..].to_vec();
                return Err(e);
            }
        }
        Ok(())
    }

    async fn connect(&mut self) -> Result<(), DbError> {
        if self.conn.as_ref().is_none_or(|c| c.db.is_closed()) {
            self.conn = Some(Conn {
                db: Db::connect(&self.cfg).await?,
                prepared: HashMap::new(),
            });
        }
        if self.pruned_at.is_none_or(|t| t.elapsed() >= PRUNE_EVERY)
            && let Some(conn) = &self.conn
        {
            self.pruned_at = Some(Instant::now());
            if let Err(e) = conn.db.client().execute(KEEP_IDS_SQL, &[]).await {
                tracing::warn!("cannot prune applied_write: {}", describe(&e));
            }
        }
        Ok(())
    }

    /// Applies one chunk: as a single transaction, or unit by unit when one of them is poisoned.
    /// `Err` means the connection or server failed and every unit may be sent again.
    async fn apply(&mut self, units: &[WriteUnit]) -> Result<(), DbError> {
        if units.is_empty() {
            return Ok(());
        }
        let Some(conn) = self.conn.as_mut() else {
            return Err(DbError("not connected".into()));
        };
        let work = async {
            match run_batch(conn, units).await {
                Ok(()) => return Ok(()),
                Err(Failure::Transient(e)) => return Err(DbError(e)),
                Err(Failure::Permanent(e)) => {
                    tracing::warn!("database batch refused ({e}); applying its units one by one");
                }
            }
            for unit in units {
                let bad = match unit.mode {
                    UnitMode::Atomic => run_batch(conn, std::slice::from_ref(unit))
                        .await
                        .map(|()| Vec::new()),
                    UnitMode::Guarded => run_guarded(conn, unit).await,
                };
                let bad = match bad {
                    Ok(bad) if bad.is_empty() => continue,
                    Ok(bad) => bad,
                    Err(Failure::Transient(e)) => return Err(DbError(e)),
                    Err(Failure::Permanent(e)) => {
                        unit.writes.iter().map(|w| (w.clone(), e.clone())).collect()
                    }
                };
                reject(&self.spool, unit, &bad);
                // Mark it handled so a later replay of the same spool does not reject it again.
                conn.db
                    .client()
                    .execute(CLAIM_SQL, &[&&[unit.id][..]])
                    .await
                    .map_err(|e| DbError(describe(&e)))?;
            }
            Ok(())
        };
        match tokio::time::timeout(BATCH_TIMEOUT, work).await {
            Ok(result) => result,
            Err(_) => Err(DbError("batch timed out".into())),
        }
    }
}

/// Writes statements that can never succeed to `<spool>.rejected` for an operator.
fn reject(spool: &Path, unit: &WriteUnit, bad: &[(Write, String)]) {
    let lines: Vec<Vec<u8>> = bad
        .iter()
        .map(|(w, e)| {
            tracing::error!(
                "setting aside a permanently failing database write ({e}): {}",
                w.sql
            );
            let mut line = write_json(w);
            line["unit"] = unit.id.to_string().into();
            line["error"] = e.as_str().into();
            line.to_string().into_bytes()
        })
        .collect();
    let path = side_file(spool, "rejected");
    if let Err(e) = append_lines(&path, &lines) {
        tracing::error!("cannot write {}: {e}", path.display());
    }
}

fn side_file(spool: &Path, suffix: &str) -> PathBuf {
    let mut name = spool.as_os_str().to_owned();
    name.push(".");
    name.push(suffix);
    PathBuf::from(name)
}

fn write_json(w: &Write) -> serde_json::Value {
    serde_json::json!({"sql": w.sql, "args": w.args.iter().map(Value::to_json).collect::<Vec<_>>()})
}

fn write_from_json(v: &serde_json::Value) -> Option<Write> {
    let args = v["args"]
        .as_array()?
        .iter()
        .map(Value::from_json)
        .collect::<Option<Vec<_>>>()?;
    Some(Write {
        sql: v["sql"].as_str()?.to_owned(),
        args,
    })
}

fn unit_json(u: &WriteUnit) -> serde_json::Value {
    serde_json::json!({
        "id": u.id.to_string(),
        "guarded": u.mode == UnitMode::Guarded,
        "writes": u.writes.iter().map(write_json).collect::<Vec<_>>(),
    })
}

fn unit_from_line(index: usize, line: &[u8]) -> Option<WriteUnit> {
    let v: serde_json::Value = serde_json::from_slice(line).ok()?;
    if v.get("writes").is_none() {
        // A line of the old format, one statement without an id. The id must not change between
        // two reads of the same file.
        let half = |salt: u8| {
            let mut h = 0xcbf2_9ce4_8422_2325u64 ^ u64::from(salt);
            for b in index.to_le_bytes().iter().chain(line) {
                h = (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3);
            }
            h
        };
        return Some(WriteUnit {
            id: Uuid::from_u64_pair(half(0), half(1)),
            mode: UnitMode::Atomic,
            writes: vec![write_from_json(&v)?],
        });
    }
    Some(WriteUnit {
        id: v["id"].as_str()?.parse().ok()?,
        mode: if v["guarded"].as_bool()? {
            UnitMode::Guarded
        } else {
            UnitMode::Atomic
        },
        writes: v["writes"]
            .as_array()?
            .iter()
            .map(write_from_json)
            .collect::<Option<Vec<_>>>()?,
    })
}

/// Appends lines and syncs them. A line torn by an earlier crash is ended first, so it cannot
/// swallow the next one.
fn append_lines(path: &Path, lines: &[Vec<u8>]) -> std::io::Result<()> {
    if lines.is_empty() {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .read(true)
        .open(path)?;
    let mut buf = Vec::new();
    if f.seek(std::io::SeekFrom::End(0))? > 0 {
        let mut last = [0u8];
        f.seek(std::io::SeekFrom::End(-1))?;
        f.read_exact(&mut last)?;
        if last[0] != b'\n' {
            buf.push(b'\n');
        }
    }
    for line in lines {
        buf.extend_from_slice(line);
        buf.push(b'\n');
    }
    f.write_all(&buf)?;
    f.sync_data()
}

fn spool_append(path: &Path, units: &[WriteUnit]) -> std::io::Result<()> {
    let lines: Vec<Vec<u8>> = units
        .iter()
        .map(|u| unit_json(u).to_string().into_bytes())
        .collect();
    append_lines(path, &lines)
}

/// The units of a spool file and its unreadable lines (torn by a crash or damaged on disk).
fn spool_read(path: &Path) -> std::io::Result<(Vec<WriteUnit>, Vec<Vec<u8>>)> {
    let bytes = std::fs::read(path)?;
    let mut units = Vec::new();
    let mut corrupt = Vec::new();
    for (i, line) in bytes.split(|&b| b == b'\n').enumerate() {
        if line.is_empty() {
            continue;
        }
        match unit_from_line(i, line) {
            Some(u) => units.push(u),
            None => corrupt.push(line.to_vec()),
        }
    }
    Ok((units, corrupt))
}

/// A writer whose queue the test reads, one statement at a time.
#[cfg(test)]
pub(crate) struct Queued {
    rx: mpsc::UnboundedReceiver<Msg>,
    front: std::collections::VecDeque<Write>,
}

#[cfg(test)]
impl Queued {
    pub(crate) fn writer() -> (Writer, Queued) {
        let (tx, rx) = mpsc::unbounded_channel();
        let front = std::collections::VecDeque::new();
        (Writer { tx }, Queued { rx, front })
    }

    pub(crate) fn try_recv(&mut self) -> Result<Write, ()> {
        while self.front.is_empty() {
            match self.rx.try_recv() {
                Ok(Msg::Unit(u)) => self.front.extend(u.writes),
                Ok(Msg::Flush { .. }) => {}
                Err(_) => return Err(()),
            }
        }
        self.front.pop_front().ok_or(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spool_path(test: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("meteus-writer-{test}-{}", std::process::id()));
        for p in [
            path.clone(),
            side_file(&path, "corrupt"),
            side_file(&path, "rejected"),
        ] {
            let _ = std::fs::remove_file(p);
        }
        path
    }

    fn unit(n: i64) -> WriteUnit {
        WriteUnit::new(
            UnitMode::Atomic,
            vec![Write::new("SELECT $1::bigint", vec![Value::BigInt(n)])],
        )
    }

    #[test]
    fn values_survive_the_spool() {
        let path = spool_path("unit");
        let w = WriteUnit::new(
            UnitMode::Guarded,
            vec![Write::new(
                "INSERT INTO t VALUES ($1, $2, $3)",
                vec![
                    Value::Uuid(Uuid::from_u128(7)),
                    Value::Text("a\nb".into()),
                    Value::Null,
                ],
            )],
        );
        spool_append(&path, std::slice::from_ref(&w)).unwrap();
        spool_append(&path, std::slice::from_ref(&w)).unwrap();
        assert_eq!(spool_read(&path).unwrap(), (vec![w.clone(), w], Vec::new()));
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn a_torn_spool_line_does_not_damage_its_neighbours() {
        let path = spool_path("torn");
        let (a, b) = (unit(1), unit(2));
        spool_append(&path, std::slice::from_ref(&a)).unwrap();
        // A crash mid-write: half a line, cut inside a multi-byte character, no newline.
        let mut f = std::fs::OpenOptions::new().append(true).open(&path).unwrap();
        f.write_all(b"{\"id\":\"\xea\xb0").unwrap();
        drop(f);
        spool_append(&path, std::slice::from_ref(&b)).unwrap();
        let (units, corrupt) = spool_read(&path).unwrap();
        assert_eq!(units, vec![a, b]);
        assert_eq!(corrupt.len(), 1);
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn old_spool_lines_are_read_with_a_stable_id() {
        let path = spool_path("legacy");
        let line = br#"{"args":[{"text":"x"}],"sql":"SELECT $1::text"}"#.to_vec();
        append_lines(&path, &[line.clone(), line]).unwrap();
        let (first, corrupt) = spool_read(&path).unwrap();
        assert!(corrupt.is_empty());
        assert_eq!(first.len(), 2);
        assert_ne!(first[0].id, first[1].id, "equal statements are still two writes");
        assert_eq!(first, spool_read(&path).unwrap().0);
        assert_eq!(first[0].writes[0].args, vec![Value::Text("x".into())]);
        std::fs::remove_file(&path).unwrap();
    }

    #[tokio::test]
    async fn close_without_a_database_spools_everything_and_reports_it() {
        let path = spool_path("close");
        let cfg = DbConfig {
            host: "127.0.0.1".into(),
            port: 1,
            user: "x".into(),
            password: String::new(),
            dbname: "x".into(),
            schema: "x".into(),
        };
        let writer = start_writer(cfg, path.clone());
        for n in 0..600 {
            writer.write("SELECT $1::bigint", vec![Value::BigInt(n)]);
        }
        assert_eq!(writer.close().await.unwrap(), Durability::Spooled);
        assert_eq!(spool_read(&path).unwrap().0.len(), 600);
        assert!(writer.flush().await.is_err(), "a closed writer says so");
        std::fs::remove_file(&path).unwrap();
    }
}
