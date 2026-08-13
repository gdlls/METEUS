package org.qoneq.minestom.util;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.minimessage.MiniMessage;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

public class MessageUtils {
    private static final Pattern HEX_PATTERN = Pattern.compile("&#?([a-fA-F0-9]{6})");
    private static final String METEUS_GRADIENT = "<gradient:#FFEB84:#FFB908><bold>";

    public static Component legacy(String text) {
        return net.kyori.adventure.text.serializer.legacy.LegacyComponentSerializer.legacySection().deserialize(text);
    }

    public static Component legacyAmpersand(String text) {
        return net.kyori.adventure.text.serializer.legacy.LegacyComponentSerializer.legacyAmpersand().deserialize(text);
    }

    public static Component getMeteusComponent() {
        return MiniMessage.miniMessage().deserialize(METEUS_GRADIENT + "METEUS");
    }

    public static Component getMeteusKoreanComponent() {
        return MiniMessage.miniMessage().deserialize(METEUS_GRADIENT + "메테우스");
    }

    public static String color(String message) {
        if (message == null)
            return "";

        Matcher matcher = HEX_PATTERN.matcher(message);
        StringBuilder sb = new StringBuilder();
        while (matcher.find()) {
            String hexCode = matcher.group(1);
            matcher.appendReplacement(sb, "§x§" + hexCode.charAt(0) + "§" + hexCode.charAt(1) + "§" + hexCode.charAt(2) + "§" + hexCode.charAt(3) + "§" + hexCode.charAt(4) + "§" + hexCode.charAt(5));
        }
        matcher.appendTail(sb);
        return legacyColorCodes(sb.toString());
    }

    private static String legacyColorCodes(String text) {
        char[] b = text.toCharArray();
        for (int i = 0; i < b.length - 1; i++) {
            if (b[i] == '&' && "0123456789AaBbCcDdEeFfKkLlMmNnOoRrXx".indexOf(b[i + 1]) > -1) {
                b[i] = '§';
                b[i + 1] = Character.toLowerCase(b[i + 1]);
            }
        }
        return new String(b);
    }
}
