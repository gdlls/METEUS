package kr.meteus.core.net;

import java.util.Set;
import java.util.UUID;
import org.bukkit.event.Event;
import org.bukkit.event.HandlerList;

/**
 * Fired on the main thread when the network changed shared data of some players: {@code kind} is what
 * changed ("friend", "block", "rank", "mute", "party", ... as the sender named it). The players do not
 * have to be on this server (the other side of a friendship may be). Modules with their own caches of
 * network data (the PvP plugin) re-read them on this event.
 */
public final class NetworkChangeEvent extends Event {
    private static final HandlerList HANDLERS = new HandlerList();

    private final String kind;
    private final Set<UUID> players;

    public NetworkChangeEvent(String kind, Set<UUID> players) {
        this.kind = kind;
        this.players = Set.copyOf(players);
    }

    public String kind() { return kind; }

    public Set<UUID> players() { return players; }

    @Override
    public HandlerList getHandlers() {
        return HANDLERS;
    }

    public static HandlerList getHandlerList() {
        return HANDLERS;
    }
}
