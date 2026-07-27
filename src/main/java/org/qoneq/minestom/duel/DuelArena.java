package org.qoneq.minestom.duel;

import net.minestom.server.coordinate.Pos;
import net.minestom.server.entity.Player;
import net.minestom.server.instance.Instance;
import org.qoneq.minestom.kit.PVPKit;

/**
 * 개별 듀얼 아레나 인스턴스
 * 각 듀얼은 독립된 Minestom Instance에서 진행됨
 */
public class DuelArena {
    private final java.util.concurrent.atomic.AtomicBoolean instanceReleaseClaimed =
            new java.util.concurrent.atomic.AtomicBoolean();

	public boolean claimInstanceRelease() {
        return instanceReleaseClaimed.compareAndSet(false, true);
    }

    private final String arenaId;
    private final Instance instance;

    private final Pos spawn1;
    private final Pos spawn2;

    private Player player1;
    private Player player2;
    private ArenaState state;
    private PVPKit kit;
    private boolean sharedInstance; // true if using shared kit instance
    private boolean ranked = false; // true if this duel affects ELO

    private long startTime;
    private long endTime;
    private java.util.UUID lastDeadPlayerId;
    private boolean deathResolutionScheduled;
    private int player1Score;
    private int player2Score;
    private int winningScore = 1;

    public enum ArenaState {
        WAITING, // 대기 중
        COUNTDOWN, // 카운트다운
        IN_PROGRESS, // 진행 중
        FINISHED // 종료
    }

    public DuelArena(String arenaId, Instance instance, Pos spawn1, Pos spawn2) {
        this.arenaId = arenaId;
        this.instance = instance;
        this.spawn1 = spawn1;
        this.spawn2 = spawn2;
        this.state = ArenaState.WAITING;
    }

    public String getArenaId() {
        return arenaId;
    }

    public Instance getInstance() {
        return instance;
    }

    public Pos getSpawn1() {
        return spawn1;
    }

    public Pos getSpawn2() {
        return spawn2;
    }

    public Player getPlayer1() {
        return player1;
    }

    public void setPlayer1(Player player1) {
        this.player1 = player1;
    }

    public Player getPlayer2() {
        return player2;
    }

    public void setPlayer2(Player player2) {
        this.player2 = player2;
    }

    public ArenaState getState() {
        return state;
    }

    public void setState(ArenaState state) {
        this.state = state;
        if (state == ArenaState.IN_PROGRESS) {
            this.startTime = System.currentTimeMillis();
        } else if (state == ArenaState.FINISHED) {
            this.endTime = System.currentTimeMillis();
        }
    }

    public PVPKit getKit() {
        return kit;
    }

    public void setKit(PVPKit kit) {
        this.kit = kit;
    }

    public boolean isSharedInstance() {
        return sharedInstance;
    }

    public void setSharedInstance(boolean sharedInstance) {
        this.sharedInstance = sharedInstance;
    }

    public long getStartTime() {
        return startTime;
    }

    public long getEndTime() {
        return endTime;
    }

    public long getDuration() {
        if (startTime == 0)
            return 0;
        if (endTime == 0)
            return System.currentTimeMillis() - startTime;
        return endTime - startTime;
    }

    public boolean hasPlayer(Player player) {
        return player.equals(player1) || player.equals(player2);
    }

    public Player getOpponent(Player player) {
        if (player == null) return null;
        if (player.equals(player1))
            return player2;
        if (player.equals(player2))
            return player1;
        return null;
    }

    public boolean isEmpty() {
        return player1 == null && player2 == null;
    }

    public boolean isReady() {
        return player1 != null && player2 != null && kit != null;
    }

    public int getPlayer1Score() {
        return player1Score;
    }

    public int getPlayer2Score() {
        return player2Score;
    }

    public void setScore(int player1Score, int player2Score) {
        this.player1Score = Math.max(0, player1Score);
        this.player2Score = Math.max(0, player2Score);
    }

    public void addScore(Player player) {
        if (player == null) return;
        if (player.equals(player1)) {
            player1Score++;
        } else if (player.equals(player2)) {
            player2Score++;
        }
    }

    public int getWinningScore() {
        return winningScore;
    }

    public void setWinningScore(int winningScore) {
        this.winningScore = Math.max(1, winningScore);
    }

    public boolean isMultiRound() {
        return winningScore > 1;
    }

    public void recordDeath(Player player) {
        if (player != null) {
            lastDeadPlayerId = player.getUuid();
        }
    }

    public Player getLastDeadPlayer() {
        if (lastDeadPlayerId == null) return null;
        if (player1 != null && player1.getUuid().equals(lastDeadPlayerId)) return player1;
        if (player2 != null && player2.getUuid().equals(lastDeadPlayerId)) return player2;
        return null;
    }

    public void clearLastDeadPlayer() {
        lastDeadPlayerId = null;
    }

    public boolean isDeathResolutionScheduled() {
        return deathResolutionScheduled;
    }

    public void setDeathResolutionScheduled(boolean deathResolutionScheduled) {
        this.deathResolutionScheduled = deathResolutionScheduled;
    }

    public boolean isRanked() {
        return ranked;
    }

    public void setRanked(boolean ranked) {
        this.ranked = ranked;
    }
}
