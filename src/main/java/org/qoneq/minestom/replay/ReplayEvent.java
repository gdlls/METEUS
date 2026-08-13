package org.qoneq.minestom.replay;

/**
 * 리플레이에 포함되는 시점(이벤트) 데이터. 프레임(위치 스냅샷)과 별개로
 * 채팅/데미지/킬/입퇴장/블록변화를 밀리초 단위로 기록한다.
 *
 * <p>플레이어 참조는 {@link ReplayRecorder} 가 부여한 세그먼트 내 정수 id
 * ({@code a}/{@code b} 필드) 를 사용한다. -1 은 "없음"(예: 사망 원인이 없음).
 * 블록 이벤트는 a/b/c 가 블록 좌표(x/y/z)를 담고 {@code text} 가 상태 id
 * 문자열이다.</p>
 */
public final class ReplayEvent {
    public static final int CHAT = 0;
    public static final int DAMAGE = 1;
    public static final int KILL = 2;
    public static final int PLAYER_JOIN = 3;
    public static final int PLAYER_LEAVE = 4;
    public static final int BLOCK_BREAK = 5;
    public static final int BLOCK_PLACE = 6;
    public static final int EQUIPMENT = 7;

    public final int type;
    public final long millis;
    /** CHAT: 화자 id / DAMAGE: 공격자 id / KILL: 피해자 id / JOIN·LEAVE·EQUIPMENT: 플레이어 id / BLOCK: x */
    public final int a;
    /** DAMAGE: 피해자 id / KILL: 가해자 id / BLOCK: y */
    public final int b;
    /** BLOCK: z / 그 외: 0 */
    public final int c;
    /** DAMAGE: 실제 데미지량 */
    public final float amount;
    /** CHAT: 메시지 / BLOCK_PLACE: 상태 id 문자열 / EQUIPMENT: 장비 스냅샷(base64 NBT) / 그 외: null */
    public final String text;

    public ReplayEvent(int type, long millis, int a, int b, int c, float amount, String text) {
        this.type = type;
        this.millis = millis;
        this.a = a;
        this.b = b;
        this.c = c;
        this.amount = amount;
        this.text = text;
    }

    /** 6-인자 편의 생성자 (c = 0). */
    public ReplayEvent(int type, long millis, int a, int b, float amount, String text) {
        this(type, millis, a, b, 0, amount, text);
    }
}
