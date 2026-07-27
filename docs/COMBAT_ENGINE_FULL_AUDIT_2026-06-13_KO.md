# 전투 엔진 전체 감사 보고서 (2026-06-13)

바닐라 Java **1.21.11** 디컴파일 소스 및 데이터팩 JSON 직접 대조 기준. 8개 킷(SWORD, AXE, DPOT, NPOT, UHC, SMP, MACE, CRYSTAL)과 관련된 **모든** 전투/투사체/유체/효과 시스템을 처음부터 재검증.

대조 소스: `%LOCALAPPDATA%\Temp\mc-vanilla-1.21.11\src` (1,114개 .java) + `\data` (데이터팩 JSON)

---

## 0. 요약

| 구분 | 결과 |
|---|---|
| 검증한 시스템 | 18개 (공격/데미지/방어구/마법부여/투사체/물약/폭발 등) |
| 이번 세션 코드 수정 | 0건 (모든 시스템이 이미 바닐라와 일치) |
| 이전 세션 수정 | 4건 (포화재생·음식포화도·재생게이팅·용암낙하) |
| 전체 테스트 | **277개 통과**, 0 실패 |
| 빌드 | `mvn clean package` BUILD SUCCESS |

핵심 결론: **전투 엔진 전반이 바닐라 1.21.11과 1:1로 일치함을 확인.** 디컴파일 소스의 정확한 상수·공식·연산 순서까지 대조한 결과 편차 없음.

---

## 1. 핵심 공격 엔진 (VanillaAttackFeature)

대조: `Player.attack()`, `Player.attackVisualEffects()`, `Player.isSweepAttack()`, `MaceItem`

| 항목 | 바닐라 | 구현 | 일치 |
|---|---|---|---|
| 기본 데미지 스케일 | `0.2 + scale² × 0.8` | `0.2 + cooldownProgress² × 0.8` | ✅ |
| 마법 데미지 스케일 | `scale × (enchanted − base)` | `cooldownProgress × magicalDamage` | ✅ |
| 강타 임계 | `scale > 0.9F` (초과) | `cooldownProgress > 0.9` | ✅ |
| 스프린트 공격 | `sprinting && strong` | 동일 | ✅ |
| 데미지 0 가드 | `if (f > 0 \|\| bonus > 0)` (메이스 보너스 전) | 동일 순서 | ✅ |
| 크리티컬 배수 | `×1.5` | `×1.5` | ✅ |
| 공격 사거리 | `canInteractWithEntity(bbox, 3.0)` | eye-to-AABB + 3.0 버퍼 | ✅ |

### 1.1 메이스 강타 (MaceItem)

| 항목 | 바닐라 | 구현 | 일치 |
|---|---|---|---|
| 강타 조건 | `fallDistance > 1.5 && !isFallFlying` | 동일 (onGround 체크 없음) | ✅ |
| 강타 데미지 | `≤3: 4d` / `≤8: 12+2(d−3)` / `else 22+d−8` | 동일 구간 공식 | ✅ |
| 밀도(Density) 보너스 | `fallBasedDamage × fallDistance` | `fallDistance × 0.5 × level` | ✅ |
| 강타 반경 | `3.5` | `MACE_KNOCKBACK_RANGE = 3.5` | ✅ |
| 강타 넉백 파워 | `(3.5 − dist) × 0.7 × (heavy?2:1) × (1−저항)` | 동일 | ✅ |
| heavy 임계 | `fallDistance > 5.0` | 동일 | ✅ |
| 수직 리셋 | `deltaY = 0.01` | `0.01 × TPS` | ✅ |
| 충돌 컨텍스트 | `currentImpulseImpactPos` + 40틱 유예 | `IMPULSE_*` 태그 + 40틱 | ✅ |

### 1.2 윈드 버스트 (wind_burst.json)

| 항목 | 바닐라 | 구현 | 일치 |
|---|---|---|---|
| 반경 | `3.5` | `WIND_BURST_RADIUS = 3.5` | ✅ |
| 넉백 배수 | `[1.2, 1.75, 2.2]` (레벨별) | 동일 switch | ✅ |
| 폭발음 피치 | `(1 + rand×0.2) × 0.7` | 동일 | ✅ |

---

## 2. 데미지 파이프라인 (VanillaDamageFeature)

대조: `Player.hurtServer()`, `LivingEntity.hurtServer()`, `LivingEntity.actuallyHurt()`

연산 순서가 바닐라와 **완전히 동일**:

1. 난이도 스케일 (`Player.hurtServer`: PEACEFUL=0, EASY=`min(d/2+1, d)`, HARD=`d×1.5`) → 0데미지 차단
2. 음수 데미지 → 0 클램프
3. 방패 차단 (`applyItemBlocking`)
4. 동결 `×5` (freeze_hurts_extra_types 태그)
5. 헬멧 `×0.75` (damages_helmet 태그)
6. NaN/무한대 → `Float.MAX_VALUE`
7. 무적 프레임 윈도우 (`amount ≤ lastHurt` 차단, 초과분만 적용, 윈도우 리셋 안 함)
8. `actuallyHurt`: 방어구 → 저항 → 마법보호 → 흡수
9. 넉백 (no_knockback 태그만 차단)

세부 일치 항목:
- 무적 윈도우 중 추가 데미지: 애니메이션/소리/넉백 없이 silent 적용 ✅
- `lastHurt`은 차단된 0데미지 히트에도 갱신 ✅
- 데미지 지표 파티클: `damageDone > 2`일 때 `(int)(d×0.5)` ✅

---

## 3. 방어구·보호 (VanillaArmorFeature, CombatRules)

대조: `CombatRules.getDamageAfterAbsorb()`, `getDamageAfterMagicAbsorb()`

| 공식 | 바닐라 | 구현 | 일치 |
|---|---|---|---|
| 인성 분모 | `2.0 + toughness/4.0` | 동일 | ✅ |
| 방어 클램프 | `clamp(armor − dmg/f, armor×0.2, 20)` | 동일 | ✅ |
| 방어 비율 | `g / 25.0` | 동일 | ✅ |
| **브리치(Breach)** | `armor_effectiveness` add `−0.15×레벨`, 비율에서 차감 후 `[0,1]` 클램프 | `ratio − 0.15×level` 클램프 | ✅ |
| 저항 효과 | `dmg × (25 − (amp+1)×5) / 25`, ≥0 | 동일 | ✅ |
| 보호 마법 | `clamp(protection, 0, 20)`, `dmg × (1 − f/25)` | 동일 | ✅ |

브리치 JSON 확인: `base −0.15, per_level −0.15`, max_level 4. 구현은 `[0,4]` 클램프 ✅. 무기 아이템에서 읽음(메이스 전용 아님) — 바닐라 `damageSource.getWeaponItem()`과 동일.

---

## 4. 마법부여 (VanillaEnchantmentFeature)

데이터팩 JSON 직접 대조:

| 마법부여 | JSON 값 | 구현 | 일치 |
|---|---|---|---|
| Protection | `damage_protection` 1+1/lv | `level` | ✅ |
| Fire Protection | 2+2/lv + burning_time −0.15/lv | `level×2` + 화염시간 감소 | ✅ |
| Blast Protection | 2+2/lv + explosion_kb_resist +0.15/lv | `level×2` + 폭발넉백저항 | ✅ |
| Projectile Protection | 2+2/lv | `level×2` | ✅ |
| Feather Falling | 3+3/lv | `level×3` | ✅ |
| Sharpness | `damage` 1.0+0.5/lv | `1.0 + max(0,lv−1)×0.5` | ✅ |
| Smite | 2.5+2.5/lv | `level×2.5` | ✅ |
| Bane of Arthropods | 2.5+2.5/lv | `level×2.5` | ✅ |
| Knockback | 1.0+1.0/lv (단, `getKnockback`에서 `/2.0`) | `extraHorizontal 0.5/lv` | ✅ |

### 4.1 넉백 2단 적용 (VanillaKnockbackFeature)

바닐라는 넉백을 2번 적용 — 구현도 동일:
- **기본 데미지 넉백** (`hurtServer`: `knockback(0.4)`): 수평 0.4, 수직 `min(0.4, dy/2+0.4)` ✅
- **추가 넉백** (`attack`: `causeExtraKnockback(getKnockback + sprint×0.5)`): 수평/수직 `0.5×(레벨+스프린트)` ✅

핵심 검증: 바닐라 `getKnockback`이 마법부여값을 `/2.0` 하므로 레벨당 0.5 → 구현의 `extraHorizontal=0.5`와 일치. 스프린트 `+0.5` = 정수 모델의 1단위.

### 4.2 폭발 넉백 저항 / 언브레이킹

- 폭발 넉백: `min(1.0, 폭발저항속성 + 블라스트보호레벨×0.15)` — Minestom이 마법부여 속성을 자동 적용하지 않으므로 명시적 합산이 정확 (이중계산 아님) ✅
- 언브레이킹: 방어구 60% 무손상 후 도구 공식 `nextInt(lv+1) > 0` ✅

---

## 5. 화살·활 (AbstractArrow, Arrow, VanillaBowFeature)

대조: `AbstractArrow.onHitEntity()`, `doKnockback()`, `BowItem.releaseUsing()`

### 5.1 화살 (AbstractArrow)

| 항목 | 바닐라 | 구현 | 일치 |
|---|---|---|---|
| 기본 데미지 | `2.0` | `ARROW_BASE_DAMAGE = 2.0` | ✅ |
| 데미지 공식 | `ceil(clamp(velocity.length × base, 0, MAX))` | 동일 (속도 /TPS 변환) | ✅ |
| 크리티컬 | `nextInt(d/2+2) + d`, MAX 클램프 | 동일 | ✅ |
| 화염 점화 | `igniteForSeconds(5)`, 실패 시 복원 | 동일 (성공 후 점화, 실패 시 불변) | ✅ |
| 화살 박힘 카운트 | pierce≤0일 때 +1 | 동일 | ✅ |
| 펀치 넉백 | `velocity수평 정규화 × punch × 0.6 × 저항`, 수직 +0.1 | 동일 | ✅ |
| 실패 시 굴절 | REVERSE(`×−0.5`, yaw+170+rand×20) → `×0.2` | 동일 (`×−0.5×0.2`) | ✅ |
| 물 관성 | `0.6` | `WATER_INERTIA = 0.6` | ✅ |
| 소멸 | 박힌 상태 1200틱 | 동일 | ✅ |
| 픽업 박스 | `inflate(1.0, 0.5, 1.0)` | `growSymmetrically(1, 0.5, 1)` | ✅ |

### 5.2 활 (VanillaBowFeature)

| 항목 | 바닐라 | 구현 | 일치 |
|---|---|---|---|
| 충전 파워 | `(t² + 2t)/3`, max 1.0 | 동일 | ✅ |
| 최소 발사 | `< 0.1` 차단 | 동일 | ✅ |
| 크리티컬 | `power == 1.0` | 동일 | ✅ |
| Power 마법부여 | `base + lv×0.5 + 0.5` | 동일 | ✅ |
| Punch 마법부여 | `setKnockback(level)` | 동일 | ✅ |
| Flame 마법부여 | 화살 100초 점화 | `100 × TPS` | ✅ |
| 발사 속도 | `shootFromRotation(..., power×3, 1.0)` | 동일 | ✅ |
| Infinity 소비 | 창작/무한 시 미소비 | 동일 로직 | ✅ |

---

## 6. 물약 (ThrownPotion, VanillaEffectFeature)

대조: `ThrownSplashPotion.onHitAsPotion()`, `MobEffect.applyInstantenousEffect()`

### 6.1 스플래시 기하

| 항목 | 바닐라 | 구현 | 일치 |
|---|---|---|---|
| 중력 | `0.05` | 동일 | ✅ |
| 탐색 박스 | `inflate(4, 2, 4)` | `expand(8, 4, 8)` (=각면 4,2,4) | ✅ |
| 거리 측정 | AABB↔AABB 제곱거리 (피해자 margin 팽창) | 동일 | ✅ |
| 사거리 | `< 16.0` | `SPLASH_RANGE_SQUARED = 16.0` | ✅ |
| 근접도 | `1.0 − sqrt(distSq)/4.0` | 동일 | ✅ |
| 지속 효과 | `(int)(근접도 × 지속 × scale + 0.5)`, `>20`만 적용 | 동일 (표준 scale=1.0) | ✅ |

### 6.2 즉시 효과 (DPOT/NPOT 핵심)

| 항목 | 바닐라 | 구현 | 일치 |
|---|---|---|---|
| 즉시 회복 | `(int)(근접도 × (4<<amp) + 0.5)` | 동일 | ✅ |
| 즉시 피해 | `(int)(근접도 × (6<<amp) + 0.5)` | 동일 | ✅ |
| 언데드 반전 | 언데드는 회복↔피해 반전 | 동일 | ✅ |
| 데미지 소스 | `indirect_magic` (투척체+소유자) | `INDIRECT_MAGIC` | ✅ |
| 재생 간격 | `50 >> amp` | 동일 | ✅ |
| 독 간격 | `25 >> amp` | 동일 | ✅ |
| 위더 간격 | `40 >> amp` | 동일 | ✅ |

---

## 7. 엔드 크리스탈·폭발 (CrystalEntity, VanillaExplosionSupplier)

대조: `EndCrystal.hurtServer()`, `ServerExplosion.hurtEntities()`, `ExplosionDamageCalculator.getEntityDamageAmount()`

### 7.1 크리스탈

| 항목 | 바닐라 | 구현 | 일치 |
|---|---|---|---|
| 폭발력 | `6.0` | `EXPLOSION_POWER = 6.0` | ✅ |
| 폭발 조건 | 폭발 데미지로 파괴 시 2차 폭발 **안 함** (연쇄 방지) | `!explosive()` 일 때만 폭발 | ✅ |
| 공격자 귀속 | causingEntityId 저장 | 동일 | ✅ |
| 드래곤 면역 | 엔더드래곤 공격 무시 | 동일 | ✅ |

### 7.2 폭발 (CRYSTAL 킷 핵심)

| 항목 | 바닐라 | 구현 | 일치 |
|---|---|---|---|
| 엔티티 데미지 | `(impact²+impact)/2 × 7 × 직경 + 1` (정수 버림 **없음**) | 동일 | ✅ |
| 거리 비율 | 발(feet) 위치 기준 `dist/직경` | 동일 | ✅ |
| 넉백 방향 | 눈(eye) 위치 기준 (TNT는 발) | 동일 | ✅ |
| 노출도 | `getSeenPercent` 레이 샘플링 | `getExposure` 동일 알고리즘 | ✅ |
| 넉백 | `(1−거리비율) × 노출 × (1−저항)` | 동일 | ✅ |
| 블록 파괴 레이 | step `0.225`, 광선 `0.3`, 감쇠 `(저항+0.3)×0.3` | 동일 | ✅ |
| 무적 중 넉백 | 일시 무적이어도 넉백 적용 (영구 무적만 제외) | 동일 | ✅ |

---

## 8. 엔더 진주·윈드 차지 (ThrownEnderpearl, WindChargeProjectile)

| 항목 (엔더 진주) | 바닐라 | 구현 | 일치 |
|---|---|---|---|
| 텔레포트 데미지 | 5 HP | `TELEPORT_DAMAGE = 5.0` | ✅ |
| 낙하거리 리셋 | 텔레포트 시 | 동일 | ✅ |
| 충돌 컨텍스트 리셋 | 텔레포트 시 | 동일 | ✅ |
| 엔티티 히트 | 0 데미지 (THROWN) | 동일 | ✅ |

| 항목 (윈드 차지) | 바닐라 | 구현 | 일치 |
|---|---|---|---|
| 중력/저항 | 없음 (관성 1.0) | `setNoGravity`, `DRAG=1.0` | ✅ |
| 폭발 반경 | `1.2` | `EXPLOSION_POWER = 1.2` | ✅ |
| 넉백 배수 | `1.22` | `PLAYER_THROWN_KNOCKBACK_MULTIPLIER = 1.22` | ✅ |
| 직격 데미지 | 1 HP (wind_charge) | 동일 | ✅ |
| 충돌 제외 | 윈드차지·엔드크리스탈 | 동일 | ✅ |
| 블록 히트 오프셋 | 충돌면 `× 0.25` | 동일 | ✅ |
| 낙하 보호 | 윈드차지 히트 시 부여 | `applyExplosionHit(true)` | ✅ |

---

## 9. 이전 세션 수정 사항 (참고)

이번 세션 이전에 발견·수정된 4건 (상세: `FOOD_REGEN_FALL_AUDIT_2026-06-13_KO.md`):

1. **포화 재생 공식** — 고정 `1.0` → `min(saturation,6)/6` (가변)
2. **음식 킷 포화도** — `5f` → `20f` (풀 포화)
3. **자연 재생 게이팅** — 일괄 취소 → 킷별 조건부 (음식 킷은 바닐라 재생)
4. **용암 내 낙하 누적** — early return 제거 (반감 후 누적 계속)

---

## 10. 잔여 의도적 편차 (변동 없음)

킷과 무관하거나 서버 보호 목적의 의도적 미구현:

- 윈드차지 AIM_DEFLECT (투사체 굴절) 미구현 — 킷 무관
- 엔더마이트 스폰 없음 — 킷 무관
- 폭발 블록 드랍 생략 — 맵 보호
- 유체 `canPassThroughWall` 미구현 — 킷 무관
- 난이도 PEACEFUL 경로 — PvP 데미지는 난이도 스케일 대상이 아니므로 무관

---

## 11. 결론

8개 킷과 관련된 전투 엔진 전반(공격·데미지·방어구·마법부여·넉백·크리티컬·스위핑·메이스·화살·활·물약·즉시효과·크리스탈·폭발·엔더진주·윈드차지)을 바닐라 1.21.11 디컴파일 소스와 1:1 대조한 결과 **모든 공식·상수·연산 순서가 일치**함을 확인했다. 이번 세션 추가 코드 수정은 없으며, 277개 테스트 전체 통과 및 빌드 성공.
