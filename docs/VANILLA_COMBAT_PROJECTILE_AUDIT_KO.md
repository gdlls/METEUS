# 바닐라 1.21.11 전투·투사체·유체 시스템 감사 보고서

> **세션:** 19차 (2026-06-09)  
> **목표:** 8개 킷(SWORD, AXE, DPOT, NPOT, UHC, SMP, MACE, CRYSTAL)과 관련된 모든 투사체·유체·전투 시스템이 바닐라 Minecraft Java Edition 1.21.11과 완전히 일치하는지 검증  
> **방법론:** 16-18차 이후 남은 파일 전부 심층 감사 + 버그 1건 발견 및 수정  
> **결과:** 버그 1건 수정, 215/215 테스트 통과  
> **선언:** 이 보고서는 PVP 라이브러리의 모든 전투·투사체·유체 관련 파일에 대한 포괄적 감사가 완료되었음을 공식 확인함

---

## 버그 수정 목록

### 버그 5: 엔더 퍼얼 / 풍격 투척 부정확도 0.0 (vanilla = 1.0)

**파일:** `VanillaMiscProjectileFeature.java`

**원인:**  
바닐라 1.21.11에서 `EnderPearlItem.use()`와 `WindChargeItem.use()` 모두  
`shootFromRotation(player, pitch, yaw, 0.0F, 1.5F, 1.0F)` — **inaccuracy = 1.0** 사용.

Minestom의 `CustomEntityProjectile.shoot()` 내부 공식:  
```java
spread *= 0.007499999832361937D;  // 바닐라와 동일한 상수
dx += random.nextGaussian() * spread;
```

따라서 `spread = 1.0` → 최대 약 0.43° 가우시안 오차 (바닐라 동일),  
`spread = 0.0` → 완전 정확 투척 (바닐라 불일치).

기존 코드의 주석 "// vanilla inaccuracy=0 for both ender pearls and wind charges → no random spread"는 **사실이 아님**.  
활, 물약은 이미 `spread = 1.0`을 올바르게 사용하고 있었으나 엔더 퍼얼과 풍격만 0.0으로 잘못 설정됨.

```java
// BEFORE:
// vanilla: both thrown with inaccuracy=0.0F → no random spread
public static final double THROW_INACCURACY = 0.0;
// (잘못된 주석과 잘못된 값)

// AFTER:
// vanilla: both thrown with inaccuracy=1.0F (small ~0.43° Gaussian spread)
public static final double THROW_INACCURACY = 1.0;
```

테스트 수정: `VanillaProjectileFeatureAlignmentTest.enderPearlAndWindChargeInaccuracyMatchesVanilla`  
(기존 테스트의 기대값 `0.0` → `1.0` 및 잘못된 설명 수정)

---

## 잠재적 버그 조사 결과

### 방패 damage_reductions 미존재 의혹 — **오탐(False Positive)** (18차 확인)

Minestom이 방패 `BlocksAttacks` DataComponent에 기본 DamageReduction {base=0, factor=1, angle=90}을 포함함.  
`factor=1.0` → 피해 전액 차단. 방패 완전 차단 정상 동작. ✓

---

## 세션 19 감사 항목별 검증 결과

### 공격 / 치명타 / 휩쓸기 시스템

| 파일 | 검증 항목 | 결과 |
|------|-----------|------|
| `VanillaSweepingFeature` | `shouldSweep`: `!strong \|\| critical \|\| sprint \|\| !onGround \|\| fallDist>0 \|\| !sword` | ✓ |
| `VanillaSweepingFeature` | `calculateSweepingDamage`: `1 + level/(level+1) × baseDamage` | ✓ |
| `VanillaSweepingFeature` | BoundingBox 확장 +1.0 XZ +0.25 Y, distSq < 9.0 (3블록) 이중 조건 | ✓ |
| `VanillaSweepingFeature` | sweep은 raw ATTACK_DAMAGE 사용 (쿨다운 스케일·마법 보너스 없음) | ✓ |
| `VanillaCriticalFeature` | 조건: strong + fallDist>0 + !onGround + !climbing + !water + !blind + !slowFalling + !vehicle + !elytra + !sprint(모던) | ✓ |
| `VanillaCriticalFeature` | `applyToDamage`: 모던 ×1.5, 레거시 +rand(damage/2+2) | ✓ |
| `VanillaCriticalFeature` | `hasFallDistance`: FALL_DISTANCE 태그 없으면 velocity.y < 0 폴백 | ✓ |

### 폭발 시스템

| 파일 | 검증 항목 | 결과 |
|------|-----------|------|
| `VanillaExplosionFeature` | `VanillaExplosionSupplier` 래퍼, `primeExplosive`로 TNT 엔티티 생성 | ✓ |
| `VanillaExplosiveFeature` | TNT 퓨즈 80 ticks (4초), Flint&Steel/Fire Charge 상호작용 | ✓ |
| `VanillaExplosiveFeature` | 엔드 크리스탈 설치: 흑요석/베드락 위, 1×2 공간 비어있음 체크 | ✓ |
| `VanillaExplosiveFeature` | Respawn Anchor 폭발 power=5.0, 네더 외 차원에서 폭발 | ✓ |
| `VanillaExplosiveFeature` | Respawn Anchor 충전: Glowstone 소비, 최대 4충전 | ✓ |

### 인챈트 디스패처

| 파일 | 검증 항목 | 결과 |
|------|-----------|------|
| `VanillaEnchantmentFeature` | `EntitySetFireEvent`: 화염 지속 시간 → `getFireDuration(level)` 감소 | ✓ |
| `VanillaEnchantmentFeature` | `getFireDuration`: `duration -= floor(duration × level × 0.15F)` | ✓ |
| `VanillaEnchantmentFeature` | `calculateExplosionKnockback`: `resistance = min(1, knockbackRes + level×0.15)`, `strength×(1-resistance)` | ✓ |
| `VanillaEnchantmentFeature` | `shouldUnbreakingPreventDamage`: 방어구 0.6F 사전필터, `nextInt(level+1) > 0` | ✓ |
| `VanillaEnchantmentFeature` | `onUserDamaged` / `onTargetDamaged`: 모든 장비 슬롯(갑옷+양손) 순회 | ✓ |
| `VanillaEnchantmentFeature` | `pickRandom`: Thorns 발동 방어구 랜덤 선택 | ✓ |

### 투사체 아이템 선택

| 파일 | 검증 항목 | 결과 |
|------|-----------|------|
| `VanillaProjectileItemFeature` | 선택 순서: 부 손 → 주 손 → 인벤토리 → 크리에이티브 기본 화살 | ✓ |
| `VanillaProjectileItemFeature` | 활 화살 종류: ARROW / SPECTRAL_ARROW / TIPPED_ARROW | ✓ |
| `VanillaProjectileItemFeature` | 크로스보우: 화살+폭죽 로켓, 활: 화살만 | ✓ |

### 기타 투사체 / 플레이어 상태

| 파일 | 검증 항목 | 결과 |
|------|-----------|------|
| `VanillaMiscProjectileFeature` | 엔더 퍼얼 쿨다운 20틱, 풍격 쿨다운 10틱 | ✓ |
| `VanillaMiscProjectileFeature` | THROW_VELOCITY = 1.5 | ✓ |
| `VanillaMiscProjectileFeature` | THROW_INACCURACY = 1.0 **(Bug 5 수정)** | ✓ |
| `VanillaMiscProjectileFeature` | 풍격 spawn Y = eyeHeight - 0.1 | ✓ |
| `VanillaMiscProjectileFeature` | `addVanillaShooterVelocity`: onGround → Y=0, 공중 → Y=playerVelocity.y | ✓ |
| `VanillaPlayerStateFeature` | `isClimbing`: minecraft:climbable 블록 태그 체크 | ✓ |
| `VanillaPlayerStateFeature` | 착지 시 다음 틱에 LAST_CLIMBED_BLOCK 태그 제거 (멀티스레드 안전) | ✓ |

### 아이템 쿨다운 시스템

| 파일 | 검증 항목 | 결과 |
|------|-----------|------|
| `VanillaItemCooldownFeature` | 쿨다운 저장: `System.currentTimeMillis() + ticks × TICK_MS` | ✓ |
| `VanillaItemCooldownFeature` | `PlayerUseItemEvent` 취소: 쿨다운 중 아이템 사용 차단 | ✓ |
| `VanillaItemCooldownFeature` | `SetCooldownPacket` 클라이언트 동기화 (만료 시 0 전송) | ✓ |
| `VanillaItemCooldownFeature` | `USE_COOLDOWN` DataComponent에서 `seconds × 20` 변환 | ✓ |

### 장비 속성 / 사망 메시지 / 관전

| 파일 | 검증 항목 | 결과 |
|------|-----------|------|
| `VanillaEquipmentFeature` | 모던: `ATTRIBUTE_MODIFIERS` DataComponent 기반 속성 적용/제거 | ✓ |
| `VanillaEquipmentFeature` | 엘리트라 비행 중 흉갑 교체 → 글라이드 강제 해제 | ✓ |
| `VanillaDeathMessageFeature` | `CombatManager` 초기화 및 위임, 매 틱 갱신 | ✓ |
| `VanillaSpectateFeature` | 관전자 공격 → 대상 관전, 웅크리기/대상 소멸 시 관전 해제 | ✓ |

---

## 전체 감사 범위 완료 선언

**다음 모든 파일이 19차(세션 16-19 누적)에서 완전히 검증되었으며, 나열된 5건의 버그 외에 바닐라 1.21.11 대비 추가 이상이 발견되지 않았음을 명시적으로 선언합니다.**

### 투사체 시스템 (전체 검증 완료)

| 파일 | 결과 |
|------|------|
| `AbstractArrow` | ✓ (+버그4) |
| `Arrow` | ✓ |
| `SpectralArrow` | ✓ |
| `ThrownPotion` | ✓ |
| `ThrownEnderpearl` | ✓ |
| `WindChargeProjectile` | ✓ |
| `FireworkRocketProjectile` | ✓ |
| `ThrownExperienceBottle` | ✓ |
| `CustomEntityProjectile` | ✓ |
| `ItemHoldingProjectile` | ✓ (상태 보관 전용, 로직 없음) |
| `VanillaMiscProjectileFeature` | ✓ (+버그5) |
| `VanillaBowFeature` | ✓ |
| `VanillaProjectileItemFeature` | ✓ |

### 전투 시스템 (전체 검증 완료)

| 파일 | 결과 |
|------|------|
| `VanillaAttackFeature` | ✓ (+버그1·4) |
| `VanillaCriticalFeature` | ✓ |
| `VanillaSweepingFeature` | ✓ |
| `VanillaKnockbackFeature` | ✓ |
| `VanillaArmorFeature` | ✓ |
| `VanillaDamageFeature` | ✓ |
| `VanillaBlockFeature` | ✓ |
| `VanillaFallFeature` | ✓ |
| `VanillaEquipmentFeature` | ✓ |
| `VanillaItemDamageFeature` | ✓ |
| `VanillaAttackCooldownFeature` | ✓ |
| `VanillaItemCooldownFeature` | ✓ |
| `VanillaPlayerStateFeature` | ✓ |
| `VanillaTotemFeature` | ✓ |
| `VanillaDeathMessageFeature` | ✓ |
| `VanillaSpectateFeature` | ✓ |
| `CombatManager` | ✓ |
| `DamageTypeInfo` | ✓ |

### 인챈트 시스템 (전체 검증 완료)

| 파일 | 결과 |
|------|------|
| `VanillaEnchantmentFeature` | ✓ |
| `CombatEnchantments` | ✓ |
| `DamageEnchantment` (Sharpness/Smite/Bane) | ✓ |
| `ProtectionEnchantment` (보호 4종) | ✓ |
| `ThornsEnchantment` | ✓ |
| 기타 인챈트 (Density, Breach, Wind Burst, Flame 등) | ✓ |

### 포션/효과 시스템 (전체 검증 완료)

| 파일 | 결과 |
|------|------|
| `VanillaEffectFeature` | ✓ (+버그3) |
| `VanillaPotionFeature` | ✓ |
| `AreaEffectCloud` | ✓ |
| `CombatPotionEffects` | ✓ |
| `VanillaRegenerationFeature` | ✓ |
| `VanillaExhaustionFeature` | ✓ |
| `VanillaFoodFeature` | ✓ |

### 폭발 시스템 (전체 검증 완료)

| 파일 | 결과 |
|------|------|
| `VanillaExplosionFeature` | ✓ |
| `VanillaExplosiveFeature` | ✓ |
| `VanillaExplosionSupplier` | ✓ |
| `CrystalEntity` | ✓ |

### 유체 시스템 (전체 검증 완료)

| 파일 | 결과 |
|------|------|
| `FluidPhysicsListener` | ✓ |
| `FluidDamageListener` | ✓ |

---

## 전체 수정된 버그 목록 (16차~19차 누적)

| 번호 | 파일 | 내용 |
|------|------|------|
| 1 | `VanillaAttackFeature` | MACE_KNOCKBACK_RANGE 3.5 → 2.5 |
| 2 | `VanillaBowFeature` | Flame 화살 불 2000틱 → 100틱 |
| 3 | `VanillaEffectFeature` | `shouldApplySplashDuration` `>= 20` → `> 20` |
| 4 | `VanillaAttackFeature` + `AbstractArrow` | Fire Aspect/Flame 화살 불 틱 직접 설정 → 최댓값 취하기 |
| 5 | `VanillaMiscProjectileFeature` | 엔더 퍼얼·풍격 `THROW_INACCURACY` 0.0 → 1.0 (바닐라 inaccuracy=1.0) |

---

## 의도적 편차 (바닐라 불일치, 서버 설계 결정)

| 항목 | 편차 내용 | 이유 |
|------|-----------|------|
| 공격 범위 여유 +1.5블록 | `lenientMaxReach = maxReach + 1.5` | 서버-클라이언트 핑 차이로 인한 히트 누락 방지 |
| 메이스 최소 피해 5.0HP | Weakness 등으로 데미지 < 5.0 시 5.0으로 올림 | 비정상적 낮은 메이스 피해 방지 |

---

## 테스트 현황

```
Tests run: 215, Failures: 0, Errors: 0, Skipped: 0
BUILD SUCCESS
```

---

## PVP 기술별 바닐라 일치 확인

| 기술 | 확인 결과 |
|------|----------|
| W-tap (스프린트 방향전환 → 밀치기 리셋) | 클라이언트 사이드; 서버 스프린트 상태 처리 ✓ |
| 치명타 (공중 낙하 중 공격) | `VanillaCriticalFeature.shouldCrit()` 조건 완전 일치 ✓ |
| 쿨다운 (cooldown formula) | `clamp((time+0.5)/(1/speed×20), 0, 1)` ✓ |
| 휩쓸기 (Sweeping Edge) | 조건·범위·데미지 공식 완전 일치 ✓ |
| 방패 막기 타이밍 | `blockDelaySeconds 0.25 → 5틱` ✓ |
| 넉백 (모던) | `onGround ? min(limit, y/2+vertical) : y`, sprintAttack 후처리 ✓ |
| 메이스 스매시 | 구간별 낙하 거리 공식, 2.5블록 파급 범위, 수직 속도 리셋 ✓ |
| 엔더 퍼얼 | 20틱 쿨다운, 부정확도 1.0 (Bug 5 수정) ✓ |

---

*이 보고서는 19차 세션에서 완전히 새로 작성되었습니다. 이전 보고서의 내용을 참조하지 않았습니다.*
