package org.qoneq.minestom.replay;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.MinecraftServer;
import net.minestom.server.coordinate.Pos;
import net.minestom.server.coordinate.Vec;
import net.minestom.server.entity.Entity;
import net.minestom.server.entity.EntityType;
import net.minestom.server.entity.GameMode;
import net.minestom.server.entity.Player;
import net.minestom.server.entity.PlayerSkin;
import net.minestom.server.instance.InstanceContainer;
import net.minestom.server.tag.Tag;
import net.minestom.server.timer.Task;
import net.minestom.server.timer.TaskSchedule;
import org.qoneq.minestom.manager.SkinManager;
import org.qoneq.minestom.manager.WorldManager;
import org.qoneq.minestom.util.PlayerUtils;

import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.UUID;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.ConcurrentHashMap;

/**
 * 관리자 뷰어 1명을 위한 리플레이 재생 세션.
 *
 * <p>녹화 당시의 세계 템플릿을 재현한 전용 인스턴스에 NPC 플레이어(스킨 적용)와
 * 발사체를 스폰하고, 10Hz 프레임을 선형 보간해 매 틱 위치를 갱신한다. 채팅/데미지/
 * 킬 이벤트는 재생 시점에 맞춰 뷰어에게 표시한다.</p>
 */
public final class ReplayPlayback {
    private static final Tag<Boolean> REPLAY_ENTITY = Tag.Boolean("replay_entity");
    private static final org.slf4j.Logger LOGGER =
            org.slf4j.LoggerFactory.getLogger(ReplayPlayback.class);

    private final Player viewer;
    private final ReplaySegment segment;
    private final SkinManager skinManager;
    private final WorldManager worldManager;
    /** 로그 식별용 리플레이 파일명 (예: report_..._Steve.replay). */
    private final String replayLabel;

    private final Map<Integer, PlayerSkin> skins = new ConcurrentHashMap<>();
    private final Map<Integer, ReplayNPCPlayer> npcs = new HashMap<>();
    private final Map<Integer, Entity> projectileEntities = new HashMap<>();
    private final Map<UUID, ReplayNPCPlayer> npcsByUuid = new HashMap<>();
    /** 플레이어별 마지막으로 알려진 장비 (아직 이벤트를 못 본 NPC 에도 적용). */
    private final Map<Integer, net.minestom.server.item.ItemStack[]> latestEquipment = new HashMap<>();

    private final InstanceContainer instance;
    private Task task;
    private GameMode previousGameMode;
    private boolean previousInvulnerable;
    private boolean stopping;

    private long lastWallMillis;
    private long playedMillis;
    private double speed = 1.0;
    private boolean paused;

    private int lastFrameIndex = -1;
    private int eventCursor = 0;
    private long lastProgressActionbarMillis;
    private final Set<Integer> activeSet = new HashSet<>();
    private final Set<Integer> projectileActiveSet = new HashSet<>();
    private ReplayNPCPlayer followTarget;

    /**
     * @param instance 이미 만들어진 재생 전용 인스턴스 (스키마틱 파싱은 틱 스레드 밖에서 수행).
     */
    public ReplayPlayback(Player viewer, ReplaySegment segment, InstanceContainer instance,
            SkinManager skinManager, WorldManager worldManager, String replayFileName) {
        this.viewer = viewer;
        this.segment = segment;
        this.instance = instance;
        this.skinManager = skinManager;
        this.worldManager = worldManager;
        this.replayLabel = replayFileName == null || replayFileName.isBlank() ? "?" : replayFileName;
    }

    // ────────────────────────────────────────────────────────────────────
    //  시작
    // ────────────────────────────────────────────────────────────────────

    public void start() {
        if (stopping || instance == null) return;
        preloadRecordedChunks();

        for (int i = 0; i < segment.playerUuids.size(); i++) {
            final int playerId = i;
            String name = segment.playerNames.get(i);
            if (name == null || name.isBlank() || name.equals("?")) continue;
            skinManager.fetchSkin(name).thenAccept(skin -> MinecraftServer.getSchedulerManager()
                    .scheduleNextTick(() -> {
                        if (stopping || skin == null) return;
                        skins.put(playerId, skin);
                        ReplayNPCPlayer npc = npcs.get(playerId);
                        if (npc != null && !npc.isRemoved()) {
                            // setSkin 은 인스턴스 진입 후 호출되면 PlayerInfo 제거+추가(새 스킨)와
                            // 리스폰 사이클을 온라인 플레이어(뷰어)에게 브로드캐스트하므로
                            // 별도 탭 목록 재전송은 필요 없다.
                            npc.setSkin(skin);
                        }
                    }));
        }

        previousGameMode = viewer.getGameMode();
        previousInvulnerable = viewer.isInvulnerable();
        Pos camera = initialCameraPos();
        PlayerUtils.teleportOrSetInstance(viewer, instance, camera)
                .thenRun(() -> MinecraftServer.getSchedulerManager().scheduleNextTick(() -> {
                    if (stopping || !viewer.isOnline()) return;
                    viewer.setGameMode(GameMode.SPECTATOR);
                    viewer.setInvulnerable(true);
                }));

        lastWallMillis = System.currentTimeMillis();
        task = MinecraftServer.getSchedulerManager().buildTask(this::tick)
                .repeat(TaskSchedule.tick(1))
                .schedule();

        viewer.sendMessage("§7[리플레이] §f재생을 시작합니다. §7(/replay pause|resume|speed <n>|follow <닉>|stop)");
        viewer.sendMessage("§7[리플레이] §f채팅 기록은 서버 콘솔 로그에서 확인할 수 있습니다.");

        // 신고자 시점 채팅을 게임 내가 아니라 서버 로그(콘솔)로 출력한다.
        logChatTranscript();
    }

    /** 세그먼트의 채팅 이벤트 전체를 서버 로그로 덤프 (재생 중 인게임 표시 대신). */
    private void logChatTranscript() {
        long start = segment.fromMillis;
        java.util.List<String> lines = new java.util.ArrayList<>();
        for (ReplayEvent event : segment.events) {
            if (event.type != ReplayEvent.CHAT) continue;
            // 로그 인젝션 방지: 제어문자/ANSI escape 가 섞인 원본 채팅을 정제해 출력한다.
            String text = org.qoneq.minestom.security.SecurityManager.sanitizeInput(event.text);
            lines.add(String.format(java.util.Locale.ROOT, "[%6.1fs] %s: %s",
                    (event.millis - start) / 1000.0, segment.playerName(event.a), text));
        }
        if (lines.isEmpty()) {
            LOGGER.info("[리플레이 {}] 채팅 기록 없음", replayLabel);
            return;
        }
        LOGGER.info("[리플레이 {}] ── 채팅 기록 ({}건) ──", replayLabel, lines.size());
        for (String line : lines) {
            LOGGER.info("[리플레이 {}] {}", replayLabel, line);
        }
    }

    private Pos initialCameraPos() {
        if (!segment.frames.isEmpty()) {
            ReplayFrame first = segment.frames.get(0);
            if (first.playerCount > 0) {
                int id = first.playerIds[0];
                return new Pos(first.x[0], first.y[0], first.z[0],
                        first.yaw[0] * 0.01f, first.pitch[0] * 0.01f);
            }
            if (first.projectileCount > 0) {
                return new Pos(first.px[0], first.py[0], first.pz[0]);
            }
        }
        return new Pos(0.5, 65.0, 0.5);
    }

    private void preloadRecordedChunks() {
        Set<Long> chunkCoords = new HashSet<>();
        for (ReplayFrame frame : segment.frames) {
            for (int i = 0; i < frame.playerCount; i++) {
                chunkCoords.add(chunkKey((int) frame.x[i] >> 4, (int) frame.z[i] >> 4));
            }
            for (int i = 0; i < frame.projectileCount; i++) {
                chunkCoords.add(chunkKey((int) frame.px[i] >> 4, (int) frame.pz[i] >> 4));
            }
        }
        int loaded = 0;
        for (long key : chunkCoords) {
            if (loaded >= 512) break;
            int cx = (int) (key >> 32);
            int cz = (int) key;
            instance.loadChunk(cx, cz);
            loaded++;
        }
    }

    private static long chunkKey(int x, int z) {
        return ((long) x << 32) | (z & 0xFFFFFFFFL);
    }

    // ────────────────────────────────────────────────────────────────────
    //  틱 (매 틱 실행)
    // ────────────────────────────────────────────────────────────────────

    private void tick() {
        if (stopping) return;
        long now = System.currentTimeMillis();
        if (paused) {
            lastWallMillis = now;
            return;
        }
        long dt = Math.min(now - lastWallMillis, 200); // 렉 점프 방지
        lastWallMillis = now;
        playedMillis += (long) (dt * speed);
        long replayNow = segment.fromMillis + playedMillis;

        if (replayNow >= segment.toMillis) {
            finish();
            return;
        }

        int idx = frameIndexFor(replayNow);
        if (idx < 0) return; // 아직 첫 프레임 도달 전
        lastFrameIndex = idx;

        ReplayFrame current = segment.frames.get(idx);
        ReplayFrame next = idx + 1 < segment.frames.size() ? segment.frames.get(idx + 1) : null;
        double ratio = 0.0;
        if (next != null && next.millis > current.millis) {
            ratio = Math.clamp((double) (replayNow - current.millis) / (next.millis - current.millis), 0.0, 1.0);
        }

        updatePlayers(current, next, ratio);
        updateProjectiles(current, next, ratio);
        emitEvents(replayNow);

        // 진행 상황 액션바 (1초 간격 — 데미지 액션바와 공유)
        if (now - lastProgressActionbarMillis >= 1000) {
            lastProgressActionbarMillis = now;
            long elapsed = Math.max(0, playedMillis);
            long total = Math.max(1, segment.toMillis - segment.fromMillis);
            int percent = (int) Math.min(100, elapsed * 100 / total);
            String bar = progressBar(percent);
            String status = paused ? "§e❚❚ 일시정지" : "§a▶ 재생";
            viewer.sendActionBar(Component.text(
                    "§7[리플레이] " + status + " §8" + bar + " §f" + percent + "%"
                            + " §7(" + (elapsed / 1000) + "s / " + (total / 1000) + "s, "
                            + String.format("%.2f", speed) + "x)"));
        }

        if (followTarget != null && !followTarget.isRemoved()) {
            viewer.spectate(followTarget);
        }
    }

    private static String progressBar(int percent) {
        int filled = Math.round(percent / 10f);
        return "§a".repeat(filled) + "§8".repeat(Math.max(0, 10 - filled));
    }

    private void updatePlayers(ReplayFrame current, ReplayFrame next, double ratio) {
        activeSet.clear();
        for (int i = 0; i < current.playerCount; i++) {
            int id = current.playerIds[i];
            activeSet.add(id);
            int nextIdx = next != null ? indexOfPlayer(next, id) : -1;

            float x = lerp(current.x[i], nextIdx >= 0 ? next.x[nextIdx] : current.x[i], ratio);
            float y = lerp(current.y[i], nextIdx >= 0 ? next.y[nextIdx] : current.y[i], ratio);
            float z = lerp(current.z[i], nextIdx >= 0 ? next.z[nextIdx] : current.z[i], ratio);
            float yaw = lerpAngle(current.yaw[i] * 0.01f,
                    nextIdx >= 0 ? next.yaw[nextIdx] * 0.01f : current.yaw[i] * 0.01f, ratio);
            float pitch = lerpAngle(current.pitch[i] * 0.01f,
                    nextIdx >= 0 ? next.pitch[nextIdx] * 0.01f : current.pitch[i] * 0.01f, ratio);

            ReplayNPCPlayer npc = npcs.get(id);
            if (npc == null || npc.isRemoved()) {
                npc = spawnNpc(id);
                npcs.put(id, npc);
                npcsByUuid.put(segment.playerUuids.get(id), npc);
            }
            if (npc.getInstance() != null && npcMoved(npc, x, y, z, yaw, pitch)) {
                npc.teleport(new Pos(x, y, z, yaw, pitch));
                net.minestom.server.coordinate.Vec velocity = npc.getVelocity();
                if (velocity.x() != 0 || velocity.y() != 0 || velocity.z() != 0) {
                    npc.setVelocity(Vec.ZERO);
                }
            }
            // 체력 패킷은 값이 실제로 바뀌었을 때만 (패킷 스팸 방지)
            float targetHealth = (current.health[i] & 0xFF) / 12.75f;
            if (Math.abs(npc.getHealth() - targetHealth) > 0.01f) {
                npc.setHealth(targetHealth);
            }
            // 스니킹 자세 반영 (패킷은 바뀔 때만)
            boolean sneaking = (current.flags[i] & 2) != 0;
            if (npc.isSneaking() != sneaking) {
                npc.setSneaking(sneaking);
            }
        }

        // 더 이상 프레임에 없는 NPC 제거 (다음 프레임에도 없을 때만)
        npcs.entrySet().removeIf(entry -> {
            int id = entry.getKey();
            if (activeSet.contains(id)) return false;
            if (next != null && indexOfPlayer(next, id) >= 0) return false;
            ReplayNPCPlayer npc = entry.getValue();
            if (followTarget == npc) followTarget = null;
            // 탭 목록에서도 제거 (닉네임/스킨 데이터 정리)
            if (viewer.isOnline()) viewer.sendPacket(npc.getRemovePlayerListPacket());
            npc.remove();
            npcsByUuid.remove(segment.playerUuids.get(id), npc);
            return true;
        });
    }

    /** 텔레포트 패킷을 아끼기 위한 이동 판정 (정지 NPC 는 패킷을 보내지 않는다). */
    private static boolean npcMoved(net.minestom.server.entity.LivingEntity npc, float x, float y, float z,
            float yaw, float pitch) {
        Pos pos = npc.getPosition();
        return Math.abs(pos.x() - x) > 1e-3
                || Math.abs(pos.y() - y) > 1e-3
                || Math.abs(pos.z() - z) > 1e-3
                || Math.abs(pos.yaw() - yaw) > 0.05f
                || Math.abs(pos.pitch() - pitch) > 0.05f;
    }

    private void updateProjectiles(ReplayFrame current, ReplayFrame next, double ratio) {
        projectileActiveSet.clear();
        for (int i = 0; i < current.projectileCount; i++) {
            int key = current.pEntityIds[i];
            projectileActiveSet.add(key);
            int nextIdx = next != null ? indexOfProjectile(next, key) : -1;
            float x = lerp(current.px[i], nextIdx >= 0 ? next.px[nextIdx] : current.px[i], ratio);
            float y = lerp(current.py[i], nextIdx >= 0 ? next.py[nextIdx] : current.py[i], ratio);
            float z = lerp(current.pz[i], nextIdx >= 0 ? next.pz[nextIdx] : current.pz[i], ratio);

            Entity entity = projectileEntities.get(key);
            if (entity == null || entity.isRemoved()) {
                entity = spawnProjectile(current.pTypeIdx[i] & 0xFF);
                projectileEntities.put(key, entity);
            }
            if (entity.getInstance() != null) {
                if (projectileMoved(entity, x, y, z)) {
                    entity.teleport(new Pos(x, y, z));
                }
                // 발사체가 이동 방향을 바라보게 회전 (화살/펄 방향 표현)
                if (nextIdx >= 0) {
                    float dx = next.px[nextIdx] - current.px[i];
                    float dy = next.py[nextIdx] - current.py[i];
                    float dz = next.pz[nextIdx] - current.pz[i];
                    if (dx != 0 || dy != 0 || dz != 0) {
                        float yaw = (float) Math.toDegrees(Math.atan2(dx, dz));
                        float pitch = (float) Math.toDegrees(Math.atan2(
                                dy, Math.sqrt(dx * dx + dz * dz)));
                        entity.setView(yaw, pitch);
                    }
                }
                net.minestom.server.coordinate.Vec velocity = entity.getVelocity();
                if (velocity.x() != 0 || velocity.y() != 0 || velocity.z() != 0) {
                    entity.setVelocity(Vec.ZERO);
                }
            }
        }

        projectileEntities.entrySet().removeIf(entry -> {
            if (projectileActiveSet.contains(entry.getKey())) return false;
            if (next != null && indexOfProjectile(next, entry.getKey()) >= 0) return false;
            Entity entity = entry.getValue();
            if (!entity.isRemoved()) entity.remove();
            return true;
        });
    }

    private static boolean projectileMoved(Entity entity, float x, float y, float z) {
        Pos pos = entity.getPosition();
        return Math.abs(pos.x() - x) > 1e-3
                || Math.abs(pos.y() - y) > 1e-3
                || Math.abs(pos.z() - z) > 1e-3;
    }

    private ReplayNPCPlayer spawnNpc(int id) {
        UUID uuid = segment.playerUuids.get(id);
        String name = segment.playerName(id);
        ReplayNPCPlayer npc = new ReplayNPCPlayer(uuid, name);
        npc.setTag(REPLAY_ENTITY, true);
        PlayerSkin skin = skins.get(id);
        if (skin != null) npc.setSkin(skin);
        npc.setCustomName(Component.text(name, NamedTextColor.WHITE));
        npc.setCustomNameVisible(true);
        npc.setHasPhysics(false);
        npc.setNoGravity(true);
        npc.setAutoViewEntities(false);
        net.minestom.server.item.ItemStack[] equipment = latestEquipment.get(id);
        if (equipment != null) applyEquipment(npc, equipment);
        Pos pos = currentPositionOf(id);
        // 탭 목록(플레이어 목록) 등록은 스폰 패킷보다 먼저 가야 스킨/닉네임이 렌더링된다.
        // Minestom은 Player 엔티티 스폰 시 이 패킷을 자동으로 보내지 않으므로 직접 전송한다.
        if (viewer.isOnline()) viewer.sendPacket(npc.getAddPlayerListPacket());
        PlayerUtils.teleportOrSetInstance(npc, instance, pos);
        return npc;
    }

    private Entity spawnProjectile(int typeIndex) {
        String key = typeIndex >= 0 && typeIndex < segment.projectileTypes.size()
                ? segment.projectileTypes.get(typeIndex) : "minecraft:arrow";
        EntityType type = EntityType.fromKey(key);
        if (type == null) type = EntityType.fromKey("minecraft:arrow");
        Entity entity = new Entity(type);
        entity.setTag(REPLAY_ENTITY, true);
        entity.setHasPhysics(false);
        entity.setNoGravity(true);
        entity.setAutoViewEntities(false);
        Pos pos = currentPositionOfProjectile(typeIndex);
        PlayerUtils.teleportOrSetInstance(entity, instance, pos);
        return entity;
    }

    private Pos currentPositionOf(int id) {
        for (int i = lastFrameIndex; i >= 0 && i >= lastFrameIndex - 3; i--) {
            ReplayFrame frame = segment.frames.get(i);
            int idx = indexOfPlayer(frame, id);
            if (idx >= 0) {
                return new Pos(frame.x[idx], frame.y[idx], frame.z[idx],
                        frame.yaw[idx] * 0.01f, frame.pitch[idx] * 0.01f);
            }
        }
        return new Pos(0.5, 65.0, 0.5);
    }

    private Pos currentPositionOfProjectile(int typeIndex) {
        for (int i = lastFrameIndex; i >= 0 && i >= lastFrameIndex - 3; i--) {
            ReplayFrame frame = segment.frames.get(i);
            for (int j = 0; j < frame.projectileCount; j++) {
                if ((frame.pTypeIdx[j] & 0xFF) == typeIndex) {
                    return new Pos(frame.px[j], frame.py[j], frame.pz[j]);
                }
            }
        }
        return new Pos(0.5, 65.0, 0.5);
    }

    // ────────────────────────────────────────────────────────────────────
    //  프레임 탐색 / 보간 헬퍼
    // ────────────────────────────────────────────────────────────────────

    private int frameIndexFor(long replayNow) {
        if (segment.frames.isEmpty()) return -1;
        int lo = 0;
        int hi = segment.frames.size() - 1;
        if (replayNow < segment.frames.get(0).millis) return -1;
        while (lo <= hi) {
            int mid = (lo + hi) >>> 1;
            if (segment.frames.get(mid).millis <= replayNow) {
                lo = mid + 1;
            } else {
                hi = mid - 1;
            }
        }
        return hi;
    }

    private static int indexOfPlayer(ReplayFrame frame, int id) {
        for (int i = 0; i < frame.playerCount; i++) {
            if (frame.playerIds[i] == id) return i;
        }
        return -1;
    }

    private static int indexOfProjectile(ReplayFrame frame, int entityId) {
        for (int i = 0; i < frame.projectileCount; i++) {
            if (frame.pEntityIds[i] == entityId) return i;
        }
        return -1;
    }

    private static float lerp(float a, float b, double ratio) {
        return (float) (a + (b - a) * ratio);
    }

    private static float lerpAngle(float a, float b, double ratio) {
        float delta = (float) (((b - a) % 360 + 540) % 360 - 180);
        return a + delta * (float) ratio;
    }

    // ────────────────────────────────────────────────────────────────────
    //  이벤트 재생
    // ────────────────────────────────────────────────────────────────────

    private void emitEvents(long replayNow) {
        // 이벤트는 캡처 시 오름차순 정렬이므로 커서만 앞으로 이동한다.
        while (eventCursor < segment.events.size()
                && segment.events.get(eventCursor).millis <= replayNow) {
            ReplayEvent event = segment.events.get(eventCursor++);
            switch (event.type) {
                case ReplayEvent.CHAT -> {
                    // 채팅은 인게임 대신 서버 로그로 출력된다 (logChatTranscript 참고)
                }
                case ReplayEvent.DAMAGE -> {
                    if (event.a >= 0) {
                        viewer.sendActionBar(Component.text(
                                "§e" + segment.playerName(event.a) + " §7→ §c" + segment.playerName(event.b)
                                        + " §7-§f " + String.format("%.1f", event.amount) + "❤"));
                    }
                }
                case ReplayEvent.KILL -> viewer.sendMessage(Component.text(
                        "§c☠ §e" + segment.playerName(event.a) + "§7님이 "
                                + (event.b >= 0 ? "§c" + segment.playerName(event.b) + "§7님에게" : "")
                                + " 처치당했습니다"));
                case ReplayEvent.PLAYER_JOIN -> viewer.sendMessage(Component.text(
                        "§7[리플레이] §a" + segment.playerName(event.a) + "§7님이 전투에 합류"));
                case ReplayEvent.PLAYER_LEAVE -> viewer.sendMessage(Component.text(
                        "§7[리플레이] §c" + segment.playerName(event.a) + "§7님이 퇴장"));
                case ReplayEvent.BLOCK_BREAK -> applyBlock(event.a, event.b, event.c,
                        net.minestom.server.instance.block.Block.AIR);
                case ReplayEvent.BLOCK_PLACE -> {
                    try {
                        applyBlock(event.a, event.b, event.c,
                                net.minestom.server.instance.block.Block.fromStateId(Integer.parseInt(event.text)));
                    } catch (NumberFormatException ignored) {
                        // 손상된 상태 id 무시
                    }
                }
                case ReplayEvent.EQUIPMENT -> {
                    try {
                        net.minestom.server.item.ItemStack[] stacks = ReplayEquipmentCodec.decode(event.text);
                        latestEquipment.put(event.a, stacks);
                        ReplayNPCPlayer npc = npcs.get(event.a);
                        if (npc != null && !npc.isRemoved()) applyEquipment(npc, stacks);
                    } catch (RuntimeException ignored) {
                        // 손상된 페이로드는 무시하고 기본 상태 유지
                    }
                }
                default -> { }
            }
        }
    }

    private static void applyEquipment(ReplayNPCPlayer npc, net.minestom.server.item.ItemStack[] stacks) {
        for (int i = 0; i < ReplayEquipmentCodec.SLOTS.length && i < stacks.length; i++) {
            npc.setEquipment(ReplayEquipmentCodec.SLOTS[i], stacks[i]);
        }
    }

    /** 재생 인스턴스에 블록 변화를 적용 (청크가 언로드된 위치는 무시). */
    private void applyBlock(int x, int y, int z, net.minestom.server.instance.block.Block block) {
        var blockVec = new net.minestom.server.coordinate.BlockVec(x, y, z);
        if (!instance.isChunkLoaded(blockVec)) return;
        try {
            instance.setBlock(blockVec, block);
        } catch (RuntimeException failure) {
            org.qoneq.minestom.util.SafeLog.warn("Replay block apply skipped", failure);
        }
    }

    // ────────────────────────────────────────────────────────────────────
    //  재생 컨트롤
    // ────────────────────────────────────────────────────────────────────

    public void pause() {
        if (paused || stopping) return;
        paused = true;
        viewer.sendMessage("§7[리플레이] §f일시정지. §7(/replay resume)");
    }

    public void resume() {
        if (!paused || stopping) return;
        paused = false;
        lastWallMillis = System.currentTimeMillis();
        viewer.sendMessage("§7[리플레이] §f재생 재개.");
    }

    public void setSpeed(double newSpeed) {
        if (stopping) return;
        speed = Math.clamp(newSpeed, 0.25, 8.0);
        viewer.sendMessage("§7[리플레이] §f재생 속도: §e" + String.format("%.2f", speed) + "x");
    }

    public double speed() {
        return speed;
    }

    public boolean paused() {
        return paused;
    }

    /** 특정 플레이어 이름을 카메라가 따라가게 한다. 없으면 해제. */
    public void follow(String playerName) {
        ReplayNPCPlayer target = null;
        for (int i = 0; i < segment.playerNames.size(); i++) {
            if (segment.playerNames.get(i).equalsIgnoreCase(playerName)) {
                target = npcsByUuid.get(segment.playerUuids.get(i));
                if (target == null || target.isRemoved()) {
                    viewer.sendMessage("§c아직 등장하지 않은 플레이어입니다. 잠시 후 다시 시도하세요.");
                    return;
                }
                break;
            }
        }
        if (target == null) {
            viewer.sendMessage("§c이 리플레이에 없는 플레이어입니다: " + playerName);
            return;
        }
        followTarget = target;
        viewer.spectate(target);
        viewer.sendMessage("§7[리플레이] §f" + playerName + "님을 따라갑니다.");
    }

    public void unfollow() {
        followTarget = null;
        viewer.sendMessage("§7[리플레이] §f카메라를 해제했습니다.");
    }

    // ────────────────────────────────────────────────────────────────────
    //  종료
    // ────────────────────────────────────────────────────────────────────

    public void finish() {
        if (stopping) return;
        if (viewer.isOnline()) {
            viewer.sendMessage("§7[리플레이] §f재생이 끝났습니다.");
        }
        stop();
    }

    public void stop() {
        if (stopping) return;
        stopping = true;
        if (task != null) task.cancel();
        task = null;

        for (ReplayNPCPlayer npc : npcs.values()) {
            if (!npc.isRemoved()) {
                if (viewer.isOnline()) viewer.sendPacket(npc.getRemovePlayerListPacket());
                npc.remove();
            }
        }
        npcs.clear();
        npcsByUuid.clear();
        for (Entity entity : projectileEntities.values()) {
            if (!entity.isRemoved()) entity.remove();
        }
        projectileEntities.clear();
        followTarget = null;

        MinecraftServer.getSchedulerManager().scheduleNextTick(() -> {
            if (viewer.isOnline()) {
                viewer.setGameMode(previousGameMode);
                viewer.setInvulnerable(previousInvulnerable);
                PlayerUtils.teleportOrSetInstance(viewer,
                        worldManager.getLobby(), worldManager.getLobbySpawn())
                        .exceptionally(failure -> {
                            org.qoneq.minestom.util.SafeLog.warn(
                                    "Failed to return viewer to lobby after replay", failure);
                            return null;
                        });
            }
            if (MinecraftServer.getInstanceManager().getInstances().contains(instance)) {
                MinecraftServer.getInstanceManager().unregisterInstance(instance);
            }
            worldManager.removeInstanceTracking(instance);
        });
    }

    public boolean isStopping() {
        return stopping;
    }
}
