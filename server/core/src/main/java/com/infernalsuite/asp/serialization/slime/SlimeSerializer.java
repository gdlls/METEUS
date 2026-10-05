package com.infernalsuite.asp.serialization.slime;

import com.github.luben.zstd.Zstd;
import com.infernalsuite.asp.api.utils.SlimeFormat;
import com.infernalsuite.asp.api.world.SlimeChunk;
import com.infernalsuite.asp.api.world.SlimeChunkSection;
import com.infernalsuite.asp.api.world.SlimeWorld;
import com.infernalsuite.asp.api.world.properties.SlimeProperties;
import com.infernalsuite.asp.api.world.properties.SlimePropertyMap;
import com.infernalsuite.asp.serialization.slime.reader.impl.v13.v13AdditionalWorldData;
import net.kyori.adventure.nbt.BinaryTag;
import net.kyori.adventure.nbt.BinaryTagIO;
import net.kyori.adventure.nbt.BinaryTagTypes;
import net.kyori.adventure.nbt.CompoundBinaryTag;
import net.kyori.adventure.nbt.ListBinaryTag;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;

import java.io.ByteArrayOutputStream;
import java.io.DataOutputStream;
import java.io.IOException;
import java.util.*;

public class SlimeSerializer {

    private static final Logger LOGGER = LoggerFactory.getLogger(SlimeSerializer.class);

    public static byte[] serialize(SlimeWorld world) {
        Map<String, BinaryTag> extraData = world.getExtraData();
        SlimePropertyMap propertyMap = world.getPropertyMap();

        // Store world properties
        if (!extraData.containsKey("properties")) {
            extraData.putIfAbsent("properties", propertyMap.toCompound());
        } else {
            extraData.replace("properties", propertyMap.toCompound());
        }

        ByteArrayOutputStream outByteStream = new ByteArrayOutputStream();
        DataOutputStream outStream = new DataOutputStream(outByteStream);

        try {
            // File Header and Slime version
            outStream.write(SlimeFormat.SLIME_HEADER);
            outStream.writeByte(SlimeFormat.SLIME_VERSION);

            // World version
            outStream.writeInt(world.getDataVersion());

            EnumSet<v13AdditionalWorldData> additionalWorldData = EnumSet.noneOf(v13AdditionalWorldData.class);
            if (world.getPropertyMap().getValue(SlimeProperties.SAVE_POI)) {
                additionalWorldData.add(v13AdditionalWorldData.POI_CHUNKS);
            }
            if (world.getPropertyMap().getValue(SlimeProperties.SAVE_BLOCK_TICKS)) {
                additionalWorldData.add(v13AdditionalWorldData.BLOCK_TICKS);
            }
            if (world.getPropertyMap().getValue(SlimeProperties.SAVE_FLUID_TICKS)) {
                additionalWorldData.add(v13AdditionalWorldData.FLUID_TICKS);
            }
            outStream.writeByte(v13AdditionalWorldData.fromSet(additionalWorldData));

            // Chunks
            byte[] chunkData = serializeChunks(world, world.getChunkStorage(), additionalWorldData);
            byte[] compressedChunkData = Zstd.compress(chunkData);

            outStream.writeInt(compressedChunkData.length);
            outStream.writeInt(chunkData.length);
            outStream.write(compressedChunkData);
            
            // Extra Tag
            byte[] extra = serializeCompoundTag(CompoundBinaryTag.builder().put(extraData).build());
            byte[] compressedExtra = Zstd.compress(extra);

            outStream.writeInt(compressedExtra.length);
            outStream.writeInt(extra.length);
            outStream.write(compressedExtra);

        } catch (Exception e) {
            throw new RuntimeException(e);
        }

        return outByteStream.toByteArray();
    }

    static byte[] serializeChunks(SlimeWorld world, Collection<SlimeChunk> chunks, EnumSet<v13AdditionalWorldData> data) throws IOException {
        AgcNbtOutputStream outByteStream = new AgcNbtOutputStream(16384);
        DataOutputStream outStream = new DataOutputStream(outByteStream);

        // Prune chunks
        List<SlimeChunk> chunksToSave = chunks.stream()
                .filter(chunk -> !ChunkPruner.canBePruned(world, chunk))
                .toList();

        outStream.writeInt(chunksToSave.size());
        for (SlimeChunk chunk : chunksToSave) {
            outStream.writeInt(chunk.getX());
            outStream.writeInt(chunk.getZ());

            // Chunk sections
            SlimeChunkSection[] sections = chunk.getSections();

            outStream.writeInt(sections.length);
            for (SlimeChunkSection slimeChunkSection : sections) {
                byte sectionFlags = 0;

                boolean hasBlockLight = slimeChunkSection.getBlockLight() != null;
                boolean hasSkyLight = slimeChunkSection.getSkyLight() != null;

                if(hasBlockLight) {
                    sectionFlags = (byte) (sectionFlags | 1);
                }
                if(hasSkyLight) {
                    sectionFlags = (byte) (sectionFlags | (1 << 1));
                }
                outStream.write(sectionFlags);

                // Block Light
                if (hasBlockLight) {
                    outStream.write(slimeChunkSection.getBlockLight().getBacking());
                }

                // Sky Light
                if (hasSkyLight) {
                    outStream.write(slimeChunkSection.getSkyLight().getBacking());
                }

                // Block Data
                outByteStream.writeCompoundTag(slimeChunkSection.getBlockStatesTag());

                outByteStream.writeCompoundTag(slimeChunkSection.getBiomeTag());
            }

            // Height Maps
            outByteStream.writeCompoundTag(chunk.getHeightMaps());

            if (data.contains(v13AdditionalWorldData.POI_CHUNKS)) {
                outByteStream.writeCompoundTag(chunk.getPoiChunkSections());
            }

            if (data.contains(v13AdditionalWorldData.BLOCK_TICKS)) {
                outByteStream.writeCompoundTag(wrap("block_ticks", chunk.getBlockTicks()));
            }

            if (data.contains(v13AdditionalWorldData.FLUID_TICKS)) {
                outByteStream.writeCompoundTag(wrap("fluid_ticks", chunk.getFluidTicks()));
            }

            // Tile entities
            ListBinaryTag tileEntitiesNbtList = ListBinaryTag.listBinaryTag(BinaryTagTypes.COMPOUND, yayGenerics(chunk.getTileEntities()));
            CompoundBinaryTag tileEntitiesCompound = CompoundBinaryTag.builder().put("tileEntities", tileEntitiesNbtList).build();
            outByteStream.writeCompoundTag(tileEntitiesCompound);

            // Entities
            ListBinaryTag entitiesNbtList = ListBinaryTag.listBinaryTag(BinaryTagTypes.COMPOUND, yayGenerics(chunk.getEntities()));
            CompoundBinaryTag entitiesCompound = CompoundBinaryTag.builder().put("entities", entitiesNbtList).build();
            outByteStream.writeCompoundTag(entitiesCompound);

            // Extra Tag
            if (chunk.getExtraData() == null) {
                LOGGER.warn("Chunk at " + chunk.getX() + ", " + chunk.getZ() + " from world " + world.getName() + " has no extra data! When deserialized, this chunk will have an empty extra data tag!");
            }
            outByteStream.writeCompoundTag(CompoundBinaryTag.from(chunk.getExtraData()));
        }

        return outByteStream.toByteArray();
    }

    private static CompoundBinaryTag wrap(String key, ListBinaryTag list) {
        if(list == null || list.isEmpty()) {
            return null;
        }
        return CompoundBinaryTag.builder().put(key, list).build();
    }

    protected static byte[] serializeCompoundTag(CompoundBinaryTag tag) throws IOException {
        if (tag == null || tag.isEmpty()) return new byte[0];

        ByteArrayOutputStream outByteStream = new ByteArrayOutputStream();
        BinaryTagIO.writer().write(tag, outByteStream);

        return outByteStream.toByteArray();
    }

    @SuppressWarnings("unchecked")
    private static List<BinaryTag> yayGenerics(final List<? extends BinaryTag> tags) {
        return (List<BinaryTag>) tags;
    }

}
