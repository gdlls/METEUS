package org.qoneq.minestom.combat.vanilla12111;

/**
 * Public, unit-testable copy of the vanilla 1.21.11 combat math.
 *
 * Methods here mirror the {@code private} helpers inside
 * {@link VanillaCombatEngine}; the duplication is deliberate so
 * {@code CombatMathTest} can pin each formula to a specific value
 * without instantiating a Minestom player / item stack.
 *
 * The two copies must stay byte-equivalent — if you change one, mirror
 * the change in the other (or refactor to share the public version).
 */
public final class CombatMath {

    public static final float CRIT_MULTIPLIER = 1.5F;
    public static final float BASE_KNOCKBACK_STRENGTH = 0.4F;
    public static final float SPRINT_KNOCKBACK_BONUS = 0.5F;
    public static final double MAX_KNOCKBACK_RESISTANCE = 1.0D;
    public static final float BREACH_ARMOR_EFFECTIVENESS_PER_LEVEL = 0.15F;
    public static final int EPF_CAP = 20;
    public static final int ARMOR_REDUCTION_CAP = 20;
    public static final int RESISTANCE_REDUCTION_PER_LEVEL = 5;
    public static final int INVULNERABLE_DURATION = 20;
    public static final int HURT_DURATION_TICKS = 10;

    private CombatMath() {}

    public static float getDamageAfterArmorAbsorb(float damage, float armorValue, float armorToughness) {
        return getDamageAfterArmorAbsorb(damage, armorValue, armorToughness, 0.0F);
    }

    /**
     * vanilla 1.21.11 CombatRules.getDamageAfterAbsorb (CombatRules.java:52-67) +
     * EnchantmentHelper.modifyArmorEffectiveness (breach.json: −0.15/레벨):
     *   toughness = 2 + armorToughness/4
     *   realArmor = clamp(totalArmor − damage/toughness, totalArmor×0.2, 20)
     *   armorFraction = realArmor/25
     *   modifiedArmorFraction = clamp(armorFraction + breach(−0.15×level), 0, 1)
     *   result = damage × (1 − modifiedArmorFraction)
     */
    public static float getDamageAfterArmorAbsorb(float damage, float armorValue, float armorToughness, float breachLevel) {
        if (armorValue <= 0.0F) return damage;
        float toughnessReduction = damage / (2.0F + armorToughness / 4.0F);
        float pointsAfterToughness = armorValue - toughnessReduction;
        float effectivePoints = Math.max(armorValue / 5.0F, pointsAfterToughness);
        float cappedPoints = Math.min(ARMOR_REDUCTION_CAP, effectivePoints);
        float armorFraction = cappedPoints / 25.0F;
        float modifiedFraction = Math.max(0.0F, Math.min(1.0F,
                armorFraction - breachLevel * BREACH_ARMOR_EFFECTIVENESS_PER_LEVEL));
        return damage * (1.0F - modifiedFraction);
    }

    public static float getDamageAfterMagicAbsorb(float damage, float epf) {
        if (epf <= 0.0F) return damage;
        float capped = Math.min(EPF_CAP, epf);
        return damage * (1.0F - capped / 25.0F);
    }

    public static float applyResistanceEffectLevel(int amplifier, float damage) {
        if (damage <= 0.0F) return 0.0F;
        int effective = amplifier + 1;
        int reduction = effective * RESISTANCE_REDUCTION_PER_LEVEL;
        int remaining = 25 - reduction;
        if (remaining <= 0) return 0.0F;
        return Math.max(damage * remaining / 25.0F, 0.0F);
    }

    /** Sharpness bonus per level. Vanilla formula: 0.5*L + 0.5 (no level cap). */
    public static float getSharpnessBonus(int level) {
        if (level <= 0) return 0.0F;
        return 0.5F * level + 0.5F;
    }

    /** Smite bonus per level (undead only). 2.5*L. */
    public static float getSmiteBonus(int level) {
        if (level <= 0) return 0.0F;
        return 2.5F * level;
    }

    /** Bane of Arthropods bonus per level. 2.5*L. */
    public static float getBaneOfArthropodsBonus(int level) {
        if (level <= 0) return 0.0F;
        return 2.5F * level;
    }

    /** Sweeping Edge ratio per level. 1.21.11 sweeping_edge.json: level/(level+1). */
    public static float getSweepingDamageRatio(int level) {
        if (level <= 0) return 0.0F;
        return (float) level / (level + 1);
    }

    /** Fire Aspect ticks per level. 80 ticks (4s) per level. */
    public static int getFireAspectTicks(int level) {
        if (level <= 0) return 0;
        return level * 80;
    }

    /** Knockback bonus strength per enchantment level. 1.21.11 knockback.json: 1.0/level. */
    public static float getKnockbackBonus(int level) {
        if (level <= 0) return 0.0F;
        return level;
    }
}
