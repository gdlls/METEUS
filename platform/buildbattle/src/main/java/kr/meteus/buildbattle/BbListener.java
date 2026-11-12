package kr.meteus.buildbattle;

import io.papermc.paper.event.player.AsyncChatEvent;
import java.util.Locale;
import kr.meteus.common.Meteus;
import kr.meteus.core.MeteusCore;
import kr.meteus.core.display.Sounds;
import net.kyori.adventure.text.serializer.plain.PlainTextComponentSerializer;
import org.bukkit.Bukkit;
import org.bukkit.GameMode;
import org.bukkit.Material;
import org.bukkit.block.Block;
import org.bukkit.entity.Entity;
import org.bukkit.entity.LivingEntity;
import org.bukkit.entity.Mob;
import org.bukkit.entity.Player;
import org.bukkit.event.EventHandler;
import org.bukkit.event.EventPriority;
import org.bukkit.event.Listener;
import org.bukkit.event.block.Action;
import org.bukkit.event.block.BlockBreakEvent;
import org.bukkit.event.block.BlockDispenseEvent;
import org.bukkit.event.block.BlockExplodeEvent;
import org.bukkit.event.block.BlockFromToEvent;
import org.bukkit.event.block.BlockPistonExtendEvent;
import org.bukkit.event.block.BlockPistonRetractEvent;
import org.bukkit.event.block.BlockPlaceEvent;
import org.bukkit.event.entity.CreatureSpawnEvent;
import org.bukkit.event.entity.EntityDamageByEntityEvent;
import org.bukkit.event.entity.EntityDamageEvent;
import org.bukkit.event.entity.EntityExplodeEvent;
import org.bukkit.event.entity.FoodLevelChangeEvent;
import org.bukkit.event.entity.ProjectileLaunchEvent;
import org.bukkit.event.hanging.HangingBreakByEntityEvent;
import org.bukkit.event.hanging.HangingPlaceEvent;
import org.bukkit.event.inventory.InventoryClickEvent;
import org.bukkit.event.inventory.InventoryCreativeEvent;
import org.bukkit.event.player.PlayerArmorStandManipulateEvent;
import org.bukkit.event.player.PlayerBucketEmptyEvent;
import org.bukkit.event.player.PlayerCommandPreprocessEvent;
import org.bukkit.event.player.PlayerDropItemEvent;
import org.bukkit.event.player.PlayerInteractEntityEvent;
import org.bukkit.event.player.PlayerInteractEvent;
import org.bukkit.event.player.PlayerJoinEvent;
import org.bukkit.event.player.PlayerMoveEvent;
import org.bukkit.event.player.PlayerQuitEvent;
import org.bukkit.inventory.ItemStack;

/** Build Battle rules on its players (lobby and matches); other games' players on the server are left alone. */
final class BbListener implements Listener {
    private final MeteusBuildBattle plugin;

    BbListener(MeteusBuildBattle plugin) {
        this.plugin = plugin;
    }

    private Game game(Player p) {
        return plugin.games().of(p).orElse(null);
    }

    // ---- arriving and leaving -----------------------------------------------------------------------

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
        return Meteus.role().equals("buildbattle") || System.getProperty("meteus.arcade.default", "bridge").equals("buildbattle");
    }

    /** Arrivals for "buildbattle" (with a mode: straight into a match of it). */
    private boolean claim(Player p) {
        String hint = MeteusCore.get().link().peekArrivalHint(p).orElse("");
        if (!hint.equals("buildbattle") && !hint.startsWith("buildbattle:")) return false;
        MeteusCore.get().link().takeArrivalHint(p);
        plugin.lobby().send(p);
        if (hint.startsWith("buildbattle:")) {
            String type = hint.substring("buildbattle:".length());
            Bukkit.getScheduler().runTaskLater(plugin, () -> {
                if (p.isOnline() && game(p) == null && MeteusBuildBattle.TYPES.contains(type)) plugin.games().joinType(p, type);
            }, 10L);
        }
        return true;
    }

    @EventHandler
    public void onQuit(PlayerQuitEvent event) {
        Game g = game(event.getPlayer());
        if (g != null) g.leave(event.getPlayer());
    }

    // ---- building -----------------------------------------------------------------------------------

    /** Building only in your own plot while building (Guess The Build: only the builder). */
    private boolean mayBuild(Player p, Block b) {
        Game g = game(p);
        if (g == null) return false;
        if (g.state != Game.State.BUILD && g.state != Game.State.GTB_BUILD) return false;
        if (g.arena.gtb() && !p.getUniqueId().equals(g.builder)) return false;
        Plot plot = g.plotOf.get(p.getUniqueId());
        return plot != null && plot.contains(b.getX(), b.getY(), b.getZ());
    }

    private static boolean staff(Player p) {
        return p.getGameMode() == GameMode.CREATIVE && MeteusCore.get().profiles().find(p.getUniqueId()).map(pr -> pr.rank().isStaff()).orElse(false);
    }

    private boolean blacklisted(Material m) {
        String name = m.name().toLowerCase(Locale.ROOT);
        return plugin.content().settings.blacklistedItems().stream().anyMatch(name::contains);
    }

    @EventHandler(priority = EventPriority.HIGH, ignoreCancelled = true)
    public void onPlace(BlockPlaceEvent event) {
        Player p = event.getPlayer();
        if (!plugin.owns(p)) return;
        if (game(p) == null) {
            if (!staff(p)) event.setCancelled(true);
            return;
        }
        if (!mayBuild(p, event.getBlock()) || blacklisted(event.getBlock().getType())) {
            event.setCancelled(true);
            if (blacklisted(event.getBlock().getType())) p.sendActionBar(plugin.msg("game.blacklisted"));
        }
    }

    @EventHandler(priority = EventPriority.HIGH, ignoreCancelled = true)
    public void onBreak(BlockBreakEvent event) {
        Player p = event.getPlayer();
        if (!plugin.owns(p)) return;
        if (game(p) == null) {
            if (!staff(p)) event.setCancelled(true);
            return;
        }
        if (!mayBuild(p, event.getBlock())) event.setCancelled(true);
    }

    @EventHandler(ignoreCancelled = true)
    public void onBucket(PlayerBucketEmptyEvent event) {
        Player p = event.getPlayer();
        if (game(p) == null) return;
        if (!mayBuild(p, event.getBlock()) || blacklisted(event.getBucket())) event.setCancelled(true);
    }

    private Plot plotAt(Block b) {
        Game g = plugin.games().game(b.getWorld());
        if (g == null) return null;
        for (Plot plot : g.plots) {
            if (plot.contains(b.getX(), b.getY(), b.getZ())) return plot;
        }
        return null;
    }

    @EventHandler(priority = EventPriority.HIGH, ignoreCancelled = true)
    public void onHangingPlace(HangingPlaceEvent event) {
        Player p = event.getPlayer();
        if (p == null || !plugin.owns(p)) return;
        if (game(p) == null) {
            if (!staff(p)) event.setCancelled(true);
            return;
        }
        if (!mayBuild(p, event.getEntity().getLocation().getBlock())) event.setCancelled(true);
    }

    @EventHandler(priority = EventPriority.HIGH, ignoreCancelled = true)
    public void onHangingBreak(HangingBreakByEntityEvent event) {
        if (!(event.getRemover() instanceof Player p)) {
            if (event.getEntity().getWorld().getName().startsWith("bb_")) event.setCancelled(true);
            return;
        }
        if (!plugin.owns(p)) return;
        if (game(p) == null) {
            if (!staff(p)) event.setCancelled(true);
            return;
        }
        if (!mayBuild(p, event.getEntity().getLocation().getBlock())) event.setCancelled(true);
    }

    @EventHandler(priority = EventPriority.HIGH, ignoreCancelled = true)
    public void onEntityDamage(EntityDamageByEntityEvent event) {
        if (!event.getEntity().getWorld().getName().startsWith("bb_")) return;
        if (!(event.getDamager() instanceof Player p)) {
            event.setCancelled(true);
            return;
        }
        if (!plugin.owns(p)) return;
        if (game(p) == null) {
            if (!staff(p)) event.setCancelled(true);
            return;
        }
        if (!mayBuild(p, event.getEntity().getLocation().getBlock())) event.setCancelled(true);
    }

    @EventHandler(priority = EventPriority.HIGH, ignoreCancelled = true)
    public void onInteractEntity(PlayerInteractEntityEvent event) {
        Player p = event.getPlayer();
        if (!plugin.owns(p)) return;
        if (game(p) == null) {
            if (!staff(p)) event.setCancelled(true);
            return;
        }
        if (!mayBuild(p, event.getRightClicked().getLocation().getBlock())) event.setCancelled(true);
    }

    @EventHandler(priority = EventPriority.HIGH, ignoreCancelled = true)
    public void onArmorStandManipulate(PlayerArmorStandManipulateEvent event) {
        Player p = event.getPlayer();
        if (!plugin.owns(p)) return;
        if (game(p) == null) {
            if (!staff(p)) event.setCancelled(true);
            return;
        }
        if (!mayBuild(p, event.getRightClicked().getLocation().getBlock())) event.setCancelled(true);
    }

    @EventHandler(priority = EventPriority.HIGH, ignoreCancelled = true)
    public void onProjectileLaunch(ProjectileLaunchEvent event) {
        if (!(event.getEntity().getShooter() instanceof Player p)) return;
        if (!plugin.owns(p) || game(p) == null) return;
        Game g = game(p);
        if (g.state != Game.State.BUILD && g.state != Game.State.GTB_BUILD) {
            event.setCancelled(true);
            return;
        }
        Plot plot = g.plotOf.get(p.getUniqueId());
        if (plot == null || !plot.contains(event.getEntity().getLocation().getBlockX(), event.getEntity().getLocation().getBlockY(), event.getEntity().getLocation().getBlockZ())) {
            event.setCancelled(true);
        }
    }

    @EventHandler(priority = EventPriority.HIGH, ignoreCancelled = true)
    public void onDispense(BlockDispenseEvent event) {
        if (!event.getBlock().getWorld().getName().startsWith("bb_")) return;
        Plot plot = plotAt(event.getBlock());
        if (plot == null) {
            event.setCancelled(true);
            return;
        }
        if (event.getBlock().getBlockData() instanceof org.bukkit.block.data.Directional dir) {
            Block to = event.getBlock().getRelative(dir.getFacing());
            if (!plot.contains(to.getX(), to.getY(), to.getZ())) {
                event.setCancelled(true);
            }
        }
    }

    /** Water and lava stay in their plot; pistons never push out of it; nothing explodes. */
    @EventHandler(ignoreCancelled = true)
    public void onFlow(BlockFromToEvent event) {
        if (!event.getBlock().getWorld().getName().startsWith("bb_")) return;
        Plot from = plotAt(event.getBlock());
        if (from == null || from != plotAt(event.getToBlock())) event.setCancelled(true);
    }

    @EventHandler(ignoreCancelled = true)
    public void onPistonOut(BlockPistonExtendEvent event) {
        if (!event.getBlock().getWorld().getName().startsWith("bb_")) return;
        Plot plot = plotAt(event.getBlock());
        for (Block b : event.getBlocks()) {
            if (plot == null || plot != plotAt(b.getRelative(event.getDirection()))) {
                event.setCancelled(true);
                return;
            }
        }
    }

    @EventHandler(ignoreCancelled = true)
    public void onPistonIn(BlockPistonRetractEvent event) {
        if (!event.getBlock().getWorld().getName().startsWith("bb_")) return;
        Plot plot = plotAt(event.getBlock());
        for (Block b : event.getBlocks()) {
            if (plot == null || plot != plotAt(b)) {
                event.setCancelled(true);
                return;
            }
        }
    }

    @EventHandler(ignoreCancelled = true)
    public void onExplode(EntityExplodeEvent event) {
        if (event.getLocation().getWorld().getName().startsWith("bb_")) event.blockList().clear();
    }

    @EventHandler(ignoreCancelled = true)
    public void onBlockExplode(BlockExplodeEvent event) {
        if (event.getBlock().getWorld().getName().startsWith("bb_")) event.blockList().clear();
    }

    /** Spawn eggs: only inside a plot, at most the plot's mob limit, and the mobs stand still. */
    @EventHandler(ignoreCancelled = true)
    public void onSpawn(CreatureSpawnEvent event) {
        Entity e = event.getEntity();
        if (!e.getWorld().getName().startsWith("bb_")) return;
        if (event.getSpawnReason() != CreatureSpawnEvent.SpawnReason.SPAWNER_EGG && event.getSpawnReason() != CreatureSpawnEvent.SpawnReason.BUILD_SNOWMAN
            && event.getSpawnReason() != CreatureSpawnEvent.SpawnReason.BUILD_IRONGOLEM && event.getSpawnReason() != CreatureSpawnEvent.SpawnReason.CUSTOM) {
            event.setCancelled(true);
            return;
        }
        if (event.getSpawnReason() == CreatureSpawnEvent.SpawnReason.CUSTOM) return;
        Plot plot = plotAt(e.getLocation().getBlock());
        if (plot == null || plot.mobs >= plugin.content().settings.mobsPerPlot()) {
            event.setCancelled(true);
            return;
        }
        plot.mobs++;
        if (e instanceof Mob mob) mob.setAware(false);
        if (e instanceof LivingEntity le) le.setRemoveWhenFarAway(false);
    }

    @EventHandler(ignoreCancelled = true)
    public void onCreative(InventoryCreativeEvent event) {
        if (!(event.getWhoClicked() instanceof Player p) || game(p) == null) return;
        ItemStack item = event.getCursor();
        if (item != null && blacklisted(item.getType())) {
            event.setCancelled(true);
            p.sendActionBar(plugin.msg("game.blacklisted"));
        }
    }

    // ---- players --------------------------------------------------------------------------------------

    @EventHandler(priority = EventPriority.LOW, ignoreCancelled = true)
    public void onDamage(EntityDamageEvent event) {
        if (event.getEntity() instanceof Player p && plugin.owns(p)) event.setCancelled(true);
    }

    @EventHandler(ignoreCancelled = true)
    public void onFood(FoodLevelChangeEvent event) {
        if (event.getEntity() instanceof Player p && plugin.owns(p)) event.setCancelled(true);
    }

    @EventHandler(ignoreCancelled = true)
    public void onMove(PlayerMoveEvent event) {
        Player p = event.getPlayer();
        if (!event.hasChangedBlock()) return;
        if (plugin.inLobby(p)) {
            if (event.getTo().getY() < p.getWorld().getMinHeight()) plugin.lobby().send(p);
            return;
        }
        Game g = game(p);
        if (g != null && event.getTo().getY() < g.world.getMinHeight() + 2) {
            Plot plot = g.plotOf.get(p.getUniqueId());
            p.teleport(plot != null && g.state != Game.State.WAITING && g.state != Game.State.STARTING ? plot.teleport(g.world) : g.arena.waiting().at(g.world));
        }
    }

    @EventHandler(priority = EventPriority.LOW)
    public void onInteract(PlayerInteractEvent event) {
        Player p = event.getPlayer();
        if (!plugin.owns(p)) return;
        Game g = game(p);
        // Spawn eggs only on your own plot while building.
        if (g != null && event.getItem() != null && event.getItem().getType().name().endsWith("_SPAWN_EGG")
            && (event.getClickedBlock() == null || !mayBuild(p, event.getClickedBlock()))) {
            event.setCancelled(true);
            return;
        }
        if (event.getAction() == Action.PHYSICAL) return;
        String action = Items.action(event.getItem());
        if (action == null) return;
        event.setCancelled(true);
        if (event.getHand() != org.bukkit.inventory.EquipmentSlot.HAND) return;
        if (action.startsWith("vote:")) {
            if (g != null) g.vote(p, Integer.parseInt(action.substring(5)));
            return;
        }
        switch (action) {
            case "options" -> plugin.menus().options(p, g);
            case "theme" -> { if (g != null) plugin.menus().themeVote(p, g); }
            case "report" -> report(p, g);
            case "leave" -> plugin.games().leave(p);
            case "play" -> plugin.games().openTypes(p);
            case "cosmetics" -> MeteusCore.get().cosmetics().open(p);
            case "lobby" -> MeteusCore.get().link().transfer(p, "lobby");
            default -> { }
        }
        Sounds.click(p);
    }

    /** BuildBattle's report item: reports the build being voted on to the staff (once per plot). */
    private void report(Player p, Game g) {
        if (g == null || g.votingPlot == null || g.votingPlot.member(p)) return;
        if (!g.reported.add(p.getUniqueId() + ":" + g.votingPlot.index)) {
            p.sendMessage(plugin.msg("vote.reported-already"));
            return;
        }
        for (java.util.UUID u : g.votingPlot.members) {
            Player owner = Bukkit.getPlayer(u);
            if (owner != null) MeteusCore.get().link().runProxyCommand(p, "report " + owner.getName() + " 빌드 배틀 작품 신고 (" + g.arena.name() + ")");
        }
        p.sendMessage(plugin.msg("vote.reported"));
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

    /** Guess The Build: a correct guess is not shown; the builder cannot say the theme. */
    @EventHandler(priority = EventPriority.LOWEST, ignoreCancelled = true)
    public void onChat(AsyncChatEvent event) {
        Player p = event.getPlayer();
        Game g = game(p);
        if (g == null || g.state != Game.State.GTB_BUILD || g.theme == null) return;
        String raw = PlainTextComponentSerializer.plainText().serialize(event.message()).strip();
        String m = Game.normalize(raw);
        boolean answer = m.equals(Game.normalize(g.theme.ko())) || m.equals(Game.normalize(g.theme.en()));
        if (!answer) return;
        event.setCancelled(true);
        if (p.getUniqueId().equals(g.builder) || g.guessed.contains(p.getUniqueId())) {
            p.sendMessage(plugin.msg("gtb.no-spoil"));
            return;
        }
        Bukkit.getScheduler().runTask(plugin, () -> g.guess(p, raw));
    }

    @EventHandler(ignoreCancelled = true)
    public void onCommand(PlayerCommandPreprocessEvent event) {
        Player p = event.getPlayer();
        if (game(p) == null) return;
        if (MeteusCore.get().profiles().find(p.getUniqueId()).map(pr -> pr.rank().isStaff()).orElse(false)) return;
        String label = event.getMessage().substring(1).toLowerCase(Locale.ROOT).strip().split(" ")[0];
        if (label.contains(":")) label = label.substring(label.indexOf(':') + 1);
        if (plugin.content().settings.commandsAllowedInGame().contains(label) || label.equals("buildbattle") || label.equals("bb")
            || label.equals("빌드배틀")) return;
        event.setCancelled(true);
        p.sendMessage(plugin.msg("game.command-blocked"));
    }
}
