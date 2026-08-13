package org.qoneq.minestom.gui;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.entity.Player;
import net.minestom.server.inventory.Inventory;
import net.minestom.server.inventory.InventoryType;
import net.minestom.server.item.Material;
import org.qoneq.minestom.manager.ChatManager;
import org.qoneq.minestom.util.ColorNames;
import org.qoneq.minestom.manager.PlayerDataManager;
import org.qoneq.minestom.model.PlayerStats;
import org.qoneq.minestom.rank.Rank;

import java.util.List;

public class ChatColorGUI {
    private final ChatManager chatManager;
    private final PlayerDataManager dataManager;
    private MainMenuGUI mainMenuGUI;

    public ChatColorGUI(ChatManager chatManager, PlayerDataManager dataManager) {
        this.chatManager = chatManager;
        this.dataManager = dataManager;
    }

    public void setMainMenuGUI(MainMenuGUI mainMenuGUI) {
        this.mainMenuGUI = mainMenuGUI;
    }

    private static final int SLOT_BACK = GuiLayoutUtils.BOTTOM_CENTER;

    public void open(Player player) {
        Inventory inventory = new Inventory(InventoryType.CHEST_6_ROW, GuiLayoutUtils.title("채팅 색상 설정"));
        GuiLayoutUtils.applyChrome(inventory);

        PlayerStats stats = dataManager.getStats(player.getUuid());
        if (stats == null) return;

        boolean hasPermission = stats.getRank().isAtLeast(Rank.VIP);
        
        List<String> colors = ColorNames.names();
        int[] slots = GuiLayoutUtils.getCenteredSlots(colors.size(), 5);

        for (int i = 0; i < colors.size(); i++) {
            String colorName = colors.get(i);
            int slot = slots[i];
            
            Material mat = getColorMaterial(colorName);
            NamedTextColor textColor = ColorNames.parse(colorName);
            if (textColor == null) textColor = NamedTextColor.WHITE;

            String displayName = colorName.equals("none") ? "기본 색상 복구" : colorName.toUpperCase() + " 색상";
            
            if (hasPermission) {
                inventory.setItemStack(slot, GuiLayoutUtils.buttonWithDescription(
                        mat, Component.text(displayName, textColor), "클릭하여 채팅 색상을 변경합니다.", "클릭하여 선택", NamedTextColor.YELLOW));
            } else {
                inventory.setItemStack(slot, GuiLayoutUtils.namedButton(
                        mat, displayName, NamedTextColor.RED,
                        List.of(GuiLayoutUtils.line("VIP 랭크 이상만 사용 가능합니다.", NamedTextColor.GRAY))));
            }
        }

        inventory.setItemStack(SLOT_BACK, GuiLayoutUtils.backButton());
        
        GuiLayoutUtils.playOpen(player);
        player.openInventory(inventory);
    }

    public void handleClick(Player player, int slot, Inventory inventory) {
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
        if (!stats.getRank().isAtLeast(Rank.VIP)) {
            GuiLayoutUtils.playDeny(player);
            player.sendMessage(Component.text("채팅 색상은 VIP 랭크 이상만 설정할 수 있습니다.", NamedTextColor.RED));
            return;
        }

        List<String> colors = ColorNames.names();
        int[] slots = GuiLayoutUtils.getCenteredSlots(colors.size(), 5);
        
        for (int i = 0; i < colors.size(); i++) {
            if (slots[i] == slot) {
                String colorName = colors.get(i);
                if (ColorNames.isClearName(colorName)) {
                    if (chatManager.setChatColor(player, null)) {
                        GuiLayoutUtils.playSuccess(player);
                        player.sendMessage(Component.text("채팅 색상이 기본 색상으로 복구되었습니다.", NamedTextColor.GREEN));
                    }
                } else {
                    NamedTextColor color = ColorNames.parse(colorName);
                    if (chatManager.setChatColor(player, color)) {
                        GuiLayoutUtils.playSuccess(player);
                        player.sendMessage(Component.text("채팅 색상이 '" + colorName + "'(으)로 설정되었습니다.", NamedTextColor.GREEN));
                    }
                }
                player.closeInventory();
                return;
            }
        }
    }

    private Material getColorMaterial(String name) {
        return switch(name.toLowerCase()) {
            case "red" -> Material.RED_WOOL;
            case "gold", "orange" -> Material.ORANGE_WOOL;
            case "yellow" -> Material.YELLOW_WOOL;
            case "green", "lime" -> Material.LIME_WOOL;
            case "aqua", "cyan" -> Material.LIGHT_BLUE_WOOL;
            case "blue" -> Material.BLUE_WOOL;
            case "pink", "lightpurple" -> Material.PINK_WOOL;
            case "purple", "darkpurple" -> Material.PURPLE_WOOL;
            case "white" -> Material.WHITE_WOOL;
            case "gray", "grey" -> Material.GRAY_WOOL;
            case "darkgray", "darkgrey" -> Material.LIGHT_GRAY_WOOL;
            case "black" -> Material.BLACK_WOOL;
            case "none" -> Material.BARRIER;
            default -> Material.PAPER;
        };
    }
}
