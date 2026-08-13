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
import org.qoneq.minestom.guild.Guild;
import org.qoneq.minestom.guild.GuildManager;
import org.qoneq.minestom.manager.PlayerDataManager;

import java.util.List;

public class GuildGUI {
    private final GuildManager guildManager;
    private final PlayerDataManager playerDataManager;
    private MainMenuGUI mainMenuGUI;

    public GuildGUI(GuildManager guildManager, PlayerDataManager playerDataManager) {
        this.guildManager = guildManager;
        this.playerDataManager = playerDataManager;
    }

    public void setMainMenuGUI(MainMenuGUI mainMenuGUI) {
        this.mainMenuGUI = mainMenuGUI;
    }

    // 슬롯 (3행) — 가운데 4슬롯 (cols 2~5) + 좌우 대칭 컨트롤
    private static final int SLOT_INFO = 10;     // col 1 (정보, 좌)
    private static final int SLOT_CREATE = 12;   // col 3 (생성/초대)
    private static final int SLOT_INVITE = 14;   // col 5 (가입/색상)
    private static final int SLOT_LEAVE = 16;    // col 7 (탈퇴, 우)
    private static final int SLOT_BACK = 22;     // col 4 (하단 중앙)

    public void open(Player player) {
        Inventory inventory = new Inventory(InventoryType.CHEST_3_ROW, GuiLayoutUtils.title("길드 메뉴"));
        GuiLayoutUtils.applyChrome(inventory);

        Guild guild = guildManager.getPlayerGuild(player.getUuid());

        if (guild == null) {
            inventory.setItemStack(SLOT_CREATE, GuiLayoutUtils.buttonWithDescription(
                    Material.EMERALD,
                    GuiLayoutUtils.gradientBold("길드 생성", "#A5D6A7", "#2E7D32"),
                    "나만의 길드를 만드세요!", "클릭하여 길드 생성하기"));
            inventory.setItemStack(SLOT_INVITE, GuiLayoutUtils.buttonWithDescription(
                    Material.BOOK,
                    GuiLayoutUtils.gradientBold("길드 가입", "#80DEEA", "#00838F"),
                    "다른 플레이어의 초대를 받아 길드에 가입하세요.",
                    "클릭하여 초대 수락하기"));
        } else {
            inventory.setItemStack(SLOT_INFO, GuiLayoutUtils.namedButton(
                    Material.PAPER,
                    GuiLayoutUtils.gradientBold("내 길드 정보", "#FFD54F", "#F57F17"),
                    List.of(
                            GuiLayoutUtils.line("이름: " + guild.getName(), NamedTextColor.GRAY),
                            GuiLayoutUtils.line("멤버: " + guild.getMembers().size() + "명", NamedTextColor.GRAY),
                            GuiLayoutUtils.blank(),
                            GuiLayoutUtils.line("클릭하여 상세 정보 보기", NamedTextColor.YELLOW))));
            inventory.setItemStack(SLOT_CREATE, GuiLayoutUtils.buttonWithDescription(
                    Material.PLAYER_HEAD,
                    GuiLayoutUtils.gradientBold("길드 초대", "#EA80FC", "#8E24AA"),
                    "다른 플레이어를 초대합니다.", "클릭하여 플레이어 초대하기"));

            if (guild.isOwner(player.getUuid())) {
                inventory.setItemStack(SLOT_INVITE, GuiLayoutUtils.buttonWithDescription(
                        Material.NAME_TAG,
                        GuiLayoutUtils.gradientBold("길드 색상 변경", "#CE93D8", "#6A1B9A"),
                        "길드의 이름 색상을 변경합니다.", "클릭하여 색상 선택 창 열기"));
            }

            inventory.setItemStack(SLOT_LEAVE, GuiLayoutUtils.namedButton(
                    Material.REDSTONE_BLOCK,
                    GuiLayoutUtils.gradientBold("길드 탈퇴", "#EF9A9A", "#C62828"),
                    List.of(
                            GuiLayoutUtils.line("현재 길드에서 탈퇴합니다.", NamedTextColor.GRAY),
                            GuiLayoutUtils.blank(),
                            GuiLayoutUtils.line("클릭하여 탈퇴 진행", NamedTextColor.YELLOW))));
        }

        inventory.setItemStack(SLOT_BACK, GuiLayoutUtils.backButton());

        GuiLayoutUtils.playOpen(player);
        player.openInventory(inventory);
    }

    public void handleClick(Player player, int slot) {
        Guild guild = guildManager.getPlayerGuild(player.getUuid());

        if (slot == SLOT_BACK) {
            GuiLayoutUtils.playBack(player);
            player.closeInventory();
            if (mainMenuGUI != null) mainMenuGUI.open(player);
            return;
        }

        if (guild == null) {
            switch (slot) {
                case SLOT_CREATE -> {
                    GuiLayoutUtils.playClick(player);
                    player.closeInventory();
                    org.qoneq.minestom.util.AnvilInputGUI.openWithCommandTemplate(
                            player, "길드 이름 입력", "이름입력", "guild create %input%");
                }
                case SLOT_INVITE -> {
                    GuiLayoutUtils.playClick(player);
                    net.minestom.server.MinecraftServer.getCommandManager().execute(player, "guild accept");
                    net.minestom.server.MinecraftServer.getSchedulerManager().buildTask(() -> open(player))
                            .delay(net.minestom.server.timer.TaskSchedule.tick(2)).schedule();
                }
                default -> { /* no-op */ }
            }
            return;
        }

        switch (slot) {
            case SLOT_INFO -> {
                // Info: send to chat but don't close GUI
                GuiLayoutUtils.playClick(player);
                player.sendMessage(Component.text("길드 정보: " + guild.getName(), NamedTextColor.YELLOW));
            }
            case SLOT_CREATE -> {
                GuiLayoutUtils.playClick(player);
                player.closeInventory();
                org.qoneq.minestom.util.AnvilInputGUI.openWithCommandTemplate(
                        player, "초대할 플레이어 이름", "플레이어명", "guild invite %input%");
            }
            case SLOT_INVITE -> {
                if (guild.isOwner(player.getUuid())) {
                    org.qoneq.minestom.model.PlayerStats stats = playerDataManager.getStats(player.getUuid());
                    // 닉네임 사용 중에는 선택 랭크 기준
                    if (stats != null && org.qoneq.minestom.manager.NickManager.getEffectiveRank(
                            player.getUuid(), stats.getRank()).canGuildColor()) {
                        GuiLayoutUtils.playClick(player);
                        new GuildColorGUI(guild, this).open(player);
                    } else {
                        GuiLayoutUtils.playDeny(player);
                        player.sendMessage(Component.text(
                                "길드 색상을 변경하려면 더 높은 랭크가 필요합니다.",
                                NamedTextColor.RED));
                    }
                }
            }
            case SLOT_LEAVE -> {
                GuiLayoutUtils.playSuccess(player);
                guildManager.removeMember(player.getUuid());
                player.sendMessage(Component.text("길드에서 탈퇴했습니다.", NamedTextColor.RED));
                open(player); // Refresh
            }
            default -> { /* no-op */ }
        }
    }
}
