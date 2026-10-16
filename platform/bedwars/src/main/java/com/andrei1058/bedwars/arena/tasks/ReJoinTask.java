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

package com.andrei1058.bedwars.arena.tasks;

import com.andrei1058.bedwars.BedWars;
import com.andrei1058.bedwars.api.arena.GameState;
import com.andrei1058.bedwars.api.arena.IArena;
import com.andrei1058.bedwars.api.arena.team.ITeam;
import com.andrei1058.bedwars.api.configuration.ConfigPath;
import org.bukkit.Bukkit;
import org.bukkit.scheduler.BukkitTask;
import org.jetbrains.annotations.Contract;
import org.jetbrains.annotations.NotNull;

import java.util.ArrayList;
import java.util.Collection;
import java.util.Collections;
import java.util.List;

public class ReJoinTask implements Runnable {

    private static final List<ReJoinTask> reJoinTasks = new ArrayList<>();

    private final IArena arena;
    private final ITeam bedWarsTeam;
    private final BukkitTask task;
    private boolean finished;

    public ReJoinTask(IArena arena, ITeam bedWarsTeam) {
        this.arena = arena;
        this.bedWarsTeam = bedWarsTeam;
        task = Bukkit.getScheduler().runTaskLater(BedWars.plugin, this, BedWars.config.getInt(ConfigPath.GENERAL_CONFIGURATION_REJOIN_TIME) * 20L);
        reJoinTasks.add(this);
    }

    @Override
    public void run() {
        if (finished) return;
        try {
            if (arena == null || arena.getStatus() != GameState.playing
                    || bedWarsTeam == null || bedWarsTeam.getMembers() == null) return;
            if (bedWarsTeam.getMembers().isEmpty()) {
                bedWarsTeam.setBedDestroyed(true);
            }
        } finally {
            // Expiry completes even when somebody has rejoined or the arena
            // was torn down. Do not retain finished tasks/team references.
            destroy();
        }
    }

    /**
     * Get arena
     */
    public IArena getArena() {
        return arena;
    }

    /**
     * Destroy task
     */
    public void destroy() {
        if (finished) return;
        finished = true;
        reJoinTasks.remove(this);
        task.cancel();
    }

    /** Any accepted team member return ends that team's empty-team timeout. */
    public static void cancelForTeam(IArena arena, ITeam team) {
        for (ReJoinTask pending : new ArrayList<>(reJoinTasks)) {
            if (pending.arena == arena && pending.bedWarsTeam == team) pending.destroy();
        }
    }

    /**
     * Get tasks list
     */
    @NotNull
    @Contract(pure = true)
    public static Collection<ReJoinTask> getReJoinTasks() {
        // Arena.destroyData iterates this result while destroy removes tasks.
        return Collections.unmodifiableList(new ArrayList<>(reJoinTasks));
    }

    public void cancel() {
        destroy();
    }
}
