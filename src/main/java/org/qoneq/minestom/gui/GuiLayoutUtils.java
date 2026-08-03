package org.qoneq.minestom.gui;

/**
 * 킷/아이템 개수에 따라 마인크래프트 체스트 GUI 내에서
 * 상하좌우 완벽한 중앙 대칭 슬롯을 동적으로 계산하는 유틸리티
 */
public final class GuiLayoutUtils {
    private GuiLayoutUtils() {
    }

    /**
     * totalItems 개수에 따라 inventoryRows 행 수의 인벤토리 내에서
     * 상하좌우 중앙 대칭이 되도록 슬롯 번호 배열을 동적으로 계산합니다.
     * 
     * @param totalItems 전체 아이템 개수 (예: PVPKit.values().length)
     * @param inventoryRows 인벤토리 총 행 수 (예: 5)
     * @return 동적으로 계산된 슬롯 배열
     */
    public static int[] getCenteredSlots(int totalItems, int inventoryRows) {
        if (totalItems <= 0) return new int[0];

        int maxPerLine = 7; // col 1~7 (7칸) 중앙 영역 사용 (col 0, 8 은 보더 패딩)
        int rowsNeeded = (int) Math.ceil((double) totalItems / maxPerLine);
        
        if (rowsNeeded > inventoryRows - 2 && inventoryRows > 2) {
            maxPerLine = 9;
            rowsNeeded = (int) Math.ceil((double) totalItems / maxPerLine);
        }

        int startRow = Math.max(0, (inventoryRows - rowsNeeded) / 2);
        int baseCount = totalItems / rowsNeeded;
        int remainder = totalItems % rowsNeeded;

        int[] result = new int[totalItems];
        int idx = 0;

        for (int r = 0; r < rowsNeeded; r++) {
            int countInRow = baseCount + (r < remainder ? 1 : 0);
            int startCol = (9 - countInRow) / 2;
            int row = startRow + r;
            for (int c = 0; c < countInRow; c++) {
                if (idx < totalItems) {
                    result[idx++] = row * 9 + (startCol + c);
                }
            }
        }

        return result;
    }
}
