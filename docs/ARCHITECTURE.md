# METEUS 아키텍처 (`ARCHITECTURE.md`)

## 1. 개요

METEUS 네트워크는 **단일 ASP(AdvancedSlimePaper) 1.21.11 서버 JAR 하나**와 **단일 공통 플랫폼(`platform/`)** 위에서 모든 역할 서버(`lobby`, `pvp`, `bedwars`, `skywars`, `arcade`, `build`)를 구동하는 통합 마인크래프트 1.21.11 네트워크다.

- **전투·메커니즘**: 전 서버 1.21.11 네이티브 전투 및 물리(1.8 흉내 없음).
- **클라이언트 호환**: `1.20.4` ~ `1.21.11`. 백엔드 서버에 `ViaVersion 5.11.0` + `ViaBackwards 5.11.0`과 `Grim v2.3.73` 안티치트를 함께 내장한다(`ViaRewind` 미사용).
- **단일 조정자 & 단일 저장소**:
  - 실시간 조정(라우팅·대기열·파티·친구·귓말·리조인·온라인 제재·신고 알림)은 **Velocity 프록시(`MeteusProxy`)** 가 전담한다.
  - 백엔드 서버는 루프백 제어 링크(`127.0.0.1:25600`, 길이 접두 JSON + 포워딩 시크릿 기반 HMAC-SHA256 인증)로 프록시와 통신한다(Redis/Valkey 미사용).
  - 영속 데이터는 **PostgreSQL(`net` 스키마)** 하나에만 저장하며, HikariCP + pgjdbc는 `MeteusCore`(백엔드)와 `MeteusProxy`(프록시)에 각각 한 번씩만 셰이드된다.

---

## 2. 런타임 토폴로지

```
Velocity :25565 (online-mode=true, modern forwarding) — MeteusProxy
   │ 제어 링크 127.0.0.1:25600 (HMAC-SHA256, 길이 접두 JSON, 연결별 송신 큐·2초 핑·10초 읽기 제한)
   │   백엔드는 인사하면 동적 등록되고 1초마다 상태(STARTING/OPEN/DRAINING/STOPPING·인원·MSPT)를 보고
   ├─ lobby-1..4    (role=lobby)    : core + lobby
   ├─ pvp-1..4      (role=pvp)      : core + pvp(PvP 플러그인 `meteus`, com.meteus) + creper
   ├─ bedwars-1..4  (role=bedwars)  : core + bedwars
   ├─ skywars-1..3  (role=skywars)  : core + skywars
   ├─ arcade-1..3   (role=arcade)   : core + bridge + buildbattle + tntrun
   ├─ bridge-1 · buildbattle-1 · tntrun-1 : 단독 예비(onDemand, 이름으로 기동)
   └─ build         (role=build)    : core + worldedit (운영진 맵 편집 전용, 일반 라우팅 제외)
PostgreSQL 127.0.0.1:5432 (스키마: net — 네트워크 공용, pvp — PvP 플러그인 전용)
```

- 운영 18대 구성·정원·힙은 `deploy/network.json`(`roleDefaults`, 소프트 정원 합계 2,760명, 총 힙 36.5G), 윈도우 호스트 설정은 `docs/WINDOWS-TUNING.md`.
- 모든 백엔드 인스턴스는 `127.0.0.1`에만 바인드하며 `network-compression-threshold=-1`(루프백 무압축, Velocity에서 1회 압축), `view-distance=10`, `simulation-distance=10`으로 실행된다.
- 공개 게임 역할(`pvp`, `bedwars`, `skywars`, `arcade`)은 `viaversion`, `viabackwards`, `grim`을 함께 로드한다. 로비는 경쟁 요소가 없어 이동 검사를 전부 면제하므로 Grim 없이 Via만 로드한다.
- 배정: 프록시가 열린(OPEN) 서버 중 소프트 정원 미만인 서버를 순서대로 채우고(이동 중 인원은 좌석 예약으로 계산), 다 차면 최대 정원까지, 그래도 없으면 안내 메시지로 거절한다. 서버가 죽거나 멈추면 그 서버 유저는 로비로 대피한다(`KickedFromServerEvent`).

---

## 3. 서버 내장 모듈 로더 (`MeteusModuleSource`)

- 서버 포크(`server/`)의 `PluginInitializerManager` 패치가 부팅 시 `MeteusModuleSource`를 호출한다.
- **`plugins/` 폴더는 반드시 비어 있어야 한다**(외부 `.jar`가 하나라도 있으면 부팅을 즉시 중단해 구버전 JAR 혼입을 원천 차단).
- 모듈 소스는 두 가지 모드를 지원한다:
  1. **번들 모드(`--bundled`)**: 서버 Paperclip JAR 내부의 `META-INF/meteus/modules.properties` 및 `META-INF/meteus/modules/<id>.jar`에서 현재 `-Dmeteus.role=<role>`에 해당하는 모듈만 인스턴스 캐시로 추출·검증(SHA-256) 후 로드한다.
  2. **개발 모드(기본)**: `-Dmeteus.modules.dir=platform/build/modules`에서 동일 카탈로그(`modules.properties`)를 읽어 인스턴스 캐시로 복사 후 로드한다.
- 역할별 모듈 구성(`platform/roles.properties`):
  - `role.lobby=core,lobby,viaversion,viabackwards`
  - `role.pvp=core,pvp,creper,viaversion,viabackwards,grim`
  - `role.bedwars=core,bedwars,viaversion,viabackwards,grim`
  - `role.skywars=core,skywars,viaversion,viabackwards,grim`
  - `role.arcade=core,bridge,tntrun,buildbattle,viaversion,viabackwards,grim`
  - `role.build=core,worldedit`

---

## 4. 플랫폼 모듈 구조 (`platform/`)

| 모듈 | 설명 |
|---|---|
| `common` | 순수 Java 공통 라이브러리: `Rank`·`Tier`·`Elo`, PostgreSQL `Database`·`Migrator`(V001~V003)·저장소(`PlayerRepository`, `PunishmentRepository`, `SocialRepository`, `StatsRepository`, `Wallets`, `CosmeticRepository`, `ParkourRepository`, `QuestRepository`, `ReportRepository`), 제어 링크 프로토콜(`ControlFrame`), `ProxyCommands`, MiniMessage 번역 번들(`Messages`) |
| `proxy` | Velocity 플러그인(`MeteusProxy`): 로그인 밴 차단, 프로필·스킨 서명 저장, 랭크 권한(`velocity.*` 일반 유저 차단), 강제 호스트(`pvp.meteus.xgs.kr`) 및 로비 소프트 상한(120명) 라우팅, 파티·친구·귓말(`/msg`, `/r`)·차단(`/block`)·제재(`/ban`, `/mute`, `/kick`)·신고(`/report`, `/reports`)·리조인(`/rejoin`)·콘솔 `/rank`, 제어 링크 서버(`25600`) |
| `core` | 모든 백엔드 서버의 기반 플러그인(`MeteusCore`, `join-classpath: true`): 프로필/랭크/OP 동기화, 패킷 기반 사이드바(`Sidebars`)·이름표(`NameTags`)·탭 리스트(`TabList`)·토스트(`Toasts`), 1.21.6+ 네이티브 `Dialog` 빌더 및 기본 거부 상자 GUI(`Menus`), 치장(`Cosmetics`, 14개 카테고리 256종), 통합 리더보드(`Leaderboards`), 코스 파쿠르(`Parkours`) 및 무한 파쿠르(`Endless`), 퀘스트(`Quests`), 슬라임 월드 임대/반납 및 누수 감지기(`Worlds`), Mannequin NPC(`Npcs`) 및 TextDisplay 홀로그램(`Holograms`), Grim 연동 브리지(`Anticheat`), 매치 스풀러(`MatchRecorder`), 프록시 소유 명령 제거기(`CommandOwnership`) |
| `lobby` | 메인 로비(`lobby2`): 12개 Mannequin NPC(실시간 인원 표시), 홀로그램, 핫바(통합 메뉴·게임 선택·플레이어 숨기기), 런치패드·더블점프(Grim 일시 면제 연동), 월드 보호 |
| `pvp` | PvP 플러그인 `meteus`(`MEPER/weirdhubplugin`, 패키지 `com.meteus`)를 파일 단위 1:1로 이식: 로비(lobby.schem)·난투장(UHC 오픈월드)·POT·연습장(14킷, 서로 때리면 전투)·랭크전(Glicko-2, LT5~HT1)·파티 배틀(내전·대항전·리그)·전적·킷 편집기. 저장은 PostgreSQL `pvp` 스키마. 연결 계층 `com.meteus.platform`: 친구·요청·차단은 `net` 공용 테이블, 파티는 프록시 파티의 사본(변경은 프록시 명령), PvP 랭크 4종(YOUTUBER·MODERATOR·ADMIN·OWNER)은 네트워크 랭크, 뮤트는 네트워크 제재, 변경마다 `invalidate`로 다른 서버에 알림. 로비 NPC 모드(ffa·unranked·ranked·party) 도착 힌트, 2단계 `/lobby`(`lobby.decide`), 네트워크 리더보드 동기화(1분, 한 대만). 원본 추적은 `platform/pvp/UPSTREAM.md` + `tools/sync_pvp.py` |
| `creper` | 크리퍼 킷 자동 점화(`MEPER/creper` Creper 1.0.0 소스 그대로): `cpvp_kit` 태그가 붙은 플레이어가 놓은 TNT는 점화된 TNT 하나로, 킷 알의 크리퍼는 즉시 점화. 태그는 PvP 플러그인 `CreeperKitTag`가 킷을 실제로 쓰는 동안만 붙인다 |
| `bedwars` | BedWars1058 25.2 기반 1.21.11 단일 브리지 이식: `bwlobby` 게임 로비(NPC 7, 홀로그램 3), 32개 아레나 슬롯 복제, 네트워크 지갑/통계/파티/리조인/퀘스트 연동, 내장 애드온(GenSplit, Sponge, AntiDrop, TeamSelector, Compass, PopUpTowers), 파이어볼·TNT 점프 시 Grim 일시 면제 |
| `skywars` | SkyWarsReloaded 5.6.29 규칙 자체 구현: `swlobby7` 로비, 8개 맵 슬롯 복제, 유리 케이지(치장 연동, 해제 시 Grim 일시 면제), 6종 투표(상자·체력·시간·날씨·효과·킷), 상자 채우기, 이벤트, 관전·팀 채팅, 도발·투사체 궤적 |
| `bridge` | TheBridge 규칙 자체 구현: `tblobby` 로비, 12개 아레나(1v1~4v4) 슬롯 복제, 케이지 라운드·포털 득점·선승제, 레벨 해금 킷 9종 |
| `buildbattle` | BuildBattle 4.6.4 규칙 자체 구현: `nice` 로비, 15개 아레나(솔로 5·팀 5·GTB 5) 슬롯 복제, 주제 투표·건축·바닥/시간/날씨/바이옴/파티클/머리 옵션·플롯 경계·작품 투표(신고 아이템 → 프록시 `/reports` 연동)·Guess The Build(난이도별 출제·채팅 정답 감지·정답 유출 방지) |
| `tntrun` | ajTNTRun 1.3.3 규칙 자체 구현: `tntlobby1` 로비(무한 파쿠르 포함), 3개 아레나 슬롯 복제, 카운트다운·발판 지연 낙하·공중 체류 경고/탈락·더블점프 깃털 아이템(Grim 일시 면제)·순위 기반 ELO |

---

## 5. 데이터베이스 스키마 (`net`)

마이그레이션은 `platform/common/src/main/resources/meteus/db/V001__init.sql` ~ `V003__reports.sql`에서 관리되며, 서버·프록시 기동 시 PostgreSQL advisory lock 아래 자동으로 적용된다.

- **신원·랭크·설정**: `player`, `rank_grant`, `player_settings`, `nick`
- **소셜·제재·신고**: `friendship`, `friend_request`, `player_block`, `guild`, `guild_member`, `punishment`, `report`
- **경제·치장·킷**: `wallet`, `coin_ledger`, `cosmetic_owned`, `cosmetic_equipped`, `kit_layout`, `custom_kit`
- **매치·레이팅·통계·파쿠르·퀘스트**: `match`, `match_participant`, `rating`, `stat_counter`, `parkour_best`, `quest_progress`, `bw_quickbuy`, `bw_level`

매치 종료 시 DB가 일시적으로 응답하지 않으면 `MatchRecorder`가 `spool/matches/<matchId>.json`에 원자적으로 기록하고 30초 주기(및 다음 기동 시)로 재시도해 데이터 유실과 서버 중단을 방지한다.

---

## 6. 전송 경로 (v6)

패킷 하나마다 Netty 파이프라인 전체를 지나던 것을 "플러시 단위 바이트 묶음"으로 바꿨다. 유저에게 가는 바이트열(내용·순서·틱)은 그대로다.

```
[게임 서버] 메인 스레드: 연결별 묶음(틱 끝·작업 끝) ─┐
  트래커 방송 → 공유 인코딩(패킷 객체·로케일당 1회)     │  MeteusWire: 아는 핸들러만 있으면
                                                    ├─ 수집기 버퍼에 직접 인코딩 (ViaVersion 카운트, PacketEvents 탭)
  플러그인·안티치트가 파이프라인에 쓴 패킷 ───────────┘  아니면 기존 파이프라인 → 같은 수집기
  MeteusFrameCollector("prepender"): 플러시까지 모든 프레임을 한 버퍼에 → 소켓 쓰기 1회
        │ 루프백 TCP (무압축)
[Velocity, velocity-meteus.jar]
  MinecraftVarintFrameDecoder: 백엔드 PLAY에서 프록시가 해석하지 않는 연속 프레임을 통째 슬라이스(MeteusRelayRun)로 넘김
  MinecraftDecoder: MeteusRelayRun은 통과, 해석 대상 패킷은 순서대로 처리(PlayerInfo는 기록 후 원본 바이트 릴레이)
  MinecraftCompressorAndLengthEncoder: 플러시까지 모든 프레임을 한 버퍼에(1KB+ 압축 결과는 내용 SHA-256으로 재사용)
  AES-NI CFB8 암호화(윈도우) → 유저
```

| 장치 | 위치 | 끄는 스위치 |
|---|---|---|
| 프레임 수집기 | `server/aspaper-server/src/main/java/kr/meteus/engine/net/MeteusFrameCollector.java` | `-Dmeteus.wire.collect=false` |
| 묶음 빠른 경로 | `kr/meteus/engine/net/MeteusWire.java` | `-Dmeteus.wire.fast=false` |
| 공유 인코딩 | `kr/meteus/engine/net/MeteusSharedEncode.java` | `-Dmeteus.wire.share=false` |
| 레지스트리 동기화 재사용 | `SynchronizeRegistriesTask` | `-Dmeteus.registrySync.cache=false` |
| 청크 패킷 캐시 | `LevelChunk#getOrCreateSharedChunkPacket`, `kr/meteus/engine/MeteusChunkPacketCache.java` | `-Dmeteus.chunkcache=false` |
| 트래커 여유 거리 생략 | `ChunkMap.TrackedEntity` | `-Dmeteus.tracker.margin=false` |
| Grim/PacketEvents 탭·종류별 분배 | `vendor/overlays/grim/**`, `docs/GRIM-FASTPATH.md` | `-Dmeteus.grim.fast=false` |
| 프록시 묶음 릴레이·프레이머·압축 캐시·AES-NI·시험 암호화 | `proxy-patch/**`, `tools/proxy_patch.py` | `-Dmeteus.proxy.relay/collect/zcache/nativeCipher=false`, `-Dmeteus.proxy.test.encrypt=true`(루프백 시험 전용), 통째로 `run.py start --proxy-stock` |

검증: `MeteusWireTestSuite`(엔진, 바닐라 파이프라인과 바이트 일치), `proxy-patch/test/ProxyWireCheck.java`(순정·교체 프록시 출력·복호 바이트 일치, `MeteusRelayRun`·압축·AES 포함), `-Dmeteus.proxy.test.encrypt=true` 실시간 암호화 봇 검증(AES-NI/Java 암호 × 6개 버전), `tests/run_all.py --verify`(공유 인코딩·청크 캐시·Grim 분배·트래커).
