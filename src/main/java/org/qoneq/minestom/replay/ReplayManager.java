package org.qoneq.minestom.replay;

import net.minestom.server.MinecraftServer;
import net.minestom.server.entity.Player;
import net.minestom.server.event.GlobalEventHandler;
import net.minestom.server.event.instance.AddEntityToInstanceEvent;
import net.minestom.server.event.instance.RemoveEntityFromInstanceEvent;
import net.minestom.server.event.player.PlayerChatEvent;
import net.minestom.server.event.player.PlayerDeathEvent;
import net.minestom.server.event.player.PlayerDisconnectEvent;
import net.minestom.server.instance.Instance;
import net.minestom.server.timer.TaskSchedule;
import org.qoneq.minestom.manager.SkinManager;
import java.io.IOException;
import java.io.UncheckedIOException;
import org.qoneq.minestom.manager.WorldManager;
import org.qoneq.minestom.util.SafeLog;

import java.util.Map;
import java.util.Set;
import java.util.UUID;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.ConcurrentHashMap;

/**
 * 리플레이 시스템의 전역 관리자.
 *
 * <ul>
 *   <li>인스턴스별 {@link ReplayRecorder} 수명주기 (생성/틱/유휴 정리)</li>
 *   <li>채팅·데미지·킬·입퇴장 이벤트를 레코더로 라우팅</li>
 *   <li>신고용 세그먼트 캡처와 관리자 재생 세션 시작/종료</li>
 * </ul>
 *
 * <p>레코더는 서버 틱 스레드에서만 다루고, 파일 IO(재생 로드)는 전용 단일
 * 스레드로 돌려 틱을 막지 않는다.</p>
 */
public final class ReplayManager {
    private final WorldManager worldManager;
    private final SkinManager skinManager;
    private final org.qoneq.minestom.game.GameManager gameManager;
    private final org.qoneq.minestom.manager.DuelManager duelManager;
    private final Map<Instance, ReplayRecorder> recorders = new ConcurrentHashMap<>();
    private final Map<UUID, ReplayPlayback> playbacks = new ConcurrentHashMap<>();
    private final java.util.concurrent.ExecutorService ioExecutor =
            java.util.concurrent.Executors.newSingleThreadExecutor(
                    Thread.ofPlatform().daemon().name("replay-io").factory());

    public ReplayManager(WorldManager worldManager, SkinManager skinManager,
            org.qoneq.minestom.game.GameManager gameManager,
            org.qoneq.minestom.manager.DuelManager duelManager) {
        this.worldManager = worldManager;
        this.skinManager = skinManager;
        this.gameManager = gameManager;
        this.duelManager = duelManager;
    }

    // ────────────────────────────────────────────────────────────────────
    //  시작 / 틱
    // ────────────────────────────────────────────────────────────────────

    public void start() {
        if (!ReplayConfig.ENABLED) return;
        MinecraftServer.getSchedulerManager().buildTask(this::tickAll)
                .repeat(TaskSchedule.tick(ReplayConfig.INTERVAL_TICKS))
                .schedule();
    }

    private void tickAll() {
        long now = System.currentTimeMillis();
        Set<Instance> instances = MinecraftServer.getInstanceManager().getInstances();
        for (Instance instance : instances) {
            if (instance.getPlayers().isEmpty()) continue;
            if (Boolean.TRUE.equals(instance.getTag(ReplayTemplates.TAG_REPLAY_WORLD))) continue;
            recorders.computeIfAbsent(instance, ReplayRecorder::new).tick(now);
        }
        // 인스턴스가 사라졌거나, 오래 비어 있던 레코더 정리
        long idleCutoff = now - ReplayConfig.RETENTION_SECONDS * 2000L;
        recorders.entrySet().removeIf(entry -> {
            Instance instance = entry.getKey();
            if (!instances.contains(instance)) return true;
            if (!instance.getPlayers().isEmpty()) return false;
            return entry.getValue().lastPlayerMillis() < idleCutoff;
        });
    }

    public boolean isEnabled() {
        return ReplayConfig.ENABLED;
    }

    // ────────────────────────────────────────────────────────────────────
    //  이벤트 라우팅
    // ────────────────────────────────────────────────────────────────────

    public void registerListeners(GlobalEventHandler handler) {
        if (!ReplayConfig.ENABLED) return;

        handler.addListener(PlayerChatEvent.class, event -> {
            Player player = event.getPlayer();
            if (!player.isOnline()) return;
            ReplayRecorder recorder = recorders.get(player.getInstance());
            if (recorder != null) recorder.recordChat(player, event.getRawMessage());
        });

        handler.addListener(io.github.togar2.pvp.events.FinalDamageEvent.class, event -> {
            if (event.isCancelled() || !(event.getEntity() instanceof Player victim)) return;
            UUID attacker = org.qoneq.minestom.listener.CombatListener.getLastAttacker(victim.getUuid());
            ReplayRecorder recorder = recorders.get(victim.getInstance());
            if (recorder != null) {
                recorder.recordDamage(victim, attacker, (float) event.getDamage().getAmount());
            }
        });

        handler.addListener(PlayerDeathEvent.class, event -> {
            Player victim = event.getPlayer();
            ReplayRecorder recorder = recorders.get(victim.getInstance());
            if (recorder != null) {
                recorder.recordKill(victim, org.qoneq.minestom.listener.CombatListener.getLastAttacker(victim.getUuid()));
            }
        });

        handler.addListener(AddEntityToInstanceEvent.class, event -> {
            if (!(event.getEntity() instanceof Player player) || !player.isOnline()) return;
            if (Boolean.TRUE.equals(event.getInstance().getTag(ReplayTemplates.TAG_REPLAY_WORLD))) return;
            recorders.computeIfAbsent(event.getInstance(), ReplayRecorder::new).recordJoin(player);
        });

        handler.addListener(RemoveEntityFromInstanceEvent.class, event -> {
            if (!(event.getEntity() instanceof Player player) || !player.isOnline()) return;
            ReplayRecorder recorder = recorders.get(event.getInstance());
            if (recorder != null) recorder.recordLeave(player);
        });

        // 재생 도중 관리자가 접속을 끊으면 세션 정리
        handler.addListener(PlayerDisconnectEvent.class, event -> {
            ReplayPlayback playback = playbacks.remove(event.getPlayer().getUuid());
            if (playback != null) playback.stop();
        });
    }

    /**
     * 블록 파괴/설치 기록 리스너. FFA/듀얼 인스턴스에서만 기록하고,
     * {@code Main} 에서 보호 리스너(취소 로직) 뒤에 호출해 최종 취소 상태를 본다.
     */
    public void registerBlockListeners(GlobalEventHandler handler) {
        if (!ReplayConfig.ENABLED) return;

        handler.addListener(net.minestom.server.event.player.PlayerBlockBreakEvent.class, event -> {
            if (event.isCancelled()) return;
            Player player = event.getPlayer();
            if (player == null || !player.isOnline()) return;
            Instance instance = event.getInstance();
            if (!recordableBlockInstance(instance)) return;
            var pos = event.getBlockPosition();
            ReplayRecorder recorder = recorders.get(instance);
            if (recorder != null) {
                recorder.recordBlock(pos.blockX(), pos.blockY(), pos.blockZ(),
                        ReplayEvent.BLOCK_BREAK, 0);
            }
        });

        handler.addListener(net.minestom.server.event.player.PlayerBlockPlaceEvent.class, event -> {
            if (event.isCancelled()) return;
            Player player = event.getPlayer();
            if (player == null || !player.isOnline()) return;
            Instance instance = event.getInstance();
            if (!recordableBlockInstance(instance)) return;
            var pos = event.getBlockPosition();
            ReplayRecorder recorder = recorders.get(instance);
            if (recorder != null) {
                recorder.recordBlock(pos.blockX(), pos.blockY(), pos.blockZ(),
                        ReplayEvent.BLOCK_PLACE, event.getBlock().stateId());
            }
        });
    }

    private boolean recordableBlockInstance(Instance instance) {
        if (instance == null) return false;
        if (Boolean.TRUE.equals(instance.getTag(ReplayTemplates.TAG_REPLAY_WORLD))) return false;
        return worldManager.isFfaInstance(instance) || worldManager.isDuelInstance(instance);
    }

    // ────────────────────────────────────────────────────────────────────
    //  캡처
    // ────────────────────────────────────────────────────────────────────

    /** 특정 인스턴스의 [fromMillis, toMillis] 구간을 캡처. 없으면 null. */
    public ReplaySegment capture(Instance instance, long fromMillis, long toMillis) {
        ReplayRecorder recorder = recorders.get(instance);
        if (recorder == null) return null;
        return recorder.capture(fromMillis, toMillis);
    }

    // ────────────────────────────────────────────────────────────────────
    //  재생
    // ────────────────────────────────────────────────────────────────────

    public boolean isPlaying(Player viewer) {
        return playbacks.containsKey(viewer.getUuid());
    }

    public ReplayPlayback getPlayback(Player viewer) {
        return playbacks.get(viewer.getUuid());
    }

    /**
     * 신고 리플레이 파일을 비동기로 로드해 관리자 뷰어의 재생 세션을 시작한다.
     * 서버 틱 스레드에서 호출할 것.
     */
    public void startPlayback(Player viewer, String replayFileName) {
        if (!ReplayConfig.ENABLED) {
            viewer.sendMessage("§c리플레이 기능이 비활성화되어 있습니다.");
            return;
        }
        if (playbacks.containsKey(viewer.getUuid())) {
            viewer.sendMessage("§c이미 리플레이를 재생 중입니다. §7(/replay stop)");
            return;
        }
        if (gameManager.isInCombat(viewer) || duelManager.isInDuel(viewer)) {
            viewer.sendMessage("§c전투 중에는 리플레이를 볼 수 없습니다. 전투가 끝난 후 시도하세요.");
            return;
        }
        if (replayFileName == null || replayFileName.isBlank()) {
            viewer.sendMessage("§c리플레이 파일 정보가 없습니다.");
            return;
        }

        java.nio.file.Path file = ReplayConfig.REPLAY_DIR.resolve(replayFileName);
        // 파일 로드 + 재생 인스턴스 생성(스키마틱 파싱) 은 틱 스레드를 막지 않도록
        // 전용 IO 스레드에서 수행한다.
        CompletableFuture<PreparedPlayback> loadFuture = CompletableFuture.supplyAsync(() -> {
            try {
                ReplaySegment segment = ReplaySegmentIO.read(file);
                net.minestom.server.instance.InstanceContainer instance =
                        ReplayTemplates.createPlaybackInstance(segment.worldTemplate);
                return new PreparedPlayback(segment, instance);
            } catch (IOException failure) {
                throw new UncheckedIOException(failure);
            }
        }, ioExecutor);

        loadFuture.whenComplete((prepared, failure) ->
                MinecraftServer.getSchedulerManager().scheduleNextTick(() -> {
                    if (failure != null) {
                        SafeLog.warn("Failed to load replay file " + file, failure);
                        if (viewer.isOnline()) {
                            viewer.sendMessage("§c리플레이 파일을 읽지 못했습니다: " + replayFileName);
                        }
                        return;
                    }
                    if (!viewer.isOnline() || playbacks.containsKey(viewer.getUuid())) {
                        // 뷰어가 나가 있거나 이미 재생 중이면 준비된 인스턴스는 정리한다
                        MinecraftServer.getInstanceManager().unregisterInstance(prepared.instance());
                        return;
                    }
                    ReplayPlayback playback = new ReplayPlayback(viewer, prepared.segment(),
                            prepared.instance(), skinManager, worldManager, replayFileName);
                    try {
                        playback.start();
                        playbacks.put(viewer.getUuid(), playback);
                    } catch (RuntimeException startFailure) {
                        SafeLog.warn("Failed to start replay for " + viewer.getUsername(), startFailure);
                        viewer.sendMessage("§c리플레이를 시작하지 못했습니다.");
                        MinecraftServer.getInstanceManager().unregisterInstance(prepared.instance());
                    }
                }));
    }

    private record PreparedPlayback(ReplaySegment segment,
            net.minestom.server.instance.InstanceContainer instance) {}

    public void stopPlayback(Player viewer) {
        ReplayPlayback playback = playbacks.remove(viewer.getUuid());
        if (playback != null) playback.stop();
    }

    public void onShutdown() {
        for (ReplayPlayback playback : playbacks.values()) {
            try {
                playback.stop();
            } catch (RuntimeException failure) {
                SafeLog.warn("Failed to stop a replay during shutdown", failure);
            }
        }
        playbacks.clear();
        ioExecutor.shutdown();
    }

    public WorldManager worldManager() {
        return worldManager;
    }
}
