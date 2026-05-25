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
import org.qoneq.minestom.manager.DuelManager;
import org.qoneq.minestom.util.PlayerUtils;

import java.util.List;

public class PlayerInteractGUI {
    private static final String TITLE_PREFIX = "플레이어 메뉴: ";
    private static final String OLD_ENGLISH_TITLE_PREFIX = "Player Menu: ";
    private static final String OLD_KOREAN_TITLE_PREFIX = "플레이어 메뉴: ";

    private static final int INFO_SLOT = 4;
    private static final int DUEL_SLOT = 20;
    private static final int STATS_SLOT = 22;
    private static final int PARTY_SLOT = 24;
    private static final int FRIEND_SLOT = 30;
    private static final int GUILD_SLOT = 32;
    private static final int CLOSE_SLOT = 40;

    public static void open(Player viewer, Player target) {
        Inventory inventory = new Inventory(InventoryType.CHEST_5_ROW,
                Component.text(TITLE_PREFIX + target.getUsername(), NamedTextColor.DARK_GRAY, TextDecoration.BOLD));

        ItemStack border = pane(Material.BLACK_STAINED_GLASS_PANE);
        ItemStack filler = pane(Material.GRAY_STAINED_GLASS_PANE);
        ItemStack accent = pane(Material.LIGHT_BLUE_STAINED_GLASS_PANE);

        for (int slot = 0; slot < 45; slot++) {
            boolean edge = slot < 9 || slot >= 36 || slot % 9 == 0 || slot % 9 == 8;
            inventory.setItemStack(slot, edge ? border : filler);
        }
        for (int slot : new int[]{10, 11, 15, 16, 28, 29, 33, 34}) {
            inventory.setItemStack(slot, accent);
        }

        inventory.setItemStack(INFO_SLOT, infoItem(target));
        inventory.setItemStack(DUEL_SLOT, action(Material.DIAMOND_SWORD, "듀얼 신청", NamedTextColor.RED, List.of(
                line("킷과 라운드를 정한 뒤 1대1을 요청합니다.", NamedTextColor.GRAY),
                line("상대가 수락하면 선택한 설정으로 시작됩니다.", NamedTextColor.DARK_GRAY),
                Component.empty().decoration(TextDecoration.ITALIC, false),
                line("클릭해서 설정 열기", NamedTextColor.YELLOW))));
        inventory.setItemStack(STATS_SLOT, action(Material.BOOK, "전적 보기", NamedTextColor.AQUA, List.of(
                line(target.getUsername() + "님의 전적 화면을 엽니다.", NamedTextColor.GRAY),
                Component.empty().decoration(TextDecoration.ITALIC, false),
                line("클릭해서 확인", NamedTextColor.YELLOW))));
        inventory.setItemStack(PARTY_SLOT, action(Material.CAKE, "파티 초대", NamedTextColor.LIGHT_PURPLE, List.of(
                line("내 파티로 초대합니다.", NamedTextColor.GRAY),
                Component.empty().decoration(TextDecoration.ITALIC, false),
                line("클릭해서 초대", NamedTextColor.YELLOW))));
        inventory.setItemStack(FRIEND_SLOT, action(Material.POPPY, "친구 추가", NamedTextColor.GREEN, List.of(
                line("친구 요청을 보냅니다.", NamedTextColor.GRAY),
                Component.empty().decoration(TextDecoration.ITALIC, false),
                line("클릭해서 요청", NamedTextColor.YELLOW))));
        inventory.setItemStack(GUILD_SLOT, action(Material.GOLD_INGOT, "길드 초대", NamedTextColor.GOLD, List.of(
                line("내 길드로 초대합니다.", NamedTextColor.GRAY),
                Component.empty().decoration(TextDecoration.ITALIC, false),
                line("클릭해서 초대", NamedTextColor.YELLOW))));
        inventory.setItemStack(CLOSE_SLOT, action(Material.BARRIER, "닫기", NamedTextColor.RED, List.of(
                line("메뉴를 닫습니다.", NamedTextColor.GRAY))));

        viewer.openInventory(inventory);
    }

    public static boolean isMenuTitle(String title) {
        return title != null && (title.startsWith(TITLE_PREFIX)
                || title.startsWith(OLD_ENGLISH_TITLE_PREFIX)
                || title.startsWith(OLD_KOREAN_TITLE_PREFIX));
    }

    public static void handleClick(Player player, int slot, String titleStr, DuelManager duelManager) {
        if (!isMenuTitle(titleStr)) {
            return;
        }
        if (slot == CLOSE_SLOT) {
            player.closeInventory();
            return;
        }

        String targetName = targetName(titleStr);
        switch (slot) {
            case DUEL_SLOT -> {
                Player target = PlayerUtils.getOnlinePlayerByUsername(targetName);
                if (target == null) {
                    player.closeInventory();
                    player.sendMessage(Component.text("대상을 찾을 수 없습니다.", NamedTextColor.RED));
                    return;
                }
                DuelInviteGUI.open(player, target);
            }
            case STATS_SLOT -> {
                player.closeInventory();
                MinecraftServer.getCommandManager().execute(player, "stats " + targetName);
            }
            case PARTY_SLOT -> {
                player.closeInventory();
                MinecraftServer.getCommandManager().execute(player, "party invite " + targetName);
            }
            case FRIEND_SLOT -> {
                player.closeInventory();
                MinecraftServer.getCommandManager().execute(player, "friend add " + targetName);
            }
            case GUILD_SLOT -> {
                player.closeInventory();
                MinecraftServer.getCommandManager().execute(player, "guild invite " + targetName);
            }
            default -> {
            }
        }
    }

    private static String targetName(String title) {
        if (title.startsWith(TITLE_PREFIX)) {
            return title.substring(TITLE_PREFIX.length()).trim();
        }
        if (title.startsWith(OLD_ENGLISH_TITLE_PREFIX)) {
            return title.substring(OLD_ENGLISH_TITLE_PREFIX.length()).trim();
        }
        return title.substring(OLD_KOREAN_TITLE_PREFIX.length()).trim();
    }

    private static ItemStack infoItem(Player target) {
        return ItemStack.builder(Material.NAME_TAG)
                .set(DataComponents.CUSTOM_NAME,
                        Component.text(target.getUsername(), NamedTextColor.WHITE, TextDecoration.BOLD)
                                .decoration(TextDecoration.ITALIC, false))
                .set(DataComponents.LORE, List.of(
                        line("닉네임: ", NamedTextColor.GRAY).append(Component.text(target.getUsername(), NamedTextColor.AQUA)),
                        line("현재 핑: ", NamedTextColor.GRAY).append(Component.text(target.getLatency() + "ms", NamedTextColor.GREEN)),
                        Component.empty().decoration(TextDecoration.ITALIC, false),
                        line("아래에서 원하는 작업을 선택하세요.", NamedTextColor.YELLOW)))
                .build();
    }

    private static ItemStack action(Material material, String name, NamedTextColor color, List<Component> lore) {
        return ItemStack.builder(material)
                .set(DataComponents.CUSTOM_NAME,
                        Component.text(name, color, TextDecoration.BOLD).decoration(TextDecoration.ITALIC, false))
                .set(DataComponents.LORE, lore)
                .build();
    }

    private static ItemStack pane(Material material) {
        return ItemStack.builder(material)
                .set(DataComponents.CUSTOM_NAME, Component.empty())
                .build();
    }

    private static Component line(String text, NamedTextColor color) {
        return Component.text(text, color).decoration(TextDecoration.ITALIC, false);
    }
}
