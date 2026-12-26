# METEUS 아키텍처 (`ARCHITECTURE.md`)

## 1. 개요

METEUS v7은 기존 Velocity 프록시 + ASP 1.21.11 JVM 18대 + ViaVersion/ViaBackwards + Grim + WorldEdit 구성을 **단일 Rust 바이너리(`meteus`)** 하나로 통합한 마인크래프트 네트워크다.

- **전투·물리·엔진 기준**: 내부 id·데이터 표준은 `Minecraft 26.4.1`(프로토콜 `779`), 전투·물리 규칙은 `1.21.11`에서 이식한 그대로이고 월드 파일은 1.21.11(데이터 버전 `4671`) 이름을 쓴다. 틱 순서(`ServerLevel`), Paper 넉백·채굴 벽시계 진행·상호작용·유체·폭발·엔드 밖 엔더 드래곤 AI를 1:1 이식.
- **클라이언트 호환 (`765..=779`)**: `mc-proto`가 연결별 프로토콜 버전을 기억해 직접 인코딩/디코딩하고, `mc-data::via`가 13단계 ViaBackwards NBT 매핑(`data/via/viabackwards/mappings-*.nbt`)으로 블록 상태·아이템·엔티티·사운드·파티클을 대체 변환한다(`1.20.3/1.20.4` ~ `26.4.1`).
- **단일 프로세스 통합**:
  - 접속 수락·Mojang 인증·AES-CFB8 다중 연결 암호화·libdeflate 압축(`meteus-net`)과 전역 허브(`meteus-hub`) 및 게임 월드 인스턴스(`meteus-sim`)가 같은 프로세스에서 동작한다.
  - 서버 이동은 프록시 재연결 없이 프로세스 내부 `Attached -> Detaching -> Attaching` 상태 기계와 `ClientMirror` 초기화로 처리하며, 전역 엔티티 ID와 차원 키 교대 전송을 사용한다.
- **영속 저장소**: PostgreSQL 단일 스키마(`platform-db`, 기본 스키마 `net`) + 로컬 디스크 스풀(`MatchRecorder` 재시도·손상 파일 격리). 서버는 `METEUS_DATABASE_URL`(우선) 또는 `METEUS_DB_HOST`/`_PORT`/`_USER`/`_PASSWORD`/`_NAME`/`_SCHEMA`로 설정되며 기동 시 `Db::connect` → `migrate` → `Db::check(RUNTIME_SQL)` → `start_writer(data_dir/spool/platform-writes.jsonl)` 순으로 연결한다. 로그인 시 프로필·랭크·치장·차단·활성 제재를 적재하고 허브가 설정·닉·규칙·랭크·코인·차단·제재 쓰기를 `Writer`로 보내며, DB 미설정 또는 연결 실패 시 경고 후 인메모리로 계속 기동한다.

---

## 2. 계층 구조 (`xtask check-deps` 강제)

하위 계층은 상위 계층에 의존할 수 없다.

| 계층 | 크레이트 | 역할 |
|---|---|---|
| L0 | `mc-types`, `mc-nbt` | 좌표·AABB·Identifier·Java LCG 난수·`Mth` 사인표·반복형 NBT 코덱/SNBT |
| L1 | `mc-data`, `mc-text` | 26.4.1 기준 표·엔티티/블록/아이템/인챈트·26.x 데이터팩 형식 변환·ViaBackwards(`765..=778`) 체인 매퍼 / Text Component·MiniMessage TOML·PlayerHead·버전별 인코딩 |
| L2 | `mc-proto`, `mc-world`, `meteus-runtime` | `765..=779` 패킷 코덱·프레임·AES-CFB8·libdeflate / 섹션·팔레트·CoW 템플릿·조명 계산·Slime v13/Anvil/Schem v3 / EDF 스케줄러·워치독·메트릭 스냅샷 |
| L3 | `meteus-net`, `vanilla-combat`, `vanilla-loot` | TCP 리스너·Mojang 인증·세션 송수신함·방송 프레임 캐시 / 근접·원거리·폭발 계산 / 루트 테이블 |
| L4 | `meteus-sim` | 인스턴스·월드·세대형 엔티티 저장소·청크 추적기·쌍별 가시성·인벤토리/메뉴·스코어보드/보스바/탭·`ClientMirror`·`SimProfile`·훅 레지스트리·충돌·이동 물리(`physics`)·안티치트 이음매(`Guard`) |
| L5 | `meteus-guard`, `platform-db`, `vanilla-*` | Grim 대체 예측/전투/패킷 안티치트(`LogOnly`/`Enforce`) / PostgreSQL 풀·마이그레이션·지갑·스풀 / 바닐라 규칙 크레이트 |
| L6 | `platform-ui`, `platform-social` | TOML 다국어 번역·사이드바·탭·이름표·토스트·Dialog/상자 GUI 자동 선택·NPC(마네킹/구버전 플레이어)·홀로그램·치장 275종·리더보드·파쿠르·퀘스트 / 파티·친구·귓말·차단·제재·신고 |
| L7 | `meteus-hub` | 전역 접속자·위치 상태 기계·라우팅·리조인 좌석·전역 대결/랭크전 대기열 액터 |
| L8 | `game-*` | `game-lobby`, `game-pvp`, `game-bedwars`, `game-skywars`, `game-bridge`, `game-buildbattle`, `game-tntrun`, `game-build`(WorldEdit + `/map save`) |
| L9 | `meteus-server` | 실행 바이너리 `meteus` (`--profile`, `--guard`, `content check`, 드레인, 콘텐츠 검증, 상시 지표) |
| 보조 | `meteus-testkit` (L4), `xtask` (L10) | 15종 프로토콜 테스트 봇 클라이언트 / `check`·`check-deps`·`scan-maps`·`gen`·`corpus`·`map-info`·`chunk-oracle` |

---

## 3. 스레드·실행·성능 모델

- **스레드 분할**: `net` I/O(tokio IOCP + libdeflate + AES-CFB8 다중 스트림 병렬 암호화), `hub` 액터, `sim` EDF(Earliest Deadline First) 풀.
- **무잠금 인스턴스 실행**: 인스턴스당 원자 상태로 한 번에 하나의 시뮬레이션 워커만 진입하고, 서로 다른 인스턴스는 완전 병렬로 틱을 진행한다.
- **즉시 넉백·추적 송신**: 틱 사이 패킷 처리 후 영향받은 연결만 즉시 송신해 PvP 피격 넉백 지연을 없앤다.
- **Copy-on-Write 월드 공유**: `MapStore`가 `.slime` 및 고정 시드 UHC 맵 템플릿을 1회만 적재하고, 아레나·샤드는 변경된 섹션만 복사한다. 리셋 시 변경된 섹션만 템플릿으로 되돌린다.
- **쌍별 가시성 격리**: 추적기/탭 목록·공간 피격 질의·사운드/파티클 방송 세 지점 모두에서 `actor`/`source` 기준 가시성을 강제해 PvP 공용 허브와 격리 칸·스모·연습장을 한 인스턴스 안에서 격리한다.

---

## 4. 게임 및 플랫폼 모듈 요약 (`crates/game-*`, `crates/platform-*`)

- **플랫폼**: 5종 등급(`DEFAULT`·`YOUTUBER`·`MODERATOR`·`ADMIN`·`OWNER`, 레거시 유료 등급 기본 권한 호환·친구/파티 무제한)·만료 실시간 정리, 치장 14종류 275개(28칸 페이지네이션), 리더보드, 코스/무한 파쿠르, 퀘스트, TOML 다국어 번역, 단일 `/discord`(`discord.gg/HgA3KrC4Z`), 운영진 전용 `/server`.
- **`game-lobby`**: `lobby2` 허브, 마네킹 NPC, 홀로그램, 핫바 선택기, 런치패드·더블점프.
- **`game-pvp`**: 로비(`pvp_lobby`, 6종 NPC·리더보드·런치패드·규칙 게이트)·`pvp_uhc`(500×500 보더·10분 섹션 템플릿 리셋·위치 표시줄·결정 9 차단 및 TNT+`redstone_block` 점화 유지)·`pvp_pot`(위치 표시줄)·`pvp_underwater`(공용 수중전 50³ 물/배리어·빈 병 회수·삼지창 픽업·토템 효과 복구)·`pvp_ffa`(15초/동일킷 연습장)·격리 칸 대결·`SWORD`/`AXE`/`UHC`/`POT` Glicko-2 랭크전·파티 배틀(RANDOM/VERSUS/LEAGUE)·모루/45칸 머리 요청 입력·확인·소셜/듀얼/팀전/킷 편집 메뉴·15줄 PvP HUD·관전·15종 킷 + VANILLA 커스텀 에디터·`MACE` 격리 칸 셜커 복원·`CREEPER` TNT/크리퍼 즉시 점화.
- **`game-bedwars`**: 32개 아레나 5그룹, 하이픽셀 생성기·포지 I~IV·6~50분 타임라인·서든데스 드래곤, 화염구/드래곤 설치 블록 파괴(27광선 폭발 보호), 팝업 타워/다리 알/침대 벌레/드림 디펜더, GenSplit/스펀지/AntiDrop/팀 선택/나침반, 300초 리조인, `bedwars:1v1`·`bedwars:solo` 레이팅 분리.
- **`game-skywars`**: 8맵 CoW 임대/반납, 케이지, 6종 투표, 6종 루트 표, 이벤트(재생 금지·경계 축소·BreezeSupply), 9킷, 관전.
- **`game-bridge`**: 12개 아레나(1v1~4v4), 케이지·포털 득점·레벨 해금 9킷·활 쿨다운·라운드 블록 복원.
- **`game-buildbattle`**: 15개 아레나(솔로·팀·GTB), 주제 투표·바닥/시간/날씨/바이옴/파티클/머리 플롯 옵션·정적 유체·작품 투표 및 신고 연동·GTB 정답 감지.
- **`game-tntrun`**: 3개 아레나, 10틱 지연 발판 낙하, 깃털 더블점프 3회, 체공 경고·탈락.
- **`game-build`**: 크리에이티브 월드·WorldEdit 핵심 명령(`//wand`·`//pos1|2`·`//expand`·`//contract`·`//shift`·`//set`·`//replace`·`//walls`·`//faces`·`//move`·`//stack`·`//count`·`//distr`·`//copy`·`//cut`·`//paste`·`//rotate`·`//flip`·`//undo|redo`·`//schem`·`//sphere`·`//cyl`·`//pyramid`·`/brush`·`/mask`), `/build physics on|off`, `/map save <name>`.
