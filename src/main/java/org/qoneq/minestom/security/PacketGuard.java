package org.qoneq.minestom.security;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.event.GlobalEventHandler;
import net.minestom.server.event.player.PlayerDisconnectEvent;
import net.minestom.server.event.player.PlayerPacketEvent;
import net.minestom.server.network.packet.client.ClientPacket;
import net.minestom.server.network.packet.client.common.ClientPluginMessagePacket;
import net.minestom.server.network.packet.client.play.ClientChatMessagePacket;
import net.minestom.server.network.packet.client.play.ClientCommandChatPacket;
import net.minestom.server.network.packet.client.play.ClientHeldItemChangePacket;
import net.minestom.server.network.packet.client.play.ClientInputPacket;
import net.minestom.server.network.packet.client.play.ClientInteractEntityPacket;
import net.minestom.server.network.packet.client.play.ClientPlayerActionPacket;
import net.minestom.server.network.packet.client.play.ClientPlayerBlockPlacementPacket;
import net.minestom.server.network.packet.client.play.ClientPlayerPositionAndRotationPacket;
import net.minestom.server.network.packet.client.play.ClientPlayerPositionPacket;
import net.minestom.server.network.packet.client.play.ClientPlayerPositionStatusPacket;
import net.minestom.server.network.packet.client.play.ClientPlayerRotationPacket;
import net.minestom.server.network.packet.client.play.ClientQueryBlockNbtPacket;
import net.minestom.server.network.packet.client.play.ClientQueryEntityNbtPacket;
import net.minestom.server.network.packet.client.play.ClientSignedCommandChatPacket;
import net.minestom.server.network.packet.client.play.ClientTabCompletePacket;
import net.minestom.server.network.packet.client.play.ClientTeleportConfirmPacket;
import net.minestom.server.network.packet.client.play.ClientTickEndPacket;
import net.minestom.server.network.packet.client.play.ClientUseItemPacket;
import net.minestom.server.network.packet.client.play.ClientVehicleMovePacket;
import net.minestom.server.network.packet.client.play.ClientCreativeInventoryActionPacket;
import net.minestom.server.network.packet.client.play.ClientUpdateSignPacket;
import net.minestom.server.network.packet.client.play.ClientEditBookPacket;
import net.minestom.server.entity.GameMode;
import org.qoneq.minestom.config.Config;

import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;

/**
 * 패킷/상호작용 홍수(테러) 가드 — 패킷 스팸으로 서버를 다운시키려는 공격을 차단한다.
 *
 * <p>Minestom 은 프레임워크 차원에서 큐 크기 초과 킥과 틱당 처리 패킷 수(기본 50)를
 * 이미 제한하지만, 그 한도(초당 최대 1,000 패킷) 안에서도 <b>값비싼 액션</b>을
 * 무한정 반복하면 (블록 설치/파괴, 아이템 사용, 엔티티 상호작용, NBT 조회, 탭 완성,
 * 플러그인 메시지 바이트) 이벤트 디스패치/검증 비용이 누적돼 서버가 버벅일 수 있다.
 * 이 가드는 <b>패킷 종류별 초당 상한</b>과 <b>플러그인 메시지 바이트 예산</b>으로
 * 그 지점을 막는다.</p>
 *
 * <p>모든 상한은 바닐라 실전 최대치(블록 배치/파괴 ~20/s, 아이템 사용 ~20/s)의
 * 3~5배로 관대하게 잡아 정상 플레이를 건드리지 않는다. 지속 초과(수 초) 또는
 * 상한의 5배를 넘는 명백한 홍수만 킥한다.</p>
 */
public final class PacketGuard {

    /** 값비싼 액션 패킷 종류별 초당 허용 상한 (바닐라 실전 최대치의 3~5배). */
    private enum Bucket {
        BLOCK_PLACE(60),
        BLOCK_DIG(100),
        ITEM_USE(60),
        ENTITY_INTERACT(60),
        SLOT_CHANGE(30),
        TAB_COMPLETE(30),
        NBT_QUERY(30),
        CHAT_COMMAND(10),
        MOVE(150),
        /** 위 카테고리에 속하지 않는 모든 패킷 (혼합 홍수 탐지용 총량). */
        MISC_TOTAL(400);

        final int limitPerSecond;

        Bucket(int limitPerSecond) {
            this.limitPerSecond = limitPerSecond;
        }
    }

    /** 초당 허용량 대비 몇 배를 넘으면 즉시 킥 (명백한 홍수). */
    private static final double BLATANT_MULTIPLIER = 5.0;
    /** 지속 초과 윈도우(초) — 이만큼 연속으로 초과하면 경고. */
    private static final int WARN_STREAK = 2;
    /** 지속 초과 윈도우(초) — 이만큼 연속으로 초과하면 킥. */
    private static final int KICK_STREAK = 3;
    private static final long WINDOW_MS = 1000L;

    /** 플러그인 메시지 단일 최대 크기 (바이트) — 브랜드/리소스팩 계열은 수십 바이트. */
    private static final int MAX_SINGLE_PLUGIN_BYTES = 64 * 1024;
    /** 플러그인 메시지 초당 바이트 예산. */
    private static final int MAX_PLUGIN_BYTES_PER_SECOND = 256 * 1024;

    private final boolean enabled;
    private final Map<UUID, PlayerRate> rates = new ConcurrentHashMap<>();

    public PacketGuard(Config cfg) {
        this.enabled = cfg.getBoolean("security.packet-guard.enabled", true);
    }

    public void register(GlobalEventHandler node) {
        if (!enabled) return;
        node.addListener(PlayerPacketEvent.class, this::onPacket);
        node.addListener(PlayerDisconnectEvent.class, event -> rates.remove(event.getPlayer().getUuid()));
    }

    private void onPacket(PlayerPacketEvent event) {
        ClientPacket packet = event.getPacket();

        // 크리에이티브 인벤토리 패킷 방어 (불법 아이템 생성 방지)
        if (packet instanceof ClientCreativeInventoryActionPacket) {
            if (event.getPlayer().getGameMode() != GameMode.CREATIVE) {
                event.setCancelled(true);
                kick(event, "불법 크리에이티브 패킷 시도");
                return;
            }
        }

        // 표지판 텍스트 폭탄 방어
        if (packet instanceof ClientUpdateSignPacket sign) {
            for (String line : sign.lines()) {
                if (line.length() > 384) {
                    event.setCancelled(true);
                    kick(event, "비정상적인 표지판 텍스트 길이");
                    return;
                }
            }
        }

        // 책 NBT 폭탄 방어
        if (packet instanceof ClientEditBookPacket book) {
            int totalLen = 0;
            if (book.title() != null) totalLen += book.title().length();
            for (String page : book.pages()) {
                totalLen += page.length();
            }
            if (totalLen > 15000) {
                event.setCancelled(true);
                kick(event, "책 내용 길이 초과 (NBT 폭탄 방지)");
                return;
            }
        }

        Bucket bucket = bucketOf(packet);
        PlayerRate rate = rates.computeIfAbsent(event.getPlayer().getUuid(), k -> new PlayerRate());
        long now = System.currentTimeMillis();

        // 플러그인 메시지 바이트 예산 — 대용량 커스텀 페이로드 메모리/처리 비용 차단
        if (packet instanceof ClientPluginMessagePacket plugin) {
            if (plugin.data().length > MAX_SINGLE_PLUGIN_BYTES) {
                kick(event, "플러그인 메시지 크기 초과");
                return;
            }
            rate.pluginBytes += plugin.data().length;
            if (now - rate.pluginWindowStart >= WINDOW_MS) {
                if (rate.pluginBytes > MAX_PLUGIN_BYTES_PER_SECOND) {
                    rate.pluginExceedStreak++;
                    if (rate.pluginExceedStreak >= KICK_STREAK) {
                        kick(event, "플러그인 메시지 홍수");
                        return;
                    }
                } else {
                    rate.pluginExceedStreak = Math.max(0, rate.pluginExceedStreak - 1);
                }
                rate.pluginBytes = 0;
                rate.pluginWindowStart = now;
            }
        }

        // 1초 윈도우 전환 — 직전 윈도우 카운트 평가 (지속 초과만 킥)
        if (now - rate.windowStart >= WINDOW_MS) {
            if (advance(rate, event, now)) return; // 이번 윈도우에서 킥됨
        }

        rate.counts[bucket.ordinal()]++;
        // 명백한 홍수 — 상한의 5배를 한 윈도우 안에 돌파하면 즉시 킥
        if (rate.counts[bucket.ordinal()] > bucket.limitPerSecond * BLATANT_MULTIPLIER) {
            kick(event, "패킷 홍수 (" + bucket.name() + ")");
        }
    }

    /** 윈도우 전환 — 직전 윈도우 카운트를 평가한다. true = 이번에 킥됨. */
    private boolean advance(PlayerRate rate, PlayerPacketEvent event, long now) {
        boolean exceeded = false;
        Bucket[] buckets = Bucket.values();
        for (int i = 0; i < rate.counts.length; i++) {
            if (rate.counts[i] > buckets[i].limitPerSecond) {
                exceeded = true;
                break;
            }
        }
        if (exceeded) {
            rate.exceedStreak++;
            if (rate.exceedStreak == WARN_STREAK) {
                warn(event, "상호작용/패킷 속도 경고");
            }
            if (rate.exceedStreak >= KICK_STREAK) {
                kick(event, "패킷/상호작용 홍수");
                return true;
            }
        } else {
            rate.exceedStreak = Math.max(0, rate.exceedStreak - 1);
        }
        for (int i = 0; i < rate.counts.length; i++) rate.counts[i] = 0;
        rate.windowStart = now;
        return false;
    }

    private static Bucket bucketOf(ClientPacket packet) {
        if (packet instanceof ClientPlayerBlockPlacementPacket) return Bucket.BLOCK_PLACE;
        if (packet instanceof ClientPlayerActionPacket) return Bucket.BLOCK_DIG;
        if (packet instanceof ClientUseItemPacket) return Bucket.ITEM_USE;
        if (packet instanceof ClientInteractEntityPacket) return Bucket.ENTITY_INTERACT;
        if (packet instanceof ClientHeldItemChangePacket) return Bucket.SLOT_CHANGE;
        if (packet instanceof ClientTabCompletePacket) return Bucket.TAB_COMPLETE;
        if (packet instanceof ClientQueryBlockNbtPacket || packet instanceof ClientQueryEntityNbtPacket)
            return Bucket.NBT_QUERY;
        if (packet instanceof ClientChatMessagePacket || packet instanceof ClientCommandChatPacket
                || packet instanceof ClientSignedCommandChatPacket) return Bucket.CHAT_COMMAND;
        if (packet instanceof ClientPlayerPositionAndRotationPacket || packet instanceof ClientPlayerPositionPacket
                || packet instanceof ClientPlayerRotationPacket || packet instanceof ClientPlayerPositionStatusPacket
                || packet instanceof ClientInputPacket || packet instanceof ClientVehicleMovePacket
                || packet instanceof ClientTickEndPacket || packet instanceof ClientTeleportConfirmPacket)
            return Bucket.MOVE;
        return Bucket.MISC_TOTAL;
    }

    private static void warn(PlayerPacketEvent event, String reason) {
        System.out.println("[PacketGuard] WARN " + event.getPlayer().getUsername() + " (" + reason + ")");
    }

    private static void kick(PlayerPacketEvent event, String reason) {
        System.out.println("[PacketGuard] KICK " + event.getPlayer().getUsername() + " (" + reason + ")");
        event.getPlayer().kick(Component.text("§c패킷 과다 전송으로 연결이 종료되었습니다.\n§7(" + reason
                + ")\n§7정상적인 클라이언트라면 관리자에게 문의해 주세요.", NamedTextColor.RED));
    }

    private static final class PlayerRate {
        int[] counts = new int[Bucket.values().length];
        long windowStart = System.currentTimeMillis();
        /** 연속 초과 윈도우 수. */
        int exceedStreak;
        /** 플러그인 메시지 바이트 예산. */
        int pluginBytes;
        long pluginWindowStart = System.currentTimeMillis();
        int pluginExceedStreak;
    }
}
