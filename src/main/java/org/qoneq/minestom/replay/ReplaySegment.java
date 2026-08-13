package org.qoneq.minestom.replay;

import java.util.List;
import java.util.UUID;

/**
 * 캡처된 리플레이 세그먼트. {@link ReplayRecorder} 의 링버퍼에서 구간을 잘라낸
 * 불변 스냅샷으로, 파일로 직렬화되거나 바로 재생될 수 있다.
 *
 * <p>플레이어 레지스트리는 id = 리스트 인덱스 정렬이다. 프레임/이벤트가 참조하는
 * 정수 id 는 이 두 리스트의 인덱스와 항상 일치한다.</p>
 */
public final class ReplaySegment {
    public final String worldTemplate;
    public final long fromMillis;
    public final long toMillis;
    public final long capturedAtMillis;
    public final int intervalTicks;

    public final List<UUID> playerUuids;
    public final List<String> playerNames;
    public final List<String> projectileTypes;

    public final List<ReplayFrame> frames;
    public final List<ReplayEvent> events;

    public ReplaySegment(String worldTemplate, long fromMillis, long toMillis, long capturedAtMillis,
            int intervalTicks, List<UUID> playerUuids, List<String> playerNames,
            List<String> projectileTypes, List<ReplayFrame> frames, List<ReplayEvent> events) {
        this.worldTemplate = worldTemplate;
        this.fromMillis = fromMillis;
        this.toMillis = toMillis;
        this.capturedAtMillis = capturedAtMillis;
        this.intervalTicks = intervalTicks;
        this.playerUuids = playerUuids;
        this.playerNames = playerNames;
        this.projectileTypes = projectileTypes;
        this.frames = frames;
        this.events = events;
    }

    public String playerName(int id) {
        if (id < 0 || id >= playerNames.size()) return "?";
        return playerNames.get(id);
    }
}
