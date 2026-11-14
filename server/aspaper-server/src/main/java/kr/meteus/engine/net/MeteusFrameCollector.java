package kr.meteus.engine.net;

import io.netty.buffer.ByteBuf;
import io.netty.channel.ChannelFutureListener;
import io.netty.channel.ChannelHandlerContext;
import io.netty.channel.ChannelOutboundHandlerAdapter;
import io.netty.channel.ChannelPromise;
import io.netty.handler.codec.EncoderException;
import io.netty.util.concurrent.PromiseNotifier;
import java.util.ArrayList;

/**
 * The frame encoder of a connection ("prepender"), collecting frames instead of writing one buffer per packet.
 *
 * <p>Vanilla's {@code Varint21LengthFieldPrepender} copied every packet into a new buffer with its VarInt length,
 * and every one of those buffers then took its own outbound-buffer entry, promise and pass through the handlers
 * below it. Here the frames of all writes until the next flush are appended to one buffer, handed on at the flush
 * (or once it is large, or before anything that is not a frame). The bytes are exactly the bytes the vanilla
 * encoder wrote, in the same order: everything that leaves the connection - packets of the server, of plugins
 * written into the middle of the pipeline (packet listeners), of the fast path in {@link MeteusWire} - passes this
 * one handler, so the order is the order of the calls. Writes with a promise complete when the buffer holding
 * their frame is written, as before.</p>
 *
 * <p>All methods run on the channel's event loop (Netty calls handlers there, and {@link MeteusWire} only calls
 * {@link #appendFrame} from inside an event loop task of the same channel).</p>
 */
public final class MeteusFrameCollector extends ChannelOutboundHandlerAdapter {
    /** -Dmeteus.wire.collect=false restores vanilla's per-packet frame encoder. */
    public static final boolean ENABLED = !"false".equalsIgnoreCase(System.getProperty("meteus.wire.collect"));
    static final int MAX_VARINT21_BYTES = 3;
    private static final int HAND_ON_BYTES = 256 * 1024;
    private static final int INITIAL_BYTES = 4096;

    private ChannelHandlerContext ctx;
    private ByteBuf pending;
    private ChannelPromise pendingPromise; // completes the writes that came with a real promise
    private boolean pendingVoid; // part of pending came with the void promise
    private ArrayList<Runnable> afterWrite; // tasks to run once pending is written (fast path packet listeners)
    private ByteBuf scratch; // encode buffer of the fast path, kept between batches

    @Override
    public void handlerAdded(final ChannelHandlerContext ctx) {
        this.ctx = ctx;
    }

    @Override
    public void write(final ChannelHandlerContext ctx, final Object msg, final ChannelPromise promise) throws Exception {
        if (!(msg instanceof ByteBuf buf)) {
            this.handOn();
            ctx.write(msg, promise);
            return;
        }
        try {
            this.appendFrame(buf);
        } finally {
            buf.release();
        }
        this.addPromise(promise);
        this.handOnIfLarge();
    }

    @Override
    public void flush(final ChannelHandlerContext ctx) {
        this.handOn();
        ctx.flush();
    }

    @Override
    public void close(final ChannelHandlerContext ctx, final ChannelPromise promise) throws Exception {
        // what was written but not flushed is handed on unflushed: the channel fails it at close, as before
        this.handOn();
        ctx.close(promise);
    }

    @Override
    public void handlerRemoved(final ChannelHandlerContext ctx) {
        this.handOn(); // frames collected before a pipeline change still go out, in order
        final ByteBuf scratch = this.scratch;
        if (scratch != null) {
            this.scratch = null;
            scratch.release();
        }
    }

    /**
     * Appends one frame: the VarInt length of {@code payload}'s readable bytes, then those bytes. Same checks and
     * error as vanilla's frame encoder. Does not release {@code payload}.
     */
    public void appendFrame(final ByteBuf payload) {
        final int length = payload.readableBytes();
        final int lengthBytes = varIntSize(length);
        if (lengthBytes > MAX_VARINT21_BYTES) {
            throw new EncoderException("Packet too large: size " + length + " is over 8");
        }
        ByteBuf out = this.pending;
        if (out == null) {
            out = this.pending = this.ctx.alloc().ioBuffer(Math.max(INITIAL_BYTES, length + lengthBytes));
        }
        out.ensureWritable(lengthBytes + length);
        writeVarInt(out, length);
        out.writeBytes(payload, payload.readerIndex(), length);
    }

    /** Hands a large collected buffer on before the next flush (its promises were attached first). */
    public void handOnIfLarge() {
        final ByteBuf out = this.pending;
        if (out != null && out.writerIndex() >= HAND_ON_BYTES) {
            this.handOn();
        }
    }

    /** Fast path frames come with the void promise; anything to run after they are written goes here. */
    public void runAfterWrite(final Runnable task) {
        ArrayList<Runnable> tasks = this.afterWrite;
        if (tasks == null) {
            tasks = this.afterWrite = new ArrayList<>(4);
        }
        tasks.add(task);
    }

    /** The fast path's encode buffer (event loop confined, cleared by the caller). */
    public ByteBuf scratch() {
        ByteBuf scratch = this.scratch;
        if (scratch == null) {
            scratch = this.scratch = this.ctx.alloc().heapBuffer(1024);
        }
        return scratch;
    }

    private void addPromise(final ChannelPromise promise) {
        if (promise.isVoid()) {
            this.pendingVoid = true;
            return;
        }
        ChannelPromise combined = this.pendingPromise;
        if (combined == null) {
            combined = this.pendingPromise = this.ctx.newPromise();
        }
        combined.addListener(new PromiseNotifier<>(promise));
    }

    private void handOn() {
        final ByteBuf out = this.pending;
        final ArrayList<Runnable> tasks = this.afterWrite;
        if (out == null) {
            if (tasks != null) {
                this.afterWrite = null;
                runAll(tasks);
            }
            return;
        }
        this.pending = null;
        this.afterWrite = null;
        ChannelPromise combined = this.pendingPromise;
        this.pendingPromise = null;
        final boolean anyVoid = this.pendingVoid;
        this.pendingVoid = false;
        if (!out.isReadable()) {
            out.release();
            if (combined != null) {
                combined.trySuccess();
            }
            if (tasks != null) {
                runAll(tasks);
            }
            return;
        }
        if (tasks != null) {
            if (combined == null) {
                combined = this.ctx.newPromise();
            }
            combined.addListener(future -> runAll(tasks));
        }
        if (combined == null) {
            this.ctx.write(out, this.ctx.voidPromise());
        } else {
            if (anyVoid) {
                // a failed write of void-promise frames is reported as their own writes would have been
                combined.addListener(ChannelFutureListener.FIRE_EXCEPTION_ON_FAILURE);
            }
            this.ctx.write(out, combined);
        }
    }

    private static void runAll(final ArrayList<Runnable> tasks) {
        for (int i = 0, n = tasks.size(); i < n; ++i) {
            tasks.get(i).run();
        }
    }

    static int varIntSize(final int value) {
        for (int i = 1; i < 5; ++i) {
            if ((value & -1 << i * 7) == 0) {
                return i;
            }
        }
        return 5;
    }

    static void writeVarInt(final ByteBuf out, int value) {
        while ((value & -128) != 0) {
            out.writeByte(value & 127 | 128);
            value >>>= 7;
        }
        out.writeByte(value);
    }
}
