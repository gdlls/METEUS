package com.andrei1058.bedwars.api.sidebar;

import com.andrei1058.bedwars.api.arena.IArena;
import org.bukkit.entity.Player;
import org.jetbrains.annotations.Nullable;


/** A player's BedWars sidebar (drawn by the network's shared sidebar, PvP style). */
public interface ISidebar {

    Player getPlayer();

    @Nullable
    IArena getArena();
}
