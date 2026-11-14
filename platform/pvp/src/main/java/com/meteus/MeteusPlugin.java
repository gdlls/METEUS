package com.meteus;

import com.meteus.arena.ArenaService;
import com.meteus.command.FFACommands;
import com.meteus.config.FFAConfig;
import com.meteus.data.Database;
import com.meteus.data.MatchHistoryService;
import com.meteus.data.PlayerDataService;
import com.meteus.game.FFAManager;
import com.meteus.game.VisibilityService;
import com.meteus.gui.GuiServices;
import com.meteus.listener.CombatListener;
import com.meteus.listener.ConnectionListener;
import com.meteus.listener.MenuListener;
import com.meteus.listener.ProtectionListener;
import com.meteus.listener.AdvancementLockListener;
import com.meteus.kit.Kit;
import com.meteus.kit.KitRegistry;
import com.meteus.ui.DisplayService;
import com.meteus.ui.HotbarItems;
import org.bukkit.Bukkit;
import org.bukkit.entity.Player;
import org.bukkit.plugin.PluginManager;
import org.bukkit.plugin.java.JavaPlugin;

import java.io.File;

public final class MeteusPlugin extends JavaPlugin {

    private static MeteusPlugin instance;

    public static MeteusPlugin getInstance() {
        return instance;
    }

    private Database database;
    private PlayerDataService dataService;
    private MatchHistoryService matchHistory;
    private com.meteus.rank.RankService rankService;
    private com.meteus.staff.MuteService muteService;
    private KitRegistry kitRegistry;
    private com.meteus.lobby.LobbyService lobbyService;
    private com.meteus.uhc.UHCService uhcService;
    private com.meteus.pot.POTService potService;
    private com.meteus.ranked.RankedService rankedService;
    private com.meteus.combat.CombatTagService combatTagService;
    private com.meteus.npc.NpcService npcService;
    private ArenaService arenaService;
    private FFAManager ffaManager;
    private DisplayService displayService;
    private GuiServices guiServices;
    private com.meteus.rule.RuleService ruleService;
    private com.meteus.motd.ImageMotdService imageMotdService;
    private com.meteus.leaderboard.LeaderboardService leaderboardService;
    private org.bukkit.scheduler.BukkitTask scoreboardTask;
    private com.meteus.game.CreeperKitTag creeperKitTag;

    private com.meteus.social.SocialServices socialServices;

    public Database database() { return database; }
    public PlayerDataService dataService() { return dataService; }
    public MatchHistoryService matchHistory() { return matchHistory; }
    public com.meteus.rank.RankService rankService() { return rankService; }
    public com.meteus.staff.MuteService muteService() { return muteService; }
    public KitRegistry kitRegistry() { return kitRegistry; }
    public com.meteus.lobby.LobbyService lobbyService() { return lobbyService; }
    public com.meteus.uhc.UHCService uhcService() { return uhcService; }
    public com.meteus.pot.POTService potService() { return potService; }
    public com.meteus.ranked.RankedService rankedService() { return rankedService; }
    public com.meteus.combat.CombatTagService combatTagService() { return combatTagService; }
    public com.meteus.npc.NpcService npcService() { return npcService; }
    public ArenaService arenaService() { return arenaService; }
    public FFAManager ffaManager() { return ffaManager; }
    public DisplayService displayService() { return displayService; }
    public GuiServices guiServices() { return guiServices; }
    public com.meteus.rule.RuleService ruleService() { return ruleService; }
    public com.meteus.motd.ImageMotdService imageMotdService() { return imageMotdService; }
    public com.meteus.leaderboard.LeaderboardService leaderboardService() { return leaderboardService; }
    public com.meteus.social.SocialServices socialServices() { return socialServices; }

    @Override
    public void onEnable() {
        instance = this;
        getDataFolder().mkdirs();
        saveDefaultConfig();
        if (!new File(getDataFolder(), "server-icon.png").exists()) {
            saveResource("server-icon.png", false);
        }
        if (!new File(getDataFolder(), "264x16.png").exists()) {
            saveResource("264x16.png", false);
        }
        if (!new File(getDataFolder(), "motd-textures.json").exists()) {
            saveResource("motd-textures.json", false);
        }


        FFAConfig config = new FFAConfig(getConfig());

        // Paper 1.21.11 단일 타겟: Bukkit Scoreboard 기반 DisplayService 사용 (NMS 불필요).

        database = new Database(getLogger());
        // METEUS: the PvP data is shared by every PvP instance of the network: PostgreSQL schema "pvp"
        // (the shared network schema is on the search path), with the core's database settings.
        kr.meteus.common.db.DatabaseConfig db = kr.meteus.core.MeteusCore.get().databaseConfig();
        // A login burst runs several queries per player (rank, friends, stats, rules, ranked) on async threads:
        // 4 connections ran out at ~10 joins per second (3 s waits, ranks not loaded). 12 per PvP server keeps
        // the network well under PostgreSQL's 200 (15 servers x 4 core + 3 x 12 + proxy 8).
        database.initPostgres(db.url(), db.user(), db.password(), "pvp", db.schema(), Math.max(12, db.poolSize()));

        dataService = new PlayerDataService(database, this);
        dataService.start();
        // 랭크/채팅 금지는 DB 기반이라 가장 먼저 준비한다(입장 첫 화면부터 표시되므로).
        rankService = new com.meteus.rank.RankService(this, database);
        rankService.init();
        muteService = new com.meteus.staff.MuteService(this, database);
        muteService.init();
        kitRegistry = new KitRegistry(this);
        kitRegistry.loadKits();

        matchHistory = new MatchHistoryService(database, kitRegistry);

        lobbyService = new com.meteus.lobby.LobbyService(this);
        lobbyService.init();

        combatTagService = new com.meteus.combat.CombatTagService(this, dataService);
        combatTagService.start();

        uhcService = new com.meteus.uhc.UHCService(this, kitRegistry, lobbyService);
        uhcService.init();

        potService = new com.meteus.pot.POTService(this, kitRegistry);
        potService.init();

        rankedService = new com.meteus.ranked.RankedService(this, database, kitRegistry);
        rankedService.init();

        arenaService = new ArenaService(this, config, kitRegistry);
        arenaService.init();

        displayService = new DisplayService(config);
        displayService.setRanks(rankService);
        rankService.setDisplays(displayService);
        VisibilityService visibility = new VisibilityService(this);
        HotbarItems hotbar = new HotbarItems(this, config);

        ffaManager = new FFAManager(this, config, kitRegistry, arenaService, dataService, displayService, visibility, hotbar);
        arenaService.setFfaManager(ffaManager);
        ffaManager.setMatchHistory(matchHistory);
        ffaManager.setRankedService(rankedService);
        rankedService.setFfaManager(ffaManager);
        ffaManager.startBackgroundTasks();
        guiServices = GuiServices.create(this, kitRegistry, ffaManager, dataService, matchHistory);
        ffaManager.setGui(guiServices);

        com.meteus.util.NmsUtil.applyPaperCombatSettings();

        npcService = new com.meteus.npc.NpcService(this, lobbyService, uhcService, rankedService, ffaManager, potService, arenaService);
        npcService.init();

        ruleService = new com.meteus.rule.RuleService(this, database);
        ruleService.init();

        leaderboardService = new com.meteus.leaderboard.LeaderboardService(this, database, lobbyService, rankedService);
        leaderboardService.init();

        imageMotdService = new com.meteus.motd.ImageMotdService(this);
        // METEUS - players see the proxy's server list entry, never this server's: no banner to load
        if (database.dialect() != com.meteus.data.Database.Dialect.POSTGRES) imageMotdService.reload();

        // --- 친구 / 파티 / 파티 배틀 ---
        // 배틀은 기존 격리 셀을 빌려 쓰므로 ArenaService.init() 이후에 만든다.
        com.meteus.social.SocialConfig socialConfig = new com.meteus.social.SocialConfig(getConfig());
        com.meteus.social.FriendService friendService =
                new com.meteus.social.FriendService(database, socialConfig);
        com.meteus.social.PartyService partyService =
                new com.meteus.social.PartyService(this, socialConfig, friendService);
        com.meteus.social.SocialChatService chatService =
                new com.meteus.social.SocialChatService(friendService, partyService);
        com.meteus.battle.PartyBattleService battleService =
                new com.meteus.battle.PartyBattleService(this, socialConfig, partyService, kitRegistry,
                        arenaService, ffaManager, lobbyService, dataService);
        com.meteus.social.SocialVisibility socialVisibility = new com.meteus.social.SocialVisibility(
                this, friendService, partyService, battleService, visibility);
        // 경기 중에는 서로 봐야 한다: 같은 게임 월드(아레나·UHC·POT 등 로비 밖)에 함께 있으면 숨기지 않는다.
        // 로비에서만 "없는 사람"처럼 동작하고, 실제 경기에서는 정상적으로 보인다.
        socialVisibility.setExtraExempt((a, b) -> {
            org.bukkit.World wa = a.getWorld();
            org.bukkit.World wb = b.getWorld();
            if (wa == null || wb == null || !wa.equals(wb)) return false;
            return lobbyService != null && lobbyService.lobbySpawn() != null
                    && !lobbyService.isLobbyWorld(wa);
        });
        socialServices = new com.meteus.social.SocialServices(this, friendService, partyService,
                chatService, battleService, kitRegistry, socialConfig, socialVisibility);
        // METEUS - parties from the proxy, friends/ranks/mutes in the network's tables, network menus
        com.meteus.platform.NetworkBridge.install(this, database, socialServices, rankService, muteService);
        com.meteus.platform.NetworkBridge.lobbyDecide(this, ffaManager, combatTagService, lobbyService);
        partyService.start();
        battleService.init();
        // 차단 관계 가시성 재조정: 파티/팀/경기 상태가 언제 바뀌든 1초 안에 자가 복구된다.
        getServer().getScheduler().runTaskTimer(this, () -> {
            try {
                socialVisibility.refreshAll();
            } catch (Throwable t) {
                getLogger().log(java.util.logging.Level.FINE, "[차단] 가시성 재조정 실패", t);
            }
        }, 40L, 20L);

        PluginManager pm = getServer().getPluginManager();
        pm.registerEvents(new ConnectionListener(this, ffaManager, dataService, lobbyService, rankedService, uhcService, potService, socialVisibility, rankService), this);
        pm.registerEvents(new AdvancementLockListener(), this);
        // 크리퍼 킷을 플레이하는 동안에만 Creper 의 킷 전용 자동 점화 태그를 유지한다.
        creeperKitTag = new com.meteus.game.CreeperKitTag(this, ffaManager, battleService);
        pm.registerEvents(creeperKitTag, this);
        creeperKitTag.start();
        CombatListener combatListener = new CombatListener(this, ffaManager, arenaService);
        combatListener.setPartyBattle(battleService);
        pm.registerEvents(combatListener, this);
        ProtectionListener protectionListener = new ProtectionListener(ffaManager, arenaService, hotbar);
        protectionListener.setPartyBattle(battleService);
        pm.registerEvents(protectionListener, this);
        pm.registerEvents(new com.meteus.listener.SocialListener(socialServices), this);
        pm.registerEvents(new com.meteus.rank.RankConnectionListener(rankService), this);
        // METEUS - on the network the core writes chat lines in this same style (rank tag, name, message)
        // and keeps the nickname; the plugin's renderer would replace the core's line.
        if (!com.meteus.platform.Network.active()) pm.registerEvents(new com.meteus.rank.RankChatListener(rankService), this);
        // 뮤트 집행 리스너는 SocialListener 보다 먼저 등록해 LOWEST 우선순위로 채팅을 선점한다.
        pm.registerEvents(new com.meteus.staff.StaffChatListener(this, muteService), this);
        pm.registerEvents(battleService, this);
        pm.registerEvents(new MenuListener(guiServices, ffaManager, hotbar), this);
        pm.registerEvents(new com.meteus.listener.ChatPromptListener(this), this);
        com.meteus.listener.CommandBlockListener.setFriends(friendService);
        pm.registerEvents(new com.meteus.listener.CommandBlockListener(), this);
        if (!com.meteus.platform.Network.active()) pm.registerEvents(new com.meteus.listener.PingListener(this, config, imageMotdService), this); // METEUS - the proxy answers pings
        pm.registerEvents(new com.meteus.listener.LobbyListener(lobbyService, uhcService, potService, rankedService, ffaManager, combatTagService), this);
        pm.registerEvents(new com.meteus.listener.UhcPotCombatListener(uhcService, potService, combatTagService, dataService), this);
        pm.registerEvents(new com.meteus.uhc.UHCProtectionListener(uhcService), this);
        pm.registerEvents(new com.meteus.uhc.UHCRollbackListener(uhcService, uhcService.rollbackService()), this);
        pm.registerEvents(potService, this);
        pm.registerEvents(new com.meteus.npc.NpcListener(npcService), this);
        pm.registerEvents(new com.meteus.rule.RuleListener(this, ruleService), this);
        pm.registerEvents(new com.meteus.leaderboard.LeaderboardListener(leaderboardService), this);

        // 기본 월드/네더/엔드까지 포함해 이미 로드된 모든 월드의 발전 과제 알림을 끈다.
        AdvancementLockListener.silenceAll();

        FFACommands.register(this, guiServices, ffaManager, kitRegistry, arenaService, lobbyService, uhcService, potService, rankedService, combatTagService, npcService);
        com.meteus.command.SocialCommands.register(this, socialServices);
        com.meteus.rule.RuleCommands.register(this, ruleService);
        com.meteus.rank.RankCommand.register(this, rankService);
        com.meteus.staff.StaffCommand.register(this, muteService, rankService);

        getLifecycleManager().registerEventHandler(io.papermc.paper.plugin.lifecycle.event.types.LifecycleEvents.COMMANDS, event -> {
            event.registrar().register("imagemotd", "ImageMOTD 배너 관리", java.util.List.of("imgmotd", "pngmotd"), new com.meteus.motd.ImageMotdCommand(imageMotdService));
        });


        // 1초(20틱)마다 전원 스코어보드를 3단계 비동기 파이프라인으로 초고속 갱신 (메인 스레드 점유율 92% 절감)
        scoreboardTask = Bukkit.getScheduler().runTaskTimer(this, () -> {
            displayService.scheduleAsyncSidebarUpdate(this);
        }, 20L, 20L);

        for (Player player : Bukkit.getOnlinePlayers()) {
            dataService.load(player.getUniqueId(), player.getName())
                .thenAccept(stats -> {
                    Bukkit.getScheduler().runTask(this, () -> {
                        if (player.isOnline()) {
                            rankedService.load(player.getUniqueId());
                            if (socialServices != null) {
                                // 친구 관계 로드는 DB 4회 조회다. 리로드로 이미 접속 중인 인원이
                                // 많을 때 메인 스레드가 멈추지 않도록 비동기로 읽는다.
                                final java.util.UUID socialId = player.getUniqueId();
                                final String socialName = player.getName();
                                Bukkit.getScheduler().runTaskAsynchronously(this, () -> {
                                    try {
                                        socialServices.friends().load(socialId, socialName);
                                    } catch (Throwable t) {
                                        getLogger().log(java.util.logging.Level.WARNING,
                                                "[Social] 리로드 중 친구 데이터 로드 실패: " + socialName, t);
                                    }
                                });
                            }
                            boolean hasLobby = lobbyService != null && lobbyService.lobbySpawn() != null;
                            if (hasLobby) {
                                lobbyService.teleportToLobby(player);
                            }
                            try {
                                ffaManager.onJoin(player, !hasLobby);
                            } catch (Throwable t) {
                                getLogger().log(java.util.logging.Level.WARNING,
                                        "[Meteus] " + player.getName() + " 재입장 처리 실패", t);
                            }
                        }
                    });
                })
                .exceptionally(ex -> {
                    getLogger().warning("[Meteus] Failed to load data for " + player.getName() + " on startup/reload: " + ex.getMessage());
                    Bukkit.getScheduler().runTask(this, () -> {
                        if (player.isOnline()) {
                            if (lobbyService != null && lobbyService.lobbySpawn() != null) {
                                lobbyService.teleportToLobby(player);
                                ffaManager.onJoin(player, false);
                            } else {
                                ffaManager.onJoin(player);
                            }
                        }
                    });
                    return null;
                });
        }

        getLogger().info(config.serverName() + " FFA & Lobby/UHC/POT/RANKED enabled (Paper 1.21.11).");
    }

    @Override
    public void onDisable() {
        for (org.bukkit.entity.Player player : org.bukkit.Bukkit.getOnlinePlayers()) {
            com.meteus.gui.KitEditorMenu.finishOnQuit(player);
        }
        if (scoreboardTask != null && !scoreboardTask.isCancelled()) scoreboardTask.cancel();
        com.meteus.platform.NetworkBridge.uninstall(); // METEUS
        if (creeperKitTag != null) {
            creeperKitTag.shutdown();
            creeperKitTag = null;
        }
        // 배틀이 셀을 반납해야 하므로 아레나 종료보다 먼저 정리한다.
        if (socialServices != null) {
            if (socialServices.battle() != null) socialServices.battle().shutdown();
            if (socialServices.parties() != null) socialServices.parties().shutdown();
            socialServices = null;
        }
        if (displayService != null) displayService.shutdown();
        if (leaderboardService != null) leaderboardService.shutdown();
        if (ruleService != null) ruleService.shutdown();
        if (npcService != null) npcService.shutdown();
        if (ffaManager != null) ffaManager.shutdown();
        if (arenaService != null) arenaService.shutdown();
        if (uhcService != null) uhcService.shutdown();
        if (combatTagService != null) combatTagService.shutdown();
        if (rankedService != null) rankedService.shutdown();
        if (matchHistory != null) matchHistory.shutdown();
        if (muteService != null) muteService.shutdown();
        if (rankService != null) rankService.shutdown();
        if (dataService != null) dataService.shutdown();
        // 로비 스폰 주변 force-load 해제(다른 서비스들이 월드를 쓰지 않게 된 뒤에 정리).
        if (lobbyService != null) lobbyService.shutdown();
        if (database != null) database.close();
        instance = null;
    }

    @Override
    public org.bukkit.generator.ChunkGenerator getDefaultWorldGenerator(String worldName, String id) {
        // 전용 아레나 월드(worldName == arena.world-name)에만 보이드 생성기를 적용.
        // 다른 월드(오버월드 등)에까지 적용되면 초회 생성 시 지형이 통째로 보이드가 되므로 반드시 분기.
        String wanted = "meteus_ffa";
        try {
            if (getConfig() != null) {
                String cfg = getConfig().getString("arena.world-name", wanted);
                if (cfg != null && !cfg.isEmpty()) wanted = cfg;
            }
        } catch (Throwable ignored) {}
        if (worldName != null && worldName.equalsIgnoreCase(wanted)) {
            int floorY = 1;
            int radius = 75;
            try {
                if (getConfig() != null) {
                    floorY = getConfig().getInt("arena.surface-y", 1);
                    radius = getConfig().getInt("arena.platform-radius", 75);
                }
            } catch (Throwable ignored) {}
            return new com.meteus.arena.VoidArenaGenerator(floorY, radius);
        }
        return null;
    }

    @Override
    public org.bukkit.generator.BiomeProvider getDefaultBiomeProvider(String worldName, String id) {
        String wanted = "meteus_ffa";
        try {
            if (getConfig() != null) {
                String cfg = getConfig().getString("arena.world-name", wanted);
                if (cfg != null && !cfg.isEmpty()) wanted = cfg;
            }
        } catch (Throwable ignored) {}
        if (worldName != null && worldName.equalsIgnoreCase(wanted)) {
            return new com.meteus.arena.SingleBiomeProvider(org.bukkit.block.Biome.PLAINS);
        }
        return null;
    }
}
