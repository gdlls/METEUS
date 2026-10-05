package com.infernalsuite.asp.skeleton;

import com.infernalsuite.asp.api.utils.NibbleArray;
import com.infernalsuite.asp.api.world.SlimeChunk;
import com.infernalsuite.asp.api.world.SlimeChunkSection;
import com.infernalsuite.asp.api.world.properties.SlimeProperties;
import com.infernalsuite.asp.api.world.properties.SlimePropertyMap;
import it.unimi.dsi.fastutil.longs.Long2ObjectOpenHashMap;
import net.kyori.adventure.nbt.CompoundBinaryTag;
import org.junit.jupiter.api.Test;

import java.lang.reflect.Proxy;
import java.util.ArrayList;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.atomic.AtomicInteger;

import static org.junit.jupiter.api.Assertions.*;

class SkeletonCloningTest {
    @Test void fullCloneUsesOneCoherentSnapshotAndIsolatesMutableData() {
        var first = CompoundBinaryTag.builder().putString("Name", "minecraft:stone").build();
        var later = CompoundBinaryTag.builder().putString("Name", "minecraft:dirt").build();
        var light = new NibbleArray(4096);
        light.set(11, 7);
        var sections = new SlimeChunkSection[24];
        java.util.Arrays.fill(sections, new SlimeChunkSectionSkeleton(first, first, light, light));
        sections[4] = null; // Preserve existing sparse-section support.
        var blockEntities = new ArrayList<CompoundBinaryTag>();
        blockEntities.add(first);
        var delegate = new SlimeChunkSkeleton(0, 0, sections, first, blockEntities,
                new ArrayList<>(), new ConcurrentHashMap<>(), null, null, null, null);
        AtomicInteger snapshots = new AtomicInteger();
        SlimeChunk converting = (SlimeChunk) Proxy.newProxyInstance(SlimeChunk.class.getClassLoader(),
                new Class<?>[] {SlimeChunk.class}, (proxy, method, arguments) -> {
                    if (method.getName().equals("getSections")) {
                        if (snapshots.getAndIncrement() == 0) return sections;
                        var changed = sections.clone();
                        changed[0] = new SlimeChunkSectionSkeleton(later, later, light, light);
                        return changed;
                    }
                    return method.invoke(delegate, arguments);
                });
        var chunks = new Long2ObjectOpenHashMap<SlimeChunk>();
        chunks.put(0, converting);
        var properties = new SlimePropertyMap();
        properties.setValue(SlimeProperties.PVP, true);
        var world = new SkeletonSlimeWorld("source", null, true, chunks,
                new ConcurrentHashMap<>(), properties, 4671);
        var cloned = SkeletonCloning.fullClone("copy", world, null, true);
        var copy = cloned.getChunk(0, 0);
        assertEquals(1, snapshots.get(), "Full-array conversion must happen once, including length lookup");
        assertSame(first, copy.getSections()[0].getBlockStatesTag());
        assertNull(copy.getSections()[4]);
        light.set(11, 2);
        blockEntities.clear();
        properties.setValue(SlimeProperties.PVP, false);
        world.getExtraData().put("changed", first);
        assertEquals(7, copy.getSections()[0].getBlockLight().get(11));
        assertEquals(7, copy.getSections()[0].getSkyLight().get(11));
        assertEquals(1, copy.getTileEntities().size());
        assertTrue(cloned.getPropertyMap().getValue(SlimeProperties.PVP));
        assertFalse(cloned.getExtraData().containsKey("changed"));
        copy.getSections()[0].getBlockLight().set(11, 10);
        assertEquals(2, light.get(11));
    }
}
