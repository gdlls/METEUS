package org.qoneq.minestom.gui;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.entity.Player;
import net.minestom.server.inventory.Inventory;
import net.minestom.server.inventory.InventoryType;
import net.minestom.server.item.ItemStack;
import net.minestom.server.item.Material;
import org.qoneq.minestom.manager.NickManager;
import org.qoneq.minestom.util.AnvilInputGUI;
import org.qoneq.minestom.rank.Rank;
import org.qoneq.minestom.manager.PlayerDataManager;
import org.qoneq.minestom.model.PlayerStats;

import java.util.List;

public class NickGUI {
    private final NickManager nickManager;
    private final PlayerDataManager dataManager;
    private MainMenuGUI mainMenuGUI;

    public NickGUI(NickManager nickManager, PlayerDataManager dataManager) {
        this.nickManager = nickManager;
        this.dataManager = dataManager;
    }

    public void setMainMenuGUI(MainMenuGUI mainMenuGUI) {
        this.mainMenuGUI = mainMenuGUI;
    }

    private static final int SLOT_CURRENT = 13;
    private static final int SLOT_SET = 29;
    private static final int SLOT_RESET = 33;
    private static final int SLOT_BACK = GuiLayoutUtils.BOTTOM_CENTER; // 49

    public void open(Player player) {
        Inventory inventory = new Inventory(InventoryType.CHEST_6_ROW, GuiLayoutUtils.title("닉네임 설정"));
        GuiLayoutUtils.applyChrome(inventory);

        PlayerStats stats = dataManager.getStats(player.getUuid());
        if (stats == null) return;
        
        Rank currentRank = stats.getRank();
        boolean hasPermission = currentRank.isAtLeast(Rank.MVP);

        boolean hasNick = nickManager.isNicked(player);
        String currentNick = hasNick ? player.getUsername() : null;

        // 현재 닉네임 상태
        inventory.setItemStack(SLOT_CURRENT, GuiLayoutUtils.namedButton(
                Material.NAME_TAG, "현재 닉네임", NamedTextColor.YELLOW,
                List.of(
                        GuiLayoutUtils.blank(),
                        GuiLayoutUtils.line(hasNick ? currentNick : "설정되지 않음", hasNick ? NamedTextColor.WHITE : NamedTextColor.GRAY),
                        GuiLayoutUtils.blank(),
                        GuiLayoutUtils.line(hasPermission ? "아래 버튼을 눌러 변경할 수 있습니다." : "권한이 부족합니다. (MVP 이상 필요)", 
                                hasPermission ? NamedTextColor.GREEN : NamedTextColor.RED)
                )));

        if (hasPermission) {
            inventory.setItemStack(SLOT_SET, GuiLayoutUtils.buttonWithDescription(
                    Material.ANVIL, "닉네임 변경", "원하는 닉네임으로 변경합니다.", "클릭하여 입력창 열기"));
            inventory.setItemStack(SLOT_RESET, GuiLayoutUtils.buttonWithDescription(
                    Material.BARRIER, "닉네임 초기화", "원래 닉네임으로 되돌립니다.", "클릭하여 초기화"));
        } else {
            inventory.setItemStack(SLOT_SET, GuiLayoutUtils.namedButton(
                    Material.ANVIL, "닉네임 변경", NamedTextColor.RED,
                    List.of(GuiLayoutUtils.line("MVP 랭크 이상만 사용 가능합니다.", NamedTextColor.GRAY))));
            inventory.setItemStack(SLOT_RESET, GuiLayoutUtils.namedButton(
                    Material.BARRIER, "닉네임 초기화", NamedTextColor.RED,
                    List.of(GuiLayoutUtils.line("MVP 랭크 이상만 사용 가능합니다.", NamedTextColor.GRAY))));
        }

        inventory.setItemStack(SLOT_BACK, GuiLayoutUtils.backButton());

        GuiLayoutUtils.playOpen(player);
        player.openInventory(inventory);
    }

    public void handleClick(Player player, int slot) {
        if (slot == SLOT_BACK) {
            GuiLayoutUtils.playBack(player);
            if (mainMenuGUI != null) {
                mainMenuGUI.open(player);
            } else {
                player.closeInventory();
            }
            return;
        }

        PlayerStats stats = dataManager.getStats(player.getUuid());
        if (stats == null) return;
        if (!stats.getRank().isAtLeast(Rank.MVP)) {
            GuiLayoutUtils.playDeny(player);
            player.sendMessage(Component.text("닉네임 기능은 MVP 랭크 이상만 사용할 수 있습니다.", NamedTextColor.RED));
            return;
        }

        if (slot == SLOT_SET) {
            GuiLayoutUtils.playClick(player);
            AnvilInputGUI.open(player, "새 닉네임 입력", "닉네임", (input) -> {
                nickManager.setNickname(player, input);
                open(player); // 입력 후 다시 메뉴 열기
            });
        } else if (slot == SLOT_RESET) {
            GuiLayoutUtils.playClick(player);
            nickManager.clearNickname(player);
            open(player);
        } else if (slot == SLOT_CURRENT) {
            GuiLayoutUtils.playClick(player);
        }
    }
}
