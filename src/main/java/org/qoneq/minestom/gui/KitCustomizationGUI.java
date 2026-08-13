package org.qoneq.minestom.gui;

import net.kyori.adventure.sound.Sound;
import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.kyori.adventure.text.format.TextDecoration;
import net.minestom.server.component.DataComponents;
import net.minestom.server.entity.Player;
import net.minestom.server.inventory.Inventory;
import net.minestom.server.inventory.InventoryType;
import net.minestom.server.item.ItemStack;
import net.minestom.server.item.Material;
import net.minestom.server.sound.SoundEvent;
import net.minestom.server.tag.Tag;
import org.qoneq.minestom.kit.PVPKit;
import org.qoneq.minestom.manager.KitCustomizationManager;

import java.util.HashMap;
import java.util.List;
import java.util.Map;

public class KitCustomizationGUI {
    private static final Tag<Integer> ORIG_IDX_TAG = Tag.Integer("meteus_orig_idx");

    /** 오프핸드 아이템을 나타내는 가상의 원본 인덱스. */
    private static final int OFFHAND_ORIG_IDX = 36;
    /** GUI 에서 오프핸드를 보여주는 슬롯. */
    private static final int OFFHAND_GUI_SLOT = 41;

    public static void open(Player player, KitCustomizationManager manager) {
        open(player, manager, null, null);
    }

    public static void open(Player player, KitCustomizationManager manager, PVPKit kit) {
        open(player, manager, kit, null);
    }

    public static void open(Player player, KitCustomizationManager manager, PVPKit kit, Object parent) {
        if (kit == null)
            return;
        manager.setEditingKit(player, kit, parent);
        Inventory inventory = new Inventory(InventoryType.CHEST_6_ROW, Component.text("킷 커스터마이징: " + kit.getDisplayName()));

        ItemStack[] kitItems = kit.getItems();
        for (int i = 0; i < kitItems.length; i++) {
            if (kitItems[i] != null) {
                kitItems[i] = preparePreviewItem(kit, kitItems[i]);
            }
        }
        // 오프핸드 아이템 (원본 인덱스 36, GUI 슬롯 41) — 이동 가능
        ItemStack offHand = kit.getOffHand();
        if (offHand != null) offHand = preparePreviewItem(kit, offHand);

        // Apply customization for inventory slots (0-35) + offhand (41)
        if (kit == PVPKit.VANILLA) {
            Map<Integer, net.minestom.server.item.ItemStack> customItems = manager.getCustomItems(player.getUuid(), kit);
            if (customItems != null && !customItems.isEmpty()) {
                for (int i = 0; i < 36; i++) {
                    if (customItems.containsKey(i)) inventory.setItemStack(i, customItems.get(i).withTag(ORIG_IDX_TAG, i));
                }
                if (customItems.containsKey(41)) inventory.setItemStack(OFFHAND_GUI_SLOT, customItems.get(41).withTag(ORIG_IDX_TAG, OFFHAND_ORIG_IDX));
            } else {
                for (int i = 0; i < 36 && i < kitItems.length; i++) {
                    if (kitItems[i] != null) inventory.setItemStack(i, kitItems[i].withTag(ORIG_IDX_TAG, i));
                }
                if (offHand != null) inventory.setItemStack(OFFHAND_GUI_SLOT, offHand.withTag(ORIG_IDX_TAG, OFFHAND_ORIG_IDX));
            }
        } else {
            Map<Integer, Integer> layout = manager.getLayout(player.getUuid(), kit);
            if (layout != null && !layout.isEmpty()) {
                java.util.Set<Integer> takenByLayout = new java.util.HashSet<>();
                for (Map.Entry<Integer, Integer> entry : layout.entrySet()) {
                    int origIdx = entry.getKey();
                    int customSlot = entry.getValue();
                    if (origIdx == OFFHAND_ORIG_IDX) {
                        if (offHand != null && (customSlot == OFFHAND_GUI_SLOT || (customSlot >= 0 && customSlot < 36))) {
                            inventory.setItemStack(customSlot, offHand.withTag(ORIG_IDX_TAG, OFFHAND_ORIG_IDX));
                            if (customSlot >= 0 && customSlot < 36) takenByLayout.add(customSlot);
                            offHand = null;
                        }
                    } else if (origIdx >= 0 && origIdx < kitItems.length && kitItems[origIdx] != null) {
                        if (customSlot == OFFHAND_GUI_SLOT) {
                            inventory.setItemStack(OFFHAND_GUI_SLOT, kitItems[origIdx].withTag(ORIG_IDX_TAG, origIdx));
                        } else if (customSlot >= 0 && customSlot < 36) {
                            inventory.setItemStack(customSlot, kitItems[origIdx].withTag(ORIG_IDX_TAG, origIdx));
                            takenByLayout.add(customSlot);
                        } else {
                            continue;
                        }
                        kitItems[origIdx] = null;
                    }
                }
                for (int i = 0; i < kitItems.length && i < 36; i++) {
                    if (kitItems[i] == null) continue;
                    if (!takenByLayout.contains(i)) {
                        inventory.setItemStack(i, kitItems[i].withTag(ORIG_IDX_TAG, i));
                        kitItems[i] = null;
                    }
                }
                int nextSlot = 0;
                for (int i = 0; i < kitItems.length; i++) {
                    if (kitItems[i] == null) continue;
                    while (nextSlot < 36 && !inventory.getItemStack(nextSlot).isAir()) nextSlot++;
                    if (nextSlot < 36) {
                        inventory.setItemStack(nextSlot, kitItems[i].withTag(ORIG_IDX_TAG, i));
                    }
                }
                if (offHand != null) {
                    if (inventory.getItemStack(OFFHAND_GUI_SLOT).isAir()) {
                        inventory.setItemStack(OFFHAND_GUI_SLOT, offHand.withTag(ORIG_IDX_TAG, OFFHAND_ORIG_IDX));
                    } else {
                        while (nextSlot < 36 && !inventory.getItemStack(nextSlot).isAir()) nextSlot++;
                        if (nextSlot < 36) {
                            inventory.setItemStack(nextSlot, offHand.withTag(ORIG_IDX_TAG, OFFHAND_ORIG_IDX));
                        }
                    }
                }
            } else {
                for (int i = 0; i < 36 && i < kitItems.length; i++) {
                    if (kitItems[i] != null) {
                        inventory.setItemStack(i, kitItems[i].withTag(ORIG_IDX_TAG, i));
                    }
                }
                if (offHand != null) {
                    inventory.setItemStack(OFFHAND_GUI_SLOT, offHand.withTag(ORIG_IDX_TAG, OFFHAND_ORIG_IDX));
                }
            }
        }

        // --- Show Armor (Fixed Slots 37-40). 오프핸드(41)는 이동 가능. ---
        ItemStack[] armor = kit.getArmor();
        inventory.setItemStack(37, getFixedItemOrBarrier(kit, armor[0], "투구"));
        inventory.setItemStack(38, getFixedItemOrBarrier(kit, armor[1], "갑옷"));
        inventory.setItemStack(39, getFixedItemOrBarrier(kit, armor[2], "바지"));
        inventory.setItemStack(40, getFixedItemOrBarrier(kit, armor[3], "장화"));

        // Dividers
        ItemStack divider = ItemStack.builder(Material.BLACK_STAINED_GLASS_PANE)
                .set(DataComponents.CUSTOM_NAME, GuiLayoutUtils.blank())
                .build();
        inventory.setItemStack(36, divider);
        for (int i = 42; i < 45; i++) inventory.setItemStack(i, divider);
        inventory.setItemStack(46, divider);
        inventory.setItemStack(47, divider);
        inventory.setItemStack(51, divider);
        inventory.setItemStack(52, divider);
        inventory.setItemStack(53, divider);

        if (kit == PVPKit.VANILLA) {
            inventory.setItemStack(36, PVPKit.getVanillaItemByMaterial(Material.COBWEB, 64).withTag(Tag.Boolean("palette"), true));
            inventory.setItemStack(42, PVPKit.getVanillaItemByMaterial(Material.END_CRYSTAL, 64).withTag(Tag.Boolean("palette"), true));
            inventory.setItemStack(43, PVPKit.getVanillaItemByMaterial(Material.OBSIDIAN, 64).withTag(Tag.Boolean("palette"), true));
            inventory.setItemStack(44, PVPKit.getVanillaItemByMaterial(Material.RESPAWN_ANCHOR, 64).withTag(Tag.Boolean("palette"), true));
            inventory.setItemStack(46, PVPKit.getVanillaItemByMaterial(Material.GLOWSTONE, 64).withTag(Tag.Boolean("palette"), true));
            inventory.setItemStack(47, PVPKit.getVanillaItemByMaterial(Material.TOTEM_OF_UNDYING, 1).withTag(Tag.Boolean("palette"), true));
            inventory.setItemStack(51, PVPKit.getVanillaItemByMaterial(Material.ENCHANTED_GOLDEN_APPLE, 64).withTag(Tag.Boolean("palette"), true));
            inventory.setItemStack(52, PVPKit.getVanillaItemByMaterial(Material.ENDER_PEARL, 16).withTag(Tag.Boolean("palette"), true));
            inventory.setItemStack(53, PVPKit.getVanillaItemByMaterial(Material.EXPERIENCE_BOTTLE, 64).withTag(Tag.Boolean("palette"), true));
        }

        // Info (slot 45)
        ItemStack info = ItemStack.builder(Material.BOOK)
                .set(DataComponents.CUSTOM_NAME,
                        Component.text("킷 커스터마이징", NamedTextColor.AQUA, TextDecoration.BOLD)
                                .decoration(TextDecoration.ITALIC, false))
                .set(DataComponents.LORE, List.of(
                        Component.text("아이템을 드래그하여", NamedTextColor.GRAY)
                                .decoration(TextDecoration.ITALIC, false),
                        Component.text("원하는 위치로 이동하세요.", NamedTextColor.GRAY)
                                .decoration(TextDecoration.ITALIC, false),
                        Component.empty().decoration(TextDecoration.ITALIC, false),
                        Component.text("갑옷은 고정, 오프핸드는", NamedTextColor.YELLOW)
                                .decoration(TextDecoration.ITALIC, false),
                        Component.text("이동할 수 있습니다.", NamedTextColor.YELLOW)
                                .decoration(TextDecoration.ITALIC, false)))
                .build();
        inventory.setItemStack(45, info);

        // Save button (slot 48)
        inventory.setItemStack(48, ItemStack.builder(Material.LIME_CONCRETE)
                .set(DataComponents.CUSTOM_NAME, Component.text("저장", NamedTextColor.GREEN, TextDecoration.BOLD).decoration(TextDecoration.ITALIC, false)).build());

        // Reset button (slot 49)
        inventory.setItemStack(49, ItemStack.builder(Material.ORANGE_CONCRETE)
                .set(DataComponents.CUSTOM_NAME, Component.text("기본값으로 리셋", NamedTextColor.GOLD, TextDecoration.BOLD).decoration(TextDecoration.ITALIC, false)).build());

        // Cancel button (slot 50)
        inventory.setItemStack(50, ItemStack.builder(Material.RED_CONCRETE)
                .set(DataComponents.CUSTOM_NAME, Component.text("취소", NamedTextColor.RED, TextDecoration.BOLD).decoration(TextDecoration.ITALIC, false)).build());

        player.openInventory(inventory);
    }

    private static ItemStack preparePreviewItem(PVPKit kit, ItemStack item) {
        return item;
    }

    private static ItemStack getFixedItemOrBarrier(PVPKit kit, ItemStack item, String label) {
        if (item == null || item.isAir()) {
            return ItemStack.builder(Material.BARRIER)
                    .set(DataComponents.CUSTOM_NAME,
                            Component.text(label + " 없음", NamedTextColor.RED, TextDecoration.BOLD)
                                    .decoration(TextDecoration.ITALIC, false))
                    .build();
        }
        return addFixedLabel(preparePreviewItem(kit, item), label);
    }

    private static ItemStack addFixedLabel(ItemStack item, String label) {
        if (item == null || item.isAir()) return item;
        List<Component> lore = new java.util.ArrayList<>();
        List<Component> currentLore = item.get(DataComponents.LORE);
        if (currentLore != null) lore.addAll(currentLore);
        lore.add(GuiLayoutUtils.blank());
        lore.add(GuiLayoutUtils.line("[고정 장비: " + label + "]", NamedTextColor.YELLOW));
        return item.with(DataComponents.LORE, lore);
    }

    public static void handleClick(Player p, int slot, Inventory inventory, KitCustomizationManager manager, Object parent) {
        // 갑옷 슬롯(37-40)만 고정. 오프핸드(41)는 이동 가능.
        if (slot >= 37 && slot <= 40) {
            p.sendMessage(Component.text("이 슬롯은 이동할 수 없는 고정 장비 슬롯입니다.", NamedTextColor.RED));
            return;
        }

        ItemStack clicked = inventory.getItemStack(slot);
        if (clicked != null && Boolean.TRUE.equals(clicked.getTag(Tag.Boolean("palette")))) {
            p.getInventory().setCursorItem(clicked.withTag(Tag.Boolean("palette"), false));
            p.playSound(Sound.sound(SoundEvent.ENTITY_ITEM_PICKUP, Sound.Source.MASTER, 1f, 1f));
            return;
        }

        if (slot == 48) {
            PVPKit kit = manager.getEditingKit(p);
            if (kit != null) {
                if (kit == PVPKit.VANILLA) {
                    Map<Integer, ItemStack> customItems = new HashMap<>();
                    for (int guiSlot = 0; guiSlot < 36; guiSlot++) {
                        ItemStack item = inventory.getItemStack(guiSlot);
                        if (item != null && !item.isAir()) {
                            customItems.put(guiSlot, item);
                        }
                    }
                    ItemStack offItem = inventory.getItemStack(OFFHAND_GUI_SLOT);
                    if (offItem != null && !offItem.isAir()) {
                        customItems.put(OFFHAND_GUI_SLOT, offItem);
                    }
                    manager.saveCustomItemsSilent(p, customItems);
                } else {
                    Map<Integer, Integer> layout = new HashMap<>();
                    for (int guiSlot = 0; guiSlot < 36; guiSlot++) {
                        ItemStack item = inventory.getItemStack(guiSlot);
                        if (item == null || item.isAir()) continue;
                        Integer origIdx = item.getTag(ORIG_IDX_TAG);
                        if (origIdx != null && origIdx != guiSlot) {
                            layout.put(origIdx, guiSlot);
                        }
                    }
                    ItemStack offItem = inventory.getItemStack(OFFHAND_GUI_SLOT);
                    if (offItem != null && !offItem.isAir()) {
                        Integer origIdx = offItem.getTag(ORIG_IDX_TAG);
                        if (origIdx != null && origIdx != OFFHAND_ORIG_IDX) {
                            layout.put(origIdx, OFFHAND_GUI_SLOT);
                        }
                    }
                    manager.saveLayoutSilent(p, kit, layout);
                }
                p.sendMessage(Component.text("킷 커스터마이징이 저장되었습니다!", NamedTextColor.GREEN));
                p.playSound(Sound.sound(SoundEvent.ENTITY_PLAYER_LEVELUP, Sound.Source.MASTER, 1f, 1.0f));
            }
            manager.clearEditingKit(p);
            returnToParent(p, parent);
        } else if (slot == 49) {
            PVPKit kit = manager.getEditingKit(p);
            if (kit != null) {
                manager.clearLayout(p.getUuid(), kit);
                p.sendMessage(Component.text("킷이 기본 배치로 초기화되었습니다!", NamedTextColor.GOLD));
                open(p, manager, kit, parent); // Refresh
                p.playSound(Sound.sound(SoundEvent.ENTITY_ITEM_BREAK, Sound.Source.MASTER, 1f, 1f));
            }
        } else if (slot == 50) {
            manager.clearEditingKit(p);
            p.sendMessage(Component.text("변경사항이 저장되지 않았습니다.", NamedTextColor.RED));
            returnToParent(p, parent);
        }
    }

    private static void returnToParent(Player p, Object parent) {
        if (parent instanceof KitCustomizationSelectionGUI selectionGUI) {
            selectionGUI.open(p);
        } else if (parent instanceof KitSelectorGUI selectorGUI) {
            selectorGUI.open(p);
        } else {
            p.closeInventory();
        }
    }
}
