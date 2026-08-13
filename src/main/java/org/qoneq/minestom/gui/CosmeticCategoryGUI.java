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

    // 6행 인벤토리에서 가운데 21 슬롯
    private static final int[] DISPLAY_SLOTS = {
            10, 11, 12, 13, 14, 15, 16,
            19, 20, 21, 22, 23, 24, 25,
            28, 29, 30, 31, 32, 33, 34
    };
    private static final int SLOT_BACK = 49;

    public void open(Player player) {
        Inventory inventory = new Inventory(InventoryType.CHEST_6_ROW, GuiLayoutUtils.title(type.getDisplayName() + " 선택"));
        GuiLayoutUtils.applyChrome(inventory);

        PlayerStats stats = cosmeticManager.getPlayerDataManager().getStats(player.getUuid());
        if (stats == null) return;

        List<Cosmetic> cosmetics = new ArrayList<>();
        for (Cosmetic c : Cosmetic.values()) {
            if (c.getType() == type) cosmetics.add(c);
        }

        for (int i = 0; i < Math.min(cosmetics.size(), DISPLAY_SLOTS.length); i++) {
            Cosmetic cosmetic = cosmetics.get(i);
            boolean owned = stats.getCosmetics().owns(cosmetic);
            boolean equipped = stats.getCosmetics().getEquipped(type) == cosmetic;

            List<Component> lore = new ArrayList<>();
            lore.add(GuiLayoutUtils.line("서버에서 사용할 수 있는 매력적인 치장품입니다.", NamedTextColor.GRAY));
            lore.add(GuiLayoutUtils.blank());

            if (equipped) {
                lore.add(GuiLayoutUtils.line("[장착 완료]", NamedTextColor.GREEN));
                lore.add(GuiLayoutUtils.line("클릭하여 장착 해제", NamedTextColor.YELLOW));
            } else if (owned) {
                lore.add(GuiLayoutUtils.line("[소유 중]", NamedTextColor.GREEN));
                lore.add(GuiLayoutUtils.line("클릭하여 즉시 장착", NamedTextColor.YELLOW));
            } else {
                // 닉네임 사용 중에는 선택 랭크 기준 할인 (실제 구매 처리와 동일하게)
                org.qoneq.minestom.rank.Rank effectiveRank =
                        org.qoneq.minestom.manager.NickManager.getEffectiveRank(
                                player.getUuid(), stats.getRank());
                int originalPrice = cosmetic.getPrice();
                int discount = effectiveRank.getShopDiscount();
                int finalPrice = originalPrice;
                if (discount > 0) {
                    finalPrice = originalPrice * (100 - discount) / 100;
                }

                if (discount > 0) {
                    lore.add(GuiLayoutUtils.line("가격: ", NamedTextColor.GRAY)
                            .append(Component.text(originalPrice + " 코인", NamedTextColor.GOLD, TextDecoration.STRIKETHROUGH))
                            .append(Component.text(" -> " + finalPrice + " 코인", NamedTextColor.YELLOW)));
                    lore.add(GuiLayoutUtils.line("(" + effectiveRank.name() + " 랭크 " + discount + "% 할인 적용)", NamedTextColor.WHITE));
                } else {
                    lore.add(GuiLayoutUtils.line("가격: " + originalPrice + " 코인", NamedTextColor.GOLD));
                }

                if (cosmetic.getRequiredRank() != org.qoneq.minestom.rank.Rank.DEFAULT) {
                    lore.add(GuiLayoutUtils.line("요구 랭크: ", NamedTextColor.WHITE)
                            .append(cosmetic.getRequiredRank().getPrefixComponent()));
                }
                lore.add(GuiLayoutUtils.blank());
                lore.add(GuiLayoutUtils.line("클릭하여 구매 및 장착", NamedTextColor.YELLOW));
            }

            inventory.setItemStack(DISPLAY_SLOTS[i], ItemStack.builder(cosmetic.getIcon())
                    .set(DataComponents.CUSTOM_NAME, Component.text((equipped ? "✓ " : "") + cosmetic.getName(),
                            NamedTextColor.WHITE, TextDecoration.BOLD).decoration(TextDecoration.ITALIC, false))
                    .set(DataComponents.LORE, lore)
                    .build());
        }

        inventory.setItemStack(SLOT_BACK, GuiLayoutUtils.backButton());

        GuiLayoutUtils.playOpen(player);
        player.openInventory(inventory);
    }

    public void handleClick(Player player, int slot) {
        if (slot == SLOT_BACK) {
            GuiLayoutUtils.playBack(player);
            new CosmeticMenuGUI(cosmeticManager).open(player);
            return;
        }

        int idx = -1;
        for (int i = 0; i < DISPLAY_SLOTS.length; i++) {
            if (DISPLAY_SLOTS[i] == slot) { idx = i; break; }
        }
        if (idx == -1) return;

        List<Cosmetic> cosmetics = new ArrayList<>();
        for (Cosmetic c : Cosmetic.values()) {
            if (c.getType() == type) cosmetics.add(c);
        }
        if (idx >= cosmetics.size()) return;

        Cosmetic cosmetic = cosmetics.get(idx);
        PlayerStats stats = cosmeticManager.getPlayerDataManager().getStats(player.getUuid());
        if (stats == null) return;

        boolean owned = stats.getCosmetics().owns(cosmetic);
        boolean equipped = stats.getCosmetics().getEquipped(type) == cosmetic;

        if (equipped) {
            GuiLayoutUtils.playClick(player);
            cosmeticManager.unequipCosmetic(player, type);
        } else if (owned) {
            GuiLayoutUtils.playSuccess(player);
            cosmeticManager.equipCosmetic(player, cosmetic);
        } else if (cosmeticManager.unlockCosmetic(player, cosmetic)) {
            GuiLayoutUtils.playSuccess(player);
            cosmeticManager.equipCosmetic(player, cosmetic);
        } else {
            GuiLayoutUtils.playDeny(player);
        }

        open(player);
    }
}
