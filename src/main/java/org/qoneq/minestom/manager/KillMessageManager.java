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
        // ELITE+ 전용 스타일은 requiredRank 로 잠금. 그 미만 랭크는 선택/사용 불가.
        // DEFAULT 는 기존 색상(☠·피해자 빨강, 무기·킬러 초록)을 그대로 유지한다.
        DEFAULT("통합 킬로그", org.qoneq.minestom.rank.Rank.DEFAULT,
                "§c☠ §c%victim%§f님이 §a%weapon% §a%killer%§f님에게 살해당했습니다"),
        CLASSIC("클래식", org.qoneq.minestom.rank.Rank.DEFAULT,
                "§f%killer% §7님이 §f%victim% §7님을 §f%weapon% §7으로 처치했습니다"),
        DRAMATIC("드라마틱", org.qoneq.minestom.rank.Rank.ELITE,
                "§6⚔ §e%killer% §7님이 §c%victim% §7님을 §6%weapon% §7으로 처치했습니다"),
        EPIC("에픽", org.qoneq.minestom.rank.Rank.ELITE,
                "§d✦ §5%killer% §7님이 §d%victim% §7님을 §5%weapon% §7으로 처치했습니다"),
        LEGEND("레전드", org.qoneq.minestom.rank.Rank.ELITE,
                "§b⚡ §9%killer% §7님이 §b%victim% §7님을 §9%weapon% §7으로 처치했습니다");

        private final String displayName;
        private final String format;
        private final org.qoneq.minestom.rank.Rank requiredRank;

        KillMessageStyle(String displayName, org.qoneq.minestom.rank.Rank requiredRank, String format) {
            this.displayName = displayName;
            this.requiredRank = requiredRank;
            this.format = format;
        }

        public String getDisplayName() {
            return displayName;
        }

        public String getFormat() {
            return format;
        }

        public org.qoneq.minestom.rank.Rank getRequiredRank() {
            return requiredRank;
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
        // 킬러가 선택한 스타일 포맷을 실제로 사용 (이전엔 무조건 DEFAULT 하드코딩)
        KillMessageStyle style = getPlayerStyle(killer.getUuid());
        String text = style.getFormat()
                .replace("%killer%", killer.getUsername())
                .replace("%victim%", victim.getUsername())
                .replace("%weapon%", getWeaponGlyph(weapon));

        Component message = parseFormat(text)
                .append(Component.text(" ", NamedTextColor.WHITE))
                .append(Component.text("(", NamedTextColor.WHITE))
                .append(Component.text("❤ ", KILL_RED))
                .append(Component.text(String.format("%.2f", Math.max(0.0f, killer.getHealth())), KILL_RED))
                .append(Component.text(")", NamedTextColor.WHITE));

        MinecraftServer.getConnectionManager().getOnlinePlayers().forEach(p -> p.sendMessage(message));
    }

    /** § 코드가 포함된 킬 메시지 포맷을 컴포넌트로 변환. */
    private Component parseFormat(String text) {
        return org.qoneq.minestom.util.MessageUtils.legacy(text);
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
