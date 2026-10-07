package kr.meteus.pvp;

import java.util.ArrayList;
import java.util.EnumSet;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;
import kr.meteus.common.rank.Rank;
import org.bukkit.Material;
import org.bukkit.Registry;
import org.bukkit.enchantments.Enchantment;
import org.bukkit.inventory.ItemStack;
import org.bukkit.inventory.meta.ArmorMeta;
import org.bukkit.inventory.meta.PotionMeta;
import org.bukkit.potion.PotionType;

/**
 * Vanilla kits players build themselves: the palette they choose from (with the strongest usual
 * enchantments already on), the rules every saved or used kit must pass, and the stored form
 * (41 slots: inventory 0-35, armour 36-39 head to feet, off hand 40).
 *
 * <p>Validation rebuilds every item from scratch (material, amount, enchantments, potion type, trim,
 * name), so nothing a client sends besides those survives.</p>
 */
final class CustomKits {
    static final int SIZE = 41;
    static final int HELMET = 36, CHEST = 37, LEGS = 38, BOOTS = 39, OFF_HAND = 40;

    enum Category { COMBAT, BLOCKS, UTILITY, POTIONS }

    /** Kits a player may keep: 3, or 6 from VIP up. */
    static int limit(Rank rank) {
        return rank.isAtLeast(Rank.VIP) ? 6 : 3;
    }

    static final Map<Category, List<ItemStack>> PALETTE = new LinkedHashMap<>();
    private static final Set<Material> ALLOWED = EnumSet.noneOf(Material.class);
    private static final Set<PotionType> POTIONS = EnumSet.of(PotionType.STRONG_HEALING, PotionType.HEALING, PotionType.STRONG_HARMING,
        PotionType.STRONG_SWIFTNESS, PotionType.SWIFTNESS, PotionType.STRONG_STRENGTH, PotionType.STRENGTH, PotionType.LONG_FIRE_RESISTANCE,
        PotionType.FIRE_RESISTANCE, PotionType.REGENERATION, PotionType.STRONG_REGENERATION, PotionType.STRONG_TURTLE_MASTER,
        PotionType.LONG_SLOW_FALLING, PotionType.SLOW_FALLING, PotionType.WEAKNESS, PotionType.STRONG_POISON, PotionType.LONG_INVISIBILITY,
        PotionType.STRONG_LEAPING, PotionType.STRONG_SLOWNESS, PotionType.WIND_CHARGED, PotionType.OOZING, PotionType.INFESTED);

    /** Tool and armour tiers the material button cycles through. */
    static final List<List<Material>> TIERS = List.of(
        List.of(Material.WOODEN_SWORD, Material.STONE_SWORD, Material.IRON_SWORD, Material.GOLDEN_SWORD, Material.DIAMOND_SWORD, Material.NETHERITE_SWORD),
        List.of(Material.WOODEN_AXE, Material.STONE_AXE, Material.IRON_AXE, Material.GOLDEN_AXE, Material.DIAMOND_AXE, Material.NETHERITE_AXE),
        List.of(Material.WOODEN_PICKAXE, Material.STONE_PICKAXE, Material.IRON_PICKAXE, Material.GOLDEN_PICKAXE, Material.DIAMOND_PICKAXE, Material.NETHERITE_PICKAXE),
        List.of(Material.WOODEN_SHOVEL, Material.STONE_SHOVEL, Material.IRON_SHOVEL, Material.GOLDEN_SHOVEL, Material.DIAMOND_SHOVEL, Material.NETHERITE_SHOVEL),
        List.of(Material.LEATHER_HELMET, Material.CHAINMAIL_HELMET, Material.IRON_HELMET, Material.GOLDEN_HELMET, Material.DIAMOND_HELMET, Material.NETHERITE_HELMET, Material.TURTLE_HELMET),
        List.of(Material.LEATHER_CHESTPLATE, Material.CHAINMAIL_CHESTPLATE, Material.IRON_CHESTPLATE, Material.GOLDEN_CHESTPLATE, Material.DIAMOND_CHESTPLATE, Material.NETHERITE_CHESTPLATE, Material.ELYTRA),
        List.of(Material.LEATHER_LEGGINGS, Material.CHAINMAIL_LEGGINGS, Material.IRON_LEGGINGS, Material.GOLDEN_LEGGINGS, Material.DIAMOND_LEGGINGS, Material.NETHERITE_LEGGINGS),
        List.of(Material.LEATHER_BOOTS, Material.CHAINMAIL_BOOTS, Material.IRON_BOOTS, Material.GOLDEN_BOOTS, Material.DIAMOND_BOOTS, Material.NETHERITE_BOOTS),
        List.of(Material.SPLASH_POTION, Material.POTION, Material.LINGERING_POTION));

    static {
        Enchantment sharp = Enchantment.SHARPNESS, unb = Enchantment.UNBREAKING, mend = Enchantment.MENDING, prot = Enchantment.PROTECTION;
        PALETTE.put(Category.COMBAT, List.of(
            ench(Material.NETHERITE_SWORD, sharp, 5, Enchantment.SWEEPING_EDGE, 3, unb, 3, mend, 1),
            ench(Material.DIAMOND_SWORD, sharp, 5, Enchantment.SWEEPING_EDGE, 3, unb, 3, mend, 1),
            ench(Material.NETHERITE_AXE, sharp, 5, Enchantment.EFFICIENCY, 5, unb, 3, mend, 1),
            ench(Material.DIAMOND_AXE, sharp, 5, Enchantment.EFFICIENCY, 5, unb, 3, mend, 1),
            ench(Material.MACE, Enchantment.DENSITY, 5, Enchantment.WIND_BURST, 1, unb, 3, mend, 1),
            ench(Material.TRIDENT, Enchantment.LOYALTY, 3, Enchantment.IMPALING, 5, unb, 3, mend, 1),
            ench(Material.BOW, Enchantment.POWER, 5, Enchantment.PUNCH, 2, Enchantment.FLAME, 1, unb, 3),
            ench(Material.CROSSBOW, Enchantment.QUICK_CHARGE, 3, Enchantment.MULTISHOT, 1, unb, 3, mend, 1),
            ench(Material.SHIELD, unb, 3, mend, 1),
            stack(Material.TOTEM_OF_UNDYING, 1), stack(Material.ENDER_PEARL, 16), stack(Material.WIND_CHARGE, 64),
            stack(Material.ARROW, 64), stack(Material.SPECTRAL_ARROW, 64), ench(Material.ELYTRA, unb, 3, mend, 1), stack(Material.FIREWORK_ROCKET, 64),
            ench(Material.NETHERITE_HELMET, prot, 4, unb, 3, mend, 1), ench(Material.NETHERITE_CHESTPLATE, prot, 4, unb, 3, mend, 1),
            ench(Material.NETHERITE_LEGGINGS, prot, 4, unb, 3, mend, 1), ench(Material.NETHERITE_BOOTS, prot, 4, Enchantment.FEATHER_FALLING, 4, unb, 3, mend, 1),
            ench(Material.DIAMOND_HELMET, prot, 4, unb, 3, mend, 1), ench(Material.DIAMOND_CHESTPLATE, prot, 4, unb, 3, mend, 1),
            ench(Material.DIAMOND_LEGGINGS, prot, 4, unb, 3, mend, 1), ench(Material.DIAMOND_BOOTS, prot, 4, Enchantment.FEATHER_FALLING, 4, unb, 3, mend, 1),
            ench(Material.IRON_HELMET, prot, 4, unb, 3), ench(Material.IRON_CHESTPLATE, prot, 4, unb, 3),
            ench(Material.IRON_LEGGINGS, prot, 4, unb, 3), ench(Material.IRON_BOOTS, prot, 4, unb, 3),
            ench(Material.TURTLE_HELMET, prot, 4, unb, 3), ench(Material.IRON_SWORD, sharp, 5, unb, 3), stack(Material.SNOWBALL, 16), stack(Material.EGG, 16)));
        PALETTE.put(Category.BLOCKS, List.of(
            stack(Material.OAK_PLANKS, 64), stack(Material.COBBLESTONE, 64), stack(Material.STONE, 64), stack(Material.OBSIDIAN, 64),
            stack(Material.CRYING_OBSIDIAN, 64), stack(Material.END_CRYSTAL, 64), stack(Material.RESPAWN_ANCHOR, 64), stack(Material.GLOWSTONE, 64),
            stack(Material.COBWEB, 64), stack(Material.LADDER, 64), stack(Material.SCAFFOLDING, 64), stack(Material.SAND, 64),
            stack(Material.GRAVEL, 64), stack(Material.OAK_LOG, 64), stack(Material.GLASS, 64), stack(Material.SLIME_BLOCK, 64),
            stack(Material.HONEY_BLOCK, 64), stack(Material.TNT, 64), stack(Material.WATER_BUCKET, 1), stack(Material.LAVA_BUCKET, 1),
            stack(Material.POWDER_SNOW_BUCKET, 1), stack(Material.BUCKET, 16), stack(Material.ANVIL, 64), stack(Material.END_STONE, 64),
            stack(Material.WHITE_WOOL, 64), stack(Material.TERRACOTTA, 64), stack(Material.SOUL_SAND, 64), stack(Material.MAGMA_BLOCK, 64),
            stack(Material.OAK_SLAB, 64), stack(Material.OAK_STAIRS, 64), stack(Material.SPONGE, 64), stack(Material.CHEST, 64)));
        PALETTE.put(Category.UTILITY, List.of(
            stack(Material.GOLDEN_APPLE, 64), stack(Material.ENCHANTED_GOLDEN_APPLE, 64), stack(Material.COOKED_BEEF, 64), stack(Material.GOLDEN_CARROT, 64),
            stack(Material.BREAD, 64), stack(Material.CHORUS_FRUIT, 64), stack(Material.EXPERIENCE_BOTTLE, 64), stack(Material.MILK_BUCKET, 1),
            ench(Material.NETHERITE_PICKAXE, Enchantment.EFFICIENCY, 5, unb, 3, mend, 1), ench(Material.DIAMOND_PICKAXE, Enchantment.EFFICIENCY, 5, unb, 3, mend, 1),
            ench(Material.NETHERITE_SHOVEL, Enchantment.EFFICIENCY, 5, unb, 3, mend, 1), ench(Material.SHEARS, Enchantment.EFFICIENCY, 5, unb, 3),
            stack(Material.FLINT_AND_STEEL, 1), stack(Material.FIRE_CHARGE, 64), ench(Material.FISHING_ROD, unb, 3, mend, 1), stack(Material.SPYGLASS, 1),
            stack(Material.SHULKER_BOX, 1), stack(Material.ENDER_CHEST, 1), stack(Material.CRAFTING_TABLE, 1), stack(Material.FURNACE, 1),
            stack(Material.TORCH, 64), stack(Material.LANTERN, 64), stack(Material.LEAD, 64), stack(Material.NAME_TAG, 1)));
        List<ItemStack> potions = new ArrayList<>();
        for (PotionType type : List.of(PotionType.STRONG_HEALING, PotionType.STRONG_SWIFTNESS, PotionType.STRONG_STRENGTH, PotionType.LONG_FIRE_RESISTANCE,
                PotionType.REGENERATION, PotionType.STRONG_TURTLE_MASTER, PotionType.LONG_SLOW_FALLING, PotionType.WEAKNESS, PotionType.STRONG_POISON,
                PotionType.STRONG_HARMING, PotionType.LONG_INVISIBILITY, PotionType.STRONG_LEAPING)) {
            potions.add(potion(Material.SPLASH_POTION, type));
            potions.add(potion(Material.POTION, type));
        }
        potions.add(Kit.tipped(PotionType.LONG_SLOW_FALLING, 64));
        potions.add(Kit.tipped(PotionType.STRONG_HARMING, 64));
        PALETTE.put(Category.POTIONS, List.copyOf(potions));
        for (List<ItemStack> items : PALETTE.values()) items.forEach(i -> ALLOWED.add(i.getType()));
        TIERS.forEach(ALLOWED::addAll);
        ALLOWED.add(Material.TIPPED_ARROW);
    }

    private static ItemStack stack(Material m, int amount) {
        return new ItemStack(m, amount);
    }

    private static ItemStack ench(Material m, Object... pairs) {
        ItemStack stack = new ItemStack(m);
        for (int i = 0; i < pairs.length; i += 2) stack.addUnsafeEnchantment((Enchantment) pairs[i], (int) pairs[i + 1]);
        return stack;
    }

    private static ItemStack potion(Material m, PotionType type) {
        ItemStack stack = new ItemStack(m);
        stack.editMeta(PotionMeta.class, meta -> meta.setBasePotionType(type));
        return stack;
    }

    /** Applicable enchantments for an item, in registry order. */
    static List<Enchantment> applicable(ItemStack item) {
        List<Enchantment> list = new ArrayList<>();
        for (Enchantment e : Registry.ENCHANTMENT) {
            if (e.canEnchantItem(new ItemStack(item.getType())) && !e.isCursed()) list.add(e);
        }
        return list;
    }

    /**
     * The item rebuilt from what a kit may contain, or null when it may not be in a kit: an
     * allowed material, a legal amount, applicable non-conflicting enchantments within their
     * maximum, a standard potion, an armour trim, a plain name of at most 32 characters.
     */
    static ItemStack sanitize(ItemStack item) {
        if (item == null || item.isEmpty()) return null;
        Material type = item.getType();
        if (!ALLOWED.contains(type)) return null;
        ItemStack clean = new ItemStack(type, Math.max(1, Math.min(item.getAmount(), type.getMaxStackSize())));
        List<Enchantment> kept = new ArrayList<>();
        for (var e : item.getEnchantments().entrySet()) {
            Enchantment ench = e.getKey();
            if (!ench.canEnchantItem(new ItemStack(type)) || ench.isCursed()) continue;
            if (kept.stream().anyMatch(k -> k.conflictsWith(ench))) continue;
            clean.addUnsafeEnchantment(ench, Math.max(1, Math.min(e.getValue(), ench.getMaxLevel())));
            kept.add(ench);
        }
        if (item.getItemMeta() instanceof PotionMeta pm && pm.getBasePotionType() != null) {
            if (!POTIONS.contains(pm.getBasePotionType()) && type != Material.TIPPED_ARROW) return null;
            clean.editMeta(PotionMeta.class, m -> m.setBasePotionType(pm.getBasePotionType()));
        }
        if (item.getItemMeta() instanceof ArmorMeta am && am.hasTrim()) {
            clean.editMeta(ArmorMeta.class, m -> m.setTrim(am.getTrim()));
        }
        var name = item.getItemMeta().customName();
        if (name != null) {
            String plain = net.kyori.adventure.text.serializer.plain.PlainTextComponentSerializer.plainText().serialize(name).strip();
            if (!plain.isEmpty()) {
                String cut = plain.length() > 32 ? plain.substring(0, 32) : plain;
                clean.editMeta(m -> m.customName(net.kyori.adventure.text.Component.text(cut)
                    .decoration(net.kyori.adventure.text.format.TextDecoration.ITALIC, false)));
            }
        }
        return clean;
    }

    /** Sanitizes all slots; armour slots keep only matching armour, the shield/totem slot anything allowed. */
    static ItemStack[] sanitize(ItemStack[] contents) {
        ItemStack[] clean = new ItemStack[SIZE];
        for (int i = 0; i < Math.min(SIZE, contents.length); i++) {
            ItemStack item = sanitize(contents[i]);
            if (item != null && i >= HELMET && i <= BOOTS && !fits(item.getType(), i)) item = null;
            clean[i] = item;
        }
        return clean;
    }

    static boolean fits(Material type, int slot) {
        String n = type.name();
        return switch (slot) {
            case HELMET -> n.endsWith("_HELMET");
            case CHEST -> n.endsWith("_CHESTPLATE") || type == Material.ELYTRA;
            case LEGS -> n.endsWith("_LEGGINGS");
            case BOOTS -> n.endsWith("_BOOTS");
            default -> true;
        };
    }

    static byte[] encode(ItemStack[] contents) {
        ItemStack[] copy = new ItemStack[SIZE];
        for (int i = 0; i < SIZE; i++) copy[i] = contents[i] == null ? ItemStack.empty() : contents[i];
        return ItemStack.serializeItemsAsBytes(copy);
    }

    static ItemStack[] decode(byte[] bytes) {
        ItemStack[] raw = ItemStack.deserializeItemsFromBytes(bytes);
        ItemStack[] out = new ItemStack[SIZE];
        for (int i = 0; i < Math.min(SIZE, raw.length); i++) out[i] = raw[i] == null || raw[i].isEmpty() ? null : raw[i];
        return sanitize(out); // checked again on every use
    }

    static int count(ItemStack[] contents) {
        int n = 0;
        for (ItemStack i : contents) if (i != null && !i.isEmpty()) n++;
        return n;
    }

    /** Puts a kit on a player (used in duels with custom kits). */
    static void apply(org.bukkit.entity.Player player, ItemStack[] contents) {
        player.getInventory().clear();
        player.getEquipment().clear();
        for (int i = 0; i < 36; i++) if (contents[i] != null) player.getInventory().setItem(i, contents[i].clone());
        var eq = player.getEquipment();
        if (contents[HELMET] != null) eq.setHelmet(contents[HELMET].clone());
        if (contents[CHEST] != null) eq.setChestplate(contents[CHEST].clone());
        if (contents[LEGS] != null) eq.setLeggings(contents[LEGS].clone());
        if (contents[BOOTS] != null) eq.setBoots(contents[BOOTS].clone());
        if (contents[OFF_HAND] != null) eq.setItemInOffHand(contents[OFF_HAND].clone());
        player.setHealth(20.0);
        player.setFireTicks(0);
        player.clearActivePotionEffects();
        Food.apply(player, Kit.VANILLA);
    }
}
