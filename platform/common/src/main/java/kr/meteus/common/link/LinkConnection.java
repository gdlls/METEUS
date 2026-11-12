package kr.meteus.common.link;

import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import java.io.BufferedInputStream;
import java.io.BufferedOutputStream;
import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.EOFException;
import java.io.IOException;
import java.net.InetAddress;
import java.net.Socket;
import java.net.SocketTimeoutException;
import java.nio.charset.StandardCharsets;
import java.time.Duration;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.CompletionStage;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.Executors;
import java.util.concurrent.LinkedBlockingQueue;
import java.util.concurrent.ScheduledExecutorService;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.TimeoutException;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.concurrent.atomic.AtomicLong;
import java.util.function.Consumer;

/**
 * Both ends of an authenticated link: frames are a 4-byte big-endian length and UTF-8 JSON.
 *
 * <p>Reading happens on one virtual thread. Writing never blocks the caller: frames go into a
 * per-connection queue that a writer thread drains, so a backend that stops reading cannot stall
 * the proxy (or a server thread) that sends to it; a queue that grows past {@link #MAX_QUEUED_BYTES}
 * means the peer is stuck and the link is closed (the backend reconnects by itself).
 *
 * <p>Once {@link #keepAlive()} is called the connection sends a {@code ping} every
 * {@link #PING_INTERVAL} and gives up on a peer it has heard nothing from for {@link #READ_TIMEOUT},
 * so a half-dead link (a frozen process, a dropped socket) is noticed in seconds instead of never.
 * Requests wait for a reply with the same id for {@link #REQUEST_TIMEOUT}.
 */
public final class LinkConnection implements AutoCloseable {
    public static final int MAX_FRAME = 1 << 20;
    public static final long MAX_QUEUED_BYTES = 16L << 20;
    public static final Duration REQUEST_TIMEOUT = Duration.ofSeconds(2);
    public static final Duration PING_INTERVAL = Duration.ofSeconds(2);
    public static final Duration READ_TIMEOUT = Duration.ofSeconds(10);
    static final String PING = "ping";

    private static final byte[] PING_FRAME = LinkMessage.of(PING, new JsonObject()).encode();
    private static final byte[] POISON = new byte[0];
    private static final Set<LinkConnection> ALIVE = ConcurrentHashMap.newKeySet();
    private static final ScheduledExecutorService HEARTBEAT = Executors.newSingleThreadScheduledExecutor(r -> {
        Thread thread = new Thread(r, "meteus-link-heartbeat");
        thread.setDaemon(true);
        return thread;
    });

    static {
        HEARTBEAT.scheduleAtFixedRate(() -> {
            for (LinkConnection connection : ALIVE) {
                try {
                    connection.writeFrame(PING_FRAME);
                } catch (RuntimeException ignored) {
                    // closed meanwhile; its read loop removes it
                }
            }
        }, PING_INTERVAL.toMillis(), PING_INTERVAL.toMillis(), TimeUnit.MILLISECONDS);
    }

    /**
     * Handles a message on the link's read thread. The returned stage completes with the reply body
     * for a request (null for none); work for a game thread must be scheduled, not awaited here.
     */
    @FunctionalInterface
    public interface Handler {
        CompletionStage<JsonObject> handle(LinkConnection connection, LinkMessage message) throws Exception;
    }

    @FunctionalInterface
    public interface SyncHandler {
        JsonObject handle(LinkConnection connection, LinkMessage message) throws Exception;
    }

    /** A handler that answers right away on the read thread (cheap work only). */
    public static Handler sync(SyncHandler handler) {
        return (connection, message) -> CompletableFuture.completedFuture(handler.handle(connection, message));
    }

    private final Socket socket;
    private final DataInputStream in;
    private final DataOutputStream out;
    private final LinkedBlockingQueue<byte[]> outbox = new LinkedBlockingQueue<>();
    private final AtomicLong queuedBytes = new AtomicLong();
    private final AtomicLong ids = new AtomicLong();
    private final Map<Long, CompletableFuture<LinkMessage>> pending = new ConcurrentHashMap<>();
    private final AtomicBoolean closed = new AtomicBoolean();
    private volatile String peer = "?";

    LinkConnection(Socket socket) throws IOException {
        this.socket = socket;
        socket.setTcpNoDelay(true);
        this.in = new DataInputStream(new BufferedInputStream(socket.getInputStream()));
        this.out = new DataOutputStream(new BufferedOutputStream(socket.getOutputStream(), 1 << 16));
        Thread.ofVirtual().name("meteus-link-writer").start(this::writeLoop);
    }

    public String peer() {
        return peer;
    }

    void peer(String peer) {
        this.peer = peer;
    }

    /** The address the peer connected from (loopback on one host). */
    public InetAddress remoteAddress() {
        return socket.getInetAddress();
    }

    public boolean isOpen() {
        return !closed.get();
    }

    /** Starts the heartbeat and the read timeout; called once the handshake is done. */
    void keepAlive() throws IOException {
        socket.setSoTimeout((int) READ_TIMEOUT.toMillis());
        ALIVE.add(this);
    }

    public void send(String type, JsonObject body) {
        write(LinkMessage.of(type, body));
    }

    public CompletableFuture<LinkMessage> request(String type, JsonObject body) {
        long id = ids.incrementAndGet();
        CompletableFuture<LinkMessage> future = new CompletableFuture<>();
        pending.put(id, future);
        future.orTimeout(REQUEST_TIMEOUT.toMillis(), TimeUnit.MILLISECONDS)
            .whenComplete((reply, error) -> pending.remove(id));
        try {
            write(new LinkMessage(type, id, 0, body == null ? new JsonObject() : body));
        } catch (RuntimeException e) {
            future.completeExceptionally(e);
        }
        return future;
    }

    void reply(LinkMessage to, JsonObject body) {
        write(new LinkMessage(to.type(), 0, to.id(), body));
    }

    void write(LinkMessage message) {
        writeFrame(message.encode());
    }

    /**
     * Queues an already encoded frame (a broadcast encodes once for every backend). Never blocks;
     * throws {@link LinkClosedException} when the link is closed or the peer has stopped reading.
     */
    void writeFrame(byte[] frame) {
        if (closed.get()) throw new LinkClosedException(peer, null);
        if (queuedBytes.addAndGet(frame.length) > MAX_QUEUED_BYTES) {
            close();
            throw new LinkClosedException(peer, new IOException("peer is not reading (" + MAX_QUEUED_BYTES + " bytes queued)"));
        }
        outbox.add(frame);
    }

    private void writeLoop() {
        List<byte[]> batch = new ArrayList<>(64);
        try {
            while (true) {
                byte[] first = outbox.take();
                if (first == POISON) return;
                batch.add(first);
                outbox.drainTo(batch, 255);
                long bytes = 0;
                boolean stop = false;
                for (byte[] frame : batch) {
                    if (frame == POISON) {
                        stop = true;
                        break;
                    }
                    out.write(frame);
                    bytes += frame.length;
                }
                out.flush();
                queuedBytes.addAndGet(-bytes);
                batch.clear();
                if (stop) return;
            }
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
        } catch (IOException e) {
            close();
        }
    }

    /** Waits (at most {@code timeout}) until everything queued is on the wire, then closes. */
    public void flushAndClose(Duration timeout) {
        long deadline = System.nanoTime() + timeout.toNanos();
        while (!closed.get() && queuedBytes.get() > 0 && System.nanoTime() < deadline) {
            try {
                Thread.sleep(5);
            } catch (InterruptedException e) {
                Thread.currentThread().interrupt();
                break;
            }
        }
        close();
    }

    LinkMessage read() throws IOException {
        int length = in.readInt();
        if (length < 2 || length > MAX_FRAME) throw new IOException("bad link frame length " + length);
        byte[] bytes = in.readNBytes(length);
        if (bytes.length != length) throw new EOFException();
        return LinkMessage.fromJson(JsonParser.parseString(new String(bytes, StandardCharsets.UTF_8)).getAsJsonObject());
    }

    /** Reads until the socket closes, dispatching messages to {@code handlers} by type. */
    void readLoop(Map<String, Handler> handlers, Consumer<Throwable> onError) {
        try {
            while (!closed.get()) {
                LinkMessage message = read();
                if (message.isReply()) {
                    CompletableFuture<LinkMessage> future = pending.remove(message.replyTo());
                    if (future != null) future.complete(message);
                    continue;
                }
                if (PING.equals(message.type())) continue; // heartbeat: receiving it is the point
                Handler handler = handlers.get(message.type());
                if (handler == null) {
                    onError.accept(new IllegalStateException("no handler for link message " + message.type() + " from " + peer));
                    continue;
                }
                CompletionStage<JsonObject> stage;
                try {
                    stage = handler.handle(this, message);
                } catch (Exception e) {
                    stage = CompletableFuture.failedFuture(e);
                }
                stage.whenComplete((result, error) -> {
                    if (error != null) onError.accept(error);
                    if (message.id() == 0 || closed.get()) return;
                    JsonObject body = result == null ? new JsonObject() : result;
                    if (error != null) {
                        body = new JsonObject();
                        body.addProperty("error", String.valueOf(error.getMessage()));
                    }
                    try {
                        reply(message, body);
                    } catch (LinkClosedException ignored) {
                        // the peer went away while we were answering
                    }
                });
            }
        } catch (EOFException e) {
            // the peer closed the link (a server stopping, the operator console finishing): not an error
        } catch (SocketTimeoutException e) {
            if (!closed.get()) onError.accept(new IOException("control link to " + peer + " timed out (no data for " + READ_TIMEOUT.toSeconds() + " s)"));
        } catch (IOException e) {
            if (!closed.get()) onError.accept(e);
        } finally {
            close();
        }
    }

    @Override
    public void close() {
        if (!closed.compareAndSet(false, true)) return;
        ALIVE.remove(this);
        outbox.clear();
        outbox.add(POISON);
        try {
            socket.close();
        } catch (IOException ignored) {
            // closing anyway
        }
        pending.values().forEach(f -> f.completeExceptionally(new LinkClosedException(peer, null)));
        pending.clear();
    }

    public static boolean isTimeout(Throwable error) {
        Throwable cause = error;
        while (cause != null) {
            if (cause instanceof TimeoutException) return true;
            cause = cause.getCause();
        }
        return false;
    }

    public static final class LinkClosedException extends RuntimeException {
        LinkClosedException(String peer, Throwable cause) {
            super("control link to " + peer + " is closed", cause);
        }
    }
}
