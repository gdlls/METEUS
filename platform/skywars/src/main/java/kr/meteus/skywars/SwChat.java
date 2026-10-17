package kr.meteus.skywars;

import kr.meteus.core.chat.ChatService;
import net.kyori.adventure.text.Component;
import org.bukkit.entity.Player;

/**
 * SkyWarsReloaded's chat split: the lobby talks among itself, a match among itself; spectators only to
 * spectators; on team maps a living player talks to the team, "!" at the start reaches the whole match.
 */
final class SwChat implements ChatService.Scope {
    private final MeteusSkyWars plugin;

    SwChat(MeteusSkyWars plugin) {
        this.plugin = plugin;
    }

    private static boolean shout(String raw) {
        return raw.startsWith("!") && raw.length() > 1;
    }

    @Override
    public boolean hears(Player sender, Player viewer) {
        return hears(sender, viewer, "");
    }

    @Override
    public boolean hears(Player sender, Player viewer, String raw) {
        Game g = plugin.games().of(sender).orElse(null);
        Game v = plugin.games().of(viewer).orElse(null);
        if (g == null) return v == null;
        if (v != g) return false;
        if (g.state != Game.State.PLAYING) return true;
        if (g.spectating(sender)) return g.spectating(viewer);
        if (g.map.teamSize() > 1 && !shout(raw)) return g.sameTeam(sender, viewer);
        return true;
    }

    @Override
    public Component prefix(Player sender) {
        return prefix(sender, "");
    }

    @Override
    public Component prefix(Player sender, String raw) {
        Game g = plugin.games().of(sender).orElse(null);
        if (g == null || g.state != Game.State.PLAYING) return Component.empty();
        if (g.spectating(sender)) return plugin.msg("chat.spectator");
        if (g.map.teamSize() > 1) return shout(raw) ? plugin.msg("chat.all") : plugin.msg("chat.team");
        return Component.empty();
    }

    @Override
    public String message(Player sender, String raw) {
        Game g = plugin.games().of(sender).orElse(null);
        if (g != null && g.state == Game.State.PLAYING && g.map.teamSize() > 1 && !g.spectating(sender) && shout(raw)) return raw.substring(1).strip();
        return raw;
    }
}
