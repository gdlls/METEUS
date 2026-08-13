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
import org.qoneq.minestom.manager.OpManager;
import org.qoneq.minestom.manager.PlayerDataManager;
import org.qoneq.minestom.manager.ReportManager;
import org.qoneq.minestom.model.Report;
import org.qoneq.minestom.replay.ReplayManager;

import java.time.Instant;
import java.time.ZoneId;
import java.time.ZonedDateTime;
import java.time.format.DateTimeFormatter;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;

/**
 * 관리자 신고 목록 GUI. 페이지당 45건. 좌클릭 = 리플레이 재생,
 * 우클릭 = 처리 상태(OPEN ↔ DONE) 전환.
 */
public class ReportsGUI {
    private static final int PAGE_SIZE = 45;
    private static final int SLOT_PREV = 47;
    private static final int SLOT_CLOSE = 49;
    private static final int SLOT_NEXT = 51;
    private static final DateTimeFormatter TIME_FORMAT = DateTimeFormatter.ofPattern("MM-dd HH:mm");

    private final ReportManager reportManager;
    private final ReplayManager replayManager;
    private final OpManager opManager;
    private final PlayerDataManager dataManager;

    private final Map<UUID, Integer> pages = new ConcurrentHashMap<>();
    private final Map<UUID, Map<Integer, Report>> slotReports = new ConcurrentHashMap<>();

    public ReportsGUI(ReportManager reportManager, ReplayManager replayManager,
            OpManager opManager, PlayerDataManager dataManager) {
        this.reportManager = reportManager;
        this.replayManager = replayManager;
        this.opManager = opManager;
        this.dataManager = dataManager;
    }

    public void open(Player viewer) {
        if (!opManager.hasModeratorPermission(viewer, dataManager)) {
            viewer.sendMessage(Component.text("§c운영진 전용입니다."));
            return;
        }
        int page = pages.getOrDefault(viewer.getUuid(), 0);
        open(viewer, page);
    }

    private void openPage(Player viewer, List<Report> reports, int page) {
        pages.put(viewer.getUuid(), page);
        Inventory inventory = new Inventory(InventoryType.CHEST_6_ROW, GuiLayoutUtils.title("신고 목록"));
        GuiLayoutUtils.applyChrome(inventory);

        Map<Integer, Report> slots = new HashMap<>();
        slotReports.put(viewer.getUuid(), slots);

        for (int i = 0; i < Math.min(PAGE_SIZE, reports.size()); i++) {
            Report report = reports.get(i);
            int slot = i;
            inventory.setItemStack(slot, buildReportItem(report, slot));
            slots.put(slot, report);
        }

        inventory.setItemStack(SLOT_PREV, GuiLayoutUtils.buttonWithDescription(
                Material.ARROW, "이전 페이지", page > 0 ? "페이지 " + page + " → " + (page - 1) : "첫 페이지",
                page > 0 ? "클릭" : "없음"));
        inventory.setItemStack(SLOT_NEXT, GuiLayoutUtils.buttonWithDescription(
                Material.ARROW, "다음 페이지", reports.size() >= PAGE_SIZE ? "페이지 " + page + " → " + (page + 1) : "마지막 페이지",
                reports.size() >= PAGE_SIZE ? "클릭" : "없음"));
        inventory.setItemStack(SLOT_CLOSE, GuiLayoutUtils.closeButton());

        GuiLayoutUtils.playOpen(viewer);
        viewer.openInventory(inventory);
    }

    private ItemStack buildReportItem(Report report, int index) {
        NamedTextColor statusColor = Report.STATUS_DONE.equals(report.status())
                ? NamedTextColor.GREEN : NamedTextColor.RED;
        UUID headUuid = report.targetUuid() != null
                ? report.targetUuid()
                : new UUID(0L, 0L);
        return ItemStack.builder(Material.PLAYER_HEAD)
                .set(DataComponents.PROFILE,
                        new net.minestom.server.network.player.ResolvableProfile(
                                new net.minestom.server.network.player.ResolvableProfile.Partial(
                                        report.targetName(), headUuid, java.util.List.of())))
                .set(DataComponents.CUSTOM_NAME,
                        GuiLayoutUtils.gradientBold("#" + report.id() + " " + report.targetName(),
                                "#FFB908", "#FF6D00"))
                .set(DataComponents.LORE, List.of(
                        GuiLayoutUtils.line("사유: ", NamedTextColor.GRAY)
                                .append(Component.text(report.reason(), NamedTextColor.WHITE)),
                        GuiLayoutUtils.line("신고자: ", NamedTextColor.GRAY)
                                .append(Component.text(report.reporterName(), NamedTextColor.WHITE)),
                        GuiLayoutUtils.line("시각: ", NamedTextColor.GRAY)
                                .append(Component.text(formatTime(report.createdAtMillis()), NamedTextColor.WHITE)),
                        GuiLayoutUtils.line("구간: ", NamedTextColor.GRAY)
                                .append(Component.text(report.durationSeconds() + "초", NamedTextColor.WHITE))
                                .append(Component.text("  (" + report.worldTemplate() + ")", NamedTextColor.DARK_GRAY)),
                        GuiLayoutUtils.blank(),
                        GuiLayoutUtils.line("상태: ", NamedTextColor.GRAY)
                                .append(Component.text(report.status(), statusColor, TextDecoration.BOLD)
                                        .decoration(TextDecoration.ITALIC, false)),
                        GuiLayoutUtils.blank(),
                        GuiLayoutUtils.line("좌클릭: 리플레이 재생", NamedTextColor.YELLOW),
                        GuiLayoutUtils.line("우클릭: 처리 상태 전환", NamedTextColor.GOLD)))
                .build();
    }

    private static String formatTime(long millis) {
        ZonedDateTime time = Instant.ofEpochMilli(millis).atZone(ZoneId.of("Asia/Seoul"));
        return TIME_FORMAT.format(time);
    }

    // ────────────────────────────────────────────────────────────────────
    //  클릭 처리 (UtilityListener 의 "신고 목록" 타이틀 분기에서 호출)
    // ────────────────────────────────────────────────────────────────────

    public void handleClick(Player player, int slot, boolean rightClick) {
        if (!opManager.hasModeratorPermission(player, dataManager)) return;
        int page = pages.getOrDefault(player.getUuid(), 0);

        if (slot == SLOT_CLOSE) {
            GuiLayoutUtils.playBack(player);
            player.closeInventory();
            return;
        }
        if (slot == SLOT_PREV) {
            if (page > 0) {
                GuiLayoutUtils.playClick(player);
                open(player, page - 1);
            } else {
                GuiLayoutUtils.playDeny(player);
            }
            return;
        }
        if (slot == SLOT_NEXT) {
            GuiLayoutUtils.playClick(player);
            open(player, page + 1);
            return;
        }

        Map<Integer, Report> slots = slotReports.getOrDefault(player.getUuid(), Map.of());
        Report report = slots.get(slot);
        if (report == null) {
            GuiLayoutUtils.playDeny(player);
            return;
        }

        if (rightClick) {
            String next = Report.STATUS_DONE.equals(report.status())
                    ? Report.STATUS_OPEN : Report.STATUS_DONE;
            reportManager.setStatusAsync(report.id(), next).whenComplete((ignored, failure) -> {
                if (player.isOnline()) {
                    if (failure != null) {
                        player.sendMessage(Component.text("§c상태 변경에 실패했습니다."));
                    } else {
                        GuiLayoutUtils.playClick(player);
                        player.sendMessage(Component.text("§7[신고] #" + report.id() + " 상태: §f" + next));
                        open(player, page);
                    }
                }
            });
            return;
        }

        // 좌클릭: 재생
        GuiLayoutUtils.playClick(player);
        if (replayManager.isPlaying(player)) {
            player.sendMessage(Component.text("§c이미 리플레이를 재생 중입니다. §7(/replay stop)"));
            return;
        }
        replayManager.startPlayback(player, report.replayFile());
    }

    private void open(Player viewer, int page) {
        pages.put(viewer.getUuid(), page);
        reportManager.listReportsAsync(page).whenComplete((reports, failure) -> {
            if (!viewer.isOnline()) return;
            if (failure != null) {
                viewer.sendMessage(Component.text("§c신고 목록을 불러오지 못했습니다."));
                return;
            }
            openPage(viewer, reports, page);
        });
    }
}
