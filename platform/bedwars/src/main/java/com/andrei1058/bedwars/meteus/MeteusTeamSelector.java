package com.andrei1058.bedwars.meteus;

import com.andrei1058.bedwars.BedWars;
import com.andrei1058.bedwars.api.arena.GameState;
import com.andrei1058.bedwars.api.arena.IArena;
import com.andrei1058.bedwars.api.arena.team.ITeam;
import com.andrei1058.bedwars.api.arena.team.ITeamAssigner;
import com.andrei1058.bedwars.api.events.gameplay.TeamAssignEvent;
import com.andrei1058.bedwars.api.events.player.PlayerJoinArenaEvent;
import com.andrei1058.bedwars.api.events.player.PlayerLeaveArenaEvent;
import com.andrei1058.bedwars.api.language.Language;
import com.andrei1058.bedwars.arena.Arena;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import kr.meteus.common.text.Messages;
import kr.meteus.core.MeteusCore;
import net.kyori.adventure.text.serializer.legacy.LegacyComponentSerializer;
import org.bukkit.Bukkit;
import org.bukkit.Material;
import org.bukkit.NamespacedKey;
import org.bukkit.entity.Player;
import org.bukkit.event.EventHandler;
import org.bukkit.event.EventPriority;
import org.bukkit.event.Listener;
import org.bukkit.event.block.Action;
import org.bukkit.event.player.PlayerInteractEvent;
import org.bukkit.inventory.ItemStack;
import org.bukkit.persistence.PersistentDataType;
import org.bukkit.plugin.Plugin;

/**
 * METEUS: the pack's TeamSelector addon (settings as configured there: wool in slot 4 while waiting,
 * team colour on the wool, teams kept balanced, changing allowed). The choice is used when the match
 * starts: chosen teams first (never above the team size), then BedWars' own assignment for parties
 * and everyone else.
 */
public final class MeteusTeamSelector implements Listener {
    private static final int SLOT = 4;

    private final Plugin plugin;
    private final NamespacedKey key;
    /** arena world -> player -> chosen team name */
    private final Map<String, Map<UUID, String>> choices = new ConcurrentHashMap<>();

    public MeteusTeamSelector(Plugin plugin) {
        this.plugin = plugin;
        this.key = new NamespacedKey(plugin, "team_selector");
    }

    /** Arenas use this assigner (set when the arena is created). */
    public ITeamAssigner assigner() {
        return arena -> {
            Map<UUID, String> chosen = choices.getOrDefault(arena.getWorldName(), Map.of());
            // 1. chosen teams (never above the team size)
            for (Player p : new ArrayList<>(arena.getPlayers())) {
                String name = chosen.get(p.getUniqueId());
                ITeam team = name == null ? null : arena.getTeam(name);
                if (team != null && team.getMembers().size() < arena.getMaxInTeam()) place(arena, p, team);
            }
            // 2. parties together (as BedWars does), 3. everyone else into the first team with room
            if (arena.getMaxInTeam() > 1) {
                for (Player p : new ArrayList<>(arena.getPlayers())) {
                    if (arena.getTeam(p) != null) continue;
                    List<Player> group = new ArrayList<>(BedWars.getParty().getMembers(p));
                    group.removeIf(m -> !arena.isPlayer(m) || arena.getTeam(m) != null);
                    if (group.size() < 2) continue;
                    for (ITeam team : arena.getTeams()) {
                        if (arena.getMaxInTeam() - team.getMembers().size() < group.size()) continue;
                        group.forEach(m -> place(arena, m, team));
                        break;
                    }
                }
            }
            for (Player p : new ArrayList<>(arena.getPlayers())) {
                if (arena.getTeam(p) != null) continue;
                for (ITeam team : arena.getTeams()) {
                    if (team.getMembers().size() < arena.getMaxInTeam()) {
                        place(arena, p, team);
                        break;
                    }
                }
            }
            choices.remove(arena.getWorldName());
        };
    }

    private static void place(IArena arena, Player p, ITeam team) {
        TeamAssignEvent e = new TeamAssignEvent(p, team, arena);
        Bukkit.getPluginManager().callEvent(e);
        if (!e.isCancelled()) {
            p.closeInventory();
            team.addPlayers(p);
        }
    }

    @EventHandler(priority = EventPriority.MONITOR)
    public void onJoin(PlayerJoinArenaEvent event) {
        if (event.isSpectator() || event.getArena().getMaxInTeam() < 2) return;
        Player player = event.getPlayer();
        Bukkit.getScheduler().runTaskLater(plugin, () -> {
            if (player.isOnline() && event.getArena().isPlayer(player)
                && (event.getArena().getStatus() == GameState.waiting || event.getArena().getStatus() == GameState.starting)) {
                giveItem(player, event.getArena());
            }
        }, 5L);
    }

    @EventHandler
    public void onLeave(PlayerLeaveArenaEvent event) {
        Map<UUID, String> chosen = choices.get(event.getArena().getWorldName());
        if (chosen != null) chosen.remove(event.getPlayer().getUniqueId());
    }

    private void giveItem(Player player, IArena arena) {
        String team = choices.getOrDefault(arena.getWorldName(), Map.of()).get(player.getUniqueId());
        ITeam chosen = team == null ? null : arena.getTeam(team);
        Material wool = chosen == null ? Material.WHITE_WOOL : Material.valueOf(chosen.getColor().dye().name() + "_WOOL");
        ItemStack item = new ItemStack(wool);
        item.editMeta(m -> {
            m.itemName(Meteus.msg("team.item"));
            m.lore(List.of(Meteus.msg("team.item.lore")));
            m.getPersistentDataContainer().set(key, PersistentDataType.BYTE, (byte) 1);
        });
        player.getInventory().setItem(SLOT, item);
    }

    @EventHandler(priority = EventPriority.HIGHEST)
    public void onUse(PlayerInteractEvent event) {
        ItemStack item = event.getItem();
        if (item == null || !item.hasItemMeta() || !item.getItemMeta().getPersistentDataContainer().has(key)) return;
        event.setCancelled(true);
        if (event.getAction() != Action.RIGHT_CLICK_AIR && event.getAction() != Action.RIGHT_CLICK_BLOCK) return;
        IArena arena = Arena.getArenaByPlayer(event.getPlayer());
        if (arena != null && (arena.getStatus() == GameState.waiting || arena.getStatus() == GameState.starting)) open(event.getPlayer(), arena);
    }

    private void open(Player player, IArena arena) {
        Map<UUID, String> chosen = choices.computeIfAbsent(arena.getWorldName(), k -> new ConcurrentHashMap<>());
        Language lang = Language.getPlayerLanguage(player);
        var dialog = MeteusCore.get().menus().dialog(Meteus.msg("team.title")).text(Meteus.msg("team.body")).columns(2);
        for (ITeam team : arena.getTeams()) {
            long count = chosen.values().stream().filter(team.getName()::equals).count();
            String name = team.getColor().chat() + org.bukkit.ChatColor.stripColor(team.getDisplayName(lang));
            boolean mine = team.getName().equals(chosen.get(player.getUniqueId()));
            dialog.button(Meteus.msg(mine ? "team.entry.mine" : "team.entry", Messages.arg("team", LegacyComponentSerializer.legacySection().deserialize(name)),
                Messages.arg("count", count), Messages.arg("max", arena.getMaxInTeam())), null, 150, (p, r) -> choose(p, arena, team));
        }
        dialog.exit(Meteus.msg("lobby.close")).open(player);
    }

    private void choose(Player player, IArena arena, ITeam team) {
        if (!arena.isPlayer(player) || (arena.getStatus() != GameState.waiting && arena.getStatus() != GameState.starting)) return;
        Map<UUID, String> chosen = choices.computeIfAbsent(arena.getWorldName(), k -> new ConcurrentHashMap<>());
        long count = chosen.entrySet().stream().filter(e -> !e.getKey().equals(player.getUniqueId()) && e.getValue().equals(team.getName())).count();
        if (count >= arena.getMaxInTeam()) {
            player.sendMessage(Meteus.msg("team.full"));
            return;
        }
        // Balanced: no team may get two more than the emptiest one.
        long min = arena.getTeams().stream().mapToLong(t -> chosen.entrySet().stream()
            .filter(e -> !e.getKey().equals(player.getUniqueId()) && e.getValue().equals(t.getName())).count()).min().orElse(0);
        if (count > min) {
            player.sendMessage(Meteus.msg("team.unbalanced"));
            return;
        }
        chosen.put(player.getUniqueId(), team.getName());
        player.sendMessage(Meteus.msg("team.chosen", Messages.arg("team",
            LegacyComponentSerializer.legacySection().deserialize(team.getColor().chat() + org.bukkit.ChatColor.stripColor(team.getDisplayName(Language.getPlayerLanguage(player)))))));
        giveItem(player, arena);
    }
}
