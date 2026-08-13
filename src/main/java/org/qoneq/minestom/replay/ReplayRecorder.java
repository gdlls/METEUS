package org.qoneq.minestom.replay;

import net.minestom.server.coordinate.Pos;
import net.minestom.server.entity.Entity;
import net.minestom.server.entity.Player;
import net.minestom.server.instance.Instance;
import net.minestom.server.item.ItemStack;

import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.UUID;

/**
 * 인스턴스 단위 리플레이 레코더. 10Hz 샘플링으로 플레이어 위치/회전/체력과
 * 발사체를 원형 버퍼에 기록하고, 채팅/데미지/킬/입퇴장은 이벤트 큐에 보관한다.
 *
 * <p>서버 틱 스레드에서만 호출된다 (스케줄러 태스크 + 이벤트 리스너).</p>
 */
public final class ReplayRecorder {
    /** 리플레이에 포함할 발사체 엔티티 타입 (키 기준). */
    private static final Set<String> PROJECTILE_TYPES = Set.of(
            "minecraft:arrow", "minecraft:spectral_arrow", "minecraft:ender_pearl",
            "minecraft:potion", "minecraft:snowball", "minecraft:egg",
            "minecraft:trident", "minecraft:fireball", "minecraft:small_fireball",
            "minecraft:llama_spit", "minecraft:shulker_bullet");

    /** 유휴 인스턴스의 최소 프레임 캐덴스. 이 간격 안에 아무 활동이 없으면 프레임을 생략한다. */
    private static final long IDLE_FRAME_INTERVAL_MS = 5000L;
    /** 위치·회전·체력 등이 이 미만으로 바뀌면 "변화 없음" 으로 본다. */
    private static final double CHANGE_EPSILON = 1.0 / 64.0;

    private final Instance instance;
    private final int capacity;
    private final String worldTemplate;

    private final ReplayFrame[] frames;
    private int head;
    private long frameCount;
    private long lastPlayerMillis;
    private long lastFrameMillis = Long.MIN_VALUE;
    /** 마지막 프레임 이후 발생한 입/퇴장 수 (프레임 생략 시 반영 누락 방지). */
    private int pendingJoinLeave;

    /** 플레이어 레지스트리: UUID → 세그먼트 내 정수 id. */
    private final Map<UUID, Integer> playerIds = new HashMap<>();
    private final List<UUID> playerUuids = new ArrayList<>();
    private final List<String> playerNames = new ArrayList<>();

    /** 플레이어별 마지막으로 알려진 장비 스냅샷 (변화 감지 + 캡처 초기값 보강용). */
    private final Map<UUID, ItemStack[]> lastEquipment = new HashMap<>();

    private final List<String> projectileTypes = new ArrayList<>();
    private final Map<String, Integer> projectileTypeIndex = new HashMap<>();

    private final ArrayDeque<ReplayEvent> events = new ArrayDeque<>();

    public ReplayRecorder(Instance instance) {
        this.instance = instance;
        this.capacity = ReplayConfig.frameCapacity();
        this.frames = new ReplayFrame[capacity];
        for (int i = 0; i < capacity; i++) {
            frames[i] = new ReplayFrame();
        }
        this.worldTemplate = ReplayTemplates.of(instance);
    }

    public String worldTemplate() {
        return worldTemplate;
    }

    public long lastPlayerMillis() {
        return lastPlayerMillis;
    }

    // ────────────────────────────────────────────────────────────────────
    //  레지스트리
    // ────────────────────────────────────────────────────────────────────

    private int playerId(UUID uuid, String name) {
        Integer existing = playerIds.get(uuid);
        if (existing != null) return existing;
        int id = playerUuids.size();
        playerIds.put(uuid, id);
        playerUuids.add(uuid);
        playerNames.add(name == null ? "?" : name);
        return id;
    }

    private int projectileTypeIndex(String key) {
        Integer existing = projectileTypeIndex.get(key);
        if (existing != null) return existing;
        int idx = projectileTypes.size();
        projectileTypes.add(key);
        projectileTypeIndex.put(key, idx);
        return idx;
    }

    // ────────────────────────────────────────────────────────────────────
    //  샘플링
    // ────────────────────────────────────────────────────────────────────

    /**
     * 스케줄러가 INTERVAL_TICKS 마다 호출. 플레이어/발사체 스냅샷을 버퍼에 기록.
     *
     * <p>성능 최적화: 모든 플레이어가 이전 프레임 대비 변화가 없고 새 발사체도 없고
     * 입/퇴장도 없으면 프레임을 생략한다. 유휴 인스턴스는 최대 5초에 1프레임만
     * 기록되므로 메모리/디스크/재생 패킷 비용이 급감한다.</p>
     */
    public void tick(long nowMillis) {
        // 오래된 이벤트 정리 (프레임 생략 여부와 무관하게 항상)
        long windowStart = nowMillis - ReplayConfig.RETENTION_SECONDS * 1000L;
        while (!events.isEmpty() && events.peekFirst().millis < windowStart) {
            events.pollFirst();
        }

        ReplayFrame previous = frames[(head - 1 + capacity) % capacity];
        boolean activity = pendingJoinLeave > 0;
        boolean hasPlayers = false;

        // 1차 패스: 활동 감지 (이동/회전/체력/발사체 변화 여부)
        if (!activity) {
            for (Player player : instance.getPlayers()) {
                if (player == null || !player.isOnline()) continue;
                hasPlayers = true;
                if (playerChangedSince(player, previous)) {
                    activity = true;
                    break;
                }
            }
            if (!activity) {
                for (Entity entity : instance.getEntities()) {
                    if (PROJECTILE_TYPES.contains(entity.getEntityType().key().asString())) {
                        activity = true;
                        break;
                    }
                }
            }
        } else {
            for (Player player : instance.getPlayers()) {
                if (player != null && player.isOnline()) {
                    hasPlayers = true;
                    break;
                }
            }
        }

        if (hasPlayers) {
            lastPlayerMillis = nowMillis;
        }

        // 장비 변화 감지: 프레임 생략 여부와 무관하게 항상 스캔 (무기/갑옷 교체 기록)
        for (Player player : instance.getPlayers()) {
            if (player == null || !player.isOnline()) continue;
            if (scanEquipment(player)) {
                activity = true; // 장비 교체 시점의 자세도 프레임으로 남긴다
            }
        }

        // 유휴 구간은 프레임 생략 (최소 캐덴스 유지). 첫 프레임은 항상 기록.
        if (!activity && lastFrameMillis != Long.MIN_VALUE
                && nowMillis - lastFrameMillis < IDLE_FRAME_INTERVAL_MS) {
            return;
        }
        pendingJoinLeave = 0;
        lastFrameMillis = nowMillis;

        // 2차 패스: 프레임 기록
        ReplayFrame frame = frames[head];
        head = (head + 1) % capacity;
        frameCount++;
        frame.clear();
        frame.millis = nowMillis;

        for (Player player : instance.getPlayers()) {
            // NPC(재생용) 와 연결 해제된 플레이어는 제외
            if (player == null || !player.isOnline()) continue;

            Pos pos = player.getPosition();
            int id = playerId(player.getUuid(), player.getUsername());
            int n = frame.playerCount;
            frame.ensure(n + 1, frame.projectileCount);
            frame.playerIds[n] = id;
            frame.x[n] = (float) pos.x();
            frame.y[n] = (float) pos.y();
            frame.z[n] = (float) pos.z();
            frame.yaw[n] = (short) Math.round(pos.yaw() * 100f);
            frame.pitch[n] = (short) Math.round(pos.pitch() * 100f);
            float health = Math.clamp(player.getHealth(), 0f, 20f);
            frame.health[n] = (byte) Math.round(health * 12.75f);
            byte flags = 0;
            if (player.isOnGround()) flags |= 1;
            if (player.isSneaking()) flags |= 2;
            frame.flags[n] = flags;
            frame.playerCount = n + 1;
        }

        for (Entity entity : instance.getEntities()) {
            String key = entity.getEntityType().key().asString();
            if (!PROJECTILE_TYPES.contains(key)) continue;
            Pos pos = entity.getPosition();
            int n = frame.projectileCount;
            frame.ensure(frame.playerCount, n + 1);
            frame.pEntityIds[n] = entity.getEntityId();
            frame.pTypeIdx[n] = (byte) projectileTypeIndex(key);
            frame.pShooter[n] = shooterId(entity);
            frame.px[n] = (float) pos.x();
            frame.py[n] = (float) pos.y();
            frame.pz[n] = (float) pos.z();
            frame.projectileCount = n + 1;
        }
    }

    /** 이전 프레임 대비 위치/회전/체력/플래그 변화 여부. */
    private boolean playerChangedSince(Player player, ReplayFrame previous) {
        Pos pos = player.getPosition();
        float health = Math.clamp(player.getHealth(), 0f, 20f);
        byte flags = 0;
        if (player.isOnGround()) flags |= 1;
        if (player.isSneaking()) flags |= 2;

        if (previous.millis == 0) return true; // 첫 프레임
        Integer existingId = playerIds.get(player.getUuid());
        if (existingId == null) return true; // 아직 등록되지 않은(새로 참여한) 플레이어
        for (int i = 0; i < previous.playerCount; i++) {
            if (previous.playerIds[i] != existingId) continue;
            return Math.abs(previous.x[i] - (float) pos.x()) >= CHANGE_EPSILON
                    || Math.abs(previous.y[i] - (float) pos.y()) >= CHANGE_EPSILON
                    || Math.abs(previous.z[i] - (float) pos.z()) >= CHANGE_EPSILON
                    || Math.abs(previous.yaw[i] * 0.01f - pos.yaw()) >= 0.05f
                    || Math.abs(previous.pitch[i] * 0.01f - pos.pitch()) >= 0.05f
                    || Math.abs((previous.health[i] & 0xFF) / 12.75f - health) >= 0.5f
                    || previous.flags[i] != flags;
        }
        return true; // 이전 프레임에 없던 플레이어 (새로 참여)
    }

    /**
     * 플레이어 장비가 이전 스냅샷과 달라졌으면 EQUIPMENT 이벤트를 기록하고 true.
     * 처음 보는 플레이어도 이벤트를 남겨 재생 시 빈 손으로 보이지 않게 한다.
     */
    private boolean scanEquipment(Player player) {
        ItemStack[] previous = lastEquipment.get(player.getUuid());
        boolean changed = false;
        if (previous == null) {
            changed = true;
        } else {
            for (int i = 0; i < ReplayEquipmentCodec.SLOTS.length; i++) {
                if (!player.getEquipment(ReplayEquipmentCodec.SLOTS[i]).isSimilar(previous[i])) {
                    changed = true;
                    break;
                }
            }
        }
        if (!changed) return false;

        ItemStack[] current = ReplayEquipmentCodec.snapshot(player);
        lastEquipment.put(player.getUuid(), current);
        int id = playerId(player.getUuid(), player.getUsername());
        recordEvent(new ReplayEvent(ReplayEvent.EQUIPMENT, System.currentTimeMillis(), id, 0, 0f,
                ReplayEquipmentCodec.encode(current)));
        return true;
    }

    /** 블록 파괴/설치 이벤트 기록. type 은 {@link ReplayEvent#BLOCK_BREAK} 또는 {@link ReplayEvent#BLOCK_PLACE}. */
    public void recordBlock(int x, int y, int z, int type, int stateId) {
        String text = type == ReplayEvent.BLOCK_PLACE ? String.valueOf(stateId) : null;
        recordEvent(new ReplayEvent(type, System.currentTimeMillis(), x, y, z, 0f, text));
    }

    private int shooterId(Entity entity) {
        try {
            if (entity instanceof io.github.togar2.pvp.entity.projectile.CustomEntityProjectile projectile) {
                Entity shooter = projectile.getShooter();
                if (shooter instanceof Player player && player.isOnline()) {
                    return playerId(player.getUuid(), player.getUsername());
                }
            }
        } catch (RuntimeException ignored) {
            // 발사체 수명 끝나며 shooter 가 정리되는 타이밍 문제는 무시
        }
        return -1;
    }

    // ────────────────────────────────────────────────────────────────────
    //  이벤트
    // ────────────────────────────────────────────────────────────────────

    public void recordEvent(ReplayEvent event) {
        long windowStart = event.millis - ReplayConfig.RETENTION_SECONDS * 1000L;
        events.addLast(event);
        while (!events.isEmpty() && events.peekFirst().millis < windowStart) {
            events.pollFirst();
        }
    }

    public void recordChat(Player speaker, String message) {
        int id = playerId(speaker.getUuid(), speaker.getUsername());
        recordEvent(new ReplayEvent(ReplayEvent.CHAT, System.currentTimeMillis(), id, 0, 0f, message));
    }

    public void recordDamage(Player victim, UUID attackerId, float amount) {
        if (amount <= 0f || !Float.isFinite(amount)) return;
        int v = playerId(victim.getUuid(), victim.getUsername());
        int a = -1;
        if (attackerId != null) {
            Player attacker = net.minestom.server.MinecraftServer.getConnectionManager()
                    .getOnlinePlayerByUuid(attackerId);
            a = attacker != null ? playerId(attackerId, attacker.getUsername()) : -1;
        }
        recordEvent(new ReplayEvent(ReplayEvent.DAMAGE, System.currentTimeMillis(), a, v, amount, null));
    }

    public void recordKill(Player victim, UUID killerId) {
        int v = playerId(victim.getUuid(), victim.getUsername());
        int k = -1;
        if (killerId != null) {
            Player killer = net.minestom.server.MinecraftServer.getConnectionManager()
                    .getOnlinePlayerByUuid(killerId);
            k = killer != null ? playerId(killerId, killer.getUsername()) : -1;
        }
        recordEvent(new ReplayEvent(ReplayEvent.KILL, System.currentTimeMillis(), v, k, 0f, null));
    }

    public void recordJoin(Player player) {
        pendingJoinLeave++;
        int id = playerId(player.getUuid(), player.getUsername());
        recordEvent(new ReplayEvent(ReplayEvent.PLAYER_JOIN, System.currentTimeMillis(), id, 0, 0f, null));
    }

    public void recordLeave(Player player) {
        pendingJoinLeave++;
        int id = playerId(player.getUuid(), player.getUsername());
        recordEvent(new ReplayEvent(ReplayEvent.PLAYER_LEAVE, System.currentTimeMillis(), id, 0, 0f, null));
    }

    // ────────────────────────────────────────────────────────────────────
    //  캡처
    // ────────────────────────────────────────────────────────────────────

    /** [fromMillis, toMillis] 구간의 스냅샷을 복사해 새 세그먼트로 반환. */
    public ReplaySegment capture(long fromMillis, long toMillis) {
        long windowStart = fromMillis;
        long windowEnd = Math.max(toMillis, fromMillis);

        List<ReplayFrame> captured = new ArrayList<>();
        long available = Math.min(frameCount, capacity);
        // head-1(최신)에서 i 만큼 거슬러 올라가므로, i = available-1 → 0 순서로
        // 읽으면 오래된 프레임부터 오름차순으로 수집된다 (재생 이분탐색/보간 전제).
        for (long i = available - 1; i >= 0; i--) {
            ReplayFrame frame = frames[(int) ((head - 1 - i + capacity) % capacity)];
            if (frame.millis >= windowStart && frame.millis <= windowEnd) {
                captured.add(frame.copy());
            }
        }
        // 유휴 구간처럼 구간 안에 프레임이 없으면, 가장 가까운 최근 프레임 하나로 보강한다
        // (이벤트는 있는데 프레임이 없어 재생이 불가능해지는 경우 방지).
        if (captured.isEmpty()) {
            // 구간 직전의 가장 가까운(최신) 프레임을 찾아 보강
            ReplayFrame nearest = null;
            for (long i = 0; i < available; i++) {
                ReplayFrame frame = frames[(int) ((head - 1 - i + capacity) % capacity)];
                if (frame.millis <= windowEnd) {
                    nearest = frame;
                    break;
                }
            }
            if (nearest == null && available > 0) {
                nearest = frames[(int) ((head - 1 + capacity) % capacity)];
            }
            if (nearest == null) {
                return null;
            }
            captured.add(nearest.copy());
        }

        List<ReplayEvent> capturedEvents = new ArrayList<>();
        for (ReplayEvent event : events) {
            if (event.millis >= windowStart && event.millis <= windowEnd) {
                capturedEvents.add(event);
            }
        }
        // 창 안에 장비 이벤트가 없는 플레이어는, 마지막으로 알려진 장비를 창 시작점에
        // 삽입한다. 창 안에서 장비가 바뀌었으면 이벤트가 남았을 것이므로, 이벤트가
        // 없다는 것은 창 내내 장비가 그 상태였다는 뜻이다 (재생 시 빈 손 방지).
        Set<Integer> equipmentEventIds = new java.util.HashSet<>();
        for (ReplayEvent event : capturedEvents) {
            if (event.type == ReplayEvent.EQUIPMENT) equipmentEventIds.add(event.a);
        }
        // 창 프레임에 실제로 등장한 플레이어에게만 보강 (오래전 떠난 플레이어 제외)
        Set<Integer> framePlayerIds = new java.util.HashSet<>();
        for (ReplayFrame frame : captured) {
            for (int i = 0; i < frame.playerCount; i++) {
                framePlayerIds.add(frame.playerIds[i]);
            }
        }
        for (int id : framePlayerIds) {
            if (equipmentEventIds.contains(id)) continue;
            ItemStack[] baseline = lastEquipment.get(playerUuids.get(id));
            if (baseline != null) {
                capturedEvents.add(new ReplayEvent(ReplayEvent.EQUIPMENT, windowStart, id, 0, 0f,
                        ReplayEquipmentCodec.encode(baseline)));
            }
        }
        capturedEvents.sort(Comparator.comparingLong(e -> e.millis));

        return new ReplaySegment(
                worldTemplate,
                windowStart,
                windowEnd,
                System.currentTimeMillis(),
                ReplayConfig.INTERVAL_TICKS,
                new ArrayList<>(playerUuids),
                new ArrayList<>(playerNames),
                new ArrayList<>(projectileTypes),
                captured,
                capturedEvents);
    }

    /** 디버그용 활성 플레이어 수. */
    public int trackedPlayerCount() {
        return playerUuids.size();
    }
}
