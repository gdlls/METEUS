package org.qoneq.minestom.listener;

import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;

import net.kyori.adventure.text.Component;
import net.minestom.server.MinecraftServer;
import net.minestom.server.entity.Player;
import net.minestom.server.event.Event;
import net.minestom.server.event.EventNode;
import net.minestom.server.event.player.PlayerDisconnectEvent;
import net.minestom.server.event.player.PlayerSpawnEvent;

/**
 * 같은 UUID의 중복 로그인/빠른 재접속 가드.
 *
 * <p>Minestom은 같은 UUID의 엔티티가 이미 인스턴스에 등록된 채 새 연결이 스폰을 시도하면
 * {@code EntityTracker.register}가 IllegalStateException을 던지고, 새 연결은 반초기화 상태로
 * 남는다 (UNSAFE_init 도중 폭발). 프록시 경유 빠른 재접속·오프라인 인증 중복 접속에서 재현된다.
 *
 * <p>바닐라와 같은 정책으로 직렬화한다: 기존 세션을 킥 → 엔티티 제거 완료를 대기 → 신규 진행.
 * 제거가 제때 끝나지 않으면 신규 연결을 거절해 트래커 일관성을 보호한다.
 * {@code AsyncPlayerConfigurationEvent}는 비동기 스레드에서 실행되므로 짧은 폴링 대기가 허용된다.
 */
public final class DuplicateLoginGuard {
    private static final long WAIT_TIMEOUT_MS = 3000;
    private static final long POLL_INTERVAL_MS = 50;

    // config 진입부터 첫 스폰까지의 진행 중 접속 — 같은 UUID 의 동시 진입을 직렬화한다.
    // (이 구간의 플레이어는 아직 온라인 리스트에 없어 getOnlinePlayerByUuid 로 잡히지 않음)
    private static final Map<UUID, Player> inFlight = new ConcurrentHashMap<>();

    private DuplicateLoginGuard() {
    }

    /** 스폰/디스커넥트 시 in-flight 항목을 해제하는 리스너 등록. */
    public static void register(EventNode<Event> node) {
        // 스폰 이후로는 온라인 리스트가 중복을 잡아주므로 in-flight 보호가 더 이상 필요 없다
        node.addListener(PlayerSpawnEvent.class, event ->
                inFlight.remove(event.getPlayer().getUuid(), event.getPlayer()));
        node.addListener(PlayerDisconnectEvent.class, event ->
                inFlight.remove(event.getPlayer().getUuid(), event.getPlayer()));
    }

    /**
     * config 단계 진입 시 호출. 같은 UUID 의 기존 세션이 있으면 킥하고 제거를 기다린다.
     *
     * @return true 면 접속 계속 진행, false 면 신규 연결을 이미 킥했음 (호출측은 즉시 return)
     */
    public static boolean handle(Player joining) {
        UUID uuid = joining.getUuid();

        // 1) 같은 UUID 가 이미 config→스폰 사이를 진행 중이면 신규를 거절 (동시 이중 접속 직렬화)
        while (true) {
            Player holder = inFlight.putIfAbsent(uuid, joining);
            if (holder == null || holder == joining) break;
            if (!holder.getPlayerConnection().isOnline()) {
                // 죽은 진행 중 항목 (config 중 이탈 등) — 걷어내고 재시도
                inFlight.remove(uuid, holder);
                continue;
            }
            joining.kick(Component.text("§c이미 접속 처리 중인 세션이 있습니다. 잠시 후 다시 시도해주세요."));
            return false;
        }

        try {
            // 2) 접속 완료된 기존 세션은 바닐라처럼 킥하고, 엔티티가 트래커에서 빠질 때까지 대기
            Player existing = MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(uuid);
            if (existing == null || existing == joining) return true;

            existing.kick(Component.text("§c다른 위치에서 로그인되어 연결을 종료합니다."));

            long deadline = System.currentTimeMillis() + WAIT_TIMEOUT_MS;
            while (!existing.isRemoved() && System.currentTimeMillis() < deadline) {
                Thread.sleep(POLL_INTERVAL_MS);
            }
            if (!existing.isRemoved()) {
                // 트래커 슬롯이 아직 점유 상태 — 이대로 들이면 EntityTracker 등록이 터진다
                joining.kick(Component.text("§c이전 세션 정리가 끝나지 않았습니다. 잠시 후 다시 접속해주세요."));
                inFlight.remove(uuid, joining);
                return false;
            }
            return true;
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
            joining.kick(Component.text("§c접속 처리가 중단되었습니다. 다시 시도해주세요."));
            inFlight.remove(uuid, joining);
            return false;
        }
    }
}
