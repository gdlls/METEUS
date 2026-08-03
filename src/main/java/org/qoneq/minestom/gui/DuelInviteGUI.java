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
import org.qoneq.minestom.kit.PVPKit;
import org.qoneq.minestom.manager.DuelManager;
import org.qoneq.minestom.util.PlayerUtils;

import java.util.List;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;

public class DuelInviteGUI {
    private static final String TITLE_PREFIX = "듀얼 설정: ";
    private static final int ROUND_SLOT = 31;
    private static final int INFO_SLOT = 4;
    private static final int SUMMARY_SLOT = 40;
    private static final int BACK_SLOT = 45;
    private static final int SEND_SLOT = 49;
    private static final int CLOSE_SLOT = 53;

    private static final Map<UUID, InviteDraft> drafts = new ConcurrentHashMap<>();

    public static void removeDraft(UUID uuid) {
        if (uuid != null) {
            drafts.remove(uuid);
        }
    }

    public static void open(Player player, Player target) {
        open(player, target, PVPKit.SWORD, 1);
    }

    private static void open(Player player, Player target, PVPKit kit, int winningScore) {
        if (target == null) {
            player.sendMessage(Component.text("대상을 찾을 수 없습니다.", NamedTextColor.RED));
            return;
        }

        InviteDraft draft = new InviteDraft(target.getUsername(), kit, clampWinningScore(winningScore));
        drafts.put(player.getUuid(), draft);

        Inventory inventory = new Inventory(InventoryType.CHEST_6_ROW,
                Component.text(TITLE_PREFIX + target.getUsername(), NamedTextColor.DARK_GRAY, TextDecoration.BOLD));

        ItemStack border = pane(Material.BLACK_STAINED_GLASS_PANE);
        ItemStack filler = pane(Material.GRAY_STAINED_GLASS_PANE);
        ItemStack accent = pane(Material.LIGHT_BLUE_STAINED_GLASS_PANE);

        for (int slot = 0; slot < 54; slot++) {
            int row = slot / 9;
            int col = slot % 9;
            if (row == 0 || row == 5 || col == 0 || col == 8) {
                inventory.setItemStack(slot, border);
            } else {
                inventory.setItemStack(slot, filler);
            }
        }
        for (int slot : new int[]{10, 16, 19, 25, 28, 30, 32, 34, 37, 38, 39, 41, 42, 43}) {
            inventory.setItemStack(slot, accent);
        }

        inventory.setItemStack(INFO_SLOT, infoItem(target));

        PVPKit[] kits = PVPKit.values();
        int[] kitSlots = getKitSlots();
        for (int i = 0; i < kits.length && i < kitSlots.length; i++) {
            PVPKit current = kits[i];
            inventory.setItemStack(kitSlots[i], kitItem(current, current == draft.kit()));
        }

        inventory.setItemStack(ROUND_SLOT, roundItem(draft.winningScore()));

        inventory.setItemStack(SUMMARY_SLOT, summaryItem(draft));
        inventory.setItemStack(BACK_SLOT, action(Material.ARROW, "이전 메뉴", NamedTextColor.YELLOW, List.of(
                line("플레이어 메뉴로 돌아갑니다.", NamedTextColor.GRAY))));
        inventory.setItemStack(SEND_SLOT, action(Material.LIME_DYE, "듀얼 요청 보내기", NamedTextColor.GREEN, List.of(
                line("상대가 수락하면 설정한 조건으로 시작됩니다.", NamedTextColor.GRAY),
                Component.empty().decoration(TextDecoration.ITALIC, false),
                line("클릭해서 요청", NamedTextColor.YELLOW))));
        inventory.setItemStack(CLOSE_SLOT, action(Material.BARRIER, "닫기", NamedTextColor.RED, List.of(
                line("설정을 취소합니다.", NamedTextColor.GRAY))));

        inventory.eventNode().addListener(net.minestom.server.event.inventory.InventoryCloseEvent.class, event -> {
            drafts.remove(player.getUuid());
        });

        player.openInventory(inventory);
    }

    public static boolean isMenuTitle(String title) {
        return title != null && title.startsWith(TITLE_PREFIX);
    }

    public static void handleClick(Player player, int slot, String title, DuelManager duelManager, boolean isRightClick, boolean isShiftClick) {
        if (!isMenuTitle(title)) return;

        InviteDraft draft = drafts.computeIfAbsent(player.getUuid(),
                uuid -> new InviteDraft(targetName(title), PVPKit.SWORD, 1));

        Player target = PlayerUtils.getOnlinePlayerByUsername(draft.targetName());
        if (slot == CLOSE_SLOT) {
            drafts.remove(player.getUuid());
            player.closeInventory();
            return;
        }
        if (slot == BACK_SLOT) {
            drafts.remove(player.getUuid());
            if (target != null) {
                PlayerInteractGUI.open(player, target);
            } else {
                player.closeInventory();
                player.sendMessage(Component.text("대상을 찾을 수 없습니다.", NamedTextColor.RED));
            }
            return;
        }
        if (slot == SEND_SLOT) {
            drafts.remove(player.getUuid());
            player.closeInventory();
            if (target == null) {
                player.sendMessage(Component.text("대상을 찾을 수 없습니다.", NamedTextColor.RED));
                return;
            }
            duelManager.sendInvite(player, target, draft.kit(), draft.winningScore());
            return;
        }

        PVPKit selectedKit = kitBySlot(slot);
        if (selectedKit != null) {
            if (target != null) {
                open(player, target, selectedKit, draft.winningScore());
            }
            return;
        }

        if (slot == ROUND_SLOT) {
            if (target != null) {
                int currentScore = draft.winningScore();
                int nextScore = currentScore;

                if (isRightClick) {
                    if (isShiftClick) {
                        nextScore -= 5;
                    } else {
                        nextScore -= 1;
                    }
                } else {
                    if (isShiftClick) {
                        nextScore += 5;
                    } else {
                        nextScore += 1;
                    }
                }

                if (nextScore > 10) nextScore = 1;
                else if (nextScore < 1) nextScore = 10;
                
                open(player, target, draft.kit(), nextScore);
            }
            return;
        }
    }

    private static int[] getKitSlots() {
        return GuiLayoutUtils.getCenteredSlots(PVPKit.values().length, 6);
    }

    private static PVPKit kitBySlot(int slot) {
        PVPKit[] kits = PVPKit.values();
        int[] kitSlots = getKitSlots();
        for (int i = 0; i < kitSlots.length && i < kits.length; i++) {
            if (kitSlots[i] == slot) return kits[i];
        }
        return null;
    }

    private static String targetName(String title) {
        return title.substring(TITLE_PREFIX.length()).trim();
    }

    private static int clampWinningScore(int winningScore) {
        return Math.max(1, Math.min(10, winningScore));
    }

    private static ItemStack infoItem(Player target) {
        return ItemStack.builder(Material.NAME_TAG)
                .set(DataComponents.CUSTOM_NAME,
                        Component.text(target.getUsername(), NamedTextColor.WHITE, TextDecoration.BOLD)
                                .decoration(TextDecoration.ITALIC, false))
                .set(DataComponents.LORE, List.of(
                        line("상대 닉네임: ", NamedTextColor.GRAY).append(Component.text(target.getUsername(), NamedTextColor.AQUA)),
                        line("상대 핑: ", NamedTextColor.GRAY).append(Component.text(target.getLatency() + "ms", NamedTextColor.GREEN)),
                        Component.empty().decoration(TextDecoration.ITALIC, false),
                        line("킷과 승리 라운드를 선택하세요.", NamedTextColor.YELLOW)))
                .build();
    }

    private static ItemStack kitItem(PVPKit kit, boolean selected) {
        List<Component> lore = List.of(
                line("듀얼에서 사용할 킷입니다.", NamedTextColor.GRAY),
                Component.empty().decoration(TextDecoration.ITALIC, false),
                line(selected ? "현재 선택됨" : "클릭해서 선택", selected ? NamedTextColor.GREEN : NamedTextColor.YELLOW));

        ItemStack item = kit.getDisplayItemBuilder()
                .set(DataComponents.CUSTOM_NAME,
                        Component.text((selected ? "§a§l" : "§e§l") + kitName(kit), NamedTextColor.YELLOW, TextDecoration.BOLD)
                                .decoration(TextDecoration.ITALIC, false))
                .set(DataComponents.LORE, lore)
                .set(DataComponents.ENCHANTMENT_GLINT_OVERRIDE, selected ? true : null)
                .build();
        return item;
    }

    private static ItemStack roundItem(int round) {
        return ItemStack.builder(Material.LIME_STAINED_GLASS_PANE)
                .amount(round)
                .set(DataComponents.CUSTOM_NAME,
                        Component.text("§a§l" + round + " 라운드 선승", NamedTextColor.WHITE, TextDecoration.BOLD)
                                .decoration(TextDecoration.ITALIC, false))
                .set(DataComponents.LORE, List.of(
                        line("먼저 " + round + "점을 얻으면 승리합니다.", NamedTextColor.GRAY),
                        Component.empty().decoration(TextDecoration.ITALIC, false),
                        line("좌클릭: +1 라운드", NamedTextColor.YELLOW),
                        line("우클릭: -1 라운드", NamedTextColor.YELLOW),
                        line("쉬프트 클릭: ±5 라운드", NamedTextColor.YELLOW)))
                .set(DataComponents.ENCHANTMENT_GLINT_OVERRIDE, true)
                .build();
    }

    private static ItemStack summaryItem(InviteDraft draft) {
        return action(Material.WRITABLE_BOOK, "요청 설정", NamedTextColor.AQUA, List.of(
                line("상대: ", NamedTextColor.GRAY).append(Component.text(draft.targetName(), NamedTextColor.WHITE)),
                line("킷: ", NamedTextColor.GRAY).append(Component.text(kitName(draft.kit()), NamedTextColor.YELLOW)),
                line("승리 라운드: ", NamedTextColor.GRAY).append(Component.text(draft.winningScore(), NamedTextColor.GREEN)),
                Component.empty().decoration(TextDecoration.ITALIC, false),
                line("아래 버튼으로 요청을 보냅니다.", NamedTextColor.YELLOW)));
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

    private static String kitName(PVPKit kit) {
        return kit.getDisplayName();
    }

    private record InviteDraft(String targetName, PVPKit kit, int winningScore) {
    }
}
