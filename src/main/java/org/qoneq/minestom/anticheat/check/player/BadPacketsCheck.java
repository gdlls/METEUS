package org.qoneq.minestom.anticheat.check.player;

import org.qoneq.minestom.anticheat.PlayerData;
import org.qoneq.minestom.anticheat.RNCPManager;
import org.qoneq.minestom.anticheat.ViolationHandler;
import org.qoneq.minestom.anticheat.check.Check;
import org.qoneq.minestom.anticheat.check.CheckType;

public class BadPacketsCheck extends Check {
    
    public BadPacketsCheck(RNCPManager manager, String subType, ViolationHandler violationHandler) {
        super(CheckType.BAD_PACKETS, subType, violationHandler);
    }
    
    @Override
    public void handle(PlayerData data, Object context) {
        if (subType.equals("A")) {
            checkInvalidPackets(data);
        } else if (subType.equals("B")) {
            checkPacketSpam(data);
        } else if (subType.equals("C")) {
            checkPacketOrder(data);
        } else if (subType.equals("D")) {
            checkDuplicatePackets(data);
        } else if (subType.equals("E")) {
            checkImpossiblePackets(data);
        } else if (subType.equals("F")) {
            checkOutOfOrder(data);
        } else if (subType.equals("G")) {
            checkKeepAlive(data);
        }
    }
    
    private void checkInvalidPackets(PlayerData data) {
        // 유효하지 않은 패킷 체크 (피치/요 범위)
        if (data.getLastRotation() == null) return;
        
        float pitch = data.getLastRotation().pitch();
        if (pitch > 90.0f || pitch < -90.0f) {
            flag(data, 1.0, "Invalid pitch: " + pitch);
        }
    }
    
    private void checkPacketSpam(PlayerData data) {
        // 패킷 스팸 체크
        double pps = data.getPacketsPerSecond();
        if (pps > 100) {
            flag(data, 0.5, "Packet spam: " + pps + " PPS");
        }
    }
    
    private void checkPacketOrder(PlayerData data) {
        // 패킷 순서 체크
    }
    
    private void checkDuplicatePackets(PlayerData data) {
        // 중복 패킷 체크
    }
    
    private void checkImpossiblePackets(PlayerData data) {
        // 불가능한 패킷 체크
    }
    
    private void checkOutOfOrder(PlayerData data) {
        // 순서가 어긋난 패킷 체크
    }
    
    private void checkKeepAlive(PlayerData data) {
        // KeepAlive 패킷 체크 (응답 속도 분석)
        long ping = data.getEstimatedPing();
        if (ping > 1000) { // 1초 이상의 지연은 비정상 (핑 스푸핑 의심)
            flag(data, 0.3, "High latency/Ping spoof: " + ping + "ms");
        }
    }
}
