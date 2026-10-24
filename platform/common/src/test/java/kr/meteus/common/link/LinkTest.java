package kr.meteus.common.link;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertTrue;

import com.google.gson.JsonObject;
import java.nio.charset.StandardCharsets;
import java.util.List;
import java.util.Map;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.CopyOnWriteArrayList;
import java.util.concurrent.TimeUnit;
import java.util.function.BooleanSupplier;
import org.junit.jupiter.api.Test;

class LinkTest {
    private static final byte[] SECRET = "test-secret".getBytes(StandardCharsets.UTF_8);

    private static void await(BooleanSupplier condition) throws InterruptedException {
        long deadline = System.nanoTime() + TimeUnit.SECONDS.toNanos(15);
        while (!condition.getAsBoolean()) {
            if (System.nanoTime() > deadline) throw new AssertionError("condition not met in time");
            Thread.sleep(20);
        }
    }

    private static Map<String, LinkConnection.Handler> echo() {
        return Map.of("echo", LinkConnection.sync((c, m) -> {
            JsonObject reply = new JsonObject();
            reply.addProperty("said", m.body().get("say").getAsString());
            return reply;
        }), "later", (c, m) -> CompletableFuture.supplyAsync(() -> {
            JsonObject reply = new JsonObject();
            reply.addProperty("done", true);
            return reply;
        }, CompletableFuture.delayedExecutor(100, TimeUnit.MILLISECONDS)));
    }

    private static LinkServer server(int port, List<String> events, List<Throwable> errors) throws Exception {
        return new LinkServer(port, SECRET, echo(), new LinkServer.Listener() {
            public void connected(LinkServer.Peer peer, LinkConnection connection) { events.add("+" + peer.instance()); }
            public void disconnected(LinkServer.Peer peer, LinkConnection connection) { events.add("-" + peer.instance()); }
        }, errors::add);
    }

    private static LinkClient client(int port, byte[] secret, List<Throwable> errors) {
        return new LinkClient(port, secret, new LinkServer.Peer("lobby-1", "lobby", 25611), echo(), new LinkClient.Listener() {
            public void connected(LinkConnection connection) { }
            public void disconnected() { }
        }, errors::add);
    }

    @Test
    void requestsGetRepliesBothWays() throws Exception {
        List<String> events = new CopyOnWriteArrayList<>();
        List<Throwable> errors = new CopyOnWriteArrayList<>();
        try (LinkServer server = server(0, events, errors); LinkClient client = client(server.port(), SECRET, errors)) {
            await(client::isConnected);
            await(() -> events.contains("+lobby-1"));
            JsonObject say = new JsonObject();
            say.addProperty("say", "안녕");
            assertEquals("안녕", client.request("echo", say).get(3, TimeUnit.SECONDS).body().get("said").getAsString());
            assertEquals("안녕", server.connection("lobby-1").request("echo", say).get(3, TimeUnit.SECONDS).body().get("said").getAsString());
            assertTrue(client.request("later", new JsonObject()).get(3, TimeUnit.SECONDS).body().get("done").getAsBoolean());
            assertEquals(LinkServer.Peer.class, server.peer(server.connection("lobby-1")).getClass());
        }
    }

    @Test
    void wrongSecretIsRefused() throws Exception {
        List<String> events = new CopyOnWriteArrayList<>();
        List<Throwable> errors = new CopyOnWriteArrayList<>();
        try (LinkServer server = server(0, events, errors);
             LinkClient client = client(server.port(), "wrong".getBytes(StandardCharsets.UTF_8), new CopyOnWriteArrayList<>())) {
            await(() -> errors.stream().anyMatch(e -> e instanceof SecurityException));
            assertFalse(client.isConnected());
            assertTrue(events.isEmpty());
        }
    }

    @Test
    void clientReconnectsAfterProxyRestart() throws Exception {
        List<String> events = new CopyOnWriteArrayList<>();
        List<Throwable> errors = new CopyOnWriteArrayList<>();
        LinkServer first = server(0, events, errors);
        int port = first.port();
        try (LinkClient client = client(port, SECRET, new CopyOnWriteArrayList<>())) {
            await(client::isConnected);
            first.close();
            await(() -> !client.isConnected());
            try (LinkServer second = server(port, events, errors)) {
                await(client::isConnected);
                await(() -> second.connection("lobby-1") != null);
            }
        }
    }

    @Test
    void abruptDisconnectCleansUpAndAllowsReconnect() throws Exception {
        List<String> events = new CopyOnWriteArrayList<>();
        List<Throwable> errors = new CopyOnWriteArrayList<>();
        try (LinkServer server = server(0, events, errors)) {
            LinkClient client = client(server.port(), SECRET, new CopyOnWriteArrayList<>());
            await(client::isConnected);
            await(() -> events.contains("+lobby-1"));
            LinkConnection conn1 = server.connection("lobby-1");
            client.close();
            await(() -> !client.isConnected());
            await(() -> events.contains("-lobby-1"));
            long disconnectCount = events.stream().filter(e -> e.equals("-lobby-1")).count();
            assertEquals(1, disconnectCount);
            assertEquals(null, server.connection("lobby-1"));

            try (LinkClient client2 = client(server.port(), SECRET, new CopyOnWriteArrayList<>())) {
                await(client2::isConnected);
                await(() -> events.stream().filter(e -> e.equals("+lobby-1")).count() == 2);
                LinkConnection conn2 = server.connection("lobby-1");
                assertTrue(conn2 != null && conn2 != conn1);
            }
        }
    }
}
