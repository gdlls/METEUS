package org.qoneq.minestom.manager;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.kyori.adventure.text.format.TextColor;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.database.DatabaseManager;
import org.qoneq.minestom.guild.Guild;
import org.qoneq.minestom.rank.Rank;
import java.sql.*;
import java.util.*;
import java.util.concurrent.ConcurrentHashMap;

public class GuildManager {
    private final DatabaseManager db;
    private final PlayerDataManager playerDataManager;
    private final Map<String, Guild> guilds = new ConcurrentHashMap<>();
    private final Map<UUID, Guild> playerGuilds = new ConcurrentHashMap<>();
    private final Map<UUID, String> pendingInvites = new ConcurrentHashMap<>();

    public GuildManager(DatabaseManager db, PlayerDataManager playerDataManager) {
        this.db = db;
        this.playerDataManager = playerDataManager;
        loadGuilds();
    }

    private void loadGuilds() {
        try (Connection conn = db.getConnection()) {
            try (PreparedStatement ps = conn.prepareStatement("SELECT * FROM guilds")) {
                ResultSet rs = ps.executeQuery();
                while (rs.next()) {
                    String name = rs.getString("name");
                    UUID ownerUuid = UUID.fromString(rs.getString("owner_uuid"));
                    String colorStr = rs.getString("color");

                    Guild guild = new Guild(name, ownerUuid);
                    try {
                        guild.setColor(TextColor.fromHexString(colorStr) != null ? TextColor.fromHexString(colorStr)
                                : NamedTextColor.NAMES.value(colorStr.toLowerCase()));
                    } catch (Exception ignore) {
                    }
                    guilds.put(name.toLowerCase(), guild);
                }
            }

            try (PreparedStatement ps = conn.prepareStatement("SELECT * FROM guild_members")) {
                ResultSet rs = ps.executeQuery();
                while (rs.next()) {
                    String guildName = rs.getString("guild_name");
                    UUID playerUuid = UUID.fromString(rs.getString("player_uuid"));

                    Guild guild = guilds.get(guildName.toLowerCase());
                    if (guild != null) {
                        guild.addMember(playerUuid);
                        playerGuilds.put(playerUuid, guild);
                    }
                }
            }
        } catch (SQLException e) {
            org.qoneq.minestom.util.SafeLog.warn("Exception occurred", e);
        }
    }

    public void saveGuilds() {
        try (Connection conn = db.getConnection()) {
            conn.setAutoCommit(false);
            try {
                // Clear existing data (simpler than syncing for now)
                try (Statement stmt = conn.createStatement()) {
                    stmt.execute("DELETE FROM guild_members");
                    stmt.execute("DELETE FROM guilds");
                }

                // Insert guilds
                try (PreparedStatement ps = conn.prepareStatement("INSERT INTO guilds (name, owner_uuid, color) VALUES (?, ?, ?)")) {
                    for (Guild guild : guilds.values()) {
                        ps.setString(1, guild.getName());
                        ps.setString(2, guild.getOwnerUUID().toString());
                        ps.setString(3, guild.getColor().asHexString());
                        ps.addBatch();
                    }
                    ps.executeBatch();
                }

                // Insert members
                try (PreparedStatement ps = conn.prepareStatement("INSERT INTO guild_members (guild_name, player_uuid) VALUES (?, ?)")) {
                    for (Guild guild : guilds.values()) {
                        for (UUID member : guild.getMembers()) {
                            ps.setString(1, guild.getName());
                            ps.setString(2, member.toString());
                            ps.addBatch();
                        }
                    }
                    ps.executeBatch();
                }

                conn.commit();
            } catch (SQLException e) {
                conn.rollback();
                throw e;
            } finally {
                conn.setAutoCommit(true);
            }
        } catch (SQLException e) {
            org.qoneq.minestom.util.SafeLog.warn("Exception occurred", e);
        }
    }

    public Guild createGuild(String name, UUID owner) {
        if (guilds.containsKey(name.toLowerCase()))
            return null;
        if (playerGuilds.containsKey(owner))
            return null;

        Guild guild = new Guild(name, owner);
        guilds.put(name.toLowerCase(), guild);
        playerGuilds.put(owner, guild);
        return guild;
    }

    public void disbandGuild(String name) {
        Guild guild = guilds.get(name.toLowerCase());
        if (guild != null) {
            for (UUID member : guild.getMembers()) {
                playerGuilds.remove(member);
            }
            guilds.remove(name.toLowerCase());
        }
    }

    public boolean joinGuild(UUID player, String guildName) {
        Guild guild = guilds.get(guildName.toLowerCase());
        if (guild == null)
            return false;
        if (playerGuilds.containsKey(player))
            return false;

        // 닉네임 사용 중인 길드장은 선택 랭크 기준으로 길드원 제한 적용
        Rank ownerRank = NickManager.getEffectiveRank(guild.getOwnerUUID(),
                playerDataManager.getStats(guild.getOwnerUUID()).getRank());
        if (guild.getMembers().size() >= ownerRank.getMaxGuildMembers()) {
            return false;
        }

        guild.addMember(player);
        playerGuilds.put(player, guild);
        return true;
    }

    public void leaveGuild(UUID player) {
        Guild guild = playerGuilds.get(player);
        if (guild != null) {
            guild.removeMember(player);
            playerGuilds.remove(player);

            if (guild.getMembers().isEmpty()) {
                guilds.remove(guild.getName().toLowerCase());
            } else if (guild.isOwner(player)) {
                disbandGuild(guild.getName());
            }
        }
    }

    public void kickMember(UUID owner, UUID target) {
        Guild guild = playerGuilds.get(owner);
        if (guild != null && guild.isOwner(owner)) {
            if (guild.isMember(target) && !guild.isOwner(target)) {
                guild.removeMember(target);
                playerGuilds.remove(target);
            }
        }
    }

    public Guild getGuild(String name) {
        return guilds.get(name.toLowerCase());
    }

    public Guild getPlayerGuild(UUID player) {
        return playerGuilds.get(player);
    }

    public void invitePlayer(UUID target, String guildName) {
        pendingInvites.put(target, guildName);
    }

    public String getInvite(UUID target) {
        return pendingInvites.get(target);
    }

    public void removeInvite(UUID target) {
        pendingInvites.remove(target);
    }

    public void broadcastToGuild(String guildName, Component message) {
        Guild guild = guilds.get(guildName.toLowerCase());
        if (guild == null)
            return;

        for (UUID memberUUID : guild.getMembers()) {
            Player online = net.minestom.server.MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(memberUUID);
            if (online != null && online.isOnline()) {
                online.sendMessage(message);
            }
        }
    }

    public void sendGuildChatMessage(Player player, String message) {
        Guild guild = playerGuilds.get(player.getUuid());
        if (guild == null) {
            player.sendMessage(Component.text("§c가입된 길드가 없습니다."));
            return;
        }

        Component formatted = Component.text("§6" + guild.getName() + " §f" + player.getUsername() + ": " + message);
        broadcastToGuild(guild.getName(), formatted);
    }
}
