-- METEUS v7 schema, version 1: the core the runtime needs from the first boot.
-- The full cleaned schema (profiles, ranks, economy, cosmetics, stats, matches) replaces the
-- Java V001-V004 files in P5; only tables something actually reads are created.

CREATE TABLE players (
    uuid        uuid        PRIMARY KEY,
    name        text        NOT NULL,
    first_seen  timestamptz NOT NULL DEFAULT now(),
    last_seen   timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX players_name_lower ON players (lower(name));
