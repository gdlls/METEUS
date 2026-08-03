package org.qoneq.minestom.combat.vanilla12111;

import org.junit.jupiter.api.Test;

import static org.junit.jupiter.api.Assertions.*;

/**
 * Unit tests pinning the 1:1 vanilla 1.21.11 math to specific values.
 *
 * Each case here is a numeric reference: the formula in
 * {@link CombatMath} is supposed to produce the same number Mojang's
 * upstream code produces.  We feed in canonical inputs and check the
 * exact output, so any drift in the implementation is caught immediately.
 *
 * Reference inputs are taken from the live 1.21.11 deobfuscated source
 * under {@code eng-audit/vanilla-src-deobf3}.
 */
class CombatMathTest {

    // ----------------------------------------------------------
    //  Armor / toughness formula
    //  formula: capped = min(20, max(armor/5, armor - damage/(2 + toughness/4)))
    //           damage_after = damage * (1 - capped/25)
    // ----------------------------------------------------------

    @Test
    void armor_zero_armor_passes_through_unchanged() {
        // armor = 0 → reduction = 0
        assertEquals(10.0F, CombatMath.getDamageAfterArmorAbsorb(10.0F, 0.0F, 0.0F), 1e-6F);
    }

    @Test
    void armor_ten_no_toughness_reduces_by_five_twenty_fifths() {
        // capped = min(20, max(10/5=2, 10 - 10/(2+0)=5)) = 5
        // out = 10 * (1 - 5/25) = 10 * 0.8 = 8.0
        assertEquals(8.0F, CombatMath.getDamageAfterArmorAbsorb(10.0F, 10.0F, 0.0F), 1e-6F);
    }

    @Test
    void armor_toughness_uses_toughness_for_subtraction_path() {
        // armor=20, toughness=8, damage=10
        // 10/(2 + 8/4) = 10/4 = 2.5
        // pointsAfter = 20 - 2.5 = 17.5
        // max(20/5=4, 17.5) = 17.5
        // capped = min(20, 17.5) = 17.5
        // out = 10 * (1 - 17.5/25) = 10 * 0.3 = 3.0
        assertEquals(3.0F, CombatMath.getDamageAfterArmorAbsorb(10.0F, 20.0F, 8.0F), 1e-4F);
    }

    @Test
    void armor_capped_at_twenty() {
        // armor=40, toughness=0, damage=10
        // pointsAfter = 40 - 5 = 35
        // max(40/5=8, 35) = 35
        // capped = min(20, 35) = 20
        // out = 10 * (1 - 20/25) = 10 * 0.2 = 2.0
        assertEquals(2.0F, CombatMath.getDamageAfterArmorAbsorb(10.0F, 40.0F, 0.0F), 1e-6F);
    }

    // ----------------------------------------------------------
    //  EPF (enchantment protection factor)
    //  formula: damage_after = damage * (1 - min(20, epf)/25)
    // ----------------------------------------------------------

    @Test
    void epf_zero_passes_through() {
        assertEquals(10.0F, CombatMath.getDamageAfterMagicAbsorb(10.0F, 0.0F), 1e-6F);
    }

    @Test
    void epf_ten_gives_forty_percent_reduction() {
        // out = 10 * (1 - 10/25) = 10 * 0.6 = 6.0
        assertEquals(6.0F, CombatMath.getDamageAfterMagicAbsorb(10.0F, 10.0F), 1e-6F);
    }

    @Test
    void epf_twenty_gives_eighty_percent_reduction_max() {
        // 10 * (1 - 20/25) = 10 * 0.2 = 2.0  (vanilla cap)
        assertEquals(2.0F, CombatMath.getDamageAfterMagicAbsorb(10.0F, 20.0F), 1e-6F);
    }

    @Test
    void epf_over_twenty_capped_at_twenty() {
        // 10 * (1 - 20/25) = 2.0  — same as cap
        assertEquals(2.0F, CombatMath.getDamageAfterMagicAbsorb(10.0F, 25.0F), 1e-6F);
    }

    @Test
    void epf_negative_or_nan_treated_as_zero() {
        // Negative EPF is impossible in vanilla; our guard returns damage.
        assertEquals(10.0F, CombatMath.getDamageAfterMagicAbsorb(10.0F, -5.0F), 1e-6F);
    }

    // ----------------------------------------------------------
    //  Critical hit multiplier
    // ----------------------------------------------------------

    @Test
    void crit_multiplier_is_one_point_five() {
        // vanilla: crit damage = base * 1.5
        assertEquals(7.5F, 5.0F * CombatMath.CRIT_MULTIPLIER, 1e-6F);
        assertEquals(1.5F, CombatMath.CRIT_MULTIPLIER, 1e-6F);
    }

    // ----------------------------------------------------------
    //  Knockback
    // ----------------------------------------------------------

    @Test
    void base_knockback_is_zero_point_four() {
        assertEquals(0.4F, CombatMath.BASE_KNOCKBACK_STRENGTH, 1e-6F);
    }

    @Test
    void sprint_knockback_bonus_is_zero_point_five() {
        // vanilla: +0.5 to knockback strength when sprinting during a strong hit
        assertEquals(0.5F, CombatMath.SPRINT_KNOCKBACK_BONUS, 1e-6F);
    }

    // ----------------------------------------------------------
    //  Invulnerable duration
    // ----------------------------------------------------------

    @Test
    void invulnerable_duration_is_twenty_ticks_one_second() {
        // vanilla 1.21.11: 20 ticks = 1 second
        assertEquals(20, CombatMath.INVULNERABLE_DURATION);
    }

    @Test
    void hurt_duration_is_ten_ticks() {
        // vanilla 1.21.11: 10 ticks hurt animation after successful hit
        assertEquals(10, CombatMath.HURT_DURATION_TICKS);
    }

    // ----------------------------------------------------------
    //  EPF / armor caps
    // ----------------------------------------------------------

    @Test
    void epf_cap_is_twenty() {
        assertEquals(20, CombatMath.EPF_CAP);
    }

    @Test
    void armor_reduction_cap_is_twenty() {
        assertEquals(20, CombatMath.ARMOR_REDUCTION_CAP);
    }

    @Test
    void resistance_reduction_per_level_is_five_percent() {
        // vanilla: each amplifier level reduces 5%
        assertEquals(5, CombatMath.RESISTANCE_REDUCTION_PER_LEVEL);
    }

    // ----------------------------------------------------------
    //  Edge: armor with 0 damage input
    // ----------------------------------------------------------

    @Test
    void armor_with_zero_damage_still_zero() {
        // Degenerate case: damage=0 passes through (no harm done)
        assertEquals(0.0F, CombatMath.getDamageAfterArmorAbsorb(0.0F, 20.0F, 8.0F), 1e-6F);
        assertEquals(0.0F, CombatMath.getDamageAfterMagicAbsorb(0.0F, 20.0F), 1e-6F);
    }

    // ----------------------------------------------------------
    //  Cumulative armor + EPF behavior (combined reduction)
    //  This is the actual sequence Vanilla executes in actuallyHurt:
    //    damage = armor_reduce(damage)
    //    damage = resistance_reduce(damage)
    //    damage = epf_reduce(damage)
    // ----------------------------------------------------------

    @Test
    void combined_armor_then_epf_reductions_compose() {
        // input damage = 10
        float afterArmor = CombatMath.getDamageAfterArmorAbsorb(10.0F, 10.0F, 0.0F);
        // afterArmor = 8
        assertEquals(8.0F, afterArmor, 1e-6F);
        float afterEPF = CombatMath.getDamageAfterMagicAbsorb(afterArmor, 5.0F);
        // afterEPF = 8 * (1 - 5/25) = 8 * 0.8 = 6.4
        assertEquals(6.4F, afterEPF, 1e-6F);
    }

    // ----------------------------------------------------------
    //  Breach (breach.json: armor effectiveness −0.15 per level,
    //  clamp(armorFraction − 0.15×level, 0, 1), damage × (1 − fraction))
    // ----------------------------------------------------------

    @Test
    void breach_level_zero_matches_base_formula() {
        // 4-arg overload with breach 0 must equal the 3-arg result.
        assertEquals(CombatMath.getDamageAfterArmorAbsorb(10.0F, 10.0F, 0.0F),
                CombatMath.getDamageAfterArmorAbsorb(10.0F, 10.0F, 0.0F, 0.0F), 1e-6F);
    }

    @Test
    void breach_level_one_reduces_effective_armor_by_fifteen_percent_of_damage() {
        // armor=10, toughness=0, damage=10 → capped=5, fraction=0.2
        // breach 1 → fraction = 0.2 − 0.15 = 0.05 → out = 10 × 0.95 = 9.5
        assertEquals(9.5F, CombatMath.getDamageAfterArmorAbsorb(10.0F, 10.0F, 0.0F, 1.0F), 1e-5F);
    }

    @Test
    void breach_level_two_can_eliminate_low_armor_reduction() {
        // armor=10, toughness=0, damage=10 → fraction 0.2; breach 2 → 0.2−0.3 < 0
        // → clamped to 0 → full damage
        assertEquals(10.0F, CombatMath.getDamageAfterArmorAbsorb(10.0F, 10.0F, 0.0F, 2.0F), 1e-6F);
    }

    @Test
    void breach_never_increases_damage_beyond_input() {
        // fraction clamps at 0 → damage × (1 − 0) = damage
        assertEquals(10.0F, CombatMath.getDamageAfterArmorAbsorb(10.0F, 10.0F, 0.0F, 5.0F), 1e-6F);
        assertEquals(10.0F, CombatMath.getDamageAfterArmorAbsorb(10.0F, 40.0F, 0.0F, 9.0F), 1e-6F);
    }

    @Test
    void breach_reduces_high_armor_by_fifteen_percent_per_level() {
        // armor=40, toughness=0, damage=10 → capped=20, fraction=0.8
        // breach 1 → 0.8 − 0.15 = 0.65 → out = 10 × 0.35 = 3.5
        assertEquals(3.5F, CombatMath.getDamageAfterArmorAbsorb(10.0F, 40.0F, 0.0F, 1.0F), 1e-5F);
        // breach 2 → 0.8 − 0.30 = 0.5 → out = 10 × 0.5 = 5.0
        assertEquals(5.0F, CombatMath.getDamageAfterArmorAbsorb(10.0F, 40.0F, 0.0F, 2.0F), 1e-5F);
    }

    // ----------------------------------------------------------
    //  Sweeping Edge (1.21.11 sweeping_edge.json: level/(level+1))
    // ----------------------------------------------------------

    @Test
    void sweeping_ratio_is_level_over_level_plus_one() {
        assertEquals(0.0F, CombatMath.getSweepingDamageRatio(0), 1e-6F);
        assertEquals(0.5F, CombatMath.getSweepingDamageRatio(1), 1e-6F);
        assertEquals(0.6666667F, CombatMath.getSweepingDamageRatio(2), 1e-5F);
        assertEquals(0.75F, CombatMath.getSweepingDamageRatio(3), 1e-6F);
    }

    // ----------------------------------------------------------
    //  Knockback (1.21.11 knockback.json: add 1.0 per level)
    // ----------------------------------------------------------

    @Test
    void knockback_bonus_is_one_per_level() {
        assertEquals(0.0F, CombatMath.getKnockbackBonus(0), 1e-6F);
        assertEquals(1.0F, CombatMath.getKnockbackBonus(1), 1e-6F);
        assertEquals(2.0F, CombatMath.getKnockbackBonus(2), 1e-6F);
    }
}
