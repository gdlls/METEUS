package kr.meteus.tntrun;

import java.util.Locale;
import kr.meteus.common.Meteus;
import kr.meteus.core.MeteusCore;
import kr.meteus.core.display.Sounds;
import org.bukkit.Bukkit;
import org.bukkit.GameMode;
import org.bukkit.entity.Player;
import org.bukkit.event.EventHandler;
import org.bukkit.event.EventPriority;
import org.bukkit.event.Listener;
import org.bukkit.event.block.Action;
import org.bukkit.event.block.BlockBreakEvent;
import org.bukkit.event.block.BlockPlaceEvent;
import org.bukkit.event.entity.EntityChangeBlockEvent;
import org.bukkit.event.entity.EntityDamageEvent;
import org.bukkit.event.entity.EntityPickupItemEvent;
import org.bukkit.event.entity.FoodLevelChangeEvent;
import org.bukkit.event.entity.PlayerDeathEvent;
import org.bukkit.event.inventory.InventoryClickEvent;
import org.bukkit.event.player.PlayerCommandPreprocessEvent;
import org.bukkit.event.player.PlayerDropItemEvent;
import org.bukkit.event.player.PlayerInteractEvent;
import org.bukkit.event.player.PlayerJoinEvent;
import org.bukkit.event.player.PlayerMoveEvent;
import org.bukkit.event.player.PlayerQuitEvent;
import org.bukkit.event.player.PlayerRespawnEvent;
import org.bukkit.event.player.PlayerSwapHandItemsEvent;

/** TNT Run rules on its players (lobby and matches); other games' players on the server are left alone. */
final class TntListener implements Listener {
    private final MeteusTntRun plugin;

    TntListener(MeteusTntRun plugin) {
        this.plugin = plugin;
    }

    private Game game(Player p) {
        return plugin.games().of(p).orElse(null);
    }

    /** Arrivals for "tntrun" (the hint may come just before or just after the join) go to tntlobby1. */
    @EventHandler(priority = EventPriority.HIGH)
    public void onJoin(PlayerJoinEvent event) {
        claim(event.getPlayer());
    }

    @EventHandler
    public void onProfile(kr.meteus.core.profile.ProfileChangeEvent event) {
        if (!event.join()) return;
        Player p = event.player();
        if (claim(p) || !isDefaultGame()) return;
        Bukkit.getScheduler().runTaskLater(plugin, () -> {
            if (p.isOnline() && p.getWorld().equals(Bukkit.getWorlds().getFirst()) && MeteusCore.get().link().peekArrivalHint(p).isEmpty()) {
                plugin.lobby().send(p);
            }
        }, 10L);
    }

    private boolean isDefaultGame() {
        return Meteus.role().equals("tntrun") || System.getProperty("meteus.arcade.default", "bridge").equals("tntrun");
    }

    private boolean claim(Player p) {
        String hint = MeteusCore.get().link().peekArrivalHint(p).orElse("");
        if (!hint.equals("tntrun") && !hint.startsWith("tntrun:")) return false;
        MeteusCore.get().link().takeArrivalHint(p);
        plugin.lobby().send(p);
        return true;
    }

    @EventHandler
    public void onQuit(PlayerQuitEvent event) {
        Game g = game(event.getPlayer());
        if (g != null) g.leave(event.getPlayer());
    }

    /** Plates fall under runners; leaving the arena box is out (ajTNTRun bounds). */
    @EventHandler(priority = EventPriority.HIGH, ignoreCancelled = true)
    public void onMove(PlayerMoveEvent event) {
        Player p = event.getPlayer();
        if (plugin.inLobby(p)) {
            if (event.getTo().getY() < p.getWorld().getMinHeight()) plugin.lobby().send(p);
            return;
        }
        Game g = game(p);
        if (g == null || !event.hasChangedPosition()) return;
        boolean inside = g.arena.inside(event.getTo());
        switch (g.state) {
            case PLAYING -> {
                if (!g.isAlive(p)) {
                    if (!inside) Bukkit.getScheduler().runTask(plugin, () -> p.teleport(g.arena.start().at(g.world)));
                } else if (!inside) {
                    g.eliminate(p, true);
                } else if (event.hasChangedBlock()) {
                    g.walk(event.getTo());
                }
            }
            case PREGAME, ENDING -> {
                if (!inside) Bukkit.getScheduler().runTask(plugin, () -> p.teleport(g.arena.start().at(g.world)));
            }
            default -> {
                if (event.getTo().getY() < g.world.getMinHeight() + 2) p.teleport(g.arena.waiting().at(g.world));
            }
        }
    }

    /** ajTNTRun block-pvp: no damage at all for its players. */
    @EventHandler(priority = EventPriority.LOW, ignoreCancelled = true)
    public void onDamage(EntityDamageEvent event) {
        if (event.getEntity() instanceof Player p && (game(p) != null && plugin.content().settings.blockPvp() || plugin.inLobby(p))) event.setCancelled(true);
    }

    @EventHandler(priority = EventPriority.HIGH)
    public void onDeath(PlayerDeathEvent event) {
        Player p = event.getPlayer();
        Game g = game(p);
        if (g == null) return;
        event.deathMessage(null);
        event.setKeepInventory(true);
        event.getDrops().clear();
        event.setKeepLevel(true);
        event.setDroppedExp(0);
        if (g.state == Game.State.PLAYING && g.isAlive(p)) g.eliminate(p, false);
    }

    @EventHandler
    public void onRespawn(PlayerRespawnEvent event) {
        Player p = event.getPlayer();
        Game g = game(p);
        if (g == null) return;
        event.setRespawnLocation(g.arena.start().at(g.world));
        if (!g.isAlive(p)) Bukkit.getScheduler().runTask(plugin, () -> p.setGameMode(GameMode.SPECTATOR));
    }

    @EventHandler(ignoreCancelled = true)
    public void onFood(FoodLevelChangeEvent event) {
        if (event.getEntity() instanceof Player p && plugin.owns(p)) event.setCancelled(true);
    }

    /** The falling sand of a plate never lands. */
    @EventHandler(ignoreCancelled = true)
    public void onLand(EntityChangeBlockEvent event) {
        if (event.getEntity() instanceof org.bukkit.entity.FallingBlock && event.getBlock().getWorld().getName().startsWith("tr_")) {
            event.setCancelled(true);
            event.getEntity().remove();
        }
    }

    private static boolean staff(Player p) {
        return p.getGameMode() == GameMode.CREATIVE && MeteusCore.get().profiles().find(p.getUniqueId()).map(pr -> pr.rank().isStaff()).orElse(false);
    }

    @EventHandler(ignoreCancelled = true)
    public void onBreak(BlockBreakEvent event) {
        if (plugin.owns(event.getPlayer()) && !staff(event.getPlayer())) event.setCancelled(true);
    }

    @EventHandler(ignoreCancelled = true)
    public void onPlace(BlockPlaceEvent event) {
        if (plugin.owns(event.getPlayer()) && !staff(event.getPlayer())) event.setCancelled(true);
    }

    @EventHandler(ignoreCancelled = true)
    public void onPickup(EntityPickupItemEvent event) {
        if (event.getEntity() instanceof Player p && plugin.owns(p)) event.setCancelled(true);
    }

    @EventHandler(priority = EventPriority.LOW)
    public void onInteract(PlayerInteractEvent event) {
        if (event.getAction() == Action.PHYSICAL) return;
        String action = Items.action(event.getItem());
        Player p = event.getPlayer();
        if (action == null || !plugin.owns(p)) return;
        event.setCancelled(true);
        if (event.getHand() != org.bukkit.inventory.EquipmentSlot.HAND) return;
        switch (action) {
            case "play" -> plugin.games().openArenas(p);
            case "stats" -> plugin.stats(p);
            case "leave" -> plugin.games().leave(p);
            case "cosmetics" -> MeteusCore.get().cosmetics().open(p);
            case "lobby" -> MeteusCore.get().link().transfer(p, "lobby");
            case "double-jump" -> {
                Game g = game(p);
                if (g != null) g.doubleJump(p);
                return;
            }
            default -> { }
        }
        Sounds.click(p);
    }

    @EventHandler(ignoreCancelled = true)
    public void onClick(InventoryClickEvent event) {
        if (!(event.getWhoClicked() instanceof Player p) || !plugin.owns(p)) return;
        if (Items.action(event.getCurrentItem()) != null || Items.action(event.getCursor()) != null) event.setCancelled(true);
        if (event.getClick() == org.bukkit.event.inventory.ClickType.NUMBER_KEY && Items.action(p.getInventory().getItem(event.getHotbarButton())) != null) {
            event.setCancelled(true);
        }
    }

    @EventHandler(ignoreCancelled = true)
    public void onDrop(PlayerDropItemEvent event) {
        if (plugin.owns(event.getPlayer())) event.setCancelled(true);
    }

    @EventHandler(ignoreCancelled = true)
    public void onSwap(PlayerSwapHandItemsEvent event) {
        if (plugin.owns(event.getPlayer())) event.setCancelled(true);
    }

    /** In a match only ajTNTRun's allowed commands (and leaving). */
    @EventHandler(ignoreCancelled = true)
    public void onCommand(PlayerCommandPreprocessEvent event) {
        Player p = event.getPlayer();
        if (game(p) == null) return;
        if (MeteusCore.get().profiles().find(p.getUniqueId()).map(pr -> pr.rank().isStaff()).orElse(false)) return;
        String label = event.getMessage().substring(1).toLowerCase(Locale.ROOT).strip().split(" ")[0];
        if (label.contains(":")) label = label.substring(label.indexOf(':') + 1);
        if (plugin.content().settings.commandsAllowedInGame().contains(label) || label.equals("tntrun") || label.equals("tr")
            || label.equals("티엔티런")) return;
        event.setCancelled(true);
        p.sendMessage(plugin.msg("game.command-blocked"));
    }
}
