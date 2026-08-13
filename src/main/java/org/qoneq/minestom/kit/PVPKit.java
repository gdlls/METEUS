package org.qoneq.minestom.kit;

import java.util.List;
import java.util.Map;

import net.minestom.server.component.DataComponents;
import net.minestom.server.entity.EquipmentSlot;
import net.minestom.server.entity.EquipmentSlotGroup;
import net.minestom.server.entity.Player;
import net.minestom.server.entity.attribute.Attribute;
import net.minestom.server.entity.attribute.AttributeModifier;
import net.minestom.server.entity.attribute.AttributeOperation;
import net.minestom.server.item.ItemStack;
import net.minestom.server.item.Material;
import net.minestom.server.item.component.AttributeList;
import net.minestom.server.item.component.EnchantmentList;
import net.minestom.server.item.component.PotionContents;
import net.minestom.server.item.enchant.Enchantment;
import net.minestom.server.potion.PotionType;
import net.minestom.server.registry.RegistryKey;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.kyori.adventure.text.format.TextDecoration;

public enum PVPKit {
    SWORD("SWORD", Material.DIAMOND_SWORD),
    AXE("AXE", Material.IRON_AXE),
    DPOT("Pot", Material.DIAMOND_CHESTPLATE),
    NPOT("NPot", Material.NETHERITE_CHESTPLATE),
    UHC("UHC", Material.GOLDEN_APPLE),
    SMP("SMP", Material.SHIELD),
    MACE("MACE", Material.MACE),
    CRYSTAL("CRYSTAL", Material.END_CRYSTAL),
    VANILLA("Vanilla", Material.NETHERITE_SWORD),
    ONEHIT("OneHit", Material.GOLDEN_SWORD),
    SUMO("Sumo", Material.SLIME_BLOCK);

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

    public net.minestom.server.item.ItemStack.Builder getDisplayItemBuilder() {
        return net.minestom.server.item.ItemStack.builder(icon)
                .set(net.minestom.server.component.DataComponents.ATTRIBUTE_MODIFIERS, net.minestom.server.item.component.AttributeList.EMPTY);
    }

    public boolean isMapDamaging() {
        return this == UHC || this == CRYSTAL || this == VANILLA;
    }

    public boolean needsFlatMap() {
        return this == SUMO;
    }

    public boolean usesIndependentInstance() {
        return this == UHC || this == CRYSTAL || this == VANILLA || this == MACE;
    }

    public void apply(Player player, org.qoneq.minestom.model.PlayerStats stats,
            org.qoneq.minestom.manager.KitCustomizationManager kitCustomizationManager) {
        org.qoneq.minestom.util.PlayerUtils.clearEquipment(player);
        player.getInventory().clear();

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
                // 오프핸드(인덱스 36)도 커스터마이징 대상에 포함시킨다.
                if (offHand != null) {
                    itemMap.put(36, offHand);
                }
                kitCustomizationManager.applyLayout(player, this, itemMap);
            }
        }

        io.github.togar2.pvp.enums.Tool.refreshMainHandAttributes(player);

        org.qoneq.minestom.util.FoodPolicy.applyForKit(player, this);
    }

    // Armor
    public boolean isDuelOnly() {
        return false;
    }

    public ItemStack[] getArmor() {
        ItemStack[] armor = new ItemStack[4]; // Helmet, Chest, Legs, Boots
        switch (this) {
            case SWORD:
                // mctiers sword: 풀 다이아, Protection III (공식)
                for (int i = 0; i < 4; i++) {
                    Material m = switch (i) {
                        case 0 -> Material.DIAMOND_HELMET;
                        case 1 -> Material.DIAMOND_CHESTPLATE;
                        case 2 -> Material.DIAMOND_LEGGINGS;
                        default -> Material.DIAMOND_BOOTS;
                    };
                    armor[i] = createItem(m, ench("protection", 3));
                }
                break;
            case UHC:
                // mctiers uhc: 다이아 — Helmet/Chest/Boots Prot 3, Leggings Prot 2 (공식)
                armor[0] = createItem(Material.DIAMOND_HELMET, ench("protection", 3));
                armor[1] = createItem(Material.DIAMOND_CHESTPLATE, ench("protection", 3));
                armor[2] = createItem(Material.DIAMOND_LEGGINGS, ench("protection", 2));
                armor[3] = createItem(Material.DIAMOND_BOOTS, ench("protection", 3));
                break;
            case AXE:
                // mctiers axe: Full Diamond Armor (인챈트 없음 — 공식)
                armor[0] = createItem(Material.DIAMOND_HELMET);
                armor[1] = createItem(Material.DIAMOND_CHESTPLATE);
                armor[2] = createItem(Material.DIAMOND_LEGGINGS);
                armor[3] = createItem(Material.DIAMOND_BOOTS);
                break;
            case DPOT:
                // mctiers pot: 풀 다이아 (Prot 4 + Unb 3 + Mending) 공식
                for (int i = 0; i < 4; i++) {
                    Material m = switch (i) {
                        case 0 -> Material.DIAMOND_HELMET;
                        case 1 -> Material.DIAMOND_CHESTPLATE;
                        case 2 -> Material.DIAMOND_LEGGINGS;
                        default -> Material.DIAMOND_BOOTS;
                    };
                    armor[i] = createItem(m, ench("protection", 4), ench("unbreaking", 3));
                }
                break;
            case NPOT:
                // mctiers nethop: 풀 네더라이트 (Prot 4 + Unb 3 + Mending) 부츠는 FF4 추가
                armor[0] = createItem(Material.NETHERITE_HELMET,
                        ench("protection", 4), ench("unbreaking", 3), ench("mending", 1));
                armor[1] = createItem(Material.NETHERITE_CHESTPLATE,
                        ench("protection", 4), ench("unbreaking", 3), ench("mending", 1));
                armor[2] = createItem(Material.NETHERITE_LEGGINGS,
                        ench("protection", 4), ench("unbreaking", 3), ench("mending", 1));
                armor[3] = createItem(Material.NETHERITE_BOOTS,
                        ench("protection", 4), ench("unbreaking", 3), ench("mending", 1),
                        ench("feather_falling", 4));
                break;
            case SMP:
                // mctiers smp: 풀 네더라이트 (Prot 4 + Unb 3) 부츠는 FF4 추가
                armor[0] = createItem(Material.NETHERITE_HELMET,
                        ench("protection", 4), ench("unbreaking", 3));
                armor[1] = createItem(Material.NETHERITE_CHESTPLATE,
                        ench("protection", 4), ench("unbreaking", 3));
                armor[2] = createItem(Material.NETHERITE_LEGGINGS,
                        ench("protection", 4), ench("unbreaking", 3));
                armor[3] = createItem(Material.NETHERITE_BOOTS,
                        ench("protection", 4), ench("unbreaking", 3), ench("feather_falling", 4));
                break;
            case MACE:
                // mctiers mace: 풀 네더라이트 (Prot 4 + Unb 3) 부츠는 FF4 추가
                armor[0] = createItem(Material.NETHERITE_HELMET,
                        ench("protection", 4), ench("unbreaking", 3));
                armor[1] = createItem(Material.NETHERITE_CHESTPLATE,
                        ench("protection", 4), ench("unbreaking", 3));
                armor[2] = createItem(Material.NETHERITE_LEGGINGS,
                        ench("protection", 4), ench("unbreaking", 3));
                armor[3] = createItem(Material.NETHERITE_BOOTS,
                        ench("protection", 4), ench("unbreaking", 3),
                        ench("feather_falling", 4));
                break;
            case CRYSTAL:
                // mctiers crystal: 풀 네더라이트 (Prot 4 + Unb 3 + Mending), Leggings는 Blast Prot 4 추가 (공식)
                armor[0] = createItem(Material.NETHERITE_HELMET,
                        ench("protection", 4), ench("unbreaking", 3), ench("mending", 1));
                armor[1] = createItem(Material.NETHERITE_CHESTPLATE,
                        ench("protection", 4), ench("unbreaking", 3), ench("mending", 1));
                armor[2] = createItem(Material.NETHERITE_LEGGINGS,
                        ench("protection", 4), ench("blast_protection", 4),
                        ench("unbreaking", 3), ench("mending", 1));
                armor[3] = createItem(Material.NETHERITE_BOOTS,
                        ench("protection", 4), ench("unbreaking", 3), ench("mending", 1));
                break;
            case VANILLA:
                // mctiers vanilla: 풀 네더라이트 (Prot 4 + Unb 3 + Mending) No Thorns (공식)
                armor[0] = createItem(Material.NETHERITE_HELMET,
                        ench("protection", 4), ench("unbreaking", 3), ench("mending", 1));
                armor[1] = createItem(Material.NETHERITE_CHESTPLATE,
                        ench("protection", 4), ench("unbreaking", 3), ench("mending", 1));
                armor[2] = createItem(Material.NETHERITE_LEGGINGS,
                        ench("protection", 4), ench("unbreaking", 3), ench("mending", 1));
                armor[3] = createItem(Material.NETHERITE_BOOTS,
                        ench("protection", 4), ench("unbreaking", 3), ench("mending", 1));
                break;
            case ONEHIT:
            case SUMO:
                break;
        }
        return armor;
    }

    // Off-hand
    public ItemStack getOffHand() {
        switch (this) {
            case AXE:
            case UHC:
                return createItem(Material.SHIELD);
            case MACE:
                return createItem(Material.SHIELD, ench("unbreaking", 3));
            case SMP:
            case NPOT:
            case CRYSTAL:
            case VANILLA:
                return createItem(Material.TOTEM_OF_UNDYING);
            case SWORD:
            case DPOT:
            case ONEHIT:
            case SUMO:
            default:
                return null;
        }
    }

    // Inventory (slots 0-35)
    public ItemStack[] getItems() {
        ItemStack[] items = new ItemStack[36];

        switch (this) {
            case SWORD:
                // mctiers sword 공식: 순수 소드 대전 (Sword / Shieldless)
                // 갑옷(다이아 Prot 3) + 소드(Sharp 5 + Sweeping Edge 3 + Unb 3)만 지급, 음식/아이템 없음
                items[0] = createItem(Material.DIAMOND_SWORD, ench("sharpness", 5), ench("sweeping_edge", 3), ench("unbreaking", 3));
                break;

            case AXE:
                items[0] = createItem(Material.IRON_AXE);
                items[1] = createItem(Material.DIAMOND_SWORD);
                items[2] = createItem(Material.CROSSBOW);
                items[3] = createItem(Material.BOW);
                items[4] = ItemStack.builder(Material.GOLDEN_APPLE).amount(6).build();
                items[5] = ItemStack.builder(Material.ARROW).amount(64).build();
                break;

            case UHC:
                items[0] = createItem(Material.DIAMOND_SWORD, ench("sharpness", 3));
                items[1] = createItem(Material.LAVA_BUCKET);
                items[2] = createItem(Material.WATER_BUCKET);
                items[3] = ItemStack.builder(Material.COBWEB).amount(64).build();
                items[4] = createGoldenHead().withAmount(3);
                items[5] = createItem(Material.BOW, ench("power", 3));
                items[6] = createItem(Material.DIAMOND_AXE);
                items[7] = ItemStack.builder(Material.OAK_PLANKS).amount(64).build();
                items[8] = createItem(Material.DIAMOND_PICKAXE);
                items[9] = createItem(Material.CROSSBOW, ench("piercing", 1));
                items[10] = ItemStack.builder(Material.ARROW).amount(64).build();
                break;

            case DPOT:
                // mctiers dpot 공식: Sharp 5 + Unb 3
                items[0] = createItem(Material.DIAMOND_SWORD, ench("sharpness", 5), ench("unbreaking", 3));
                items[1] = ItemStack.builder(Material.ENDER_PEARL).amount(16).build();
                items[2] = ItemStack.builder(Material.GOLDEN_CARROT).amount(64).build();
                items[3] = createSplashSpeedPotion();
                items[4] = createSplashRegenLongPotion();
                items[5] = createSplashFireResPotion();
                for (int i = 6; i <= 35; i++) items[i] = createSplashHealPotion();
                break;

            case NPOT:
                // mctiers nethop 공식: Sharp 5 + Sweeping Edge 3 + Unb 3 + Fire Aspect 2 + Mending
                items[0] = createItem(Material.NETHERITE_SWORD, ench("sharpness", 5), ench("sweeping_edge", 3), ench("unbreaking", 3), ench("fire_aspect", 2), ench("mending", 1));
                items[1] = ItemStack.builder(Material.ENDER_PEARL).amount(16).build();
                items[2] = ItemStack.builder(Material.GOLDEN_APPLE).amount(64).build();
                items[3] = ItemStack.builder(Material.EXPERIENCE_BOTTLE).amount(64).build();
                items[4] = createItem(Material.TOTEM_OF_UNDYING);
                items[5] = createItem(Material.TOTEM_OF_UNDYING);
                items[6] = createSplashSpeedPotion();
                items[7] = createSplashSpeedPotion();
                items[8] = createSplashSpeedPotion();
                items[9] = createSplashFireResPotion();
                for (int i = 10; i <= 35; i++) items[i] = createSplashHealPotion();
                break;

            case SMP:
                items[0] = createItem(Material.NETHERITE_SWORD, ench("sharpness", 5), ench("unbreaking", 3), ench("mending", 1));
                items[1] = createItem(Material.NETHERITE_AXE, ench("sharpness", 5), ench("unbreaking", 3), ench("mending", 1));
                items[2] = ItemStack.builder(Material.GOLDEN_APPLE).amount(64).build();
                items[3] = ItemStack.builder(Material.ENDER_PEARL).amount(16).build();
                items[4] = ItemStack.builder(Material.WIND_CHARGE).amount(64).build();
                items[5] = createItem(Material.WATER_BUCKET);
                items[6] = createItem(Material.LAVA_BUCKET);
                items[7] = createItem(Material.TOTEM_OF_UNDYING);
                items[8] = createItem(Material.BOW, ench("power", 5));
                items[9] = createItem(Material.CROSSBOW);
                items[10] = ItemStack.builder(Material.ARROW).amount(64).build();
                for (int i = 11; i <= 15; i++) items[i] = createSplashStrengthPotion();
                for (int i = 16; i <= 20; i++) items[i] = createSplashSpeedPotion();
                break;

            case MACE:
                // mctiers mace 공식: Sword Sharp 5 + Unb 3 + Mending (no Fire Aspect)
                items[0] = createItem(Material.NETHERITE_SWORD, ench("sharpness", 5), ench("unbreaking", 3), ench("mending", 1));
                items[1] = createItem(Material.NETHERITE_AXE, ench("sharpness", 5));
                // mctiers mace 공식: Density 5 + Wind Burst 1 mace, Breach 4 mace
                items[2] = createItem(Material.MACE, ench("density", 5), ench("wind_burst", 1));
                items[3] = createItem(Material.MACE, ench("breach", 4), ench("unbreaking", 3), ench("mending", 1));
                items[4] = ItemStack.builder(Material.GOLDEN_APPLE).amount(64).build();
                items[5] = ItemStack.builder(Material.GOLDEN_APPLE).amount(64).build();
                items[6] = ItemStack.builder(Material.ENDER_PEARL).amount(16).build();
                items[7] = ItemStack.builder(Material.ENDER_PEARL).amount(16).build();
                items[8] = ItemStack.builder(Material.ENDER_PEARL).amount(16).build();
                items[9] = ItemStack.builder(Material.ENDER_PEARL).amount(16).build();
                items[10] = ItemStack.builder(Material.WIND_CHARGE).amount(64).build();
                items[11] = ItemStack.builder(Material.WIND_CHARGE).amount(64).build();
                items[12] = createItem(Material.ELYTRA);
                items[13] = createItem(Material.TOTEM_OF_UNDYING);
                items[14] = createItem(Material.TOTEM_OF_UNDYING);
                for (int i = 15; i <= 25; i++) items[i] = createSplashStrengthPotion();
                for (int i = 26; i <= 35; i++) items[i] = createSplashSpeedPotion();
                break;

            case CRYSTAL:
                // mctiers crystal 공식: Sharp 5 + Knockback 1 + Unb 3 + Mending (Fire Aspect 없음 — 크리스탈 PvP 공식)
                items[0] = createItem(Material.NETHERITE_SWORD, ench("sharpness", 5), ench("knockback", 1), ench("unbreaking", 3), ench("mending", 1));
                items[1] = ItemStack.builder(Material.END_CRYSTAL).amount(64).build();
                items[2] = ItemStack.builder(Material.OBSIDIAN).amount(64).build();
                items[3] = ItemStack.builder(Material.ENDER_PEARL).amount(16).build();
                items[4] = ItemStack.builder(Material.ENCHANTED_GOLDEN_APPLE).amount(64).build();
                items[5] = createItem(Material.NETHERITE_PICKAXE, ench("efficiency", 5), ench("unbreaking", 3), ench("mending", 1));
                items[6] = ItemStack.builder(Material.EXPERIENCE_BOTTLE).amount(64).build();
                items[7] = createItem(Material.TOTEM_OF_UNDYING);
                items[8] = createItem(Material.TOTEM_OF_UNDYING);
                
                items[9] = ItemStack.builder(Material.END_CRYSTAL).amount(64).build();
                items[10] = ItemStack.builder(Material.OBSIDIAN).amount(64).build();
                items[11] = createItem(Material.TOTEM_OF_UNDYING);
                items[12] = ItemStack.builder(Material.END_CRYSTAL).amount(64).build();
                items[13] = ItemStack.builder(Material.OBSIDIAN).amount(64).build();
                items[14] = ItemStack.builder(Material.EXPERIENCE_BOTTLE).amount(64).build();
                items[15] = ItemStack.builder(Material.END_CRYSTAL).amount(64).build();
                items[16] = ItemStack.builder(Material.OBSIDIAN).amount(64).build();
                items[17] = createItem(Material.TOTEM_OF_UNDYING);
                
                items[18] = ItemStack.builder(Material.END_CRYSTAL).amount(64).build();
                items[19] = ItemStack.builder(Material.OBSIDIAN).amount(64).build();
                items[20] = createItem(Material.TOTEM_OF_UNDYING);
                items[21] = ItemStack.builder(Material.END_CRYSTAL).amount(64).build();
                items[22] = ItemStack.builder(Material.OBSIDIAN).amount(64).build();
                items[23] = createItem(Material.TOTEM_OF_UNDYING);
                items[24] = ItemStack.builder(Material.END_CRYSTAL).amount(64).build();
                items[25] = ItemStack.builder(Material.OBSIDIAN).amount(64).build();
                items[26] = createItem(Material.TOTEM_OF_UNDYING);
                
                items[27] = ItemStack.builder(Material.END_CRYSTAL).amount(64).build();
                items[28] = ItemStack.builder(Material.OBSIDIAN).amount(64).build();
                items[29] = createItem(Material.TOTEM_OF_UNDYING);
                items[30] = ItemStack.builder(Material.END_CRYSTAL).amount(64).build();
                items[31] = ItemStack.builder(Material.OBSIDIAN).amount(64).build();
                items[32] = createItem(Material.TOTEM_OF_UNDYING);
                items[33] = ItemStack.builder(Material.END_CRYSTAL).amount(64).build();
                items[34] = ItemStack.builder(Material.OBSIDIAN).amount(64).build();
                items[35] = createItem(Material.TOTEM_OF_UNDYING);
                break;

            case VANILLA:
                // mctiers vanilla 공식: Sharp 5 + Fire Aspect 2 + Knockback 2 + Unb 3 + Mending
                items[0] = createItem(Material.NETHERITE_SWORD, ench("sharpness", 5), ench("fire_aspect", 2), ench("knockback", 2), ench("unbreaking", 3), ench("mending", 1));
                items[1] = ItemStack.builder(Material.END_CRYSTAL).amount(64).build();
                items[2] = ItemStack.builder(Material.OBSIDIAN).amount(64).build();
                items[3] = ItemStack.builder(Material.RESPAWN_ANCHOR).amount(64).build();
                items[4] = ItemStack.builder(Material.GLOWSTONE).amount(64).build();
                items[5] = ItemStack.builder(Material.ENCHANTED_GOLDEN_APPLE).amount(64).build();
                items[6] = createItem(Material.NETHERITE_PICKAXE, ench("efficiency", 5), ench("unbreaking", 3), ench("mending", 1));
                items[7] = ItemStack.builder(Material.ENDER_PEARL).amount(16).build();
                items[8] = createItem(Material.NETHERITE_AXE, ench("sharpness", 5), ench("unbreaking", 3), ench("mending", 1));
                
                items[9] = createChargedSlowFallingCrossbow();
                items[10] = ItemStack.builder(Material.EXPERIENCE_BOTTLE).amount(64).build();
                items[11] = createItem(Material.TOTEM_OF_UNDYING);
                items[12] = createItem(Material.TOTEM_OF_UNDYING);
                items[13] = ItemStack.builder(Material.COBWEB).amount(64).build();
                for (int i = 14; i <= 20; i++) items[i] = createSplashHealPotion();
                items[21] = ItemStack.builder(Material.END_CRYSTAL).amount(64).build();
                items[22] = ItemStack.builder(Material.OBSIDIAN).amount(64).build();
                items[23] = createSlowFallingArrow(64);
                
                items[24] = createItem(Material.TOTEM_OF_UNDYING);
                items[25] = createItem(Material.TOTEM_OF_UNDYING);
                items[26] = createItem(Material.TOTEM_OF_UNDYING);
                items[27] = createItem(Material.TOTEM_OF_UNDYING);
                items[28] = ItemStack.builder(Material.RESPAWN_ANCHOR).amount(64).build();
                items[29] = ItemStack.builder(Material.GLOWSTONE).amount(64).build();
                items[30] = ItemStack.builder(Material.END_CRYSTAL).amount(64).build();
                items[31] = ItemStack.builder(Material.OBSIDIAN).amount(64).build();
                items[32] = ItemStack.builder(Material.EXPERIENCE_BOTTLE).amount(64).build();
                items[33] = ItemStack.builder(Material.ENDER_PEARL).amount(16).build();
                items[34] = ItemStack.builder(Material.ENCHANTED_GOLDEN_APPLE).amount(64).build();
                items[35] = createItem(Material.TOTEM_OF_UNDYING);
                break;
                
            case ONEHIT:
                items[0] = createItem(Material.DIAMOND_SWORD);
                break;
                
            case SUMO:
                break;
        }

        return items;
    }


    // Item / Enchant helpers
    private ItemStack createItem(Material mat) {
        return ItemStack.builder(mat).build();
    }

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
        RegistryKey<Enchantment> enchKey = switch (enchantName) {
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
            case "sweeping_edge" -> Enchantment.SWEEPING_EDGE;
            case "knockback" -> Enchantment.KNOCKBACK;
            case "multishot" -> Enchantment.MULTISHOT;
            case "quick_charge" -> Enchantment.QUICK_CHARGE;
            case "feather_falling" -> Enchantment.FEATHER_FALLING;
            case "blast_protection" -> Enchantment.BLAST_PROTECTION;
            case "respiration" -> Enchantment.RESPIRATION;
            case "aqua_affinity" -> Enchantment.AQUA_AFFINITY;
            case "depth_strider" -> Enchantment.DEPTH_STRIDER;
            case "soul_speed" -> Enchantment.SOUL_SPEED;
            case "fortune" -> Enchantment.FORTUNE;
            case "swift_sneak" -> Enchantment.SWIFT_SNEAK;
            default -> throw new IllegalArgumentException("Unknown kit enchantment: " + enchantName);
        };
        EnchantmentList current = item.get(DataComponents.ENCHANTMENTS);
        if (current == null) current = EnchantmentList.EMPTY;
        return item.with(DataComponents.ENCHANTMENTS, current.with(enchKey, level));
    }

    // Potion helpers (모두 공식 1:30 / Strong II)
    private ItemStack createSplashHealPotion() {
        return ItemStack.builder(Material.SPLASH_POTION)
                .set(DataComponents.POTION_CONTENTS, new PotionContents(PotionType.STRONG_HEALING))
                .build();
    }

    private ItemStack createSplashStrengthPotion() {
        // STRONG_STRENGTH = Strength II (1:30) — 공식 1:30 포션
        return ItemStack.builder(Material.SPLASH_POTION)
                .set(DataComponents.POTION_CONTENTS, new PotionContents(PotionType.STRONG_STRENGTH))
                .build();
    }

    private ItemStack createSplashSpeedPotion() {
        // STRONG_SWIFTNESS = Speed II (1:30) — 공식 1:30 포션
        return ItemStack.builder(Material.SPLASH_POTION)
                .set(DataComponents.POTION_CONTENTS, new PotionContents(PotionType.STRONG_SWIFTNESS))
                .build();
    }

    private ItemStack createSplashFireResPotion() {
        return ItemStack.builder(Material.SPLASH_POTION)
                .set(DataComponents.POTION_CONTENTS, new PotionContents(PotionType.LONG_FIRE_RESISTANCE))
                .build();
    }

    private ItemStack createSplashRegenPotion() {
        return ItemStack.builder(Material.SPLASH_POTION)
                .set(DataComponents.POTION_CONTENTS, new PotionContents(PotionType.STRONG_REGENERATION))
                .build();
    }

    /**
     * mctiers 공식 Regeneration I (1:30) — DPOT 킷의 "3 sets of buffs" 중 Regen 슬롯.
     * STRONG_REGENERATION(=Regen II / 0:22)이 아니라 Regen I / 1:30.
     */
    private ItemStack createSplashRegenLongPotion() {
        return ItemStack.builder(Material.SPLASH_POTION)
                .set(DataComponents.POTION_CONTENTS, new PotionContents(PotionType.REGENERATION))
                .build();
    }

    /**
     * mctiers 공식 Golden Head (UHC 킷).
     * Mojang 1.20+ GOLDEN_APPLE_HEAD 머리 아이템. 효과: 5초 Regen II (4 hearts) +
     * 2분 Absorption I (2 hearts) + 10초 쿨다운. 이미지상 일반 노치사과처럼 보이지만
     * 공식 디스코드 캡처는 별도 아이템으로 표기. 1.21.4+ 에서 {@code GOLDEN_APPLE_HEAD}
     * 머리 아이템이 추가됨. Minestom은 Material.GOLDEN_APPLE을 fallback으로 사용하고
     * 커스텀 이름/로어로 Golden Head임을 명시.
     */
    private ItemStack createGoldenHead() {
        return ItemStack.builder(Material.GOLDEN_APPLE)
                .set(DataComponents.CUSTOM_NAME,
                        Component.text("Golden Head", NamedTextColor.GOLD, TextDecoration.BOLD)
                                .decoration(TextDecoration.ITALIC, false))
                .set(DataComponents.LORE, List.of(
                        Component.text("Regeneration II (0:05)", NamedTextColor.GRAY)
                                .decoration(TextDecoration.ITALIC, false),
                        Component.text("Absorption I (2:00)", NamedTextColor.GRAY)
                                .decoration(TextDecoration.ITALIC, false),
                        Component.empty(),
                        Component.text("§7UHC 공식 Golden Head", NamedTextColor.DARK_GRAY)
                                .decoration(TextDecoration.ITALIC, false)))
                .build();
    }

    private ItemStack createSplashLeapingPotion() {
        return ItemStack.builder(Material.SPLASH_POTION)
                .set(DataComponents.POTION_CONTENTS, new PotionContents(PotionType.STRONG_LEAPING))
                .build();
    }

    private ItemStack createSlowFallingArrow(int amount) {
        return ItemStack.builder(Material.TIPPED_ARROW)
                .amount(amount)
                .set(DataComponents.POTION_CONTENTS, new PotionContents(PotionType.SLOW_FALLING))
                .build();
    }

    private ItemStack createChargedSlowFallingCrossbow() {
        ItemStack arrow = createSlowFallingArrow(1);
        return createItem(Material.CROSSBOW,
                ench("multishot", 1), ench("quick_charge", 3),
                ench("unbreaking", 3), ench("mending", 1))
                .with(DataComponents.CHARGED_PROJECTILES, List.of(arrow, arrow, arrow));
    }

    /**
     * 공식 mctiers Mace 킷의 Shulker Box.
     * 내용물: 14× Speed II (1:30) + 13× Strength II (1:30) = 27 슬롯 (27칸 정확히 채움).
     * Minestom 의 인벤토리 컴포넌트 한계로 컨테이너 인벤토리는 직접 attach 하지 않고,
     * 아이템 이름/로어에 내용물을 명시해 플레이어가 어떤 포션이 들어있는지 알 수 있게 한다.
     * 실제 1:30 지속시간은 {@link PotionType#STRONG_STRENGTH} / {@link PotionType#STRONG_SWIFTNESS} 가
     * 이미 1:30 (90초) 라서 포션 종류 자체는 동일.
     */
    private ItemStack createPotionShulkerBox() {
        return ItemStack.builder(Material.SHULKER_BOX)
                .set(DataComponents.CUSTOM_NAME,
                        Component.text("포션 가방", NamedTextColor.LIGHT_PURPLE, TextDecoration.BOLD)
                                .decoration(TextDecoration.ITALIC, false))
                .set(DataComponents.LORE, List.of(
                        Component.empty(),
                        Component.text("§71:30 스플래시 포션 27개", NamedTextColor.GRAY)
                                .decoration(TextDecoration.ITALIC, false),
                        Component.text("§7• Speed II §f×14", NamedTextColor.AQUA)
                                .decoration(TextDecoration.ITALIC, false),
                        Component.text("§7• Strength II §f×13", NamedTextColor.RED)
                                .decoration(TextDecoration.ITALIC, false),
                        Component.empty(),
                        Component.text("§7(공식 mctiers Mace 킷 사양)", NamedTextColor.DARK_GRAY)
                                .decoration(TextDecoration.ITALIC, false)))
                .build();
    }

    // Misc helpers
    public boolean hasFood() {
        return this == DPOT || this == NPOT || this == UHC || this == SMP || this == MACE || this == CRYSTAL || this == VANILLA;
    }

    public boolean hasPotion() {
        return this == DPOT || this == NPOT || this == MACE;
    }

    public static ItemStack getVanillaItemByMaterial(Material mat, int amount) {
        // Create base item or specialized enchanted item based on material
        ItemStack item;
        PVPKit p = VANILLA;
        switch (mat.name()) {
            case "minecraft:netherite_sword":
                item = p.createItem(Material.NETHERITE_SWORD, p.ench("sharpness", 5), p.ench("fire_aspect", 2), p.ench("knockback", 2), p.ench("unbreaking", 3), p.ench("mending", 1));
                break;
            case "minecraft:netherite_pickaxe":
                item = p.createItem(Material.NETHERITE_PICKAXE, p.ench("efficiency", 5), p.ench("unbreaking", 3), p.ench("mending", 1));
                break;
            case "minecraft:netherite_axe":
                item = p.createItem(Material.NETHERITE_AXE, p.ench("sharpness", 5), p.ench("unbreaking", 3), p.ench("mending", 1));
                break;
            case "minecraft:crossbow":
                item = p.createChargedSlowFallingCrossbow();
                break;
            case "minecraft:tipped_arrow":
                item = p.createSlowFallingArrow(amount);
                break;
            case "minecraft:splash_potion":
                // By default just give heal in vanilla, or we can't distinguish speed vs heal easily from material alone.
                // Let's assume heal
                item = p.createSplashHealPotion();
                break;
            default:
                item = ItemStack.builder(mat).amount(amount).build();
                break;
        }
        return item.withAmount(amount);
    }
}
