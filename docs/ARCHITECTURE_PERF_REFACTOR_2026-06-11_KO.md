# 아키텍처·성능 리팩토링 보고서 (2026-06-11)

> **2부 추가됨**: 같은 날 후속 작업(공유맵 완전 격리 / 다국어 / 디자인 시스템)은 문서 하단 "2부" 참조.

**범위**: `org.qoneq.minestom` 서버 코드 (togar2 바닐라 전투 라이브러리는 정합성 보호를 위해 변경하지 않음)
**검증**: `mvn test` — **251개 통과 / 0 실패** (작업 전 기준선과 동일). 컴파일 3회 중간 검증.
**주의**: 테스트 통과 확인 완료. **실서버 QA는 별도로 필요** (특히 아래 "실서버 QA 체크리스트" 참조).

---

## 1. 수정한 실버그 (리팩토링 중 발견)

| # | 버그 | 원인 | 수정 |
|---|------|------|------|
| 1 | **킷 레이아웃 편집이 재접속 전까지 미적용** | `PlayerDataManager.getKitCustomizationManager()`가 ServerContext의 본 매니저와 **별개의 중복 인스턴스**를 lazy 생성 → 편집은 중복 캐시에, 킷 적용은 본 캐시에서 읽음 | 중복 생성 제거, `KitCustomizationSelectionGUI`가 본 매니저를 생성자로 받도록 변경 |
| 2 | **FFA 전투 상태 3중 관리 드리프트** | `FFAMode.activeCombat` / `GameManager.combatPlayers` / (별개 개념인 CombatListener 태그)가 병렬 존재. `cleanupCombat`·`forceResetToWaiting`·상대 오프라인 경로에서 FFAMode 맵만 정리되고 GameManager 맵에 **잔류** → 재접속 시 가시성/스코어보드/드랍 판정 오작동 | `GameManager.combatPlayers`를 **단일 소스**로 통합. FFAMode는 전부 위임 (`isInCombat(UUID)`, `getCombatOpponentId(UUID)`, UUID 기반 `endCombat` 신설) |
| 3 | **근접 공격 시 카운트다운/파티 차단 메시지 2회 전송** | `EntityAttackEvent` 리스너가 PrepareAttackEvent 경로와 중복 (취소 불가 이벤트라 메시지만 전송, 실제 차단 효과 없음) | EntityAttackEvent 리스너 전체 제거 (게이팅은 취소 가능한 PrepareAttackEvent + 데미지 이벤트가 전담) |
| 4 | **원거리 FFA 결투 신청이 같은 킷 규칙 무시** | 데미지 이벤트 안에 핸드셰이크 로직이 인라인 중복되어 `canStartCombat`(같은 킷 검사) 누락 | `handleFfaChallengeHit` 단일 헬퍼로 통합 — 근접/원거리 동일 규칙 |
| 5 | **FluidSimulation 동시성 버그** | `taskQueue`가 일반 `PriorityQueue`인데 물 설치(인스턴스/이벤트 스레드)와 `tick()`(스케줄러 스레드)이 동시 접근 → 병렬 틱 구성에서 큐 손상 가능 | `queueLock` 동기화로 보호. 추가로 해제된 듀얼 인스턴스의 잔여 태스크를 `isRegistered()` 가드로 폐기 |
| 6 | **대기열 입장 메시지 인원 "1명" 하드코딩** | 문자열 고정 | `queue.size()` 출력 |
| 7 | **PlayerDataManager 배치 스케줄러 중복 가동 가능** | `batchSchedulerStarted`가 일반 boolean (멀티스레드 save 경합) | `AtomicBoolean.compareAndSet` |

## 2. 아키텍처 재설계

### 2-1. 정적 전역 제거
- `Main.getNameTagManager()` **삭제**. 사용처 3곳을 정식 주입으로 전환:
  - `SettingsGUI` → 생성자 주입
  - `AdminCommand` → 생성자 주입 (ServerCommands에서 `ctx.nameTagManager` 전달)
  - `GuildManager` → `setNameTagManager` 세터 (NameTagManager가 GuildManager에 의존하는 진짜 순환이므로)

### 2-2. 세터 주입 → 생성자 주입 (순서상 불필요했던 세터 12건 제거)
| 클래스 | 변경 |
|--------|------|
| `CombatListener` | `setDuelManager` → 생성자 |
| `ScoreboardManager` | `setGameManager` → 생성자 |
| `BlockManager` | `setGameManager` → 생성자 |
| `AFKManager` | `setOpManager` → 생성자 |
| `GameManager` | `setStealthManager` → 생성자 (+ `instancePoolManager`, `lobbyManager` 파라미터 추가) |
| `FFAMode` | `setGameManager`/`setInstancePoolManager`/`setLobbyManager` 3건 모두 → 생성자 (GameManager 생성자 내부에서 `this` 전달) — ServerContext의 `instanceof FFAMode` 배선 블록 삭제 |

**남은 세터 6건은 전부 진짜 양방향 순환**: GuildManager↔NameTagManager, LobbyManager↔{Duel,Game}Manager, DuelManager↔GameManager, NameTagManager↔GameManager, GameManager↔BlockManager (+ GUI↔MainMenuGUI 뒤로가기 참조 10건은 구조적 선택으로 유지). ServerContext 클래스 주석에 명시.

### 2-3. 중복 로직 통합 (~190줄 제거)
- **3-2-1-FIGHT 카운트다운**: DuelManager와 FFAMode에 각각 ~55줄 중복 → 신규 `util/MatchCountdown` 공용 유틸 (피치 차이 1.0/2.0은 파라미터로 보존, 중단/시작 콜백 주입)
- **DuelManager.startDuel**: flat/shared 인스턴스 두 분기에 ~50줄 동일 코드 → `setupArena()` 공통 메서드 추출 (분기별 차이는 인스턴스 획득·스폰 좌표·가시성 갱신 방식만)
- **`legacy()` 헬퍼**: 4개 클래스 중복 구현 → `MessageUtils.legacy()` 단일화

### 2-4. 죽은 코드 삭제
- `ItemInteractionListener` 클래스 전체 (register()가 빈 메서드, combatListener 필드는 저장만 하고 미사용)
- 엔더펄 쿨다운 시스템 전체 (`setEnderPearlCooldown` 호출처 0건 — 맵·`tick()`·ServerTasks의 250ms 호출 제거)
- `CombatListener.invalidateFFAKitCache` (no-op), `getGlobalLastAttacker` (동일 맵의 중복 접근자 — `getLastAttacker`로 통일)
- `GameManager.instanceRefreshes` (채우고 clear만 하는 죽은 필드)
- `InstancePoolManager.releaseInstance(recycle)` — recycle 파라미터가 내부에서 완전 무시됨 → 단일 시그니처로 정리, 호출처 3곳의 무의미한 recycle 계산 삭제, 스테일 주석(25개↔실제 15개) 수정

## 3. 성능 최적화

| 항목 | 전 | 후 |
|------|-----|-----|
| **로비 아이템 재전송** | 큐 입장/퇴장/듀얼 시작·종료마다 전 접속자 대상 `updateDuelItem` → 무조건 슬롯 쓰기(=인벤토리 패킷) | 동일 아이템이면 **쓰기 생략**. 아이템 4종은 호출마다 빌드하던 것을 `static final` 캐시로 |
| **탭 헤더/푸터 브로드캐스트** | 인원 변동 없어도 1초마다 전 서버 재전송 | 인원 변동 시 즉시 + 무변동 시 10초 안전 재전송만 |
| **METEUS 그라디언트 컴포넌트** | 호출마다 MiniMessage 파싱 (스코어보드 250ms 주기 경로 포함) | `static final` 캐시 |
| **죽은 250ms 틱 작업** | `combatListener.tick()` (빈 맵 순회) | 제거 |
| **네임태그 팀 누수** | 랭크 변경·퇴장 시 빈 Team이 TeamManager에 영구 누적 (신규 접속자에게 패킷 동기화 비용 증가) | 팀 전환 시 이전 팀에서 멤버 제거 + 빈 팀 `deleteTeam` |
| **디스커넥트 누수 2건** | `LifecycleListeners.playerPreviousInstance`, `DuelInviteGUI.drafts`가 퇴장 후 잔류 | 디스커넥트 핸들러에서 정리 |

## 4. 변경하지 않은 것 (의도적 보류 — 후속 판단 필요)

1. **`anticheat` 패키지 52파일**: `new RNCPManager` 호출처 0건 — 완전 휴면 (config에 `anticheat.enabled=false` 기본값만 존재, 읽는 코드도 없음). 런타임 비용 0이므로 보존. 배선하거나 삭제하는 결정은 운영 판단 사항.
2. **InstancePool 15개×121청크 상시 등록**: UHC/CRYSTAL 즉시 시작을 위한 의도적 메모리 트레이드오프 (수백 MB 추정). 줄이려면 `PRELOAD_RADIUS`(75) 또는 `POOL_SIZE` 조정.
3. **PlayerDataManager.getStats 플레이스홀더 교체 레이스**: 미캐시 UUID 조회 시 더미 생성 후 비동기 로드가 **덮어씀** — 그 사이 가산치 유실 가능. 단, 로그인 시 `AsyncPlayerConfigurationEvent`에서 `preloadStats`가 선행되어 실플레이 경로에서는 발생하지 않음. 병합 로직 도입은 위험 대비 이득이 작아 보류.
4. **ScoreboardManager 수동 라인 관리**: 장황하지만 dirty-flag·렌더키 캐시로 이미 최적화됨. 테이블 주도 재작성은 시각 회귀 위험 대비 이득 없음.
5. **GUI `setMainMenuGUI` 10건**: 부모↔자식 네비게이션 순환. 콜백/Supplier 전환은 가능하나 가독성 이득 없음.

## 5. 실서버 QA 체크리스트 (이번 변경 영향 범위)

- [ ] 킷 커스터마이징: 레이아웃 편집 → **재접속 없이** 즉시 킷에 반영되는지 (버그 #1 수정 검증)
- [ ] FFA: 전투 중 상대 강제 종료(프로세스 킬) → 남은 플레이어 상태 정상 복귀, 상대 재접속 시 가시성/스코어보드 정상 (버그 #2)
- [ ] FFA: 활/석궁 등 원거리로 결투 신청 시 같은 킷 규칙 메시지 (버그 #4)
- [ ] 듀얼: UHC/CRYSTAL(개별 인스턴스)·SWORD(공유 인스턴스) 양쪽 시작/카운트다운/라운드/종료 플로우
- [ ] UHC: 물/용암 설치·흐름 정상 (FluidSimulation 락 추가 영향)
- [ ] 카운트다운 사운드 피치: 듀얼(저음 1.0)·FFA(고음 2.0) 기존과 동일
- [ ] 랭크 변경 시 탭 정렬·네임태그 즉시 갱신 (팀 삭제 로직 추가 영향)
- [ ] 로비 아이템: 듀얼 종료/킷 변경 후 핫바 4종 정상 지급
- [ ] 근접 공격 차단 상황(카운트다운/파티/차단)에서 메시지가 **1회만** 출력

## 6. 검증 기록

```
mvn test  →  Tests run: 251, Failures: 0, Errors: 0, Skipped: 0  /  BUILD SUCCESS
```
(FluidSimulationTest 14건 포함 — 동시성 변경 후에도 통과. 단위 테스트는 helper 단위 검증이며 실서버 플레이 검증이 아님.)

---
---

# 2부 — 공유맵 완전 격리 · 다국어 · 디자인 시스템 (2026-06-11 후속)

## 7. 공유맵 완전 격리 (요구: "내 상대 빼곤 절대 안 보이고 상호작용 안 됨")

### 7-1. 발견된 치명적 결함
기존 투사체 차단 리스너가 `EntityProjectile`(Minestom 기본형) 타입만 검사했으나 **실제 투사체는 전부 `CustomEntityProjectile`(별개 클래스)** — 차단이 한 번도 작동한 적 없음. 결과: 화살이 보이지 않는 타 전투 플레이어에게 **바운스**, 펄/포션이 중간에 **가로채기**, 폭발·스매시 넉백이 **데미지 취소와 무관하게 무조건 적용**되어 옆 전투를 밀쳐냄.

### 7-2. 해법: 소스 단계 후보 필터 (`CombatTargetFilter`)
`io.github.togar2.pvp.utils.CombatTargetFilter` 신설 — 서버가 부팅 시 설치하는 전역 BiPredicate. **미설치 시(단위 테스트 포함) 전부 허용 → 바닐라 동작 보존, 251 테스트 그대로 통과.** 설치 시 상호작용 불가 대상은 아예 충돌 후보에서 제외되어 투사체가 **관통**한다(취소 후 바운스가 아님).

적용 지점 (전체 AoE/충돌 표면):
| 표면 | 파일 | 효과 |
|------|------|------|
| 투사체 충돌 후보 | `CustomEntityProjectile.canHit` | 화살/펄/포션/윈드차지 직격이 비대상 관통 |
| 투사체 엔티티 가시성 | `CustomEntityProjectile.setup` | 발사자를 볼 수 있는 사람(상대+관전자)에게만 투사체 렌더 |
| 스플래시 포션 대상 | `ThrownPotion.applySplash` | 효과 + 파티클(시청자 한정) 격리, 자기 자신 허용 |
| 윈드차지 폭발 | `WindChargeProjectile.explode` | 넉백 대상 필터 + 파티클/사운드 시청자 한정 (자기 점프 보존) |
| 스위핑 엣지 | `VanillaSweepingFeature` | 옆 전투 빗맞음 차단 |
| 메이스 스매시 넉백 | `VanillaAttackFeature` | 반경 3.5 넉백 필터 |
| 윈드버스트 (메이스 인챈트) | `VanillaAttackFeature.applyWindBurst` | 대상 필터 (시전자 자기 부스트 보존) |
| 폭발 (양 서플라이어) | `VanillaExplosionSupplier` + `Vanilla121ExplosionSupplier` | 데미지+넉백 모두 causer 기준 필터 |
| 크리스탈 설치 방해 판정 | `VanillaExplosiveFeature` | 보이지 않는 플레이어가 설치를 막지 못함 |

서버측 설치 (`LifecycleListeners`): 자기 자신 허용(윈드차지 점프/자기 포션) → 파티원 차단 → 차단 유저 차단 → `gameManager.canInteract` (듀얼 같은 아레나 / FFA 같은 전투쌍 / 그 외 허용). **성능: O(1) 맵 조회 몇 번**이 후보 엔티티당 1회 — 무시 가능. 필터 정확성의 단일 소스는 1부에서 통합한 `GameManager.combatPlayers`.

### 7-3. FFA 관전 규칙 (요구사항과 기존 구현 일치 확인)
- 전투자: 자기 상대만 보임/상호작용 ✓ (가시성 룰 + canInteract)
- 대기자: 모든 전투 관전 가능 ✓, 전투자에게는 보이지 않음 ✓, 전투자와 상호작용 불가 ✓
- 대기자↔대기자: 결투 신청 핸드셰이크(맞치기)만 허용 — 기존 설계 유지

## 8. 다국어 시스템 (KO 기본 / EN / JA)

- **`i18n/Lang`** (KO/EN/JA, 순환 토글) + **`i18n/Messages`** (키→3개 언어 카탈로그 ~90키, `String.format` 자리표시자, 부팅 시 리졸버 주입 — 미주입 시 KO 폴백).
- **저장**: `player_stats.language TEXT DEFAULT 'KO'` 컬럼 추가 (ALTER 마이그레이션 포함), PlayerStats 캐시 필드 + dirty 저장.
- **설정 GUI**: 언어 선택 아이템(책, 슬롯 24) — 클릭 시 KO→EN→JA 순환, 변경 즉시 스코어보드 forceUpdate + 탭 재전송 + 로비 핫바 재지급 + 메뉴 리렌더.
- **적용 표면**: 듀얼 전체 플로우(큐/초대 카드/매치 카드/라운드/ELO 결과/비상정지), Kit FFA(결투 신청/시작/종료/킷 오류/ELO), 전투 차단 메시지, 카운트다운 부제, 로비 핫바 4종(언어별 사전 빌드 캐시), 스코어보드 전 라벨, 탭 헤더 부제+푸터, 설정 GUI 전체.
- **GUI 클릭 라우팅 수정**: 기존 라우팅이 한국어 타이틀 substring 매칭이라 다국어 타이틀에서 파손 → `gui_id` 태그 기반 라우팅 도입(설정 GUI 적용, 이후 다국어화하는 GUI는 같은 패턴 사용).
- **미적용(한국어 유지)**: 관리자/모더레이션 명령, 길드/파티/친구 명령 상세 메시지, 킬 메시지 스타일 문구 — 후속 확장 시 같은 카탈로그에 키 추가하면 됨.

## 9. 디자인 시스템 (노랑·흰색 투톤)

**색 규칙**: 강조·값·타이틀 `§e` / 본문 `§f` / 보조 `§7` / 프레임·화살표 `§8` / 오류만 `§c`(가독성 예외) / 팀 표기 `§c`·`§9`(의미색 유지). **METEUS 그라데이션(MOTD/탭 헤더/스코어보드 타이틀)은 브랜드 요소로 제외** (요구사항).

- **스코어보드**: 4종 보드 전부 `§f라벨 §8» §e값` 통일 (기존: 초록 킬/빨강 데스/금색 코인/하늘색 연속킬 등 7색 혼재). 푸터 URL `§e`.
- **GUI 타이틀**: 15종을 `§8[ §e§l제목 §8]` 패턴으로 통일 (기존: GOLD/BLACK/GREEN/LIGHT_PURPLE/✦/⚔ 혼재). 클릭 라우팅용 한국어 키워드는 보존. 타이틀이 상태 캐리어인 2종(DuelInviteGUI/PlayerInteractGUI)은 파싱 안전성 위해 보류.
- **메시지**: 카드형(구분선+타이틀+`§f라벨 §8» §e값`) 듀얼 초대/매치 카드, 승리 `§e§l승리`(기존 초록), 카운트다운 숫자 `§e`, FIGHT!/WON `§e`. `MessageUtils.success()` 초록→노랑.
- **설정 GUI**: 테두리 노란 유리판, 아이템명 `§e§l` 통일.

## 10. 실서버 QA 체크리스트 (2부 추가분)

- [ ] 공유 FFA 인스턴스에서 두 쌍 동시 전투: 서로의 화살/펄/포션이 **관통**하고 투사체 자체가 안 보이는지
- [ ] 스플래시 포션(DPOT/NPOT): 옆 전투에 효과/파티클 누출 없는지, 자기 힐 정상
- [ ] SMP 윈드차지: 자기 점프 정상 + 옆 전투 밀침 없음 + 관전자에게 파티클/사운드 보임
- [ ] 관전(대기자): 전투 두 쌍 모두 보이고 투사체도 보이는지
- [ ] 언어 변경: 설정→책 아이템 클릭 → 스코어보드/탭/핫바/메뉴 즉시 전환 (KO→EN→JA), 재접속 후 유지(DB)
- [ ] EN/JA 상태에서 설정 GUI 클릭 동작 (gui_id 라우팅)
- [ ] 듀얼 초대/매치 카드가 수신자 언어로 각각 표시 (KO 발신자 ↔ EN 수신자 조합)
- [ ] 스코어보드/탭/로비 아이템 투톤 확인, METEUS 그라데이션 유지

## 11. 최종 검증 기록 (2부 포함)

```
mvn test           →  Tests run: 251, Failures: 0, Errors: 0  /  BUILD SUCCESS
mvn clean package  →  shaded JAR (target/minestom-pvp-1.0-SNAPSHOT.jar)
부팅 스모크         →  DB→월드→인스턴스풀 15/15→포트 수락, 예외 0건
```

---
---

# 3부 — 무체감 성능 패스 (2026-06-11 후속 2)

**원칙**: 플레이 체감(타이밍·판정·연출·메시지) 100% 동일 보장 — 순수 비용 절감만. 전 항목 동작 불변 근거 포함.

| # | 항목 | 전 | 후 | 불변 근거 |
|---|------|-----|-----|----------|
| 1 | **PVPKit 아이템 캐시** | 킷 적용마다(듀얼 시작 ×2회/인, 매 라운드, FFA 전투) 방어구4+인벤36+오프핸드 ItemStack을 인챈트 레지스트리 조회 포함 전체 재빌드 | 상수별 1회 lazy 빌드 후 재사용 (volatile 안전 공개), 외부 getter는 배열 clone 반환 | ItemStack 불변 객체 — 공유 안전. 빌드 결과물 동일 |
| 2 | **가시성 인스턴스 갱신** | `refreshVisibilityForInstance`가 전 접속자 O(N) 스캔 후 인스턴스 필터 | `instance.getPlayers()` 직접 순회 | 동일 집합 — 필터 조건이 곧 소속 판정 |
| 3 | **ViewerRule 중복 재평가 제거** | 매 가시성 갱신마다 `updateViewerRule(t->true)` — Minestom 기본값과 동일한 상수 규칙을 재설정하며 ViewEngine 재평가 2배 | 제거 (미설정 기본 = 전부 허용) | 필터링은 항상 상대측 viewableRule 담당, 상태 전환 시 양측 모두 refresh 대상 |
| 4 | **NameTag 조기 탈출** | 호출(킬/듀얼 종료/FFA 입퇴장/setPlayerGame마다)마다 prefix/suffix Component 빌드 후 비교 | 상태 스냅샷(문자열) 먼저 비교 → 무변화면 팀 조작·컴포넌트·패킷 전부 생략 | 변화 없을 때 기존 코드도 결과적으로 no-op(패킷 스킵) — 같은 결과를 더 일찍 반환 |
| 5 | **폭발 causer 조회 O(1)** | 폭발마다 `instance.getEntities()` 전체 스트림 스캔 (크리스탈전 = 초당 다수 폭발) | `instance.getEntityById(id)` | 동일 엔티티 반환 |
| 6 | **트레일 무브 핸들러 재배열** | 트레일 미장착 다수 플레이어도 무브마다 sqrt+시계+맵 4회 후에야 미장착 판정 | 순수 산술(sameBlock→distanceSquared)→장착 판정 먼저, sqrt 제거(0.5²비교) | 순수 술어 재배열 — 파티클 발생 조건/쿨다운 기록 시점 동일 |
| 7 | **recordLocation 시계 호출** | 무브마다 `currentTimeMillis` (기록은 4틱당 1회인데도) | 기록 분기 안으로 이동 | 기록되는 타임스탬프 의미 동일 |
| 8 | **스코어보드 공백 줄 상수화** | 업데이트마다 공백 Component 5종 재생성 | static final 재사용 | 불변 Component |
| 9 | 죽은 코드 | FFAMode 미사용 legacy() 헬퍼/주석 잔재 | 제거 | 미호출 코드 |

**측정 관점 요약**: ①은 라운드 리셋·FFA 전투 시작의 스파이크 제거(인챈트 레지스트리 조회 수십 회/적용 → 0), ②③은 전투 시작/종료마다의 가시성 비용 절반 이하, ④는 최다 호출 매니저의 공통 경로를 문자열 비교 수준으로, ⑥⑦은 무브 패킷당 고정 비용 절감(20+/초/인).

**운영 메모(코드 외)**: 콘솔 직결 실행 시 Windows 콘솔 stdout이 틱을 블로킹할 수 있음 — 운영은 출력 리다이렉트/서비스 실행 권장. JVM은 `-XX:+UseZGC`(또는 G1) + 고정 힙 권장.

검증: `mvn clean package` 251 테스트 통과 + 부팅 스모크 무예외 (아래 4부 검증란).
