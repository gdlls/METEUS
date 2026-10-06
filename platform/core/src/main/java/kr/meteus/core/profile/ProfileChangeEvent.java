package kr.meteus.core.profile;

import org.bukkit.entity.Player;
import org.bukkit.event.Event;
import org.bukkit.event.HandlerList;

/** Fired on the main thread after a player's profile was loaded at join or reloaded (rank, settings...). */
public final class ProfileChangeEvent extends Event {
    private static final HandlerList HANDLERS = new HandlerList();

    private final Player player;
    private final Profile profile;
    private final boolean join;

    public ProfileChangeEvent(Player player, Profile profile, boolean join) {
        this.player = player;
        this.profile = profile;
        this.join = join;
    }

    public Player player() { return player; }

    public Profile profile() { return profile; }

    /** True for the first event of a session (the player just joined this server). */
    public boolean join() { return join; }

    @Override
    public HandlerList getHandlers() {
        return HANDLERS;
    }

    public static HandlerList getHandlerList() {
        return HANDLERS;
    }
}
