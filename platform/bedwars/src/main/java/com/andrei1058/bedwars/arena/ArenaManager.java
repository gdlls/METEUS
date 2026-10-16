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

package com.andrei1058.bedwars.arena;

import java.time.LocalDate;
import java.time.format.DateTimeFormatter;

public class ArenaManager {

    private long gid = 0;
    private String day = "", month = "";

    private static final DateTimeFormatter YEAR = DateTimeFormatter.ofPattern("yy");
    private static final DateTimeFormatter MONTH = DateTimeFormatter.ofPattern("MM");
    private static final DateTimeFormatter DAY = DateTimeFormatter.ofPattern("dd");

    /**
     * Allocate a unique temporary arena id for the current server day.
     *
     * <p>Autoscale callbacks normally run on the server thread, but restore
     * adapters and integrations can request an arena concurrently.  Keeping
     * the date rollover and sequence increment in one synchronized operation
     * prevents duplicate world names.  The old condition used an {@code OR}
     * inside a negation, so a month or day rollover could leave the previous
     * sequence alive unexpectedly.</p>
     */
    public synchronized String generateGameID() {
        LocalDate today = LocalDate.now();
        String y = YEAR.format(today);
        String m2 = MONTH.format(today);
        String d2 = DAY.format(today);
        if (!m2.equals(this.month) || !d2.equals(this.day)) {
            this.month = m2;
            this.day = d2;
            this.gid = 0;
        }
        return "bw_temp_y" + y + "m" + this.month + "d" + this.day + "g" + gid++;
    }

}
