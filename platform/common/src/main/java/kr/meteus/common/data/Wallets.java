package kr.meteus.common.data;

import java.sql.Connection;
import java.sql.PreparedStatement;
import java.sql.ResultSet;
import java.sql.SQLException;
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
}
