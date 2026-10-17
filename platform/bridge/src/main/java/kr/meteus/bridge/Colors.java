package kr.meteus.bridge;

import java.util.Locale;
import kr.meteus.core.display.NameTags;
import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import org.bukkit.Color;
import org.bukkit.Material;

/** A base's colour (TheBridge chat colour names): text, terracotta and leather colour, Korean name. */
final class Colors {
    private Colors() {
    }

    static NamedTextColor text(String color) {
        NamedTextColor c = NamedTextColor.NAMES.value(color.toLowerCase(Locale.ROOT));
        return c == null ? NamedTextColor.WHITE : c;
    }

    /** TheBridge's getMaterialColor: the dye name for a chat colour. */
    static String dye(String color) {
        return switch (color.toLowerCase(Locale.ROOT)) {
            case "dark_blue", "dark_aqua" -> "cyan";
            case "aqua" -> "light_blue";
            case "dark_green" -> "green";
            case "green" -> "lime";
            case "dark_red" -> "red";
            case "dark_purple" -> "purple";
            case "dark_gray" -> "gray";
            case "light_purple" -> "magenta";
            case "gold" -> "orange";
            default -> color.toLowerCase(Locale.ROOT);
        };
    }

    static Material block(String color, String suffix) {
        Material m = Material.matchMaterial(dye(color).toUpperCase(Locale.ROOT) + "_" + suffix);
        return m == null ? Material.WHITE_TERRACOTTA : m;
    }

    static Color leather(String color) {
        NamedTextColor t = text(color);
        return Color.fromRGB(t.value());
    }

    static String korean(String color) {
        return switch (color.toUpperCase(Locale.ROOT)) {
            case "RED", "DARK_RED" -> "빨강";
            case "BLUE", "DARK_BLUE" -> "파랑";
            case "GREEN", "DARK_GREEN" -> "초록";
            case "YELLOW" -> "노랑";
            case "AQUA", "DARK_AQUA" -> "하늘";
            case "GOLD" -> "주황";
            case "LIGHT_PURPLE", "DARK_PURPLE" -> "보라";
            case "GRAY", "DARK_GRAY" -> "회색";
            case "BLACK" -> "검정";
            default -> "하양";
        };
    }

    static Component name(String color) {
        return Component.text(korean(color), text(color));
    }

    static NameTags.Tag tag(String color) {
        return new NameTags.Tag(Component.text("[" + korean(color) + "] ", text(color)), text(color), Component.empty());
    }
}
