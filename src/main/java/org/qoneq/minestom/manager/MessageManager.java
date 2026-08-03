package org.qoneq.minestom.manager;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.MinecraftServer;
import net.minestom.server.entity.Player;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;

import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;

/**
 * Private (whisper) messaging.
 *
 * <p>Backs the {@code /m} / {@code /w} / {@code /r} commands. Tracks the most
 * recent inbound PM per player so {@code /r <message>} can target the right
 * recipient even after the original sender has logged off (in which case the
 * reply surfaces a friendly error instead of silently dropping).
 *
 * <p>Mute / length limits mirror {@link ChatManager} so the public-chat and
 * private-chat policy stays consistent.
 */
public class MessageManager {

    private static final Logger LOG = LoggerFactory.getLogger(MessageManager.class);

    private static final int MAX_MESSAGE_LENGTH = 100;

    private final MuteManager muteManager;

    /** uuid -> last player that whispered to them. Used by /r. */
    private final Map<UUID, UUID> lastInboundFrom = new ConcurrentHashMap<>();

    public MessageManager(MuteManager muteManager) {
        this.muteManager = muteManager;
    }

    public void onDisconnect(Player player) {
        UUID uuid = player.getUuid();
        lastInboundFrom.remove(uuid);
        // Best-effort: if anyone had this player as their last inbound, drop that link.
        lastInboundFrom.entrySet().removeIf(e -> e.getValue().equals(uuid));
    }

    /**
     * Send a private message from {@code sender} to {@code target}.
     * Returns true on success, false if the send was rejected (muted / offline / self / empty).
     */
    public boolean sendPrivateMessage(Player sender, Player target, String message) {
        if (sender == null || target == null) return false;
        if (message == null || message.isBlank()) {
            sender.sendMessage(Component.text("§c메시지를 입력해주세요.", NamedTextColor.RED));
            return false;
        }

        if (sender.equals(target)) {
            sender.sendMessage(Component.text("§c자기 자신에게는 메시지를 보낼 수 없습니다.", NamedTextColor.RED));
            return false;
        }

        if (muteManager.isMuted(sender.getUuid())) {
            MuteManager.MuteInfo info = muteManager.getMuteInfo(sender.getUuid());
            sender.sendMessage(Component.text("§c현재 채팅 금지 상태입니다. §7(남은 시간: "
                    + muteManager.formatTimeLeft(info.getExpiry()) + ")"));
            sender.sendMessage(Component.text("§c사유: §f" + info.getReason()));
            return false;
        }

        if (message.length() > MAX_MESSAGE_LENGTH) {
            sender.sendMessage(Component.text("§c메시지가 너무 깁니다. §7(최대 " + MAX_MESSAGE_LENGTH + "자)", NamedTextColor.RED));
            return false;
        }

        // Build the formatted message shown to both sides.
        Component toTarget = Component.empty()
                .append(Component.text("§7[§d§l" + sender.getUsername() + " §7→ §d§l나§7] §f" + message));
        Component toSender = Component.empty()
                .append(Component.text("§7[§d§l나 §7→ §d§l" + target.getUsername() + "§7] §f" + message));

        target.sendMessage(toTarget);
        sender.sendMessage(toSender);

        // Record for /r on the target's side. We do this AFTER delivery so a
        // self-send can't pollute its own reply state.
        lastInboundFrom.put(target.getUuid(), sender.getUuid());

        LOG.info("[PM] {} -> {}: {}", sender.getUsername(), target.getUsername(), message);
        return true;
    }

    /**
     * Reply to the player who most recently whispered to {@code sender}.
     */
    public boolean reply(Player sender, String message) {
        if (sender == null) return false;
        if (message == null || message.isBlank()) {
            sender.sendMessage(Component.text("§c메시지를 입력해주세요.", NamedTextColor.RED));
            return false;
        }

        UUID lastFromUuid = lastInboundFrom.get(sender.getUuid());
        if (lastFromUuid == null) {
            sender.sendMessage(Component.text("§c최근에 받은 쪽지가 없습니다.", NamedTextColor.RED));
            return false;
        }

        Player target = MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(lastFromUuid);
        if (target == null) {
            sender.sendMessage(Component.text("§c상대방이 오프라인입니다.", NamedTextColor.RED));
            return false;
        }

        return sendPrivateMessage(sender, target, message);
    }
}
