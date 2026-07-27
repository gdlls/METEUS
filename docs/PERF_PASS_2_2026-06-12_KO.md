# 무체감 성능 패스 2차 (2026-06-12)

> **[같은 날 핫픽스] 중복 로그인 EntityTracker 충돌** — 실서버 QA 중 같은 UUID 의 2차 커넥션이
> `IllegalStateException: There is already an entity registered with uuid ...` 로 init 도중 폭발
> (스택: `UNSAFE_init → setInstance → EntityTrackerImpl.register`). 성능 패스 변경과 무관한 기존 결함:
> 코드베이스에 같은 UUID 가드가 없었고, 프록시 forwarding secret 이 비어 offline auth 폴백 상태라
> 중복 접속/빠른 재접속이 그대로 통과했음. 터진 2차 커넥션은 반초기화 상태로 남을 수 있어 방치 불가.
>
> **수정**: `listener/DuplicateLoginGuard` 신설 — `AsyncPlayerConfigurationEvent`(비동기) 첫 줄에서
> ① config→스폰 진행 중인 같은 UUID 는 신규 거절(동시 이중 접속 직렬화, 죽은 항목은 isOnline 으로 걷어냄),
> ② 접속 완료된 기존 세션은 바닐라처럼 킥 후 `isRemoved()` 폴링(50ms × 최대 3초)으로 엔티티 제거 완료를
> 대기, ③ 제거가 안 끝나면 신규를 킥해 트래커 보호. in-flight 해제는 스폰/디스커넥트 양쪽에서 자기 항목만
> (`remove(uuid, self)`). 운영 권고: **velocity forwarding secret 설정** (offline 폴백 자체가 사칭 허용).

**원칙**: 동작 100% 동일 — 플레이 체감(전투/이동/투사체/안티치트 판정)에 관측 가능한 변화 없이 핫패스 비용만 제거.
1차 패스(`ARCHITECTURE_PERF_REFACTOR_2026-06-11_KO.md` 3부)에 이은 후속. 이번엔 togar2 전투 라이브러리의
틱/이동 리스너와 안티치트 예측 엔진이 대상.

## 검증 결과

| 항목 | 결과 |
|------|------|
| `mvn test` | **270 통과 / 0 실패** (변경 전 기준선과 동일) |
| `mvn clean package` | shaded JAR 42.8MB 정상 생성 |
| 부팅 스모크 | 풀 15/15 → 안티치트 v2 초기화 → `Server started` → **TCP 25566 수락**, 예외 0건 |

> 유닛 테스트 통과 확인 완료. **실서버 QA는 별도 필요** (§4 체크리스트).

---

## 1. 변경 내역 (15건)

### A. 이동 패킷 경로 (플레이어당 ~20회/초 — 최다 빈도)

1. **`VanillaPlayerStateFeature.isClimbing`** — `minecraft:climbable` 레지스트리 태그를 정적 필드에 1회 캐시.
   기존엔 **이동 패킷마다 `Key.key()` 할당 + 레지스트리 조회가 2회** 발생했음
   (자체 `PlayerMoveEvent` 리스너 + `VanillaFallFeature`의 사다리 낙하 리셋 경유).
   블록 태그는 부팅 후 불변이므로 동작 동일.

2. **`VanillaFallFeature.getLandingPos`** — `fences`/`walls`/`fence_gates` 태그 3종 정적 캐시.
   기존엔 호출마다 `Key.key()` 3개 할당 + 레지스트리 조회 3회. 이 경로는 블록 모서리에 걸친 채
   이동하는 PvP 스트레이핑에서 실제로 자주 탄다 (발밑 -0.2 지점이 공기일 때).

3. **`VanillaFallFeature.handleFallDamage` 착지 블록 지연 조회** — 착지 블록(`getLandingPos` + `getBlock`)은
   파티클 패킷으로만 관측되는데, 파티클은 `낙하거리 > 0`(EXTRA_FALL_PARTICLES) 또는 `낙하거리 > 안전낙하거리`일
   때만 나간다. **보행 중(낙하거리 0) 매 패킷 발생하던 블록 조회 2회를 제거**하고 해당 조건일 때만 수행.
   추가로:
   - `FALL_DISTANCE`가 이미 0.0이면 재기록 생략 → 보행 패킷마다 발생하던 **Double 박싱 + 태그 쓰기 제거**
     (플레이어는 initPlayer에서 항상 0.0으로 초기화되므로 상태 동일)
   - `EXTRA_FALL_PARTICLES`: `hasTag`+`getTag` 2회 조회 → 단일 `getTag` (`Boolean.TRUE.equals`)
   - 파티클 2종의 발송 순서·조건·내용은 비트 동일 유지

4. **`VanillaFallFeature.getFallDistance`** — `hasTag` + `getTag` 2회 → 단일 `getTag` null 검사.

5. **`VanillaExhaustionFeature.onMove`** — 비스프린트 보행 시 `addExhaustion(player, 0.0f)` 호출 제거.
   기존엔 걷기만 해도 매 onGround 패킷마다 **0.0 금액의 `PlayerExhaustEvent`를 생성·디스패치하고 태그를
   재기록**했음. 바닐라도 스프린트만 이동 exhaustion을 과금하므로 0 금액 호출은 무의미.
   - 잠금 킷: 이벤트가 어차피 취소+`clearExhaustion`(no-op) → 관측 차이 없음
   - UHC/SMP: `setTag(기존+0)` → 관측 차이 없음
   - `PlayerExhaustEvent` 리스너는 `FoodPolicyListener` 하나뿐이며 0 금액에서 행동이 멱등임을 확인

### B. 플레이어 틱 경로 (플레이어당 20회/초)

6. **`VanillaAttackCooldownFeature`** — 메인핸드 아이템 타입 변경 감지를
   `material().key().asString()`(매 틱 **문자열 연결 할당** + equals) → **Material 참조 비교**로 교체.
   Material은 레지스트리 싱글턴이므로 동일성 = 타입 동일성. 태그는 private `Tag.String` →
   `Tag.Transient<Material>` (외부 판독자 없음, 직렬화 대상 아님).

7. **`VanillaCrossbowFeature`** — 틱 리스너에서 `isHandActive` 선검사로 미사용 시 아이템 조회 자체를 생략.
   `name().toUpperCase().contains("CROSSBOW")`(매 틱/이벤트 **문자열 대문자화 할당**) →
   `material() != Material.CROSSBOW` 참조 비교. 틱 경로 1곳 + 이벤트 경로 3곳(사용/장전시작/장전종료) 적용.
   1.21.11 레지스트리에서 "CROSSBOW"를 포함하는 재질은 `minecraft:crossbow` 하나뿐 — 판정 동일.

8. **`VanillaEffectFeature` 엔티티 틱** —
   - **효과도 잔여 duration 맵도 없는 엔티티는 조기 종료** (대부분의 엔티티/SWORD·AXE류 킷).
     `DURATION_LEFT` 맵(CHM) lazy 생성이 첫 틱 → 첫 포션 적용 시점(`EntityPotionAddEvent`도 동일 헬퍼 사용)으로
     이동할 뿐, 그 외 상태 전이는 동일.
   - 효과당 CHM 연산 `putIfAbsent`+`get`+`put` 3회 → `get`+`put` 2회 (동일 값 보장).
   - `getActiveEffects()` 호출 3회 → 1회. Minestom 구현이 `Collections.unmodifiableList`(라이브 뷰)임을
     바이트코드로 확인 — 루프 중 제거(흡수 하트 소진 등)도 기존과 동일하게 마지막 size 비교에 반영됨.

9. **`VanillaRegenerationFeature.onTick`** — `STARVATION_TICKS` 값이 변하지 않은 틱(만피 상태 등)은
   태그 재기록 생략. 변경 시 쓰기는 그대로.

10. **`FoodPolicy.clearExhaustion`** — 이미 0.0f면 `setTag` 생략.
    음식 잠금 킷(대부분의 킷) 플레이어 전원이 **매 틱 Float 박싱 + 태그 쓰기**를 하던 것 제거.
    결과 상태("호출 후 exhaustion = 0")는 동일.

### C. 투사체 틱 경로

11. **`CustomEntityProjectile.updateVelocity`** — 드래그 게터 호출 3회(수평×2 + 수직×1)를 변수로 호이스트해
    2회로. **각 게터가 AABB 전체 유체 스캔**(`FluidUtil.getFluidHeight`)을 수행하므로 투사체 틱당 스캔
    1회 절약. 서브클래스 오버라이드(화살 0.6 등)는 그대로 1회씩 호출됨 — 동작 동일.

12. **`AbstractArrow.update`** — 물 검사를 `fireTicksLeft > 0`일 때만 수행.
    물 접촉의 유일한 효과가 "불 끄기"이므로 **비점화 화살의 매 틱 유체 스캔 제거**
    (Flame 화살은 연소 중 기존대로 스캔).

13. **`FluidUtil.getFluidHeight`** — 스캔 루프의 `instance.getBlock(new Vec(x,y,z))` →
    `instance.getBlock(x,y,z)`. **검사 블록당 Vec 할당 1개 제거** (투사체 틱·플레이어 물 판정 공용 경로).
    사용처가 없어진 `Vec`/`ArrayList`/`List` import 정리.

### D. 안티치트 예측 엔진 (이동 패킷당 1~48 시뮬)

14. **`PredictionEngine`** — yaw의 sin/cos을 `sampleContext`에서 **틱당 1회** 계산해 `TickContext`에 저장.
    기존엔 시뮬레이션마다 1~2회(점프 스프린트 부스트 + 입력 가속) 호출 → 격자 폴백 시 **최대 96회 삼각함수**.
    float 변환식(`yaw * ((float) Math.PI / 180F)`)을 그대로 유지해 **비트 동일** 결과 보장.

### E. 히트 경로

15. **`VanillaDamageFeature.hasNoKnockback`** — `minecraft:no_knockback` 데미지타입 태그 정적 캐시.
    기존엔 히트마다 `Key.key()` 할당 + 레지스트리 조회.

---

## 2. 검토 후 의도적으로 보류한 항목

| 항목 | 사유 |
|------|------|
| `Math.hypot` → `Math.sqrt` (PredictionEngine offH, RNCPManager lastDeltaH) | 마지막 ulp에서 비트 비동일 가능. 안티치트 임계값 판정이 갓 튜닝된 상태라 비트 동일성 우선. 절대 비용도 틱당 수백 ns 수준 |
| `FluidSimulation.tick` 빈 큐 시 synchronized 제거 | 비경합 락은 ~수십 ns. 락 밖 isEmpty 레이스 추론 비용 대비 이득 없음 |
| `RNCPManager`의 `PlayerPacketOutEvent` instanceof 체인 | 이미 최소 형태 (3회 클래스 검사) |
| 히트당 `ArrayList`/`Arrays.asList` 할당 (EnchantmentFeature) | 히트 빈도(~10/s)는 이동 패킷의 1/10 이하, 구조 변경 리스크 대비 이득 미미 |
| `AbstractArrow` 줍기 `nearbyEntities` 반경 5 스캔 | 착지 화살만 수행하며 바닐라 동작 등가 |
| `VanillaEffectFeature`의 `Map<PotionEffect,Integer>` 구조 (Integer 박싱) | `DURATION_LEFT`가 public API — 타입 변경은 동작 보존 원칙 위배 위험 |

## 3. 효과 요약 (정성)

- **걷기만 해도 발생하던 고정비** 제거가 핵심: 플레이어당 초당 ~20회 × (Key 할당 2 + 레지스트리 조회 2 +
  착지 블록 조회 2 + Double 박싱 1 + 0-exhaustion 이벤트 1 + 문자열 할당 2종) → 전부 0.
- 틱당 태그 쓰기(박싱 포함) 3종(`EXHAUSTION`/`STARVATION_TICKS`/`FALL_DISTANCE`)이 무변화 시 생략.
- 투사체(화살/펄/포션/윈드차지) 틱당 유체 AABB 스캔 3회 → 2회(비점화 화살은 1회 → 0회), 블록당 Vec 할당 0.
- GC 압력 감소가 주효과 — 단발 비용보다 **할당 제거** 위주라 핑/프레임 스파이크 완화 방향.

## 4. 실서버 QA 체크리스트 (이번 변경 관련)

1. **울타리/담장 위 착지** — 낙하 데미지·파티클 정상 (getLandingPos 태그 캐시 경로)
2. **메이스 스매시 / 윈드차지 점프 후 착지** — 임펄스 낙하 보호 그대로 (handleFallDamage 재구성 경로)
3. **사다리/덩굴 오르기** — 낙하거리 리셋 정상 (isClimbing 캐시)
4. **크로스보우 장전 사운드 3종** — 시작/중간/종료음 정상 (틱 리스너 재배열)
5. **무기 스왑 시 공격 쿨다운 리셋** — 같은 타입 교체는 유지, 다른 타입은 리셋 (Material 비교)
6. **DPOT/NPOT 영구 포션 지속** — 스피드/스트렝스 만료·재적용 정상 (EffectFeature 조기 종료)
7. **UHC 물 위 전투 + Flame 화살 물 소화** — 유체 스캔 경로 (FluidUtil/AbstractArrow)
8. **고속 이동 중 안티치트 오탐 없음** — 특히 스프린트 점프 연타 (PredictionEngine sin/cos 캐시)
9. **노 넉백 데미지 타입**(선인장류 없음 — 사실상 회귀 불가) 및 일반 넉백 정상
