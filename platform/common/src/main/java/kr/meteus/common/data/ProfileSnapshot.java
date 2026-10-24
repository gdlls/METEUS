package kr.meteus.common.data;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import java.time.Instant;
import java.util.ArrayList;
import java.util.HashSet;
import java.util.List;
import java.util.Set;
import java.util.UUID;
import kr.meteus.common.data.PunishmentRepository.Kind;
import kr.meteus.common.data.PunishmentRepository.Punishment;
import kr.meteus.common.rank.Rank;

/**
 * Everything a server needs to know about a player, in a form that survives the control link
 * (proxy to backend). The proxy holds one per online player and pushes it right before routing the
 * player, so a server move costs the backend no database round trip at all; a backend that has no
 * snapshot (a direct connection, a restarted server) falls back to {@link PlayerRepository#loadFull}.
 */
public record ProfileSnapshot(PlayerRecord record, Punishment mute, Set<UUID> blocked) {
    public static ProfileSnapshot of(PlayerRecord record, Punishment mute, Set<UUID> blocked) {
        return new ProfileSnapshot(record, mute, blocked == null ? Set.of() : Set.copyOf(blocked));
    }

    public JsonObject toJson() {
        JsonObject json = new JsonObject();
        json.addProperty("uuid", record.uuid().toString());
        json.addProperty("name", record.name());
        if (record.nick() != null) json.addProperty("nick", record.nick());
        if (record.skinValue() != null) json.addProperty("skinValue", record.skinValue());
        if (record.skinSignature() != null) json.addProperty("skinSignature", record.skinSignature());
        json.addProperty("settings", record.settings() == null ? "{}" : record.settings().toJson());
        json.addProperty("coins", record.coins());
        json.addProperty("firstSeen", record.firstSeen() == null ? 0L : record.firstSeen().toEpochMilli());
        if (record.rulesAgreedAt() != null) json.addProperty("rulesAgreedAt", record.rulesAgreedAt().toEpochMilli());
        JsonArray ranks = new JsonArray();
        for (PlayerRecord.RankGrant grant : record.ranks()) {
            JsonArray row = new JsonArray();
            row.add(grant.rank().id());
            row.add(grant.source());
            if (grant.expiresAt() == null) row.add(com.google.gson.JsonNull.INSTANCE);
            else row.add(grant.expiresAt().toEpochMilli());
            ranks.add(row);
        }
        json.add("ranks", ranks);
        if (mute != null) json.add("mute", punishment(mute));
        JsonArray blockedIds = new JsonArray();
        for (UUID id : blocked) blockedIds.add(id.toString());
        json.add("blocked", blockedIds);
        return json;
    }

    public static ProfileSnapshot fromJson(JsonObject json) {
        UUID uuid = UUID.fromString(json.get("uuid").getAsString());
        List<PlayerRecord.RankGrant> ranks = new ArrayList<>();
        if (json.has("ranks") && json.get("ranks").isJsonArray()) {
            for (JsonElement element : json.getAsJsonArray("ranks")) {
                JsonArray row = element.getAsJsonArray();
                Rank rank = Rank.byId(row.get(0).getAsString()).orElse(null);
                if (rank == null) continue; // a rank this build no longer knows
                Instant expires = row.get(2).isJsonNull() ? null : Instant.ofEpochMilli(row.get(2).getAsLong());
                ranks.add(new PlayerRecord.RankGrant(rank, row.get(1).getAsString(), expires));
            }
        }
        Instant firstSeen = json.has("firstSeen") && json.get("firstSeen").getAsLong() != 0
            ? Instant.ofEpochMilli(json.get("firstSeen").getAsLong()) : Instant.now();
        Instant agreed = json.has("rulesAgreedAt") ? Instant.ofEpochMilli(json.get("rulesAgreedAt").getAsLong()) : null;
        PlayerRecord record = new PlayerRecord(uuid, json.get("name").getAsString(),
            optionalString(json, "nick"), optionalString(json, "skinValue"), optionalString(json, "skinSignature"),
            PlayerSettings.parse(json.has("settings") ? json.get("settings").getAsString() : "{}"),
            List.copyOf(ranks), json.has("coins") ? json.get("coins").getAsLong() : 0L, firstSeen, agreed);
        Set<UUID> blocked = new HashSet<>();
        if (json.has("blocked") && json.get("blocked").isJsonArray()) {
            for (JsonElement element : json.getAsJsonArray("blocked")) blocked.add(UUID.fromString(element.getAsString()));
        }
        Punishment mute = json.has("mute") && json.get("mute").isJsonArray() ? punishment(json.getAsJsonArray("mute")) : null;
        return new ProfileSnapshot(record, mute, Set.copyOf(blocked));
    }

    private static JsonArray punishment(Punishment punishment) {
        JsonArray row = new JsonArray();
        row.add(punishment.id());
        row.add(punishment.uuid() == null ? com.google.gson.JsonNull.INSTANCE : new com.google.gson.JsonPrimitive(punishment.uuid().toString()));
        row.add(punishment.ip() == null ? com.google.gson.JsonNull.INSTANCE : new com.google.gson.JsonPrimitive(punishment.ip()));
        row.add(punishment.kind().name().toLowerCase(java.util.Locale.ROOT));
        row.add(punishment.reason());
        row.add(punishment.issuedBy() == null ? com.google.gson.JsonNull.INSTANCE : new com.google.gson.JsonPrimitive(punishment.issuedBy().toString()));
        row.add(punishment.issuedAt() == null ? 0L : punishment.issuedAt().toEpochMilli());
        row.add(punishment.expiresAt() == null ? com.google.gson.JsonNull.INSTANCE : new com.google.gson.JsonPrimitive(punishment.expiresAt().toEpochMilli()));
        return row;
    }

    private static Punishment punishment(JsonArray row) {
        return new Punishment(
            row.get(0).getAsLong(),
            row.get(1).isJsonNull() ? null : UUID.fromString(row.get(1).getAsString()),
            row.get(2).isJsonNull() ? null : row.get(2).getAsString(),
            Kind.valueOf(row.get(3).getAsString().toUpperCase(java.util.Locale.ROOT)),
            row.get(4).getAsString(),
            row.get(5).isJsonNull() ? null : UUID.fromString(row.get(5).getAsString()),
            Instant.ofEpochMilli(row.get(6).getAsLong()),
            row.get(7).isJsonNull() ? null : Instant.ofEpochMilli(row.get(7).getAsLong()));
    }

    private static String optionalString(JsonObject json, String key) {
        return json.has(key) && !json.get(key).isJsonNull() ? json.get(key).getAsString() : null;
    }
}
