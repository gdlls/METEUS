# 바닐라 전투 시스템 정렬 감사 보고서 — 4차

**날짜**: 2026-06-07  
**기준 버전**: Minecraft Java 1.21.11  
**테스트 카운트**: 193 (0 실패)  
**활성 킷**: SWORD, AXE, DPOT, NPOT, UHC, SMP, MACE, CRYSTAL

---

## 이번 세션 수정 목록

### §1 ThrownPotion 스플래시 거리 계산 (핵심 수정)

**파일**: `entity/projectile/ThrownPotion.java`

**문제**: `applySplash()`가 내부 helper `getSplashDistanceSquared()`를 호출해 AABB gap 방식으로 거리를 계산했음.  
바닐라는 두 엔티티의 **발 위치(foot position)** 간 3D 유클리드 거리를 사용함:

```java
// 바닐라 1.21.11 (ThrownPotion.applySplash):
double d0 = this.distanceTo(livingentity); // foot-to-foot 3D distance
if (d0 < 4.0) {
    proximity = entity == hitEntity ? 1.0 : 1.0 - d0 / 4.0;
}
```

**수정 내용**:
- `applySplash()`를 `getPosition().distance(entity.getPosition())`로 변경 (3D 발-발 거리)
- cutoff 조건을 `distance >= 4.0`으로 명시
- hitEntity는 항상 proximity=1.0
- 비바닐라 helper `getSplashDistanceSquared()` 및 `axisGap()` 제거

**테스트**: 기존 두 AABB gap 검증 테스트 제거, 바닐라 proximity 공식 검증 테스트 2개로 교체:
- `splashPotionVanillaProximityUsesThreeDimensionalFootToFootPositionDistance`
- `splashPotionEntitiesAtFourOrMoreMetersAreExcluded`

---

### §2 WindChargeProjectile 데미지 타입 및 양 수정

**파일**: `entity/projectile/WindChargeProjectile.java`

**문제 1 (데미지 타입)**: `onHit()`에서 `DamageType.MOB_PROJECTILE` 사용.  
바닐라는 `DamageType.WIND_CHARGE` 사용.

**문제 2 (데미지 양)**: Player에게는 0 HP, 일반 몹에게는 6 HP 적용.  
바닐라는 모든 LivingEntity에 **1 HP** 동일하게 적용.

```java
// 바닐라 1.21.11 (WindChargeEntity.onHitEntity):
entity.damage(damageSources.windCharge(this, this.getOwner()), 1.0F);
```

**수정 내용**:
```java
// 수정 전
float damageAmount = (hit instanceof Player) ? 0.0f : 6.0f;
living.damage(new Damage(DamageType.MOB_PROJECTILE, getShooter(), this, null, damageAmount));

// 수정 후
living.damage(new Damage(DamageType.WIND_CHARGE, this, getShooter(), null, getDirectHitDamage()));
```

참고: `getDirectHitDamage()` static 메서드는 이미 올바르게 `1.0F`를 반환하고 있었으나 실제 코드가 이를 무시하고 있었음.

---

### §3 FireworkRocketProjectile 데미지 attribution 수정

**파일**: `entity/projectile/FireworkRocketProjectile.java`

**문제**: `Damage` 생성자 인자 순서가 역전됨.  
바닐라 패턴: `(type, projectile=direct, shooter=indirect, null, amount)`  
현재 코드: `(type, shooter, projectile, null, amount)` — reversed!

**비교**:
```java
// Arrow (올바른 패턴):
new Damage(DamageType.ARROW, this, shooter, null, damage)

// WindCharge (올바른 패턴):
new Damage(DamageType.WIND_CHARGE, this, getShooter(), null, 1.0F)

// Firework (수정 전 - wrong):
new Damage(DamageType.FIREWORKS, getShooter(), this, null, finalDamage)

// Firework (수정 후 - correct):
new Damage(DamageType.FIREWORKS, this, getShooter(), null, finalDamage)
```

영향: knock-back 방향 계산과 kill attribution (누가 킬 크레딧을 받는가)에 영향.

---

## 이전 세션 누적 완료 항목 요약

| 항목 | 파일 | 상태 |
|------|------|------|
| Explosion raycast: slab collision shape | VanillaExplosionSupplier | ✓ |
| Explosion raycast: stairs collision shape | VanillaExplosionSupplier | ✓ |
| AbstractArrow: water drag 0.6 override | AbstractArrow | ✓ |
| AbstractArrow: Enderman return fix | AbstractArrow | ✓ |
| AbstractArrow: 물 진입 시 fire/piercing 초기화 | AbstractArrow | ✓ |
| VanillaArmorFeature: bypassesResistance / bypassesEnchantments | VanillaArmorFeature | ✓ |
| VanillaCriticalFeature: SLOW_FALLING + flyingWithElytra 조건 | VanillaCriticalFeature | ✓ |
| CombatEnchantments: SWIFT_SNEAK 등록 | CombatEnchantments | ✓ |
| VanillaEnchantmentFeature: null enchant NPE 방지 | VanillaEnchantmentFeature | ✓ |
| Protection EPF 값 검증 (1/2/3/2/2 per level) | CombatEnchantments | ✓ |
| EPF clamp at 20 검증 | VanillaArmorFeature | ✓ |
| DamageTypeInfo scaling loop 검증 | DamageTypeInfo | ✓ |
| 킷 외 파일 10개 삭제 (snowball/egg/trident/fishing) | 다수 | ✓ |
| ThrownPotion lingering cloud 파라미터 검증 | ThrownPotion | ✓ |
| ThrownPotion duration scale 검증 | ThrownPotion | ✓ |

---

## 현재 알려진 편차 / 미해결 항목

### 미해결 — 구조 변경 필요

**§A 스윕 데미지 마법 이중 계산**

`VanillaSweepingFeature.applySweeping()`:
- `attack.damage()` = 기본 데미지 + 마법 보너스(샤프니스 등) + 치명타 포함
- `sweepingDamage = 1 + ratio * attack.damage()` — 마법 보너스가 이미 포함됨
- 이후 `+ enchantmentFeature.getAttackDamage(...)` 재추가 → 이중 계산

바닐라는 `ATTACK_DAMAGE` 기본 속성 값만 사용해 sweep 데미지 계산.  
수정하려면 `applySweeping()`의 API를 변경해 기본 데미지와 마법 데미지를 분리해야 함.

**§B 스윕 범위 기준**

`VanillaSweepingFeature.applySweeping()`:
- 현재: target의 bounding box를 expand해 근처 엔티티 탐색
- 바닐라: attacker (플레이어)의 bounding box를 inflate해 탐색

근거리 PvP에서는 차이가 미미하지만 엄밀히 다름.

### 미해결 — 자동화 불가

**§C 실서버 QA**

- 체감 knockback, latency, packet timing은 단위 테스트로 검증 불가
- 청크 경계 knockback 등 edge case는 실제 서버에서만 확인 가능

---

## 바닐라 정렬 신뢰도 평가

| 시스템 | 신뢰도 | 근거 |
|--------|--------|------|
| 크리티컬 히트 | ✅ 높음 | 10개 조건 모두 검증 완료 |
| 폭발 raycast (slab/stairs/waterlogged) | ✅ 높음 | collision shape 방식, 테스트 커버 |
| 폭발 데미지/knockback | ✅ 높음 | 공식 검증 완료 |
| Protection EPF 클램프 | ✅ 높음 | 테스트 검증 완료 |
| ThrownPotion 스플래시 | ✅ 높음 | position-to-position 방식으로 수정 완료 |
| WindCharge 데미지 | ✅ 높음 | 타입/양/attribution 수정 완료 |
| FireworkRocket | ✅ 높음 | attribution 수정 완료 |
| AbstractArrow | ✅ 높음 | water/enderman/piercing 수정 완료 |
| ThrownEnderpearl | ✅ 높음 | 5 HP fall damage 정확, 0 HP entity hit 정확 |
| 스윕 데미지 공식 | ⚠️ 중간 | 마법 이중 계산 이슈 존재 |
| 스윕 범위 | ⚠️ 중간 | attacker box 대신 target box 사용 |
| 실서버 QA | ❓ 미확인 | 자동화 불가 |

**전체 정렬 신뢰도: ~80%**  
(이번 세션 이전 ~65% → 3건 수정으로 향상)
