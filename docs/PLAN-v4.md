# METEUS 정식 출시 완성 계획 (v4 — 1.21.11 업그레이드 + 전 서버 "PvP 스타일" 통합 재구축)

## 0. 배경 — 지시가 어디서 어떻게 꼬였나

원래 지시: 1.8 플러그인을 1.21.11로 **업그레이드**하되 디컴파일·불필요 기능 삭제·최적화하거나 새로 만들어 대체, 인기 게임은 서버 분리, `pvp/` 서버를 네트워크에 포함, **다른 서버도 PvP 스타일로**, 깔끔한 연동, 체감만 같으면 서버 구현체에 박아 넣는 것까지 포함한 강력한 최적화, 버그 전부 수정, 정식 출시 수준 완성.

실제로 된 것 (분석 3건 + 설계 검토 1건 + 직접 확인):

| 지시 | 실제 상태 |
|---|---|
| 플러그인 이관·정리·대체 | TAB·Citizens·CommandNPC·DecentHolograms·DeluxeMenus·DeluxeHub·MyCommand·AdminGUI·HubParkour·TeamSelector는 **소스도 없이 원본 JAR 그대로**. LuckPerms·WorldEdit은 바이트까지 같은 재빌드, Vault·Via는 사소한 수정뿐. 이전 작업자가 "폐쇄형 JAR 디컴파일 금지·클린룸만"이라는 **자체 규칙**을 만들어 지시와 반대로 감. GadgetsMenu는 1.21에서 안 켜지고 접속마다 "Please use 1.8 spigot" 스팸 |
| 인기 게임 서버 분리 | 역할(lobby/bedwars/skywars/arcade/pvp)은 나눴지만 **역할마다 플러그인 12~26개(후보 경로 최대 28개)를 중복 로드**(LuckPerms H2 역할별 따로, Via 3종 서버마다, SkinsRestorer 파일 저장 따로) — 데이터도 서버 간 공유 안 됨 |
| PvP 포함 + PvP 스타일 + 연동 | PvP는 별도 런처·데이터의 섬. MeteusFolia가 MeteusNetwork보다 먼저 켜져(`load: STARTUP`) **연동 브리지가 아예 등록 안 됨** → 로비 `/duel`이 `uuid|KIT|score` 원문 출력. 다른 서버엔 PvP 시스템(메시지·메뉴·스코어보드·ELO·랭킹·치장) 미적용 |
| 서버 구현체 내장 최적화 | ① 실행도 안 되는 Paper **26.2 포크**(`pvp/paper-server`)에 NUMA·io_uring·SIMD·off-heap 같은 추측성 코드 152클래스/2.8만 줄(48개는 아무도 안 부름). 내장 "ViaVersion"은 변환 없이 "Multi-version client support is ACTIVE" 로그만 찍는 **가짜 복제본**, 자체 안티치트 RNCP는 1,350줄짜리 장난감. ② ASP 1.21.11 포크(`agc-asp`)는 플러그인 JAR 42개를 **JAR 속 JAR로 넣었다 부팅 때 풀어 똑같이 로드**(15개는 바이트 동일 = 효과 0). 운영에 한 번도 안 쓰였고 게임 역할은 부팅조차 못 함. agc-asp의 AGC 변경 78건은 커밋도 안 됨 |
| 버그 수정 | NaN 가드 같은 미시 "경계 보강"과 해시 고정·게이트 문서에 시간 소모(AGC-STATUS 181KB, ops 보고서 ~100개, scripts 131개, artifacts **43GB**). 정작 기본 실행 `start-all.bat`은 **낡은 JAR을 해시로 강제**해 끝까지 못 뜸(구 MeteusNetwork에 readiness 없음, 프록시에 Redis 설정 미전달) |
| 보안·출시 기본기 | 프록시 비정품 모드인데 로그인 없음 → **누구나 운영자 닉으로 접속 가능**. 실행 서버 어디에도 **안티치트 없음**. `/server` 누구나 사용. "1.20.4 미만 지원 중단(ViaRewind 제거)" 결정은 기록만 되고 미집행 |

목표: **코드 하나, 서버 JAR 하나, 우리 코드로 된 공통 시스템 하나** 위에 모든 서버를 PvP 스타일로 재구축하고, 스크린샷·영상 방식의 UI/연출을 적용해 출시한다.

## 1. 확정된 결정

| 항목 | 결정 |
|---|---|
| 버전·전투 | **1.8 → 1.21.11 업그레이드.** 전 서버 1.21.11 기본 메커니즘·전투(1.8 흉내 없음). 원본에서 가져오는 것은 기능·흐름·수치·콘텐츠 |
| 서버 기반 | **ASP(AdvancedSlimePaper) 1.21.11 포크 하나**(`agc-asp` 정리본). `pvp/paper-server`(26.2)·루트 Paper 26.1.2 잔재는 보관 |
| "PvP 스타일" | PvP(MeteusFolia)의 **메시지·메뉴·스코어보드·랭크·티어/ELO·랭킹·치장·파티/친구/길드·제재·닉**을 공통 코드로 승격 → 모든 서버가 같은 시스템 사용 |
| 치장 | PvP 치장 시스템 하나로 통합. GadgetsMenu 폐기, 카테고리는 PvP 치장의 새 타입으로 흡수 |
| 접속 인증 | **정품 전용**(Velocity `online-mode=true`). 로그인 시스템·SkinsRestorer 불필요 |
| 스카이워즈 | **원본 SkyWarsReloaded 5.6.29의 기능·흐름·수치** 기준 자체 구현(RealSkywars 폐기) |
| 안티치트 | **Grim 내장**(공식 소스를 고정 버전으로 빌드해 내장, 설정·API로 안 되는 오탐이 생길 때만 포크 수정) |
| 클라이언트 | 1.20.4~1.21.11(기존 결정 집행: ViaRewind 제거). ViaVersion·ViaBackwards는 **백엔드 서버에 내장** — Grim은 프록시에 Via가 있으면 지원하지 않음(확인함) |
| 네트워크 조정 | **Redis/Valkey 제거.** 로컬에 깔린 건 2016년 Microsoft Redis 3.0.504. 프록시가 유일한 조정자(대기열·매치메이킹·파티·친구·귓말·리조인), 백엔드는 루프백 제어 링크로 프록시에 연결, 영속 데이터는 **PostgreSQL 하나** |
| 메뉴 방식 | 목록·입력·확인은 **Dialog**(1.21.6+ 네이티브 대화창), 아이템을 다루는 화면만 상자 GUI(킷 편집기·상점·치장 미리보기) |
| 거리 | 시야/시뮬레이션 거리 10 유지(기존 결정) |
| 테스트 | **성능·부하·벤치마크 금지.** 컴파일·단위 테스트·역할 부팅·봇 시나리오·집중 재현만. 단계 끝에 한 번 |
| 데이터 | 출시 전, 원본 로그 접속자 5명(테스트 계정) → **새 통합 스키마로 시작**. 옮길 것: 운영진 명단·랭크(사용자 확인), 맵 259개+로비/PvP 월드, 아레나·킷·상점·업그레이드·퀘스트 설정, 메뉴 내용, NPC·홀로그램 위치·스킨, 한국어 번역 |
| 디컴파일 | 소스 공개 플러그인은 공식 소스(이미 `agc-plugins/`에 있음) 기반. 소스 없는 유료 플러그인은 디컴파일해 **동작 명세 참고용**으로만 쓰고 우리 코드로 재작성. 유출본 McDuels는 사용 안 함(PvP가 대체) |
| 인기 게임 분리 | 역할→모듈 표를 설정 한 곳에. 지금은 bedwars·skywars·pvp 단독, bridge·buildbattle·tntrun은 arcade. 인기 게임 분리는 **설정 변경만으로** |

## 2. 목표 구조

### 2.1 런타임 (한 대의 호스트)

```
Velocity :25565  online-mode, MeteusProxy = 조정자(라우팅·대기열·매치메이커·파티·친구·귓말·리조인·로그인 시 밴)
   │ 제어 링크 127.0.0.1:25600 (포워딩 시크릿 HMAC 인증, 길이 접두 JSON)
 ├─ lobby-1..N    core + lobby + parkour          같은 읽기 전용 로비 맵, 소프트 상한 120 / 하드 200
 ├─ pvp-1         core + pvp
 ├─ bedwars-1..N  core + bedwars                  워커 1개에 아레나 여러 개
 ├─ skywars-1..N  core + skywars
 ├─ arcade-1..N   core + bridge + buildbattle + tntrun
 └─ build         core + WorldEdit (운영진 맵 편집 전용, 라우팅 제외)
PostgreSQL (127.0.0.1) — 유일한 상태 저장소
```

- 모든 백엔드가 **같은 서버 JAR 하나**, `-Dmeteus.role=bedwars -Dmeteus.instance=bedwars-2`로 켤 모듈 선택. 공개 역할은 전부 ViaVersion·ViaBackwards·Grim 내장.
- 백엔드: `127.0.0.1` 바인드, `online-mode=false` + `paper-global.yml` `proxies.velocity.enabled/online-mode=true`, `network-compression-threshold=-1`(루프백이라 압축은 Velocity가 1회), `enforce-secure-profile=false`.
- 시작 인스턴스: lobby×2, pvp×1, bedwars×2, skywars×1, arcade×1. 이후 증설은 운영 중 내장 spark의 MSPT를 보고 결정(부하 테스트 아님).

### 2.2 새 저장소 (`METEUS/meteus/`에 새 git — 옛 트리는 읽기 전용 참고용)

```
meteus/
  server/    ASP 1.21.11 포크 (패치 파일이 원본, 생성 폴더는 gitignore)
  platform/  Gradle: common · core · proxy · lobby · pvp · bedwars · skywars · bridge · buildbattle · tntrun · parkour · tools/content-import
  content/   maps/**/*.slime, arenas, kits, loot, menus, npcs, holograms, cosmetics, ranks, lang/ko
  vendor/    ViaVersion·ViaBackwards·Grim·WorldEdit JAR + SHA256SUMS (고정 버전)
  deploy/    network.json(역할·인스턴스·포트·힙), 역할별 설정 템플릿, velocity 템플릿, secrets/(gitignore)
  tests/     봇(mineflayer + minecraft-protocol 1.68 / minecraft-data 3.114) · 시나리오 · 실행기
  tools/     build.ps1 · run.ps1(start|stop|status) · test.ps1 · db.ps1
  docs/      ARCHITECTURE · OPERATIONS(RUNBOOK) · CONTENT · DEFECTS(결함 대장) · STATUS(짧게) · DECISIONS
```

옛 트리(`agc-asp`, `agc-plugins`, `pvp`, `minigame`, `network-plugin`, `velocity-plugin`, 역할 폴더, `ops`, `scripts`, `artifacts`)는 참고·변환 입력으로만 쓰고 P7에서 보관/삭제한다.

### 2.3 "서버에 박아 넣기" 방식

- **모듈 = 우리 코드로 만든 Paper 플러그인을 서버 JAR 안에 넣고, 역할별로 골라 켠다.** agc-asp의 JAR-속-JAR 로더(`agc-asp/aspaper-server/src/main/java/io/meteus/agc/modules/AgcBundledPluginSource.java`, `paper-patches/.../PluginInitializerManager.java.patch`)를 `MeteusModuleSource`로 정리하고 `META-INF/meteus/roles.properties`(역할→모듈)를 읽게 한다. 지금처럼 서드파티 JAR 42개를 싣는 게 아니라 **우리 모듈 + Via·Grim(+build 역할 WorldEdit)만** 싣는다.
- PvP 26.2 포크의 `MeteusBuiltinPluginProvider` 방식(서버 클래스패스에서 `new MeteusPlugin()`)은 **이식하지 않는다**: 플러그인 클래스로더가 없어 `JavaPlugin.getPlugin`·리소스 로딩이 깨지고 모듈끼리 `config.yml`·`plugin.yml` 이름이 충돌한다.
- **`plugins/` 폴더는 비어 있어야 함** — 외부 JAR이 있으면 부팅 실패. 낡은 JAR 문제와 1,734줄 `launch-worker.ps1`의 해시 고정 staging이 통째로 사라진다.
- 모든 모듈은 `paper-plugin.yml` + Brigadier 명령(`LifecycleEvents.COMMANDS`) + `MeteusCore`에 `join-classpath: true` 의존. HikariCP·pgjdbc는 core에 **한 번만** 셰이드(현재 드라이버 6중·Hikari 7중 해소).
- **엔진→모듈 직접 호출**은 `aspaper-api`의 `kr.meteus.engine.*` 인터페이스(모듈이 enable 때 등록)로. NMS(mojmap)는 core의 `present.nms`(팀·사이드바·플레이어 정보·토스트·시청자별 디스플레이 패킷)와 BedWars 어댑터에서만 허용. JAR에 `paperweight-mappings-namespace: mojang`.
- 빌드 분리: 서버는 `publishToMavenLocal -PpublishDevBundle`, 플랫폼은 그 dev bundle로 컴파일, 마지막에 서버 Paperclip에 모듈 포함. 개발 중엔 `-Dmeteus.modules.dir=`로 폴더에서 읽어 **서버 JAR 재조립 없이** 반복.

### 2.4 코드 배치 = PvP 시스템 승격 (기존 코드 재사용)

PvP 원본: `pvp/shared-game/src/main/java/org/qoneq/folia/…` + `pvp/folia-plugin/src/main/java/org/qoneq/folia/…`(실제로 돌던 쪽, 22개 중복 클래스의 기준).

| 위치 | 가져올 PvP 코드 | 대체되는 것 |
|---|---|---|
| common(순수 Java) | 제어 링크 프로토콜, DB 계층·마이그레이션, 도메인 타입(`rank/Rank`·`Tier`, `model/EloCalculator`·`KitEloCodec`, 파티 규칙), 한국어 MiniMessage 번들 로더, 콘텐츠 스키마·검사기 | MeteusNetwork·shared-game 일부 |
| proxy | `party/*`·`friend/*`·`guild/*`·`command/ChatCommands`(msg/r)·`duel` 초대·대기열·매치메이커·리조인·로그인 시 밴·권한(`PermissionsSetupEvent`)·MOTD·네트워크 인원 | MeteusProxy, MeteusNetwork 제어면, Redis |
| core(Paper) | `database/DatabaseManager`·`manager/PlayerDataManager`·`model/PlayerStatsSnapshot`(비동기 순서 보장 저장 + 디스크 스풀), `rank/*`·`OpManager`(권한 노드, `content/ranks.yml`), `EconomyManager`(지갑·원장), 통계·모드별 ELO·리더보드, `MuteManager`·`StealthManager`(vanish)·`NickManager`·`ReportManager`, `ChatManager`·채팅색, `gui/*` + Dialog, `scoreboard/*`·`CombatActionbarManager` + 탭·홀로그램·NPC·토스트·이펙트, `cosmetic/*`·`KillMessageManager`, `quest/*`, AFK·플레이타임·앉기·규칙 동의, ArenaService, 스킨 캐시 | LuckPerms·Vault·PAPI·Essentials(+Chat/Spawn)·TAB·AnimatedScoreboard·DecentHolograms·Citizens·CommandNPC·SkinsRestorer·ProtocolLib·AttributeHider·KeepTheWeather·ajLeaderboards·RocketPlaceholders |
| 게임 모듈 | §5 | 각 게임 플러그인 |

치장: 현재 enum(이동 파티클·처치 효과·사망 효과·아이템 스킨·승리 축하, 코인 가격·랭크 제한) → `content/cosmetics.yml` 데이터로 바꾸고 타입 추가: 모자·움직이는 모자·오라 파티클·슈트·배너·망토(GadgetsMenu), 케이지 유리·킬/승리 사운드·투사체 궤적·도발(SWR).

### 2.5 서버 간 연동 (단일 호스트에 맞게 단순·견고)

- **제어 링크**: 각 백엔드가 `127.0.0.1:25600`에 접속, 포워딩 시크릿 HMAC 핸드셰이크, 길이 접두 JSON(Gson), 가상 스레드 블로킹 I/O, 요청마다 상관 ID + 2초 타임아웃. 메시지: Hello/Snapshot, Heartbeat(1초: 인원·MSPT·아레나 요약), ArenaState, TransferRequest, QueueJoin/Leave, Reserve/ReserveAck/MatchEnded, OpenScreen, Notify, Invalidate(랭크·뮤트·치장·설정), NetworkSnapshot(1초: 역할·모드·대기열별 인원).
- **소유권**: 프록시 = 짧게 사는 소셜·대기열 상태. 백엔드 = 자기 아레나(예약은 10초짜리 로컬 원자 연산). PostgreSQL = 영속 전부. 경기 결과는 게임 서버가 `match_id` 키로 **한 트랜잭션 멱등 기록**, DB가 죽어 있으면 디스크 스풀 후 재시도(→ "DB 순간 장애로 BedWars가 꺼짐" 해소).
- **준비 판정**: 링크 등록 + 모듈 활성화 = 준비. 프록시가 `runtime/status.json`을 쓰고 런처는 그 파일로 기다림.
- **원본 동선 유지**: 각 게임 서버는 원본처럼 게임 로비 월드(bwlobby·swlobby7·tblobby·tntlobby1·nice, PvP는 자체 로비)를 가진다. 메인 로비 선택기는 ① 게임 로비로 이동 ② 바로 대기열을 모두 제공, 게임 로비 NPC는 모드·맵 Dialog를 연다. 모든 이동이 프록시를 거치므로 "로비에서만 되는 명령" 문제가 구조적으로 없다.
- **명령 소유(하나의 명령 = 하나의 주인)**: 프록시 = lobby/hub/l, play, rejoin, spectate, party, friend, guild, msg/r, block, report, duel, 운영(ban·mute·kick·server·send·glist·maintenance). 백엔드 = settings, stats, rank, cosmetic, nick, kit/kitedit, leave, spawn, sit, afk, coins, quests, rules/agree, fly, admin. Brigadier 트리를 덤프해 중복이면 실패하는 검사 포함.
- 경기 방송의 [참여]/[관전]은 프록시 소유 명령을 `run_command`로 실행(백엔드 로컬 콜백은 서버를 못 넘음).
- 이전의 리스 이벤트 폴링·전송 토큰·온디스크 이벤트 스풀·에포크 펜싱·수제 Redis 클라이언트는 폐기.

### 2.6 PostgreSQL 스키마 v1 (새로 시작, `pg_advisory_lock` 아래 번호 붙은 SQL 마이그레이션)

| 테이블 | 비고 |
|---|---|
| `player` | uuid PK, 이름, 스킨 값·서명(접속마다 갱신), 닉, `settings` jsonb, 첫/마지막 접속 |
| `player_rank` | (uuid, rank) PK, 출처(구매/운영/지급), 만료 |
| `wallet`, `coin_ledger` | 잔액 ≥ 0 검사, 원자적 SQL 갱신, 원장은 (사유, 참조) 유일 → 멱등 |
| `rating` | (uuid, 모드) PK: ELO·최고·판수·승. 팀 게임은 순위 기반 다인 ELO, 파쿠르는 최고 기록만 |
| `stat_counter` | (uuid, 모드, 통계) PK, (모드, 통계, 값 DESC) 인덱스 |
| `match`, `match_player` | `match_id` PK, 멱등 삽입, ELO 전후 |
| `kit_layout`, `custom_kit` | 레이아웃, "이름 없는 키트 #N" 내용(바이트) |
| `cosmetic_owned`, `cosmetic_equipped` | |
| `friend`(a<b), `friend_request`, `block`, `guild`, `guild_member`, `guild_invite` | |
| `punishment`(종류·IP·만료·해제), `report` | |
| `quest_progress`, `achievement`, `parkour_best`, `admin_log` | |

출발점: 기존 `ops/postgres/schema.sql`의 PvP 테이블 정의.

## 3. 플러그인별 최종 처리 (원본 1.8 팩 기준 전수)

| 원본(1.8 팩) | 지금 | 최종 | 방법 |
|---|---|---|---|
| BedWars1058 23.3 + AntiDrop·Compass·GenSplit·PopUpTowers·Quests·Sponge·MapSelector·Ratio·TeamSelector | BW1058 25.2 포크 + 애드온 | `bedwars` | **포크 이식 후 대폭 정리**(§5.1). 7.6만 줄이라 재작성보다 이식이 안전 |
| SkyWarsReloaded 5.6.29 (+Extension) | RealSkywars 1.1 포크 | `skywars` | 원본 설정·동작 기준 **신규 작성**(§5.2) |
| TheBridge 1.1.4-dev6 | Plugily 2.1.9 + 오버레이 | `bridge` | 원본 설정 기준 신규 작성 |
| BuildBattle 4.5.2-dev29 | Plugily 5.1.5 + 오버레이 | `buildbattle` | 원본 설정 기준 신규 작성 |
| ajTNTRun 1.3.3 | JAR + 오버레이 | `tntrun` | 신규 작성 |
| ajParkour 2.12.10 · HubParkour 2.7.5 | JAR | `parkour` | 신규 작성(코스형 + 무한형) |
| McDuels 2.3.0(유출본) | 격리, MeteusFolia가 대체 | `pvp` | 사용 안 함. 빠진 모드(봇 듀얼·KOTH·스플리프 등)는 목록만 만들어 확인 요청 |
| DeluxeHub 3.5.5 | 3.8.2 JAR | `lobby` | 핫바·런치패드·더블점프·숨기기·월드 보호·입장 연출·욕설 필터 |
| DeluxeMenus(30개) · ChestCommands | JAR | core Dialog | 메뉴 **내용**만 `content/menus`로 변환 |
| Citizens + CommandNPC | JAR | core NPC(Mannequin + Interaction) | 59기 변환 |
| HolographicDisplays(+Ext) → DecentHolograms | JAR | core 홀로그램(TextDisplay) | 20개 변환, 개인별 줄은 패킷 전용 |
| TAB · AnimatedScoreboard · ajLeaderboards · RocketPlaceholders · PlaceholderAPI | JAR/클린룸 | core 표시·리더보드(PostgreSQL top-N 60초 캐시)·텍스트 템플릿 | PAPI 제거 |
| EssentialsX(+Chat,+Spawn) · LuckPerms(+GUI) · Vault · MyCommand · AdminGUI · GWarp · KeepTheWeather | 포크/JAR | core/proxy | 스폰·워프·채팅 형식·권한·지갑·관리자 Dialog·게임룰 |
| GadgetsMenu | 미작동 | core 치장 | PvP 치장 타입으로 흡수 |
| SkinsRestorer · ViaRewind · ProtocolLib · AttributeHider | 포크/엔진 | **제거** | 정품 전용 / 1.20.4+ / 툴팁은 `tooltip_display` 아이템 컴포넌트 |
| ViaVersion · ViaBackwards | 백엔드마다 외부 JAR | **백엔드 내장**(공식 소스 고정 빌드) | Grim이 백엔드 Via만 지원 |
| WorldEdit 6.1.9 | 7.4.5 전 역할 | **build 역할에만** | |
| SlimeWorldManager 2.2.1 | ASP 내장 | 서버 + core ArenaService | |
| Vulcan | 없음 | **Grim 내장** | |
| PlayerPoints·UltraDeliveryMan·CS-API·Updater·Watchdog·PluginMetrics·bStats·HolographicExtension | 격리됨(UltraDeliveryMan은 원본에도 JAR 없음) | 제거 | 미사용 |
| (우리) MeteusFolia / MeteusNetwork / MeteusProxy | 구버전 외부 JAR, 22개 클래스 이중 관리 | pvp + core + proxy | 단일 소스 |

## 4. UI·연출 개편 (스크린샷·영상 방식)

스크린샷 번호 = `screenshots.zip` 파일 순서(1 = 21.57.51 … 23 = 22.30.33). 영상 = 킷 편집기 녹화(4분 9초).

### 4.1 Dialog 프레임워크 (core)

확인한 1.21.11 API: `io.papermc.paper.dialog.Dialog`, `DialogBase.builder(title)`, `DialogType.multiAction(buttons).columns(n)`·`notice`·`confirmation`, `DialogInput.text/bool/singleOption/numberRange`, `DialogAction.customClick(callback, ClickCallback.Options)`, `PlayerCustomClickEvent`. 텍스트 속 머리·아이콘은 Adventure 4.26.1 `ObjectComponent`(`PlayerHeadObjectContents`, `SpriteObjectContents`).

| 화면 | 내용 | 출처 |
|---|---|---|
| 게임 선택 | 게임 카드(실시간 인원) → 게임 로비 이동 / 모드(솔로·듀오·트리오·스쿼드·1v1) 대기열, 맵 선택(검색·페이지) | serverselector + 모드/맵 메뉴 30개 |
| PvP 대기열 | "키트를 클릭하여 해당 대기열에 참가하세요!", 키트별 인원·내 대기열 ✓, 기술/바닐라/기타/인기 키트 탭, 닫기 | 스크린샷 1·5·10 |
| 파티 | 없을 때: 비밀번호(선택) + 만들기/참가/초대 응답. 있을 때: 멤버(머리)·초대·추방·공개 전환·해산 | 스크린샷 2·6 |
| 리더보드 | 상위 10명(순위·머리·이름·티어·점수) + 내 순위, 검색, ◀ 검색 ▶, 게임/모드 탭, 지우기 | 스크린샷 3·4·7 |
| 설정 | 상태, 개인정보(귓말·친구·파티 허용), 대화(필터·멘션), 이름표(티어 표시), 게임플레이(숨기기·파티클·사운드·스코어보드). 지역은 단일 호스트라 제외 | 스크린샷 8 |
| 기타 | 프로필/전적, 친구, 길드, 상점(코인·랭크), 퀘스트, 신고, 관리자, SkyWars 투표, BedWars 팀·맵 선택 | DeluxeMenus·AdminGUI·SWR·TeamSelector |

- **클라이언트별 표시**: 1.21.9+ 전부(머리·스프라이트·Mannequin) / 1.21.6~1.21.8 Dialog 그대로, 텍스트 속 머리는 글자로 대체 / 1.20.4~1.21.5 ViaBackwards가 Dialog를 상자 화면으로, 텍스트 입력은 모루로 대체(`ChestDialogViewProvider`, 공통 코드라 백엔드에서 동작).
- Dialog는 열린 채 갱신이 안 되므로 "실시간" 인원은 텍스트 입력이 없는 화면에서만 다시 열어 갱신.
- **상자 GUI 기본 거부 규칙**: 위쪽 인벤토리의 모든 클릭 유형(시프트·숫자키·F 손 바꾸기·Q·더블클릭 모으기·드래그)을 기본 취소하고 화면마다 허용할 동작만 명시, 닫기 전에 커서 비움 → 킷 편집기 아이템 유출(`pvp/shared-game/.../listener/GuiListener.java:19-31`)을 모든 화면에서 한 번에 해결.

### 4.2 바닐라 킷 편집기 (영상 그대로)

- 진입: PvP 로비 핫바 "킷 편집"(작업대, 스크린샷 9·11의 핫바) / 대기열 Dialog의 "바닐라 키트" → "새 키트" / `/kitedit`.
- **Kit Editor (이름 없는 키트 #N)** 54칸: 1~4행 팔레트(방어구·무기·도구·투사체·기타, 최대 인챈트 기본값), 오른쪽 열 카테고리 탭(블록·전투·유틸·포션), 맨 아래 행 장비(투구·흉갑·레깅스·부츠·왼손) + 초기화/뒤로(배리어). 아래 **"보관함" = 플레이어 인벤토리가 키트 자체**. 팔레트 툴팁 "인벤토리로 옮겨서 편집".
- 인벤토리 아이템 클릭 → **Item Editor**: 유리 테두리 안 아이템 + 인챈트 / 재질·종류 변경 / 트림(방어구) / 셜커 내용(중첩 편집기) / 방패 배너(VIP 잠금) / 수량, Shift+클릭 이름 변경(Dialog 텍스트 입력), 뒤로.
- **인챈트** 화면: 적용 가능한 것만, 아이콘별 "레벨 x/최대 · 클릭해서 순환", 상호 배타 제외.
- 허용 아이템은 크리에이티브 카테고리 화이트리스트, 저장은 `ItemStack.serializeItemsAsBytes` → `custom_kit`, 계정당 개수 제한(일반/VIP), 저장·사용 시점에 서버가 재검증.
- 사용처: 바닐라 키트 대기열, 친구 듀얼(`/duel 닉 키트`), 파티 대결. 기존 11개 고정 킷 레이아웃 편집("편집할 키트 선택", 스크린샷 9)도 같은 프레임워크로 재작성(왼손 편집 포함).

### 4.3 연출 라이브러리 (core)

| 연출 | 구현 |
|---|---|
| 시작 카운트다운 | 아레나 공중에 파티클로 그린 숫자 3·2·1 + 사운드 (스크린샷 14·15) |
| 승리/무승부 | 타이틀 "🏆 승리 🏆"/"⚔ 무승부 ⚔"(바닐라 스프라이트), 부제 "점수: 3 - 0", 축하 파티클, 무승부 "라운드를 다시 시작합니다..." (스크린샷 12·17·18·21·23) |
| 토스트 | 업적·도전·티어 상승·치장 해금 → 임시 발전과제 패킷 표시 후 회수(바닐라 발전과제 시스템은 끔) (스크린샷 19·21·22) |
| 액션바·보스바 | 대기열 "대기 중: ⚔ Sword (2명) 8s", 라운드 점수 "[머리] 2 - 1 [머리]", 진행 바 "TIER TEST ELIGIBLE" (스크린샷 16·20·22) |
| 탭리스트 | 헤더/푸터(접속자·서버 상태), 랭크 접두사+이름+핑, 운영진·상위 플레이어 열(저장된 스킨으로 머리) (스크린샷 13) |
| 이름표 | 티어/랭크 접두사 + 이름 + 게임 중 체력 "6 ❤" (스크린샷 19) |
| 채팅 | 킬 메시지(킷 아이콘 + 남은 체력 "16/20 ♥"), 경기 방송 [참여]/[관전], 도전 결과 (스크린샷 11·12·21) |

- 리소스팩 없이 바닐라 스프라이트·머리만 사용. 국기·트로피 같은 커스텀 아이콘은 출시 후 선택.
- 스킨은 접속 때마다 서명된 textures를 저장 → Mannequin·탭 머리는 Mojang API를 호출하지 않음.

## 5. 게임·서버 모듈 상세

### 5.1 bedwars (포크 이식 + 정리)
- 기반: 상류 25.2 + `agc-plugins/bedwars1058`의 수정 + 설치본 25.9에서 디컴파일한 1.21.11 브리지(`recovered-sources-1.21.11`). 첫 작업으로 디컴파일 25.9와 25.2를 비교해 **버그 수정만** 남긴다.
- **삭제**: `versionsupport_*` 12개(본체의 `nms.*` 호출 58개 파일·약 50종 — `sendTitle`·`spigotHidePlayer`·`addCustomData`·`createItemStack`·`isSword` 등 — 을 Adventure 타이틀·PDC·`hidePlayer`·태그 판정 등 1.21.11 직접 코드로), `resetadapter_aswm/slime`·`compat_asp_compile_stub`, `lobbysocket`, `support/{citizens,papi,vault,party,preloadedparty,vipfeatures}`, `money/internal`, `metrics`, `database`(SQLite/MySQL), `commands/party`, `listeners/arenaselector`, 표지판, 언어 13종.
- **얇은 어댑터**: 경제 → core 지갑, 통계 → core(`mode=bedwars_*`), 파티 → 프록시(팀은 Reserve로 미리 배정), 사이드바 → core(PvP 스타일), 맵 복구 → `resetadapter_slimepaper`를 core ArenaService에 연결.
- **애드온 흡수**: GenSplit·Sponge(기존 `agc-addons` 재작성본), PopUpTowers(BedWars 내장 팝업타워), AntiDrop·Compass·TeamSelector(본체 패키지, 팀 선택은 Dialog), Quests(목표·보상 그대로 core 퀘스트로), Ratio(삭제 — core 통계가 K/D·최종 K/D 제공), MapSelector(삭제 — 대기열 Dialog의 맵 선택).
- **수치 그대로**: 원본 zip의 `plugins/BedWars1058/{config,shop,upgrades2,generators,sounds,levels,rewards}.yml`·아레나 33개와 대조하는 **골든 테스트**(재질명 변경 목록 외 차이 0). BedWars 레벨(levels.yml)은 유지하고 ELO 티어를 추가. 할로윈 모드는 원본 설정값을 따름.
- 한국어: 현재 `messages_en.yml`에 이미 번역된 한국어 1,885줄을 `content/lang/ko`로 추출, 나머지 번역.
- 맵 목록은 아레나 레지스트리에서 자동 생성 → 선택기 112개 중 아레나 없는 96개·선택기 없는 아레나 22개 불일치 소멸. 맵 추가 아레나화는 build 서버의 관리자 설정 Dialog(팀 스폰·침대·생성기·상점·업그레이드)로 하는 콘텐츠 작업.

### 5.2 skywars (원본 SkyWarsReloaded 기능·수치)
원본 `plugins/Skywars/*` 기준.
- 맵 8개(mushroom·pirate·sandgreek·stoneheng + 각 2v2), `mapsData`의 최소 인원·대기/관전 스폰.
- 개인 유리 케이지(선택한 유리색), 팀은 팀색 양털 케이지.
- **투표**(무작위 선택지 포함, VIP 잠금은 배리어 표시) → Dialog: 상자(basic/normal/OP, 중앙 상자 변형 포함) · 체력(5/10/15/20) · 시간(새벽/정오/황혼/자정) · 날씨(맑음/비/폭풍/눈) · 모디파이어(신속 2/점프 2/힘 1/없음) · 킷(Armorer·Enchanter·Troll 중 하나가 전원에게).
- 규칙: 대기 15초, PvP 타이머 10초, y −10 아래 즉사, 눈덩이·달걀 피해 1, 상자 최대 26개(큰 상자 53), 이름 아래 체력, 승리 폭죽·타이틀, 경기 후 15초, 사망 후 관전, 팀·관전 채팅 분리, 게임 중 msg/r/leave만.
- 보상: 승리 코인 5·XP 5, 킬 코인 1·XP 1, VIP 배수 ×2/3/4/5/10 → 랭크 VIP/MVP/DIAMOND/ELITE/MASTER에 대응.
- 치장(core 타입): 유리색, 킬·승리 사운드, 파티클·투사체 궤적, 도발(쿨다운 10초).
- 맵 이벤트: 원본에서 켜져 있던 DisableRegen·ShrinkingBorder(pirate)만 구현.

### 5.3 bridge (원본 TheBridge 1.1.4-dev6)
점수 모드, 골 5점 선승, `resetblocks 10`, 만원 15초·대기 60초·경기 500초, 낙하 피해·배고픔 없음, 팀색 테라코타, 보스바, 레벨 조건이 있는 킷 10종(Archer 2, Healer 6, MediumTank 12, Terminator 20, Hardcore 100 등), 팀 인원 1v1/2v2/4v4 강제(현재 "인원 선택 무시" 버그 해소).

### 5.4 buildbattle (원본 BuildBattle 4.5.2-dev29)
클래식(솔로)·팀·Guess-The-Build, 모드별 테마 + 기념일 테마, 테마 투표 → 건설 → 플롯별 평가(원본 투표 아이템 `voteItems.yml`), 기본 바닥 원목, 플롯 옵션(바닥 변경 NPC·시간·날씨·바이옴·파티클 최대 25·머리/특수 아이템·몹 20), 신고, 종료 폭죽, 남은 시간 알림, 보상. 한 클론 월드에 플롯 여러 개.

### 5.5 tntrun (원본 ajTNTRun 1.3.3)
최소 2명, 로비 30초·발판 10초·종료 10초, 블록 낙하 지연 10틱, 공중 탈락 10초, 여러 층, 더블점프 아이템, PvP 차단, 시작 사운드, 최후 1인. 리셋은 클론 폐기로 대체.

### 5.6 parkour
- 코스형(HubParkour, 로비): 시작·체크포인트·완주, 액션바 타이머, 최고 기록, 리셋·체크포인트·나가기 아이템, 보상.
- 무한형(ajParkour): 영역·블록 팔레트·점프 표(`jumps.yml`·`blocks.yml`·`positions.yml`), 점수 보상, 리더보드.

### 5.7 pvp
- 22개 중복 클래스를 `pvp/folia-plugin` 쪽 기준으로 합치고 `pvp/paper-server/src/main/java/org/qoneq` 쪽의 쓸 만한 수정만 반영. 공통 시스템은 core/proxy로 빠지고 남는 것: FFA·듀얼·랭크/일반 대기열·파티 대결·토너먼트·11개 킷과 레이아웃·경기 결과 + 바닐라 킷 편집기·연출.
- Folia 전제 정리: 스케줄러 파사드만 남기고 `FoliaWorldLoader`·`WorldChunkStatusFixer`·`LevelDatHelper` 삭제, `folia-supported` 제거.
- 듀얼·스모 아레나는 오프라인에서 slime 템플릿으로 생성해 클론 사용, FFA 블록 롤백도 클론 위에서.
- PvP 허브는 현 PvP 자체 로비. 원본 McDuels용 `pvplobby`(NPC 7·홀로그램 2)·`Highset`(NPC 2)는 보관. `settings` 명령 누락·연동 브리지 미등록은 구조상 소멸.

### 5.8 lobby
- 입장: lobby2 스폰, 회복·인벤토리 초기화, 타이틀·사운드·첫 입장 폭죽, 랭크 접두사 입·퇴장 메시지(DeluxeHub 설정 그대로).
- 핫바(원본 배치 유지): 메뉴(책 0번) · 게임 선택(네더의 별 4번) · 플레이어 숨기기(8번, 쿨다운 3초). 로비 선택(인원 표시)은 메뉴 안에.
- 런치패드(석영 위 가벼운 압력판, 4.0/2.0), 더블점프(1.0/0.9, 쿨다운 3초), 공허 방지, 월드 보호 전 항목, 욕설 필터, 명령 차단.
- 다중 인스턴스: `lobby2`(바닐라 폴더 6MB)를 1회 slime 템플릿으로 변환해 모든 인스턴스가 읽기 전용 공유. 프록시가 한 로비를 소프트 상한 120까지 채운 뒤 다음으로, `/lobby`는 자리가 있으면 직전 로비로.
- NPC·홀로그램 변환 분포: lobby2 12/7, bwlobby 7/4, swlobby7 4/3, tblobby 5/2, tntlobby1 3/1, nice 4/1, buildbattle 플롯 바닥 NPC 12, 기타 3 — 게임 로비 소속은 그 게임 서버 content로.

### 5.9 core ArenaService (ASP slime)
- 템플릿 259개(압축 합계 36MB → 전부 메모리 캐시 가능)를 `AdvancedSlimePaperAPI.readWorld(loader, name, readOnly=true, props)`로 1회 등록.
- `lease(mode, map)`: `SlimeWorld.clone(고유이름)` → 메인 스레드 `loadWorld(clone, false)` → 게임룰 적용 → 게임에 전달. `release`: 플레이어 이동 후 `unloadWorld(w, false)`. 저장 없음. 활성 맵마다 데운 클론 1개.
- 모든 맵·`lobby2`·PvP 월드를 **오프라인에서 1.21.11 데이터 버전으로 1회 업그레이드** → 런타임 DataFixer 0.
- 1.8 시절 콘텐츠(재질명 등)는 `tools/content-import`의 명시적 매핑표로 변환 + 검사기.

## 6. 성능 최적화 (측정 테스트 없이 설계로 확보)

| 항목 | 내용 |
|---|---|
| 플러그인 제거 | 역할당 12~26개 → 우리 모듈 + Via·Grim. 핫 이벤트(이동·상호작용·채팅·인벤토리) 중복 리스너, PAPI 문자열 파싱, 플러그인별 스케줄러·DB 풀, ViaRewind, 역할별 LuckPerms H2 제거 |
| 서비스 | Redis 제거 → 프로세스 1개 감소, 상태 저장은 PostgreSQL 하나. DB 풀 작게(백엔드 4, 프록시 8), 모든 DB 접근 메인 스레드 밖 |
| 월드 규칙 | 낮밤·날씨 순환 끔, `randomTickSpeed 0`(빌드배틀 등 필요한 곳만 예외), 몹 스폰 끔, `spawnChunkRadius 0`, 위치 표시줄(locator bar) 끔 |
| 바닐라 기능 | 발전과제 판정·통계 집계·플레이어 파일 저장 끔(토스트는 우리 패킷, 영속 데이터는 PostgreSQL) |
| 네트워크 | 백엔드 압축 끔(루프백), Velocity가 1회 압축 |
| 표시 | 바뀔 때만 전송: 사이드바 최대 4Hz(줄이 바뀔 때만), 탭 푸터 1Hz, 이름표는 팀·티어 변경 때만. 틱마다 플레이스홀더 파싱 없음 |
| 엔티티 | NPC = Mannequin(AI 없음), 홀로그램 = TextDisplay, 클릭 = Interaction, 펫 = 디스플레이 엔티티 |
| 아레나 | 워커 1개에 아레나 여러 개, 메모리 템플릿 + 경기별 클론, 끝나면 즉시 언로드 |
| 로비 | 다중 인스턴스 + 상한으로 플레이어 간 추적 비용 억제 |
| JVM | Java 25 G1, `Xms=Xmx`, `AlwaysPreTouch`, `-XX:+UseCompactObjectHeaders`, JVM별 `ActiveProcessorCount`. 힙은 플러그인 제거 후 크기로 재산정 |

엔진(agc-asp) 패치 정리:

| 대상 | 결정 |
|---|---|
| slime 직렬화·`AgcNbtOutputStream`·`SkeletonCloning`·`AgcSectionInterner`·slime 청크 클래스, ASP 저장 큐·원자적 파일 쓰기 수정 | **유지**(클론이 핫 경로) |
| `ChunkGeneratorStructureState`·`ConcentricRingsStructurePlacement`(지연 요새 링) | **유지**(아레나 월드 생성마다 링 탐색 방지) |
| 레벨별 파티클·방송 수신자(`ServerLevel`·`PlayerList`), `NearbyPlayers`, 소수 인원 `ChunkMap` 스캔 | **검토 후 유지** — 결과 동일·루프만 작게, 패치마다 단위 테스트 |
| `AgcChunkPacketCache` + 공유 `LevelChunk` 패킷 | **플래그 뒤에 유지** — 블록 변경 후 두 번째 클라이언트가 보는지 무효화 테스트 필수 |
| `PacketEncoder` 배칭·`Connection` 아웃박스·`EventLoopGroupHolder` | **제거**(프로토콜 단계 전환 시 순서 버그 위험, 루프백이라 이득 없음) |
| 웨이포인트 패치, 랜덤 틱 섹션 카운터, `NaturalSpawner`, `Shapes` 인터닝, `ServerChunkCache` 64칸 캐시 | **제거**(게임룰로 이미 0이거나 이득 불명) |
| `AgcRuntimeCore`·`StabilityJournal`·`ProcessPriority`·`TickProfiler`·`TimingWheel`·`DataFixerCache`·`TooltipHiding` | **제거**(진단은 spark, DataFixer는 오프라인 업그레이드, 툴팁은 `tooltip_display` 컴포넌트) |
| 작은 패치(`AttributeMap`·`ItemStack`·`BlockEntity`·`CraftPlayer`·`BukkitBrigForwardingMap` 등) | 하나씩 검토 — 실제 버그 수정만 테스트와 함께 유지 |
| smoke/probe 하위 프로젝트, mongo/mysql/redis/api 로더, 런타임 asp-plugin | **제거**(importer는 도구로 유지) |

이동 물리를 건드리는 엔진 패치는 하지 않는다(Grim 예측 보존). 넉백은 `setVelocity`로만.

## 7. 정리 (꼬인 것 풀기)

- **보존 먼저**: agc-asp의 커밋 안 된 AGC 변경 78건, `pvp` 저장소를 git bundle + tar로 보관. 루트 `.git`(Paper 저장소, 삭제 파일 4,923개)은 재사용하지 않고 보관.
- **보관 후 삭제(백업 확인 + 사용자 승인)**: `pvp/paper-server`·`paper-api`·`paper-generator`·`test-plugin`·`benchmarks`·`kbsync`(87MB zip), `velocity-agc`, RNCP, `artifacts/` 43GB(원본 zip과 BedWars 25.9 JAR만 diff용으로 남김), 역할 폴더 `lobby/ bedwars/ skywars/ arcade/`(인스턴스당 0.66~1.4GB), 인스턴스별 모듈 캐시.
- **문서·스크립트**: scripts 131개·ops 보고서 ~100개·AGC-STATUS → `tools/` 4개 + `docs/`. 부하·벤치 스크립트는 옮기지 않음.
- **런처**: `tools/run.ps1 start|stop|status`가 PostgreSQL → Velocity → 인스턴스 순으로 `deploy/network.json` 기준 기동. 인스턴스 폴더는 **매 시작 시 역할 템플릿 + content로 생성**(설정이 "처음 한 번만 복사되고 갱신 안 되던" 문제 소멸). 프로젝트 경로의 한글(`코딩`) 때문에 Java 25 ZipFileSystem이 실패할 수 있어(`pvp/server/launch-server.ps1:126-155`의 기존 우회) **런타임은 ASCII 경로**(예: `%USERPROFILE%\meteus-runtime\instances`). 비밀값은 `deploy/secrets/`(gitignore).
- **`minigame/`**: `tools/content-import`의 입력으로만 쓰고 보관.

## 8. 버그 수정 — 결함 대장 (`docs/DEFECTS.md`: ID·심각도·영역·증상·원인·수정 커밋·회귀 시나리오)

심각도: P0 = 크래시·데이터 손실·아이템 복제/익스플로잇·보안, P1 = 규칙·흐름 깨짐, P2 = 문구·UX. 처리: **수정** / **소멸**(대체로 없어짐 — 시나리오로 확인) / **콘텐츠**.

| ID | 등급 | 결함 (근거) | 처리 |
|---|---|---|---|
| D01 | P0 | 비정품 + 로그인 없음 → 운영자 사칭 (`velocity/velocity.toml`) | 수정: online-mode, 백엔드 127.0.0.1 |
| D02 | P0 | 실행 서버에 안티치트 없음 | 수정: Grim |
| D03 | P0 | `start-all.bat` 끝까지 못 뜸(낡은 JAR 해시 강제, 프록시 Redis 설정 미전달 `DynamicWorkerManager.java:42-47`) | 소멸 |
| D04 | P0 | 킷 편집기 아이템 유출(시프트·숫자키·Q·더블클릭), 왼손 편집 불가 (`GuiListener.java:19-31`) | 수정: §4.1 기본 거부 규칙 |
| D05 | P0 | 스카이워즈 NPC/메뉴 `sw join` → 없는 명령 (`swsolo.yml:22`, `LobbyCommandRoutes.java:72-78`) | 소멸 |
| D06 | P0 | 게임 워커 선택기 `[console] swm goto …`는 로비에서만 동작 (`serverselector.yml:89,127,146`) | 소멸 |
| D07 | P1 | PvP↔네트워크 브리지 미등록(`load: STARTUP`) → `/duel`이 원문 출력 | 소멸 |
| D08 | P1 | `pvp.meteus.xgs.kr` 강제 호스트 무시 (`MeteusProxyPlugin.java:122-125`) | 수정: `chooseInitialServer` 단일화 + 호스트별 테스트 |
| D09 | P0 | `/server` 전원 사용 → 예약·드레인 우회 | 수정: `velocity.command.server` 운영진만 |
| D10 | P1 | 프록시 별칭이 백엔드 `/lobby` 가림 (`74-80`), BungeeCord Connect 처리 사장 (`221-229`, `285-304`), `isSameBackend` 불일치 (`630-632`) | 소멸: 명령 소유표 + 타입 있는 TransferRequest + 인스턴스 ID 비교 |
| D11 | P1 | GadgetsMenu 미작동·스팸, 치장 NPC·홀로그램 죽음 | 소멸 |
| D12 | P1 | 빌드배틀 바닥 NPC 이름 불일치 → 무반응 | 소멸 |
| D13 | P1 | `tbm3v3` 미등록, 브릿지 "뒤로 가기"가 BedWars Squads 메뉴 엶 | 소멸 |
| D14 | P1 | NPC #80 `warp othergames` 없는 워프 | 콘텐츠 |
| D15 | P1 | 스카이워즈 맵 메뉴에 없는 맵(Aegis·Jagged), 실제 맵 일부 누락 | 소멸: 맵 목록 자동 생성 |
| D16 | P1 | 브릿지 팀 인원 선택 무시 | 소멸 |
| D17 | P1 | BedWars 선택기 96개 아레나 없음 / 아레나 22개 선택기 없음 | 소멸 + 콘텐츠 |
| D18 | P1 | DB 순간 장애로 BedWars+애드온 8개 비활성화 | 수정: 스풀·재시도 |
| D19 | P1 | 리조인 성공 후에도 "명령어를 찾을 수 없음" | 수정: 새 리조인에서 재현 확인 |
| D20 | P2 | 파킹한 홀로그램 계속 로드(부팅마다 오류 13건), 플러그인 설정 1회 복사 후 미갱신 (`launch-worker.ps1:1046`) | 소멸 |
| D21 | P2 | `settings` 명령 누락, 레거시 Material 모드 유발(api-version 없음) | 소멸 |
| D22 | P2 | 맵 이름 대소문자(`yue_1`/`Yue_1`), 4v4v4v4 맵의 레거시 블록 엔티티 | 콘텐츠 |
| D23 | P2 | 영어 문구(BuildBattle·Bridge·Essentials·"DEFAULT" 랭크), `examplemc`, 잘못된 도움말(`/bw join Quads`), `/menu1` 죽은 항목, BedWars 언어팩 모지바케 | 콘텐츠: 한국어 번들 |
| D24 | P2 | 로그 소음(SLF4J STDERR·Quests DEBUG·외부 접속 시도), 2023년 TAB errors.log | 소멸 |
| D25 | P2 | 테이블 정의 이중(`player_stats`·`friends`), 죽은 코드(전송 토큰·플랫폼 API 580줄), 문서·설정 불일치(포트 25566 중복) | 소멸 |
| D26 | P2 | ViaRewind 잔존(1.20.4+ 결정 미집행) | 수정 |
| D27 | 확인 | 원본 명령 중 주인 없는 것: `battle`·`duelbot`(McDuels), `swmap`·`swkit`, `hd` | 매핑표 → 필요 기능만 새 명령 |

- **콘텐츠 검사기(자동)**: 모든 메뉴·NPC·버튼 동작이 실제 대기열·아레나·맵·NPC·화면을 가리키는지, 모든 맵이 어떤 메뉴에서든 도달 가능한지 → D05·D06·D12~D17·D22 같은 부류를 영구 차단.
- **새 코드 점검 목록**: 메인 스레드 DB 호출, 비동기 작업의 Bukkit 접근, 퇴장 시 안 지워지는 플레이어 맵, 코인 읽고-쓰기 경합, 동시 ELO 갱신, 월드 언로드 누수.
- "모든 버그"의 기준 = 대장의 P0/P1 0건 + §10 시나리오 전부 통과(연속 2회).

## 9. 단계별 실행 순서

변경을 몰아서 하고 **단계 끝에 한 번** 검증(컴파일·단위 테스트·역할 부팅·해당 시나리오). 단계마다 커밋 + `docs/STATUS.md` 몇 줄.

| 단계 | 산출물 | 완료 조건 |
|---|---|---|
| **P0 재정비** | 백업(맵·설정·DB 덤프, 체크섬), agc-asp 변경 78건·pvp 저장소 번들, 새 저장소 `meteus/`, 결함 대장 시작, 콘텐츠 목록(메뉴·NPC·홀로그램·아레나·킷), `artifacts` 정리 목록, 실유저 데이터 흔적 확인 | 저장소 깨끗, 목록을 사용자가 확인 |
| **P1 서버 기반** | **먼저 기능 실험 6개**(성능 측정 아님): ① 모듈 로더로 "hello" 모듈 기동 ② Dialog + `custom_click_action` 왕복(봇) ③ 1.21.4 봇에서 상자 대체 화면 ④ 클론→로드→언로드 반복 후 월드 수 원상복구 ⑤ 정품 모드 Mannequin 스킨 ⑥ Grim + 백엔드 Via 공존. 그다음 엔진 패치 정리(§6), `MeteusModuleSource` + 역할 카탈로그, `kr.meteus.engine.*` 훅 API, dev bundle, 맵 오프라인 업그레이드, Via·Grim 고정 버전 내장(알림 모드) | 모든 역할이 빈 모듈 + Via/Grim으로 부팅 오류 0, ASP 클론·유지 패치 단위 테스트 통과 |
| **P2 기반 코드** | 22개 중복 클래스 병합, common·core·proxy 분리, 스키마 v1, 제어 링크, 랭크·권한, UI 프레임워크(Dialog + 기본 거부 상자 GUI), 표시(사이드바·탭·이름표·액션바·타이틀·토스트), 한국어 번들, `build.ps1`·`run.ps1`·`test.ps1` | 시나리오 S01~S07, S16, S17, S20 |
| **P3 로비 + PvP** | 로비(다중 인스턴스·NPC·홀로그램·메뉴→Dialog·치장 통합·파쿠르 코스), PvP(Folia 정리·바닐라 킷 편집기·듀얼/FFA/파티 대결을 클론 위에서·연출), 리더보드 | S08, S09, S14, S21, D04·D07·D21 종료 |
| **P4 BedWars**(최대) | 이식·정리, 애드온 흡수, 한국어 번들, 골든 테스트 | S10, 골든 테스트 차이 0 |
| **P5 SkyWars + Arcade** | skywars(원본 기준), bridge, buildbattle, tntrun, 무한 파쿠르 | S11~S15 |
| **P6 클라이언트·안티치트·콘텐츠** | Grim 튜닝 + `GrimBridge` 면제 구간(런치패드·더블점프·케이지 해제·리스폰 텔레포트·화염구/TNT 점프·스펀지·팝업타워), 클라이언트별 표시 대체, 연출 다듬기, 아레나 추가(맵 선택은 사용자 결정), 번역 마무리, GadgetsMenu 카테고리 흡수(모자·움직이는 모자·파티클·슈트·배너·망토 먼저, 무거운 타입은 사용자 결정) | S18 + 실제 정품 클라이언트로 하는 Grim 수동 체크리스트(런치패드·화염구/TNT 점프·넉백·스펀지·팝업타워·케이지·TNT런) |
| **P7 출시** | 결함 대장 전부 닫기, 문서, 런처 다듬기, 깨끗한 환경에서 처음부터 빌드 재현, 옛 트리 보관/삭제(승인 후) | P0/P1 결함 0, 전체 시나리오 **연속 2회** 통과, `run.ps1 start` 한 번으로 전체 기동, 사용자와 화면 체크리스트 확인 |

## 10. 검증 (성능·부하 테스트 없음)

- **단위 테스트(JUnit 5)**: 규칙·계산은 Bukkit 없는 순수 로직으로(ELO·매칭·상점/업그레이드/생성기·투표 집계·루트 테이블·킷 검증·인챈트 규칙·직렬화·권한 해석).
- **역할 부팅 검사**: 역할별 ERROR·우리 코드 예외 0, 기대 명령 등록(기존 `tests/run-role-boot-gate.py` 축소 재사용).
- **봇 시나리오**: 기존 하네스(`tests/run-network-integration.py`, `tests/fixtures/network-integration-bots.js`; minecraft-protocol 1.21.11의 `show_dialog`/`custom_click_action` 지원 확인함). 정품 전용 운영 프록시와 별개로 **루프백 전용 오프라인 테스트 프록시**(외부 노출 금지, 테스트 전용 Grim 면제).

| # | 시나리오 |
|---|---|
| S01 | 접속 → 로비(핫바·사이드바·탭 랭크 접두사·핑·이름표) |
| S02 | 강제 호스트별 라우팅(pvp.meteus.xgs.kr 포함) |
| S03 | 모든 역할에서 `/lobby` 동작, 일반 유저 `/server` 거부 |
| S04 | 파티: 1.21.11 Dialog / 1.20.4 상자 대체로 생성(비밀번호)·초대·수락 → 파티 동반 대기열 → 같은 아레나 |
| S05 | 친구 요청·접속 알림·차단 |
| S06 | 서버 넘는 귓말, 뮤트 적용 |
| S07 | 로그인 시 밴 |
| S08 | 1v1 듀얼: 카운트다운·승리 연출·토스트 패킷, ELO는 결과를 재전송해도 정확히 1회 반영 |
| S09 | 킷 편집기: 모든 클릭 유형, 커서에 아이템 든 채 닫기, 왼손, 저장 왕복 → 유출 0 |
| S10 | BedWars: 침대 파괴·최종 킬·승리·리조인·클론 폐기 |
| S11 | SkyWars: 투표 6종·케이지 해제·즉사·보상 |
| S12 | Bridge: 득점·팀 인원 |
| S13 | BuildBattle: 테마 → 건설 → 평가 전체 |
| S14 | 로비: 런치패드·더블점프·숨기기·NPC 클릭·파쿠르 코스 기록 |
| S15 | TNT런 탈락 순서, 무한 파쿠르 점수 |
| S16 | 콘텐츠 검사기(죽은 버튼·도달 불가 맵 0) |
| S17 | 모든 역할 부팅 오류 0 + 명령 트리 중복 0 |
| S18 | 버전 매트릭스: 1.20.4·1.21.4·1.21.5·1.21.6·1.21.8·1.21.11 |
| S19 | 경기 중 PostgreSQL 30초 정지 → 이후 결과 정상 반영(기능 회복 확인) |
| S20 | 프록시 재시작 → 백엔드 재등록 |
| S21 | 아레나 50개 연속 임대·반납 후 월드 수 원상복구(누수 확인, 시간 측정 없음) |

- **화면 체크리스트**: Dialog·킷 편집기·연출·탭·이름표는 봇으로 패킷까지만 확인되므로, 스크린샷 기준 목록을 사용자와 1회 확인.
- **하지 않는 것**: 부하·성능·벤치마크·JFR 측정 일체.

## 11. 위험과 대응

| 위험 | 대응 |
|---|---|
| Grim 오탐(런치패드·화염구/TNT·스펀지·팝업타워·케이지) | 이동 물리 엔진 패치 금지, 넉백은 `setVelocity`만, 면제 구간, 출시 초기엔 셋백만, 정품 클라이언트 재현 |
| 구버전 클라이언트 Dialog | 클라이언트별 표시 대체, S18 매트릭스, 버튼 수를 상자 한 장 이내로 |
| BedWars 이식 규모(본체 5.1만 + 1만 줄) | 정해진 순서로 삭제하며 매 단계 컴파일, 게임플레이 리팩터 금지, 골든 테스트, 어댑터는 접점에만 |
| Mannequin 스킨 | 접속 때 저장한 textures만 사용, 없으면 기본 스킨 |
| slime 클론 | 오프라인 데이터 업그레이드, 로드는 메인 스레드, S21 누수 검사, 데운 클론 1개 |
| PvP의 Folia 전제(약 25곳) | 스케줄러 파사드로 정리 |
| 채팅 서명·버전 혼재 | 백엔드 `enforce-secure-profile=false`, S18 |
| 엔진 패치 유지보수 | 최소 패치, 패치마다 이유·테스트 기록 |
| 1.8 → 1.21 콘텐츠 변환 | 명시적 매핑표, 검사기, 골든 테스트 |
| 범위 팽창 | 치장 무거운 타입·McDuels 모드·추가 아레나는 사용자 결정 후 |
| 정품 전용 vs 봇 | 루프백 테스트 프록시, UUID 버전에 의존하는 코드 금지 |
| 공유 PC CPU 잡음 | 기능 검증만 하므로 시간 기반 판정 금지 |

## 12. 진행 중 사용자 확인이 필요한 것 (그때그때 질문)

1. 운영진 명단·랭크(원본 LuckPerms H2·`ops.json`에서 추출한 목록) — P0.
2. 콘텐츠 목록·`artifacts` 정리 목록 — P0.
3. McDuels에 있던 모드(봇 듀얼·KOTH·스플리프 등) 추가 여부 — P3.
4. BedWars에서 아레나를 새로 만들 맵 — P6.
5. 치장 무거운 타입(펫·변신·가젯·이모트·미스터리박스) — P6.
6. 옛 트리·`artifacts` 43GB 삭제 실행 — P7(백업 확인 후).
7. 커스텀 아이콘용 서버 리소스팩 — 출시 후.

## 13. 실행자 작업 규칙

- 사용자 보고는 **한국어**. 완료 보고에는 실제 실행한 검증과 결과만(미실행을 통과로 쓰지 않음).
- 성능·부하·벤치마크 금지, 단계 끝에 한 번 검증. 컴파일 확인은 수시로.
- Windows 함정: Git Bash는 `/`로 시작하는 인자를 경로로 바꿈 → `MSYS_NO_PATHCONV=1`. PowerShell 5.1은 javac 경고를 오류로 바꿈 → 빌드 스크립트는 `powershell.exe -NoProfile -ExecutionPolicy Bypass -File`. 콘솔이 cp949라 Python 하위 프로세스 출력은 UTF-8 강제. 서버 실행 경로는 ASCII.
- 엔진 수정 절차: `server/aspaper-server/src/minecraft/java` 수정 → `git add` → `gradlew :aspaper-server:fixupMinecraftSourcePatches :aspaper-server:rebuildMinecraftSourcePatches` → `:aspaper-server:compileJava`.
- `Lobby And Minigames.zip`·`screenshots.zip`은 읽기 전용. 대량 삭제는 백업 확인 + 사용자 승인 후.
