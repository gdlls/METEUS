package org.qoneq.minestom.listener;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.kyori.adventure.text.format.TextDecoration;
import net.minestom.server.MinecraftServer;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.manager.PlayerDataManager;
import org.qoneq.minestom.model.PlayerStats;
import org.qoneq.minestom.rank.Rank;
import java.util.Comparator;
import java.util.List;
import java.util.UUID;
import java.util.stream.Collectors;
import net.minestom.server.event.GlobalEventHandler;
import net.minestom.server.event.player.PlayerDeathEvent;

public class AutoGGListener {

    public static void register(GlobalEventHandler eventHandler, PlayerDataManager playerDataManager, org.qoneq.minestom.manager.RankingManager rankingManager, org.qoneq.minestom.manager.MuteManager muteManager) {
        eventHandler.addListener(PlayerDeathEvent.class, event -> {
            handleAutoGG(event.getPlayer(), playerDataManager, rankingManager, muteManager);
        });
    }

    public static void handleAutoGG(Player victim, PlayerDataManager playerDataManager, org.qoneq.minestom.manager.RankingManager rankingManager, org.qoneq.minestom.manager.MuteManager muteManager) {
        UUID killerUuid = org.qoneq.minestom.listener.CombatListener.getGlobalLastAttacker(victim.getUuid());
        if (killerUuid == null)
            return;

        Player killer = MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(killerUuid);
        if (killer == null)
            return;

        if (muteManager.isMuted(killer.getUuid()))
            return;

        PlayerStats killerStats = playerDataManager.getStats(killer.getUuid());
        // 닉네임 사용 중에는 선택 랭크 기준으로 AutoGG 혜택 적용
        if (killerStats == null || org.qoneq.minestom.manager.NickManager.getEffectiveRank(
                killer.getUuid(), killerStats.getRank()) == org.qoneq.minestom.rank.Rank.DEFAULT)
            return;

        // AutoGG Message Logic
        Component ggMessage = Component.text("GG", NamedTextColor.AQUA);

        // Check Top 5 Killers for Golden GG
        if (isTopKiller(killer.getUsername(), rankingManager)) {
            ggMessage = Component.text("GG", NamedTextColor.GOLD).decoration(TextDecoration.BOLD, true);
        }

        // Send chat message on behalf of the killer
        Component finalMsg = Component.text(killer.getUsername() + ": ", NamedTextColor.WHITE).append(ggMessage);
        MinecraftServer.getConnectionManager().getOnlinePlayers().forEach(p -> p.sendMessage(finalMsg));
    }

    private static boolean isTopKiller(String username, org.qoneq.minestom.manager.RankingManager rankingManager) {
        List<org.qoneq.minestom.manager.RankingManager.RankingEntry> kills = rankingManager.getRanking("KILLS");
        if (kills == null) return false;
        
        // Top 5 check
        for (int i = 0; i < Math.min(5, kills.size()); i++) {
            if (kills.get(i).getName().equalsIgnoreCase(username)) {
                return true;
            }
        }
        return false;
    }
}
