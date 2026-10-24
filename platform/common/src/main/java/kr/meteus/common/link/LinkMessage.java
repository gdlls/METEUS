package kr.meteus.common.link;

import com.google.gson.JsonObject;
import java.nio.charset.StandardCharsets;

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

    /**
     * The whole frame (4-byte big-endian length + UTF-8 JSON), encoded once. A broadcast encodes the
     * message a single time and every backend socket writes the same bytes, instead of turning the
     * JsonObject into a String and then into a byte array once per connection.
     */
    byte[] encode() {
        byte[] json = toJson().toString().getBytes(StandardCharsets.UTF_8);
        if (json.length > LinkConnection.MAX_FRAME) throw new IllegalArgumentException("link frame too large: " + type);
        byte[] frame = new byte[4 + json.length];
        frame[0] = (byte) (json.length >>> 24);
        frame[1] = (byte) (json.length >>> 16);
        frame[2] = (byte) (json.length >>> 8);
        frame[3] = (byte) json.length;
        System.arraycopy(json, 0, frame, 4, json.length);
        return frame;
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
