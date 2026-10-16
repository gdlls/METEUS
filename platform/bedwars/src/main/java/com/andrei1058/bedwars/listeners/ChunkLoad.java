/*
 * BedWars1058 - A bed wars mini-game.
 * Copyright (C) 2021 Andrei Dascălu
 *
 * This program is free software: you can redistribute it and/or modify
 * it under the terms of the GNU General Public License as published by
 * the Free Software Foundation, either version 3 of the License, or
 * (at your option) any later version.
 *
 * This program is distributed in the hope that it will be useful,
 * but WITHOUT ANY WARRANTY; without even the implied warranty of
 * MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
 * GNU General Public License for more details.
 *
 * You should have received a copy of the GNU General Public License
 * along with this program.  If not, see <https://www.gnu.org/licenses/>.
 *
 * Contact e-mail: andrew.dascalu@gmail.com
 */

package com.andrei1058.bedwars.listeners;

import com.andrei1058.bedwars.BedWars;
import org.bukkit.Bukkit;
import org.bukkit.ChatColor;
import org.bukkit.entity.ArmorStand;
import org.bukkit.entity.Entity;
import org.bukkit.event.EventHandler;
import org.bukkit.event.Listener;
import org.bukkit.event.world.ChunkLoadEvent;

public class ChunkLoad implements Listener {

    @EventHandler
    public void onChunkLoadEvent(ChunkLoadEvent e){
        if (e == null) return;
        if (e.getChunk() == null) return;
        Entity[] entities = e.getChunk().getEntities();
        if (entities == null || entities.length == 0) return;

        // Chunk/entity access is Bukkit-owned.  Snapshot the array at the
        // event boundary and batch the small cleanup on the server thread;
        // the old async loop raced chunk unloads and scheduled one task per
        // armor stand.
        if (Bukkit.isPrimaryThread()) cleanup(entities);
        else Bukkit.getScheduler().runTask(BedWars.plugin, () -> cleanup(entities));
    }

    private static void cleanup(Entity[] entities) {
        for (Entity entity : entities) {
            if (!(entity instanceof ArmorStand) || !entity.isValid()) continue;
            ArmorStand armorStand = (ArmorStand) entity;
            if (entity.hasMetadata("bw1058-setup")) {
                entity.remove();
                continue;
            }
            if (!armorStand.isVisible() && armorStand.isMarker() && armorStand.isCustomNameVisible()) {
                String customName = armorStand.getCustomName();
                String stripped = customName == null ? null : ChatColor.stripColor(customName);
                if (stripped != null && (stripped.contains(" SET") || stripped.contains(" set"))) {
                    entity.remove();
                }
            }
        }
    }
}
