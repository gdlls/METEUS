package org.qoneq.minestom;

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

public class Main {
    private static org.qoneq.minestom.manager.NameTagManager nameTagManagerInstance;
    
    public static org.qoneq.minestom.manager.NameTagManager getNameTagManager() {
        return nameTagManagerInstance;
    }

    private static org.qoneq.minestom.manager.QuestManager questManagerInstance;
    public static org.qoneq.minestom.manager.QuestManager getQuestManager() {
        return questManagerInstance;
    }

    private static org.qoneq.minestom.manager.KillMessageManager killMessageManagerInstance;
    public static org.qoneq.minestom.manager.KillMessageManager getKillMessageManager() {
        return killMessageManagerInstance;
    }

    private static org.qoneq.minestom.manager.ScoreboardManager scoreboardManagerInstance;
    public static org.qoneq.minestom.manager.ScoreboardManager getScoreboardManager() {
        return scoreboardManagerInstance;
    }

    private static org.qoneq.minestom.manager.ReportManager reportManagerInstance;
    public static org.qoneq.minestom.manager.ReportManager getReportManager() {
        return reportManagerInstance;
    }

    private static org.qoneq.minestom.game.GameManager gameManagerInstance;
    public static org.qoneq.minestom.game.GameManager getGameManager() {
        return gameManagerInstance;
    }


    private static final int SERVER_ICON_SIZE = 64;
    private static final int SERVER_ICON_MAX_SOURCE_SIZE = 512;

    public static void main(String[] args) {
        System.setProperty("minestom.chunk-view-distance", "10");
        System.setProperty("minestom.entity-view-distance", "10");
        System.setProperty("minestom.tps", "20");

        // -Dmeteus.config=경로 로 다른 config 파일을 쓸 수 있다 (테스트/멀티 환경).
        org.qoneq.minestom.config.Config config = new org.qoneq.minestom.config.Config(
                System.getProperty("meteus.config", "config.yml"));
        int dispatcherThreads = config.getInt("performance.dispatcher-threads", 1);
        if (dispatcherThreads > 1) {
            System.setProperty("minestom.thread-count-scheduler", String.valueOf(dispatcherThreads));
        }
        io.github.togar2.pvp.feature.block.VanillaBlockFeature.setAxeShieldDisableEnabled(
                config.getBoolean("combat.axe-shield-disable", true));
        org.qoneq.minestom.combat.vanilla12111.VanillaCombatEngine.setAllowAttributeSwapping(
                config.getBoolean("combat.allow-attribute-swapping", true));
        org.qoneq.minestom.combat.vanilla12111.VanillaCombatEngine.setSkipDamageTickWhenShieldBlocked(
                config.getBoolean("combat.skip-damage-tick-when-shield-blocked", true));

        ProxySettings proxySettings = ProxySettings.fromConfig(config);
        String resolvedForwardingSecret =
                org.qoneq.minestom.proxy.ProxyLauncher.prepareRuntime(config, proxySettings);
        proxySettings = proxySettings.withForwardingSecret(resolvedForwardingSecret);
        Auth auth = ProxyAuthFactory.createAuth(
                proxySettings, config.getBoolean("server.online-mode", true));

        MinecraftServer minecraftServer = MinecraftServer.init(auth);
        MinecraftServer.setDifficulty(net.minestom.server.world.Difficulty.HARD);
        GlobalEventHandler globalEventHandler = MinecraftServer.getGlobalEventHandler();

        net.minestom.server.instance.block.BlockManager placementBlockManager = MinecraftServer.getBlockManager();
        for (Block block : Block.values()) {
            String name = block.name();
            if (name.endsWith("_fence") || name.endsWith("_fence_gate") || name.endsWith("_pane") || name.endsWith("_wall") || name.endsWith("_stairs") || name.endsWith("_door") || name.endsWith("_trapdoor") || name.endsWith("_button") || name.endsWith("_torch") || name.equals("minecraft:iron_bars") || name.equals("minecraft:lever")) {
                placementBlockManager.registerBlockPlacementRule(new org.qoneq.minestom.rule.VanillaPlacementRule(block));
            }
        }

        MinestomPvP.init();
        org.qoneq.minestom.combat.VanillaCombatVerifier.verifyVanillaParity();
        // Minestom only dispatches EntityAttackEvent for an attack packet; the
        // combat feature tree is what applies vanilla attack, damage, blocking,
        // projectile, potion and item behaviour. Initializing the registries
        // alone does not attach those listeners.
        globalEventHandler.addChild(MinestomPvP.events());

        // Vanilla 1.21.11 combat pipeline.  Replaces MinestomPvP's attack
        // / damage handling with the 1:1 Player.attack() + LivingEntity.hurtServer()
        // port.  Priority 100 ensures we run before the PVP engine, but since
        // we set health directly (without going through LivingEntity.damage()),
        // the PVP engine never sees our damage and never duplicates it.
        // Listener is attached later (after worldManager / partyManager /
        // gameManager / duelManager / blockManager are constructed).

        // Register only real current-version block behaviour.
        org.qoneq.minestom.util.BlockHandlerUtils.registerDefaultHandlers();

        DatabaseManager databaseManager = new DatabaseManager();
        databaseManager.init(config.getString("database.path", "meteus.db"));
        BanManager banManager = new BanManager(databaseManager);

        PlayerDataManager playerDataManager = new PlayerDataManager(databaseManager);
        PositionHistoryManager positionHistoryManager = new PositionHistoryManager();
        WorldManager worldManager = new WorldManager();
        LobbyManager lobbyManager = new LobbyManager(worldManager);
        PartyManager partyManager = new PartyManager(playerDataManager);
        
        RegionManager regionManager = new RegionManager();
        worldManager.init(regionManager);

        InstancePoolManager instancePoolManager = new InstancePoolManager();

        // Keep one layout cache for preload, commands and FFA menus. Creating a
        // second manager here made customized layouts appear to save in one UI but
        // stay stale in another.
        KitCustomizationManager kitCustomizationManager = playerDataManager.getKitCustomizationManager();
        CosmeticManager cosmeticManager = new CosmeticManager(playerDataManager);

        GuildManager guildManager = new GuildManager(databaseManager, playerDataManager);
        NameTagManager nameTagManager = new NameTagManager(playerDataManager, guildManager);
        nameTagManagerInstance = nameTagManager;

        DuelManager duelManager = new DuelManager(playerDataManager, worldManager, kitCustomizationManager,
                nameTagManager, instancePoolManager, lobbyManager);
        lobbyManager.setDuelManager(duelManager);

        GameManager gameManager = new GameManager(playerDataManager, worldManager, kitCustomizationManager, nameTagManager, duelManager);
        gameManagerInstance = gameManager;
        lobbyManager.setGameManager(gameManager);
        MatchResultManager matchResultManager = new MatchResultManager();
        duelManager.setMatchResultManager(matchResultManager);
        PartyBattleManager partyBattleManager = new PartyBattleManager(partyManager, playerDataManager, worldManager,
                kitCustomizationManager, instancePoolManager, duelManager, lobbyManager, gameManager);
        PlayTimeManager playTimeManager = new PlayTimeManager(playerDataManager);
        SkinManager skinManager = new SkinManager();

        RankingManager rankingManager = new RankingManager(databaseManager);
        ScoreboardManager scoreboardManager = new ScoreboardManager(playerDataManager, duelManager, partyBattleManager, guildManager);
        scoreboardManagerInstance = scoreboardManager;
        scoreboardManager.setGameManager(gameManager);
        // OP 판정은 NickManager(스태프 이름 사칭 방지)가 필요하므로 NickManager 보다 먼저 생성한다.
        OpManager opManager = new OpManager(new java.io.File("meteus_data"));
        NickManager nickManager = new NickManager(
                playerDataManager, skinManager, nameTagManager, scoreboardManager,
                opManager, worldManager);
        EconomyManager economyManager = new EconomyManager(playerDataManager, scoreboardManager);
        
        BlockManager blockManager = new BlockManager(databaseManager);
        blockManager.setGameManager(gameManager);
        FriendManager friendManager = new FriendManager(databaseManager, playerDataManager, blockManager);

        MotdManager motdManager = new MotdManager(config);

        RankManager rankManager = new RankManager(playerDataManager, nameTagManager, scoreboardManager);
        QuestManager questManager = new QuestManager(playerDataManager, economyManager);
        questManagerInstance = questManager;
        
        CombatListener combatListener = new CombatListener(partyManager, worldManager, gameManager,
                blockManager, duelManager,
                config.getInt("combat.tag-duration", 15) * 1_000L);
        io.github.togar2.pvp.utils.CombatTargetFilter.setFilter(combatListener::canCombatEffect);

        // Wire the vanilla 1.21.11 attack pipeline.  Authorization delegates
        // to the existing CombatListener::canCombatEffect (lobby, countdown,
        // party, FFA challenge, duel, block list).  After authorization the
        // vanilla engine performs the full Player.attack() sequence in
        // 1:1 alignment with the upstream 1.21.11 client + server.
        org.qoneq.minestom.combat.vanilla12111.VanillaCombatEngine.CombatAuthorization vanillaAuth =
                (attacker, victim) -> combatListener.canCombatEffect(attacker, victim);
        globalEventHandler.addChild(
                org.qoneq.minestom.combat.vanilla12111.VanillaCombatEngine.buildListener(vanillaAuth));
        // Wire sweep-attack filter: prevents sweeping edge from hitting party members,
        // spectators, or players in different duels/FFA sessions.
        org.qoneq.minestom.combat.vanilla12111.VanillaCombatEngine.setSweepFilter(
                (attacker, target) -> combatListener.canCombatEffect(attacker, target));

        AFKManager afkManager = new AFKManager(opManager, playerDataManager);
        StealthManager stealthManager = new StealthManager(playerDataManager);
        MuteManager muteManager = new MuteManager(new java.io.File("meteus_data"));
        ChatManager chatManager = new ChatManager(guildManager, playerDataManager, partyManager, friendManager, banManager, muteManager);
        org.qoneq.minestom.manager.PerformanceMonitor.start(globalEventHandler, 60);
        KillMessageManager killMessageManager = new KillMessageManager();
        killMessageManagerInstance = killMessageManager;

        // ── 리플레이 / 신고 시스템 ──
        org.qoneq.minestom.replay.ReplayConfig.load(config);
        org.qoneq.minestom.replay.ReplayManager replayManager =
                new org.qoneq.minestom.replay.ReplayManager(worldManager, skinManager,
                        gameManager, duelManager);
        replayManager.start();
        replayManager.registerListeners(globalEventHandler);
        ReportManager reportManager = new ReportManager(databaseManager, replayManager, worldManager);
        reportManagerInstance = reportManager;

        gameManager.setStealthManager(stealthManager);
        gameManager.setBlockManager(blockManager);
        nameTagManager.setGameManager(gameManager);

        if (gameManager.getGameMode("ffa") instanceof org.qoneq.minestom.game.FFAMode ffaMode) {
            ffaMode.setGameManager(gameManager);
            ffaMode.setInstancePoolManager(instancePoolManager);
            ffaMode.setLobbyManager(lobbyManager);
            ffaMode.setMatchResultManager(matchResultManager);
        }

        final EmergencyManager emergencyManager = new EmergencyManager(combatListener, duelManager);

        DeathMessageListener deathMessageListener = new DeathMessageListener(playerDataManager, questManager,
                partyBattleManager, killMessageManager, rankingManager, duelManager, gameManager, muteManager);

        RankShopGUI rankShopGUI = new RankShopGUI(playerDataManager, rankManager);
        org.qoneq.minestom.gui.QuestGUI questGUI = new org.qoneq.minestom.gui.QuestGUI(playerDataManager);
        org.qoneq.minestom.gui.RankingGUI rankingGUI = new org.qoneq.minestom.gui.RankingGUI(rankingManager);
        org.qoneq.minestom.gui.GuildGUI guildGUI = new org.qoneq.minestom.gui.GuildGUI(guildManager, playerDataManager);
        org.qoneq.minestom.gui.FriendGUI friendGUI = new org.qoneq.minestom.gui.FriendGUI(friendManager);
        org.qoneq.minestom.gui.KillMessageGUI killMessageGUI = new org.qoneq.minestom.gui.KillMessageGUI(
                killMessageManager, playerDataManager);
        org.qoneq.minestom.gui.PartyGUI partyGUI = new org.qoneq.minestom.gui.PartyGUI(partyManager);
        KitSelectorGUI kitSelectorGUI = new KitSelectorGUI(playerDataManager, kitCustomizationManager, nameTagManager,
                gameManager);

        org.qoneq.minestom.gui.ShopGUI shopGUI = new org.qoneq.minestom.gui.ShopGUI(playerDataManager, economyManager);
        org.qoneq.minestom.gui.SettingsGUI settingsGUI = new org.qoneq.minestom.gui.SettingsGUI(playerDataManager, gameManager, nameTagManager, scoreboardManager, lobbyManager);
        org.qoneq.minestom.gui.CosmeticMenuGUI cosmeticMenuGUI = new org.qoneq.minestom.gui.CosmeticMenuGUI(
                cosmeticManager);
        org.qoneq.minestom.gui.KitCustomizationSelectionGUI kitSelectionGUI = new org.qoneq.minestom.gui.KitCustomizationSelectionGUI(playerDataManager);
        
        org.qoneq.minestom.gui.NickGUI nickGUI = new org.qoneq.minestom.gui.NickGUI(nickManager, playerDataManager);
        org.qoneq.minestom.gui.ChatColorGUI chatColorGUI = new org.qoneq.minestom.gui.ChatColorGUI(chatManager, playerDataManager);
        org.qoneq.minestom.gui.RankColorGUI rankColorGUI = new org.qoneq.minestom.gui.RankColorGUI(rankManager, playerDataManager);
        org.qoneq.minestom.gui.BlockGUI blockGUI = new org.qoneq.minestom.gui.BlockGUI(blockManager);
        org.qoneq.minestom.gui.ReportGUI reportGUI = new org.qoneq.minestom.gui.ReportGUI();
        
        org.qoneq.minestom.gui.MainMenuGUI mainMenuGUI = new org.qoneq.minestom.gui.MainMenuGUI(playerDataManager,
                rankingGUI, friendGUI, partyGUI, cosmeticMenuGUI, guildGUI, rankShopGUI, settingsGUI,
                kitSelectionGUI, duelManager, nickGUI, chatColorGUI, rankColorGUI, blockGUI, reportGUI);
        org.qoneq.minestom.gui.StatsGUI statsGUI = new org.qoneq.minestom.gui.StatsGUI(playerDataManager, mainMenuGUI);
        org.qoneq.minestom.gui.MatchResultGUI matchResultGUI =
                new org.qoneq.minestom.gui.MatchResultGUI(matchResultManager);
        mainMenuGUI.setStatsGUI(statsGUI);

        rankShopGUI.setMainMenuGUI(mainMenuGUI);
        guildGUI.setMainMenuGUI(mainMenuGUI);
        rankingGUI.setMainMenuGUI(mainMenuGUI);
        settingsGUI.setMainMenuGUI(mainMenuGUI);
        friendGUI.setMainMenuGUI(mainMenuGUI);
        partyGUI.setMainMenuGUI(mainMenuGUI);
        cosmeticMenuGUI.setMainMenuGUI(mainMenuGUI);
        kitSelectionGUI.setMainMenuGUI(mainMenuGUI);
        nickGUI.setMainMenuGUI(mainMenuGUI);
        chatColorGUI.setMainMenuGUI(mainMenuGUI);
        rankColorGUI.setMainMenuGUI(mainMenuGUI);
        blockGUI.setMainMenuGUI(mainMenuGUI);
        reportGUI.setMainMenuGUI(mainMenuGUI);

        // 통계 화면 버튼 연결 (퀘스트 / 순위표 / 친구 / 상점)
        statsGUI.setQuestGUI(questGUI);
        statsGUI.setFriendGUI(friendGUI);
        statsGUI.setRankingGUI(rankingGUI);
        statsGUI.setShopGUI(shopGUI);
        questGUI.setStatsGUI(statsGUI);
        questGUI.setMainMenuGUI(mainMenuGUI);

        // 설정 화면에서 킬 메시지 선택 창 열고 돌아오기
        settingsGUI.setKillMessageGUI(killMessageGUI);
        killMessageGUI.setSettingsGUI(settingsGUI);

        org.qoneq.minestom.gui.ReportsGUI reportsGUI =
                new org.qoneq.minestom.gui.ReportsGUI(reportManager, replayManager, opManager, playerDataManager);

        UtilityListener.register(rankShopGUI, questGUI, rankingGUI, guildGUI, friendGUI, partyGUI, cosmeticMenuGUI,
                mainMenuGUI, kitSelectorGUI, statsGUI, killMessageGUI, shopGUI, settingsGUI,
                kitSelectionGUI,
                playerDataManager,
                rankManager,
                cosmeticManager,
                kitCustomizationManager,
                worldManager,
                gameManager,
                duelManager,
                reportsGUI,
                nickGUI,
                chatColorGUI,
                rankColorGUI,
                blockGUI,
                reportGUI);
        globalEventHandler.addListener(net.minestom.server.event.inventory.InventoryPreClickEvent.class, event -> {
            if (!(event.getInventory() instanceof net.minestom.server.inventory.Inventory inventory)) return;
            String guiId = inventory.getTag(net.minestom.server.tag.Tag.String("gui_id"));
            if (!org.qoneq.minestom.gui.MatchResultGUI.GUI_SUMMARY.equals(guiId)) return;
            event.setCancelled(true);
            matchResultGUI.handleClick(event.getPlayer(), event.getSlot(), guiId);
        });
        org.qoneq.minestom.listener.CosmeticListener.register(globalEventHandler, playerDataManager, gameManager);
        org.qoneq.minestom.listener.AutoGGListener.register(globalEventHandler, playerDataManager, rankingManager, muteManager);
        org.qoneq.minestom.listener.MendingListener.register(globalEventHandler);
        DropProtectionListener.register(globalEventHandler);
        GeneralProtectionListener.register(globalEventHandler, worldManager, regionManager, gameManager, afkManager);
        // Server-authoritative packet validation must be live, not just covered by helper tests.
        MiningAuthorityListener.register(globalEventHandler);
        PlacementAuthorityListener.register(globalEventHandler);
        // 리플레이 블록 기록은 취소 로직 이후에 등록해 최종 승인된 변화만 기록한다.
        replayManager.registerBlockListeners(globalEventHandler);
        // Register post-protection effects after cancellation rules so denied mutations never
        // create drops, sounds, or particles.
        BlockDropListener.register(globalEventHandler, gameManager);
        BlockEffectListener.register(globalEventHandler);
        DrowningListener.register(globalEventHandler);
        FluidPhysicsListener.register(globalEventHandler);
        DuplicateLoginGuard.register(globalEventHandler);
        globalEventHandler.addListener(io.github.togar2.pvp.events.FinalDamageEvent.class, event -> {
            if (!(event.getEntity() instanceof Player victim) || event.isCancelled()) return;
            UUID attackerId = CombatListener.getLastAttacker(victim.getUuid());
            if (attackerId == null) return;
            double applied = Math.min(event.getDamage().getAmount(), Math.max(0.0F, victim.getHealth()));
            matchResultManager.recordDamage(attackerId, victim.getUuid(), applied);
        });
        FoodPolicyListener.register(globalEventHandler, gameManager, duelManager, partyBattleManager);
        ExplosionProtectionListener.register(globalEventHandler);
        FluidDamageListener.register(globalEventHandler);
        new org.qoneq.minestom.listener.FallDamagePolicy(duelManager, gameManager, partyBattleManager)
                .register(globalEventHandler);
        org.qoneq.minestom.listener.ItemInteractionListener itemInteractionListener = new org.qoneq.minestom.listener.ItemInteractionListener(worldManager);
        itemInteractionListener.setCombatListener(combatListener);
        itemInteractionListener.register(globalEventHandler);
        combatListener.setDuelManager(duelManager);
        
        org.qoneq.minestom.listener.SitCleanupListener.register(globalEventHandler);
        org.qoneq.minestom.security.SecurityManager.register(globalEventHandler);
        // 비정상적인 위치/회전 패킷 감지 (테러 방지)
        new org.qoneq.minestom.security.BadMovementGuard().register(globalEventHandler);
        // 패킷/상호작용 홍수(테러) 가드 — 패킷 스팸으로 서버를 다운시키는 공격 차단
        new org.qoneq.minestom.security.PacketGuard(config).register(globalEventHandler);

        RuleAgreementListener.register(globalEventHandler, playerDataManager);

        byte[] serverIcon = loadServerIcon();
        int maxPlayers = config.getInt("server.max-players", 2026);
        globalEventHandler.addListener(ServerListPingEvent.class, event -> {
            int onlinePlayers = MinecraftServer.getConnectionManager().getOnlinePlayers().size();
            var statusBuilder = net.minestom.server.ping.Status.builder(event.getStatus())
                    .playerInfo(onlinePlayers, maxPlayers)
                    .description(motdManager.getMotd());
            if (serverIcon != null) {
                statusBuilder.favicon(serverIcon);
            }
            event.setStatus(statusBuilder.build());
        });

        ServerServices services = new ServerServices(
                config,
                databaseManager,
                banManager,
                playerDataManager,
                positionHistoryManager,
                worldManager,
                lobbyManager,
                partyManager,
                regionManager,
                instancePoolManager,
                kitCustomizationManager,
                cosmeticManager,
                guildManager,
                nameTagManager,
                duelManager,
                gameManager,
                matchResultManager,
                partyBattleManager,
                playTimeManager,
                skinManager,
                rankingManager,
                scoreboardManager,
                opManager,
                nickManager,
                economyManager,
                blockManager,
                friendManager,
                motdManager,
                rankManager,
                questManager,
                combatListener,
                afkManager,
                stealthManager,
                muteManager,
                chatManager,
                killMessageManager,
                replayManager,
                reportManager,
                emergencyManager,
                deathMessageListener);
        ServerGuis guis = new ServerGuis(
                rankShopGUI,
                questGUI,
                rankingGUI,
                guildGUI,
                friendGUI,
                killMessageGUI,
                partyGUI,
                kitSelectorGUI,
                shopGUI,
                mainMenuGUI,
                statsGUI,
                matchResultGUI,
                reportsGUI,
                cosmeticMenuGUI);
        org.qoneq.minestom.bootstrap.PlayerLifecycleListeners.register(globalEventHandler, services);

        combatListener.register(globalEventHandler);

        org.qoneq.minestom.bootstrap.ServerCommands.register(services, guis);

        org.qoneq.minestom.bootstrap.ScheduledTasks.start(services);

        int serverPort = config.getInt("server.port", 48029);
        minecraftServer.start("0.0.0.0", serverPort);
        org.qoneq.minestom.proxy.ProxyLauncher.maybeLaunch(config, proxySettings);
        System.out.println("METEUS Minestom Server started on 0.0.0.0:" + serverPort);

        Thread.ofPlatform().daemon().name("console-reader").start(() -> {
            java.util.Scanner scanner = new java.util.Scanner(System.in);
            while (scanner.hasNextLine()) {
                String line = scanner.nextLine();
                if (line.startsWith("/")) line = line.substring(1);
                if (line.isBlank()) continue;
                String command = line;
                MinecraftServer.getSchedulerManager().scheduleNextTick(() ->
                        MinecraftServer.getCommandManager().execute(
                                MinecraftServer.getCommandManager().getConsoleSender(),
                                command));
            }
        });
    }

    private static byte[] loadServerIcon() {
        try {
            java.nio.file.Path iconPath = findServerIcon();
            if (iconPath != null) {
                byte[] iconBytes = java.nio.file.Files.readAllBytes(iconPath);
                byte[] normalizedIcon = normalizeServerIcon(iconBytes, iconPath.getFileName().toString());
                if (normalizedIcon != null) {
                    try {
                        java.nio.file.Files.write(java.nio.file.Path.of("server-icon.png"), normalizedIcon);
                    } catch (java.io.IOException e) {
                        System.err.println("Failed to save converted server-icon.png: " + e.getMessage());
                    }
                    return normalizedIcon;
                }
            }

            try (java.io.InputStream resourceIcon = Main.class.getResourceAsStream("/server-icon.png")) {
                if (resourceIcon != null) {
                    return normalizeServerIcon(resourceIcon.readAllBytes(), "server-icon.png");
                }
            }
        } catch (java.io.IOException e) {
            System.err.println("Failed to load server icon: " + e.getMessage());
        }

        return null;
    }

    private static java.nio.file.Path findServerIcon() throws java.io.IOException {
        String[] preferredNames = {
                "server-icon.png",
                "server-icon.jpg",
                "server-icon.jpeg",
                "server-icon.bmp",
                "server-icon.gif"
        };
        for (String name : preferredNames) {
            java.nio.file.Path path = java.nio.file.Path.of(name);
            if (java.nio.file.Files.exists(path)) {
                return path;
            }
        }

        try (java.nio.file.DirectoryStream<java.nio.file.Path> icons =
                     java.nio.file.Files.newDirectoryStream(java.nio.file.Path.of("."), "server-icon.*")) {
            for (java.nio.file.Path path : icons) {
                if (java.nio.file.Files.isRegularFile(path)) {
                    return path;
                }
            }
        }
        return null;
    }

    private static byte[] normalizeServerIcon(byte[] iconBytes, String sourceName) {
        try {
            java.awt.image.BufferedImage source = javax.imageio.ImageIO.read(new java.io.ByteArrayInputStream(iconBytes));
            if (source == null) {
                System.err.println("Failed to load " + sourceName + ": unsupported image format");
                return null;
            }

            int sourceMaxSize = Math.max(source.getWidth(), source.getHeight());
            if (sourceMaxSize > SERVER_ICON_MAX_SOURCE_SIZE) {
                System.err.println(sourceName + " is larger than " + SERVER_ICON_MAX_SOURCE_SIZE + "px; resizing for server list favicon.");
            }

            java.awt.image.BufferedImage icon = new java.awt.image.BufferedImage(
                    SERVER_ICON_SIZE, SERVER_ICON_SIZE, java.awt.image.BufferedImage.TYPE_INT_ARGB);
            java.awt.Graphics2D graphics = icon.createGraphics();
            graphics.setColor(new java.awt.Color(13, 15, 19));
            graphics.fillRect(0, 0, SERVER_ICON_SIZE, SERVER_ICON_SIZE);
            graphics.setRenderingHint(java.awt.RenderingHints.KEY_INTERPOLATION,
                    java.awt.RenderingHints.VALUE_INTERPOLATION_BICUBIC);
            graphics.setRenderingHint(java.awt.RenderingHints.KEY_RENDERING,
                    java.awt.RenderingHints.VALUE_RENDER_QUALITY);
            graphics.setRenderingHint(java.awt.RenderingHints.KEY_ANTIALIASING,
                    java.awt.RenderingHints.VALUE_ANTIALIAS_ON);

            double scale = Math.min((double) SERVER_ICON_SIZE / source.getWidth(),
                    (double) SERVER_ICON_SIZE / source.getHeight());
            int width = Math.max(1, (int) Math.round(source.getWidth() * scale));
            int height = Math.max(1, (int) Math.round(source.getHeight() * scale));
            int x = (SERVER_ICON_SIZE - width) / 2;
            int y = (SERVER_ICON_SIZE - height) / 2;
            graphics.drawImage(source, x, y, width, height, null);
            graphics.dispose();

            java.io.ByteArrayOutputStream output = new java.io.ByteArrayOutputStream();
            javax.imageio.ImageIO.write(icon, "png", output);
            return output.toByteArray();
        } catch (java.io.IOException e) {
            System.err.println("Failed to process " + sourceName + ": " + e.getMessage());
            return null;
        }
    }
}
