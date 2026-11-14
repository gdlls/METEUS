package kr.meteus.engine;

import it.unimi.dsi.fastutil.ints.Int2ObjectOpenHashMap;
import it.unimi.dsi.fastutil.longs.Long2ObjectOpenHashMap;
import it.unimi.dsi.fastutil.longs.LongOpenHashSet;
import it.unimi.dsi.fastutil.longs.LongSet;
import it.unimi.dsi.fastutil.shorts.ShortArrayList;
import it.unimi.dsi.fastutil.shorts.ShortOpenHashSet;
import java.util.Map;
import java.util.Objects;
import java.util.concurrent.ConcurrentHashMap;
import java.util.function.BiConsumer;
import java.util.function.Consumer;
import net.minecraft.core.BlockPos;
import net.minecraft.core.SectionPos;
import net.minecraft.network.protocol.Packet;
import net.minecraft.network.protocol.game.ClientboundSectionBlocksUpdatePacket;
import net.minecraft.resources.ResourceKey;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.server.level.ServerPlayer;
import net.minecraft.util.Mth;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.item.ItemEntity;
import net.minecraft.world.level.ChunkPos;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.chunk.LevelChunk;
import net.minecraft.world.level.chunk.LevelChunkSection;
import net.minecraft.world.level.levelgen.Heightmap;
import net.minecraft.world.phys.AABB;

/**
 * The direct engine API used by the METEUS server modules.
 *
 * <p>Everything here is a call into the server's own thread with no plugin, event or scheduler
 * indirection on the hot path, and every method keeps the client-visible result identical to the
 * vanilla operation it replaces: the same blocks, the same packets, the same collision, knockback
 * and timing. What is dropped is bookkeeping no player can observe (neighbour chains on a bulk
 * fill, light recomputation for a region that is reset to its template, ticking an entity that
 * cannot move).
 */
public final class MeteusEngine {
    /** Every position of a section, built once: the "send the whole section" packet payload. */
    private static final ShortOpenHashSet ALL_SECTION_POSITIONS = allSectionPositions();

    private static ShortOpenHashSet allSectionPositions() {
        ShortOpenHashSet positions = new ShortOpenHashSet(4096);
        for (int y = 0; y < 16; y++) {
            for (int z = 0; z < 16; z++) {
                for (int x = 0; x < 16; x++) {
                    positions.add((short) (x << 8 | z << 4 | y));
                }
            }
        }
        return positions;
    }

    private MeteusEngine() {
    }

    // ------------------------------------------------------------------ static content

    /**
     * Marks an entity whose position never changes (a display, an NPC skin, a hologram line). Its
     * tick is skipped by {@link ServerLevel#tickNonPassenger}, while tracking, data updates, removal
     * and every packet stay exactly as they are.
     */
    public static void markStaticInert(Entity entity) {
        entity.meteusStaticInert = true;
    }

    public static boolean isStaticInert(Entity entity) {
        return entity.meteusStaticInert;
    }

    // ------------------------------------------------------------------ arena templates

    /**
     * Stores a palette copy of every section of the given chunk rectangle. Called by a game right
     * after it has built (or cloned) the arena, before the match starts.
     *
     * @return the number of chunks armed
     */
    public static int snapshotArena(ServerLevel level, int minChunkX, int minChunkZ, int maxChunkX, int maxChunkZ) {
        int chunks = 0;
        for (int chunkX = minChunkX; chunkX <= maxChunkX; chunkX++) {
            for (int chunkZ = minChunkZ; chunkZ <= maxChunkZ; chunkZ++) {
                LevelChunk chunk = level.getChunkSource().getChunkNow(chunkX, chunkZ);
                if (chunk == null) {
                    chunk = level.getChunk(chunkX, chunkZ);
                }
                chunk.meteusCaptureTemplate();
                chunks++;
            }
        }
        return chunks;
    }

    /**
     * Restores every section a match changed from its template copy and sends only those sections to
     * the players that can see them. Sections nobody touched cost one bit each, so a reset after a
     * short match is a handful of palette copies instead of re-placing every block.
     *
     * @return the number of sections restored
     */
    public static int resetArenaInPlace(ServerLevel level, int minChunkX, int minChunkZ, int maxChunkX, int maxChunkZ) {
        int sections = 0;
        LongOpenHashSet lightChunks = new LongOpenHashSet();
        for (int chunkX = minChunkX; chunkX <= maxChunkX; chunkX++) {
            for (int chunkZ = minChunkZ; chunkZ <= maxChunkZ; chunkZ++) {
                LevelChunk chunk = level.getChunkSource().getChunkNow(chunkX, chunkZ);
                if (chunk == null || !chunk.meteusHasTemplate()) {
                    continue;
                }
                Int2ObjectOpenHashMap<ShortOpenHashSet> restored = chunk.meteusRestoreDirtySections();
                if (restored.isEmpty()) {
                    continue;
                }
                chunk.meteusChunkChanged(); // chunk packet cache
                lightChunks.add(ChunkPos.asLong(chunkX, chunkZ));
                for (Int2ObjectOpenHashMap.Entry<ShortOpenHashSet> entry : restored.int2ObjectEntrySet()) {
                    int index = entry.getIntKey();
                    LevelChunkSection section = chunk.getSection(index);
                    SectionPos sectionPos = SectionPos.of(chunkX, chunk.getSectionYFromSectionIndex(index), chunkZ);
                    ShortOpenHashSet positions = entry.getValue();
                    if (positions.isEmpty()) {
                        // Bulk path: every block of the section may have changed, send all of it.
                        positions = ALL_SECTION_POSITIONS;
                    }
                    send(level, chunkX, chunkZ, new ClientboundSectionBlocksUpdatePacket(sectionPos, positions, section));
                    sections++;
                }
            }
        }
        if (!lightChunks.isEmpty()) {
            relight(level, lightChunks);
        }
        return sections;
    }

    /**
     * Recomputes light for the chunks whose sections went back to their template. The palette copy
     * above writes blocks straight into the sections, so the light engine has to be told; it runs
     * off-thread and sends the light packets itself, exactly like a normal block change would.
     */
    private static void relight(ServerLevel level, LongOpenHashSet chunks) {
        java.util.List<ChunkPos> positions = new java.util.ArrayList<>(chunks.size());
        for (long key : chunks) {
            positions.add(new ChunkPos(key));
        }
        try {
            ((ca.spottedleaf.moonrise.patches.starlight.light.StarLightLightingProvider) level.getLightEngine())
                .starlight$serverRelightChunks(positions, pos -> { }, count -> { });
        } catch (UnsupportedOperationException | ClassCastException ignored) {
            // No threaded starlight engine (test harness): the queue below still fixes the light.
            for (ChunkPos pos : positions) {
                level.getChunkSource().getLightEngine().retainData(pos, true);
            }
        }
    }

    /**
     * Sets many blocks at once without neighbour chains, block entity creation or a light
     * recomputation, then sends one section update per touched section. Used where the result is
     * exactly "these blocks are now this state" (arena fill, ore respawn, floor reset).
     *
     * @param packedPositions positions packed with {@link BlockPos#asLong}
     * @return the number of sections touched
     */
    public static int setBlocksFast(ServerLevel level, long[] packedPositions, BlockState state, boolean send) {
        Long2ObjectOpenHashMap<ShortArrayList> bySection = new Long2ObjectOpenHashMap<>();
        for (long packed : packedPositions) {
            int x = BlockPos.getX(packed);
            int y = BlockPos.getY(packed);
            int z = BlockPos.getZ(packed);
            long key = SectionPos.asLong(SectionPos.blockToSectionCoord(x), SectionPos.blockToSectionCoord(y), SectionPos.blockToSectionCoord(z));
            bySection.computeIfAbsent(key, ignored -> new ShortArrayList()).add((short) ((x & 15) << 8 | (z & 15) << 4 | (y & 15)));
        }
        int touched = 0;
        for (Long2ObjectOpenHashMap.Entry<ShortArrayList> entry : bySection.long2ObjectEntrySet()) {
            long key = entry.getLongKey();
            int chunkX = SectionPos.x(key);
            int chunkZ = SectionPos.z(key);
            int sectionY = SectionPos.y(key);
            LevelChunk chunk = level.getChunk(chunkX, chunkZ);
            int index = chunk.getSectionIndexFromSectionY(sectionY);
            LevelChunkSection section = chunk.getSection(index);
            Heightmap heightmap = chunk.getOrCreateHeightmapUnprimed(Heightmap.Types.MOTION_BLOCKING);
            ShortArrayList positions = entry.getValue();
            for (int i = 0; i < positions.size(); i++) {
                short packed = positions.getShort(i);
                int x = packed >> 8 & 15;
                int z = packed >> 4 & 15;
                int y = packed & 15;
                section.setBlockState(x, y, z, state);
                heightmap.update(x, SectionPos.sectionToBlockCoord(sectionY) + y, z, state);
            }
            chunk.meteusMarkSectionDirty(index);
            chunk.meteusChunkChanged(); // chunk packet cache
            if (send) {
                ShortOpenHashSet set = new ShortOpenHashSet(positions.size());
                for (int i = 0; i < positions.size(); i++) {
                    set.add(positions.getShort(i));
                }
                send(level, chunkX, chunkZ, new ClientboundSectionBlocksUpdatePacket(SectionPos.of(chunkX, sectionY, chunkZ), set, section));
            }
            touched++;
        }
        return touched;
    }

    /**
     * Sends a section update to every player the chunk was sent to, exactly the players a normal block
     * change reaches (their own view distance decides; a fixed radius missed players at the edge of a
     * view distance of 10, 160 blocks).
     */
    private static void send(ServerLevel level, int chunkX, int chunkZ, Packet<?> packet) {
        for (ServerPlayer player : level.getChunkSource().chunkMap.getPlayers(new ChunkPos(chunkX, chunkZ), false)) {
            player.connection.send(packet);
        }
    }

    // ------------------------------------------------------------------ queries

    /** Item entities inside a box, counted without materialising a list. */
    public static int countItemEntitiesInAABB(ServerLevel level, AABB box) {
        int[] count = {0};
        level.getEntities().get(box, entity -> {
            if (entity instanceof ItemEntity) {
                count[0]++;
            }
        });
        return count[0];
    }

    // ------------------------------------------------------------------ movement rules

    private static final Map<ResourceKey<Level>, Rules> MOVEMENT_RULES = new ConcurrentHashMap<>();

    /**
     * The movement rules of one dimension, checked on every move packet the server accepts instead
     * of through a {@code PlayerMoveEvent} listener. A dimension without rules costs one map
     * lookup per move.
     *
     * <p>{@code launchpadBlocks} holds positions packed with {@link BlockPos#asLong(int, int, int)}:
     * the block the player's feet occupy. For a pressure plate pad that is the plate block itself
     * (a plate is 1/16 of a block high, so a player standing on it has its feet inside the plate's
     * own block) — the same block a {@code PlayerInteractEvent.PHYSICAL} reports as clicked.
     *
     * <p>The callbacks run on the server thread, from the move packet, and get the same coordinates
     * the event would have exposed as {@code to}.
     */
    public record Rules(double voidFloorY, LongSet launchpadBlocks, Consumer<ServerPlayer> onVoid,
                        BiConsumer<ServerPlayer, Long> onLaunchpad) {
        public Rules {
            launchpadBlocks = new LongOpenHashSet(Objects.requireNonNull(launchpadBlocks, "launchpadBlocks"));
            Objects.requireNonNull(onVoid, "onVoid");
            Objects.requireNonNull(onLaunchpad, "onLaunchpad");
        }

        /**
         * Checks one accepted move and calls the matching callback. Allocates nothing.
         *
         * <p>{@code x/y/z} are passed in because the packet hook runs while the player object still
         * holds the previous position: the event path compared the move's destination, so the same
         * numbers are compared here.
         */
        public void test(ServerPlayer player, double x, double y, double z) {
            if (y < this.voidFloorY) {
                this.onVoid.accept(player);
                return;
            }
            if (!this.launchpadBlocks.isEmpty()) {
                long packed = BlockPos.asLong(Mth.floor(x), Mth.floor(y), Mth.floor(z));
                if (this.launchpadBlocks.contains(packed)) {
                    this.onLaunchpad.accept(player, packed);
                }
            }
        }
    }

    /** Installs the movement rules of one dimension; called once while the world's module enables. */
    public static void registerMovementRules(ResourceKey<Level> dimension, Rules rules) {
        MOVEMENT_RULES.put(Objects.requireNonNull(dimension, "dimension"), Objects.requireNonNull(rules, "rules"));
    }

    /** Removes the rules of a dimension, so nothing of the disabled module stays referenced. */
    public static void unregisterMovementRules(ResourceKey<Level> dimension) {
        MOVEMENT_RULES.remove(dimension);
    }

    /** The rules of a level, or null. Game servers have none, so this is one empty-map check. */
    public static Rules movementRules(Level level) {
        if (MOVEMENT_RULES.isEmpty()) {
            return null;
        }
        return MOVEMENT_RULES.get(level.dimension());
    }
}
