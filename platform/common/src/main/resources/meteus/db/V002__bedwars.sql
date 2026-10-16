-- BedWars (ported BedWars1058): per-player quick buy layout and level. Stats live in stat_counter
-- (mode 'bedwars'), matches in match/match_player like every other game.
CREATE TABLE bw_quick_buy (
    uuid    uuid NOT NULL REFERENCES player ON DELETE CASCADE,
    slot    int  NOT NULL,
    element text NOT NULL,
    PRIMARY KEY (uuid, slot)
);

CREATE TABLE bw_level (
    uuid      uuid NOT NULL PRIMARY KEY REFERENCES player ON DELETE CASCADE,
    level     int  NOT NULL DEFAULT 1,
    xp        int  NOT NULL DEFAULT 0,
    name      text,
    next_cost int  NOT NULL DEFAULT 0
);
