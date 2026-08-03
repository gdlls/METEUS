package org.qoneq.minestom.gui;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.kyori.adventure.text.format.TextDecoration;
import net.minestom.server.component.DataComponents;
import net.minestom.server.entity.Player;
import net.minestom.server.inventory.Inventory;
import net.minestom.server.inventory.InventoryType;
import net.minestom.server.item.ItemStack;
import net.minestom.server.item.Material;
import org.qoneq.minestom.cosmetic.Cosmetic;
import org.qoneq.minestom.cosmetic.CosmeticType;
import org.qoneq.minestom.manager.CosmeticManager;
import org.qoneq.minestom.model.PlayerStats;

import java.util.ArrayList;
import java.util.List;

public class CosmeticCategoryGUI {
    private final CosmeticManager cosmeticManager;
    private final CosmeticType type;

    public CosmeticCategoryGUI(CosmeticManager cosmeticManager, CosmeticType type) {
        this.cosmeticManager = cosmeticManager;
        this.type = type;
    }

    public void open(Player player) {
        Inventory inventory = new Inventory(InventoryType.CHEST_6_ROW,
                Component.text(type.getDisplayName() + " 선택", NamedTextColor.DARK_GRAY, TextDecoration.BOLD));

        ItemStack border = ItemStack.builder(Material.MAGENTA_STAINED_GLASS_PANE)
                .set(DataComponents.CUSTOM_NAME, Component.empty())
                .build();
        ItemStack filler = ItemStack.builder(Material.BLACK_STAINED_GLASS_PANE)
                .set(DataComponents.CUSTOM_NAME, Component.empty())
                .build();

        for (int i = 0; i < 54; i++) {
            int row = i / 9;
            int col = i % 9;
            if (row == 0 || row == 5 || col == 0 || col == 8) {
                inventory.setItemStack(i, border);
            } else {
                inventory.setItemStack(i, filler);
            }
        }

        PlayerStats stats = cosmeticManager.getPlayerDataManager().getStats(player.getUuid());
        if (stats == null)
            return;

        List<Cosmetic> cosmetics = new ArrayList<>();
        for (Cosmetic c : Cosmetic.values()) {
            if (c.getType() == type)
                cosmetics.add(c);
        }

        int[] displaySlots = {
                10, 11, 12, 13, 14, 15, 16,
                19, 20, 21, 22, 23, 24, 25,
                28, 29, 30, 31, 32, 33, 34
        };

        for (int i = 0; i < Math.min(cosmetics.size(), displaySlots.length); i++) {
            Cosmetic cosmetic = cosmetics.get(i);
            boolean owned = stats.getCosmetics().owns(cosmetic);
            boolean equipped = stats.getCosmetics().getEquipped(type) == cosmetic;

            List<Component> lore = new ArrayList<>();
            lore.add(Component.text("서버에서 사용할 수 있는 매력적인 치장품입니다.", NamedTextColor.GRAY));
            lore.add(Component.empty());

            if (equipped) {
                lore.add(Component.text("[장착 완료]", NamedTextColor.GREEN));
                lore.add(Component.text("클릭하여 장착 해제", NamedTextColor.YELLOW));
            } else if (owned) {
                lore.add(Component.text("[소유 중]", NamedTextColor.GREEN));
                lore.add(Component.text("클릭하여 즉시 장착", NamedTextColor.YELLOW));
            } else {
                int originalPrice = cosmetic.getPrice();
                int discount = stats.getRank().getShopDiscount();
                int finalPrice = originalPrice;
                if (discount > 0) {
                    finalPrice = originalPrice * (100 - discount) / 100;
                }

                if (discount > 0) {
                    lore.add(Component.text("가격: ", NamedTextColor.GRAY)
                            .append(Component.text(originalPrice + " 코인", NamedTextColor.GOLD, TextDecoration.STRIKETHROUGH))
                            .append(Component.text(" -> " + finalPrice + " 코인", NamedTextColor.YELLOW)));
                    lore.add(Component.text("(" + stats.getRank().name() + " 랭크 " + discount + "% 할인 적용)", NamedTextColor.DARK_GRAY));
                } else {
                    lore.add(Component.text("가격: " + originalPrice + " 코인", NamedTextColor.GOLD));
                }

                if (cosmetic.getRequiredRank() != org.qoneq.minestom.rank.Rank.DEFAULT) {
                    lore.add(Component.text("요구 랭크: ", NamedTextColor.WHITE)
                            .append(cosmetic.getRequiredRank().getPrefixComponent()));
                }
                lore.add(Component.empty());
                lore.add(Component.text("클릭하여 구매 및 장착", NamedTextColor.YELLOW));
            }

            inventory.setItemStack(displaySlots[i], ItemStack.builder(cosmetic.getIcon())
                    .set(DataComponents.CUSTOM_NAME, Component.text((equipped ? "✓ " : "") + cosmetic.getName(),
                            equipped ? NamedTextColor.GREEN : NamedTextColor.WHITE, TextDecoration.BOLD))
                    .set(DataComponents.LORE, lore)
                    .build());
        }

        inventory.setItemStack(49, ItemStack.builder(Material.BARRIER)
                .set(DataComponents.CUSTOM_NAME, Component.text("뒤로가기", NamedTextColor.RED, TextDecoration.BOLD).decoration(TextDecoration.ITALIC, false))
                .build());

        player.openInventory(inventory);
    }

    public void handleClick(Player player, int slot) {
        if (slot == 49) {
            new CosmeticMenuGUI(cosmeticManager).open(player);
            return;
        }

        int idx = -1;
        int[] displaySlots = {
                10, 11, 12, 13, 14, 15, 16,
                19, 20, 21, 22, 23, 24, 25,
                28, 29, 30, 31, 32, 33, 34
        };

        for (int i = 0; i < displaySlots.length; i++) {
            if (displaySlots[i] == slot) {
                idx = i;
                break;
            }
        }

        if (idx == -1)
            return;

        List<Cosmetic> cosmetics = new ArrayList<>();
        for (Cosmetic c : Cosmetic.values()) {
            if (c.getType() == type)
                cosmetics.add(c);
        }

        if (idx >= cosmetics.size())
            return;

        Cosmetic cosmetic = cosmetics.get(idx);
        PlayerStats stats = cosmeticManager.getPlayerDataManager().getStats(player.getUuid());
        if (stats == null)
            return;

        boolean owned = stats.getCosmetics().owns(cosmetic);
        boolean equipped = stats.getCosmetics().getEquipped(type) == cosmetic;

        if (equipped) {
            cosmeticManager.unequipCosmetic(player, type);
        } else if (owned) {
            cosmeticManager.equipCosmetic(player, cosmetic);
        } else {
            if (cosmeticManager.unlockCosmetic(player, cosmetic)) {
                cosmeticManager.equipCosmetic(player, cosmetic);
            }
        }

        open(player);
    }
}
