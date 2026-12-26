-- METEUS v7 schema, version 3: exactly-once background writes.
-- Every unit the writer queues carries an id that is recorded in the same transaction as its
-- statements. A batch replayed from the disk spool (lost commit reply, crash between the commit
-- and the spool removal) therefore changes nothing the second time.

CREATE TABLE IF NOT EXISTS applied_write (
    id         uuid        PRIMARY KEY,
    applied_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS applied_write_at ON applied_write USING brin (applied_at);
