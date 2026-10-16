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

package com.andrei1058.bedwars.shop.quickbuy;

import com.andrei1058.bedwars.BedWars;
import com.andrei1058.bedwars.api.configuration.ConfigPath;
import com.andrei1058.bedwars.shop.ShopManager;
import com.andrei1058.bedwars.shop.main.CategoryContent;
import com.andrei1058.bedwars.shop.main.ShopCategory;
import org.bukkit.Bukkit;
import org.bukkit.entity.Player;
import org.bukkit.scheduler.BukkitRunnable;

import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.UUID;

@SuppressWarnings("WeakerAccess")
public class QuickBuyTask extends BukkitRunnable {

    private UUID uuid;


    public QuickBuyTask(UUID uuid){
        this.uuid = uuid;
        this.runTaskLaterAsynchronously(BedWars.plugin, 20*7);
    }

    @Override
    public void run() {
        // This task is deliberately asynchronous for the database round trip.
        // Do not touch Bukkit player/config state from this thread; the actual
        // cache mutation is handed back to the server thread below.
        PlayerQuickBuyCache cache = PlayerQuickBuyCache.getQuickBuyCache(uuid);
        if (cache == null) {
            cancel();
            return;
        }

        if (!BedWars.getRemoteDatabase().hasQuickBuy(uuid)) {
            // Configuration and category objects are Bukkit-owned state; read
            // and apply them on the main thread after the DB decision.
            Bukkit.getScheduler().runTask(BedWars.plugin, () -> applyDefaults(cache));
            return;
        }

        // slot, identifier.  Only primitive/string data crosses the async
        // boundary; QuickBuyElement resolution happens synchronously.
        HashMap<Integer, String> items = BedWars.getRemoteDatabase().getQuickBuySlots(uuid, PlayerQuickBuyCache.quickSlots);
        if (items == null || items.isEmpty()) return;
        Map<Integer, String> identifiers = new HashMap<>();
        for (Map.Entry<Integer, String> entry : items.entrySet()) {
            String identifier = entry.getValue();
            if (identifier == null || identifier.isEmpty() || identifier.equals(" ")) continue;
            identifiers.put(entry.getKey(), identifier);
        }
        if (!identifiers.isEmpty()) {
            Bukkit.getScheduler().runTask(BedWars.plugin, () -> applyLoaded(cache, identifiers));
        }
    }

    private void applyDefaults(PlayerQuickBuyCache cache) {
        if (!isCurrentCache(cache)) return;
        if (BedWars.shop.getYml().get(ConfigPath.SHOP_QUICK_DEFAULTS_PATH) == null) return;
        for (String key : BedWars.shop.getYml().getConfigurationSection(ConfigPath.SHOP_QUICK_DEFAULTS_PATH).getKeys(false)) {
            String base = ConfigPath.SHOP_QUICK_DEFAULTS_PATH + "." + key;
            if (BedWars.shop.getYml().get(base + ".path") == null || BedWars.shop.getYml().get(base + ".slot") == null) continue;
            String slotValue = BedWars.shop.getYml().getString(base + ".slot");
            final int slot;
            try {
                slot = Integer.parseInt(slotValue);
            } catch (Exception ex) {
                BedWars.debug(slotValue + " must be an integer!");
                continue;
            }
            String path = BedWars.shop.getYml().getString(base + ".path");
            for (ShopCategory category : ShopManager.getShop().getCategoryList()) {
                for (CategoryContent content : category.getCategoryContentList()) {
                    if (content.getIdentifier().equals(path)) {
                        cache.setElement(slot, content);
                        break;
                    }
                }
            }
        }
    }

    private void applyLoaded(PlayerQuickBuyCache cache, Map<Integer, String> identifiers) {
        if (!isCurrentCache(cache)) return;
        for (Map.Entry<Integer, String> entry : identifiers.entrySet()) {
            QuickBuyElement element = new QuickBuyElement(entry.getValue(), entry.getKey());
            if (element.isLoaded()) cache.addQuickElement(element);
        }
    }

    private boolean isCurrentCache(PlayerQuickBuyCache cache) {
        Player player = Bukkit.getPlayer(uuid);
        return player != null && player.isOnline()
                && PlayerQuickBuyCache.getQuickBuyCache(uuid) == cache;
    }

    @Override
    public synchronized void cancel() throws IllegalStateException {
        super.cancel();
    }
}
