package kr.meteus.core.display;

import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import kr.meteus.common.rank.Rank;
import kr.meteus.core.MeteusCore;
import kr.meteus.core.profile.ProfileChangeEvent;
import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.kyori.adventure.text.minimessage.MiniMessage;
import org.bukkit.Bukkit;
import org.bukkit.entity.Player;
import org.bukkit.event.EventHandler;
import org.bukkit.event.Listener;
import org.bukkit.event.player.PlayerQuitEvent;
import org.bukkit.scoreboard.Scoreboard;
import org.bukkit.scoreboard.Team;

/**
 * Name tags and tab order through one team per player on the shared scoreboard: rank prefix and name
 * colour, sorted by rank (team names sort the tab list). Game modules can replace a player's tag for
 * the length of a match (team colour, health suffix) and clear it afterwards.
 */
public final class NameTags implements Listener {
    /** A tag a game sets for a player: prefix, name colour and suffix. */
    public record Tag(Component prefix, NamedTextColor color, Component suffix) {}

    private final MeteusCore core;
    private final Map<UUID, Tag> gameTags = new ConcurrentHashMap<>();

    public NameTags(MeteusCore core) {
        this.core = core;
    }

    private static Scoreboard board() {
        return Bukkit.getScoreboardManager().getMainScoreboard();
    }

    /** Team names sort the tab list: staff and higher ranks first, then by name. */
    private static String teamName(Player player, Rank rank) {
        return String.format("m%02d%s", 99 - rank.precedence(), player.getUniqueId().toString().substring(0, 8));
    }

    private volatile boolean disabled;

    /** A game module that sets name tags and the tab list itself (the PvP plugin) turns these off. */
    public void disable() {
        disabled = true;
    }

    public void refresh(Player player) {
        if (disabled) return;
        core.profiles().find(player.getUniqueId()).ifPresent(profile -> {
            Rank rank = profile.rank();
            Scoreboard board = board();
            String name = teamName(player, rank);
            // A rank change moves the player to a team with another sort key.
            Team current = board.getEntryTeam(player.getName());
            if (current != null && current.getName().startsWith("m") && !current.getName().equals(name)) {
                current.unregister();
            }
            Team team = board.getTeam(name);
            if (team == null) team = board.registerNewTeam(name);
            Tag game = gameTags.get(player.getUniqueId());
            Tag tag = game != null ? game : new Tag(
                rank == Rank.DEFAULT ? Component.empty() : MiniMessage.miniMessage().deserialize(rank.prefix() + " "),
                colorOf(rank), Component.empty());
            // Every setter sends a team update to all players, so only changed parts are set.
            if (!team.prefix().equals(tag.prefix())) team.prefix(tag.prefix());
            if (!team.hasColor() || team.color() != tag.color()) team.color(tag.color());
            if (!team.suffix().equals(tag.suffix())) team.suffix(tag.suffix());
            if (!team.hasEntry(player.getName())) team.addEntry(player.getName());
        });
    }

    /** Sets a match tag (until {@link #clearGameTag}). */
    public void gameTag(Player player, Tag tag) {
        gameTags.put(player.getUniqueId(), tag);
        refresh(player);
    }

    public void clearGameTag(Player player) {
        if (gameTags.remove(player.getUniqueId()) != null) refresh(player);
    }

    static NamedTextColor colorOf(Rank rank) {
        NamedTextColor color = NamedTextColor.NAMES.value(rank.nameColor().replace("<", "").replace(">", ""));
        return color == null ? NamedTextColor.WHITE : color;
    }

    @EventHandler
    public void onProfile(ProfileChangeEvent event) {
        refresh(event.player());
    }

    @EventHandler
    public void onQuit(PlayerQuitEvent event) {
        Player player = event.getPlayer();
        gameTags.remove(player.getUniqueId());
        Team current = board().getEntryTeam(player.getName());
        if (current != null && current.getName().startsWith("m")) {
            current.unregister();
        }
    }
}
