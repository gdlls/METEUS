package kr.meteus.engine.net;

import io.netty.buffer.ByteBuf;
import java.util.Locale;
import java.util.Objects;
import java.util.Set;
import net.minecraft.network.protocol.Packet;

/**
 * Encode once per broadcast.
 *
 * <p>The server sends the same packet object to every player who tracks an entity or hears a sound (movement,
 * rotation, motion, animations, equipment, entity data such as hologram and NPC names, sounds, particles, block
 * changes), and each connection encoded it again on its own netty thread. The encoding depends only on the packet
 * and the viewer's locale (Paper renders server-side translations at encode time; item sanitizing is decided by
 * fields of the packet itself), so the first encode of a packet object is kept, by identity and locale, and later
 * recipients copy its bytes. Only packet classes that are immutable once built are shared.</p>
 *
 * <p>The table is a plain array of immutable entries shared by the netty threads: a slot is read and written as one
 * reference, so a race only turns into a miss (the packet is encoded again, as without this class). An entry holds
 * its packet strongly, so identity cannot be confused with a later object at the same address. -Dmeteus.wire.share=false
 * switches it off.</p>
 */
public final class MeteusSharedEncode {
    public static final boolean ENABLED = !"false".equalsIgnoreCase(System.getProperty("meteus.wire.share"));
    private static final int SLOTS = 8192; // power of two
    private static final Entry[] TABLE = new Entry[SLOTS];

    private record Entry(Packet<?> packet, Locale locale, byte[] bytes) {
    }

    private static final Set<Class<?>> SHARED = Set.of(
        net.minecraft.network.protocol.game.ClientboundMoveEntityPacket.Pos.class,
        net.minecraft.network.protocol.game.ClientboundMoveEntityPacket.PosRot.class,
        net.minecraft.network.protocol.game.ClientboundMoveEntityPacket.Rot.class,
        net.minecraft.network.protocol.game.ClientboundRotateHeadPacket.class,
        net.minecraft.network.protocol.game.ClientboundSetEntityMotionPacket.class,
        net.minecraft.network.protocol.game.ClientboundTeleportEntityPacket.class,
        net.minecraft.network.protocol.game.ClientboundEntityPositionSyncPacket.class,
        net.minecraft.network.protocol.game.ClientboundAnimatePacket.class,
        net.minecraft.network.protocol.game.ClientboundHurtAnimationPacket.class,
        net.minecraft.network.protocol.game.ClientboundDamageEventPacket.class,
        net.minecraft.network.protocol.game.ClientboundEntityEventPacket.class,
        net.minecraft.network.protocol.game.ClientboundSetEquipmentPacket.class,
        net.minecraft.network.protocol.game.ClientboundUpdateAttributesPacket.class,
        net.minecraft.network.protocol.game.ClientboundSetEntityDataPacket.class,
        net.minecraft.network.protocol.game.ClientboundSoundPacket.class,
        net.minecraft.network.protocol.game.ClientboundSoundEntityPacket.class,
        net.minecraft.network.protocol.game.ClientboundLevelParticlesPacket.class,
        net.minecraft.network.protocol.game.ClientboundBlockUpdatePacket.class,
        net.minecraft.network.protocol.game.ClientboundSectionBlocksUpdatePacket.class,
        net.minecraft.network.protocol.game.ClientboundBlockDestructionPacket.class,
        net.minecraft.network.protocol.game.ClientboundLevelEventPacket.class,
        net.minecraft.network.protocol.game.ClientboundRemoveEntitiesPacket.class,
        net.minecraft.network.protocol.game.ClientboundSetPassengersPacket.class,
        net.minecraft.network.protocol.game.ClientboundBundleDelimiterPacket.class
    );

    private static final ClassValue<Boolean> SHAREABLE = new ClassValue<>() {
        @Override
        protected Boolean computeValue(final Class<?> type) {
            return ENABLED && SHARED.contains(type);
        }
    };

    private MeteusSharedEncode() {
    }

    public static boolean shareable(final Packet<?> packet) {
        return SHAREABLE.get(packet.getClass());
    }

    private static int slot(final Packet<?> packet) {
        final int h = System.identityHashCode(packet);
        return (h ^ (h >>> 13)) & (SLOTS - 1);
    }

    /** Writes the kept bytes of this packet for this locale into {@code out} and returns true, or returns false. */
    public static boolean writeKept(final Packet<?> packet, final Locale locale, final ByteBuf out) {
        final Entry entry = TABLE[slot(packet)];
        if (entry == null || entry.packet != packet || !Objects.equals(entry.locale, locale)) {
            return false;
        }
        out.writeBytes(entry.bytes);
        return true;
    }

    /** Keeps the bytes {@code buf[from, to)} as the encoding of this packet for this locale. */
    public static void keep(final Packet<?> packet, final Locale locale, final ByteBuf buf, final int from, final int to) {
        final byte[] bytes = new byte[to - from];
        buf.getBytes(from, bytes);
        TABLE[slot(packet)] = new Entry(packet, locale, bytes);
    }

    /** Test hook: forgets every kept encoding. */
    public static void clear() {
        java.util.Arrays.fill(TABLE, null);
    }
}
