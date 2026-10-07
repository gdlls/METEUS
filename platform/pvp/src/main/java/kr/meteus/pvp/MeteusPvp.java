package kr.meteus.pvp;

import com.google.gson.Gson;
import io.papermc.paper.plugin.lifecycle.event.types.LifecycleEvents;
import java.io.Reader;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import kr.meteus.common.data.KitRepository;
import kr.meteus.common.text.Messages;
import kr.meteus.core.MeteusCore;
import kr.meteus.core.world.Worlds;
import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.minimessage.tag.resolver.TagResolver;
import org.bukkit.Bukkit;
import org.bukkit.Location;
import org.bukkit.World;
import org.bukkit.plugin.java.JavaPlugin;

/**
 * The PvP server (MeteusFolia, on the shared systems): hub, FFA with hit-to-fight challenges,
 * ranked queues per kit, friendly duel invites with N-win rounds, procedural arenas cloned per fight.
 */
public final class MeteusPvp extends JavaPlugin {
    /** content/pvp/pvp.json */
    record Config(String hubWorld, Point hubSpawn, String ffaWorld, Point ffaSpawn, double voidY, int combatTagSeconds) {
        record Point(double x, double y, double z, float yaw, float pitch) {
            Location at(World world) {
                return new Location(world, x, y, z, yaw, pitch);
            }
        }
    }

    private static volatile MeteusPvp instance;

    private MeteusCore core;
    private Messages text;
    private Config config;
    private KitRepository kits;
    private PvpPlayers players;
    private Hub hub;
    private Arenas arenas;
    private Ffa ffa;
    private Duels duels;
    private PartyFights partyFights;
    private PvpMenus menus;
    private KitEditor kitEditor;
    private VanillaEditor vanillaEditor;

    static MeteusPvp get() {
        return instance;
    }

    @Override
    public void onEnable() {
        instance = this;
        core = MeteusCore.get();
        try {
            text = core.moduleText(this, "pvp");
            Path file = Path.of(System.getProperty("meteus.content", "content"), "pvp", "pvp.json");
            try (Reader reader = Files.newBufferedReader(file, StandardCharsets.UTF_8)) {
                config = new Gson().fromJson(reader, Config.class);
            }
        } catch (Exception e) {
            getLogger().severe("MeteusPvp cannot start: " + e);
            Bukkit.shutdown();
            return;
        }
        kits = new KitRepository(core.database());
        World hubWorld = core.worlds().loadStatic(config.hubWorld(), Worlds.Use.LOBBY);
        World ffaWorld = core.worlds().loadStatic(config.ffaWorld(), Worlds.Use.GAME);
        hubWorld.setSpawnLocation(config.hubSpawn().at(hubWorld));
        ffaWorld.setSpawnLocation(config.ffaSpawn().at(ffaWorld));

        players = new PvpPlayers(this);
        hub = new Hub(this, config.hubSpawn().at(hubWorld));
        arenas = new Arenas(core);
        long started = System.nanoTime();
        arenas.build();
        getLogger().info("Arena templates built in " + (System.nanoTime() - started) / 1_000_000 + " ms");
        ffa = new Ffa(this, config.ffaSpawn().at(ffaWorld), config.combatTagSeconds());
        duels = new Duels(this);
        partyFights = new PartyFights(this);
        menus = new PvpMenus(this);
        kitEditor = new KitEditor(this);
        vanillaEditor = new VanillaEditor(this);

        var pm = getServer().getPluginManager();
        pm.registerEvents(players, this);
        pm.registerEvents(new PvpListener(this), this);
        core.sidebars().provider(new PvpBoard(this));
        PvpCommands commands = new PvpCommands(this);
        getLifecycleManager().registerEventHandler(LifecycleEvents.COMMANDS, event -> commands.register(event.registrar()));
        core.screen("pvp:party", menus::party);
        core.leaderboards().home("pvp");
        core.cosmetics().trailFilter(p -> !kr.meteus.core.display.Countdown.active(p) && !PvpListener.fighting(this, p));
    }

    @Override
    public void onDisable() {
        instance = null;
    }

    MeteusCore core() { return core; }

    Messages text() { return text; }

    Config config() { return config; }

    KitRepository kits() { return kits; }

    PvpPlayers players() { return players; }

    Hub hub() { return hub; }

    Arenas arenas() { return arenas; }

    Ffa ffa() { return ffa; }

    Duels duels() { return duels; }

    PartyFights partyFights() { return partyFights; }

    PvpMenus menus() { return menus; }

    KitEditor kitEditor() { return kitEditor; }

    VanillaEditor vanillaEditor() { return vanillaEditor; }

    Component msg(String key, TagResolver... args) {
        return text.get(key, args);
    }
}
