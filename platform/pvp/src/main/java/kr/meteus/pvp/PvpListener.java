package kr.meteus.pvp;

import java.util.Locale;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import kr.meteus.common.text.Messages;
import kr.meteus.core.display.Countdown;
import kr.meteus.core.display.Sounds;
import kr.meteus.core.profile.ProfileChangeEvent;
import org.bukkit.GameMode;
import org.bukkit.World;
import org.bukkit.entity.Player;
import org.bukkit.entity.Projectile;
import org.bukkit.event.EventHandler;
import org.bukkit.event.EventPriority;
import org.bukkit.event.Listener;
import org.bukkit.event.block.Action;
import org.bukkit.event.block.BlockBreakEvent;
import org.bukkit.event.block.BlockPlaceEvent;
import org.bukkit.event.entity.EntityDamageByEntityEvent;
import org.bukkit.event.entity.EntityDamageEvent;
import org.bukkit.event.entity.EntityRegainHealthEvent;
import org.bukkit.event.entity.FoodLevelChangeEvent;
import org.bukkit.event.entity.PlayerDeathEvent;
import org.bukkit.event.inventory.InventoryClickEvent;
import org.bukkit.event.player.PlayerDropItemEvent;
import org.bukkit.event.player.PlayerExpCooldownChangeEvent;
import org.bukkit.event.player.PlayerInteractEvent;
import org.bukkit.event.player.PlayerMoveEvent;
import org.bukkit.event.player.PlayerQuitEvent;
import org.bukkit.event.player.PlayerRespawnEvent;
import org.bukkit.event.player.PlayerSwapHandItemsEvent;

/** Joining and leaving, the combat rules, deaths and what may be done where. */
final class PvpListener implements Listener {
    private record Credit(UUID attacker, long at) {}

    private static final long CREDIT_MS = 15_000;

    private final MeteusPvp pvp;
    private final Map<UUID, Credit> lastAttacker = new ConcurrentHashMap<>();

    PvpListener(MeteusPvp pvp) {
        this.pvp = pvp;
    }

    // ---- join / quit ---------------------------------------------------------------------------------

    @EventHandler
    public void onProfile(ProfileChangeEvent event) {
        if (!event.join()) return;
        Player player = event.player();
        pvp.players().join(player);
        pvp.hub().send(player);
        // Where the lobby NPC or menu said the player wanted to go.
        pvp.core().link().takeArrivalHint(player).ifPresent(hint -> pvp.menus().arrive(player, hint));
    }

    @EventHandler(priority = EventPriority.LOW)
    public void onQuit(PlayerQuitEvent event) {
        Player player = event.getPlayer();
        pvp.ffa().left(player);
        pvp.duels().left(player);
        pvp.partyFights().left(player);
        pvp.vanillaEditor().quit(player);
        lastAttacker.remove(player.getUniqueId());
    }

    // ---- combat ------------------------------------------------------------------------------------------

    private PvpPlayers.State state(Player p) {
        return pvp.players().find(p.getUniqueId()).map(d -> d.state).orElse(PvpPlayers.State.HUB);
    }

    @EventHandler(priority = EventPriority.HIGH, ignoreCancelled = true)
    public void onPlayerHit(EntityDamageByEntityEvent event) {
        if (!(event.getEntity() instanceof Player victim)) return;
        Player attacker = event.getDamager() instanceof Player p ? p
            : event.getDamager() instanceof Projectile proj && proj.getShooter() instanceof Player s ? s : null;
        if (attacker == null || attacker.equals(victim)) return;
        if (Countdown.active(attacker) || Countdown.active(victim)) {
            event.setCancelled(true);
            attacker.sendMessage(pvp.msg("combat.countdown"));
            return;
        }
        PvpPlayers.State as = state(attacker), vs = state(victim);
        if (as == PvpPlayers.State.FFA && vs == PvpPlayers.State.FFA) {
            Ffa.Fight fight = pvp.ffa().fight(attacker);
            if (fight == null || !fight.opponent(attacker).equals(victim) || !fight.live) {
                event.setCancelled(true);
                if (fight == null && pvp.ffa().fight(victim) == null) pvp.ffa().hit(attacker, victim);
                return;
            }
        } else if (as == PvpPlayers.State.DUEL && vs == PvpPlayers.State.DUEL) {
            Duels.Duel duel = pvp.duels().duel(attacker);
            if (duel == null || !duel.live || !duel.opponent(attacker).equals(victim)) {
                event.setCancelled(true);
                return;
            }
            if (duel.kit == Kit.SUMO) event.setDamage(0);
        } else if (as == PvpPlayers.State.PARTY && vs == PvpPlayers.State.PARTY) {
            PartyFights.Fight fight = pvp.partyFights().fight(attacker);
            if (fight == null || fight != pvp.partyFights().fight(victim) || !fight.mayHit(attacker, victim)) {
                event.setCancelled(true);
                return;
            }
            if (fight.kit == Kit.SUMO) event.setDamage(0);
        } else {
            event.setCancelled(true); // hub, queue, spectators: no fighting
            return;
        }
        lastAttacker.put(victim.getUniqueId(), new Credit(attacker.getUniqueId(), System.currentTimeMillis()));
        double left = Math.max(0, victim.getHealth() - event.getFinalDamage());
        attacker.sendActionBar(pvp.msg("combat.health", Messages.arg("name", victim.getName()),
            Messages.arg("health", String.format(Locale.ROOT, "%.1f", left))));
        if (event.getDamager() instanceof Projectile) Sounds.bowHit(attacker);
    }

    /** Combo fighters fly: most of the push and a fixed lift on every hit. */
    @EventHandler(priority = EventPriority.HIGH, ignoreCancelled = true)
    public void onKnockback(com.destroystokyo.paper.event.entity.EntityKnockbackByEntityEvent event) {
        if (!(event.getEntity() instanceof Player victim) || currentKit(victim) != Kit.COMBO || !isLive(victim)) return;
        event.setKnockback(Combo.knockback(event.getKnockback(), victim.getVelocity()));
    }

    /** Hub, queue and FFA waiting: no damage at all (falls, lava, the void is handled by moving). */
    @EventHandler(priority = EventPriority.HIGH)
    public void onDamage(EntityDamageEvent event) {
        if (!(event.getEntity() instanceof Player player)) return;
        if (event instanceof EntityDamageByEntityEvent byEntity && (byEntity.getDamager() instanceof Player
            || (byEntity.getDamager() instanceof Projectile proj && proj.getShooter() instanceof Player))) {
            return; // player attacks follow onPlayerHit (FFA challenges are hits on not-yet-fighting players)
        }
        PvpPlayers.State s = state(player);
        boolean fighting = (s == PvpPlayers.State.DUEL && pvp.duels().duel(player) != null && pvp.duels().duel(player).live)
            || (s == PvpPlayers.State.FFA && pvp.ffa().fight(player) != null && pvp.ffa().fight(player).live)
            || (s == PvpPlayers.State.PARTY && isLive(player));
        if (!fighting) event.setCancelled(true);
    }

    @EventHandler(priority = EventPriority.HIGHEST)
    public void onDeath(PlayerDeathEvent event) {
        Player player = event.getEntity();
        event.deathMessage(null);
        event.getDrops().clear();
        event.setDroppedExp(0);
        event.setKeepInventory(false);
        Player killer = player.getKiller();
        if (killer == null) {
            Credit credit = lastAttacker.get(player.getUniqueId());
            if (credit != null && System.currentTimeMillis() - credit.at() < CREDIT_MS) killer = org.bukkit.Bukkit.getPlayer(credit.attacker());
        }
        lastAttacker.remove(player.getUniqueId());
        pvp.core().cosmetics().kill(killer, player, null);
        if (killer != null) Sounds.kill(killer);
        lose(player);
    }

    /** A death or a fall off the sumo platform. */
    private void lose(Player player) {
        if (pvp.duels().duel(player) != null) pvp.duels().died(player);
        else if (pvp.ffa().fight(player) != null) pvp.ffa().died(player);
        else if (pvp.partyFights().fight(player) != null) pvp.partyFights().out(player, true);
    }

    @EventHandler
    public void onRespawn(PlayerRespawnEvent event) {
        Player player = event.getPlayer();
        Duels.Duel duel = pvp.duels().duel(player);
        if (duel != null && !duel.over) {
            event.setRespawnLocation(player.equals(duel.a) ? duel.arena.spawn1() : duel.arena.spawn2());
            return;
        }
        org.bukkit.Location party = pvp.partyFights().respawn(player);
        if (party != null) {
            // Out of the party battle: watch the rest from above.
            event.setRespawnLocation(party);
            org.bukkit.Bukkit.getScheduler().runTask(pvp, () -> { if (player.isOnline()) player.setGameMode(GameMode.SPECTATOR); });
            return;
        }
        boolean ffa = pvp.players().find(player.getUniqueId()).map(d -> d.state == PvpPlayers.State.FFA).orElse(false);
        event.setRespawnLocation(ffa ? pvp.ffa().spawn() : pvp.hub().spawn());
        org.bukkit.Bukkit.getScheduler().runTask(pvp, () -> {
            if (!player.isOnline()) return;
            Hub.reset(player);
            pvp.hub().giveItems(player);
        });
    }

    @EventHandler(ignoreCancelled = true)
    public void onMove(PlayerMoveEvent event) {
        Player player = event.getPlayer();
        if (event.getTo().getY() > pvp.config().voidY() && !(isSumo(player) && Arenas.fellOff(event.getTo()))) return;
        if (isSumo(player)) {
            if (isLive(player)) lose(player);
            return;
        }
        if (isLive(player)) {
            player.setHealth(0); // the void kills a fighter; the death handler does the rest
            return;
        }
        PvpPlayers.State s = state(player);
        player.teleport(s == PvpPlayers.State.FFA ? pvp.ffa().spawn() : pvp.hub().spawn());
    }

    private boolean isSumo(Player p) {
        Duels.Duel duel = pvp.duels().duel(p);
        Ffa.Fight fight = pvp.ffa().fight(p);
        PartyFights.Fight party = pvp.partyFights().fight(p);
        return (duel != null && duel.kit == Kit.SUMO) || (fight != null && fight.kit == Kit.SUMO) || (party != null && party.kit == Kit.SUMO);
    }

    /** In a fight right now (duel, FFA fight or party battle): no cosmetic trail. */
    static boolean fighting(MeteusPvp pvp, Player p) {
        return pvp.duels().duel(p) != null || pvp.ffa().fight(p) != null || pvp.partyFights().fight(p) != null;
    }

    private boolean isLive(Player p) {
        Duels.Duel duel = pvp.duels().duel(p);
        Ffa.Fight fight = pvp.ffa().fight(p);
        PartyFights.Fight party = pvp.partyFights().fight(p);
        return (duel != null && duel.live) || (fight != null && fight.live)
            || (party != null && party.live && party.alive.contains(p.getUniqueId()));
    }

    /** Kits without natural regeneration (Sword, Axe, UHC, OneHit, Sumo) heal from items only. */
    @EventHandler(ignoreCancelled = true)
    public void onRegain(EntityRegainHealthEvent event) {
        if (!(event.getEntity() instanceof Player player)) return;
        if (event.getRegainReason() != EntityRegainHealthEvent.RegainReason.SATIATED) return;
        Kit kit = currentKit(player);
        if (kit == null || !kit.naturalRegeneration()) event.setCancelled(true);
    }

    @EventHandler(ignoreCancelled = true)
    public void onHunger(FoodLevelChangeEvent event) {
        if (!(event.getEntity() instanceof Player player)) return;
        Kit kit = currentKit(player);
        if (kit == null || !kit.hasFood() || !isLive(player)) {
            event.setCancelled(true);
            Food.lock(player);
        }
    }

    private Kit currentKit(Player p) {
        Duels.Duel duel = pvp.duels().duel(p);
        if (duel != null) return duel.kit;
        Ffa.Fight fight = pvp.ffa().fight(p);
        if (fight != null) return fight.kit;
        PartyFights.Fight party = pvp.partyFights().fight(p);
        return party != null ? party.kit : null;
    }

    /** Experience orbs are absorbed at once (mending in Crystal/SMP fights), as on the PvP server. */
    @EventHandler(priority = EventPriority.LOWEST)
    public void onExpCooldown(PlayerExpCooldownChangeEvent event) {
        if (event.getReason() == PlayerExpCooldownChangeEvent.ChangeReason.PICKUP_ORB) event.setNewCooldown(0);
    }

    // ---- building ----------------------------------------------------------------------------------------

    /** Blocks change only inside a map-damaging kit's own arena (it is a clone thrown away afterwards). */
    private boolean mayBuild(Player player, World world) {
        if (player.getGameMode() == GameMode.CREATIVE) return true;
        Kit kit = currentKit(player);
        if (kit == null || !kit.mapDamaging() || !isLive(player)) return false;
        Duels.Duel duel = pvp.duels().duel(player);
        Ffa.Fight fight = pvp.ffa().fight(player);
        PartyFights.Fight party = pvp.partyFights().fight(player);
        World arena = duel != null ? duel.arena.world() : fight != null && fight.arena != null ? fight.arena.world()
            : party != null ? party.arena.world() : null;
        return world.equals(arena);
    }

    @EventHandler(ignoreCancelled = true)
    public void onPlace(BlockPlaceEvent event) {
        if (!mayBuild(event.getPlayer(), event.getBlock().getWorld())) event.setCancelled(true);
    }

    @EventHandler(ignoreCancelled = true)
    public void onBreak(BlockBreakEvent event) {
        if (!mayBuild(event.getPlayer(), event.getBlock().getWorld())) event.setCancelled(true);
    }

    // ---- hub items ----------------------------------------------------------------------------------------

    @EventHandler(priority = EventPriority.HIGH)
    public void onUse(PlayerInteractEvent event) {
        if (event.getAction() == Action.PHYSICAL) {
            if (!isLive(event.getPlayer())) event.setCancelled(true);
            return;
        }
        String id = pvp.hub().itemId(event.getItem());
        if (id == null) {
            if (!isLive(event.getPlayer()) && event.getClickedBlock() != null && event.getPlayer().getGameMode() != GameMode.CREATIVE) {
                event.setUseInteractedBlock(org.bukkit.event.Event.Result.DENY);
            }
            return;
        }
        event.setCancelled(true);
        if (event.getAction() != Action.RIGHT_CLICK_AIR && event.getAction() != Action.RIGHT_CLICK_BLOCK) return;
        Player player = event.getPlayer();
        switch (id) {
            case "kits" -> pvp.menus().ffaKits(player);
            case "duel" -> pvp.menus().queue(player);
            case "menu" -> pvp.menus().main(player);
            case "vanilla" -> pvp.vanillaEditor().list(player);
            case "cosmetics" -> pvp.core().cosmetics().open(player);
            default -> { }
        }
    }

    @EventHandler
    public void onClick(InventoryClickEvent event) {
        // Menu screens (kit editor) decide for themselves which clicks are allowed.
        if (event.getView().getTopInventory().getHolder(false) instanceof kr.meteus.core.ui.ChestMenu) return;
        if (event.getWhoClicked() instanceof Player player && !isLive(player) && player.getGameMode() != GameMode.CREATIVE
            && event.getClickedInventory() == player.getInventory()) {
            event.setCancelled(true);
        }
    }

    @EventHandler
    public void onDrop(PlayerDropItemEvent event) {
        if (!isLive(event.getPlayer())) event.setCancelled(true);
    }

    @EventHandler
    public void onSwap(PlayerSwapHandItemsEvent event) {
        if (!isLive(event.getPlayer())) event.setCancelled(true);
    }
}
