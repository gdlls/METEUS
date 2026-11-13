package com.meteus.util;

import org.bukkit.Bukkit;
import org.bukkit.attribute.Attribute;
import org.bukkit.attribute.AttributeInstance;
import org.bukkit.entity.Player;
import org.bukkit.plugin.Plugin;
import org.bukkit.potion.PotionEffect;
import org.bukkit.util.Vector;

/** Paper 전용: 모든 메서드는 메인 스레드에서 호출한다. */
public final class Players {

    private Players() {}

    public static double maxHealth(Player player) {
        AttributeInstance attr = player.getAttribute(Attribute.MAX_HEALTH);
        return attr != null ? attr.getValue() : 20.0;
    }

    public static void heal(Player player) {
        player.setHealth(maxHealth(player));
    }

    /**
     * 불사 킷은 이벤트 데미지를 0으로 둔다. Paper {@code LivingEntity.hurt}는 핸들러가 끝난 뒤
     * 그 0을 {@code lastHurt}로 저장한다. 무적 시간 안의 다음 타격은 {@code amount <= lastHurt}가
     * 거짓이라 더 강한 타로 통과하고, 땅에 있으면 수직 넉백({@code min(0.4, y/2 + strength)})이
     * 매 타 다시 들어간다. COMBO가 무적 틱을 지우고 연타로 하늘로 띄우는 것과 같은 궤적이다.
     * <p>
     * {@code lastHurt} 대입은 이벤트 이후라서 다음 틱에 0으로 남아 있을 때만 원래 데미지를 되돌린다.
     * 그 사이에 실제 피해가 기록됐으면 덮어쓰지 않는다. 복싱은 타수를 계속 세야 하므로 호출하지 않는다.
     */
    public static void keepPaperHitIFrames(Plugin plugin, Player victim, double incomingDamage) {
        if (plugin == null || victim == null || !(incomingDamage > 0.0)) return;
        Bukkit.getScheduler().runTask(plugin, () -> {
            if (!victim.isOnline()) return;
            if (victim.getLastDamage() > 0.0) return;
            victim.setLastDamage(incomingDamage);
        });
    }

    public static void reset(Player player) {
        for (PotionEffect effect : player.getActivePotionEffects()) {
            player.removePotionEffect(effect.getType());
        }
        player.setFireTicks(0);
        player.setFreezeTicks(0);
        player.setFallDistance(0f);
        player.setArrowsInBody(0);
        player.setVelocity(new Vector(0, 0, 0));
        heal(player);
        player.setAbsorptionAmount(0);
        player.setFoodLevel(20);
        player.setSaturation(0f);
        player.setExhaustion(0f);
        player.setExp(0f);
        player.setLevel(0);
        player.setMaximumNoDamageTicks(20);
        player.setNoDamageTicks(0);
        try {
            AttributeInstance attackSpeed = player.getAttribute(Attribute.ATTACK_SPEED);
            if (attackSpeed != null) attackSpeed.setBaseValue(4.0);
        } catch (Throwable ignored) {}
        player.getInventory().clear();
    }

    public static final org.bukkit.NamespacedKey GOLDEN_HEAD_KEY = new org.bukkit.NamespacedKey("meteus", "golden_head");

    public static boolean isGoldenHead(org.bukkit.inventory.ItemStack item) {
        if (item == null || item.getType() != org.bukkit.Material.PLAYER_HEAD) return false;
        if (!item.hasItemMeta()) return false;
        var meta = item.getItemMeta();
        if (meta == null) return false;
        if (meta.getPersistentDataContainer().has(GOLDEN_HEAD_KEY)) return true;
        if (meta.hasDisplayName()) {
            String name = Text.plain(meta.displayName()).toLowerCase(java.util.Locale.ROOT);
            return name.contains("골든 헤드") || name.contains("golden head");
        }
        return false;
    }
}
