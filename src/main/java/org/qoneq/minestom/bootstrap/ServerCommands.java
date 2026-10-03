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

/** Registers every player and admin command. */
public final class ServerCommands {
    private ServerCommands() {
    }

    public static void register(ServerServices s, ServerGuis g) {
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
        var rankShopGUI = g.rankShopGUI();
        var questGUI = g.questGUI();
        var rankingGUI = g.rankingGUI();
        var guildGUI = g.guildGUI();
        var friendGUI = g.friendGUI();
        var killMessageGUI = g.killMessageGUI();
        var partyGUI = g.partyGUI();
        var kitSelectorGUI = g.kitSelectorGUI();
        var shopGUI = g.shopGUI();
        var mainMenuGUI = g.mainMenuGUI();
        var statsGUI = g.statsGUI();
        var matchResultGUI = g.matchResultGUI();
        var reportsGUI = g.reportsGUI();
        var cosmeticMenuGUI = g.cosmeticMenuGUI();
        var commandManager = MinecraftServer.getCommandManager();
        
        // Unknown command logging
        commandManager.setUnknownCommandCallback((sender, command) -> {
            String senderName = sender instanceof Player ? ((Player) sender).getUsername() : "Console";
            System.out.println("[COMMAND] " + senderName + " executed unknown command: /" + command);
        });
        
        commandManager.register(new DuelCommand(duelManager));
                TournamentManager tournamentManager = new TournamentManager(partyManager, partyBattleManager);
        commandManager.register(new PartyCommand(partyManager, partyBattleManager, partyGUI, tournamentManager));
        commandManager.register(new StatsCommand(playerDataManager, statsGUI));
        commandManager.register(new CosmeticCommand(cosmeticManager, cosmeticMenuGUI, killMessageGUI));
        commandManager.register(new FriendCommand(friendManager, friendGUI));
        commandManager.register(new GuildCommand(guildManager, guildGUI, playerDataManager));
        // 관리자 전용 명령어는 모두 /admin (a, 관리자) 아래 서브명령어로 통합됨.
        commandManager.register(new AdminCommand(banManager, playerDataManager, economyManager, rankManager,
                motdManager, stealthManager, opManager, guildManager, muteManager, gameManager));
        commandManager.register(new RankCommand(rankingGUI, rankShopGUI));
        commandManager.register(new NickCommand(nickManager));
        commandManager.register(new RankColorCommand(rankManager, playerDataManager));
        commandManager.register(new ChatColorCommand(chatManager, playerDataManager));
        commandManager.register(new MatchResultCommand(matchResultGUI));
        commandManager.register(new AFKCommand(afkManager));
        commandManager.register(new SitCommand());

        commandManager.register(new KitCommand(kitSelectorGUI, kitCustomizationManager));
        commandManager.register(new ListCommand(friendManager));
        commandManager.register(new RulesCommand(playerDataManager));
        commandManager.register(new AgreeCommand(playerDataManager));
        commandManager.register(new ShopCommand(shopGUI, rankShopGUI));
        commandManager.register(new BlockCommand(blockManager, playerDataManager));
        commandManager.register(new LobbyCommand(gameManager, duelManager, partyBattleManager, lobbyManager, scoreboardManager));
        commandManager.register(new SpawnCommand(worldManager));
        commandManager.register(new LeaveCommand(gameManager, duelManager, partyBattleManager));
        commandManager.register(new ReportCommand(reportManager));
        commandManager.register(new ReportsCommand(reportsGUI, reportManager, replayManager, opManager, playerDataManager));
        commandManager.register(new ReplayCommand(replayManager, opManager, playerDataManager));


        UtilityCommands.register(worldManager, gameManager);
        ConsoleCommand.register(playerDataManager);

        Command mainMenuCmd = new Command("menu", "메뉴");
        mainMenuCmd.setDefaultExecutor((sender, context) -> {
            if (sender instanceof Player p) mainMenuGUI.open(p);
        });
        commandManager.register(mainMenuCmd);

        commandManager.register(new HelpCommand());

        Command questCmd = new Command("quests", "quest", "퀘스트");
        questCmd.setDefaultExecutor((sender, context) -> {
            if (sender instanceof Player p) questGUI.open(p);
        });
        commandManager.register(questCmd);

    }
}
