package org.qoneq.minestom.listener;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.coordinate.Point;
import net.minestom.server.entity.GameMode;
import net.minestom.server.entity.Player;
import net.minestom.server.instance.block.Block;
import net.minestom.server.item.Material;

import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;

public class WoodAxeBuilderTool {
    private static final Map<UUID, Point> pos1Map = new ConcurrentHashMap<>();
    private static final Map<UUID, Point> pos2Map = new ConcurrentHashMap<>();
    private static final int MAX_SELECTION_SIZE = 50_000;

    /** Left-click on block with wooden axe. Returns true if the tool consumed the event. */
    public static boolean handleBreak(Player player, Point blockPos) {
        if (player.getGameMode() != GameMode.CREATIVE) return false;
        if (player.getItemInMainHand().material() != Material.WOODEN_AXE) return false;

        pos1Map.put(player.getUuid(), blockPos);
        player.sendMessage(Component.text(
                "§aPos1: " + blockPos.blockX() + ", " + blockPos.blockY() + ", " + blockPos.blockZ(),
                NamedTextColor.GREEN));

        Point pos2 = pos2Map.get(player.getUuid());
        if (pos2 != null) selectionInfo(player, blockPos, pos2);
        return true;
    }

    /** Right-click on block with wooden axe. Returns true if the tool consumed the event. */
    public static boolean handleInteract(Player player, Point blockPos) {
        if (player.getGameMode() != GameMode.CREATIVE) return false;
        if (player.getItemInMainHand().material() != Material.WOODEN_AXE) return false;

        pos2Map.put(player.getUuid(), blockPos);
        player.sendMessage(Component.text(
                "§aPos2: " + blockPos.blockX() + ", " + blockPos.blockY() + ", " + blockPos.blockZ(),
                NamedTextColor.GREEN));

        Point pos1 = pos1Map.get(player.getUuid());
        if (pos1 != null) fillRegion(player, pos1, blockPos);
        return true;
    }

    public static void clearPlayerData(UUID uuid) {
        pos1Map.remove(uuid);
        pos2Map.remove(uuid);
    }

    private static void fillRegion(Player player, Point p1, Point p2) {
        int x1 = Math.min(p1.blockX(), p2.blockX()), x2 = Math.max(p1.blockX(), p2.blockX());
        int y1 = Math.min(p1.blockY(), p2.blockY()), y2 = Math.max(p1.blockY(), p2.blockY());
        int z1 = Math.min(p1.blockZ(), p2.blockZ()), z2 = Math.max(p1.blockZ(), p2.blockZ());

        long size = (long) (x2 - x1 + 1) * (y2 - y1 + 1) * (z2 - z1 + 1);
        if (size > MAX_SELECTION_SIZE) {
            player.sendMessage(Component.text(
                    "§c선택 영역이 너무 큽니다 (" + size + " 블럭, 최대 " + MAX_SELECTION_SIZE + ")."));
            return;
        }

        var instance = player.getInstance();
        if (instance == null) return;

        for (int x = x1; x <= x2; x++)
            for (int y = y1; y <= y2; y++)
                for (int z = z1; z <= z2; z++)
                    instance.setBlock(x, y, z, Block.AIR);

        player.sendMessage(Component.text("§a" + size + " 블럭이 제거되었습니다."));
    }

    private static void selectionInfo(Player player, Point p1, Point p2) {
        int x1 = Math.min(p1.blockX(), p2.blockX()), x2 = Math.max(p1.blockX(), p2.blockX());
        int y1 = Math.min(p1.blockY(), p2.blockY()), y2 = Math.max(p1.blockY(), p2.blockY());
        int z1 = Math.min(p1.blockZ(), p2.blockZ()), z2 = Math.max(p1.blockZ(), p2.blockZ());
        long size = (long) (x2 - x1 + 1) * (y2 - y1 + 1) * (z2 - z1 + 1);
        player.sendMessage(Component.text("§7현재 선택 크기: " + size + " 블럭", NamedTextColor.GRAY));
    }
}
