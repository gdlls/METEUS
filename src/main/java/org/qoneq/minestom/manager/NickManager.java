package org.qoneq.minestom.manager;

import io.github.togar2.pvp.player.CombatPlayer;
import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.MinecraftServer;
import net.minestom.server.entity.Player;
import net.minestom.server.entity.PlayerSkin;
import org.qoneq.minestom.model.PlayerStats;

import java.util.Locale;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import java.util.regex.Pattern;

/**
 * Runtime display-name override without rewriting Minestom's final authenticated
 * game profile. UUID and login identity always remain immutable.
 */
public final class NickManager {
    private static final Pattern USERNAME_PATTERN =
            Pattern.compile("^[A-Za-z0-9_]{3,16}$");

    private final PlayerDataManager playerDataManager;
    private final SkinManager skinManager;
    private final NameTagManager nameTagManager;
    private final ScoreboardManager scoreboardManager;
    private final Map<UUID, NickProfile> activeNicks = new ConcurrentHashMap<>();
    private final Map<UUID, Long> operationGeneration =
            new ConcurrentHashMap<>();
    private final Map<String, UUID> pendingNames = new ConcurrentHashMap<>();
    private final Map<UUID, String> pendingByPlayer =
            new ConcurrentHashMap<>();

    public NickManager(PlayerDataManager playerDataManager,
                       SkinManager skinManager,
                       NameTagManager nameTagManager,
                       ScoreboardManager scoreboardManager) {
        this.playerDataManager = playerDataManager;
        this.skinManager = skinManager;
        this.nameTagManager = nameTagManager;
        this.scoreboardManager = scoreboardManager;
    }

    public void setNickname(Player player, String requestedName) {
        if (player == null || !player.isOnline()) return;
        if (!(player instanceof CombatPlayer)) {
            player.sendMessage(Component.text(
                    "현재 플레이어 구현에서는 닉네임을 적용할 수 없습니다.",
                    NamedTextColor.RED));
            return;
        }

        PlayerStats permissionStats =
                playerDataManager.getStats(player.getUuid());
        if (permissionStats == null
                || !permissionStats.getRank().canNickname()) {
            player.sendMessage(Component.text(
                    "닉네임 기능은 VIP 이상 등급에서 사용할 수 있습니다.",
                    NamedTextColor.RED));
            return;
        }

        String nick = requestedName == null ? "" : requestedName.trim();
        if (!USERNAME_PATTERN.matcher(nick).matches()) {
            player.sendMessage(Component.text(
                    "닉네임은 영문, 숫자, 밑줄로 된 3~16자여야 합니다.",
                    NamedTextColor.RED));
            return;
        }

        NickProfile current = activeNicks.get(player.getUuid());
        String originalName =
                current != null ? current.originalName() : player.getUsername();
        if (nick.equalsIgnoreCase(originalName)) {
            clearNickname(player);
            return;
        }
        if (!isNicknameAvailable(player, nick)) {
            player.sendMessage(Component.text(
                    "이미 접속 중인 플레이어가 사용하는 닉네임입니다.",
                    NamedTextColor.RED));
            return;
        }

        String normalizedNick = nick.toLowerCase(Locale.ROOT);
        UUID pendingOwner =
                pendingNames.putIfAbsent(normalizedNick, player.getUuid());
        if (pendingOwner != null
                && !pendingOwner.equals(player.getUuid())) {
            player.sendMessage(Component.text(
                    "다른 플레이어가 적용 중인 닉네임입니다.",
                    NamedTextColor.RED));
            return;
        }
        clearPendingReservation(player.getUuid());
        pendingNames.put(normalizedNick, player.getUuid());
        pendingByPlayer.put(player.getUuid(), normalizedNick);
        long generation = nextGeneration(player.getUuid());

        PlayerSkin originalSkin =
                current != null ? current.originalSkin() : player.getSkin();
        skinManager.fetchSkin(nick).whenComplete((skin, failure) ->
                runOnTick(player, () -> {
                    if (operationGeneration.getOrDefault(
                            player.getUuid(), 0L) != generation) {
                        pendingNames.remove(normalizedNick, player.getUuid());
                        return;
                    }
                    if (failure != null) {
                        org.qoneq.minestom.util.SafeLog.warn(
                                "Failed to fetch nickname skin", failure);
                    }

                    setUsernameOverride(player, nick);
                    activeNicks.put(player.getUuid(),
                            new NickProfile(originalName, originalSkin,
                                    nick, skin));
                    clearPendingReservation(player.getUuid());
                    player.setSkin(skin);
                    refreshDisplay(player);
                    player.refreshCommands();
                    player.sendMessage(Component.text(
                            "닉네임을 적용했습니다: " + originalName
                                    + " → " + nick,
                            NamedTextColor.GREEN));
                    if (skin == null) {
                        player.sendMessage(Component.text(
                                "스킨을 찾지 못해 기본 스킨을 사용합니다.",
                                NamedTextColor.YELLOW));
                    }
                }));
    }

    public void clearNickname(Player player) {
        if (player == null || !player.isOnline()) return;
        long generation = nextGeneration(player.getUuid());
        clearPendingReservation(player.getUuid());

        NickProfile profile = activeNicks.remove(player.getUuid());
        if (profile == null) {
            player.sendMessage(Component.text(
                    "적용 중인 닉네임이 없습니다.",
                    NamedTextColor.YELLOW));
            return;
        }

        if (profile.originalSkin() != null) {
            runOnTick(player, () -> {
                if (operationGeneration.getOrDefault(
                        player.getUuid(), 0L) == generation) {
                    restoreProfile(player, profile,
                            profile.originalSkin());
                }
            });
        } else {
            skinManager.fetchSkin(profile.originalName())
                    .whenComplete((skin, failure) ->
                            runOnTick(player, () -> {
                                if (operationGeneration.getOrDefault(
                                        player.getUuid(), 0L) == generation) {
                                    if (failure != null) {
                                        org.qoneq.minestom.util.SafeLog.warn(
                                                "Failed to restore original skin",
                                                failure);
                                    }
                                    restoreProfile(player, profile, skin);
                                }
                            }));
        }
    }

    public boolean isNicked(Player player) {
        return player != null && activeNicks.containsKey(player.getUuid());
    }

    public String getOriginalName(Player player) {
        NickProfile profile =
                player == null ? null : activeNicks.get(player.getUuid());
        return profile != null
                ? profile.originalName()
                : player != null ? player.getUsername() : "";
    }

    public void onDisconnect(Player player) {
        if (player == null) return;
        nextGeneration(player.getUuid());
        clearPendingReservation(player.getUuid());
        activeNicks.remove(player.getUuid());
        if (player instanceof CombatPlayer combatPlayer) {
            combatPlayer.setUsernameOverride(null);
        }
    }

    private void restoreProfile(Player player,
                                NickProfile profile,
                                PlayerSkin skin) {
        setUsernameOverride(player, null);
        player.setSkin(skin);
        refreshDisplay(player);
        player.refreshCommands();
        player.sendMessage(Component.text(
                "닉네임을 해제했습니다.", NamedTextColor.GREEN));
    }

    private void setUsernameOverride(Player player, String username) {
        if (!(player instanceof CombatPlayer combatPlayer)) {
            throw new IllegalStateException(
                    "Nickname requires CombatPlayer");
        }
        combatPlayer.setUsernameOverride(username);
    }

    private boolean isNicknameAvailable(Player player, String nick) {
        String normalizedNick = nick.toLowerCase(Locale.ROOT);
        for (Player online :
                MinecraftServer.getConnectionManager().getOnlinePlayers()) {
            if (online.getUuid().equals(player.getUuid())) continue;
            if (online.getUsername().equalsIgnoreCase(nick)) return false;
            NickProfile profile = activeNicks.get(online.getUuid());
            if (profile != null && profile.originalName()
                    .toLowerCase(Locale.ROOT).equals(normalizedNick)) {
                return false;
            }
        }
        return true;
    }

    private long nextGeneration(UUID uuid) {
        return operationGeneration.merge(uuid, 1L, Long::sum);
    }

    private void clearPendingReservation(UUID uuid) {
        String pending = pendingByPlayer.remove(uuid);
        if (pending != null) pendingNames.remove(pending, uuid);
    }

    private void refreshDisplay(Player player) {
        nameTagManager.updateNameTag(player);
        
        // Bug 20: 닉네임 변경 시 내 스코어보드만 갱신되는 문제 수정.
        // 다른 플레이어들의 스코어보드(상대 이름 등)에도 반영되도록 모든 플레이어를 dirty 마킹.
        for (Player p : MinecraftServer.getConnectionManager().getOnlinePlayers()) {
            scoreboardManager.markDirty(p.getUuid());
        }
        
        scoreboardManager.forceUpdate(player);
        scoreboardManager.broadcastTabUpdate();
    }

    private void runOnTick(Player player, Runnable task) {
        MinecraftServer.getSchedulerManager().scheduleNextTick(() -> {
            if (player.isOnline()) task.run();
        });
    }

    private record NickProfile(String originalName,
                               PlayerSkin originalSkin,
                               String nickName,
                               PlayerSkin nickSkin) {
    }
}
