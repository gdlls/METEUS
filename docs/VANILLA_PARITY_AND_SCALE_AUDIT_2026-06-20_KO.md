# 바닐라 1:1 정합 전수 재감사 + 대규모 수용 최적화 — 2026-06-20

> 이 보고서는 **이번 세션에서 새로 작성**된 단독 보고서입니다. 이전 차수 보고서의 결론을 그대로 인용하지 않고,
> 로컬 1.21.11 클라이언트 jar을 **이번 세션에 새로 디컴파일**하여 직접 대조했습니다. (세션 규칙 준수)

## 0. 요청 요약

1. 투사체 / 유체 / 전투엔진(전투 코어)을 바닐라 마인크래프트와 **1:1로 완벽 정합** — 사소한 부분까지.
2. 내 기존 지식이 아니라 **공식/순정에 가까운 신뢰 소스에서 직접 검색 + 크로스체크**.
3. 기존 보고서 무시, **새 보고서 작성**.
4. **킷과 무관하게 구현된 것 제거**.
5. **다운그레이드 없이** "짜잘짜잘" 최적화로 **100명 이상 수용** (진행 중이던 작업 이어서).

## 1. 검증 파이프라인 (이번 세션 신규 구축)

이전 세션의 디컴파일 산출물(`%LOCALAPPDATA%\Temp\mc-vanilla-1.21.11`)은 temp 정리로 53개 잔여 파일만 남아 사용 불가 상태였음 →
**전체 툴체인을 새로 구성**해 1.21.11 전 클래스를 Mojang 매핑으로 재디컴파일:

| 단계 | 도구 / 소스 | 비고 |
|------|------------|------|
| 클라 jar | `%APPDATA%\.minecraft\versions\1.21.11\1.21.11.jar` (31MB) | 로컬 정품 설치본 |
| Mojang 매핑 | `piston-data.mojang.com .../client.txt` (11.7MB, ProGuard 포맷) | 공식 매핑(official) |
| 리매핑 | NeoForged **AutoRenamingTool 2.0.18** (`--reverse`) | obf → Mojang 이름, 28,164 엔트리 |
| 디컴파일 | **Vineflower 1.12.0** | 6,600+ `.java`, `%LOCALAPPDATA%\Temp\mc-decomp\src` |

- 부여마법 수치는 데이터팩 JSON(`data/minecraft/enchantment/*.json`)을 1차 소스로 직접 대조(크로스체크).
- Fandom 미사용(세션 규칙). 1차 소스 = 디컴파일 코드 + 공식 매핑 + 데이터팩 JSON.

기준선: 작업 시작 시 `mvn -o clean test` = **284 통과 / 0 실패**.

## 2. 투사체 시스템 — 전수 대조 (편차 0, 수정 0)

킷이 실제 사용하는 투사체만 잔존(비킷 투사체는 이미 삭제됨, §6 참조). 각 항목 디컴파일 1:1 확인:

- **`CustomEntityProjectile`(물리 코어)**: leftOwner 면역(실제 바운딩박스 +1.0 확장), 디플렉트 재소유자(`redirectOwner`),
  삼각분포 부정확도 `0.0172275·spread`, 적분 순서(투척체=이동 전 / 화살=물관성만 이동 전·공기관성+중력 이동 후),
  `lerpRotation`(0.2), 히트박스 마진 `(age−2)/20 clamp[0,0.3]`, 거미줄 감속, 보이드 제거 — 전부 일치.
- **`AbstractArrow` / `Arrow`**: 중력 0.05, 물관성 0.6/공기 0.99, **데미지 `ceil(velocity_per_tick × baseDamage)`**,
  크리 `nextInt(dmg/2+2)+dmg`, 펀치 넉백 `정규화수평 × punch·0.6·저항 + 수직0.1`,
  hurt 실패 시 **REVERSE 디플렉트**(`×−0.5` 후 `×0.2`, yaw `+170~190` 랜덤) — `ProjectileDeflection.REVERSE`와 일치,
  1200틱(60초) 소멸은 **땅에 박혔을 때만** 누적, 팁드애로우 600틱 후 포션 소실 — 전부 일치.
- **활(`VanillaBowFeature`)**: 파워곡선 `(t²+2t)/3`, 크리(파워 1.0), 발사속도 `power×3`, 부정확도 1.0,
  **Power = `+0.5·lv+0.5` baseDamage 가산** ← `power.json`(`add` linear base 1.0 / per_level 0.5)과 수학적 등가(velocity 곱 전 가산이라 명중 시 `modifyDamage`와 동일 결과),
  **Punch = level** ← `punch.json`(`add` base 1.0 / per_level 1.0), **Flame = 화살 100초 점화 + 명중 시 타깃 5초** ← `flame.json`(`projectile_spawned: ignite 100.0`) — 전부 일치.
- **스플래시 포션(`ThrownPotion`)**: 중력 0.05, 투척체 적분순서, 근접도 게이트 `AABB-AABB 제곱거리 < 16` + `1−√d/4`,
  피해자 박스 픽마진 인플레 — 일치. (워터 포션 소화 경로는 킷에 워터 스플래시가 없어 비해당.)
- **윈드차지(`WindChargeProjectile`)**: 무중력·무드래그(공기/물 1.0), 직격 1.0, 블록히트 오프셋 `면법선×0.25`,
  폭발 = 넉백 전용, **반경 1.2 / 넉백배수 1.22** ← `WindCharge.java`(`RADIUS=1.2F`, `SimpleExplosionDamageCalculator(..., Optional.of(1.22F), ...)`)와 일치.
- **엔드크리스탈/폭발(`Vanilla121ExplosionSupplier`)**: 반경 `strength×2`, 블록레이 16³ 셸·스텝 0.3·감쇠 `(저항+0.3)·0.3`·레이감쇠 0.22500001,
  물/용암/워터로그 저항 100, 데미지 `(i²+i)/2·7·radius+1` (`i = (1−정규화거리)·노출`), TNT는 발높이/그 외 눈높이 방향,
  블래스트보호 넉백저항 **가산** capped 1.0 — `ServerExplosion`과 일치.

> 결론: 투사체 알고리즘/수식 **편차 없음**. 코드 수정 없음.

## 3. 유체 시스템 — **실제 편차 1건 발견 및 수정** ★

`FluidSimulation`(바닐라 `FlowingFluid` 커스텀 재구현)을 `FlowingFluid.java`와 정밀 추적 대조.

대부분 정확(드롭오프 물1/용암2·네더1, 슬로프 탐색 물4/용암2·네더4, 틱딜레이 물5/용암30·네더10,
`getNewLiquid` 레거시레벨 ↔ 바닐라 amount 역변환, 소스변환 2+인접·하단 고체/소스, 물↔용암 상호작용, 현무암) 하나의 실제 편차 발견:

### [수정] 소스의 "낙하 중 측면 확산" 조건 (`FlowingFluid.spread`)

- **바닐라**: 블록이 아래로 흐른 뒤, **인접 동종 소스가 3개 이상**(`sourceNeighborCount >= 3`)일 때만 옆으로도 퍼짐.
  → 공중에 놓인 **단일 물/용암 소스는 곧장 수직 낙하**(1칸 폭포·물 엘리베이터의 기본 동작).
- **기존 구현(버그)**: `if (currentLevel != 0) return;` — "이 블록이 소스인가"로 게이팅 → **단일 소스를 구덩이 위에 놓으면 옆으로 부채꼴 확산**.
- **영향**: UHC 킷의 물/용암 양동이 절벽 운용(워터 무브, 용암 캐스팅) 시 바닐라와 다른 퍼짐.
- **수정**: `sourceNeighborCount(instance, origin, lava) >= 3` 게이트로 교체 + 헬퍼 신설(바닐라처럼 waterlogged도 물 소스로 카운트).
- **테스트**: 잘못된 동작을 검증하던 `sourceWaterFlowsSidewaysEvenWhenItCanFlowDown` 테스트를 **바닐라 동작으로 정정**
  (`loneSourceOverHoleFallsStraightDownWithoutSpreadingSideways` = 아래만 level 8, 4면 air) +
  `sourceWithThreeSourceNeighboursAlsoSpreadsSidewaysWhileFalling`(소스 3+이면 측면 확산) 신규 추가.

> `FluidSimulationTest`: 14 → **15 통과**.

## 4. 전투엔진 — 전수 대조 (편차 0, 수정 0)

- **공격 파이프라인(`VanillaAttackFeature` ↔ `Player.attack`)**: 기본데미지 `×(0.2+s²·0.8)`, 마법뎀 `×s`,
  0데미지 가드(메이스 보너스 가산 전), 강타 `s>0.9`, 스프린트=강타∧스프린트, 크리 `×1.5` 후 마법뎀 가산, 스프린트 넉백 +1,
  **메이스 스매시** 공식(`≤3:4d / ≤8:12+2(d−3) / else:22+d−8`)·밀도 `+0.5·lv·낙하`·반경 3.5·파워 0.7·강타임계 5블록,
  **돌풍(wind_burst)** `[1.2,1.75,2.2]`·반경 3.5, 윈드차지 펀치 디플렉트(AIM_DEFLECT), 사거리 `(maxReach+3.0)²` — 일치.
- **데미지 파이프라인(`VanillaDamageFeature` ↔ `LivingEntity.hurtServer`)**: 순서 = 난이도 스케일 → 플레이어 0뎀 무효 →
  음수 클램프 → 화염저항 → 방패 → 동결 ×5 → 헬멧 ×0.75 → NaN/Inf→MAX → 무적창(추가뎀 무음·창 미리셋) →
  Breach + 방어구 보호 → 탈진 → lastHurt 항상 갱신 → 넉백(`no_knockback` 태그 게이팅) → 토템 → 사망 — 완전 일치.
- **방어구/부여마법/넉백/효과/음식·재생/낙하**: 핵심 수식 스팟체크 일치(인성 분모 `2+t/4`, Breach 가산 차감,
  블래스트보호 가산, 즉시효과 `4<<amp`/`6<<amp` 등). 이전 차수에서 정렬 완료된 부분 재확인.

> 결론: 전투엔진 알고리즘/수식 **편차 없음**. 코드 품질이 매우 높음(전 함수에 바닐라 출처 주석).

## 5. 킷 무관 코드 제거 상태

킷 8종(SWORD/AXE/DPOT/NPOT/UHC/SMP/MACE/CRYSTAL)의 실제 아이템 구성 기준, **비킷 구현체는 이미 전부 삭제**되어 있음
(작업 트리 기준): 삼지창(Trident/Impaling), 낚싯대(FishingRod/FishingBobber), 분광화살(SpectralArrow), 눈덩이(Snowball),
달걀(ThrownEgg), 폭죽(FireworkRocket), TNT(+ExplosivePrime), 링거링/AreaEffectCloud, Thorns, ChorusFruit, Legacy 블록 등.

이번 세션 잔여 정리:
- **`MiscProjectileFeature` javadoc 정정**: "snowballs, eggs and ender pearls" → 실제 처리 대상(엔더펄·윈드차지)로 수정.
  (실제 처리부 `VanillaMiscProjectileFeature`는 이미 ENDER_PEARL/WIND_CHARGE만 처리.)
- 잔존 언급은 무해(코스메틱 FIREWORK 파티클=치장 기능이라 스코프 외 / 킬아이콘 trident 분기=죽은 방어코드 / `DamageTypeInfo`의 바닐라 데미지타입 테이블=정합 목적 유지).

## 6. 대규모 수용 최적화 (다운그레이드 0)

### 6-1. [수정] 스플래시 포션 후보 탐색 — 인스턴스 전체 스캔 → 공간 질의

- **문제**: `ThrownPotion.applySplash`가 스플래시마다 `instance.getEntities()`로 **인스턴스 전체 엔티티를 순회**.
  포션 킷 4종(DPOT/NPOT/SMP/MACE)이 스플래시를 난사 → 공유 FFA(100명 단일 인스턴스)에서 스플래시당 O(전체 엔티티).
  (폭발 공급자는 이미 `getNearbyEntities`를 쓰는데 포션만 누락이었음.)
- **수정**: 근접도 게이트(제곱 AABB 거리 < 16, 즉 ~4블록)를 통과할 수 있는 모든 후보를 포함하는 반경(`7.0`)으로
  `getNearbyEntities(hitPosition, 7.0)` 공간 질의 후 기존 박스 테스트 유지 → **결과 동일, 스캔량 대폭 축소**.

### 6-2. 핫패스 현황 점검 (이미 최적화됨 — 변경 없음)

이전 perf 패스들이 이미 탄탄하게 처리해 둠을 재확인(불필요한 위험한 변경 회피):
- 스코어보드: 더티플래그 + 컨텍스트키 diffing + 라인 단위 setLine(변경분만) + 탭 10초 스로틀(인원 불변 시).
- 이동 핸들러: 코스메틱(전투 중 비활성·산술 선검사·쿨다운), 보호(경계/보이드 산술), `can_build` 태그 캐싱, AFK 활동기록 1초 스로틀.
- 투사체/안티치트/넉백: 틱당 유체 스캔 최소화, sin/cos 사전계산 등.

### 6-3. 수용량 추가 확보 권고 (코드 무위험 — 운영 적용 항목)

코드는 이미 촘촘히 최적화되어, 100명 → 그 이상은 **JVM/런타임 튜닝**이 가장 큰 레버입니다(무체감):
- **GC**: Generational ZGC(`-XX:+UseZGC -XX:+ZGenerational`) 또는 G1(`-XX:+UseG1GC -XX:MaxGCPauseMillis=20`).
  틱 스파이크의 주원인이 GC 정지이므로 100명+에서 체감 차이가 큼.
- **힙**: 인원 규모에 맞게 `-Xms`=`-Xmx` 고정(예: 8~12G)로 리사이즈 정지 제거.
- **콘솔 stdout 블로킹 주의**: 로그는 파일 리다이렉트 권장(콘솔 직결 시 IO 블로킹이 틱을 잡음).
- **뷰 거리**: `minestom.chunk-view-distance`는 게임플레이(렌더 거리) 영향이라 "다운그레이드"로 분류 → 본 세션 미변경.
  필요 시 운영 판단으로 8→7 조정 가능(엔티티 뷰 거리는 FFA 상대 가시성 때문에 낮추지 말 것).

## 7. 변경 파일 요약 (소스)

| 파일 | 변경 |
|------|------|
| `util/FluidSimulation.java` | 소스 측면확산 조건 `currentLevel!=0` → `sourceNeighborCount>=3` + 헬퍼 신설 (바닐라 정합) |
| `util/FluidSimulationTest.java` | 비바닐라 검증 테스트 정정 + 소스3+ 측면확산 테스트 추가 (14→15) |
| `entity/projectile/ThrownPotion.java` | 스플래시 후보 탐색 전체스캔 → `getNearbyEntities(7.0)` (스케일 최적화, 결과 동일) |
| `feature/projectile/MiscProjectileFeature.java` | stale javadoc 정정 |

## 8. 실서버 QA 필수 (유닛 테스트 ≠ 실플레이 검증)

> 세션 규칙: 테스트 통과는 helper/정렬 단위 검증일 뿐, 아래는 **실서버에서 별도 확인** 필요.

1. **[유체·핵심]** UHC 킷에서 물/용암 양동이를 **공중/절벽 위에 놓았을 때 곧장 수직 낙하**(부채꼴 확산 X) 확인.
   바닥/벽면 흐름, 무한수원(1×3 트렌치), 물↔용암(흑요석/조약돌/돌) 정상.
2. **[포션·스케일]** 다수 인원 환경에서 스플래시 포션이 **근접 상대에게만 정상 적용**(범위/근접도 체감 동일), 누락/오적용 없음.
3. 메이스 스매시/돌풍, 윈드차지 점프·디플렉트, 크리스탈 폭발 연쇄·넉백, 화살 크리/펀치/Flame.
4. 100명+ 부하 시 TPS 안정(특히 포션 난사 구간) — GC 튜닝 적용 전/후 비교 권장.
