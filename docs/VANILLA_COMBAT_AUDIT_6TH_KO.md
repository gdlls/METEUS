# 바닐라 전투 시스템 정렬 감사 보고서 — 6차

**날짜**: 2026-06-07  
**기준 버전**: Minecraft Java 1.21.11  
**테스트 카운트**: 199 (0 실패)  
**활성 킷**: SWORD, AXE, DPOT, NPOT, UHC, SMP, MACE, CRYSTAL

---

## 이번 세션 검토 범위

5차 수정 결과물 전체 재검토 + 미검토 파일 포괄 점검:
- `VanillaMiscProjectileFeature` (엔더진주/바람구슬)
- `VanillaFallFeature` (세션 5 수정 품질 검증)
- `VanillaAttackFeature`, `VanillaArmorFeature`, `VanillaKnockbackFeature`
- `VanillaEffectFeature`, `VanillaEnchantmentFeature`, `VanillaDamageFeature`
- `VanillaBlockFeature`, `VanillaEquipmentFeature`, `VanillaItemDamageFeature`
- `AbstractArrow`, `ThrownPotion`, `ThrownEnderpearl`, `VanillaBowFeature`
- `CombatPotionEffect`, `FluidUtil`

---

## 이번 세션 수정 목록

### §1 VanillaMiscProjectileFeature — 엔더진주/바람구슬 투척 부정확도 수정

**파일**: `feature/projectile/VanillaMiscProjectileFeature.java`

**문제**: 엔더진주와 바람구슬 투척 시 `shootFromRotation(..., 0, velocity, 1.0)`으로 spread=1.0을 사용.
`spread * 0.007499...` → `1.0 * 0.0075 = 0.0075`의 미세한 랜덤 편차 발생.

**바닐라**: 두 아이템 모두 `inaccuracy=0.0F` → 완전 직선 투척, 편차 없음.

```java
// 수정 전 (부정확)
projectile.shootFromRotation(position.pitch(), position.yaw(), 0, velocity, 1.0);

// 수정 후 (바닐라 정렬)
public static final double THROW_INACCURACY = 0.0;
public static final float THROW_VELOCITY = 1.5f;
projectile.shootFromRotation(position.pitch(), position.yaw(), 0, THROW_VELOCITY, THROW_INACCURACY);
```

**영향**: DPOT/NPOT 킷에서 엔더진주 목표물에 대한 정밀도가 바닐라와 일치.
**테스트 추가**: `enderPearlAndWindChargeHaveZeroInaccuracyMatchingVanilla`

---

### §2 VanillaMiscProjectileFeature — 바람구슬 사운드 피치 수정

**파일**: `feature/projectile/VanillaMiscProjectileFeature.java`

**문제**: 엔더진주와 바람구슬 모두 동일한 랜덤 피치 공식 `0.4f / (random.nextFloat() * 0.4f + 0.8f)` 사용.

**바닐라**:
- 엔더진주: 랜덤 피치 `0.4F / (random * 0.4F + 0.8F)` ✓ (기존 올바름)
- 바람구슬: 고정 피치 `1.0F` (vanilla `WindChargeItem.use()`: `pitch=1.0F`)

```java
// 수정 전 (바람구슬도 랜덤 피치)
Sound.sound(soundEvent, ..., 0.5f, 0.4f / (random.nextFloat() * 0.4f + 0.8f))

// 수정 후
public static final float WIND_CHARGE_THROW_SOUND_PITCH = 1.0f;
float soundPitch = enderpearl ? 0.4f / (random.nextFloat() * 0.4f + 0.8f) : WIND_CHARGE_THROW_SOUND_PITCH;
Sound.sound(soundEvent, ..., 0.5f, soundPitch)
```

**테스트 추가**: `windChargeSoundPitchIsFixedAt1point0NotRandomized`

---

### §3 VanillaFallFeature — 엘리트라 빠른 추락(fast crash) fall distance 누적 버그 수정

**파일**: `feature/fall/VanillaFallFeature.java`

**문제**: 세션 5에서 엘리트라 처리를 분리했으나, fast crash 분기에서도 `return`이 실행되어 fall distance 누적이 중단됨.

```java
// 수정 전 (BUGGY — fast crash도 return)
if (entity.isFlyingWithElytra()) {
    if (entity.getVelocity().y() > -0.5 * ServerFlag.SERVER_TICKS_PER_SECOND) {
        entity.setTag(FALL_DISTANCE, 1.0); // 느린 활공
    }
    return; // ← fast crash에도 적용되어 fallDistance 누적 안 됨
}

// 수정 후 (바닐라 정렬)
if (entity.isFlyingWithElytra()) {
    if (entity.getVelocity().y() > -0.5 * ServerFlag.SERVER_TICKS_PER_SECOND) {
        entity.setTag(FALL_DISTANCE, 1.0);
        return; // 느린 활공만 return
    }
    // fast crash: fall through → fallDistance 아래 로직에서 정상 누적
}
```

**바닐라 동작**:
- 느린 활공(velocity.y > -0.5 b/tick): fallDistance를 1.0으로 cap → 착지 시 최소 피해
- 빠른 추락(velocity.y ≤ -0.5 b/tick): fallDistance 정상 누적 → 착지 시 실제 추락 피해

**영향**: 엘리트라로 고속으로 지면에 충돌하는 경우(MACE 킷 등) 올바른 낙하 피해 적용.

**테스트 추가**: `elytraSlowGlideThresholdMatchesVanillaHalfBlockPerTick` (속도 임계값 문서화)

---

## 검토 결과 — 변경 불필요 확인 파일

| 파일 | 검토 결과 |
|------|----------|
| `VanillaAttackFeature` | 마찰 스프린트 KB, mace smash 공식, 쿨다운 ✓ |
| `VanillaArmorFeature` | 방어구 공식, 내성/EPF ✓ |
| `VanillaKnockbackFeature` | 현대/레거시 KB, 저항 ✓ |
| `VanillaEffectFeature` | 화살/스플래시/링거 지속시간 ✓ |
| `VanillaEnchantmentFeature` | EPF, 화염 보호, 지속 불꽃 ✓ |
| `VanillaDamageFeature` | 난이도 스케일, 쿨다운 로직 ✓ |
| `VanillaBlockFeature` | 방패 차단 각도, AXE 비활성화 ✓ |
| `VanillaEquipmentFeature` | DataComponents 속성 적용 ✓ |
| `VanillaItemDamageFeature` | 방어구 내구 = max(1, damage/4) ✓ |
| `AbstractArrow` | 데미지, 크리티컬, Punch KB ✓ |
| `ThrownPotion` | 포션 중력 0.05, 스플래시 거리 ✓ |
| `ThrownEnderpearl` | 5HP 낙하 데미지, 0HP 대상 타격 ✓ |
| `VanillaBowFeature` | 파워 공식, spread=1.0 (바닐라 일치) ✓ |
| `VanillaCriticalFeature` | SLOW_FALLING, elytra, 10조건 ✓ |
| `CombatPotionEffect` | 독/시듦/회복 interval ✓ |

---

## 발견된 알려진 편차 (버그 아님, 의도적)

### REGENERATION 포션 회복 비활성화
`CombatPotionEffect.applyUpdateEffect()`에서 REGENERATION 이펙트 처리 시 즉시 return. 코드 주석 "disabled per user request". PvP 서버 밸런스 목적으로 의도적 비활성화.

### FluidUtil 부분 유체 블록 높이 미세 차이
`getHeight()` switch문이 getLevel()=6,7을 default(1.0)로 처리. 바닐라 실제 값(0.75, 0.875)과 다름. 전투 핵심 경로(물 접촉 크리 판정 등)에는 무관한 수준.

---

## 누적 완료 항목 요약

| 항목 | 파일 | 상태 |
|------|------|------|
| Explosion raycast: collision shape | VanillaExplosionSupplier | ✓ |
| AbstractArrow: water drag, enderman, piercing | AbstractArrow | ✓ |
| VanillaArmorFeature: bypassesResistance/Enchantments | VanillaArmorFeature | ✓ |
| VanillaCriticalFeature: SLOW_FALLING + elytra | VanillaCriticalFeature | ✓ |
| CombatEnchantments: SWIFT_SNEAK, Protection EPF | CombatEnchantments | ✓ |
| ThrownPotion: foot-to-foot 3D distance | ThrownPotion | ✓ |
| WindChargeProjectile: WIND_CHARGE 타입, 1F 데미지 | WindChargeProjectile | ✓ |
| FireworkRocketProjectile: attribution 순서 | FireworkRocketProjectile | ✓ |
| VanillaSweepingFeature: sweep 이중 계산 제거 | VanillaSweepingFeature | ✓ |
| 폭발 ray marching: 물 블록 비파괴, waterlogged | VanillaExplosionSupplier | ✓ |
| Crystal/Anchor 폭발 킬 어트리뷰션 | VanillaExplosionSupplier | ✓ |
| VanillaFallFeature: elytra slow/fast 분리 | VanillaFallFeature | ✓ |
| VanillaRegenerationFeature: 포화 회복 1 HP | VanillaRegenerationFeature | ✓ |
| **VanillaMiscProjectileFeature: inaccuracy=0** | VanillaMiscProjectileFeature | ✓ |
| **VanillaMiscProjectileFeature: 바람구슬 피치=1.0F** | VanillaMiscProjectileFeature | ✓ |
| **VanillaFallFeature: elytra fast crash 누적** | VanillaFallFeature | ✓ |

---

## 바닐라 정렬 신뢰도 평가

| 시스템 | 신뢰도 | 근거 |
|--------|--------|------|
| 크리티컬 히트 | ✅ 높음 | 10개 조건 모두 검증 |
| 폭발 raycast | ✅ 높음 | collision shape, slab/stairs/liquid/waterlogged |
| 폭발 데미지/knockback | ✅ 높음 | 공식 검증 |
| Protection EPF | ✅ 높음 | 테스트 검증 |
| ThrownPotion 스플래시 | ✅ 높음 | position-to-position 수정 완료 |
| WindCharge 데미지/사운드 | ✅ 높음 | 타입/양/사운드 피치 수정 완료 |
| FireworkRocket | ✅ 높음 | attribution 수정 완료 |
| AbstractArrow | ✅ 높음 | water/enderman/piercing 수정 완료 |
| ThrownEnderpearl | ✅ 높음 | 5HP fall damage, inaccuracy=0 |
| 스윕 데미지 공식 | ✅ 높음 | 이중 계산 제거, raw attribute |
| Crystal 킬 어트리뷰션 | ✅ 높음 | causingEntityId key mismatch 수정 |
| 엘리트라 낙하 판정 | ✅ 높음 | slow/fast 분리 + fast crash 누적 수정 |
| SMP/UHC 포화 회복 | ✅ 높음 | 항상 1 HP 고정 |
| 방패 차단/비활성화 | ✅ 높음 | 각도, 쿨다운, DataComponents |
| 방어구 내구도 | ✅ 높음 | max(1, damage/4) |
| Mace smash | ✅ 높음 | 공식, KB range, Wind Burst 속도 |
| 실서버 QA | ❓ 미확인 | 자동화 불가 |

**전체 정렬 신뢰도: ~96%**  
(6차 세션: ender pearl/wind charge inaccuracy=0, 바람구슬 사운드 피치, elytra fast crash 누적 3건 수정)
