package org.qoneq.minestom.gui;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.event.ClickEvent;
import net.kyori.adventure.text.event.HoverEvent;
import net.kyori.adventure.text.format.NamedTextColor;
import net.kyori.adventure.text.format.TextDecoration;
import net.minestom.server.component.DataComponents;
import net.minestom.server.entity.Player;
import net.minestom.server.inventory.Inventory;
import net.minestom.server.inventory.InventoryType;
import net.minestom.server.item.ItemStack;
import net.minestom.server.item.Material;
import net.minestom.server.network.player.ResolvableProfile;
import net.minestom.server.tag.Tag;
import org.qoneq.minestom.manager.MatchResultManager;
import org.qoneq.minestom.model.MatchResult;
import org.qoneq.minestom.util.MessageUtils;

import java.util.ArrayList;
import java.util.List;

/**
 * Single-screen viewer for the last {@link MatchResult}. It always shows the <b>opponent</b> (the
 * other side relative to whoever opened it): their end-of-match inventory laid out like a real
 * inventory (armour + offhand on top, storage then hotbar below), the opponent's head at the top and
 * the viewer's own head at the bottom. All the match details (outcome, remaining health, damage
 * dealt, kit, score, mode) live in each head's hover tooltip rather than as scattered items.
 */
public final class MatchResultGUI {
    public static final String GUI_SUMMARY = "match_result";
    private static final Tag<String> GUI_ID = Tag.String("gui_id");

    // Layout (CHEST_6_ROW): opponent head top-left, armour/offhand on row 0, opponent storage on
    // rows 1-3, opponent hotbar on row 4, the viewer's own head bottom-left, close bottom-right.
    private static final int OPP_HEAD = 0;
    private static final int ARMOR_START = 2; // 2..5 helmet/chest/legs/boots
    private static final int OFFHAND = 6;
    private static final int SELF_HEAD = 45;
    private static final int RESULT = 47;
    private static final int KIT = 48;
    private static final int SCORE = 49;
    private static final int DAMAGE = 50;
    private static final int HEALTH = 51;
    private static final int TIME = 52;
    private static final int CLOSE = 53;

    private final MatchResultManager matchResultManager;

    public MatchResultGUI(MatchResultManager matchResultManager) {
        this.matchResultManager = matchResultManager;
    }

    /**
     * The game-over announcement card sent to both players when a match ends: a header, the winner
     * line, and a clickable "[ 매치 결과 보기 ]" link that opens the result via {@code /matchresult}.
     */
    public static Component endCard(String winnerName) {
        // Styled to match the duel-match start announcement (separator-framed, ★ header, §e accent).
        String sep = "§8" + "─".repeat(28);
        return net.kyori.adventure.text.serializer.legacy.LegacyComponentSerializer.legacyAmpersand().deserialize(sep).append(Component.newline())
                .append(net.kyori.adventure.text.serializer.legacy.LegacyComponentSerializer.legacyAmpersand().deserialize("  §e§l★ 게임 종료 ★")).append(Component.newline())
                .append(net.kyori.adventure.text.serializer.legacy.LegacyComponentSerializer.legacyAmpersand().deserialize(sep)).append(Component.newline())
                .append(net.kyori.adventure.text.serializer.legacy.LegacyComponentSerializer.legacyAmpersand().deserialize("§f승자 §8» §e" + winnerName)).append(Component.newline())
                .append(net.kyori.adventure.text.serializer.legacy.LegacyComponentSerializer.legacyAmpersand().deserialize("§b§l[ 매치 결과 보기 ]")
                        .clickEvent(ClickEvent.runCommand("/matchresult"))
                        .hoverEvent(HoverEvent.showText(net.kyori.adventure.text.serializer.legacy.LegacyComponentSerializer.legacyAmpersand().deserialize("§7클릭하여 당시 인벤토리·결과를 봅니다"))))
                .append(Component.newline())
                .append(net.kyori.adventure.text.serializer.legacy.LegacyComponentSerializer.legacyAmpersand().deserialize(sep));
    }

    /** Opens the result screen. Kept named {@code openSummary} so existing command wiring is intact. */
    public void openSummary(Player viewer) {
        MatchResult result = matchResultManager.getLastResult(viewer.getUuid());
        if (result == null) {
            viewer.sendMessage(net.kyori.adventure.text.serializer.legacy.LegacyComponentSerializer.legacyAmpersand().deserialize("§c최근 매치 기록이 없습니다."));
            return;
        }

        int viewerSide = result.sideOf(viewer.getUuid());
        int oppSide = viewerSide == MatchResult.SIDE_P1 ? MatchResult.SIDE_P2 : MatchResult.SIDE_P1;

        ItemStack[] snap = result.getInventory(oppSide);
        if (snap == null) {
            snap = new ItemStack[MatchResult.SNAPSHOT_SIZE];
        }

        Inventory inv = new Inventory(InventoryType.CHEST_6_ROW,
                net.kyori.adventure.text.serializer.legacy.LegacyComponentSerializer.legacyAmpersand().deserialize("§8[ §e§l매치 결과 §8]"));
        inv.setTag(GUI_ID, GUI_SUMMARY);

        ItemStack filler = ItemStack.builder(Material.GRAY_STAINED_GLASS_PANE)
                .set(DataComponents.CUSTOM_NAME, Component.empty().decoration(TextDecoration.ITALIC, false)).build();
        for (int i = 0; i < 54; i++) inv.setItemStack(i, filler);

        // The opponent (top) head carries the opponent's details; the viewer's own (bottom) head
        // carries theirs — all the "scattered info" now lives in the head hover.
        inv.setItemStack(OPP_HEAD, headFor(result, oppSide));
        inv.setItemStack(SELF_HEAD, headFor(result, viewerSide));
        inv.setItemStack(RESULT, infoItem(Material.NETHER_STAR,
                result.isWinner(viewerSide) ? "§a§l승리" : result.isDraw() ? "§e§l무승부" : "§c§l패배",
                "§7상대 §8→ §f" + result.getName(oppSide), "§7모드 §8→ §f" + result.getMode()));
        inv.setItemStack(KIT, infoItem(Material.IRON_SWORD, "§e킷",
                "§f" + result.getKitName(), result.isRanked() ? "§7랭크 매치" : "§7친선 매치"));
        inv.setItemStack(SCORE, infoItem(Material.PAPER, "§b스코어",
                "§f" + result.getScore(viewerSide) + " §7: §f" + result.getScore(oppSide)));
        inv.setItemStack(DAMAGE, infoItem(Material.REDSTONE, "§c딜량",
                "§f나 §8→ §c" + fmt1(result.getDamageDealt(viewerSide)),
                "§f상대 §8→ §c" + fmt1(result.getDamageDealt(oppSide))));
        inv.setItemStack(HEALTH, infoItem(Material.GOLDEN_APPLE, "§a남은 체력",
                "§f나 §8→ §a" + fmtHealth(result.getHealth(viewerSide)),
                "§f상대 §8→ §a" + fmtHealth(result.getHealth(oppSide))));
        inv.setItemStack(TIME, infoItem(Material.CLOCK, "§7기록 시각",
                "§f" + elapsed(result.getTimestamp())));

        // Opponent armour (snap 36-39) + offhand (snap 40) on the top row.
        inv.setItemStack(ARMOR_START, orEmpty(snap[36]));     // helmet
        inv.setItemStack(ARMOR_START + 1, orEmpty(snap[37])); // chestplate
        inv.setItemStack(ARMOR_START + 2, orEmpty(snap[38])); // leggings
        inv.setItemStack(ARMOR_START + 3, orEmpty(snap[39])); // boots
        inv.setItemStack(OFFHAND, orEmpty(snap[40]));         // offhand

        // Opponent storage (snap 9-35) on rows 1-3, hotbar (snap 0-8) on row 4 — mirrors in-game.
        for (int i = 9; i < 36; i++) inv.setItemStack(i, orEmpty(snap[i]));
        for (int i = 0; i < 9; i++) inv.setItemStack(36 + i, orEmpty(snap[i]));

        inv.setItemStack(CLOSE, ItemStack.builder(Material.BARRIER)
                .set(DataComponents.CUSTOM_NAME, name("§c닫기")).build());

        viewer.openInventory(inv);
    }

    /** Routes a click. Returns nothing; the only interactive element is the close button. */
    public void handleClick(Player player, int slot, String guiId) {
        if (GUI_SUMMARY.equals(guiId) && slot == CLOSE) {
            player.closeInventory();
        }
    }

    /** The head for one side, named by its player and result, with all match details in the hover. */
    private ItemStack headFor(MatchResult result, int side) {
        int other = side == MatchResult.SIDE_P1 ? MatchResult.SIDE_P2 : MatchResult.SIDE_P1;
        boolean win = result.isWinner(side);
        String outcome = win ? "§a§l승리" : result.isDraw() ? "§e§l무승부" : "§c§l패배";

        List<Component> lore = new ArrayList<>();
        lore.add(line(outcome));
        lore.add(Component.empty());
        lore.add(line("§c❤ §7남은 체력 §8» §f" + fmtHealth(result.getHealth(side))));
        lore.add(line("§7입힌 피해량 §8» §f" + fmt1(result.getDamageDealt(side))));
        lore.add(line("§7킷 §8» §e" + result.getKitName()));
        lore.add(line("§7스코어 §8» §f" + result.getScore(side) + " §7: §f" + result.getScore(other)));
        lore.add(line("§7모드 §8» " + (result.isRanked() ? "§e랭크" : "§a친선")));
        lore.add(Component.empty());
        lore.add(line("§8" + elapsed(result.getTimestamp())));

        var builder = ItemStack.builder(Material.PLAYER_HEAD)
                .set(DataComponents.CUSTOM_NAME, name((win ? "§a" : "§f") + result.getName(side)))
                .set(DataComponents.LORE, lore);
        if (result.getSkin(side) != null) {
            builder.set(DataComponents.PROFILE, new ResolvableProfile(result.getSkin(side)));
        }
        return builder.build();
    }

    private static ItemStack orEmpty(ItemStack item) {
        return item == null ? ItemStack.AIR : item;
    }

    private static Component name(String legacy) {
        return net.kyori.adventure.text.serializer.legacy.LegacyComponentSerializer.legacyAmpersand().deserialize(legacy).decoration(TextDecoration.ITALIC, false);
    }

    private static Component line(String legacy) {
        return net.kyori.adventure.text.serializer.legacy.LegacyComponentSerializer.legacyAmpersand().deserialize(legacy).decoration(TextDecoration.ITALIC, false);
    }

    private static ItemStack infoItem(Material material, String displayName, String... loreLines) {
        List<Component> lore = new ArrayList<>();
        for (String loreLine : loreLines) {
            lore.add(line(loreLine));
        }
        return ItemStack.builder(material)
                .set(DataComponents.CUSTOM_NAME, name(displayName))
                .set(DataComponents.LORE, lore)
                .build();
    }

    /** Health to a clean string: whole numbers show no decimal (e.g. "0", "20"), else one place. */
    private static String fmtHealth(float health) {
        float h = Math.max(0f, health);
        return h == Math.floor(h) ? Integer.toString((int) h) : String.format("%.1f", h);
    }

    private static String fmt1(double value) {
        return String.format("%.1f", Math.max(0.0, value));
    }

    private static String elapsed(long timestamp) {
        long secs = Math.max(0, (System.currentTimeMillis() - timestamp) / 1000);
        if (secs < 60) return secs + "초 전";
        long mins = secs / 60;
        if (mins < 60) return mins + "분 전";
        return (mins / 60) + "시간 전";
    }
}
