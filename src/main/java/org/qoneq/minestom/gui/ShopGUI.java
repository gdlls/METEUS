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

    private RankShopGUI rankShopGUI;
    private org.qoneq.minestom.manager.RankManager rankManager;

    public void setRankShopGUI(RankShopGUI rankShopGUI) {
        this.rankShopGUI = rankShopGUI;
    }

    public void setRankManager(org.qoneq.minestom.manager.RankManager rankManager) {
        this.rankManager = rankManager;
    }

    public void open(Player player) {
        Inventory inventory = new Inventory(InventoryType.CHEST_5_ROW,
                Component.text("상점", NamedTextColor.BLACK, TextDecoration.BOLD));

        PlayerStats stats = playerDataManager.getStats(player.getUuid());

        // VIP
        inventory.setItemStack(10, createRankItem(Rank.VIP, Material.EMERALD, stats));
        // MVP
        inventory.setItemStack(12, createRankItem(Rank.MVP, Material.LAPIS_BLOCK, stats));
        // DIAMOND
        inventory.setItemStack(14, createRankItem(Rank.DIAMOND, Material.DIAMOND_BLOCK, stats));
        // ELITE
        inventory.setItemStack(16, createRankItem(Rank.ELITE, Material.GOLD_BLOCK, stats));
        // MASTER
        inventory.setItemStack(22, createRankItem(Rank.MASTER, Material.NETHERITE_BLOCK, stats));

        player.openInventory(inventory);
    }

    private ItemStack createRankItem(Rank rank, Material material, PlayerStats stats) {
        boolean hasRank = stats.getRank().isAtLeast(rank);

        List<Component> lore = new ArrayList<>();
        lore.add(Component.text("가격: " + String.format("%, d", rank.getCost()) + " 코인", NamedTextColor.GRAY)
                .decoration(TextDecoration.ITALIC, false));
        lore.add(Component.empty());
        lore.add(Component.text("[혜택]", NamedTextColor.WHITE).decoration(TextDecoration.ITALIC, false));

        switch (rank) {
            case VIP -> {
                lore.add(Component.text("- 이름표 및 탭리스트에 ", NamedTextColor.GRAY)
                        .append(Component.text("[VIP] ", NamedTextColor.GREEN))
                        .append(Component.text("접두사 표시", NamedTextColor.GRAY))
                        .decoration(TextDecoration.ITALIC, false));
                lore.add(Component.text("- 채팅 색상 사용 가능", NamedTextColor.GRAY).decoration(TextDecoration.ITALIC, false));
                lore.add(Component.text("- 월간 토큰 부스트 (x1.2) 1회 지급", NamedTextColor.GRAY)
                        .decoration(TextDecoration.ITALIC, false));
            }
            case MVP -> {
                lore.add(Component.text("[VIP 혜택 모두 포함]", NamedTextColor.WHITE).decoration(TextDecoration.ITALIC,
                        false));
                lore.add(Component.text("- 이름표 및 탭리스트에 ", NamedTextColor.GRAY)
                        .append(Component.text("[MVP] ", NamedTextColor.AQUA))
                        .append(Component.text("접두사 표시", NamedTextColor.GRAY))
                        .decoration(TextDecoration.ITALIC, false));
                lore.add(Component.text("- '/앉기' 명령어 사용 가능", NamedTextColor.GRAY).decoration(TextDecoration.ITALIC,
                        false));
                lore.add(Component.text("- 월간 토큰 부스트 (x1.5) 1회 지급", NamedTextColor.GRAY)
                        .decoration(TextDecoration.ITALIC, false));
            }
            case DIAMOND -> {
                lore.add(Component.text("[MVP 혜택 모두 포함]", NamedTextColor.WHITE).decoration(TextDecoration.ITALIC,
                        false));
                lore.add(Component.text("- 이름표 및 탭리스트에 ", NamedTextColor.GRAY)
                        .append(Component.text("[DIAMOND] ", NamedTextColor.DARK_AQUA))
                        .append(Component.text("접두사 표시", NamedTextColor.GRAY))
                        .decoration(TextDecoration.ITALIC, false));
                lore.add(
                        Component.text("- 월간 코인 부스트 적용", NamedTextColor.GRAY).decoration(TextDecoration.ITALIC, false));
            }
            case ELITE -> {
                lore.add(Component.text("[DIAMOND 혜택 모두 포함]", NamedTextColor.WHITE).decoration(TextDecoration.ITALIC,
                        false));
                lore.add(Component.text("- 이름표 및 탭리스트에 ", NamedTextColor.GRAY)
                        .append(Component.text("[ELITE] ", NamedTextColor.GOLD))
                        .append(Component.text("접두사 표시", NamedTextColor.GRAY))
                        .decoration(TextDecoration.ITALIC, false));
                lore.add(
                        Component.text("- 전용 입장 파티클 효과", NamedTextColor.GRAY).decoration(TextDecoration.ITALIC, false));
            }
            case MASTER -> {
                lore.add(Component.text("[ELITE 혜택 모두 포함]", NamedTextColor.WHITE).decoration(TextDecoration.ITALIC,
                        false));
                lore.add(Component.text("- 이름표 및 탭리스트에 ", NamedTextColor.GRAY)
                        .append(Component.text("[MASTER] ", NamedTextColor.RED))
                        .append(Component.text("접두사 표시", NamedTextColor.GRAY))
                        .decoration(TextDecoration.ITALIC, false));
                lore.add(Component.text("- 모든 종류의 특수 파티클 효과 사용 가능", NamedTextColor.GRAY)
                        .decoration(TextDecoration.ITALIC, false));
            }
        }

        lore.add(Component.empty());
        if (hasRank) {
            lore.add(Component.text("이미 보유 중입니다.", NamedTextColor.RED).decoration(TextDecoration.ITALIC, false));
        } else if (stats.getCoins() >= rank.getCost()) {
            lore.add(Component.text("클릭하여 구매", NamedTextColor.GREEN).decoration(TextDecoration.ITALIC, false));
        } else {
            lore.add(Component.text("코인이 부족합니다.", NamedTextColor.RED).decoration(TextDecoration.ITALIC, false));
        }

        return ItemStack.builder(material)
                .set(DataComponents.CUSTOM_NAME,
                        Component.text(rank.name() + " 랭크", NamedTextColor.YELLOW, TextDecoration.BOLD)
                                .decoration(TextDecoration.ITALIC, false))
                .set(DataComponents.LORE, lore)
                .build();
    }

    public void handleClick(Player player, int slot) {
        PlayerStats stats = playerDataManager.getStats(player.getUuid());
        Rank targetRank = null;
        switch (slot) {
            case 10 -> targetRank = Rank.VIP;
            case 12 -> targetRank = Rank.MVP;
            case 14 -> targetRank = Rank.DIAMOND;
            case 16 -> targetRank = Rank.ELITE;
            case 22 -> targetRank = Rank.MASTER;
        }

        if (targetRank == null)
            return;

        if (stats.getRank().isAtLeast(targetRank)) {
            player.sendMessage(Component.text("[!] ", NamedTextColor.RED)
                    .append(Component.text("이미 더 높거나 같은 랭크를 보유하고 있습니다.", NamedTextColor.WHITE)));
            return;
        }

        if (stats.getCoins() < targetRank.getCost()) {
            player.sendMessage(Component.text("[!] ", NamedTextColor.RED)
                    .append(Component.text("코인이 부족합니다!", NamedTextColor.WHITE)));
            return;
        }

        economyManager.removeCoins(player, targetRank.getCost());
        stats.setRank(targetRank);
        player.sendMessage(Component.text("[!] ", NamedTextColor.GREEN)
                .append(Component.text(targetRank.name() + " 랭크를 구매했습니다!", NamedTextColor.WHITE)));
        open(player); // Refresh
    }
}
