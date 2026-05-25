package org.qoneq.minestom.manager;

import com.google.gson.Gson;
import com.google.gson.GsonBuilder;
import com.google.gson.reflect.TypeToken;
import net.minestom.server.entity.Player;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;

import java.io.*;
import java.nio.file.Files;
import java.util.HashSet;
import java.util.Set;
import java.util.UUID;

public class OpManager {
    private static final Logger LOGGER = LoggerFactory.getLogger(OpManager.class);
    private static final Gson GSON = new GsonBuilder().setPrettyPrinting().create();
    private final File opFile;
    private final Set<UUID> operators = new HashSet<>();

    public OpManager(File dataFolder) {
        if (!dataFolder.exists()) {
            dataFolder.mkdirs();
        }
        this.opFile = new File(dataFolder, "ops.json");
        loadOps();
    }

    private void loadOps() {
        if (!opFile.exists()) {
            saveOps();
            return;
        }

        try (Reader reader = Files.newBufferedReader(opFile.toPath())) {
            Set<UUID> loaded = GSON.fromJson(reader, new TypeToken<Set<UUID>>() {
            }.getType());
            if (loaded != null) {
                operators.addAll(loaded);
            }
        } catch (IOException e) {
            LOGGER.error("Could not load ops.json", e);
        }
    }

    public synchronized void saveOps() {
        try (Writer writer = Files.newBufferedWriter(opFile.toPath())) {
            GSON.toJson(operators, writer);
        } catch (IOException e) {
            LOGGER.error("Could not save ops.json", e);
        }
    }

    public boolean isOp(Player player) {
        return operators.contains(player.getUuid()) || player.getPermissionLevel() >= 4;
    }

    public boolean isOp(UUID uuid) {
        return operators.contains(uuid);
    }

    public void addOp(UUID uuid) {
        if (operators.add(uuid)) {
            saveOps();
            Player player = net.minestom.server.MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(uuid);
            if (player != null) {
                player.setPermissionLevel(4);
                player.refreshCommands();
            }
        }
    }

    public boolean hasAdminPermission(Player player, PlayerDataManager dataManager) {
        if (isOp(player)) return true;
        org.qoneq.minestom.model.PlayerStats stats = dataManager.getStats(player.getUuid());
        return stats != null && stats.getRank().isAtLeastAdmin();
    }

    public void removeOp(UUID uuid) {
        if (operators.remove(uuid)) {
            saveOps();
            Player player = net.minestom.server.MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(uuid);
            if (player != null) {
                player.setPermissionLevel(0);
                player.refreshCommands();
            }
        }
    }

    public Set<UUID> getOperators() {
        return new HashSet<>(operators);
    }
}
