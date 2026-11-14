package kr.meteus.engine;

import io.netty.buffer.ByteBuf;
import io.netty.buffer.ByteBufUtil;
import io.netty.buffer.Unpooled;
import java.util.ArrayDeque;
import net.minecraft.core.RegistryAccess;
import net.minecraft.network.RegistryFriendlyByteBuf;
import net.minecraft.network.protocol.game.ClientboundLevelChunkWithLightPacket;
import org.slf4j.Logger;

/**
 * One chunk packet per chunk version, shared by everyone the chunk is sent to.
 *
 * <p>Each player who loads a chunk got a packet built from scratch: section payload, light arrays, heightmaps and
 * block entity tags (the section and light part on MEPER's chunk-send pool, the rest on the server thread). A chunk
 * that nobody changes - a lobby, an untouched arena - is the same bytes for everyone, so {@code LevelChunk} keeps the
 * packet it built with the chunk's packet version and hands the same immutable packet out while the version is
 * unchanged. The version moves on everything the packet carries: every block change and save mark (the catch-all
 * every intentional chunk change goes through), block entity changes, biome writes, light updates, and the engine's
 * direct section writes. Chunks with ticking block entities are never cached (a spawner's delay changes every tick
 * without a save mark), nor are the build and dev roles. -Dmeteus.chunkcache=false switches it off.</p>
 *
 * <p>-Dmeteus.chunkcache.verify=true sends a freshly built packet on every hit instead and compares it, once both are
 * ready, with the packet the cache would have sent: any difference is logged as an ERROR.</p>
 */
public final class MeteusChunkPacketCache {
    public static final boolean ENABLED = !"false".equalsIgnoreCase(System.getProperty("meteus.chunkcache"))
        && MeteusRoleProfile.role() != MeteusRoleProfile.Role.BUILD && MeteusRoleProfile.role() != MeteusRoleProfile.Role.DEV
        && MeteusRoleProfile.role() != MeteusRoleProfile.Role.UNKNOWN;
    public static final boolean VERIFY = Boolean.getBoolean("meteus.chunkcache.verify");
    private static final Logger LOGGER = com.mojang.logging.LogUtils.getLogger();
    private static final int MAX_PENDING = 64;

    private record Pending(ClientboundLevelChunkWithLightPacket cached, ClientboundLevelChunkWithLightPacket fresh, RegistryAccess registries) {
    }

    private static final ArrayDeque<Pending> PENDING = new ArrayDeque<>(); // server thread only
    private static int mismatches;

    private MeteusChunkPacketCache() {
    }

    /** Server thread: compare these two packets once both are ready. */
    public static void verifyLater(final ClientboundLevelChunkWithLightPacket cached, final ClientboundLevelChunkWithLightPacket fresh, final RegistryAccess registries) {
        drain();
        if (PENDING.size() < MAX_PENDING) {
            PENDING.add(new Pending(cached, fresh, registries));
        }
    }

    /** Server thread: compares the pairs whose packets are ready. */
    public static void drain() {
        for (int i = PENDING.size(); i > 0; i--) {
            final Pending pending = PENDING.poll();
            if (!pending.cached.isReady() || !pending.fresh.isReady()) {
                PENDING.add(pending);
                continue;
            }
            final byte[] a = encode(pending.cached, pending.registries);
            final byte[] b = encode(pending.fresh, pending.registries);
            if (!java.util.Arrays.equals(a, b) && mismatches++ < 10) {
                LOGGER.error("[METEUS] chunk cache verify: the kept packet of chunk {},{} differs from a fresh one ({} vs {} bytes)",
                    pending.fresh.getX(), pending.fresh.getZ(), a.length, b.length);
            }
        }
    }

    private static byte[] encode(final ClientboundLevelChunkWithLightPacket packet, final RegistryAccess registries) {
        final ByteBuf buf = Unpooled.buffer();
        try {
            ClientboundLevelChunkWithLightPacket.STREAM_CODEC.encode(new RegistryFriendlyByteBuf(buf, registries), packet);
            return ByteBufUtil.getBytes(buf);
        } finally {
            buf.release();
        }
    }
}
