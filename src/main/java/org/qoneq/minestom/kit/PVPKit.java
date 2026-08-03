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
        return net.minestom.server.item.ItemStack.builder(Material.PAPER)
                .set(DataComponents.ITEM_MODEL, "minecraft:" + icon.name().toLowerCase());
    }

    public boolean isMapDamaging() {
        return this == UHC || this == CRYSTAL;
    }

    public boolean needsFlatMap() {
        return this == SUMO;
    }

    public boolean usesIndependentInstance() {
        return this == UHC || this == CRYSTAL || this == MACE;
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
                kitCustomizationManager.applyLayout(player, this, itemMap);
            }
        }

        io.github.togar2.pvp.enums.Tool.refreshMainHandAttributes(player);

        org.qoneq.minestom.util.FoodPolicy.applyForKit(player, this);
    }

    // ---------------------------------------------------------------
    // Armor
    // ---------------------------------------------------------------
    public boolean isDuelOnly() {
        return false;
    }

    public ItemStack[] getArmor() {
        ItemStack[] armor = new ItemStack[4]; // Helmet, Chest, Legs, Boots
        switch (this) {
            case SWORD:
                // mctiers sword: 풀 다이아, Protection III + Unbreaking III
                for (int i = 0; i < 4; i++) {
                    Material m = switch (i) {
                        case 0 -> Material.DIAMOND_HELMET;
                        case 1 -> Material.DIAMOND_CHESTPLATE;
                        case 2 -> Material.DIAMOND_LEGGINGS;
                        default -> Material.DIAMOND_BOOTS;
                    };
                    armor[i] = createItem(m, ench("protection", 3), ench("unbreaking", 3));
                }
                break;
            case UHC:
                // mctiers uhc 공식 (공식 디스코드 캡처 기반):
                //   - Diamond Helmet (Prot III) — unbreaking 없음
                //   - Diamond Chestplate (Prot II) — unbreaking 없음
                //   - Diamond Leggings (Prot II) — unbreaking 없음
                //   - Diamond Boots (Prot III) — unbreaking 없음
                armor[0] = createItem(Material.DIAMOND_HELMET, ench("protection", 3));
                armor[1] = createItem(Material.DIAMOND_CHESTPLATE, ench("protection", 2));
                armor[2] = createItem(Material.DIAMOND_LEGGINGS, ench("protection", 2));
                armor[3] = createItem(Material.DIAMOND_BOOTS, ench("protection", 3));
                break;
            case AXE:
                // mctiers axe 공식 (공식 디스코드 Testing Kit 캡처 기반):
                //   - Diamond Helmet / Chestplate / Leggings / Boots (전부 무인첸트, 무인첸트)
                for (int i = 0; i < 4; i++) {
                    Material m = switch (i) {
                        case 0 -> Material.DIAMOND_HELMET;
                        case 1 -> Material.DIAMOND_CHESTPLATE;
                        case 2 -> Material.DIAMOND_LEGGINGS;
                        default -> Material.DIAMOND_BOOTS;
                    };
                    armor[i] = createItem(m);
                }
                break;
            case DPOT:
                // mctiers pot 공식 (공식 디스코드 캡처 기반): 풀 다이아,
                //   Protection IV + Unbreaking III (전체 4 piece)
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
                // mctiers nethop: 풀 네더라이트
                //   Prot IV + Unbreaking III + Mending I
                //   부츠: + Feather Falling IV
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
                // mctiers smp: 풀 네더라이트
                //   Prot IV + Unbreaking III + Mending I
                //   부츠: + Feather Falling IV (Boots MUST)
                //   각반: + Swift Sneak 3 (Leggings MUST)
                armor[0] = createItem(Material.NETHERITE_HELMET,
                        ench("protection", 4), ench("unbreaking", 3), ench("mending", 1));
                armor[1] = createItem(Material.NETHERITE_CHESTPLATE,
                        ench("protection", 4), ench("unbreaking", 3), ench("mending", 1));
                armor[2] = createItem(Material.NETHERITE_LEGGINGS,
                        ench("protection", 4), ench("unbreaking", 3), ench("mending", 1),
                        ench("swift_sneak", 3));
                armor[3] = createItem(Material.NETHERITE_BOOTS,
                        ench("protection", 4), ench("unbreaking", 3), ench("mending", 1),
                        ench("feather_falling", 4));
                break;
            case MACE:
                // mctiers Mace: 풀 네더라이트
                //   Prot IV + Mending I (Unbreaking 없음 — Pika-Network 분석 "removing
                //   unbreaking 3 would do that" to match official mctiers Mace 텍스트 기반)
                //   부츠: + Feather Falling IV
                armor[0] = createItem(Material.NETHERITE_HELMET,
                        ench("protection", 4), ench("mending", 1));
                armor[1] = createItem(Material.NETHERITE_CHESTPLATE,
                        ench("protection", 4), ench("mending", 1));
                armor[2] = createItem(Material.NETHERITE_LEGGINGS,
                        ench("protection", 4), ench("mending", 1));
                armor[3] = createItem(Material.NETHERITE_BOOTS,
                        ench("protection", 4), ench("mending", 1),
                        ench("feather_falling", 4));
                break;
            case CRYSTAL:
                // 커스텀 crystal PvP (공식 베스트핸드 기반)
                //   헬멧: Prot IV + Unbreaking III + Mending I + Respiration III + Aqua Affinity I
                //   흉갑: Prot IV + Unbreaking III + Mending I
                //   각반: Blast Protection IV + Unbreaking III + Mending I
                //   부츠: Prot IV + Unbreaking III + Mending I + Feather Falling IV + Depth Strider III + Soul Speed III
                armor[0] = createItem(Material.NETHERITE_HELMET,
                        ench("protection", 4), ench("unbreaking", 3), ench("mending", 1),
                        ench("respiration", 3), ench("aqua_affinity", 1));
                armor[1] = createItem(Material.NETHERITE_CHESTPLATE,
                        ench("protection", 4), ench("unbreaking", 3), ench("mending", 1));
                armor[2] = createItem(Material.NETHERITE_LEGGINGS,
                        ench("blast_protection", 4), ench("unbreaking", 3), ench("mending", 1));
                armor[3] = createItem(Material.NETHERITE_BOOTS,
                        ench("protection", 4), ench("unbreaking", 3), ench("mending", 1),
                        ench("feather_falling", 4), ench("depth_strider", 3), ench("soul_speed", 3));
                break;
            case ONEHIT:
            case SUMO:
                // No armor
                break;
        }
        return armor;
    }

    // ---------------------------------------------------------------
    // Off-hand
    // ---------------------------------------------------------------
    public ItemStack getOffHand() {
        switch (this) {
            case SWORD:
                return null;
            case AXE:
                // mctiers axe 공식: Shield (무인첸트)
                return createItem(Material.SHIELD);
            case UHC:
                // mctiers uhc 공식: Shield (무인첸트)
                return createItem(Material.SHIELD);
            case DPOT:
                // mctiers pot 공식: 오프핸드 없음 (인벤토리 36슬롯에 5 Steak 포함,
                // 36칸 전부 메인 인벤토리 사용)
                return null;
            case NPOT:
                // mctiers nethop: 노치사과 ×64
                return ItemStack.builder(Material.ENCHANTED_GOLDEN_APPLE).amount(64).build();
            case SMP:
                // mctiers smp: Shield (Unbreaking 3, Mending)
                return createItem(Material.SHIELD, ench("unbreaking", 3), ench("mending", 1));
            case MACE:
            case CRYSTAL:
                // mctiers mace: 토템 / crystal: 토템
                return createItem(Material.TOTEM_OF_UNDYING);
            case ONEHIT:
            case SUMO:
            default:
                return null;
        }
    }

    // ---------------------------------------------------------------
    // Inventory (slots 0–35)
    // ---------------------------------------------------------------
    public ItemStack[] getItems() {
        ItemStack[] items = new ItemStack[36];

        switch (this) {
            case SWORD:
                // mctiers sword: 무인첸트 다이아몬드 소드 1개
                items[0] = createItem(Material.DIAMOND_SWORD);
                break;

            case AXE:
                // mctiers axe 공식 (공식 디스코드 Testing Kit 캡처 + mctiers.com 핫바 이미지 1:1):
                //   핫바 0-4 (이미지 매칭):
                //     0: Diamond Sword
                //     1: Diamond Axe
                //     2: Bow
                //     3: Crossbow
                //     4: 6 Arrows
                //   나머지 5-35: 비어있음
                //   오프핸드: Shield
                items[0] = createItem(Material.DIAMOND_SWORD);
                items[1] = createItem(Material.DIAMOND_AXE);
                items[2] = createItem(Material.BOW);
                items[3] = createItem(Material.CROSSBOW);
                items[4] = ItemStack.builder(Material.ARROW).amount(6).build();
                break;

            case DPOT:
                // mctiers pot 공식 (공식 디스코드 캡처 기반):
                //   - Sharpness V (다이아몬드 소드)
                //   - Protection IV + Unbreaking III (전체 4 piece 다이아)
                //   - 5 Steak
                //   - 26 Instant Health II Potions (Splash, 1:30)
                //   - 3 sets of buffs: 1:30 Strength II, 1:30 Speed II, 1:30 Regeneration I
                //   - All Damage Boosted by 33% (modifier, 전 아이템에 적용)
                items[0] = applyDpotDamageModifier(
                        createItem(Material.DIAMOND_SWORD, ench("sharpness", 5)));
                for (int i = 1; i <= 5; i++) items[i] = ItemStack.builder(Material.COOKED_BEEF).build();
                for (int i = 6; i <= 31; i++) items[i] = createSplashHealPotion();
                items[32] = createSplashStrengthPotion();
                items[33] = createSplashSpeedPotion();
                items[34] = createSplashRegenLongPotion();
                // items[35] 비어있음 (총 36 = 1 sword + 5 steak + 26 heal + 3 buff)
                break;

            case NPOT:
                // mctiers nethop:
                //   슬롯 0: 네더 소드 (Sharp V + Fire Aspect II + Unbreaking III + Mending I)
                //   슬롯 1-7: Heal II ×7
                //   슬롯 8:   Strength II
                //   슬롯 9-14: Heal ×6
                //   슬롯 15-17: Strength ×3
                //   슬롯 18-23: Heal ×6
                //   슬롯 24-26: Strength ×3
                //   슬롯 27-31: Heal ×5
                //   슬롯 32: Strength
                //   슬롯 33: Speed II
                //   슬롯 34-35: 토템 ×2
                //   합계: 1 sword + 24 heal + 8 strength + 1 speed + 2 totem
                items[0] = createItem(Material.NETHERITE_SWORD,
                        ench("sharpness", 5), ench("fire_aspect", 2),
                        ench("unbreaking", 3), ench("mending", 1));
                for (int i = 1; i <= 7; i++) items[i] = createSplashHealPotion();
                items[8] = createSplashStrengthPotion();

                for (int i = 9; i <= 14; i++) items[i] = createSplashHealPotion();
                items[15] = createSplashStrengthPotion();
                items[16] = createSplashStrengthPotion();
                items[17] = createSplashStrengthPotion();

                for (int i = 18; i <= 23; i++) items[i] = createSplashHealPotion();
                items[24] = createSplashStrengthPotion();
                items[25] = createSplashStrengthPotion();
                items[26] = createSplashStrengthPotion();

                for (int i = 27; i <= 31; i++) items[i] = createSplashHealPotion();
                items[32] = createSplashStrengthPotion();
                items[33] = createSplashSpeedPotion();
                items[34] = createItem(Material.TOTEM_OF_UNDYING);
                items[35] = createItem(Material.TOTEM_OF_UNDYING);
                break;

            case UHC:
                // mctiers uhc 공식 (공식 디스코드 캡처 + mctiers.com 핫바 이미지 1:1):
                //   핫바 0-8 (mctiers.com 공식 이미지 매칭):
                //     0: Diamond Sword (Sharpness III)
                //     1: Diamond Axe (Efficiency 3)
                //     2: Oak Plank ×64 (Stack 1 of 2)
                //     3: Notch Apple ×8 (= 8 Golden Apples)
                //     4: Water Bucket (1 of 4)
                //     5: Lava Bucket (1 of 2)
                //     6: Diamond Pickaxe (Efficiency III)
                //     7: Oak Plank ×64 (Stack 2 of 2)
                //     8: Cobweb ×8 (1 of 8)
                //   인벤토리 9-26 (공식 디코 캡처 — Bow/Crossbow/Arrows + 추가 자원):
                //     9-11: Water Bucket ×3 (총 4 buckets)
                //     12: Lava Bucket (총 2 buckets)
                //     13: Bow (Power I)
                //     14: Crossbow (Piercing I)
                //     15: 10 Arrows
                //     16-23: 8 Golden Heads ×8 (커스텀) — 공식 "2 Golden Heads"는 표기 그대로
                //            2개로 변경 (각 1개 카운트로 2 슬롯 점유)
                //   인벤토리 24-32 (남은 Cobweb ×7):
                //     24-30: Cobweb ×7 (총 8 = 1 + 7)
                //   인벤토리 33-35: 비어있음
                items[0] = createItem(Material.DIAMOND_SWORD, ench("sharpness", 3));
                items[1] = createItem(Material.DIAMOND_AXE, ench("efficiency", 3));
                items[2] = ItemStack.builder(Material.OAK_PLANKS).amount(64).build();
                items[3] = ItemStack.builder(Material.ENCHANTED_GOLDEN_APPLE).amount(8).build();
                items[4] = createItem(Material.WATER_BUCKET);
                items[5] = createItem(Material.LAVA_BUCKET);
                items[6] = createItem(Material.DIAMOND_PICKAXE, ench("efficiency", 3));
                items[7] = ItemStack.builder(Material.OAK_PLANKS).amount(64).build();
                items[8] = ItemStack.builder(Material.COBWEB).amount(8).build();
                for (int i = 9; i <= 11; i++) items[i] = createItem(Material.WATER_BUCKET);
                items[12] = createItem(Material.LAVA_BUCKET);
                items[13] = createItem(Material.BOW, ench("power", 1));
                items[14] = createItem(Material.CROSSBOW, ench("piercing", 1));
                items[15] = ItemStack.builder(Material.ARROW).amount(10).build();
                items[16] = createGoldenHead();
                items[17] = createGoldenHead();
                for (int i = 18; i <= 24; i++) items[i] = ItemStack.builder(Material.COBWEB).build();
                // items[25-35] 비어있음 (총 36 - 1 sword - 1 axe - 1 plank×2 - 1 gap - 4 water - 1 lava
                // - 1 pickaxe - 8 cobweb - 1 bow - 1 crossbow - 10 arrows - 2 head = 13개 점유, 23 비움.
                // 공식 디코 캡처 13개 + 슬롯 11-12 = 23개 점유. 위 18-24는 7 cobweb이라
                // 총 8 cobweb 맞음 (1 at slot 8 + 7 at 18-24).)
                break;

            case SMP:
                // mctiers smp 공식 (공식 디스코드 Testing Kit 캡처 기반):
                //   - Netherite Sword (Sharp 5, Fire Aspect 2, Sweeping Edge 3)
                //   - Netherite Sword (Sharp 5, Fire Aspect 2, Sweeping Edge 3, Knockback 1)
                //   - Netherite Axe (Sharpness 5)
                //   - 1 Stack of Bottles O' Enchanting (XP 보틀 ×64)
                //   - 2 Stacks of Golden Apples (Enchanted Golden Apple ×128)
                //   - 2 Stacks of Ender Pearls (×128 = 16 × 8 stacks? 보통 1 stack = 64 또는 16. 공식은 "2 Stacks" 표기만)
                //   - Shield (Unbreaking 3, Mending)
                //   - 12 Strength II Potions
                //   - 12 Speed II Potions
                //   - 3 Fire Resistance Potions (8 Minute)
                //   - 1 Totem of Undying
                items[0] = createItem(Material.NETHERITE_SWORD,
                        ench("sharpness", 5), ench("fire_aspect", 2),
                        ench("sweeping_edge", 3));
                items[1] = createItem(Material.NETHERITE_SWORD,
                        ench("sharpness", 5), ench("fire_aspect", 2),
                        ench("sweeping_edge", 3), ench("knockback", 1));
                items[2] = createItem(Material.NETHERITE_AXE,
                        ench("sharpness", 5));
                items[3] = ItemStack.builder(Material.EXPERIENCE_BOTTLE).amount(64).build();
                items[4] = ItemStack.builder(Material.ENCHANTED_GOLDEN_APPLE).amount(64).build();
                items[5] = ItemStack.builder(Material.ENCHANTED_GOLDEN_APPLE).amount(64).build();
                items[6] = ItemStack.builder(Material.ENDER_PEARL).amount(16).build();
                items[7] = ItemStack.builder(Material.ENDER_PEARL).amount(16).build();
                // 8-19: 12 Strength II Potions
                for (int i = 8; i <= 13; i++) items[i] = createSplashStrengthPotion();
                for (int i = 14; i <= 19; i++) items[i] = createSplashStrengthPotion();
                // 20-31: 12 Speed II Potions
                for (int i = 20; i <= 25; i++) items[i] = createSplashSpeedPotion();
                for (int i = 26; i <= 31; i++) items[i] = createSplashSpeedPotion();
                // 32-34: 3 Fire Resistance Potions (8 Minute = LONG_FIRE_RESISTANCE)
                items[32] = createSplashFireResPotion();
                items[33] = createSplashFireResPotion();
                items[34] = createSplashFireResPotion();
                items[35] = createItem(Material.TOTEM_OF_UNDYING);
                break;

            case MACE:
                // mctiers mace:
                //   0: 엔더 진주 ×16
                //   1-7: Strength II (1:30) ×7
                //   8: Shulker Box (14× Speed II + 13× Strength II, 1:30 splash)
                //   9: 엔더 진주 ×16
                //   10-16: Speed II (1:30) ×7
                //   17: 노치사과 ×64
                //   18: 엔더 진주 ×16
                //   19-24: Strength/Speed 번갈아 ×6
                //   25: Wind Charge ×64
                //   26: Elytra (Unbreaking III + Mending I)
                //   27: 네더 소드 (Sharp V + Unbreaking III + Mending I)
                //   28: 네더 도끼 (Sharp V + Unbreaking III + Mending I)
                //   29: 엔더 진주 ×16
                //   30: 노치사과 ×64
                //   31: Elytra (Unbreaking III + Mending I) — 2nd
                //   32: Wind Charge ×64 — 2nd
                //   33: Mace (Density V + Wind Burst I + Unbreaking III + Mending I)
                //   34: Mace (Breach IV + Unbreaking III + Mending I)
                //   35: 방패 (Unbreaking III + Mending I)
                items[0] = ItemStack.builder(Material.ENDER_PEARL).amount(16).build();
                for (int i = 1; i <= 7; i++) items[i] = createSplashStrengthPotion();
                items[8] = createPotionShulkerBox();
                items[9] = ItemStack.builder(Material.ENDER_PEARL).amount(16).build();
                for (int i = 10; i <= 16; i++) items[i] = createSplashSpeedPotion();
                items[17] = ItemStack.builder(Material.ENCHANTED_GOLDEN_APPLE).amount(64).build();
                items[18] = ItemStack.builder(Material.ENDER_PEARL).amount(16).build();
                // 19-24: str/spd alternating (4 str, 3 spd)
                for (int i = 19; i <= 24; i++) {
                    items[i] = (i % 2 == 0) ? createSplashSpeedPotion() : createSplashStrengthPotion();
                }
                items[25] = ItemStack.builder(Material.WIND_CHARGE).amount(64).build();
                items[26] = createItem(Material.ELYTRA, ench("unbreaking", 3), ench("mending", 1));
                items[27] = createItem(Material.NETHERITE_SWORD,
                        ench("sharpness", 5), ench("unbreaking", 3), ench("mending", 1));
                items[28] = createItem(Material.NETHERITE_AXE,
                        ench("sharpness", 5), ench("unbreaking", 3), ench("mending", 1));
                items[29] = ItemStack.builder(Material.ENDER_PEARL).amount(16).build();
                items[30] = ItemStack.builder(Material.ENCHANTED_GOLDEN_APPLE).amount(64).build();
                items[31] = createItem(Material.ELYTRA, ench("unbreaking", 3), ench("mending", 1));
                items[32] = ItemStack.builder(Material.WIND_CHARGE).amount(64).build();
                items[33] = createItem(Material.MACE,
                        ench("density", 5), ench("wind_burst", 1),
                        ench("unbreaking", 3), ench("mending", 1));
                items[34] = createItem(Material.MACE,
                        ench("breach", 4), ench("unbreaking", 3), ench("mending", 1));
                items[35] = createItem(Material.SHIELD, ench("unbreaking", 3), ench("mending", 1));
                break;

            case CRYSTAL:
                // 커스텀 crystal PvP (공식 베스트핸드 풀세트 기반)
                items[0] = createItem(Material.NETHERITE_SWORD,
                        ench("sharpness", 5), ench("unbreaking", 3), ench("mending", 1),
                        ench("sweeping_edge", 3), ench("knockback", 1));
                items[1] = ItemStack.builder(Material.END_CRYSTAL).amount(64).build();
                items[2] = ItemStack.builder(Material.OBSIDIAN).amount(64).build();
                items[3] = ItemStack.builder(Material.RESPAWN_ANCHOR).amount(64).build();
                items[4] = ItemStack.builder(Material.GLOWSTONE).amount(64).build();
                items[5] = ItemStack.builder(Material.GOLDEN_APPLE).amount(64).build();
                items[6] = createItem(Material.NETHERITE_PICKAXE,
                        ench("efficiency", 5), ench("unbreaking", 3),
                        ench("mending", 1), ench("fortune", 3));
                items[7] = createItem(Material.TOTEM_OF_UNDYING);
                items[8] = ItemStack.builder(Material.ENDER_PEARL).amount(16).build();
                items[9] = createItem(Material.SHIELD, ench("unbreaking", 3), ench("mending", 1));
                items[10] = createItem(Material.NETHERITE_AXE,
                        ench("sharpness", 5), ench("unbreaking", 3), ench("mending", 1));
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
                
            case ONEHIT:
                items[0] = createItem(Material.DIAMOND_SWORD);
                break;
                
            case SUMO:
                // No items, bare hands only
                break;
        }

        return items;
    }

    // ---------------------------------------------------------------
    // Item / Enchant helpers
    // ---------------------------------------------------------------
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

    // ---------------------------------------------------------------
    // Potion helpers (모두 공식 1:30 / Strong II)
    // ---------------------------------------------------------------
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
     * mctiers 공식 DPOT 킷의 글로벌 modifier "All Damage Boosted by 33%".
     * 인벤토리 0번 슬롯(다이아몬드 소드) MAIN_HAND에 ATTACK_DAMAGE × 0.33
     * ADD_MULTIPLIED_BASE 부착. 다이아몬드 소드를 들고 싸우는 한 인앱에서 33%
     * 추가 데미지로 동작함. (갑옷 4장에는 부착하지 않음 — 공식 캡처는 단일 글로벌
     * modifier로 표기되어 있고, 5번 부착 시 누적되어 너무 커지므로 소드 1개에만 부착)
     *
     * <p>Minestom의 {@code Attributes.ATTACK_DAMAGE} 상수가 package-private라
     * reflection으로 한 번 캐시해서 사용.
     */
    private static final Attribute ATTACK_DAMAGE_ATTR = resolveAttackDamageAttribute();

    private static Attribute resolveAttackDamageAttribute() {
        try {
            Class<?> attrsClass = Class.forName("net.minestom.server.entity.attribute.Attributes");
            java.lang.reflect.Field f = attrsClass.getDeclaredField("ATTACK_DAMAGE");
            f.setAccessible(true);
            return (Attribute) f.get(null);
        } catch (ReflectiveOperationException e) {
            throw new IllegalStateException(
                    "Cannot resolve Attributes.ATTACK_DAMAGE via reflection", e);
        }
    }

    private ItemStack applyDpotDamageModifier(ItemStack sword) {
        AttributeModifier mod = new AttributeModifier(
                "mctiers:pot/all_damage_boosted_33",
                0.33,
                AttributeOperation.ADD_MULTIPLIED_BASE);
        AttributeList list = new AttributeList(new AttributeList.Modifier(
                ATTACK_DAMAGE_ATTR, mod, EquipmentSlotGroup.MAIN_HAND));
        return sword.with(DataComponents.ATTRIBUTE_MODIFIERS, list);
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

    // ---------------------------------------------------------------
    // Misc helpers
    // ---------------------------------------------------------------
    public boolean hasFood() {
        return this == DPOT || this == NPOT || this == UHC || this == SMP || this == MACE || this == CRYSTAL;
    }

    public boolean hasPotion() {
        return this == DPOT || this == NPOT || this == MACE;
    }
}
