# 매치 결과 뷰어 + 스폰/킷스왑 조정 — 2026-06-23

## 사용자 요구 (이 턴)

1. 킷 FFA 스폰을 `317.5 68 497.5`로.
2. 킷 바꿀 때마다 TP 되는 것 제거.
3. 로비맵을 `lobby.schematic`으로 교체.
4. (추가) **매치 결과 뷰어** — 당시 인벤토리 + 전투 결과를 볼 수 있게.

## 1. 킷 FFA 고정 스폰

`WorldManager.KIT_ARENA_SPAWN` → `(317.5, 68, 497.5)`(상수 고정). `createFfaInstance`가 스키매틱 자동계산 스폰 대신 이 고정값 사용 + 그 주변 청크 선로딩. 실측: 킷 선택 → `(317.5,68,497.5)` `gold_block` 위 텔포 확인.

## 2. 킷 스왑 시 TP 제거

`FFAMode.setKit`의 else 분기(이미 FFA 인스턴스에 있을 때)에서 `player.teleport(getKitArenaSpawn())` 제거. 이제 FFA 안에서 킷을 바꾸면 **그 자리 유지**(kit 선택만 갱신 + resetPlayer). 로비→FFA 첫 진입(then 분기)은 setInstance로 텔포 유지.

## 3. 로비 = lobby.schematic

`kit_arena`와 동일한 레거시 "Alpha" 스키매틱(347×256×431, 비공기 144.5만, 168종). `legacy_flatten.txt`로 전부 매핑. **신규 1.13후 개명 패치 2건**(`SchematicLoader.RENAMES`): `grass_path→dirt_path`(1.17), `sign→oak_sign`/`wall_sign→oak_wall_sign`(1.14). pom이 루트 `lobby.schematic`도 jar 번들.
- `WorldManager`: `loadAnvilInstance("lobby")` → `createLobbyInstance()`(스키매틱 제너레이터). 스폰은 자동계산(중앙 컬럼 최저 디딤면; 비면 최상단 솔리드 폴백) — 실측 `(576.5,89,-71.5)` `lime_terracotta`. `getLobbySpawn()`이 계산값 반환.
- **신규 limbo 인스턴스**: 접속 시 항상-로드된 작은 플랫폼(limbo)에 스폰 → `PlayerSpawnEvent`에서 `setInstance(lobby, lobbySpawn)`로 이동. 제너레이터 인스턴스에 직접 스폰+teleport하면 빈 청크 위로 떨어져 문제 → setInstance가 청크 로드+뷰어 등록을 보장.
- **⚠️ 정지 mineflayer 봇 = "Unloaded chunk" NPE 아티팩트**: 제너레이터 인스턴스에서 봇이 가만히 있으면 경량 연결이 위치 패킷을 안 보내 청크가 언로드돼 물리에서 NPE. **움직이는 봇=NPE 0, 실클라는 매 틱 위치/킵얼라이브 전송이라 무관**(스샷서도 NPE 보고 없었음). 테스트시 봇을 움직이게 할 것.

## 4. 매치 결과 뷰어 (신규 기능)

듀얼 종료 후 양쪽의 **당시 인벤토리 + 결과**(승패/스코어/ELO)를 GUI로 확인.

- **`MatchResult`**(model): 두 참가자의 인벤 스냅샷(main36+갑옷4+오프핸드1=41) + 모드/킷/랭크/승자측/스코어/ELO/스킨.
- **`MatchResultManager`**: `snapshotOnDeath`(죽음 직전 인벤 보존), `recordDuel`(승자=라이브 스냅샷, 패자=죽음 스냅샷 → 양쪽 lastResults 저장), `getLastResult`.
- **캡처 타이밍 핵심**: `CombatListener`의 PlayerDeathEvent가 인벤을 즉시 clear하므로, **clear 직전** `matchResultManager.snapshotOnDeath(victim)` 호출(setter 주입). `DuelManager.endDuel`이 승패 확정 시 `recordDuel` 호출 + 클릭 가능한 "매치 결과 보기" 메시지.
- **`MatchResultGUI`**(2화면): 요약(양쪽 머리·킷·스코어·ELO + 측별 "인벤토리 보기" 버튼) → 측별 인벤토리 화면(갑옷/오프핸드 상단, 보관함→핫바 그리드, 뒤로가기). `gui_id` 태그로 라우팅(현지화 타이틀 무관). 스킨 null 가드.
- **`/matchresult`**(별칭 `/lastmatch`,`/mr`) + 듀얼 종료 클릭 메시지로 열기.
- 배선: `ServerContext`(매니저+GUI), `CombatListener`/`DuelManager` setter 주입, `ServerCommands`, `UtilityListener`(gui_id 라우팅), `LifecycleListeners`(disconnect 정리).

## 검증

- `mvn clean package` **287 통과/0 실패**, JAR **69MB**.
- 단일 JAR 부팅 2초(로비 radius6 + FFA + limbo), Velocity/Via 정상.
- 봇 실측: 로비 스폰 `lime_terracotta`(실 로비), 킷선택→FFA `(317.5,68,497.5)` `gold_block`.
- 매치결과: `/matchresult` 빈 기록 시 "최근 매치 기록이 없습니다", `recordDuel` 듀얼 종료 시 호출 확인(디버그), **GUI 렌더 실측** — 요약창(31슬롯, "매치 결과") → 인벤 버튼 클릭 → 인벤창(17슬롯, "인벤토리"), 예외 0.

## 4-1. 게임오버 카드 + FFA 확장 (후속)

사용자: "겜 끝나면 [매치 결과 보기] 메시지 떠서 클릭해서 보게". (스샷은 스타일 목업 — 텍스트는 코드에 없었음.)
- 듀얼/FFA 종료 시 **클릭 가능한 카드** 전송: `MatchResultGUI.endCard(winnerName)` 정적 헬퍼 —
  `§8▌ §c게임 종료 / §f{승자}§7님이 승리하였습니다! / §b[ 매치 결과 보기 ]`(마지막 줄만 `clickEvent=runCommand /matchresult` + hover). 듀얼초대 수락 메시지와 동일한 clickable 메커니즘.
- `MatchResultManager.recordDuel` → **`recordMatch(mode, ...)`** 일반화. `FFAMode.endCombat`도 `recordMatch("Kit FFA",...)` + 카드 전송(매니저 setter 주입; ServerContext가 `getGameMode("ffa")` 캐스팅으로 배선). 단 FFA는 매 킬마다 카드(스팸 가능 — 필요시 조정).
- GUI 머리 아이템 **null 스킨 가드** 추가(스킨 없는 플레이어 NPE 방지).

## 남은 실서버 QA

- **듀얼 실매치 결과**: 본 환경 테스트 pvp_arena는 `242,43,1410`에 바닥이 없어 봇이 보이드로 떨어져 정상 듀얼 불가 → 실제 킷 인벤 캡처/렌더는 실서버(그 좌표에 아레나가 있는)에서 확인 필요. (record 경로·GUI 렌더는 개별 검증됨.)
- 정품 클라로 킷 메뉴 색/한글, 로비 외형, 매치 결과 GUI 시각 확인.
- 듀얼 스폰 `242,43,1410`에 실제 아레나 바닥 존재 여부(없으면 보이드 낙사).
