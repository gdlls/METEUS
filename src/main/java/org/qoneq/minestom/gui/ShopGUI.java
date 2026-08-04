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
import org.qoneq.minestom.manager.EconomyManager;
import org.qoneq.minestom.manager.PlayerDataManager;
import org.qoneq.minestom.model.PlayerStats;
import org.qoneq.minestom.rank.Rank;

import java.util.ArrayList;
import java.util.List;

public class ShopGUI {
    private PlayerDataManager playerDataManager;
    private EconomyManager economyManager;

    public ShopGUI(PlayerDataManager playerDataManager, EconomyManager economyManager) {
        this.playerDataManager = playerDataManager;
        this.economyManager = economyManager;
    }

    // 슬롯 (5행)
    // VIP / MVP / DIAMOND / ELITE 4개는 row 1 의 cols 1,3,5,7 (균등 분할, 1칸 간격)
    // MASTER 는 row 2 중앙 (col 4)
    private static final int SLOT_VIP = 10;
    private static final int SLOT_MVP = 12;
    private static final int SLOT_DIAMOND = 14;
    private static final int SLOT_ELITE = 16;
    private static final int SLOT_MASTER = 22;

    public void open(Player player) {
        Inventory inventory = new Inventory(InventoryType.CHEST_5_ROW, GuiLayoutUtils.title("상점"));
        GuiLayoutUtils.applyChrome(inventory);

        PlayerStats stats = playerDataManager.getStats(player.getUuid());
        if (stats == null) return;

        inventory.setItemStack(SLOT_VIP, createRankItem(Rank.VIP, Material.EMERALD, stats));
        inventory.setItemStack(SLOT_MVP, createRankItem(Rank.MVP, Material.LAPIS_BLOCK, stats));
        inventory.setItemStack(SLOT_DIAMOND, createRankItem(Rank.DIAMOND, Material.DIAMOND_BLOCK, stats));
        inventory.setItemStack(SLOT_ELITE, createRankItem(Rank.ELITE, Material.GOLD_BLOCK, stats));
        inventory.setItemStack(SLOT_MASTER, createRankItem(Rank.MASTER, Material.NETHERITE_BLOCK, stats));

        GuiLayoutUtils.playOpen(player);
        player.openInventory(inventory);
    }

    private ItemStack createRankItem(Rank rank, Material material, PlayerStats stats) {
        boolean hasRank = stats.getRank().isAtLeast(rank);

        List<Component> lore = new ArrayList<>();
        lore.add(GuiLayoutUtils.line("가격: " + String.format("%, d", rank.getCost()) + " 코인", NamedTextColor.GRAY));
        lore.add(GuiLayoutUtils.blank());
        lore.add(GuiLayoutUtils.line("[혜택]", NamedTextColor.WHITE));

        switch (rank) {
            case VIP -> {
                lore.add(GuiLayoutUtils.line("- 이름표 및 탭리스트에 ", NamedTextColor.GRAY)
                        .append(Component.text("[VIP] ", NamedTextColor.GREEN))
                        .append(Component.text("접두사 표시", NamedTextColor.GRAY)));
                lore.add(GuiLayoutUtils.line("- 채팅 색상 사용 가능", NamedTextColor.GRAY));
                lore.add(GuiLayoutUtils.line("- 월간 토큰 부스트 (x1.2) 1회 지급", NamedTextColor.GRAY));
            }
            case MVP -> {
                lore.add(GuiLayoutUtils.line("[VIP 혜택 모두 포함]", NamedTextColor.WHITE));
                lore.add(GuiLayoutUtils.line("- 이름표 및 탭리스트에 ", NamedTextColor.GRAY)
                        .append(Component.text("[MVP] ", NamedTextColor.AQUA))
                        .append(Component.text("접두사 표시", NamedTextColor.GRAY)));
                lore.add(GuiLayoutUtils.line("- '/앉기' 명령어 사용 가능", NamedTextColor.GRAY));
                lore.add(GuiLayoutUtils.line("- 월간 토큰 부스트 (x1.5) 1회 지급", NamedTextColor.GRAY));
            }
            case DIAMOND -> {
                lore.add(GuiLayoutUtils.line("[MVP 혜택 모두 포함]", NamedTextColor.WHITE));
                lore.add(GuiLayoutUtils.line("- 이름표 및 탭리스트에 ", NamedTextColor.GRAY)
                        .append(Component.text("[DIAMOND] ", NamedTextColor.DARK_AQUA))
                        .append(Component.text("접두사 표시", NamedTextColor.GRAY)));
                lore.add(GuiLayoutUtils.line("- 월간 코인 부스트 적용", NamedTextColor.GRAY));
            }
            case ELITE -> {
                lore.add(GuiLayoutUtils.line("[DIAMOND 혜택 모두 포함]", NamedTextColor.WHITE));
                lore.add(GuiLayoutUtils.line("- 이름표 및 탭리스트에 ", NamedTextColor.GRAY)
                        .append(Component.text("[ELITE] ", NamedTextColor.GOLD))
                        .append(Component.text("접두사 표시", NamedTextColor.GRAY)));
                lore.add(GuiLayoutUtils.line("- 전용 입장 파티클 효과", NamedTextColor.GRAY));
            }
            case MASTER -> {
                lore.add(GuiLayoutUtils.line("[ELITE 혜택 모두 포함]", NamedTextColor.WHITE));
                lore.add(GuiLayoutUtils.line("- 이름표 및 탭리스트에 ", NamedTextColor.GRAY)
                        .append(Component.text("[MASTER] ", NamedTextColor.RED))
                        .append(Component.text("접두사 표시", NamedTextColor.GRAY)));
                lore.add(GuiLayoutUtils.line("- 모든 종류의 특수 파티클 효과 사용 가능", NamedTextColor.GRAY));
            }
        }

        lore.add(GuiLayoutUtils.blank());
        if (hasRank) {
            lore.add(GuiLayoutUtils.line("이미 보유 중입니다.", NamedTextColor.RED));
        } else if (stats.getCoins() >= rank.getCost()) {
            lore.add(GuiLayoutUtils.line("클릭하여 구매", NamedTextColor.GREEN));
        } else {
            lore.add(GuiLayoutUtils.line("코인이 부족합니다.", NamedTextColor.RED));
        }

        return ItemStack.builder(material)
                .set(DataComponents.CUSTOM_NAME,
                        Component.text(rank.name() + " 랭크", NamedTextColor.WHITE, TextDecoration.BOLD)
                                .decoration(TextDecoration.ITALIC, false))
                .set(DataComponents.LORE, lore)
                .build();
    }

    public void handleClick(Player player, int slot) {
        PlayerStats stats = playerDataManager.getStats(player.getUuid());
        Rank targetRank = null;
        switch (slot) {
            case SLOT_VIP -> targetRank = Rank.VIP;
            case SLOT_MVP -> targetRank = Rank.MVP;
            case SLOT_DIAMOND -> targetRank = Rank.DIAMOND;
            case SLOT_ELITE -> targetRank = Rank.ELITE;
            case SLOT_MASTER -> targetRank = Rank.MASTER;
            default -> { return; }
        }

        if (stats.getRank().isAtLeast(targetRank)) {
            GuiLayoutUtils.playDeny(player);
            player.sendMessage(Component.text("[!] ", NamedTextColor.RED)
                    .append(Component.text("이미 더 높거나 같은 랭크를 보유하고 있습니다.", NamedTextColor.WHITE)));
            return;
        }

        if (stats.getCoins() < targetRank.getCost()) {
            GuiLayoutUtils.playDeny(player);
            player.sendMessage(Component.text("[!] ", NamedTextColor.RED)
                    .append(Component.text("코인이 부족합니다!", NamedTextColor.WHITE)));
            return;
        }

        economyManager.removeCoins(player, targetRank.getCost());
        stats.setRank(targetRank);
        GuiLayoutUtils.playSuccess(player);
        player.sendMessage(Component.text("[!] ", NamedTextColor.GREEN)
                .append(Component.text(targetRank.name() + " 랭크를 구매했습니다!", NamedTextColor.WHITE)));
        open(player); // Refresh
    }
}
