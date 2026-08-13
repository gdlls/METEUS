package org.qoneq.minestom.replay;

/**
 * 단일 샘플 프레임: 한 시점의 플레이어/발사체 스냅샷.
 *
 * <p>링버퍼에서 재사용되므로 {@link #clear()} 후 다시 채운다. 배열은
 * {@link #ensure(int, int)} 로 필요할 때만 늘린다. 위치는 절대 float
 * (gzip 압축이 델타 효과를 내므로 충분히 작다), yaw/pitch 는 1/100 도 정밀도의
 * short 로 저장해 조준(aim) 증거도 살린다.</p>
 */
public final class ReplayFrame {
    public long millis;

    public int playerCount;
    public int[] playerIds = new int[4];
    public float[] x = new float[4];
    public float[] y = new float[4];
    public float[] z = new float[4];
    public short[] yaw = new short[4];
    public short[] pitch = new short[4];
    public byte[] health = new byte[4];
    public byte[] flags = new byte[4];

    public int projectileCount;
    public int[] pEntityIds = new int[2];
    public byte[] pTypeIdx = new byte[2];
    public int[] pShooter = new int[2];
    public float[] px = new float[2];
    public float[] py = new float[2];
    public float[] pz = new float[2];

    public void clear() {
        playerCount = 0;
        projectileCount = 0;
    }

    public void ensure(int players, int projectiles) {
        playerIds = grow(playerIds, players);
        x = grow(x, players);
        y = grow(y, players);
        z = grow(z, players);
        yaw = grow(yaw, players);
        pitch = grow(pitch, players);
        health = grow(health, players);
        flags = grow(flags, players);

        pEntityIds = grow(pEntityIds, projectiles);
        pTypeIdx = grow(pTypeIdx, projectiles);
        pShooter = grow(pShooter, projectiles);
        px = grow(px, projectiles);
        py = grow(py, projectiles);
        pz = grow(pz, projectiles);
    }

    private static int[] grow(int[] array, int need) {
        if (need <= array.length) return array;
        int[] copy = new int[Math.max(need, array.length * 2)];
        System.arraycopy(array, 0, copy, 0, array.length);
        return copy;
    }

    private static float[] grow(float[] array, int need) {
        if (need <= array.length) return array;
        float[] copy = new float[Math.max(need, array.length * 2)];
        System.arraycopy(array, 0, copy, 0, array.length);
        return copy;
    }

    private static short[] grow(short[] array, int need) {
        if (need <= array.length) return array;
        short[] copy = new short[Math.max(need, array.length * 2)];
        System.arraycopy(array, 0, copy, 0, array.length);
        return copy;
    }

    private static byte[] grow(byte[] array, int need) {
        if (need <= array.length) return array;
        byte[] copy = new byte[Math.max(need, array.length * 2)];
        System.arraycopy(array, 0, copy, 0, array.length);
        return copy;
    }

    /** 캡처용 사본 (링버퍼 재사용과 무관한 독립 프레임). */
    public ReplayFrame copy() {
        ReplayFrame copy = new ReplayFrame();
        copy.millis = millis;
        copy.playerCount = playerCount;
        copy.playerIds = java.util.Arrays.copyOf(playerIds, playerCount);
        copy.x = java.util.Arrays.copyOf(x, playerCount);
        copy.y = java.util.Arrays.copyOf(y, playerCount);
        copy.z = java.util.Arrays.copyOf(z, playerCount);
        copy.yaw = java.util.Arrays.copyOf(yaw, playerCount);
        copy.pitch = java.util.Arrays.copyOf(pitch, playerCount);
        copy.health = java.util.Arrays.copyOf(health, playerCount);
        copy.flags = java.util.Arrays.copyOf(flags, playerCount);
        copy.projectileCount = projectileCount;
        copy.pEntityIds = java.util.Arrays.copyOf(pEntityIds, projectileCount);
        copy.pTypeIdx = java.util.Arrays.copyOf(pTypeIdx, projectileCount);
        copy.pShooter = java.util.Arrays.copyOf(pShooter, projectileCount);
        copy.px = java.util.Arrays.copyOf(px, projectileCount);
        copy.py = java.util.Arrays.copyOf(py, projectileCount);
        copy.pz = java.util.Arrays.copyOf(pz, projectileCount);
        return copy;
    }
}
