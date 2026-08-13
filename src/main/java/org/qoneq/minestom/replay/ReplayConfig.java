package org.qoneq.minestom.replay;

import org.qoneq.minestom.config.Config;

import java.nio.file.Path;

/**
 * 리플레이 기록/신고 시스템의 런타임 설정.
 *
 * <p>모든 값은 {@link Config#load(Config)} 에서 config.yml 의 {@code replay.*} 키로
 * 오버라이드할 수 있다. 기본값은 소규모 PvP 서버 기준으로 메모리/디스크 예산이
 * 넉넉한 수치를 사용한다.</p>
 */
public final class ReplayConfig {
    private ReplayConfig() {}

    public static boolean ENABLED = true;
    /** 샘플링 간격 (틱). 2 = 10Hz. 높을수록 디스크/메모리가 줄고 움직임이 거칠어짐. */
    public static int INTERVAL_TICKS = 2;
    /** 인스턴스 링버퍼에 보존하는 초 단위 기록 길이. 이 시간보다 과거는 신고할 수 없음. */
    public static int RETENTION_SECONDS = 300;
    /** /report 기본 캡처 구간 (초). */
    public static int DEFAULT_CAPTURE_SECONDS = 90;
    /** 유저가 시간대를 지정했을 때 허용하는 최대 소급 시간 (초). */
    public static int MAX_CAPTURE_SECONDS = 300;
    /** 같은 플레이어의 신고 사이 쿨다운 (초). */
    public static int COOLDOWN_SECONDS = 30;
    /** 신고 리플레이 파일이 저장되는 디렉터리. */
    public static Path REPLAY_DIR = Path.of("replays");

    public static void load(Config config) {
        ENABLED = config.getBoolean("replay.enabled", true);
        INTERVAL_TICKS = Math.max(1, config.getInt("replay.interval-ticks", 2));
        RETENTION_SECONDS = Math.max(30, config.getInt("replay.retention-seconds", 300));
        // 링버퍼 보존 시간을 넘는 소급 구간은 캡처가 불가능하므로 retention 으로 상한을 잡는다.
        DEFAULT_CAPTURE_SECONDS = Math.min(RETENTION_SECONDS,
                Math.max(10, config.getInt("replay.default-capture-seconds", 90)));
        MAX_CAPTURE_SECONDS = Math.min(RETENTION_SECONDS,
                Math.max(DEFAULT_CAPTURE_SECONDS, config.getInt("replay.max-capture-seconds", 300)));
        COOLDOWN_SECONDS = Math.max(0, config.getInt("replay.cooldown-seconds", 30));
        REPLAY_DIR = Path.of(config.getString("replay.directory", "replays"));
    }

    /** 링버퍼 프레임 수 = 보존 초 × (20틱/샘플링간격). */
    public static int frameCapacity() {
        return RETENTION_SECONDS * 20 / INTERVAL_TICKS;
    }
}
