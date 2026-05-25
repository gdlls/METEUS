package org.qoneq.minestom.manager;

import net.minestom.server.entity.Player;

import java.util.Collections;
import java.util.Set;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;

/**
 * 전투 시작 카운트다운 중인 플레이어를 관리하는 매니저
 */
public class CountdownManager {
    private static final Set<UUID> countdowningPlayers = Collections.newSetFromMap(new ConcurrentHashMap<>());

    /**
     * 플레이어를 카운트다운 중 상태로 표시
     */
    public static void startCountdown(UUID uuid) {
        countdowningPlayers.add(uuid);
    }

    /**
     * 플레이어의 카운트다운 상태를 제거
     */
    public static void endCountdown(UUID uuid) {
        countdowningPlayers.remove(uuid);
    }

    /**
     * 플레이어가 현재 카운트다운 중인지 확인
     */
    public static boolean isCountdowning(UUID uuid) {
        return countdowningPlayers.contains(uuid);
    }

    /**
     * Player 객체로 카운트다운 중인지 확인
     */
    public static boolean isCountdowning(Player player) {
        return player != null && countdowningPlayers.contains(player.getUuid());
    }
}
