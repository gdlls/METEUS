package org.qoneq.minestom.bootstrap;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.MinecraftServer;
import net.minestom.server.Auth;
import net.minestom.server.coordinate.Pos;
import net.minestom.server.entity.Player;
import net.minestom.server.event.GlobalEventHandler;
import net.minestom.server.event.player.AsyncPlayerConfigurationEvent;
import net.minestom.server.event.player.PlayerSpawnEvent;
import net.minestom.server.event.player.PlayerChatEvent;
import net.minestom.server.event.player.PlayerMoveEvent;
import net.minestom.server.event.player.PlayerDeathEvent;
import net.minestom.server.event.player.AsyncPlayerPreLoginEvent;
import java.util.concurrent.TimeUnit;
import net.minestom.server.event.server.ServerListPingEvent;
import net.minestom.server.instance.InstanceContainer;
import net.minestom.server.instance.InstanceManager;
import net.minestom.server.instance.block.Block;
import net.minestom.server.timer.TaskSchedule;
import net.minestom.server.command.builder.Command;
import io.github.togar2.pvp.MinestomPvP;
import io.github.togar2.pvp.feature.CombatFeatures;
import java.util.UUID;
import java.util.concurrent.atomic.AtomicInteger;
import org.qoneq.minestom.database.DatabaseManager;
import org.qoneq.minestom.listener.CombatListener;
import org.qoneq.minestom.manager.DuelManager;
import org.qoneq.minestom.manager.EconomyManager;
import org.qoneq.minestom.manager.PlayerDataManager;
import org.qoneq.minestom.gui.RankShopGUI;
import org.qoneq.minestom.command.*;
import org.qoneq.minestom.gui.KitSelectorGUI;
import org.qoneq.minestom.manager.*;
import org.qoneq.minestom.guild.GuildManager;
import org.qoneq.minestom.game.GameManager;
import org.qoneq.minestom.listener.*;
import org.qoneq.minestom.party.PartyManager;
import org.qoneq.minestom.manager.PartyBattleManager;
import org.qoneq.minestom.manager.RankingManager;
import org.qoneq.minestom.manager.ScoreboardManager;
import org.qoneq.minestom.manager.NameTagManager;
import org.qoneq.minestom.model.PlayerStats;
import org.qoneq.minestom.proxy.ProxyAuthFactory;
import org.qoneq.minestom.proxy.ProxySettings;

import org.qoneq.minestom.gui.*;
import org.qoneq.minestom.ServerServices;
import org.qoneq.minestom.ServerGuis;

/** Repeating server tasks and the shutdown save hook. */
public final class ScheduledTasks {
    private ScheduledTasks() {
    }

    public static void start(ServerServices s) {
        var config = s.config();
        var databaseManager = s.databaseManager();
        var banManager = s.banManager();
        var playerDataManager = s.playerDataManager();
        var positionHistoryManager = s.positionHistoryManager();
        var worldManager = s.worldManager();
        var lobbyManager = s.lobbyManager();
        var partyManager = s.partyManager();
        var regionManager = s.regionManager();
        var instancePoolManager = s.instancePoolManager();
        var kitCustomizationManager = s.kitCustomizationManager();
        var cosmeticManager = s.cosmeticManager();
        var guildManager = s.guildManager();
        var nameTagManager = s.nameTagManager();
        var duelManager = s.duelManager();
        var gameManager = s.gameManager();
        var matchResultManager = s.matchResultManager();
        var partyBattleManager = s.partyBattleManager();
        var playTimeManager = s.playTimeManager();
        var skinManager = s.skinManager();
        var rankingManager = s.rankingManager();
        var scoreboardManager = s.scoreboardManager();
        var opManager = s.opManager();
        var nickManager = s.nickManager();
        var economyManager = s.economyManager();
        var blockManager = s.blockManager();
        var friendManager = s.friendManager();
        var motdManager = s.motdManager();
        var rankManager = s.rankManager();
        var questManager = s.questManager();
        var combatListener = s.combatListener();
        var afkManager = s.afkManager();
        var stealthManager = s.stealthManager();
        var muteManager = s.muteManager();
        var chatManager = s.chatManager();
        var killMessageManager = s.killMessageManager();
        var replayManager = s.replayManager();
        var reportManager = s.reportManager();
        var emergencyManager = s.emergencyManager();
        var deathMessageListener = s.deathMessageListener();
        // Fluid spread & fire simulation delays are in server ticks (same as vanilla spread cadence)
        MinecraftServer.getSchedulerManager().buildTask(org.qoneq.minestom.util.FluidSimulation::tick)
                .repeat(TaskSchedule.tick(1))
                .schedule();
        MinecraftServer.getSchedulerManager().buildTask(org.qoneq.minestom.util.FireSpreadSimulation::tick)
                .repeat(TaskSchedule.tick(1))
                .schedule();

        // Optimized: Dirty-flag based scoreboard update (only changed players)
        MinecraftServer.getSchedulerManager().buildTask(() -> {
            scoreboardManager.broadcastTabUpdate();
            // Only update players marked as dirty
            scoreboardManager.updateAllDirty();
        }).repeat(java.time.Duration.ofMillis(250)).schedule();

        MinecraftServer.getSchedulerManager().buildTask(playerDataManager::saveAll)
                .repeat(java.time.Duration.ofMinutes(15)).schedule();

        MinecraftServer.getSchedulerManager().buildTask(afkManager::checkAFK).repeat(java.time.Duration.ofSeconds(60))
                .schedule();

        Runtime.getRuntime().addShutdownHook(new Thread(() -> {
            System.out.println("Saving all data before shutdown...");
            worldManager.saveAllInstances();
            replayManager.onShutdown();
            playerDataManager.saveAllAndAwait();
            instancePoolManager.close();
            skinManager.close();
            databaseManager.close();
        }));

    }
}
