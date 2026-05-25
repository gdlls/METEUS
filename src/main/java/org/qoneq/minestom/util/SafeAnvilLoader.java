package org.qoneq.minestom.util;

import net.minestom.server.instance.anvil.AnvilLoader;
import net.minestom.server.instance.block.Block;
import net.minestom.server.instance.Chunk;
import net.minestom.server.instance.Instance;
import org.jetbrains.annotations.NotNull;
import org.jetbrains.annotations.Nullable;

import java.nio.file.Path;
import java.util.concurrent.CompletableFuture;

/**
 * A wrapper for AnvilLoader that attempts to handle missing blocks gracefully.
 * Since most of AnvilLoader's internal logic is private/final, we have to be careful.
 */
public class SafeAnvilLoader extends AnvilLoader {
    public SafeAnvilLoader(@NotNull Path path) {
        super(path);
    }

    @Override
    public @Nullable Chunk loadChunk(@NotNull Instance instance, int chunkX, int chunkZ) {
        try {
            return super.loadChunk(instance, chunkX, chunkZ);
        } catch (Exception e) {
            System.err.println("[ERROR] Failed to load chunk (" + chunkX + ", " + chunkZ + "): " + e.getMessage());
            if (e instanceof NullPointerException && e.getMessage() != null && e.getMessage().contains("Unknown block")) {
                System.err.println("[CRITICAL] Detected unknown block crash! Please check block_registry_dump.txt");
            }
            return null;
        }
    }
}
