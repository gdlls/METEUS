# Minestom PvP 엔진 정밀 검증 인수인계

마지막 갱신: 2026-07-12 (Asia/Seoul)  
상태: `/goal` 진행 중. 완료로 간주하면 안 됨.

## 0. 인수인계 완료 원칙 — 반드시 원래 `/goal` 전체를 승계

이 문서는 작업을 축소하거나 현재 구현분만 마무리하기 위한 문서가 아니다. 인수받은 작업자는 사용자가 처음 지정한 `/goal` 전체를 현재 작업과 동일한 강도로 계속 수행해야 한다. 일부 하위 항목, 현재 우선순위, 테스트 통과 또는 빌드 성공을 전체 목표의 완료로 재정의하면 안 된다.

완료 선언은 다음 조건을 모두 증명한 뒤에만 가능하다.

- 이 서버에서 실제 플레이어에게 이론상 도달 가능한 엔진·키트·명령·GUI·경기·월드·네트워크 경로를 전부 목록화한다.
- 각 도달 가능 경로를 Minecraft Java 1.21.11의 공식 서버 동작 또는 신뢰 가능한 공식/Fabric 근거와 항목별로 대조한다.
- 보호 정책을 유지하면서 모든 체감 가능한 누락과 오동작을 수정하고, 체감 불가능하거나 실제 경로에서 도달 불가능한 구현은 제거한다.
- 플레이 방식과 체감을 바꾸지 않는 범위에서 Minestom의 장점을 사용해 성능과 보안을 개선한다.
- 각 요구사항마다 소스, 런타임 추적, 회귀 테스트, 전체 테스트 및 패키징 중 적절한 직접 증거를 남긴다. 단순히 문제를 찾지 못했다는 사실은 완료 증거가 아니다.
- 남은 미검증 영역, 간접 증거뿐인 영역, TODO 또는 질문이 하나라도 있으면 `/goal`을 완료 처리하지 않는다.
- piston/redstone처럼 이 서버 실제 경로와 무관한 시스템은 구현하지 않는다. 반대로 사소하더라도 실제 경로에서 이론상 체감 가능하면 생략하지 않는다.
- 플레이 방식을 바꿀 수 있는 중요한 Minestom 한계나 선택지는 사용자에게 건별로 질문한다. 확인 전 임의로 범위를 축소하지 않는다.

매 연속 작업은 이 문서의 마지막 검증 수치, 새로 수정한 동작, 아직 증명되지 않은 영역과 다음 직접 조사 지점을 갱신해야 한다.

## 1. 최종 목표와 범위

이 서버에서 플레이어가 이론상 체감할 수 있는 모든 동작을 Minecraft Java 1.21.11과 맞춘다. 잘못된 구현은 수정하고, 실제 서버 경로에서 도달 불가능하며 체감도 불가능한 코드는 제거 대상으로 본다. 동시에 플레이 방식은 유지하면서 Minestom의 인스턴스 격리·비동기 처리 장점을 살리고, 성능과 보안을 강화한다.

사용자가 확정한 범위 원칙:

- 보호 정책은 유지한다.
- 피스톤·레드스톤처럼 이 서버의 키트와 플레이 경로에서 도달하지 않는 시스템은 구현하지 않는다.
- 실제 키트/GUI/명령/매치/로비에서 도달 가능한 동작만 감사한다.
- 런타임 차이를 임의로 넓히지 않는다. 중요한 플레이 방식 변경이 필요한 경우 사용자에게 항목별로 묻는다.
- 실제 키트: `SWORD`, `AXE`, `DPOT`, `NPOT`, `UHC`, `SMP`, `MACE`, `CRYSTAL`.

## 2. 작업 트리 취급 주의

- 현재 worktree는 매우 더럽다. 마지막 확인 시 `git status --short` 항목이 약 492개였다.
- 대부분은 기존 사용자 작업, 디컴파일 산출물, 감사 자료다. 일괄 삭제·reset·checkout·clean 금지.
- 관련 소스만 `apply_patch`로 수정한다.
- 커밋, stage, push는 사용자가 요청하지 않았다.
- 루트에는 공식 서버 분석용 `.tmp-*`, 디컴파일 클래스와 여러 감사 디렉터리가 있다. 단순히 지저분하다는 이유로 제거하지 않는다.

## 3. 현재 검증 기준

마지막 완전 검증 결과:

- Maven 테스트: 128 suites / 1,030 tests / failure 0 / error 0 / skipped 0.
- `mvn -q -DskipTests package` 성공.
- 산출물: `target/minestom-pvp-1.0-SNAPSHOT.jar`.
- 매니페스트:
  - `Main-Class: org.qoneq.minestom.Main`
  - `Enable-Native-Access: ALL-UNNAMED`
- 알려진 비실패 경고: Mockito 동적 agent, Minestom/JDK Unsafe, 테스트 JVM의 SQLite native-access.
- 패키지 JAR에는 SQLite native-access 매니페스트 설정이 들어 있다.

기본 검증 명령:

```powershell
mvn -q test
mvn -q -DskipTests package
git diff --check -- <이번에 수정한 파일들>
```

전체 테스트 수는 새 테스트 추가에 따라 증가할 수 있으므로 이전 숫자를 성공 조건으로 고정하지 말고 failures/errors를 확인한다.

## 4. 누적 완료된 핵심 변경

### 전투/바닐라 정합

- MinestomPvP 전투 기능보다 서버 권한 게이트가 먼저 실행되도록 `CombatListener`에 priority `-100` 노드 추가.
- 근접뿐 아니라 투사체·폭발에 카운트다운, 차단, 파티, 결투/FFA 격리 적용.
- 취소된 피해가 결투 통계에 들어가지 않도록 최종 방어/효과 계산 뒤 `FinalDamageEvent`에서 실제 피해만 기록.
- 공격자 없는 환경 피해의 null arena 접근 수정.
- 폭발 이중 넉백, 0 방향 투사체 NaN, 아이템 스킨의 Material 교체로 인한 pay-to-win 동작 수정.
- FFA 대기자에게 이전 경기 포션·윈드 차지·폭발·스위핑 효과가 닿지 않도록 `canApplyCombatEffect` 분리.
- 엔더 진주는 정확히 같은 Minestom `Instance`에 소유자가 남아 있을 때만 텔레포트. 제거 후 비동기 청크 콜백도 차단.
- UHC/CRYSTAL 채굴 도구 내구도, 내구성 확률, 파손 애니메이션 구현.

### 경기/인스턴스 경계

- FFA/파티/로비 전환에서 이전 속도가 새 경기로 전달되지 않도록 속도 초기화 텔레포트 적용.
- FFA 즉시 이동은 다음 틱 재텔레포트를 하지 않아 첫 조작을 되감지 않음.
- 중앙 `PlayerUtils.resetTransientCombatState`로 무적 틱, 마지막 피해, 아이템 쿨다운과 클라이언트 표시, 추락/충격 문맥, 흡수 체력, 화살 수, 익사/유체 피해 주기, 숨은 포션 상태 등을 라운드마다 초기화.
- 개인 FFA와 결투 인스턴스의 비동기 완료를 서버 스케줄러 틱으로 복귀.
- 비동기 결투 준비 중 플레이어 예약을 추가해 중복 결투 생성 차단; 실패 시 예약/부분 arena/인스턴스 회수.
- 결투 종료는 두 플레이어의 로비 `setInstance` future가 끝난 뒤에만 개인 인스턴스를 풀에 반환. 종료 대기 중 숨김 상태도 신규 결투 진입을 막는다.
- FFA 지연 cleanup을 종료된 `DuelArena` 객체에 묶고 combat pair 제거를 상대 UUID 조건부 제거로 바꿔, 이전 경기 콜백이 새 경기 매핑/arena를 지우지 못하게 했다.
- FFA 개인 경기장은 승자·패자 또는 강제 이탈자의 목적지 `setInstance` future가 모두 끝난 뒤에만 반환한다. 진입 실패도 참가자를 먼저 안전한 공유 FFA로 이동시킨 뒤 반환한다.
- 개인 FFA arena acquire/진입 중에는 참가자를 무적으로 유지해 공유 대기 월드에서 로딩 지연 동안 전투하는 틈을 막고, 두 진입 완료 뒤에만 해제한다.
- `DuelArena.claimInstanceRelease()`로 결투/FFA 풀 인스턴스 반환을 arena당 정확히 한 번으로 만들었고, 파티전에도 독립 원샷 반환 소유권을 추가했다.
- stale FFA cleanup은 새 combat pair뿐 아니라 새 경기 참가자의 waiting 상태도 덮어쓰지 않는다.
- disconnect 전역 처리에서 FFA pair를 모드 cleanup보다 먼저 삭제하던 순서를 제거했다. 이제 무과금/무패널티 disconnect 정책을 유지하면서 생존자를 공유 FFA로 복귀시킨 뒤 정확한 개인 arena를 반환한다.
- 별도 combat-tag 세션은 disconnect 시 양쪽 mapping/tag를 조건부로 정리하고, 공격 대상이 바뀌면 기존 양방향 세션을 분리한 뒤 새 세션을 연결한다. 이전 상대에게 유령 combat tag가 남지 않는다.
- 결투 setup은 두 참가자의 `setInstance` future가 모두 성공한 뒤에만 3-2-1 카운트다운을 시작한다. 이동 또는 setup 중간 예외는 진행 중인 이동을 로비로 되돌린 뒤 arena를 반환한다.
- 파티전 acquire 성공 뒤 서버-tick setup 전체에 예외 경계를 추가했다. 모든 참가자의 이동 완료와 현재 battle 세대 확인 뒤에만 kit 준비·카운트다운을 시작하며, 실패 rollback은 로비 이동 완료 후 원샷 반환하고 리그 fixture를 한 번만 진행한다.
- 종료된 결투의 `MatchCountdown` task는 arena 상태 predicate로 즉시 중단되고 `endDuel`이 freeze를 즉시 해제한다. 기권/긴급 종료 후 로비에서 남은 숫자·`FIGHT!` 제목이나 이동 제한이 나타나지 않는다.
- 파티 초대, 파티전 초대와 kit, 길드 초대, 동맹 초대에 초대별 generation token을 추가했다. 같은 발신자가 60초 안에 새 초대를 갱신해도 이전 timer가 새 초대를 조기 만료시키지 않는다.
- 파티전 초대는 대상 또는 발신자 disconnect 시 generation/kit/초대 mapping을 함께 제거한다. 결투 초대 timeout 제거도 객체 identity 조건부 제거로 원자화했다.
- 리그의 다음 fixture 예약을 `nextFixtureScheduled` 원샷 게이트로 통합해 정상 결과, walkover, acquire/setup 실패 callback이 겹쳐도 schedule index를 중복 진행하지 않는다.
- `CombatEntityOwnership`으로 실제 공유 키트가 생성하는 화살·포션·진주·경험치 병 projectile, 파생 XP orb와 직접 드롭 item의 플레이어 소유권을 보존한다. 투사체 redirect 시 소유권도 새 공격자로 갱신한다.
- 공유 결투/FFA 종료·기권·강제 초기화·disconnect 시 해당 두 참가자가 만든 비플레이어 엔티티만 제거한다. 같은 인스턴스의 다른 동시 경기는 건드리지 않는다.
- 소유 XP orb와 드롭 item은 해당 경기 참가자에게만 보이며, 다른 동시 경기 플레이어의 pickup·수선·경험치 획득을 서버 판정에서도 차단한다. 화살 pickup은 기존 shooter view rule과 `isViewer` 판정을 확인했다.
- 실제 UHC 키트의 물/용암 양동이 ray reach를 기본 생존 `block_interaction_range` 4.5블록에 맞췄고, filled bucket은 바닐라 `ClipContext.Fluid.NONE`처럼 액체를 hit target으로 취급하지 않는다.
- filled bucket ray miss가 마지막 공기 칸에 유체를 생성하던 공중 설치 버그를 제거했다. 실제 collision shape를 미세 probe해 슬래브·울타리 등 비-full-block 표면도 관통하지 않는다.
- 결투/파티 카운트다운 중 custom bucket pickup/placement를 차단한다. 반환되는 개인 instance는 unregister 전에 `FluidSimulation`의 지연 queue/dedup key를 즉시 폐기하고, 이미 unregister된 instance의 중복 반환도 무시한다.
- Minestom 2026.04의 `BlockBreakCalculation` 바이트코드를 감사해 hardness, Tool component, 올바른 도구, Efficiency attribute, haste/fatigue, 수중 눈높이/Aqua Affinity, 공중 1/5와 30/100 divisor가 1.21.11 계산에 이미 포함됨을 확인했다. RNCP에는 fast-break 검사가 없었다.
- Minestom 기본 `PlayerActionListener`가 START에서 break tick을 계산하고도 FINISH에서 경과 시간을 검증하지 않는 보안 결함을 `MiningAuthorityListener`로 막았다. buildable combat instance의 block state·instance·position·시작 tick·시작/완료 조건을 서버가 검증한다.
- 조기/START 없는/다른 블록/다른 instance/상태 변경/도달 거리 밖 FINISH를 취소하고 acknowledge+실제 block을 재전송해 ghost block을 복구한다. 카운트다운 mining packet도 즉시 거부하며 경기 상태 reset 시 세션을 폐기한다.
- 실제 arena terrain과 kit/유체 생성 블록의 drop 목록 및 도구 내구도 경로를 재감사했다. Mace의 공식 1.21.11 Tool component는 damage-per-block 2라 기존 구현을 유지했다.
- Minestom `BlockPlacementListener` 바이트코드를 감사해 height·world border·loaded chunk·대상 replaceability·타 엔티티 충돌은 처리하지만 클릭 좌표 reach/cursor를 검증하지 않고 설치자 자신의 충돌은 허용함을 확인했다.
- `PlacementAuthorityListener`가 buildable combat instance의 use-on-block packet에서 유한한 0..1 cursor, 기본 `BLOCK_INTERACTION_RANGE`, world border, loaded chunk와 countdown을 선검증한다. 위조 패킷은 sequence acknowledge, 클릭/인접 block 및 inventory resync 후 취소한다.
- 실제 `PlayerBlockPlaceEvent`에서 설치자 자신을 포함한 모든 entity collision을 재검사해 자기 몸속 block 설치를 막는다. 정상 Minestom placement rule, 소비, 방향/state, height/border 처리는 그대로 유지한다.
- mining/placement의 악성 미로딩·극단 좌표를 resync하면서 새 chunk를 조회하지 않도록 loaded guard를 추가했다.
- InstancePool Tier-2 청크 승격이 게임 틱에서 블로킹하던 문제를 풀 executor로 이동.
- 풀의 stale 선두 탐색, 같은 인스턴스 중복 대여, 종료 실행기 수명주기 수정.

### 데이터/보안/경제

- 공용 virtual-thread DB executor, 종료 대기 후 Hikari close, SQLite FK와 인덱스 적용.
- 로그인 preload 병렬화 및 DB 실패 시 fail-closed.
- PlayerStats revision snapshot 저장으로 오래된 async save가 최신 dirty 상태를 지우지 못하게 수정.
- single-flight profile load, disconnect 저장 실패 재시도/보존.
- 최근 ELO 상대 제한, 키트 일일/최고 연승을 DB에 영속화.
- 밴/IP 밴 조회 통합, IPv4/IPv6 처리, pre-login IP 밴, DB 실패 fail-closed.
- SnakeYAML `SafeConstructor`, schematic NBT 크기/차원/볼륨 제한과 zip-slip 방어.
- 코인/토큰 음수·overflow 방지.
- 코인 랭크 상점이 토큰을 차감하던 문제, stale 확인창 중복 구매/다운그레이드 수정.
- 잘못된 tempban/mute 기간이 영구 제재가 되던 문제 및 기간 overflow 수정.
- 콘솔 `cban`이 킥만 하던 문제를 실제 영구 밴으로 수정.

### 성능/수명주기

- PvP 리스너를 실제 PvP instance node로 한정.
- WorldManager/InstancePool 리스너 late binding과 idempotence 수정.
- Ranking refresh single-flight, fire/fluid tick 가시성, unregistered instance 정리.
- 종료 시 데이터 저장 완료 → 월드 저장 → instance pool 종료 → DB 종료 순서 적용.

## 5. 최근 핵심 파일

- `src/main/java/org/qoneq/minestom/listener/CombatListener.java`
- `src/main/java/org/qoneq/minestom/game/GameManager.java`
- `src/main/java/org/qoneq/minestom/game/FFAMode.java`
- `src/main/java/org/qoneq/minestom/manager/DuelManager.java`
- `src/main/java/org/qoneq/minestom/manager/PartyBattleManager.java`
- `src/main/java/org/qoneq/minestom/manager/InstancePoolManager.java`
- `src/main/java/org/qoneq/minestom/util/PlayerUtils.java`
- `src/main/java/io/github/togar2/pvp/entity/projectile/ThrownEnderpearl.java`
- `src/main/java/org/qoneq/minestom/listener/BlockDropListener.java`
- `src/main/java/org/qoneq/minestom/manager/PlayerDataManager.java`
- `src/main/java/org/qoneq/minestom/model/PlayerStats.java`
- `src/main/java/org/qoneq/minestom/database/DatabaseManager.java`

최근 추가 회귀 테스트:

- `CombatListenerAuthorizationTest`
- `PlayerTransientCombatStateTest`
- `AdminCommandDurationTest`
- `PlayerStatsDirtyRevisionTest`
- `CosmeticManagerItemModelTest`
- `DatabaseManagerSecurityTest`

## 6. 아직 완료로 증명되지 않은 영역

다음은 우선순위 후보이며, 발견 전부터 구현을 가정하지 않는다. 반드시 실제 키트/서버 호출 경로를 먼저 증명한다.

1. FFA/결투/파티전의 남은 disconnect 및 timeout 분기에서 예약·arena·instance·투사체가 정확히 한 번 정리되는지. 정상 death, FFA 개인 경기장 future, 결투/파티 로비 이동 전 반환과 원샷 반환 소유권은 수정 완료.
2. 물/용암 양동이 raycast와 사용 이벤트 중복, 유체 source/flow 및 인벤토리 remainder의 실제 키트 도달 경로.
3. 블록 채굴 시간/도구 적합성/내구도와 anticheat 판정의 상호작용.
4. 경험치 병, mending, 아이템/화살 pickup이 경기 격리를 우회하거나 종료 후 남는지.
5. 명령별 권한·입력 길이·Unicode/이름 canonicalization·오프라인 대상 처리.
6. Guild/Friend/Party의 비동기 DB 실패 시 메모리와 DB가 서로 다른 상태가 되는 경로.
7. proxy/forwarding 신뢰 경계와 backend 직접 접속 방지 설정의 런타임 검증.
8. 남은 dead manager (`org.qoneq.minestom.manager.GuildManager`) 제거 가능성. 실제 live 구현은 `org.qoneq.minestom.guild.GuildManager`; 호환성 증명 전 삭제 금지.

## 7. 다음 작업자가 지켜야 할 조사 방식

1. `PVPKit`에서 아이템/기능이 실제 제공되는지 확인한다.
2. `ServerContext`, `LifecycleListeners`, `InstanceListenerWiring`에서 실제 등록 여부를 확인한다.
3. 이벤트가 취소 가능하며 전투 기능보다 먼저 실행되는지 확인한다.
4. shared instance와 individual pooled instance를 모두 확인한다.
5. 정상 종료뿐 아니라 disconnect, death, timeout, pool failure를 확인한다.
6. 공식 1.21.11 서버 디컴파일 또는 Fabric Yarn/공식 datapack을 근거로 상수와 순서를 대조한다.
7. 수정 전 재현 가능한 호출 경로를 설명하고, 정적 helper 또는 E2E 회귀 테스트를 추가한다.
8. 전체 테스트와 패키징 성공 전 완료라고 보고하지 않는다.

## 8. 현재 바로 이어갈 작업

파티전 개인 인스턴스 경로는 이번 연속 작업에서 수정했다:

- 준비 중 참가자 전원 예약 및 중복 battle 차단
- disconnect/leave 시 pending 예약 무효화
- acquire callback을 서버 tick으로 복귀
- stale callback과 acquire 실패 시 예약·인스턴스 회수, 리그 다음 fixture 진행
- 종료 시 온라인 참가자 로비 이동 완료를 모두 기다린 후 인스턴스 반환
- `PartyBattleReservationTest` 추가

추가로 이번 연속 작업에서 경기 수명주기/세대, 공유 엔티티 격리, UHC 유체, 서버 권위 채굴과 설치 reach/cursor/collision/resync를 수정했다. `MiningAuthorityListenerTest` 3건과 `PlacementAuthorityListenerTest` 2건을 추가했다. 다음은 폭발로 생성·파괴되는 실제 블록/drop과 anchor/crystal 상호작용 권한을 계속 감사한다.

이 문서는 작업할 때마다 마지막 테스트 수치와 남은 우선순위를 갱신한다.
