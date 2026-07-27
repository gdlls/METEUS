# 바닐라 1:1 정합 · 성능/RAM · 보안 — 오픈 직전 최종 패스 (2026-06-25)

> 이 보고서는 **이번 세션에서 디컴파일 1.21.11 권위 소스를 직접 대조해 독립적으로 새로 작성**한 것이다.
> 이전 차수 보고서/메모리의 결론을 권위로 인용하지 않았고, 모든 수치는 이번에 코드와 디컴파일을 직접 비교해 확인했다.

## 0. 검증 방법론

- **권위 소스**: `%LOCALAPPDATA%\Temp\mc-decomp\src` 디컴파일 소스. `version.json`으로 **공식 1.21.11**(protocol 774, world_version 4671, build 2025-12-09, stable=true, Mojang 매핑) 확정. 백엔드가 클라에 제시하는 버전과 일치(멀티버전 브리지가 1.20.4+ 클라를 Via로 번역).
- **대조 방식**: 코드의 실제 상수·공식·순서를 디컴파일 메서드와 라인 단위로 비교. "보고서가 그렇다더라"가 아니라 직접 grep/read로 양쪽 숫자를 맞춰봄.
- **스코프**: 사용자 지정 — 투사체 시스템, 유체 시스템, 전투엔진 전반. "킷과 관련 있으면 무조건 바닐라 동일", "킷 무관 구현은 제거".

## 1. 1:1 정합 검증 결과 — 전투·투사체·유체·폭발 모두 일치

독립 대조로 다음이 **바닐라 1.21.11과 정확히 일치**함을 확인:

### 1.1 공격 파이프라인 (`Player.attack()` ↔ `VanillaAttackFeature`)
디컴파일 `Player.attack()`(953–1007)과 라인 단위 대조:
- 데미지 스케일: `baseDamageScaleFactor() = 0.2F + cp² × 0.8F` (cp = `getAttackStrengthScale(0.5F)`) — 코드 `damage *= 0.2 + cp*cp*0.8` 일치.
- 순서: 스케일 → **메이스 보너스 가산**(`getAttackDamageBonus`) → **크리 ×1.5** → magical 가산(`$$10 = $$1 + $$5`). 코드의 `prepareAttack` 순서와 동일.
- 크리 = **강타(cp>0.9) 필수** + 8조건(`canCriticalAttack`). 강타 임계 `$$4 > 0.9F`(strictly) 일치.
- 스위핑 조건: 강타 && !크리 && !스프린트 && onGround && 수평이동² < (speed×2.5)² && 검. 일치.
- 넉백: `getKnockback + (sprint ? 0.5 : 0)` — 코드는 정수 레벨 +1로 환산(0.5×(lv+1) = getKnockback+0.5). 동일 결과.

### 1.2 투사체 물리 (`CustomEntityProjectile` / `AbstractArrow` / `AbstractThrownPotion`)
- 화살 수중 관성 `WATER_DRAG = 0.6` ↔ `arrow/AbstractArrow` 0.6F 일치. 공기 0.99.
- 투척물 수중 드래그 `WATER_DRAG_THROWN = 0.8` ↔ `ThrowableProjectile` 0.8F 일치. 공기 0.99.
- 투척 포션 중력 `0.05` ↔ `AbstractThrownPotion.getDefaultGravity() = 0.05` 일치(기본 ThrowableProjectile 0.03을 오버라이드).
- 적용 순서: 투척물은 중력·관성을 이동 **전**, 화살은 수중 관성만 이동 전·공기관성과 중력은 이동 **후** — 디컴파일 주석과 동일하게 코드에 반영.

### 1.3 유체 (`FluidSimulation` ↔ `WaterFluid`/`LavaFluid`)
- 물: 틱딜레이 5, 드롭오프 1, 경사탐색 4 ↔ 디컴파일 일치.
- 용암: 오버월드 딜레이 30 / 네더 10, 드롭오프 분기 ↔ 코드 상수(`WATER_SPREAD_DELAY=5`, `LAVA_OVERWORLD=30`, `LAVA_NETHER=10`) 일치. 오르막 ×4(3/4확률) 존재.

### 1.4 폭발 (`Vanilla121ExplosionSupplier` ↔ `ServerExplosion`)
- 레이 스텝 `0.3F`, 감쇠 `0.22500001F`, seen-percent 그리드 `(max-min)×2+1` ↔ 디컴파일 일치. CRYSTAL/리스폰앵커 폭발 정합.

## 2. 발견 사항

### 2.1 [수정함] 윈드차지 deflect 시 공격 쿨다운 리셋 누락 — 실 편차
- **바닐라**: `Player.attack()`에서 `onAttack()`(= `resetOnlyAttackStrengthTicker`, 쿨다운 0으로 리셋)을 `deflectProjectile()` **이전**(라인 961 → 962)에 무조건 호출. 즉 윈드차지를 근접 타격해 **디플렉트해도 공격 차지가 리셋**됨.
- **기존 코드**: `tryDeflectProjectile`가 `prepareAttack`(쿨다운 리셋 위치) 전에 early-return → 디플렉트 시 리셋 안 됨. MACE 킷 윈드차지 상호작용의 미세 템포 편차.
- **수정**: `tryDeflectProjectile`에서 디플렉트 성공 시 플레이어 쿨다운을 리셋(`cooldownFeature.resetCooldownProgress`). 바닐라 순서 재현. 보호 통제와 무관(제거된 보호 없음)이라 질문 없이 파리티 수정.

### 2.2 [편차 아님] `lungeForwardMaybe` / `lunge` 인챈트 — 정상 부재
- 1.21.11이 추가한 신규 메커닉. `lungeForwardMaybe()` → `EnchantmentHelper.doLungeEffects()`는 무기의 `lunge` 인챈트 효과를 실행.
- `lunge.json`은 `supported_items: #minecraft:enchantable/lunge`(신규 **창/spear** 아이템 전용, `item.spear.lunge_*` 사운드). **어떤 킷도 창이나 lunge 인챈트를 쓰지 않음** → 코드에 없는 게 정상. 편차 아님.

## 3. 킷 무관 제거 — 킷 사용과 일치 확인

8개 킷(SWORD/AXE/DPOT/NPOT/UHC/SMP/MACE/CRYSTAL)의 실제 아이템을 진실 원천으로, 이미 진행된 삭제가 킷 사용과 **정확히 일치**함을 확인:
- 삭제 정당: 낚싯대/낚시찌(`FishingBobber`/`FishingRodFeature`), 눈덩이(`Snowball`), 알(`ThrownEgg`), 스펙트럴 화살(`SpectralArrow`), 삼지창(`ThrownTrident`/`TridentFeature`/`ImpalingEnchantment`), 폭죽로켓(`FireworkRocketProjectile`), TNT 엔티티(`TntEntity`), 잔류포션 구름(`AreaEffectCloud`), 가시 인챈트(`ThornsEnchantment`), 코러스 열매(`ChorusFruitUtil`) — **어떤 킷도 사용 안 함**.
- 유지 정당: 화살/팁화살(`Arrow` — CRYSTAL 슬로우폴 팁화살), 엔더펄, 스플래시 포션, 윈드차지, 엔드크리스탈, 리스폰앵커, 경험치병, 메이스 — 킷이 사용.
- 팁화살은 `SpectralArrow`가 아니라 `Arrow`(POTION_CONTENTS)가 처리 → SpectralArrow 삭제가 팁화살을 깨지 않음.

## 4. 성능 / RAM

### 4.1 [제거함] `PositionHistoryManager` — 매 틱 write-only 죽은 코드
- `CombatListener`가 `PlayerMoveEvent`에서 4틱마다 `recordLocation`으로 플레이어당 위치 히스토리(40틱 × double[3]+long[] ≈ 1.3KB/명)를 기록했으나, **읽기 메서드(`getPastPosition`/`getPastBoundingBox`)는 호출처가 전혀 없음**(전역 grep 확인). 게다가 `getPastBoundingBox`는 히스토리를 무시하고 현재 박스를 반환.
- 실제 공격 지연보상은 별도 `CompensatedEntityTracker`(32틱 고정 링버퍼)가 담당 — 이쪽은 유지.
- **제거 효과**: 플레이어당 ~1.3KB RAM + 매 틱 해시계산·배열쓰기 CPU + 빈번한 `PlayerMoveEvent` 리스너 1개 제거. **플레이 체감 영향 0**(읽는 곳 없음). 4개 파일 배선 정리 + 클래스 삭제. 컴파일 검증.

### 4.2 [분석·유지] 인스턴스 풀 (`InstancePoolManager`) — 최대 단일 RAM 소비처
- 맵손상 킷(UHC/CRYSTAL/MACE) 전용 아레나를 시작 시 `POOL_SIZE=15`개 미리 생성·상주. 각 121청크(PRELOAD_RADIUS 75 = 150×150 아레나 전체) 프리로드 → 추정 **~100MB+ 상주**.
- PRELOAD_RADIUS는 아레나(150×150)를 정확히 덮는 값 → 더 줄이면 가장자리 미로드=낙하 버그. 못 줄임.
- **사용자 결정: 15개 유지**(최대 즉응성). 풀 소진 시 즉석 생성 폴백 존재. → **`POOL_SIZE`는 RAM/즉응성 튜너블**: 부하·메모리에 따라 한 줄로 조정 가능(줄이면 RAM↓, 동시 다발 맵전투 시작 시 약간 지연).

### 4.3 [확인] 안티치트 per-player 구조 — 이미 lean
- `PlayerData`는 고정크기 링버퍼(ROTATION/SWING/ATTACK_RING)+소형 스크래치만 보유, 무한증가 없음. `CompensatedEntityTracker`도 32틱 고정 링 + `removeEntity` 정리. RAM 추가 최적화 여지 작음.

### 4.4 RAM 운영 레버 (코드 밖, 권장)
- JVM: `-XX:+UseZGC -Xms=-Xmx<N>g -XX:+AlwaysPreTouch` — 힙 고정 + Gen ZGC가 동시접속 메모리를 매끄럽게(이전 실측 기반). `Main.applyPerformanceFlags`에 이미 일부 반영.

## 5. 보안

### 5.1 [완화함] 입력 필터 (`SecurityManager`) — 국제 입력 허용
- **기존**: 명령어 `[a-zA-Z0-9_-./\s가-힣]`, 채팅 `\p{Print}+한국어`만 허용 → **일본어 채팅(JA 현지화 존재)·이모지·`!?'` 기호·`/msg 친구 what's up?` 류 차단**. 정상 플레이를 막는 부작용.
- **변경**: 보이지 않는 제어문자(ASCII C0/DEL + C1 `-`)만 차단, 모든 출력 가능한 국제 문자·이모지 허용. Minestom은 채팅/명령을 셸·문자열조립 SQL로 실행하지 않아 인젝션 표면이 없음. 실제 악용 벡터(개행 주입 가짜채팅·널바이트·파싱 깨는 C1)는 계속 차단. **사용자 승인.**

### 5.2 [점검·양호] 인증/프록시
- `server.online-mode=true`, `proxy.velocity.online-mode=true` — Mojang 인증 강제. 프록시 모던 포워딩(시크릿)으로 백엔드 직접 우회 차단. `ping.limit=500`. 보안 기본값 양호.

### 5.3 [점검] 안티치트 커버리지
- 남은 활성 체크: 전투 무결성(Reach/Hitbox/Aim/AutoClicker/AutoBlock/KillAura) + Timer + Ground/Ping Spoof + NoSlow/Sprint. 빌드 없는 킷PvP 아레나에 적합.
- 삭제된 체크(Scaffold/Tower/FastBreak/FastPlace/FastUse/Elytra/BoatFly/Jesus/Flight/Speed/Step/Strafe/WallClimb/Criticals/Velocity 등)는 대부분 25줄 빈 스텁이거나 본 서버 무관(엘리트라는 MACE 킷 정상 사용) → 다운그레이드 아닌 정리.

## 6. 의도적 통제 — 유지 확정 (사용자 재확인)

게이팅은 유지하되 **그 안의 계산식만 바닐라 1:1**:
- 낙뎀: 전투 중에만 적용(게이팅), 데미지 공식은 바닐라.
- 허기/재생: 음식킷 풀포화+재생 / 비음식킷 차단 (`FoodPolicy`).
- 맵 보호: 로비/FFA/보호구역 지형피해 차단(can_build 예외), 100블록 경계, 보이드.
- 폭발 블록 드랍 없음 (아레나 정책).
- 무기스왑 공격 쿨다운 리셋 제거 (경쟁 PvP, 사용자 확정 편차).
- 리스폰앵커 차원무관 항상 폭발 (CRYSTAL 폭발무기, 사용자 확정 편차).

## 7. 빌드 검증

- `mvn clean package`(테스트 포함): **288 통과 / 0 실패 / 0 에러 / BUILD SUCCESS**. JAR 69.0MB(Velocity+Via 내장), 2026-06-25 19:54 빌드. 이번 변경(deflect 파리티 · PositionHistoryManager 제거 · 입력필터 완화 + deflect 검증 E2E 테스트 1건) 전부 회귀 0.

## 8. 실서버 QA — 수행 결과 + 잔여

격리 환경(오프라인·포트 25599·프록시 없음, 라이브 원격서버 `104.234.6.14:25565`와 무관)에 신 JAR을 부팅하고 mineflayer 1.21.11 봇으로 실측:
- **[검증됨] 부팅·구동**: 스키매틱(lobby/kit_arena) 로드, 인스턴스 풀 15개, 안티치트 v2(14 shard) 초기화, `Minestom server started successfully` — 예외 0. 내 변경(deflect·PositionHistoryManager 제거·입력필터)으로도 런타임 무결.
- **[검증됨] 플레이 루프**: 봇 스폰(limbo→lobby) + 이동 성공(moved=true) → **PlayerMoveEvent 리스너 제거가 이동을 깨지 않음** 직접 확인.
- **[검증됨] 국제 채팅 필터**: `QABot1: こんにちは 😀 メテウス test` 차단 없이 브로드캐스트(chatBlocked=false) → 입력필터 완화 실증(구 필터면 차단). 5초 채팅 쿨타임(도배방지)은 유지.
- **[검증됨] 실게임 전투**: 두 봇이 SWORD 킷으로 FFA 아레나(317.5,65,497.5) 입장 → 페어링 후 상호 공격 → **양쪽 체력 20→8.4 실제 데미지**. 전투 파이프라인이 실네트워크에서 정상 작동, 보호 게이팅이 정상 전투를 막지 않음(③ 간접 검증).
- **[검증됨] 디플렉트 쿨다운**: `CombatSystemE2ETest.deflectingWindChargeResetsAttackCooldown` 추가 — 쿨다운 마커를 과거로 둔 뒤 윈드차지 디플렉트 → 틱커가 현재 틱으로 리셋됨을 결정적으로 확인(봇 sub-초 타이밍보다 엄밀하게 ① 검증).
- **[잔여 — 실부하 QA, 내 변경 아님] 아레나 풀 즉응성**: POOL_SIZE=15 미변경(사용자 결정). 부팅 시 15개 정상 생성 확인. 동시 16+ 맵전투 시작 시 폴백 지연은 실부하에서만 체감 가능(폴백은 기존 비동기 코드, 내 변경과 무관·회귀 없음).

---
*작성: 2026-06-25 세션. 권위 소스 = 디컴파일 1.21.11. 이전 보고서 미인용(독립 재검증).*
