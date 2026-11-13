package com.meteus.platform;

import com.meteus.data.Database;
import com.meteus.rank.Rank;
import com.meteus.rank.RankRepository;
import java.sql.Connection;
import java.sql.PreparedStatement;
import java.sql.ResultSet;
import java.sql.SQLException;
import java.util.HashMap;
import java.util.Locale;
import java.util.Map;
import java.util.UUID;

/**
 * METEUS: the PvP ranks (YOUTUBER, MODERATOR, ADMIN, OWNER) are the network ranks of the same names in
 * {@code player_rank}, so a rank given on the PvP server (/setrank) or by the proxy (/rank) is the same
 * rank everywhere. Purchased ranks (VIP ...) are the network's own and not touched here. The
 * plugin's own row keeps what only the PvP server needs (whether it gave operator status).
 */
public final class NetworkRanks {
    private NetworkRanks() {
    }

    private static final String IDS = "('youtuber', 'moderator', 'admin', 'owner')";

    private static Rank rankOf(String networkId) {
        try {
            return Rank.valueOf(networkId.toUpperCase(Locale.ROOT));
        } catch (IllegalArgumentException e) {
            return Rank.DEFAULT;
        }
    }

    private static Rank higher(Rank a, Rank b) {
        return b.ordinal() > a.ordinal() ? b : a; // declared from lowest to highest
    }

    /** Every player's PvP rank on the network (highest unexpired of the four), with the network name. */
    public static Map<UUID, Map.Entry<Rank, String>> all(Database db) throws SQLException {
        Map<UUID, Map.Entry<Rank, String>> out = new HashMap<>();
        try (Connection c = db.getConnection();
             PreparedStatement ps = c.prepareStatement("SELECT r.uuid, r.rank, p.name FROM player_rank r JOIN player p ON p.uuid = r.uuid"
                 + " WHERE r.rank IN " + IDS + " AND (r.expires_at IS NULL OR r.expires_at > now())");
             ResultSet rs = ps.executeQuery()) {
            while (rs.next()) {
                UUID uuid = rs.getObject(1, UUID.class);
                Rank rank = rankOf(rs.getString(2));
                Map.Entry<Rank, String> previous = out.get(uuid);
                out.put(uuid, Map.entry(previous == null ? rank : higher(previous.getKey(), rank), rs.getString(3)));
            }
        }
        return out;
    }

    /** One player's PvP rank on the network and network name (DEFAULT and null when unknown). */
    public static Map.Entry<Rank, String> of(Database db, UUID uuid) throws SQLException {
        Rank rank = Rank.DEFAULT;
        String name = null;
        try (Connection c = db.getConnection();
             PreparedStatement ps = c.prepareStatement("SELECT p.name, r.rank FROM player p LEFT JOIN player_rank r ON r.uuid = p.uuid"
                 + " AND r.rank IN " + IDS + " AND (r.expires_at IS NULL OR r.expires_at > now()) WHERE p.uuid = ?")) {
            ps.setObject(1, uuid);
            try (ResultSet rs = ps.executeQuery()) {
                while (rs.next()) {
                    name = rs.getString(1);
                    String id = rs.getString(2);
                    if (id != null) rank = higher(rank, rankOf(id));
                }
            }
        }
        return new java.util.AbstractMap.SimpleImmutableEntry<>(rank, name);
    }

    /** Replaces the player's PvP rank on the network (DEFAULT removes it), then tells every server. */
    public static void save(Database db, UUID uuid, Rank rank) throws SQLException {
        try (Connection c = db.getConnection()) {
            boolean auto = c.getAutoCommit();
            c.setAutoCommit(false);
            try {
                try (PreparedStatement ps = c.prepareStatement("DELETE FROM player_rank WHERE uuid = ? AND rank IN " + IDS)) {
                    ps.setObject(1, uuid);
                    ps.executeUpdate();
                }
                if (rank != Rank.DEFAULT) {
                    try (PreparedStatement ps = c.prepareStatement("INSERT INTO player_rank (uuid, rank, source) VALUES (?, ?, 'grant')")) {
                        ps.setObject(1, uuid);
                        ps.setString(2, rank.name().toLowerCase(Locale.ROOT));
                        ps.executeUpdate();
                    }
                }
                c.commit();
            } catch (SQLException e) {
                c.rollback();
                throw e;
            } finally {
                c.setAutoCommit(auto);
            }
        }
        Network.invalidate("rank", uuid);
    }

    /** The plugin's row with the network's rank (and name when the row has none). */
    public static RankRepository.Entry overlay(RankRepository.Entry local, UUID uuid, Map.Entry<Rank, String> network) {
        if (local == null) {
            if (network.getKey() == Rank.DEFAULT) return null;
            return new RankRepository.Entry(uuid, network.getValue(), network.getKey(), false, 0L, "");
        }
        String name = local.name() == null || local.name().isBlank() ? network.getValue() : local.name();
        return new RankRepository.Entry(uuid, name, network.getKey(), local.opGranted(), local.updatedAt(), local.updatedBy());
    }
}
