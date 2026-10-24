package kr.meteus.common.data;

import java.sql.Connection;
import java.sql.PreparedStatement;
import java.sql.ResultSet;
import java.sql.SQLException;
import java.util.List;
import java.util.OptionalLong;
import java.util.UUID;
import java.util.concurrent.CompletableFuture;
import kr.meteus.common.db.Database;

/**
 * Coins. Every change is one atomic update plus a ledger row keyed (uuid, reason, ref), so a reward
 * or purchase retried with the same reference is applied once; balances never go below zero.
 */
public final class Wallets {
    private final Database db;

    public Wallets(Database db) {
        this.db = db;
    }

    /**
     * Adds (or with a negative delta, spends) coins; completes with the new balance, or empty when
     * the player cannot afford it or this (reason, ref) was already applied.
     */
    public CompletableFuture<OptionalLong> change(UUID uuid, long delta, String reason, String ref) {
        return db.transaction(c -> change(c, uuid, delta, reason, ref));
    }

    static OptionalLong change(Connection c, UUID uuid, long delta, String reason, String ref) throws SQLException {
        try (PreparedStatement ps = c.prepareStatement("""
                INSERT INTO coin_ledger (uuid, delta, balance, reason, ref) VALUES (?, ?, 0, ?, ?)
                ON CONFLICT (uuid, reason, ref) DO NOTHING RETURNING id""")) {
            ps.setObject(1, uuid);
            ps.setLong(2, delta);
            ps.setString(3, reason);
            ps.setString(4, ref);
            try (ResultSet rs = ps.executeQuery()) {
                if (!rs.next()) return OptionalLong.empty(); // already applied
                long ledgerId = rs.getLong(1);
                long balance;
                try (PreparedStatement up = c.prepareStatement("""
                        INSERT INTO wallet (uuid, coins) VALUES (?, GREATEST(?, 0))
                        ON CONFLICT (uuid) DO UPDATE SET coins = wallet.coins + ?
                        WHERE wallet.coins + ? >= 0 RETURNING coins""")) {
                    up.setObject(1, uuid);
                    up.setLong(2, delta);
                    up.setLong(3, delta);
                    up.setLong(4, delta);
                    try (ResultSet r2 = up.executeQuery()) {
                        if (!r2.next()) {
                            // Not enough coins: undo the ledger row inside this transaction.
                            try (PreparedStatement del = c.prepareStatement("DELETE FROM coin_ledger WHERE id = ?")) {
                                del.setLong(1, ledgerId);
                                del.executeUpdate();
                            }
                            return OptionalLong.empty();
                        }
                        balance = r2.getLong(1);
                    }
                }
                try (PreparedStatement bal = c.prepareStatement("UPDATE coin_ledger SET balance = ? WHERE id = ?")) {
                    bal.setLong(1, balance);
                    bal.setLong(2, ledgerId);
                    bal.executeUpdate();
                }
                return OptionalLong.of(balance);
            }
        }
    }

    public CompletableFuture<Long> balance(UUID uuid) {
        return db.query(c -> {
            try (PreparedStatement ps = c.prepareStatement("SELECT coins FROM wallet WHERE uuid = ?")) {
                ps.setObject(1, uuid);
                try (ResultSet rs = ps.executeQuery()) {
                    return rs.next() ? rs.getLong(1) : 0L;
                }
            }
        });
    }

    /**
     * One coin change inside a larger transaction, sent as part of two batches instead of two
     * statements per row (a finished 16-player match pays every participant with two round trips
     * in total). Only rewards (a positive delta) take this path; spending uses {@link #change}.
     */
    public record Change(UUID uuid, long delta, String reason, String ref) {
        public Change {
            if (delta <= 0) throw new IllegalArgumentException("batched coin changes are rewards only");
        }
    }

    /**
     * Applies reward changes in two round trips: the ledger rows first (the unique (uuid, reason,
     * ref) key keeps a retried reward from paying twice) and then the balances of the rows the
     * ledger actually accepted.
     */
    static void changeAll(Connection c, List<Change> changes) throws SQLException {
        if (changes.isEmpty()) return;
        int[] accepted;
        try (PreparedStatement ps = c.prepareStatement("""
                INSERT INTO coin_ledger (uuid, delta, balance, reason, ref)
                SELECT ?, ?, w.coins + ?, ?, ? FROM wallet w WHERE w.uuid = ?
                ON CONFLICT (uuid, reason, ref) DO NOTHING""")) {
            for (Change change : changes) {
                ps.setObject(1, change.uuid());
                ps.setLong(2, change.delta());
                ps.setLong(3, change.delta());
                ps.setString(4, change.reason());
                ps.setString(5, change.ref());
                ps.setObject(6, change.uuid());
                ps.addBatch();
            }
            accepted = ps.executeBatch();
        }
        try (PreparedStatement ps = c.prepareStatement("UPDATE wallet SET coins = coins + ? WHERE uuid = ?")) {
            boolean any = false;
            for (int i = 0; i < changes.size(); i++) {
                if (i < accepted.length && accepted[i] == 0) continue; // already applied (a retry)
                ps.setLong(1, changes.get(i).delta());
                ps.setObject(2, changes.get(i).uuid());
                ps.addBatch();
                any = true;
            }
            if (any) ps.executeBatch();
        }
    }
}
