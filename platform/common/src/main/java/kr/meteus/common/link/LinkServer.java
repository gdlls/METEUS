package kr.meteus.common.link;

import com.google.gson.JsonObject;
import java.io.IOException;
import java.net.InetAddress;
import java.net.InetSocketAddress;
import java.net.ServerSocket;
import java.net.Socket;
import java.net.SocketTimeoutException;
import java.nio.charset.StandardCharsets;
import java.security.GeneralSecurityException;
import java.security.MessageDigest;
import java.security.SecureRandom;
import java.util.Base64;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;
import java.util.function.Consumer;
import javax.crypto.Mac;
import javax.crypto.spec.SecretKeySpec;

/**
 * Proxy side of the control link: listens on loopback, authenticates each backend with an HMAC of a
 * random challenge (key = the forwarding secret) and keeps one connection per instance id; a new
 * connection for the same instance replaces the old one (backend restart).
 */
public final class LinkServer implements AutoCloseable {
    /** Backend identity sent in the hello message. */
    public record Peer(String instance, String role, int port) {}

    public interface Listener {
        void connected(Peer peer, LinkConnection connection);

        void disconnected(Peer peer, LinkConnection connection);
    }

    private final ServerSocket socket;
    private final byte[] secret;
    private final Map<String, LinkConnection.Handler> handlers;
    private final Listener listener;
    private final Consumer<Throwable> onError;
    private final Map<String, LinkConnection> connections = new ConcurrentHashMap<>();
    private final Map<LinkConnection, Peer> peers = new ConcurrentHashMap<>();
    private final SecureRandom random = new SecureRandom();

    public LinkServer(int port, byte[] secret, Map<String, LinkConnection.Handler> handlers, Listener listener,
                      Consumer<Throwable> onError) throws IOException {
        this.socket = new ServerSocket();
        this.socket.setReuseAddress(true);
        this.socket.bind(new InetSocketAddress(InetAddress.getLoopbackAddress(), port));
        this.secret = secret.clone();
        this.handlers = Map.copyOf(handlers);
        this.listener = listener;
        this.onError = onError;
        Thread.ofVirtual().name("meteus-link-accept").start(this::acceptLoop);
    }

    /** The bound port (useful when constructed with port 0). */
    public int port() {
        return socket.getLocalPort();
    }

    public LinkConnection connection(String instance) {
        return connections.get(instance);
    }

    public Map<String, LinkConnection> connections() {
        return Map.copyOf(connections);
    }

    public Peer peer(LinkConnection connection) {
        return peers.get(connection);
    }

    /** Sends {@code type} to every connected backend, encoding the frame once. */
    public void broadcast(String type, JsonObject body) {
        if (connections.isEmpty()) return;
        byte[] frame = LinkMessage.of(type, body).encode();
        for (LinkConnection connection : connections.values()) {
            try {
                connection.writeFrame(frame);
            } catch (LinkConnection.LinkClosedException ignored) {
                // dropped below by its read loop
            }
        }
    }

    private void acceptLoop() {
        while (!socket.isClosed()) {
            try {
                Socket client = socket.accept();
                Thread.ofVirtual().name("meteus-link-peer").start(() -> serve(client));
            } catch (IOException e) {
                if (!socket.isClosed()) onError.accept(e);
            }
        }
    }

    private void serve(Socket client) {
        LinkConnection connection = null;
        Peer peer;
        try {
            client.setSoTimeout(5_000); // the handshake must finish quickly
            connection = new LinkConnection(client);
            byte[] nonce = new byte[32];
            random.nextBytes(nonce);
            JsonObject challenge = new JsonObject();
            challenge.addProperty("nonce", Base64.getEncoder().encodeToString(nonce));
            connection.write(LinkMessage.of("challenge", challenge));
            LinkMessage hello = connection.read();
            if (!hello.type().equals("hello")) throw new IOException("expected hello");
            JsonObject body = hello.body();
            peer = new Peer(body.get("instance").getAsString(), body.get("role").getAsString(), body.get("port").getAsInt());
            byte[] expected = mac(secret, nonce, peer.instance());
            byte[] given = Base64.getDecoder().decode(body.get("mac").getAsString());
            if (!MessageDigest.isEqual(expected, given)) {
                connection.close();
                client.close();
                onError.accept(new SecurityException("control link: bad credentials from " + client.getRemoteSocketAddress()));
                return;
            }
            connection.peer(peer.instance());
            connection.write(LinkMessage.of("welcome", new JsonObject()));
            connection.keepAlive();
        } catch (IOException | RuntimeException e) {
            if (connection != null) connection.close();
            try {
                client.close();
            } catch (IOException ignored) {
                // nothing to do
            }
            if (!(e instanceof SocketTimeoutException)) onError.accept(e);
            return;
        }
        peers.put(connection, peer);
        LinkConnection previous = connections.put(peer.instance(), connection);
        if (previous != null) previous.close();
        listener.connected(peer, connection);
        try {
            connection.readLoop(handlers, onError);
        } finally {
            peers.remove(connection);
            connections.remove(peer.instance(), connection);
            listener.disconnected(peer, connection);
        }
    }

    static byte[] mac(byte[] secret, byte[] nonce, String instance) {
        try {
            Mac mac = Mac.getInstance("HmacSHA256");
            mac.init(new SecretKeySpec(secret, "HmacSHA256"));
            mac.update(nonce);
            mac.update((byte) '|');
            mac.update(instance.getBytes(StandardCharsets.UTF_8));
            return mac.doFinal();
        } catch (GeneralSecurityException e) {
            throw new IllegalStateException(e);
        }
    }

    @Override
    public void close() throws IOException {
        socket.close();
        connections.values().forEach(LinkConnection::close);
    }
}
