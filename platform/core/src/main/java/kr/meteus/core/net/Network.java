package kr.meteus.core.net;

import com.google.gson.JsonObject;
import java.util.Map;
import java.util.TreeMap;

/** The proxy's once-a-second view of the network: players in total, per role and per instance. */
public final class Network {
    public record Instance(String id, String role, int players) {}

    private volatile int total;
    private volatile Map<String, Integer> roles = Map.of();
    private volatile Map<String, Instance> instances = Map.of();

    void update(JsonObject body) {
        Map<String, Integer> r = new TreeMap<>();
        body.getAsJsonObject("roles").entrySet().forEach(e -> r.put(e.getKey(), e.getValue().getAsInt()));
        Map<String, Instance> i = new TreeMap<>();
        body.getAsJsonObject("instances").entrySet().forEach(e -> {
            JsonObject o = e.getValue().getAsJsonObject();
            i.put(e.getKey(), new Instance(e.getKey(), o.get("role").getAsString(), o.get("players").getAsInt()));
        });
        roles = Map.copyOf(r);
        instances = Map.copyOf(i);
        total = body.get("total").getAsInt();
    }

    /** Players on the whole network (0 until the first snapshot arrives). */
    public int total() { return total; }

    public int players(String role) { return roles.getOrDefault(role, 0); }

    public Map<String, Instance> instances() { return instances; }
}
