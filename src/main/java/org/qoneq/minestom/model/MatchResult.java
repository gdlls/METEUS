package org.qoneq.minestom.model;

import net.minestom.server.entity.PlayerSkin;
import net.minestom.server.item.ItemStack;

import java.util.UUID;

/**
 * An immutable snapshot of a finished match (currently duels): both participants' final inventories
 * (what they had left when the match ended) plus the outcome. Built by
 * {@link org.qoneq.minestom.manager.MatchResultManager} and rendered by
 * {@link org.qoneq.minestom.gui.MatchResultGUI}.
 *
 * <p>Each inventory snapshot is a length-{@value #SNAPSHOT_SIZE} array: slots 0–35 are the main
 * inventory (0–8 hotbar, 9–35 storage), 36–39 armour (helmet, chestplate, leggings, boots) and
 * 40 the off hand. {@link ItemStack} is immutable so the arrays are safe to retain.
 *
 * <p>Beyond inventories each side carries its outcome details — final score, ELO delta, total
 * damage dealt over the match and the health it ended on — which the result viewer surfaces in the
 * head hover. {@link #sideOf(UUID)} maps a viewer back to their side so the GUI can show "the
 * opponent" relative to whoever opened it.
 */
public final class MatchResult {
    /** main(36) + armour(4) + offhand(1). */
    public static final int SNAPSHOT_SIZE = 41;

    public static final int SIDE_DRAW = -1;
    public static final int SIDE_P1 = 0;
    public static final int SIDE_P2 = 1;

    private final long timestamp;
    private final String mode;       // localized-ish label, e.g. "듀얼"
    private final String kitName;    // English kit name
    private final boolean ranked;
    private final int winnerSide;    // SIDE_P1 / SIDE_P2 / SIDE_DRAW

    private final UUID p1Uuid;
    private final String p1Name;
    private final PlayerSkin p1Skin;
    private final ItemStack[] p1Inventory;
    private final int p1Score;
    private final int p1EloChange;
    private final double p1Damage;
    private final float p1Health;

    private final UUID p2Uuid;
    private final String p2Name;
    private final PlayerSkin p2Skin;
    private final ItemStack[] p2Inventory;
    private final int p2Score;
    private final int p2EloChange;
    private final double p2Damage;
    private final float p2Health;

    public MatchResult(String mode, String kitName, boolean ranked, int winnerSide,
            UUID p1Uuid, String p1Name, PlayerSkin p1Skin, ItemStack[] p1Inventory,
            int p1Score, int p1EloChange, double p1Damage, float p1Health,
            UUID p2Uuid, String p2Name, PlayerSkin p2Skin, ItemStack[] p2Inventory,
            int p2Score, int p2EloChange, double p2Damage, float p2Health) {
        this.timestamp = System.currentTimeMillis();
        this.mode = mode;
        this.kitName = kitName;
        this.ranked = ranked;
        this.winnerSide = winnerSide;
        this.p1Uuid = p1Uuid;
        this.p1Name = p1Name;
        this.p1Skin = p1Skin;
        this.p1Inventory = p1Inventory;
        this.p1Score = p1Score;
        this.p1EloChange = p1EloChange;
        this.p1Damage = p1Damage;
        this.p1Health = p1Health;
        this.p2Uuid = p2Uuid;
        this.p2Name = p2Name;
        this.p2Skin = p2Skin;
        this.p2Inventory = p2Inventory;
        this.p2Score = p2Score;
        this.p2EloChange = p2EloChange;
        this.p2Damage = p2Damage;
        this.p2Health = p2Health;
    }

    public long getTimestamp() { return timestamp; }
    public String getMode() { return mode; }
    public String getKitName() { return kitName; }
    public boolean isRanked() { return ranked; }
    public int getWinnerSide() { return winnerSide; }
    public boolean isDraw() { return winnerSide == SIDE_DRAW; }

    public String getName(int side) { return side == SIDE_P1 ? p1Name : p2Name; }
    public PlayerSkin getSkin(int side) { return side == SIDE_P1 ? p1Skin : p2Skin; }
    public ItemStack[] getInventory(int side) { return side == SIDE_P1 ? p1Inventory : p2Inventory; }
    public int getScore(int side) { return side == SIDE_P1 ? p1Score : p2Score; }
    public int getEloChange(int side) { return side == SIDE_P1 ? p1EloChange : p2EloChange; }
    public double getDamageDealt(int side) { return side == SIDE_P1 ? p1Damage : p2Damage; }
    public float getHealth(int side) { return side == SIDE_P1 ? p1Health : p2Health; }
    public boolean isWinner(int side) { return winnerSide == side; }

    /** The side {@code uuid} played on, or {@link #SIDE_P1} as a safe fallback if it matches neither. */
    public int sideOf(UUID uuid) {
        if (uuid != null && uuid.equals(p2Uuid)) return SIDE_P2;
        return SIDE_P1;
    }
}
