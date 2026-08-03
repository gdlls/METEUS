package org.qoneq.minestom.manager;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.kyori.adventure.text.format.TextColor;
import net.minestom.server.MinecraftServer;
import net.minestom.server.entity.Player;
import net.minestom.server.item.ItemStack;

import java.util.Arrays;
import java.util.List;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;

public class KillMessageManager {
    private static final TextColor KILL_RED = TextColor.color(0xFF3333);
    private static final TextColor KILL_GREEN = TextColor.color(0x55FF55);
    private static final TextColor STREAK_GOLD = TextColor.color(0xFFAA00);

    public enum KillMessageStyle {
        DEFAULT("통합 킬로그", "☠ %victim%님이 %weapon% %killer%님에게 살해당했습니다");

        private final String displayName;
        private final String format;

        KillMessageStyle(String displayName, String format) {
            this.displayName = displayName;
            this.format = format;
        }

        public String getDisplayName() {
            return displayName;
        }

        public String getFormat() {
            return format;
        }
    }

    private final ConcurrentHashMap<UUID, KillMessageStyle> playerStyles = new ConcurrentHashMap<>();

    public KillMessageStyle getPlayerStyle(UUID uuid) {
        return playerStyles.getOrDefault(uuid, KillMessageStyle.DEFAULT);
    }

    public void setPlayerStyle(UUID uuid, KillMessageStyle style) {
        // 1:1 — null 방어 + 인자 그대로 저장 (이전엔 무조건 DEFAULT)
        playerStyles.put(uuid, style == null ? KillMessageStyle.DEFAULT : style);
    }

    public void onDisconnect(Player player) {
        playerStyles.remove(player.getUuid());
    }

    public List<KillMessageStyle> getAvailableStyles() {
        return Arrays.asList(KillMessageStyle.values());
    }

    public void broadcastKillMessage(Player killer, Player victim, ItemStack weapon) {
        Component message = Component.empty()
                .append(Component.text("☠ ", KILL_RED))
                .append(Component.text(victim.getUsername(), KILL_RED))
                .append(Component.text("님이 ", NamedTextColor.WHITE))
                .append(Component.text(getWeaponGlyph(weapon) + " ", KILL_GREEN))
                .append(Component.text(killer.getUsername(), KILL_GREEN))
                .append(Component.text("님에게 살해당했습니다 ", NamedTextColor.WHITE))
                .append(Component.text("(", NamedTextColor.WHITE))
                .append(Component.text("❤ ", KILL_RED))
                .append(Component.text(String.format("%.2f", Math.max(0.0f, killer.getHealth())), KILL_RED))
                .append(Component.text(")", NamedTextColor.WHITE));

        MinecraftServer.getConnectionManager().getOnlinePlayers().forEach(p -> p.sendMessage(message));
    }

    public void broadcastKillstreakMessage(Player player, int killstreak) {
        Component message = Component.empty()
                .append(Component.text("⚔ ", STREAK_GOLD))
                .append(Component.text(player.getUsername(), STREAK_GOLD))
                .append(Component.text(" 님이 ", NamedTextColor.WHITE))
                .append(Component.text(killstreak, STREAK_GOLD))
                .append(Component.text(" 연속 킬 중입니다!", NamedTextColor.WHITE));

        player.getInstance().getPlayers().forEach(p -> p.sendMessage(message));
    }

    private String getWeaponGlyph(ItemStack weapon) {
        if (weapon == null || weapon.isAir()) return "✦";

        String name = weapon.material().name().toLowerCase();
        if (name.contains("sword")) return "🗡";
        if (name.contains("axe")) return "🪓";
        if (name.contains("bow") || name.contains("crossbow")) return "🏹";
        if (name.contains("mace")) return "🔨";
        if (name.contains("trident")) return "🔱";
        if (name.contains("crystal") || name.contains("anchor")) return "✦";
        return "✦";
    }
}
