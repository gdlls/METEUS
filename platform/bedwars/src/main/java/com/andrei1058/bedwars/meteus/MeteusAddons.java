package com.andrei1058.bedwars.meteus;

import com.andrei1058.bedwars.api.arena.GameState;
import com.andrei1058.bedwars.api.arena.IArena;
import com.andrei1058.bedwars.api.arena.team.ITeam;
import com.andrei1058.bedwars.api.events.player.PlayerGeneratorCollectEvent;
import com.andrei1058.bedwars.arena.Arena;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import org.bukkit.Location;
import org.bukkit.Material;
import org.bukkit.Particle;
import org.bukkit.Sound;
import org.bukkit.World;
import org.bukkit.block.Block;
import org.bukkit.entity.Item;
import org.bukkit.entity.Player;
import org.bukkit.event.EventHandler;
import org.bukkit.event.Listener;
import org.bukkit.event.block.BlockPlaceEvent;
import org.bukkit.event.player.PlayerDropItemEvent;
import org.bukkit.inventory.ItemStack;
import org.bukkit.plugin.Plugin;
import org.bukkit.scheduler.BukkitRunnable;
import org.bukkit.util.Vector;

/**
 * METEUS: the pack's BedWars addons that only change play, now part of the game (behaviour as the
 * addons had it; the AGC rewrites' fixes kept):
 * <ul>
 *   <li>GenSplit: iron and gold picked up at a generator is also given to teammates within 2 blocks;</li>
 *   <li>Sponge: a placed sponge puffs clouds outwards for four steps and then disappears;</li>
 *   <li>AntiDrop: no dropping items while falling over the void (nothing solid in the 5 blocks below).</li>
 * </ul>
 * PopUpTowers is BedWars' own pop-up tower; Ratio and MapSelector are replaced by the network's stats
 * and the map choice Dialog.
 */
public final class MeteusAddons implements Listener {
    private final Plugin plugin;
    private final Map<Block, SpongeAnimation> sponges = new HashMap<>();

    public MeteusAddons(Plugin plugin) {
        this.plugin = plugin;
    }

    // ---- GenSplit -----------------------------------------------------------------------------------

    @EventHandler(ignoreCancelled = true)
    public void onGeneratorCollect(PlayerGeneratorCollectEvent event) {
        Material material = event.getItemStack().getType();
        if (material != Material.IRON_INGOT && material != Material.GOLD_INGOT) return;
        IArena arena = event.getArena();
        Player collector = event.getPlayer();
        ITeam team = arena.getTeam(collector);
        if (team == null) return;
        for (var entity : collector.getWorld().getNearbyEntities(collector.getLocation(), 2.0, 2.0, 2.0,
                e -> e instanceof Player && !e.getUniqueId().equals(collector.getUniqueId()))) {
            Player mate = (Player) entity;
            if (!arena.isPlayer(mate)) continue;
            ITeam mateTeam = arena.getTeam(mate);
            if (mateTeam == null || !team.getIdentity().equals(mateTeam.getIdentity())) continue;
            Map<Integer, ItemStack> excess = mate.getInventory().addItem(new ItemStack(material, event.getItemStack().getAmount()));
            mate.playSound(mate.getLocation(), Sound.ENTITY_ITEM_PICKUP, 0.8f, 1.0f);
            for (ItemStack overflow : excess.values()) {
                Item dropped = mate.getWorld().dropItem(mate.getLocation(), overflow);
                dropped.setVelocity(new Vector(0, 0, 0));
                dropped.setPickupDelay(20);
            }
        }
    }

    // ---- Sponge -------------------------------------------------------------------------------------

    @EventHandler(ignoreCancelled = true)
    public void onSpongePlace(BlockPlaceEvent event) {
        Block block = event.getBlockPlaced();
        if (block.getType() != Material.SPONGE) return;
        IArena arena = Arena.getArenaByPlayer(event.getPlayer());
        if (arena == null || arena.getStatus() != GameState.playing) return;
        SpongeAnimation animation = new SpongeAnimation(block);
        SpongeAnimation previous = sponges.put(block, animation);
        if (previous != null) previous.stop();
        animation.runTaskTimer(plugin, 0L, 8L);
    }

    private final class SpongeAnimation extends BukkitRunnable {
        private final Block block;
        private final Location location;
        private final World world;
        private int radius = 1;
        private int pitch = 17;

        SpongeAnimation(Block block) {
            this.block = block;
            this.location = block.getLocation();
            this.world = block.getWorld();
        }

        @Override
        public void run() {
            if (block.getType() != Material.SPONGE) {
                finish();
                return;
            }
            if (radius > 4) {
                block.setType(Material.AIR, false);
                world.playSound(location, Sound.ENTITY_PLAYER_SPLASH, 1.0f, 1.0f);
                finish();
                return;
            }
            List<Player> viewers = world.getPlayers();
            for (int x = -radius; x <= radius; x++) {
                for (int y = -radius; y <= radius; y++) {
                    for (int z = -radius; z <= radius; z++) {
                        Block relative = block.getRelative(x, y, z);
                        if (relative.getType() != Material.AIR) continue;
                        Location at = relative.getLocation();
                        for (Player viewer : viewers) viewer.spawnParticle(Particle.CLOUD, at, 1, 0D, 0D, 0D, 0.1D);
                    }
                }
            }
            world.playSound(location, Sound.BLOCK_WOODEN_BUTTON_CLICK_ON, 1.0f, pitch / 10.0f);
            radius++;
            pitch++;
        }

        void stop() {
            try {
                cancel();
            } catch (IllegalStateException notScheduled) {
                // replaced before it was scheduled
            }
        }

        private void finish() {
            stop();
            sponges.remove(block, this);
        }
    }

    // ---- AntiDrop -----------------------------------------------------------------------------------

    @EventHandler(ignoreCancelled = true)
    public void onDrop(PlayerDropItemEvent event) {
        Player player = event.getPlayer();
        IArena arena = Arena.getArenaByPlayer(player);
        if (arena == null || arena.getStatus() != GameState.playing) return;
        Location at = player.getLocation();
        World world = at.getWorld();
        int x = at.getBlockX(), z = at.getBlockZ();
        double y = at.getY();
        // The five sampled heights of the original addon; only exact AIR counts as empty.
        for (double down : new double[] {0.1, 1.0, 2.0, 3.0, 4.0}) {
            if (world.getBlockAt(x, Location.locToBlock(y - down), z).getType() != Material.AIR) return;
        }
        event.setCancelled(true);
    }
}
