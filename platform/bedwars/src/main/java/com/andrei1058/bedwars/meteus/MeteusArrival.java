package com.andrei1058.bedwars.meteus;

import com.andrei1058.bedwars.BedWars;
import com.andrei1058.bedwars.arena.Arena;
import java.util.Map;
import kr.meteus.core.MeteusCore;
import kr.meteus.core.profile.ProfileChangeEvent;
import org.bukkit.Bukkit;
import org.bukkit.entity.Player;
import org.bukkit.event.EventHandler;
import org.bukkit.event.Listener;

/**
 * METEUS: a player sent here from the lobby with a mode ("bedwars:solo") goes straight into a match of
 * that mode; without one (or when every match of it is full) they stay in the BedWars lobby.
 */
public final class MeteusArrival implements Listener {
    private static final Map<String, String> GROUPS = Map.of("solo", "Solo", "doubles", "Doubles", "3v3v3v3", "3v3v3v3",
        "4v4v4v4", "4v4v4v4", "1v1", "1v1");

    @EventHandler
    public void onProfile(ProfileChangeEvent event) {
        if (!event.join()) return;
        Player player = event.player();
        MeteusCore.get().link().takeArrivalHint(player).ifPresent(hint -> {
            String mode = hint.contains(":") ? hint.substring(hint.indexOf(':') + 1) : "";
            String group = GROUPS.get(mode);
            if (group == null) return;
            // After BedWars' own join handling has put the player in its lobby.
            Bukkit.getScheduler().runTaskLater(BedWars.plugin, () -> {
                if (player.isOnline() && Arena.getArenaByPlayer(player) == null) Arena.joinRandomFromGroup(player, group);
            }, 10L);
        });
    }
}
