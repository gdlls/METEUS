# 바닐라 1.21.11 1:1 정합 — 독립 fresh 재검증 보고서 (2026-06-21)

> 사용자 /goal: 모든 투사체·유체·전투엔진 등 **킷과 조금이라도 관련된 시스템 전반**을 기본 마크와 1:1로 완벽·철저·세세하게 정합. 킷 무관 구현 제거. 정보 크로스체킹. 공식/신뢰도 높은 소스 디컴파일 참고. 보호 통제는 질문 후 진행.
> **방법**: 사전 보고서 결론 일절 배제. **디컴파일 Minecraft 1.21.11 원본 + 데이터팩 JSON을 1차 소스로 직접 대조**하여 처음부터 재검증.
> **검증 빌드**: `mvn -o clean package` BUILD SUCCESS, **287 테스트 통과/0 실패**, JAR 44.8MB.
> ⚠️ 테스트 통과 ≠ 실플레이 검증. 실서버 멀티 QA는 별도 필요.

---

## 0. 권위 소스 & 스코프

- **1차 소스**: `%LOCALAPPDATA%\Temp\mc-decomp\src` — 로컬 `1.21.11.jar` + Mojang `client.txt` 매핑으로 디컴파일된 **6,622개 .java**(Mojang 네이밍, 읽기 가능 확인). 데이터팩 JSON(`data/minecraft/enchantment/*.json`)으로 마부 수치 교차검증.
- **킷 8종 로드아웃 전수 매핑** → 인스코프 메커닉 확정: 검/도끼/메이스/엔드크리스탈, 활·석궁·화살·팁화살(slow falling), 엔더진주, 스플래시포션(heal/str/speed/fireres/regen/leaping), 윈드차지, 경험치병(멘딩), 리스폰앵커, 물/용암 양동이, 토템, 황금사과, 방패, 엘리트라.
- **킷 무관 투사체 엔티티 구현 = 이미 전부 제거됨**을 확인: `entity/projectile/` 디렉토리 = `AbstractArrow, Arrow, CustomEntityProjectile, ItemHoldingProjectile, ThrownEnderpearl, ThrownExperienceBottle, ThrownPotion, WindChargeProjectile`(전부 킷 아이템). 삼지창/낚싯대/분광/눈덩이/달걀/폭죽/TNT엔티티/링거링 등 클래스 부재.
- `DamageTypeInfo`/`Tool`/`CombatEnchantments`에 남은 TRIDENT/FIREWORK/TNT/THORNS 문자열은 **바닐라 데이터 정의**(데미지타입 레지스트리·도구재질 enum·폭발소스 분류)로, 제거 시 오히려 바닐라 완전성 훼손 + 컴파일 의존 → **유지**(킷 무관 "구현"이 아니라 vanilla 데이터). THORNS 인챈트 구현체(`ThornsEnchantment.java`)는 이전에 이미 삭제됨.

## 1. 보호 통제 처리 방침 (사용자 답변)

AskUserQuestion 답변: **"게이팅 유지 + 내부 수식만 바닐라"**. 즉 보호용 정책 게이팅(낙뎀 전투중에만 / 허기·재생 킷정책 / 맵보호·경계·보이드 / 폭발 블록드랍 없음 / 무기스왑 리셋제거)은 그대로 두고, 그 안에서 실제 계산되는 엔진 수식만 바닐라와 1:1. **새로 발견되는 고의 통제는 발견 시마다 질문.** (이번 재검증에서 새 통제는 발견되지 않음.)

## 2. 검증 결과 — 시스템별 (디컴파일/JSON 대조, **실제 편차 0건**)

### 2-1. 전투엔진 코어
| 시스템 | 바닐라 정본 | 구현 | 판정 |
|---|---|---|---|
| 공격 파이프라인 | `Player.attack()`: 순서(제로뎀가드→메이스보너스→크리×1.5→+인챈트보너스), `(ATTACK×(0.2+cp²×0.8)+메이스)×(크리?1.5)+cp×(인챈트−기본)` | `VanillaAttackFeature.prepareAttack/performAttack` | ✅ 일치 |
| 데미지 파이프라인 순서 | `hurtServer`: 블록→동결×5→헬멧×0.75→NaN→무적창(>10,=20)→actuallyHurt→넉백0.4 | `VanillaDamageFeature` | ✅ 일치 |
| actuallyHurt 감산 | 방어구 → 저항`((25−(amp+1)×5)/25)` → 인챈트보호 → 흡수 | `VanillaArmorFeature.getDamageWithProtection` + 흡수 | ✅ 일치 |
| 방어구식 | `clamp(armor−dmg/(2+tough/4), armor×0.2, 20)/25` → `dmg×(1−ratio)`; 브리치 `ratio−0.15×lv` clamp[0,1] | `getDamageLeft` | ✅ 일치 |
| 인챈트보호식 | `dmg×(1−clamp(prot,0,20)/25)` | `getDamageAfterProtectionEnchantment` | ✅ 일치 |
| 마부 수치(JSON) | Protection 1·BlastProt 2(+넉백저항 0.15/lv)·ProjProt 2·FeatherFall 3·Breach −0.15 (전부 base=per_level) /lv | datapack JSON 직접 확인 | ✅ 일치 |
| 방패 블로킹 | 1.21.2+ 컴포넌트 모델: `BLOCKS_ATTACKS`·`applyItemBlocking`(angle=acos, 90°)·`blockedByItem`(역넉백 0.5)·도끼 disable | `VanillaBlockFeature` | ✅ 일치(구버전 각도방식 아님) |
| 넉백 | `knockback()`: `vel.x/2−dir×s`, 수직 `onGround?min(0.4,y/2+s):y`, `s×=(1−저항)`; 추가넉백 `getKnockback=modifyKnockback/2.0` → `0.5×(lv+sprint?1)` | `VanillaKnockbackFeature` + `extraHorizontal=0.5`, sprint→`knockback++` | ✅ 일치 |
| 크리 | `canCriticalAttack`: fall>0·!지면·!사다리·!물·!이동제한·!탑승·living·!스프린트, ×1.5 | `VanillaCriticalFeature.shouldCrit` | ✅ 일치 |
| 스위핑 | `isSweepAttack`: strong&!crit&!sprint&지면&수평이동²<(speed×2.5)²&검; 뎀 `1+ratio(lv/(lv+1))×base`; inflate(1,0.25,1)·dist²<9·넉백0.4 | `VanillaSweepingFeature` | ✅ 일치 |
| 공격강도 쿨다운 | `getAttackStrengthScale=clamp((ticker+0.5)/delay,0,1)` | `getAttackCooldownProgress` | ✅ 일치 (무기스왑 리셋제거=의도적 유지) |

### 2-2. 폭발 (실사용 `Vanilla121ExplosionSupplier`)
`ServerExplosion.hurtEntities`/`ExplosionDamageCalculator.getEntityDamageAmount` 직접 대조:
- 반경 `strength×2`, 정규화거리 `√distSq/(strength×2)`, 방향 위치 `TNT=발, 그외=눈`, 노출 `getSeenPercent`.
- 데미지 `(impact²+impact)/2 × 7 × (strength×2) + 1`, impact `(1−정규화)×노출`. ✅
- 넉백 `impact × (1−clamp(저항+0.15×blastLv, 0,1))` (Minestom이 마부 속성 자동적용 안 해 명시합산). ✅
- 블록레이 16³ 셸, 스텝 0.3, `strengthLeft −= 0.22500001`, 저항 `−(resist+0.3)×0.3`(물/용암/waterlogged=100). ✅
- 불생성 1/3 확률(공기+아래 solid), 폭발 fall 보호=windCharge만(`applyExplosionHit(...false)`). ✅

### 2-3. 투사체
- **화살**(`AbstractArrow`): WATER_INERTIA 0.6·INERTIA 0.99·중력 0.05·1200틱(60s)·펀치 수평×0.6·크리리셋/바운스 ×0.2. ✅
- **활**(`getPowerForTime`): `(t² + 2t)/3`, t=틱/20. ✅
- **엔더진주**: 텔레포트 시 `ender_pearl` 5.0 HP + `resetFallDistance`. ✅
- **윈드차지**: 반경 1.2, 넉백배수 1.22, 직격 1 HP, 무중력·무드래그, fall 보호. ✅
- **스플래시포션**: 후보 AABB `inflate(4,2,4)`, 근접도 `1−√distSq/4`(AABB-AABB 거리), 즉시회복 `4<<amp`·즉시피해 `6<<amp`(+0.5 반올림). ✅

### 2-3b. 석궁 (CRYSTAL 킷 — 멀티샷/퀵차지 충전 석궁)
`CrossbowItem`/`ProjectileWeaponItem.shoot` 대조:
- 장전 `25 − 5×quickCharge`틱(quick3→10틱) = 바닐라 `floor(modifyCrossbowChargingTime(1.25)×20)`. ✅
- 발사 파워 3.15(폭죽 1.6), useDuration 72000. ✅
- 멀티샷 3발 각도 `0 / −10 / +10°` = 바닐라 `2×spread/(size−1)` 분포(spread 10°). ✅
- 퀵차지 시작/중간 로드 사운드 레벨별 분기. ✅

### 2-4. 유체 (`FluidSimulation`/`FluidFlowVectorCalculator`)
- dropOff: 물 1 / 용암 2(네더 1) — `WaterFluid/LavaFluid.getDropOff` 일치. ✅
- 틱 딜레이: 물 5 / 용암 30(네더 10), slopeFindDistance 물 4 — 일치. ✅
- (이전 세션에서 소스 측면확산 `sourceNeighborCount>=3` 게이팅·falling·canPassThroughWall·용암 오르막 ×4 이미 정합. 15 FluidSimulationTest 통과.)

### 2-5. 효과 / 토템 / 멘딩 (미세 디테일)
- **효과 적용 간격**: regen `50>>amp`·poison `25>>amp`·wither `40>>amp`, 즉시회복 `4<<amp`·즉시피해 `6<<amp`. **고진폭 0-가드**까지 일치: 바닐라 `interval>0 ? duration%interval==0 : true`를 `CombatPotionEffect.canApplyUpdateEffect`가 동일 구현(나눗셈 예외 없음). ✅
- **토템**: 1.21.x 데이터구동 — `DEATH_PROTECTION` 컴포넌트의 `deathEffects()`를 그대로 적용(+`setHealth(1.0)`+파티클 status 35). 바닐라 totem 아이템 컴포넌트(Regen II/FireRes/Absorption)와 동일, 하드코딩 아님. ✅
- **XP병**: 경험치 `3 + rand(5) + rand(5)`(3~11), levelEvent 2002, 바닐라 orb 값 분할. ✅
- **멘딩**(`MendingListener`): 바닐라 `ExperienceOrb.repairPlayerItems`와 동일 — 손상된 mending 아이템 무작위 선택, 내구 **2/XP**, `leftover = value − repair×value/(2×value)` 정수 floor 재귀. MendingListenerAlignmentTest 3건 통과. ✅

## 3. 킷 무관 제거

- **엔티티/기능 구현 레벨 제거는 이미 완료** 상태(위 §0). 이번 재스캔에서 추가 제거 대상(킷 무관 *활성 메커닉*) **없음**.
- TRIDENT/FIREWORK/TNT/THORNS 잔존 참조는 바닐라 데이터테이블/enum(레지스트리)으로, 제거 시 1:1 바닐라 완전성 훼손 → 유지가 옳음.

## 3-1. 능동 편차 사냥 결과 — 의도적 비바닐라 2건 (둘 다 사용자 확정 유지)

주석 없는 누락/오구현까지 능동적으로 사냥(piercing·tipped arrow·cobweb·anchor·effect 0-가드·mending leftover 재귀 등)한 결과, 엔진 스코프의 **비바닐라는 정확히 2건**:
1. **무기 스왑(어트리뷰트 스와핑) 리셋 제거** — `VanillaAttackCooldownFeature`. 이전 세션에서 사용자가 명시 요청한 경쟁 PvP 메커닉. **유지**.
2. **리스폰앵커 차원무관 항상 폭발** — `VanillaExplosiveFeature`("Modified for PvP server"). 바닐라는 네더에서만 충전/스폰, 그 외 차원만 폭발. **이번 AskUserQuestion에서 "현행 유지(항상 폭발)" 답변** → CRYSTAL 앵커를 폭발 무기로 쓰기 위함. **유지**. (아레나=오버월드라 실동작은 바닐라 동일, 네더서만 분기.)

그 외 모든 항목은 디컴파일 1:1. **수정이 필요한(=비의도적) 편차는 0건.**

## 4. 결론

**디컴파일 1.21.11 + 데이터팩 JSON으로 인스코프 전 시스템을 독립적으로 fresh 재검증한 결과, 실제 편차 0건.** togar2 전투엔진과 org.qoneq 커스텀 재구현부(폭발·유체) 모두 모던 바닐라를 정밀하게 추적하고 있음을 1차 소스 직접 대조로 확인. 소스 변경 불필요(이미 1:1). 보호 통제는 사용자 방침대로 게이팅 유지.

## 5. 실서버 QA 권장
새 JAR로 실접속 후: 검↔도끼 강타·방패깨기, 크리/스위핑 발동, 폭발(크리스탈/메이스/윈드/앵커) 데미지·넉백 체감, 스플래시 근접도, 엔더펄 5HP, UHC 물/용암 흐름·양동이.
