package kr.meteus.engine.net;

import io.netty.buffer.ByteBuf;
import io.netty.channel.Channel;
import io.netty.channel.ChannelDuplexHandler;
import io.netty.channel.ChannelHandler;
import io.netty.channel.ChannelHandlerContext;
import io.netty.channel.ChannelOutboundHandler;
import io.netty.channel.ChannelOutboundHandlerAdapter;
import io.netty.channel.ChannelPromise;
import io.netty.handler.codec.EncoderException;
import io.netty.util.ReferenceCountUtil;
import java.lang.invoke.MethodHandle;
import java.lang.invoke.MethodHandles;
import java.util.ArrayList;
import java.util.Map;
import java.util.function.Consumer;
import java.util.function.IntPredicate;
import java.util.function.ToIntBiFunction;
import net.minecraft.network.ConnectionProtocol;
import net.minecraft.network.PacketBundleUnpacker;
import net.minecraft.network.PacketEncoder;
import net.minecraft.network.protocol.BundlerInfo;
import net.minecraft.network.protocol.Packet;
import org.slf4j.Logger;

/**
 * Writes the packets the server thread batched for one connection (see {@code Connection#meteusFlushBatch}).
 *
 * <p>Each packet used to go through the whole outbound pipeline on its own: the bundle unpacker, the packet encoder
 * (a new buffer per packet), every handler between it and the frame encoder (ViaVersion's encoder, the PacketEvents
 * encoder of the anticheat, each turning the void promise into a real one with listeners), then the frame encoder.
 * When every handler on that way is one this class knows, each packet is instead encoded straight into the
 * connection's {@link MeteusFrameCollector}, doing in the same order what each of those handlers does to it:
 * the unpacker's split of bundles, the encoder's bytes, size checks and hooks, ViaVersion's packet count for a
 * client it does not translate for, and the PacketEvents listeners through the tap the PacketEvents encoder offers
 * (it implements {@link ToIntBiFunction} and {@link IntPredicate}). Packets a listener sends while it handles a
 * packet go through the normal pipeline into the collector first, as they did before the packet's own frame.</p>
 *
 * <p>Anything else - an unknown handler on the way, a client ViaVersion translates for, a protocol other than
 * play, an encode error, a packet that is too large, PacketEvents holding writes - takes the normal path, for one
 * packet or for the rest of the batch, so it behaves exactly as before. The pipeline is checked once per batch.
 * -Dmeteus.wire.fast=false switches the fast path off (the collector still applies).</p>
 */
public final class MeteusWire {
    public static final boolean FAST = !"false".equalsIgnoreCase(System.getProperty("meteus.wire.fast"));
    public static final boolean VERIFY = Boolean.getBoolean("meteus.wire.verify");
    private static final Logger LOGGER = com.mojang.logging.LogUtils.getLogger();

    private static final int DONE = 0; // written (or dropped the way the pipeline would have dropped it)
    private static final int NORMAL_ONE = 1; // this packet through the pipeline, then carry on
    private static final int NORMAL_REST = 2; // this packet and the rest of the batch through the pipeline

    private MeteusWire() {
    }

    /** Event loop of {@code channel}: writes {@code packets} in order, without flushing. */
    public static void writeAll(final Channel channel, final Packet<?>[] packets) {
        int i = 0;
        if (FAST && channel.pipeline().get("prepender") instanceof MeteusFrameCollector collector) {
            final Plan plan = Plan.of(channel, collector);
            if (plan != null) {
                for (final int n = packets.length; i < n && !plan.rest; ++i) {
                    plan.write(packets[i]);
                }
            }
        }
        for (final int n = packets.length; i < n; ++i) {
            channel.write(packets[i], channel.voidPromise());
        }
    }

    // ---------------------------------------------------------------- handlers this class knows

    // ViaVersion's Bukkit encoder (connection(), UserConnection#shouldTransformPacket, #checkClientboundPacket).
    private static final MethodHandle[] NOT_VIA = new MethodHandle[0];
    private static final ClassValue<MethodHandle[]> VIA = new ClassValue<>() {
        @Override
        protected MethodHandle[] computeValue(final Class<?> type) {
            if (!type.getName().equals("com.viaversion.viaversion.bukkit.handlers.BukkitEncodeHandler")) {
                return NOT_VIA;
            }
            try {
                final java.lang.reflect.Method connection = type.getMethod("connection");
                final Class<?> user = connection.getReturnType();
                if (!user.getName().equals("com.viaversion.viaversion.api.connection.UserConnection")) {
                    return NOT_VIA;
                }
                final MethodHandles.Lookup lookup = MethodHandles.publicLookup();
                return new MethodHandle[] {
                    lookup.unreflect(connection),
                    lookup.unreflect(user.getMethod("shouldTransformPacket")),
                    lookup.unreflect(user.getMethod("checkClientboundPacket"))
                };
            } catch (final ReflectiveOperationException | RuntimeException e) {
                return NOT_VIA;
            }
        }
    };

    // Handlers that leave writes and flushes to Netty's pass-through defaults (FlowControlHandler controls reads only).
    private static final ClassValue<Boolean> PASSES_WRITES = new ClassValue<>() {
        @Override
        protected Boolean computeValue(final Class<?> type) {
            try {
                final Class<?> write = type.getMethod("write", ChannelHandlerContext.class, Object.class, ChannelPromise.class).getDeclaringClass();
                final Class<?> flush = type.getMethod("flush", ChannelHandlerContext.class).getDeclaringClass();
                return nettyBase(write) && nettyBase(flush);
            } catch (final ReflectiveOperationException | RuntimeException e) {
                return false;
            }
        }
    };

    private static boolean nettyBase(final Class<?> declaring) {
        return declaring == ChannelOutboundHandlerAdapter.class || declaring == ChannelDuplexHandler.class;
    }

    private static boolean isTap(final ChannelHandler handler) {
        return handler instanceof ToIntBiFunction<?, ?> && handler instanceof IntPredicate
            && handler.getClass().getName().endsWith(".PacketEventsEncoder");
    }

    private static boolean isHackfix(final String name, final ChannelHandler handler) {
        return name.equals("hackfix") && handler.getClass().getName().startsWith("net.minecraft.network.Connection$");
    }

    private static final java.util.concurrent.atomic.AtomicInteger REPORTS = new java.util.concurrent.atomic.AtomicInteger();

    private static void report(final String why, final ChannelHandler handler) {
        if (REPORTS.getAndIncrement() < 5) {
            LOGGER.info("[METEUS] Fast packet path off for a connection: {} {}", why, handler.getClass().getName());
        }
    }

    // ---------------------------------------------------------------- one batch

    private static final class Plan implements Consumer<Packet<?>> {
        private final Channel channel;
        private final MeteusFrameCollector collector;
        private final PacketEncoder<?> encoder;
        private final BundlerInfo bundler;
        private final Object[] steps; // outbound order: Via (Object[]{user, check}) or a tap handler
        private final Consumer<Runnable> afterWrite;
        boolean rest;

        private Plan(final Channel channel, final MeteusFrameCollector collector, final PacketEncoder<?> encoder,
                     final BundlerInfo bundler, final Object[] steps) {
            this.channel = channel;
            this.collector = collector;
            this.encoder = encoder;
            this.bundler = bundler;
            this.steps = steps;
            this.afterWrite = collector::runAfterWrite;
        }

        static Plan of(final Channel channel, final MeteusFrameCollector collector) {
            final Map<String, ChannelHandler> handlers = channel.pipeline().toMap(); // head to tail
            int zone = 0; // 0 below the frame encoder, 1 between it and the packet encoder, 2 above the packet encoder
            PacketEncoder<?> encoder = null;
            BundlerInfo bundler = null;
            final ArrayList<Object> steps = new ArrayList<>(2);
            for (final Map.Entry<String, ChannelHandler> entry : handlers.entrySet()) {
                final String name = entry.getKey();
                final ChannelHandler handler = entry.getValue();
                if (zone == 0) {
                    if (handler == collector) {
                        zone = 1;
                    }
                    continue; // below the collector everything sees what it saw before: frames
                }
                if (zone == 1 && "encoder".equals(name)) {
                    if (!(handler instanceof PacketEncoder<?> packetEncoder) || packetEncoder.meteusProtocolInfo().id() != ConnectionProtocol.PLAY) {
                        return null;
                    }
                    encoder = packetEncoder;
                    zone = 2;
                    continue;
                }
                if (!(handler instanceof ChannelOutboundHandler) || PASSES_WRITES.get(handler.getClass())) {
                    continue;
                }
                if (zone == 1) {
                    final MethodHandle[] via = VIA.get(handler.getClass());
                    if (via.length == 3) {
                        try {
                            final Object user = via[0].invoke(handler);
                            if (user == null || (boolean) via[1].invoke(user)) {
                                return null; // ViaVersion translates for this client: the normal path
                            }
                            steps.add(new Object[] {user, via[2]});
                        } catch (final Throwable t) {
                            return null;
                        }
                        continue;
                    }
                    if (isTap(handler)) {
                        steps.add(handler);
                        continue;
                    }
                    report("between the frame and packet encoders:", handler);
                    return null;
                }
                // zone 2
                if (handler instanceof PacketBundleUnpacker unpacker) {
                    bundler = unpacker.meteusBundlerInfo();
                    continue;
                }
                if (isHackfix(name, handler)) {
                    continue;
                }
                report("above the packet encoder:", handler);
                return null;
            }
            if (zone != 2) {
                return null;
            }
            java.util.Collections.reverse(steps); // the handler next to the packet encoder sees the packet first
            return new Plan(channel, collector, encoder, bundler, steps.toArray());
        }

        void write(final Packet<?> packet) {
            if (this.bundler != null) {
                this.bundler.unbundlePacket(packet, this);
            } else {
                this.accept(packet);
            }
        }

        @Override
        public void accept(final Packet<?> packet) {
            if (this.rest) {
                this.channel.write(packet, this.channel.voidPromise());
                return;
            }
            final int result = this.writeOne(packet);
            if (result == DONE) {
                return;
            }
            if (result == NORMAL_REST) {
                this.rest = true;
            }
            this.channel.write(packet, this.channel.voidPromise());
        }

        @SuppressWarnings("unchecked")
        private int writeOne(final Packet<?> packet) {
            if (packet.isTerminal()) {
                return NORMAL_REST; // it reconfigures the pipeline
            }
            final Object[] steps = this.steps;
            for (final Object step : steps) {
                if (step instanceof ToIntBiFunction<?, ?> tap && ((ToIntBiFunction<ByteBuf, Consumer<Runnable>>) tap).applyAsInt(null, null) != 0) {
                    return NORMAL_REST; // PacketEvents is holding writes: they queue there, in order
                }
            }
            final ByteBuf scratch = this.collector.scratch();
            scratch.clear();
            final int length;
            try {
                length = this.encoder.meteusEncodeFast(this.channel, packet, scratch);
            } catch (final Throwable t) {
                return NORMAL_ONE; // the normal path encodes it again and reports the error as before
            }
            if (length < 0) {
                return NORMAL_ONE; // too large: the normal path reports it as before
            }
            ReferenceCountUtil.release(packet); // what the packet encoder does with what it encoded
            for (final Object step : steps) {
                if (step instanceof Object[] via) {
                    try {
                        if (!(boolean) ((MethodHandle) via[1]).invoke(via[0]) || !this.channel.isOpen()) {
                            return DONE; // ViaVersion cancels the packet
                        }
                    } catch (final Throwable t) {
                        return DONE;
                    }
                } else {
                    final int id = peekVarInt(scratch);
                    if (((IntPredicate) step).test(id)) {
                        try {
                            if (((ToIntBiFunction<ByteBuf, Consumer<Runnable>>) step).applyAsInt(scratch, this.afterWrite) != 0) {
                                // it started holding writes while handling: its event did not run, so the packet
                                // and the rest of the batch queue in the pipeline behind it
                                this.rest = true;
                                return NORMAL_REST;
                            }
                        } catch (final Throwable t) {
                            // the pipeline would have failed this write: its void promise reports the error
                            this.channel.pipeline().fireExceptionCaught(t);
                            return DONE;
                        }
                        if (!scratch.isReadable()) {
                            return DONE; // cancelled by a packet listener
                        }
                    }
                }
            }
            try {
                this.collector.appendFrame(scratch);
            } catch (final EncoderException e) {
                this.channel.pipeline().fireExceptionCaught(e); // where the frame encoder's error went
                return DONE;
            }
            this.collector.handOnIfLarge();
            return DONE;
        }
    }

    static int peekVarInt(final ByteBuf buf) {
        int value = 0;
        int index = buf.readerIndex();
        final int end = buf.writerIndex();
        for (int shift = 0; shift < 35 && index < end; shift += 7) {
            final byte b = buf.getByte(index++);
            value |= (b & 127) << shift;
            if ((b & 128) == 0) {
                return value;
            }
        }
        return -1;
    }
}
