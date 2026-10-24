-- Board indexes: the leaderboard queries read (mode, value DESC) and only ever show players who
-- finished their placement games; the moderator reads one player's active mute or ban. Covering the
-- player id (INCLUDE) lets top-10 and "my place" queries run index-only.
CREATE INDEX rating_board_ranked ON rating (mode, elo DESC) INCLUDE (uuid) WHERE games >= 5;
CREATE INDEX stat_counter_board_cover ON stat_counter (mode, stat, value DESC) INCLUDE (uuid);
CREATE INDEX punishment_active_mute ON punishment (uuid, expires_at DESC) WHERE kind = 'mute' AND revoked_at IS NULL;
CREATE INDEX punishment_active_ban ON punishment (uuid, expires_at DESC) WHERE kind = 'ban' AND revoked_at IS NULL;
