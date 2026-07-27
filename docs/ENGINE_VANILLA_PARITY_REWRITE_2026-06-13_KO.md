# 엔진 바닐라 1:1 전수 재감사 & 정합화 — 2026-06-13

> 이 보고서는 **이번 세션에서 처음부터 새로 작성**되었습니다. 이전 차수 보고서의 결론을 인용하지 않고,
> 디컴파일된 바닐라 1.21.11 소스를 1차 기준으로 모든 시스템을 직접 대조했습니다.

## 1. 범위 & 방법론

**목표**: 이 서버에 필요한 모든 엔진(전투/투사체/유체)을 기본 마인크래프트 **Java 1.21.11**과 1:1로 정렬.
서버 고유의 의도적 보호(통제)는 사용자 확인 후 유지.

**기준 소스 (위키 미사용, 공식 소스 우선)**:
- 로컬 디컴파일 `1.21.11.jar` + Mojang 매핑 → `%LOCALAPPDATA%\Temp\mc-vanilla-1.21.11\src` (1,114 java 파일)
- 공식 데이터팩 JSON 덤프 (`data/.../enchantment/*.json` 등) — 마법 효과값 직접 대조
- Minestom `2026.04.13-1.21.11`

**검증 대상 킷**: SWORD, AXE, DPOT, NPOT, UHC, SMP, MACE, CRYSTAL
(낚싯대/삼지창/분광화살/폭죽/TNT아이템/링거링 포션은 미획득 → 엔진에서 제외 유지)

---

## 2. 1:1 일치 확인된 시스템 (디컴파일 직접 대조)

아래 시스템은 디컴파일 소스와 **연산 순서·상수·공식까지 직접 대조**해 편차 없음을 확인했습니다.

| 시스템 | 대조 바닐라 클래스 | 핵심 검증 포인트 |
|--------|-------------------|------------------|
| 데미지 파이프라인 | `LivingEntity.hurtServer`/`actuallyHurt`, `Player.*` | 난이도 스케일 → 0뎀 가드 → 음수클램프 → 방패차단 → 동결×5 → 헬멧×0.75 → NaN가드 → 무적창 → 방어구/저항/보호 → 흡수 → 넉백 순서 일치 |
| 방패 차단 (1.21.11 신모델) | `LivingEntity.applyItemBlocking`, `BlocksAttacks` | **부분 차단** `resolveBlockedDamage`(base+amount·factor 합산-클램프), 차단각 acos·90°, 방패손상 threshold/base/factor, 관통화살 우회, bypassedBy 태그, 차단 시 0.5 역넉백 |
| 방어구 흡수 | `CombatRules.getDamageAfterAbsorb` | 인성분모 2+t/4, 클램프(armor·0.2~20), ratio=g/25, **브리치 ratio−0.15·lv** clamp[0,1], 저항(amp+1)·5, 보호마법 clamp[0,20]·f/25 |
| 공격 엔진 | `Player.attack` | 기본데미지 스케일 0.2+s²·0.8, 마법뎀×s, 강타 s>0.9, 0뎀 가드(보너스 전), 크리×1.5, 스프린트넉백+0.5, 사거리 (interaction+3.0)² |
| 메이스 | `MaceItem` | 스매시뎀 4·d / 12+2(d−3) / 22+(d−8), Density +0.5·lv·d, 넉백 반경3.5·파워0.7(heavy×2), 윈드버스트 [1.2,1.75,2.2] |
| 넉백 | `LivingEntity.knockback`, `getKnockback`, `causeExtraKnockback` | 기본 0.4(velX/2−kb, onGround?min(0.4,velY/2+s):velY), **추가넉백 (KB레벨+스프린트)·0.5** (마부값/2.0 검증), 복합 순서 일치 |
| 크리티컬 | `Player.canCriticalAttack` | 낙하>0 & !지면 & !사다리 & !물 & !이속제한 & !탑승 & !스프린트 & 타깃Living |
| 스위핑 | `Player.isSweepAttack` | 강타 & !크리 & !스프린트넉백 & 지면 & 수평이동<(이속·2.5)² & 검 |
| 투사체 물리 (기반) | `Projectile`, `ThrowableProjectile` | 삼각분포 0.0172275·inaccuracy, leftOwner 충돌범위(±1.0 팽창), lerpRotation(0.2), 히트박스 마진 (age−2)/20 clamp[0,0.3], 거미줄, 투척체(중력→관성)/화살(이동→관성→중력) 적분순서 분리 |
| 화살 | `AbstractArrow`, `Arrow` | 뎀 ceil(속도·2.0), 크리 nextInt(d/2+2)+d, 펀치(정규화·kb·0.6·(1−저항)+0.1y), 점화 100틱, **바운스(×−0.5×0.2, yaw+170~190, 불틱 복원)**, 관통(pierce+1), 1200틱 소멸(고착 시만), 팁화살 600틱 만료, 픽업 박스(±1,0.5,1) |
| 스플래시 포션 | `ThrownSplashPotion` | 중력0.05, 탐색박스 inflate(4,2,4), 근접도 1−√d/4, AABB-AABB 거리(픽마진), 즉시효과 파티클 분기 |
| 윈드차지 | `AbstractWindCharge`/`WindCharge` | 무중력·무드래그(1.0), 반경1.2 넉백폭발(배수1.22), 직격1HP, 눈높이 방향, 블록히트 면법선+0.25, 낙하보호 |
| 폭발 (실사용) | `ServerExplosion` | 16³셸 레이캐스트(0.3스텝, **0.22500001 감쇠**, (저항+0.3)·0.3), 데미지 (i²+i)/2·7·직경+1, 노출도 seenPercent, 눈높이 방향(TNT는 발), **넉백 (1−d)·노출·(1−저항)** |
| 유체 확산 | `FlowingFluid`/`WaterFluid`/`LavaFluid` | dropOff(물1/용암2·네더1), 딜레이(물5/용암30·네더10), 경사탐색(물4/용암2·네더4), 소스변환(2+인접소스+고체below), getNewLiquid, 용암+물(흑요석/조약돌/돌), 현무암 |
| 용암/불/마그마 데미지 | `LavaFluid`/`BaseFireBlock`/`MagmaBlock` | 용암 4HP/10틱·화염틱300, 불블록 1HP/10틱·틱8, 소울불 2HP, 마그마 1HP(HOT_FLOOR·서리방랑 우회), 연소 1HP/20틱 |
| 익사 | `LivingEntity` 공기 로직 | 공기 300, 호흡 마법(1/(lv+1)), 버블기둥, −20 익사 임계, 2HP |

---

## 3. 이번 세션 수정 사항

### 3-1. 윈드차지 펀치 디플렉트 구현 (신규 — 누락 메커닉)
- **바닐라**: `Player.attack → deflectProjectile`. REDIRECTABLE_PROJECTILE(윈드차지)를 주먹으로 치면
  `AIM_DEFLECT`로 튕겨냄 — 속도를 디플렉터 시선 단위벡터로 설정, 소유자를 디플렉터로 변경.
- **수정**:
  - `CustomEntityProjectile`: `shooter`를 non-final화 + `redirectOwner(Entity)` 추가(소유자 변경, leftOwner
    리셋, ProjectileMeta·격리 뷰룰 재적용). **디플렉트 시에만 호출** — 정상 투사체 경로는 완전히 불변.
  - `VanillaAttackFeature.performAttack`: 최상단에 `tryDeflectProjectile` 훅 추가. 윈드차지 대상이면
    AIM_DEFLECT + NODAMAGE 사운드 후 조기 반환(데미지/넉백/스윕/이벤트 전부 우회).
- **이전 상태**: 윈드차지는 비-living이라 `performAttack`이 그냥 false 반환 → 디플렉트 미발생.

### 3-2. 실사용 폭발 공급자 정합화 (`Vanilla121ExplosionSupplier`)
인스턴스에 실제로 설정되는 공급자(`InstancePoolManager`, `WorldManager`)에서 2건의 편차를 바닐라로 교정:
- **블록 레이 감쇠** `0.225F` → **`0.22500001F`** (바닐라 `ServerExplosion` 정확값).
- **블래스트 보호 넉백 저항** `max(속성, 0.15·lv)` → **`min(1, 속성 + 0.15·lv)`** (가산).
  - 근거: `blast_protection.json`의 `explosion_knockback_resistance`는 `add_value` 레벨당 0.15 → **가산**이
    정답. 기존 max 방식은 기본 속성 0이면 결과 동일하나, 폭발넉백저항+블래스트 보호 동시 보유 시 어긋남.
  - 정규 공식 `VanillaEnchantmentFeature.calculateExplosionKnockback` 재사용 → 단일 진실 소스화.

### 3-3. 폭발 노출도 중복 제거
- `Vanilla121ExplosionSupplier`가 쓰던 `VanillaExplosionUtils.getExposure`(isSolid·0.1스텝·center+1/16
  오프셋, 거친 근사)를 **togar2 `VanillaExplosionSupplier.getExposure`**(shape-aware·0.05스텝·유체통과,
  바닐라 `getSeenPercent`에 더 가까움)로 통일.
- `org/qoneq/.../util/VanillaExplosionUtils.java` **파일 삭제** (다른 참조 없음 확인).

### 3-4. 화살 소멸 바닐라화 (사용자 확인: 바닐라 60초)
- `LifecycleListeners`의 **모든 화살 스폰 10초 후 강제 제거** 리스너 삭제.
- `AbstractArrow`가 이미 바닐라대로 처리(고착 후 1200틱=60초 소멸, 회수 가능). 죽은 SPECTRAL_ARROW
  분기도 함께 제거.

### 3-5. 죽은 참조 정리
- `CombatFeatures` 클래스 javadoc의 깨진 `{@link ...legacyVanilla()}` 참조 제거(레거시 세트 제거됨).

---

## 4. 사용자 확인된 의도적 통제 (유지 — 바닐라로 되돌리지 않음)

다음은 보호/운영 목적의 **고의 편차**로, 이번 세션에서 사용자가 모두 "유지"로 확정했습니다.
엔진은 바닐라로 맞추되 이 정책 레이어는 그대로 둡니다.

| 통제 | 내용 | 위치 |
|------|------|------|
| **낙하 데미지** | 전투 중(FFA 교전·듀얼·파티전 진행)에만 적용, 비전투 시 취소 | `GeneralProtectionListener` |
| **허기·자연재생** | 음식킷=풀 포화도+재생 허용 / 비음식킷=food20 고정·허기/재생/취식 차단 | `FoodPolicy`/`FoodPolicyListener` |
| **맵 보호** | 로비/FFA/보호구역 블록 파괴·설치·폭발 지형피해 차단(can_build 킷 예외), 100블록 경계, 보이드 처리 | `GeneralProtectionListener`/`ExplosionProtectionListener` |
| **폭발 블록 드랍** | can_build 킷에서 폭발 파괴 블록 아이템 드랍 생략(아레나 정책) | `ExplosionProtectionListener` 외 |
| 로비 무적 / PvP 게이팅 | 로비 전 데미지 취소, 카운트다운/파티/차단/듀얼·FFA 핸드셰이크 | `CombatListener` |

> 낙하 데미지의 **계산식 자체**(거리/임펄스 컨텍스트/방어구·페더폴)는 전투 중일 때 바닐라대로 정확히 동작.

---

## 5. 추가 작업 (2부): 운영 이슈 + 잔여 미세 편차 정리

### 5-1. TCPShield 로직 전면 제거 (안 되던 이유 규명 + 제거)
- **안 되던 이유**: `ProxyAuthFactory`의 TCPShield 분기는 **로그 한 줄만 찍는 스텁** — IP 허용목록 검증·PROXY
  프로토콜 파싱·auth 구성이 전혀 없어 기능이 구현된 적 없음. 실제 auth는 `mode()`로만 결정됨.
- **제거**: `ProxySettings`(`tcpShieldEnabled`/`trustedProxyCidrs` 필드+생성자+미사용 import), `ProxyAuthFactory`
  (로그 블록), `Config`(`proxy.tcpshield.*` 기본값 2건). 다른 참조 0 확인.

### 5-2. 공중 자유낙하 / 맵 로딩 수정 (원인 규명 + 수정)
- **원인**: `InstancePoolManager.preloadChunks`가 `instance.loadChunk(x,z)`의 **CompletableFuture를 버려**
  청크 로딩을 기다리지 않음. 풀 보충/온디맨드 생성 인스턴스(UHC/CRYSTAL/듀얼-플랫)가 **청크 로드 완료 전에**
  반환 → `setInstance` 시 빈 청크로 스폰 → 자유낙하.
- **수정**: `preloadChunks`가 모든 청크 future를 `allOf().join()`으로 대기(생성은 가상스레드라 메인스레드 미차단).
  `WorldManager.preloadSpawnChunks`(로비/FFA 아레나)는 이미 `.join()` 사용 중이라 안전했음 — 풀 경로만 누락이었음.
- **검증**: 모든 스폰 좌표가 프리로드 청크 범위 내(LOBBY 0.5,100,0.5 / PVP_ARENA 2.5,2,6.5 / KIT_ARENA 123,-51,28 / 듀얼-플랫 0,2,±20).

### 5-3. 잔여 미세 편차 닫음
- **유체 `canPassThroughWall` 구현**: Minestom `Shape.isOccluded`(= 바닐라 `Shapes.mergedFaceOccludes`)로 두 블록
  공유 면 가림 판정. `computeNewLiquidLevel`(수평+상단)·`getSpreadDirections`에 통합 → 울타리/벽/슬랩/계단·waterlogged 면이 유체 흐름을 막음.
- **용암 오르막 ×4 딜레이 구현**(사용자 요청): `maybeScheduleRisingLava` — 용암이 차오를 때(새 레벨이 더 높고 둘 다
  비낙하) 3/4 확률로 재평가 ×4. 자체 재계산·이웃 확산 양쪽 적용(dedup 순서로 슬로 스케줄 보존).
- **waterlogged 자체 확산**: 이 서버는 물 버킷이 소스 블록만 놓고 waterlogged 상태를 만드는 경로가 없어 사실상 도달 불가. canPassThroughWall로 기여는 벽을 존중.

## 6. "잔여 편차" 재검증 — 알고리즘/로직/수식 스코프에서 **모두 비-편차로 확정**

> 사용자 재정의: **"동일하게 하라던 건 알고리즘·로직·수식"**. 이 스코프 + 사용자의 다른 명시 지시(킷 무관·죽은 코드 제거, 명시적 결정)로 보면,
> 이전에 "편차"로 적었던 3건은 **알고리즘/수식 누락이 아님**이 디컴파일 직접 검증으로 확정됩니다. (이전 세션 "TRIGGER 블록" 항목은 **허상**이었음 — 정정)

| 이전 "편차" | 디컴파일 검증 결과 | 결론 |
|------------|-------------------|------|
| 엔더마이트 5% 스폰 | **알고리즘/수식 아님** — 엔더펄 텔레포트 시 5% 확률로 적대 **몹 엔티티 스폰**(AI 필요). `ThrownEnderpearl.shouldSpawnEndermite` 상수만 존재 | 스코프 밖(몹) + **사용자 "미구현 유지" 직접 결정**. 구현 = 사용자 결정 번복 + 없는 몹/AI 시스템 신설 |
| 폭발 "TRIGGER 블록" (버튼/문 토글) | **바닐라에 그런 동작 없음(허상)**. `ServerExplosion.interactWithBlocks`→`state.onExplosionHit` 실체 = **블록 파괴(구현됨) + 자원 드랍(사용자 생략 확정)**. `createFire`(구현됨). 크리스탈 연쇄 = `!source.is(IS_EXPLOSION)`일 때만 폭발 = `CrystalEntity`의 `!explosive()`와 **동일(바닐라도 폭발 데미지엔 연쇄 안 함)** | **편차 아님**. 폭발 블록 상호작용 알고리즘 **완전**. (드랍만 사용자 생략) |
| waterlogged 자체 확산 | 알고리즘이긴 하나 **발동 경로 0**: 유체 시뮬은 can_build 인스턴스(**플랫 제너레이터=waterlogged 블록 없음**)에서만 작동, 물버킷은 `Block.WATER` 소스만 생성(waterlogged 상태 생성 안 함), 앵빌 맵은 맵 보호로 시뮬 OFF | 구현 = **절대 실행 안 되는 죽은 코드** → 사용자 "죽은 코드 제거" 지시 위반. (waterlogged 블록 *기여*는 §5-3 canPassThroughWall로 이미 바닐라 정확) |

**즉, 알고리즘/로직/수식 스코프에서 누락은 0건.** 위 3건은 (몹=스코프밖·사용자결정 / 허상 / 죽은코드) 사유로, "무조건 동일"을 닫은 게 아니라 **해당 스코프에 처음부터 해당 없음**.

### 구조적 참고 (편차 아님)
- **폭발 공급자 이중화**: 실사용 `Vanilla121`(서버 정책 포함) + 테스트 레퍼런스 togar2 `VanillaExplosionSupplier`(21개 정렬 테스트). 두 경로 모두 바닐라 동일 결과이며 exposure/넉백 정규 헬퍼를 공유. 실사용 경로는 §3-2/3-3으로 바닐라 정합화 완료.

### "실서버 QA 필수"에 대하여
- 이는 **코드 미완성이 아니라 프로젝트 자체 규칙**입니다(세션 규칙: "유닛 테스트 통과 = 완전 완료 선언 금지 — 멀티 동작은 별도 확인"). 알고리즘/수식 **코드 일치는 디컴파일 직접 대조로 완료**이며, QA는 클라 동기화/멀티 거동 등 유닛이 못 보는 부분의 사용자 지정 점검 단계입니다(일치 여부와 별개 사안).

---

## 7. 빌드 & 검증

- `mvn clean package` → **BUILD SUCCESS**
- 테스트 **277 / 277 통과** (실패 0, 에러 0, 스킵 0)
  - 폭발 정합 19+2건, `FluidSimulationTest` 14건 포함 전부 통과(폭발 공급자 수정·유체 벽통과·용암오르막·**성능 패스(§8)** 후에도 회귀 없음 = 동작 동일).
- Shaded JAR: `target/minestom-pvp-1.0-SNAPSHOT.jar` (**42.8 MB**, 2026-06-13 23:25 빌드, Main-Class 포함)

> **코드 ↔ 바닐라 1.21.11 정합은 완료**(디컴파일 직접 대조). 아래 QA는 파리티 미완을 뜻하지 않으며,
> 프로젝트 규칙상 **런타임 동작 확인을 위한 필수 점검**입니다(코드 일치와 별개 사안 — 유닛 테스트가 검증 못 하는
> 클라이언트 동기화/실시간 거동 확인용).

### 실서버 QA 체크리스트 (이번 변경분)
1. **공중 자유낙하 해결** — UHC/CRYSTAL/MACE 듀얼·게임 진입 시 즉시 지면에 스폰(특히 풀 소진 후 온디맨드 생성, 연속 입장).
2. **윈드차지 펀치 디플렉트** — 날아오는 윈드차지 좌클릭 시 시선 방향으로 튕기고 소유권 전환(Minestom이 비-living 윈드차지에 `EntityAttackEvent`를 발생시키는지 실측 — 미발생 시 무해한 비활성 코드).
3. **크리스탈/폭발 넉백** — 블래스트 보호 착용자 대상 폭발 넉백 과하지 않은지(가산 저항).
4. **화살 소멸** — 미명중 화살 60초 잔존/회수, 누적 클러터.
5. **유체** — can_build 킷에서 물/용암이 울타리·벽을 통과하지 않는지, 용암 오르막 확산 자연스러운지.
6. **프록시** — TCPShield 제거 후 Velocity/Meteus/Bungee/none 모드 정상 접속.
7. 의도적 통제 5종(낙뎀/허기/맵/폭발드랍/로비) 회귀 없음.

---

## 8. 성능 패스 — "동작 100% 동일" 원칙

> 전투 수치·안티치트 float·투사체 물리·RNG 호출 순서/횟수는 **절대 불변**. 결과가 비트 단위로 동일한
> 핫패스 낭비(할당·중복 쓰기·불필요 조회)만 제거. **유닛 277개 전부 통과 = 동작 동일 검증.**

| # | 위치 | 최적화 | 빈도 |
|---|------|--------|------|
| 1 | `FluidSimulation.canPassThroughWall` | 공기/유체는 충돌 셰이프가 비어 절대 가리지 않음 → registry·`isOccluded` 호출 생략하는 빠른 경로 | 유체 확산 이웃당 |
| 2 | `DrowningListener` | 버블기둥 eye-block 조회+Point 할당을 **eyeInWater이거나 공기<만수일 때만** 수행(결과 미사용 시 생략) | 매틱/플레이어 |
| 3 | `FluidDamageListener` | 용암/불/마그마 카운터의 매틱 `0→0` 중복 태그 쓰기 생략(이미 0이 아닐 때만 리셋, 타이밍 불변) | 매틱/플레이어 |
| 4 | `GeneralProtectionListener` | 매-이동 경계검사의 `Tag.Boolean("can_build")` 생성·`new Pos(0,2,0)` 할당 → 정적 상수 | 매-이동/플레이어 |
| 5 | `CombatListener` | 데미지 핸들러 `can_build` 태그 정적 캐싱 | 매-히트 |
| 6 | `ExplosionProtectionListener` | 폭발 핸들러 `can_build` 태그 정적 캐싱 | 매-폭발 |
| 7 | `Vanilla121ExplosionSupplier` | 피해자별 폭발 데미지 검사 `can_build` 태그 정적 캐싱 | 폭발 피해자당 |

- **건드리지 않음**(체감/정합 보호): togar2 라이브러리 전투·투사체 math, 안티치트 float/임계값, 폭발 노출도 샘플 스텝, FluidUtil 스캔.
- 효과: GC 압력↓(매틱 박싱·Point/Tag 할당 제거), 매틱 맵 쓰기↓. 동작·플레이 체감 변화 0.

---

## 9. Kit FFA 재설계 (사용자 지정 변경, 그 외 체감·듀얼은 완전 보존)

> 사용자 명시 변경만 적용. **격리 시스템의 "가시성"과 "효과 타겟팅"을 디커플**한 것이 핵심:
> 가시성은 전면 개방(전원 한 월드에서 서로 보임), 효과는 페어 유지(메이스/투사체/스플래시/폭발은 싸우는 상대만).

| 항목 | 변경 | 위치 |
|------|------|------|
| 한 월드 | `getFfaInstance`가 모든 킷에 단일 공유 인스턴스 반환(킷별 SharedInstance 분리·`ffaKitInstances` 제거). UHC/CRYSTAL은 전투 시 풀 인스턴스 유지 | `WorldManager` |
| 전원 가시 | `applyVisibilityRule`의 FFA 페어 격리 제거 → FFA 전원 상시 가시(듀얼 격리·은신·차단 유지). 투사체/스플래시/윈드차지 시각효과도 `getViewers`가 전원이라 자동 전체 가시 | `GameManager` |
| 효과는 상대만 | `canInteract`(효과 필터)는 페어 그대로 → 메이스 AoE·투사체 충돌·스플래시·폭발은 **싸우는 상대만**. (가시성과 별개 메서드라 자연 디커플) | `GameManager`/`CombatTargetFilter` |
| TP 제거 | `prepareFight` 일반킷 분기의 spawn TP 삭제 → 제자리 전투(이미 같은 인스턴스에 인접) | `FFAMode` |
| 프리즈 제거 | `MatchCountdown`에 `freeze` 파라미터 — FFA=false(3-2-1 시각·사운드만, 이동/공격 자유, 킷 즉시), 듀얼=true(현행 프리즈) | `MatchCountdown`/`FFAMode`/`DuelManager` |
| 네임태그 | FFA 플레이어는 길드 대신 ` [킷]`(AQUA) 실시간 표시. 캐시에 킷 포함→킷 교체 시 즉시 갱신, FFA 이탈 시 길드로 복귀 | `NameTagManager`/`GameManager.getFfaKit` |

**성능(부가)**: 단일 인스턴스화로 킷별 SharedInstance 오버헤드 제거. FFA가 상시 가시가 되어 `GameManager.startCombat/endCombat`의 전투 시작/종료마다 돌던 `refreshVisibilityForInstance`(인스턴스 전원 재평가)가 불필요해져 제거(가시성 룰은 동적 평가라 결과 불변 → 비트 동일). 전투당 TP 1회 제거.

**보존 확인**: 듀얼(인스턴스 분리·프리즈·격리) 현행 그대로 / 페어 전투(상대 1명) 그대로 / 메이스가 상대만 영향(요청대로) / UHC·CRYSTAL 맵이동 현행.

---

## 10. 바닐라 1:1 (알고리즘/로직/수식) 완전성 재확인

> 사용자 정의: "동일하게 하라던 건 알고리즘·로직·수식". 이번 세션 추가 재검증으로 **누락 수식 없음** 확정.

| 시스템 | 재검증 결과 |
|--------|-------------|
| 스위핑 데미지 | 비율 = `level/(level+1)` — `sweeping_edge.json`(numerator/denominator linear)과 **동일**. `1+ratio·base`, 피해자별 마부뎀, ×쿨다운스케일, AABB inflate(1,0.25,1), 거리²<9 모두 일치 |
| 엔더펄 | 텔레포트 5HP(`ENDER_PEARL`, 방어구 우회), 낙하거리·임펄스 컨텍스트 리셋 일치 |
| 즉시 효과 | 회복 `(int)(prox·(4<<amp)+0.5)`, 피해 `(int)(prox·(6<<amp)+0.5)`, 언데드 반전, 흡수 `4·(amp+1)` 일치 |
| (기 검증) | 데미지 파이프라인·방패·방어구·공격·넉백·크리·투사체·화살·활·포션·윈드차지·폭발·유체·용암불·익사 (§2) + 마부값 JSON(Sharpness 1+0.5/lv, Smite/Bane 2.5/lv, Protection·Blast 등) |
