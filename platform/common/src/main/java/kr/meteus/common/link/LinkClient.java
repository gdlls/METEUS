package kr.meteus.common.link;

import com.google.gson.JsonObject;
import java.io.IOException;
import java.net.InetAddress;
import java.net.InetSocketAddress;
import java.net.Socket;
import java.util.Base64;
import java.util.Map;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.atomic.AtomicReference;
import java.util.function.Consumer;

/**
 * Backend side of the control link: connects to the proxy on loopback, answers the challenge and
 * reconnects with backoff (1 s up to 10 s) whenever the link drops, so a proxy restart is picked
 * up on its own.
 */
public final class LinkClient implements AutoCloseable {
    public interface Listener {
        void connected(LinkConnection connection);

        void disconnected();
    }

    private final int port;
    private final byte[] secret;
    private final LinkServer.Peer self;
    private final Map<String, LinkConnection.Handler> handlers;
    private final Listener listener;
    private final Consumer<Throwable> onError;
    private final AtomicReference<LinkConnection> current = new AtomicReference<>();
    private volatile boolean closed;
    private final Thread thread;

    public LinkClient(int port, byte[] secret, LinkServer.Peer self, Map<String, LinkConnection.Handler> handlers,
                      Listener listener, Consumer<Throwable> onError) {
        this.port = port;
        this.secret = secret.clone();
        this.self = self;
        this.handlers = new java.util.concurrent.ConcurrentHashMap<>(handlers);
        this.listener = listener;
        this.onError = onError;
        this.thread = Thread.ofVirtual().name("meteus-link-client").start(this::run);
    }

    /**
     * Adds a message handler after the client was built. Modules register their own messages at enable
     * time (the PvP hub answers the proxy's "lobby.decide"), which is later than construction.
     */
    public void on(String type, LinkConnection.Handler handler) {
        this.handlers.put(type, handler);
    }

    public boolean isConnected() {
        LinkConnection connection = current.get();
        return connection != null && connection.isOpen();
    }

    /** Sends when connected; returns false (message dropped) while the link is down. */
    public boolean send(String type, JsonObject body) {
        LinkConnection connection = current.get();
        if (connection == null || !connection.isOpen()) return false;
        try {
            connection.send(type, body);
            return true;
        } catch (LinkConnection.LinkClosedException e) {
            return false;
        }
    }

    public CompletableFuture<LinkMessage> request(String type, JsonObject body) {
        LinkConnection connection = current.get();
        if (connection == null || !connection.isOpen()) {
            return CompletableFuture.failedFuture(new LinkConnection.LinkClosedException("proxy", null));
        }
        return connection.request(type, body);
    }

    private void run() {
        long backoff = 1_000;
        boolean reported = false;
        while (!closed) {
            LinkConnection connection = null;
            try (Socket socket = new Socket()) {
                socket.connect(new InetSocketAddress(InetAddress.getLoopbackAddress(), port), 2_000);
                socket.setSoTimeout(5_000);
                connection = new LinkConnection(socket);
                LinkMessage challenge = connection.read();
                if (!challenge.type().equals("challenge")) throw new IOException("expected challenge");
                byte[] nonce = Base64.getDecoder().decode(challenge.body().get("nonce").getAsString());
                JsonObject hello = new JsonObject();
                hello.addProperty("instance", self.instance());
                hello.addProperty("role", self.role());
                hello.addProperty("port", self.port());
                hello.addProperty("mac", Base64.getEncoder().encodeToString(LinkServer.mac(secret, nonce, self.instance())));
                connection.write(LinkMessage.of("hello", hello));
                LinkMessage welcome = connection.read();
                if (!welcome.type().equals("welcome")) throw new IOException("proxy refused the control link");
                connection.peer("proxy");
                connection.keepAlive();
                current.set(connection);
                backoff = 1_000;
                reported = false;
                listener.connected(connection);
                try {
                    connection.readLoop(handlers, onError);
                } finally {
                    current.compareAndSet(connection, null);
                    listener.disconnected();
                }
            } catch (IOException | RuntimeException e) {
                // The proxy may simply not be up yet; report the first failure of a streak only.
                if (!reported && !closed) onError.accept(e);
                reported = true;
            } finally {
                if (connection != null) connection.close();
            }
            if (closed) break;
            try {
                Thread.sleep(backoff);
            } catch (InterruptedException e) {
                break;
            }
            backoff = Math.min(10_000, backoff * 2);
        }
    }

    /** Sends what is queued (a last status, say) for at most {@code timeout}, then closes. */
    public void closeGracefully(java.time.Duration timeout) {
        closed = true;
        LinkConnection connection = current.getAndSet(null);
        if (connection != null) connection.flushAndClose(timeout);
        thread.interrupt();
    }

    @Override
    public void close() {
        closed = true;
        LinkConnection connection = current.getAndSet(null);
        if (connection != null) connection.close();
        thread.interrupt();
    }
}
