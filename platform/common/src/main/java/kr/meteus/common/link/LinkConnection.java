package kr.meteus.common.link;

import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import java.io.BufferedInputStream;
import java.io.BufferedOutputStream;
import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.EOFException;
import java.io.IOException;
import java.net.Socket;
import java.nio.charset.StandardCharsets;
import java.time.Duration;
import java.util.Map;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.CompletionStage;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.TimeoutException;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.concurrent.atomic.AtomicLong;
import java.util.function.Consumer;

/**
 * Both ends of an authenticated link: frames are a 4-byte big-endian length and UTF-8 JSON.
 * Reading happens on one virtual thread; writes are serialized. Requests wait for a reply with
 * the same id for {@link #REQUEST_TIMEOUT}.
 */
public final class LinkConnection implements AutoCloseable {
    public static final int MAX_FRAME = 1 << 20;
    public static final Duration REQUEST_TIMEOUT = Duration.ofSeconds(2);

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
    private final AtomicLong ids = new AtomicLong();
    private final Map<Long, CompletableFuture<LinkMessage>> pending = new ConcurrentHashMap<>();
    private final AtomicBoolean closed = new AtomicBoolean();
    private volatile String peer = "?";

    LinkConnection(Socket socket) throws IOException {
        this.socket = socket;
        socket.setTcpNoDelay(true);
        this.in = new DataInputStream(new BufferedInputStream(socket.getInputStream()));
        this.out = new DataOutputStream(new BufferedOutputStream(socket.getOutputStream()));
    }

    public String peer() {
        return peer;
    }

    void peer(String peer) {
        this.peer = peer;
    }

    public boolean isOpen() {
        return !closed.get();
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
        byte[] bytes = message.toJson().toString().getBytes(StandardCharsets.UTF_8);
        if (bytes.length > MAX_FRAME) throw new IllegalArgumentException("link frame too large: " + message.type());
        synchronized (out) {
            try {
                out.writeInt(bytes.length);
                out.write(bytes);
                out.flush();
            } catch (IOException e) {
                close();
                throw new LinkClosedException(peer, e);
            }
        }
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
        } catch (IOException e) {
            if (!closed.get()) onError.accept(e);
        } finally {
            close();
        }
    }

    @Override
    public void close() {
        if (!closed.compareAndSet(false, true)) return;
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
