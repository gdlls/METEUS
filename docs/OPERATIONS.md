# METEUS 운영 가이드 (`OPERATIONS.md`)

## 1. 빌드·검증·실행

### 정적 검사 및 테스트
```powershell
# 포맷, Clippy(-D warnings), 전체 워크스페이스 테스트, 크레이트 계층 검사
cargo xtask check

# 크레이트 의존 계층만 빠르게 확인
cargo xtask check-deps

# 릴리스 바이너리 빌드
cargo build --release --bin meteus
```

#### 이 개발 호스트(MSVC 14.44) 전용 우회
이 PC의 `cl.exe`는 `/Z7`(디버그 정보)로 C 소스를 컴파일할 때 `D8050`(c1.dll이 디버그 레코드에 명령줄을 넣지 못함)로 죽고, `lib.exe`는 사용자 임시 폴더에 임시 파일을 만들지 못해 `LNK1104`로 죽는다. 제품 코드는 건드리지 않고 환경변수만으로 우회한다(임시 폴더는 저장소 안 `target/tmp`).

```powershell
$env:CARGO_PROFILE_DEV_DEBUG='0'      # cl.exe /Z7 제거
$env:CARGO_PROFILE_TEST_DEBUG='0'
$env:CARGO_PROFILE_RELEASE_DEBUG='0'  # 릴리스 부하 시험 빌드에도 필요
$env:TMP="$PWD\target\tmp"            # lib.exe/link.exe 임시 파일
$env:TEMP=$env:TMP
cargo xtask check
```

다른 호스트에서는 이 설정이 필요 없고, 디버그 정보를 끄는 것이므로 제품 동작에는 영향이 없다.

### 콘텐츠 검증 (`meteus content check`)
`content/` 변경 후 재시작 전에 `content/` 디렉터리의 JSON 문법, `examplemc` 금지 문자열, `content/lang/*.toml` 다국어 번들, `content/maps/*.slime` Slime v13 헤더, `parkour-endless.json` 월드 참조를 검사한다. `content/bedwars`의 YAML은 문법을 검사한 뒤 서버가 기동 때 쓰는 로더(`BedWarsContent::load_from`)로 그대로 읽고, 아레나마다 같은 이름의 맵이 있는지 확인한다.

```powershell
.\target\release\meteus.exe content check --content content
```

### 서버 기동 인자
`meteus [--bind ADDR] [--offline] [--data DIR] [--profile dev|lobby|full] [--guard enforce|log|off] [--drain-grace SECS] [--metrics-interval SECS] [--no-console]`

- `--bind ADDR`: 기본 `0.0.0.0:25565`.
- `--offline`: 오프라인 테스트 모드(Mojang 인증 비활성).
- `--data DIR`: 바닐라/ViaBackwards 데이터 디렉터리(기본 `data`).
- `--profile dev|lobby|full`: `dev`(개발용 최소 인스턴스 + `/server`), `lobby`(로비 단독), `full`(로비 + PvP + 배드워즈 + 스카이워즈 + 브리지 + 빌드배틀 + TNT런 + 빌드 전체 인스턴스).
- `--guard enforce|log|off`: `meteus-guard` 안티치트 동작 모드(`Enforce` / `LogOnly` / 비활성).
- `--drain-grace SECS`: 정지할 때 진행 중인 경기를 기다리는 최대 시간(기본 600, 0이면 기다리지 않음).
- `--metrics-interval SECS`: 지표 로그 간격(기본 60, 0이면 끔).
- `--no-console`: 표준 입력을 읽지 않는다. 대화형 셸에서 `meteus &`처럼 백그라운드로 띄울 때 필요하다(터미널을 읽으려는 백그라운드 프로세스는 셸이 멈춘다). 입력이 닫혀 있거나(`< /dev/null`, 서비스) 파이프이면 지정하지 않아도 된다.

혼자 기능을 시험할 때는 `testbots`로 가만히 서 있는 플레이어를 넣는다(오프라인 모드 서버 전용). 창에 입력한 줄은 모든 봇이 명령으로 실행한다.
`testbots [--addr 127.0.0.1:25565] [--count 1..50] ["server skywars" ...]` (빌드: `cargo build --release -p meteus-testkit --bin testbots`)

예시:
```powershell
# 정식 운영 기동 (온라인 인증 + 전체 역할 + 안티치트 차단 활성)
.\target\release\meteus.exe --bind 0.0.0.0:25565 --profile full --guard enforce

# 기록 전용 점검(오탐 확인용 LogOnly)
.\target\release\meteus.exe --bind 0.0.0.0:25565 --profile full --guard log
```

---

## 2. 라이프사이클·지표·콘텐츠 검증 (`crates/meteus-server/src/ops.rs`)

- **정지**: Ctrl+C(SIGINT)·SIGTERM 또는 콘솔의 `stop`이 같은 순서를 시작한다.
  1. 드레인: 새 로그인을 "서버 점검 중입니다. 잠시 후 다시 접속해 주세요."로 거절하고 접속자에게 공지한다.
  2. 그 시점에 진행 중이던 경기(배드워즈·스카이워즈·브리지·빌드배틀·TNT런, PvP 듀얼·파티전)가 끝날 때까지 최대 `--drain-grace`초 기다린다. 대기실·카운트다운·난투장·연습은 기다리지 않고, 드레인 이후 시작된 경기도 기다리지 않는다.
  3. 접속자를 점검 안내와 함께 내보내고 각 인스턴스의 퇴장 처리를 마친다(최대 10초).
  4. DB 쓰기 큐를 비운다(최대 15초). DB가 죽어 있으면 스풀 파일에 기록된 것을 확인하고, 다음 기동이 재생한다.
  5. 종료 코드 0으로 끝난다. DB 쓰기를 확인하지 못했으면 ERROR 로그가 남는다.

  두 번째 신호(또는 `stop now`)는 2단계를 건너뛰고, 세 번째 신호는 정리 없이 종료 코드 1로 즉시 끝낸다. 0.5초 안에 겹친 신호는 하나로 센다. Windows의 콘솔 창 닫기·시스템 종료는 몇 초 뒤 프로세스가 강제로 끝나므로 처음부터 경기를 기다리지 않는다(코드만 작성, Windows에서 미검증). 서비스 관리자의 정지 제한 시간(systemd `TimeoutStopSec`)은 `--drain-grace` + 30초 이상으로 잡는다.
- **콘솔**: `stop`, `stop now`, `drain`(새 접속만 막고 계속 실행), `setrank <플레이어> <랭크>`(접속한 적 있는 플레이어의 랭크 지정. 첫 소유자는 여기서 `setrank 이름 OWNER`로 정한다), `status`(단계·접속자·틱 지표·인스턴스별 인원과 경기 수), `help`. 드레인 중에도 쓸 수 있다.
- **지표 로그**: `metrics online=… instances=… ticks=… max_avg_mspt=… max_worst_mspt=… window=60s min_tps=… window_max_avg_mspt=…`. 앞쪽 값은 기동 이후 누적, `window` 뒤는 직전 구간의 가장 느린 인스턴스 값이다. `min_tps`가 20보다 잠시 높으면 밀린 틱을 따라잡는 중이다(최대 2초분, 바닐라와 같음).
- **접속 보호(`meteus_net::NetLimits`)**: 첫 패킷 10초, 플레이 진입까지 30초, 진입 전 연결 총 4096개·주소당 128개(루프백 제외), 클라이언트당 초당 500패킷(순간 3500)·1 MiB(순간 16 MiB), 30초 동안 아무 바이트도 받지 않는 상대는 끊는다. 앞에 TCP 프록시를 둬서 모든 접속이 한 주소로 보이면 주소당 제한을 늘려야 한다.
- **콘텐츠 검증(`ops::reload_content`)**: `content/`의 JSON·TOML 번들·Slime v13 헤더·파쿠르 월드 참조를 검사해 오류 목록을 돌려준다. **런타임 핫 리로드는 아니다** — 검사를 통과해도 살아 있는 인스턴스의 설정·번역·맵은 바뀌지 않는다. 콘텐츠는 기동 시 크레이트별 `Arc<Messages>`·설정 구조체·맵 템플릿으로 한 번만 읽히므로 반영하려면 프로세스를 재시작해야 한다. 같은 검사는 CLI `meteus content check [--content DIR]`로도 실행한다(오류 0건이면 종료 코드 0, 아니면 1).
- **운영진 명령**: 온라인 모드에서는 현재 랭크로만 열린다(자동 완성 포함). `MODERATOR` 이상: `/server <인스턴스>`, `/ban`·`/unban`·`/mute`·`/unmute`·`/kick`·`/warn`·`/reports`, `ADMIN` 이상: `/gamemode`, `OWNER`: `/setrank`. `/give`·`/effect`·`/dev*`는 `--offline`에서만 쓸 수 있다.
- **NPC 스킨**: `crates/platform-ui/src/skins.rs`의 여섯 명(`CAST`)이 모든 NPC에 차례로 쓰인다. 서버가 기동 때와 하루 한 번 Mojang에서 받아 `data/skins.json`에 저장하고, 받지 못하면 저장된 것 → 내장된 것 → 기본 스킨 순으로 보인다. 환경 변수 `METEUS_SKINS=off`는 조회를 끄고, 주소를 넣으면 그 서버에 묻는다.
- **새 실행 파일과 기존 `content/`**: 손대지 않은 파일은 새 버전으로 바뀌고 고친 파일은 그대로 남는다(`content/.meteus-content`에 기록). 이 기록이 없는 옛 폴더에서 바뀌는 파일은 `content-backup/`에 보관한다.

---

## 3. 데이터베이스·장애 대응

- **PostgreSQL 백업/복구**: 운영 DB(`platform-db`)는 기동 시 advisory lock 하에 마이그레이션을 적용하며, 주기 백업은 표준 `pg_dump` / `pg_restore`를 사용한다. 서버는 `METEUS_DATABASE_URL`(우선, `schema=` 또는 `options=-csearch_path=`) 또는 `METEUS_DB_HOST`/`METEUS_DB_PORT`/`METEUS_DB_USER`/`METEUS_DB_PASSWORD`/`METEUS_DB_NAME`/`METEUS_DB_SCHEMA`(기본 `net`)로 DB를 설정하고, 기동 시 `Db::connect` → `migrate` → `Db::check(RUNTIME_SQL)` → `start_writer(data_dir/spool/platform-writes.jsonl)`을 수행한다. 환경변수가 없거나 연결·마이그레이션·SQL 검증이 실패하면 경고 후 인메모리 폴백으로 계속 기동한다(DB 장애 시에도 게임은 멈추지 않는다). 정지할 때 쓰기 큐를 비우는 순서는 2절을 본다.
- **DB 일시 장애(`MatchRecorder` 스풀)**: 경기 종료 시 DB가 응답하지 않으면 로컬 디스크 스풀에 배치를 보존하고 복구 후 재시도한다. 스풀 기록까지 실패하는 디스크 오류 시에도 메모리 배치를 유지해 유실을 막고(D73), 영구 제약 위반 파일은 별도 격리한다.
- **인스턴스 장애 격리**: 인스턴스 틱/작업 panic 시 `panic=unwind` + 워치독이 해당 인스턴스만 정리하고 접속자를 로비 인스턴스로 대피시킨다.

---

## 4. Windows 호스트 튜닝

Windows 서버 호스트에서는 고해상도 대기 타이머, 전원 절약 모드 비활성화, 고성능 전원 계획 적용을 위해 [tools/windows-tuning.ps1](../tools/windows-tuning.ps1) 및 [docs/WINDOWS-TUNING.md](WINDOWS-TUNING.md)를 사용한다.

---

## 5. 출시 전 실제 클라이언트 점검표 (`1.20.3/1.20.4` ~ `1.21.11`, 10종)

자동 시나리오(`crates/meteus-server/tests/scenarios.rs`, `client_matrix.rs`, `guard_specs.rs`) 및 부하 검증 이후 실제 마인크래프트 클라이언트로 아래 항목을 확인한다.

1. **정품 암호화 접속·인스턴스 이동**: 온라인 모드 접속 → 로비 ↔ PvP ↔ 배드워즈 왕복 시 `ClientMirror` 잔존(보스바/스코어보드/팀/효과) 및 청크·조명 깨짐이 없는지 확인.
2. **안티치트·넉백 체감**: 로비 런치패드·더블점프, PvP 연습장/난투장 교전, 배드워즈 화염구·TNT 점프 시 `meteus-guard` 오탐 셋백이나 넉백 지연이 없는지 확인.
3. **UI 및 구버전 호환(`1.20.4` vs `1.21.11`)**: `1.21.6+` 네이티브 Dialog 메뉴와 구버전 상자 GUI 대체 화면, NPC(마네킹 vs 플레이어 NPC), 머리 텍스트(`PlayerHead`), `mace`/`diamond_spear`/`wind_charge` 대체 아이템 표시 확인.
4. **PvP·게임 주요 동선**: 규칙 동의, 킷/레이아웃 편집기, `MACE` 격리 칸 셜커 사용 및 라운드 종료 복원, `CREEPER` TNT/크리퍼 즉시 점화, UHC 10분 리셋 및 `/discord` 링크 확인.
5. **혼잡 로비 추적**: 다수 접속 상태에서 다른 플레이어 이동 및 시야 진입/이탈 시 엔티티 추적·쌍별 가시성이 자연스러운지 확인.
