package org.qoneq.minestom.listener;

import net.minestom.server.entity.ExperienceOrb;
import net.minestom.server.entity.EquipmentSlot;
import net.minestom.server.entity.Player;
import net.minestom.server.event.GlobalEventHandler;
import net.minestom.server.event.item.PickupExperienceEvent;
import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.ThreadLocalRandom;

public class MendingListener {
	public static class RepairResult {
		private final net.minestom.server.item.ItemStack stack;
		private final int remainingExperience;
		private final int repairedDamage;
		public RepairResult(net.minestom.server.item.ItemStack stack, int remainingExperience, int repairedDamage) {
			this.stack = stack;
			this.remainingExperience = remainingExperience;
			this.repairedDamage = repairedDamage;
		}
		public net.minestom.server.item.ItemStack stack() { return stack; }
		public int remainingExperience() { return remainingExperience; }
		public int repairedDamage() { return repairedDamage; }
	}
	public static RepairResult repairWithExperience(net.minestom.server.item.ItemStack item, int exp) {
		int currentDamage = item.get(net.minestom.server.component.DataComponents.DAMAGE, 0);
		int repairAmount = Math.min(currentDamage, exp * 2);
		int remainingDamage = currentDamage - repairAmount;
		net.minestom.server.item.ItemStack newStack = item.with(net.minestom.server.component.DataComponents.DAMAGE, remainingDamage);
		int remainingExp = exp - (repairAmount / 2);
		return new RepairResult(newStack, remainingExp, repairAmount);
	}
	public static boolean canBeMended(net.minestom.server.item.ItemStack item) {
		net.minestom.server.item.component.EnchantmentList enchantments = item.get(net.minestom.server.component.DataComponents.ENCHANTMENTS);
		int mendingLevel = enchantments != null ? enchantments.level(net.minestom.server.item.enchant.Enchantment.MENDING) : 0;
		return item.get(net.minestom.server.component.DataComponents.DAMAGE, 0) > 0 && mendingLevel > 0;
	}
	public static float getExperienceBottleThrowPitch(java.util.Random r) {
		return 0.4f / (r.nextFloat() * 0.4f + 0.8f);
	}
    public static void register(GlobalEventHandler eventHandler) {
		eventHandler.addListener(PickupExperienceEvent.class, event -> {
			Player player = event.getPlayer();
			int remaining = event.getExperienceCount();
			while (remaining > 0) {
				List<EquipmentSlot> candidates = damagedMendingSlots(player);
				if (candidates.isEmpty()) break;
				EquipmentSlot slot = candidates.get(ThreadLocalRandom.current().nextInt(candidates.size()));
				RepairResult result = repairWithExperience(player.getEquipment(slot), remaining);
				player.setEquipment(slot, result.stack());
				if (result.remainingExperience() == remaining) {
					// One point can repair one durability without consuming the point.
					// Re-run only if this item still needs repair; otherwise another item may use it.
					if (canBeMended(result.stack())) continue;
				}
				remaining = result.remainingExperience();
			}
			if (remaining > 0) giveExperiencePoints(player, remaining);
			// Minestom currently removes the orb but does not apply the value
			// after this event, so the listener performs the vanilla award.
			event.setExperienceCount((short) 0);
		});
    }

	private static void giveExperiencePoints(Player player, int amount) {
		int level = player.getLevel();
		int progressPoints = Math.round(player.getExp() * experienceNeededForNextLevel(level));
		int total = totalExperienceAtLevel(level) + progressPoints + amount;
		int newLevel = 0;
		while (total >= totalExperienceAtLevel(newLevel + 1)) newLevel++;
		int intoLevel = total - totalExperienceAtLevel(newLevel);
		int needed = experienceNeededForNextLevel(newLevel);
		player.setLevel(newLevel);
		player.setExp(needed == 0 ? 0.0f : Math.clamp(intoLevel / (float) needed, 0.0f, 1.0f));
	}

	private static int experienceNeededForNextLevel(int level) {
		if (level >= 30) return 9 * level - 158;
		if (level >= 15) return 5 * level - 38;
		return 2 * level + 7;
	}

	private static int totalExperienceAtLevel(int level) {
		if (level >= 32) return (int) Math.floor(4.5 * level * level - 162.5 * level + 2220);
		if (level >= 17) return (int) Math.floor(2.5 * level * level - 40.5 * level + 360);
		return level * level + 6 * level;
	}

	private static List<EquipmentSlot> damagedMendingSlots(Player player) {
		List<EquipmentSlot> slots = new ArrayList<>(6);
		for (EquipmentSlot slot : EquipmentSlot.values()) {
			if (slot == EquipmentSlot.BODY || slot == EquipmentSlot.SADDLE) continue;
			if (canBeMended(player.getEquipment(slot))) slots.add(slot);
		}
		return slots;
	}
}
