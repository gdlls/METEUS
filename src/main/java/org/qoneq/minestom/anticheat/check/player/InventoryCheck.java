package org.qoneq.minestom.anticheat.check.player;

import org.qoneq.minestom.anticheat.PlayerData;
import org.qoneq.minestom.anticheat.RNCPManager;
import org.qoneq.minestom.anticheat.ViolationHandler;
import org.qoneq.minestom.anticheat.check.Check;
import org.qoneq.minestom.anticheat.check.CheckType;

public class InventoryCheck extends Check {
    
    public InventoryCheck(RNCPManager manager, String subType, ViolationHandler violationHandler) {
        super(CheckType.INVENTORY, subType, violationHandler);
    }
    
    @Override
    public void handle(PlayerData data, Object context) {
        if (subType.equals("A")) {
            checkInventoryClick(data);
        } else if (subType.equals("B")) {
            checkInventoryMove(data);
        }
    }
    
    private void checkInventoryClick(PlayerData data) {
        // 인벤토리 클릭 체크
    }
    
    private void checkInventoryMove(PlayerData data) {
        // 인벤토리 이동 체크 (인벤토리가 열려 있는데 활발하게 이동 중)
        // Minestom에서는 플레이어의 인벤토리 오픈 상태를 정확히 추적해야 함
        if (data.getPlayer().getOpenInventory() != null) {
            double horizontalSpeed = data.getLastHorizontalSpeed();
            if (horizontalSpeed > 0.15 && data.getPlayer().isSprinting()) {
                flag(data, 0.8, "Moving while inventory open (InventoryMove)");
            }
        }
    }
}
