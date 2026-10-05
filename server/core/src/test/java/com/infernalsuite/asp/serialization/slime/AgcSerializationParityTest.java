package com.infernalsuite.asp.serialization.slime;

import com.infernalsuite.asp.api.utils.NibbleArray;
import com.infernalsuite.asp.api.world.SlimeChunk;
import com.infernalsuite.asp.api.world.SlimeChunkSection;
import com.infernalsuite.asp.api.world.properties.SlimeProperties;
import com.infernalsuite.asp.api.world.properties.SlimePropertyMap;
import com.infernalsuite.asp.serialization.slime.reader.SlimeWorldReaderRegistry;
import com.infernalsuite.asp.skeleton.SkeletonSlimeWorld;
import com.infernalsuite.asp.skeleton.SlimeChunkSectionSkeleton;
import com.infernalsuite.asp.skeleton.SlimeChunkSkeleton;
import it.unimi.dsi.fastutil.longs.Long2ObjectOpenHashMap;
import net.kyori.adventure.nbt.CompoundBinaryTag;
import net.kyori.adventure.nbt.ListBinaryTag;
import org.junit.jupiter.api.DynamicTest;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.TestFactory;

import java.io.ByteArrayOutputStream;
import java.io.DataOutputStream;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.ConcurrentHashMap;
import java.util.stream.Stream;

import static org.junit.jupiter.api.Assertions.*;

class AgcSerializationParityTest {
    @Test void lengthPrefixesRemainExactAcrossEmptyTagsAndBufferGrowth() throws Exception {
        var large = CompoundBinaryTag.builder().putByteArray("bytes", new byte[70_000])
                .putString("unicode", "메테우스 저장 검증").build();
        var tags = new CompoundBinaryTag[] {null, CompoundBinaryTag.empty(), large,
                CompoundBinaryTag.builder().putInt("tail", 42).build(), null};
        var actual = new AgcNbtOutputStream(1);
        var expected = new ByteArrayOutputStream();
        var output = new DataOutputStream(expected);
        for (var tag : tags) {
            byte[] bytes = UpstreamSlimeSerializer.serializeCompoundTag(tag);
            output.writeInt(bytes.length);
            output.write(bytes);
            actual.writeCompoundTag(tag);
        }
        assertArrayEquals(expected.toByteArray(), actual.toByteArray());
    }

    @Test void allOptionalFieldsAndLightingProduceIdenticalCompressedWorldBytes() {
        var tag = CompoundBinaryTag.builder().putString("Name", "minecraft:stone")
                .putIntArray("array", new int[] {-1, 0, 3, Integer.MAX_VALUE}).build();
        var sections = new SlimeChunkSection[] {
                new SlimeChunkSectionSkeleton(tag, tag, new NibbleArray(4096), new NibbleArray(4096)),
                new SlimeChunkSectionSkeleton(CompoundBinaryTag.empty(), null, null, null)
        };
        var chunks = new Long2ObjectOpenHashMap<SlimeChunk>();
        chunks.put(0L, new SlimeChunkSkeleton(-2, 7, sections, tag, new ArrayList<>(List.of(tag)),
                new ArrayList<>(List.of(tag)), new ConcurrentHashMap<>(), null, tag,
                ListBinaryTag.builder().add(tag).build(), ListBinaryTag.builder().add(tag).build()));
        var properties = new SlimePropertyMap();
        properties.setValue(SlimeProperties.CHUNK_PRUNING, "never");
        properties.setValue(SlimeProperties.SAVE_POI, true);
        properties.setValue(SlimeProperties.SAVE_BLOCK_TICKS, true);
        properties.setValue(SlimeProperties.SAVE_FLUID_TICKS, true);
        var world = new SkeletonSlimeWorld("fixture", null, true, chunks,
                new ConcurrentHashMap<>(), properties, 4671);
        assertArrayEquals(UpstreamSlimeSerializer.serialize(world), SlimeSerializer.serialize(world));
        properties.setValue(SlimeProperties.SAVE_POI, false);
        properties.setValue(SlimeProperties.SAVE_BLOCK_TICKS, false);
        properties.setValue(SlimeProperties.SAVE_FLUID_TICKS, false);
        assertArrayEquals(UpstreamSlimeSerializer.serialize(world), SlimeSerializer.serialize(world));
    }

    @TestFactory Stream<DynamicTest> installedMapsMatchPinnedUpstreamBytes() throws Exception {
        String configured = System.getProperty("agc.referenceWorlds");
        if (configured == null || !Files.isDirectory(Path.of(configured))) return Stream.empty();
        List<Path> paths;
        try (var files = Files.list(Path.of(configured))) {
            paths = files.filter(path -> path.toString().endsWith(".slime")).sorted().toList();
        }
        return paths.stream().map(path -> DynamicTest.dynamicTest(path.getFileName().toString(), () -> {
            byte[] source = Files.readAllBytes(path);
            var world = SlimeWorldReaderRegistry.readWorld(null, path.getFileName().toString(),
                    source, new SlimePropertyMap(), true);
            assertArrayEquals(UpstreamSlimeSerializer.serialize(world), SlimeSerializer.serialize(world));
            assertArrayEquals(source, Files.readAllBytes(path), "reference map must remain untouched");
        }));
    }
}
