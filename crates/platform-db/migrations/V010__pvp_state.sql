-- PvP state that used to live only in process memory: full Glicko-2 rows, per-player kill
-- statistics, the kill log behind the 1 day / 30 day / 1 year boards, and calibration state.

ALTER TABLE pvp_glicko
    ADD COLUMN IF NOT EXISTS losses         int              NOT NULL DEFAULT 0,
    ADD COLUMN IF NOT EXISTS streak         int              NOT NULL DEFAULT 0,
    ADD COLUMN IF NOT EXISTS best_streak    int              NOT NULL DEFAULT 0,
    ADD COLUMN IF NOT EXISTS last_played_ms bigint           NOT NULL DEFAULT 0,
    ADD COLUMN IF NOT EXISTS tier_state     int              NOT NULL DEFAULT -1,
    ADD COLUMN IF NOT EXISTS peak_tier      int              NOT NULL DEFAULT -1,
    ADD COLUMN IF NOT EXISTS peak_rating    double precision NOT NULL DEFAULT 0;

CREATE TABLE IF NOT EXISTS pvp_player (
    uuid         uuid  PRIMARY KEY REFERENCES players (uuid) ON DELETE CASCADE,
    stats        jsonb NOT NULL DEFAULT '{}'::jsonb,
    selected_kit text
);

-- `kill_id` makes a replayed spool batch idempotent.
CREATE TABLE IF NOT EXISTS pvp_kill_log (
    kill_id uuid        PRIMARY KEY,
    at      timestamptz NOT NULL,
    killer  uuid        NOT NULL REFERENCES players (uuid) ON DELETE CASCADE,
    victim  uuid        NOT NULL,
    streak  int         NOT NULL
);
CREATE INDEX IF NOT EXISTS pvp_kill_log_at ON pvp_kill_log (at);

CREATE TABLE IF NOT EXISTS pvp_state (
    key   text  PRIMARY KEY,
    value jsonb NOT NULL
);
