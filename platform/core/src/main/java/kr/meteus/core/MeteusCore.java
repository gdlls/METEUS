package kr.meteus.core;

import io.papermc.paper.plugin.lifecycle.event.types.LifecycleEvents;
import java.nio.file.Path;
import java.util.concurrent.CompletableFuture;
import java.util.function.Supplier;
import kr.meteus.common.Meteus;
import kr.meteus.common.data.PlayerRepository;
import kr.meteus.common.data.PunishmentRepository;
import kr.meteus.common.data.SocialRepository;
import kr.meteus.common.db.Database;
import kr.meteus.common.db.Migrator;
import kr.meteus.common.text.Messages;
import kr.meteus.core.chat.ChatService;
import kr.meteus.core.command.SettingsCommand;
import kr.meteus.core.display.NameTags;
import kr.meteus.core.display.Sidebars;
import kr.meteus.core.display.TabList;
import kr.meteus.core.display.Toasts;
import kr.meteus.core.net.BackendLink;
import kr.meteus.core.net.Network;
import kr.meteus.core.profile.Profiles;
import kr.meteus.core.profile.RankPermissions;
import kr.meteus.core.ui.Menus;
import org.bukkit.Bukkit;
import org.bukkit.plugin.java.JavaPlugin;

/**
 * The shared systems every METEUS server runs: profiles and ranks from PostgreSQL, the control link
 * to the proxy, chat, the tab list, name tags, the sidebar, toasts and the menu frameworks (Dialog and
 * deny-by-default chest menus). Game modules reach them through {@link #get()}.
 */
public final class MeteusCore extends JavaPlugin {
    private static volatile MeteusCore instance;

    private Messages text;
    private Database database;
    private kr.meteus.common.db.DatabaseConfig databaseConfig;
    private PlayerRepository players;
    private PunishmentRepository punishments;
    private SocialRepository social;
    private kr.meteus.common.data.StatsRepository stats;
    private kr.meteus.common.data.Wallets wallets;
    private kr.meteus.core.stats.MatchRecorder matches;
    private Profiles profiles;
    private Network network;
    private BackendLink link;
    private Sidebars sidebars;
    private NameTags nameTags;
    private TabList tabList;
    private Toasts toasts;
    private Menus menus;
    private kr.meteus.core.net.PartyView parties;
    private kr.meteus.core.ui.PartyMenu partyMenu;
    private final java.util.Map<String, java.util.function.Consumer<org.bukkit.entity.Player>> screens = new java.util.concurrent.ConcurrentHashMap<>();
    private kr.meteus.core.world.Worlds worlds;
    private kr.meteus.core.world.Npcs npcs;
    private kr.meteus.core.world.Holograms holograms;
    private kr.meteus.core.cosmetic.Cosmetics cosmetics;
    private kr.meteus.core.stats.Leaderboards leaderboards;
    private kr.meteus.core.parkour.Parkours parkours;
    private kr.meteus.core.anticheat.Anticheat anticheat;
    private kr.meteus.core.quest.Quests quests;
    private ChatService chat;

    /** The running core (modules load after it, so this is set whenever they run). */
    public static MeteusCore get() {
        MeteusCore core = instance;
        if (core == null) throw new IllegalStateException("MeteusCore is not enabled");
        return core;
    }

    @Override
    public void onEnable() {
        Path serverFolder = Path.of("").toAbsolutePath();
        CoreConfig config;
        try {
            config = CoreConfig.load(serverFolder);
            text = Messages.load(getClassLoader(), getLogger()::warning, "meteus/lang/ko.properties", "meteus/lang/core.properties");
            databaseConfig = config.database();
            database = Database.open(config.database(), "meteus-" + Meteus.instance());
            var migrations = Migrator.bundled();
            var applied = database.blocking(c -> Migrator.migrate(c, config.database().schema(), migrations));
            if (!applied.isEmpty()) getLogger().info("Database migrated: " + applied);
        } catch (Exception e) {
            // Without its database and messages no Meteus server can run: stop instead of half-working.
            getLogger().severe("MeteusCore cannot start: " + e);
            Bukkit.shutdown();
            return;
        }
        players = new PlayerRepository(database);
        punishments = new PunishmentRepository(database);
        social = new SocialRepository(database);
        stats = new kr.meteus.common.data.StatsRepository(database);
        wallets = new kr.meteus.common.data.Wallets(database);
        matches = new kr.meteus.core.stats.MatchRecorder(this, stats);

        profiles = new Profiles(this, players, punishments, social);
        network = new Network();
        toasts = new Toasts(this);
        sidebars = new Sidebars(this);
        nameTags = new NameTags(this);
        tabList = new TabList(this);
        menus = new Menus(this);
        parties = new kr.meteus.core.net.PartyView();
        partyMenu = new kr.meteus.core.ui.PartyMenu(this);
        screens.put("party", partyMenu::open);
        // /friend without arguments: the network's friend menu (the PvP server registers its plugin's).
        kr.meteus.core.ui.FriendMenu friendMenu = new kr.meteus.core.ui.FriendMenu(this);
        screens.put("friends", friendMenu::open);
        worlds = new kr.meteus.core.world.Worlds(this);
        npcs = new kr.meteus.core.world.Npcs(this);
        holograms = new kr.meteus.core.world.Holograms(this);
        try {
            cosmetics = new kr.meteus.core.cosmetic.Cosmetics(this, new kr.meteus.common.data.CosmeticRepository(database));
            var parkourRepository = new kr.meteus.common.data.ParkourRepository(database);
            leaderboards = new kr.meteus.core.stats.Leaderboards(this, parkourRepository);
            parkours = new kr.meteus.core.parkour.Parkours(this, parkourRepository);
            quests = new kr.meteus.core.quest.Quests(this, new kr.meteus.common.data.QuestRepository(database));
        } catch (Exception e) {
            getLogger().severe("MeteusCore cannot read its content (cosmetics, leaderboards, parkour, quests): " + e);
            Bukkit.shutdown();
            return;
        }
        anticheat = new kr.meteus.core.anticheat.Anticheat(this);
        var pm = getServer().getPluginManager();
        pm.registerEvents(anticheat, this);
        pm.registerEvents(cosmetics, this);
        pm.registerEvents(parkours, this);
        pm.registerEvents(parkours.endless(), this);
        pm.registerEvents(quests, this);
        pm.registerEvents(profiles, this);
        pm.registerEvents(new RankPermissions(this), this);
        chat = new ChatService(this);
        pm.registerEvents(chat, this);
        pm.registerEvents(sidebars, this);
        pm.registerEvents(nameTags, this);
        pm.registerEvents(tabList, this);
        pm.registerEvents(menus, this);
        pm.registerEvents(npcs, this);
        pm.registerEvents(holograms, this);
        var ownership = new kr.meteus.core.command.CommandOwnership(this);
        pm.registerEvents(ownership, this);

        SettingsCommand settings = new SettingsCommand(this);
        getLifecycleManager().registerEventHandler(LifecycleEvents.COMMANDS, event -> {
            settings.register(event.registrar());
            parkours.register(event.registrar());
            ownership.register(event.registrar());
        });

        instance = this;
        link = new BackendLink(this, config);
        pm.registerEvents(link, this);
        getLogger().info("MeteusCore enabled for role " + Meteus.role() + " (" + Meteus.instance() + ")");
    }

    @Override
    public void onDisable() {
        if (parkours != null) parkours.endless().endAll();
        if (quests != null) quests.close();
        if (matches != null) matches.drain();
        if (npcs != null) npcs.removeAll();
        if (holograms != null) holograms.removeAll();
        if (link != null) link.close();
        if (database != null) database.close();
        instance = null;
    }

    // ---- accessors for modules -----------------------------------------------------------------

    public Messages text() { return text; }

    public Database database() { return database; }

    public PlayerRepository players() { return players; }

    public PunishmentRepository punishments() { return punishments; }

    public SocialRepository social() { return social; }

    public kr.meteus.common.data.StatsRepository stats() { return stats; }

    public kr.meteus.common.data.Wallets wallets() { return wallets; }

    public kr.meteus.core.stats.MatchRecorder matches() { return matches; }

    public Profiles profiles() { return profiles; }

    public Network network() { return network; }

    public BackendLink link() { return link; }

    public Sidebars sidebars() { return sidebars; }

    public NameTags nameTags() { return nameTags; }

    public TabList tabList() { return tabList; }

    public Toasts toasts() { return toasts; }

    public Menus menus() { return menus; }

    public kr.meteus.core.net.PartyView parties() { return parties; }

    public kr.meteus.core.ui.PartyMenu partyMenu() { return partyMenu; }

    /** Registers a screen the proxy may ask this server to open (modules add their own). */
    public void screen(String name, java.util.function.Consumer<org.bukkit.entity.Player> open) {
        screens.put(name, open);
    }

    public void openScreen(org.bukkit.entity.Player player, String name) {
        var open = screens.get(name);
        if (open != null) open.accept(player);
    }

    public kr.meteus.core.world.Worlds worlds() { return worlds; }

    public kr.meteus.core.world.Npcs npcs() { return npcs; }

    public kr.meteus.core.world.Holograms holograms() { return holograms; }

    public kr.meteus.core.cosmetic.Cosmetics cosmetics() { return cosmetics; }

    public kr.meteus.core.stats.Leaderboards leaderboards() { return leaderboards; }

    public kr.meteus.core.parkour.Parkours parkours() { return parkours; }

    /** The network database settings (modules that keep their own tables open their own pool with them). */
    public kr.meteus.common.db.DatabaseConfig databaseConfig() { return databaseConfig; }

    private final java.util.List<java.util.function.Consumer<org.bukkit.entity.Player>> gameLeaveHooks = new java.util.concurrent.CopyOnWriteArrayList<>();

    public void registerGameLeaveHook(java.util.function.Consumer<org.bukkit.entity.Player> hook) {
        gameLeaveHooks.add(hook);
    }

    /** Cleans up active parkour runs and invokes registered game-leave hooks for other modules. */
    public void leaveActiveGames(org.bukkit.entity.Player player) {
        if (parkours != null) {
            parkours.leave(player);
        }
        for (var hook : gameLeaveHooks) {
            try {
                hook.accept(player);
            } catch (Throwable t) {
                getLogger().log(java.util.logging.Level.WARNING, "Error running game leave hook for " + player.getName(), t);
            }
        }
    }

    public kr.meteus.core.anticheat.Anticheat anticheat() { return anticheat; }

    public kr.meteus.core.quest.Quests quests() { return quests; }

    public ChatService chat() { return chat; }

    /**
     * Messages for a module: the shared bundle (from the core jar) plus the module's own
     * {@code meteus/lang/<bundle>.properties} (from the module's jar).
     */
    public Messages moduleText(JavaPlugin module, String bundle) throws java.io.IOException {
        return Messages.load(module.getLogger()::warning, new Messages.Bundle(getClassLoader(), "meteus/lang/ko.properties"),
            new Messages.Bundle(module.getClass().getClassLoader(), "meteus/lang/" + bundle + ".properties"));
    }

    /** Runs {@code work} on the main thread (now if already there) and completes with its result. */
    public <T> CompletableFuture<T> onMain(Supplier<T> work) {
        if (Bukkit.isPrimaryThread()) return CompletableFuture.completedFuture(work.get());
        CompletableFuture<T> future = new CompletableFuture<>();
        Bukkit.getScheduler().runTask(this, () -> {
            try {
                future.complete(work.get());
            } catch (Throwable t) {
                future.completeExceptionally(t);
            }
        });
        return future;
    }
}
