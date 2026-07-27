package org.qoneq.minestom.manager;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.kyori.adventure.text.format.TextColor;
import org.qoneq.minestom.util.MessageUtils;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.database.DatabaseManager;
import java.sql.*;
import java.util.Date;
import java.util.UUID;
import java.util.concurrent.TimeUnit;

public class BanManager {
	public static String addressHost(java.net.InetSocketAddress a) {
		return a.getAddress() != null ? a.getAddress().getHostAddress() : a.getHostString();
	}
    private final DatabaseManager db;

    public BanManager(DatabaseManager db) {
        this.db = db;
    }

    public void handleCombatDisconnect(Player player) {
        UUID uuid = player.getUuid();
        int count = getDisconnectCount(uuid) + 1;
        updateDisconnectCount(uuid, count);

        long duration;
        String reason = "전투 중 접속 종료 (" + count + "회 누적)";

        switch (count) {
            case 1 -> duration = TimeUnit.DAYS.toMillis(1);
            case 2 -> duration = TimeUnit.DAYS.toMillis(3);
            case 3 -> duration = TimeUnit.DAYS.toMillis(7);
            case 4 -> duration = TimeUnit.DAYS.toMillis(30);
            case 5 -> duration = TimeUnit.DAYS.toMillis(90);
            case 6 -> duration = TimeUnit.DAYS.toMillis(180);
            case 7 -> duration = TimeUnit.DAYS.toMillis(365);
            case 8 -> duration = TimeUnit.DAYS.toMillis(730);
            case 9 -> duration = TimeUnit.DAYS.toMillis(2190);
            default -> duration = -1; // Permanent
        }

        if (duration == -1) {
            permanentBan(player, reason + " - 누적 초과로 인한 영구 차단");
        } else {
            temporaryBan(player, reason, new Date(System.currentTimeMillis() + duration));
        }
    }

    public int getDisconnectCount(UUID uuid) {
        try (Connection conn = db.getConnection();
                PreparedStatement ps = conn.prepareStatement("SELECT disconnect_count FROM ban_data WHERE uuid = ?")) {
            ps.setString(1, uuid.toString());
            ResultSet rs = ps.executeQuery();
            if (rs.next()) {
                return rs.getInt("disconnect_count");
            }
        } catch (SQLException e) {
            org.qoneq.minestom.util.SafeLog.warn("Exception occurred", e);
        }
        return 0;
    }

    private void updateDisconnectCount(UUID uuid, int count) {
        try (Connection conn = db.getConnection();
                PreparedStatement ps = conn.prepareStatement(
                        "INSERT INTO ban_data (uuid, disconnect_count) VALUES (?, ?) " +
                                "ON CONFLICT(uuid) DO UPDATE SET disconnect_count = excluded.disconnect_count")) {
            ps.setString(1, uuid.toString());
            ps.setInt(2, count);
            ps.executeUpdate();
        } catch (SQLException e) {
            org.qoneq.minestom.util.SafeLog.warn("Exception occurred", e);
        }
    }

    public void permanentBan(Player player, String reason) {
        saveBan(player.getUuid(), -1L, reason);
        player.kick(formatBanMessage(reason, null));
    }

    public void temporaryBan(Player player, String reason, Date expiry) {
        saveBan(player.getUuid(), expiry.getTime(), reason);
        player.kick(formatBanMessage(reason, expiry));
    }

    private void saveBan(UUID uuid, long expiry, String reason) {
        try (Connection conn = db.getConnection();
                PreparedStatement ps = conn.prepareStatement(
                        "INSERT INTO ban_data (uuid, ban_expiry, ban_reason) VALUES (?, ?, ?) " +
                                "ON CONFLICT(uuid) DO UPDATE SET ban_expiry = excluded.ban_expiry, ban_reason = excluded.ban_reason")) {
            ps.setString(1, uuid.toString());
            ps.setLong(2, expiry);
            ps.setString(3, reason);
            ps.executeUpdate();
        } catch (SQLException e) {
            org.qoneq.minestom.util.SafeLog.warn("Exception occurred", e);
        }
    }

    public void loadPlayerData(UUID uuid) {
        // Optional: preload mute state into cache if needed
    }

    public boolean isMuted(UUID uuid) {
        try (Connection conn = db.getConnection();
                PreparedStatement ps = conn.prepareStatement("SELECT mute_expiry FROM ban_data WHERE uuid = ?")) {
            ps.setString(1, uuid.toString());
            ResultSet rs = ps.executeQuery();
            if (rs.next()) {
                long expiry = rs.getLong("mute_expiry");
                return expiry > System.currentTimeMillis() || expiry == -1;
            }
        } catch (SQLException e) {
            // Column may not exist yet
        }
        return false;
    }

    /** @param durationMinutes -1 for permanent */
    public void ban(UUID uuid, int durationMinutes, String reason) {
        if (durationMinutes == -1) {
            saveBan(uuid, -1L, reason);
        } else {
            saveBan(uuid, System.currentTimeMillis() + TimeUnit.MINUTES.toMillis(durationMinutes), reason);
        }
    }

    /** @param expiryTimeMillis expiry timestamp, or -1 for permanent */
    public void ban(UUID uuid, long expiryTimeMillis, String reason) {
        saveBan(uuid, expiryTimeMillis, reason);
    }

    public boolean isBanned(UUID uuid) {
        try (Connection conn = db.getConnection();
                PreparedStatement ps = conn.prepareStatement("SELECT ban_expiry FROM ban_data WHERE uuid = ?")) {
            ps.setString(1, uuid.toString());
            ResultSet rs = ps.executeQuery();
            if (rs.next()) {
                long expiry = rs.getLong("ban_expiry");
                if (expiry == -1)
                    return true;
                return expiry > System.currentTimeMillis();
            }
        } catch (SQLException e) {
            org.qoneq.minestom.util.SafeLog.warn("Exception occurred", e);
        }
        return false;
    }

    public boolean isIpBanned(String ip) {
        try (Connection conn = db.getConnection();
                PreparedStatement ps = conn.prepareStatement("SELECT ban_expiry FROM ip_bans WHERE ip = ?")) {
            ps.setString(1, ip);
            ResultSet rs = ps.executeQuery();
            if (rs.next()) {
                long expiry = rs.getLong("ban_expiry");
                if (expiry == -1)
                    return true;
                return expiry > System.currentTimeMillis();
            }
        } catch (SQLException e) {
            org.qoneq.minestom.util.SafeLog.warn("Exception occurred", e);
        }
        return false;
    }

    public String getIpBanReason(String ip) {
        try (Connection conn = db.getConnection();
                PreparedStatement ps = conn.prepareStatement("SELECT ban_reason FROM ip_bans WHERE ip = ?")) {
            ps.setString(1, ip);
            ResultSet rs = ps.executeQuery();
            if (rs.next()) {
                return rs.getString("ban_reason");
            }
        } catch (SQLException e) {
            org.qoneq.minestom.util.SafeLog.warn("Exception occurred", e);
        }
        return "Unknown reason";
    }

    public void ipBan(String ip, int durationMinutes, String reason) {
        long expiry = durationMinutes == -1 ? -1L : System.currentTimeMillis() + TimeUnit.MINUTES.toMillis(durationMinutes);
        try (Connection conn = db.getConnection();
                PreparedStatement ps = conn.prepareStatement(
                        "INSERT INTO ip_bans (ip, ban_expiry, ban_reason) VALUES (?, ?, ?) " +
                                "ON CONFLICT(ip) DO UPDATE SET ban_expiry = excluded.ban_expiry, ban_reason = excluded.ban_reason")) {
            ps.setString(1, ip);
            ps.setLong(2, expiry);
            ps.setString(3, reason);
            ps.executeUpdate();
        } catch (SQLException e) {
            org.qoneq.minestom.util.SafeLog.warn("Exception occurred", e);
        }
    }

    public void unbanIp(String ip) {
        try (Connection conn = db.getConnection();
                PreparedStatement ps = conn.prepareStatement("DELETE FROM ip_bans WHERE ip = ?")) {
            ps.setString(1, ip);
            ps.executeUpdate();
        } catch (SQLException e) {
            org.qoneq.minestom.util.SafeLog.warn("Exception occurred", e);
        }
    }

    public String getBanReason(UUID uuid) {
        try (Connection conn = db.getConnection();
                PreparedStatement ps = conn.prepareStatement("SELECT ban_reason FROM ban_data WHERE uuid = ?")) {
            ps.setString(1, uuid.toString());
            ResultSet rs = ps.executeQuery();
            if (rs.next()) {
                return rs.getString("ban_reason");
            }
        } catch (SQLException e) {
            org.qoneq.minestom.util.SafeLog.warn("Exception occurred", e);
        }
        return "Unknown reason";
    }

    public Date getBanExpiry(UUID uuid) {
        try (Connection conn = db.getConnection();
                PreparedStatement ps = conn.prepareStatement("SELECT ban_expiry FROM ban_data WHERE uuid = ?")) {
            ps.setString(1, uuid.toString());
            ResultSet rs = ps.executeQuery();
            if (rs.next()) {
                long expiry = rs.getLong("ban_expiry");
                return expiry == -1 ? null : new Date(expiry);
            }
        } catch (SQLException e) {
            org.qoneq.minestom.util.SafeLog.warn("Exception occurred", e);
        }
        return null;
    }

    public void unban(UUID uuid) {
        try (Connection conn = db.getConnection();
                PreparedStatement ps = conn
                        .prepareStatement("UPDATE ban_data SET ban_expiry = 0, ban_reason = NULL WHERE uuid = ?")) {
            ps.setString(1, uuid.toString());
            ps.executeUpdate();
        } catch (SQLException e) {
            org.qoneq.minestom.util.SafeLog.warn("Exception occurred", e);
        }
    }

    public void unban(String name) {
        try (Connection conn = db.getConnection();
                PreparedStatement ps = conn.prepareStatement(
                        "UPDATE ban_data SET ban_expiry = 0, ban_reason = NULL WHERE uuid IN (SELECT uuid FROM player_stats WHERE name = ? COLLATE NOCASE)")) {
            ps.setString(1, name);
            ps.executeUpdate();
        } catch (SQLException e) {
            org.qoneq.minestom.util.SafeLog.warn("Exception occurred", e);
        }
    }

    public Component formatBanMessage(String reason, Date expiry) {
        return Component.text()
                .append(Component.text("§c§l==========================================\n"))
                .append(Component.text("§f§l           ")).append(MessageUtils.getMeteusComponent()).append(Component.text(" 서버 차단\n"))
                .append(Component.text("§c§l==========================================\n\n"))
                .append(Component.text("§e§l사유: " + reason + "\n\n"))
                .append(expiry != null ? Component.text("§f해제 일시: §a§l" + expiry.toString() + "\n\n")
                        : Component.text("§f해제 일시: §c§l영구 차단\n\n"))
                .append(Component.text("§7문의사항이 있으시면 관리자에게 문의하세요.\n"))
                .append(Component.text("§c§l=========================================="))
                .build();
    }
}
