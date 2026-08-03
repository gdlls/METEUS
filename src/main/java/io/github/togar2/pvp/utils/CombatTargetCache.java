package io.github.togar2.pvp.utils;

import net.minestom.server.entity.LivingEntity;

/**
 * Per-attack victim context shared with {@link io.github.togar2.pvp.enchantment.enchantments.DamageEnchantment}.
 *
 * <p>EnchantmentFeature의 {@code getAttackDamage(ItemStack)}는 target 인자를
 * 받지 않는다. 그래서 Smite / Bane of Arthropods처럼 target 종류에 따라
 * 보너스 데미지가 바뀌는 인챈트는 attack 시점에 victim을 알 수 없다.
 * AttackFeature가 victim을 결정하는 순간 {@link #push(LivingEntity)}로
 * 현재 공격의 victim을 스택에 넣고, {@link #pop()}으로 빠져나온다. 그 사이의
 * 인챈먼트 조회에서 {@link #peek()}로 victim을 읽어 undead / arthropod 여부를
 * 판정한다.</p>
 *
 * <p>스택 기반으로 두어 한 AttackFeature 호출 안에서 nested enchant lookup이
 * 일어나도 항상 가장 최근 victim을 본다. 중첩 attack이 일어날 일은 없으므로
 * 사실상 1-depth만 사용된다.</p>
 */
public final class CombatTargetCache implements AutoCloseable {

    private static final ThreadLocal<CombatTargetCache> CURRENT = new ThreadLocal<>();

    private final LivingEntity target;
    private CombatTargetCache previous;

    private CombatTargetCache(LivingEntity target, CombatTargetCache previous) {
        this.target = target;
        this.previous = previous;
    }

    /**
     * Set the current target. Returns a closeable handle that should be
     * closed in a try-with-resources block. The previous context is
     * automatically restored on close.
     */
    public static CombatTargetCache push(LivingEntity target) {
        CombatTargetCache previous = CURRENT.get();
        CombatTargetCache current = new CombatTargetCache(target, previous);
        CURRENT.set(current);
        return current;
    }

    public static CombatTargetCache peek() {
        return CURRENT.get();
    }

    public LivingEntity target() {
        return target;
    }

    /**
     * Restore the previous context, if any. Idempotent.
     */
    @Override
    public void close() {
        if (CURRENT.get() == this) {
            CURRENT.set(previous);
        }
    }
}
