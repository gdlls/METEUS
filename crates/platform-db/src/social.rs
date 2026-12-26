//! Friends, friend requests and player reports (`SocialRepository`, `ReportRepository`).
//!
//! `friend` holds each pair once with `a < b`; PostgreSQL's `LEAST`/`GREATEST` on uuids give
//! exactly the order its `CHECK` constraint uses.

use crate::{Db, DbError, Value, Write, Writer};
use uuid::Uuid;

pub const LOAD_FRIENDS_SQL: &str = "\
SELECT p.uuid, p.name FROM friend f \
JOIN players p ON p.uuid = CASE WHEN f.a = $1 THEN f.b ELSE f.a END \
WHERE f.a = $1 OR f.b = $1";

/// Requests sent to and by a player, oldest first; the last column is true for received ones.
pub const LOAD_REQUESTS_SQL: &str = "\
SELECT p.uuid, p.name, (extract(epoch FROM r.created_at) * 1000)::bigint, r.to_uuid = $1 \
FROM friend_request r \
JOIN players p ON p.uuid = CASE WHEN r.to_uuid = $1 THEN r.from_uuid ELSE r.to_uuid END \
WHERE r.to_uuid = $1 OR r.from_uuid = $1 ORDER BY r.created_at";

pub const INSERT_REQUEST_SQL: &str =
    "INSERT INTO friend_request (from_uuid, to_uuid) VALUES ($1, $2) ON CONFLICT DO NOTHING";
pub const DELETE_REQUEST_SQL: &str = "DELETE FROM friend_request WHERE from_uuid = $1 AND to_uuid = $2";
pub const DELETE_REQUESTS_BETWEEN_SQL: &str = "\
DELETE FROM friend_request \
WHERE (from_uuid = $1 AND to_uuid = $2) OR (from_uuid = $2 AND to_uuid = $1)";
pub const INSERT_FRIEND_SQL: &str = "\
INSERT INTO friend (a, b) VALUES (LEAST($1::uuid, $2::uuid), GREATEST($1::uuid, $2::uuid)) \
ON CONFLICT DO NOTHING";
pub const DELETE_FRIEND_SQL: &str = "\
DELETE FROM friend WHERE a = LEAST($1::uuid, $2::uuid) AND b = GREATEST($1::uuid, $2::uuid)";

pub const INSERT_REPORT_SQL: &str =
    "INSERT INTO report (reporter, target, reason, server) VALUES ($1, $2, $3, $4)";
pub const OPEN_REPORTS_SQL: &str = "\
SELECT r.id, a.name, b.name, r.reason, r.server, (extract(epoch FROM r.created_at) * 1000)::bigint \
FROM report r JOIN players a ON a.uuid = r.reporter JOIN players b ON b.uuid = r.target \
WHERE r.status = 'open' ORDER BY r.created_at, r.id LIMIT $1";
pub const HANDLE_REPORT_SQL: &str = "\
UPDATE report SET status = CASE WHEN $2 THEN 'accepted' ELSE 'rejected' END, \
    handled_by = $3, handled_at = now() \
WHERE id = $1 AND status = 'open'";

/// A friend, or a pending friend request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Relation {
    pub uuid: Uuid,
    pub name: String,
    pub created_ms: i64,
}

/// The friend state of one player.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Relations {
    pub friends: Vec<(Uuid, String)>,
    pub incoming: Vec<Relation>,
    pub outgoing: Vec<Relation>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenReport {
    pub id: i64,
    pub reporter_name: String,
    pub target_name: String,
    pub reason: String,
    pub server: String,
    pub created_at_ms: i64,
}

pub async fn load_relations(db: &Db, uuid: Uuid) -> Result<Relations, DbError> {
    let c = db.client();
    let params: [&(dyn tokio_postgres::types::ToSql + Sync); 1] = [&uuid];
    let (friends, requests) = tokio::try_join!(
        c.query(LOAD_FRIENDS_SQL, &params),
        c.query(LOAD_REQUESTS_SQL, &params),
    )?;
    let mut out = Relations {
        friends: friends.iter().map(|r| (r.get(0), r.get(1))).collect(),
        ..Relations::default()
    };
    for r in &requests {
        let relation = Relation {
            uuid: r.get(0),
            name: r.get(1),
            created_ms: r.get(2),
        };
        if r.get(3) {
            out.incoming.push(relation);
        } else {
            out.outgoing.push(relation);
        }
    }
    Ok(out)
}

/// Open reports, oldest first.
pub async fn open_reports(db: &Db, limit: i64) -> Result<Vec<OpenReport>, DbError> {
    let rows = db.client().query(OPEN_REPORTS_SQL, &[&limit]).await?;
    Ok(rows
        .iter()
        .map(|r| OpenReport {
            id: r.get(0),
            reporter_name: r.get(1),
            target_name: r.get(2),
            reason: r.get(3),
            server: r.get(4),
            created_at_ms: r.get(5),
        })
        .collect())
}

/// Closes an open report; false when it was not open.
pub async fn handle_report(db: &Db, id: i64, accepted: bool, staff: Uuid) -> Result<bool, DbError> {
    let changed = db
        .client()
        .execute(HANDLE_REPORT_SQL, &[&id, &accepted, &staff])
        .await?;
    Ok(changed == 1)
}

fn pair(sql: &str, a: Uuid, b: Uuid) -> Write {
    Write::new(sql, vec![Value::Uuid(a), Value::Uuid(b)])
}

/// Queues a pending friend request.
pub fn write_friend_request(writer: &Writer, from: Uuid, to: Uuid) {
    writer.write_atomic(vec![pair(INSERT_REQUEST_SQL, from, to)]);
}

/// Queues the removal of a pending request (denied by `to` or cancelled by `from`).
pub fn write_friend_request_removed(writer: &Writer, from: Uuid, to: Uuid) {
    writer.write_atomic(vec![pair(DELETE_REQUEST_SQL, from, to)]);
}

/// Queues a new friendship, which also settles the requests between the two.
pub fn write_friendship(writer: &Writer, a: Uuid, b: Uuid) {
    writer.write_atomic(vec![
        pair(DELETE_REQUESTS_BETWEEN_SQL, a, b),
        pair(INSERT_FRIEND_SQL, a, b),
    ]);
}

pub fn write_friend_removed(writer: &Writer, a: Uuid, b: Uuid) {
    writer.write_atomic(vec![pair(DELETE_FRIEND_SQL, a, b)]);
}

/// Queues a block. It ends the friendship and the requests between the two as well.
pub fn write_block(writer: &Writer, blocker: Uuid, blocked: Uuid) {
    writer.write_atomic(vec![
        pair(DELETE_FRIEND_SQL, blocker, blocked),
        pair(DELETE_REQUESTS_BETWEEN_SQL, blocker, blocked),
        pair(crate::profiles::INSERT_BLOCK_SQL, blocker, blocked),
    ]);
}

pub fn write_report(writer: &Writer, reporter: Uuid, target: Uuid, reason: &str, server: &str) {
    writer.write(
        INSERT_REPORT_SQL,
        vec![
            Value::Uuid(reporter),
            Value::Uuid(target),
            Value::Text(reason.to_owned()),
            Value::Text(server.to_owned()),
        ],
    );
}
