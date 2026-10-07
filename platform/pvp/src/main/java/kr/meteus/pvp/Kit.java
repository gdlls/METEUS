package kr.meteus.pvp;

import java.util.HashSet;
import java.util.Locale;
import java.util.Map;
import java.util.Optional;
import java.util.Set;
import org.bukkit.Material;
import org.bukkit.block.ShulkerBox;
import org.bukkit.enchantments.Enchantment;
import org.bukkit.entity.Player;
import org.bukkit.inventory.ItemStack;
import org.bukkit.inventory.meta.BlockStateMeta;
import org.bukkit.inventory.meta.CrossbowMeta;
import org.bukkit.inventory.meta.PotionMeta;
import org.bukkit.potion.PotionType;

/**
 * The PvP server's eleven kits (mcpvp.club layouts), item for item. A player's layout moves items
 * between slots (original slot -> chosen slot, 36 = off hand); items it does not mention keep
 * their default place or fill the first free slot.
 */
public enum Kit {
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
    SUMO("Sumo", Material.SLIME_BLOCK),
    COMBO("Combo", Material.ENCHANTED_GOLDEN_APPLE);

    public static final int OFF_HAND = 36;

    private final String display;
    private final Material icon;
    private volatile ItemStack[] armor;
    private volatile ItemStack offHand;
    private volatile ItemStack[] items;

    Kit(String display, Material icon) {
        this.display = display;
        this.icon = icon;
    }

    public String display() { return display; }

    public Material icon() { return icon; }

    public String id() { return name().toLowerCase(Locale.ROOT); }

    /** Rating mode of this kit ("pvp:sword"). */
    public String mode() { return "pvp:" + id(); }

    /** Kits whose fights change the map (blocks may be placed and broken in their arena). */
    public boolean mapDamaging() { return this == UHC || this == CRYSTAL || this == VANILLA; }

    /** Kits that fight in their own arena instead of where FFA players stand. */
    public boolean ownArena() { return this == UHC || this == CRYSTAL || this == VANILLA || this == MACE || this == SUMO || this == COMBO; }

    public boolean hasFood() {
        return this == DPOT || this == NPOT || this == UHC || this == SMP || this == MACE || this == CRYSTAL || this == VANILLA || this == COMBO;
    }

    public boolean naturalRegeneration() {
        return this == DPOT || this == NPOT || this == SMP || this == MACE || this == CRYSTAL || this == VANILLA || this == COMBO;
    }

    public static Optional<Kit> byId(String id) {
        if (id == null) return Optional.empty();
        for (Kit kit : values()) {
            if (kit.name().equalsIgnoreCase(id) || kit.display.equalsIgnoreCase(id)) return Optional.of(kit);
        }
        return Optional.empty();
    }

    // ---- applying ---------------------------------------------------------------------------------

    public void apply(Player player, Map<Integer, Integer> layout) {
        player.getInventory().clear();
        player.getEquipment().clear();
        ItemStack[] a = armor();
        player.getEquipment().setHelmet(copy(a[0]));
        player.getEquipment().setChestplate(copy(a[1]));
        player.getEquipment().setLeggings(copy(a[2]));
        player.getEquipment().setBoots(copy(a[3]));
        ItemStack off = offHand();
        ItemStack[] list = items();
        if (layout == null || layout.isEmpty()) {
            if (off != null) player.getEquipment().setItemInOffHand(off.clone());
            for (int i = 0; i < list.length; i++) if (list[i] != null) player.getInventory().setItem(i, list[i].clone());
        } else {
            applyLayout(player, off, list, layout);
        }
        player.setHealth(20.0);
        player.setFireTicks(0);
        player.clearActivePotionEffects();
        Food.apply(player, this);
        if (this == COMBO) Combo.apply(player);
        else Combo.reset(player);
    }

    private static ItemStack copy(ItemStack item) {
        return item == null ? null : item.clone();
    }

    private static void applyLayout(Player player, ItemStack off, ItemStack[] list, Map<Integer, Integer> layout) {
        boolean[] used = new boolean[36];
        boolean offUsed = false;
        Set<Integer> placed = new HashSet<>();
        for (var e : layout.entrySet()) {
            int from = e.getKey(), to = e.getValue();
            ItemStack item = from == OFF_HAND ? copy(off) : from >= 0 && from < list.length ? copy(list[from]) : null;
            if (item == null) continue;
            if (to == OFF_HAND && !offUsed) {
                player.getEquipment().setItemInOffHand(item);
                offUsed = true;
                placed.add(from);
            } else if (to >= 0 && to < 36 && !used[to]) {
                player.getInventory().setItem(to, item);
                used[to] = true;
                placed.add(from);
            }
        }
        int next = 0;
        for (int from = 0; from < list.length; from++) {
            if (list[from] == null || placed.contains(from)) continue;
            while (next < 36 && used[next]) next++;
            if (next < 36) {
                player.getInventory().setItem(next, list[from].clone());
                used[next] = true;
            }
        }
        if (off != null && !placed.contains(OFF_HAND) && !offUsed) player.getEquipment().setItemInOffHand(off.clone());
    }

    // ---- contents (built once) --------------------------------------------------------------------

    public ItemStack[] armor() {
        ItemStack[] result = armor;
        if (result == null) armor = result = computeArmor();
        return result;
    }

    public ItemStack offHand() {
        ItemStack result = offHand;
        if (result == null && this != ONEHIT && this != SUMO && this != SWORD) offHand = result = computeOffHand();
        return result;
    }

    public ItemStack[] items() {
        ItemStack[] result = items;
        if (result == null) items = result = computeItems();
        return result;
    }

    private static ItemStack item(Material material, Object... enchants) {
        ItemStack stack = new ItemStack(material);
        for (int i = 0; i < enchants.length; i += 2) stack.addUnsafeEnchantment((Enchantment) enchants[i], (int) enchants[i + 1]);
        return stack;
    }

    private ItemStack[] computeArmor() {
        ItemStack[] a = new ItemStack[4];
        switch (this) {
            case SWORD -> {
                a[0] = item(Material.DIAMOND_HELMET, Enchantment.UNBREAKING, 3, Enchantment.PROTECTION, 4);
                a[1] = item(Material.DIAMOND_CHESTPLATE, Enchantment.UNBREAKING, 3, Enchantment.PROTECTION, 4);
                a[2] = item(Material.DIAMOND_LEGGINGS, Enchantment.UNBREAKING, 3, Enchantment.PROTECTION, 3);
                a[3] = item(Material.DIAMOND_BOOTS, Enchantment.UNBREAKING, 3, Enchantment.PROTECTION, 3);
            }
            case AXE -> {
                a[0] = new ItemStack(Material.DIAMOND_HELMET);
                a[1] = new ItemStack(Material.DIAMOND_CHESTPLATE);
                a[2] = new ItemStack(Material.DIAMOND_LEGGINGS);
                a[3] = new ItemStack(Material.DIAMOND_BOOTS);
            }
            case COMBO -> {
                // McDuels Combo: Protection IV diamond, Feather Falling IV boots.
                Material[] m = {Material.DIAMOND_HELMET, Material.DIAMOND_CHESTPLATE, Material.DIAMOND_LEGGINGS, Material.DIAMOND_BOOTS};
                for (int i = 0; i < 4; i++) a[i] = item(m[i], Enchantment.PROTECTION, 4, Enchantment.UNBREAKING, 3);
                a[3].addUnsafeEnchantment(Enchantment.FEATHER_FALLING, 4);
            }
            case DPOT -> {
                Material[] m = {Material.DIAMOND_HELMET, Material.DIAMOND_CHESTPLATE, Material.DIAMOND_LEGGINGS, Material.DIAMOND_BOOTS};
                for (int i = 0; i < 4; i++) a[i] = item(m[i], Enchantment.PROTECTION, 4, Enchantment.UNBREAKING, 3);
            }
            case NPOT -> {
                Material[] m = {Material.NETHERITE_HELMET, Material.NETHERITE_CHESTPLATE, Material.NETHERITE_LEGGINGS, Material.NETHERITE_BOOTS};
                for (int i = 0; i < 4; i++) a[i] = item(m[i], Enchantment.PROTECTION, 4, Enchantment.UNBREAKING, 3, Enchantment.MENDING, 1);
            }
            case UHC -> {
                a[0] = item(Material.DIAMOND_HELMET, Enchantment.PROTECTION, 3);
                a[1] = item(Material.DIAMOND_CHESTPLATE, Enchantment.PROTECTION, 2);
                a[2] = item(Material.DIAMOND_LEGGINGS, Enchantment.PROTECTION, 2);
                a[3] = item(Material.DIAMOND_BOOTS, Enchantment.PROTECTION, 2);
            }
            case SMP, CRYSTAL, VANILLA -> {
                a[0] = item(Material.NETHERITE_HELMET, Enchantment.PROTECTION, 4, Enchantment.RESPIRATION, 3, Enchantment.AQUA_AFFINITY, 1,
                    Enchantment.UNBREAKING, 3, Enchantment.MENDING, 1);
                a[1] = item(Material.NETHERITE_CHESTPLATE, Enchantment.PROTECTION, 4, Enchantment.UNBREAKING, 3, Enchantment.MENDING, 1);
                a[2] = item(Material.NETHERITE_LEGGINGS, Enchantment.PROTECTION, 4, Enchantment.SWIFT_SNEAK, 3, Enchantment.UNBREAKING, 3,
                    Enchantment.MENDING, 1);
                a[3] = item(Material.NETHERITE_BOOTS, Enchantment.PROTECTION, 4, Enchantment.FEATHER_FALLING, 4, Enchantment.SOUL_SPEED, 3,
                    Enchantment.DEPTH_STRIDER, 3, Enchantment.UNBREAKING, 3, Enchantment.MENDING, 1);
            }
            case MACE -> {
                a[0] = item(Material.NETHERITE_HELMET, Enchantment.PROTECTION, 4);
                a[1] = item(Material.NETHERITE_CHESTPLATE, Enchantment.PROTECTION, 4);
                a[2] = item(Material.NETHERITE_LEGGINGS, Enchantment.PROTECTION, 4);
                a[3] = item(Material.NETHERITE_BOOTS, Enchantment.PROTECTION, 4, Enchantment.FEATHER_FALLING, 4);
            }
            default -> { }
        }
        return a;
    }

    private ItemStack computeOffHand() {
        return switch (this) {
            case AXE, UHC -> new ItemStack(Material.SHIELD);
            case DPOT -> new ItemStack(Material.COOKED_BEEF, 5);
            case NPOT -> new ItemStack(Material.GOLDEN_APPLE, 64);
            case MACE, CRYSTAL, VANILLA -> new ItemStack(Material.TOTEM_OF_UNDYING);
            case SMP -> item(Material.SHIELD, Enchantment.UNBREAKING, 3, Enchantment.MENDING, 1);
            default -> null;
        };
    }

    private ItemStack[] computeItems() {
        ItemStack[] i = new ItemStack[36];
        switch (this) {
            case SWORD -> i[0] = item(Material.DIAMOND_SWORD, Enchantment.UNBREAKING, 3);
            case AXE -> {
                i[0] = new ItemStack(Material.DIAMOND_SWORD);
                i[1] = new ItemStack(Material.DIAMOND_AXE);
                i[2] = new ItemStack(Material.BOW);
                i[3] = new ItemStack(Material.CROSSBOW);
                i[8] = new ItemStack(Material.ARROW, 6);
            }
            case DPOT -> {
                ItemStack heal = splash(PotionType.STRONG_HEALING), speed = splash(PotionType.STRONG_SWIFTNESS);
                ItemStack str = splash(PotionType.STRONG_STRENGTH), regen = splash(PotionType.REGENERATION);
                i[0] = item(Material.DIAMOND_SWORD, Enchantment.SHARPNESS, 5, Enchantment.SWEEPING_EDGE, 3, Enchantment.UNBREAKING, 3);
                for (int s = 1; s <= 8; s++) i[s] = heal;
                for (int row = 9; row <= 27; row += 9) {
                    for (int s = row; s <= row + 5; s++) i[s] = heal;
                    i[row + 6] = speed;
                    i[row + 7] = str;
                    i[row + 8] = regen;
                }
            }
            case NPOT -> {
                ItemStack heal = splash(PotionType.STRONG_HEALING), speed = splash(PotionType.STRONG_SWIFTNESS), str = splash(PotionType.STRONG_STRENGTH);
                i[0] = item(Material.NETHERITE_SWORD, Enchantment.SHARPNESS, 5, Enchantment.SWEEPING_EDGE, 3, Enchantment.UNBREAKING, 3);
                for (int s = 1; s <= 7; s++) i[s] = heal;
                i[8] = new ItemStack(Material.TOTEM_OF_UNDYING);
                for (int s = 9; s <= 13; s++) i[s] = heal;
                for (int s = 14; s <= 17; s++) i[s] = str;
                for (int s = 18; s <= 22; s++) i[s] = heal;
                for (int s = 23; s <= 26; s++) i[s] = speed;
                for (int s = 27; s <= 33; s++) i[s] = heal;
                i[34] = new ItemStack(Material.EXPERIENCE_BOTTLE, 64);
                i[35] = new ItemStack(Material.TOTEM_OF_UNDYING);
            }
            case UHC -> {
                i[0] = item(Material.DIAMOND_SWORD, Enchantment.SHARPNESS, 3);
                i[1] = item(Material.DIAMOND_AXE, Enchantment.EFFICIENCY, 3);
                i[2] = new ItemStack(Material.GOLDEN_APPLE, 8);
                i[3] = new ItemStack(Material.PLAYER_HEAD, 2);
                i[4] = new ItemStack(Material.OAK_PLANKS, 64);
                i[5] = new ItemStack(Material.WATER_BUCKET);
                i[6] = new ItemStack(Material.LAVA_BUCKET);
                i[7] = crossbow(new ItemStack(Material.ARROW), Enchantment.PIERCING, 1);
                i[8] = new ItemStack(Material.COBWEB, 8);
                i[12] = new ItemStack(Material.WATER_BUCKET);
                i[13] = new ItemStack(Material.WATER_BUCKET);
                i[14] = new ItemStack(Material.WATER_BUCKET);
                i[17] = new ItemStack(Material.ARROW, 10);
                i[22] = new ItemStack(Material.LAVA_BUCKET);
                i[26] = item(Material.BOW, Enchantment.POWER, 1);
                i[31] = item(Material.DIAMOND_PICKAXE, Enchantment.EFFICIENCY, 3);
                i[35] = new ItemStack(Material.OAK_PLANKS, 64);
            }
            case SMP -> {
                ItemStack str = splash(PotionType.STRONG_STRENGTH), speed = splash(PotionType.STRONG_SWIFTNESS), fire = splash(PotionType.LONG_FIRE_RESISTANCE);
                i[0] = item(Material.NETHERITE_SWORD, Enchantment.SHARPNESS, 5, Enchantment.SWEEPING_EDGE, 3, Enchantment.FIRE_ASPECT, 2,
                    Enchantment.KNOCKBACK, 1, Enchantment.UNBREAKING, 3);
                i[1] = new ItemStack(Material.ENDER_PEARL, 16);
                i[2] = new ItemStack(Material.GOLDEN_APPLE, 64);
                i[3] = item(Material.NETHERITE_AXE, Enchantment.SHARPNESS, 5, Enchantment.EFFICIENCY, 5, Enchantment.UNBREAKING, 3);
                i[4] = new ItemStack(Material.EXPERIENCE_BOTTLE, 64);
                i[5] = str;
                i[6] = speed;
                i[7] = fire;
                i[8] = new ItemStack(Material.TOTEM_OF_UNDYING);
                i[27] = item(Material.NETHERITE_SWORD, Enchantment.SHARPNESS, 5, Enchantment.SWEEPING_EDGE, 3, Enchantment.FIRE_ASPECT, 2,
                    Enchantment.UNBREAKING, 3);
                i[28] = new ItemStack(Material.ENDER_PEARL, 16);
                i[29] = new ItemStack(Material.GOLDEN_APPLE, 64);
                i[30] = str;
                i[31] = str;
                i[32] = speed;
                i[33] = speed;
                i[34] = fire;
                i[35] = fire;
            }
            case MACE -> {
                ItemStack str = splash(PotionType.STRONG_STRENGTH), speed = splash(PotionType.STRONG_SWIFTNESS);
                i[0] = item(Material.NETHERITE_SWORD, Enchantment.SHARPNESS, 5, Enchantment.UNBREAKING, 3);
                i[1] = item(Material.NETHERITE_AXE, Enchantment.SHARPNESS, 5, Enchantment.UNBREAKING, 3);
                i[2] = new ItemStack(Material.ENDER_PEARL, 16);
                i[3] = new ItemStack(Material.GOLDEN_APPLE, 64);
                i[4] = new ItemStack(Material.WIND_CHARGE, 64);
                i[5] = new ItemStack(Material.ELYTRA);
                i[6] = item(Material.MACE, Enchantment.BREACH, 4, Enchantment.UNBREAKING, 3);
                i[7] = item(Material.MACE, Enchantment.WIND_BURST, 1, Enchantment.DENSITY, 5, Enchantment.UNBREAKING, 3);
                i[8] = item(Material.SHIELD, Enchantment.UNBREAKING, 3, Enchantment.MENDING, 1);
                i[9] = new ItemStack(Material.WIND_CHARGE, 64);
                for (int s = 10; s <= 16; s++) i[s] = str;
                i[17] = shulker(speed, str);
                i[18] = new ItemStack(Material.ENDER_PEARL, 16);
                for (int s = 19; s <= 25; s++) i[s] = speed;
                i[26] = new ItemStack(Material.GOLDEN_APPLE, 64);
                i[27] = new ItemStack(Material.ENDER_PEARL, 16);
                for (int s = 28; s <= 31; s++) i[s] = str;
                for (int s = 32; s <= 34; s++) i[s] = speed;
                i[35] = new ItemStack(Material.TOTEM_OF_UNDYING);
            }
            case CRYSTAL, VANILLA -> {
                ItemStack totem = new ItemStack(Material.TOTEM_OF_UNDYING), pearl = new ItemStack(Material.ENDER_PEARL, 16);
                i[0] = item(Material.NETHERITE_SWORD, Enchantment.SHARPNESS, 5, Enchantment.SWEEPING_EDGE, 3, Enchantment.KNOCKBACK, 1,
                    Enchantment.UNBREAKING, 3);
                i[1] = new ItemStack(Material.GOLDEN_APPLE, 64);
                i[2] = new ItemStack(Material.OBSIDIAN, 64);
                i[3] = new ItemStack(Material.END_CRYSTAL, 64);
                i[4] = new ItemStack(Material.RESPAWN_ANCHOR, 64);
                i[5] = new ItemStack(Material.GLOWSTONE, 64);
                i[6] = crossbow(tipped(PotionType.SLOW_FALLING, 1), Enchantment.MULTISHOT, 1, Enchantment.QUICK_CHARGE, 3, Enchantment.UNBREAKING, 3);
                i[7] = totem;
                i[8] = totem;
                i[9] = pearl;
                i[10] = pearl;
                for (int s = 11; s <= 16; s++) i[s] = totem;
                i[17] = item(Material.NETHERITE_AXE, Enchantment.SHARPNESS, 5, Enchantment.EFFICIENCY, 5, Enchantment.UNBREAKING, 3);
                i[18] = pearl;
                i[19] = pearl;
                for (int s = 20; s <= 25; s++) i[s] = totem;
                i[26] = item(Material.NETHERITE_PICKAXE, Enchantment.EFFICIENCY, 5, Enchantment.UNBREAKING, 3);
                i[27] = pearl;
                i[28] = pearl;
                i[29] = new ItemStack(Material.GOLDEN_APPLE, 64);
                i[30] = new ItemStack(Material.OBSIDIAN, 64);
                i[31] = new ItemStack(Material.END_CRYSTAL, 64);
                i[32] = new ItemStack(Material.EXPERIENCE_BOTTLE, 64);
                i[33] = new ItemStack(Material.EXPERIENCE_BOTTLE, 64);
                i[34] = tipped(PotionType.SLOW_FALLING, 64);
                i[35] = item(Material.SHIELD, Enchantment.UNBREAKING, 3, Enchantment.MENDING, 1);
            }
            case ONEHIT -> i[0] = new ItemStack(Material.DIAMOND_SWORD);
            case COMBO -> {
                i[0] = item(Material.DIAMOND_SWORD, Enchantment.SHARPNESS, 5, Enchantment.UNBREAKING, 3);
                i[1] = new ItemStack(Material.ENCHANTED_GOLDEN_APPLE, 64);
                i[2] = new ItemStack(Material.COOKED_BEEF, 64);
                i[3] = drink(PotionType.STRONG_SWIFTNESS);
                i[4] = drink(PotionType.STRONG_SWIFTNESS);
                i[5] = drink(PotionType.STRONG_STRENGTH);
                i[6] = drink(PotionType.STRONG_STRENGTH);
            }
            default -> { }
        }
        return i;
    }

    static ItemStack splash(PotionType type) {
        ItemStack stack = new ItemStack(Material.SPLASH_POTION);
        stack.editMeta(PotionMeta.class, m -> m.setBasePotionType(type));
        return stack;
    }

    static ItemStack drink(PotionType type) {
        ItemStack stack = new ItemStack(Material.POTION);
        stack.editMeta(PotionMeta.class, m -> m.setBasePotionType(type));
        return stack;
    }

    static ItemStack tipped(PotionType type, int amount) {
        ItemStack stack = new ItemStack(Material.TIPPED_ARROW, amount);
        stack.editMeta(PotionMeta.class, m -> m.setBasePotionType(type));
        return stack;
    }

    private static ItemStack crossbow(ItemStack charged, Object... enchants) {
        ItemStack stack = item(Material.CROSSBOW, enchants);
        stack.editMeta(CrossbowMeta.class, m -> m.addChargedProjectile(charged));
        return stack;
    }

    private static ItemStack shulker(ItemStack speed, ItemStack str) {
        ItemStack box = new ItemStack(Material.SHULKER_BOX);
        box.editMeta(BlockStateMeta.class, meta -> {
            ShulkerBox state = (ShulkerBox) meta.getBlockState();
            for (int s = 0; s < 14; s++) state.getInventory().setItem(s, speed);
            for (int s = 14; s < 27; s++) state.getInventory().setItem(s, str);
            meta.setBlockState(state);
        });
        return box;
    }
}
