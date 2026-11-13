package com.meteus.util;

import org.bukkit.World;
import org.bukkit.plugin.Plugin;

import java.lang.invoke.MethodHandle;
import java.lang.invoke.MethodHandles;
import java.lang.invoke.MethodType;

/**
 * "청크 1개만 로드 유지" 티켓.
 *
 * <p>Bukkit 의 {@link World#addPluginChunkTicket} / {@link World#setChunkForceLoaded} 는 강제 로드 레벨이라
 * 청크 1개를 잡으면 주변 5x5 가 로드되고 3x3 이 틱한다. 블록을 읽거나 플레이어가 이미 로드된 청크에
 * 도착하게 하려는 용도에는 낭비다. MEPER 서버면 그 청크 1개만 FULL 로 유지하는 티켓을 쓴다.
 * 티켓은 (플러그인, owner) 별로 따로 잡히므로 셀 유지 티켓과 빌드 티켓처럼 같은 청크를 잡은 소유자가
 * 서로의 티켓을 풀지 않는다.</p>
 *
 * <p>MEPER 가 아니면 예전 동작을 그대로 쓴다: {@link Kind#FORCE} 는 force-load,
 * {@link Kind#TICKET} 은 Bukkit 플러그인 티켓.</p>
 */
public final class ChunkTickets {

    /** MEPER 가 아닐 때 쓸 예전 방식. */
    public enum Kind { FORCE, TICKET }

    private static final MethodHandle ADD;
    private static final MethodHandle REMOVE;
    private static final MethodHandle REMOVE_ALL;

    static {
        MethodHandle add = null, remove = null, removeAll = null;
        try {
            Class<?> meper = Class.forName("io.papermc.paper.util.MeperChunkTickets");
            MethodHandles.Lookup lookup = MethodHandles.publicLookup();
            add = lookup.findStatic(meper, "addFullTicket",
                    MethodType.methodType(boolean.class, World.class, int.class, int.class, Plugin.class, String.class));
            remove = lookup.findStatic(meper, "removeFullTicket",
                    MethodType.methodType(boolean.class, World.class, int.class, int.class, Plugin.class, String.class));
            removeAll = lookup.findStatic(meper, "removeAllFullTickets",
                    MethodType.methodType(void.class, World.class, Plugin.class));
        } catch (Throwable ignored) {
            add = remove = removeAll = null;
        }
        ADD = add;
        REMOVE = remove;
        REMOVE_ALL = removeAll;
    }

    private ChunkTickets() {}

    public static boolean isSingleChunk() {
        return ADD != null;
    }

    public static void add(World world, int chunkX, int chunkZ, Plugin plugin, String owner, Kind fallback) {
        if (ADD != null) {
            try {
                boolean added = (boolean) ADD.invokeExact(world, chunkX, chunkZ, plugin, owner);
                return;
            } catch (Throwable ignored) {
                // 아래 예전 방식으로 대체
            }
        }
        if (fallback == Kind.FORCE) {
            world.setChunkForceLoaded(chunkX, chunkZ, true);
        } else {
            world.addPluginChunkTicket(chunkX, chunkZ, plugin);
        }
    }

    public static void remove(World world, int chunkX, int chunkZ, Plugin plugin, String owner, Kind fallback) {
        if (REMOVE != null) {
            try {
                boolean removed = (boolean) REMOVE.invokeExact(world, chunkX, chunkZ, plugin, owner);
                return;
            } catch (Throwable ignored) {
                // 아래 예전 방식으로 대체
            }
        }
        if (fallback == Kind.FORCE) {
            world.setChunkForceLoaded(chunkX, chunkZ, false);
        } else {
            world.removePluginChunkTicket(chunkX, chunkZ, plugin);
        }
    }

    /** 이 플러그인이 잡은 단일 청크 티켓과 Bukkit 플러그인 티켓을 모두 제거한다. force-load 는 건드리지 않는다. */
    public static void removeAll(World world, Plugin plugin) {
        if (REMOVE_ALL != null) {
            try {
                REMOVE_ALL.invokeExact(world, plugin);
            } catch (Throwable ignored) {}
        }
        world.removePluginChunkTickets(plugin);
    }
}
