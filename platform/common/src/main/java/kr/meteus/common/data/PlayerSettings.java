package kr.meteus.common.data;

import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import java.util.Locale;

/**
 * Per-player settings (the settings menu), stored as jsonb. Unknown keys are kept so an older build
 * never drops a newer setting; missing keys read as their defaults (PvP server defaults).
 */
public final class PlayerSettings {
    public enum Audience { ALL, FRIENDS, NONE }

    public enum Key {
        PRIVATE_MESSAGES("private_messages", Audience.ALL),
        FRIEND_REQUESTS("friend_requests", Audience.ALL),
        PARTY_INVITES("party_invites", Audience.ALL),
        DUEL_REQUESTS("duel_requests", Audience.ALL),
        CHAT_FILTER("chat_filter", true),
        MENTION_SOUND("mention_sound", true),
        SHOW_TIER("show_tier", true),
        SHOW_GUILD("show_guild", false),
        SOUND_EFFECTS("sound_effects", true),
        BOW_HIT_SOUND("bow_hit_sound", true),
        CHAT_SOUND("chat_sound", true),
        PARTICLES("particles", true),
        SCOREBOARD("scoreboard", true),
        HIDE_PLAYERS("hide_players", false),
        LOBBY_FLY("lobby_fly", true),
        ONLY_SAME_KIT("only_same_kit", true),
        FRIEND_JOIN_NOTICE("friend_join_notice", true);

        final String json;
        final Object fallback;

        Key(String json, Object fallback) {
            this.json = json;
            this.fallback = fallback;
        }

        public String json() { return json; }
    }

    private final JsonObject values;

    private PlayerSettings(JsonObject values) {
        this.values = values;
    }

    public static PlayerSettings parse(String json) {
        if (json == null || json.isBlank()) return new PlayerSettings(new JsonObject());
        JsonElement element = JsonParser.parseString(json);
        return new PlayerSettings(element.isJsonObject() ? element.getAsJsonObject() : new JsonObject());
    }

    public static PlayerSettings defaults() {
        return new PlayerSettings(new JsonObject());
    }

    public boolean flag(Key key) {
        if (!(key.fallback instanceof Boolean fallback)) throw new IllegalArgumentException(key + " is not a flag");
        JsonElement v = values.get(key.json);
        return v != null && v.isJsonPrimitive() && v.getAsJsonPrimitive().isBoolean() ? v.getAsBoolean() : fallback;
    }

    public Audience audience(Key key) {
        if (!(key.fallback instanceof Audience fallback)) throw new IllegalArgumentException(key + " is not an audience");
        JsonElement v = values.get(key.json);
        if (v == null || !v.isJsonPrimitive()) return fallback;
        try {
            return Audience.valueOf(v.getAsString().toUpperCase(Locale.ROOT));
        } catch (IllegalArgumentException e) {
            return fallback;
        }
    }

    /** A copy with one value changed. */
    public PlayerSettings with(Key key, Object value) {
        if (value.getClass() != key.fallback.getClass()) throw new IllegalArgumentException(key + " takes " + key.fallback.getClass().getSimpleName());
        JsonObject copy = values.deepCopy();
        if (value instanceof Boolean b) copy.addProperty(key.json, b);
        else copy.addProperty(key.json, ((Audience) value).name().toLowerCase(Locale.ROOT));
        return new PlayerSettings(copy);
    }

    public String toJson() {
        return values.toString();
    }
}
