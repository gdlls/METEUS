package org.qoneq.minestom.kit;

import java.util.Map;
import java.util.List;
import net.minestom.server.component.DataComponents;
import net.minestom.server.entity.Player;
import net.minestom.server.entity.EquipmentSlot;
import net.minestom.server.item.ItemStack;
import net.minestom.server.item.Material;
import net.minestom.server.item.component.EnchantmentList;
import net.minestom.server.item.component.PotionContents;
import net.minestom.server.item.enchant.Enchantment;
import net.minestom.server.potion.PotionType;
import net.minestom.server.registry.RegistryKey;

public enum PVPKit {
    SWORD("SWORD", Material.DIAMOND_SWORD),
    AXE("AXE", Material.IRON_AXE),
    DPOT("Pot", Material.DIAMOND_CHESTPLATE),
    NPOT("NPot", Material.NETHERITE_CHESTPLATE),
    UHC("UHC", Material.GOLDEN_APPLE),
    SMP("SMP", Material.SHIELD),
    MACE("MACE", Material.MACE),
    CRYSTAL("CRYSTAL", Material.END_CRYSTAL);

    private final String displayName;
    private final Material icon;

    PVPKit(String displayName, Material icon) {
        this.displayName = displayName;
        this.icon = icon;
    }

    public String getDisplayName() {
        return displayName;
    }

    public Material getIcon() {
        return icon;
    }

    public boolean isMapDamaging() {
        return this == UHC || this == CRYSTAL;
    }

    public void apply(Player player, org.qoneq.minestom.model.PlayerStats stats,
            org.qoneq.minestom.manager.KitCustomizationManager kitCustomizationManager) {
        player.getInventory().clear();
        org.qoneq.minestom.util.PlayerUtils.clearEquipment(player);

        ItemStack[] armor = getArmor();
        player.setEquipment(EquipmentSlot.HELMET, armor[0]);
        player.setEquipment(EquipmentSlot.CHESTPLATE, armor[1]);
        player.setEquipment(EquipmentSlot.LEGGINGS, armor[2]);
        player.setEquipment(EquipmentSlot.BOOTS, armor[3]);

        ItemStack offHand = getOffHand();
        if (offHand != null) {
            player.setEquipment(EquipmentSlot.OFF_HAND, offHand);
        }

        ItemStack[] items = getItems();
        for (int i = 0; i < items.length; i++) {
            if (items[i] != null) {
                player.getInventory().setItemStack(i, items[i]);
            }
        }

        if (stats != null && kitCustomizationManager != null) {
            Map<Integer, Integer> layout = kitCustomizationManager.getLayout(player.getUuid(), this);
            if (layout != null && !layout.isEmpty()) {
                Map<Integer, ItemStack> itemMap = new java.util.HashMap<>();
                for (int i = 0; i < items.length; i++) {
                    if (items[i] != null) {
                        itemMap.put(i, items[i]);
                    }
                }
                kitCustomizationManager.applyLayout(player, this, itemMap);
            }
        }

        io.github.togar2.pvp.enums.Tool.refreshMainHandAttributes(
                player, io.github.togar2.pvp.utils.CombatVersion.MODERN);

        org.qoneq.minestom.util.FoodPolicy.applyForKit(player, this);
    }

    public ItemStack[] getArmor() {
        ItemStack[] armor = new ItemStack[4]; // Helmet, Chest, Legs, Boots
        switch (this) {
            case SWORD:
                armor[0] = createItem(Material.DIAMOND_HELMET, ench("protection", 3));
                armor[1] = createItem(Material.DIAMOND_CHESTPLATE, ench("protection", 3));
                armor[2] = createItem(Material.DIAMOND_LEGGINGS, ench("protection", 3));
                armor[3] = createItem(Material.DIAMOND_BOOTS, ench("protection", 3));
                break;
            case AXE:
                armor[0] = createItem(Material.DIAMOND_HELMET);
                armor[1] = createItem(Material.DIAMOND_CHESTPLATE);
                armor[2] = createItem(Material.DIAMOND_LEGGINGS);
                armor[3] = createItem(Material.DIAMOND_BOOTS);
                break;
            case DPOT:
                armor[0] = createItem(Material.DIAMOND_HELMET, ench("protection", 4), ench("unbreaking", 3));
                armor[1] = createItem(Material.DIAMOND_CHESTPLATE, ench("protection", 4), ench("unbreaking", 3));
                armor[2] = createItem(Material.DIAMOND_LEGGINGS, ench("protection", 4), ench("unbreaking", 3));
                armor[3] = createItem(Material.DIAMOND_BOOTS, ench("protection", 4), ench("unbreaking", 3));
                break;
            case NPOT:
                armor[0] = createItem(Material.NETHERITE_HELMET, ench("protection", 4), ench("unbreaking", 3), ench("mending", 1));
                armor[1] = createItem(Material.NETHERITE_CHESTPLATE, ench("protection", 4), ench("unbreaking", 3), ench("mending", 1));
                armor[2] = createItem(Material.NETHERITE_LEGGINGS, ench("protection", 4), ench("unbreaking", 3), ench("mending", 1));
                armor[3] = createItem(Material.NETHERITE_BOOTS, ench("protection", 4), ench("unbreaking", 3), ench("mending", 1));
                break;
            case UHC:
                armor[0] = createItem(Material.DIAMOND_HELMET, ench("protection", 3));
                armor[1] = createItem(Material.DIAMOND_CHESTPLATE, ench("protection", 2));
                armor[2] = createItem(Material.DIAMOND_LEGGINGS, ench("protection", 3));
                armor[3] = createItem(Material.DIAMOND_BOOTS, ench("protection", 3));
                break;
            case SMP:
                armor[0] = createItem(Material.NETHERITE_HELMET, ench("protection", 4), ench("unbreaking", 3), ench("mending", 1));
                armor[1] = createItem(Material.NETHERITE_CHESTPLATE, ench("protection", 4), ench("unbreaking", 3), ench("mending", 1));
                armor[2] = createItem(Material.NETHERITE_LEGGINGS, ench("protection", 4), ench("unbreaking", 3), ench("mending", 1));
                armor[3] = createItem(Material.NETHERITE_BOOTS, ench("protection", 4), ench("unbreaking", 3), ench("mending", 1), ench("feather_falling", 4));
                break;
            case MACE:
                armor[0] = createItem(Material.NETHERITE_HELMET, ench("protection", 4), ench("unbreaking", 3), ench("mending", 1));
                armor[1] = createItem(Material.NETHERITE_CHESTPLATE, ench("protection", 4), ench("unbreaking", 3), ench("mending", 1));
                armor[2] = createItem(Material.NETHERITE_LEGGINGS, ench("protection", 4), ench("unbreaking", 3), ench("mending", 1));
                armor[3] = createItem(Material.NETHERITE_BOOTS, ench("protection", 4), ench("unbreaking", 3), ench("mending", 1));
                break;
            case CRYSTAL:
                armor[0] = createItem(Material.NETHERITE_HELMET, ench("protection", 4), ench("unbreaking", 3), ench("mending", 1), ench("respiration", 3), ench("aqua_affinity", 1));
                armor[1] = createItem(Material.NETHERITE_CHESTPLATE, ench("protection", 4), ench("unbreaking", 3), ench("mending", 1));
                armor[2] = createItem(Material.NETHERITE_LEGGINGS, ench("blast_protection", 4), ench("unbreaking", 3), ench("mending", 1));
                armor[3] = createItem(Material.NETHERITE_BOOTS, ench("protection", 4), ench("unbreaking", 3), ench("mending", 1), ench("feather_falling", 4), ench("depth_strider", 3), ench("soul_speed", 3));
                break;
        }
        return armor;
    }

    public ItemStack getOffHand() {
        switch (this) {
            case SWORD:
                return null;
            case AXE:
            case UHC:
                return createItem(Material.SHIELD);
            case DPOT:
                return ItemStack.builder(Material.COOKED_BEEF).amount(20).build();
            case NPOT:
                return ItemStack.builder(Material.GOLDEN_APPLE).amount(64).build();
            case SMP:
            case CRYSTAL:
                return createItem(Material.TOTEM_OF_UNDYING);
            case MACE:
                return createItem(Material.SHIELD, ench("unbreaking", 3), ench("mending", 1));
            default:
                return null;
        }
    }

    public ItemStack[] getItems() {
        ItemStack[] items = new ItemStack[36];

        switch (this) {
            case SWORD:
                items[0] = createItem(Material.DIAMOND_SWORD);
                break;

            case AXE:
                items[0] = createItem(Material.DIAMOND_AXE);
                items[1] = createItem(Material.DIAMOND_SWORD);
                items[2] = createItem(Material.CROSSBOW);
                items[3] = createItem(Material.BOW);
                items[4] = ItemStack.builder(Material.ARROW).amount(6).build();
                break;

            case DPOT:
                items[0] = createItem(Material.DIAMOND_SWORD, ench("sharpness", 5));
                for (int i = 1; i <= 6; i++) items[i] = createSplashHealPotion();
                items[7] = createSplashSpeedPotion();
                items[8] = createSplashStrengthPotion();
                for (int i = 9; i <= 15; i++) items[i] = createSplashHealPotion();
                items[16] = createItem(Material.BOW, ench("power", 5), ench("punch", 2));
                items[17] = ItemStack.builder(Material.ARROW).amount(20).build();
                for (int i = 18; i <= 24; i++) items[i] = createSplashHealPotion();
                items[25] = createSplashSpeedPotion();
                items[26] = createSplashRegenPotion();
                for (int i = 27; i <= 30; i++) items[i] = createSplashHealPotion();
                items[31] = createSplashStrengthPotion();
                items[32] = createSplashStrengthPotion();
                items[33] = createSplashSpeedPotion();
                items[34] = createSplashRegenPotion();
                items[35] = createSplashRegenPotion();
                break;

            case NPOT:
                items[0] = createItem(Material.NETHERITE_SWORD, ench("sharpness", 5), ench("fire_aspect", 2));
                for (int i = 1; i <= 4; i++) items[i] = createSplashHealPotion();
                items[5] = createSplashSpeedPotion();
                items[6] = createSplashFireResPotion();
                items[7] = createItem(Material.TOTEM_OF_UNDYING);
                items[8] = createItem(Material.TOTEM_OF_UNDYING);
                items[9] = ItemStack.builder(Material.EXPERIENCE_BOTTLE).amount(64).build();
                for (int i = 10; i <= 17; i++) items[i] = createSplashHealPotion();
                items[18] = ItemStack.builder(Material.EXPERIENCE_BOTTLE).amount(64).build();
                items[19] = createSplashHealPotion();
                items[20] = createSplashHealPotion();
                for (int i = 21; i <= 26; i++) items[i] = createSplashStrengthPotion();
                items[27] = createItem(Material.TOTEM_OF_UNDYING);
                items[28] = createItem(Material.TOTEM_OF_UNDYING);
                for (int i = 29; i <= 32; i++) items[i] = createSplashHealPotion();
                for (int i = 33; i <= 35; i++) items[i] = createSplashSpeedPotion();
                break;

            case UHC:
                items[0] = createItem(Material.DIAMOND_SWORD, ench("sharpness", 4));
                items[1] = createItem(Material.DIAMOND_AXE, ench("sharpness", 1), ench("efficiency", 3));
                items[2] = createItem(Material.CROSSBOW, ench("piercing", 1));
                items[3] = createItem(Material.BOW, ench("power", 1));
                items[4] = ItemStack.builder(Material.GOLDEN_APPLE).amount(13).build();
                items[5] = ItemStack.builder(Material.COBWEB).amount(8).build();
                items[6] = createItem(Material.LAVA_BUCKET);
                items[7] = createItem(Material.WATER_BUCKET);
                items[8] = ItemStack.builder(Material.COBBLESTONE).amount(64).build();
                items[15] = ItemStack.builder(Material.ARROW).amount(16).build();
                items[16] = createItem(Material.WATER_BUCKET);
                items[17] = createItem(Material.SHIELD);
                items[24] = ItemStack.builder(Material.COOKED_BEEF).amount(32).build();
                items[25] = createItem(Material.WATER_BUCKET);
                items[26] = ItemStack.builder(Material.OAK_PLANKS).amount(64).build();
                items[32] = createItem(Material.DIAMOND_PICKAXE, ench("efficiency", 3));
                items[33] = createItem(Material.LAVA_BUCKET);
                items[34] = createItem(Material.WATER_BUCKET);
                items[35] = ItemStack.builder(Material.COBBLESTONE).amount(64).build();
                break;

            case SMP:
                items[0] = createItem(Material.NETHERITE_SWORD, ench("sharpness", 5), ench("fire_aspect", 2), ench("unbreaking", 3));
                items[1] = createItem(Material.NETHERITE_AXE, ench("sharpness", 5), ench("unbreaking", 3));
                items[2] = createItem(Material.NETHERITE_SWORD, ench("sharpness", 5), ench("fire_aspect", 2), ench("knockback", 1), ench("unbreaking", 3));
                items[3] = ItemStack.builder(Material.ENDER_PEARL).amount(16).build();
                items[4] = ItemStack.builder(Material.GOLDEN_APPLE).amount(64).build();
                items[5] = ItemStack.builder(Material.EXPERIENCE_BOTTLE).amount(64).build();
                items[6] = createItem(Material.TOTEM_OF_UNDYING);
                items[7] = createSplashStrengthPotion();
                items[8] = createSplashSpeedPotion();
                for (int i = 9; i <= 15; i++) {
                    items[i] = (i % 2 == 1) ? createSplashStrengthPotion() : createSplashSpeedPotion();
                }
                items[16] = ItemStack.builder(Material.EXPERIENCE_BOTTLE).amount(64).build();
                items[17] = ItemStack.builder(Material.ENDER_PEARL).amount(16).build();
                for (int i = 18; i <= 24; i++) {
                    items[i] = (i % 2 == 0) ? createSplashStrengthPotion() : createSplashSpeedPotion();
                }
                items[25] = createSplashFireResPotion();
                items[26] = ItemStack.builder(Material.GOLDEN_APPLE).amount(64).build();
                for (int i = 27; i <= 33; i++) {
                    items[i] = (i % 2 == 1) ? createSplashStrengthPotion() : createSplashSpeedPotion();
                }
                items[34] = createSplashFireResPotion();
                items[35] = createSplashFireResPotion();
                break;

            case MACE:
                items[0] = createItem(Material.NETHERITE_SWORD, ench("sharpness", 5), ench("unbreaking", 3));
                items[1] = createItem(Material.NETHERITE_AXE, ench("sharpness", 5), ench("unbreaking", 3));
                items[2] = ItemStack.builder(Material.ENDER_PEARL).amount(16).build();
                items[3] = ItemStack.builder(Material.GOLDEN_APPLE).amount(64).build();
                items[4] = createItem(Material.ELYTRA, ench("unbreaking", 1));
                items[5] = ItemStack.builder(Material.WIND_CHARGE).amount(64).build();
                items[6] = createItem(Material.MACE, ench("density", 4), ench("unbreaking", 3), ench("wind_burst", 2));
                items[7] = createItem(Material.MACE, ench("breach", 3), ench("unbreaking", 3));
                items[8] = createItem(Material.TOTEM_OF_UNDYING);
                items[9] = ItemStack.builder(Material.ENDER_PEARL).amount(16).build();
                for (int i = 10; i <= 16; i++) items[i] = createSplashStrengthPotion();
                items[17] = ItemStack.builder(Material.GOLDEN_APPLE).amount(64).build();
                items[18] = ItemStack.builder(Material.ENDER_PEARL).amount(16).build();
                for (int i = 19; i <= 25; i++) items[i] = createSplashSpeedPotion();
                items[26] = createSplashLeapingPotion();
                items[27] = ItemStack.builder(Material.ENDER_PEARL).amount(16).build();
                for (int i = 28; i <= 30; i++) items[i] = createSplashStrengthPotion();
                for (int i = 31; i <= 33; i++) items[i] = createSplashSpeedPotion();
                items[34] = ItemStack.builder(Material.WIND_CHARGE).amount(64).build();
                items[35] = createItem(Material.TOTEM_OF_UNDYING);
                break;

            case CRYSTAL:
                items[0] = createItem(Material.NETHERITE_SWORD, ench("sharpness", 5), ench("unbreaking", 3), ench("sweeping_edge", 3), ench("knockback", 1));
                items[1] = ItemStack.builder(Material.END_CRYSTAL).amount(64).build();
                items[2] = ItemStack.builder(Material.OBSIDIAN).amount(64).build();
                items[3] = ItemStack.builder(Material.RESPAWN_ANCHOR).amount(64).build();
                items[4] = ItemStack.builder(Material.GLOWSTONE).amount(64).build();
                items[5] = ItemStack.builder(Material.GOLDEN_APPLE).amount(64).build();
                items[6] = createItem(Material.NETHERITE_PICKAXE, ench("efficiency", 5), ench("unbreaking", 3), ench("fortune", 3));
                items[7] = createItem(Material.TOTEM_OF_UNDYING);
                items[8] = ItemStack.builder(Material.ENDER_PEARL).amount(16).build();
                items[9] = createItem(Material.SHIELD, ench("unbreaking", 3), ench("mending", 1));
                items[10] = createItem(Material.NETHERITE_AXE, ench("sharpness", 5), ench("unbreaking", 3));
                items[11] = createChargedSlowFallingCrossbow();
                items[12] = createItem(Material.TOTEM_OF_UNDYING);
                items[13] = createItem(Material.TOTEM_OF_UNDYING);
                items[14] = createSplashStrengthPotion();
                items[15] = createSplashSpeedPotion();
                items[16] = ItemStack.builder(Material.ENDER_PEARL).amount(16).build();
                items[17] = ItemStack.builder(Material.ENDER_PEARL).amount(16).build();
                items[18] = ItemStack.builder(Material.EXPERIENCE_BOTTLE).amount(64).build();
                items[19] = ItemStack.builder(Material.EXPERIENCE_BOTTLE).amount(64).build();
                items[20] = createSlowFallingArrow(64);
                items[21] = createItem(Material.TOTEM_OF_UNDYING);
                items[22] = createItem(Material.TOTEM_OF_UNDYING);
                items[23] = ItemStack.builder(Material.COBWEB).amount(64).build();
                items[24] = createSplashStrengthPotion();
                items[25] = ItemStack.builder(Material.ENDER_PEARL).amount(16).build();
                items[26] = ItemStack.builder(Material.ENDER_PEARL).amount(16).build();
                items[27] = ItemStack.builder(Material.EXPERIENCE_BOTTLE).amount(64).build();
                items[28] = ItemStack.builder(Material.END_CRYSTAL).amount(64).build();
                items[29] = ItemStack.builder(Material.OBSIDIAN).amount(64).build();
                items[30] = createItem(Material.TOTEM_OF_UNDYING);
                items[31] = createItem(Material.TOTEM_OF_UNDYING);
                items[32] = ItemStack.builder(Material.GOLDEN_APPLE).amount(64).build();
                items[33] = createSplashSpeedPotion();
                items[34] = ItemStack.builder(Material.ENDER_PEARL).amount(16).build();
                items[35] = ItemStack.builder(Material.ENDER_PEARL).amount(16).build();
                break;
        }

        return items;
    }

    public ItemStack applyAutoEnchants(ItemStack item, boolean hasXp) {
        return applyAutoEnchants(item, hasXp, false);
    }

    public ItemStack applyAutoEnchants(ItemStack item, boolean hasXp, boolean ignoreEnchants) {
        return item;
    }

    private ItemStack createItem(Material mat) { return ItemStack.builder(mat).build(); }

    private ItemStack createItem(Material mat, EnchantSpec... enchantments) {
        ItemStack item = createItem(mat);
        for (EnchantSpec enchantment : enchantments) {
            item = enchant(item, enchantment.name(), enchantment.level());
        }
        return item;
    }

    private EnchantSpec ench(String name, int level) {
        return new EnchantSpec(name, level);
    }

    private record EnchantSpec(String name, int level) {}

    private ItemStack enchant(ItemStack item, String enchantName, int level) {
        try {
            RegistryKey<Enchantment> enchKey = switch (enchantName.toLowerCase()) {
                case "unbreaking" -> Enchantment.UNBREAKING;
                case "mending" -> Enchantment.MENDING;
                case "protection" -> Enchantment.PROTECTION;
                case "sharpness" -> Enchantment.SHARPNESS;
                case "fire_aspect" -> Enchantment.FIRE_ASPECT;
                case "efficiency" -> Enchantment.EFFICIENCY;
                case "power" -> Enchantment.POWER;
                case "punch" -> Enchantment.PUNCH;
                case "piercing" -> Enchantment.PIERCING;
                case "breach" -> Enchantment.BREACH;
                case "wind_burst" -> Enchantment.WIND_BURST;
                case "density" -> Enchantment.DENSITY;
                case "sweeping" -> Enchantment.SWEEPING_EDGE;
                case "sweeping_edge" -> Enchantment.SWEEPING_EDGE;
                case "knockback" -> Enchantment.KNOCKBACK;
                case "multishot" -> Enchantment.MULTISHOT;
                case "quick_charge" -> Enchantment.QUICK_CHARGE;
                case "feather_falling" -> Enchantment.FEATHER_FALLING;
                case "blast_protection" -> Enchantment.BLAST_PROTECTION;
                case "infinity" -> Enchantment.INFINITY;
                case "respiration" -> Enchantment.RESPIRATION;
                case "aqua_affinity" -> Enchantment.AQUA_AFFINITY;
                case "depth_strider" -> Enchantment.DEPTH_STRIDER;
                case "soul_speed" -> Enchantment.SOUL_SPEED;
                case "fortune" -> Enchantment.FORTUNE;
                default -> null;
            };
            if (enchKey != null) {
                EnchantmentList current = item.get(DataComponents.ENCHANTMENTS);
                if (current == null) current = EnchantmentList.EMPTY;
                item = item.with(DataComponents.ENCHANTMENTS, current.with(enchKey, level));
            }
        } catch (Exception ignored) {}
        return item;
    }

    private ItemStack createSlowFallingArrow(int amount) {
        return ItemStack.builder(Material.TIPPED_ARROW)
                .amount(amount)
                .set(DataComponents.POTION_CONTENTS, new PotionContents(PotionType.SLOW_FALLING))
                .build();
    }

    private ItemStack createChargedSlowFallingCrossbow() {
        ItemStack arrow = createSlowFallingArrow(1);
        return createItem(Material.CROSSBOW, ench("multishot", 1), ench("quick_charge", 3),
                ench("unbreaking", 3), ench("mending", 1))
                .with(DataComponents.CHARGED_PROJECTILES, List.of(arrow, arrow, arrow));
    }

    private ItemStack createSplashHealPotion() {
        return ItemStack.builder(Material.SPLASH_POTION).set(DataComponents.POTION_CONTENTS, new PotionContents(PotionType.STRONG_HEALING)).build();
    }

    private ItemStack createSplashStrengthPotion() {
        return ItemStack.builder(Material.SPLASH_POTION).set(DataComponents.POTION_CONTENTS, new PotionContents(PotionType.STRONG_STRENGTH)).build();
    }

    private ItemStack createSplashSpeedPotion() {
        return ItemStack.builder(Material.SPLASH_POTION).set(DataComponents.POTION_CONTENTS, new PotionContents(PotionType.STRONG_SWIFTNESS)).build();
    }

    private ItemStack createSplashFireResPotion() {
        return ItemStack.builder(Material.SPLASH_POTION).set(DataComponents.POTION_CONTENTS, new PotionContents(PotionType.LONG_FIRE_RESISTANCE)).build();
    }

    private ItemStack createSplashRegenPotion() {
        return ItemStack.builder(Material.SPLASH_POTION).set(DataComponents.POTION_CONTENTS, new PotionContents(PotionType.STRONG_REGENERATION)).build();
    }

    private ItemStack createSplashLeapingPotion() {
        return ItemStack.builder(Material.SPLASH_POTION).set(DataComponents.POTION_CONTENTS, new PotionContents(PotionType.STRONG_LEAPING)).build();
    }

    public boolean hasFood() {
        for (ItemStack item : getItems()) {
            if (item == null) continue;
            Material mat = item.material();
            if (mat == Material.COOKED_BEEF || mat == Material.COOKED_PORKCHOP || mat == Material.COOKED_CHICKEN || mat == Material.COOKED_SALMON ||
                mat == Material.BREAD || mat == Material.MUSHROOM_STEW || mat == Material.GOLDEN_APPLE || mat == Material.ENCHANTED_GOLDEN_APPLE ||
                mat == Material.COOKED_MUTTON || mat == Material.COOKED_RABBIT) return true;
        }
        ItemStack off = getOffHand();
        if (off != null) {
            Material mat = off.material();
            if (mat == Material.COOKED_BEEF || mat == Material.COOKED_PORKCHOP || mat == Material.GOLDEN_APPLE) return true;
        }
        return false;
    }
}
