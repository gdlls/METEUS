package kr.meteus.core.net;

import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;

/** This server's copy of the proxy's parties (the proxy sends every change). */
public final class PartyView {
    public record Party(UUID id, UUID leader, List<UUID> members, int max, boolean open, boolean friendlyFire, boolean password) {
        public boolean isLeader(UUID uuid) {
            return leader.equals(uuid);
        }
    }

    private final Map<UUID, Party> byPlayer = new ConcurrentHashMap<>();

    public void update(JsonObject json) {
        List<UUID> members = json.getAsJsonArray("members").asList().stream().map(JsonElement::getAsString).map(UUID::fromString).toList();
        Party party = new Party(UUID.fromString(json.get("id").getAsString()), UUID.fromString(json.get("leader").getAsString()), members,
            json.get("max").getAsInt(), json.get("open").getAsBoolean(), json.get("ff").getAsBoolean(), json.get("password").getAsBoolean());
        byPlayer.values().removeIf(p -> p.id().equals(party.id()));
        members.forEach(m -> byPlayer.put(m, party));
    }

    public void clear(JsonObject json) {
        json.getAsJsonArray("players").forEach(e -> byPlayer.remove(UUID.fromString(e.getAsString())));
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
