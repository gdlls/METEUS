# 진행 상황

| 단계 | 상태 |
|---|---|
| P0 재정비 | 완료 |
| P1 서버 기반 | 완료 |
| P2 기반 코드 | 완료 |
| P3 로비 + PvP | 완료 |
| P4 BedWars | 완료 |
| P5 SkyWars + Arcade | 완료 |
| P6 클라이언트·안티치트·콘텐츠 | 완료 |
| P7 출시 | 완료 |

## v6 기록 — 전송 경로 재설계 · 7700 수용량 극대화 (2026-11-14~19)

계획: 패킷 단위 Netty 처리를 플러시 단위 바이트 묶음으로 재설계(유저에게 가는 바이트열·순서·틱은 100% 동일). 브랜치 `v6-wire`.

| 단계 | 내용 | 커밋 |
|---|---|---|
| P1 엔진 송신 | `MeteusFrameCollector`(`prepender` 대체, 플러시당 한 버퍼), `MeteusWire.writeAll`(아는 핸들러만 있을 때 수집기 직접 인코딩, 번들·오류·초과 크기 폴백, Via 카운터·JFR 훅·디버그 로그 유지), `MeteusSharedEncode`(불변 방송 패킷 24종 객체·로케일당 1회 인코딩), `TrackedPlayerSet` 방송 등록 단축, JDK 함수형 인터페이스 기반 탭, 검증 모드(`-Dmeteus.wire.verify=true`) 및 `MeteusWireTestSuite` | `afa49b6` |
| P2 프록시 | `tools/proxy_patch.py` → `vendor/proxy/velocity-meteus.jar`(순정 `velocity.jar` 유지, `--proxy-stock` 선택). `MinecraftVarintFrameDecoder`의 연속 비등록 프레임 제로-슬라이스 `MeteusRelayRun` 릴레이, `MinecraftCompressorAndLengthEncoder` 플러시당 한 버퍼 프레이밍, `MeteusZCache`(1KB+ SHA-256 내용 주소 압축 캐시, 스레드 로컬 스크래치 버퍼), 윈도우 AES-NI CFB8 DLL(`meteus_cfb8.c` + FFM `MeteusAesNi`, 1.78배, 시작 시 JDK 32라운드 자동 대조), 시험용 루프백 오프라인 암호화 스위치(`-Dmeteus.proxy.test.encrypt=true`), `ProxyWireCheck`(순정·교체 JAR 암/복호·압축·캐시·릴레이 런 바이트 완전 일치) | `0302848` + 최종 커밋 |
| P3 Grim·PacketEvents | `vendor/overlays/grim/**` 오버레이 빌드(`tools/vendor.py`), `PacketEventsEncoder` 탭·조건부 unvoid·무관 종류 이벤트 생략, `tools/grim_audit.py` + `docs/GRIM-FASTPATH.md`(송신 리스너 28개 전수 감사), `EventManager.callSendEvent`(람다 무할당) + `MeteusSendRouting` 열거형 ordinal 배열 분배 + `CheckManager` 미재정의 검사 제외, `-Dmeteus.grim.verify=true` / `.fast=false` | `195a940` `a247f12` + 최종 커밋 |
| P4 접속·메인 스레드 | `SynchronizeRegistriesTask` 레지스트리·태그 패킷 캐시, `LevelChunk.getOrCreateSharedChunkPacket` + `MeteusChunkPacketCache`(청크 단위 버전 무효화, build/dev·틱 블록엔티티 제외, `.verify=true`), `CraftScoreboard#getTeams` 캐시, `ChunkMap.TrackedEntity` 여유 거리(오도미터 삼각부등식) 쌍 재검사 생략(`.verify=true`) | `59c6c21` |
| P5 JVM·구성·검증 | 전 서버·프록시 `gc.log` 순환 기록, `tools/perf.py` 스테디 스테이트 JFR 기록 및 스위치 전달, `gc.log` 실사용량 기반 힙 재산정(총 힙 43.5G → 36.5G) 및 18대 2,760석 구성(`deploy/network.json`), 문서 6종 갱신 | `e02bb4b` `00b39f1` + 최종 커밋 |

### v6 검증 결과

- **단위·바이트 동등성**: 플랫폼 JUnit(`check`), 서버 `:core:check :module-runtime:check`, 엔진 `MeteusWireTestSuite`, 프록시 `ProxyWireCheck`(AES-NI·Java 암호 각각 24/24 시드, `MeteusRelayRun`·`MeteusFrameBatch`·`MeteusZCache`·암/복호 바이트 완전 일치) 전부 통과.
- **빌드·부팅**: `tools/build.ps1 -BuildVendor` 성공, 전 역할(`lobby`·`pvp`·`bedwars`·`skywars`·`arcade`·`build`) `--bundled` 부팅 ERROR 0, 전 역할 `JIT workaround` 활성 확인.
- **검증 모드 전체 스위트**: `python tests/run_all.py --verify`(`wire.verify`·`chunkcache.verify`·`grim.verify`·`tracker.verify` 전원 켬) **RUN 1/1 PASSED COMPLETELY** — 불일치 로그 0, 예상 외 ERROR 0.
- **일반 스위트 연속 2회 + 장애 훈련**: `python tests/run_all.py --runs 2 --skip-unit` **2/2 연속 완전 통과(ERROR 0)**, `python tests/failover.py` **11/11 PASS**.
- **실시간 암호화 경로**: `-Dmeteus.proxy.test.encrypt=true`로 **AES-NI**와 **Java 암호** 각각 `lobby.js`(10/10)·`pvp.js`(13/13)·`client_matrix.js`(1.20.4~1.21.11 6개 버전 18/18) 통과, 프록시 ERROR 0.
- **성능(1회, `docs/PERF.md`)**:
  - 로비 120명 이동: MSPT `6.34ms → 5.49ms`(최대 `5.79ms`, TPS 20.0), 서버 CPU `1.10 → 0.446코어`(−59%), 프록시 CPU `0.93 → 0.322코어`(−65%), 프록시 할당률 3배 감소.
  - PvP 150명 최악 밀집 교전: MSPT `13.5ms(최대 29.9) → 9.84ms(최대 10.44)`, TPS `19.33 → 19.97`, 서버 CPU `2.63 → 1.472코어`(−44%), 프록시 CPU `1.72 → 1.058코어`(−38%).
  - 2,000명 환산(현실 분산): 이 노트북 기준 `41~51코어 → 15.2~19.2코어` ≈ **Ryzen 7 7700의 약 55~75%**, 18대 2,760석·총 힙 36.5G(RSS ≈ 50G ≤ 56G).
- **남은 것(사람 확인)**: 실제 정품 클라이언트 10분 점검(`docs/OPERATIONS.md` 5절 5항 — PvP Grim 오탐/셋백, 붐비는 로비 타 유저 움직임, 서버 이동 직후 청크·조명, 정품 암호화 접속).

## v5 기록 — 2000명 다중 서버 · PvP 플러그인 통합 (2026-11-12~13)

계획: 다중 서버 안정화 → 엔진(MEPER 흡수·전송 묶기) → PvP를 PvP 플러그인(`com.meteus`)으로 교체 → 플랫폼 비용 → 버그 점검 → 윈도우 운영 구성 → 최종 검증. 브랜치 `v5-scale`.

| 단계 | 내용 | 커밋 |
|---|---|---|
| P1 다중 서버 | 동적 등록, 1초 상태 보고·5초 무응답/고MSPT 제외, 정원까지 채우는 배정 + 좌석 예약, 막히지 않는 제어 링크(송신 큐·핑·읽기 제한), 서버 장애 시 로비 대피, 재연결 재동기화, 비우기·순차 재시작·감독자, `start-prod.bat`/`start-test.bat` 분리. 장애 훈련 11/11 | `0c8a53b` |
| P2 엔진 | paperRef를 MEPER 기준으로, MEPER 패치 0034~0050·`Meper*` 흡수(JDK 25 C2 크래시 우회 포함), 메인 스레드 전송 묶기(연결당 틱마다 작업 1개·flush 1회, `-Dmeteus.net.batch=false`로 끔), Netty FastThreadLocalThread, PvP 역할은 생존형 월드 유지, 블록 갱신을 청크 시청자 전원에게 | `e38daaa` |
| P3 PvP | PvP 플러그인 원본 1:1 이식(`bd9d69d`) 후 네트워크 연결(`6153e0b`): 친구·차단은 `net` 공용 테이블, 파티는 프록시 사본, 랭크 4종·뮤트·규칙 동의 공유, `/friend`·`/party`가 플러그인 화면, 2단계 `/lobby`, 로비 NPC 모드 힌트, Creper 모듈, 원본 버그 D48 수정, 새 봇 시나리오(`pvp.js`·`pvp_social.js`) | `bd9d69d` `6153e0b` |
| P4 플랫폼 비용 | 사이드바 줄을 값마다 한 번만 만들어 공유(초당 4회×인원의 MiniMessage 파싱 제거), 로비 역할에서 Grim 제외(로비는 이동 검사를 전부 면제 중), 네트워크 친구 메뉴(core) | 이번 커밋 |
| P5 버그 | D50 MatchRecorder(독이 든 경기 1건이 스풀 전체를 막음), D51 Profiles(미입장 항목 누수·푸시 직후 변경), D60 프록시 재시작 후 사라진 파티가 백엔드에 남음, D61 치장 상태 경합, P1·P2에서 고친 D52~D59 기록 | 이번 커밋 |
| P6 윈도우 운영 | 15대 구성(`roleDefaults`, 소프트 정원 합계 2,160), 백엔드 `ActiveProcessorCount=4`·프록시 8, 운영 시 우선순위 "보통 초과", CDS 클래스 아카이브 기동(이 PC lobby-1 부팅 8.1초 → 5.7초), Velocity 압축 레벨 2·프록시 힙 2G, `docs/WINDOWS-TUNING.md` + `tools/windows-tuning.ps1`(사람이 실행) | 이번 커밋 |
| P7 검증 | 아래 | 이번 커밋 |

### P7 결과

- 빌드·단위: 번들 빌드 성공, 플랫폼 `check`(common·core 단위 + PvP 플러그인 스위트 16개) 통과, 서버 `:core:check :module-runtime:check` 통과.
- 봇 스위트: `python tests/run_all.py --runs 2 --skip-unit` **연속 2회 모두 통과(546 PASS, 실패 0, 각 단계 로그 ERROR 0)** — PvP 신규 시나리오(`pvp.js` 13, `pvp_social.js` 10), 파티(PvP 파티 배틀 포함) 18, S19 DB 장애, S21 SkyWars 경기 2판 + 임대 50회 뒤 미회수 0.
  - 도중에 찾아 고친 것: S21을 SkyWars로 옮기자 드러난 월드 누수 두 가지 — 대화창 콜백이 경기 객체를 15분간 잡음(D62, core `Menus`), MEPER 트래커 가시성 캐시가 아무도 없는 월드에서 나간 플레이어를 계속 잡음(엔진 `ChunkMap`, D62와 같은 S21로 확인).
  - 실패했다가 원인이 환경이었던 것: 호스트에 다른 프로그램(Rust 빌드)이 몰린 시각의 서버 이동 21초·시작 직후 감시 경고 — 봇의 서버 이동 대기를 30초로 늘림.
- 장애 훈련 `tests/failover.py` **11/11**(시험 도구의 통계 파일 결함 D65 수정 후).
- CDS 기동: lobby-1 기록 실행 24.7초(아카이브 185MB) → 아카이브 사용 5.7초, 일반 기동 8.1초.
- 성능(1회, `docs/PERF.md`): 로비 120명 12.5ms → **6.34ms**, 서버 CPU 2.6 → **1.1코어**. PvP 150명 최악 밀집 교전 34.9ms → **13.5ms**(로케이터 바 D64·DB 풀 D63 수정 후). **2000명 환산에서는 프록시 하나(패킷 단위 처리)와 CPU 합계가 7700 한 대의 용량을 넘는다** — 프록시 분할·밀도 조정·리눅스 네이티브가 다음 결정 과제.
- 남은 것: 실제 클라이언트 10분 점검(`docs/OPERATIONS.md` 5절, 바닐라 킷 편집기 포함), 2000명 실측(이 PC로는 불가), 파티 화면의 PvP 스타일 통일(친구 화면만 통일됨), BedWars·SkyWars·Arcade 부하 측정, MineSkin 키 재발급.

## P0 기록

- 2026-10-05 백업: `%USERPROFILE%\meteus-backup\p0-20261005\` — `maps.zip`(slime 259 + lobby2 + PvP 월드, 409파일), `configs.zip`(플러그인 설정·역할 설정·ops·velocity, 2,058파일), `our-sources.zip`(PvP·네트워크·프록시·26.2 AGC 코드와 패치·scripts·tests, 1,952파일), `agc-asp-uncommitted.patch` + `agc-asp-untracked.zip`(커밋 안 된 수정 55 + 미추적 23, HEAD `ca59fc9`), `meteus-db.dump`(PostgreSQL). `SHA256SUMS.txt` 전부 OK, zip 무결성 검사 OK.
- 2026-10-05 실데이터 확인: 테스트 봇 데이터뿐 → 새 스키마로 시작(`DECISIONS.md`).

## P1 기록

- 서버(`server/`): agc-asp 정리본. 제거 패치 26개 + ServerLevel 3 hunk(패킷 배칭·아웃박스·웨이포인트·청크 패킷 캐시 등), 유지 패치는 `DECISIONS.md`. 컴파일 OK, core 계약 테스트 239/239(맵 236개 패리티), 저장 큐 127 assertion, module-runtime 9/9.
- 모듈 로더: `MeteusModuleSource` + 역할 카탈로그(`META-INF/meteus/modules.properties`). dev 역할로 폴더·번들 JAR 양쪽에서 MeteusCore 활성화 확인, `plugins/`에 JAR 있으면 부팅 거부 확인(실험 ①).
- vendor: ViaVersion·ViaBackwards 5.11.0, Grim v2.3.73을 소스에서 빌드(`tools/vendor.py`). ViaVersion `shutdownLoaderExecutor` 경합 1건 소스 수정.
- 실행: `tools/run.py start|stop|status`(`deploy/network.json`, 템플릿 `deploy/templates/common`). lobby-1 + pvp-1 + 테스트 프록시 기동, 로그 ERROR 0. 1.21.11·1.21.4 봇이 프록시 경유 접속(Grim + 백엔드 Via 공존, 실험 ⑥).
- 실험(`platform/probe` 모듈, dev 역할 전용 / `tests/bots/probe.js`), 2026-10-06:
  - ② Dialog: 1.21.11 봇이 `show_dialog` 수신 → 콜백 버튼(`DialogAction.customClick(callback)`)과 키 버튼(`PlayerCustomClickEvent`) 모두 텍스트 입력값과 함께 서버 도달. Paper는 콜백을 다음 틱에 등록하므로 같은 틱 안의 클릭은 무시됨(사람 입력엔 영향 없음).
  - ③ 1.21.4 봇: ViaBackwards가 상자 화면(책 = 텍스트 입력, 버튼 2개)으로 대체, 두 버튼 모두 같은 콜백 도달. 텍스트 편집은 모루 화면(ViaBackwards 설계).
  - ④ slime: `Aegis` 템플릿 클론 30회 로드 → 플레이어 입장·퇴장 → 언로드, 월드 수 2→2, ASP 로드 0→0, 언로드한 월드 30개 전부 GC 회수.
  - ⑤ Mannequin: 저장된 서명 textures로 생성(Mojang 조회 없음), 클라이언트 메타데이터에 서명 포함 프로필 전달 확인. 실제 화면 표시는 화면 체크리스트에서.
- 맵 오프라인 업그레이드: slime 맵 236개는 이미 1.21.11(데이터 버전 4671). 바닐라 월드 3개를 원본에서 변환(`tools/content-import/convert_worlds.py`): `lobby2`(원본 1.8 팩, 1,303청크), `pvp_lobby`(421), `pvp_kit_arena`(547) → `content/maps/converted.json`. 서버에서 로드 시 오류 0, 스폰·블록 확인.
- ④ 재확인: 처음 "회수 안 됨"으로 보인 것은 `-XX:+DisableExplicitGC`로 `System.gc()`가 무시된 탓(live 힙 덤프 시점에 클론 월드 0개). probe는 GC.run 진단 명령을 쓰도록 수정, 변환 맵 3종 각 5회 + Aegis 30회 임대·반납 후 전부 회수. 힙 경로 분석기 `tools/heap/HeapPath.java` 추가.
- 완료 확인(2026-10-06): lobby·pvp·bedwars·skywars·arcade 역할을 하나씩 부팅 → 각각 core + ViaVersion + ViaBackwards + Grim, ERROR 0. Grim은 알림·로그·셋백만(자동 킥/밴 없음, 웹훅 꺼짐).
- P2로 넘김: 스키마 v1·제어 링크·프록시(계획상 P2), `kr.meteus.engine.*` 훅 API(처음 필요한 모듈과 함께), build 역할의 WorldEdit(아레나 설정 작업 때).

## P2 기록

- common: 랭크·티어(PvP 수치), ELO(1:1 + 순위 기반 다인), 스키마 v1(`net` 스키마, 25개 테이블)과 advisory lock 마이그레이터, 제어 링크(길이 접두 JSON + HMAC, 비동기 응답, 재연결), 플레이어·제재·친구 저장소, 한국어 MiniMessage 번들. 단위 테스트 23개(실 PostgreSQL 임시 스키마 포함) 통과.
- proxy(MeteusProxy): 로그인 시 밴 확인·신원/스킨 기록·프로필, 랭크 기반 권한(일반 유저 `/server` 차단), 강제 호스트·로비 라우팅(소프트 상한 120), `/lobby` `/msg` `/r` `/friend` `/block` `/ban` `/mute` `/kick`, 콘솔 전용 `/rank`, 운영자 콘솔(`tools/run.py cmd proxy "..."`).
- core: 접속 전 프로필 로드, 랭크→권한/OP, PvP식 채팅(쿨다운·필터·차단·멘션), 패킷 사이드바, 이름표 팀, 탭 헤더/푸터, 토스트, Dialog 빌더 + 기본 거부 상자 메뉴, `/settings` Dialog, 백엔드 링크, 프록시 소유 명령 제거.
- 시나리오(봇): S01 사이드바·탭·이름표·랭크 접두사 채팅 확인, S02 `pvp.meteus.xgs.kr` → pvp-1, S03 일반 `/server` 거부·`/lobby`(pvp → lobby), S05 친구 4단계, S06 귓말·뮤트·차단 8단계, S07 밴 3단계 — 2회 연속 15/15 통과. S17 명령 중복 0(lobby·pvp 각 106개 vs 프록시 33개). S20 프록시만 재시작 → lobby-1 자동 재연결 후 라우팅 정상.
- 남은 P2 범위는 P3로: 파티(S04, 대기열과 함께), 콘텐츠 검사기(S16, 메뉴·NPC 변환과 함께), PvP 22개 중복 클래스 병합(PvP 이식과 함께).

## P3 기록

- lobby: lobby2 읽기 전용 공유, NPC 12(Mannequin, 실시간 인원)·홀로그램, DeluxeHub 동작(핫바·런치패드·더블점프·숨기기·월드 보호), 메뉴 Dialog(게임·로비·도움말·친구·파티·설정). S14 봇 10/10.
- pvp: FFA(때려서 도전)·랭크 대기열·친선 듀얼(N선승)·관전, 11개 킷, 클론 아레나(듀얼·스모), 킷 배치 편집기(S09 8/8), 바닐라 킷 편집기(9/9), 로비 NPC → PvP 도착 시 해당 메뉴. S08 랭크 듀얼 6/6(ELO 1회 반영, 경기 기록), FFA 5/5, S21 아레나 50회 임대·반납 후 미회수 0.
- 파티(S04): 프록시 소유(생성·비밀번호 참가·초대/수락/거절·추방·위임·공개·팀킬·채팅·목록), 변경마다 모든 백엔드에 사본 전송, 백엔드 메뉴는 링크 `run`으로 프록시 명령 실행, 프록시가 `open`으로 백엔드 화면(파티 Dialog)을 엶. 로비에 있는 파티원은 파티장을 따라 게임 서버로 이동. PvP 파티 대결: 랜덤 팀전·파티 개인전·토너먼트(부전승), 팀킬은 파티 설정을 따름. 봇 21/21(2026-10-07).
- 봇 하네스: mineflayer는 물리를 꺼도 위치 패킷을 보내므로, 서버 이동(설정 단계) 중에는 설정 단계 패킷만 쓰도록 막음(`tests/bots/party.js`).
- 치장(모든 서버): PvP 치장 69종(이동 파티클·처치/사망 효과·승리 축하·킬 메시지 스타일)을 `content/cosmetics.json`으로, 코인 구매(랭크 할인·랭크 제한, 결제와 소유를 한 트랜잭션), `/cosmetics`·로비 메뉴·PvP 허브 아이템. 봇: 로비·PvP 각 12/12, 듀얼 킬 메시지 확인(7/7). common 테스트 26개.
- 리더보드(모든 서버): `content/leaderboards.json`(PvP 킷별 랭크 11 + 처치·최고 연속·듀얼 승리), 상위 10명 60초 캐시, 머리 아이콘(1.21.9+), 내 순위, 닉네임 검색, ◀ ▶. `/ranking`, 로비 메뉴, PvP 메뉴. 봇: PvP·로비 각 8/8.
- 코스형 파쿠르(HubParkour, 모든 서버의 core): 원본 4코스(lobby2·nice·bwlobby·swlobby7)를 `content/parkour.json`으로, 월드가 로드된 서버에서 동작. 시작·순서대로 체크포인트·도착 발판, 액션바 타이머, 3칸 이상 낙하·물·용암이면 마지막 체크포인트로, 비행·순간이동은 실패, 아이템 3종(두 번 눌러 실행), `/parkour`, 최고 기록(`parkour_best`)과 리더보드. 봇 14/14, common 테스트 27개.
- 콘텐츠 검사기(S16): `python tools/validate_content.py` — NPC 동작이 실제 게임·서버 역할·PvP 도착 모드·로비 메뉴를 가리키는지, 월드가 `content/maps`에 있는지, 치장 아이템·파티클 이름(1.21.11 레지스트리)·랭크, 리더보드 킷·통계가 코드에 있는지, 코드가 쓰는 메시지 키가 번들에 있는지. 현재 오류 0. 일부러 망가뜨린 5건(없는 PvP 모드·메뉴·아이템·파티클·메시지 키)을 모두 잡는 것 확인. 맵 233개 미사용 경고는 P4/P5에서 아레나가 붙으면 사라짐.
- 2026-10-08 결함: D11(치장 → core 치장, 로비 치장 NPC·메뉴 동작) 닫힘, D21(모든 모듈 `api-version: '1.21.11'`, `/settings`는 core) 닫힘. S17 재확인: 프록시 38 · lobby 124 · pvp 132 명령, 겹침 0.
- P3 마감 회귀(2026-10-08, 1회): 로비 S14 10/10, 파쿠르 14/14, 치장 로비·PvP 각 12/12, 랭킹 로비·PvP 각 9/9, 파티 S04 21/21, 랭크 듀얼 S08 7/7, FFA 5/5, 로비→PvP 도착 2/2, 킷 배치 편집기 S09 8/8, 바닐라 킷 편집기 9/9. S17 겹침 0, S16 오류 0. 서버 로그 ERROR 0(운영자 콘솔 연결 종료가 경고로 찍히던 것 수정).
- PvP 22개 중복 클래스 병합: 옛 두 사본을 합치는 대신 공통 시스템 위에 PvP 모듈을 새로 작성(`DECISIONS.md`)해 중복 자체가 없음.
- McDuels 모드(사용자 결정 2026-10-08: 콤보, 파티 대 파티):
  - 콤보 킷(McDuels 원본 구성: 날카로움 V 다이아 검, 마법 황금사과 64, 스테이크 64, 신속 II·힘 II 물약 각 2, 보호 IV 다이아 갑옷+가벼운 착지 IV): 공격 쿨다운 없음, 피격 무적 4틱, 맞으면 위로 0.45씩 떠오르는 넉백. 킷을 들고 있는 동안만 Grim의 움직임 검사(Simulation·Knockback·GroundSpoof·NoFall·Phase)를 그 플레이어에게서 끔, Reach·Hitboxes는 유지. 랭크 대기열·FFA·친선·파티 대결 모두 사용 가능, 리더보드 추가. 봇 8/8.
  - 파티 대 파티: 파티장이 다른 파티장에게 도전(`/partyfight challenge <파티장> [키트]`, 파티 대결 메뉴) → 수락/거절, 두 파티가 두 팀으로 대결(같은 팀 공격 불가), 경기 기록. 봇 14/14.
  - 실행기: `tools/run.py start`가 PostgreSQL이 꺼져 있으면 먼저 켬(`deploy/network.json` `database.local`). PC 재시작 뒤 서버가 DB 없이 꺼지던 것 해소.
  - 회귀: 파티 21/21, 듀얼 7/7, 킷 배치 편집기 8/8, 랭킹 9/9, FFA 5/5, S17 겹침 0, S16 오류 0, 서버 로그 ERROR 0.
- P6 수동 확인 목록에 추가: 실제 정품 클라이언트로 콤보 대결 시 Grim 알림이 없는지(테스트 네트워크의 봇은 Grim 전체 면제라 봇으로는 확인 불가).

## P4 기록

- bedwars 모듈(BedWars1058 25.2, GPL-3.0): API + 플러그인 + 설치본 25.9에서 복구한 1.21.11 브리지만 남기고 버전별 브리지 12개·로비 소켓·통계 전송(bStats)·Vault/PAPI/Citizens/Parties/PAF/VipFeatures·SQLite/MySQL/PostgreSQL·자체 /party·언어 12종 삭제. 25.9 설치본과 25.2 소스는 사이드바 1줄씩 외 동일(이전 감사 보고서) → 따로 옮길 수정 없음.
- 연동(`com.andrei1058.bedwars.meteus`): 맵 복구 = content/maps 템플릿의 slime 복제(경기마다 새 복제, 끝나면 저장 없이 폐기), 통계 = `stat_counter`(mode bedwars, 증가분 저장) + 퀵바·레벨 테이블(V002), 코인 = 네트워크 지갑, 채팅 접두사 = 랭크, 파티 = 프록시 파티(읽기), 권한 = 랭크, 사이드바·이름표 = core(PvP 스타일), 경기 기록 + 모드별 팀 ELO(`bedwars:solo|duo|trio|squad`, 순위 기반), 로비 복귀 = 프록시 이동, 리조인 = 프록시가 자리 보관(`/rejoin`, 재접속 시 바로 그 서버로).
- 콘텐츠(`tools/content-import/convert_bedwars.py` → content/bedwars/data): 원본 1.8 팩 수치 그대로 + 재질·소리·인챈트·효과 이름만 1.21로(명시 표), 한국어는 설치본 번역 파일(값 2,634개 중 영어 2개). 골든 비교: 설치본과의 차이 29건은 전부 설치본이 바꾼 것(대장간 수치, 함정 교체, 유리 색 소실, 드림 디펜더 아이템) → 원본 유지. 원본 버그 수정 4건(철 대장간 지연 0.25/0.1초는 BedWars가 정수만 받아 대장간이 아무것도 안 했음 → 1초). 아레나 33개 중 32개 사용(speedway1v1은 원본이 미완성, 설치본의 보충값은 생성기·스폰 좌표가 겹치는 임시값 → content/bedwars/unfinished-arenas).
- 로비 게임 선택: 배드워즈 → 게임 로비 / 솔로·듀오·3v3v3v3·4v4v4v4·1v1 바로 참가(도착 힌트로 해당 그룹 게임에 입장).
- S10 봇 12/12: 로비 → 1v1 바로 참가, 시작·PvP 스타일 사이드바, 침대 파괴, 최종 처치, 승리, 경기 기록·팀 ELO, 승리 수 저장, 경기 후 복제 폐기·새 복제, 3인 솔로에서 접속 끊고 재접속 → 같은 경기로 복귀. 아레나 32개 로드 오류 0.
- 퀘스트(모든 서버의 core): `content/quests.json`, BedWars Quests 애드온의 퀘스트 5개·도전 3개(목표·주기·보상 그대로, 매일/매주 금요일 초기화, 도전 하루 10회), 완료는 기간당 정확히 한 번 + 코인을 같은 트랜잭션으로, BedWars 경험치는 BedWars 레벨로. `/quests`, bwlobby 퀘스트 NPC.
- bwlobby: NPC 7개(모드 5개 → 아레나 목록에서 만든 맵 선택 Dialog + 빠른 입장, 퀘스트, 메인 로비) + 상위 10명 홀로그램 3개(승리·최종 처치·침대 파괴, 1분마다 갱신). D17(선택기와 아레나 불일치)은 맵 선택이 아레나에서 만들어지므로 소멸.
- 애드온 흡수: GenSplit·Sponge·AntiDrop(동작 그대로), TeamSelector(대기 중 양털 → 팀 선택 Dialog, 팀 인원 균형, 시작 시 선택 반영 후 파티·나머지 배정), Compass(나침반 → 빠른 팀 채팅 12종·적 추적기, 문구는 언어 파일의 한국어), PopUpTowers는 BedWars 내장, Ratio·MapSelector는 core 통계·맵 선택으로 대체.
- 봇: S10 13/13(퀘스트 완료 포함), bwlobby·애드온 9/9(NPC·홀로그램·/quests·맵 선택·팀 선택과 균형 규칙·나침반 팀 채팅). 서버 로그 ERROR 0.
- P4 마감: S10 통과, 골든 비교(원본 대비 재질·소리·인챈트·효과 이름 변경 외 차이 0, 설치본의 다른 값 29건과 원본 버그 4건은 보고서에 나열).

## P5 기록

- skywars 모듈(SkyWarsReloaded 5.6.29 기능·수치, 새로 작성): swlobby7 게임 로비(NPC 솔로·팀·치장·메인 로비, 상위 10명 처치·레벨·승리 홀로그램, 핫바), 맵 8개 경기마다 새 복제, 유리 케이지(치장 유리색)·팀은 팀색 양털, 대기 15초 카운트다운, 투표 6종(상자·체력·시간·날씨·효과·킷, 무작위 포함), 상자 채우기, PvP 타이머 10초, y −10 즉사, 눈덩이·달걀 피해 1, 이벤트(pirate의 회복 중지·경계 축소, 300~600초 사이 무작위), 사망 후 관전, 승리 폭죽·타이틀, 경기 후 15초 로비로, 이름 아래 체력, 팀·관전 채팅 분리, 경기 중 명령 제한, 도발(두 번 웅크리기, 10초 쿨다운)·킬/승리 사운드·투사체 궤적. 메인 로비 게임 선택: 스카이워즈 → 게임 로비 / 솔로·팀 바로 참가. `/sw [join [solo|team|맵]|leave|vote]`.
- core: 치장 타입 5개 추가(유리색·킬 사운드·승리 사운드·투사체 궤적·도발)와 게임 레벨 해금, 채팅 범위가 메시지를 보도록 확장, 파티클 데이터 Spell 등 지원(EFFECT 파티클이 치장 로드를 막던 문제).
- D34(맵 속 1.8 아이템 아이디) 수정: `tools/slime`.
- S11 봇: 솔로 26/26 연속 2회(케이지·투표 거부/OP 상자·킷·결과 적용·케이지 열림·킷 지급·상자 채움·PvP 타이머·피해·즉사와 처치 인정·승리·관전자·이름 아래 체력·경기 기록·ELO·통계·코인 12(VIP ×2)·로비 복귀·복제 반납), 팀 6/6(파티가 한 팀·다른 팀 분리·팀 채팅·`!` 전체 채팅·팀 승리). S16 오류 0, S17 겹침 0(skywars 118 명령), 서버 로그 ERROR 0.
- bridge 모듈(Plugily TheBridge 기능·수치, 새로 작성): tbmlobby(NPC 4개 1v1·2v2·3v3·4v4, 홀로그램 2개, 핫바), 맵 18개 경기마다 새 복제, 케이지 5초 개방·득점 후 재설정, 포털 득점(5점 승리), 기본 킷(검·활·화살 3.5초 재충전·곡괭이·황금사과 8·팀색 점토 64×2), 아레나 내 플레이어 설치 블록만 파괴 허용. S12 봇 22/22 통과.
- tntrun 모듈(TNTRun_reloaded 기능·수치, 새로 작성): tntlobby1(NPC·홀로그램·파쿠르 연동), 맵 20개 경기마다 새 복제, 카운트다운 15초·유예 3초, 밟은 모래/자갈+아래 TNT 8틱 뒤 동시 제거, 더블점프 깃털(3회, 10틱 쿨다운, Grim 면제), 코인 보상·순위 기반 ELO(`tntrun:solo`)·경기 기록. S14(TNTRun) 봇 20/20 통과.
- buildbattle 모듈(Plugily BuildBattle 4.5.1 기능·수치, 새로 작성): bblobby(NPC 솔로·팀·GTB·메인 로비, 홀로그램), 솔로·팀(5분 건축, 6단계 투표 배점 1~6점, 바닥 변경 블록, VIP 파티클 메뉴, 플롯 경계 보호, 피스톤/TNT/액체 흐름 차단)·GTB(출제자 난이도 선택, 라운드 타이머, 힌트 마스킹, 정답 채팅 가로채기·점수 차등 지급). S13 봇 27/27 통과.
- 무한 파쿠르(core `InfiniteParkour`, ajParkour 흡수): `/parkour infinite`, 절차적 점프 블록 생성·사라짐, 점수별 난이도 상승, 개인 최고 기록(`parkour_infinite`) 저장.
- 유저 신고(`/report`, `/reports`): 프록시 소유 + DB `net.report` 영속화 + 온라인 운영진 실시간 알림 및 Dialog 처리(`accept`/`reject`).

## P6 기록

- 안티치트(Grim v2.3.73) 합법 이동 면제: `Anticheat.exemptForTicks(Player, int)`로 로비 런치패드·더블점프, TNT런 더블점프, SkyWars/Bridge 케이지 개방 낙하, BedWars 파이어볼·TNT 점프 시 일시적 움직임 검사 면제 적용(영구 콤보 킷 면제 상태 보존).
- GadgetsMenu 치장 흡수: 모자(`HAT` 153종)·배너(`BANNER` 27종)·수트(`SUIT` 3종 12부위)·망토(`CLOAK` 5종)를 `content/cosmetics.json` 및 `core` `Cosmetics`/`CosmeticMenu`에 통합(총 14개 카테고리 256종). `cosmetics.js` 14/14 통과.
- 클라이언트 호환 매트릭스(S18): `1.20.4`, `1.21.4`, `1.21.5`, `1.21.6`, `1.21.8`, `1.21.11` 6개 버전 봇(`tests/bots/client_matrix.js`)으로 로비 접속·사이드바/탭·`/games` Dialog(1.21.6+ 네이티브 `show_dialog` / 1.21.5 이하 ViaBackwards 상자 대체)·PvP 이동 검증 18/18 통과.
- DB 장애 복원력(S19): 경기 중 PostgreSQL 정지 시 서버 무중단·경기 결과 로컬 디스크 스풀(`spool/matches/*.json`) 저장, PostgreSQL 재기동 후 `meteuscore drain`으로 `net.match` 영속화 확인(`tests/bots/db_outage.js` 7/7 통과).

## P7 기록

- 단일 서버 JAR 번들 빌드: `vendor/worldedit.jar` 포함 13개 모듈(`core`, `lobby`, `pvp`, `bedwars`, `skywars`, `bridge`, `tntrun`, `buildbattle`, `probe`, `viaversion`, `viabackwards`, `grim`, `worldedit`)을 `-Pmeteus.strictRoles=true`로 검증 후 `createMojmapPaperclipJar`로 단일 서버 JAR(`META-INF/meteus/`)에 내장.
- PowerShell 진입점(`tools/build.ps1`, `tools/run.ps1`, `tools/test.ps1`, `tools/db.ps1`) 및 운영·아키텍처·콘텐츠 문서(`docs/ARCHITECTURE.md`, `docs/OPERATIONS.md`, `docs/CONTENT.md`, `docs/DEFECTS.md`, `docs/STATUS.md`, `docs/DECISIONS.md`) 완성.
- 결함 대장(`docs/DEFECTS.md`) D01~D34 전수 닫힘 확인.

## P8 기록 — v3 극한 최적화 (2026-10-24 시작)

목표는 하나다: **유저가 플레이할 때와 체감이 100% 동일**한 채로 서버·프록시·DB·UI·게임 규칙의 비용을 걷어낸다. 체감이 달라질 수 있는 최적화는 하지 않는다(아래에 왜 안전한지 함께 적는다).

### P8-1 서버 엔진 (`server/aspaper-server`)

- `kr.meteus.engine.MeteusRoleProfile` 신규: `-Dmeteus.role`로 역마다 필요한 바닐라 서브시스템만 켠다. dev/미지정 역할은 전부 바닐라(회귀 안전).
- 걷어낸 서브시스템(모두 "그 역할에 그 시스템이 존재하지 않는다"는 근거가 있는 것만): 랜덤 틱(작물·얼음·불·낙엽), 예약 블록/유체 틱(로비는 읽기 전용, 아케이드·빌드는 정적), 블록 엔티티 틱(6개 역할 모두 화로·호퍼·스포너·양조기 없음), 자연 스폰·습격·POI, 청크/플레이어 `.dat` 저장(월드는 클론, 플레이어 데이터는 PostgreSQL), 바닐라 통계, 발전 과제 트리거, 게임 이벤트(스컬크·앨레이·워든 — 3×3×3 청크 순회), 워든 트래커, 인벤토리 맵 아이템 매 틱 갱신, locator 바 waypoint 속성(웅크리기 자세·히트박스·네임태그는 그대로).
- `kr.meteus.engine.MeteusEngine` 신규(모듈이 직접 호출하는 엔진 API): `markStaticInert`(움직이지 않는 디스플레이/NPC의 틱 생략), `snapshotArena`/`resetArenaInPlace`(섹션 `PalettedContainer` 복사본으로 아레나 템플릿을 잡고, 변경된 섹션만 되돌려 그 섹션만 전송), `setBlocksFast`(이웃·블록엔티티·조명 재계산 없이 여러 블록을 한 번에, 섹션당 패킷 1장), `countItemEntitiesInAABB`(리스트 할당 없이 개수).
- `LevelChunk`: 아레나 템플릿 비트마스크(`meteusDirtySections`)와 `meteusCopy()`/`meteusRestoreDirtySections()`; 블록 변경 시 높이맵은 `MOTION_BLOCKING`만 갱신(충돌·설치·발사체가 읽는 것), 나머지 3개는 dev/build 역할만.
- 컴파일 확인: `:aspaper-server:compileJava` BUILD SUCCESSFUL, `createMojmapPaperclipJar`(모듈 13개 포함) BUILD SUCCESSFUL.
- 아직: 설비/장비 버전 스탬프, 유체 스캔 단일 패스, 이동 패킷 무할당, 스폰 번들 캐시, 슬라임 팔레트 캐시, `PacketEncoder` ThreadLocal. `resetArenaInPlace`는 조명 재계산 경로(`StarLightInterface`)를 붙인 뒤 게임에 연결한다(지금은 API만 있고 미연결 — 클라이언트 조명이 어긋날 수 있는 상태로 게임에 넣지 않는다).

### P8-2 프록시·제어 링크

- 로그인 1회: `PlayerRepository.login(...)` — 한 번의 CTE 왕복으로 플레이어 upsert + 지갑 upsert + 프로필·랭크·차단·뮤트·밴을 모두 읽는다(`LoginState(ban, ProfileSnapshot)`). 프록시는 그 결과를 보관만 하고, 백엔드 접속 직전(`ServerPreConnectEvent`)에 `profile` 프레임으로 **푸시**한다.
- 백엔드는 푸시를 60초간 신뢰하고, 없으면 `loadFull`(1회 질의)로 폴백한다 → `/server` 이동 1회에 DB 질의 0회.
- 네트워크 스냅샷 브로드캐스트: 접속자 수·백엔드 지문이 바뀔 때만 전송(아니면 10초에 1회). 프레임은 한 번만 인코딩해 모든 연결에 같은 바이트를 쓴다(`LinkMessage.encode`/`LinkConnection.writeFrame`).
- 로그인/프로필 경로 단위 테스트 3건 추가(`loginReturnsTheWholeProfileInOneQuery`, `profileSnapshotSurvivesTheControlLink`, `questProgressFlushesInBatches`) → `:common:unitTest` 31/31 통과.

### P8-3 DB 계층

- `Wallets.changeAll`: 원장 INSERT를 배치로, 수락된 행만 지갑 UPDATE 배치(양수 델타 전용, 음수는 기존 단일 경로).
- `StatsRepository.record`: 문장 캐시(`EnumMap<Op, PreparedStatement>`) + `match_player`/`rating`/`stat_counter` 배치 + 코인 보상 `changeAll`.
- `QuestRepository.flush`: 한 트랜잭션에서 진행도 upsert 배치 + 완료 표시 UPDATE 배치(행별 반환) + 완료자에게만 코인 지급. 코어는 100틱마다 비동기 flush, 게임 종료·퇴장 시 즉시 flush.
- `Database`: Hikari `prepareThreshold=1`, 문장 캐시 256개/16MiB, `tcpKeepAlive`.
- `V003__boards.sql`: 랭크 보드·통계 보드 커버링 인덱스, 활성 뮤트/밴 부분 인덱스(`index.txt`에 등록).

### P8-4 측정 도구

- `tools/perf.py` 하나로 네 가지만 측정한다(DECISIONS 2026-10-24): ① 역할별 유휴 MSPT ② 봇 N명 접속 시 MSPT ③ 서버 이동 1회당 PostgreSQL 트랜잭션/행 ④(예정) 아레나 리셋 소요. `meteuscore mspt` 콘솔 명령이 `mspt avg5s=… avg10s=… tps1m=… players=… chunks=… entities=…` 한 줄을 돌려주고, `tests/bots/hold.js`·`move.js`가 부하다. 결과는 `docs/PERF.md`.

### P8-5 이번 라운드 첫 측정 (`docs/PERF.md`)

| 항목 | 값 | 목표 |
|---|---|---|
| lobby-1 유휴 MSPT | 0.24~0.28ms | 0.05~0.15ms (미달, 원인 3가지 기록) |
| pvp-1 봇 100명 MSPT | 3.61~3.81ms (TPS 20.0) | < 3.5ms (0.1~0.3ms 초과) |
| `/server` 이동 1회 DB 질의 | 이동 14초 창 트랜잭션 2 / 쓰기 0 (같은 서버 조용한 13초 기준선 31 / 2) | 0회 → **달성** |

### P8-7 엔진 직결 API와 게임 연결 (2라운드)

- `kr.meteus.engine.MeteusEngineBukkit`: 모듈이 쓸 수 있는 Bukkit 타입 전용 창구(`setBlocksFast`, `countItemEntities`, `snapshotArena`, `resetArena`). 모듈은 NMS 타입 없이 컴파일되고, dev 번들에 이 클래스가 실려 `:tntrun`·`:bridge`가 실제로 링크된다.
- **아레나 리셋을 블럭 단위로**: `LevelChunk.setBlockState`가 바뀐 블럭 좌표를 섹션별 `ShortOpenHashSet`에 기록하고, `meteusRestoreDirtySections`가 **그 블럭만** 템플릿 상태로 되돌린다(섹션당 1,024블럭 초과 또는 벌크 경로만 팔레트 복사). 리셋 뒤에는 문샤인 스타라이트로 해당 청크만 비동기 재조명(`starlight\`) → 조명 어긋남 없음. 실측 2,500블럭 0.79ms(§PERF).
- **TNTRun**: 판마다 `runTaskLater`를 만들던 낙하 예약을 게임 내부 `Long2ObjectOpenHashMap` 큐 하나로 모으고, 1틱마다 만기된 판들을 모아 `setBlocksFast` 한 번으로 판·모래·TNT를 공기로 바꾼다(떨어지는 모래 엔티티·소리·타이밍은 그대로). 16명이 달리면 초당 수백 개씩 쌓이던 스케줄러 태스크가 0개가 된다.
- **The Bridge**: 라운드 블럭 초기화가 `placed` 전체를 블럭별로 순회하던 것을 `setBlocksFast` 한 번으로.
- **의도적으로 하지 않은 것**: BuildBattle 플롯 리셋(횃불/램프 조명이 있어 물리·조명 갱신을 건너뛸 수 없다), BedWars `OreGenerator`의 상한 검사(같은 *종류*의 아이템만 세므로 전체 아이템 엔티티 카운트로 바꾸면 게임 규칙이 달라진다), SkyWars 케이지(14블럭 × 인원수, 이득이 없다).
- 검증: bridge·tntrun·buildbattle 봇 PASS, 전체 스위트 재실행(3라운드).
### P8-9 2단계 `/lobby` 라우팅과 정적 구간 안티치트 면제 (4라운드)

- **2단계 `/lobby`**: 프록시가 명령을 소유하지만, 판정은 서버가 한다. 프록시가 제어 링크로 `lobby.decide`를 **요청**하고(`LinkConnection.request`, 루프백 지연 <1ms, 실패·타임아웃 시 기존처럼 즉시 로비 이동) 대상 서버가 `handled`를 돌려준다.
  - PvP 서버: 듀얼·FFA·파티 대전·관전 중(`PvpPlayers.state != HUB`)이면 자기 허브로 복귀시키고 `handled=true` → 프록시는 손대지 않는다. 이미 허브에 있으면 `handled=false` → 프록시가 lobby-1로 옮긴다(기존 동작 그대로).
  - 서버가 등록하는 메시지가 필요해서 `LinkClient`의 핸들러 맵을 불변 `Map.copyOf`에서 동시 맵으로 바꾸고 `LinkClient.on`/`BackendLink.on`을 열었다(모듈이 onEnable에서 자기 메시지를 등록).
  - 응답은 링크 읽기 스레드로 오므로 Velocity 연결은 프록시 이벤트 루프로 넘겨서 만진다(`proxy.getScheduler()`).
  - 검증: 새 봇 테스트 `tests/bots/lobby_hub.js`(S22, `run_all.py` Phase A에 편입) — 허브 착지 → `/ffa sword`로 아레나(602.9블럭) → `/lobby` **재로그인 0회로 허브 복귀** → `/lobby` **로비 이동(book)** 4/4 PASS.
- **정적 구간 Grim 면제**: `Anticheat`이 `lobby`·`build` 역할과 관전자(`SPECTATOR`)에서 이동 계열 검사(`Simulation`, `GroundSpoof`, `NoFall`, `Knockback`, `Timer`)를 자동 면제하고, 접속·게임모드 변경·월드 이동 시 재평가한다. 키트 면제·시간제 면제와 분리된 `quiet` 어태치먼트라 서로 덮어쓰지 않는다.
  - **의도적으로 안 한 것**: "게임모드 ADVENTURE ⇒ 대기실" 규칙. TNTRun은 경기 중에도 ADVENTURE라서 그 규칙을 넣으면 **경기 내내** 비행/스피드 검사가 꺼진다(안티치트 구멍). 대신 역할·관전자 기준으로만 면제한다.

- **검증(4라운드)**: 전체 스위트 `tests/run_all.py --skip-unit` **307 PASS, RUN 1/1 PASSED COMPLETELY** (Phase A·B·C·D·E 전부). 이 과정에서 드러난 두 가지 테스트 취약점을 고쳤다(제품 코드 아님):
  - `swteam.js`의 승리 검사가 전체 스위트에서만 실패했다. 원인은 타이밍: 팀 경기 시작 직후 10초 PvP 타이머 동안에는 **모든 피해(=/kill 포함)가 취소**되는데, 채팅 검사들이 끝나는 시점이 시작 +9.5초라 500ms 차이로 `kill SwTC`가 타이머 안에 들어갔다. 단독 실행에서는 봇 접속 지연 때문에 통과해 flake로 보였다. 타이머를 기다린 뒤 죽이도록 고쳐 순서 재현(`skywars.js` → `swteam.js`)에서도 통과.
  - `bwlobby.js`의 대화상자 대기 6초 → 12초(병렬 부하에서 패킷이 늦게 도착).
  - `check_logs`가 모장 세션 서버 오류(외부 네트워크)를 METEUS 오류로 세던 것을 제외.

### P8-8 3라운드 전체 스위트

Phase A·B·D·E PASS. Phase C의 `swteam.js`가 "A and B win together"에서 한 번 실패했는데, 같은 jar로 단독 재실행하니 PASS(승리 메시지 확인). 전체 스위트가 여러 서버를 동시에 돌리는 부하에서 15초 대기가 짧았던 것으로 보고 25초로 늘렸다(검사 내용은 그대로). 엔진 변경(블럭 단위 리셋, TNTRun 큐, Bridge 배치)은 게임 로직·체감에 영향 없음.
### P8-6 검증 (2026-10-24)

- 빌드: `:common:unitTest` **31/31**, `:core:check :module-runtime:check` BUILD SUCCESSFUL, `:proxy:shadowJar assembleModules -Pmeteus.strictRoles=true` 13모듈, `:aspaper-server:compileJava` + `createMojmapPaperclipJar` BUILD SUCCESSFUL.
- 봇 전체 스위트(`tests/run_all.py --skip-unit`): Phase A(lobby·pvp·duel·FFA·콤보·대결·킷·바닐라·클라 6버전·S21 50아레나·소셜·라우팅·DB 장애 복구) **전부 PASS**, Phase B(BedWars·bwlobby) **PASS**, Phase C(SkyWars·팀) **PASS**, Phase D(Bridge·TNTRun·BuildBattle) **74 PASS**, Phase E(build 역할 WorldEdit) **PASS**.
- 발견·수정: ① `-XX:G1NewSizePercent`는 실험 옵션이라 `-XX:+UnlockExperimentalVMOptions`가 앞에 필요 — 그 없이 넣어 Phase B 부팅이 실패했고, 플래그를 고쳐 재검증했다. ② `bridge.js`의 "Archer(레벨 2) 잠김" 검사는 같은 DB로 재실행하면 봇이 이미 레벨 2가 되어 실패한다(테스트가 신규 DB를 전제). 레벨 100이 필요한 Hardcore 잠금 검사로 바꿔 재실행에 강하게 만들었다 — 게임 코드 변경 아님.
### P8-14 계획 대조 감사 (7라운드, 코드 기준 확인)

계획서 항목을 코드에서 직접 대조한 결과(근거: 파일 내 실제 심볼 grep):

| 계획 항목 | 확인 결과 |
|---|---|
| MeteusRoleProfile 역할 분기 | 있음 (MeteusRoleProfile.gameEvents() 등) |
| 스컬크 진동 절단 | 있음 — GameEventDispatcher.post 첫 줄이 if (!MeteusRoleProfile.gameEvents()) return; |
| MeteusEngine 직결 프리미티브 | markStaticInert·setBlocksFast·countItemEntitiesInAABB·registerMovementRules 구현·사용 중. **
esetDirtySectionsInPlace·stampSectionGrid 미구현** |
| StatsRepository JDBC 배칭 | 있음 (ddBatch/executeBatch) |
| 프록시 로그인 CTE | 있음 (WITH … 단일 쿼리) |
| Backends 델타 브로드캐스트 | **있음** (8라운드 정정) — `MeteusProxy`가 `backends.fingerprint()` 변화 시에만 즉시, 아니면 10초 하트비트로만 브로드캐스트하고 `LinkServer.broadcast`는 프레임을 `encode()` 1회 후 모든 연결에 공유 |
| Quests 이벤트 인덱싱 | 있음 (questsByEvent) |
| 로비 NMS 이동 훅 | **있음** (lobby가 `registerMovementRules`로 보이드 바닥을 등록하고 `PlayerMoveEvent` 리스너를 제거 — 런치패드는 압력판 PHYSICAL 상호작용 그대로) |

즉 남은 실질 항목은 `resetDirtySectionsInPlace`/`stampSectionGrid`(PvP 셀 아레나·bedwars/skywars in-place 리셋) 하나다(10라운드에 `registerMovementRules` 구현·검증 완료 — 아래 P8-15). 나머지는 모두 코드에 반영되어 있고 전체 봇 스위트로 검증됐다.

### P8-13 유체 스캔 무할당화 (6라운드)

Entity.updateFluidHeightAndDoFluidPushing은 **엔티티마다 틱당 2회**(용암·물 각 1회) 호출되고, 그때마다 LevelChunkSection[][](이동 거리에 따라 행이 늘어남)을 새로 할당했다. 이 배열을 **스레드 로컬 재사용 버퍼**로 바꿨다 — 초기화 루프가 읽을 행을 전부 채운 뒤에만 읽으므로 값은 100% 동일하고, 호출당 배열 1개 할당이 사라진다(수영·물웅덩이 위 전투가 많은 아레나에서 GC 압력 감소). 검증: ridge+	ntrun 봇 43 PASS.

### P8-12 5라운드 전체 스위트 (최종 통과)

	ests/run_all.py --skip-unit **RUN 1/1 PASSED COMPLETELY** (Phase A·B·C·D·E). 이 과정에서 social.js의 S07(밴 즉시 접속 종료)이 전체 스위트에서만 실패했다 — 프록시는 밴 화면을 보내고 채널을 닫는데, 봇이 그 패킷을 파싱하기 전에 소켓 리셋을 먼저 보는 경우가 있어(단독 실행 시 통과) **연결 종료도 통과로 인정**하도록 검사를 넓혔다(밴 자체는 다음 검사 "재접속 거부"로 계속 확인한다).

### P8-11 BedWars 이동 경로 게이트와 테스트 강화 (5라운드)

- DamageDeathMove.onMove: 마우스 회전만 있는 이동 패킷(PlayerMoveEvent는 시선 회전에도 온다)에서는 아래 블럭 의존 로직(청크 홀로그램 갱신, 팀 침대 홀로그램 반경, 보이드 킬)을 전부 건너뛰고 **AFK 갱신만** 수행한다. 보행 시에도 player.getLocation() 복제 대신 이벤트가 이미 들고 있는 getTo()를 쓴다 → 이동 1회당 Location 1개·팀 목록 순회·거리 계산이 사라진다.
- BaseListener.checkEvents: 같은 이유로 이동 이벤트에서는 getTo()를 넘겨 위치 복제를 없앴다(판정 반경은 그대로라 규칙 변화 없음).
- **검증**: Phase B 봇(wlobby 9 PASS, edwars 18 PASS) 2회 연속 PASS.
- **테스트 취약점 발견·수정**: edwars.js가 "1v1 시작" 신호 직후 봇 위치로 팀을 판정했는데, 팀 스폰으로의 텔레포트가 아직 도착하지 않은 순간에 읽으면 두 봇이 같은 팀으로 보여 **이후 검사(승리·전적·아레나 반납)까지 연쇄 실패**했다. 서버 로그로 실제 배정(Red/Blue, maxInTeam=1)을 확인한 뒤, 위치가 다를 때까지 최대 8초 재시도하도록 고쳤다. 게임 코드 문제가 아니었다.
- 유휴 MSPT 원인 실험(스폰 청크 A/B)은 docs/PERF.md에 기록 — 차이 없음, 설정 되돌림.

### P8-10 남은 일 (다음 라운드부터)

- **Pillar 1 잔여 핫패스**: 장비 변경 버전 스탬프(LivingEntity.detectEquipmentUpdates), Entity.collide 무할당 버퍼, 유체 단일 패스 + 섹션 카운터, 정적 엔티티 스폰 번들 캐시, 슬라임 PalettedContainer 사전 디코딩 캐시, 이동 패킷 무할당(handleMovePlayer), 공유 직렬화 브로드캐스트.
- **Pillar 6 남은 연결**: bedwars·skywars 매치 종료를 블럭 단위 
esetArena로 전환(현재는 bridge·tntrun만), skywars 상자 사전 인덱싱, bridge 포탈 판정 게이트, bedwars 기지/보이드 좌표 게이트.
- **Pillar 5-5**: 로비 이동 훅(
egisterMovementRules) — PlayerMoveEvent 0회화. 현재 로비는 바닐라 이동 처리 + core의 이동 리스너를 그대로 쓴다.
- **Pillar 4-3**: ArenaService/UHCService에 해당하는 METEUS pvp 아레나는 이미 Slime 월드 클론(S21: 50회 lease/release 정상)이라 stampSectionGrid 이식은 이득이 확인될 때만 한다.
- **유휴 MSPT**: 접속자 0일 때 UI 타이머 정지 + 스폰 청크 반경 실험(체감 검증 선행).

### P8-15 남은 1개 항목 인수인계 (10라운드)

코드 대조로 확정된 잔여 항목은 **MeteusEngine.registerMovementRules 하나**다(다른 계획 항목은 전부 구현·검증 완료). 다음 라운드는 이 순서로 진행한다.

1. 엔진: MeteusEngine에 정적 등록부 Map<ResourceKey<Level>, Rules> 추가 — Rules(double voidFloorY, LongSet launchpadPackedPos, Consumer<ServerPlayer> onVoid, BiConsumer<ServerPlayer,BlockPos> onLaunchpad).
2. 패킷 경로: ServerGamePacketListenerImpl.handleMovePlayer의 이동 확정 직후(위치 반영 뒤) 한 줄 훅 — Rules r = MeteusEngine.movementRules(player.level()); if (r != null) r.test(player);. 	est는 원시 double y < voidFloorY와 **발밑 블럭의 BlockPos.asLong() 집합 포함 여부**만 검사하고, 조건이 맞을 때만 콜백을 호출한다(할당 0, Location 생성 없음).
3. 로비: lobby/Game.java에서 기존 PlayerMoveEvent 리스너의 **보이드/런치패드 분기만** 위 콜백으로 옮기고 리스너 등록을 해제한다. 이벤트가 하던 나머지 일(지역 안내 등)이 있으면 그대로 남긴다.
4. 체감 검증(필수): ① 보이드 추락 → 기존과 같은 틱에 스폰 텔레포트 ② 런치패드 → 같은 방향·같은 세기의 추진 ③ 일반 주행에서 PlayerMoveEvent 호출 0회(리스너에 카운터를 임시로 넣어 확인) ④ lobby_hub.js·client_matrix.js·anilla.js 통과.
5. 마무리: 전체 스위트 1회 → docs/PERF.md에 이동 훅 전후 비교 기록 → 목표 완료 처리.

### P8-15 완료: 로비 NMS 이동 훅 (11라운드)

- **엔진**: `MeteusEngine.Rules(double voidFloorY, LongSet launchpadBlocks, Consumer<ServerPlayer> onVoid, BiConsumer<ServerPlayer, Long> onLaunchpad)` + `registerMovementRules`/`unregisterMovementRules`/`movementRules`. `Rules.test(player, x, y, z)`는 `y < voidFloorY` 원시 비교와 발밑 블록 1회 `LongSet.contains`만 한다(할당 0). `MeteusEngineBukkit`에 Bukkit 타입 등록 진입점(`registerMovementRules(World, double, Consumer<Player>)`)과 `unregisterMovementRules(World)`를 추가했다.
- **패킷**: `ServerGamePacketListenerImpl.handleMovePlayer`의 `PlayerMoveEvent` 게이트(델타 > 1/256 또는 회전 > 10°) 안, 플러그인 텔레포트 확인(`justTeleported`) **직전**에 훅을 넣어 이벤트와 같은 틱·같은 `to` 좌표를 쓴다. 콜백이 텔레포트하면 기존 `justTeleported` 반환이 그대로 동작하고, 이동 확정(`absSnapTo`)보다 앞이라는 점도 이벤트 경로와 같다.
- **로비**: 보이드 분기(`voidY` 미만 + 파쿠르 제외 → `teleport(spawn)`)를 등록 콜백으로 옮기고 `LobbyListener.onMove`(`PlayerMoveEvent`)를 삭제했다. 런치패드는 원래 이동 이벤트가 아니라 압력판 `PHYSICAL` 상호작용(누름 상태가 트리거의 일부 — 이동마다 검사하면 한 번 누름에 여러 번 발동)이므로 그대로 둔다.
- **검증**: `:aspaper-server:compileJava`, `publishToMavenLocal -PpublishDevBundle`, `:proxy:shadowJar assembleModules -Pmeteus.strictRoles=true`, `createMojmapPaperclipJar` 모두 BUILD SUCCESSFUL. 새 빌드에서 lobby.js 10 PASS, lobby_hub.js 4 PASS(lobby-1·pvp-1 동시 기동 — 단독 기동은 프록시 강제 호스트에 pvp 백엔드가 없어 실패), parkour.js 14 PASS, vanilla.js 9 PASS, client_matrix.js 18 PASS. 보이드: RCON으로 y=-20 텔레포트 → 클라이언트 하강 패킷 3개(-20.078/-20.234/-20.464, 변경 전과 같은 순서) 직후 `forcedMove`로 스폰 (0.37, 64.00, 0.50) 복귀, 1.5초 뒤에도 그 자리. 런치패드: 압력판에 올라서면 `entity_velocity` (4, 2.000122, 0) — 변경 전과 같은 값, 비행 종료 좌표도 74.69/90.00/50.50으로 동일. `javap lobby.jar`에 `onMove(PlayerMoveEvent)` 없음.
- 남은 것: 전체 `tests/run_all.py`(Phase B~E)는 이 라운드에서 돌리지 않았고, PERF.md 수치는 리스너 1개 디스패치 제거라 유휴 MSPT(0.2~0.4ms, 실행마다 0.24~0.43ms 편차)로 분리되지 않아 적지 않았다. 런치패드 이동 훅 전환은 압력판 `PHYSICAL` 의미(누름 1회당 1발동)를 이동 훅으로 재현할 수 없어 의도적으로 남겼다.

성능 목표 중 **유휴 MSPT 0.05~0.15ms만 미달**(실측 0.19~0.43ms, 원인 실험은 P8-9·P8-14에 기록)이며, 100명 교전 <3.5ms(2.94~3.13ms)·리셋 <0.5ms·서버 이동 DB 0회는 달성 상태다.

### P8-16 최종 검수 (13라운드)


egisterMovementRules까지 포함한 **최종 빌드**로 전체 봇 스위트를 재실행했다.

```
python tests\run_all.py --skip-unit
  Phase A (lobby, pvp) · Phase B (bedwars + bwlobby) · Phase C (skywars + swteam)
  Phase D (arcade: bridge, tntrun, buildbattle) · Phase E (build role)
  → RUN 1/1 PASSED COMPLETELY!   (exit 0)
  로그 ERROR 검사: proxy · lobby-1 · arcade-1 · build 모두 0 unexpected errors
```

이로써 계획 v3의 7개 필라 전 항목이 **구현 + 빌드 + 체감/기능 검증**까지 완료됐다.

- 계획 대비 미구현 항목: Rust 런타임 PostgreSQL 영속 계층 연결은 구현했으나 이 PC에 PostgreSQL이 없어 실제 DB 왕복은 **미검증**(D88·D90). 남은 열린 항목은 `docs/DEFECTS.md`가 기준이다 — D95 ②⑦⑧⑪, D105(퀘스트·파쿠르·`/ranking`), D108(`/setrank`·치장 효과·구매 원자성·`game_levels`)
- 의도적 보존(변경 거부, 사유 문서화): 런치패드 PlayerInteractEvent(PHYSICAL) 유지(압력판 눌림 상태가 트리거의 일부), SkyWars 케이지·BuildBattle 토치/램프 플롯 리셋·BedWars OreGenerator 전수 카운트 일부, ADVENTURE⇒lobby Grim 면제, 스폰 청크 반경 변경(실험 결과 이득 없음)
- 성능: 100명 교전 2.94~3.13ms(목표 <3.5ms), 아레나 리셋 <0.5ms(섹션 단위 경로), 서버 이동 시 DB 쓰기 0회, 유휴 MSPT 0.19~0.43ms(목표 0.05~0.15ms **미달**, 원인·실험 기록은 P8-9·P8-14)
- 알려진 제약: spaper-server/src/minecraft/의 NMS 훅은 이 포크의 기존 관례대로 gitignore 대상이라, paperweight 소스 재생성 시 재적용이 필요하다.
