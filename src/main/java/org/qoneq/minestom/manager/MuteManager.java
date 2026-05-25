package org.qoneq.minestom.manager;

import com.google.gson.Gson;
import com.google.gson.GsonBuilder;
import com.google.gson.reflect.TypeToken;
import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.entity.Player;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;

import java.io.*;
import java.nio.file.Files;
import java.util.HashMap;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;

public class MuteManager {
    private static final Logger LOGGER = LoggerFactory.getLogger(MuteManager.class);
    private static final Gson GSON = new GsonBuilder().setPrettyPrinting().create();
    private final File muteFile;
    private final Map<UUID, MuteInfo> mutes = new ConcurrentHashMap<>();

    public static class MuteInfo {
        private final long expiry;
        private final String reason;

        public MuteInfo(long expiry, String reason) {
            this.expiry = expiry;
            this.reason = reason;
        }

        public long getExpiry() {
            return expiry;
        }

        public String getReason() {
            return reason;
        }

        public boolean isExpired() {
            return expiry != -1 && System.currentTimeMillis() > expiry;
        }
    }

    public MuteManager(File dataFolder) {
        if (!dataFolder.exists()) {
            dataFolder.mkdirs();
        }
        this.muteFile = new File(dataFolder, "mutes.json");
        loadMutes();
    }

    private void loadMutes() {
        if (!muteFile.exists()) {
            saveMutes();
            return;
        }

        try (Reader reader = Files.newBufferedReader(muteFile.toPath())) {
            Map<UUID, MuteInfo> loaded = GSON.fromJson(reader, new TypeToken<Map<UUID, MuteInfo>>() {
            }.getType());
            if (loaded != null) {
                mutes.putAll(loaded);
            }
        } catch (IOException e) {
            LOGGER.error("Could not load mutes.json", e);
        }
    }

    public synchronized void saveMutes() {
        try (Writer writer = Files.newBufferedWriter(muteFile.toPath())) {
            GSON.toJson(mutes, writer);
        } catch (IOException e) {
            LOGGER.error("Could not save mutes.json", e);
        }
    }

    public void mute(UUID uuid, long expiry, String reason) {
        mutes.put(uuid, new MuteInfo(expiry, reason));
        saveMutes();
    }

    public void unmute(UUID uuid) {
        if (mutes.remove(uuid) != null) {
            saveMutes();
        }
    }

    public boolean isMuted(UUID uuid) {
        MuteInfo info = mutes.get(uuid);
        if (info == null) return false;
        if (info.isExpired()) {
            mutes.remove(uuid);
            saveMutes();
            return false;
        }
        return true;
    }

    public MuteInfo getMuteInfo(UUID uuid) {
        if (isMuted(uuid)) {
            return mutes.get(uuid);
        }
        return null;
    }

    public String formatTimeLeft(long expiry) {
        if (expiry == -1) return "영구";
        long diff = expiry - System.currentTimeMillis();
        if (diff <= 0) return "만료됨";

        long seconds = diff / 1000;
        long minutes = seconds / 60;
        long hours = minutes / 60;
        long days = hours / 24;

        if (days > 0) return days + "일 " + (hours % 24) + "시간";
        if (hours > 0) return hours + "시간 " + (minutes % 60) + "분";
        if (minutes > 0) return minutes + "분 " + (seconds % 60) + "초";
        return seconds + "초";
    }
}
