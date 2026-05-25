package org.qoneq.minestom.proxy;

import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.io.PushbackInputStream;
import java.net.InetSocketAddress;
import java.net.ServerSocket;
import java.net.Socket;
import java.time.Duration;
import java.util.Optional;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.atomic.AtomicBoolean;

public final class MeteusTcpProxy {
    private final ProxyRuntimeConfig config;
    private final BackendRegistry registry;
    private final AtomicBoolean running = new AtomicBoolean(true);

    public MeteusTcpProxy(ProxyRuntimeConfig config) {
        this.config = config;
        this.registry = new BackendRegistry(config.backends(), config.connectTimeout());
    }

    public void start() throws IOException {
        startHealthChecks(config.healthInterval());
        registry.checkHealth();

        try (ServerSocket serverSocket = new ServerSocket()) {
            serverSocket.bind(new InetSocketAddress(config.bindHost(), config.bindPort()));
            System.out.println("[METEUS-PROXY] Listening on " + config.bindHost() + ":" + config.bindPort());
            System.out.println("[METEUS-PROXY] Backends:" + System.lineSeparator() + registry.describe());

            while (running.get()) {
                Socket client = serverSocket.accept();
                Thread.startVirtualThread(() -> handleClient(client));
            }
        }
    }

    public void stop() {
        running.set(false);
    }

    private void startHealthChecks(Duration interval) {
        Thread.startVirtualThread(() -> {
            while (running.get()) {
                registry.checkHealth();
                try {
                    Thread.sleep(interval);
                } catch (InterruptedException e) {
                    Thread.currentThread().interrupt();
                    return;
                }
            }
        });
    }

    private void handleClient(Socket client) {
        Optional<BackendEndpoint> selected = registry.select(config.defaultBackendGroup());
        if (selected.isEmpty()) {
            closeQuietly(client);
            return;
        }

        BackendEndpoint backend = selected.get();
        backend.incrementConnections();

        try (Socket clientSocket = client; Socket backendSocket = new Socket()) {
            clientSocket.setTcpNoDelay(true);
            backendSocket.setTcpNoDelay(true);
            backendSocket.connect(backend.address(), config.connectTimeoutMillis());

            PushbackInputStream clientInput = new PushbackInputStream(clientSocket.getInputStream(), 256);
            HaproxyProtocol.ProxyHeader proxyHeader = config.haproxyProtocol()
                    ? HaproxyProtocol.consumeIfPresent(clientInput)
                    : HaproxyProtocol.ProxyHeader.absent();

            if (proxyHeader.present()) {
                System.out.println("[METEUS-PROXY] " + proxyHeader.sourceAddress() + ":" + proxyHeader.sourcePort()
                        + " -> " + backend.id());
            }

            bridge(clientInput, clientSocket.getOutputStream(), backendSocket.getInputStream(), backendSocket.getOutputStream());
        } catch (IOException ignored) {
            backend.healthy(false);
        } finally {
            backend.decrementConnections();
        }
    }

    private void bridge(InputStream clientInput, OutputStream clientOutput,
                        InputStream backendInput, OutputStream backendOutput) {
        CountDownLatch latch = new CountDownLatch(1);
        Thread clientToBackend = Thread.startVirtualThread(() -> copyUntilClosed(clientInput, backendOutput, latch));
        Thread backendToClient = Thread.startVirtualThread(() -> copyUntilClosed(backendInput, clientOutput, latch));

        try {
            latch.await();
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
        } finally {
            clientToBackend.interrupt();
            backendToClient.interrupt();
        }
    }

    private void copyUntilClosed(InputStream input, OutputStream output, CountDownLatch latch) {
        byte[] buffer = new byte[8192];
        try {
            int read;
            while ((read = input.read(buffer)) != -1) {
                output.write(buffer, 0, read);
                output.flush();
            }
        } catch (IOException ignored) {
        } finally {
            latch.countDown();
        }
    }

    private static void closeQuietly(Socket socket) {
        try {
            socket.close();
        } catch (IOException ignored) {
        }
    }
}
