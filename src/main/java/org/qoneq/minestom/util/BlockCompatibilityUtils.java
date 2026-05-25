package org.qoneq.minestom.util;

import net.kyori.adventure.key.Key;
import net.minestom.server.instance.block.Block;

import java.lang.reflect.Field;
import java.util.HashMap;
import java.util.Map;

public final class BlockCompatibilityUtils {
    private static final Map<String, String> LEGACY_BLOCK_ALIASES = Map.of(
            "minecraft:chain", "minecraft:iron_chain",
            "minecraft:bed", "minecraft:white_bed",
            "minecraft:sign", "minecraft:oak_sign",
            "minecraft:banner", "minecraft:white_banner"
    );

    private BlockCompatibilityUtils() {
    }

    public static void registerLegacyBlockAliases() {
        try {
            Object staticRegistry = Block.staticRegistry();
            Field keyToValueField = staticRegistry.getClass().getDeclaredField("keyToValue");
            keyToValueField.setAccessible(true);

            @SuppressWarnings("unchecked")
            Map<Key, Block> keyToValue = (Map<Key, Block>) keyToValueField.get(staticRegistry);
            Map<Key, Block> patched = new HashMap<>(keyToValue);
            int added = 0;

            for (Map.Entry<String, String> alias : LEGACY_BLOCK_ALIASES.entrySet()) {
                Key legacyKey = Key.key(alias.getKey());
                if (patched.containsKey(legacyKey)) continue;

                Block replacement = Block.fromKey(alias.getValue());
                if (replacement == null) {
                    System.err.println("[WARN] Missing replacement block for legacy alias: "
                            + alias.getKey() + " -> " + alias.getValue());
                    continue;
                }

                patched.put(legacyKey, replacement);
                added++;
                System.out.println("[METEUS] Legacy block alias registered: "
                        + alias.getKey() + " -> " + alias.getValue());
            }

            if (added > 0) {
                keyToValueField.set(staticRegistry, Map.copyOf(patched));
            }
        } catch (Exception e) {
            System.err.println("[WARN] Failed to register legacy block aliases: " + e.getMessage());
        }
    }
}
