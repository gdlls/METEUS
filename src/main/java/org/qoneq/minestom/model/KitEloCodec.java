package org.qoneq.minestom.model;

import java.util.EnumMap;
import java.util.Map;
import java.util.StringJoiner;

import org.qoneq.minestom.kit.PVPKit;

/**
 * Serializes the per-kit ELO map to/from its persisted {@code "KIT:elo,..."}
 * string form. Extracted from {@link PlayerStats} so the wire format has a
 * single, tested home.
 *
 * <p>Deserialization is lenient: malformed entries, unknown kit names, and
 * non-numeric values are skipped, and negative ELO is clamped to zero — matching
 * the original inline behavior. See {@code KitEloCodecTest}.
 */
public final class KitEloCodec {
    private KitEloCodec() {
    }

    public static String serialize(Map<PVPKit, Integer> kitElos) {
        if (kitElos.isEmpty()) return "";
        StringJoiner joiner = new StringJoiner(",");
        for (Map.Entry<PVPKit, Integer> entry : kitElos.entrySet()) {
            joiner.add(entry.getKey().name() + ":" + entry.getValue());
        }
        return joiner.toString();
    }

    public static Map<PVPKit, Integer> deserialize(String serialized) {
        Map<PVPKit, Integer> result = new EnumMap<>(PVPKit.class);
        if (serialized != null && !serialized.isBlank()) {
            for (String entry : serialized.split(",")) {
                String[] split = entry.split(":");
                if (split.length != 2) continue;
                try {
                    result.put(PVPKit.valueOf(split[0]), Math.max(0, Integer.parseInt(split[1])));
                } catch (Exception ignored) {
                }
            }
        }
        return result;
    }
}
