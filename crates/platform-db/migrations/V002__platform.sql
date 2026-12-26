-- METEUS v7 schema, version 2: cleaned platform & game tables (no unused guild /
-- achievement / generic kit_layout tables). Runs cleanly after V001__core.sql.

ALTER TABLE players
    ADD COLUMN IF NOT EXISTS name_lower      text GENERATED ALWAYS AS (lower(name)) STORED,
    ADD COLUMN IF NOT EXISTS skin_value      text,
    ADD COLUMN IF NOT EXISTS skin_signature  text,
    ADD COLUMN IF NOT EXISTS nick            text,
    ADD COLUMN IF NOT EXISTS settings        jsonb       NOT NULL DEFAULT '{}'::jsonb,
    ADD COLUMN IF NOT EXISTS last_server     text,
    ADD COLUMN IF NOT EXISTS last_ip         inet,
    ADD COLUMN IF NOT EXISTS play_seconds    bigint      NOT NULL DEFAULT 0 CHECK (play_seconds >= 0),
    ADD COLUMN IF NOT EXISTS rules_agreed_at timestamptz;

CREATE UNIQUE INDEX IF NOT EXISTS players_nick_lower ON players (lower(nick)) WHERE nick IS NOT NULL;

-- Ranks -------------------------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS player_rank (
    uuid       uuid        NOT NULL REFERENCES players (uuid) ON DELETE CASCADE,
    rank       text        NOT NULL,
    source     text        NOT NULL CHECK (source IN ('purchase', 'console', 'staff', 'grant')),
    granted_by uuid,
    granted_at timestamptz NOT NULL DEFAULT now(),
    expires_at timestamptz,
    PRIMARY KEY (uuid, rank)
);

-- Economy (atomic, idempotent ledger keyed by (uuid, reason, ref)) --------------------------------
CREATE TABLE IF NOT EXISTS wallet (
    uuid  uuid   PRIMARY KEY REFERENCES players (uuid) ON DELETE CASCADE,
    coins bigint NOT NULL DEFAULT 0 CHECK (coins >= 0)
);

CREATE TABLE IF NOT EXISTS coin_ledger (
    id         bigserial PRIMARY KEY,
    uuid       uuid        NOT NULL REFERENCES players (uuid) ON DELETE CASCADE,
    delta      bigint      NOT NULL,
    balance    bigint      NOT NULL,
    reason     text        NOT NULL,
    ref        text        NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (uuid, reason, ref)
);

-- Ratings, stats & matches ------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS rating (
    uuid  uuid NOT NULL REFERENCES players (uuid) ON DELETE CASCADE,
    mode  text NOT NULL,
    elo   int  NOT NULL CHECK (elo BETWEEN 0 AND 5000),
    peak  int  NOT NULL,
    games int  NOT NULL DEFAULT 0,
    wins  int  NOT NULL DEFAULT 0,
    PRIMARY KEY (uuid, mode)
);
CREATE INDEX IF NOT EXISTS rating_board_ranked
    ON rating (mode, elo DESC) INCLUDE (uuid, games) WHERE games >= 5;

CREATE TABLE IF NOT EXISTS pvp_glicko (
    uuid          uuid             NOT NULL REFERENCES players (uuid) ON DELETE CASCADE,
    kit           text             NOT NULL,
    rating        double precision NOT NULL DEFAULT 1500.0,
    rd            double precision NOT NULL DEFAULT 350.0,
    volatility    double precision NOT NULL DEFAULT 0.06,
    placements    int              NOT NULL DEFAULT 0,
    games         int              NOT NULL DEFAULT 0,
    wins          int              NOT NULL DEFAULT 0,
    last_decay_at timestamptz,
    PRIMARY KEY (uuid, kit)
);

CREATE TABLE IF NOT EXISTS stat_counter (
    uuid  uuid   NOT NULL REFERENCES players (uuid) ON DELETE CASCADE,
    mode  text   NOT NULL,
    stat  text   NOT NULL,
    value bigint NOT NULL DEFAULT 0,
    PRIMARY KEY (uuid, mode, stat)
);
CREATE INDEX IF NOT EXISTS stat_counter_board_cover
    ON stat_counter (mode, stat, value DESC) INCLUDE (uuid);

CREATE TABLE IF NOT EXISTS match_record (
    match_id   uuid        PRIMARY KEY,
    mode       text        NOT NULL,
    map        text,
    server     text        NOT NULL,
    started_at timestamptz NOT NULL,
    ended_at   timestamptz NOT NULL,
    data       jsonb       NOT NULL DEFAULT '{}'::jsonb
);
CREATE INDEX IF NOT EXISTS match_record_ended ON match_record (ended_at DESC);

CREATE TABLE IF NOT EXISTS match_player (
    match_id   uuid NOT NULL REFERENCES match_record (match_id) ON DELETE CASCADE,
    uuid       uuid NOT NULL REFERENCES players (uuid) ON DELETE CASCADE,
    team       text,
    placement  int  NOT NULL,
    elo_before int,
    elo_after  int,
    PRIMARY KEY (match_id, uuid)
);
CREATE INDEX IF NOT EXISTS match_player_by_player ON match_player (uuid);

-- PvP custom kits & BedWars per-player state ------------------------------------------------------
CREATE TABLE IF NOT EXISTS custom_kit (
    uuid       uuid        NOT NULL REFERENCES players (uuid) ON DELETE CASCADE,
    slot       int         NOT NULL CHECK (slot >= 0),
    name       text        NOT NULL,
    contents   jsonb       NOT NULL,
    updated_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (uuid, slot)
);

CREATE TABLE IF NOT EXISTS pvp_kit_layout (
    uuid   uuid  NOT NULL REFERENCES players (uuid) ON DELETE CASCADE,
    kit    text  NOT NULL,
    layout jsonb NOT NULL,
    PRIMARY KEY (uuid, kit)
);

CREATE TABLE IF NOT EXISTS bw_quick_buy (
    uuid    uuid NOT NULL REFERENCES players (uuid) ON DELETE CASCADE,
    slot    int  NOT NULL,
    element text NOT NULL,
    PRIMARY KEY (uuid, slot)
);

CREATE TABLE IF NOT EXISTS bw_level (
    uuid      uuid NOT NULL PRIMARY KEY REFERENCES players (uuid) ON DELETE CASCADE,
    level     int  NOT NULL DEFAULT 1,
    xp        int  NOT NULL DEFAULT 0,
    name      text,
    next_cost int  NOT NULL DEFAULT 0
);

-- Cosmetics ---------------------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS cosmetic_owned (
    uuid        uuid        NOT NULL REFERENCES players (uuid) ON DELETE CASCADE,
    cosmetic    text        NOT NULL,
    source      text        NOT NULL,
    acquired_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (uuid, cosmetic)
);

CREATE TABLE IF NOT EXISTS cosmetic_equipped (
    uuid     uuid NOT NULL REFERENCES players (uuid) ON DELETE CASCADE,
    type     text NOT NULL,
    cosmetic text NOT NULL,
    PRIMARY KEY (uuid, type)
);

-- Social ------------------------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS friend (
    a     uuid        NOT NULL REFERENCES players (uuid) ON DELETE CASCADE,
    b     uuid        NOT NULL REFERENCES players (uuid) ON DELETE CASCADE,
    since timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (a, b),
    CHECK (a < b)
);
CREATE INDEX IF NOT EXISTS friend_b ON friend (b);

CREATE TABLE IF NOT EXISTS friend_request (
    from_uuid  uuid        NOT NULL REFERENCES players (uuid) ON DELETE CASCADE,
    to_uuid    uuid        NOT NULL REFERENCES players (uuid) ON DELETE CASCADE,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (from_uuid, to_uuid),
    CHECK (from_uuid <> to_uuid)
);
CREATE INDEX IF NOT EXISTS friend_request_to ON friend_request (to_uuid);

CREATE TABLE IF NOT EXISTS block (
    blocker    uuid        NOT NULL REFERENCES players (uuid) ON DELETE CASCADE,
    blocked    uuid        NOT NULL REFERENCES players (uuid) ON DELETE CASCADE,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (blocker, blocked)
);

-- Moderation --------------------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS punishment (
    id            bigserial PRIMARY KEY,
    uuid          uuid,
    ip            inet,
    kind          text        NOT NULL CHECK (kind IN ('ban', 'mute', 'kick', 'warn')),
    reason        text        NOT NULL,
    issued_by     uuid,
    issued_at     timestamptz NOT NULL DEFAULT now(),
    expires_at    timestamptz,
    revoked_at    timestamptz,
    revoked_by    uuid,
    revoke_reason text,
    CHECK (uuid IS NOT NULL OR ip IS NOT NULL)
);
CREATE INDEX IF NOT EXISTS punishment_active_mute
    ON punishment (uuid, expires_at DESC) WHERE kind = 'mute' AND revoked_at IS NULL;
CREATE INDEX IF NOT EXISTS punishment_active_ban
    ON punishment (uuid, expires_at DESC) WHERE kind = 'ban' AND revoked_at IS NULL;
CREATE INDEX IF NOT EXISTS punishment_active_ip
    ON punishment (ip, kind) WHERE revoked_at IS NULL AND ip IS NOT NULL;

CREATE TABLE IF NOT EXISTS report (
    id         bigserial PRIMARY KEY,
    reporter   uuid        NOT NULL REFERENCES players (uuid),
    target     uuid        NOT NULL REFERENCES players (uuid),
    reason     text        NOT NULL,
    server     text        NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    status     text        NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'accepted', 'rejected')),
    handled_by uuid,
    handled_at timestamptz
);
CREATE INDEX IF NOT EXISTS report_open ON report (created_at) WHERE status = 'open';

-- Quests, parkour & audit log ---------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS quest_progress (
    uuid         uuid NOT NULL REFERENCES players (uuid) ON DELETE CASCADE,
    quest        text NOT NULL,
    period       text NOT NULL,
    progress     int  NOT NULL DEFAULT 0,
    completed_at timestamptz,
    PRIMARY KEY (uuid, quest, period)
);

CREATE TABLE IF NOT EXISTS parkour_best (
    uuid        uuid        NOT NULL REFERENCES players (uuid) ON DELETE CASCADE,
    course      text        NOT NULL,
    millis      int         NOT NULL CHECK (millis > 0),
    achieved_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (uuid, course)
);
CREATE INDEX IF NOT EXISTS parkour_best_board ON parkour_best (course, millis);

CREATE TABLE IF NOT EXISTS admin_log (
    id         bigserial PRIMARY KEY,
    actor      uuid,
    action     text        NOT NULL,
    target     text,
    detail     jsonb       NOT NULL DEFAULT '{}'::jsonb,
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS admin_log_created ON admin_log (created_at DESC);
