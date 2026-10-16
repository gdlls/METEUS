package com.andrei1058.bedwars.meteus;

import com.andrei1058.bedwars.BedWars;
import com.andrei1058.bedwars.api.arena.GameState;
import com.andrei1058.bedwars.api.arena.team.ITeam;
import com.andrei1058.bedwars.api.events.gameplay.GameEndEvent;
import com.andrei1058.bedwars.api.events.player.PlayerBedBreakEvent;
import com.andrei1058.bedwars.api.events.player.PlayerGeneratorCollectEvent;
import com.andrei1058.bedwars.api.events.player.PlayerKillEvent;
import com.andrei1058.bedwars.api.events.player.PlayerXpGainEvent;
import com.andrei1058.bedwars.api.events.shop.ShopBuyEvent;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import java.util.UUID;
import kr.meteus.core.MeteusCore;
import kr.meteus.core.quest.Quests;
import org.bukkit.Bukkit;
import org.bukkit.entity.Player;
import org.bukkit.event.EventHandler;
import org.bukkit.event.EventPriority;
import org.bukkit.event.Listener;

/**
 * METEUS: BedWars Quests & Challenges (the pack's Quests addon) on the network's quest system. This
 * reports the events; goals, periods and rewards are in content/quests.json. BedWars experience is
 * given through BedWars' level system.
 */
public final class MeteusQuests implements Listener {
    private final Quests quests = MeteusCore.get().quests();

    public MeteusQuests() {
        quests.rewardHandler("bedwars_exp", (player, amount) ->
            BedWars.getLevelSupport().addXp(player, amount, PlayerXpGainEvent.XpSource.OTHER));
    }

    @EventHandler(priority = EventPriority.MONITOR)
    public void onBed(PlayerBedBreakEvent event) {
        quests.progress(event.getPlayer(), "bedwars:bed_break", 1, MeteusMatches.gameId(event.getArena()));
    }

    @EventHandler(priority = EventPriority.MONITOR)
    public void onBuy(ShopBuyEvent event) {
        String id = event.getCategoryContent().getIdentifier();
        String item = id.substring(id.lastIndexOf('.') + 1).toUpperCase(Locale.ROOT);
        quests.progress(event.getBuyer(), "bedwars:buy:" + item, 1, MeteusMatches.gameId(event.getArena()));
    }

    /** Defence: killing an enemy near your own standing bed (the Quests addon's DEFEND). */
    @EventHandler(priority = EventPriority.MONITOR)
    public void onKill(PlayerKillEvent event) {
        Player killer = event.getKiller();
        Player victim = event.getVictim();
        if (killer == null || victim == null || event.getArena().getStatus() != GameState.playing) return;
        ITeam team = event.getArena().getTeam(killer);
        if (team == null || team.isBedDestroyed() || team.getBed() == null) return;
        if (!victim.getWorld().equals(team.getBed().getWorld())) return;
        if (victim.getLocation().distance(team.getBed()) > event.getArena().getIslandRadius()) return;
        quests.progress(killer, "bedwars:defend", 1, MeteusMatches.gameId(event.getArena()));
    }

    @EventHandler(priority = EventPriority.MONITOR)
    public void onCollect(PlayerGeneratorCollectEvent event) {
        var stack = event.getItemStack();
        quests.progress(event.getPlayer(), "bedwars:collect:" + stack.getType().name(), stack.getAmount(),
            MeteusMatches.gameId(event.getArena()));
    }

    /** Before MeteusMatches forgets the match (it listens at NORMAL), so the id is still the match's. */
    @EventHandler(priority = EventPriority.LOW)
    public void onEnd(GameEndEvent event) {
        String game = MeteusMatches.gameId(event.getArena());
        List<UUID> everyone = new ArrayList<>(event.getWinners());
        everyone.addAll(event.getLosers());
        for (UUID uuid : everyone) {
            Player p = Bukkit.getPlayer(uuid);
            if (p == null) continue;
            if (event.getWinners().contains(uuid)) quests.progress(p, "bedwars:win", 1, game);
            quests.progress(p, "bedwars:play", 1, game);
            quests.gameOver(p, game);
        }
    }
}
