# 바닐라 1.21.11 전수 재감사 + 리팩토링 보고서 (2026-06-11)

> **이 보고서는 기존 보고서를 일절 참조하지 않고 처음부터 새로 작성되었습니다.**
> 이전 세션들의 감사 결론도 신뢰하지 않고 전부 재검증했으며, 그 과정에서
> **이전 세션이 "수정"이라며 오히려 바닐라에서 멀어지게 만든 항목 6건**을 발견해 복구했습니다.

## 0. 검증 방법론 (정보 크로스체킹)

이번 감사의 1차 소스는 위키가 아니라 **진짜 바닐라 코드**입니다.

1. **로컬 1.21.11 클라이언트 jar** (`%APPDATA%\.minecraft\versions\1.21.11\1.21.11.jar`)
   - Mojang 공식 매핑(client.txt, piston-data에서 다운로드)
   - NeoForged AutoRenamingTool로 리매핑 → Vineflower로 디컴파일
   - 결과: **읽을 수 있는 바닐라 1.21.11 소스 1,100+ 파일** (`%LOCALAPPDATA%\Temp\mc-vanilla-1.21.11\src`)
2. **바닐라 데이터팩 JSON** (jar 내부 `data/minecraft/`)
   - 인챈트 정의 43종, damage_type 47종, damage_type 태그 33종 전부 덤프해 대조
3. **Minestom 소스** (`minestom-2026.04.13-1.21.11-sources.jar`) — 엔진이 이미 해주는 것/안 해주는 것 구분용

교차검증: 디컴파일 소스 ↔ 데이터팩 JSON ↔ (보조) minecraft.wiki. 수치가 셋 중 하나라도 어긋나면 디컴파일 소스를 따랐습니다.

## 1. 이전 세션의 오류 정정 (가장 중요)

이전 보고서·메모리에 "바닐라 일치 확인"으로 기록되어 있었지만 **실제 바닐라 코드와 달랐던 항목**:

| # | 항목 | 이전 세션의 "수정" | 실제 바닐라 1.21.11 | 근거 |
|---|------|-----------------|------------------|------|
| 1 | 메이스 스매시 넉백 반경 | 16-17차에서 3.5 → 2.5로 변경 | **3.5** | `MaceItem.SMASH_ATTACK_KNOCKBACK_RADIUS = 3.5F` |
| 2 | Flame 화살 불 틱 | 16-17차에서 2000틱 → 100틱으로 변경 | **화살 자체 100초(2000틱) 점화** (타깃 5초는 명중 시 별도 적용) | `flame.json: projectile_spawned ignite duration=100.0` + `AbstractArrow.onHitEntity: igniteForSeconds(5.0F)` |
| 3 | 화살 바운스 | 7차에서 ×(-0.5), yaw 고정 +180으로 변경 | **×(-0.5) 후 추가로 ×0.2 (총 -10%), yaw += 170+rand·20 (랜덤)** | `ProjectileDeflection.REVERSE` + `onHitEntity`의 `scale(0.2)` |
| 4 | 화살 바운스 조건 | 10차에서 "방패 막을 때만 바운스"로 변경 | **hurt 실패 시 항상 바운스** (무적프레임 포함) + 타깃 불 틱 복원 | `AbstractArrow.onHitEntity` else 분기 |
| 5 | 무적프레임 추가데미지 | 9차에서 "애니메이션/넉백 정상 적용"으로 변경 | **무음 적용** — 넉백 X, 사운드 X, 애니메이션 X, 무적창 리셋 X | `LivingEntity.hurtServer` `$$7=false` 경로 |
| 6 | 윈드차지 투척 사운드 피치 | 6차에서 고정 1.0으로 변경 | **0.4/(rand·0.4+0.8) 랜덤** (진주와 동일 공식) | `WindChargeItem.use()` |
| 7 | 스위핑 발동 조건 | 7차에서 fallDistance==0 조건으로 변경 | fallDistance 조건 없음 — **수평 이동량 < 이속×2.5** | `Player.isSweepAttack()` |
| 8 | 스플래시 포션 거리 | 4차에서 발-발 3D 거리로 변경 | **AABB-AABB 거리** (포션 박스 ↔ 피해자 박스+픽마진) | `ThrownSplashPotion.onHitAsPotion()` |

## 2. 신규 발견·수정된 바닐라 편차 (이번 세션)

### 근접 전투 엔진
- **강공격 임계값**: 0.848 → **0.9** (`getAttackStrengthScale(0.5F) > 0.9F`)
- **메이스 스매시 + 크리티컬**: 바닐라는 스매시에도 크리(×1.5) 적용 가능 → `!maceSmash` 차단 제거
- **메이스 스매시 사운드 누락**: `ITEM_MACE_SMASH_GROUND`/`_GROUND_HEAVY`(공격자 낙하>5)/`_AIR` 추가 (타깃 onGround 기준)
- **메이스 스매시 조건**: 바닐라는 onGround 검사 없음 (`fallDistance > 1.5 && !isFallFlying`만)
- **메이스 넉백 방향**: 3D 정규화 벡터의 xz 사용(수평 재정규화 제거), 관전자/크리에이티브 비행 제외
- **스프린트 넉백 사운드**: hurt **이전**에, 데미지 성공 여부와 무관하게 재생
- **윈드버스트 재구현**: 단순 Y속도 → **공격자 중심 반경 3.5 폭발** (knockback_multiplier 레벨별 [1.2/1.75/2.2], 주변 엔티티도 밀림, exposure 적용, GUST_EMITTER_LARGE, 폭발 사운드 규격 4.0/(1+r·0.2)·0.7)
- **쿨다운 리셋**: held slot 이벤트 + isSimilar → **틱마다 아이템 타입(material)만 비교** (MACE 킷 메이스 2자루 전환 시 쿨다운 유지 — `ItemStack.isSameItem`)
- **공격 사거리 검증**: 자체 +1.5 보정 → **바닐라 서버 검증식** `눈→AABB 거리 < (interaction_range + 3.0)²` (`ServerGamePacketListenerImpl.handleInteract`)
- **크리티컬 조건**: SLOW_FALLING·엘리트라 명시 조건 제거 — 바닐라는 fallDistance로 흡수 (슬로우폴링/공중부양은 fallDistance 상시 리셋; 활공은 1.0 캡이라 **활공 중 크리 가능**이 바닐라)
- **스위핑 데미지**: per-victim `(1 + ratio·쿨다운적용베이스 + 그 피해자 기준 인챈트 데미지) × 공격차지` — **Sharpness가 스윕 피해자에게도 적용** (5차에서 잘못 제거됐던 것)
- **스위핑 제외 대상**: 아머스탠드 전체 → **marker 아머스탠드만** 제외
- **방패 각도 버그**: 실질 45° 원뿔로 동작하던 것 → **바닐라 90°(전방 반구)**, 머리 yaw 기준 수평 시선벡터, 소스 위치 없으면 차단 안 됨
- **방패 차단 넉백**: 공격자 반동 → **차단한 쪽이 0.5 넉백** (`blockedByItem`), 추가로 차단돼도 0.4 hurt 넉백 적용(no_knockback 태그만 면제)
- **방패 해제 연출**: entityStatus 30/9 → 바닐라 `BlocksAttacks.disable()`처럼 SHIELD_BREAK 사운드(0.8/0.8~1.2) + 사용 중지
- **Breach 적용 위치**: 방어값 ×(1-0.15L) → **방어 비율(g/25)에서 0.15L 차감 후 [0,1] 클램프** (`CombatRules.getDamageAfterAbsorb` + `modifyArmorEffectiveness`)
- **bypasses_resistance**: 저항만 스킵하도록 (인챈트 EPF까지 스킵하던 것 수정; 전체 스킵은 bypasses_effects=[starve]만)
- **넉백 면제**: DROWN 하드코딩 → **minecraft:no_knockback 레지스트리 태그** 전체 적용 (magic, ender_pearl, fall, 화염류 등 29종)
- **데미지 익조스천 게이트**: 방어구 적용 전 데미지 → **흡수(노란 하트) 차감 후 실제 체력 데미지 > 0**일 때만

### 낙하/임펄스 (MACE 킷 핵심)
- **낙하 데미지 공식**: `ceil((fd-안전거리)×배율)` → **`floor((fd + 1.0E-6 - 안전거리)×배율)`** (1.21.x 변경 — 4.5블록 낙하 = 1이 아닌 1, 3.5블록 = 0)
- **임펄스 컨텍스트 시스템 신규 구현** (`Player.currentImpulseImpactPos`):
  - 메이스 스매시 / 윈드차지 폭발 피격 시 임팩트 높이 기록 + 40틱 grace
  - 착지 시 유효 낙하거리 = `min(fallDistance, impactY - 현재Y)` → **윈드차지 점프·메이스 콤보 낙하 보호가 바닐라처럼 동작**
  - 진주 텔레포트·거미줄 접촉 시 컨텍스트 리셋
- **물/용암 낙하거리**: 물 접촉=리셋, **용암은 틱당 ×0.5** (이전: 둘 다 리셋)
- **엘리트라 활공 캡**: fallDistance를 1.0으로 "설정" → 바닐라처럼 **누적 후 1.0 초과분만 캡** (느린 활공 dy>-0.5b/t일 때만)
- **거미줄 접촉**: fallDistance 리셋 추가 (`makeStuckInBlock`)
- **메이스 착지 추가 파티클**: 타깃 onGround 스매시 시 `setSpawnExtraParticlesOnFall` 플래그 연동

### 투사체
- **inaccuracy 분포**: 가우시안×0.0075 → **삼각분포 ±0.0172275×inaccuracy** (`random.triangle`)
- **소유자 면역**: 5틱 고정 → **leftOwner 방식** (투사체 AABB+이동+1.0 팽창 박스가 사수 박스를 벗어날 때까지)
- **투척체 적분 순서**: 진주/포션/XP병은 **중력→관성→이동** (화살은 이동→관성→중력 유지) — 바닐라 궤적 일치
- **회전 보간**: ±180° 랩어라운드 추가 (`lerpRotation`)
- **멀티히트**: 틱당 첫 충돌만 → 경로상 전 엔티티 거리순 처리 (피어싱 크로스보우가 한 틱에 여러 명 관통)
- **진주 텔레포트 사운드**: ENDERMAN_TELEPORT → **ENTITY_PLAYER_TELEPORT** (12차 정보가 틀림)
- **진주/윈드차지 스폰 높이 스왑 수정**: 진주 = 눈-0.1, 윈드차지 = 정확히 눈높이 (반대로 되어 있었음)
- **윈드차지**: 물 드래그 0.8 제거(공기·물 모두 **드래그 1.0**, `getLiquidInertia`), 폭발 방향 **눈높이 기준**, 폭발 데미지 없음·넉백만(×1.22, exposure·폭발넉백저항 적용), GUST_EMITTER_SMALL 1개, 사운드 4.0 볼륨 규격, **엔드크리스탈·윈드차지 통과**(canHit 제외), 플레이어 피격 시 임펄스(낙하 보호) 부여
- **화살 물 진입 시 piercingIgnore 초기화 제거** (바닐라는 블록 명중 시에만 리셋)
- **크로스보우**: use duration charge+3 → **72000** (충전 완료 후에도 우클릭 유지 동안 감속 유지 — 1.21.x 동작), 멀티샷 측면 피치 **인덱스 결정식**(1→0.63, 2→0.43 베이스), 측면 화살 **카메라 up축 회전**(Rodrigues; 수직 조준 시 차이), 충전 후 강제 use 종료 제거
- **활**: 파워 공식 float 연산 (크리 임계 일치)
- **스플래시 포션**: AABB 거리 + 픽업마진, 직격 특례 제거(박스 거리 0이라 자연히 proximity 1)

### 폭발
- **활성 서플라이어(Vanilla121ExplosionSupplier) 물 저항 누락**: ray marching에 물/용암/waterlogged → **저항 max(블록,100)** 적용 (물 뒤 블록 보호 — CRYSTAL 킷 필수)
- **onExplosionHit 임펄스 연동**: 폭발 피격 플레이어에 임팩트 기록 (윈드차지 소스일 때만 낙하 무시)
- TNT 연쇄 점화 분기 제거 (TNT 비획득)

### 유체 (UHC 킷 핵심)
- **FluidSimulation 코어를 바닐라 `FlowingFluid` 알고리즘으로 재작성**:
  - 흐름 블록이 틱마다 `getNewLiquid` 재계산 (이웃 최저 레벨 + dropOff, 위에 유체면 falling 8)
  - **용암 dropOff 2** (네더 1) — 블록스테이트 레벨이 0,2,4,6으로 바닐라와 동일 (이전: 1씩 증가)
  - 소스 변환: 인접 소스 2+ && **아래가 isSolid()** 또는 소스 (waterlogged 이웃도 소스로 카운트)
  - **확산 타깃에 getNewLiquid 기록** — 두 소스 사이 공기가 즉시 소스화 (무한 물)
  - 즉시 BFS 제거(recede) 폐지 → 바닐라처럼 링별 5틱 캐스케이드 감쇠
  - 소스 용암+물 접촉 = **흑요석** (이전: 코블), 흐르는 용암+물 = 코블, 용암이 물로 낙하 = 돌
  - 블록 변경 시 인접 유체 wake-up (바닐라 neighborChanged)
- **FluidUtil 높이 공식**: (amount+1)/8류 매핑 → **amount/9** (`getOwnHeight`), **위에 같은 유체면 1.0**, waterlogged = 소스(8/9)
- isTouchingWater를 AABB 기반 getFluidHeight로 단일화

### 신규 배선 (킷 필수인데 미구현이던 것)
- **XP병 투척 전체 구현** (NPOT/SMP/CRYSTAL 킷 64개씩 보유했는데 우클릭이 무동작이었음):
  - `ExperienceBottleItem.use()`: 사운드 0.5/(0.4/(r·0.4+0.8)), 파워 0.7, -20° 피치 바이어스, inaccuracy 1.0
  - 병 파괴: levelEvent 2002 (색 -13083194) + 경험치 3+rand(5)+rand(5) 오브
- **멘딩 수리 구현** (`ExperienceOrb.repairPlayerItems`): 오브 픽업 → 손상된 멘딩 장비 중 랜덤 1개 2내구/1xp 수리(잔여 xp 정수 내림: 1내구=0xp), 캐스케이드, 잔여는 바닐라 레벨 공식으로 경험치 바에 적립

## 3. 킷 무관 구현 제거 (10파일 삭제 + 분기 정리)

킷 8종(SWORD/AXE/DPOT/NPOT/UHC/SMP/MACE/CRYSTAL)에서 획득 불가능한 시스템:

| 삭제 | 사유 |
|------|------|
| `SpectralArrow` + 활/크로스보우/탄약선택 분기 | 분광 화살 비획득 |
| `FireworkRocketProjectile` + 크로스보우 폭죽 발사 | 폭죽 비획득 (크로스보우 파워 3.15 고정) |
| `TntEntity` + 점화 리스너 + `ExplosivePrimeEvent` + primeExplosive API | TNT 비획득 |
| `AreaEffectCloud` + 링거링 포션 분기 + addLingeringPotionEffects API | 킷은 스플래시만 |
| `ChorusFruitUtil` + TeleportRandomly 분기 | 코러스 비획득 |
| `ThornsEnchantment` (동작 클래스) | 킷 방어구에 가시 없음 — 레지스트리 행은 무동작으로 유지 |
| `FairKnockbackFeature`, `LegacyBlockFeature`, `LegacyVanillaBlockFeature`, `CombatFeatures.legacyVanilla()` | 1.8 레거시 — 서버는 MODERN 전용 |
| `VanillaAttackFeature.applyPiercingAttack` (창 관통) | 창(spear) 비획득 |
| 레거시 분기 인라인 제거 | 쿨다운/데미지/익조스천/재생/크리티컬/방어구 feature의 `version.legacy()` 삼항들 |

유지(문서화된 결정): `CombatVersion` enum과 `FeatureType.VERSION`(API 호환), `Tool`/`ArmorMaterial`/`CombatPotionType`의 비활성 데이터 테이블, SMITE/BANE 레지스트리 행(플레이어 상대 무효과·바닐라 정합), 음용 포션 경로(동일 시스템).

## 4. 검증 후 "일치" 확정 항목 (수정 불필요)

- 넉백 수치 전부: 기본 0.4, extra = 인챈트레벨/2 + 스프린트 0.5 (`LivingEntity.getKnockback`의 `/2.0F` 포함), 수직 min(0.4, y/2+str), 랜덤 임계 1.0E-5
- **스프린트 해제 + ×0.6 감속은 1.21.11에도 존재** (`causeExtraKnockback`, strength>0일 때만) — 현행 유지
- **스윙(헛스윙 포함) 시 쿨다운 리셋은 바닐라 서버 동작** (`ServerPlayer.swing → resetAttackStrengthTicker`)
- 방어구/EPF/저항 공식, 난이도 HARD ×1.5, 무적프레임 창 구조
- 인챈트 데이터 전수 일치: Power(+0.5L+0.5)/Punch(L)/FireAspect(4초·L,직접타만)/Density(0.5L/블록)/Breach(-0.15L)/Multishot(+2발,+10°)/Piercing/QuickCharge(-5틱)/SweepRatio(L/(L+1))/Prot(1)/BlastProt(2+폭발넉백저항0.15L)/FeatherFalling(3)/Unbreaking(방어구 0.7@U3)
- 활: 파워커브·발사음 피치·eye-0.1·crit==1.0·인피니티 소비 규칙 / 크로스보우: 충전 25-5L·로딩 사운드 진행(0.2/0.5)·발사파워·내구도
- 메이스 스매시 데미지 곡선(4d / 12+2(d-3) / 22+(d-8)) + Density·낙하거리, 스매시 데미지에 쿨다운 미적용
- 폭발: 16³ 레이, 0.225 감쇠, (0.7+0.6r) 강도, 데미지 (i²+i)/2·7·2r+1, 노출도 그리드, 눈높이 방향, 크리스탈 6.0/앵커 5.0+화염+오프핸드 글로우스톤 규칙, 폭발은 hurt-넉백 없음(전용 push만)
- 진주: 파워 1.5/쿨다운 20틱/oldPosition 텔레포트/5HP ender_pearl 타입/주인 사망 시 소멸, 윈드차지 쿨다운 10틱(useCooldown 0.5F)
- 화살: 데미지 ceil(속도×베이스), 크리 +rand(d/2+2), 펀치 0.6L 수평+0.1y push, 물 관성 0.6, 1200틱 디스폰, 틱드 화살 효과 /8
- 토템: DEATH_PROTECTION 컴포넌트·양손·체력 1.0·상태 35, 음식·재생·익조스천 상수(0.05/0.2/0.1/6.0 등), 레겐 간격 50>>amp
- DamageTypeInfo ↔ 실제 태그/JSON 전수 대조 일치 (bypasses_armor 19종 등)
- 용암 접촉 4.0/10틱 + 15초 점화, 마그마 1.0 HOT_FLOOR, 거미줄 이동 배율

## 5. 알려진 한계 / 의도적 잔여 편차

| 항목 | 내용 |
|------|------|
| 윈드차지 펀치 디플렉트 | 바닐라는 주먹으로 윈드차지를 쳐서 방향 전환 가능(`AIM_DEFLECT`, noDeflect 5틱) — Minestom 비-living 공격 이벤트 경로 미구현. 실전 빈도 낮음 |
| 엔더마이트 5% | 몹 AI 부재로 미구현 |
| 폭발 블록 드랍/decay | PvP 아레나 정책상 드랍 생략 |
| 폭발 TRIGGER 블록 상호작용 | 버튼/문 토글 미구현 (아레나에 해당 블록 없음) |
| 사수 속도 상속 | `getKnownMovement` 대응 — Minestom 플레이어 velocity 추적 한계 내에서 일치 |
| canPassThroughWall | 유체 확산의 벽면 차단(울타리 등) 미구현 |
| waterlogged 블록의 유체 틱 | waterlogged 자체는 확산원으로 틱되지 않음(소스 카운트만) — 킷 배치 불가 |
| 음용 포션/우유 등 | 킷 비획득이나 동일 시스템 내 소규모 경로라 유지 |

## 6. 테스트

- **251개 전부 통과** (기준선 263 → 킷 무관/구식 테스트 19개 삭제, 신규·재작성 7개)
- 갱신: 임계 0.9, 메이스 3.5, 윈드버스트 [1.2/1.75/2.2], 낙하 floor 공식, 유체 amount/9, Breach 비율식, 크리 8조건, 스플래시 AABB 거리, 유체 트렌치 소스화/감쇠 캐스케이드, 멘딩 정수내림(이 테스트가 본 세션의 ceil 실수를 잡아냄)
- **주의: 테스트 통과 = 헬퍼/공식 검증이며 실서버 플레이 검증이 아님. 실서버 QA 별도 필요** (특히: 크로스보우 use 72000 클라 동기화, 윈드차지 점프 체감, 유체 흐름 시각, 멘딩/XP병)

## 7. 다음 세션 참고

- 디컴파일 소스 위치: `%LOCALAPPDATA%\Temp\mc-vanilla-1.21.11\src` (지워졌으면 본 보고서 0장 파이프라인 재실행)
- 실서버 QA 우선순위: ① 크로스보우 충전·발사 체감 ② 윈드차지/메이스 낙하 보호 ③ UHC 물·용암 흐름/돌 생성 ④ XP병→멘딩 ⑤ 방패 차단·도끼 해제
