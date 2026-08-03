package org.qoneq.minestom.listener;

import net.minestom.server.ServerFlag;
import net.minestom.server.coordinate.Point;
import net.minestom.server.coordinate.Vec;
import net.minestom.server.entity.GameMode;
import net.minestom.server.entity.ItemEntity;
import net.minestom.server.entity.Player;
import net.minestom.server.event.Event;
import net.minestom.server.event.EventNode;
import net.minestom.server.event.item.PickupItemEvent;
import net.minestom.server.event.player.PlayerBlockBreakEvent;
import net.minestom.server.instance.Instance;
import net.minestom.server.instance.block.Block;
import net.minestom.server.item.ItemStack;
import net.minestom.server.item.Material;
import net.minestom.server.tag.Tag;
import net.minestom.server.utils.time.TimeUnit;

import java.util.Random;
import java.util.concurrent.ThreadLocalRandom;

/**
 * Vanilla 1.21.11 block mining drops for buildable arenas (user decision 2026-07-02: vanilla
 * drops in can_build instances; user decision 2026-07-06: explosion block drops are vanilla too —
 * see VanillaExplosionSupplier.computeExplosionBlockDrop).
 * <p>
 * Loot follows the official datapack loot tables (data/minecraft/loot_table/blocks) for every
 * block reachable in the can_build arenas — kit-placed blocks (cobblestone, obsidian, oak planks,
 * glowstone, respawn anchor, cobweb) plus the arena terrain (grass block, lime/green terracotta,
 * dirt, stone). Silk touch and shears are unobtainable in every kit, so those loot branches are
 * intentionally not modeled.
 * <p>
 * Also installs the item pickup handler (vanilla ItemEntity.playerTouch -> Inventory.add):
 * Minestom fires {@link PickupItemEvent} but inserts nothing itself.
 */
public final class BlockDropListener {
    private static final Tag<Boolean> CAN_BUILD_TAG = Tag.Boolean("can_build");

    private BlockDropListener() {
    }

    public static void register(EventNode<Event> node, org.qoneq.minestom.game.GameManager gameManager) {
        node.addListener(PlayerBlockBreakEvent.class, event -> {
            if (event.isCancelled()) return;
            Player player = event.getPlayer();
            // vanilla: creative mode breaks drop nothing
            if (player.getGameMode() == GameMode.CREATIVE) return;

            Instance instance = event.getInstance();
            if (instance == null) return;
            Boolean canBuild = instance.getTag(CAN_BUILD_TAG);
            if (canBuild == null || !canBuild) return;

            ItemStack held = player.getItemInMainHand();
            ItemStack damaged = damageMiningTool(held, ThreadLocalRandom.current());
            if (damaged != held) {
                player.setItemInMainHand(damaged);
                if (!held.isAir() && damaged.isAir()) player.triggerStatus((byte) 47);
            }

            ItemStack drop = computeVanillaBlockDrop(event.getBlock(), held,
                    ThreadLocalRandom.current());
            if (drop.isAir()) return;

            spawnBlockDrop(player, instance, event.getBlockPosition(), drop, ThreadLocalRandom.current());
        });

        node.addListener(PickupItemEvent.class, event -> {
            if (!(event.getLivingEntity() instanceof Player player)
                    || (gameManager != null && gameManager.isWaitingInFFA(player))
                    || !org.qoneq.minestom.util.CombatEntityOwnership.canCollect(event.getItemEntity(), player)
                    || player.isDead()
                    || player.getGameMode() == GameMode.SPECTATOR
                    || !player.getInventory().addItemStack(event.getItemStack())) {
                event.setCancelled(true);
            }
        });
    }

    /**
     * vanilla Block.popResource(): the item entity spawns inside the broken block at
     * pos + 0.25 + rand*0.5 per axis, with the ItemEntity's random spread motion
     * (rand*0.2 - 0.1 horizontally, 0.2 up) and the default 10-tick pickup delay.
     */
    public static void spawnBlockDrop(Instance instance, Point blockPosition, ItemStack drop, Random random) {
        spawnBlockDrop(null, instance, blockPosition, drop, random);
    }

    public static void spawnBlockDrop(Player player, Instance instance, Point blockPosition, ItemStack drop, Random random) {
        ItemEntity item = new org.qoneq.minestom.util.VanillaItemEntity(drop);
        if (player != null) {
            org.qoneq.minestom.util.CombatEntityOwnership.mark(item, player);
        }
        item.setPickupDelay(10, TimeUnit.SERVER_TICK);
        double x = blockPosition.blockX() + 0.25 + random.nextDouble() * 0.5;
        double y = blockPosition.blockY() + 0.25 + random.nextDouble() * 0.5;
        double z = blockPosition.blockZ() + 0.25 + random.nextDouble() * 0.5;
        item.setInstance(instance, new Vec(x, y, z));
        item.setVelocity(new Vec(
                (random.nextDouble() * 0.2 - 0.1) * ServerFlag.SERVER_TICKS_PER_SECOND,
                0.2 * ServerFlag.SERVER_TICKS_PER_SECOND,
                (random.nextDouble() * 0.2 - 0.1) * ServerFlag.SERVER_TICKS_PER_SECOND));
    }

    /**
     * Vanilla loot for the can_build arena block set. Returns AIR when the block drops nothing
     * (wrong tool for a requires-tool block, or a block outside the arena set).
     */
    public static ItemStack computeVanillaBlockDrop(Block block, ItemStack tool, Random random) {
        // No tool requirement group
        if (block.compare(Block.GRASS_BLOCK)) return ItemStack.of(Material.DIRT);
        if (block.compare(Block.DIRT)) return ItemStack.of(Material.DIRT);
        if (block.compare(Block.OAK_PLANKS)) return ItemStack.of(Material.OAK_PLANKS);
        // cobweb.json: shears/silk touch -> cobweb (unobtainable in kits), otherwise string
        if (block.compare(Block.COBWEB)) return ItemStack.of(Material.STRING);
        // glowstone.json: uniform(2,4) dust + fortune uniform_bonus_count (+= rand(0..lv)),
        // then limit_count clamp to 1..4 — no tool requirement
        if (block.compare(Block.GLOWSTONE)) {
            int fortune = getEnchantmentLevel(tool, net.minestom.server.item.enchant.Enchantment.FORTUNE);
            return ItemStack.of(Material.GLOWSTONE_DUST, glowstoneDustCount(fortune, random));
        }

        // Pickaxe-required group (block settings requiresCorrectToolForDrops)
        if (block.compare(Block.STONE)) return isPickaxe(tool) ? ItemStack.of(Material.COBBLESTONE) : ItemStack.AIR;
        if (block.compare(Block.COBBLESTONE)) return isPickaxe(tool) ? ItemStack.of(Material.COBBLESTONE) : ItemStack.AIR;
        if (block.compare(Block.LIME_TERRACOTTA)) return isPickaxe(tool) ? ItemStack.of(Material.LIME_TERRACOTTA) : ItemStack.AIR;
        if (block.compare(Block.GREEN_TERRACOTTA)) return isPickaxe(tool) ? ItemStack.of(Material.GREEN_TERRACOTTA) : ItemStack.AIR;

        // Diamond-tier pickaxe group (obsidian/respawn anchor: needs_diamond_tool)
        if (block.compare(Block.OBSIDIAN)) return isDiamondTierPickaxe(tool) ? ItemStack.of(Material.OBSIDIAN) : ItemStack.AIR;
        if (block.compare(Block.RESPAWN_ANCHOR)) return isDiamondTierPickaxe(tool) ? ItemStack.of(Material.RESPAWN_ANCHOR) : ItemStack.AIR;

        return ItemStack.AIR;
    }

    /** glowstone.json: clamp(uniform(2,4) + rand(0..fortune), 1, 4). */
    static int glowstoneDustCount(int fortuneLevel, Random random) {
        int count = 2 + random.nextInt(3);
        if (fortuneLevel > 0) count += random.nextInt(fortuneLevel + 1);
        return Math.clamp(count, 1, 4);
    }

    static boolean isPickaxe(ItemStack tool) {
        return tool != null && tool.material().name().toUpperCase().endsWith("_PICKAXE");
    }

    static boolean isDiamondTierPickaxe(ItemStack tool) {
        if (tool == null) return false;
        Material material = tool.material();
        return material == Material.DIAMOND_PICKAXE || material == Material.NETHERITE_PICKAXE;
    }

    /** Applies the vanilla mineBlock durability cost for every tool reachable from a kit. */
    static ItemStack damageMiningTool(ItemStack stack, Random random) {
        if (stack == null || stack.isAir() || stack.has(net.minestom.server.component.DataComponents.UNBREAKABLE)) {
            return stack;
        }
        int maxDamage = stack.get(net.minestom.server.component.DataComponents.MAX_DAMAGE, 0);
        if (maxDamage <= 0) return stack;

        String name = stack.material().name().toUpperCase(java.util.Locale.ROOT);
        int attemptedDamage;
        if (name.endsWith("_SWORD") || stack.material() == Material.MACE) attemptedDamage = 2;
        else if (name.endsWith("_PICKAXE") || name.endsWith("_AXE") || name.endsWith("_SHOVEL")
                || name.endsWith("_HOE") || stack.material() == Material.SHEARS) attemptedDamage = 1;
        else return stack;

        var enchantments = stack.get(net.minestom.server.component.DataComponents.ENCHANTMENTS);
        int unbreaking = enchantments == null ? 0
                : enchantments.level(net.minestom.server.item.enchant.Enchantment.UNBREAKING);
        int appliedDamage = 0;
        for (int i = 0; i < attemptedDamage; i++) {
            if (!io.github.togar2.pvp.feature.enchantment.VanillaEnchantmentFeature
                    .shouldUnbreakingPreventDamage(unbreaking, false, random)) {
                appliedDamage++;
            }
        }
        if (appliedDamage == 0) return stack;
        int newDamage = stack.get(net.minestom.server.component.DataComponents.DAMAGE, 0) + appliedDamage;
        return newDamage >= maxDamage ? ItemStack.AIR
                : stack.with(net.minestom.server.component.DataComponents.DAMAGE, newDamage);
    }

    private static int getEnchantmentLevel(ItemStack stack, net.minestom.server.registry.RegistryKey<net.minestom.server.item.enchant.Enchantment> enchantment) {
        if (stack == null || stack.isAir()) return 0;
        var enchantments = stack.get(net.minestom.server.component.DataComponents.ENCHANTMENTS);
        return enchantments == null ? 0 : enchantments.level(enchantment);
    }
}
