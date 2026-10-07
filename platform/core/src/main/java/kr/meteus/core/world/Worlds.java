package kr.meteus.core.world;

import com.infernalsuite.asp.api.AdvancedSlimePaperAPI;
import com.infernalsuite.asp.api.world.SlimeWorld;
import com.infernalsuite.asp.api.world.properties.SlimeProperties;
import com.infernalsuite.asp.api.world.properties.SlimePropertyMap;
import com.infernalsuite.asp.loaders.file.FileLoader;
import java.io.File;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.atomic.AtomicLong;
import kr.meteus.core.MeteusCore;
import org.bukkit.Bukkit;
import org.bukkit.Difficulty;
import org.bukkit.GameRules;
import org.bukkit.World;

/**
 * Worlds from the slime templates in content/maps. A template is read once and kept in memory;
 * lobbies load it as a read-only live world (nothing is ever saved), games lease a fresh clone per
 * match and release it afterwards (S21 checks that released clones are collected).
 */
public final class Worlds {
    /** How a world is used; decides its game rules. */
    public enum Use { LOBBY, GAME }

    private final MeteusCore core;
    private final FileLoader loader;
    private final Map<String, SlimeWorld> templates = new ConcurrentHashMap<>();
    private final AtomicLong leases = new AtomicLong();

    public Worlds(MeteusCore core) {
        this.core = core;
        File maps = new File(System.getProperty("meteus.content", "content"), "maps");
        this.loader = new FileLoader(maps);
    }

    /** The in-memory template of a map (read from disk the first time). */
    public SlimeWorld template(String map) {
        return templates.computeIfAbsent(map, name -> {
            SlimePropertyMap props = new SlimePropertyMap();
            props.setValue(SlimeProperties.DIFFICULTY, "easy");
            props.setValue(SlimeProperties.ALLOW_MONSTERS, false);
            props.setValue(SlimeProperties.ALLOW_ANIMALS, false);
            try {
                return AdvancedSlimePaperAPI.instance().readWorld(loader, name, true, props);
            } catch (Exception e) {
                throw new IllegalStateException("cannot read map template " + name, e);
            }
        });
    }

    /**
     * Builds a template in code (procedural arenas): an empty world is loaded, {@code builder} places
     * the blocks, and the result is kept in memory under {@code name} for {@link #lease(String)}.
     */
    public SlimeWorld buildTemplate(String name, java.util.function.Consumer<World> builder) {
        var asp = AdvancedSlimePaperAPI.instance();
        SlimePropertyMap props = new SlimePropertyMap();
        props.setValue(SlimeProperties.DIFFICULTY, "easy");
        props.setValue(SlimeProperties.ALLOW_MONSTERS, false);
        props.setValue(SlimeProperties.ALLOW_ANIMALS, false);
        props.setValue(SlimeProperties.SPAWN_X, 0);
        props.setValue(SlimeProperties.SPAWN_Y, 64);
        props.setValue(SlimeProperties.SPAWN_Z, 0);
        String working = "build_" + name;
        var instance = asp.loadWorld(asp.createEmptyWorld(working, false, props, null), false);
        World world = instance.getBukkitWorld();
        try {
            builder.accept(world);
            SlimeWorld copy = instance.getSerializableCopy();
            templates.put(name, copy);
            return copy;
        } finally {
            Bukkit.unloadWorld(world, false);
        }
    }

    /** Loads a template as a live read-only world named after the map (lobbies, game hubs). */
    public World loadStatic(String map, Use use) {
        World existing = Bukkit.getWorld(map);
        if (existing != null) return existing;
        World world = AdvancedSlimePaperAPI.instance().loadWorld(template(map), true).getBukkitWorld();
        applyRules(world, use);
        return world;
    }

    /** A private copy of a map for one match. Release it when the match is over. */
    public World lease(String map) {
        String name = "a" + leases.incrementAndGet() + "_" + map.toLowerCase(java.util.Locale.ROOT);
        World world = AdvancedSlimePaperAPI.instance().loadWorld(template(map).clone(name), false).getBukkitWorld();
        applyRules(world, Use.GAME);
        return world;
    }

    /** Unloads a leased world without saving; every player must have left it. */
    public void release(World world) {
        if (!world.getPlayers().isEmpty()) throw new IllegalStateException("players are still in " + world.getName());
        if (!Bukkit.unloadWorld(world, false)) core.getLogger().warning("could not unload " + world.getName());
    }

    /** Shared rules: no day/night or weather, no natural spawning or random ticks, no locator bar. */
    public static void applyRules(World world, Use use) {
        world.setGameRule(GameRules.ADVANCE_TIME, false);
        world.setGameRule(GameRules.ADVANCE_WEATHER, false);
        world.setGameRule(GameRules.SPAWN_MOBS, false);
        world.setGameRule(GameRules.SPAWN_MONSTERS, false);
        world.setGameRule(GameRules.SPAWN_PATROLS, false);
        world.setGameRule(GameRules.SPAWN_PHANTOMS, false);
        world.setGameRule(GameRules.SPAWN_WANDERING_TRADERS, false);
        world.setGameRule(GameRules.SPAWN_WARDENS, false);
        world.setGameRule(GameRules.RANDOM_TICK_SPEED, 0);
        world.setGameRule(GameRules.LOCATOR_BAR, false);
        world.setGameRule(GameRules.SHOW_ADVANCEMENT_MESSAGES, false);
        world.setGameRule(GameRules.MOB_GRIEFING, false);
        world.setGameRule(GameRules.FIRE_SPREAD_RADIUS_AROUND_PLAYER, 0);
        world.setGameRule(GameRules.IMMEDIATE_RESPAWN, true);
        world.setGameRule(GameRules.RESPAWN_RADIUS, 0);
        world.setGameRule(GameRules.SHOW_DEATH_MESSAGES, false); // games print their own kill messages
        world.setTime(6000);
        world.setStorm(false);
        world.setDifficulty(use == Use.LOBBY ? Difficulty.PEACEFUL : Difficulty.EASY);
        if (use == Use.LOBBY) {
            world.setGameRule(GameRules.PVP, false);
            world.setGameRule(GameRules.FALL_DAMAGE, false);
            world.setGameRule(GameRules.FIRE_DAMAGE, false);
            world.setGameRule(GameRules.DROWNING_DAMAGE, false);
            world.setGameRule(GameRules.KEEP_INVENTORY, true);
        }
    }
}
