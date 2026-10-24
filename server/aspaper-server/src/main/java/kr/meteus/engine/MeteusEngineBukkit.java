package kr.meteus.engine;

import it.unimi.dsi.fastutil.longs.LongOpenHashSet;
import java.util.function.BiConsumer;
import java.util.function.Consumer;
import org.bukkit.World;
import org.bukkit.block.data.BlockData;
import org.bukkit.craftbukkit.CraftWorld;
import org.bukkit.craftbukkit.block.data.CraftBlockData;
import org.bukkit.entity.Player;

/**
 * The Bukkit-typed face of {@link MeteusEngine} for the platform modules.
 *
 * <p>The modules compile against the METEUS dev bundle, which exposes the Bukkit API but not the
 * server's own mapped classes, so every entry point here takes and returns Bukkit types only. A
 * module calls this from the server thread exactly where it would otherwise call
 * {@code Block#setType(type, false)} in a loop; the engine then writes the same block states and
 * sends the same section packets without the per-block neighbour and light work.
 *
 * <p>When the platform runs on a server without the METEUS engine (a plain Paper jar) these methods
 * are simply never reached: modules check {@link #supported()} once and keep a fallback path.
 */
public final class MeteusEngineBukkit {
    private static boolean available = true;

    private MeteusEngineBukkit() {
    }

    /** False when a module was loaded by a server that does not carry the METEUS engine. */
    public static boolean supported() {
        return available;
    }

    /** Called by the engine at boot; a platform module flips this off when the class is missing. */
    public static void setSupported(boolean supported) {
        available = supported;
    }

    /**
     * Sets many blocks at once. The positions are {@code Block#getBlockKey()} values (the same
     * packing as {@code BlockPos.asLong}); all of them get {@code data}, and the touched sections are
     * sent to the players within 128 blocks in one packet each.
     *
     * @return the number of chunks sections touched
     */
    public static int setBlocksFast(World world, long[] positions, BlockData data, boolean send) {
        if (positions.length == 0) {
            return 0;
        }
        return MeteusEngine.setBlocksFast(((CraftWorld) world).getHandle(), positions,
            ((CraftBlockData) data).getState(), send);
    }

    /** Item entities inside the box, without building an entity list. */
    public static int countItemEntities(World world, double minX, double minY, double minZ,
                                        double maxX, double maxY, double maxZ) {
        return MeteusEngine.countItemEntitiesInAABB(((CraftWorld) world).getHandle(),
            new net.minecraft.world.phys.AABB(minX, minY, minZ, maxX, maxY, maxZ));
    }

    /** Stores a palette copy of every section in the chunk rectangle (call before the match). */
    public static int snapshotArena(World world, int minChunkX, int minChunkZ, int maxChunkX, int maxChunkZ) {
        return MeteusEngine.snapshotArena(((CraftWorld) world).getHandle(), minChunkX, minChunkZ, maxChunkX, maxChunkZ);
    }

    /**
     * Puts every section the match changed back to its template and relights those chunks.
     *
     * @return how long the restoration took, in nanoseconds
     */
    public static long resetArena(World world, int minChunkX, int minChunkZ, int maxChunkX, int maxChunkZ) {
        long start = System.nanoTime();
        MeteusEngine.resetArenaInPlace(((CraftWorld) world).getHandle(), minChunkX, minChunkZ, maxChunkX, maxChunkZ);
        return System.nanoTime() - start;
    }

    /**
     * Installs the movement rules of one world: a void floor and, when given, the fixed blocks of its
     * launch pads. They are checked inside the move packet, on the same tick the event path ran on,
     * so a module can drop its {@code PlayerMoveEvent} listener. The callbacks run on the server
     * thread and receive the Bukkit player, exactly like the listener they replace.
     *
     * @param launchpadBlocks {@code Block#getBlockKey()} of every pad, i.e. the block the player's
     *                        feet occupy (for a pressure plate pad, the plate block itself)
     */
    public static void registerMovementRules(World world, double voidFloorY, long[] launchpadBlocks,
                                             Consumer<Player> onVoid, BiConsumer<Player, Long> onLaunchpad) {
        LongOpenHashSet pads = new LongOpenHashSet(launchpadBlocks.length);
        for (long packed : launchpadBlocks) {
            pads.add(packed);
        }
        MeteusEngine.registerMovementRules(((CraftWorld) world).getHandle().dimension(),
            new MeteusEngine.Rules(voidFloorY, pads,
                player -> onVoid.accept(player.getBukkitEntity()),
                (player, packed) -> onLaunchpad.accept(player.getBukkitEntity(), packed)));
    }

    /** The void floor alone; the world has no launch pad blocks. */
    public static void registerMovementRules(World world, double voidFloorY, Consumer<Player> onVoid) {
        registerMovementRules(world, voidFloorY, new long[0], onVoid, (player, packed) -> { });
    }

    /** Removes the rules of one world (module disable), so nothing of it stays referenced. */
    public static void unregisterMovementRules(World world) {
        MeteusEngine.unregisterMovementRules(((CraftWorld) world).getHandle().dimension());
    }
}
