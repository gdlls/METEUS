package com.andrei1058.bedwars.meteus;

import com.andrei1058.bedwars.api.arena.IArena;
import kr.meteus.common.text.Messages;
import kr.meteus.core.MeteusCore;
import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.minimessage.tag.resolver.TagResolver;
import org.bukkit.plugin.java.JavaPlugin;

/** METEUS: the module's message bundle (meteus/lang/bedwars.properties) and small shared helpers. */
public final class Meteus {
    private static Messages text;

    private Meteus() {
    }

    public static void init(JavaPlugin plugin) throws java.io.IOException {
        text = MeteusCore.get().moduleText(plugin, "bedwars");
    }

    public static Messages text() {
        return text;
    }

    public static Component msg(String key, TagResolver... args) {
        return text.get(key, args);
    }

    /** "솔로", "듀오", "트리오", "스쿼드" by team size. */
    public static String modeName(IArena arena) {
        return switch (arena.getMaxInTeam()) {
            case 1 -> "솔로";
            case 2 -> "듀오";
            case 3 -> "트리오";
            case 4 -> "스쿼드";
            default -> arena.getMaxInTeam() + "인 팀";
        };
    }
}
