package kr.meteus.lobby;

import io.papermc.paper.event.player.PlayerPickItemEvent;
import java.time.Duration;
import java.util.Map;
import java.util.Set;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import kr.meteus.common.data.PlayerSettings;
import kr.meteus.common.rank.Rank;
import kr.meteus.common.text.Messages;
import kr.meteus.core.profile.Profile;
import kr.meteus.core.profile.ProfileChangeEvent;
import net.kyori.adventure.sound.Sound;
import net.kyori.adventure.title.Title;
import org.bukkit.Bukkit;
import org.bukkit.Color;
import org.bukkit.FireworkEffect;
import org.bukkit.GameMode;
import org.bukkit.Material;
import org.bukkit.NamespacedKey;
import org.bukkit.block.Block;
import org.bukkit.entity.Firework;
import org.bukkit.entity.Player;
import org.bukkit.event.EventHandler;
import org.bukkit.event.EventPriority;
import org.bukkit.event.Listener;
import org.bukkit.event.block.Action;
import org.bukkit.event.block.BlockBreakEvent;
import org.bukkit.event.block.BlockBurnEvent;
import org.bukkit.event.block.BlockFadeEvent;
import org.bukkit.event.block.BlockPlaceEvent;
import org.bukkit.event.block.BlockSpreadEvent;
import org.bukkit.event.block.LeavesDecayEvent;
import org.bukkit.event.entity.CreatureSpawnEvent;
import org.bukkit.event.entity.EntityDamageEvent;
import org.bukkit.event.entity.EntityPickupItemEvent;
import org.bukkit.event.entity.FoodLevelChangeEvent;
import org.bukkit.event.entity.PlayerDeathEvent;
import org.bukkit.event.hanging.HangingBreakEvent;
import org.bukkit.event.inventory.InventoryClickEvent;
import org.bukkit.event.inventory.InventoryDragEvent;
import org.bukkit.event.player.PlayerArmorStandManipulateEvent;
import org.bukkit.event.player.PlayerDropItemEvent;
import org.bukkit.event.player.PlayerInteractEntityEvent;
import org.bukkit.event.player.PlayerInteractEvent;
import org.bukkit.event.player.PlayerMoveEvent;
import org.bukkit.event.player.PlayerQuitEvent;
import org.bukkit.event.player.PlayerSwapHandItemsEvent;
import org.bukkit.event.player.PlayerToggleFlightEvent;
import org.bukkit.event.weather.WeatherChangeEvent;
import org.bukkit.inventory.ItemStack;
import org.bukkit.persistence.PersistentDataType;
import org.bukkit.util.Vector;

/** DeluxeHub behaviour of the original pack, on the lobby world. */
final class LobbyListener implements Listener {
    private static final int SLOT_MENU = 0;
    private static final int SLOT_GAMES = 4;
    private static final int SLOT_HIDER = 8;

    private final MeteusLobby lobby;
    private final NamespacedKey itemKey;
    private final Map<UUID, Long> jumpCooldown = new ConcurrentHashMap<>();
    private final Map<UUID, Long> hiderCooldown = new ConcurrentHashMap<>();
    private final Set<UUID> hiding = ConcurrentHashMap.newKeySet();

    LobbyListener(MeteusLobby lobby) {
        this.lobby = lobby;
        this.itemKey = new NamespacedKey(lobby, "item");
    }

    // ---- join ------------------------------------------------------------------------------------

    @EventHandler
    public void onProfile(ProfileChangeEvent event) {
        Player player = event.player();
        Profile profile = event.profile();
        if (event.join()) {
            welcome(player, profile);
        }
        if (!lobby.core().parkours().active(player)) {
            applyFlight(player, profile);
            giveHotbar(player);
        }
        if (profile.settings().flag(PlayerSettings.Key.HIDE_PLAYERS)) hiding.add(player.getUniqueId());
        else hiding.remove(player.getUniqueId());
        refreshVisibility(player);
    }

    private void welcome(Player player, Profile profile) {
        player.teleport(lobby.spawn());
        player.setGameMode(GameMode.ADVENTURE);
        player.getInventory().clear();
        player.setHealth(player.getAttribute(org.bukkit.attribute.Attribute.MAX_HEALTH).getValue());
        player.setFoodLevel(20);
        player.setSaturation(20f);
        player.setFireTicks(0);
        player.getActivePotionEffects().forEach(e -> player.removePotionEffect(e.getType()));
        player.sendMessage(lobby.msg("join.welcome", Messages.arg("player", player.getName())));
        player.showTitle(Title.title(lobby.msg("join.title"), lobby.msg("join.subtitle", Messages.arg("player", player.getName())),
            Title.Times.times(Duration.ofMillis(500), Duration.ofSeconds(2), Duration.ofMillis(500))));
        player.playSound(Sound.sound(org.bukkit.Sound.ENTITY_PLAYER_LEVELUP, Sound.Source.PLAYER, 1f, 1f));
        boolean firstJoin = profile.record().firstSeen().isAfter(java.time.Instant.now().minusSeconds(30));
        if (firstJoin && lobby.config().firstJoinFirework()) firework(player);
        // Ranked players are announced in the lobby (everyone was, in DeluxeHub; with a lobby of 120 it is noise).
        Rank rank = profile.rank();
        if (rank.isAtLeast(Rank.VIP)) {
            Bukkit.getServer().sendMessage(lobby.msg("join.announce", Messages.styled("prefix", rank.prefix()),
                Messages.color("namecolor", rank.nameColor()), Messages.arg("player", profile.displayName())));
        }
    }

    private void firework(Player player) {
        player.getWorld().spawn(player.getLocation(), Firework.class, fw -> {
            var meta = fw.getFireworkMeta();
            meta.addEffect(FireworkEffect.builder().with(FireworkEffect.Type.BALL_LARGE).flicker(true).trail(true)
                .withColor(Color.AQUA, Color.RED, Color.TEAL, Color.WHITE).build());
            meta.setPower(1);
            fw.setFireworkMeta(meta);
        });
    }

    void giveHotbar(Player player) {
        var inv = player.getInventory();
        inv.setItem(SLOT_MENU, item(Material.BOOK, "menu", "item.menu", "item.menu.lore"));
        inv.setItem(SLOT_GAMES, item(Material.NETHER_STAR, "games", "item.games", "item.games.lore"));
        boolean hidden = hiding.contains(player.getUniqueId());
        inv.setItem(SLOT_HIDER, item(hidden ? Material.GRAY_DYE : Material.LIME_DYE, "hider",
            hidden ? "item.hider.hidden" : "item.hider.shown", hidden ? "item.hider.hidden.lore" : "item.hider.shown.lore"));
    }

    private ItemStack item(Material material, String id, String nameKey, String loreKey) {
        ItemStack stack = new ItemStack(material);
        stack.editMeta(meta -> {
            meta.itemName(lobby.msg(nameKey));
            meta.lore(java.util.List.of(lobby.msg(loreKey)));
            meta.getPersistentDataContainer().set(itemKey, PersistentDataType.STRING, id);
        });
        return stack;
    }

    private String itemId(ItemStack stack) {
        if (stack == null || stack.isEmpty()) return null;
        return stack.getPersistentDataContainer().get(itemKey, PersistentDataType.STRING);
    }

    void applyFlight(Player player, Profile profile) {
        if (lobby.core().parkours().active(player)) return;
        boolean fly = profile.rank().canFly() && profile.settings().flag(PlayerSettings.Key.LOBBY_FLY);
        // Everyone may double-jump: flight is allowed, and the toggle turns into a jump unless they may fly.
        player.setAllowFlight(true);
        if (!fly && player.isFlying()) player.setFlying(false);
    }

    // ---- hotbar --------------------------------------------------------------------------------

    @EventHandler(priority = EventPriority.HIGH)
    public void onUse(PlayerInteractEvent event) {
        Player player = event.getPlayer();
        if (event.getAction() == Action.PHYSICAL) {
            launchpad(player, event.getClickedBlock());
            event.setCancelled(true); // no plate clicking sounds or trampling
            return;
        }
        if (event.getAction() == Action.RIGHT_CLICK_BLOCK || event.getAction() == Action.LEFT_CLICK_BLOCK) {
            event.setUseInteractedBlock(org.bukkit.event.Event.Result.DENY); // no chests, doors, buttons
        }
        if (event.getAction() != Action.RIGHT_CLICK_AIR && event.getAction() != Action.RIGHT_CLICK_BLOCK) return;
        String id = itemId(event.getItem());
        if (id == null) return;
        event.setCancelled(true);
        switch (id) {
            case "menu" -> lobby.menus().main(player);
            case "games" -> lobby.menus().games(player);
            case "hider" -> toggleHider(player);
            default -> { }
        }
    }

    private void toggleHider(Player player) {
        long now = System.currentTimeMillis();
        Long last = hiderCooldown.get(player.getUniqueId());
        int cooldown = lobby.config().hiderCooldownSeconds();
        if (last != null && now - last < cooldown * 1000L) {
            player.sendMessage(lobby.core().text().get("common.cooldown",
                Messages.arg("seconds", (cooldown * 1000L - (now - last) + 999) / 1000)));
            return;
        }
        hiderCooldown.put(player.getUniqueId(), now);
        boolean hide = hiding.add(player.getUniqueId());
        if (!hide) hiding.remove(player.getUniqueId());
        refreshVisibility(player);
        giveHotbar(player);
        player.sendMessage(lobby.msg(hide ? "hider.hidden" : "hider.shown"));
        // Remembered across lobbies and visits.
        lobby.core().profiles().find(player.getUniqueId()).ifPresent(profile -> {
            var settings = profile.settings().with(PlayerSettings.Key.HIDE_PLAYERS, hide);
            profile.settings(settings);
            lobby.core().players().saveSettings(player.getUniqueId(), settings);
        });
    }

    /** Applies hiding both ways: what this player sees, and whether hiders see this player. */
    private void refreshVisibility(Player player) {
        boolean hides = hiding.contains(player.getUniqueId());
        for (Player other : Bukkit.getOnlinePlayers()) {
            if (other == player) continue;
            if (hides && !isStaff(other)) player.hidePlayer(lobby, other);
            else player.showPlayer(lobby, other);
            if (hiding.contains(other.getUniqueId()) && !isStaff(player)) other.hidePlayer(lobby, player);
            else other.showPlayer(lobby, player);
        }
    }

    private boolean isStaff(Player player) {
        return lobby.core().profiles().find(player.getUniqueId()).map(p -> p.rank().isStaff()).orElse(false);
    }

    @EventHandler
    public void onClick(InventoryClickEvent event) {
        if (event.getWhoClicked().getGameMode() != GameMode.CREATIVE) event.setCancelled(true);
    }

    @EventHandler
    public void onDrag(InventoryDragEvent event) {
        if (event.getWhoClicked().getGameMode() != GameMode.CREATIVE) event.setCancelled(true);
    }

    @EventHandler
    public void onDrop(PlayerDropItemEvent event) {
        event.setCancelled(true);
    }

    @EventHandler
    public void onSwap(PlayerSwapHandItemsEvent event) {
        event.setCancelled(true);
    }

    @EventHandler
    public void onPick(PlayerPickItemEvent event) {
        if (event.getPlayer().getGameMode() != GameMode.CREATIVE) event.setCancelled(true);
    }

    // ---- movement ----------------------------------------------------------------------------------

    /**
     * Stays on the physical interact: a pad is a pressure plate whose own pressed state (one event
     * per press cycle, shared by everyone standing on it) is part of the trigger, so a per-move
     * block check would fire repeatedly instead of once. The void floor moved to
     * {@code MeteusEngineBukkit.registerMovementRules}, which checks the move packet directly.
     */
    private void launchpad(Player player, Block plate) {
        LobbyConfig.Launchpad pad = lobby.config().launchpad();
        if (plate == null || plate.getType() != Material.valueOf(pad.top())) return;
        if (plate.getRelative(0, -1, 0).getType() != Material.valueOf(pad.bottom())) return;
        lobby.core().anticheat().exemptForTicks(player, 60);
        Vector velocity = player.getLocation().getDirection().multiply(pad.power()).setY(pad.powerY());
        player.setVelocity(velocity);
        player.playSound(Sound.sound(org.bukkit.Sound.ENTITY_BAT_TAKEOFF, Sound.Source.PLAYER, 1f, 1f));
    }

    @EventHandler(priority = EventPriority.HIGH)
    public void onToggleFlight(PlayerToggleFlightEvent event) {
        Player player = event.getPlayer();
        if (player.getGameMode() == GameMode.CREATIVE || player.getGameMode() == GameMode.SPECTATOR) return;
        if (lobby.core().parkours().active(player)) return; // the parkour handles (and fails) flying
        Profile profile = lobby.core().profiles().find(player.getUniqueId()).orElse(null);
        if (profile == null) return;
        if (profile.rank().canFly() && profile.settings().flag(PlayerSettings.Key.LOBBY_FLY)) return; // real flight
        event.setCancelled(true);
        player.setFlying(false);
        player.setAllowFlight(false);
        if (!event.isFlying()) return;
        long now = System.currentTimeMillis();
        LobbyConfig.DoubleJump jump = lobby.config().doubleJump();
        Long last = jumpCooldown.get(player.getUniqueId());
        if (last != null && now - last < jump.cooldownSeconds() * 1000L) return;
        jumpCooldown.put(player.getUniqueId(), now);
        lobby.core().anticheat().exemptForTicks(player, 60);
        player.setVelocity(player.getLocation().getDirection().multiply(jump.power()).setY(jump.powerY()));
        player.playSound(Sound.sound(org.bukkit.Sound.ENTITY_BAT_TAKEOFF, Sound.Source.PLAYER, 1f, 1f));
    }

    @EventHandler(priority = EventPriority.MONITOR, ignoreCancelled = true)
    public void onMove(PlayerMoveEvent event) {
        if (!event.hasChangedBlock()) return;
        Player player = event.getPlayer();
        if (player.getGameMode() == GameMode.CREATIVE || player.getGameMode() == GameMode.SPECTATOR) return;
        if (lobby.core().parkours().active(player)) return;
        if (player.isOnGround() && !player.getAllowFlight()) {
            player.setAllowFlight(true);
        }
    }

    // ---- protection (DeluxeHub world_settings) -----------------------------------------------------

    @EventHandler
    public void onDamage(EntityDamageEvent event) {
        if (!(event.getEntity() instanceof Player player)) return;
        event.setCancelled(true);
        if (event.getCause() == EntityDamageEvent.DamageCause.VOID) player.teleport(lobby.spawn());
    }

    @EventHandler
    public void onHunger(FoodLevelChangeEvent event) {
        event.setCancelled(true);
    }

    @EventHandler
    public void onDeath(PlayerDeathEvent event) {
        event.deathMessage(null);
    }

    @EventHandler
    public void onBreak(BlockBreakEvent event) {
        if (event.getPlayer().getGameMode() != GameMode.CREATIVE) event.setCancelled(true);
    }

    @EventHandler
    public void onPlace(BlockPlaceEvent event) {
        if (event.getPlayer().getGameMode() != GameMode.CREATIVE) event.setCancelled(true);
    }

    @EventHandler
    public void onEntityInteract(PlayerInteractEntityEvent event) {
        if (event.getPlayer().getGameMode() != GameMode.CREATIVE) event.setCancelled(true);
    }

    @EventHandler
    public void onArmorStand(PlayerArmorStandManipulateEvent event) {
        event.setCancelled(true);
    }

    @EventHandler
    public void onHanging(HangingBreakEvent event) {
        event.setCancelled(true);
    }

    @EventHandler
    public void onPickup(EntityPickupItemEvent event) {
        event.setCancelled(true);
    }

    @EventHandler
    public void onSpawn(CreatureSpawnEvent event) {
        if (event.getSpawnReason() == CreatureSpawnEvent.SpawnReason.NATURAL) event.setCancelled(true);
    }

    @EventHandler
    public void onWeather(WeatherChangeEvent event) {
        if (event.toWeatherState()) event.setCancelled(true);
    }

    @EventHandler
    public void onBurn(BlockBurnEvent event) {
        event.setCancelled(true);
    }

    @EventHandler
    public void onSpread(BlockSpreadEvent event) {
        event.setCancelled(true);
    }

    @EventHandler
    public void onFade(BlockFadeEvent event) {
        event.setCancelled(true);
    }

    @EventHandler
    public void onLeaves(LeavesDecayEvent event) {
        event.setCancelled(true);
    }

    @EventHandler
    public void onQuit(PlayerQuitEvent event) {
        UUID uuid = event.getPlayer().getUniqueId();
        jumpCooldown.remove(uuid);
        hiderCooldown.remove(uuid);
        hiding.remove(uuid);
    }
}
