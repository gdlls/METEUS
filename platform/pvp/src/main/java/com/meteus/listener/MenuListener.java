package com.meteus.listener;

import com.meteus.game.FFAManager;
import com.meteus.gui.GuiServices;
import com.meteus.gui.KitCustomizeSelectMenu;
import com.meteus.gui.KitSelectorMenu;
import com.meteus.gui.Menu;
import com.meteus.gui.StatsMenu;
import com.meteus.gui.VanillaKitsMenu;
import com.meteus.kit.Kit;
import com.meteus.ui.HotbarItems;
import org.bukkit.entity.Player;
import org.bukkit.event.Event;
import org.bukkit.event.EventHandler;
import org.bukkit.event.EventPriority;
import org.bukkit.event.Listener;
import org.bukkit.event.block.Action;
import org.bukkit.event.inventory.InventoryClickEvent;
import org.bukkit.event.inventory.InventoryCloseEvent;
import org.bukkit.event.inventory.InventoryDragEvent;
import org.bukkit.event.inventory.InventoryOpenEvent;
import org.bukkit.inventory.ItemFlag;
import org.bukkit.inventory.meta.ItemMeta;
import org.bukkit.event.player.PlayerInteractEntityEvent;
import org.bukkit.event.player.PlayerInteractEvent;
import org.bukkit.inventory.EquipmentSlot;
import org.bukkit.inventory.ItemStack;

public final class MenuListener implements Listener {

    private final GuiServices gui;
    private final FFAManager ffa;
    private final HotbarItems hotbar;

    public MenuListener(GuiServices gui, FFAManager ffa, HotbarItems hotbar) {
        this.gui = gui;
        this.ffa = ffa;
        this.hotbar = hotbar;
    }

    /**
     * Handles hotbar item interactions in the hub.
     * Cancels vanilla use actions (item consumption, block interaction) and executes hotbar commands.
     */
    @EventHandler(priority = EventPriority.LOWEST, ignoreCancelled = false)
    public void onInteract(PlayerInteractEvent event) {
        Action action = event.getAction();
        // 물리(압력판 등)는 핫바와 무관.
        if (action == Action.PHYSICAL) return;
        // 좌/우 + 공기/블럭 전부 허용. (허브에서는 어떤 클릭이든 메뉴가 열려야 함)

        // 1) 아이템 조회: event.getItem() 우선, null이면 손에서 직접 폴백.
        //    (버전별로 LEFT_CLICK_AIR 등에서 getItem()이 null인 경우가 있음)
        String hotbarAction = hotbar.actionOf(event.getItem());
        ItemStack usedItem = event.getItem();
        if (hotbarAction == null) {
            Player p = event.getPlayer();
            try {
                EquipmentSlot hand = event.getHand();
                if (hand == EquipmentSlot.OFF_HAND) {
                    ItemStack off = p.getInventory().getItemInOffHand();
                    hotbarAction = hotbar.actionOf(off);
                    if (hotbarAction != null) usedItem = off;
                } else {
                    ItemStack main = p.getInventory().getItemInMainHand();
                    hotbarAction = hotbar.actionOf(main);
                    if (hotbarAction != null) {
                        usedItem = main;
                    } else {
                        // 메인에 없으면 오프핸드도 확인 (들고 있는 핫바템이 반대손에 있을 때).
                        ItemStack off = p.getInventory().getItemInOffHand();
                        hotbarAction = hotbar.actionOf(off);
                        if (hotbarAction != null) usedItem = off;
                    }
                }
            } catch (Throwable ignored) {}
        }
        if (hotbarAction == null) return;

        // 2) 바닐라 사용 원천 차단: 엔더의 눈 발사, 상자 열기, 검 막기 등 전부 방지.
        //    setCancelled만으로는 1.21에서 눈이 발사되므로 Use DENY 2종이 필수.
        try {
            event.setUseInteractedBlock(Event.Result.DENY);
        } catch (Throwable ignored) {}
        try {
            event.setUseItemInHand(Event.Result.DENY);
        } catch (Throwable ignored) {}
        event.setCancelled(true);

        // 3) 오프핸드 중복 발화 방지: 실제 동작은 메인핸드 이벤트에서만 1회.
        if (event.getHand() == EquipmentSlot.OFF_HAND) return;

        Player player = event.getPlayer();
        if (ffa.isInFight(player)) return;

        // 쿨다운 오버레이(아이템 위 시계)는 표시하지 않는다 — 연타 방지는 서버 측 처리만으로 충분.
        try {
            player.updateInventory();
        } catch (Throwable ignored) {}

        handleAction(player, hotbarAction);
    }

    /** 엔티티 우클릭(주민 등)으로 핫바 아이템이 소모되는 것 방지 + 핫바 동작도 수행. */
    @EventHandler(priority = EventPriority.LOWEST, ignoreCancelled = false)
    public void onInteractEntity(PlayerInteractEntityEvent event) {
        Player player = event.getPlayer();
        String hotbarAction = null;
        try {
            // 손에 든 아이템 기준 (이 이벤트에는 getItem 개념이 없어 직접 조회).
            if (event.getHand() == EquipmentSlot.HAND) {
                hotbarAction = hotbar.actionOf(player.getInventory().getItemInMainHand());
            } else {
                hotbarAction = hotbar.actionOf(player.getInventory().getItemInOffHand());
            }
        } catch (Throwable ignored) {}
        if (hotbarAction == null) return;
        event.setCancelled(true);
        if (event.getHand() == EquipmentSlot.OFF_HAND) return;
        if (ffa.isInFight(player)) return;
        handleAction(player, hotbarAction);
    }

    private void handleAction(Player player, String hotbarAction) {
        switch (hotbarAction) {
            case HotbarItems.KIT_SELECT -> new KitSelectorMenu(gui, player).open(player);
            case HotbarItems.KIT_CUSTOMIZE -> new KitCustomizeSelectMenu(gui, player).open(player);
            case HotbarItems.SPECTATE -> ffa.toggleSpectate(player);
            case HotbarItems.MATCH_HISTORY, HotbarItems.STATS -> StatsMenu.open(gui, player);
            default -> { }
        }
    }

    /**
     * 모든 플러그인 메뉴에서 vanilla 아이템 힌트(공격력/공격 속도/인챈트/trim/염색 등)를 숨긴다.
     * 각 메뉴가 아이콘을 새로 그리는 경우에도 열리는 순간 일괄 적용되므로 누락이 없다.
     * (재질 ID 와 "구성 요소 N개" 는 클라이언트 F3+H 고급 툴팁에서만 보이므로
     *  플러그인이 만들 수 있는 부분은 여기서 모두 숨긴다.)
     */
    @EventHandler(priority = EventPriority.LOW)
    public void onInventoryOpen(InventoryOpenEvent event) {
        if (!(event.getInventory().getHolder() instanceof Menu menu) || !menu.hideItemStats()) return;
        var inv = event.getInventory();
        for (int i = 0; i < inv.getSize(); i++) {
            ItemStack item = inv.getItem(i);
            if (item == null || item.getType().isAir()) continue;
            try {
                ItemMeta meta = item.getItemMeta();
                if (meta == null) continue;
                com.meteus.gui.MenuStyle.applyHideFlags(meta);
                item.setItemMeta(meta);
            } catch (Throwable ignored) {}
        }
    }

    @EventHandler(ignoreCancelled = true)
    public void onClick(InventoryClickEvent event) {
        if (event.getInventory().getHolder() instanceof Menu menu) {
            menu.onClick(event);
        }
    }

    @EventHandler(ignoreCancelled = true)
    public void onDrag(InventoryDragEvent event) {
        if (event.getInventory().getHolder() instanceof Menu menu) {
            menu.onDrag(event);
        }
    }

    @EventHandler
    public void onClose(InventoryCloseEvent event) {
        if (event.getInventory().getHolder() instanceof Menu menu) {
            menu.onClose(event);
        }
    }
}
