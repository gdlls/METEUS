package org.qoneq.minestom.anticheat;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.MinecraftServer;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.anticheat.check.CheckType;
import org.qoneq.minestom.manager.OpManager;

import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;

public class ViolationHandler {
    private final OpManager opManager;
    private final int kickThreshold;
    private final int alertInterval;
    private final boolean enabled;
    
    private final ConcurrentHashMap<UUID, PlayerViolationData> violationData = new ConcurrentHashMap<>();
    
    public ViolationHandler(OpManager opManager, int kickThreshold, int alertInterval, boolean enabled) {
        this.opManager = opManager;
        this.kickThreshold = kickThreshold;
        this.alertInterval = alertInterval;
        this.enabled = enabled;
    }
    
    public void flag(PlayerData data, CheckType type, String subType, double vlIncrease, String info) {
        if (!enabled) return;
        
        UUID uuid = data.getUuid();
        PlayerViolationData pvData = violationData.computeIfAbsent(uuid, k -> new PlayerViolationData());
        
        String checkKey = type.getName() + "-" + subType;
        pvData.addViolation(checkKey, vlIncrease);
        
        Player player = data.getPlayer();
        if (player == null || !player.isOnline()) return;
        
        // 알림 전송 (주기적)
        int totalVl = pvData.getTotalViolationLevel();
        if (totalVl % alertInterval == 0 && totalVl > 0) {
            sendAlert(player, type, subType, totalVl, info);
        }
        
        // 킥 처리
        if (totalVl >= kickThreshold) {
            kickPlayer(player, type, subType, totalVl);
            violationData.remove(uuid);
        }
    }
    
    private void sendAlert(Player player, CheckType type, String subType, int vl, String info) {
        final Component alert;
        Component baseAlert = Component.text("[RNCP] ", NamedTextColor.RED)
                .append(Component.text(player.getUsername(), NamedTextColor.YELLOW))
                .append(Component.text(" failed ", NamedTextColor.GRAY))
                .append(Component.text(type.getName() + "-" + subType, NamedTextColor.RED))
                .append(Component.text(" (x" + vl + ")", NamedTextColor.GRAY));
        
        if (!info.isEmpty()) {
            alert = baseAlert.append(Component.text(" - " + info, NamedTextColor.DARK_GRAY));
        } else {
            alert = baseAlert;
        }
        
        // OP에게 알림
        MinecraftServer.getConnectionManager().getOnlinePlayers().stream()
                .filter(opManager::isOp)
                .forEach(op -> op.sendMessage(alert));
        
        System.out.println("[RNCP] " + player.getUsername() + " failed " + type.getName() + "-" + subType + " (x" + vl + ")" + (info.isEmpty() ? "" : " - " + info));
    }
    
    private void kickPlayer(Player player, CheckType type, String subType, int vl) {
        Component kickMessage = Component.text()
                .append(Component.text("§c§l[RNCP] §c불법 프로그램 사용 의심으로 퇴장되었습니다.\n", NamedTextColor.RED))
                .append(Component.text("§7위반: " + type.getName() + "-" + subType + " (x" + vl + ")", NamedTextColor.GRAY))
                .build();
        
        player.kick(kickMessage);
        System.out.println("[RNCP] Kicked " + player.getUsername() + " for " + type.getName() + "-" + subType + " (x" + vl + ")");
    }
    
    public void cleanup(UUID uuid) {
        violationData.remove(uuid);
    }
    
    public void decayAll() {
        long now = System.currentTimeMillis();
        violationData.forEach((uuid, data) -> data.decay(now));
        violationData.entrySet().removeIf(entry -> entry.getValue().isEmpty());
    }
    
    private static class PlayerViolationData {
        private final ConcurrentHashMap<String, Double> violations = new ConcurrentHashMap<>();
        private long lastAlertTime = 0;
        
        public void addViolation(String checkKey, double vlIncrease) {
            violations.compute(checkKey, (k, v) -> v == null ? vlIncrease : v + vlIncrease);
        }
        
        public int getTotalViolationLevel() {
            return (int) violations.values().stream().mapToDouble(Double::doubleValue).sum();
        }
        
        public void decay(long now) {
            if (now - lastAlertTime > 30000) { // 30초마다 감소 (최적화)
                violations.entrySet().removeIf(entry -> {
                    double newVl = entry.getValue() - 0.5;
                    if (newVl <= 0) {
                        return true;
                    }
                    entry.setValue(newVl);
                    return false;
                });
                lastAlertTime = now;
            }
        }
        
        public boolean isEmpty() {
            return violations.isEmpty();
        }
    }
}
