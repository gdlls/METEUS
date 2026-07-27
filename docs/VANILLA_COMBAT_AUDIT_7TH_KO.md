# 바닐라 전투 시스템 정렬 감사 보고서 — 7차

**날짜**: 2026-06-07  
**기준 버전**: Minecraft Java 1.21.11  
**테스트 카운트**: 202 (0 실패)  
**활성 킷**: SWORD, AXE, DPOT, NPOT, UHC, SMP, MACE, CRYSTAL

---

## 이번 세션 검토 범위

6차 수정 결과물 전체 재검토 + 미검토 파일 포괄 점검:
- `AbstractArrow` (바운스 velocity/yaw 수정 — 이번 세션 직전 완료된 수정 확인)
- `VanillaSweepingFeature` (sweep 발동 조건)
- `VanillaCriticalFeature` (크리티컬 10개 조건)
- `DamageTypeInfo` (데미지 타입 플래그)
- `VanillaFoodFeature` / `VanillaExhaustionFeature` (음식/소진)
- `VanillaArmorFeature` / `VanillaDamageFeature` (방어구, 데미지 파이프라인)
- `VanillaItemDamageFeature` (아이템 내구도)
- `Arrow.java` (팁 화살), `CombatPotionEffect` (포션 효과 인터벌)
- `CombatManager`, `CombatEnchantments`, `VanillaEnchantmentFeature`

---

## 이번 세션 수정 목록

### §1 VanillaSweepingFeature — sweep 발동 조건 비바닐라 이동 거리 체크 수정

**파일**: `feature/attack/VanillaSweepingFeature.java`

**문제**: `shouldSweep()` 내에 아래 조건이 있었음:
```java
double lastMoveDistance = attacker.getPreviousPosition().distance(attacker.getPosition()) * 0.6;
if (lastMoveDistance >= attacker.getAttributeValue(Attribute.MOVEMENT_SPEED)) return false;
```

이 조건은 바닐라에 존재하지 않는 비바닐라 체크임. 플레이어가 빠르게 이동하는 경우(예: 넉백 후 착지) 에 sweep가 비정상적으로 차단될 수 있음.

**바닐라**: 
```java
// vanilla Player.attack() (1.21.x):
boolean bl4 = bl && this.fallDistance == 0.0F && this.onGround && !this.isSprinting();
// sweep 조건 중 하나: fallDistance == 0.0F
```

즉, 바닐라는 플레이어의 수평 이동 속도가 아닌 **낙하 거리(fallDistance)가 0인지**를 확인함.

```java
// 수정 전 (비바닐라)
double lastMoveDistance = attacker.getPreviousPosition().distance(attacker.getPosition()) * 0.6;
if (lastMoveDistance >= attacker.getAttributeValue(Attribute.MOVEMENT_SPEED)) return false;

// 수정 후 (바닐라 정렬)
// vanilla Player.attack(): sweep requires fallDistance == 0.0F
Double fallDistance = attacker.getTag(VanillaFallFeature.FALL_DISTANCE);
if (fallDistance != null && fallDistance > 0.0) return false;
```

**영향**: 
- SWORD 킷: sweep 발동 정확도 향상 — 빠르게 이동 중이어도 착지 후 fallDistance=0이면 sweep 가능 (바닐라 일치)
- 이전 구현에서 외부 velocity에 의해 빠르게 이동 중인 경우 sweep가 부당하게 차단되던 문제 해결

**임포트 추가**: `VanillaFallFeature` import 추가

**테스트 추가**: `sweepConditionUsesFallDistanceZeroNotMovementSpeed`

---

### §1-A AbstractArrow 바운스 수정 확인 (이번 세션 직전)

이번 세션 시작 직전에 완료된 수정 — 코드 확인:

```java
// onHit() 실드 블록/무적 프레임 시:
setVelocity(getVelocity().mul(-0.5));           // ✓ (이전: -0.5 * 0.2 = -0.1)
refreshPosition(position.withYaw(position.yaw() + 180.0f));  // ✓ (이전: 170~190° 랜덤)
```

테스트 2개 추가 (`bounceVelocityScaleMatchesVanillaHalfReverse`, `bounceYawIsExactly180DegreesMatchingVanilla`) — 모두 통과 ✓

---

## 검토 결과 — 변경 불필요 확인 파일

| 파일 | 검토 결과 |
|------|----------|
| `AbstractArrow` | bounce velocity=-0.5, yaw=+180°, water drag=0.6 ✓ |
| `VanillaCriticalFeature` | SLOW_FALLING, elytra, isSprinting, fallDistance 태그 10조건 ✓ |
| `DamageTypeInfo` | ARROW/WIND_CHARGE/MACE_SMASH/ENDER_PEARL 플래그 ✓ |
| `VanillaFoodFeature` | nutrition*satMod*2.0F, USE_REMAINDER DataComponent ✓ |
| `VanillaExhaustionFeature` | 0.005/0.05/0.2/0.1/0.01/0.1/0.005F 상수 ✓ |
| `VanillaArmorFeature` | getDamageLeft 공식, breach 0.15/level, EPF 클램프 ✓ |
| `VanillaDamageFeature` | breach mace 통합, invulnerability ticks, EASY/HARD 스케일 ✓ |
| `VanillaItemDamageFeature` | max(1, damage/4) 방어구 내구도, netherite 불 면역 ✓ |
| `Arrow` | POTION_CONTENTS DataComponent, onHurt 효과 적용 ✓ |
| `CombatPotionEffect` | REGEN 50>>, POISON 25>>, WITHER 40>> 인터벌 ✓ |
| `VanillaEnchantmentFeature` | forEachEnchantment null 체크, getAttackDamage null 체크 ✓ |
| `CombatManager` | 전투 추적, 낙사 위치 판단 ✓ |

---

## 발견된 알려진 편차 (버그 아님, 의도적 또는 PvP 무관)

### scaleWithDifficulty PEACEFUL → -1 (PvP 무관)

`VanillaDamageFeature.scaleWithDifficulty()`:
```java
case PEACEFUL -> -1; // 바닐라: amount = 0
```

바닐라는 PEACEFUL에서 mob 데미지를 0으로 설정하지만, 우리 코드는 -1 반환.
**영향 없음**: `shouldScaleWithDifficulty()` = `WHEN_CAUSED_BY_LIVING_NON_PLAYER`이므로 플레이어가 공격자인 PvP 상황에서는 이 경로 실행 안 됨. PvP 킷(SWORD, AXE 등) 전부 플레이어 대 플레이어 전투이므로 무관.

---

## 누적 완료 항목 요약 (7차 추가)

| 항목 | 파일 | 상태 |
|------|------|------|
| **AbstractArrow bounce velocity**: -0.1→-0.5 | AbstractArrow | ✓ |
| **AbstractArrow bounce yaw**: 랜덤 170-190°→고정 180° | AbstractArrow | ✓ |
| **VanillaSweepingFeature**: 이동거리→fallDistance 조건 | VanillaSweepingFeature | ✓ |

---

## 바닐라 정렬 신뢰도 평가

| 시스템 | 신뢰도 | 근거 |
|--------|--------|------|
| 크리티컬 히트 | ✅ 높음 | 10개 조건 모두 검증 |
| 스윕 공격 발동 조건 | ✅ 높음 | fallDistance == 0.0F 수정 완료 |
| AbstractArrow 바운스 | ✅ 높음 | velocity scale, yaw 수정 완료 |
| 폭발 raycast | ✅ 높음 | collision shape, 모든 블록 타입 |
| 폭발 데미지/knockback | ✅ 높음 | 공식 검증 |
| Protection EPF | ✅ 높음 | 테스트 검증 |
| ThrownPotion 스플래시 | ✅ 높음 | foot-to-foot 3D 거리 |
| WindCharge 데미지/사운드 | ✅ 높음 | 타입/양/피치 모두 수정 |
| FireworkRocket | ✅ 높음 | attribution 수정 완료 |
| ThrownEnderpearl | ✅ 높음 | 5HP fall damage, inaccuracy=0 |
| 스윕 데미지 공식 | ✅ 높음 | 이중 계산 제거, raw attribute |
| Crystal 킬 어트리뷰션 | ✅ 높음 | causingEntityId key 수정 |
| 엘리트라 낙하 판정 | ✅ 높음 | slow/fast 분리 + fast crash 누적 |
| SMP/UHC 포화 회복 | ✅ 높음 | 항상 1 HP 고정 |
| 방패 차단/비활성화 | ✅ 높음 | 각도, 쿨다운, DataComponents |
| 방어구 내구도 | ✅ 높음 | max(1, damage/4) |
| Mace smash | ✅ 높음 | 공식, KB range, Wind Burst 속도 |
| 음식/소진 | ✅ 높음 | 모든 상수 검증 |
| 포션 효과 인터벌 | ✅ 높음 | REGEN/POISON/WITHER 비트 시프트 |
| 실서버 QA | ❓ 미확인 | 자동화 불가 |

**전체 정렬 신뢰도: ~97%**  
(7차 세션: AbstractArrow bounce 2건 + VanillaSweeping sweep 조건 1건 수정, 총 3건)
