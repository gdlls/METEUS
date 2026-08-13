package org.qoneq.minestom.gui;

import net.kyori.adventure.sound.Sound;
import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.kyori.adventure.text.format.TextDecoration;
import net.kyori.adventure.text.minimessage.MiniMessage;
import net.minestom.server.component.DataComponents;
import net.minestom.server.entity.Player;
import net.minestom.server.inventory.Inventory;
import net.minestom.server.inventory.InventoryType;
import net.minestom.server.item.ItemStack;
import net.minestom.server.item.Material;
import net.minestom.server.sound.SoundEvent;

import java.util.List;

/**
 * 마인크래프트 체스트 GUI 의 공통 배경을 그리고
 * 자주 쓰이는 슬롯 계산 / 버튼 빌더를 제공하는 유틸리티.
 *
 * <p>모든 GUI 가 동일한 룩(검정 단색 배경 + 흰색 제목) 을 갖도록
 * 단일 진입점 {@link #applyChrome(Inventory)} 을 사용한다.</p>
 */
public final class GuiLayoutUtils {
    private GuiLayoutUtils() {
    }

    // ────────────────────────────────────────────────────────────────────
    //  상수: 표준 슬롯 위치
    // ────────────────────────────────────────────────────────────────────

    /** 6행(54슬롯) 인벤토리 하단 행(row 5) 의 좌우 대칭 페어. */
    public static final int BOTTOM_LEFT = 47;
    public static final int BOTTOM_RIGHT = 51;
    /** 6행 인벤토리 하단 중앙. */
    public static final int BOTTOM_CENTER = 49;

    // ────────────────────────────────────────────────────────────────────
    //  슬롯 계산
    // ────────────────────────────────────────────────────────────────────

    /**
     * totalItems 개수에 따라 inventoryRows 행 수의 인벤토리 내에서
     * 상하좌우 중앙 대칭이 되도록 슬롯 번호 배열을 동적으로 계산합니다.
     */
    public static int[] getCenteredSlots(int totalItems, int inventoryRows) {
        if (totalItems <= 0) return new int[0];

        int maxPerLine = 7; // col 1~7 (7칸) 중앙 영역 사용 (col 0, 8 은 보더 패딩)
        int rowsNeeded = (int) Math.ceil((double) totalItems / maxPerLine);

        if (rowsNeeded > inventoryRows - 2 && inventoryRows > 2) {
            maxPerLine = 9;
            rowsNeeded = (int) Math.ceil((double) totalItems / maxPerLine);
        }

        int startRow = Math.max(0, (inventoryRows - rowsNeeded) / 2);
        int baseCount = totalItems / rowsNeeded;
        int remainder = totalItems % rowsNeeded;

        int[] result = new int[totalItems];
        int idx = 0;

        for (int r = 0; r < rowsNeeded; r++) {
            int countInRow = baseCount + (r < remainder ? 1 : 0);
            int startCol = (9 - countInRow) / 2;
            int row = startRow + r;
            for (int c = 0; c < countInRow; c++) {
                if (idx < totalItems) {
                    result[idx++] = row * 9 + (startCol + c);
                }
            }
        }

        return result;
    }

    /**
     * itemCount 개수를 가운데 정렬로 배치할 때, 각 행의 시작 col 을 돌려준다.
     */
    public static int centeredStartCol(int itemCount) {
        return Math.max(0, (9 - itemCount) / 2);
    }

    /**
     * 6행 인벤토리에서 {@code row} 행의 가운데(열 4) 슬롯 번호.
     */
    public static int centerSlotOfRow(int row) {
        return row * 9 + 4;
    }

    // ────────────────────────────────────────────────────────────────────
    //  공통 배경 (검정 단색 — 기존 룩 유지)
    // ────────────────────────────────────────────────────────────────────

    /** 검정 색유리. 이름은 비워 클라이언트 툴팁 숨김. */
    public static ItemStack pane() {
        return ItemStack.builder(Material.BLACK_STAINED_GLASS_PANE)
                .set(DataComponents.CUSTOM_NAME, Component.empty())
                .build();
    }

    /**
     * 인벤토리 전체에 검정 단색 배경을 깔아준다.
     * 기존 GUI 들의 "검정 유리 단색 + 흰색 아이템" 룩을 그대로 유지한다.
     */
    public static void applyChrome(Inventory inventory) {
        ItemStack pane = pane();
        for (int i = 0; i < inventory.getSize(); i++) {
            inventory.setItemStack(i, pane);
        }
    }

    // ────────────────────────────────────────────────────────────────────
    //  공통 버튼 빌더
    // ────────────────────────────────────────────────────────────────────

    /** "뒤로가기" 배리어(BARRIER) 버튼. */
    public static ItemStack backButton() {
        return backButton("뒤로가기");
    }

    public static ItemStack backButton(String label) {
        return namedButton(Material.BARRIER, label, NamedTextColor.WHITE,
                List.of(line("이전 메뉴로 돌아갑니다.", NamedTextColor.GRAY)));
    }

    /** "닫기" 배리어 버튼. */
    public static ItemStack closeButton() {
        return closeButton("닫기");
    }

    public static ItemStack closeButton(String label) {
        return namedButton(Material.BARRIER, label, NamedTextColor.WHITE,
                List.of(line("메뉴를 닫습니다.", NamedTextColor.GRAY)));
    }

    /** 이름·색·lore 만 지정해서 만드는 기본 버튼 (흰색 굵은 이름 + 회색 lore). */
    public static ItemStack namedButton(Material material, String label, NamedTextColor color, List<Component> lore) {
        return ItemStack.builder(material)
                .set(DataComponents.CUSTOM_NAME,
                        Component.text(label, color, TextDecoration.BOLD)
                                .decoration(TextDecoration.ITALIC, false))
                .set(DataComponents.LORE, lore)
                .build();
    }

    /** 그라데이션/컬러 Component 이름을 그대로 쓰는 버튼 (이름에 MiniMessage 적용 가능). */
    public static ItemStack namedButton(Material material, Component name, List<Component> lore) {
        return ItemStack.builder(material)
                .set(DataComponents.CUSTOM_NAME, name)
                .set(DataComponents.LORE, lore)
                .build();
    }

    /** lore 한 줄짜리 버튼. */
    public static ItemStack simpleButton(Material material, String label, NamedTextColor color, String loreLine) {
        return namedButton(material, label, color,
                loreLine == null ? List.of() : List.of(line(loreLine, NamedTextColor.GRAY)));
    }

    /** lore 한 줄 + 설명 한 줄. */
    public static ItemStack buttonWithDescription(Material material, String label, String description, String action) {
        return namedButton(material, label, NamedTextColor.WHITE, List.of(
                line(description, NamedTextColor.GRAY),
                blank(),
                line(action, NamedTextColor.YELLOW)));
    }

    /** 그라데이션/컬러 이름 + 설명 한 줄 + 액션 한 줄. */
    public static ItemStack buttonWithDescription(Material material, Component name, String description, String action) {
        return buttonWithDescription(material, name, description, action, NamedTextColor.YELLOW);
    }

    /** 이름·액션 줄 색까지 직접 지정하는 버전 (메뉴별 액센트 컬러). */
    public static ItemStack buttonWithDescription(Material material, Component name, String description, String action,
            NamedTextColor actionColor) {
        return namedButton(material, name, List.of(
                line(description, NamedTextColor.GRAY),
                blank(),
                line(action, actionColor)));
    }

    // ────────────────────────────────────────────────────────────────────
    //  그라데이션 텍스트 (MiniMessage)
    // ────────────────────────────────────────────────────────────────────

    /**
     * 두 16진 색 사이의 그라데이션 텍스트. {@code fromHex}/{@code toHex} 는 "#RRGGBB" 형식.
     * 메뉴 이름·타이틀에 쓰면 랭크 접두사와 같은 폴리시한 룩을 낼 수 있다.
     */
    public static Component gradient(String text, String fromHex, String toHex) {
        MiniMessage mm = MiniMessage.miniMessage();
        return mm.deserialize("<gradient:" + fromHex + ":" + toHex + ">" + mm.escapeTags(text))
                .decoration(TextDecoration.ITALIC, false);
    }

    /** 굵은 그라데이션 텍스트. */
    public static Component gradientBold(String text, String fromHex, String toHex) {
        MiniMessage mm = MiniMessage.miniMessage();
        return mm.deserialize("<gradient:" + fromHex + ":" + toHex + "><bold>" + mm.escapeTags(text) + "</bold>")
                .decoration(TextDecoration.ITALIC, false);
    }

    /** 회색 한 줄 컴포넌트. */
    public static Component line(String text, NamedTextColor color) {
        return Component.text(text, color).decoration(TextDecoration.ITALIC, false);
    }

    /** 빈 줄 컴포넌트. */
    public static Component blank() {
        return Component.empty().decoration(TextDecoration.ITALIC, false);
    }

    /** 로어 구분선 (취소선 공백). */
    public static Component divider() {
        return Component.text("                        ", NamedTextColor.DARK_GRAY, TextDecoration.STRIKETHROUGH)
                .decoration(TextDecoration.ITALIC, false);
    }

    // ────────────────────────────────────────────────────────────────────
    //  타이틀
    // ────────────────────────────────────────────────────────────────────

    public static Component title(String label) {
        return Component.text(label, NamedTextColor.WHITE);
    }

    /** 그라데이션 인벤토리 타이틀. */
    public static Component gradientTitle(String label, String fromHex, String toHex) {
        return gradientBold(label, fromHex, toHex);
    }

    // ────────────────────────────────────────────────────────────────────
    //  공통 사운드 (메뉴 열기 / 클릭 / 뒤로가기 / 성공 / 거절)
    // ────────────────────────────────────────────────────────────────────

    /** 메뉴를 열 때 나는 가벼운 상자 여는 소리. */
    public static void playOpen(Player player) {
        player.playSound(Sound.sound(SoundEvent.BLOCK_CHEST_OPEN, Sound.Source.MASTER, 0.9f, 1.0f));
    }

    /** 버튼을 눌렀을 때 나는 UI 클릭 소리. */
    public static void playClick(Player player) {
        player.playSound(Sound.sound(SoundEvent.UI_BUTTON_CLICK, Sound.Source.MASTER, 0.8f, 1.2f));
    }

    /** 뒤로가기 / 취소 시 나는 낮은 톤 클릭 소리. */
    public static void playBack(Player player) {
        player.playSound(Sound.sound(SoundEvent.UI_BUTTON_CLICK, Sound.Source.MASTER, 0.8f, 0.9f));
    }

    /** 구매·설정 적용 등 성공적인 동작의 레벨업 소리. */
    public static void playSuccess(Player player) {
        player.playSound(Sound.sound(SoundEvent.ENTITY_PLAYER_LEVELUP, Sound.Source.MASTER, 1.0f, 1.5f));
    }

    /** 코인 부족 등 거절/실패 상황의 소리. */
    public static void playDeny(Player player) {
        player.playSound(Sound.sound(SoundEvent.ENTITY_VILLAGER_NO, Sound.Source.MASTER, 1.0f, 1.0f));
    }
}
