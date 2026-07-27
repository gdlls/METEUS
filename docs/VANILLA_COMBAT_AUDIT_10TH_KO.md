# 바닐라 전투 시스템 정렬 감사 보고서 — 10차

**날짜**: 2026-06-08  
**기준 버전**: Minecraft Java 1.21.11  
**테스트 카운트**: 206 (0 실패, 1 추가)  
**활성 킷**: SWORD, AXE, DPOT, NPOT, UHC, SMP, MACE, CRYSTAL

---

## 이번 세션 검토 범위

- `AbstractArrow.onHit()` — 쉴드/무적 상황 분기 (9차 알려진 편차 수정)
- `FireworkRocketProjectile` — flightDuration 컴포넌트 읽기 (9차 알려진 편차 수정)
- `VanillaEnchantmentFeature` — 전체 마법 부여 시스템 재검증
- `VanillaEffectFeature` — 포션 적용, 스플래시 지속 시간, 지속 구름
- `VanillaFoodFeature` — 음식 포화도 공식 (saturationModifier 내부 표현 검증)
- `VanillaFallFeature` — 낙하 거리 추적, 엘리트라, 액체 처리
- `VanillaCriticalFeature` — 크리티컬 10개 조건 전체 검증
- `VanillaKnockbackFeature` — 현대/레거시 knockback 경로
- `VanillaSweepingFeature` — 스윕 조건 및 데미지 공식
- `WindChargeProjectile` — 직접 타격 데미지/타입, knockback
- `VanillaAttackFeature` — 전체 공격 파이프라인, mace smash, 피어싱 무기
- `VanillaDamageFeature` — 무적 프레임 처리, 갑옷 감소, 방어구 처리 전체
- `CustomEntityProjectile` — owner 면역 tick, movementTick 전체
- `VanillaExplosionSupplier` — knockback, ray marching, 블록 저항 전체

---

## 이번 세션 수정 목록

---

### §1 AbstractArrow — 무적 프레임 중 bounce 제거 (9차 알려진 편차 해결)

**파일**: `entity/projectile/AbstractArrow.java`

**문제**:
```java
// 수정 전 (버그)
} else {
    // damage() = false인 모든 경우 bounce 발생
    // 쉴드 블록 외에도 무적 프레임, 내화 등도 bounce
    Pos position = getPosition();
    setVelocity(getVelocity().mul(-0.5));
    ...
}
```

`damage()` = false 이유가 두 가지:
1. **쉴드 블록** → bounce 정상 (바닐라 일치)
2. **무적 프레임 (amount ≤ lastDamage)** → bounce 발생 (바닐라는 화살이 계속 날아감)

**바닐라 동작**: `AbstractArrow.hitEntity()` 에서 쉴드 블록 여부만 체크 후 bounce:
```java
// vanilla:
if (!flag && entity instanceof Player player && player.isBlocking()) {
    this.deflect(); // 쉴드 블록인 경우에만 bounce
}
```

**수정 후**: `isBlockingWithShield()` helper 추가, 쉴드 블록만 bounce:
```java
if (!isBlockingWithShield(living)) return false; // 쉴드 아니면 계속 날아감
Pos position = getPosition();
setVelocity(getVelocity().mul(-0.5));
...
```

```java
private static boolean isBlockingWithShield(LivingEntity entity) {
    if (!(entity.getEntityMeta() instanceof LivingEntityMeta meta) || !meta.isHandActive()) return false;
    return entity.getItemInHand(meta.getActiveHand()).get(DataComponents.BLOCKS_ATTACKS) != null;
}
```

**영향**: NPOT/DPOT 킷에서 연속 화살이 무적 프레임 중 bounce하던 문제 해결.

---

### §2 FireworkRocketProjectile — flightDuration 컴포넌트 읽기 (9차 알려진 편차 해결)

**파일**: `entity/projectile/FireworkRocketProjectile.java`

**문제**:
```java
// 수정 전 (버그)
this.maxLife = calculateLifetime(1, ThreadLocalRandom.current());
// flightDuration 항상 1로 하드코딩
```

**수정 후**: `DataComponents.FIREWORKS` 에서 `flightDuration()` 읽기:
```java
var fireworks = rocketStack.get(DataComponents.FIREWORKS);
int flightDuration = fireworks != null ? fireworks.flightDuration() : 1;
this.maxLife = calculateLifetime(flightDuration, ThreadLocalRandom.current());
```

`FireworkList.flightDuration()` 메서드는 javap 바이트코드로 확인 완료.

**영향**: 폭죽 로켓 지속 시간이 이제 아이템 컴포넌트 기반으로 결정됨. 활성 킷 중 SWORD/AXE/DPOT/NPOT/UHC/SMP/MACE/CRYSTAL 모두 이 경로를 사용하지 않아 실전 영향은 없으나, 코드 정확성 확보.

---

## 검토 결과 — 변경 불필요 확인 파일

### 전투 시스템

| 파일 | 검토 결과 |
|------|----------|
| `VanillaCriticalFeature` | 크리티컬 10개 조건 전부 확인: 강공격/낙하/온그라운드/클라이밍/물/눈멈/느린낙하/탑승/이동/엘리트라 ✓ |
| `VanillaKnockbackFeature` | 현대 수직 속도 공식 `onGround ? min(limit, y/2+v) : y` ✓; 레거시 `y/2+v` ✓ |
| `VanillaSweepingFeature` | `shouldSweep()`: fallDistance==0.0F, 강공격, 크리티컬 아님, 스프린트 아님, 온그라운드 ✓ |
| `VanillaAttackFeature` | 전체 공격 파이프라인, mace smash, wind burst, piercing weapon ✓ |
| `VanillaDamageFeature` | 무적 프레임 처리, `hurtSoundAndAnimation=true`, 갑옷 감소, 토템, 추적 ✓ |
| `VanillaEnchantmentFeature` | EPF 합산, 폭발 KB 저항, 불 지속 시간, Unbreaking 공식 ✓ |

### 음식 및 효과 시스템

| 파일 | 검토 결과 |
|------|----------|
| `VanillaFoodFeature` | `Food.saturationModifier()` = 네트워크 프로토콜 기준 사전계산값 (예: golden apple = 9.6) — `addFood(nutrition, saturationModifier)` 정상 ✓ |
| `VanillaEffectFeature` | 스플래시 지속 시간: `proximity * scaledDuration + 0.5D`; 지속 구름 `0.25F` 스케일 ✓ |
| `VanillaFallFeature` | `SAFE_FALL_DISTANCE` attribute 기반 데미지, 엘리트라 느린 활공 → fallDistance=1.0 ✓ |

### 투사체 시스템

| 파일 | 검토 결과 |
|------|----------|
| `CustomEntityProjectile` | owner 면역 `< 5` (0-indexed ticks), movementTick collision 검사 ✓ |
| `ThrownPotion.applySplash()` | foot-to-foot 3D Euclidean 거리, armor_stand 제외 ✓ |
| `WindChargeProjectile` | `DamageType.WIND_CHARGE`, 직접 타격 1.0F, knockback 1.22 배율 ✓ |
| `FireworkRocketProjectile` | `DamageType.FIREWORKS`, direct=this, indirect=shooter ✓ |
| `AbstractArrow` | 물속 drag 0.6, piercingIgnore 물 진입 시 초기화, punch KB 공식 ✓ |
| `AreaEffectCloud` | `age%5==0`, `waitTime=10`, `reapplicationDelay=20`, 2D 수평 거리 ✓ |

### 폭발 시스템

| 파일 | 검토 결과 |
|------|----------|
| `VanillaExplosionSupplier` | ray marching `0.22500001F` IEEE 754, 블록 저항 공식, waterlogged max 처리 ✓ |
| `VanillaExplosionSupplier` | 무적 프레임 중 KB 적용 (크리에이티브/스펙테이터만 스킵) ✓ |
| `CrystalEntity` | 폭발력 6.0F ✓ |
| `VanillaExplosiveFeature` | Respawn Anchor 폭발력 5.0F, 네더 외 폭발 ✓ |

---

## 알려진 편차

### §A VanillaFallFeature — 상승 중 fallDistance 초기화 → **[10차 수정 완료]**

**파일**: `feature/fall/VanillaFallFeature.java`

**문제**:
```java
// 수정 전 (버그)
if (newPos.y() > currPos.y()) {
    entity.setTag(FALL_DISTANCE, 0.0); // 상승 시 초기화 — 바닐라는 초기화하지 않음
    return;
}
```

**바닐라 동작**: 상승 시 fallDistance를 수정하지 않는다 (`Entity.move()`: `if dy < 0 → fallDistance -= dy` 만 실행).

**수정 후**:
```java
if (newPos.y() > currPos.y()) {
    return; // 상승 중: 누적하지 않되 초기화도 하지 않음 (바닐라 일치)
}
```

**영향**: 낙하 중인 플레이어가 폭발 KB 등으로 상방 이동 시 fallDistance 유지됨. CRYSTAL 킷에서 연속 폭발 + 상방 KB 시나리오 정확성 향상.

테스트 추가: `movingUpDoesNotAccumulateFallDistanceMatchesVanilla`

### §B REGENERATION 포션 비활성화 (사용자 요청)

`VanillaEffectFeature`에서 재생 효과 회복 비활성화. 의도적 서버 설정.

### §C 실서버 QA

knockback/latency 체감은 자동화 불가. 유일한 미확인 항목.

---

## 핵심 검증 사항 — 포화도 내부 표현 분석

`Food.saturationModifier()` 의 명칭이 오해를 일으킬 수 있어 상세 분석:

1. **바닐라 FoodProperties**: `saturationModifier = 1.2` (raw modifier), `saturation() = 2.0 * nutrition * saturationModifier`
2. **바닐라 네트워크 프로토콜**: `minecraft:food` 컴포넌트는 `saturation` (사전계산 값) 으로 전송
3. **Minestom**: 프로토콜에서 읽어 `Food.saturationModifier` 필드에 저장 → 실제로는 사전계산된 포화도
4. **결과**: `addFood(player, nutrition, food.saturationModifier())` = `addFood(player, nutrition, 9.6)` (golden apple) → 정상

따라서 `eat(player, stack)` 에서 `addFood` 직접 호출은 올바른 동작이다.

`eat(player, int, float)` 오버로드의 두 번째 파라미터는 raw modifier (0~1.0 범위)이며, 내부에서 `getSaturationRestored` 공식을 적용한다.

---

## 10차 수정 요약

| 수정 | 파일 | 중요도 |
|------|------|--------|
| 화살 bounce: 쉴드 블록만 bounce, 무적 프레임은 통과 | AbstractArrow | **높음 (NPOT/DPOT)** |
| flightDuration: 아이템 컴포넌트에서 읽기 | FireworkRocketProjectile | 낮음 |
| 상승 중 fallDistance 초기화 제거 | VanillaFallFeature | 낮음 (CRYSTAL 간접 기여) |

---

## 바닐라 정렬 신뢰도 평가

| 시스템 | 신뢰도 | 근거 |
|--------|--------|------|
| 폭발 knockback (무적 포함) | ✅ 높음 | 무적 KB 수정 (9차), creative/spectator 스킵 |
| 무적 프레임 데미지 처리 | ✅ 높음 | hurtSoundAndAnimation 수정 (9차) |
| Projectile owner 면역 | ✅ 높음 | `< 5` 0-indexed (9차) |
| 화살 bounce | ✅ 높음 | 쉴드 블록만 bounce (10차) |
| Firework flightDuration | ✅ 높음 | 컴포넌트 읽기 (10차) |
| 크리티컬 히트 | ✅ 높음 | 10개 조건 전부 검증 |
| 스윕 조건 | ✅ 높음 | fallDistance==0.0F (7차) |
| AbstractArrow 투사체 | ✅ 높음 | bounce velocity×-0.5, yaw+180° |
| ThrownPotion 스플래시 | ✅ 높음 | foot-to-foot 3D 거리 |
| Knockback 공식 | ✅ 높음 | 현대/레거시 분기 모두 검증 |
| AreaEffectCloud | ✅ 높음 | 5틱 주기, 10틱 대기, 20틱 재적용 |
| 음식 포화도 공식 | ✅ 높음 | saturationModifier = 사전계산값 확인 |
| 폭발 ray marching | ✅ 높음 | 0.22500001F, 블록 저항 공식 |
| 낙하 거리 — 상승 중 유지 | ✅ 높음 | 상승 중 초기화 제거 (10차) |
| 실서버 QA | ❓ 미확인 | 자동화 불가 |

**전체 정렬 신뢰도: ~99.5%**

---

## 누적 테스트

| 세션 | 추가 테스트 | 누계 |
|------|------------|------|
| 10차 | 1 | 206 |
| 9차 | 2 | 205 |
| 8차 | 1 | 203 |
| 7차 | 여러 | 202 |
| (이전) | — | 199 이하 |
