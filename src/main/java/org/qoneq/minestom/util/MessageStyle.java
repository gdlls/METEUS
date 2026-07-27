package org.qoneq.minestom.util;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.TextComponent;
import net.kyori.adventure.text.format.NamedTextColor;
import net.kyori.adventure.text.format.TextColor;
import net.kyori.adventure.text.format.TextDecoration;

public final class MessageStyle {
    private static final int METEUS_GRADIENT_START = 0xFFEB84;
    private static final int METEUS_GRADIENT_END = 0xFFB908;

    private MessageStyle() {
    }

    public static TextComponent prefix(String label) {
        return Component.text("[", NamedTextColor.AQUA)
                .append(gradient(label, METEUS_GRADIENT_START, METEUS_GRADIENT_END)
                        .decorate(TextDecoration.BOLD))
                .append(Component.text("] ", NamedTextColor.AQUA));
    }

    public static Component message(String label, String message, NamedTextColor color) {
        return prefix(label).append(Component.text(message, color));
    }

    private static TextComponent gradient(String text, int startRgb, int endRgb) {
        TextComponent.Builder builder = Component.text();
        int length = text.length();
        for (int i = 0; i < length; i++) {
            double progress = length == 1 ? 0.0 : (double) i / (length - 1);
            int red = interpolate((startRgb >> 16) & 0xFF, (endRgb >> 16) & 0xFF, progress);
            int green = interpolate((startRgb >> 8) & 0xFF, (endRgb >> 8) & 0xFF, progress);
            int blue = interpolate(startRgb & 0xFF, endRgb & 0xFF, progress);
            builder.append(Component.text(String.valueOf(text.charAt(i)), TextColor.color(red, green, blue)));
        }
        return builder.build();
    }

    private static int interpolate(int start, int end, double progress) {
        return (int) Math.round(start + (end - start) * progress);
    }
}
