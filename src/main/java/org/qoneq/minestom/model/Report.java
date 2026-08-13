package org.qoneq.minestom.model;

import java.util.UUID;

/**
 * 신고 내역. 리플레이 세그먼트 파일 경로와 함께 SQLite 의 reports 테이블에 저장된다.
 */
public record Report(
        int id,
        UUID reporterUuid,
        String reporterName,
        UUID targetUuid,
        String targetName,
        String reason,
        String worldTemplate,
        long fromMillis,
        long toMillis,
        String replayFile,
        String status,
        long createdAtMillis) {

    public static final String STATUS_OPEN = "OPEN";
    public static final String STATUS_DONE = "DONE";

    /** 초 단위 재생 길이 (0보다 작으면 안 됨). */
    public long durationSeconds() {
        return Math.max(0, (toMillis - fromMillis) / 1000L);
    }
}
