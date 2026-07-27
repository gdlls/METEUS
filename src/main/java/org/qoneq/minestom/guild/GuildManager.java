package org.qoneq.minestom.guild;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.MinecraftServer;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.database.DatabaseManager;
import org.qoneq.minestom.manager.PlayerDataManager;

import java.sql.Connection;
import java.sql.PreparedStatement;
import java.sql.ResultSet;
import java.util.*;
import java.util.concurrent.ConcurrentHashMap;

public class GuildManager {
    private final DatabaseManager databaseManager;
    private final PlayerDataManager playerDataManager;
    private final Map<String, Guild> guildCache = new ConcurrentHashMap<>();
    private final Map<UUID, String> playerGuildMap = new ConcurrentHashMap<>();
    private final Map<UUID, String> pendingInvites = new ConcurrentHashMap<>();
    private final Map<UUID, String> pendingAllyInvites = new ConcurrentHashMap<>();
    private final Map<UUID, String> chatModes = new ConcurrentHashMap<>(); // "CLAN" or "ALLY"

    public void onDisconnect(Player player) {
        pendingInvites.remove(player.getUuid());
        chatModes.remove(player.getUuid());
    }

    public GuildManager(DatabaseManager databaseManager, PlayerDataManager playerDataManager) {
        this.databaseManager = databaseManager;
        this.playerDataManager = playerDataManager;
        loadAllGuilds();
    }

    private void loadAllGuilds() {
        String sql = "SELECT name, owner_uuid, color, kills, deaths FROM guilds";
        try (Connection conn = databaseManager.getConnection();
                PreparedStatement ps = conn.prepareStatement(sql);
                ResultSet rs = ps.executeQuery()) {
            while (rs.next()) {
                String name = rs.getString("name");
                UUID owner = UUID.fromString(rs.getString("owner_uuid"));
                int kills = rs.getInt("kills");
                int deaths = rs.getInt("deaths");

                Guild guild = new Guild(name, owner);
                guild.setKills(kills);
                guild.setDeaths(deaths);
                guildCache.put(name.toLowerCase(), guild);
            }
        } catch (Exception e) {
            org.qoneq.minestom.util.SafeLog.warn("Exception occurred", e);
        }

        String memberSql = "SELECT guild_name, player_uuid FROM guild_members";
        try (Connection conn = databaseManager.getConnection();
                PreparedStatement ps = conn.prepareStatement(memberSql);
                ResultSet rs = ps.executeQuery()) {
            while (rs.next()) {
                String guildName = rs.getString("guild_name");
                UUID member = UUID.fromString(rs.getString("player_uuid"));
                Guild guild = guildCache.get(guildName.toLowerCase());
                if (guild != null) {
                    guild.addMember(member);
                    playerGuildMap.put(member, guildName);
                }
            }
        } catch (Exception e) {
            org.qoneq.minestom.util.SafeLog.warn("Exception occurred", e);
        }

        String adminSql = "SELECT guild_name, player_uuid FROM guild_admins";
        try (Connection conn = databaseManager.getConnection();
                PreparedStatement ps = conn.prepareStatement(adminSql);
                ResultSet rs = ps.executeQuery()) {
            while (rs.next()) {
                String guildName = rs.getString("guild_name");
                UUID member = UUID.fromString(rs.getString("player_uuid"));
                Guild guild = guildCache.get(guildName.toLowerCase());
                if (guild != null) {
                    guild.addAdmin(member);
                }
            }
        } catch (Exception e) {
            org.qoneq.minestom.util.SafeLog.warn("Exception occurred", e);
        }

        String allySql = "SELECT guild1, guild2 FROM guild_allies";
        try (Connection conn = databaseManager.getConnection();
                PreparedStatement ps = conn.prepareStatement(allySql);
                ResultSet rs = ps.executeQuery()) {
            while (rs.next()) {
                String guild1 = rs.getString("guild1");
                String guild2 = rs.getString("guild2");
                Guild g1 = guildCache.get(guild1.toLowerCase());
                if (g1 != null) g1.addAlly(guild2);
                Guild g2 = guildCache.get(guild2.toLowerCase());
                if (g2 != null) g2.addAlly(guild1);
            }
        } catch (Exception e) {
            org.qoneq.minestom.util.SafeLog.warn("Exception occurred", e);
        }
    }

    public void invitePlayer(UUID target, String guildName) {
        pendingInvites.put(target, guildName);
    }
    public String getInvite(UUID target) { return pendingInvites.get(target); }
    public void removeInvite(UUID target) { pendingInvites.remove(target); }

    public void inviteAlly(UUID targetLeader, String guildName) { pendingAllyInvites.put(targetLeader, guildName); }
    public String getAllyInvite(UUID targetLeader) { return pendingAllyInvites.get(targetLeader); }
    public void removeAllyInvite(UUID targetLeader) { pendingAllyInvites.remove(targetLeader); }

    public String getChatMode(UUID uuid) { return chatModes.get(uuid); }
    public void setChatMode(UUID uuid, String mode) {
        if (mode == null) chatModes.remove(uuid);
        else chatModes.put(uuid, mode);
    }

    public void broadcastToGuild(String guildName, Component message) {
        Guild guild = getGuild(guildName);
        if (guild == null) return;
        guild.getMembers().forEach(uuid -> {
            Player player = MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(uuid);
            if (player != null) player.sendMessage(message);
        });
    }

    public void broadcastToAllies(String guildName, Component message) {
        Guild guild = getGuild(guildName);
        if (guild == null) return;
        Set<UUID> receivers = new HashSet<>(guild.getMembers());
        for (String allyName : guild.getAllies()) {
            Guild ally = getGuild(allyName);
            if (ally != null) receivers.addAll(ally.getMembers());
        }
        receivers.forEach(uuid -> {
            Player player = MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(uuid);
            if (player != null) player.sendMessage(message);
        });
    }

    public void createGuild(String name, UUID owner) {
        if (playerGuildMap.containsKey(owner)) {
            Player player = MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(owner);
            if (player != null) player.sendMessage(Component.text("이미 길드에 가입되어 있습니다.", NamedTextColor.RED));
            return;
        }

        if (guildCache.containsKey(name.toLowerCase())) {
            Player player = MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(owner);
            if (player != null) player.sendMessage(Component.text("이미 존재하는 이름입니다.", NamedTextColor.RED));
            return;
        }

        Guild tempGuild = new Guild(name, owner);
        guildCache.put(name.toLowerCase(), tempGuild);
        playerGuildMap.put(owner, name);

        databaseManager.getExecutor().execute(() -> {
            String sql = "INSERT INTO guilds (name, owner_uuid) VALUES (?, ?)";
            String memberSql = "INSERT INTO guild_members (guild_name, player_uuid) VALUES (?, ?)";
            try (Connection conn = databaseManager.getConnection()) {
                conn.setAutoCommit(false);
                try (PreparedStatement ps1 = conn.prepareStatement(sql);
                        PreparedStatement ps2 = conn.prepareStatement(memberSql)) {
                    ps1.setString(1, name);
                    ps1.setString(2, owner.toString());
                    ps1.executeUpdate();
                    ps2.setString(1, name);
                    ps2.setString(2, owner.toString());
                    ps2.executeUpdate();
                    conn.commit();

                    Player player = MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(owner);
                    if (player != null) player.sendMessage(Component.text("'" + name + "' 길드를 생성했습니다.", NamedTextColor.GREEN));
                } catch (Exception e) {
                    conn.rollback();
                    guildCache.remove(name.toLowerCase());
                    playerGuildMap.remove(owner);
                    Player player = MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(owner);
                    if (player != null) player.sendMessage(Component.text("생성 중 오류가 발생했습니다.", NamedTextColor.RED));
                }
            } catch (Exception e) {
                org.qoneq.minestom.util.SafeLog.warn("Exception occurred", e);
            }
        });
    }

    public void renameGuild(String oldName, String newName, Player owner) {
        Guild guild = getGuild(oldName);
        if (guild == null || !guild.isOwner(owner.getUuid())) return;

        if (guildCache.containsKey(newName.toLowerCase())) {
            owner.sendMessage(Component.text("이미 존재하는 이름입니다.", NamedTextColor.RED));
            return;
        }

        databaseManager.getExecutor().execute(() -> {
            String sql1 = "UPDATE guilds SET name = ? WHERE name = ?";
            String sql2 = "UPDATE guild_members SET guild_name = ? WHERE guild_name = ?";
            String sql3 = "UPDATE guild_admins SET guild_name = ? WHERE guild_name = ?";
            String sql4 = "UPDATE guild_allies SET guild1 = ? WHERE guild1 = ?";
            String sql5 = "UPDATE guild_allies SET guild2 = ? WHERE guild2 = ?";
            try (Connection conn = databaseManager.getConnection()) {
                conn.setAutoCommit(false);
                try (PreparedStatement p1 = conn.prepareStatement(sql1);
                     PreparedStatement p2 = conn.prepareStatement(sql2);
                     PreparedStatement p3 = conn.prepareStatement(sql3);
                     PreparedStatement p4 = conn.prepareStatement(sql4);
                     PreparedStatement p5 = conn.prepareStatement(sql5)) {
                    
                    p1.setString(1, newName); p1.setString(2, oldName); p1.executeUpdate();
                    p2.setString(1, newName); p2.setString(2, oldName); p2.executeUpdate();
                    p3.setString(1, newName); p3.setString(2, oldName); p3.executeUpdate();
                    p4.setString(1, newName); p4.setString(2, oldName); p4.executeUpdate();
                    p5.setString(1, newName); p5.setString(2, oldName); p5.executeUpdate();
                    
                    conn.commit();
                    
                    guildCache.remove(oldName.toLowerCase());
                    guild.setName(newName);
                    guildCache.put(newName.toLowerCase(), guild);
                    
                    for (UUID member : guild.getMembers()) {
                        playerGuildMap.put(member, newName);
                    }
                    
                    owner.sendMessage(Component.text("이름이 '" + newName + "'(으)로 변경되었습니다.", NamedTextColor.GREEN));
                } catch (Exception e) {
                    conn.rollback();
                    owner.sendMessage(Component.text("이름 변경 중 오류가 발생했습니다.", NamedTextColor.RED));
                }
            } catch (Exception e) {
                org.qoneq.minestom.util.SafeLog.warn("Exception occurred", e);
            }
        });
    }

    public void transferLeader(String guildName, UUID newOwnerUuid) {
        Guild guild = getGuild(guildName);
        if (guild == null || !guild.isMember(newOwnerUuid)) return;

        guild.setOwnerUUID(newOwnerUuid);
        databaseManager.getExecutor().execute(() -> {
            String sql = "UPDATE guilds SET owner_uuid = ? WHERE name = ?";
            try (Connection conn = databaseManager.getConnection();
                 PreparedStatement ps = conn.prepareStatement(sql)) {
                ps.setString(1, newOwnerUuid.toString());
                ps.setString(2, guildName);
                ps.executeUpdate();
            } catch (Exception e) {
                org.qoneq.minestom.util.SafeLog.warn("Exception occurred", e);
            }
        });
    }

    public Guild getGuild(String name) {
        if (name == null) return null;
        return guildCache.get(name.toLowerCase());
    }

    public Guild getPlayerGuild(UUID uuid) {
        String name = playerGuildMap.get(uuid);
        return name != null ? guildCache.get(name.toLowerCase()) : null;
    }

    public void addMember(String guildName, UUID player) {
        Guild guild = getGuild(guildName);
        if (guild == null) return;
        databaseManager.getExecutor().execute(() -> {
            String sql = "INSERT INTO guild_members (guild_name, player_uuid) VALUES (?, ?)";
            try (Connection conn = databaseManager.getConnection();
                    PreparedStatement ps = conn.prepareStatement(sql)) {
                ps.setString(1, guildName);
                ps.setString(2, player.toString());
                ps.executeUpdate();
                guild.addMember(player);
                playerGuildMap.put(player, guildName);
            } catch (Exception e) {
                org.qoneq.minestom.util.SafeLog.warn("Exception occurred", e);
            }
        });
    }

    public void removeMember(UUID player) {
        String guildName = playerGuildMap.get(player);
        if (guildName == null) return;
        databaseManager.getExecutor().execute(() -> {
            String sql = "DELETE FROM guild_members WHERE player_uuid = ?";
            try (Connection conn = databaseManager.getConnection();
                    PreparedStatement ps = conn.prepareStatement(sql)) {
                ps.setString(1, player.toString());
                ps.executeUpdate();
                Guild guild = guildCache.get(guildName.toLowerCase());
                if (guild != null) {
                    guild.removeMember(player);
                    playerGuildMap.remove(player);
                    if (guild.isAdmin(player)) {
                        guild.removeAdmin(player);
                        try (PreparedStatement ps2 = conn.prepareStatement("DELETE FROM guild_admins WHERE player_uuid = ?")) {
                            ps2.setString(1, player.toString());
                            ps2.executeUpdate();
                        } catch (Exception ignored) {}
                    }
                }

                Player onlinePlayer = MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(player);
                if (onlinePlayer != null) {
                    MinecraftServer.getSchedulerManager().buildTask(() -> {
                        if (org.qoneq.minestom.Main.getNameTagManager() != null) {
                            org.qoneq.minestom.Main.getNameTagManager().updateNameTag(onlinePlayer);
                        }
                    }).schedule();
                }
            } catch (Exception e) {
                org.qoneq.minestom.util.SafeLog.warn("Exception occurred", e);
            }
        });
    }

    public void disbandGuild(String name) {
        Guild guild = guildCache.remove(name.toLowerCase());
        if (guild != null) {
            databaseManager.getExecutor().execute(() -> {
                String sql = "DELETE FROM guilds WHERE name = ?";
                try (Connection conn = databaseManager.getConnection();
                     PreparedStatement ps1 = conn.prepareStatement(sql)) {
                    ps1.setString(1, name);
                    ps1.executeUpdate();
                    guild.getMembers().forEach(playerGuildMap::remove);
                } catch (Exception e) {
                    org.qoneq.minestom.util.SafeLog.warn("Exception occurred", e);
                }
            });
        }
    }

    public void setGuildKills(String guildName, int kills) {
        Guild guild = guildCache.get(guildName.toLowerCase());
        if (guild == null) return;
        guild.setKills(kills);
        databaseManager.getExecutor().execute(() -> {
            String sql = "UPDATE guilds SET kills = ? WHERE name = ?";
            try (Connection conn = databaseManager.getConnection();
                    PreparedStatement ps = conn.prepareStatement(sql)) {
                ps.setInt(1, kills);
                ps.setString(2, guild.getName());
                ps.executeUpdate();
            } catch (Exception e) {
                org.qoneq.minestom.util.SafeLog.warn("Exception occurred", e);
            }
        });
    }

    public void setGuildDeaths(String guildName, int deaths) {
        Guild guild = guildCache.get(guildName.toLowerCase());
        if (guild == null) return;
        guild.setDeaths(deaths);
        databaseManager.getExecutor().execute(() -> {
            String sql = "UPDATE guilds SET deaths = ? WHERE name = ?";
            try (Connection conn = databaseManager.getConnection();
                    PreparedStatement ps = conn.prepareStatement(sql)) {
                ps.setInt(1, deaths);
                ps.setString(2, guild.getName());
                ps.executeUpdate();
            } catch (Exception e) {
                org.qoneq.minestom.util.SafeLog.warn("Exception occurred", e);
            }
        });
    }

    public void addGuildKills(String guildName, int amount) {
        Guild guild = guildCache.get(guildName.toLowerCase());
        if (guild != null) setGuildKills(guildName, guild.getKills() + amount);
    }

    public void addGuildDeaths(String guildName, int amount) {
        Guild guild = guildCache.get(guildName.toLowerCase());
        if (guild != null) setGuildDeaths(guildName, guild.getDeaths() + amount);
    }

    public void promoteMember(String guildName, UUID player) {
        Guild guild = getGuild(guildName);
        if (guild == null) return;
        databaseManager.getExecutor().execute(() -> {
            String sql = "INSERT OR IGNORE INTO guild_admins (guild_name, player_uuid) VALUES (?, ?)";
            try (Connection conn = databaseManager.getConnection();
                 PreparedStatement ps = conn.prepareStatement(sql)) {
                ps.setString(1, guildName);
                ps.setString(2, player.toString());
                ps.executeUpdate();
                guild.addAdmin(player);
            } catch (Exception e) {
                org.qoneq.minestom.util.SafeLog.warn("Exception occurred", e);
            }
        });
    }

    public void demoteMember(String guildName, UUID player) {
        Guild guild = getGuild(guildName);
        if (guild == null) return;
        databaseManager.getExecutor().execute(() -> {
            String sql = "DELETE FROM guild_admins WHERE player_uuid = ?";
            try (Connection conn = databaseManager.getConnection();
                 PreparedStatement ps = conn.prepareStatement(sql)) {
                ps.setString(1, player.toString());
                ps.executeUpdate();
                guild.removeAdmin(player);
            } catch (Exception e) {
                org.qoneq.minestom.util.SafeLog.warn("Exception occurred", e);
            }
        });
    }

    public void addAlly(String guild1, String guild2) {
        Guild g1 = getGuild(guild1);
        Guild g2 = getGuild(guild2);
        if (g1 == null || g2 == null) return;
        databaseManager.getExecutor().execute(() -> {
            String sql = "INSERT OR IGNORE INTO guild_allies (guild1, guild2) VALUES (?, ?)";
            try (Connection conn = databaseManager.getConnection();
                 PreparedStatement ps = conn.prepareStatement(sql)) {
                ps.setString(1, guild1);
                ps.setString(2, guild2);
                ps.executeUpdate();
                g1.addAlly(guild2);
                g2.addAlly(guild1);
            } catch (Exception e) {
                org.qoneq.minestom.util.SafeLog.warn("Exception occurred", e);
            }
        });
    }

    public void removeAlly(String guild1, String guild2) {
        Guild g1 = getGuild(guild1);
        Guild g2 = getGuild(guild2);
        if (g1 == null || g2 == null) return;
        databaseManager.getExecutor().execute(() -> {
            String sql = "DELETE FROM guild_allies WHERE (guild1 = ? AND guild2 = ?) OR (guild1 = ? AND guild2 = ?)";
            try (Connection conn = databaseManager.getConnection();
                 PreparedStatement ps = conn.prepareStatement(sql)) {
                ps.setString(1, guild1);
                ps.setString(2, guild2);
                ps.setString(3, guild2);
                ps.setString(4, guild1);
                ps.executeUpdate();
                g1.removeAlly(guild2);
                g2.removeAlly(guild1);
            } catch (Exception e) {
                org.qoneq.minestom.util.SafeLog.warn("Exception occurred", e);
            }
        });
    }
}
