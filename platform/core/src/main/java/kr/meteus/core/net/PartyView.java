package kr.meteus.core.net;

import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;

/** This server's copy of the proxy's parties (the proxy sends every change). */
public final class PartyView {
    public record Party(UUID id, UUID leader, List<UUID> members, Map<UUID, String> names, int max, boolean open, boolean friendlyFire, boolean password) {
        public boolean isLeader(UUID uuid) {
            return leader.equals(uuid);
        }

        public String name(UUID uuid) {
            if (names == null) return "?";
            String n = names.get(uuid);
            return n != null && !n.isEmpty() ? n : "?";
        }
    }

    private final Map<UUID, Party> byPlayer = new ConcurrentHashMap<>();

    /** Applies a party change; returns the players whose party it changed (old and new members). */
    public java.util.Set<UUID> update(JsonObject json) {
        List<UUID> members = json.getAsJsonArray("members").asList().stream().map(JsonElement::getAsString).map(UUID::fromString).toList();
        Map<UUID, String> names = new HashMap<>();
        if (json.has("names") && json.get("names").isJsonObject()) {
            JsonObject namesObj = json.getAsJsonObject("names");
            for (String key : namesObj.keySet()) {
                names.put(UUID.fromString(key), namesObj.get(key).getAsString());
            }
        }
        Party party = new Party(UUID.fromString(json.get("id").getAsString()), UUID.fromString(json.get("leader").getAsString()), members,
            names, json.get("max").getAsInt(), json.get("open").getAsBoolean(), json.get("ff").getAsBoolean(), json.get("password").getAsBoolean());
        java.util.Set<UUID> affected = new java.util.HashSet<>(members);
        byPlayer.entrySet().removeIf(e -> {
            if (!e.getValue().id().equals(party.id())) return false;
            affected.add(e.getKey());
            return true;
        });
        members.forEach(m -> byPlayer.put(m, party));
        return affected;
    }

    /** Players who left their party (or whose party ended); returns them. */
    public java.util.Set<UUID> clear(JsonObject json) {
        java.util.Set<UUID> affected = new java.util.HashSet<>();
        json.getAsJsonArray("players").forEach(e -> {
            UUID uuid = UUID.fromString(e.getAsString());
            byPlayer.remove(uuid);
            affected.add(uuid);
        });
        return affected;
    }

    /**
     * Forgets every party (the control link reconnected: the proxy sends all current parties again,
     * and a restarted proxy has none). Returns the players who were in one.
     */
    public java.util.Set<UUID> reset() {
        java.util.Set<UUID> players = new java.util.HashSet<>(byPlayer.keySet());
        byPlayer.keySet().removeAll(players);
        return players;
    }

    /** Every party the network has (one entry per party). */
    public java.util.Collection<Party> all() {
        Map<UUID, Party> unique = new HashMap<>();
        for (Party p : byPlayer.values()) unique.putIfAbsent(p.id(), p);
        return unique.values();
    }

    public Optional<Party> of(UUID player) {
        return Optional.ofNullable(byPlayer.get(player));
    }

    /** True when both are in the same party. */
    public boolean together(UUID a, UUID b) {
        Party party = byPlayer.get(a);
        return party != null && party.members().contains(b);
    }
}
