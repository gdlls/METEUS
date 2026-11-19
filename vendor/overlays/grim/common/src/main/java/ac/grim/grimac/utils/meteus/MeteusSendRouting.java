package ac.grim.grimac.utils.meteus;

import ac.grim.grimac.checks.type.PacketCheck;
import com.github.retrooper.packetevents.PacketEvents;
import com.github.retrooper.packetevents.event.PacketListenerCommon;
import com.github.retrooper.packetevents.event.PacketSendEvent;
import com.github.retrooper.packetevents.protocol.ConnectionState;
import com.github.retrooper.packetevents.protocol.packettype.PacketType;
import com.github.retrooper.packetevents.protocol.packettype.PacketTypeCommon;
import com.github.retrooper.packetevents.protocol.player.ClientVersion;
import com.github.retrooper.packetevents.protocol.player.User;
import com.github.retrooper.packetevents.netty.buffer.ByteBufHelper;
import java.util.ArrayList;
import java.util.List;
import java.util.Set;
import java.util.concurrent.ConcurrentHashMap;
import java.util.logging.Level;
import java.util.logging.Logger;

/**
 * METEUS: outbound play packets only reach the listeners and checks that can react to their type.
 *
 * <p>Every outbound listener in Grim and PacketEvents starts by comparing the packet type and does nothing for other
 * types (docs/GRIM-FASTPATH.md). {@link MeteusSendAudit} (generated from the sources by tools/grim_audit.py) lists
 * the types some listener names and, per class, the types the class or its superclasses name. So: a play packet whose
 * type nobody names needs no send event at all; a listener or check whose class never names a type is not called for
 * it; a class the audit does not know is always called. -Dmeteus.grim.fast=false switches all of it off;
 * -Dmeteus.grim.verify=true calls everything and logs an ERROR when a listener or check that would have been skipped
 * touches the event (reads the packet, cancels it, rewrites it or adds tasks).</p>
 */
public final class MeteusSendRouting {
    public static final boolean FAST = !"false".equalsIgnoreCase(System.getProperty("meteus.grim.fast"));
    public static final boolean VERIFY = Boolean.getBoolean("meteus.grim.verify");
    private static final Logger LOGGER = Logger.getLogger("METEUS");
    private static final Set<String> REPORTED = ConcurrentHashMap.newKeySet();
    private static volatile boolean[] playInterest;

    private MeteusSendRouting() {
    }

    // ---------------------------------------------------------------- send events at all

    /** True when a play packet with this id needs no send event (no listener names its type). */
    public static boolean skipsPlayPacket(final User user, final int packetId) {
        if (!FAST || VERIFY || user == null || packetId < 0 || user.getEncoderState() != ConnectionState.PLAY) {
            return false;
        }
        boolean[] table = playInterest;
        if (table == null) {
            table = playInterest = buildInterest();
        }
        return packetId < table.length && !table[packetId];
    }

    private static boolean[] buildInterest() {
        final ClientVersion version = PacketEvents.getAPI().getServerManager().getVersion().toClientVersion();
        int max = -1;
        for (final PacketType.Play.Server type : PacketType.Play.Server.values()) {
            max = Math.max(max, type.getId(version));
        }
        final boolean[] known = new boolean[max + 1];
        final boolean[] referenced = new boolean[max + 1];
        for (final PacketType.Play.Server type : PacketType.Play.Server.values()) {
            final int id = type.getId(version);
            if (id >= 0) {
                known[id] = true;
                referenced[id] |= MeteusSendAudit.REFERENCED.contains(type.name());
            }
        }
        final boolean[] table = new boolean[max + 1];
        for (int id = 0; id <= max; id++) {
            table[id] = !known[id] || referenced[id]; // an id no constant names is always handled
        }
        return table;
    }

    // ---------------------------------------------------------------- which listeners and checks

    private static final ClassValue<Set<String>> ROUTE = new ClassValue<>() {
        @Override
        protected Set<String> computeValue(final Class<?> type) {
            return MeteusSendAudit.ROUTES.get(type.getName()); // null: unknown class, always called
        }
    };

    /** The play-state server packet type routing applies to, or null (other states, unknown types, switched off). */
    public static PacketType.Play.Server routedServerType(final PacketSendEvent event) {
        if (!FAST || event.getConnectionState() != ConnectionState.PLAY) {
            return null;
        }
        final PacketTypeCommon type = event.getPacketType();
        return type instanceof PacketType.Play.Server server ? server : null;
    }

    /** The play-state type name routing applies to, or null (other states, unknown types, switched off). */
    public static String routedType(final PacketSendEvent event) {
        final PacketType.Play.Server server = routedServerType(event);
        return server != null ? server.name() : null;
    }

    private static final int PLAY_SERVER_COUNT = PacketType.Play.Server.values().length;

    public static boolean mayReact(final Class<?> listenerType, final String typeName) {
        final Set<String> route = ROUTE.get(listenerType);
        return route == null || route.contains(typeName);
    }

    /** Listeners of one event manager, filtered per packet type (direct enum-ordinal array, zero map/lambda overhead). */
    public static final class ListenerRoutes {
        private final PacketListenerCommon[] source;
        private final PacketListenerCommon[][] byOrdinal = new PacketListenerCommon[PLAY_SERVER_COUNT][];

        public ListenerRoutes(final PacketListenerCommon[] source) {
            this.source = source;
        }

        public boolean isFor(final PacketListenerCommon[] listeners) {
            return this.source == listeners;
        }

        public PacketListenerCommon[] forType(final PacketType.Play.Server server) {
            final int ordinal = server.ordinal();
            PacketListenerCommon[] cached = this.byOrdinal[ordinal];
            if (cached == null) {
                final String name = server.name();
                final List<PacketListenerCommon> kept = new ArrayList<>(this.source.length);
                for (final PacketListenerCommon listener : this.source) {
                    if (mayReact(listener.getClass(), name)) {
                        kept.add(listener);
                    }
                }
                this.byOrdinal[ordinal] = cached = kept.toArray(new PacketListenerCommon[0]);
            }
            return cached;
        }
    }

    /** A CheckManager's outbound checks in call order (the check lists are fixed once it is built). */
    public static final class CheckRoutes {
        private final PacketCheck[] all;
        private final PacketCheck[][] byOrdinal = new PacketCheck[PLAY_SERVER_COUNT][];

        @SafeVarargs
        public CheckRoutes(final List<? extends PacketCheck>... lists) {
            final List<PacketCheck> flat = new ArrayList<>();
            for (final List<? extends PacketCheck> list : lists) {
                for (final PacketCheck check : list) {
                    if (!FAST || overridesSend(check.getClass())) { // the default onPacketSend does nothing
                        flat.add(check);
                    }
                }
            }
            this.all = flat.toArray(new PacketCheck[0]);
        }

        public void send(final PacketSendEvent event) {
            final PacketType.Play.Server server = routedServerType(event);
            if (server == null) {
                for (final PacketCheck check : this.all) {
                    check.onPacketSend(event);
                }
                return;
            }
            if (VERIFY) {
                final String type = server.name();
                for (final PacketCheck check : this.all) {
                    if (mayReact(check.getClass(), type)) {
                        check.onPacketSend(event);
                    } else {
                        final Snapshot before = Snapshot.of(event);
                        check.onPacketSend(event);
                        before.compare(event, check.getClass(), type);
                    }
                }
                return;
            }
            final int ordinal = server.ordinal();
            PacketCheck[] routed = this.byOrdinal[ordinal];
            if (routed == null) {
                final String name = server.name();
                final List<PacketCheck> kept = new ArrayList<>(this.all.length);
                for (final PacketCheck check : this.all) {
                    if (mayReact(check.getClass(), name)) {
                        kept.add(check);
                    }
                }
                this.byOrdinal[ordinal] = routed = kept.toArray(new PacketCheck[0]);
            }
            for (final PacketCheck check : routed) {
                check.onPacketSend(event);
            }
        }

        private static boolean overridesSend(final Class<?> type) {
            try {
                return type.getMethod("onPacketSend", PacketSendEvent.class).getDeclaringClass() != PacketCheck.class;
            } catch (final NoSuchMethodException e) {
                return true;
            }
        }
    }

    /** What a listener that reacts to a send event leaves behind on it. */
    public record Snapshot(int readerIndex, boolean cancelled, Object wrapper, int tasksAfterSend, int postTasks) {
        public static Snapshot of(final PacketSendEvent event) {
            return new Snapshot(ByteBufHelper.readerIndex(event.getByteBuf()), event.isCancelled(), event.getLastUsedWrapper(),
                event.hasTasksAfterSend() ? event.getTasksAfterSend().size() : 0, event.hasPostTasks() ? event.getPostTasks().size() : 0);
        }

        public void compare(final PacketSendEvent event, final Class<?> who, final String type) {
            final Snapshot after = of(event);
            if (!this.equals(after) && REPORTED.add(who.getName() + " " + type)) {
                LOGGER.log(Level.SEVERE, "[METEUS] grim verify: " + who.getName() + " reacted to " + type
                    + " which its route leaves out (" + this + " -> " + after + ")");
            }
        }
    }
}
