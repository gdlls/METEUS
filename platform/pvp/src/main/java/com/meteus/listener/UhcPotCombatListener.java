package com.meteus.listener;

import com.meteus.combat.CombatTagService;
import com.meteus.data.PlayerDataService;
import com.meteus.data.PlayerStats;
import com.meteus.pot.POTService;
import com.meteus.uhc.UHCService;
import com.meteus.util.Messages;
import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import org.bukkit.Bukkit;
import org.bukkit.Material;
import org.bukkit.Sound;
import org.bukkit.entity.Player;
import org.bukkit.entity.Projectile;
import org.bukkit.event.EventHandler;
import org.bukkit.event.EventPriority;
import org.bukkit.event.Listener;
import org.bukkit.event.block.Action;
import org.bukkit.event.entity.EntityDamageByEntityEvent;
import org.bukkit.event.entity.PlayerDeathEvent;
import org.bukkit.event.player.PlayerCommandPreprocessEvent;
import org.bukkit.event.player.PlayerInteractEvent;
import org.bukkit.event.player.PlayerQuitEvent;
import org.bukkit.inventory.EquipmentSlot;
import org.bukkit.inventory.ItemStack;
import org.bukkit.potion.PotionEffect;
import org.bukkit.potion.PotionEffectType;

import java.util.Locale;

public final class UhcPotCombatListener implements Listener {

    private final UHCService uhcService;
    private final POTService potService;
    private final CombatTagService combatTagService;
    private final PlayerDataService dataService;

    public UhcPotCombatListener(UHCService uhcService, POTService potService,
                                CombatTagService combatTagService, PlayerDataService dataService) {
        this.uhcService = uhcService;
        this.potService = potService;
        this.combatTagService = combatTagService;
        this.dataService = dataService;
    }

    private boolean isUhcOrPot(Player player) {
        if (player == null) return false;
        return uhcService.isUhcWorld(player.getWorld()) || potService.isPotWorld(player.getWorld());
    }

    @EventHandler(priority = EventPriority.MONITOR, ignoreCancelled = true)
    public void onDamage(EntityDamageByEntityEvent event) {
        if (!(event.getEntity() instanceof Player victim)) return;
        if (!isUhcOrPot(victim)) return;

        Player attacker = null;
        if (event.getDamager() instanceof Player p) {
            attacker = p;
        } else if (event.getDamager() instanceof Projectile proj && proj.getShooter() instanceof Player p) {
            attacker = p;
        }

        if (attacker != null && !attacker.equals(victim)) {
            combatTagService.tag(victim, attacker);
        }
    }

    @EventHandler(priority = EventPriority.HIGH)
    public void onDeath(PlayerDeathEvent event) {
        Player victim = event.getPlayer();
        if (!isUhcOrPot(victim)) return;

        // 게임룰이 아직 반영되기 전이거나 루트 테이블이 아이템을 넣어도
        // 잡은 사람이 상대 킷을 통째로 줍지 못하게 드랍 목록을 비운다.
        event.getDrops().clear();
        event.setDroppedExp(0);
        event.setKeepInventory(true);

        combatTagService.clear(victim);

        Player killer = victim.getKiller();
        if (killer != null && !killer.equals(victim)) {
            if (dataService != null) {
                PlayerStats kStats = dataService.get(killer.getUniqueId());
                if (kStats != null) kStats.addKill();

                PlayerStats vStats = dataService.get(victim.getUniqueId());
                if (vStats != null) vStats.addDeath();

                var wp = com.meteus.MeteusPlugin.getInstance();
                if (wp != null && wp.database() != null) {
                    wp.database().recordKillAsync(killer.getUniqueId(), killer.getName(), victim.getUniqueId(), kStats != null ? kStats.getCurrentKillstreak() : 1);
                }
            }
            killer.sendMessage(Component.text("⚔ " + victim.getName() + "님을 처치하였습니다! (+1 Kill)", NamedTextColor.GREEN));
            killer.playSound(killer.getLocation(), Sound.ENTITY_PLAYER_LEVELUP, 1f, 1.8f);
            resetKitOnKill(killer);
            // 바닐라 사망 메시지 대신 킬로그(죽은 사람 빨강 · 잡은 사람 초록)로 통일한다.
            event.deathMessage(null);
            Bukkit.broadcast(Messages.killLog(victim.getName(), killer.getName()));
        } else {
            event.deathMessage(null);
            Bukkit.broadcast(Messages.deathLog(victim.getName(), null));
        }
    }

    /** POT·난투장에서 한 명을 잡으면 그 월드의 킷을 다시 지급해 소모품을 채운다. */
    private void resetKitOnKill(Player killer) {
        if (killer == null || !killer.isOnline() || killer.isDead()) return;
        if (potService.isPotWorld(killer.getWorld())) {
            potService.giveDpotKit(killer);
        } else if (uhcService.isUhcWorld(killer.getWorld())) {
            uhcService.giveUhcKit(killer);
        }
    }

    @EventHandler(priority = EventPriority.LOWEST)
    public void onQuit(PlayerQuitEvent event) {
        Player player = event.getPlayer();
        if (isUhcOrPot(player) && combatTagService.isInCombat(player)) {
            combatTagService.handleQuitInCombat(player);
        }
    }

    /**
     * 골든 헤드는 들고 있는 월드에서 섭취된다. 설치만 막고, 효과는 월드와 무관하게 적용한다.
     */
    @EventHandler(priority = EventPriority.LOW)
    public void onGoldenHeadInteract(PlayerInteractEvent event) {
        if (event.getAction() != Action.RIGHT_CLICK_AIR
                && event.getAction() != Action.RIGHT_CLICK_BLOCK) return;
        if (event.getHand() == null) return;

        Player player = event.getPlayer();
        ItemStack item = event.getItem();
        if (!com.meteus.util.Players.isGoldenHead(item)) return;

        // 플레이어 머리는 음식이 아니므로 설치만 막고 아래에서 직접 섭취 처리한다.
        event.setCancelled(true);
        if (player.getGameMode() == org.bukkit.GameMode.SPECTATOR) return;
        if (player.getHealth() <= 0.0) return;

        if (player.hasCooldown(Material.PLAYER_HEAD)) {
            int remaining = player.getCooldown(Material.PLAYER_HEAD);
            player.sendActionBar(com.meteus.util.Text.mini(
                    "<red>골든 헤드 재사용 대기 중: " + String.format(Locale.ROOT, "%.1f", remaining / 20.0) + "초</red>"));
            player.playSound(player.getLocation(), Sound.BLOCK_NOTE_BLOCK_BASS, 0.8f, 1f);
            return;
        }

        EquipmentSlot hand = event.getHand();
        if (item.getAmount() <= 1) {
            player.getInventory().setItem(hand, null);
        } else {
            item.setAmount(item.getAmount() - 1);
            player.getInventory().setItem(hand, item);
        }

        player.setCooldown(Material.PLAYER_HEAD, 200);
        player.addPotionEffect(new PotionEffect(PotionEffectType.REGENERATION, 5 * 20, 1, false, true, true));
        player.addPotionEffect(new PotionEffect(PotionEffectType.ABSORPTION, 120 * 20, 0, false, true, true));
        player.playSound(player.getLocation(), Sound.ENTITY_PLAYER_BURP, 1f, 1.2f);
        player.playSound(player.getLocation(), Sound.ITEM_TOTEM_USE, 0.35f, 1.8f);
        player.sendActionBar(com.meteus.util.Text.mini(
                "<gold><bold>골든 헤드</bold>를 섭취했습니다! <gray>(재생 II 5초, 흡수 I 2분)</gray></gold>"));
    }

    @EventHandler(priority = EventPriority.HIGHEST, ignoreCancelled = true)
    public void onCommand(PlayerCommandPreprocessEvent event) {
        Player player = event.getPlayer();
        if (!isUhcOrPot(player)) return;

        if (combatTagService.isInCombat(player)) {
            String msg = event.getMessage().toLowerCase(Locale.ROOT);
            if (msg.startsWith("/lobby") || msg.startsWith("/hub") || msg.startsWith("/spawn")
                    || msg.startsWith("/uhc") || msg.startsWith("/pot") || msg.startsWith("/ranked")
                    || msg.startsWith("/warp") || msg.startsWith("/leave")
                    || msg.equals("/l") || msg.startsWith("/l ")
                    || msg.startsWith("/ffa") || msg.startsWith("/로비")
                    || msg.startsWith("/난투장") || msg.startsWith("/난투")
                    || msg.startsWith("/연습장") || msg.startsWith("/연습")
                    || msg.startsWith("/랭크전") || msg.startsWith("/랭크")) {
                event.setCancelled(true);
                double rem = combatTagService.getRemainingSeconds(player);
                player.sendMessage(Component.text(String.format("§c전투 중에는 이동 명령어를 사용할 수 없습니다! (남은 시간: %.1f초)", rem), NamedTextColor.RED));
                player.playSound(player.getLocation(), Sound.ENTITY_VILLAGER_NO, 1f, 1f);
            }
        }
    }
}
