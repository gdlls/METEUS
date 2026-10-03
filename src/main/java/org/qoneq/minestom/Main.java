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
                config.getBoolean("combat.skip-damage-tick-when-shield-blocked", false));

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
        org.qoneq.minestom.gui.SettingsGUI settingsGUI = new org.qoneq.minestom.gui.SettingsGUI(playerDataManager, gameManager, lobbyManager);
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

        globalEventHandler.addListener(AsyncPlayerPreLoginEvent.class, event -> {
            UUID uuid = event.getPlayerUuid();
            if (banManager.isBanned(uuid)) {
                String reason = banManager.getBanReason(uuid);
                java.util.Date expiry = banManager.getBanExpiry(uuid);
                event.getConnection().kick(banManager.formatBanMessage(reason, expiry));
                return;
            }
            // username 형식 검증. proxy 우회로 비정상 username이 들어오면 차단.
            String username = event.getUsername();
            if (!org.qoneq.minestom.security.SecurityManager.isValidUsername(username)) {
                event.getConnection().kick(Component.text(
                        "§c유효하지 않은 사용자명입니다. 마인크래프트 클라이언트를 다시 시작해주세요.",
                        NamedTextColor.RED));
            }
        });

        globalEventHandler.addListener(AsyncPlayerConfigurationEvent.class, event -> {
            Player player = event.getPlayer();
            if (!DuplicateLoginGuard.handle(player)) {
                return;
            }

            java.util.concurrent.CompletableFuture<net.minestom.server.entity.PlayerSkin> skinFuture =
                    skinManager.fetchSkin(player.getUsername());
            try {
                java.util.concurrent.CompletableFuture.allOf(
                        playerDataManager.preloadStats(player.getUuid()),
                        kitCustomizationManager.preloadLayouts(player.getUuid()),
                        friendManager.preloadFriends(player.getUuid()),
                        blockManager.preloadBlocks(player.getUuid())
                ).orTimeout(2, TimeUnit.SECONDS).join();
            } catch (java.util.concurrent.CompletionException failure) {
                if (failure.getCause() instanceof java.util.concurrent.TimeoutException) {
                    org.qoneq.minestom.util.SafeLog.warn(
                            "Timed out while preloading login data for " + player.getUsername(),
                            failure.getCause());
                } else {
                    org.qoneq.minestom.util.SafeLog.warn("Failed to preload login data", failure);
                }
                player.kick(Component.text(
                        "플레이어 데이터를 불러오지 못했습니다. 잠시 후 다시 시도해 주세요.",
                        NamedTextColor.RED));
                return;
            }

            skinFuture.thenAccept(skin -> {
                if (skin != null && player.isOnline()) {
                    MinecraftServer.getSchedulerManager().scheduleNextTick(() -> player.setSkin(skin));
                }
            }).exceptionally(failure -> {
                org.qoneq.minestom.util.SafeLog.warn("Failed to load skin for " + player.getUsername(), failure);
                return null;
            });

            event.setSpawningInstance(worldManager.getLobby());
            player.setRespawnPoint(worldManager.getLobbySpawn());
            // Respawn mode is handled manually in listeners via player.respawn()
        });

        // Previous-instance map used to reset item cooldowns when a player changes instances.
        java.util.Map<UUID, net.minestom.server.instance.Instance> playerPreviousInstance = new java.util.concurrent.ConcurrentHashMap<>();

        globalEventHandler.addListener(PlayerSpawnEvent.class, event -> {
            final Player player = event.getPlayer();
            // NPC(리플레이 재생용) 는 실제 접속 플레이어가 아니므로 모든 로그인 처리 스킵
            if (player instanceof org.qoneq.minestom.replay.ReplayNPCPlayer) return;

            if (event.isFirstSpawn()) {
                // PlayerIndex 갱신 (O(1) username → Player lookup)
                org.qoneq.minestom.util.PlayerIndex.onJoin(player);
                PlayerStats stats = playerDataManager.getStats(player.getUuid());
                stats.setName(player.getUsername());
                playTimeManager.onLogin(player);
                
                java.time.ZoneId kst = java.time.ZoneId.of("Asia/Seoul");
                java.time.ZonedDateTime now = java.time.ZonedDateTime.now(kst);
                java.time.ZonedDateTime lastResetTime = java.time.Instant.ofEpochMilli(stats.getLastPeriodicReset()).atZone(kst);

                if (stats.getLastPeriodicReset() == 0 || now.toLocalDate().isAfter(lastResetTime.toLocalDate())) {
                    if (stats.getLastPeriodicReset() > 0) {
                        player.sendMessage(Component.text("§b[알림] §f일일 퀘스트가 초기화되었습니다!"));
                    }
                    stats.resetPeriodicStats();
                }

                if (stats.isFirstJoin()) {
                    stats.setFirstJoin(false);
                    playerDataManager.save(player.getUuid());
                }

                player.getInventory().clear();
                player.setHealth(20f);
                org.qoneq.minestom.util.FoodPolicy.lock(player);
                player.setLevel(0);
                player.setExp(0f);
                player.clearEffects();
                player.setFireTicks(0);

                MinecraftServer.getSchedulerManager().buildTask(() -> {
                    if (player.isOnline()) {
                        nameTagManager.initPlayerNameTags(player);
                        scoreboardManager.initPlayer(player);
                    }
                }).delay(net.minestom.server.timer.TaskSchedule.tick(20)).schedule();

                if (stats.getRank().isAtLeast(org.qoneq.minestom.rank.Rank.MASTER)) {
                    player.playSound(net.kyori.adventure.sound.Sound.sound(
                            net.minestom.server.sound.SoundEvent.ENTITY_PLAYER_LEVELUP,
                            net.kyori.adventure.sound.Sound.Source.MASTER, 1.0f, 1.0f));
                }

                // 랭크 기반 permission level (OWNER=4, ADMIN=3, MOD=2). ops.json OP 가 최우선.
                int permissionLevel = stats.getRank().getPermissionLevel();
                if (opManager.isOp(player)) permissionLevel = 4;
                player.setPermissionLevel(permissionLevel);
                player.refreshCommands();

                player.setInvulnerable(true);
                lobbyManager.giveLobbyItems(player);

                gameManager.refreshVisibility(player);
                afkManager.updateActivity(player);
            } else {
                player.setHealth(20f);
                org.qoneq.minestom.util.FoodPolicy.lock(player);
                player.clearEffects();
                player.setFireTicks(0);
                player.setInvulnerable(player.getInstance() == worldManager.getLobby());
                nameTagManager.updateNameTag(player);
            }

            boolean inLobby = player.getInstance() == worldManager.getLobby();
            PlayerStats currentStats = playerDataManager.getStats(player.getUuid());
            if (currentStats != null) {
                // 닉네임 사용 중에는 선택 랭크의 비행 혜택만 적용
                org.qoneq.minestom.rank.Rank effectiveRank =
                        NickManager.getEffectiveRank(player.getUuid(), currentStats.getRank());
                player.setAllowFlying(inLobby && effectiveRank.canFly() && currentStats.isLobbyFlyEnabled());
            } else {
                player.setAllowFlying(false);
            }
            if (!inLobby) {
                player.setFlying(false);
            }

            // Clear item cooldowns when changing instances/worlds
            net.minestom.server.instance.Instance currentInstance = player.getInstance();
            net.minestom.server.instance.Instance previousInstance = playerPreviousInstance.get(player.getUuid());
            if (previousInstance != null && previousInstance != currentInstance) {
                java.util.Map<String, Long> cooldownMap = player.getTag(
                    io.github.togar2.pvp.feature.cooldown.VanillaItemCooldownFeature.COOLDOWN_END);
                if (cooldownMap != null && !cooldownMap.isEmpty()) {
                    cooldownMap.clear();
                }
            }
            playerPreviousInstance.put(player.getUuid(), currentInstance);
        });



        globalEventHandler.addListener(PlayerChatEvent.class, event -> {
            Player player = event.getPlayer();
            if (muteManager.isMuted(player.getUuid())) {
                MuteManager.MuteInfo info = muteManager.getMuteInfo(player.getUuid());
                player.sendMessage(Component.text("§c현재 채팅 금지 상태입니다. §7(남은 시간: " + muteManager.formatTimeLeft(info.getExpiry()) + ")"));
                player.sendMessage(Component.text("§c사유: §f" + info.getReason()));
                event.setCancelled(true);
                return;
            }
            System.out.println("[CHAT] " + player.getUsername() + ": " + event.getRawMessage());
            afkManager.updateActivity(player);
            event.setCancelled(true);
            chatManager.handleChat(player, event.getRawMessage());
        });

        globalEventHandler.addListener(net.minestom.server.event.entity.EntitySpawnEvent.class, event -> {
            // 리플레이 재생 엔티티는 화살 자동 제거에서 제외
            if (Boolean.TRUE.equals(event.getEntity().getTag(
                    net.minestom.server.tag.Tag.Boolean("replay_entity")))) return;
            if (event.getEntity().getEntityType() == net.minestom.server.entity.EntityType.ARROW || 
                event.getEntity().getEntityType() == net.minestom.server.entity.EntityType.SPECTRAL_ARROW) {
                MinecraftServer.getSchedulerManager().buildTask(event.getEntity()::remove)
                        .delay(java.time.Duration.ofSeconds(10))
                        .schedule();
            }
        });

        globalEventHandler.addListener(PlayerDeathEvent.class, event -> {
            Player player = event.getPlayer();
            if (duelManager.isInDuel(player) || gameManager.isInCombat(player)) {
                matchResultManager.snapshotOnDeath(player);
            }

            deathMessageListener.handleDeath(event);

            if (duelManager.isInDuel(player)) {
                duelManager.handleDeath(player);
                return;
            }
            if (partyBattleManager.isInBattle(player)) {
                return; // DeathMessageListener handles internal party-battle flow.
            }

            // 1-tick delay keeps the death screen from showing and ensures
            // dependent state (e.g. matchResult snapshot) is fully written
            // before the respawn event fires.
            MinecraftServer.getSchedulerManager().buildTask(player::respawn)
                    .delay(net.minestom.server.timer.TaskSchedule.tick(1))
                    .schedule();
            
            if (gameManager.isInGame(player)) {
                gameManager.getPlayerGame(player).handleDeath(player);
                return;
            }

        });

        globalEventHandler.addListener(net.minestom.server.event.player.PlayerDisconnectEvent.class, event -> {
            Player player = event.getPlayer();
            // PlayerIndex 갱신
            org.qoneq.minestom.util.PlayerIndex.onQuit(player);
            if (gameManager.isInCombat(player)) {
                Player opponent = gameManager.getCombatOpponent(player);
                if (opponent != null) {
                    gameManager.endCombat(player, opponent);
                }
            }
            if (duelManager.isInDuel(player)) {
                duelManager.leaveDuel(player);
            }
            if (partyBattleManager.isInBattle(player)) {
                partyBattleManager.leaveBattle(player);
            }
            if (gameManager.isInGame(player)) {
                gameManager.leaveGame(player);
            }
            duelManager.leaveQueue(player, false);
            org.qoneq.minestom.manager.CountdownManager.endCountdown(player.getUuid());
            org.qoneq.minestom.gui.DuelInviteGUI.removeDraft(player.getUuid());
            emergencyManager.onDisconnect(player);
            afkManager.onDisconnect(player);
            positionHistoryManager.removePlayer(player);
            playTimeManager.onDisconnect(player);
            scoreboardManager.removePlayer(player);
            nameTagManager.removeSelfNameTag(player);
            friendManager.unloadPlayerData(player.getUuid());
            blockManager.unloadPlayerData(player.getUuid());
            combatListener.onDisconnect(player);
            killMessageManager.onDisconnect(player);
            chatManager.onDisconnect(player);
            kitCustomizationManager.onDisconnect(player);
            nickManager.onDisconnect(player);
            matchResultManager.onDisconnect(player.getUuid());
            MiningAuthorityListener.clear(player.getUuid());
            WoodAxeBuilderTool.clearPlayerData(player.getUuid());
            playerPreviousInstance.remove(player.getUuid());
            partyManager.onDisconnect(player);
            guildManager.onDisconnect(player);
        // Use immediate async save to avoid losing data on disconnect
        org.qoneq.minestom.security.SecurityManager.clearPlayer(player.getUuid());
            playerDataManager.saveImmediate(player.getUuid());
            playerDataManager.unload(player.getUuid());
        });

        combatListener.register(globalEventHandler);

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
