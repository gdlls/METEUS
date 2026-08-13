package org.qoneq.minestom.manager;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.kyori.adventure.text.format.TextDecoration;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.rank.Rank;
import org.qoneq.minestom.model.PlayerStats;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;

public class RankManager {
    private static RankManager instance;

    /** MASTER 이상 전용: 플레이어가 선택한 전용 랭크 색상 (인메모리). */
    private final Map<UUID, NamedTextColor> rankColors = new ConcurrentHashMap<>();

    private final PlayerDataManager playerDataManager;
    private final NameTagManager nameTagManager;
    private final ScoreboardManager scoreboardManager;

    public RankManager(PlayerDataManager playerDataManager, NameTagManager nameTagManager,
            ScoreboardManager scoreboardManager) {
        this.playerDataManager = playerDataManager;
        this.nameTagManager = nameTagManager;
        this.scoreboardManager = scoreboardManager;
        instance = this;
    }

    /**
     * 플레이어의 전용 랭크 색상 (설정 안 함 = null).
     * static 인 이유: NameTagManager/ChatManager 등 순환 참조 없이 표시 지점에서 사용.
     */
    public static NamedTextColor getRankColor(UUID uuid) {
        return instance != null ? instance.rankColors.get(uuid) : null;
    }

    /**
     * 전용 랭크 색상 설정/해제. 실제 랭크가 MASTER 이상(canRankColor)일 때만 허용.
     * color == null 이면 해제. 성공 시 네임태그/스코어보드 즉시 반영.
     */
    public boolean setRankColor(Player player, NamedTextColor color) {
        PlayerStats stats = playerDataManager.getStats(player.getUuid());
        Rank realRank = stats != null ? stats.getRank() : Rank.DEFAULT;
        if (!realRank.canRankColor()) {
            return false;
        }
        if (color == null) {
            rankColors.remove(player.getUuid());
        } else {
            rankColors.put(player.getUuid(), color);
        }
        updatePlayerDisplay(player.getUuid());
        return true;
    }

    /**
     * 표시용 랭크 프리픽스. 전용 랭크 색상이 설정된 MASTER+ 랭크는 그 색상으로,
     * 그 외에는 기본 그라데이션 프리픽스. (닉네임 사용 중 표시 랭크 기준)
     */
    public static Component getRankPrefix(UUID uuid, Rank displayRank) {
        NamedTextColor color = getRankColor(uuid);
        if (color != null && displayRank.canRankColor()) {
            return Component.text(displayRank.name(), color, TextDecoration.BOLD)
                    .decoration(TextDecoration.ITALIC, false);
        }
        return displayRank.getPrefixComponent();
    }

    public Rank getPlayerRank(UUID uuid) {
        return playerDataManager.getStats(uuid).getRank();
    }

    public void setPlayerRank(UUID uuid, Rank rank) {
        PlayerStats stats = playerDataManager.getStats(uuid);
        stats.setRank(rank);
        updatePlayerDisplay(uuid);
        
        Player player = net.minestom.server.MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(uuid);
        if (player != null) {
            // Rank.getPermissionLevel(): OWNER=4, ADMIN=3, MOD=2 (관리자 level 4 → 3 로 수정)
            player.setPermissionLevel(rank.getPermissionLevel());
            player.refreshCommands();
        }
    }

    public Component getFormattedRankPrefix(Rank rank) {
        return rank.getPrefixComponent();
    }

    public void updatePlayerDisplay(UUID uuid) {
        Player player = net.minestom.server.MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(uuid);
        if (player == null)
            return;

        nameTagManager.updateNameTag(player);
        scoreboardManager.update(player);
    }

    public PlayerDataManager getPlayerDataManager() {
        return playerDataManager;
    }
}
