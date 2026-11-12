package kr.meteus.core.display;

import java.util.Map;
import kr.meteus.common.Meteus;
import kr.meteus.common.text.Messages;
import kr.meteus.core.MeteusCore;
import kr.meteus.core.profile.ProfileChangeEvent;
import net.kyori.adventure.text.Component;
import org.bukkit.Bukkit;
import org.bukkit.entity.Player;
import org.bukkit.event.EventHandler;
import org.bukkit.event.Listener;

/** Tab list header and footer (network player count and this server), sent only when they change. */
public final class TabList implements Listener {
    private static final Map<String, String> ROLE_NAMES = Map.ofEntries(
        Map.entry("lobby", "로비"),
        Map.entry("pvp", "PvP"),
        Map.entry("bedwars", "배드워즈"),
        Map.entry("skywars", "스카이워즈"),
        Map.entry("arcade", "아케이드"),
        Map.entry("bridge", "더 브릿지"),
        Map.entry("buildbattle", "빌드 배틀"),
        Map.entry("tntrun", "TNT 런"),
        Map.entry("build", "빌드"),
        Map.entry("dev", "개발")
    );

    private final MeteusCore core;
    private Component header;
    private Component footer;
    private int lastTotal = -1;

    public TabList(MeteusCore core) {
        this.core = core;
        Bukkit.getScheduler().runTaskTimer(core, this::tick, 20L, 20L);
    }

    /** "로비 #1" from lobby-1. */
    public static String serverName() {
        String instance = Meteus.instance();
        String role = ROLE_NAMES.getOrDefault(Meteus.role(), Meteus.role());
        int dash = instance.lastIndexOf('-');
        return dash > 0 ? role + " #" + instance.substring(dash + 1) : role;
    }

    private void tick() {
        if (Bukkit.getOnlinePlayers().isEmpty()) return;
        int total = Math.max(core.network().total(), Bukkit.getOnlinePlayers().size());
        if (total == lastTotal && header != null) return;
        lastTotal = total;
        header = core.text().get("tab.header");
        footer = core.text().get("tab.footer", Messages.arg("online", total), Messages.arg("server", serverName()));
        for (Player player : Bukkit.getOnlinePlayers()) player.sendPlayerListHeaderAndFooter(header, footer);
    }

    @EventHandler
    public void onProfile(ProfileChangeEvent event) {
        if (!event.join()) return;
        if (header == null) tick();
        event.player().sendPlayerListHeaderAndFooter(header, footer);
    }
}
