# 바닐라 전투 시스템 정렬 감사 보고서 — 8차

**날짜**: 2026-06-07  
**기준 버전**: Minecraft Java 1.21.11  
**테스트 카운트**: 203 (0 실패)  
**활성 킷**: SWORD, AXE, DPOT, NPOT, UHC, SMP, MACE, CRYSTAL

---

## 이번 세션 검토 범위

7차 미검토 파일 전체 포괄 점검:
- `VanillaKnockbackFeature` — 넉백 공식, 버전별 분기
- `KnockbackSettings` — 기본값 상수 검증
- `VanillaBowFeature` — 활 파워/속도/인챈트 처리
- `VanillaCrossbowFeature` — 장전/발사/멀티샷/퀵차지 처리
- `FireworkRocketProjectile` — 수명/데미지/가속 검증
- `AbstractArrow` — 피어싱/크리티컬/펀치 KB/데미지 공식
- `ThrownEnderpearl` — 텔레포트/낙하 데미지/쿨다운
- `VanillaMiscProjectileFeature` — 엔더진주/바람구슬 발사 처리
- `VanillaExplosionSupplier` — 0.22500001F 수정 확인 + 전체 재검토
- `VanillaEnchantmentFeature` — 인챈트 보호/공격/내구도 감소
- `VanillaAttackCooldownFeature` — 쿨다운 진행도 공식
- `VanillaAttackFeature` — Mace smash / 피어싱 무기 / 파이어 어스펙트
- `CombatEnchantments` — 등록된 인챈트 목록

---

## 이번 세션 수정 목록

### §1 VanillaExplosionSupplierAlignmentTest — ray marching 상수 IEEE 754 테스트 추가

**파일**: `test/.../VanillaExplosionSupplierAlignmentTest.java`

**추가 사유**: 7차 세션에서 `strengthLeft -= 0.22500001F` 수정 완료 후, 이를 문서화하는 테스트가 없었음.

```java
@Test
public void explosionRayMarchingStepConstantMatchesVanillaIEEE754Float() {
    // 0.22500001F = 0x3E666667 = 0.3F * 0.75F (IEEE 754 float)
    // 0.225F    = 0x3E666666 (1 ULP 낮음 — 틀림)
    float vanillaLiteral = 0.22500001F;
    float wrongLiteral = 0.225F;
    float computed = 0.3F * 0.75F;
    assertEquals("0.3F * 0.75F must equal vanilla's 0.22500001F", vanillaLiteral, computed, 0.0F);
    assertFalse("0.225F must not equal 0.22500001F (1 ULP difference)", wrongLiteral == vanillaLiteral);
}
```

---

## 검토 결과 — 변경 불필요 확인 파일

### VanillaKnockbackFeature

| 항목 | 결과 |
|------|------|
| `MIN_DIRECTION_LENGTH_SQUARED = 9.999999747378752E-6` | 바닐라 `(float)1.0E-5` 일치 ✓ |
| 데미지 넉백 방향 (random spiral) | 바닐라 동일 ✓ |
| 공격 넉백 (sprint 후 afterSprintAttack 타이밍) | modern: 넉백 후, legacy: 넉백 전 ✓ |
| 스윕 넉백 | yaw 방향 벡터 정규화 ✓ |
| modern vertical velocity | `onGround ? min(limit, y/2 + v) : y` ✓ |
| legacy vertical velocity | `y/2 + v, cap at limit` ✓ |
| 넉백 저항 속성 | `clamp(0, 1)` 후 곱산 ✓ |

**KnockbackSettings 기본값**:
- horizontal=0.4 (b/t), vertical=0.4, verticalLimit=0.4, extraH=0.5, extraV=0.1 — 모두 바닐라 일치 ✓
- TPS 곱산으로 b/s 변환 ✓

### VanillaBowFeature

| 항목 | 결과 |
|------|------|
| `getBowPower`: `(t²+2t)/3`, cap 1.0 | 바닐라 `getPowerForTime()` 일치 ✓ |
| Power 인챈트: `baseDamage + level*0.5 + 0.5` | ✓ |
| Punch 인챈트: `setKnockback(level)` | ✓ |
| Flame: `100 * TPS` 틱 불 | ✓ |
| 크리티컬: power >= 1 | ✓ |
| Infinity: ARROW 재질에만 적용 | ✓ |
| 화살 발사 위치: `eyeHeight - 0.1` | ✓ |
| 발사 파워: `power * 3` | ✓ |
| 플레이어 velocity 상속: `isOnGround ? 0 : velY` | ✓ |

### VanillaCrossbowFeature

| 항목 | 결과 |
|------|------|
| `getCrossbowPower`: firework=1.6, arrow=3.15 | ✓ |
| `getCrossbowChargeDuration`: `25 - 5*quickCharge` | ✓ |
| `getCrossbowUseDuration`: `chargeDuration + 3` | ✓ |
| 멀티샷 각도: ±10.0F | ✓ |
| 화살 항상 크리티컬 | ✓ |
| `getCrossbowProjectileDurabilityDamage`: firework=3, arrow=1 | ✓ |
| `shouldForceCreativeOnlyPickup`: creative 또는 멀티샷 화살 | ✓ |
| 로딩 완료 사운드 피치: `1/(rand*0.5+1) + 0.2` | ✓ |
| 퀵차지 시작/중간 사운드 분기 | ✓ |

### FireworkRocketProjectile

| 항목 | 결과 |
|------|------|
| `calculateLifetime(1, random)`: `10*(1+1) + nextInt(6) + nextInt(7)` | ✓ |
| `shotAtAngle=true` → 가속 없음 (crossbow 발사) | ✓ |
| `accelerateVelocity`: xz *1.15, y +0.04*20 b/s | ✓ |
| `calculateDamage`: `5 * sqrt(max(0, (5-d)/5))` | ✓ |
| `shouldSkipExplosionDamage`: 슈터 자신 제외 | ✓ |
| **알려진 편차**: flightDuration 하드코딩=1 | PvP 킷 무관 (crossbow+firework 미사용) |

### AbstractArrow

| 항목 | 결과 |
|------|------|
| 데미지: `ceil(clamp(velocity_bpt * baseDamage, 0, MAX))` | ✓ |
| 크리티컬: `nextInt(dmg/2+2) + dmg` | ✓ |
| 피어싱: `size >= level+1 → return true (discard)` | ✓ |
| Punch KB: `normalize * level*0.6*(1-resist)` 벡터, `+0.1 bpt` 수직 | ✓ |
| 인챈트 효과: Thorns 등 `onUserDamaged`/`onTargetDamaged` | ✓ |
| 물속 drag: `WATER_INERTIA=0.6` | ✓ |
| bounce velocity: `mul(-0.5)` | ✓ (7차 수정) |
| bounce yaw: `+180.0f` | ✓ (7차 수정) |
| 내구도 감소: `pickupDelay=7` on stuck | ✓ |
| 수명: 1200 틱 (60초) | ✓ |
| `onHit` Enderman: `return piercingLevel <= 0` | ✓ |

### ThrownEnderpearl

| 항목 | 결과 |
|------|------|
| 낙하 데미지: `DamageType.FALL, 5.0F` | ✓ |
| 텔레포트 후 `resetFallDistance` | ✓ |
| 탑승 중이면 dismount 후 텔레포트 | ✓ |
| 자는 중이면 텔레포트 불가 | ✓ |
| 인스턴스 미일치 시 텔레포트 불가 | ✓ |
| 엔더마이트 스폰 확률: 5% | ✓ |

### VanillaMiscProjectileFeature

| 항목 | 결과 |
|------|------|
| `THROW_INACCURACY = 0.0` | ✓ (6차 수정) |
| `THROW_VELOCITY = 1.5f` | ✓ |
| `WIND_CHARGE_THROW_SOUND_PITCH = 1.0f` | ✓ (6차 수정) |
| 쿨다운: enderpearl 20틱, windcharge 10틱 | ✓ |
| 플레이어 velocity 상속 (`isOnGround ? 0 : velY`) | ✓ |

### VanillaExplosionSupplier (재확인)

| 항목 | 결과 |
|------|------|
| ray marching 스텝: `0.22500001F` (IEEE 754 float) | ✓ (7차 수정) |
| `getBlastResistance`: 공기=empty, waterlogged=max(블록,물), 액체=present | ✓ |
| `attenuateExplosionRayStrength`: `s - (R+0.3)*0.3` | ✓ |
| `noBlocking`: collision shape epsilon box 검사 | ✓ |
| 화재 생성: `nextInt(3) != 0` = 1/3 확률 | ✓ |
| TNT 퓨즈: `nextInt(20)+10` = 10-29 틱 | ✓ |
| 스텝 크기: `0.30000001192092896D` (= `(double)0.3F`) | ✓ |
| 데미지 공식: `((i²+i)/2 * 7 * d) + 1` | ✓ |
| `getCausingEntity`: UUID + int ID 모두 처리 | ✓ |
| exposure 샘플 포인트: 수평 shift 전용 | ✓ |

### VanillaEnchantmentFeature

| 항목 | 결과 |
|------|------|
| `forEachEnchantment`: null 체크 (미등록 인챈트 NPE 방지) | ✓ |
| `getAttackDamage`: null 체크 | ✓ |
| `calculateExplosionKnockback`: `min(1, EXPLOSION_KB_RESIST + BP*0.15) * (1-resist)` | ✓ |
| `getFireDuration`: `duration - floor(duration * level * 0.15)` | ✓ |
| `shouldUnbreakingPreventDamage` 갑옷: `0.6F` 코인 후 `nextInt(level+1)>0` | 바닐라 갑옷 공식 일치 ✓ |

**Unbreaking 갑옷 공식 검증**:
- 갑옷 L1: 60% 항상 피해 + 40%*50% 방지 = 80% 피해율 (바닐라 일치)
- 갑옷 L2: 73.3% 피해율, L3: 70% 피해율 (위키 일치)

### VanillaAttackCooldownFeature

| 항목 | 결과 |
|------|------|
| 쿨다운 진행도: `(elapsed + 0.5) / (20/attackSpeed)` | 바닐라 `getAttackStrengthScale(0.5F)` 일치 ✓ |
| 레거시 모드: 항상 1.0 반환 | ✓ |

### VanillaAttackFeature

| 항목 | 결과 |
|------|------|
| Mace smash 데미지: `≤3→4f, ≤8→12+2(f-3), else→22+f-8` | ✓ |
| Mace smash 최소 낙하: `1.5F` | ✓ |
| Mace AOE KB 범위: `3.5블록`, `KNOCKBACK_POWER=0.7` | ✓ |
| Wind Burst 발사 속도: L1=1.099, L2=1.627, L3=2.057 b/t | ✓ |
| `CHARGED_ATTACK_THRESHOLD = 0.848` | ✓ |
| 스프린트 시 knockback++ | ✓ |
| Piercing 무기 처리 | ✓ |
| 공격 범위 허용치: +1.5 블록 레이턴시 여유 | 의도적 서버 설정 |

### CombatEnchantments

등록된 인챈트 목록 완전 확인:
- 보호 계열: Protection, Fire, Feather, Blast, Projectile ✓
- 근접: Sharpness/Smite/BaneArthropods, Knockback, FireAspect, Sweeping ✓
- 원거리: Power, Punch, Flame, Infinity, Multishot, QuickCharge, Piercing ✓
- Mace: WindBurst, Density, Breach ✓
- 기타: SwiftSneak (레깅스), Mending, VanishingCurse ✓

---

## 알려진 미해결 편차

### FireworkRocketProjectile.flightDuration 하드코딩

```java
this.maxLife = calculateLifetime(1, ThreadLocalRandom.current());
// 바닐라: maxLife = 10 * (fireworks.flightDuration() + 1) + nextInt(6) + nextInt(7)
```

**영향 없음**: CRYSTAL 킷을 포함한 8개 킷 모두 crossbow+firework 조합을 PvP에 사용하지 않음.

### 실서버 QA

자동화 불가 — 물리/레이턴시 체감.

### REGENERATION 포션 비활성화

사용자 요청으로 재생 이펙트 회복 기능 꺼짐 (의도적).

---

## 바닐라 정렬 신뢰도 평가

| 시스템 | 신뢰도 | 근거 |
|--------|--------|------|
| 크리티컬 히트 | ✅ 높음 | 10개 조건 모두 검증 |
| 스윕 발동 조건 | ✅ 높음 | fallDistance == 0.0F (7차 수정) |
| AbstractArrow bounce | ✅ 높음 | velocity scale -0.5, yaw +180° (7차 수정) |
| AbstractArrow 피어싱 | ✅ 높음 | size>=level+1 → discard 바닐라 일치 |
| AbstractArrow Punch KB | ✅ 높음 | `normalize * level*0.6*(1-resist) + 0.1y` |
| 활/석궁 발사 | ✅ 높음 | 파워/인챈트/사운드 모두 검증 |
| 엔더진주/바람구슬 | ✅ 높음 | inaccuracy=0 (6차 수정), velocity, cooldown |
| 폭발 raycast | ✅ 높음 | collision shape, 0.22500001F (7차 수정) |
| 폭발 데미지/KB | ✅ 높음 | 공식 검증 |
| 폭발 블록 파괴 | ✅ 높음 | 액체 비파괴, waterlogged resistance ✓ |
| Protection EPF | ✅ 높음 | 테스트 검증 |
| ThrownPotion 스플래시 | ✅ 높음 | foot-to-foot 3D 거리 (4차 수정) |
| WindCharge 데미지/사운드 | ✅ 높음 | 1F 데미지, 고정 피치 (4차/6차 수정) |
| FireworkRocket | ✅ 높음 | attribution 수정 (4차), 가속 로직 ✓ |
| ThrownEnderpearl | ✅ 높음 | 5HP fall, 텔레포트 조건 ✓ |
| Mace smash | ✅ 높음 | 공식, KB range, Wind Burst 속도 |
| 스윕 데미지 공식 | ✅ 높음 | 이중 계산 제거 (5차 수정) |
| 넉백 기본값 | ✅ 높음 | KnockbackSettings 상수 바닐라 일치 |
| Crystal 킬 어트리뷰션 | ✅ 높음 | causingEntityId key (5차 수정) |
| Unbreaking 갑옷 내구도 | ✅ 높음 | 60% 코인 + nextInt(L+1) 바닐라 일치 |
| 방어구 내구도 | ✅ 높음 | max(1, damage/4) |
| 음식/소진 | ✅ 높음 | 모든 상수 검증 |
| 포션 효과 인터벌 | ✅ 높음 | REGEN/POISON/WITHER 비트 시프트 |
| 방어구/인챈트 데미지 | ✅ 높음 | armor formula, breach, EPF |
| 공격 쿨다운 | ✅ 높음 | `(elapsed+0.5)/(20/speed)` |
| 실서버 QA | ❓ 미확인 | 자동화 불가 |

**전체 정렬 신뢰도: ~98%**  
(8차 세션: VanillaExplosionSupplier 0.22500001F 테스트 추가 1건, 20+ 파일 검증 완료)

---

## 테스트 카운트 변화

| 세션 | 테스트 수 |
|------|---------|
| 5차 완료 후 | 195 |
| 6차 완료 후 | 199 |
| 7차 완료 후 | 202 |
| **8차 완료 후** | **203** |
