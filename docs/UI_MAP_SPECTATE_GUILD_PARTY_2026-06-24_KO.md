# UI · 듀얼맵 · 관전 · 길드 그라데이션 · 파티 리그 · 버전게이트 — 2026-06-24

> 엔진: Minestom 2026.04.13-1.21.11 (Java 25) · 빌드: `mvn -o clean package` **287 통과 / JAR 69MB**
> ⚠️ 본 작업은 컴파일·유닛 테스트까지만 검증됨 — **실제 게임플레이/시각 동작은 실서버 QA 필요**.

사용자 /goal 한 묶음(12개 별개 요구)을 전부 처리했다. 항목별 요약.

## 1. 매치결과 메뉴 재작성 (`gui/MatchResultGUI`, `model/MatchResult`, `manager/MatchResultManager`)
- 기존 2화면(요약 + 측별 인벤뷰) → **단일 화면**으로 통합.
- 표시는 **항상 상대(opponent)만**: 뷰어 기준 반대편의 종료 시점 인벤토리를 실제 인벤처럼 배치(상단행 방어구+오프핸드, 그 아래 보관함, 하단 핫바).
- **슬롯 0 = 상대 머리(상)**, **슬롯 45 = 본인 머리(하)**. 잡다한 정보(결과 승/패/무, 남은 체력, 입힌 피해량, 킷, 스코어, 모드, 경과시간)는 전부 **머리에 마우스 올리면 뜨는 hover lore**로 이동.
- `MatchResult`에 `p1/p2Uuid`, `damage`, `health` 필드 추가. `sideOf(uuid)`로 뷰어가 P1인지 P2인지 판별 → 반대편을 "상대"로.
- **입힌 피해량 추적**: `DuelArena.addDamageDealt/getDamageDealt`(uuid별 누적). `CombatListener`의 EntityDamageEvent에서 공격자·피해자가 같은 듀얼 아레나면 `damage.getAmount()` 누적. 폭발 early-return **앞에** 배치해 크리스탈/앵커 폭발 피해도 집계.
- 남은 체력: 승자=실시간 `getHealth()`, 패자=0(사망).

## 2. ELO·코인 = 킬로그 아래 짧게 (`i18n/Messages`)
- `duel/ffa.win/lose.elo`를 한 줄 컴팩트(`§8 └ §7ELO §f<신ELO> §a(+<증감>) §8· §6+50 코인`)로. 위치지정 포맷(`%3$d`,`%4$d`)을 써서 **호출부는 무변경**.
- 듀얼 사망 시 킬로그가 먼저 방송되고 2틱 뒤 `endDuel`이 이 줄을 보냄 → 자연히 킬로그 바로 아래에 `└`로 붙어 표시. 매치결과 머리 hover에서는 ELO를 뺌(킬로그 아래로 분리).

## 3. 메시지 위아래 공백줄 + 게임종료 스타일 (`manager/DuelManager`, `gui/MatchResultGUI`)
- `DuelManager.BLANK_LINE`(공백 한 줄)을 **듀얼매치 시작 메시지** 위·아래, **게임종료/매치결과 카드** 위·아래에 추가.
- `MatchResultGUI.endCard`를 듀얼매치 시작 카드와 **동일 스타일**(구분선 프레임 + `★ 게임 종료 ★` 헤더 + `승자 »` + `[ 매치 결과 보기 ]`)로 재작성.

## 4. 듀얼 킷 선택 메뉴 정렬 (`gui/DuelInviteGUI`)
- 비공개 듀얼 설정 메뉴의 킷 배치 `{10,11,12,13,14,15,16,20,24}` → **Kit FFA 메뉴와 동일한 2×5 `{11-15,21-25}`**. 배경도 검은 유리로 통일. 킷 이름 색은 이미 `kit.getColor()`.
- 대기열 메뉴(`DuelQueueGUI`)는 이미 동일 배치·색이라 변경 없음.

## 5. 듀얼 맵 150×150 생성 (`util/DuelArenaGenerator` 신규)
- 원점 중심 150×150(x,z ∈ [-75,74]). 컬럼 위→아래: **y0 표면**(잔디블록/연두 테라코타/초록 테라코타를 좌표 해시 결정적 노이즈), **y-1·-2 흙**, **y-3..-63 돌**, **y-64 기반암**.
- 외곽 **3칸 두께 배리어 벽**(y1~100) + **y100 천장 배리어**로 밀폐.
- **공유 듀얼 아레나**(`WorldManager.createDuelArenaInstance` — 기존 pvp_arena Anvil 로드 대체)와 **풀 인스턴스**(`InstancePoolManager`, UHC/CRYSTAL/MACE) 양쪽에 동일 생성기 적용.
- `PVP_ARENA_SPAWN` `(242.5,43,1410.5)` → **`(0.5,0,0.5)`**. 듀얼 스폰 base±20Z = 원점 부근(벽 안). 경계(반경100)·보이드(-100)·can_build 중심(0,2,0) 모두 호환 — 물리 배리어 벽이 반경 ~72에서 먼저 막는다.

## 6. 관전 가시성 (`game/GameManager`)
- 관전자는 **비관전자(듀얼 참가자·기타) 전원에게 완전 불가시** 유지.
- 변경: **관전자끼리만 서로 보임**(`isSpectating(player) → isSpectating(other)`). SPECTATOR 게임모드가 반투명 렌더이므로 "투명하게 살짝 보이는" 효과가 자연히 적용.

## 7. 길드 색 그라데이션 (`guild/Guild`, `guild/GuildManager`, `gui/GuildColorGUI`, `manager/NameTagManager`, `listener/UtilityListener`, `gui/GuildGUI`)
- `Guild`에 `color2`+`gradient`+`colorize(text)`(글자별 `TextColor.lerp`) 추가.
- DB 단일 `color` 컬럼에 `GRADIENT:시작:끝` 형식으로 저장 → **스키마 변경 없음**. `setGuildGradient`/`applyStoredColor`/`persistColor`.
- `GuildColorGUI` 6행으로 확장: 단색 12종 + **그라데이션 프리셋 7종**(MiniMessage 미리보기).
- **⚠️ 발견: 색상 GUI 클릭 라우팅이 원래 전혀 없어 죽은 기능이었음** → `GuildGUI.handleColorClick` + `UtilityListener`에 `"길드 색상"` 라우트 추가. 이로써 단색까지 포함해 색상 변경이 처음으로 실제 작동.
- `NameTagManager` 길드 suffix를 회색 → `guild.colorize()`로 바꿔 이름표/탭에 색·그라데이션을 실제 렌더. 상태 변경 감지 키에 그라데이션 끝색 포함.

## 8. 버전 게이트 — 1.20.4 하한 (`proxy/ClientProtocolRegistry`)
- 사용자 질문("1.20.4+만 되고 그 이하는 칼같이 안 되지?")의 실제 상태: **그렇지 않았음** — 임베디드 Via는 1.13(393)부터 허용하고 하한 게이트가 없었다.
- `MIN_PROTOCOL = 765`(1.20.4) 추가. Via 뒤에서는 백엔드가 항상 자기 프로토콜(774)을 보므로, **브리지(`meteus:client_version`)로 받은 실제 클라 프로토콜**이 765 미만이면 kick.
- **비블로킹**(`thenAccept`에서 kick)으로 구현해 로그인 경로를 저해하지 않음. 브리지 무응답 시 통과(가용성 우선). 직접 접속(프록시 미경유)은 backendProtocol로 즉시 판정.

## 9. 파티 월드컵/리그전 (`manager/PartyBattleManager`, `command/PartyBattleCommand`, `command/PartyCommand`)
- `startLeague(leader, kit, teamSize)`: 온라인 파티원을 **teamSize 인원 팀들로 분할**(작은 잔여팀은 직전 팀에 병합). 팀 2개 이상이어야 시작.
- **라운드로빈**: 모든 팀 쌍이 1회씩 대결. **순차 진행**(한 번에 한 경기), 기존 `startTeamBattle`(풀 인스턴스=새 150×150 아레나) 재사용.
- `startTeamBattle` 코어에 league·팀 인덱스 인자 추가 → `endBattle`이 `onLeagueResult` 호출 → 팀 승수 기록·순위 방송 후 **+7초에 다음 경기**.
- `availablePlayersOf`(온라인·비전투만)로 한쪽 인원 부족 시 **부전승** 처리 → 리그가 멈추지 않음. 종료 시 순위·우승 발표.
- 명령: `/partybattle league <팀인원> [킷]` 및 `/party battle league <팀인원> [킷]`.
- 한계(QA/후속): 대기 중인 리그 참가자가 따로 듀얼을 시작하면 자기 경기에서 부전패 처리됨(듀얼 진입 차단은 미연결).

## 10. 서버 설정 (`config/Config`, `bootstrap/LifecycleListeners`, `config.yml`)
- `server.max-players` 1000 → **2026**. 기존 핑 핸들러는 이 값을 무시하고 `playerInfo().maxPlayers()`를 썼음 → config 값을 쓰도록 연결(기본값·`config.yml`·핑 핸들러 3곳).
- 기본 MOTD `[1.21.11]` → **`[1.20.4+]`**(런타임 `config.yml`은 이미 1.20.4+였음).

## 실서버 QA 체크리스트
- 매치결과: 머리 hover(체력/입힌피해량/결과)·상대 인벤 배치·상/하 머리. 입힌 피해량 수치 합리성.
- 듀얼맵: 외형(테라코타 노이즈)·스폰 위치·3칸 벽·천장·각 층. UHC/CRYSTAL 블록 파괴 가능, 벽은 불가.
- 관전: 2명 이상 관전 시 서로 반투명으로 보이고, 참가자에겐 안 보임.
- 길드: 색상 GUI 클릭 동작(단색+그라데이션), 이름표/탭 렌더, 재접속/리로드 후 그라데이션 유지.
- 파티 리그: 팀 분할·경기 순차 진행·순위·우승·부전승.
- 버전: 1.20.4 미만 클라 접속 시 kick, 1.20.4~1.21.11 정상.
- 서버 핑에 2026 인원·`[1.20.4+]` MOTD 표시.
