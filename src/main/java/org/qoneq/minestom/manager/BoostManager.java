package org.qoneq.minestom.manager;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.entity.Player;
import net.minestom.server.event.GlobalEventHandler;
import net.minestom.server.event.inventory.InventoryPreClickEvent;
import net.minestom.server.inventory.Inventory;
import net.minestom.server.inventory.InventoryType;
import net.minestom.server.item.ItemStack;
import net.minestom.server.item.Material;
import net.minestom.server.component.DataComponents;

import java.util.ArrayList;
import java.util.List;

public class BoostManager {
    private static final String BOOST_MENU_TITLE = "§6코인 부스트 관리";

    public BoostManager(GlobalEventHandler globalEventHandler) {
        globalEventHandler.addListener(InventoryPreClickEvent.class, event -> {
            if (event.getInventory() instanceof Inventory) {
                Inventory inventory = (Inventory) event.getInventory();
                if (inventory.getTitle() != null && inventory.getTitle().equals(Component.text(BOOST_MENU_TITLE))) {
                    event.setCancelled(true);
                    Player player = event.getPlayer();
                    player.sendMessage(Component.text("§c[!] 부스트 기능은 현재 개발 중입니다."));
                    player.closeInventory();
                }
            }
        });
    }

    public void openBoostMenu(Player player) {
        Inventory menu = new Inventory(InventoryType.CHEST_3_ROW, Component.text(BOOST_MENU_TITLE));

        menu.addItemStack(createMenuItem(Material.EXPERIENCE_BOTTLE, "§b코인 부스트 활성화 (x1.5)",
                "§7사용 가능: 1개",
                "§7클릭하여 30분간 코인 획득량을 늘리세요."));

        player.openInventory(menu);
    }

    private ItemStack createMenuItem(Material material, String name, String... lore) {
        List<Component> loreComponents = new ArrayList<>();
        for (String line : lore) {
            loreComponents.add(Component.text(line, NamedTextColor.GRAY));
        }

        return ItemStack.builder(material)
                .set(DataComponents.CUSTOM_NAME, Component.text(name, NamedTextColor.AQUA))
                .set(DataComponents.LORE, loreComponents)
                .build();
    }
}
