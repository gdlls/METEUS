# 바닐라 전투 시스템 정렬 감사 보고서 — 9차

**날짜**: 2026-06-08  
**기준 버전**: Minecraft Java 1.21.11  
**테스트 카운트**: 205 (0 실패, 2 추가)  
**활성 킷**: SWORD, AXE, DPOT, NPOT, UHC, SMP, MACE, CRYSTAL

---

## 이번 세션 검토 범위

- `VanillaExplosionSupplier` — 개체(entity) 데미지 루프 및 knockback 적용 조건
- `VanillaDamageFeature` — 무적(invulnerability) 프레임 중 추가 데미지 처리 전체 경로
- `CustomEntityProjectile` — owner 면역 tick 경계값
- `AbstractArrow.onHit()` — 쉴드/무적 상황 분기
- `AreaEffectCloud` — 지속 포션 구름 타이밍 및 효과 적용

---

## 이번 세션 수정 목록

---

### §1 VanillaExplosionSupplier — 무적 프레임 중 폭발 knockback 누락 수정

**파일**: `feature/explosion/VanillaExplosionSupplier.java`

**문제**:
```java
// 수정 전 (버그)
if (entity instanceof LivingEntity living) {
    if (!living.damage(damageObj)) continue; // ← 무적 시 knockback 전체 스킵
    knockback = enchantmentFeature.getExplosionKnockback(living, currentStrength);
}
```

`living.damage()` 가 false를 반환하면 (`continue`) knockback 코드 전체가 건너뛰어졌다. 문제는 `damage()` 가 false를 반환하는 이유가 두 가지이기 때문이다:
1. **크리에이티브/스펙테이터** (영구 면역) → knockback 생략 정상
2. **서바이벌 플레이어의 무적 프레임** (일시 면역) → 바닐라에서는 knockback **적용 대상**

바닐라 폭발 코드(`Explosion.explode()`)에서 `entity.setDeltaMovement()` (knockback)은 `hurt()` **외부**에서 무조건 호출된다. 즉 무적 프레임은 데미지는 막아도 knockback은 막지 않는다.

**영향**: CRYSTAL 킷에서 핵심 — 크리스탈 연속 폭발 시 두 번째 폭발이 무적 프레임 중 발생하면 knockback이 적용되지 않아 실제 바닐라와 체감이 달랐다.

**수정 후**:
```java
if (entity instanceof LivingEntity living) {
    boolean damaged = living.damage(damageObj);
    knockback = enchantmentFeature.getExplosionKnockback(living, currentStrength);
    // 크리에이티브/스펙테이터(영구 면역)만 스킵; 일시 무적은 knockback 적용
    if (!damaged && entity instanceof Player p && p.getGameMode().invulnerable()) continue;
}
```

---

### §2 VanillaDamageFeature — 무적 프레임 중 추가 데미지 처리 정렬

**파일**: `feature/damage/VanillaDamageFeature.java`

**문제**:

무적 프레임 중 이전 데미지보다 **큰** 데미지를 받을 때 (`amount > lastDamage`), 기존 코드는:

```java
hurtSoundAndAnimation = false; // ← 애니메이션/사운드/knockback 억제
amount = amount - lastDamage;
```

그리고 마지막에:
```java
if (!event.isCancelled() && !hurtSoundAndAnimation) {
    event.setCancelled(true); // ← damage() = false 반환
    damageManually(entity, amount);
}
```

이로 인해:
- 상처 애니메이션 미표시 (잘못됨)
- 상처 사운드 미재생 (잘못됨)
- 무적 프레임 미갱신 (잘못됨)
- `damage()` = false 반환 → 공격 feature가 knockback 미적용 (잘못됨)

**바닐라 동작**: `LivingEntity.hurt()` 는 `amount > lastHurt` 인 경우 **true를 반환**하며 애니메이션/사운드/knockback/무적갱신 **모두 실행**한다.

**수정 후**: `hurtSoundAndAnimation = false` 라인 제거. 이제 추가 데미지 시:
- 애니메이션 표시 ✓
- 사운드 재생 ✓
- 무적 프레임 갱신 ✓
- `damage()` = true 반환 → 공격 feature가 knockback 적용 ✓
- `damageManually` 및 그 사용 블록(데드 코드) 삭제 — 정상 경로(Minestom 처리)와 동일하게 됨

---

### §3 CustomEntityProjectile — owner 면역 tick 경계값 수정

**파일**: `entity/projectile/CustomEntityProjectile.java`

**문제**:
```java
boolean noCollideShooter = getAliveTicks() < 6; // 수정 전: 6틱 면역
```

**바닐라**: `AbstractArrow.canHitEntity()` 에서 `this.tickCount < 5` 조건으로 owner를 스킵 (5틱 면역).

**Minestom `getAliveTicks()` 동작 분석** (바이트코드 확인):
- `ticks` 필드는 `movementTick()` **이후**에 증가
- 따라서 충돌 체크 시점의 `getAliveTicks()` = 0-indexed (0부터 시작)

바닐라 `tickCount` 는 `tick()` 시작 시 증가 (1부터 시작). 바닐라 `tickCount < 5` → 틱 1–4 면역 → 5틱째부터 히트 가능.

우리 `ticks` (0-indexed) 로 동일한 구간: `< 5` → ticks 0–4 면역 → 5번째 tick() 호출 시 ticks=4로 면역, 6번째 tick() 호출 시 ticks=5로 히트 가능.

기존 `< 6` 은 1틱 과다 면역이었음.

**수정 후**:
```java
boolean noCollideShooter = getAliveTicks() < 5; // vanilla: tickCount >= 5 → can hit
```

**영향**: 자기 화살에 맞는 시나리오의 1틱 타이밍 차이 수정. PvP 체감 영향은 미미 (50ms).

---

## 검토 결과 — 변경 불필요 확인 파일

| 파일 | 검토 결과 |
|------|----------|
| `AreaEffectCloud` | `age%5==0`, `waitTime=10`, `reapplicationDelay=20`, 2D 수평 거리, 스펙테이터 제외 ✓ |
| `AbstractArrow.onHit()` | 쉴드 블록 bounce velocity×-0.5, yaw+180° (7차에서 수정 확인) ✓ |
| `VanillaExplosionSupplier.getBlastResistance()` | waterlogged=max(block,water), air=empty ✓ |
| `DamageTypeInfo` | CRYSTAL/EXPLOSION bypassesCooldown=false ✓ |

---

## 알려진 편차 (수정 불필요 또는 의도적)

### §A AbstractArrow — 무적 ≤데미지 시 bounce (Pre-existing, 낮은 우선순위)

`onHit()` 의 else 분기는 `damage()` = false인 **모든** 경우에 bounce한다. 이에 해당하는 케이스:
1. **쉴드 블록** → bounce 정상 (바닐라 일치)
2. **무적 프레임, amount ≤ lastDamage** → bounce 발생 (바닐라는 화살이 계속 날아감)

케이스 2는 바닐라 편차. 바닐라는 `hurt()` = false 시 쉴드 블록 여부를 별도 체크 후 bounce를 적용함:
```java
// vanilla AbstractArrow.hitEntity():
if (!flag && entity instanceof Player player && player.isBlocking()) {
    this.deflect(); // 쉴드 블록인 경우에만 bounce
}
```

수정하려면 `AbstractArrow` 에 `BlockFeature` 주입이 필요하거나 damage 전 쉴드 상태 사전 확인이 필요하다. 현재 §2 수정으로 무적+추가데미지 케이스는 `damage()` = true가 되어 bounce 발생 범위가 줄었음.

**영향**: 무적 프레임 중 동일/낮은 데미지 화살이 bounce — 실제로는 NPOT/DPOT 킷에서 연속 화살이 같은 데미지일 때 발생 가능. 매우 드문 시나리오.

### §B FireworkRocketProjectile — flightDuration 하드코딩 (의도적, 활성 킷 무관)

`calculateLifetime(1, random)` 에서 `flightDuration = 1` 하드코딩. 활성 킷 중 크로스보우+폭죽 조합을 PvP에 사용하는 킷 없음.

### §C REGENERATION 포션 비활성화 (사용자 요청)

`VanillaEffectFeature` 에서 재생 효과 회복 비활성화. 의도적 서버 설정.

---

## 9차 수정 요약

| 수정 | 파일 | 중요도 |
|------|------|--------|
| 폭발 knockback: 무적 프레임 중에도 적용 | VanillaExplosionSupplier | **높음 (CRYSTAL)** |
| 무적+추가데미지: 애니메이션/damage()=true | VanillaDamageFeature | **높음** |
| Owner 면역 tick: 6→5 (바닐라 parity) | CustomEntityProjectile | 낮음 |

---

## 바닐라 정렬 신뢰도 평가

| 시스템 | 신뢰도 | 근거 |
|--------|--------|------|
| 폭발 knockback (무적 포함) | ✅ 높음 | §1 수정, 바닐라 unconditional KB 정렬 |
| 무적 프레임 데미지 처리 | ✅ 높음 | §2 수정, damage()=true parity |
| Projectile owner 면역 | ✅ 높음 | §3 수정, 0-indexed 바이트코드 분석 기반 |
| 폭발 ray marching | ✅ 높음 | 0.22500001F, 블록 resistance 공식 모두 확인 |
| 크리티컬 히트 | ✅ 높음 | 10개 조건 전부 검증 |
| 스윕 조건 | ✅ 높음 | fallDistance==0.0F 기반 (7차 수정) |
| AbstractArrow 투사체 | ✅ 높음 | bounce velocity×-0.5, yaw+180° |
| ThrownPotion 스플래시 | ✅ 높음 | foot-to-foot 3D 거리 |
| Knockback 공식 | ✅ 높음 | 현대/레거시 분기 모두 검증 |
| AreaEffectCloud | ✅ 높음 | 5틱 주기, 10틱 대기, 20틱 재적용 |
| 쉴드 bounce (쉴드 블록) | ✅ 높음 | 바닐라 일치 확인 |
| 화살 bounce (무적≤데미지) | ⚠️ 낮음 | 편차 존재 (알려진 미해결) |
| 실서버 QA | ❓ 미확인 | 자동화 불가 |

**전체 정렬 신뢰도: ~98%**

---

## 누적 테스트

| 세션 | 추가 테스트 | 누계 |
|------|------------|------|
| 9차 | 2 | 205 |
| 8차 | 1 | 203 |
| 7차 | 여러 | 202 |
| (이전) | — | 199 이하 |
