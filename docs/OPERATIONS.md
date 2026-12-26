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
`content/` 변경 후 재시작 전에 `content/` 디렉터리의 JSON 문법, `examplemc` 금지 문자열, `content/lang/*.toml` 다국어 번들, `content/maps/*.slime` Slime v13 헤더, `parkour-endless.json` 월드 참조를 검사한다.

```powershell
.\target\release\meteus.exe content check --content content
```

### 서버 기동 인자
`meteus [--bind ADDR] [--offline] [--data DIR] [--profile dev|lobby|full] [--guard enforce|log|off]`

- `--bind ADDR`: 기본 `0.0.0.0:25565`.
- `--offline`: 오프라인 테스트 모드(Mojang 인증 비활성).
- `--data DIR`: 바닐라/ViaBackwards 데이터 디렉터리(기본 `data`).
- `--profile dev|lobby|full`: `dev`(개발용 최소 인스턴스 + `/server`), `lobby`(로비 단독), `full`(로비 + PvP + 배드워즈 + 스카이워즈 + 브리지 + 빌드배틀 + TNT런 + 빌드 전체 인스턴스).
- `--guard enforce|log|off`: `meteus-guard` 안티치트 동작 모드(`Enforce` / `LogOnly` / 비활성).

예시:
```powershell
# 정식 운영 기동 (온라인 인증 + 전체 역할 + 안티치트 차단 활성)
.\target\release\meteus.exe --bind 0.0.0.0:25565 --profile full --guard enforce

# 기록 전용 점검(오탐 확인용 LogOnly)
.\target\release\meteus.exe --bind 0.0.0.0:25565 --profile full --guard log
```

---

## 2. 라이프사이클·지표·콘텐츠 검증 (`crates/meteus-server/src/ops.rs`)

- **상시 지표(`ops::metrics_summary`)**: `meteus-runtime::Scheduler::stats_snapshot()`으로 인스턴스별 틱 수, 평균 MSPT(`avg_us`), 최악 MSPT(`worst_us`), 동시 접속자(`online`)를 문자열로 만든다. **다만 이를 출력하는 주기 로그·CLI가 아직 없어** 운영 중에는 볼 수 없고, 현재 사용처는 테스트(`meteus-server/tests/scenarios.rs`)뿐이다(`docs/DEFECTS.md` D112).
- **드레인(`ServerControl` / `DrainPhase`)**: `Open -> Draining -> Stopped` 상태 기계와 `begin_drain()`이 있고, 드레인 중에는 `admit`이 신규 접속을 "서버 점검 중입니다. 잠시 후 다시 접속해 주세요."로 거절한다. **그 밖의 단계 동작(새 게임 시작 중지, 진행 중 매치 종료 후 정지)과 운영자 트리거는 아직 없다** — `begin_drain()` 호출처는 `meteus-server/tests/scenarios.rs`뿐이고 콘솔 명령 루프·신호 처리가 없어, 현재 정지는 프로세스 종료로만 한다(`docs/DEFECTS.md` D112).
- **콘텐츠 검증(`ops::reload_content`)**: `content/`의 JSON·TOML 번들·Slime v13 헤더·파쿠르 월드 참조를 검사해 오류 목록을 돌려준다. **런타임 핫 리로드는 아니다** — 검사를 통과해도 살아 있는 인스턴스의 설정·번역·맵은 바뀌지 않는다. 콘텐츠는 기동 시 크레이트별 `Arc<Messages>`·설정 구조체·맵 템플릿으로 한 번만 읽히므로 반영하려면 프로세스를 재시작해야 한다. 같은 검사는 CLI `meteus content check [--content DIR]`로도 실행한다(오류 0건이면 종료 코드 0, 아니면 1).
- **개발자 전환 명령(`/server`)**: `Rank::Dev` 권한 이상만 인스턴스 간 직접 이동에 사용할 수 있다.

---

## 3. 데이터베이스·장애 대응

- **PostgreSQL 백업/복구**: 운영 DB(`platform-db`)는 기동 시 advisory lock 하에 마이그레이션을 적용하며, 주기 백업은 표준 `pg_dump` / `pg_restore`를 사용한다. 서버는 `METEUS_DATABASE_URL`(우선, `schema=` 또는 `options=-csearch_path=`) 또는 `METEUS_DB_HOST`/`METEUS_DB_PORT`/`METEUS_DB_USER`/`METEUS_DB_PASSWORD`/`METEUS_DB_NAME`/`METEUS_DB_SCHEMA`(기본 `net`)로 DB를 설정하고, 기동 시 `Db::connect` → `migrate` → `Db::check(RUNTIME_SQL)` → `start_writer(data_dir/spool/platform-writes.jsonl)`을 수행한다. 환경변수가 없거나 연결·마이그레이션·SQL 검증이 실패하면 경고 후 인메모리 폴백으로 계속 기동한다(DB 장애 시에도 게임은 멈추지 않는다).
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
