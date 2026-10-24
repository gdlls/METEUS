DROP INDEX IF EXISTS rating_board_ranked;
CREATE INDEX rating_board_ranked ON rating (mode, elo DESC) INCLUDE (uuid, games) WHERE games >= 10;
