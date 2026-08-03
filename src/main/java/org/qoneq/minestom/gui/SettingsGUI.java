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
import org.qoneq.minestom.manager.PlayerDataManager;
import org.qoneq.minestom.model.PlayerStats;
import org.qoneq.minestom.game.GameManager;

import java.util.List;

public class SettingsGUI {
    private final PlayerDataManager dataManager;
    private final GameManager gameManager;
    private org.qoneq.minestom.manager.LobbyManager lobbyManager;
    private MainMenuGUI mainMenuGUI;

    public SettingsGUI(PlayerDataManager dataManager, GameManager gameManager, org.qoneq.minestom.manager.LobbyManager lobbyManager) {
        this.dataManager = dataManager;
        this.gameManager = gameManager;
        this.lobbyManager = lobbyManager;
    }

    public SettingsGUI(PlayerDataManager dataManager, GameManager gameManager, org.qoneq.minestom.manager.NameTagManager nameTagManager, org.qoneq.minestom.manager.ScoreboardManager scoreboardManager, org.qoneq.minestom.manager.LobbyManager lobbyManager) {
        this(dataManager, gameManager, lobbyManager);
    }

    public void setMainMenuGUI(MainMenuGUI mainMenuGUI) {
        this.mainMenuGUI = mainMenuGUI;
    }

    public void open(Player player) {
        Inventory inventory = new Inventory(InventoryType.CHEST_6_ROW,
                Component.text("개인 설정", NamedTextColor.BLACK, TextDecoration.BOLD));

        setupMenu(inventory, player);
        player.openInventory(inventory);
    }

    private void setupMenu(Inventory inventory, Player player) {
        inventory.clear();
        PlayerStats stats = dataManager.getStats(player.getUuid());

        // Background
        ItemStack border = ItemStack.builder(Material.BLACK_STAINED_GLASS_PANE)
                .set(DataComponents.CUSTOM_NAME, Component.empty())
                .build();
        ItemStack filler = ItemStack.builder(Material.GRAY_STAINED_GLASS_PANE)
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

        // Emergency Toggle (20)
        boolean emergencyEnabled = stats.isEmergencyEnabled();
        inventory.setItemStack(20, ItemStack.builder(emergencyEnabled ? Material.LIME_DYE : Material.GRAY_DYE)
                .set(DataComponents.CUSTOM_NAME, Component.text("비상 정지 시스템", NamedTextColor.RED, TextDecoration.BOLD))
                .set(DataComponents.LORE, List.of(
                        Component.text("서버 종료/리로드 시", NamedTextColor.GRAY),
                        Component.text("게임 자동 중단 여부", NamedTextColor.GRAY),
                        Component.empty(),
                        Component.text("현재 상태: ", NamedTextColor.WHITE)
                                .append(Component.text(emergencyEnabled ? "켜짐" : "꺼짐",
                                        emergencyEnabled ? NamedTextColor.GREEN : NamedTextColor.RED)),
                        Component.empty(),
                        Component.text("클릭하여 토글", NamedTextColor.YELLOW)))
                .build());

        // Same Kit Visibility Toggle (31)
        boolean onlySameKit = stats.isOnlySeeSameKit();
        inventory.setItemStack(31, ItemStack.builder(onlySameKit ? Material.ENDER_EYE : Material.ENDER_PEARL)
                .set(DataComponents.CUSTOM_NAME, Component.text("같은 킷 플레이어만 보기", NamedTextColor.GREEN, TextDecoration.BOLD))
                .set(DataComponents.LORE, List.of(
                        Component.text("FFA에서 자신과 같은 킷을", NamedTextColor.GRAY),
                        Component.text("사용 중인 플레이어만 보이게 합니다.", NamedTextColor.GRAY),
                        Component.empty(),
                        Component.text("현재 상태: ", NamedTextColor.WHITE)
                                .append(Component.text(onlySameKit ? "켜짐" : "꺼짐",
                                        onlySameKit ? NamedTextColor.GREEN : NamedTextColor.RED)),
                        Component.empty(),
                        Component.text("클릭하여 토글", NamedTextColor.YELLOW)))
                .build());

        // Kill Message Style (22)
        inventory.setItemStack(22, ItemStack.builder(Material.PAPER)
                .set(DataComponents.CUSTOM_NAME,
                        Component.text("킬 메시지 스타일", NamedTextColor.YELLOW, TextDecoration.BOLD))
                .set(DataComponents.LORE, List.of(
                        Component.text("상대를 처치했을 때 나타나는", NamedTextColor.GRAY),
                        Component.text("메시지 형식을 변경합니다.", NamedTextColor.GRAY),
                        Component.empty(),
                        Component.text("클릭하여 설정 창 열기", NamedTextColor.YELLOW)))
                .build());

        // Tier Visibility Toggle (32)
        boolean showTier = stats.isShowTier();
        inventory.setItemStack(32, ItemStack.builder(showTier ? Material.DIAMOND : Material.COAL)
                .set(DataComponents.CUSTOM_NAME, Component.text("네임태그 티어 표시", NamedTextColor.AQUA, TextDecoration.BOLD))
                .set(DataComponents.LORE, List.of(
                        Component.text("네임태그에 티어를 표시합니다.", NamedTextColor.GRAY),
                        Component.empty(),
                        Component.text("현재 상태: ", NamedTextColor.WHITE)
                                .append(Component.text(showTier ? "켜짐" : "꺼짐",
                                        showTier ? NamedTextColor.GREEN : NamedTextColor.RED)),
                        Component.empty(),
                        Component.text("클릭하여 토글", NamedTextColor.YELLOW)))
                .build());

        // Guild Visibility Toggle (33)
        boolean showGuild = stats.isShowGuild();
        inventory.setItemStack(33, ItemStack.builder(showGuild ? Material.GOLD_INGOT : Material.IRON_INGOT)
                .set(DataComponents.CUSTOM_NAME, Component.text("네임태그 길드 표시", NamedTextColor.GOLD, TextDecoration.BOLD))
                .set(DataComponents.LORE, List.of(
                        Component.text("네임태그에 소속 길드를 표시합니다.", NamedTextColor.GRAY),
                        Component.empty(),
                        Component.text("현재 상태: ", NamedTextColor.WHITE)
                                .append(Component.text(showGuild ? "켜짐" : "꺼짐",
                                        showGuild ? NamedTextColor.GREEN : NamedTextColor.RED)),
                        Component.empty(),
                        Component.text("클릭하여 토글", NamedTextColor.YELLOW)))
                .build());

        // Lobby Fly Toggle (34)
        boolean lobbyFly = stats.isLobbyFlyEnabled();
        inventory.setItemStack(34, ItemStack.builder(lobbyFly ? Material.FEATHER : Material.STRUCTURE_VOID)
                .set(DataComponents.CUSTOM_NAME, Component.text("로비 비행", NamedTextColor.AQUA, TextDecoration.BOLD))
                .set(DataComponents.LORE, List.of(
                        Component.text("로비에서 비행 기능을 사용합니다.", NamedTextColor.GRAY),
                        Component.text("(비행 권한이 있는 랭크만 적용됩니다)", NamedTextColor.DARK_GRAY),
                        Component.empty(),
                        Component.text("현재 상태: ", NamedTextColor.WHITE)
                                .append(Component.text(lobbyFly ? "켜짐" : "꺼짐",
                                        lobbyFly ? NamedTextColor.GREEN : NamedTextColor.RED)),
                        Component.empty(),
                        Component.text("클릭하여 토글", NamedTextColor.YELLOW)))
                .build());

        // Back (49)
        inventory.setItemStack(49, ItemStack.builder(Material.BARRIER)
                .set(DataComponents.CUSTOM_NAME, Component.text("뒤로가기", NamedTextColor.RED, TextDecoration.BOLD).decoration(TextDecoration.ITALIC, false))
                .build());
    }

    public void handleClick(Player player, int slot, Inventory inventory) {
        if (slot == 49) {
            if (mainMenuGUI != null)
                mainMenuGUI.open(player);
            else
                player.closeInventory();
            return;
        }

        PlayerStats stats = dataManager.getStats(player.getUuid());
        if (slot == 20) {
            boolean newState = !stats.isEmergencyEnabled();
            stats.setEmergencyEnabled(newState);
            player.sendMessage(Component.text("[!] 비상 정지 시스템이 " + (newState ? "활성화" : "비활성화") + "되었습니다.", 
                newState ? NamedTextColor.GREEN : NamedTextColor.RED));
            setupMenu(inventory, player);
        } else if (slot == 31) {
            boolean newState = !stats.isOnlySeeSameKit();
            stats.setOnlySeeSameKit(newState);
            player.sendMessage(Component.text("[!] 같은 킷 플레이어만 보기 설정이 " + (newState ? "활성화" : "비활성화") + "되었습니다.", 
                newState ? NamedTextColor.GREEN : NamedTextColor.RED));
            
            // 가시성 즉시 갱신
            if (gameManager != null) {
                gameManager.refreshVisibility(player);
            }
            
            setupMenu(inventory, player);
        } else if (slot == 22) {
            // player.chat("/km");
        } else if (slot == 32) {
            boolean newState = !stats.isShowTier();
            stats.setShowTier(newState);
            player.sendMessage(Component.text("[!] 네임태그 티어 표시 설정이 " + (newState ? "활성화" : "비활성화") + "되었습니다.", 
                newState ? NamedTextColor.GREEN : NamedTextColor.RED));
            org.qoneq.minestom.Main.getNameTagManager().updateNameTag(player);
            setupMenu(inventory, player);
        } else if (slot == 33) {
            boolean newState = !stats.isShowGuild();
            stats.setShowGuild(newState);
            player.sendMessage(Component.text("[!] 네임태그 길드 표시 설정이 " + (newState ? "활성화" : "비활성화") + "되었습니다.", 
                newState ? NamedTextColor.GREEN : NamedTextColor.RED));
            org.qoneq.minestom.Main.getNameTagManager().updateNameTag(player);
            setupMenu(inventory, player);
        } else if (slot == 34) {
            boolean newState = !stats.isLobbyFlyEnabled();
            stats.setLobbyFlyEnabled(newState);
            player.sendMessage(Component.text("[!] 로비 비행 기능이 " + (newState ? "활성화" : "비활성화") + "되었습니다.", 
                newState ? NamedTextColor.GREEN : NamedTextColor.RED));
            
            // 즉시 비행 상태 업데이트 (로비에 있을 경우)
            if (player.getInstance() != null && gameManager != null && player.getInstance().equals(gameManager.getWorldManager().getLobby())) {
                boolean canFly = stats.getRank().canFly() && newState;
                player.setAllowFlying(canFly);
                if (!canFly) {
                    player.setFlying(false);
                }
            }
            setupMenu(inventory, player);
        }
    }
}
