package org.qoneq.minestom.proxy;

import net.minestom.server.entity.Player;
import net.minestom.server.event.player.AsyncPlayerPreLoginEvent;
import net.minestom.server.item.Material;
import net.minestom.server.network.plugin.LoginPlugin;
import org.qoneq.minestom.i18n.Messages;
import org.qoneq.minestom.kit.PVPKit;
import org.qoneq.minestom.util.MessageUtils;

import java.nio.ByteBuffer;
import java.util.Collection;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;

public final class ClientProtocolRegistry {
    public static final String LOGIN_CHANNEL = "meteus:client_version";
    private static final int PROTOCOL_1_21 = 767;
    /** Hard minimum: 1.20.4 (protocol 765). Anything below is refused at login. */
    private static final int MIN_PROTOCOL = 765;

    private static final ConcurrentHashMap<UUID, ClientProtocolInfo> PROTOCOLS = new ConcurrentHashMap<>();
    private static volatile ProxyMode proxyMode = ProxyMode.NONE;

    private ClientProtocolRegistry() {
    }

    public static void configure(ProxySettings settings) {
        proxyMode = settings.mode();
    }

    public static void capture(AsyncPlayerPreLoginEvent event) {
        UUID uuid = event.getGameProfile().uuid();
        int backendProtocol = event.getConnection().getProtocolVersion();

        if (!usesProxyBridge()) {
            // Direct connection (no proxy): the backend sees the client's real protocol version.
            PROTOCOLS.put(uuid, new ClientProtocolInfo(backendProtocol, VersionKnowledge.DIRECT));
            if (backendProtocol < MIN_PROTOCOL) {
                event.getConnection().kick(belowMinVersionMessage());
            }
            return;
        }

        // Behind the Via proxy the backend connection always reports the backend's own protocol
        // (Via translates everything to it), so the *real* client version only arrives over the
        // bridge channel. We capture it without blocking the login thread, and refuse the connection
        // the moment the bridge reports a version below the 1.20.4 floor. If the bridge never answers
        // (transient hiccup / direct backend hit) the login proceeds — availability over strictness.
        PROTOCOLS.put(uuid, new ClientProtocolInfo(backendProtocol, VersionKnowledge.UNKNOWN));
        var connection = event.getConnection();
        event.sendPluginRequest(LOGIN_CHANNEL, new byte[0]).thenAccept(response -> {
            ClientProtocolInfo bridged = parseBridgeResponse(response);
            if (bridged != null) {
                PROTOCOLS.put(uuid, bridged);
                if (bridged.protocolVersion() < MIN_PROTOCOL) {
                    connection.kick(belowMinVersionMessage());
                }
            }
        }).exceptionally(throwable -> null);
    }

    private static net.kyori.adventure.text.Component belowMinVersionMessage() {
        return net.kyori.adventure.text.serializer.legacy.LegacyComponentSerializer.legacyAmpersand().deserialize("§c§l지원하지 않는 버전입니다\n\n"
                + "§7이 서버는 §f1.20.4 이상§7만 접속할 수 있습니다.\n"
                + "§7클라이언트를 §f1.20.4 ~ 1.21.11§7 사이로 맞춰주세요.");
    }

    public static void forget(UUID uuid) {
        PROTOCOLS.remove(uuid);
    }

    public static ClientProtocolInfo info(Player player) {
        ClientProtocolInfo info = PROTOCOLS.get(player.getUuid());
        if (info != null) {
            return info;
        }
        return new ClientProtocolInfo(player.getPlayerConnection().getProtocolVersion(), VersionKnowledge.DIRECT);
    }

    public static boolean supportsKit(Player player, PVPKit kit) {
        return unsupportedReason(player, kit) == null;
    }

    public static boolean ensureKitSupported(Player player, PVPKit kit) {
        String reason = unsupportedReason(player, kit);
        if (reason == null) {
            return true;
        }
        player.sendMessage(net.kyori.adventure.text.serializer.legacy.LegacyComponentSerializer.legacyAmpersand().deserialize("§c" + reason));
        return false;
    }

    public static boolean ensureKitSupported(Player requester, Player target, PVPKit kit) {
        if (!ensureKitSupported(requester, kit)) {
            return false;
        }

        String targetReason = unsupportedReason(target, kit);
        if (targetReason == null) {
            return true;
        }

        requester.sendMessage(net.kyori.adventure.text.serializer.legacy.LegacyComponentSerializer.legacyAmpersand().deserialize(Messages.fmt(Messages.langOf(requester),
                "kit.block.other", target.getUsername(), kit.getDisplayName(), targetReason)));
        if (!requester.getUuid().equals(target.getUuid())) {
            target.sendMessage(net.kyori.adventure.text.serializer.legacy.LegacyComponentSerializer.legacyAmpersand().deserialize(Messages.fmt(Messages.langOf(target),
                    "kit.block.other_warn", requester.getUsername(), kit.getDisplayName())));
        }
        return false;
    }

    public static boolean ensureKitSupported(Player requester, Collection<Player> players, PVPKit kit, String context) {
        if (!ensureKitSupported(requester, kit)) {
            return false;
        }

        for (Player participant : players) {
            if (participant == null) {
                continue;
            }

            String reason = unsupportedReason(participant, kit);
            if (reason == null) {
                continue;
            }

            requester.sendMessage(net.kyori.adventure.text.serializer.legacy.LegacyComponentSerializer.legacyAmpersand().deserialize(Messages.fmt(Messages.langOf(requester),
                    "kit.block.other", participant.getUsername(), kit.getDisplayName(), reason)));
            if (!requester.getUuid().equals(participant.getUuid())) {
                participant.sendMessage(net.kyori.adventure.text.serializer.legacy.LegacyComponentSerializer.legacyAmpersand().deserialize(Messages.fmt(Messages.langOf(participant),
                        "kit.block.self_ctx", kit.getDisplayName())));
            }
            return false;
        }
        return true;
    }

    public static Material displayMaterial(Player viewer, PVPKit kit) {
        return supportsKit(viewer, kit) ? kit.getIcon() : Material.BARRIER;
    }

    /** Localized plain-text reason a kit is unavailable for the player, or {@code null} if it is fine. */
    public static String unsupportedReason(Player player, PVPKit kit) {
        if (kit != PVPKit.MACE) {
            return null;
        }

        ClientProtocolInfo info = info(player);
        if (info.knowledge() == VersionKnowledge.UNKNOWN) {
            return Messages.raw(Messages.langOf(player), "kit.block.unknown_version");
        }
        if (info.protocolVersion() < PROTOCOL_1_21) {
            return Messages.raw(Messages.langOf(player), "kit.block.needs_1_21");
        }
        return null;
    }

    private static boolean usesProxyBridge() {
        return proxyMode == ProxyMode.VELOCITY || proxyMode == ProxyMode.METEUS;
    }

    private static ClientProtocolInfo parseBridgeResponse(LoginPlugin.Response response) {
        if (response == null) {
            return null;
        }
        return parseBridgePayload(response.payload());
    }

    static ClientProtocolInfo parseBridgePayload(byte[] payload) {
        if (payload == null || payload.length != Integer.BYTES) {
            return null;
        }

        int protocol = ByteBuffer.wrap(payload).getInt();
        if (!protocolSupported(protocol)) {
            return null;
        }
        return new ClientProtocolInfo(protocol, VersionKnowledge.PROXY_BRIDGE);
    }

    private static boolean protocolSupported(int protocol) {
        return protocol >= 0 && protocol <= 10_000;
    }

    public record ClientProtocolInfo(int protocolVersion, VersionKnowledge knowledge) {
    }

    public enum VersionKnowledge {
        DIRECT,
        PROXY_BRIDGE,
        UNKNOWN
    }
}
