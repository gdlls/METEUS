package com.andrei1058.bedwars.meteus;

import com.andrei1058.bedwars.api.arena.GameState;
import com.andrei1058.bedwars.api.arena.IArena;
import com.andrei1058.bedwars.api.arena.team.ITeam;
import com.andrei1058.bedwars.api.events.gameplay.GameEndEvent;
import com.andrei1058.bedwars.api.events.player.PlayerFirstSpawnEvent;
import com.andrei1058.bedwars.api.events.player.PlayerKillEvent;
import com.andrei1058.bedwars.api.events.player.PlayerReSpawnEvent;
import com.andrei1058.bedwars.api.language.Language;
import com.andrei1058.bedwars.arena.Arena;
import java.util.List;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import kr.meteus.core.MeteusCore;
import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.serializer.legacy.LegacyComponentSerializer;
import org.bukkit.Bukkit;
import org.bukkit.ChatColor;
import org.bukkit.Location;
import org.bukkit.Material;
import org.bukkit.NamespacedKey;
import org.bukkit.Sound;
import org.bukkit.entity.Player;
import org.bukkit.event.EventHandler;
import org.bukkit.event.EventPriority;
import org.bukkit.event.Listener;
import org.bukkit.event.block.Action;
import org.bukkit.event.player.PlayerInteractEvent;
import org.bukkit.event.player.PlayerQuitEvent;
import org.bukkit.inventory.ItemStack;
import org.bukkit.persistence.PersistentDataType;
import org.bukkit.plugin.Plugin;

/**
 * METEUS: the pack's BedWars Compass addon (settings as configured there). The compass in slot 8 opens
 * "tracking and communication": twelve quick team messages (some pick a team or a resource first) and
 * the tracker, which after every enemy bed is gone tracks one team for 2 emeralds until the player dies
 * (the compass points at its nearest player, the action bar shows who and how far). Texts are the
 * addon's Korean texts in BedWars' language file (addons.compass).
 */
public final class MeteusCompass implements Listener {
    private static final String P = "addons.compass.";
    private static final int SLOT = 8;
    private static final Material COST_RESOURCE = Material.EMERALD;
    private static final int COST = 2;
    /** Messages 1..12: which ones choose a team (4, 10) or a resource (5, 6, 11) first. */
    private static final Map<Integer, String> CHOOSE = Map.of(4, "team", 10, "team", 5, "resource", 6, "resource", 11, "resource");
    private static final String[] RESOURCES = {"iron", "gold", "diamond", "emerald"};
    private static final LegacyComponentSerializer LEGACY = LegacyComponentSerializer.legacySection();

    private final Plugin plugin;
    private final NamespacedKey key;
    /** player -> tracked team name (until death) */
    private final Map<UUID, String> tracking = new ConcurrentHashMap<>();

    public MeteusCompass(Plugin plugin) {
        this.plugin = plugin;
        this.key = new NamespacedKey(plugin, "compass");
        Bukkit.getScheduler().runTaskTimer(plugin, this::track, 5L, 5L);
    }

    private static String msg(Player p, String path) {
        return Language.getMsg(p, P + path);
    }

    private static Component text(Player p, String path) {
        return LEGACY.deserialize(msg(p, path));
    }

    // ---- the compass item ---------------------------------------------------------------------------

    @EventHandler(priority = EventPriority.MONITOR)
    public void onFirstSpawn(PlayerFirstSpawnEvent event) {
        give(event.getPlayer());
    }

    @EventHandler(priority = EventPriority.MONITOR)
    public void onRespawn(PlayerReSpawnEvent event) {
        tracking.remove(event.getPlayer().getUniqueId());
        give(event.getPlayer());
    }

    private void give(Player player) {
        ItemStack item = new ItemStack(Material.COMPASS);
        item.editMeta(m -> {
            m.itemName(text(player, "compass-item.display-name"));
            m.getPersistentDataContainer().set(key, PersistentDataType.BYTE, (byte) 1);
        });
        Bukkit.getScheduler().runTask(plugin, () -> {
            if (player.isOnline()) player.getInventory().setItem(SLOT, item);
        });
    }

    @EventHandler(priority = EventPriority.HIGHEST)
    public void onUse(PlayerInteractEvent event) {
        ItemStack item = event.getItem();
        if (item == null || item.getType() != Material.COMPASS || !item.hasItemMeta()
            || !item.getItemMeta().getPersistentDataContainer().has(key)) return;
        if (event.getAction() != Action.RIGHT_CLICK_AIR && event.getAction() != Action.RIGHT_CLICK_BLOCK) return;
        event.setCancelled(true);
        IArena arena = Arena.getArenaByPlayer(event.getPlayer());
        if (arena != null && arena.getStatus() == GameState.playing && arena.isPlayer(event.getPlayer())) main(event.getPlayer(), arena);
    }

    // ---- menus --------------------------------------------------------------------------------------

    private void main(Player player, IArena arena) {
        MeteusCore.get().menus().dialog(text(player, "menus.main-menu.title")).columns(2)
            .button(text(player, "menus.main-menu.communications.display-name"), null, 150, (p, r) -> communications(p, arena))
            .button(text(player, "menus.main-menu.tracker.display-name"), null, 150, (p, r) -> tracker(p, arena))
            .exit(Meteus.msg("lobby.close"))
            .open(player);
    }

    private void communications(Player player, IArena arena) {
        var dialog = MeteusCore.get().menus().dialog(text(player, "menus.communications.title")).columns(3);
        for (int i = 1; i <= 12; i++) {
            int n = i;
            dialog.button(text(player, "menus.communications.items." + n + ".display-name"), null, 100, (p, r) -> {
                String choose = CHOOSE.get(n);
                if ("team".equals(choose)) chooseTeam(p, arena, n);
                else if ("resource".equals(choose)) chooseResource(p, arena, n);
                else send(p, arena, msg(p, "menus.communications.items." + n + ".message"));
            });
        }
        dialog.button(text(player, "menus.communications.back-item.display-name"), null, 100, (p, r) -> main(p, arena));
        dialog.exit(Meteus.msg("lobby.close")).open(player);
    }

    private void chooseTeam(Player player, IArena arena, int n) {
        var dialog = MeteusCore.get().menus().dialog(text(player, "communication-menus.teams.title")).columns(2);
        ITeam own = arena.getTeam(player);
        for (ITeam team : arena.getTeams()) {
            if (team == own || team.getMembers().isEmpty()) continue;
            String name = team.getColor().chat() + ChatColor.stripColor(team.getDisplayName(Language.getPlayerLanguage(player)));
            dialog.button(LEGACY.deserialize(name), null, 150, (p, r) ->
                send(p, arena, msg(p, "menus.communications.items." + n + ".message").replace("{team}", name + ChatColor.GREEN)));
        }
        dialog.button(text(player, "communication-menus.teams.back-item.display-name"), null, 150, (p, r) -> communications(p, arena));
        dialog.open(player);
    }

    private void chooseResource(Player player, IArena arena, int n) {
        var dialog = MeteusCore.get().menus().dialog(text(player, "communication-menus.resources.title")).columns(2);
        for (String resource : RESOURCES) {
            String name = msg(player, "communication-menus.resources." + resource + ".resource-name");
            dialog.button(LEGACY.deserialize(name), null, 150, (p, r) ->
                send(p, arena, msg(p, "menus.communications.items." + n + ".message").replace("{resource}", name + ChatColor.GREEN)));
        }
        dialog.button(text(player, "communication-menus.resources.back-item.display-name"), null, 150, (p, r) -> communications(p, arena));
        dialog.open(player);
    }

    /** "팀 > player: message" to the player's team, with the addon's hit sound. */
    private void send(Player player, IArena arena, String message) {
        ITeam team = arena.getTeam(player);
        if (team == null) return;
        for (Player member : team.getMembers()) {
            member.sendMessage(LEGACY.deserialize(msg(member, "team-message-format").replace("{player}", player.getName()).replace("{message}", message)));
            member.playSound(member.getLocation(), Sound.ENTITY_ARROW_HIT_PLAYER, 1f, 1f);
        }
    }

    private void tracker(Player player, IArena arena) {
        ITeam own = arena.getTeam(player);
        boolean unlocked = arena.getTeams().stream().allMatch(t -> t == own || t.isBedDestroyed());
        boolean enough = player.getInventory().contains(COST_RESOURCE, COST);
        String status = !unlocked ? "tracker-status.locked" : !enough ? "tracker-status.not-enough" : "tracker-status.unlocked";
        var dialog = MeteusCore.get().menus().dialog(text(player, "menus.tracker-menu.title")).text(text(player, status)).columns(2);
        for (ITeam team : arena.getTeams()) {
            if (team == own || team.getMembers().isEmpty()) continue;
            String name = team.getColor().chat() + ChatColor.stripColor(team.getDisplayName(Language.getPlayerLanguage(player)));
            dialog.button(LEGACY.deserialize(msg(player, "menus.tracker-menu.team-item.display-name").replace("{team}", name)), null, 150,
                (p, r) -> buy(p, arena, team));
        }
        dialog.button(text(player, "menus.tracker-menu.back-item.display-name"), null, 150, (p, r) -> main(p, arena));
        dialog.open(player);
    }

    private void buy(Player player, IArena arena, ITeam team) {
        ITeam own = arena.getTeam(player);
        if (!arena.getTeams().stream().allMatch(t -> t == own || t.isBedDestroyed())) {
            player.sendMessage(text(player, "messages.not-all-beds-destroyed"));
            return;
        }
        if (team.getName().equals(tracking.get(player.getUniqueId()))) {
            player.sendMessage(text(player, "messages.already-tracking"));
            return;
        }
        if (!player.getInventory().contains(COST_RESOURCE, COST)) {
            player.sendMessage(text(player, "messages.not-enough-resource"));
            return;
        }
        player.getInventory().removeItem(new ItemStack(COST_RESOURCE, COST));
        tracking.put(player.getUniqueId(), team.getName());
        player.sendMessage(text(player, "messages.purchase-message"));
    }

    private void track() {
        for (Map.Entry<UUID, String> e : tracking.entrySet()) {
            Player player = Bukkit.getPlayer(e.getKey());
            IArena arena = player == null ? null : Arena.getArenaByPlayer(player);
            ITeam team = arena == null ? null : arena.getTeam(e.getValue());
            if (team == null || arena.getStatus() != GameState.playing) {
                tracking.remove(e.getKey());
                continue;
            }
            Player nearest = null;
            double best = Double.MAX_VALUE;
            for (Player target : team.getMembers()) {
                if (!target.getWorld().equals(player.getWorld())) continue;
                double d = target.getLocation().distanceSquared(player.getLocation());
                if (d < best) {
                    best = d;
                    nearest = target;
                }
            }
            if (nearest == null) continue;
            Location at = nearest.getLocation();
            player.setCompassTarget(at);
            String name = ChatColor.stripColor(team.getDisplayName(Language.getPlayerLanguage(player)));
            player.sendActionBar(LEGACY.deserialize(msg(player, "action-bar.tracking-format").replace("{teamColor}", team.getColor().chat().toString())
                .replace("{target}", name).replace("{distance}", String.valueOf((int) Math.sqrt(best)))));
        }
    }

    @EventHandler
    public void onDeath(PlayerKillEvent event) {
        if (event.getVictim() != null) tracking.remove(event.getVictim().getUniqueId());
    }

    @EventHandler
    public void onEnd(GameEndEvent event) {
        List<UUID> players = new java.util.ArrayList<>(event.getWinners());
        players.addAll(event.getLosers());
        players.forEach(tracking::remove);
    }

    @EventHandler
    public void onQuit(PlayerQuitEvent event) {
        tracking.remove(event.getPlayer().getUniqueId());
    }
}
