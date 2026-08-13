package org.qoneq.minestom.security;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.coordinate.Pos;
import net.minestom.server.entity.Player;
import net.minestom.server.event.GlobalEventHandler;
import net.minestom.server.event.player.PlayerMoveEvent;

/**
 * 비정상적인 위치/회전 패킷 감지기능 (서버 크래시/테러 방지용)
 * 바닐라 클라이언트에서는 절대로 보낼 수 없는 비정상적인 값(NaN, Infinity, 극단적인 좌표/시점)을 차단합니다.
 * 오탐률이 0%에 수렴하는 매우 확실한 물리적 한계점만 검사합니다.
 */
public final class BadMovementGuard {

    public void register(GlobalEventHandler node) {
        node.addListener(PlayerMoveEvent.class, this::onMove);
    }

    private void onMove(PlayerMoveEvent event) {
        Player player = event.getPlayer();
        Pos pos = event.getNewPosition();

        if (isBadPacket(pos) || isBadRotation(pos)) {
            event.setCancelled(true);
        }
    }

    private boolean isBadPacket(Pos pos) {
        double x = pos.x(), y = pos.y(), z = pos.z();
        // 물리적으로 불가능한 좌표 (NaN/Inf 또는 매우 극단적인 값)
        return !Double.isFinite(x) || !Double.isFinite(y) || !Double.isFinite(z)
                || Math.abs(x) > 6.0e7 || Math.abs(z) > 6.0e7
                || y > 1.0e7 || y < -1.0e7;
    }

    private boolean isBadRotation(Pos pos) {
        float yaw = pos.yaw();
        float pitch = pos.pitch();
        
        // 회전값이 NaN이거나 무한대인 경우
        if (!Float.isFinite(yaw) || !Float.isFinite(pitch)) {
            return true;
        }
        
        // 마인크래프트 클라이언트는 위아래 시점이 ±90도로 엄격하게 제한됨
        // 이 범위를 벗어나는 것은 조작된 패킷을 통해서만 가능
        return pitch < -91f || pitch > 91f;
    }
}
