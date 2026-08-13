package org.qoneq.minestom.manager;

import io.github.togar2.pvp.player.CombatPlayer;
import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.MinecraftServer;
import net.minestom.server.entity.Player;
import net.minestom.server.entity.PlayerSkin;
import org.qoneq.minestom.model.PlayerStats;
import org.qoneq.minestom.rank.Rank;

import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Set;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import java.util.regex.Pattern;

/**
 * Runtime display-name override without rewriting Minestom's final authenticated
 * game profile. UUID and login identity always remain immutable.
 *
 * <p>닉네임 적용 시 실제 랭크보다 낮은 랭크를 선택할 수 있으며, 닉네임 사용 중에는
 * {@link #getEffectiveRank} 로 제공되는 선택 랭크의 혜택(프리픽스/채팅 쿨타임/비행/
 * 파티·친구·길드 제한/상점 할인 등)만 적용된다. 스태프 권한(명령어)은 실제 랭크 기준.</p>
 */
public final class NickManager {
    private static final Pattern USERNAME_PATTERN =
            Pattern.compile("^[A-Za-z0-9_]{3,16}$");

    // 정적 접근: 여러 매니저(채팅/네임태그/스코어보드/GUI 등)가 유효 랭크 조회에 사용.
    private static volatile NickManager instance;

    private final PlayerDataManager playerDataManager;
    private final SkinManager skinManager;
    private final NameTagManager nameTagManager;
    private final ScoreboardManager scoreboardManager;
    private final OpManager opManager;
    private final WorldManager worldManager;
    private final Map<UUID, NickProfile> activeNicks = new ConcurrentHashMap<>();
    private final Map<UUID, Long> operationGeneration =
            new ConcurrentHashMap<>();
    private final Map<String, UUID> pendingNames = new ConcurrentHashMap<>();
    private final Map<UUID, String> pendingByPlayer =
            new ConcurrentHashMap<>();
    // DB 랭크 기반 운영진 이름 캐시(소문자) — 오프라인 운영진 사칭 방지용.
    private volatile Set<String> cachedStaffNames = Set.of();

    public NickManager(PlayerDataManager playerDataManager,
                       SkinManager skinManager,
                       NameTagManager nameTagManager,
                       ScoreboardManager scoreboardManager,
                       OpManager opManager,
                       WorldManager worldManager) {
        this.playerDataManager = playerDataManager;
        this.skinManager = skinManager;
        this.nameTagManager = nameTagManager;
        this.scoreboardManager = scoreboardManager;
        this.opManager = opManager;
        this.worldManager = worldManager;
        NickManager.instance = this;
        refreshStaffNames();
        // 오프라인 운영진 이름도 보호하도록 1분 간격으로 갱신 (DB 조회는 비동기).
        MinecraftServer.getSchedulerManager().buildTask(this::refreshStaffNames)
                .repeat(net.minestom.server.timer.TaskSchedule.minutes(1))
                .schedule();
    }

    private void refreshStaffNames() {
        playerDataManager.getStaffNames().whenComplete((names, failure) -> {
            if (failure == null && names != null) cachedStaffNames = names;
        });
    }

    public void setNickname(Player player, String requestedName) {
        setNickname(player, requestedName, null);
    }

    /**
     * 닉네임 적용. {@code displayRank} 는 실제 랭크보다 낮은 랭크만 선택 가능하며,
     * null 이면 현재 적용 중인 랭크를 유지하고(최초 적용이면 실제 랭크 = 위장 없음) 사용한다.
     */
    public void setNickname(Player player, String requestedName, Rank displayRank) {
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

        // 선택 랭크 검증: 반드시 실제(가장 높은) 랭크보다 낮아야 한다.
        Rank chosenRank = displayRank;
        if (chosenRank != null
                && !isLowerRank(permissionStats.getRank(), chosenRank)) {
            player.sendMessage(Component.text(
                    "자신보다 낮은 랭크만 선택할 수 있습니다.",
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
        // 운영진(OP/MOD+)의 실제 이름과 같은 닉네임은 사칭으로 간주해 차단한다.
        // 온라인 운영진은 닉네임 사용 상태(display name ≠ 실제 이름)여도 원래 이름으로 보호하고,
        // 오프라인 운영진 이름은 DB 랭크 캐시로 보호한다.
        if (isProtectedStaffName(player, nick)) {
            player.sendMessage(Component.text(
                    "운영진의 이름과 같은 닉네임은 사용할 수 없습니다.",
                    NamedTextColor.RED));
            return;
        }
        if (!isNicknameAvailable(player, nick)) {
            player.sendMessage(Component.text(
                    "이미 접속 중인 플레이어가 사용하는 닉네임입니다.",
                    NamedTextColor.RED));
            return;
        }

        // 랭크 미지정 재적용이면 기존 선택 랭크 유지 (닉네임만 바꾸는 경우).
        if (chosenRank == null && current != null) {
            chosenRank = current.displayRank();
        }
        final Rank rankToApply = chosenRank;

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
                                    nick, skin, rankToApply));
                    clearPendingReservation(player.getUuid());
                    player.setSkin(skin);
                    refreshRankState(player);
                    refreshDisplay(player);
                    player.sendMessage(Component.text(
                            "닉네임을 적용했습니다: " + originalName
                                    + " → " + nick,
                            NamedTextColor.GREEN));
                    if (rankToApply != null) {
                        player.sendMessage(Component.text(
                                "표시 랭크: " + rankToApply.getDisplayName()
                                        + " (해당 랭크의 혜택만 적용)",
                                NamedTextColor.YELLOW));
                    }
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
        refreshRankState(player);
        refreshDisplay(player);
        player.sendMessage(Component.text(
                "닉네임을 해제했습니다.", NamedTextColor.GREEN));
    }

    /**
     * 닉네임 사용 중에는 선택 랭크 기준으로 클라이언트 권한 레벨(명령어 제안)과
     * 로비 비행 혜택을 재적용한다. 해제 시 실제 랭크 기준으로 복원된다.
     */
    private void refreshRankState(Player player) {
        PlayerStats stats = playerDataManager.getStats(player.getUuid());
        if (stats == null) return;
        Rank effective = getEffectiveRank(player.getUuid(), stats.getRank());
        // Main 로그인 처리와 동일: ops.json OP 는 닉네임 여부와 무관하게 항상 레벨 4.
        // (닉네임 해제 후 OP 의 표시 레벨이 0으로 떨어져 재로그인 전까지 명령어 제안이
        // 사라지던 문제 방지 — 클라이언트 표시용이며 권한 판정은 ops.json 이 우선이다.)
        int permissionLevel = effective.getPermissionLevel();
        if (opManager != null && opManager.isOp(player)) permissionLevel = 4;
        player.setPermissionLevel(permissionLevel);
        player.refreshCommands();
        boolean inLobby = worldManager != null && player.getInstance() != null
                && player.getInstance() == worldManager.getLobby();
        boolean lobbyFly = inLobby && effective.canFly()
                && stats.isLobbyFlyEnabled();
        player.setAllowFlying(lobbyFly);
        if (!lobbyFly) player.setFlying(false);
    }

    /**
     * 닉네임 사용 중의 유효 랭크. 선택 랭크가 있으면 그 랭크, 아니면 실제 랭크.
     * 스태프 명령어 권한 판정(OpManager)에는 사용하지 말 것 — 그쪽은 항상 실제 랭크다.
     */
    public static Rank getEffectiveRank(UUID uuid, Rank realRank) {
        NickManager manager = instance;
        if (manager == null || uuid == null || realRank == null) return realRank;
        NickProfile profile = manager.activeNicks.get(uuid);
        return profile != null && profile.displayRank() != null
                ? profile.displayRank() : realRank;
    }

    /** 선택 랭크가 실제 랭크보다 낮은지 검증 (순수 함수, 단위 테스트 가능). */
    public static boolean isLowerRank(Rank realRank, Rank chosenRank) {
        return realRank != null && chosenRank != null
                && chosenRank.getPrecedence() < realRank.getPrecedence();
    }

    /** 랭크 선택 제안용: 자기보다 낮은 랭크 이름 목록. */
    public List<String> getLowerRankNames(Player player) {
        PlayerStats stats = playerDataManager.getStats(player.getUuid());
        if (stats == null) return List.of();
        List<String> names = new ArrayList<>();
        for (Rank r : Rank.values()) {
            if (r.getPrecedence() < stats.getRank().getPrecedence()) {
                names.add(r.name());
            }
        }
        return names;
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

    /**
     * 요청한 닉네임이 운영진(OP 또는 MOD+ 랭크)의 실제 이름과 일치하는지 검사.
     * 오프라인 운영진은 DB 랭크 캐시로, 온라인 운영진은 원래 이름(닉네임 중 상태 포함)으로 보호한다.
     * 권한 판정은 OpManager 매트릭스에 위임하며 DB 실패 시 사칭 차단을 포기하고
     * 통과(fail-open)한다 — 정상 유저의 닉네임 사용을 막지 않기 위함.
     */
    private boolean isProtectedStaffName(Player requester, String nick) {
        String normalizedNick = nick.toLowerCase(Locale.ROOT);
        if (cachedStaffNames.contains(normalizedNick)) return true;
        for (Player online :
                MinecraftServer.getConnectionManager().getOnlinePlayers()) {
            if (online.getUuid().equals(requester.getUuid())) continue;
            NickProfile profile = activeNicks.get(online.getUuid());
            String realName =
                    profile != null ? profile.originalName() : online.getUsername();
            if (realName != null
                    && realName.toLowerCase(Locale.ROOT).equals(normalizedNick)
                    && opManager != null
                    && opManager.hasModeratorPermission(online, playerDataManager)) {
                return true;
            }
        }
        return false;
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
        
        // 닉네임 변경 시 내 스코어보드만 갱신되는 문제 수정.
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
                               PlayerSkin nickSkin,
                               Rank displayRank) {
    }
}
