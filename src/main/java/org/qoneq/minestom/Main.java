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

    private static org.qoneq.minestom.game.GameManager gameManagerInstance;
    public static org.qoneq.minestom.game.GameManager getGameManager() {
        return gameManagerInstance;
    }


    private static final int SERVER_ICON_SIZE = 64;
    private static final int SERVER_ICON_MAX_SOURCE_SIZE = 512;

    public static void main(String[] args) {
        // [Refactor: Multithreading & Performance]
        System.setProperty("minestom.chunk-view-distance", "6");
        System.setProperty("minestom.entity-view-distance", "6");
        System.setProperty("minestom.tps", "20");
        
        // Load Configuration early for Proxy Setup
        org.qoneq.minestom.config.Config config = new org.qoneq.minestom.config.Config();
        io.github.togar2.pvp.feature.block.VanillaBlockFeature.setAxeShieldDisableEnabled(
                config.getBoolean("combat.axe-shield-disable", true));

        ProxySettings proxySettings = ProxySettings.fromConfig(config);
        String resolvedForwardingSecret =
                org.qoneq.minestom.proxy.ProxyLauncher.prepareRuntime(config, proxySettings);
        proxySettings = proxySettings.withForwardingSecret(resolvedForwardingSecret);
        Auth auth = ProxyAuthFactory.createAuth(
                proxySettings, config.getBoolean("server.online-mode", true));

        // Initialize the server with Auth
        MinecraftServer minecraftServer = MinecraftServer.init(auth);
        MinecraftServer.setDifficulty(net.minestom.server.world.Difficulty.HARD);
        GlobalEventHandler globalEventHandler = MinecraftServer.getGlobalEventHandler();

        // Register Placement Rules for Fences, Walls, Panes, Stairs
        net.minestom.server.instance.block.BlockManager placementBlockManager = MinecraftServer.getBlockManager();
        for (Block block : Block.values()) {
            String name = block.name();
            if (name.endsWith("_fence") || name.endsWith("_pane") || name.endsWith("_wall") || name.endsWith("_stairs") || name.equals("minecraft:iron_bars")) {
                placementBlockManager.registerBlockPlacementRule(new org.qoneq.minestom.rule.VanillaPlacementRule(block));
            }
        }

        // Initialize MinestomPvP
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

        // Register only real current-version block behaviour. Bundled legacy
        // schematic names are translated locally by SchematicLoader and must
        // never mutate Minestom's global block registry.
        org.qoneq.minestom.util.BlockHandlerUtils.registerDefaultHandlers();

        // Initialize Database and Managers
        DatabaseManager databaseManager = new DatabaseManager();
        databaseManager.init("meteus.db");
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
        NickManager nickManager = new NickManager(
                playerDataManager, skinManager, nameTagManager, scoreboardManager);
        BoostManager boostManager = new BoostManager(globalEventHandler);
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

        OpManager opManager = new OpManager(new java.io.File("meteus_data"));
        AFKManager afkManager = new AFKManager(opManager);
        StealthManager stealthManager = new StealthManager(playerDataManager);
        MuteManager muteManager = new MuteManager(new java.io.File("meteus_data"));
        ChatManager chatManager = new ChatManager(guildManager, playerDataManager, partyManager, friendManager, banManager, muteManager);
        org.qoneq.minestom.manager.PerformanceMonitor.start(globalEventHandler, 60);
        KillMessageManager killMessageManager = new KillMessageManager();
        killMessageManagerInstance = killMessageManager;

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
                killMessageManager);
        org.qoneq.minestom.gui.PartyGUI partyGUI = new org.qoneq.minestom.gui.PartyGUI(partyManager);
        KitSelectorGUI kitSelectorGUI = new KitSelectorGUI(playerDataManager, kitCustomizationManager, nameTagManager,
                gameManager);

        org.qoneq.minestom.gui.TokenExchangeGUI tokenExchangeGUI = new org.qoneq.minestom.gui.TokenExchangeGUI(
                playerDataManager);
        org.qoneq.minestom.gui.ShopGUI shopGUI = new org.qoneq.minestom.gui.ShopGUI(playerDataManager, economyManager);
        org.qoneq.minestom.gui.SettingsGUI settingsGUI = new org.qoneq.minestom.gui.SettingsGUI(playerDataManager, gameManager, lobbyManager);
        org.qoneq.minestom.gui.DuelQueueGUI duelQueueGUI = new org.qoneq.minestom.gui.DuelQueueGUI(duelManager);
        org.qoneq.minestom.gui.CosmeticMenuGUI cosmeticMenuGUI = new org.qoneq.minestom.gui.CosmeticMenuGUI(
                cosmeticManager);
        org.qoneq.minestom.gui.KitCustomizationSelectionGUI kitSelectionGUI = new org.qoneq.minestom.gui.KitCustomizationSelectionGUI(playerDataManager);
        org.qoneq.minestom.gui.MainMenuGUI mainMenuGUI = new org.qoneq.minestom.gui.MainMenuGUI(playerDataManager,
                rankingGUI, friendGUI, partyGUI, cosmeticMenuGUI, guildGUI, tokenExchangeGUI, rankShopGUI, settingsGUI,
                duelQueueGUI, kitSelectionGUI, duelManager);
        org.qoneq.minestom.gui.StatsGUI statsGUI = new org.qoneq.minestom.gui.StatsGUI(playerDataManager, mainMenuGUI);
        org.qoneq.minestom.gui.MatchResultGUI matchResultGUI =
                new org.qoneq.minestom.gui.MatchResultGUI(matchResultManager);
        mainMenuGUI.setStatsGUI(statsGUI);

        rankShopGUI.setMainMenuGUI(mainMenuGUI);
        tokenExchangeGUI.setMainMenuGUI(mainMenuGUI);
        guildGUI.setMainMenuGUI(mainMenuGUI);
        rankingGUI.setMainMenuGUI(mainMenuGUI);
        settingsGUI.setMainMenuGUI(mainMenuGUI);
        duelQueueGUI.setMainMenuGUI(mainMenuGUI);
        friendGUI.setMainMenuGUI(mainMenuGUI);
        partyGUI.setMainMenuGUI(mainMenuGUI);
        cosmeticMenuGUI.setMainMenuGUI(mainMenuGUI);
        kitSelectionGUI.setMainMenuGUI(mainMenuGUI);

        UtilityListener.register(rankShopGUI, questGUI, rankingGUI, guildGUI, friendGUI, partyGUI, cosmeticMenuGUI,
                mainMenuGUI, kitSelectorGUI, statsGUI, killMessageGUI, tokenExchangeGUI, shopGUI, settingsGUI,
                duelQueueGUI, kitSelectionGUI,
                playerDataManager,
                rankManager,
                cosmeticManager,
                kitCustomizationManager,
                worldManager,
                gameManager,
                duelManager);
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
        // Register post-protection effects after cancellation rules so denied mutations never
        // create drops, sounds, or particles.
        BlockDropListener.register(globalEventHandler);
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
        org.qoneq.minestom.listener.ItemInteractionListener itemInteractionListener = new org.qoneq.minestom.listener.ItemInteractionListener(worldManager);
        itemInteractionListener.setCombatListener(combatListener);
        itemInteractionListener.register(globalEventHandler);
        combatListener.setDuelManager(duelManager);
        
        org.qoneq.minestom.listener.SitCleanupListener.register(globalEventHandler);
        MiscCommands.register();
        org.qoneq.minestom.security.SecurityManager.register(globalEventHandler);

        // Handle MOTD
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

        // Handle player pre-login (ban check + username validation)
        globalEventHandler.addListener(AsyncPlayerPreLoginEvent.class, event -> {
            UUID uuid = event.getPlayerUuid();
            if (banManager.isBanned(uuid)) {
                String reason = banManager.getBanReason(uuid);
                java.util.Date expiry = banManager.getBanExpiry(uuid);
                event.getConnection().kick(banManager.formatBanMessage(reason, expiry));
                return;
            }
            // 3-1: username 형식 검증. proxy 우회로 비정상 username이 들어오면 차단.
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
                // 1-10: 명시적 0.5초 타임아웃. 5초 block은 PvP 로그인 UX에 치명적.
                // 실패시 catch 블록에서 디폴트 stats + 안내 메시지 (이미 구현됨).
                java.util.concurrent.CompletableFuture.allOf(
                        playerDataManager.preloadStats(player.getUuid()),
                        kitCustomizationManager.preloadLayouts(player.getUuid()),
                        friendManager.preloadFriends(player.getUuid()),
                        blockManager.preloadBlocks(player.getUuid())
                ).get(500, TimeUnit.MILLISECONDS);
            } catch (java.util.concurrent.TimeoutException timeout) {
                org.qoneq.minestom.util.SafeLog.warn(
                        "Timed out while preloading login data for " + player.getUsername(),
                        timeout);
                player.kick(Component.text(
                        "플레이어 데이터를 불러오지 못했습니다. 잠시 후 다시 시도해 주세요.",
                        NamedTextColor.RED));
                return;
            } catch (java.util.concurrent.CompletionException failure) {
                org.qoneq.minestom.util.SafeLog.warn("Failed to preload login data", failure);
                player.kick(Component.text(
                        "플레이어 데이터를 불러오지 못했습니다. 잠시 후 다시 시도해 주세요.",
                        NamedTextColor.RED));
                return;
            } catch (InterruptedException interrupted) {
                Thread.currentThread().interrupt();
                player.kick(Component.text(
                        "플레이어 데이터를 불러오지 못했습니다. 잠시 후 다시 시도해 주세요.",
                        NamedTextColor.RED));
                return;
            } catch (java.util.concurrent.ExecutionException failure) {
                org.qoneq.minestom.util.SafeLog.warn("Failed to preload login data", failure);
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

        // Track previous instances for cooldown reset
        java.util.Map<UUID, net.minestom.server.instance.Instance> playerPreviousInstance = new java.util.concurrent.ConcurrentHashMap<>();

        globalEventHandler.addListener(PlayerSpawnEvent.class, event -> {
            final Player player = event.getPlayer();

            if (event.isFirstSpawn()) {
                System.out.println("[JOIN] " + player.getUsername() + " (" + player.getUuid() + ") joined the server");
                // 3-8: PlayerIndex 갱신 (O(1) username → Player lookup)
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

                if (opManager.isOp(player) || stats.getRank().isAtLeastAdmin()) {
                    player.setPermissionLevel(4);
                    player.refreshCommands();
                } else if (stats.getRank().isAtLeastModerator()) {
                    player.setPermissionLevel(2);
                    player.refreshCommands();
                }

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
                player.setAllowFlying(inLobby && currentStats.getRank().canFly() && currentStats.isLobbyFlyEnabled());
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
                // Player changed instance - clear all item cooldowns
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
                return; // Managed internally via onPlayerDeath called by DeathMessageListener
            }

            // Immediate respawn to prevent death screen from showing
            // Added 1-tick delay to ensure state processing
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
            // 3-8: PlayerIndex 갱신
            org.qoneq.minestom.util.PlayerIndex.onQuit(player);
            // System.out.println("[LEAVE] " + player.getUsername() + " (" + player.getUuid() + ") left the server");
            if (gameManager.isInCombat(player)) {
                Player opponent = gameManager.getCombatOpponent(player);
                if (opponent != null) {
                    // banManager.handleCombatDisconnect(player); // Removed as requested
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
            // 3-1: SecurityManager의 flood/spam 추적 정리
            org.qoneq.minestom.security.SecurityManager.clearPlayer(player.getUuid());
            playerDataManager.saveStats(playerDataManager.getStats(player.getUuid()));
            playerDataManager.unload(player.getUuid());
        });

        // Register Listeners
        combatListener.register(globalEventHandler);
        // Note: CosmeticListener and SitCleanupListener are already registered above (lines 193, 201)

        // Register Commands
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
        commandManager.register(new AdminCommand(banManager, playerDataManager, economyManager, rankManager,
                motdManager, stealthManager, opManager, worldManager, boostManager, guildManager, muteManager));
        commandManager.register(new GamemodeCommand(opManager, playerDataManager));
        commandManager.register(new KickCommand(opManager, playerDataManager));
        commandManager.register(new RankCommand(rankingGUI, rankShopGUI));
        commandManager.register(new StealthCommand(stealthManager));
        commandManager.register(new NickCommand(nickManager));
        commandManager.register(new MatchResultCommand(matchResultGUI));
        commandManager.register(new OpCommand(opManager, playerDataManager));
        commandManager.register(new DeopCommand(opManager, playerDataManager));
        commandManager.register(new AFKCommand(afkManager));
        commandManager.register(new SitCommand());
        commandManager.register(new SpectateCommand(gameManager, opManager, playerDataManager));
        commandManager.register(new EmergencyCommand(playerDataManager));
        commandManager.register(new KitCommand(kitSelectorGUI, kitCustomizationManager));
        commandManager.register(new ExchangeCommand(tokenExchangeGUI));
        commandManager.register(new ListCommand(friendManager));
        commandManager.register(new RulesCommand());
        commandManager.register(new WhereCommand(gameManager, opManager));
        commandManager.register(new ShopCommand(shopGUI, rankShopGUI));
        commandManager.register(new BlockCommand(blockManager, playerDataManager));
        commandManager.register(new LobbyCommand(gameManager, duelManager, partyBattleManager, lobbyManager, scoreboardManager));
        commandManager.register(new SpawnCommand(worldManager));
        commandManager.register(new StopCommand());
        // 5-1: Proxy secret rotation (admin only)
        commandManager.register(new org.qoneq.minestom.command.ProxyRotateSecretCommand(opManager));
        commandManager.register(new LeaveCommand(gameManager, duelManager, partyBattleManager));


        TeleportCommands.register(worldManager);
        UtilityCommands.register(worldManager, gameManager);
        ConsoleCommand.register(playerDataManager, opManager);

        Command mainMenuCmd = new Command("menu");
        mainMenuCmd.setDefaultExecutor((sender, context) -> {
            if (sender instanceof Player p) mainMenuGUI.open(p);
        });
        commandManager.register(mainMenuCmd);

        commandManager.register(new HelpCommand());

        Command questCmd = new Command("quests", "quest");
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
