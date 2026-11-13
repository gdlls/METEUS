package com.meteus.platform;

import com.meteus.data.Database;
import java.sql.Connection;
import java.sql.PreparedStatement;
import java.sql.ResultSet;
import java.sql.SQLException;
import java.util.UUID;
import java.util.logging.Level;
import java.util.logging.Logger;
import kr.meteus.core.MeteusCore;
import net.kyori.adventure.text.Component;
import org.bukkit.Bukkit;
import org.bukkit.entity.Player;

/**
 * METEUS: the PvP plugin's connection to the rest of the network. Everything the plugin changes in
 * shared data (friends, blocks, ranks, mutes) is announced through the core's control link so the
 * proxy and every other server re-read it; messages for players on another server go through the
 * proxy. Without the network (the plugin's own test suites) every call is a no-op or local.
 */
public final class Network {
    private static volatile Database database;
    private static volatile Logger log;

    private Network() {
    }

    /** Called once the plugin opened its database on the network's PostgreSQL. */
    public static void start(Database db, Logger logger) {
        log = logger;
        database = db;
    }

    public static void stop() {
        database = null;
    }

    /** True on the network (shared PostgreSQL and a core link); false in the plugin's own tests. */
    public static boolean active() {
        Database db = database;
        return db != null && db.dialect() == Database.Dialect.POSTGRES;
    }

    /** Shared data of these players changed (any thread): the proxy and every server re-read it. */
    public static void invalidate(String kind, UUID... players) {
        if (!active()) return;
        try {
            for (UUID uuid : players) {
                if (uuid != null) MeteusCore.get().link().invalidate(kind, uuid);
            }
        } catch (Throwable t) {
            Logger l = log;
            if (l != null) l.log(Level.FINE, "[Meteus] invalidate " + kind + " failed", t);
        }
    }

    /** A chat message for a player, on this server or (through the proxy) on any other. */
    public static void tell(UUID uuid, Component message) {
        if (uuid == null || message == null) return;
        Player here = Bukkit.getPlayer(uuid);
        if (here != null) {
            here.sendMessage(message);
            return;
        }
        if (active()) MeteusCore.get().link().tell(uuid, message);
    }

    /** Runs a proxy command as the player (parties live on the proxy). */
    public static void proxyCommand(Player player, String command) {
        MeteusCore.get().link().runProxyCommand(player, command);
    }

    /** A player known to the network by name (any case), or null. Blocking: a single indexed query. */
    public static UUID findUuid(String name) {
        Database db = database;
        if (!active() || name == null || name.isBlank()) return null;
        try (Connection c = db.getConnection();
             PreparedStatement ps = c.prepareStatement("SELECT uuid FROM player WHERE name_lower = lower(?) ORDER BY last_seen DESC LIMIT 1")) {
            ps.setString(1, name.trim());
            try (ResultSet rs = ps.executeQuery()) {
                return rs.next() ? rs.getObject(1, UUID.class) : null;
            }
        } catch (SQLException e) {
            return null;
        }
    }

    /** The network's name of a player, or null. Blocking: a single primary key query. */
    public static String findName(UUID uuid) {
        Database db = database;
        if (!active() || uuid == null) return null;
        try (Connection c = db.getConnection();
             PreparedStatement ps = c.prepareStatement("SELECT name FROM player WHERE uuid = ?")) {
            ps.setObject(1, uuid);
            try (ResultSet rs = ps.executeQuery()) {
                return rs.next() ? rs.getString(1) : null;
            }
        } catch (SQLException e) {
            return null;
        }
    }
}
