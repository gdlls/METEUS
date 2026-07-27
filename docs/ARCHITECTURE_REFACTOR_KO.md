# 아키텍처 리팩토링 보고서 (2026-06-09)

스파게티 코드 정리 및 부트스트랩 아키텍처 재설계 1차 작업 기록.

## 요약

| 항목 | 변경 전 | 변경 후 |
|------|---------|---------|
| `Main.java` | 619줄 god method (수동 DI + 순환 setter 배선 + 인라인 이벤트 핸들러 + 이미지 처리) | 82줄 (서버 기동 → 컴포지션 루트 생성 → 등록 → 시작) |
| 루트 정크 파일 | 스크래치 `.py`/`.java`/`.log`/`.txt` 51개 (약 600KB) | `.scratch/`로 격리 + `.gitignore` 처리 |
| 부트스트랩 구조 | 없음 (전부 `main()` 안에) | `bootstrap/` 패키지 5개 클래스로 책임 분리 |

**검증**: `mvn test` **263개 통과 / 0 실패** (기준선 215 + 서버 신규 48), `mvn compile` 클린.
**미검증**: 부트스트랩 런타임 배선은 컴파일·테스트로만 검증됨 — **실서버 기동 QA 별도 필요** (유닛 테스트는 라이브러리 정렬 + 일부 서버 순수 로직만 커버).

## 1. 루트 디클러터 (Phase 1)

이전 세션들이 남긴 일회성 스크래치 산출물을 `.scratch/`로 이동(삭제 아님, 가역적):

- `fix_*.py`, `replace_*.py`, `pom_fix.py`, `patch_attack.py` 등 마이그레이션 스크립트 39개
- `CheckMethods.java`, `TestExplosion.java` 등 빌드 비포함 리플렉션/스크래치 probe 7개
- `debug.log`(367KB), `test_output.txt`(170KB), `output_add_opens.txt`(66KB), `deps.txt`

`.gitignore`에 루트 스크래치 패턴(`/*.py`, `/Check*.java`, `/Test*.java`, 로그/txt, `.scratch/`)을 추가해 재발 방지.

> 참고: `replace_main.py`는 guild/party/quest/rank 모듈 제거를 시도한 미완성 스크립트였음. 실제 코드엔 해당 기능이 전부 남아 활성 사용 중 → PROJECT.md의 "M1 DONE" 기술과 코드 상태가 불일치 (실제로는 미제거).

## 2. Main.java 분해 (Phase 2)

460줄짜리 `main()`을 책임별로 분리. 모든 이동은 **순서·인자를 그대로 보존**(behavior-preserving)했고 각 단계마다 컴파일 검증.

### 새 `org.qoneq.minestom.bootstrap` 패키지

| 클래스 | 줄 수 | 책임 |
|--------|------|------|
| `ServerContext` | 223 | **컴포지션 루트**. 모든 매니저·GUI 생성 및 순환 의존성 setter 배선을 한 곳에 집약. `public final` 필드로 노출 |
| `LifecycleListeners` | 314 | 전역 리스너 등록 + 플레이어 생명주기 인라인 핸들러(접속/채팅/사망/퇴장/MOTD/밴 게이트/투사체 정리) |
| `ServerCommands` | 110 | 전체 커맨드 등록 |
| `ServerTasks` | 45 | 반복 스케줄 태스크(유체 시뮬·스코어보드·주기 저장·AFK) + 셧다운 훅 |
| `ServerIcon` | 129 | 서버 리스트 favicon 로드·정규화(순수 함수) |

### 핵심 개선: 순환 의존성 집약

기존엔 `main()` 안에서 순환 의존성을 setter로 풀고 있었음:

```
DuelManager ↔ GameManager
LobbyManager ↔ DuelManager / GameManager
GameManager ↔ StealthManager / BlockManager
FFAMode ↔ GameManager / InstancePoolManager / LobbyManager
ScoreboardManager / NameTagManager → GameManager
```

이 배선이 `main()` 본문에 흩어져 있어 순서 추적이 어려웠음. 이제 **`ServerContext` 생성자 한 곳**에 모이고, 순서 의존성을 주석으로 명시. 사이클 자체를 끊은 것은 아니지만(별도 작업 필요) 격리·문서화됨.

## 3. god class 부채 — 순수 로직 추출 + 테스트 (PlayerStats)

로드맵 항목을 **테스트로 뒷받침되는 안전한 방식**으로 실제 착수:

- `PlayerStats`의 순수 ELO 시딩 공식(`calculateInitialEloFromStats` 6-arg static)을 신규 `model/EloCalculator`로 분리. `PlayerStats`는 인스턴스 메서드에서 위임만 함.
  - 커버리지 전무하던 로직에 **`EloCalculatorTest` 7개** 추가 (경계: 최소 샘플 미만→0, 하한 클램프, 듀얼 승률 가중, 도달 가능 상한 2200 등). `TierTest` 호출부도 새 위치로 갱신.
- `PlayerStats`의 per-kit ELO 직렬화(`serialize/deserializeKitElos`)를 신규 `model/KitEloCodec`로 분리. 관용 파싱(잘못된 항목·미지의 킷 스킵, 음수 클램프) 동작 보존.
  - **`KitEloCodecTest` 7개** 추가 (라운드트립, EnumMap 순서, null/blank, 손상 항목 스킵 등).
- **전역 결합 제거**: `FFAMode`·`DuelManager`가 이미 보유한 `nameTagManager` 필드 대신 `Main.getNameTagManager()` 전역 로케이터를 호출하던 4개소를 필드 직접 참조로 교체 (2개 god class에서 전역 의존 제거).
- **효과**: god class 분해의 가장 큰 장애물(테스트 부재)을 해당 로직에 한해 해소 + 가장 큰 god class(PlayerStats)에 안전망 14개 확보 → 향후 추가 분해의 기반.

## 4. 남은 부채 (로드맵)

나머지 god class들은 **로직을 담고 있고 서버 측 테스트 커버리지가 없어**, 분해 시 무음 동작 변경 위험이 큼. Main(배선 코드라 verbatim 이동으로 안전)과 달리 **테스트 선행이 필요**.

| 클래스 | 줄 수 | 성격 | 권장 선행 작업 |
|--------|------|------|----------------|
| `model/PlayerStats` | 745 → ~702 | 대형 데이터 클래스 (ELO 계산·직렬화 분리 완료) | 잔여 대부분 getter/setter — 분해보단 dirty-flag 패턴 정리 수준. 추가 분해 우선순위 낮음 |
| `manager/DuelManager` | 736 | 큐 + 초대 + 듀얼 생명주기 + 관전 | 초대(`DuelInvite`)·매치메이킹 큐를 별도 컴포넌트로. **상태 보유 → 통합/특성화 테스트 선행 필수** |
| `manager/ScoreboardManager` | 625 | 컨텍스트별 사이드바 렌더러 | `updateXxxScoreboard` 렌더러를 컨텍스트별 전략으로 분리. Sidebar 부수효과 → 테스트 선행 |
| `game/FFAMode` | 609 | 전투 생명주기 | 전투 상태 머신 추출. 통합 테스트 선행 |

> god class 분해는 **순수 로직(ELO/직렬화)은 추출+테스트 완료**했으나, 나머지는 상태·부수효과를 가져 verbatim 이동이 불가하고 무음 동작 변경 위험이 큼. 통합 테스트 인프라(실서버 기동 가능한 하니스) 구축이 다음 선행 과제.

### 다른 구조 냄새

- `Main.getNameTagManager()` 정적 서비스 로케이터 — FFAMode/DuelManager 호출부는 필드로 전환 완료. 잔여 3개소(GuildManager, SettingsGUI, AdminCommand) 중 **GuildManager는 nameTagManager와 순환 의존이라 로케이터가 사이클을 끊는 역할** → 단순 제거 불가, setter 주입 등 별도 설계 필요.
- 매니저 ~48개 협력자 그래프 자체가 큼 — 도메인별 하위 컨텍스트(전투/소셜/게임모드)로 분할 여지.

## 5. 타 영역 sweep (2026-06-09)

다른 영역(anticheat·util·rank·command·gui·listener)을 같은 원칙(순수 로직 테스트, 데드코드 정리, 안전 우선)으로 일괄 개선.

### 순수 로직 테스트 +33 (커버리지 없던 영역)
- `anticheat/util/MathUtil` → **MathUtilTest 17개** (GCD, 각도 정규화, 표준편차, 거리, 보간, GCD 오차, 민감도 역산 등 — 핵 탐지 정확성 직결)
- `util/MessageUtils.color` → **MessageUtilsTest 7개** (`&`/`&#hex` → `§` 변환; 6-hex 우선순위 특성화)
- `rank/Rank` → **RankTest 9개** (권한 게이트 `isAtLeastAdmin`/`isAtLeastModerator` — 보안 직결, 명시적 `==` 리스트 회귀 방지)

### 데드코드 정리 (6파일 삭제)
- `model/Tier.java` — `rank/Tier`와 임계값 다른 미참조 중복 (사용자 확인 후 삭제)
- `gui/CosmeticGUI` (→ CosmeticMenuGUI), `gui/FFAKitMenu` (→ KitSelectorGUI), `gui/GameMenu` (→ MainMenuGUI) — superseded 중복
- `listener/KitProtectionListener`, `listener/LobbyProtectionListener` (→ GeneralProtectionListener가 블록 보호 담당) — superseded
- 전부 미참조·tracked → git 이력으로 복구 가능

### 미등록 정상 커맨드 배선 +개선
- `GamemodeCommand`, `KickCommand`, `RankCommand`, `StealthCommand` — 동작하지만 등록 안 된 커맨드 4개를 `ServerCommands`에 등록 (top-level 단축; `/admin <sub>`와 동등, 전부 관리자 게이트).
- **보안 개선**: `StealthCommand`에 권한 조건이 없어 누구나 은신 가능하던 것을 admin 게이트 추가 (나머지 3개와 동일 패턴).

### untracked WIP 해결 (완성 배선)
미배선 WIP를 삭제(untracked=비가역) 대신 **검증 후 완성·배선**:
- **닉네임 기능 완성**: `NickManager`(닉/스킨/네임태그/스코어보드 갱신, 198L)를 `ServerContext`에 생성, `NickCommand`(`/nick`,`/unnick`) 등록, disconnect 시 `nickManager.onDisconnect` 정리 추가.
  - **버그 수정**: 권한 게이트가 메시지는 "VIP+"인데 실제론 `permissionLevel<2`(mod+) 요구하던 것을 `Rank.canNickname()`(VIP+)로 정정.
  - **리플렉션 가드 테스트**: NickManager는 Minestom `Player` 내부 필드(`gameProfile`/`username`/`usernameComponent`)를 리플렉션으로 조작 → 버전 업 시 static init 실패로 **기동 크래시** 가능. `NickManagerLoadTest`로 CI에서 조기 검출(현 버전 통과 확인).
- **FluidPhysicsListener 배선**: 비플레이어 엔티티 유체 흐름 물리(밀림·기포기둥·부력·항력)를 `LifecycleListeners`에 등록 (FluidDamage/FluidSimulation과 별개 기능).

### 잔여 (사소·삭제 보류)
- `manager/DisconnectHandler`(13L 인터페이스, 구현체 0): disconnect 패턴 추상화 시도였으나 미채택. 무해(no-op). untracked라 삭제 보류 — 채택 리팩토링 또는 사용자 삭제 결정.
- `util/MessageStyle`(43L): MessageUtils와 중복인 그래디언트 styler, 미사용. untracked라 삭제 보류.
- `manager/ScoreboardManager#formatBattleMapName`: 호출처 없는 데드 private 메서드(잠재적으로 배틀 스코어보드가 raw battleId 표시 중일 수 있음 — 확인 필요).

> **닉네임/유체물리 배선은 컴파일·구조 검증만** — 런타임(프로필 스왑, 엔티티 물리)은 실서버 QA 필요.

## 검증 방법

```bash
mvn compile   # 클린
mvn test      # 263 passed, 0 failed
```

런타임 배선(부트스트랩 순서, 리스너 등록)은 **실서버 기동으로 별도 확인 필요**.
