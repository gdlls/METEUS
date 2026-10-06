package kr.meteus.common.link;

import com.google.gson.JsonObject;

/**
 * One control link message: a type, an optional request id (set when the sender waits for an
 * answer), an optional reply-to id (set on answers) and a JSON body.
 */
public record LinkMessage(String type, long id, long replyTo, JsonObject body) {
    public static LinkMessage of(String type, JsonObject body) {
        return new LinkMessage(type, 0, 0, body == null ? new JsonObject() : body);
    }

    public boolean isReply() {
        return replyTo != 0;
    }

    JsonObject toJson() {
        JsonObject json = new JsonObject();
        json.addProperty("t", type);
        if (id != 0) json.addProperty("id", id);
        if (replyTo != 0) json.addProperty("re", replyTo);
        json.add("b", body);
        return json;
    }

    static LinkMessage fromJson(JsonObject json) {
        return new LinkMessage(
            json.get("t").getAsString(),
            json.has("id") ? json.get("id").getAsLong() : 0,
            json.has("re") ? json.get("re").getAsLong() : 0,
            json.has("b") && json.get("b").isJsonObject() ? json.getAsJsonObject("b") : new JsonObject());
    }
}
