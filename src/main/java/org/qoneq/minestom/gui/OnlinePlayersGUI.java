package org.qoneq.minestom.gui;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.kyori.adventure.text.format.TextDecoration;
import net.minestom.server.MinecraftServer;
import net.minestom.server.component.DataComponents;
import net.minestom.server.entity.Player;
import net.minestom.server.inventory.Inventory;
import net.minestom.server.inventory.InventoryType;
import net.minestom.server.item.ItemStack;
import net.minestom.server.item.Material;

import java.util.List;
import java.util.stream.Collectors;

public class OnlinePlayersGUI {
    private final String actionType;
    private int page = 0;
    private static final int PLAYERS_PER_PAGE = 21;
    private MainMenuGUI mainMenuGUI;
    private PartyGUI partyGUI;
    private GuildGUI guildGUI;
    private FriendGUI friendGUI;

    public OnlinePlayersGUI(String actionType) {
        this.actionType = actionType;
    }

    public void setManagers(MainMenuGUI mainMenuGUI, PartyGUI partyGUI, GuildGUI guildGUI, FriendGUI friendGUI) {
        this.mainMenuGUI = mainMenuGUI;
        this.partyGUI = partyGUI;
        this.guildGUI = guildGUI;
        this.friendGUI = friendGUI;
    }

    public static void openForList(Player player) {
        new OnlinePlayersGUI("list").open(player);
    }

    public void open(Player player) {
        Inventory inventory = new Inventory(InventoryType.CHEST_6_ROW,
                getMenuTitle(actionType));

        setupMenu(inventory, player);
        player.openInventory(inventory);
    }

    private Component getMenuTitle(String actionType) {
        return switch (actionType.toLowerCase()) {
            case "duel" -> Component.text("듀얼 상대 선택", NamedTextColor.BLACK, TextDecoration.BOLD);
            case "party" -> Component.text("파티 초대 대상 선택", NamedTextColor.BLACK, TextDecoration.BOLD);
            case "guild" -> Component.text("길드 초대 대상 선택", NamedTextColor.BLACK, TextDecoration.BOLD);
            case "friend" -> Component.text("친구 추가 대상 선택", NamedTextColor.BLACK, TextDecoration.BOLD);
            default -> Component.text("플레이어 선택", NamedTextColor.BLACK, TextDecoration.BOLD);
        };
    }

    private void setupMenu(Inventory inventory, Player player) {
        inventory.clear();

        // Background
        ItemStack border = ItemStack.builder(Material.BLACK_STAINED_GLASS_PANE)
                .set(DataComponents.CUSTOM_NAME, Component.empty())
                .build();
        ItemStack filler = ItemStack.builder(Material.BLACK_STAINED_GLASS_PANE)
                .set(DataComponents.CUSTOM_NAME, Component.empty())
                .build();

        for (int i = 0; i < 54; i++) {
            int r = i / 9;
            int c = i % 9;
            if (r == 0 || r == 5 || c == 0 || c == 8) {
                inventory.setItemStack(i, border);
            } else {
                inventory.setItemStack(i, filler);
            }
        }

        List<Player> onlinePlayers = MinecraftServer.getConnectionManager().getOnlinePlayers()
                .stream().filter(p -> !p.getUuid().equals(player.getUuid())).collect(Collectors.toList());

        int totalPlayers = onlinePlayers.size();
        int startIndex = page * PLAYERS_PER_PAGE;
        int endIndex = Math.min(startIndex + PLAYERS_PER_PAGE, totalPlayers);

        int[] displaySlots = {
                10, 11, 12, 13, 14, 15, 16,
                19, 20, 21, 22, 23, 24, 25,
                28, 29, 30, 31, 32, 33, 34
        };

        for (int i = startIndex; i < endIndex; i++) {
            Player p = onlinePlayers.get(i);
            ItemStack head = ItemStack.builder(Material.PLAYER_HEAD)
                    .set(DataComponents.CUSTOM_NAME,
                            Component.text(p.getUsername(), NamedTextColor.YELLOW, TextDecoration.BOLD))
                    .set(DataComponents.LORE, List.of(
                            Component.empty(),
                            Component.text("클릭하여 " + getActionVerb(actionType), NamedTextColor.GRAY)))
                    .build();
            inventory.setItemStack(displaySlots[i - startIndex], head);
        }

        // Pagination
        if (page > 0) {
            inventory.setItemStack(45, ItemStack.builder(Material.ARROW)
                    .set(DataComponents.CUSTOM_NAME, Component.text("이전 페이지", NamedTextColor.GREEN))
                    .build());
        }

        if (endIndex < totalPlayers) {
            inventory.setItemStack(53, ItemStack.builder(Material.ARROW)
                    .set(DataComponents.CUSTOM_NAME, Component.text("다음 페이지", NamedTextColor.GREEN))
                    .build());
        }

        // Back
        inventory.setItemStack(49, ItemStack.builder(Material.BARRIER)
                .set(DataComponents.CUSTOM_NAME, Component.text("취소", NamedTextColor.RED, TextDecoration.BOLD))
                .build());
    }

    private String getActionVerb(String actionType) {
        return switch (actionType.toLowerCase()) {
            case "duel" -> "듀얼을 신청합니다.";
            case "party" -> "파티에 초대합니다.";
            case "guild" -> "길드에 초대합니다.";
            case "friend" -> "친구 추가를 요청합니다.";
            default -> "선택합니다.";
        };
    }

    public void handleClick(Player player, int slot, Inventory inventory) {
        if (slot == 49) {
            goBack(player);
            return;
        }

        if (slot == 45) {
            if (page > 0) {
                page--;
                setupMenu(inventory, player);
            }
            return;
        }

        if (slot == 53) {
            page++;
            setupMenu(inventory, player);
            return;
        }

        ItemStack clicked = inventory.getItemStack(slot);
        if (clicked.material() == Material.PLAYER_HEAD) {
            // Logic for selecting a player
            player.closeInventory();
        }
    }

    private void goBack(Player player) {
        switch (actionType.toLowerCase()) {
            case "duel" -> {
                if (mainMenuGUI != null)
                    mainMenuGUI.open(player);
            }
            case "party" -> {
                if (partyGUI != null)
                    partyGUI.open(player);
            }
            case "guild" -> {
                if (guildGUI != null)
                    guildGUI.open(player);
            }
            case "friend" -> {
                if (friendGUI != null)
                    friendGUI.open(player);
            }
            default -> {
                if (mainMenuGUI != null)
                    mainMenuGUI.open(player);
            }
        }
    }
}
