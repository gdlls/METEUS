package org.qoneq.minestom.anticheat.check.movement;

import org.qoneq.minestom.anticheat.PlayerData;
import org.qoneq.minestom.anticheat.RNCPManager;
import org.qoneq.minestom.anticheat.ViolationHandler;
import org.qoneq.minestom.anticheat.check.Check;
import org.qoneq.minestom.anticheat.check.CheckType;

public class MotionCheck extends Check {
    
    public MotionCheck(RNCPManager manager, String subType, ViolationHandler violationHandler) {
        super(CheckType.MOTION, subType, violationHandler);
    }
    
    @Override
    public void handle(PlayerData data, Object context) {
        if (subType.equals("A")) {
            checkInvalidMotion(data);
        } else if (subType.equals("B")) {
            checkTeleport(data);
        } else if (subType.equals("C")) {
            checkFreeze(data);
        } else if (subType.equals("D")) {
            checkRubberband(data);
        } else if (subType.equals("E")) {
            checkDesync(data);
        } else if (subType.equals("F")) {
            checkPacketOrder(data);
        }
    }
    
    private void checkInvalidMotion(PlayerData data) {
        // 비정상적인 움직임 체크
        if (data.getLocationHistory().size() < 2) return;
        
        PlayerData.LocationData last = data.getLocationHistory().peek();
        PlayerData.LocationData current = data.getLocationHistory().peekLast();
        
        if (last == null || current == null) return;
        
        double deltaX = current.getPosition().x() - last.getPosition().x();
        double deltaY = current.getPosition().y() - last.getPosition().y();
        double deltaZ = current.getPosition().z() - last.getPosition().z();
        
        double distance = Math.sqrt(deltaX * deltaX + deltaY * deltaY + deltaZ * deltaZ);
        
        if (distance > 10) { // 너무 먼 거리 이동
            flag(data, 1.0, "Invalid motion distance: " + distance);
        }
    }
    
    private void checkTeleport(PlayerData data) {
        // 텔레포팅 체크
        if (data.getLocationHistory().size() < 2) return;
        
        PlayerData.LocationData last = data.getLocationHistory().peek();
        PlayerData.LocationData current = data.getLocationHistory().peekLast();
        
        if (last == null || current == null) return;
        
        long timeDiff = current.getTimestamp() - last.getTimestamp();
        double distance = Math.sqrt(
            Math.pow(current.getPosition().x() - last.getPosition().x(), 2) +
            Math.pow(current.getPosition().y() - last.getPosition().y(), 2) +
            Math.pow(current.getPosition().z() - last.getPosition().z(), 2)
        );
        
        // 짧은 시간에 너무 먼 거리 이동
        if (timeDiff < 100 && distance > 5) {
            flag(data, 0.8, "Teleport detected");
        }
    }
    
    private void checkFreeze(PlayerData data) {
        // 프리즈 체크 (위치 고정)
        if (data.getLocationHistory().size() < 10) return;
        
        double totalMovement = 0;
        int count = 0;
        
        PlayerData.LocationData prev = null;
        for (PlayerData.LocationData loc : data.getLocationHistory()) {
            if (prev != null) {
                totalMovement += Math.sqrt(
                    Math.pow(loc.getPosition().x() - prev.getPosition().x(), 2) +
                    Math.pow(loc.getPosition().y() - prev.getPosition().y(), 2) +
                    Math.pow(loc.getPosition().z() - prev.getPosition().z(), 2)
                );
                count++;
            }
            prev = loc;
        }
        
        if (count > 5 && totalMovement < 0.01) {
            flag(data, 0.3, "Freeze detected");
        }
    }
    
    private void checkRubberband(PlayerData data) {
        // 러버밴드 체크 (왔다갔다)
        if (data.getLocationHistory().size() < 5) return;
        
        int directionChanges = 0;
        
        for (PlayerData.LocationData loc : data.getLocationHistory()) {
            // 방향 변화 감지
        }
        
        if (directionChanges > 3) {
            flag(data, 0.3, "Rubberband detected");
        }
    }
    
    private void checkDesync(PlayerData data) {
        // 디싱크 체크 (서버/클라이언트 위치 불일치)
        net.minestom.server.entity.Player player = data.getPlayer();
        net.minestom.server.coordinate.Pos serverPos = player.getPosition();
        
        if (data.getLocationHistory().isEmpty()) return;
        net.minestom.server.coordinate.Pos clientPos = data.getLocationHistory().peekLast().getPosition();
        
        double distance = serverPos.distance(clientPos);
        
        // 텔레포트 중이 아닐 때 거리가 너무 멀면 디싱크
        if (distance > 1.5 && System.currentTimeMillis() - data.getLastTeleportTime() > 1000) {
            flag(data, 0.4, "Position desync: " + String.format("%.2f", distance));
        }
    }
    
    private void checkPacketOrder(PlayerData data) {
        // 패킷 순서 체크
        // PlayerData에서 패킷 타임스탬프를 통해 비정상적인 지연/역전 감지
        if (data.getPacketTimestamps().size() < 2) return;
        
        long last = 0;
        for (long ts : data.getPacketTimestamps()) {
            if (last != 0 && ts < last) {
                flag(data, 0.8, "Packet order reversal");
                break;
            }
            last = ts;
        }
    }
}
