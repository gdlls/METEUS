package kr.meteus.skywars;

import kr.meteus.core.display.NameTags;
import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.kyori.adventure.text.format.TextDecoration;
import org.bukkit.Material;

/** Team colours of team maps (cage wool, name tag, chat): the wool colours in SkyWarsReloaded's order. */
final class Teams {
    private record Colour(String name, NamedTextColor text, Material wool) {}

    private static final Colour[] COLOURS = {
        new Colour("빨강", NamedTextColor.RED, Material.RED_WOOL),
        new Colour("파랑", NamedTextColor.BLUE, Material.BLUE_WOOL),
        new Colour("초록", NamedTextColor.GREEN, Material.LIME_WOOL),
        new Colour("노랑", NamedTextColor.YELLOW, Material.YELLOW_WOOL),
        new Colour("하늘", NamedTextColor.AQUA, Material.LIGHT_BLUE_WOOL),
        new Colour("하양", NamedTextColor.WHITE, Material.WHITE_WOOL),
        new Colour("분홍", NamedTextColor.LIGHT_PURPLE, Material.PINK_WOOL),
        new Colour("회색", NamedTextColor.GRAY, Material.GRAY_WOOL),
        new Colour("주황", NamedTextColor.GOLD, Material.ORANGE_WOOL),
        new Colour("보라", NamedTextColor.DARK_PURPLE, Material.PURPLE_WOOL),
        new Colour("청록", NamedTextColor.DARK_AQUA, Material.CYAN_WOOL),
        new Colour("검정", NamedTextColor.DARK_GRAY, Material.BLACK_WOOL),
    };

    private Teams() {
    }

    private static Colour of(int team) {
        return COLOURS[team % COLOURS.length];
    }

    static Material wool(int team) {
        return of(team).wool();
    }

    static NamedTextColor color(int team) {
        return of(team).text();
    }

    static Component name(int team) {
        return Component.text(of(team).name(), of(team).text());
    }

    static NameTags.Tag tag(int team) {
        Colour c = of(team);
        return new NameTags.Tag(Component.text("[" + c.name() + "] ", c.text()).decoration(TextDecoration.BOLD, false), c.text(), Component.empty());
    }
}
