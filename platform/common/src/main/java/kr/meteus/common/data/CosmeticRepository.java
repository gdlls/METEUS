package kr.meteus.common.data;

import java.sql.PreparedStatement;
import java.sql.ResultSet;
import java.util.HashMap;
import java.util.HashSet;
import java.util.Map;
import java.util.OptionalLong;
import java.util.Set;
import java.util.UUID;
import java.util.concurrent.CompletableFuture;
import kr.meteus.common.db.Database;

/** Owned and equipped cosmetics; a purchase spends coins and adds the cosmetic in one transaction. */
public final class CosmeticRepository {
    public record Owned(Set<String> owned, Map<String, String> equipped) {}

    public enum Purchase { OK, ALREADY_OWNED, NOT_ENOUGH_COINS }

    private final Database db;

    public CosmeticRepository(Database db) {
        this.db = db;
    }

    public CompletableFuture<Owned> load(UUID uuid) {
        return db.query(c -> {
            Set<String> owned = new HashSet<>();
            Map<String, String> equipped = new HashMap<>();
            try (PreparedStatement ps = c.prepareStatement("SELECT cosmetic FROM cosmetic_owned WHERE uuid = ?")) {
                ps.setObject(1, uuid);
                try (ResultSet rs = ps.executeQuery()) {
                    while (rs.next()) owned.add(rs.getString(1));
                }
            }
            try (PreparedStatement ps = c.prepareStatement("SELECT type, cosmetic FROM cosmetic_equipped WHERE uuid = ?")) {
                ps.setObject(1, uuid);
                try (ResultSet rs = ps.executeQuery()) {
                    while (rs.next()) equipped.put(rs.getString(1), rs.getString(2));
                }
            }
            return new Owned(owned, equipped);
        });
    }

    /** Buys and equips; the ledger entry is keyed by the cosmetic, so a cosmetic is never paid twice. */
    public CompletableFuture<Purchase> buy(UUID uuid, String type, String cosmetic, long price) {
        return db.transaction(c -> {
            try (PreparedStatement check = c.prepareStatement(
                    "SELECT 1 FROM cosmetic_owned WHERE uuid = ? AND cosmetic = ?")) {
                check.setObject(1, uuid);
                check.setString(2, cosmetic);
                try (ResultSet rs = check.executeQuery()) {
                    if (rs.next()) return Purchase.ALREADY_OWNED;
                }
            }
            if (price > 0) {
                OptionalLong balance = Wallets.change(c, uuid, -price, "cosmetic", cosmetic);
                if (balance.isEmpty()) return Purchase.NOT_ENOUGH_COINS;
            }
            try (PreparedStatement ps = c.prepareStatement("""
                    INSERT INTO cosmetic_owned (uuid, cosmetic, source) VALUES (?, ?, 'purchase') ON CONFLICT DO NOTHING""")) {
                ps.setObject(1, uuid);
                ps.setString(2, cosmetic);
                if (ps.executeUpdate() == 0) return Purchase.ALREADY_OWNED;
            }
            equip(c, uuid, type, cosmetic);
            return Purchase.OK;
        });
    }

    /** Equips ({@code cosmetic} non-null) or unequips a type. */
    public CompletableFuture<Void> equip(UUID uuid, String type, String cosmetic) {
        return db.query(c -> {
            equip(c, uuid, type, cosmetic);
            return null;
        });
    }

    private static void equip(java.sql.Connection c, UUID uuid, String type, String cosmetic) throws java.sql.SQLException {
        if (cosmetic == null) {
            try (PreparedStatement ps = c.prepareStatement("DELETE FROM cosmetic_equipped WHERE uuid = ? AND type = ?")) {
                ps.setObject(1, uuid);
                ps.setString(2, type);
                ps.executeUpdate();
            }
            return;
        }
        try (PreparedStatement ps = c.prepareStatement("""
                INSERT INTO cosmetic_equipped (uuid, type, cosmetic) VALUES (?, ?, ?)
                ON CONFLICT (uuid, type) DO UPDATE SET cosmetic = excluded.cosmetic""")) {
            ps.setObject(1, uuid);
            ps.setString(2, type);
            ps.setString(3, cosmetic);
            ps.executeUpdate();
        }
    }
}
