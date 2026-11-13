package com.meteus.data;

import java.util.HashMap;
import java.util.Map;

final class LayoutCodec {

    private LayoutCodec() {}

    static String serialize(Map<String, Map<Integer, Integer>> layouts) {
        if (layouts.isEmpty()) return "";
        StringBuilder sb = new StringBuilder();
        for (Map.Entry<String, Map<Integer, Integer>> entry : layouts.entrySet()) {
            if (entry.getValue() == null || entry.getValue().isEmpty()) continue;
            if (sb.length() > 0) sb.append(';');
            sb.append(entry.getKey()).append(':');
            boolean first = true;
            for (Map.Entry<Integer, Integer> e : entry.getValue().entrySet()) {
                if (!first) sb.append(',');
                sb.append(e.getKey()).append('>').append(e.getValue());
                first = false;
            }
        }
        return sb.toString();
    }

    static Map<String, Map<Integer, Integer>> deserialize(String s) {
        Map<String, Map<Integer, Integer>> out = new HashMap<>();
        if (s == null || s.isBlank()) return out;
        for (String kitPart : s.split(";")) {
            int colon = kitPart.indexOf(':');
            if (colon <= 0) continue;
            String kitId = com.meteus.kit.KitRegistry.canonicalKitId(kitPart.substring(0, colon));
            Map<Integer, Integer> map = new HashMap<>();
            for (String pair : kitPart.substring(colon + 1).split(",")) {
                int arrow = pair.indexOf('>');
                if (arrow <= 0) continue;
                try {
                    int src = Integer.parseInt(pair.substring(0, arrow).trim());
                    int dst = Integer.parseInt(pair.substring(arrow + 1).trim());
                    // Kit.apply는 0..40 지원 (36..39 갑옷, 40 겉날개).
                    if (src >= 0 && src <= 40 && dst >= 0 && dst <= 40) map.put(src, dst);
                } catch (NumberFormatException ignored) {
                }
            }
            if (!map.isEmpty()) out.put(kitId, map);
        }
        return out;
    }
}
