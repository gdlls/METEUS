package org.qoneq.minestom.combat.vanilla12111;

import java.util.List;
import java.util.ArrayList;
import io.github.togar2.pvp.damage.DamageTypeInfo;
import io.github.togar2.pvp.entity.EntityTypeTags;
import io.github.togar2.pvp.entity.projectile.WindChargeProjectile;
import io.github.togar2.pvp.events.PlayerExhaustEvent;
import io.github.togar2.pvp.feature.fall.VanillaFallFeature;
import io.github.togar2.pvp.feature.food.VanillaExhaustionFeature;
import io.github.togar2.pvp.utils.KnownMovement;
import net.kyori.adventure.key.Key;
import net.kyori.adventure.sound.Sound;
import net.minestom.server.MinecraftServer;
import net.minestom.server.component.DataComponents;
import net.minestom.server.coordinate.Point;
import net.minestom.server.coordinate.Pos;
import net.minestom.server.coordinate.Vec;
import net.minestom.server.entity.*;
import net.minestom.server.entity.attribute.Attribute;
import net.minestom.server.entity.damage.Damage;
import net.minestom.server.entity.damage.DamageType;
import net.minestom.server.entity.metadata.other.ArmorStandMeta;
import net.minestom.server.event.Event;
import net.minestom.server.event.EventDispatcher;
import net.minestom.server.event.EventNode;
import net.minestom.server.event.entity.EntityAttackEvent;
import net.minestom.server.event.entity.EntityDamageEvent;
import net.minestom.server.event.entity.EntityDeathEvent;
import net.minestom.server.event.player.PlayerDeathEvent;
import net.minestom.server.item.ItemStack;
import net.minestom.server.item.Material;
import net.minestom.server.item.component.AttackRange;
import net.minestom.server.item.component.EnchantmentList;
import net.minestom.server.item.component.Weapon;
import net.minestom.server.item.enchant.Enchantment;
import net.minestom.server.network.packet.server.play.EntityAnimationPacket;
import net.minestom.server.network.packet.server.play.EntityStatusPacket;
import net.minestom.server.network.packet.server.play.ExplosionPacket;
import net.minestom.server.network.packet.server.play.ParticlePacket;
import net.minestom.server.network.packet.server.play.SoundEffectPacket;
import net.minestom.server.network.packet.server.play.WorldEventPacket;
import net.minestom.server.particle.Particle;
import net.minestom.server.potion.Potion;
import net.minestom.server.potion.PotionEffect;
import net.minestom.server.registry.RegistryKey;
import net.minestom.server.sound.SoundEvent;
import net.minestom.server.tag.Tag;
import net.minestom.server.timer.TaskSchedule;
import net.minestom.server.utils.WeightedList;

import org.qoneq.minestom.util.VanillaExplosionUtils;

import java.util.HashMap;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import java.util.function.BiPredicate;

/**
 * 1:1 reproduction of Minecraft 1.21.11 Player.attack + LivingEntity.hurtServer.
 */
public final class VanillaCombatEngine {

    // ----- Tags -----
    public static final Tag<Long> LAST_ATTACK_TICK = Tag.Long("vanilla_last_attack_tick").defaultValue(0L);
    public static final Tag<Integer> ATTACK_STRENGTH_TICKER = Tag.Integer("vanilla_attack_strength_ticker").defaultValue(0);
    /**
     * vanilla Player.itemSwapTicker (Player.java:275). Increments every tick like
     * attackStrengthTicker and resets together with it when the mainhand item
     * type changes (Player.tick, Player.java:274-283). Drives getItemSwapScale.
     */
    public static final Tag<Integer> ITEM_SWAP_TICKER = Tag.Integer("vanilla_item_swap_ticker").defaultValue(0);
    public static final Tag<UUID> LAST_HURT_MOB = Tag.UUID("vanilla_last_hurt_mob");
    public static final Tag<Long> LAST_HURT_PLAYER_MS = Tag.Long("vanilla_last_hurt_player_ms").defaultValue(0L);
    public static final Tag<Integer> INVULNERABLE_TICKS = Tag.Integer("vanilla_invulnerable_ticks").defaultValue(0);
    public static final Tag<Float> LAST_HURT_AMOUNT = Tag.Float("vanilla_last_hurt_amount").defaultValue(0f);
    public static final Tag<Integer> HURT_TIME = Tag.Integer("vanilla_hurt_time").defaultValue(0);
    public static final Tag<Integer> HURT_DURATION = Tag.Integer("vanilla_hurt_duration").defaultValue(0);
    public static final Tag<Float> ABSORPTION = Tag.Float("vanilla_absorption").defaultValue(0f);

    /**
     * In-memory mirror of vanilla Player.lastItemInMainHand (Player.java:276-283).
     * Only the material matters for the reset decision (vanilla isSameItem = same
     * item type); durability/count changes never reset the attack tickers.
     */
    private record HeldSlotState(byte slot, Material material, float attackDamage, double attackSpeed, float attackKnockback) {}
    private static final Map<UUID, HeldSlotState> LAST_MAINHAND = new ConcurrentHashMap<>();

    // ----- Vanilla constants -----
    public static final float CRIT_MULTIPLIER = 1.5F;
    public static final float BASE_KNOCKBACK_STRENGTH = 0.4F;
    public static final float SPRINT_KNOCKBACK_BONUS = 0.5F;
    public static final double MAX_KNOCKBACK_RESISTANCE = 1.0D;
    public static final int EPF_CAP = 20;
    public static final int ARMOR_REDUCTION_CAP = 20;
    public static final int RESISTANCE_REDUCTION_PER_LEVEL = 5;
    public static final int INVULNERABLE_DURATION = 20;
    public static final int HURT_DURATION_TICKS = 10;
    public static final float SWEEP_BONUS_KNOCKBACK = 0.4F;
    public static final float MACE_SMASH_FALL_THRESHOLD = 1.5F;
    public static final float MACE_SMASH_HEAVY_FALL = 5.0F;
    public static final float MACE_KNOCKBACK_RADIUS = 3.5F;
    public static final float MACE_KNOCKBACK_POWER = 0.7F;
    public static final float WIND_BURST_RADIUS = 3.5F;
    public static final float LUNGE_IMPULSE_PER_LEVEL = 0.458F;
    public static final float LUNGE_EXHAUSTION_PER_LEVEL = 4.0F;
    public static final float LUNGE_FOOD_THRESHOLD = 6.0F;
    public static final float BREACH_ARMOR_EFFECTIVENESS_PER_LEVEL = 0.15F;
    public static final float BANE_SLOWNESS_BASE_SECONDS = 1.5F;
    public static final float BANE_SLOWNESS_PER_LEVEL_SECONDS = 0.5F;
    public static final int BANE_SLOWNESS_AMPLIFIER = 3;
    public static final int MACE_SMASH_LEVEL_EVENT = 2013;
    public static final int THORNS_ARMOR_DURABILITY_COST = 2;

    // ----- Registry caches -----
    private static final Map<String, RegistryKey<DamageType>> DAMAGE_TYPE_KEYS = new HashMap<>();
    private static final Map<String, RegistryKey<Enchantment>> ENCHANT_KEYS = new HashMap<>();
    private static final Map<String, Material> MATERIALS = new HashMap<>();
    private static final Map<String, Particle> PARTICLES = new HashMap<>();
    private static final Map<String, SoundEvent> SOUNDS = new HashMap<>();

    private static final RegistryKey<DamageType> PLAYER_ATTACK_KEY = damageTypeKey("player_attack");
    private static final RegistryKey<DamageType> MACE_SMASH_KEY = damageTypeKey("mace_smash");

    /**
     * Optional sweep-attack filter. When set, doSweepAttack() will skip
     * entities for which this predicate returns false. This allows the
     * server's CombatListener.canCombatEffect() to prevent friendly fire
     * on party members, spectators, and players in different duels.
     */
    private static volatile BiPredicate<Entity, Entity> sweepFilter = null;

    /** Install a sweep-attack authorization filter. */
    public static void setSweepFilter(BiPredicate<Entity, Entity> filter) {
        sweepFilter = filter;
    }

    /**
     * Paper `unsupported-settings.update-equipment-on-player-actions` 메커니즘을
     * 반영한 토글. 기본(true)은 바닐라 1.21.11과 동일하게 동작한다: 아이템 스왑 직후
     * 같은 틱의 공격은 장비 속성 갱신이 지연된 바닐라와 똑같이 직전 무기의 속성을
     * 사용하므로 속성 스왑(격파스왑: 도끼→검 즉시 풀차지 히트, 검→메이스 스매시
     * 보너스, 도끼 스왑 방패 스턴)이 가능하다 (MC-28289).
     * false면 Paper의 수정(플레이어 액션 시 장비/속성 즉시 갱신)을 재현해 스왑 즉시
     * 쿨다운을 리셋하고 항상 현재 속성을 읽어 스왑 트릭을 차단한다.
     */
    private static volatile boolean allowAttributeSwapping = true;

    public static void setAllowAttributeSwapping(boolean allow) {
        allowAttributeSwapping = allow;
    }

    /**
     * Paper `unsupported-settings.skip-vanilla-damage-tick-when-shield-blocked`
     * (MC-268147) 메커니즘. 기본(true)은 방패로 *완전 차단된* 히트가 무적 틱
     * (timeUntilRegen/lastDamageTaken/hurtTime)을 남기지 않게 해, 도끼 방패 스턴
     * (5초 디스에이블) 직후 후속타가 무적/약화되지 않고 매 히트 차단 사운드·넉백·
     * 방패 내구도가 즉시 적용된다 — '도끼 → 방패 스턴 → 연타' 콤보가 깔끔하게 통한다.
     * false면 바닐라 1.21.11과 동일하게 차단 히트도 무적 틱을 소모한다 (차단 히트가
     * 0.5초 간격으로만 온전히 처리되고 후속타가 lastDamageTaken에 묶인다).
     */
    private static volatile boolean skipDamageTickWhenShieldBlocked = true;

    public static void setSkipDamageTickWhenShieldBlocked(boolean skip) {
        skipDamageTickWhenShieldBlocked = skip;
    }

    private VanillaCombatEngine() {}

    //  Registry lookup
    public static RegistryKey<DamageType> damageTypeKey(String name) {
        return DAMAGE_TYPE_KEYS.computeIfAbsent(name, n -> RegistryKey.unsafeOf("minecraft:" + n));
    }
    public static RegistryKey<Enchantment> enchantmentKey(String name) {
        return ENCHANT_KEYS.computeIfAbsent(name, n -> RegistryKey.unsafeOf("minecraft:" + n));
    }
    public static Material material(String name) {
        return MATERIALS.computeIfAbsent(name, n -> Material.fromKey(Key.key("minecraft:" + n)));
    }
    public static Particle particle(String name) {
        return PARTICLES.computeIfAbsent(name, n -> {
            for (Particle p : Particle.values()) {
                if (p.key().asString().equals("minecraft:" + n)) return p;
            }
            return null;
        });
    }
    public static SoundEvent sound(String name) {
        return SOUNDS.computeIfAbsent(name, n -> SoundEvent.fromKey(Key.key("minecraft:" + n)));
    }

    //  Listener wiring
    public static EventNode<Event> buildListener(CombatAuthorization auth) {
        EventNode<Event> node = EventNode.all("vanilla12111-combat");
        node.setPriority(100);
        node.addListener(EntityAttackEvent.class, event -> {
            Entity attacker = event.getEntity();
            Entity target = event.getTarget();
            if (!(attacker instanceof Player player)) return;
            if (!(target instanceof LivingEntity victim)) return;
            if (!auth.canAttack(player, victim)) return;
            // Vanilla 1.21.11 Player.attack — all internal handling done here.
            performAttack(player, victim);
        });
        // ServerGamePacketListenerImpl.handlePlayerAction STAB → PiercingWeapon.attack.
        // The 1.21.11 client sends STAB instead of an attack packet for piercing weapons (spears).
        node.addListener(net.minestom.server.event.player.PlayerStabEvent.class,
                event -> performStab(event.getPlayer(), auth));
        node.addListener(net.minestom.server.event.player.PlayerChangeHeldSlotEvent.class, event -> {
            // Paper update-equipment-on-player-actions=true와 동일: 속성 스왑 차단
            // 모드에서는 핫바 슬롯 변경을 *즉시* 쿨다운에 반영해 같은 틱의
            // 스왑+공격 윈도우를 없앤다. 바닐라(기본 true)는 스왑 직후 같은 틱의
            // 공격이 속성 스왑이므로 리셋하지 않는다 (tick()에서만 리셋).
            if (!allowAttributeSwapping) {
                Player p = event.getPlayer();
                p.setTag(ATTACK_STRENGTH_TICKER, 0);
                p.setTag(ITEM_SWAP_TICKER, 0);
            }
        });
        node.addListener(net.minestom.server.event.player.PlayerTickEvent.class, event -> {
            Player p = event.getPlayer();
            int ticker = p.getTag(ATTACK_STRENGTH_TICKER);
            if (ticker < 100) {
                p.setTag(ATTACK_STRENGTH_TICKER, ticker + 1);
            }
            int swap = p.getTag(ITEM_SWAP_TICKER);
            if (swap < 100) {
                p.setTag(ITEM_SWAP_TICKER, swap + 1);
            }
            UUID id = p.getUuid();
            byte currentSlot = p.getHeldSlot();
            Material main = p.getItemInMainHand().material();
            HeldSlotState last = LAST_MAINHAND.get(id);
            // vanilla Player.tick (Player.java:274-283): attackStrengthTicker/
            // itemSwapTicker는 주로 든 아이템의 *종류*가 바뀔 때만(areItemsEqual)
            // 리셋된다. 슬롯만 바꾸고 같은 아이템이면 리셋되지 않는다 — 이전
            // `last.slot() != currentSlot` 조건은 같은 아이템 슬롯 스왑에도 쿨다운을
            // 리셋해 바닐라와 달랐다. 속성 스왑 차단 모드(false, Paper의
            // update-equipment-on-player-actions=true)에서는 슬롯 변경도 리셋한다.
            boolean swapReset = !allowAttributeSwapping
                    ? (last != null && (last.slot() != currentSlot || main != last.material()))
                    : (last != null && main != last.material());
            if (swapReset) {
                p.setTag(ATTACK_STRENGTH_TICKER, 0);
                p.setTag(ITEM_SWAP_TICKER, 0);
            }
            LAST_MAINHAND.put(id, new HeldSlotState(currentSlot, main, 
                    (float) p.getAttributeValue(Attribute.ATTACK_DAMAGE),
                    p.getAttributeValue(Attribute.ATTACK_SPEED),
                    (float) p.getAttributeValue(Attribute.ATTACK_KNOCKBACK)));
            int inv = p.getTag(INVULNERABLE_TICKS);
            if (inv > 0) {
                p.setTag(INVULNERABLE_TICKS, inv - 1);
            }
            int hurt = p.getTag(HURT_TIME);
            if (hurt > 0) {
                p.setTag(HURT_TIME, hurt - 1);
            }
        });
        node.addListener(net.minestom.server.event.player.PlayerDisconnectEvent.class,
                event -> LAST_MAINHAND.remove(event.getPlayer().getUuid()));
        return node;
    }



    /**
     * Authorization callback for the vanilla 1.21.11 combat pipeline.
     * The default listener uses this to decide whether a player is allowed
     * to attack a given target (lobby, countdown, party, FFA, duel, blocks).
     * Main provides a concrete implementation when wiring the listener.
     */
    public interface CombatAuthorization {
        boolean canAttack(Player attacker, LivingEntity victim);
    }

    /** PiercingWeapon.attack: stab every entity along the attack range ray. */
    public static void performStab(Player attacker, CombatAuthorization auth) {
        if (attacker.getGameMode() == GameMode.SPECTATOR || attacker.getInstance() == null) return;
        ItemStack weapon = attacker.getItemInMainHand();
        var piercing = weapon.get(DataComponents.PIERCING_WEAPON);
        if (piercing == null) return;
        double attackSpeed = attacker.getAttributeValue(Attribute.ATTACK_SPEED);
        Float minimumAttackCharge = weapon.get(DataComponents.MINIMUM_ATTACK_CHARGE);
        if (minimumAttackCharge != null && minimumAttackCharge > 0.0F
                && (attacker.getTag(ATTACK_STRENGTH_TICKER) + 5) / ((float) (20.0D / Math.max(attackSpeed, 0.0001D))) < minimumAttackCharge) {
            return;
        }

        boolean hitAny = false;
        for (LivingEntity target : getStabTargets(attacker, weapon)) {
            if (!auth.canAttack(attacker, target)) continue;
            hitAny |= stabAttack(attacker, target, weapon, attackSpeed, piercing.dealsKnockback(), piercing.dismounts());
        }
        onAttack(attacker);
        lungeForwardMaybe(attacker);
        if (hitAny && piercing.hitSound() != null) playLocalSound(attacker, piercing.hitSound(), 1.0F, 1.0F);
        if (piercing.sound() != null) playLocalSound(attacker, piercing.sound(), 1.0F, 1.0F);
        attacker.swingMainHand();
    }

    /** ProjectileUtil.getHitEntitiesAlong(entity, AttackRange, ...) without block occlusion. */
    private static List<LivingEntity> getStabTargets(Player attacker, ItemStack weapon) {
        boolean creative = attacker.getGameMode() == GameMode.CREATIVE;
        var range = weapon.get(DataComponents.ATTACK_RANGE);
        double minRange = range == null ? 0.0D : (creative ? range.minCreativeReach() : range.minReach());
        double maxRange = range == null
                ? attacker.getAttributeValue(Attribute.ENTITY_INTERACTION_RANGE) + (creative ? 2.0D : 0.0D)
                : (creative ? range.maxCreativeReach() : range.maxReach());
        double margin = range == null ? 0.3D : range.hitboxMargin();

        Pos pos = attacker.getPosition();
        Vec eye = pos.asVec().add(0, attacker.getEyeHeight(), 0);
        Vec look = pos.direction();
        double forward = Math.max(0.0D, KnownMovement.value(attacker).dot(look));
        Vec start = eye.add(look.mul(minRange));
        Vec end = eye.add(look.mul(maxRange + forward));

        List<LivingEntity> hits = new ArrayList<>();
        for (Entity entity : attacker.getInstance().getNearbyEntities(eye, maxRange + forward + margin + 3.0D)) {
            if (!(entity instanceof LivingEntity living) || entity == attacker) continue;
            if (living.isDead() || living.isRemoved() || living.isInvulnerable()) continue;
            if (entity instanceof Player p && p.getGameMode() == GameMode.SPECTATOR) continue;
            if (entity.getEntityType() == EntityType.ARMOR_STAND
                    && ((ArmorStandMeta) entity.getEntityMeta()).isMarker()) continue;
            if (segmentIntersectsBox(start, end, entity, margin)) hits.add(living);
        }
        return hits;
    }

    static boolean segmentIntersectsBox(Vec start, Vec end, Entity entity, double margin) {
        var bb = entity.getBoundingBox();
        Pos p = entity.getPosition();
        double[] min = {p.x() + bb.minX() - margin, p.y() + bb.minY() - margin, p.z() + bb.minZ() - margin};
        double[] max = {p.x() + bb.maxX() + margin, p.y() + bb.maxY() + margin, p.z() + bb.maxZ() + margin};
        double[] o = {start.x(), start.y(), start.z()};
        double[] d = {end.x() - start.x(), end.y() - start.y(), end.z() - start.z()};
        double tMin = 0.0D, tMax = 1.0D;
        for (int i = 0; i < 3; i++) {
            if (Math.abs(d[i]) < 1.0E-9D) {
                if (o[i] < min[i] || o[i] > max[i]) return false;
            } else {
                double t1 = (min[i] - o[i]) / d[i];
                double t2 = (max[i] - o[i]) / d[i];
                tMin = Math.max(tMin, Math.min(t1, t2));
                tMax = Math.min(tMax, Math.max(t1, t2));
                if (tMin > tMax) return false;
            }
        }
        return true;
    }

    /** Player.stabAttack (dealsDamage = true). */
    private static boolean stabAttack(Player attacker, LivingEntity target, ItemStack weapon, double attackSpeed,
                                      boolean dealsKnockback, boolean dismounts) {
        if (!canAttack(attacker, target)) return false;
        float baseDamage = (float) attacker.getAttributeValue(Attribute.ATTACK_DAMAGE);
        Damage damageSource = new Damage(PLAYER_ATTACK_KEY, attacker, attacker, attacker.getPosition(), 0.0F);
        float magicBoost = getWeaponDamageBonus(weapon, target);
        if (!attacker.isUsingItem() || attacker.getItemUseHand() != PlayerHand.MAIN) {
            float charge = getAttackStrengthScale(attacker, 0.5F, attackSpeed);
            magicBoost *= charge;
            baseDamage *= 0.2F + charge * charge * 0.8F;
        }
        if (dealsKnockback && deflectProjectile(attacker, target)) return true;

        float healthBefore = target.getHealth();
        Vec velocityBefore = target.getVelocity();
        boolean damaged = applyDamage(target, damageSource, baseDamage + magicBoost, weapon);
        if (dealsKnockback) {
            causeExtraKnockback(attacker, target,
                    0.4F + ((float) attacker.getAttributeValue(Attribute.ATTACK_KNOCKBACK) + getKnockbackEnchantBonus(weapon)) / 2.0F,
                    velocityBefore);
        }
        boolean dismounted = false;
        if (dismounts && target.getVehicle() != null) {
            dismounted = true;
            target.getVehicle().removePassenger(target);
        }
        if (!damaged && !dealsKnockback && !dismounted) return false;

        attackVisualEffects(attacker, target, false, false, true, true, magicBoost);
        setLastHurtMob(attacker, target);
        itemAttackInteraction(attacker, target, weapon, damageSource);
        damageStatsAndHearts(attacker, target, healthBefore);
        causeFoodExhaustion(attacker, 0.1F);
        if (damaged && target instanceof Player victimPlayer) {
            org.qoneq.minestom.listener.CombatListener.markLastAttacker(victimPlayer.getUuid(), attacker.getUuid());
        }
        return true;
    }

    //  Player.attack 1:1 (Player.java:967-1021)
    public static boolean performAttack(Player attacker, Entity target) {
        if (!canAttack(attacker, target)) return false;
        if (!isWithinMeleeAttackRange(attacker, target)) return false;
        ItemStack weapon = attacker.getItemInMainHand();
        // vanilla 1.21.11: ServerGamePacketListenerImpl.onAttack →
        // Player.cannotAttackWithItem(heldItem, 5) (Player.java:1837-1841).
        // minimum_attack_charge(메이스 1.0) 미달이면 attack() 자체가 호출되지 않고
        // 공격이 무시됨 (attackStrengthTicker 리셋도 없음).
        float baseDamage = (float) attacker.getAttributeValue(Attribute.ATTACK_DAMAGE);
        double attackSpeed = attacker.getAttributeValue(Attribute.ATTACK_SPEED);

        // 바닐라 1.21.11의 장비 속성 지연 갱신을 재현: 같은 틱에 아이템을 바꾸고
        // 공격하면 Minestom의 getAttributeValue는 이미 새 아이템 기준이지만 바닐라는
        // 아직 직전 아이템의 속성으로 피해를 계산한다 (MC-28289, 속성 스왑/격파스왑).
        // allowAttributeSwapping=false면 항상 현재(라이브) 속성을 읽는다 (Paper의
        // update-equipment-on-player-actions=true와 동일).
        HeldSlotState last = LAST_MAINHAND.get(attacker.getUuid());
        if (allowAttributeSwapping && last != null
                && attacker.getItemInMainHand().material() != last.material()) {
            baseDamage = last.attackDamage();
            attackSpeed = last.attackSpeed();
        }

        Float minimumAttackCharge = weapon.get(DataComponents.MINIMUM_ATTACK_CHARGE);
        if (minimumAttackCharge != null && minimumAttackCharge > 0.0F
                && (attacker.getTag(ATTACK_STRENGTH_TICKER) + 5) / ((float) (20.0D / Math.max(attackSpeed, 0.0001D))) < minimumAttackCharge) {
            return false;
        }
        // Player.createAttackSource:1027-1029 → Item.getDamageSource →
        // MaceItem.getItemDamageSource:156-159: canSmashAttack(공중 낙하 1.5+,
        // elytra 아님)인 메이스는 mace_smash 데미지 유형을 만든다.
        boolean smash = isMace(weapon) && canSmashAttack(attacker);
        Damage damageSource = new Damage(smash ? MACE_SMASH_KEY : PLAYER_ATTACK_KEY,
                attacker, attacker, attacker.getPosition(), 0.0F);

        // Player.attack:972-974 — magicBoost는 ServerPlayer.getEnchantedDamage
        // (ServerPlayer.java:2195-2196) = EnchantmentHelper.modifyDamage(무기,...)가
        // baseDamage에 더한 인챈트 보너스에만 비례한다.
        float charge = getAttackStrengthScale(attacker, 0.5F, attackSpeed);
        float enchantedBonus = getWeaponDamageBonus(weapon, target instanceof LivingEntity le ? le : null);
        float magicBoost = charge * enchantedBonus;
        // Player.baseDamageScaleFactor:1201-1204 = 0.2 + scale² × 0.8.
        baseDamage *= 0.2F + charge * charge * 0.8F;

        // Player.onAttack:1856-1860: resetOnlyAttackStrengthTicker (itemSwapTicker 유지).
        onAttack(attacker);

        // Player.attack:976 — deflectProjectile (Player.java:1035-1041):
        // REDIRECTABLE_PROJECTILE (wind charge 등)을 성공적으로 튕겨내면
        // PLAYER_ATTACK_NODAMAGE 사운드 후 공격 전체 생략.
        if (deflectProjectile(attacker, target)) return false;
        if (baseDamage <= 0.0F && magicBoost <= 0.0F) return false;

        // Player.attack:978-986
        boolean strongHit = charge > 0.9F;
        boolean knockbackAttack = attacker.isSprinting() && strongHit;
        if (knockbackAttack) {
            playLocalSound(attacker, sound("entity.player.attack.knockback"), 1.0F, 1.0F);
        }
        // Player.attack:987 — Item.getAttackDamageBonus. 1.21.11에서 일반 무기는
        // 전부 0이지만 메이스는 낙하 거리 기반 보너스 (MaceItem.java:92-116).
        baseDamage += getMaceFallDamageBonus(weapon, attacker);
        // Player.attack:988-991 — canCriticalAttack (Player.java:1046-1055).
        boolean crit = strongHit && canCriticalAttack(attacker, target instanceof LivingEntity le ? le : null);
        if (crit) baseDamage *= CRIT_MULTIPLIER;
        float totalDamage = baseDamage + magicBoost;
        // Player.attack:994 — isSweepAttack(full, crit, knockbackAttack).
        boolean sweep = isSweepAttack(attacker, strongHit, crit, knockbackAttack);
        float victimHealthBefore = target instanceof LivingEntity le ? le.getHealth() : 0.0F;
        Vec victimVelocityBefore = target.getVelocity();

        // Player.attack:1001 — hurtServer에 무기(breach용)를 함께 전달한다.
        boolean damaged = applyDamage(target, damageSource, totalDamage, weapon);

        if (damaged) {
            // Player.attack:1003 — getKnockback (LivingEntity.java:1515-1520)
            // = (ATTACK_KNOCKBACK attr + modifyKnockback 인챈트) / 2.0 + 스프린트 0.5.
            float kbStrength = ((float) attacker.getAttributeValue(Attribute.ATTACK_KNOCKBACK)
                    + getKnockbackEnchantBonus(weapon)) / 2.0F;
            if (allowAttributeSwapping && last != null
                    && attacker.getItemInMainHand().material() != last.material()) {
                kbStrength = (last.attackKnockback() + getKnockbackEnchantBonus(weapon)) / 2.0F;
            }
            kbStrength += (knockbackAttack ? SPRINT_KNOCKBACK_BONUS : 0.0F);
            causeExtraKnockback(attacker, target, kbStrength, victimVelocityBefore);
            if (sweep) doSweepAttack(attacker, target, baseDamage, damageSource, charge);
            attackVisualEffects(attacker, target, crit, sweep, strongHit, magicBoost);
            setLastHurtMob(attacker, target);
            itemAttackInteraction(attacker, target, weapon, damageSource);
            damageStatsAndHearts(attacker, target, victimHealthBefore);
            // Player.attack:1012 — 공격자 causeFoodExhaustion(0.1F).
            causeFoodExhaustion(attacker, 0.1F);
            // Bridge to the project's combat bookkeeping so DeathMessageListener
            // and MatchResultManager see who landed the hit.  We pass through
            // the existing CombatListener static hooks rather than duplicate
            // the map.
            if (target instanceof Player victimPlayer) {
                org.qoneq.minestom.listener.CombatListener.markLastAttacker(
                        victimPlayer.getUuid(), attacker.getUuid());
            }
        } else {
            playLocalSound(attacker, sound("entity.player.attack.nodamage"), 1.0F, 1.0F);
        }
        // Player.attack:1018 — lungeForwardMaybe (Player.java:1603-1611):
        // 배고픔 > 6 또는 mayfly일 때만 doLungeEffects (lunge 인챈트).
        lungeForwardMaybe(attacker);
        return damaged;
    }

    /**
     * Player.deflectProjectile (Player.java:1035-1041): REDIRECTABLE_PROJECTILE
     * 태그(1.21.11: wind_charge, breeze_wind_charge, fireball)인 투사체를 치면
     * ProjectileDeflection.AIM_DEFLECT로 반사하고 PLAYER_ATTACK_NODAMAGE 사운드.
     * togar2 WindChargeProjectile.deflect가 같은 물리(시선 방향 20 u/s)를 구현한다.
     */
    private static boolean deflectProjectile(Player attacker, Entity target) {
        if (!EntityTypeTags.isRedirectableProjectile(target)) return false;
        if (!(target instanceof WindChargeProjectile windCharge)) return false;
        if (!windCharge.deflect(attacker)) return false;
        playLocalSound(attacker, sound("entity.player.attack.nodamage"), 1.0F, 1.0F);
        return true;
    }

    /**
     * MaceItem.canSmashAttack (MaceItem.java:152-154): fallDistance > 1.5 &&
     * !isFallFlying. fallDistance는 togar2 VanillaFallFeature가 같은 tag key로
     * 갱신한다 (canCriticalAttack과 동일한 소스).
     */
    private static boolean canSmashAttack(Player attacker) {
        Double fallDistance = attacker.getTag(VanillaFallFeature.FALL_DISTANCE);
        if (fallDistance == null || fallDistance <= MACE_SMASH_FALL_THRESHOLD) return false;
        return !isFallFlying(attacker);
    }

    private static double getFallDistance(Player player) {
        Double fallDistance = player.getTag(VanillaFallFeature.FALL_DISTANCE);
        return fallDistance != null ? fallDistance : 0.0D;
    }

    /**
     * MaceItem.getAttackDamageBonus (MaceItem.java:92-116):
     *   fall ≤ 3   → 4×fall
     *   fall ≤ 8   → 12 + 2×(fall−3)
     *   fall > 8   → 22 + fall − 8
     * 그리고 density.json 의 smash_damage_per_fallen_block (0.5×레벨/블록) 보너스를
     * 낙하 거리에 곱해 추가한다 — MaceItem: baseDamage + f×fallDistance + getSmashDamage(fall).
     * 이전에는 density 보너스가 빠져 Density 5 메이스 스매시가 바닐라보다 약했다.
     */
    private static float getMaceFallDamageBonus(ItemStack weapon, Player attacker) {
        if (!isMace(weapon)) return 0.0F;
        if (!canSmashAttack(attacker)) return 0.0F;
        double fall = getFallDistance(attacker);
        double damage;
        if (fall <= 3.0D) {
            damage = 4.0D * fall;
        } else if (fall <= 8.0D) {
            damage = 12.0D + 2.0D * (fall - 3.0D);
        } else {
            damage = 22.0D + fall - 8.0D;
        }
        int density = getEnchantmentLevel(weapon, "minecraft:density");
        if (density > 0) {
            damage += 0.5D * density * fall;
        }
        return (float) damage;
    }

    //  LivingEntity.hurtServer 1:1
    public static boolean applyDamage(Entity target, Damage source, float amount, ItemStack weapon) {
        if (!(target instanceof LivingEntity victim)) return false;
        if (victim.isInvulnerable() || victim.getHealth() <= 0.0F) return false;
        if (isFire(source) && victim.hasEffect(PotionEffect.FIRE_RESISTANCE)) return false;
        if (amount < 0.0F) amount = 0.0F;

        float blocked = 0.0F;
        boolean shieldBlocked = false;
        if (amount > 0.0F) {
            blocked = applyItemBlocking(victim, source, amount);
            amount -= blocked;
            shieldBlocked = blocked > 0.0F;
        }
        // vanilla 1.21.11 (LivingEntity.hurtServer:1186-1193): DAMAGES_HELMET 유형이면
        // 헬멧 내구도 감소(max(1, 데미지/4)) 후 데미지 ×0.75.
        // hurtHelmet은 ×0.75 적용 전 데미지로 호출됨.
        if (isHelmetDamage(source) && !victim.getEquipment(EquipmentSlot.HELMET).isAir()) {
            damageArmorSlot(victim, source, EquipmentSlot.HELMET, Math.max(1, (int) (amount / 4.0F)));
            amount *= 0.75F;
        }
        if (Float.isNaN(amount) || Float.isInfinite(amount)) amount = Float.MAX_VALUE;
        // vanilla 1.21.11 (LivingEntity.hurtServer:1263): success = !blocked || damage > 0.
        // 방패로 완전히 막은 히트는 applyDamage가 false를 반환해 공격자의 스윕/사운드/
        // 아이템 효과(fire aspect, 내구도, thorns)가 전부 생략된다.
        boolean fullyBlocked = shieldBlocked && amount <= 0.0F;

        // Paper `unsupported-settings.skip-vanilla-damage-tick-when-shield-blocked`
        // (MC-268147 fix): 방패로 완전 차단된 히트가 데미지 틱(무적 타이머
        // timeUntilRegen/lastDamageTaken, hurtTime)을 남기지 않게 스킵한다.
        // 바닐라는 차단 히트에도 무적 틱을 설정해, 도끼 방패 스턴(5초 디스에이블)
        // 직후 0.5초간 후속타가 무적/약화되고 차단 히트 자체가 0.5초 간격으로만
        // 온전히 처리돼 '도끼 → 방패 스턴 → 연타' 콤보가 깔끔하게 안 통한다.
        // 켜면 차단 히트가 무적을 남기지 않아 매 히트 방패 내구도/차단 사운드/넉백이
        // 즉시 적용된다 (Paper 문서: 'rapid damage on shields').
        boolean skipDamageTick = fullyBlocked && skipDamageTickWhenShieldBlocked;

        int invuln = victim.getTag(INVULNERABLE_TICKS);
        float lastHurt = victim.getTag(LAST_HURT_AMOUNT);
        boolean firstHit = true;
        if (!skipDamageTick && invuln > 10 && !isBypassesCooldown(source)) {
            if (amount <= lastHurt) return false;
            applyActualHurt(victim, source, amount - lastHurt, weapon);
            victim.setTag(LAST_HURT_AMOUNT, amount);
            firstHit = false;
        } else if (!skipDamageTick) {
            victim.setTag(LAST_HURT_AMOUNT, amount);
            // vanilla 1.21.11 (LivingEntity.hurtServer:1210-1216): timeUntilRegen =
            // 20 은 방패로 완전 차단된 히트에도 무조건 설정된다 — 차단된 히트가
            // 무적 타이머를 소모해, 10틱 안의 후속 히트는 lastDamageTaken(0)만큼만
            // 깎인다. 이전에는 fullyBlocked 시 타이머를 안 건드려 차단 직후 히트가
            // 바닐라보다 자주/강하게 들어갔다.
            victim.setTag(INVULNERABLE_TICKS, INVULNERABLE_DURATION);
            victim.setTag(HURT_DURATION, HURT_DURATION_TICKS);
            victim.setTag(HURT_TIME, HURT_DURATION_TICKS);
            applyActualHurt(victim, source, amount, weapon);
        } else {
            // MC-268147 fix: 완전 차단 히트는 무적/lastHurt/hurtTime 상태를 남기지
            // 않는다. firstHit은 유지되므로 아래 차단 사운드/넉백은 정상 재생된다
            // (Paper는 이 시점에 return해서 차단 사운드가 안 나오는 부작용이 있지만,
            // 여기서는 사운드를 살려 깔끔한 차단 피드백을 유지한다).
        }

        if (firstHit) {
            // vanilla 1.21.11 (LivingEntity.hurtServer:1218-1224): tookFullDamage &&
            // blocked && blocksAttacks != null → item.shield.block 사운드 (볼륨 1.0,
            // 피치 0.8 + rand×0.4)가 방어자 위치에서 재생됨.
            if (shieldBlocked) {
                playLocalSound(victim, sound("item.shield.block"), 1.0F, 0.8F + (float) Math.random() * 0.4F);
            }
            if (!isNoImpact(source) && (!shieldBlocked || amount > 0.0F)) sendHurtAnimation(victim);
            // vanilla 1.21.11 (LivingEntity.hurtServer:1235-1246): 방패로 완전 차단된
            // 히트라도 no_knockback 태그가 아니면 0.4 넉백이 적용된다 (차단 여부 무관).
            // 이전에는 fullyBlocked 시 넉백을 생략해 방패 막기가 바닐라보다 안 밀렸다.
            if (!isNoKnockback(source)) {
                double dx = 0.0, dz = 0.0;
                Pos src = source.getSource() != null ? source.getSource().getPosition()
                        : (source.getSourcePosition() != null ? new Pos(source.getSourcePosition().x(),
                                source.getSourcePosition().y(), source.getSourcePosition().z()) : null);
                if (src != null) {
                    dx = src.x() - victim.getPosition().x();
                    dz = src.z() - victim.getPosition().z();
                }
                applyKnockbackInternal(victim, BASE_KNOCKBACK_STRENGTH, dx, dz);
            }
        }

        if (victim.getHealth() <= 0.0F) {
            if (!checkTotemDeathProtection(victim, source)) {
                if (firstHit) playDeathSound(victim, source);
                die(victim, source);
            }
        } else if (firstHit) {
            playHurtSound(victim, source);
        }
        return !fullyBlocked;
    }

    //  Math helpers
    public static float getAttackStrengthScale(Player player, float adjustTicks) {
        return getAttackStrengthScale(player, adjustTicks, player.getAttributeValue(Attribute.ATTACK_SPEED));
    }

    public static float getAttackStrengthScale(Player player, float adjustTicks, double attackSpeed) {
        int ticker = player.getTag(ATTACK_STRENGTH_TICKER);
        float delay = (float) (20.0D / Math.max(attackSpeed, 0.0001D));
        return Math.clamp((ticker + adjustTicks) / delay, 0.0F, 1.0F);
    }

    public static float getCurrentItemAttackStrengthDelay(Player player) {
        double attackSpeed = player.getAttributeValue(Attribute.ATTACK_SPEED);
        if (attackSpeed <= 0.0D) attackSpeed = 0.0001D;
        return (float) (20.0D / attackSpeed);
    }

    public static boolean canCriticalAttack(Player attacker, LivingEntity target) {
        if (target == null) return false;
        // vanilla 1.21.11 (Player.canCriticalAttack, Player.java:1046-1055):
        //   fallDistance > 0 && !onGround && !onClimbable && !inWater
        //   && !isMobilityRestricted(실명) && !isPassenger && LivingEntity && !isSprinting
        // fallDistance는 togar2 VanillaFallFeature가 같은 tag key("fallDistance")로
        // 갱신하므로 크리티컬 판정에서 재사용한다. (이전 velY<0 판정은 정점 직후
        // fallDistance가 쌓이기 전에도 크리를 허용해 바닐라보다 1~2틱 빨랐음)
        // Tag.Double()과 VanillaFallFeature의 Tag.Transient()는 index(키 기반)는
        // 같지만 readComparator(함수 동일성) 비교가 달라 동일 Tag로 취급되지 않을
        // 수 있으므로 반드시 공유 인스턴스를 사용한다.
        Double fallDistance = attacker.getTag(VanillaFallFeature.FALL_DISTANCE);
        if (fallDistance == null || fallDistance <= 0.0D) return false;
        if (attacker.isOnGround()) return false;
        if (attacker.isSprinting()) return false;
        if (attacker.getVehicle() != null) return false;
        if (isOnClimbable(attacker)) return false;
        if (isInWater(attacker)) return false;
        if (attacker.hasEffect(PotionEffect.BLINDNESS)) return false;
        return true;
    }

    public static boolean isSweepAttack(Player attacker, boolean strongHit, boolean critical, boolean sprintBonus) {
        // vanilla 1.21.11 (Player.isSweepAttack, Player.java:1057-1066):
        //   full && !crit && !knockback && onGround && 수평이동속도 < speed×2.5 && 검.
        // getKnownMovement() = last client-reported per-tick movement delta.
        if (!strongHit || critical || sprintBonus) return false;
        if (!attacker.isOnGround()) return false;
        double speed = attacker.getAttributeValue(Attribute.MOVEMENT_SPEED);
        Vec known = KnownMovement.value(attacker);
        double horizSq = known.x() * known.x() + known.z() * known.z();
        double maxAllowed = (speed * 2.5D) * (speed * 2.5D);
        if (horizSq >= maxAllowed) return false;
        return isSword(attacker.getItemInMainHand());
    }

    public static boolean isSword(ItemStack stack) {
        if (stack.isAir()) return false;
        var m = stack.material();
        if (m == null) return false;
        return m.equals(material("wooden_sword"))
                || m.equals(material("stone_sword"))
                || m.equals(material("iron_sword"))
                || m.equals(material("golden_sword"))
                || m.equals(material("diamond_sword"))
                || m.equals(material("netherite_sword"));
    }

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

    public static float applyResistanceEffect(LivingEntity victim, float damage) {
        if (damage <= 0.0F) return 0.0F;
        var timed = victim.getEffect(PotionEffect.RESISTANCE);
        if (timed == null) return damage;
        int amplifier = timed.potion().amplifier() + 1;
        int reduction = amplifier * RESISTANCE_REDUCTION_PER_LEVEL;
        int remaining = 25 - reduction;
        if (remaining <= 0) return 0.0F;
        return Math.max(damage * remaining / 25.0F, 0.0F);
    }

    public static float getArmorValue(LivingEntity entity) {
        return (float) entity.getAttributeValue(Attribute.ARMOR);
    }

    public static float getArmorToughness(LivingEntity entity) {
        return (float) entity.getAttributeValue(Attribute.ARMOR_TOUGHNESS);
    }

    public static float getEnchantmentProtectionFactor(LivingEntity entity, Damage source) {
        float total = 0.0F;
        // 바닐라 1.21.11 damage-type 태그 기준으로 보호 인챈트 EPF를 산출한다.
        // (이전 구현의 키 문자열 contains 검사는 bad_respawn_point/fireworks 같은
        // is_explosion 소스를 놓치고, feather_falling(낙하 EPF 3×레벨)을 아예 포함하지
        // 않았다.)
        DamageTypeInfo info = DamageTypeInfo.of(source.getType());
        // vanilla 1.21.11: 모든 damage_protection 인챈트(protection/fire/blast/
        // projectile/feather_falling)는 requirements에 !bypasses_invulnerability를
        // 요구한다 — out_of_world(보이드)/generic_kill은 어떤 보호 인챈트로도
        // 줄어들지 않는다. 이전 구현은 protection을 무조건 더해 보이드 피해가
        // 줄어들었다.
        if (DamageTypeInfo.bypassesInvulnerability(source.getType())) return 0.0F;
        boolean isFire = info.fire();
        boolean isProjectile = info.projectile();
        boolean isExplosion = info.explosive();
        boolean isFall = info.fall();
        
        for (EquipmentSlot slot : EquipmentSlot.armors()) {
            ItemStack armor = entity.getEquipment(slot);
            if (armor.isAir()) continue;
            EnchantmentList ench = armor.get(DataComponents.ENCHANTMENTS);
            if (ench == null) continue;
            total += ench.level(enchantmentKey("protection"));
            if (isFire) total += 2.0F * ench.level(enchantmentKey("fire_protection"));
            if (isExplosion) total += 2.0F * ench.level(enchantmentKey("blast_protection"));
            if (isProjectile) total += 2.0F * ench.level(enchantmentKey("projectile_protection"));
            if (isFall) total += 3.0F * ench.level(enchantmentKey("feather_falling"));
        }
        return total;
    }

    /**
     * EnchantmentHelper.doPostAttackEffectsWithItemSource (EnchantmentHelper.java:225-260)
     * 의 피해자 장비 부분. thorns.json (1.21.11): post_attack affected=attacker
     * enchanted=victim, random_chance base 0.15 + per_level_above_first 0.15 —
     * 갑옷 조각마다 개별 롤, damage_entity min 1.0 max 5.0 (1.0 + rand×4, thorns 데미지
     * 유형, 출처=착용자), change_item_damage 2 (unbreaking 미적용, EQUIPPABLE 무관).
     * 바닐라는 근접 히트(itemAttackInteraction)와 스윕에서만 발동한다 — 데미지를 받는
     * 모든 경로에서 발동하던 이전 applyThorns와 달리 전용 호출부에서만 실행된다.
     */
    private static void applyVictimPostAttackEffects(LivingEntity victim, LivingEntity attacker) {
        for (EquipmentSlot slot : EquipmentSlot.armors()) {
            ItemStack armor = victim.getEquipment(slot);
            if (armor.isAir()) continue;
            int thornsLevel = getEnchantmentLevel(armor, "minecraft:thorns");
            if (thornsLevel <= 0) continue;
            if (Math.random() >= thornsLevel * 0.15) continue;
            changeItemDamage(victim, slot, armor, THORNS_ARMOR_DURABILITY_COST);
            float thornsDamage = 1.0F + (float) Math.random() * 4.0F;
            applyDamage(attacker, new Damage(net.minestom.server.entity.damage.DamageType.THORNS,
                    victim, victim, null, thornsDamage), thornsDamage, ItemStack.AIR);
        }
    }

    public static float getWeaponDamageBonus(ItemStack weapon, LivingEntity target) {
        if (weapon.isAir() || !weapon.has(DataComponents.ENCHANTMENTS)) return 0.0F;
        EnchantmentList ench = weapon.get(DataComponents.ENCHANTMENTS);
        float bonus = 0.0F;
        int sharpness = ench.level(enchantmentKey("sharpness"));
        if (sharpness > 0) bonus += 0.5F * sharpness + 0.5F;
        if (isUndead(target)) {
            int smite = ench.level(enchantmentKey("smite"));
            if (smite > 0) bonus += smite * 2.5F;
        }
        if (isArthropod(target)) {
            int bane = ench.level(enchantmentKey("bane_of_arthropods"));
            if (bane > 0) bonus += bane * 2.5F;
        }
        return bonus;
    }

    public static int getFireAspectTicks(ItemStack weapon) {
        if (weapon.isAir() || !weapon.has(DataComponents.ENCHANTMENTS)) return 0;
        int level = weapon.get(DataComponents.ENCHANTMENTS).level(enchantmentKey("fire_aspect"));
        if (level <= 0) return 0;
        return level * 80;
    }

    public static float getSweepingDamageRatio(ItemStack weapon) {
        if (weapon.isAir() || !weapon.has(DataComponents.ENCHANTMENTS)) return 0.0F;
        int level = weapon.get(DataComponents.ENCHANTMENTS).level(enchantmentKey("sweeping_edge"));
        // sweeping_edge.json: sweeping_damage_ratio = level/(level+1) (1/2, 2/3, 3/4)
        if (level <= 0) return 0.0F;
        return (float) level / (level + 1);
    }

    /**
     * EnchantmentHelper.modifyKnockback (knockback.json: add 1.0 + 1.0/레벨 → level).
     * 1.21.11에서 knockback 인챈트는 레벨당 1.0 (이전 0.5 아님).
     */
    public static float getKnockbackEnchantBonus(ItemStack weapon) {
        if (weapon.isAir() || !weapon.has(DataComponents.ENCHANTMENTS)) return 0.0F;
        int level = weapon.get(DataComponents.ENCHANTMENTS).level(enchantmentKey("knockback"));
        return level;
    }

    //  Attack pipeline helpers

    /**
     * Vanilla 1.21.11 attack reach.  ServerboundInteractPacket.isWithinRange
     * (packet.java:90-94) → Player.isWithinAttackRange → AttackRange.isInRange
     * (item/component/AttackRange.java:122-127):
     *   maxReach = effectiveMaxRange + hitboxMargin + extraBuffer(3.0)
     * 여기서 extraBuffer 3.0은 서버가 신뢰하는 유일한 사거리 판정이므로 실제 바닐라
     * 공격 사거리는 survival 6.0 / creative 8.0 이다. (기존 3.0/5.0 하드코딩은
     * 사거리 버퍼를 빼먹은 버그 — 바닐라보다 3블록 짧았음)
     */
    public static boolean isWithinMeleeAttackRange(Player attacker, Entity target) {
        boolean creative = attacker.getGameMode() == net.minestom.server.entity.GameMode.CREATIVE;
        var useHand = attacker.getItemUseHand();
        ItemStack active = attacker.isUsingItem() && useHand != null ? attacker.getItemInHand(useHand) : attacker.getItemInMainHand();
        var range = active.get(net.minestom.server.component.DataComponents.ATTACK_RANGE);
        double minReach;
        double maxReach;
        if (range != null) {
            minReach = (creative ? range.minCreativeReach() : range.minReach()) - range.hitboxMargin() - 3.0D;
            maxReach = (creative ? range.maxCreativeReach() : range.maxReach()) + range.hitboxMargin() + 3.0D;
        } else {
            double interaction = attacker.getAttributeValue(net.minestom.server.entity.attribute.Attribute.ENTITY_INTERACTION_RANGE)
                    + (creative ? 2.0D : 0.0D);
            minReach = -3.0D;
            maxReach = interaction + 3.0D;
        }

        var attackerPos = attacker.getPosition();
        double eyeX = attackerPos.x();
        double eyeY = attackerPos.y() + attacker.getEyeHeight();
        double eyeZ = attackerPos.z();

        var victimPos = target.getPosition();
        var bb = target.getBoundingBox();
        double halfW = bb.width() / 2.0;
        double minX = victimPos.x() - halfW;
        double maxX = victimPos.x() + halfW;
        double minY = victimPos.y();
        double maxY = victimPos.y() + bb.height();
        double minZ = victimPos.z() - halfW;
        double maxZ = victimPos.z() + halfW;
        double clampX = Math.max(minX, Math.min(eyeX, maxX));
        double clampY = Math.max(minY, Math.min(eyeY, maxY));
        double clampZ = Math.max(minZ, Math.min(eyeZ, maxZ));
        double dx = eyeX - clampX;
        double dy = eyeY - clampY;
        double dz = eyeZ - clampZ;
        double dist = Math.sqrt(dx * dx + dy * dy + dz * dz);
        return dist >= minReach && dist <= maxReach;
    }

    private static boolean canAttack(Player attacker, Entity target) {
        if (target == null) return false;
        if (target instanceof LivingEntity le && le.isDead()) return false;
        if (attacker == target) return false;
        if (target.isRemoved()) return false;
        if (attacker.isInvulnerable()) return false;
        return true;
    }

    private static void onAttack(Player player) {
        player.setTag(ATTACK_STRENGTH_TICKER, 0);
        player.setTag(LAST_ATTACK_TICK, 0L); // tick counter not exposed by Minestom
    }

    private static void causeExtraKnockback(Player attacker, Entity target, float strength, Vec originalVelocity) {
        if (strength <= 0.0F) return;
        if (target instanceof LivingEntity le) {
            float yaw = attacker.getPosition().yaw();
            double dx = Math.sin(yaw * (Math.PI / 180.0));
            double dz = -Math.cos(yaw * (Math.PI / 180.0));
            applyKnockbackInternal(le, strength, dx, dz);
        } else {
            float rad = (float) (attacker.getPosition().yaw() * Math.PI / 180.0);
            target.setVelocity(target.getVelocity().add(
                    new Vec(-Math.sin(rad) * strength, 0.1, Math.cos(rad) * strength)));
        }
        attacker.setVelocity(attacker.getVelocity().mul(0.6, 1.0, 0.6));
        attacker.setSprinting(false);
    }

    private static void applyKnockbackInternal(LivingEntity victim, float strength, double x, double z) {
        // LivingEntity.takeKnockback already applies KNOCKBACK_RESISTANCE and tick scaling.
        if (strength <= 0.0F) return;
        victim.takeKnockback(strength, x, z);
    }

    private static void doSweepAttack(Player attacker, Entity target, float baseDamage, Damage source, float charge) {
        playLocalSound(attacker, sound("entity.player.attack.sweep"), 1.0F, 1.0F);
        // vanilla 1.21.11 (Player.doSweepAttack, Player.java:1164-1187):
        //   var12 = 1.0 + SWEEPING_DAMAGE_RATIO(attr) × baseDamage
        //   per-victim: enchantedDamage = (var12 + 마법보너스(victim)) × attackStrengthScale
        //   hit 성공 시 knockback(0.4F, sin(yaw), -cos(yaw)) + doPostAttackEffects(화염/벌레)
        // 이전 구현의 `(1 + ratio×(dmg−1)) × ratio` 는 2중 오류였음.
        float sweepDamage = 1.0F + getSweepingDamageRatio(attacker.getItemInMainHand()) * baseDamage;
        ItemStack weapon = attacker.getItemInMainHand();
        double yaw = attacker.getPosition().yaw() * (Math.PI / 180.0);
        double sinYaw = Math.sin(yaw);
        double cosYaw = Math.cos(yaw);
        var filter = sweepFilter;
        // 선택 박스: target의 bounding box inflate(1.0, 0.25, 1.0) (바닐라와 동일).
        Pos tp = target.getPosition();
        var tbb = target.getBoundingBox();
        double halfW = tbb.width() / 2.0;
        double minX = tp.x() - halfW - 1.0, maxX = tp.x() + halfW + 1.0;
        double minY = tp.y() - 0.25, maxY = tp.y() + tbb.height() + 0.25;
        double minZ = tp.z() - halfW - 1.0, maxZ = tp.z() + halfW + 1.0;
        Pos attackPos = attacker.getPosition();
        for (Entity nearby : attacker.getInstance().getNearbyEntities(tp, 2.5)) {
            if (nearby == attacker || nearby == target) continue;
            if (!(nearby instanceof LivingEntity living)) continue;
            if (living.isDead()) continue;
            // vanilla 1.21.11 (Player.doSweepAttack:1173): 마커 모드 아머스탠드는 제외
            if (nearby.getEntityType() == EntityType.ARMOR_STAND
                    && ((ArmorStandMeta) nearby.getEntityMeta()).isMarker()) continue;
            Pos np = nearby.getPosition();
            var nbb = nearby.getBoundingBox();
            double nHalfW = nbb.width() / 2.0;
            if (np.x() + nHalfW < minX || np.x() - nHalfW > maxX
                    || np.z() + nHalfW < minZ || np.z() - nHalfW > maxZ) continue;
            if (np.y() + nbb.height() < minY || np.y() > maxY) continue;
            if (attackPos.distanceSquared(np) >= 9.0) continue;
            // Use the server's combat authorization filter to prevent friendly fire
            // on party members, spectators, and players in different duels.
            if (filter != null && !filter.test(attacker, nearby)) continue;
            float enchantedDamage = (sweepDamage + getWeaponDamageBonus(weapon, living)) * charge;
            if (applyDamage(living, source, enchantedDamage, weapon)) {
                applyKnockbackInternal(living, 0.4F, sinYaw, -cosYaw);
                // vanilla 1.21.11 (Player.doSweepAttack:1178):
                // EnchantmentHelper.doPostAttackEffects — 피해자 장비(thorns) + 공격자
                // 무기(화염/벌레 느려짐) 전부 적용된다.
                applyPostAttackEffects(attacker, living, weapon);
                applyVictimPostAttackEffects(living, attacker);
            }
        }
        Particle sweepParticle = particle("sweep_attack");
        if (sweepParticle == null) return;
        Pos p = attacker.getPosition();
        ParticlePacket packet = new ParticlePacket(sweepParticle,
                p.x() - Math.sin(yaw), p.y() + 0.5, p.z() + Math.cos(yaw),
                (float) -Math.sin(yaw), 0.0F, (float) Math.cos(yaw), 0.0F, 0);
        attacker.sendPacketToViewers(packet);
    }

    private static void attackVisualEffects(Player attacker, Entity target, boolean crit, boolean sweep, boolean strong, float magicDamage) {
        attackVisualEffects(attacker, target, crit, sweep, strong, false, magicDamage);
    }

    private static void attackVisualEffects(Player attacker, Entity target, boolean crit, boolean sweep, boolean strong, boolean stab, float magicDamage) {
        // vanilla 1.21.11 (Player.attackVisualEffects:1071-1089): 서버가 재생하는 건
        // 사운드뿐이다. crit()/magicCrit() (Player.java:1198-1199, 1256-1257)은 비어
        // 있어 크리티컬/인챈트 파티클은 클라이언트가 자체 판정으로 그린다.
        // (서버가 파티클을 추가로 보내면 바닐라보다 2배로 뜨므로 보내지 않음)
        if (crit) {
            playLocalSound(attacker, sound("entity.player.attack.crit"), 1.0F, 1.0F);
        }
        if (!crit && !sweep && !stab) {
            playLocalSound(attacker, strong ? sound("entity.player.attack.strong") : sound("entity.player.attack.weak"), 1.0F, 1.0F);
        }
    }

    private static void setLastHurtMob(Player attacker, Entity target) {
        attacker.setTag(LAST_HURT_MOB, target.getUuid());
        attacker.setTag(LAST_HURT_PLAYER_MS, System.currentTimeMillis());
    }

    public static int getEnchantmentLevel(ItemStack item, String id) {
        if (item.isAir() || !item.has(DataComponents.ENCHANTMENTS)) return 0;
        return item.get(DataComponents.ENCHANTMENTS).level(enchantmentKey(id.replace("minecraft:", "")));
    }

    /**
     * Player.itemAttackInteraction (Player.java:1103-1133):
     *   1. ItemStack.hurtEnemy → Item.hurtEnemy (메이스 스매시)
     *   2. EnchantmentHelper.doPostAttackEffectsWithItemSource —
     *      피해자 장비 먼저(thorns), 그 다음 공격자 무기 (화염/벌레/윈드버스트)
     *   3. itemHurtEnemy면 ItemStack.postHurtEnemy (메이스 fallDistance 리셋 + 내구도)
     */
    private static void itemAttackInteraction(Player attacker, Entity target, ItemStack weapon, Damage damageSource) {
        if (!(target instanceof LivingEntity living)) return;
        if (weapon.isAir()) return;
        if (isMace(weapon) && canSmashAttack(attacker)) {
            maceSmashAttack(attacker, living, weapon);
        }
        applyVictimPostAttackEffects(living, attacker);
        applyPostAttackEffects(attacker, living, weapon);
        postHurtEnemy(attacker, living, weapon);
    }

    /**
     * MaceItem.hurtEnemy (MaceItem.java:51-74): canSmashAttack(낙하 1.5+, elytra 아님)일 때
     *   - 공격자 Y 속도 0.01/tick (→ ×20)
     *   - 대상 착지 여부에 따라 smash_ground(_heavy)/smash_air 사운드
     *   - 주변 LivingEntity에 넉백 + 세계 이벤트 2013 (PARTICLES_SMASH_ATTACK)
     */
    private static void maceSmashAttack(Player attacker, LivingEntity target, ItemStack weapon) {
        double fallDistance = getFallDistance(attacker);
        attacker.setVelocity(attacker.getVelocity().withY(0.2F));
        boolean targetOnGround = target.isOnGround();
        playLocalSound(attacker, sound(targetOnGround
                ? (fallDistance > MACE_SMASH_HEAVY_FALL ? "entity.mace.smash_ground_heavy" : "entity.mace.smash_ground")
                : "entity.mace.smash_air"), 1.0F, 1.0F);
        maceKnockback(attacker, target, fallDistance);
    }

    /**
     * MaceItem.knockback (MaceItem.java:118-150):
     *   direction = nearby.position − target.position (3D)
     *   power = (3.5 − direction.length()) × 0.7 × (낙하>5 ? 2 : 1) × (1 − KNOCKBACK_RESISTANCE)
     *   push(normalize(direction).x × power, 0.7F, normalize(direction).z × power) — per-tick ×20.
     *   범위는 distanceToSqr ≤ 3.5². 자가/대상/스펙테이터/마커 아머스탠드/같은 팀/
     *   크리에이티브 플라잉 제외 (tamed 동물은 Minestom에 태밍 개념이 없어 미구현).
     */
    private static void maceKnockback(Player attacker, LivingEntity target, double fallDistance) {
        attacker.sendPacketToViewers(new WorldEventPacket(MACE_SMASH_LEVEL_EVENT, target.getPosition(), 750, false));
        double radius = MACE_KNOCKBACK_RADIUS;
        for (Entity nearby : attacker.getInstance().getNearbyEntities(target.getPosition(), radius + 1.0D)) {
            if (nearby == attacker || nearby == target) continue;
            if (nearby.isRemoved()) continue;
            if (!(nearby instanceof LivingEntity le)) continue;
            if (nearby instanceof Player p && p.getGameMode() == GameMode.SPECTATOR) continue;
            if (nearby instanceof Player p && p.getGameMode() == GameMode.CREATIVE && p.isFlying()) continue;
            if (nearby.getEntityType() == EntityType.ARMOR_STAND
                    && ((ArmorStandMeta) nearby.getEntityMeta()).isMarker()) continue;
            // vanilla isAlliedTo — Minestom 팀은 Player에만 존재하므로 플레이어 쌍만 비교
            if (attacker.getTeam() != null && nearby instanceof Player other
                    && attacker.getTeam().equals(other.getTeam())) continue;
            Vec direction = nearby.getPosition().asVec().sub(target.getPosition().asVec());
            double dist = direction.length();
            if (dist > radius) continue;
            double power = (radius - dist) * MACE_KNOCKBACK_POWER
                    * (fallDistance > MACE_SMASH_HEAVY_FALL ? 2.0D : 1.0D)
                    * (1.0D - Math.clamp(le.getAttributeValue(Attribute.KNOCKBACK_RESISTANCE), 0.0D, MAX_KNOCKBACK_RESISTANCE));
            if (power <= 0.0D) continue;
            Vec dir = dist < 1.0E-4D ? Vec.ZERO : direction.normalize();
            nearby.setVelocity(nearby.getVelocity().add(new Vec(dir.x() * power * 20.0D, 0.7F * 20.0D, dir.z() * power * 20.0D)));
        }
    }

    /**
     * EnchantmentHelper.doPostAttackEffectsWithItemSource — 공격자 무기의
     * post_attack 효과를 피해자/공격자에게 적용 (1.21.11 데이터 기준):
     *   fire_aspect: 피해자 ignite 4s+4s×(level−1) = 80×level 틱
     *   bane_of_arthropods: 절지동물 피해자 slowness amplifier 3, 1.5s+0.5s×(level−1)
     *   wind_burst: 공격자 낙하 ≥1.5 && !elytra → 폭발
     */
    private static void applyPostAttackEffects(Player attacker, LivingEntity target, ItemStack weapon) {
        int fireTicks = getFireAspectTicks(weapon);
        if (fireTicks > 0 && target.getFireTicks() < fireTicks) {
            target.setFireTicks(fireTicks);
        }
        if (isArthropod(target)) {
            int bane = getEnchantmentLevel(weapon, "minecraft:bane_of_arthropods");
            if (bane > 0) {
                int durationTicks = Math.round((BANE_SLOWNESS_BASE_SECONDS
                        + BANE_SLOWNESS_PER_LEVEL_SECONDS * (bane - 1)) * 20.0F);
                target.addEffect(new Potion(PotionEffect.SLOWNESS, (byte) BANE_SLOWNESS_AMPLIFIER, durationTicks, (byte) 0));
            }
        }
        int windBurst = getEnchantmentLevel(weapon, "minecraft:wind_burst");
        if (windBurst > 0 && getFallDistance(attacker) >= 1.5D && !isFallFlying(attacker)) {
            windBurstExplosion(attacker, windBurst);
        }
    }

    /**
     * wind_burst.json explode 효과 (radius 3.5, knockback lookup [1.2, 1.75, 2.2],
     * immune #blocks_wind_charge_explosions, block_interaction TRIGGER, 데미지 유형 없음).
     * SimpleExplosionDamageCalculator: explodesBlocks=TRIGGER(block 파괴 — 블록 파괴는
     * 이 서버의 wind charge 정책과 동일하게 미구현), damagesEntities=false(피해 없음),
     * 넉백만. ServerExplosion.hurtEntities (ServerExplosion.java:172-212) 수식 그대로:
     *   direction = (affected entity 눈 위치) − center, 정규화
     *   power = (1 − dist/2r) × exposure × multiplier × (1 − EXPLOSION_KNOCKBACK_RESISTANCE)
     *   push per-tick → ×20. 폭발 소스(공격자 자신)만 제외.
     * 피해를 받는 플레이어는 ServerPlayer.onExplosionHit (ServerPlayer.java:1289-1294)
     * 처럼 낙하 거리 임펄스 컨텍스트를 기록한다 (wind charge가 아니므로 ignoreFall=false).
     */
    private static void windBurstExplosion(Player attacker, int level) {
        float radius = WIND_BURST_RADIUS;
        float multiplier = switch (level) {
            case 1 -> 1.2F;
            case 2 -> 1.75F;
            default -> 2.2F;
        };
        Pos center = attacker.getPosition();
        attacker.sendPacketToViewers(new ExplosionPacket(center.asVec(), radius, 0, null,
                particle("gust_emitter_large"), sound("entity.wind_charge.wind_burst"), WeightedList.of()));
        double doubleRadius = radius * 2.0D;
        for (Entity nearby : attacker.getInstance().getNearbyEntities(center, radius + 1.0D)) {
            if (nearby == attacker) continue;
            if (nearby.isRemoved()) continue;
            Vec entityOrigin = nearby.getPosition().asVec().withY(nearby.getPosition().y() + nearby.getEyeHeight());
            Vec direction = entityOrigin.sub(center.asVec());
            double dist = direction.length();
            if (dist > doubleRadius || dist < 1.0E-4D) continue;
            double exposure = VanillaExplosionUtils.getExposure(center, nearby);
            double resistance = 0.0D;
            if (nearby instanceof LivingEntity le) {
                resistance = Math.clamp(le.getAttributeValue(Attribute.EXPLOSION_KNOCKBACK_RESISTANCE), 0.0D, 1.0D);
            }
            double magnitude = (1.0D - dist / doubleRadius) * exposure * multiplier * (1.0D - resistance);
            if (magnitude <= 0.0D) continue;
            Vec dir = dist < 1.0E-4D ? Vec.ZERO : direction.normalize();
            nearby.setVelocity(nearby.getVelocity().add(dir.mul(magnitude * 20.0D)));
            if (nearby instanceof Player pushed) {
                VanillaFallFeature.startImpulseContext(pushed, false);
            }
        }
    }

    /**
     * ItemStack.postHurtEnemy (ItemStack.java:556-562):
     *   MaceItem.postHurtEnemy → canSmashAttack면 attacker.resetFallDistance();
     *   WEAPON 컴포넌트가 있으면 hurtAndBreak(weapon.itemDamagePerAttack()).
     */
    private static void postHurtEnemy(Player attacker, LivingEntity target, ItemStack weapon) {
        if (isMace(weapon) && canSmashAttack(attacker)) {
            attacker.setTag(VanillaFallFeature.FALL_DISTANCE, 0.0);
        }
        Weapon weaponComponent = weapon.get(DataComponents.WEAPON);
        if (weaponComponent != null) {
            applyItemDamage(attacker, weapon, weaponComponent.itemDamagePerAttack());
        }
    }

    /**
     * vanilla ItemStack.hurtAndBreak: unbreaking 확률로 내구도 감쇠, 부서지면
     * 손에서 제거 + broadcastBreakEvent (EntityStatus 3 = PLAY_BREAKING_SOUND).
     */
    private static void applyItemDamage(Player attacker, ItemStack item, int damageAmount) {
        if (damageAmount <= 0) return;
        if (!item.has(DataComponents.MAX_DAMAGE)) return;
        int unbreaking = getEnchantmentLevel(item, "minecraft:unbreaking");
        int actualDamage = 0;
        for (int i = 0; i < damageAmount; i++) {
            if (unbreaking == 0 || Math.random() < (1.0 / (unbreaking + 1))) {
                actualDamage++;
            }
        }
        if (actualDamage <= 0) return;
        int max = item.get(DataComponents.MAX_DAMAGE);
        Integer currentBoxed = item.get(DataComponents.DAMAGE);
        int current = currentBoxed != null ? currentBoxed : 0;
        if (current + actualDamage >= max) {
            attacker.setItemInHand(PlayerHand.MAIN, ItemStack.AIR);
            attacker.sendPacketToViewers(new EntityStatusPacket(attacker.getEntityId(), (byte) 3));
            attacker.sendPacket(new EntityStatusPacket(attacker.getEntityId(), (byte) 3));
        } else {
            attacker.setItemInHand(PlayerHand.MAIN, item.with(DataComponents.DAMAGE, current + actualDamage));
        }
    }

    /**
     * lunge.json change_item_damage 1 — ItemStack.changeItemDamage은 unbreaking이
     * 적용되지 않는다. (applyItemDamage와 다름)
     */
    private static void changeItemDamage(Player player, ItemStack item, int amount) {
        if (amount <= 0) return;
        if (!item.has(DataComponents.MAX_DAMAGE)) return;
        int max = item.get(DataComponents.MAX_DAMAGE);
        Integer currentBoxed = item.get(DataComponents.DAMAGE);
        int current = currentBoxed != null ? currentBoxed : 0;
        if (current + amount >= max) {
            player.setItemInHand(PlayerHand.MAIN, ItemStack.AIR);
        } else {
            player.setItemInHand(PlayerHand.MAIN, item.with(DataComponents.DAMAGE, current + amount));
        }
    }

    /**
     * 갑옷 슬롯용 changeItemDamage — thorns.json의 change_item_damage 2에 사용.
     * changeItemDamage과 동일하게 unbreaking/EQUIPPABLE 무관, 부서지면 소리 없이
     * 제거된다 (ItemStack.changeItemDamage).
     */
    private static void changeItemDamage(LivingEntity holder, EquipmentSlot slot, ItemStack item, int amount) {
        if (amount <= 0) return;
        if (!item.has(DataComponents.MAX_DAMAGE)) return;
        int max = item.get(DataComponents.MAX_DAMAGE);
        Integer currentBoxed = item.get(DataComponents.DAMAGE);
        int current = currentBoxed != null ? currentBoxed : 0;
        if (current + amount >= max) {
            holder.setEquipment(slot, ItemStack.AIR);
        } else {
            holder.setEquipment(slot, item.with(DataComponents.DAMAGE, current + amount));
        }
    }

    private static void damageStatsAndHearts(Player attacker, Entity target, float healthBefore) {
        if (!(target instanceof LivingEntity living)) return;
        float dealt = healthBefore - living.getHealth();
        // vanilla 1.21.11 (Player.damageStatsAndHearts, Player.java:1091-1101):
        //   actualDamage > 2.0 일 때만 damage_indicator, count = (int)(actualDamage × 0.5).
        // 방패로 전부 막은 히트는 dealt = 0 이므로 자동으로 파티클 없음.
        if (dealt <= 2.0F) return;
        Particle particle = particle("damage_indicator");
        if (particle == null) return;
        int count = (int) (dealt * 0.5F);
        Pos p = target.getPosition();
        ParticlePacket packet = new ParticlePacket(particle,
                p.x(), p.y() + 0.5, p.z(),
                0.1F, 0.0F, 0.1F, 0.2F, count);
        attacker.sendPacketToViewers(packet);
    }

    /**
     * Player.lungeForwardMaybe (Player.java:1602-1611): hasEnoughFoodToDoExhaustiveManoeuvres
     * (foodLevel > 6.0, FoodData.java:92-94) 또는 mayfly(크리에이티브/스펙테이터)일 때만
     * LivingEntity.lungeForwardMaybe → EnchantmentHelper.doLungeEffects.
     * lunge.json (1.21.11): requirements !vehicle && !fall_flying && !in_water,
     *   change_item_damage 1 (unbreaking 무관), apply_exhaustion 4.0+4.0×레벨,
     *   apply_impulse 0.458+0.458×레벨 (방향 [0,0,1] × coordinate_scale [1,0,1]),
     *   play_sound item.spear.lunge_1~3 (랜덤).
     */
    private static void lungeForwardMaybe(Player player) {
        boolean mayfly = player.getGameMode() == GameMode.CREATIVE
                || player.getGameMode() == GameMode.SPECTATOR;
        if (player.getFood() <= LUNGE_FOOD_THRESHOLD && !mayfly) return;
        ItemStack weapon = player.getItemInMainHand();
        int lunge = getEnchantmentLevel(weapon, "minecraft:lunge");
        if (lunge <= 0) return;
        if (player.getVehicle() != null) return;
        if (isFallFlying(player)) return;
        if (isInWater(player)) return;
        double yaw = player.getPosition().yaw() * (Math.PI / 180.0);
        double fx = -Math.sin(yaw);
        double fz = Math.cos(yaw);
        double magnitude = LUNGE_IMPULSE_PER_LEVEL * lunge * 20.0D;
        player.setVelocity(player.getVelocity().add(new Vec(fx * magnitude, 0.0D, fz * magnitude)));
        causeFoodExhaustion(player, LUNGE_EXHAUSTION_PER_LEVEL * lunge);
        changeItemDamage(player, weapon, 1);
        playLocalSound(player, sound("item.spear.lunge_" + (1 + (int) (Math.random() * 3))), 1.0F, 1.0F);
    }

    /**
     * vanilla 1.21.11 Player.doHurtEquipment (LivingEntity.java:1813-1825) —
     * 슬롯별 방어구 내구도 감소. unbreaking 확률로 감쇠, 부서지면 아이템 제거 +
     * entity.item.break 사운드. (바닐라의 hurtAndBreak가 내부적으로 처리하는 것과 동일)
     */
    private static void damageArmorSlot(LivingEntity victim, Damage source, EquipmentSlot slot, int durabilityDamage) {
        ItemStack armor = victim.getEquipment(slot);
        if (armor.isAir() || !armor.has(DataComponents.MAX_DAMAGE)) return;
        // equippable 컴포넌트(damageOnHurt) 없는 아이템은 내구도가 닳지 않음
        if (armor.get(DataComponents.EQUIPPABLE) == null) return;
        int unbreaking = getEnchantmentLevel(armor, "minecraft:unbreaking");
        // unbreaking.json (1.21.11): 갑옷은 item_damage remove_binomial chance
        // 2L/(5(L+1)) 로 내구도 한 점을 보호한다 (도구 L/(L+1)과 다름).
        // 이전에는 도구 공식을 써서 갑옷 내구도가 바닐라보다 훨씬 느리게 닳았다.
        double armorDamageChance = unbreaking == 0 ? 1.0
                : 1.0 - (2.0 * unbreaking) / (5.0 * (unbreaking + 1));
        int actualDamage = 0;
        for (int i = 0; i < durabilityDamage; i++) {
            if (unbreaking == 0 || Math.random() < armorDamageChance) {
                actualDamage++;
            }
        }
        if (actualDamage <= 0) return;
        Integer currentBoxed = armor.get(DataComponents.DAMAGE);
        int current = currentBoxed != null ? currentBoxed : 0;
        if (current + actualDamage >= armor.get(DataComponents.MAX_DAMAGE)) {
            victim.setEquipment(slot, ItemStack.AIR);
            playLocalSound(victim, sound("entity.item.break"), 1.0F, 1.0F);
        } else {
            victim.setEquipment(slot, armor.with(DataComponents.DAMAGE, current + actualDamage));
        }
    }

    /**
     * vanilla 1.21.11 Player.causeFoodExhaustion → FoodData.addExhaustion.
     * togar2 VanillaExhaustionFeature와 동일한 tag 키 + PlayerExhaustEvent를 사용해
     * 기존 배고픔 시스템(포션, 달리기 등)과 상태가 일치한다.
     */
    private static void causeFoodExhaustion(Player player, float amount) {
        if (player.getGameMode().invulnerable()) return;
        PlayerExhaustEvent event = new PlayerExhaustEvent(player, amount);
        EventDispatcher.callCancellable(event, () -> player.setTag(VanillaExhaustionFeature.EXHAUSTION,
                Math.min(io.github.togar2.pvp.feature.food.VanillaExhaustionFeature.getExhaustion(player) + event.getAmount(),
                        VanillaExhaustionFeature.MAX_EXHAUSTION)));
    }

    private static void playLocalSound(Entity player, SoundEvent sound, float volume, float pitch) {
        if (sound == null) return;
        Pos p = player.getPosition();
        SoundEffectPacket packet = new SoundEffectPacket(sound, Sound.Source.PLAYER, (Point) p, volume, pitch, 0L);
        player.sendPacketToViewers(packet);
        if (player instanceof Player pl) pl.sendPacket(packet);
    }

    //  Damage flow helpers
    //
    // All of these resolve the vanilla 1.21.11 damage-type TAG sets from the
    // shipped datapack (data/minecraft/tags/damage_type/*.json) through
    // DamageTypeInfo.  The previous implementation matched raw type-name
    // suffixes (e.g. endsWith(":is_fire")), which can never match a real key
    // like minecraft:campfire — it happened to be harmless on the reachable
    // melee/thorns path, but it silently mis-classified any damage type whose
    // tag membership does not follow from its name.
    private static boolean isFire(Damage d) {
        return d != null && d.getType() != null && DamageTypeInfo.of(d.getType()).fire();
    }
    private static boolean isBypassesCooldown(Damage d) {
        return d != null && d.getType() != null && DamageTypeInfo.of(d.getType()).bypassesCooldown();
    }
    private static boolean isNoImpact(Damage d) {
        return d != null && d.getType() != null && DamageTypeInfo.of(d.getType()).noImpact();
    }
    private static boolean isNoKnockback(Damage d) {
        return d != null && d.getType() != null && DamageTypeInfo.hasNoKnockback(d.getType());
    }
    private static boolean isHelmetDamage(Damage d) {
        return d != null && d.getType() != null && DamageTypeInfo.of(d.getType()).damagesHelmet();
    }
    private static boolean isBypassesArmor(Damage d) {
        return d != null && d.getType() != null && DamageTypeInfo.of(d.getType()).bypassesArmor();
    }
    private static boolean isBypassesEffects(Damage d) {
        return d != null && d.getType() != null && DamageTypeInfo.bypassesEffects(d.getType());
    }
    private static boolean isBypassesEnchantments(Damage d) {
        return d != null && d.getType() != null && DamageTypeInfo.bypassesEnchantments(d.getType());
    }
    private static boolean isBypassesShield(Damage d) {
        return d != null && d.getType() != null && DamageTypeInfo.of(d.getType()).bypassesShield();
    }

    /**
     * vanilla 1.21.11: shield disable는 공격자 무기의 WEAPON 컴포넌트
     * disableBlockingForSeconds > 0 (도끼/메이스)일 때만 발동.
     * 검/맨손 등은 0이므로 disable되지 않음.
     */
    private static boolean isProjectile(Damage d) {
        return d != null && d.getType() != null && DamageTypeInfo.of(d.getType()).projectile();
    }

    private static float applyItemBlocking(LivingEntity victim, Damage source, float damage) {
        if (damage <= 0.0F) return 0.0F;
        if (isBypassesShield(source)) return 0.0F;
        if (!(victim instanceof Player p)) return 0.0F;
        // shield_disable_end tag 확인. vanilla 1.21.11은 axe / melee hit
        // 으로 shield가 disable된 후 5초 동안은 block 안 됨. 이전 구현은
        // disableShieldIfActive()로 tag만 set하고 check를 안 해서
        // disable된 shield로 block 가능한 버그가 있었음.
        Long disableEnd = p.getTag(Tag.Long("vanilla_shield_disable_end"));
        if (disableEnd != null && System.currentTimeMillis() < disableEnd) {
            return 0.0F; // shield disabled, cannot block
        }
        // LivingEntity.getItemBlockingWith: the item actually being used, with BLOCKS_ATTACKS,
        // after blockDelayTicks.
        if (!p.isUsingItem()) return 0.0F;
        PlayerHand useHand = p.getItemUseHand();
        if (useHand == null) return 0.0F;
        ItemStack blocking = p.getItemInHand(useHand);
        var blocksAttacks = blocking.get(DataComponents.BLOCKS_ATTACKS);
        if (blocksAttacks == null) return 0.0F;
        if (p.getCurrentItemUseTime() < Math.round(blocksAttacks.blockDelaySeconds() * 20.0F)) return 0.0F;

        // DamageSource.getSourcePosition: explicit position, else the direct entity's position.
        net.minestom.server.coordinate.Point sourcePos = source.getSourcePosition();
        if (sourcePos == null && source.getSource() != null) sourcePos = source.getSource().getPosition();
        if (sourcePos == null && source.getAttacker() != null) sourcePos = source.getAttacker().getPosition();
        double angle = sourcePos == null ? Math.PI
                : io.github.togar2.pvp.feature.block.VanillaBlockFeature.getBlockingAngleRadians(p, sourcePos);

        boolean projectile = isProjectile(source);
        float absorbed = damage - io.github.togar2.pvp.feature.block.VanillaBlockFeature.getBlockedDamage(
                damage, source, blocksAttacks, angle);
        if (absorbed <= 0.0F) return 0.0F;

        // BlocksAttacks.ItemDamageFunction.apply: blocked < threshold ? 0 : floor(base + factor * blocked)
        var itemDamage = blocksAttacks.itemDamage();
        int shieldDamage = absorbed < itemDamage.threshold() ? 0
                : Math.max(0, (int) Math.floor(itemDamage.base() + itemDamage.factor() * absorbed));
        int unbreaking = getEnchantmentLevel(blocking, "minecraft:unbreaking");
        int actualDamage = 0;
        for (int i = 0; i < shieldDamage; i++) {
            if (unbreaking == 0 || Math.random() < (1.0 / (unbreaking + 1))) {
                actualDamage++;
            }
        }
        if (actualDamage > 0 && blocking.has(DataComponents.MAX_DAMAGE)) {
            int max = blocking.get(DataComponents.MAX_DAMAGE);
            Integer currentBoxed = blocking.get(DataComponents.DAMAGE);
            int current = currentBoxed != null ? currentBoxed : 0;
            if (current + actualDamage >= max) {
                p.setItemInHand(useHand, ItemStack.AIR);
                // vanilla 1.21.11 breakItem (LivingEntity.java:1416-1428): breakSound
                // 컴포넌트(item.shield.break)를 0.8F 볼륨 + 0.8+rand×0.4F 피치로 재생,
                // 파티클 5개(spawnItemParticles). broadcastEntityEvent는 사용하지 않음.
                playLocalSound(p, sound("item.shield.break"), 0.8F, 0.8F + (float) Math.random() * 0.4F);
            } else {
                p.setItemInHand(useHand, blocking.with(DataComponents.DAMAGE, current + actualDamage));
            }
        }

        if (absorbed > 0.0F && source.getAttacker() instanceof LivingEntity attacker && !projectile) {
            // vanilla 1.21.11: blockUsingItem → attacker.blockedByItem(this)
            // → defender.knockback(0.5, defender.x - this.x, defender.z - this.z)
            applyKnockbackInternal(attacker, 0.5F,
                    attacker.getPosition().x() - victim.getPosition().x(),
                    attacker.getPosition().z() - victim.getPosition().z());
            disableShieldIfActive(p, attacker);
        }
        return absorbed;
    }

    private static void applyActualHurt(LivingEntity victim, Damage source, float amount, ItemStack weapon) {
        if (victim.isInvulnerable()) return;
        if (!isBypassesArmor(source)) {
            // vanilla 1.21.11: Player.hurtArmor (Player.java:753-756) → doHurtEquipment
            // (LivingEntity.java:1813-1825): 부츠/레깅스/체스트/헬멧 각각
            // durabilityDamage = max(1, 데미지/4) — 방어구 감소 *이전* 데미지 기준.
            // 일반 몬스터는 hurtArmor가 no-op이라 내구도가 닳지 않음 (Player만).
            // 이전 엔진 경로는 방어구 내구도 감소가 아예 없어서 무한 방어구였다.
            if (victim instanceof Player) {
                int armorDurability = Math.max(1, (int) (amount / 4.0F));
                damageArmorSlot(victim, source, EquipmentSlot.BOOTS, armorDurability);
                damageArmorSlot(victim, source, EquipmentSlot.LEGGINGS, armorDurability);
                damageArmorSlot(victim, source, EquipmentSlot.CHESTPLATE, armorDurability);
                damageArmorSlot(victim, source, EquipmentSlot.HELMET, armorDurability);
            }
            // vanilla 1.21.11: CombatRules.getDamageAfterAbsorb — breach 인챈트는
            // 공격자 무기 기준으로 갑옷 효과를 줄인다 (armor_effectiveness: −0.15/레벨).
            int breach = getEnchantmentLevel(weapon, "minecraft:breach");
            amount = getDamageAfterArmorAbsorb(amount,
                    getArmorValue(victim), getArmorToughness(victim), breach);
        }
        // vanilla 1.21.11 (LivingEntity.modifyAppliedDamage:1825-1857):
        //   - bypasses_effects(starve)면 저항도 EPF도 전부 건너뛴다.
        //   - 저항은 bypasses_resistance(out_of_world/generic_kill)도 건너뛴다.
        //   - EPF는 bypasses_enchantments(sonic_boom)도 건너뛴다.
        if (!isBypassesEffects(source) && !DamageTypeInfo.bypassesResistance(source.getType())) {
            amount = applyResistanceEffect(victim, amount);
        }
        if (amount <= 0.0F) return;
        if (!isBypassesEffects(source) && !isBypassesEnchantments(source)) {
            float epf = getEnchantmentProtectionFactor(victim, source);
            if (epf > 0.0F) amount = getDamageAfterMagicAbsorb(amount, epf);
        }
        if (amount <= 0.0F) return;

        // Fire EntityDamageEvent so CombatListener can handle FFA challenges,
        // party combat tagging, duel tracking, etc. The event carries the
        // *post-mitigation* damage so listeners see the real amount.
        Damage eventDamage = new Damage(source.getType(), source.getSource(),
                source.getAttacker(), source.getSourcePosition(), amount);
        SoundEvent hurtSound = victim instanceof Player ? sound("entity.player.hurt") : sound("entity.generic.hurt");
        
        victim.setTag(Tag.Boolean("vanilla_combat_melee_processed"), true);
        EntityDamageEvent damageEvent = new EntityDamageEvent(victim, eventDamage, hurtSound);
        EventDispatcher.call(damageEvent);
        victim.removeTag(Tag.Boolean("vanilla_combat_melee_processed"));
        
        if (damageEvent.isCancelled()) return;

        // LivingEntity.actuallyHurt: absorption amount is consumed before health.
        // Players store it as additional hearts (set by the Absorption effect).
        float absorption = victim instanceof Player ap ? ap.getAdditionalHearts() : victim.getTag(ABSORPTION);
        float absorbed = Math.min(amount, absorption);
        amount -= absorbed;
        if (absorbed > 0.0F) {
            if (victim instanceof Player ap) ap.setAdditionalHearts(absorption - absorbed);
            else victim.setTag(ABSORPTION, absorption - absorbed);
        }
        if (amount != 0.0F) {
            victim.setHealth(victim.getHealth() - amount);
            // vanilla 1.21.11: Player.actuallyHurt (Player.java:776-777) — 실제 체력
            // 감소가 있을 때만 피해자 causeFoodExhaustion(source.getFoodExhaustion()).
            // player_attack 데미지 유형 = 0.1. 이전 엔진 경로는 피해자 배고픔 소모가
            // 전혀 없어서 피격 시 허기가 안 닳았음.
            if (victim instanceof Player p) {
                DamageType damageType = MinecraftServer.getDamageTypeRegistry().get(source.getType());
                if (damageType != null && damageType.exhaustion() > 0.0F) {
                    causeFoodExhaustion(p, damageType.exhaustion());
                }
            }
        }
    }

    private static void disableShieldIfActive(Player victim, LivingEntity attacker) {
        // vanilla 1.21.11 (Player.blockUsingItem, Player.java:727-736):
        //   공격자 무기의 WEAPON 컴포넌트 disableBlockingForSeconds(도끼/메이스 5.0)만큼
        //   방패 쿨다운 = round(seconds × disableCooldownScale(1.0) × 20), 아이템 사용 중단,
        //   item.shield.disable 사운드(볼륨 0.8, 피치 0.8 + rand×0.4)를 방어자 위치에서 재생.
        ItemStack weapon = attacker.getItemInMainHand();
        var weaponComponent = weapon.get(DataComponents.WEAPON);
        if (weaponComponent == null || weaponComponent.disableBlockingForSeconds() <= 0.0F) return;
        // combat.axe-shield-disable config 연동: false면 도끼/메이스 히트도 방패를
        // 디스에이블(스턴)하지 않는다. togar2 비근접 경로와 같은 VanillaBlockFeature
        // 플래그를 공유해 config 하나로 두 경로가 함께 제어된다.
        if (!io.github.togar2.pvp.feature.block.VanillaBlockFeature.isAxeShieldDisableEnabled()) return;
        int cooldownTicks = Math.round(weaponComponent.disableBlockingForSeconds() * 20);
        victim.setTag(Tag.Boolean("vanilla_shield_disabled"), true);
        victim.setTag(Tag.Long("vanilla_shield_disable_end"), System.currentTimeMillis() + cooldownTicks * 50L);
        victim.clearItemUse();
        victim.sendPacket(new net.minestom.server.network.packet.server.play.EntityStatusPacket(victim.getEntityId(), (byte) 30));
        victim.triggerStatus((byte) 30);
        victim.sendPacket(new net.minestom.server.network.packet.server.play.SetCooldownPacket(net.minestom.server.item.Material.SHIELD.name(), cooldownTicks));
        playLocalSound(victim, sound("item.shield.disable"), 0.8F, 0.8F + (float) Math.random() * 0.4F);
    }

    private static void sendHurtAnimation(LivingEntity victim) {
        EntityAnimationPacket packet = new EntityAnimationPacket(victim.getEntityId(), EntityAnimationPacket.Animation.TAKE_DAMAGE);
        if (victim instanceof Player p) p.sendPacketToViewers(packet);
        else victim.sendPacketToViewers(packet);
    }

    private static void playHurtSound(LivingEntity victim, Damage source) {
        SoundEvent s = victim instanceof Player ? sound("entity.player.hurt") : sound("entity.generic.hurt");
        if (s != null) {
            Sound.Source src = victim instanceof Player ? Sound.Source.PLAYER : Sound.Source.HOSTILE;
            Pos p = victim.getPosition();
            SoundEffectPacket packet = new SoundEffectPacket(s, src, (Point) p, 1.0F, 1.0F, 0L);
            if (victim instanceof Player p1) p1.sendPacketToViewers(packet);
            else victim.sendPacketToViewers(packet);
        }
        // vanilla 1.21.11 LivingEntity.playSecondaryHurtSound (1326-1331):
        // thorns 데미지는 item.thorns.hit 사운드 추가 재생
        if (source != null && source.getType() != null
                && "minecraft:thorns".equals(source.getType().key().asString())) {
            SoundEvent ts = sound("item.thorns.hit");
            if (ts != null) {
                Sound.Source src = victim instanceof Player ? Sound.Source.PLAYER : Sound.Source.HOSTILE;
                Pos p = victim.getPosition();
                SoundEffectPacket packet = new SoundEffectPacket(ts, src, (Point) p, 1.0F, 1.0F, 0L);
                if (victim instanceof Player p1) p1.sendPacketToViewers(packet);
                else victim.sendPacketToViewers(packet);
            }
        }
    }

    private static void playDeathSound(LivingEntity victim, Damage source) {
        SoundEvent s = victim instanceof Player ? sound("entity.player.death") : sound("entity.generic.death");
        if (s != null) {
            Sound.Source src = victim instanceof Player ? Sound.Source.PLAYER : Sound.Source.HOSTILE;
            Pos p = victim.getPosition();
            SoundEffectPacket packet = new SoundEffectPacket(s, src, (Point) p, 1.0F, 1.0F, 0L);
            if (victim instanceof Player p1) p1.sendPacketToViewers(packet);
            else victim.sendPacketToViewers(packet);
        }
        // vanilla 1.21.11 LivingEntity.playSecondaryHurtSound (1326-1331):
        // thorns 데미지는 item.thorns.hit 사운드 추가 재생
        if (source != null && source.getType() != null
                && "minecraft:thorns".equals(source.getType().key().asString())) {
            SoundEvent ts = sound("item.thorns.hit");
            if (ts != null) {
                Sound.Source src = victim instanceof Player ? Sound.Source.PLAYER : Sound.Source.HOSTILE;
                Pos p = victim.getPosition();
                SoundEffectPacket packet = new SoundEffectPacket(ts, src, (Point) p, 1.0F, 1.0F, 0L);
                if (victim instanceof Player p1) p1.sendPacketToViewers(packet);
                else victim.sendPacketToViewers(packet);
            }
        }
    }

    /**
     * 1.21.11 토템 보호 (Player.canUseTotem / LivingEntity.tryUseTotem 동일).
     * 바닐라 하드코딩 값: Regeneration II 45s, Absorption II 5s, Fire Resistance 40s.
     * DeathProtection 컴포넌트(data-driven)와 값이 정확히 일치.
     * @return 토템이 발동했으면 true
     */
    public static boolean checkTotemDeathProtection(LivingEntity victim, Damage source) {
        DamageType type = MinecraftServer.getDamageTypeRegistry().get(source.getType());
        return new io.github.togar2.pvp.feature.totem.VanillaTotemFeature().tryProtect(victim, type);
    }

    private static void die(LivingEntity victim, Damage source) {
        if (victim instanceof Player player) {
            EventDispatcher.call(new PlayerDeathEvent(player, null, null));
        } else {
            EventDispatcher.call(new EntityDeathEvent(victim));
        }
    }

    //  Tag-based tests
    private static boolean isUndead(LivingEntity target) {
        if (target == null) return false;
        String name = target.getEntityType().key().asString();
        return name.contains("zombie") || name.contains("skeleton")
                || name.contains("wither") || name.contains("phantom")
                || name.contains("drowned") || name.contains("husk")
                || name.contains("stray") || name.contains("bogged")
                || name.contains("zombified") || name.contains("wither_skeleton");
    }
    private static boolean isArthropod(LivingEntity target) {
        if (target == null) return false;
        String name = target.getEntityType().key().asString();
        // ⚠️ ENDERMITE 금지: PvP 서버는 엔드마이트를 arthropod로 취급하지 않음.
        // 자세한 사유는 DamageEnchantment#isArthropod 의 javadoc 참고.
        return name.contains("spider") || name.contains("bee")
                || name.contains("silverfish");
    }
    private static boolean isInWater(Entity entity) {
        if (entity == null || entity.getInstance() == null) return false;
        var block = entity.getInstance().getBlock(entity.getPosition());
        if (block == null) return false;
        return "minecraft:water".equals(block.key().asString());
    }
    private static boolean isOnClimbable(Entity entity) {
        if (entity == null || entity.getInstance() == null) return false;
        var block = entity.getInstance().getBlock(entity.getPosition());
        if (block == null) return false;
        String key = block.key().asString();
        return key.contains("ladder") || key.contains("vine")
                || key.contains("scaffolding") || key.contains("twisting_vines")
                || key.contains("weeping_vines") || key.contains("cave_vines");
    }

    private static boolean isAxe(ItemStack stack) {
        if (stack.isAir()) return false;
        var m = stack.material();
        if (m == null) return false;
        return m.equals(material("wooden_axe"))
                || m.equals(material("stone_axe"))
                || m.equals(material("iron_axe"))
                || m.equals(material("golden_axe"))
                || m.equals(material("diamond_axe"))
                || m.equals(material("netherite_axe"));
    }

    private static boolean isMace(ItemStack stack) {
        if (stack.isAir()) return false;
        var m = stack.material();
        return m != null && m.equals(material("mace"));
    }

    /**
     * vanilla LivingEntity.isFallFlying — 엘리트라 활공 중일 때만 true.
     * (isFlying()은 크리에이티브 비행이며 elytra와 무관)
     */
    private static boolean isFallFlying(Entity entity) {
        return entity instanceof LivingEntity living && living.isFlyingWithElytra();
    }

    private static float clamp(float value, float min, float max) {
        return Math.max(min, Math.min(max, value));
    }
}
