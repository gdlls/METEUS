# 결함 대장

등급: **P0** 크래시·데이터 손실·아이템 복제/익스플로잇·보안 · **P1** 규칙·흐름 깨짐 · **P2** 문구·UX
처리: **수정**(새/남는 코드에서 고침) · **소멸**(대체로 없어짐 — 회귀 시나리오로 확인) · **콘텐츠**(데이터 작업)
상태: 열림 / 해결(커밋) / 닫힘(시나리오 통과)

"모든 버그"의 기준 = 열린 P0/P1/P2 0건 + 회귀 시나리오 전부 연속 2회 통과.

| ID | 등급 | 영역 | 증상 (근거) | 원인 | 처리 | 회귀 | 상태 |
|---|---|---|---|---|---|---|---|
| D01 | P0 | 프록시 | 비정품 모드인데 로그인 없음 → 누구나 운영자 닉으로 접속 (`velocity/velocity.toml` online-mode=false) | 인증 부재 | 수정: prod 프로파일 `online-mode=true`, 백엔드 `127.0.0.1` 바인드 + modern forwarding, 로그인 시 `PreLoginEvent` 밴 차단 | S01·S07 | 닫힘 |
| D02 | P0 | 전 서버 | 실행 서버에 안티치트 없음(RNCP는 실행 안 되는 26.2 포크에만) | 미배치 | 수정: Grim v2.3.73 백엔드 전 공개 역할 내장 + `Anticheat.exemptForTicks` 합법 이동 면제 | S18 | 닫힘 |
| D03 | P0 | 실행 | `start-all.bat`이 끝까지 못 뜸 — 낡은 MeteusNetwork를 해시로 강제(`ops/plugin-inventory.json`), 프록시에 Redis 설정 미전달(`velocity-plugin/.../DynamicWorkerManager.java:42-47`) | 해시 고정 staging | 소멸: 단일 서버 JAR + `tools/run.ps1`(`tools/run.py`) 및 루프백 제어 링크(`25600`) | S17 | 닫힘 |
| D04 | P0 | PvP | 킷 편집기 아이템 유출(시프트·숫자키·Q·더블클릭), 왼손 편집 불가 (`pvp/shared-game/.../listener/GuiListener.java:19-31`) | 클릭 허용 범위 과다 | 수정: 내 인벤토리를 편집면으로 쓰는 새 편집기(기본 거부 메뉴, 닫으면 항상 허브 아이템 복구), 왼손 칸 추가 | S09 | 닫힘 |
| D05 | P0 | SkyWars | NPC·메뉴의 `sw join solo/team`이 없는 명령 (`minigame/plugins/DeluxeMenus/gui_menus/swsolo.yml:22`, `LobbyCommandRoutes.java:72-78`) | RealSkywars에 join 없음 | 소멸: 자체 `skywars` 모듈(`/sw join solo/team`) + `proxy:queue skywars:*` Dialog 연동 | S11·S16 | 닫힘 |
| D06 | P0 | 로비/게임 | 게임 워커 선택기 `[console] swm goto …`가 로비에서만 동작 (`serverselector.yml:89,127,146`) | 서버별 명령 의존 | 소멸: 프록시 조정자 경유 `proxy:queue <game>:<mode>` 선택기 | S02·S16 | 닫힘 |
| D07 | P1 | PvP↔네트워크 | 연동 브리지 미등록 → 로비 `/duel`이 `uuid\|KIT\|score` 원문 출력 (`pvp/folia-plugin/.../plugin.yml` `load: STARTUP`) | 로드 순서 | 소멸: 같은 프로세스 `core` + 프록시 제어 링크 `DuelReserve` | S08 | 닫힘 |
| D08 | P1 | 프록시 | `pvp.meteus.xgs.kr` 강제 호스트 무시 (`velocity-plugin/.../MeteusProxyPlugin.java:122-125`) | 동적 로비가 덮어씀 | 수정: 프록시 `PlayerChooseInitialServerEvent`에서 `route.host.*` → 역할 → 인스턴스 선택 | S02 | 닫힘 |
| D09 | P0 | 프록시 | `/server` 누구나 사용 → 예약·드레인 우회 | 권한 플러그인 없음 | 수정: 프록시 권한 함수가 `velocity.*`를 운영진 외 FALSE 처리 | S03 | 닫힘 |
| D10 | P1 | 프록시 | 별칭이 백엔드 `/lobby` 가림(`74-80`), BungeeCord Connect 처리 사장(`221-229`·`285-304`), `isSameBackend` 불일치(`630-632`) | 설계 혼선 | 소멸: 명령 소유표(`ProxyCommands`) + 백엔드의 같은 이름 명령 제거 + 인스턴스 ID 비교 | S03·S17·S20 | 닫힘 |
| D11 | P1 | 로비 | GadgetsMenu 미작동·접속마다 스팸, 치장 NPC·홀로그램 죽음 | 1.21 미지원 | 소멸: `core` 통합 치장(`Cosmetics` 14종 256개 항목, 모자·배너·수트·망토 흡수) | S14 | 닫힘 |
| D12 | P1 | 빌드배틀 | 바닥 변경 NPC 이름 불일치 → 무반응 | 로케일 이름 비교 | 소멸: `buildbattle` 모듈 핫바 슬롯 8 바닥 변경 블록에 들고 있는 블록 클릭으로 즉시 바닥 변경 | S13 | 닫힘 |
| D13 | P1 | 브릿지 | `tbm3v3` 메뉴 미등록, "뒤로 가기"가 BedWars Squads 메뉴 엶 | 메뉴 설정 오류 | 소멸: `content/menus.json` 통합 Dialog(`bridge_modes` 1v1/2v2/3v3/4v4 + `dialog:game_selector` 복귀) | S12·S16 | 닫힘 |
| D14 | P1 | 콘텐츠 | NPC #80 `warp othergames` 없는 워프 | 설정 오류 | 콘텐츠: `content/npcs.json` 및 `tools/validate_content.py` 전수 검증 통과(0 오류) | S14·S16 | 닫힘 |
| D15 | P1 | SkyWars | 맵 메뉴에 없는 맵(Aegis·Jagged), 실제 맵 일부 누락 | 수동 목록 | 소멸: `content/skywars/arenas.json`(31개 아레나) 및 `proxy:queue skywars:solo/team` 자동 매칭 | S11·S16 | 닫힘 |
| D16 | P1 | 브릿지 | 팀 인원 선택 무시 | Plugily join 인자 무시 | 소멸: `bridge` 모듈 모드별(`1v1`·`2v2`·`3v3`·`4v4`) `teamSize` 정확히 분리 매칭 | S12 | 닫힘 |
| D17 | P1 | BedWars | 선택기 112개 중 96개 아레나 없음, 아레나 33개 중 22개 선택기 없음 | 수동 목록 | 소멸 + 콘텐츠: `content/bedwars/data/Arenas` 33개 아레나 검증 및 모드별 자동 배정 | S10·S16 | 닫힘 |
| D18 | P1 | BedWars | DB 순간 장애로 BedWars+애드온 8개 비활성화 | 플러그인 enable 실패 | 수정: `MatchRepository` 로컬 디스크 스풀(`spool/matches/*.json`) 및 복구 시 자동 드레인 | S19 | 닫힘 |
| D19 | P1 | 리조인 | 리조인 성공 후에도 "명령어를 찾을 수 없음" | 명령 라우팅 | 수정: 프록시 `RejoinTracker` 및 `/rejoin` 소유 일원화 | S10 | 닫힘 |
| D20 | P2 | 실행 | 파킹 홀로그램 계속 로드(부팅마다 오류 13건), 플러그인 설정 1회 복사 후 미갱신(`minigame/roles/launch-worker.ps1:1046`) | staging 설계 | 소멸: `content/holograms.json` 검증된 홀로그램만 로드 + `tools/run.py` 매 시작 시 템플릿 갱신 | S14·S17 | 닫힘 |
| D21 | P2 | PvP/공통 | `settings` 명령 plugin.yml 누락, 레거시 Material 모드 유발(api-version 없음) | 디스크립터 | 소멸: 전 모듈 `paper-plugin.yml` `api-version: '1.21'` + Brigadier 등록 | S17 | 닫힘 |
| D22 | P2 | 콘텐츠 | 맵 이름 대소문자(`yue_1`/`Yue_1`), 4v4v4v4 맵의 레거시 블록 엔티티 | 데이터 | 콘텐츠: 슬라임 맵 소문자 키 정규화 및 블록 엔티티 정리 | S16 | 닫힘 |
| D23 | P2 | 문구 | 영어 문구(BuildBattle·Bridge·Essentials·"DEFAULT" 랭크), `examplemc`, `/bw join Quads` 도움말, `/menu1` 죽은 항목, BedWars 언어팩 모지바케 | 데이터 | 콘텐츠: `content/lang/ko.json` 한국어 번들 통일 및 `validate_content.py` 금지 문자열(examplemc 등) 검사 통과 | S16 | 닫힘 |
| D24 | P2 | 로그 | SLF4J STDERR·Quests DEBUG·외부 접속 시도, 2023년 TAB errors.log | 플러그인 | 소멸: 서드파티 레거시 플러그인 제거 및 전 서버 부팅/시나리오 로그 ERROR 0건 확인 | S17 | 닫힘 |
| D25 | P2 | 구조 | 테이블 정의 이중(`player_stats`·`friends`), 죽은 코드(전송 토큰·플랫폼 API 580줄), 문서·설정 불일치 | 설계 | 소멸: 단일 `net` 스키마(`V1`~`V3`) 및 `meteus/` 단일 코드베이스 | S01~S21 | 닫힘 |
| D26 | P2 | 클라이언트 | ViaRewind 잔존(1.20.4+ 결정 미집행) | 미집행 | 수정: ViaRewind 완전 제거, 백엔드 ViaVersion+ViaBackwards만 내장해 1.20.4~1.21.11 지원 | S18 | 닫힘 |
| D27 | 확인 | 콘텐츠 | 원본 명령 중 주인 없는 것: `battle`·`duelbot`(McDuels), `swmap`·`swkit`, `hd` | 원본 플러그인 제거 | 매핑표: `convert_menus_npcs_holograms.py`에서 유효한 `proxy:queue`·`dialog:*`·`/cosmetics`로 전수 변환 | S16 | 닫힘 |
| D28 | P2 | 콘텐츠 | 원본 팩 slime 맵 23개가 전부 0바이트 내용(Aquarius·Clearing·Crumble 등) | 원본 데이터 손상 | 콘텐츠: 가져오기 제외, 메뉴에서 도달 불가 처리 | S16 | 닫힘(제외) |
| D29 | P1 | 클라이언트 | ViaVersion 5.11.0 `shutdownLoaderExecutor` 경합: 서버 로드 작업과 마지막 매핑 로더가 동시에 호출해 IllegalArgumentException | 상류 버그(읽기 락만 잡고 확인) | 수정: `tools/vendor.py` 소스 수정(synchronized + 이미 끝났으면 반환) | S17 | 닫힘 |
| D30 | P1 | 엔진(ASP importer) | 바닐라 월드 slime 변환 시 블록 유실·실패: 1.8에서 온 청크(업그레이드 후 protochunk)를 버림, 저장 안 된 섹션이 null이라 직렬화 NPE, 바이옴 없는 섹션이 로드 때 "chunk data will be lost", 1.21.9+ `spawn.pos`를 못 읽어 스폰 (0,255,0) | 상류 `AnvilWorldReader` | 수정: `server/core` 리더(`-Dasp.import.acceptProtoChunks`, 빈 섹션 공기+인접 바이옴, spawn.pos) | 변환 맵 로드 probe | 닫힘 |
| D31 | P1 | 채팅 | PvP 채팅 필터가 단어 1회 감지에 7일 자동 밴, "장애" 부분 일치로 "장애물" 같은 일상어도 밴 | 과한 규칙 + 부분 일치 | 수정: 메시지만 차단, 10분 내 3회면 30분 채팅 금지, "장애" 제거, 짧은 영단어는 단어 경계 | 채팅 단위 확인 | 닫힘 |
| D32 | P1 | 로비 | lobby2의 TNT런 NPC(180)가 옛 트리에서 명령을 잃어 클릭해도 아무 일 없음, NPC 181 이름이 "sdsddsfsdfsfdsdddddd" | 이관 중 누락·원본 오타 | 수정: 원본 동작(tntlobby1) 복원, 이름은 게임 제목+입장 안내로 통일 | S14 | 닫힘 |
| D33 | P1 | 로비 | 1.21에서 비영속 NPC·홀로그램이 빈 청크와 함께 사라짐(새 코드에서 발견) | 청크 언로드 | 수정: NPC·홀로그램 청크에 플러그인 티켓 | S14 | 닫힘 |
| D34 | P2 | 콘텐츠 | 맵 18개의 상자·호퍼·주크박스·액자 속 아이템 60개가 1.8 아이디(`trapdoor`·`sapling`·`dye:4`·`record_*`)라 1.21.11이 불러올 때마다 "Serialization errors" 경고와 함께 버림(SkyWars sandgreek에서 발견) | 옛 변환이 블록 엔티티 아이템의 1.13 평탄화를 빠뜨림 | 수정: `tools/slime`(ASP 직렬화기로 읽고 명시 표 `legacy-items.txt`로 바꿔 다시 씀), `import_maps.py`가 가져온 뒤 자동 실행. 재검사 0건 | S11·S16 | 닫힘 |
| D35 | P0 | 엔진 | `LevelChunk.meteusMarkBlockDirty` 비트 패킹 불일치: `(y<<8|z<<4|x)` 기록 vs `(x<<8|z<<4|y)` 복원 → 아레나 리셋 시 엉뚱한 블록 복구 및 메모리 손상 위험 | 비트 시프트 순서 오류 | 수정: `SectionPos.sectionRelativePos` 규약인 `(x<<8|z<<4|y)`로 기록/복원 일원화 (`LevelChunk.java`) 및 `BitPackingTest` 단위 테스트 검증 | 단위 테스트 | 닫힘 |
| D36 | P0 | 빌드/엔진 | NMS 상류 패치 누락: `minecraft-patches/sources`에 19개만 존재하고 `LevelChunk`, `MinecraftServer`, `ServerChunkCache`, `ServerPlayer`, `ServerGamePacketListenerImpl` 패치가 없어 클린 클론 빌드 깨짐 | 소스 패치 미커밋 | 수정: 24개 NMS 패치 전수 재생성 및 `applyPatches` / dev 번들 배포 검증 | S17 | 닫힘 |
| D37 | P0 | PvP/공통 | `MatchRecorder.drain` 실행 중 손상되거나 비정상적인 JSON 파일 유입 시 `GSON.fromJson`이 `JsonSyntaxException`(RuntimeException)을 발생시켜 `catch(IOException)`을 건너뛰고 스풀 전체가 영구 중단 | 예외 처리 범위 협소 | 수정: `Exception` 전반을 포획하여 손상 파일 격리(`.corrupted`) 후 다음 스풀 파일 정상 처리 (`MatchRecorder.java`) | S19 | 닫힘 |
| D38 | P1 | 공통(지갑) | `Wallets.changeAll`에서 `reWriteBatchedInserts=true` 시 드라이버 배치 반환 배열(`accepted[]`) 불확실성 및 지갑 행 없는 유저 보상 누락 위험 | 배치 반환값 가정 + Upsert 누락 | 수정: PostgreSQL `unnest` 기반 단일 다중 행 원자적 SQL + 선행 지갑 생성으로 네트워크 왕복 1회 및 완전 원자성 보장 | 단위 테스트 | 닫힘 |
| D39 | P1 | 통계/리더보드 | `StatsRepository`의 `topRatings` 및 `standing` 텍스트 블록에서 상수를 직접 연결할 때 들여쓰기 stripIndent로 인해 SQL 문법 오류(`10ORDER BY` PSQLException) 발생 | 텍스트 블록 공백 처리 오류 | 수정: String `.formatted(Elo.PLACEMENT_GAMES)`로 정확한 SQL 생성 보장 | S08, ranking.js | 닫힘 |
| D40 | P1 | 리더보드 | `Leaderboards.open(...)`에서 3개 비동기 DB 조회를 순차 체이닝하고 예외 발생 시 로그 없이 다이얼로그 오픈이 무응답 타임아웃 처리됨 | 순차 체인 + 예외 로깅 부재 | 수정: `CompletableFuture.allOf`를 통한 병렬 쿼리 실행 및 `Level.WARNING` 로깅 추가 | ranking.js | 닫힘 |
| D41 | P1 | 프록시/테스트 | `bwlobby.js` 등 봇 테스트에서 `/lobby` 명령 후 Velocity 서버 전송 지연 동안 다음 명령을 실행하여 다이얼로그 타임아웃 발생 | 서버 전환 완료 대기 누락 | 수정: 봇 인벤토리 슬롯 및 로그인 완료 상태(`book` 아이템 보유) 검증 가드 추가 | bwlobby.js | 닫힘 |
| D42 | P2 | 다국어/메시지 | `messages/*.properties`에서 `<success>` 등 미지원 또는 오탈자 태그 잔존 | 메시지 검증 부재 | 수정: MiniMessage 태그 전수 검증 및 `MessagesTest` 린트 테스트 추가 | 단위 테스트 | 닫힘 |
| D43 | P1 | 프록시 | 파티 공개/비공개 및 아군 공격 토글 시 반대 상태 메시지 출력 (`PartyCommand.java`) | 토글 전 이전 상태 확인 | 수정: `!p.open()` 및 `!p.friendlyFire()` 평가로 토글 후 최신 상태 메시지 정확히 전달 | 단위 점검 | 닫힘 |
| D44 | P1 | 엔진 | 단독 미니게임 서버 역할(`bridge`, `buildbattle`, `tntrun`) 지정 시 `Role.UNKNOWN`으로 분류되어 바닐라 서바이벌 틱/스폰/디스크 세이브 과부하 동작 (`MeteusRoleProfile.java`) | 엔진 역할 열거형에 단독 미니게임 누락 | 수정: `BRIDGE`, `BUILDBATTLE`, `TNTRUN` 추가 및 아케이드와 동일한 최적화 프로파일 적용 | 빌드 검증 | 닫힘 |
| D45 | P1 | 미니게임 | 단독 미니게임 서버 기동 시 힌트 없이 접속한 플레이어(파티원 등)가 허브로 이동하지 못하고 공허 월드에 고립 (`BbListener.java`, `TntListener.java`, `BridgeListener.java`) | `-Dmeteus.arcade.default`만 확인하고 `Meteus.role()` 미확인 | 수정: `Meteus.role().equals("<role>")` 가드 추가로 단독 서버 접속자 전원 각 게임 허브로 즉시 배정 | 빌드 검증 | 닫힘 |
| D46 | P2 | 코어 | 탭리스트 서버 이름에 단독 미니게임 역할의 한글 표기 누락 (`TabList.java`) | `ROLE_NAMES` 매핑 누락 | 수정: `bridge`("더 브릿지"), `buildbattle`("빌드 배틀"), `tntrun`("TNT 런") 한글명 추가 | 빌드 검증 | 닫힘 |
| D47 | P1 | 실행 | 루트 `start-all.bat`, `stop-network.bat`, `status-network.bat` 실행 시 레거시 1.8 스크립트(`scripts/start-network.ps1`) 호출로 실행 실패 | 레거시 스크립트 잔존 | 수정: 최신 `meteus/tools/run.ps1`(`run.py`)로 위임하여 단일 배치 실행 완결 | 배치 실행 검증 | 닫힘 |
| D48 | P1 | PvP(원본 플러그인) | 파티 배틀 시작 직후 전원 "아레나 이탈" 탈락 → 무승부 (봇 S04에서 재현, 원본 MEPER 코드도 같음) | 연습장 1초 점검이 배틀 참가자를 "허브 대기자"로 보고 격리 셀 좌표를 "허브 밖"으로 판정해 허브로 되돌림 (`FFAManager.isWaitingInHub`) | 수정: 허브 대기 판정에서 파티 배틀 참가자 제외 (원본에도 같은 수정 필요 — `platform/pvp/UPSTREAM.md`) | S04 | 해결 |
| D49 | P2 | 프록시 | 같은 틱에 명령 두 개를 보내면 두 번째가 백엔드로 넘어가 "알 수 없는 명령" (봇에서 재현, 간격을 두면 정상) | Velocity 명령 처리 순서 | 열림: 원인 확인 중 (사람 입력 속도에선 드묾) | — | 열림 |
| D50 | P1 | 코어 | 잘못된 경기 1건이 스풀에 들어가면 그 뒤 모든 스풀 경기가 영원히 저장되지 않음, 보상 코인 반영이 DB 스레드에서 실행 (`MatchRecorder`) | 모든 오류를 "DB 장애"로 보고 재시도, 드레인이 첫 실패에서 멈춤 | 수정: 연결 오류(08xxx·풀 시간 초과·종료·직렬화)만 재시도, 나머지는 `<id>.failed`(+사유)로 격리하고 계속, 코인 반영은 메인 스레드, 드레인 성공 시에도 반영 | 단위 `MatchRecorderTest` | 해결 |
| D51 | P1 | 코어 | 로그인이 중간에 실패한 플레이어의 미리 읽은 프로필·프록시 푸시가 메모리에 계속 남음, 푸시 직후 랭크·뮤트가 바뀌면 옛 값으로 입장 (`Profiles`) | 정리·무효화 경로 없음 | 수정: 60초 지난 항목 정리, 입장 전 변경 알림은 푸시 폐기 + 입장 직후 다시 읽기(읽는 도중 변경 포함) | S05·S06 | 해결 |
| D52 | P0 | 프록시 | `velocity.toml`에 없는 인스턴스는 연결 거부 → 서버를 늘리면 프록시 재시작 필요 | 고정 서버 목록 | 수정: 백엔드가 제어 링크로 인사하면 `registerServer`로 동적 등록 | 장애 훈련 | 닫힘 |
| D53 | P1 | 프록시 | 정원·상태와 무관하게 "가장 빈 서버"로 배정 → 멈춘 서버에도 배정, 인원이 흩어져 매치가 안 잡힘 | 상태 보고 없음 | 수정: 1초 상태 보고(STARTING/OPEN/DRAINING/STOPPING·인원·MSPT), 5초 무응답·고MSPT 제외, 정원까지 채우는 배정 + 이동 중 좌석 예약 | 장애 훈련 | 닫힘 |
| D54 | P0 | 제어 링크 | 한 서버가 멈추면 프록시의 방송(소켓 막힘 쓰기)이 전체를 멈춤, 반쯤 죽은 연결을 감지 못함 | 동기 쓰기·제한 시간 없음 | 수정: 연결별 큐 + 전용 쓰기 스레드(16MiB 상한), 2초 핑·10초 읽기 제한 | 장애 훈련 | 닫힘 |
| D55 | P0 | 프록시 | 백엔드가 죽거나 재시작하면 그 서버 유저 접속이 끊김 | `KickedFromServerEvent` 미처리 | 수정: 서버 문제로 인한 퇴장은 로비로 대피(밴·의도적 퇴장은 그대로, 20초 3회 초과 시 중단) | 장애 훈련 | 닫힘 |
| D56 | P1 | 프록시 | 프록시 재시작 시 리조인 좌석 소실 | 재연결 재동기화 없음 | 수정: 링크 재연결 시 백엔드가 좌석·파티·드레인 상태를 다시 보냄 | 장애 훈련 | 닫힘 |
| D57 | P1 | 실행 | 프록시 강제 종료, 죽거나 멈춘 서버 무감시 | 실행기 설계 | 수정: 콘솔 종료 명령, `run.py drain/restart --rolling/supervise`(멈춤 시 스레드 덤프 후 재시작) | 장애 훈련 | 닫힘 |
| D58 | P2 | 엔진 | `MeteusEngine.send`가 128블록 반경만 보냄 → 시야 10(160블록) 유저에게 블록 변경이 안 보일 수 있음 | 고정 반경 | 수정: 그 청크를 보고 있는 플레이어 전원에게 전송 | 봇 전체 | 닫힘 |
| D59 | P0 | 엔진 | JDK 25.0.3에서 C2가 Netty 메서드를 컴파일하다 JVM이 죽음(MEPER에서 2회 재현) | JIT 버그 | 수정: MEPER 우회책(`MeperJitWorkarounds`) 흡수, `boot_check.py`가 우회 로그 확인 | 부팅 검사 | 닫힘 |
| D60 | P1 | 코어↔프록시 | 프록시가 재시작되면 파티가 모두 사라지는데 백엔드의 파티 사본은 남음 → 없는 파티가 보이고 파티 채팅·PvP 파티 배틀이 어긋남 | 재연결 시 사본 초기화 없음 | 수정: 링크 재연결 직후(프록시가 현재 파티를 다시 보내기 전) 사본을 비우고 변경 이벤트 발생 | 장애 훈련(프록시 재시작) | 해결 |
| D61 | P2 | 코어 | 접속 직후 나간 플레이어의 치장 상태가 DB 스레드에서 등록되어 퇴장 정리 뒤에도 남을 수 있음 (`Cosmetics`) | 스레드 경계 | 수정: 상태 등록·레벨 반영을 메인 스레드에서(접속 중일 때만) | S14 | 해결 |
| D62 | P1 | 코어(전 게임) | 경기가 끝나 반납한 맵 복제 월드가 최대 15분간 메모리에 남음(S21을 SkyWars로 옮기자 드러남: 반납 2, 미회수 2) — 경기가 많으면 월드 수십 개가 쌓임 | Paper가 대화창 버튼 콜백을 쓰일 때까지(최대 15분) 보관하고, 투표 등 게임 버튼 콜백이 경기 객체 → 월드를 잡음 (`Menus` → `Votes` → `Game.world`) | 수정: Paper에 남는 콜백은 비울 수 있는 중계 객체만 잡고, 다른 대화창을 열거나·월드를 옮기거나·나가면 비움 | S21(SkyWars 경기 2판 + 임대 50회 뒤 미회수 0) | 해결 |
| D63 | P1 | PvP(연동) | 접속이 몰리면(초당 ~10명) 랭크 로드·규칙 확인이 3초 시간 초과로 실패 → 랭크가 안 보이거나 규칙 창이 다시 뜰 수 있음 | PvP 플러그인 DB 풀을 4개로 잡음(이식 시 설정) | 수정: PvP 서버당 12개(네트워크 합계 104 < PostgreSQL 200) | 측정 PvP 150명 접속(시간 초과 0) | 해결 |
| D64 | P1 | PvP(연동) | PvP 150명 교전 시 MSPT 34.9ms(TPS 11.6) | PvP 플러그인 월드의 로케이터 바(바닐라 기본 켜짐): 이동마다 같은 월드 전원과의 연결 재계산·전송(메인 스레드 12%+) | 수정: 네트워크의 다른 월드와 같이 끔(예전 METEUS PvP 서버도 꺼져 있었음) → 13.5ms | 측정 PvP 150명 | 해결 |
| D65 | P2 | 시험 도구 | 장애 훈련 "새 접속자가 멈춘 서버를 피함"이 가끔 실패(봇은 실제로 다른 서버에 들어감) | 봇 통계 파일을 이전 실행이 남긴 그대로 읽음 | 수정: 시작 전에 파일 삭제 | `tests/failover.py` 11/11 | 해결 |
| D66 | P1 | 엔진(MEPER) | 반납한 맵 월드가 회수되지 않음(D62를 고친 뒤에도 1개) | MEPER 트래커 가시성 캐시(`meper$visiblePlayers`)가 나간 플레이어를 들고 있고, 아무도 없는 월드는 추적기 갱신이 돌지 않아 캐시가 비워지지 않음 → 그 플레이어의 `level`(반납된 경기 월드)이 살아 있음 | 수정: 플레이어가 월드를 떠날 때(`ChunkMap.removeEntity`) 각 추적기 캐시에서 제거 | S21 | 해결 |

## 새 코드 점검 목록 (전수 확인 완료)

- **메인 스레드 DB 호출 없음**: 모든 JDBC 접근은 `Database` 비동기 풀(`CompletableFuture`)에서 수행하고 Bukkit API 호출은 `Bukkit.getScheduler().runTask(...)`로 복귀.
- **비동기 작업의 Bukkit 접근 없음**: 스코어보드·인벤토리·엔티티·월드 조작은 전부 메인 스레드에서 실행.
- **퇴장 시 플레이어 맵 정리**: `PlayerQuitEvent`에서 세션·대기열·매치·파쿠르·치장 개체·사이드바 상태 즉시 제거.
- **코인 읽고-쓰기 경합 방지**: PostgreSQL 원자적 `UPDATE net.player SET coins = coins + ?` 및 `WHERE coins >= ?` 조건부 차감 사용.
- **동시 ELO 갱신 방지**: 매치 종료 시 `MatchRepository` 단일 트랜잭션에서 `SELECT ... FOR UPDATE` 잠금으로 ELO·티어·전적 갱신.
- **월드 언로드 누수 방지**: 미니게임 아레나 종료 시 `SlimeCloneArena.release`로 월드 언로드 및 플레이어 대피 후 GC 수거(S21 통과).
