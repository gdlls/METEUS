package org.qoneq.minestom.replay;

import net.minestom.server.MinecraftServer;
import net.minestom.server.coordinate.Pos;
import net.minestom.server.instance.Instance;
import net.minestom.server.instance.InstanceContainer;
import net.minestom.server.instance.LightingChunk;
import net.minestom.server.instance.block.Block;
import net.minestom.server.tag.Tag;

import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.CompletableFuture;

/**
 * 녹화 인스턴스의 세계 템플릿 감지와, 재생 전용 인스턴스 생성.
 *
 * <p>FFA 공유 인스턴스는 kit_arena 스키마틱, 듀얼 인스턴스는 평평한
 * DuelArena 제네레이터를 재생용으로 재현한다. SUMO 듀얼은 v1 에서
 * 평평한 아레나로 재생된다 (위치/이동 증거에는 충분).</p>
 */
public final class ReplayTemplates {
    public static final String KIT_ARENA = "kit_arena";
    public static final String FLAT = "flat";
    public static final String SUMO = "sumo";

    private static final Tag<Boolean> TAG_FFA = Tag.Boolean("ffa");
    private static final Tag<Boolean> TAG_DUEL = Tag.Boolean("duel");
    private static final Tag<Boolean> TAG_SUMO = Tag.Boolean("sumo");
    /** 재생 전용 인스턴스 표식: 리플레이 시스템이 이 인스턴스를 녹화/추적하지 않도록 한다. */
    public static final Tag<Boolean> TAG_REPLAY_WORLD = Tag.Boolean("replay_world");

    private ReplayTemplates() {}

    public static String of(Instance instance) {
        if (instance == null) return FLAT;
        if (Boolean.TRUE.equals(instance.getTag(TAG_FFA))) return KIT_ARENA;
        if (Boolean.TRUE.equals(instance.getTag(TAG_DUEL))) {
            return Boolean.TRUE.equals(instance.getTag(TAG_SUMO)) ? SUMO : FLAT;
        }
        return FLAT;
    }

    /** 재생 전용 인스턴스를 만든다 (서버 틱 스레드에서 호출). */
    public static InstanceContainer createPlaybackInstance(String template) {
        InstanceContainer instance = MinecraftServer.getInstanceManager().createInstanceContainer();
        instance.setChunkSupplier(LightingChunk::new);
        instance.setTimeRate(0);
        instance.setTime(1000);
        instance.setTag(TAG_REPLAY_WORLD, true);
        instance.setExplosionSupplier(new org.qoneq.minestom.combat.Vanilla121ExplosionSupplier());

        if (KIT_ARENA.equals(template)) {
            instance.setChunkLoader(new org.qoneq.minestom.util.SafeAnvilLoader(
                    java.nio.file.Paths.get("kit_arena")));
            instance.setGenerator(unit -> {});
            Pos spawn = org.qoneq.minestom.manager.WorldManager.KIT_ARENA_SPAWN;
            preloadChunks(instance, spawn, 8);
            return instance;
        }
        if (SUMO.equals(template)) {
            instance.setGenerator(org.qoneq.minestom.util.SumoArenaGenerator.create());
            instance.setWorldBorder(instance.getWorldBorder().withCenter(0, 0).withDiameter(200));
            preloadChunks(instance, new Pos(0.5, 65.0, 0.5), 10);
            return instance;
        }
        instance.setGenerator(org.qoneq.minestom.util.DuelArenaGenerator.create());
        instance.setWorldBorder(instance.getWorldBorder()
                .withCenter(0, 0)
                .withDiameter(org.qoneq.minestom.util.DuelArenaGenerator.HALF * 2));
        preloadChunks(instance, new Pos(0.5, 65.0, 0.5), 10);
        return instance;
    }

    private static void preloadChunks(InstanceContainer instance, Pos center, int radius) {
        int centerX = (int) center.x() >> 4;
        int centerZ = (int) center.z() >> 4;
        List<CompletableFuture<?>> loads = new ArrayList<>((radius * 2 + 1) * (radius * 2 + 1));
        for (int x = -radius; x <= radius; x++) {
            for (int z = -radius; z <= radius; z++) {
                loads.add(instance.loadChunk(centerX + x, centerZ + z));
            }
        }
        CompletableFuture.allOf(loads.toArray(CompletableFuture[]::new));
    }
}
