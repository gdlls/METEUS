package org.qoneq.minestom.util;

import net.minestom.server.entity.Player;

import java.util.Locale;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;

/**
 * 3-8: O(1) username → Player lookup.
 * 기존 {@code MinecraftServer.getConnectionManager().getOnlinePlayers().stream()
 * .filter(...).findFirst()} 패턴은 매 호출마다 모든 접속 player를 순회.
 * 100명 instance에서 명령어/친구초대/귓말 등이 동시에 들어오면 O(N²) 부하.
 *
 * <p>join/quit 이벤트로 map을 갱신. lookup은 lock-free.</p>
 */
public final class PlayerIndex {
    private static final Map<String, Player> BY_NAME = new ConcurrentHashMap<>();
    private static final Map<UUID, Player> BY_UUID = new ConcurrentHashMap<>();

    private PlayerIndex() {}

    public static void onJoin(Player player) {
        if (player == null) return;
        BY_UUID.put(player.getUuid(), player);
        BY_NAME.put(player.getUsername().toLowerCase(Locale.ROOT), player);
    }

    public static void onQuit(Player player) {
        if (player == null) return;
        BY_UUID.remove(player.getUuid());
        BY_NAME.remove(player.getUsername().toLowerCase(Locale.ROOT));
    }

    public static Player byName(String name) {
        if (name == null || name.isBlank()) return null;
        return BY_NAME.get(name.toLowerCase(Locale.ROOT));
    }

    public static Player byUuid(UUID uuid) {
        if (uuid == null) return null;
        return BY_UUID.get(uuid);
    }

    public static int size() {
        return BY_NAME.size();
    }
}
