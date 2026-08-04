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
import net.minestom.server.network.player.ResolvableProfile;

import java.util.List;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import java.util.stream.Collectors;

public class OnlinePlayersGUI {
    private final String actionType;
    private int page = 0;
    private static final int PLAYERS_PER_PAGE = 21;

    /** 열려 있는 인스턴스를 플레이어별로 추적해 클릭 이벤트를 라우팅합니다. */
    private static final Map<UUID, OnlinePlayersGUI> ACTIVE = new ConcurrentHashMap<>();

    public OnlinePlayersGUI(String actionType) {
        this.actionType = actionType.toLowerCase();
    }

    public static void openForList(Player player) {
        new OnlinePlayersGUI("list").open(player);
    }

    // 슬롯 (6행) — 상단 정보 + 가운데 3행 x 7열 = 21 슬롯
    private static final int SLOT_INFO = 4;
    private static final int[] DISPLAY_SLOTS = {
            10, 11, 12, 13, 14, 15, 16,
            19, 20, 21, 22, 23, 24, 25,
            28, 29, 30, 31, 32, 33, 34
    };
    // 하단 컨트롤
    private static final int SLOT_PREV = 45; // row 5 col 0 (좌측 끝)
    private static final int SLOT_BACK = 49; // row 5 col 4 (중앙)
    private static final int SLOT_NEXT = 53; // row 5 col 8 (우측 끝)

    public void open(Player player) {
        Inventory inventory = new Inventory(InventoryType.CHEST_6_ROW, getMenuTitle());
        ACTIVE.put(player.getUuid(), this);
        // ESC 또는 다른 GUI로 전환돼도 정적 맵에서 정리 (누수 방지)
        inventory.eventNode().addListener(
                net.minestom.server.event.inventory.InventoryCloseEvent.class, event -> {
                    ACTIVE.remove(player.getUuid());
                });
        setupMenu(inventory, player);
        GuiLayoutUtils.playOpen(player);
        player.openInventory(inventory);
    }

    private Component getMenuTitle() {
        return GuiLayoutUtils.title(switch (actionType) {
            case "duel" -> "듀얼 상대 선택";
            case "party" -> "파티 초대 대상 선택";
            case "guild" -> "길드 초대 대상 선택";
            case "friend" -> "친구 추가 대상 선택";
            default -> "플레이어 선택";
        });
    }

    private void setupMenu(Inventory inventory, Player player) {
        inventory.clear();
        GuiLayoutUtils.applyChrome(inventory);

        List<Player> onlinePlayers = MinecraftServer.getConnectionManager().getOnlinePlayers()
                .stream().filter(p -> !p.getUuid().equals(player.getUuid())).collect(Collectors.toList());

        int totalPlayers = onlinePlayers.size();

        inventory.setItemStack(SLOT_INFO, ItemStack.builder(Material.COMPASS)
                .set(DataComponents.CUSTOM_NAME,
                        getMenuTitle().decoration(TextDecoration.BOLD, true)
                                .decoration(TextDecoration.ITALIC, false))
                .set(DataComponents.LORE, List.of(
                        GuiLayoutUtils.blank(),
                        GuiLayoutUtils.line("현재 온라인: ", NamedTextColor.GRAY)
                                .append(Component.text(totalPlayers + "명", NamedTextColor.GREEN)),
                        GuiLayoutUtils.line("클릭하여 " + getActionVerb(), NamedTextColor.YELLOW)))
                .build());

        int startIndex = page * PLAYERS_PER_PAGE;
        int endIndex = Math.min(startIndex + PLAYERS_PER_PAGE, totalPlayers);

        for (int i = startIndex; i < endIndex; i++) {
            Player p = onlinePlayers.get(i);
            ItemStack head = ItemStack.builder(Material.PLAYER_HEAD)
                    .set(DataComponents.PROFILE, new ResolvableProfile(p.getSkin()))
                    .set(DataComponents.CUSTOM_NAME, Component.text(p.getUsername(), NamedTextColor.WHITE, TextDecoration.BOLD).decoration(TextDecoration.ITALIC, false))
                    .set(DataComponents.LORE, List.of(
                            GuiLayoutUtils.line("핑: ", NamedTextColor.GRAY)
                                    .append(Component.text(p.getLatency() + "ms", NamedTextColor.GREEN)),
                            GuiLayoutUtils.blank(),
                            GuiLayoutUtils.line("클릭하여 " + getActionVerb(), NamedTextColor.YELLOW)))
                    .build();
            inventory.setItemStack(DISPLAY_SLOTS[i - startIndex], head);
        }

        if (page > 0) {
            inventory.setItemStack(SLOT_PREV, GuiLayoutUtils.namedButton(
                    Material.ARROW, "이전 페이지", NamedTextColor.WHITE,
                    List.of(GuiLayoutUtils.line("이전 페이지로 이동합니다.", NamedTextColor.GRAY))));
        }

        if (endIndex < totalPlayers) {
            inventory.setItemStack(SLOT_NEXT, GuiLayoutUtils.namedButton(
                    Material.ARROW, "다음 페이지", NamedTextColor.WHITE,
                    List.of(GuiLayoutUtils.line("다음 페이지로 이동합니다.", NamedTextColor.GRAY))));
        }

        inventory.setItemStack(SLOT_BACK, GuiLayoutUtils.backButton("취소"));
    }

    private String getActionVerb() {
        return switch (actionType) {
            case "duel" -> "듀얼을 신청합니다.";
            case "party" -> "파티에 초대합니다.";
            case "guild" -> "길드에 초대합니다.";
            case "friend" -> "친구 추가를 요청합니다.";
            default -> "플레이어 메뉴를 엽니다.";
        };
    }

    /** UtilityListener 가 인벤토리 제목만으로 라우팅할 수 있게 하는 정적 진입점. */
    public static void handleClickStatic(Player player, int slot, Inventory inventory) {
        OnlinePlayersGUI gui = ACTIVE.get(player.getUuid());
        if (gui == null) return;
        gui.handleClick(player, slot, inventory);
    }

    public void handleClick(Player player, int slot, Inventory inventory) {
        if (slot == SLOT_BACK) {
            GuiLayoutUtils.playBack(player);
            ACTIVE.remove(player.getUuid());
            player.closeInventory();
            return;
        }

        if (slot == SLOT_PREV) {
            if (page > 0) {
                page--;
                GuiLayoutUtils.playClick(player);
                setupMenu(inventory, player);
            }
            return;
        }

        if (slot == SLOT_NEXT) {
            page++;
            GuiLayoutUtils.playClick(player);
            setupMenu(inventory, player);
            return;
        }

        ItemStack clicked = inventory.getItemStack(slot);
        if (clicked.material() == Material.PLAYER_HEAD) {
            String name = clicked.get(DataComponents.CUSTOM_NAME) == null
                    ? null
                    : net.kyori.adventure.text.serializer.plain.PlainTextComponentSerializer.plainText()
                            .serialize(clicked.get(DataComponents.CUSTOM_NAME));
            if (name == null) return;

            Player target = MinecraftServer.getConnectionManager()
                    .getOnlinePlayerByUsername(name);
            if (target == null) {
                GuiLayoutUtils.playDeny(player);
                player.sendMessage(Component.text("플레이어를 찾을 수 없습니다.", NamedTextColor.RED));
                return;
            }

            ACTIVE.remove(player.getUuid());
            player.closeInventory();
            GuiLayoutUtils.playClick(player);

            switch (actionType) {
                case "duel" -> DuelInviteGUI.open(player, target);
                case "party" -> MinecraftServer.getCommandManager().execute(player, "party invite " + name);
                case "guild" -> MinecraftServer.getCommandManager().execute(player, "guild invite " + name);
                case "friend" -> MinecraftServer.getCommandManager().execute(player, "friend add " + name);
                default -> PlayerInteractGUI.open(player, target);
            }
        }
    }
}
