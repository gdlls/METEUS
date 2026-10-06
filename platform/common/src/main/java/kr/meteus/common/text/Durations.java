package kr.meteus.common.text;

import java.time.Duration;

/** Korean durations as the PvP server wrote them: the two largest units ("3일 4시간", "12분 5초"). */
public final class Durations {
    private Durations() {
    }

    public static String korean(Duration duration) {
        long seconds = Math.max(0, duration.toSeconds());
        long minutes = seconds / 60, hours = minutes / 60, days = hours / 24;
        if (days > 0) return days + "일 " + hours % 24 + "시간";
        if (hours > 0) return hours + "시간 " + minutes % 60 + "분";
        if (minutes > 0) return minutes + "분 " + seconds % 60 + "초";
        return seconds + "초";
    }

    /**
     * Parses a staff-typed length: {@code 30m}, {@code 12h}, {@code 7d}, {@code 2w}, combinations like
     * {@code 1d12h}, or {@code perm}/{@code 영구} (returns null for permanent).
     */
    public static Duration parse(String text) {
        String s = text.trim().toLowerCase(java.util.Locale.ROOT);
        if (s.equals("perm") || s.equals("permanent") || s.equals("영구")) return null;
        if (s.isEmpty()) throw new IllegalArgumentException("empty duration");
        Duration total = Duration.ZERO;
        int i = 0;
        while (i < s.length()) {
            int start = i;
            while (i < s.length() && Character.isDigit(s.charAt(i))) i++;
            if (start == i || i == s.length()) throw new IllegalArgumentException("bad duration " + text);
            long n = Long.parseLong(s.substring(start, i));
            total = total.plus(switch (s.charAt(i++)) {
                case 's' -> Duration.ofSeconds(n);
                case 'm' -> Duration.ofMinutes(n);
                case 'h' -> Duration.ofHours(n);
                case 'd' -> Duration.ofDays(n);
                case 'w' -> Duration.ofDays(7 * n);
                default -> throw new IllegalArgumentException("bad duration unit in " + text);
            });
        }
        if (total.isZero()) throw new IllegalArgumentException("zero duration");
        return total;
    }
}
