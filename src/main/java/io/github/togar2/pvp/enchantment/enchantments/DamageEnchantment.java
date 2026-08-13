package io.github.togar2.pvp.enchantment.enchantments;

import io.github.togar2.pvp.enchantment.CombatEnchantment;
import io.github.togar2.pvp.feature.config.FeatureConfiguration;
import io.github.togar2.pvp.feature.enchantment.EnchantmentFeature;
import net.minestom.server.entity.EntityType;
import net.minestom.server.entity.EquipmentSlot;
import net.minestom.server.entity.LivingEntity;
import net.minestom.server.item.enchant.Enchantment;
import net.minestom.server.registry.RegistryKey;

/**
 * Vanilla 1.21.11 damage enchantments.
 *
 * <p>Three enchantments fall into this family:</p>
 * <ul>
 *   <li>Sharpness — extra damage to any living target. 0.5*level + 0.5.</li>
 *   <li>Smite — extra damage (2.5*level) to undead mobs.</li>
 *   <li>Bane of Arthropods — extra damage (2.5*level) to arthropod mobs.</li>
 * </ul>
 *
 * <p>Smite and Bane are mutually exclusive in vanilla 1.21.11: only the
 * highest-level applicable bonus applies, not the sum.  Sharpness still
 * stacks with either.  The previous togar2 implementation only registered
 * Sharpness, so Smite and Bane of Arthropods contributed 0 bonus damage,
 * which made e.g. Smite V swords deal the same damage as unenchanted
 * swords against zombies — a vanilla mismatch.</p>
 */
public class DamageEnchantment extends CombatEnchantment {

    public enum Bonus {
        /** Always-on (Sharpness). 0.5*level + 0.5 */
        SHARPNESS,
        /** 2.5*level vs undead mobs. 0 otherwise. */
        SMITE,
        /** 2.5*level vs arthropod mobs. 0 otherwise. */
        BANE_OF_ARTHROPODS
    }

    private final Bonus bonus;

    public DamageEnchantment(RegistryKey<Enchantment> enchantment, EquipmentSlot... slotTypes) {
        this(enchantment, Bonus.SHARPNESS, slotTypes);
    }

    public DamageEnchantment(RegistryKey<Enchantment> enchantment, Bonus bonus, EquipmentSlot... slotTypes) {
        super(enchantment, slotTypes);
        this.bonus = bonus;
    }

    @Override
    public float getAttackDamage(int level, EnchantmentFeature feature, FeatureConfiguration configuration) {
        if (level <= 0) return 0.0F;
        return switch (bonus) {
            case SHARPNESS -> 1.0F + (float) (level - 1) * 0.5F;
            case SMITE -> targetIsUndead(feature) ? 2.5F * level : 0.0F;
            case BANE_OF_ARTHROPODS -> targetIsArthropod(feature) ? 2.5F * level : 0.0F;
        };
    }

    /**
     * 1-2: Smite vs undead. 1.21.11 undead set:
     *   zombie, drowned, husk, zombie_villager variants, skeleton / stray / bogged,
     *   wither_skeleton, wither, phantom, zombified_piglin / piglin (no — piglin은 undead 아님).
     *
     * <p>외부에서 attacker + target 정보를 넘기지 못하므로 feature에 캐시된 현재
     * lastTarget 또는 attacker-context로 판정. EnchantmentFeature 인터페이스는
     * target을 모르므로 기본 false 반환. AttackFeature 호출 직전에
     * {@link io.github.togar2.pvp.utils.CombatTargetCache}에 last victim을
     * 등록해 두고 여기서 읽는다.</p>
     */
    private boolean targetIsUndead(EnchantmentFeature feature) {
        io.github.togar2.pvp.utils.CombatTargetCache cache = io.github.togar2.pvp.utils.CombatTargetCache.peek();
        if (cache == null) return false;
        LivingEntity target = cache.target();
        if (target == null) return false;
        return isUndead(target);
    }

    private boolean targetIsArthropod(EnchantmentFeature feature) {
        io.github.togar2.pvp.utils.CombatTargetCache cache = io.github.togar2.pvp.utils.CombatTargetCache.peek();
        if (cache == null) return false;
        LivingEntity target = cache.target();
        if (target == null) return false;
        return isArthropod(target);
    }

    /**
     * vanilla 1.21.11의 {@code EntityType#isUndead} 정의에 맞춘 판정.
     */
    public static boolean isUndead(LivingEntity entity) {
        var type = entity.getEntityType();
        if (type == null) return false;
        String name = type.key().asString();
        // minecraft: namespace 만 본다. mod는 vanilla 정의 그대로 적용.
        if (!name.startsWith("minecraft:")) return false;
        String n = name.substring("minecraft:".length());
        return n.equals("zombie")
                || n.equals("zombie_villager")
                || n.equals("zombified_piglin")
                || n.equals("drowned")
                || n.equals("husk")
                || n.equals("skeleton")
                || n.equals("stray")
                || n.equals("bogged")
                || n.equals("wither_skeleton")
                || n.equals("wither")
                || n.equals("phantom")
                || n.equals("skeleton_horse")
                || n.equals("zombie_horse");
    }

    /**
     * vanilla 1.21.11의 {@code EntityType#isArthropod} 정의에 맞춘 판정.
     *
     * <p><b>⚠️ ENDERMITE 금지:</b> 엔드마이트는 이 프로젝트에서 의도적으로
     * 제외됨. PvP 서버는 엔더마이트 스폰/관리 로직을 일절 구현하지 않으며,
     * 이 판정에서도 엔드마이트를 arthropod로 취급하지 않음. 역엔지니어링
     * 도중 딸려온 코드로 추정되며, 향후 어떤 형태로도 엔드마이트 지원을
     * 다시 추가하지 말 것 (Bane 인챈트 효율, 테스트, 데이터 파일, 어드밴스먼트
     * 등 모든 경로 포함).</p>
     */
    public static boolean isArthropod(LivingEntity entity) {
        var type = entity.getEntityType();
        if (type == null) return false;
        String name = type.key().asString();
        if (!name.startsWith("minecraft:")) return false;
        String n = name.substring("minecraft:".length());
        return n.equals("spider")
                || n.equals("cave_spider")
                || n.equals("bee")
                || n.equals("silverfish");
    }

    // Bane of Arthropods의 Slowness effect 포뮬러.
    // vanilla 1.21.11 (data/minecraft/enchantment/bane_of_arthropods.json):
    // post_attack apply_mob_effect — amplifier 3 (Slowness IV), duration
    // 1.5s + 0.5s×(level−1) (모든 arthropod 동일). 이전 1.21.0~1.21.3 시대의
    // "spider 20×level / 그 외 80틱" 하드코딩은 데이터 기반으로 대체됐다.
    public static final int BANE_SLOWNESS_AMPLIFIER = 3;
    public static final float BANE_SLOWNESS_BASE_SECONDS = 1.5F;
    public static final float BANE_SLOWNESS_PER_LEVEL_SECONDS = 0.5F;

    public static int baneSlownessDurationTicks(int baneLevel, EntityType targetType) {
        if (baneLevel <= 0) return 0;
        return Math.round((BANE_SLOWNESS_BASE_SECONDS
                + BANE_SLOWNESS_PER_LEVEL_SECONDS * (baneLevel - 1)) * 20.0F);
    }
}
