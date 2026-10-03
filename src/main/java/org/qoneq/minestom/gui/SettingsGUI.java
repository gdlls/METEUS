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
    private org.qoneq.minestom.manager.NameTagManager nameTagManager;
    private MainMenuGUI mainMenuGUI;
    private KillMessageGUI killMessageGUI;

    public SettingsGUI(PlayerDataManager dataManager, GameManager gameManager, org.qoneq.minestom.manager.LobbyManager lobbyManager) {
        this.dataManager = dataManager;
        this.gameManager = gameManager;
        this.lobbyManager = lobbyManager;
    }

    public SettingsGUI(PlayerDataManager dataManager, GameManager gameManager, org.qoneq.minestom.manager.NameTagManager nameTagManager, org.qoneq.minestom.manager.ScoreboardManager scoreboardManager, org.qoneq.minestom.manager.LobbyManager lobbyManager) {
        this(dataManager, gameManager, lobbyManager);
        this.nameTagManager = nameTagManager;
    }

    private org.qoneq.minestom.manager.NameTagManager nameTags() {
        return nameTagManager != null ? nameTagManager : org.qoneq.minestom.Main.getNameTagManager();
    }

    public void setMainMenuGUI(MainMenuGUI mainMenuGUI) {
        this.mainMenuGUI = mainMenuGUI;
    }

    public void setKillMessageGUI(KillMessageGUI killMessageGUI) {
        this.killMessageGUI = killMessageGUI;
    }

    // 슬롯 (6행) — 5개 토글은 row 2 (cols 2~6) 가운데 대칭 배치, 뒤로는 하단 중앙
    private static final int SLOT_SAME_KIT = 20;
    private static final int SLOT_KILL_MSG = 21;
    private static final int SLOT_SHOW_TIER = 22;
    private static final int SLOT_SHOW_GUILD = 23;
    private static final int SLOT_LOBBY_FLY = 24;
    private static final int SLOT_BACK = 49;

    public void open(Player player) {
        Inventory inventory = new Inventory(InventoryType.CHEST_6_ROW, GuiLayoutUtils.title("개인 설정"));

        setupMenu(inventory, player);
        GuiLayoutUtils.playOpen(player);
        player.openInventory(inventory);
    }

    private void setupMenu(Inventory inventory, Player player) {
        inventory.clear();
        PlayerStats stats = dataManager.getStats(player.getUuid());
        if (stats == null) return;

        GuiLayoutUtils.applyChrome(inventory);

        inventory.setItemStack(SLOT_SAME_KIT, buildSameKitToggle(stats));
        inventory.setItemStack(SLOT_KILL_MSG, buildKillMessageButton());
        inventory.setItemStack(SLOT_SHOW_TIER, buildShowTierToggle(stats));
        inventory.setItemStack(SLOT_SHOW_GUILD, buildShowGuildToggle(stats));
        inventory.setItemStack(SLOT_LOBBY_FLY, buildLobbyFlyToggle(stats));
        inventory.setItemStack(SLOT_BACK, GuiLayoutUtils.backButton());
    }

    private ItemStack buildSameKitToggle(PlayerStats stats) {
        boolean on = stats.isOnlySeeSameKit();
        return GuiLayoutUtils.namedButton(
                on ? Material.ENDER_EYE : Material.ENDER_PEARL,
                "같은 킷 플레이어만 보기", NamedTextColor.DARK_AQUA,
                List.of(
                        GuiLayoutUtils.line("FFA에서 자신과 같은 킷을", NamedTextColor.GRAY),
                        GuiLayoutUtils.line("사용 중인 플레이어만 보이게 합니다.", NamedTextColor.GRAY),
                        GuiLayoutUtils.blank(),
                        GuiLayoutUtils.line("현재 상태: ", NamedTextColor.WHITE)
                                .append(GuiLayoutUtils.line(on ? "켜짐" : "꺼짐",
                                        on ? NamedTextColor.GREEN : NamedTextColor.RED)),
                        GuiLayoutUtils.blank(),
                        GuiLayoutUtils.line("클릭하여 토글", NamedTextColor.YELLOW)));
    }

    private ItemStack buildKillMessageButton() {
        return GuiLayoutUtils.namedButton(
                Material.PAPER, "킬 메시지 스타일", NamedTextColor.GOLD,
                List.of(
                        GuiLayoutUtils.line("상대를 처치했을 때 나타나는", NamedTextColor.GRAY),
                        GuiLayoutUtils.line("메시지 형식을 변경합니다.", NamedTextColor.GRAY),
                        GuiLayoutUtils.blank(),
                        GuiLayoutUtils.line("클릭하여 설정 창 열기", NamedTextColor.YELLOW)));
    }

    private ItemStack buildShowTierToggle(PlayerStats stats) {
        boolean on = stats.isShowTier();
        return GuiLayoutUtils.namedButton(
                on ? Material.DIAMOND : Material.COAL,
                "네임태그 티어 표시", NamedTextColor.AQUA,
                List.of(
                        GuiLayoutUtils.line("네임태그에 티어를 표시합니다.", NamedTextColor.GRAY),
                        GuiLayoutUtils.blank(),
                        GuiLayoutUtils.line("현재 상태: ", NamedTextColor.WHITE)
                                .append(GuiLayoutUtils.line(on ? "켜짐" : "꺼짐",
                                        on ? NamedTextColor.GREEN : NamedTextColor.RED)),
                        GuiLayoutUtils.blank(),
                        GuiLayoutUtils.line("클릭하여 토글", NamedTextColor.YELLOW)));
    }

    private ItemStack buildShowGuildToggle(PlayerStats stats) {
        boolean on = stats.isShowGuild();
        return GuiLayoutUtils.namedButton(
                on ? Material.GOLD_INGOT : Material.IRON_INGOT,
                "네임태그 길드 표시", NamedTextColor.RED,
                List.of(
                        GuiLayoutUtils.line("네임태그에 소속 길드를 표시합니다.", NamedTextColor.GRAY),
                        GuiLayoutUtils.blank(),
                        GuiLayoutUtils.line("현재 상태: ", NamedTextColor.WHITE)
                                .append(GuiLayoutUtils.line(on ? "켜짐" : "꺼짐",
                                        on ? NamedTextColor.GREEN : NamedTextColor.RED)),
                        GuiLayoutUtils.blank(),
                        GuiLayoutUtils.line("클릭하여 토글", NamedTextColor.YELLOW)));
    }

    private ItemStack buildLobbyFlyToggle(PlayerStats stats) {
        boolean on = stats.isLobbyFlyEnabled();
        return GuiLayoutUtils.namedButton(
                on ? Material.FEATHER : Material.STRUCTURE_VOID,
                "로비 비행", NamedTextColor.LIGHT_PURPLE,
                List.of(
                        GuiLayoutUtils.line("로비에서 비행 기능을 사용합니다.", NamedTextColor.GRAY),
                        GuiLayoutUtils.line("(비행 권한이 있는 랭크만 적용됩니다)", NamedTextColor.WHITE),
                        GuiLayoutUtils.blank(),
                        GuiLayoutUtils.line("현재 상태: ", NamedTextColor.WHITE)
                                .append(GuiLayoutUtils.line(on ? "켜짐" : "꺼짐",
                                        on ? NamedTextColor.GREEN : NamedTextColor.RED)),
                        GuiLayoutUtils.blank(),
                        GuiLayoutUtils.line("클릭하여 토글", NamedTextColor.YELLOW)));
    }

    public void handleClick(Player player, int slot, Inventory inventory) {
        if (slot == SLOT_BACK) {
            GuiLayoutUtils.playBack(player);
            if (mainMenuGUI != null)
                mainMenuGUI.open(player);
            else
                player.closeInventory();
            return;
        }

        PlayerStats stats = dataManager.getStats(player.getUuid());
        if (stats == null) return;

        switch (slot) {
            case SLOT_SAME_KIT -> {
                boolean newState = !stats.isOnlySeeSameKit();
                stats.setOnlySeeSameKit(newState);
                player.sendMessage(Component.text(
                        "[!] 같은 킷 플레이어만 보기 설정이 " + (newState ? "활성화" : "비활성화") + "되었습니다.",
                        newState ? NamedTextColor.GREEN : NamedTextColor.RED));
                if (gameManager != null) gameManager.refreshVisibility(player);
                GuiLayoutUtils.playClick(player);
                setupMenu(inventory, player);
            }
            case SLOT_KILL_MSG -> {
                if (killMessageGUI != null) {
                    GuiLayoutUtils.playClick(player);
                    killMessageGUI.open(player);
                } else {
                    GuiLayoutUtils.playDeny(player);
                }
            }
            case SLOT_SHOW_TIER -> {
                boolean newState = !stats.isShowTier();
                stats.setShowTier(newState);
                player.sendMessage(Component.text(
                        "[!] 네임태그 티어 표시 설정이 " + (newState ? "활성화" : "비활성화") + "되었습니다.",
                        newState ? NamedTextColor.GREEN : NamedTextColor.RED));
                nameTags().updateNameTag(player);
                GuiLayoutUtils.playClick(player);
                setupMenu(inventory, player);
            }
            case SLOT_SHOW_GUILD -> {
                boolean newState = !stats.isShowGuild();
                stats.setShowGuild(newState);
                player.sendMessage(Component.text(
                        "[!] 네임태그 길드 표시 설정이 " + (newState ? "활성화" : "비활성화") + "되었습니다.",
                        newState ? NamedTextColor.GREEN : NamedTextColor.RED));
                nameTags().updateNameTag(player);
                GuiLayoutUtils.playClick(player);
                setupMenu(inventory, player);
            }
            case SLOT_LOBBY_FLY -> {
                boolean newState = !stats.isLobbyFlyEnabled();
                stats.setLobbyFlyEnabled(newState);
                player.sendMessage(Component.text(
                        "[!] 로비 비행 기능이 " + (newState ? "활성화" : "비활성화") + "되었습니다.",
                        newState ? NamedTextColor.GREEN : NamedTextColor.RED));
                if (player.getInstance() != null && gameManager != null
                        && player.getInstance().equals(gameManager.getWorldManager().getLobby())) {
                    // 닉네임 사용 중에는 선택 랭크의 비행 혜택만 적용
                    boolean canFly = org.qoneq.minestom.manager.NickManager.getEffectiveRank(
                            player.getUuid(), stats.getRank()).canFly() && newState;
                    player.setAllowFlying(canFly);
                    if (!canFly) player.setFlying(false);
                }
                GuiLayoutUtils.playClick(player);
                setupMenu(inventory, player);
            }
            default -> { /* ignore */ }
        }
    }
}
