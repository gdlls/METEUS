/*
 * BedWars1058 - A bed wars mini-game.
 * Copyright (C) 2021 Andrei Dascălu
 *
 * This program is free software: you can redistribute it and/or modify
 * it under the terms of the GNU General Public License as published by
 * the Free Software Foundation, either version 3 of the License, or
 * (at your option) any later version.
 *
 * This program is distributed in the hope that it will be useful,
 * but WITHOUT ANY WARRANTY; without even the implied warranty of
 * MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
 * GNU General Public License for more details.
 *
 * You should have received a copy of the GNU General Public License
 * along with this program.  If not, see <https://www.gnu.org/licenses/>.
 *
 * Contact e-mail: andrew.dascalu@gmail.com
 */

package com.andrei1058.bedwars;

import com.andrei1058.bedwars.api.arena.IArena;
import com.andrei1058.bedwars.api.configuration.ConfigManager;
import com.andrei1058.bedwars.api.configuration.ConfigPath;
import com.andrei1058.bedwars.api.language.Language;
import com.andrei1058.bedwars.api.levels.Level;
import com.andrei1058.bedwars.api.party.Party;
import com.andrei1058.bedwars.api.server.RestoreAdapter;
import com.andrei1058.bedwars.api.server.ServerType;
import com.andrei1058.bedwars.api.server.VersionSupport;
import com.andrei1058.bedwars.arena.Arena;
import com.andrei1058.bedwars.arena.ArenaManager;
import com.andrei1058.bedwars.arena.VoidChunkGenerator;
import com.andrei1058.bedwars.arena.despawnables.TargetListener;
import com.andrei1058.bedwars.arena.feature.SpoilPlayerTNTFeature;
import com.andrei1058.bedwars.arena.spectator.SpectatorListeners;
import com.andrei1058.bedwars.arena.stats.DefaultStatsHandler;
import com.andrei1058.bedwars.arena.tasks.OneTick;
import com.andrei1058.bedwars.arena.tasks.Refresh;
import com.andrei1058.bedwars.arena.upgrades.BaseListener;
import com.andrei1058.bedwars.arena.upgrades.HealPoolListner;
import com.andrei1058.bedwars.commands.bedwars.MainCommand;
import com.andrei1058.bedwars.commands.leave.LeaveCommand;
import com.andrei1058.bedwars.commands.rejoin.RejoinCommand;
import com.andrei1058.bedwars.commands.shout.ShoutCommand;
import com.andrei1058.bedwars.configuration.*;
import com.andrei1058.bedwars.database.Database;
import com.andrei1058.bedwars.halloween.HalloweenSpecial;
import com.andrei1058.bedwars.language.*;
import com.andrei1058.bedwars.levels.internal.InternalLevel;
import com.andrei1058.bedwars.levels.internal.LevelListeners;
import com.andrei1058.bedwars.listeners.*;
import com.andrei1058.bedwars.listeners.blockstatus.BlockStatusListener;
import com.andrei1058.bedwars.listeners.chat.ChatAFK;
import com.andrei1058.bedwars.listeners.chat.ChatFormatting;
import com.andrei1058.bedwars.listeners.joinhandler.*;
import com.andrei1058.bedwars.money.internal.MoneyListeners;
import com.andrei1058.bedwars.shop.ShopManager;
import com.andrei1058.bedwars.stats.StatsManager;
import com.andrei1058.bedwars.support.party.NoParty;
import com.andrei1058.bedwars.support.vault.Chat;
import com.andrei1058.bedwars.support.vault.Economy;
import com.andrei1058.bedwars.meteus.*;
import com.andrei1058.bedwars.sidebar.SidebarService;
import org.bukkit.Bukkit;
import org.bukkit.Location;
import org.bukkit.World;
import org.bukkit.WorldCreator;
import org.bukkit.entity.Entity;
import org.bukkit.entity.Monster;
import org.bukkit.entity.Player;
import org.bukkit.event.Listener;
import org.bukkit.event.player.PlayerJoinEvent;
import org.bukkit.event.player.PlayerQuitEvent;
import org.bukkit.generator.ChunkGenerator;
import org.bukkit.plugin.Plugin;
import org.bukkit.plugin.PluginDescriptionFile;
import org.bukkit.plugin.RegisteredServiceProvider;
import org.bukkit.plugin.ServicePriority;
import org.bukkit.plugin.java.JavaPlugin;

import java.io.File;
import java.lang.reflect.Constructor;
import java.lang.reflect.InvocationTargetException;
import java.util.*;

@SuppressWarnings({"WeakerAccess", "CallToPrintStackTrace"})
public class BedWars extends JavaPlugin {

    private static ServerType serverType = ServerType.MULTIARENA;
    public static boolean debug = true, autoscale = false;
    public static String mainCmd = "bw", link = "https://www.spigotmc.org/resources/50942/";
    public static ConfigManager signs, generators;
    public static MainConfig config;
    public static ShopManager shop;
    public static StatsManager statsManager;
    public static BedWars plugin;
    public static VersionSupport nms;

    public static boolean isPaper = false;

    private static Party party = new NoParty();
    private static Chat chat = new MeteusChat();
    protected static Level level;
    private static Economy economy = new MeteusEconomy();
    /** METEUS: one server version (1.21.11); the version bridge is the recovered CraftServer one. */
    private static final String version = "CraftServer";
    private static String lobbyWorld = "";
    private static boolean shuttingDown = false;

    public static ArenaManager arenaManager = new ArenaManager();

    //remote database
    private static Database remoteDatabase;

    private static com.andrei1058.bedwars.api.BedWars api;

    @Override
    public void onLoad() {
        isPaper = true;
        plugin = this;
        api = new API();
        Bukkit.getServicesManager().register(com.andrei1058.bedwars.api.BedWars.class, api, this, ServicePriority.Highest);
        // METEUS: one Minecraft version, one bridge (recovered from the 25.9 build for 1.21.11).
        nms = new com.andrei1058.bedwars.support.version.CraftServer.CraftServer(this, version);
        // One language: BedWars' English file carries the network's Korean text (content/bedwars).
        new English();
        config = new MainConfig(this, "config");
        generators = new GeneratorsConfig(this, "generators", this.getDataFolder().getPath());
        if (getServerType() != ServerType.BUNGEE) {
            signs = new SignsConfig(this, "signs", this.getDataFolder().getPath());
        }
    }

    @Override
    public void onEnable() {
        try {
            Meteus.init(this);
        } catch (java.io.IOException e) {
            getLogger().severe("MeteusBedWars cannot read its messages: " + e);
            Bukkit.shutdown();
            return;
        }
        nms.registerVersionListeners();
        // METEUS: arenas are clones of the map templates in content/maps.
        api.setRestoreAdapter(new MeteusRestoreAdapter(this));

        nms.registerCommand(mainCmd, new MainCommand(mainCmd));
        // METEUS: BedWars Quests & Challenges screen (the Quests addon's /bw quests and lobby NPC).
        getLifecycleManager().registerEventHandler(io.papermc.paper.plugin.lifecycle.event.types.LifecycleEvents.COMMANDS, event ->
            event.registrar().register(io.papermc.paper.command.brigadier.Commands.literal("quests")
                .requires(s -> s.getExecutor() instanceof Player)
                .executes(ctx -> {
                    kr.meteus.core.MeteusCore.get().quests().open((Player) ctx.getSource().getExecutor(), "bedwars");
                    return com.mojang.brigadier.Command.SINGLE_SUCCESS;
                }).build(), "배드워즈 퀘스트 & 도전", java.util.List.of("퀘스트")));
        this.registerDelayedCommands();

        var out = plugin.getLogger();

        // METEUS: the BedWars lobby (original pack's bwlobby) is a read-only shared world.
        if (getServerType() == ServerType.MULTIARENA && !config.getLobbyWorldName().isEmpty()) {
            World lobby = kr.meteus.core.MeteusCore.get().worlds().loadStatic(config.getLobbyWorldName(), kr.meteus.core.world.Worlds.Use.LOBBY);
            if (config.getYml().getBoolean("meteus-lobby-at-world-spawn")) {
                config.saveConfigLoc("lobbyLoc", lobby.getSpawnLocation());
            } else {
                Location l = config.getConfigLoc("lobbyLoc");
                if (l != null) lobby.setSpawnLocation(l);
            }
        } else if (config.getLobbyWorldName().isEmpty()) {
            out.warning("Lobby location is not set!");
        }

        registerEvents(
                new EnderPearlLanded(), new QuitAndTeleportListener(), new BreakPlace(), new DamageDeathMove(),
                new Inventory(), new Interact(), new RefreshGUI(), new HungerWeatherSpawn(), new CmdProcess(),
                new FireballListener(), new EggBridge(), new SpectatorListeners(), new BaseListener(),
                new TargetListener(), new LangListener(), new Warnings(this), new ChatAFK(),
                new GameEndListener(), new DefaultStatsHandler()
        );
        if (config.getBoolean(ConfigPath.GENERAL_CONFIGURATION_HEAL_POOL_ENABLE)) {
            registerEvents(new HealPoolListner());
        }
        registerEvents(new BlockStatusListener());
        registerEvents(getServerType() == ServerType.MULTIARENA ? new JoinListenerMultiArena() : new JoinListenerShared());
        registerEvents(new WorldLoadListener(), new JoinHandlerCommon(), new ChunkLoad(), new InvisibilityPotionListener());
        registerEvents(new MoneyListeners(), new MeteusMatches(), new MeteusPermissions(this), new MeteusArrival(), new MeteusQuests(), new MeteusAddons(this));
        MeteusRestoreAdapter.TEAMS = new MeteusTeamSelector(this);
        registerEvents(MeteusRestoreAdapter.TEAMS, new MeteusCompass(this));

        loadArenasAndSigns();
        statsManager = new StatsManager();

        // METEUS: parties are the proxy's (read only here).
        party = config.getYml().getBoolean(ConfigPath.GENERAL_CONFIGURATION_ALLOW_PARTIES) ? new MeteusParty() : new NoParty();

        setLevelAdapter(new InternalLevel());

        Bukkit.getScheduler().runTaskTimer(this, new Refresh(), 20L, 20L);
        if (config.getBoolean(ConfigPath.GENERAL_CONFIGURATION_PERFORMANCE_ROTATE_GEN)) {
            Bukkit.getScheduler().runTaskTimer(this, new OneTick(), 120, 1);
        }
        nms.registerEntities();

        // METEUS: player data in the network's PostgreSQL (stat counters, quick buy, levels).
        remoteDatabase = new MeteusDatabase();
        remoteDatabase.init();

        Language.setupCustomStatsMessages();

        if (config.getBoolean(ConfigPath.GENERAL_CHAT_FORMATTING)) {
            registerEvents(new ChatFormatting());
        }

        nms.registerTntWhitelist(
                (float) config.getDouble(ConfigPath.GENERAL_TNT_PROTECTION_END_STONE_BLAST),
                (float) config.getDouble(ConfigPath.GENERAL_TNT_PROTECTION_GLASS_BLAST)
        );

        Sounds.init();
        shop = new ShopManager();
        for (Language l : Language.getLanguages()) {
            l.setupUnSetCategories();
            Language.addDefaultMessagesCommandItems(l);
        }
        LevelsConfig.init();
        MoneyConfig.init();
        com.andrei1058.bedwars.upgrades.UpgradesManager.init();
        SidebarService.init(this);
        kr.meteus.core.MeteusCore.get().leaderboards().home("bedwars");
        new MeteusLobby(this).start();
        // METEUS: /rejoin belongs to the proxy; on this server it opens this (no permission needed: D19).
        kr.meteus.core.MeteusCore.get().screen("rejoin", RejoinCommand::rejoin);
        HalloweenSpecial.init();
        SpoilPlayerTNTFeature.init();
        out.info("BedWars ready: " + Arena.getArenas().size() + " arenas loading, server type " + getServerType());
    }

    private void registerDelayedCommands() {
        if (!nms.isBukkitCommandRegistered("shout")) {
            nms.registerCommand("shout", new ShoutCommand("shout"));
        }
        if (!(nms.isBukkitCommandRegistered("leave") && getServerType() == ServerType.BUNGEE)) {
            nms.registerCommand("leave", new LeaveCommand("leave"));
        }
    }

    public void onDisable() {
        shuttingDown = true;
        for (IArena a : new LinkedList<>(Arena.getArenas())) {
            try {
                a.disable();
            } catch (Exception ex) {
                ex.printStackTrace();
            }
        }

    }

    private void loadArenasAndSigns() {

        api.getRestoreAdapter().convertWorlds();

        File dir = new File(plugin.getDataFolder(), "/Arenas");
        if (dir.exists()) {
            List<File> files = new ArrayList<>();
            File[] fls = dir.listFiles();
            if (fls == null) {
                getLogger().warning("Could not list arena configuration directory: " + dir);
                return;
            }
            for (File fl : fls) {
                if (fl.isFile()) {
                    if (fl.getName().endsWith(".yml")) {
                        files.add(fl);
                    }
                }
            }

            if (serverType == ServerType.BUNGEE && !autoscale) {
                if (files.isEmpty()) {
                    this.getLogger().log(java.util.logging.Level.WARNING, "Could not find any arena!");
                    return;
                }
                Random r = new Random();
                int x = r.nextInt(files.size());
                String name = files.get(x).getName().replace(".yml", "");
                new Arena(name, null);
            } else {
                for (File file : files) {
                    new Arena(file.getName().replace(".yml", ""), null);
                }
            }
        }
    }

    public static void registerEvents(Listener... listeners) {
        Arrays.stream(listeners).forEach(l -> plugin.getServer().getPluginManager().registerEvents(l, plugin));
    }

    public static void setDebug(boolean value) {
        debug = value;
    }

    public static void setServerType(ServerType serverType) {
        BedWars.serverType = serverType;
        if (serverType == ServerType.BUNGEE) autoscale = true;
    }

    public static void setAutoscale(boolean autoscale) {
        BedWars.autoscale = autoscale;
    }

    public static void debug(String message) {
        if (debug) {
            plugin.getLogger().info("DEBUG: " + message);
        }
    }

    public static String getForCurrentVersion(String v18, String v12, String v13) {
        switch (getServerVersion()) {
            case "v1_8_R3":
                return v18;
            case "v1_12_R1":
                return v12;
        }
        return v13;
    }

    public static ServerType getServerType() {
        return serverType;
    }

    public static Party getParty() {
        return party;
    }

    public static Chat getChatSupport() {
        return chat;
    }

    /**
     * Get current levels manager.
     */
    public static Level getLevelSupport() {
        return level;
    }

    /**
     * Set the levels manager.
     * You can use this to add your own levels manager just implement
     * the Level interface so the plugin will be able to display
     * the level internally.
     */

    public static void setLevelAdapter(Level levelsManager) {
        if (levelsManager instanceof InternalLevel) {
            if (LevelListeners.instance == null) {
                Bukkit.getPluginManager().registerEvents(new LevelListeners(), BedWars.plugin);
            }
        } else {
            if (LevelListeners.instance != null) {
                PlayerJoinEvent.getHandlerList().unregister(LevelListeners.instance);
                PlayerQuitEvent.getHandlerList().unregister(LevelListeners.instance);
                LevelListeners.instance = null;
            }
        }
        level = levelsManager;
    }

    public static Economy getEconomy() {
        return economy;
    }

    public static ConfigManager getGeneratorsCfg() {
        return generators;
    }

    public static void setLobbyWorld(String lobbyWorld) {
        BedWars.lobbyWorld = lobbyWorld;
    }

    /**
     * Get the server version
     * Ex: v1_8_R3
     *
     * @since v0.6.5beta
     */
    public static String getServerVersion() {
        return version;
    }

    public static String getLobbyWorld() {
        return lobbyWorld;
    }

    /**
     * Get remote database.
     */
    public static Database getRemoteDatabase() {
        return remoteDatabase;
    }

    public static StatsManager getStatsManager() {
        return statsManager;
    }

    public static com.andrei1058.bedwars.api.BedWars getAPI() {
        return api;
    }

    public static boolean isShuttingDown() {
        return shuttingDown;
    }

    public static void setParty(Party party) {
        BedWars.party = party;
    }

    @Override
    public ChunkGenerator getDefaultWorldGenerator(String worldName, String id) {
        return new VoidChunkGenerator();
    }
}
