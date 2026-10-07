package kr.meteus.pvp;

import java.util.List;
import kr.meteus.core.MeteusCore;
import org.bukkit.attribute.Attribute;
import org.bukkit.entity.Player;
import org.bukkit.util.Vector;

/**
 * Combo (McDuels' Combo duel on 1.21.11 combat): no attack cooldown, a short hit invulnerability so
 * hits land in quick succession, and knockback that keeps the opponent in the air. Grim cannot
 * predict that movement, so while a player holds the Combo kit the movement checks that would flag it
 * are off for them; reach and hitbox checks stay on.
 */
final class Combo {
    /** Attack speed with no cooldown (every click is a full-strength hit). */
    static final double ATTACK_SPEED = 1024.0;
    static final double DEFAULT_ATTACK_SPEED = 4.0;
    /** Ticks of invulnerability after a hit (vanilla 20 = 10 effective; 4 = 2, about ten hits a second). */
    static final int NO_DAMAGE_TICKS = 4;
    static final int DEFAULT_NO_DAMAGE_TICKS = 20;
    static final double KNOCKBACK_HORIZONTAL = 0.9;
    static final double KNOCKBACK_VERTICAL = 0.45;
    /** Grim check names (config names) off during Combo. */
    static final List<String> EXEMPT_CHECKS = List.of("Simulation", "Knockback", "GroundSpoof", "NoFall", "Phase");

    private Combo() {
    }

    static void apply(Player player) {
        var speed = player.getAttribute(Attribute.ATTACK_SPEED);
        if (speed != null) speed.setBaseValue(ATTACK_SPEED);
        player.setMaximumNoDamageTicks(NO_DAMAGE_TICKS);
        MeteusCore.get().anticheat().exempt(player, EXEMPT_CHECKS);
    }

    static void reset(Player player) {
        var speed = player.getAttribute(Attribute.ATTACK_SPEED);
        if (speed != null && speed.getBaseValue() != DEFAULT_ATTACK_SPEED) speed.setBaseValue(DEFAULT_ATTACK_SPEED);
        if (player.getMaximumNoDamageTicks() != DEFAULT_NO_DAMAGE_TICKS) player.setMaximumNoDamageTicks(DEFAULT_NO_DAMAGE_TICKS);
        MeteusCore.get().anticheat().restore(player);
    }

    /**
     * The knockback a Combo fighter takes: most of the push, and a lift that leaves them moving up at
     * {@link #KNOCKBACK_VERTICAL} whatever they were doing (the event's vector is added to the current
     * motion, so a falling player gets more).
     */
    static Vector knockback(Vector vanilla, Vector current) {
        return new Vector(vanilla.getX() * KNOCKBACK_HORIZONTAL, KNOCKBACK_VERTICAL - current.getY(), vanilla.getZ() * KNOCKBACK_HORIZONTAL);
    }
}
