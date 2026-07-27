package org.qoneq.minestom.util;

public final class SafeLog {
    private static final int MAX_MESSAGE_LENGTH = 240;

    private SafeLog() {
    }

    public static void warn(String context, Throwable throwable) {
        System.err.println("[WARN] " + sanitize(context) + ": " + summarize(throwable));
    }

    private static String summarize(Throwable throwable) {
        if (throwable == null) return "unknown error";
        String type = throwable.getClass().getSimpleName();
        String message = sanitize(throwable.getMessage());
        if (message.isEmpty()) return type;
        return type + ": " + message;
    }

    private static String sanitize(String value) {
        if (value == null) return "";
        StringBuilder builder = null;
        int limit = Math.min(value.length(), MAX_MESSAGE_LENGTH + 1);
        for (int i = 0; i < limit; i++) {
            char c = value.charAt(i);
            char safe = c < 0x20 || c == 0x7F ? ' ' : c;
            if (builder != null) {
                builder.append(safe);
            } else if (safe != c) {
                builder = new StringBuilder(Math.min(value.length(), MAX_MESSAGE_LENGTH));
                builder.append(value, 0, i).append(safe);
            }
        }

        String sanitized = builder != null ? builder.toString() : value;
        if (sanitized.length() > MAX_MESSAGE_LENGTH) {
            return sanitized.substring(0, MAX_MESSAGE_LENGTH) + "...";
        }
        return sanitized;
    }
}
