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

import java.util.ArrayList;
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

    public void open(Player player) {
        Inventory inventory = new Inventory(InventoryType.CHEST_3_ROW,
                Component.text("길드 메뉴", NamedTextColor.DARK_GRAY, TextDecoration.BOLD));

        // Fill background
        ItemStack border = ItemStack.builder(Material.BLACK_STAINED_GLASS_PANE)
                .set(DataComponents.CUSTOM_NAME, Component.empty())
                .build();
        ItemStack filler = ItemStack.builder(Material.GRAY_STAINED_GLASS_PANE)
                .set(DataComponents.CUSTOM_NAME, Component.empty())
                .build();

        for (int i = 0; i < 27; i++) {
            int row = i / 9;
            int col = i % 9;
            if (row == 0 || row == 2 || col == 0 || col == 8) {
                inventory.setItemStack(i, border);
            } else {
                inventory.setItemStack(i, filler);
            }
        }

        Guild guild = guildManager.getPlayerGuild(player.getUuid());

        if (guild == null) {
            // No Guild: Create or Join
            inventory.setItemStack(12, ItemStack.builder(Material.EMERALD)
                    .set(DataComponents.CUSTOM_NAME, Component.text("길드 생성", NamedTextColor.GREEN, TextDecoration.BOLD)
                            .decoration(TextDecoration.ITALIC, false))
                    .set(DataComponents.LORE, List.of(
                            Component.text("나만의 길드를 만드세요!", NamedTextColor.GRAY)
                                    .decoration(TextDecoration.ITALIC, false),
                            Component.empty().decoration(TextDecoration.ITALIC, false),
                            Component.text("§e[클릭] §f길드 생성하기", NamedTextColor.YELLOW)
                                    .decoration(TextDecoration.ITALIC, false)))
                    .build());

            inventory.setItemStack(14, ItemStack.builder(Material.BOOK)
                    .set(DataComponents.CUSTOM_NAME,
                            Component.text("길드 가입", NamedTextColor.YELLOW, TextDecoration.BOLD)
                                    .decoration(TextDecoration.ITALIC, false))
                    .set(DataComponents.LORE, List.of(
                            Component.text("다른 플레이어의 초대를 받아", NamedTextColor.GRAY)
                                    .decoration(TextDecoration.ITALIC, false),
                            Component.text("길드에 가입하세요.", NamedTextColor.GRAY)
                                    .decoration(TextDecoration.ITALIC, false),
                            Component.empty().decoration(TextDecoration.ITALIC, false),
                            Component.text("§e[클릭] §f초대 수락하기", NamedTextColor.YELLOW)
                                    .decoration(TextDecoration.ITALIC, false)))
                    .build());
        } else {
            // Has Guild: Info, Invite, Color, Leave
            inventory.setItemStack(10, ItemStack.builder(Material.PAPER)
                    .set(DataComponents.CUSTOM_NAME,
                            Component.text("내 길드 정보", NamedTextColor.YELLOW, TextDecoration.BOLD)
                                    .decoration(TextDecoration.ITALIC, false))
                    .set(DataComponents.LORE, List.of(
                            Component.text("이름: " + guild.getName(), NamedTextColor.GRAY)
                                    .decoration(TextDecoration.ITALIC, false),
                            Component.text("멤버: " + guild.getMembers().size() + "명", NamedTextColor.GRAY)
                                    .decoration(TextDecoration.ITALIC, false),
                            Component.empty().decoration(TextDecoration.ITALIC, false),
                            Component.text("§e[클릭] §f상세 정보 보기", NamedTextColor.YELLOW)
                                    .decoration(TextDecoration.ITALIC, false)))
                    .build());

            inventory.setItemStack(12, ItemStack.builder(Material.PLAYER_HEAD)
                    .set(DataComponents.CUSTOM_NAME, Component.text("길드 초대", NamedTextColor.GREEN, TextDecoration.BOLD)
                            .decoration(TextDecoration.ITALIC, false))
                    .set(DataComponents.LORE, List.of(
                            Component.text("다른 플레이어를 초대합니다.", NamedTextColor.GRAY)
                                    .decoration(TextDecoration.ITALIC, false),
                            Component.empty().decoration(TextDecoration.ITALIC, false),
                            Component.text("§e[클릭] §f플레이어 초대하기", NamedTextColor.YELLOW)
                                    .decoration(TextDecoration.ITALIC, false)))
                    .build());

            if (guild.isOwner(player.getUuid())) {
                inventory.setItemStack(14, ItemStack.builder(Material.NAME_TAG)
                        .set(DataComponents.CUSTOM_NAME,
                                Component.text("길드 색상 변경", NamedTextColor.AQUA, TextDecoration.BOLD)
                                        .decoration(TextDecoration.ITALIC, false))
                        .set(DataComponents.LORE, List.of(
                                Component.text("길드의 이름 색상을 변경합니다.", NamedTextColor.GRAY)
                                        .decoration(TextDecoration.ITALIC, false),
                                Component.empty().decoration(TextDecoration.ITALIC, false),
                                Component.text("§e[클릭] §f색상 선택 창 열기", NamedTextColor.YELLOW)
                                        .decoration(TextDecoration.ITALIC, false)))
                        .build());
            }

            inventory.setItemStack(16, ItemStack.builder(Material.REDSTONE_BLOCK)
                    .set(DataComponents.CUSTOM_NAME, Component.text("길드 탈퇴", NamedTextColor.RED, TextDecoration.BOLD)
                            .decoration(TextDecoration.ITALIC, false))
                    .set(DataComponents.LORE, List.of(
                            Component.text("현재 길드에서 탈퇴합니다.", NamedTextColor.GRAY)
                                    .decoration(TextDecoration.ITALIC, false),
                            Component.empty().decoration(TextDecoration.ITALIC, false),
                            Component.text("§e[클릭] §f탈퇴 진행", NamedTextColor.YELLOW)
                                    .decoration(TextDecoration.ITALIC, false)))
                    .build());
        }

        // Back button
        inventory.setItemStack(22, ItemStack.builder(Material.BARRIER)
                .set(DataComponents.CUSTOM_NAME, Component.text("뒤로가기", NamedTextColor.RED, TextDecoration.BOLD).decoration(TextDecoration.ITALIC, false))
                .build());

        player.openInventory(inventory);
    }

    public void handleClick(Player player, int slot) {
        Guild guild = guildManager.getPlayerGuild(player.getUuid());

        if (slot == 22) {
            player.closeInventory();
            if (mainMenuGUI != null) {
                mainMenuGUI.open(player);
            }
            return;
        }

        if (guild == null) {
            if (slot == 12) {
                player.closeInventory();
                org.qoneq.minestom.util.AnvilInputGUI.openWithCommandTemplate(
                        player, "길드 이름 입력", "이름입력", "guild create %input%");
            } else if (slot == 14) {
                net.minestom.server.MinecraftServer.getCommandManager().execute(player, "guild accept");
                net.minestom.server.MinecraftServer.getSchedulerManager().buildTask(() -> open(player))
                    .delay(net.minestom.server.timer.TaskSchedule.tick(2)).schedule();
            }
        } else {
            if (slot == 10) {
                // Info: send to chat but don't close GUI
                player.sendMessage(Component.text("길드 정보: " + guild.getName(), NamedTextColor.YELLOW));
            } else if (slot == 12) {
                player.closeInventory();
                org.qoneq.minestom.util.AnvilInputGUI.openWithCommandTemplate(
                        player, "초대할 플레이어 이름", "플레이어명", "guild invite %input%");
            } else if (slot == 14 && guild.isOwner(player.getUuid())) {
                org.qoneq.minestom.model.PlayerStats stats = playerDataManager.getStats(player.getUuid());
                if (stats != null && stats.getRank().canGuildColor()) {
                    new GuildColorGUI(guild, this).open(player);
                } else {
                    player.sendMessage(Component.text("길드 색상을 변경하려면 더 높은 랭크가 필요합니다.", NamedTextColor.RED));
                }
            } else if (slot == 16) {
                // Leave logic
                guildManager.removeMember(player.getUuid());
                player.sendMessage(Component.text("길드에서 탈퇴했습니다.", NamedTextColor.RED));
                open(player); // Refresh
            }
        }
    }
}
