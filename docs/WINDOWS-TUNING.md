# 윈도우 운영 호스트 구성

대상: 라이젠 7 7700(8코어 16스레드) · DDR5 64GB · SK하이닉스 P41 · 윈도우. v7은 **단일 Rust 바이너리 `meteus`** 하나가 로비·PvP·미니게임 인스턴스를 한 프로세스 안에서 돌린다 — 프록시·JVM·인스턴스별 포트가 없다. 시스템·보안 설정은 METEUS가 바꾸지 않는다 — 아래 스크립트를 운영자가 직접 실행한다.

## 1. 프로세스 구성 (v7)

| 항목 | 값 | 비고 |
|---|---|---|
| 실행 파일 | `meteus.exe` (단일 바이너리) | `--profile dev\|lobby\|full`로 인스턴스 구성 선택 |
| 리스너 | `--bind ADDR` (기본 `0.0.0.0:25565`) | 게임 포트 하나. 백엔드·제어 링크·RCON 포트 없음 |
| 안티치트 | `--guard enforce\|log\|off` (기본 `enforce`) | `meteus-guard` |
| 인증 | 기본 온라인(Mojang) · `--offline`은 개발용 | |
| 데이터 | `--data DIR` (기본 `data`) | 바닐라/ViaBackwards. cwd에 없으면 실행 파일 옆에 번들에서 추출 |
| 콘텐츠 | `content/` (cwd → 실행 파일 옆, `METEUS_CONTENT`로 재지정 가능) | 기동 시 1회 로드 — 핫 리로드 없음 |
| DB | `METEUS_DATABASE_URL` 또는 `METEUS_DB_HOST`/`PORT`/`USER`/`PASSWORD`/`NAME`/`SCHEMA` | 없거나 실패하면 경고 후 인메모리 폴백 |

v7에는 정원·메모리 표가 없다. v6의 18인스턴스·힙 36.5G·소프트 정원 2,760명 표는 5장에 역사 기록으로 남긴다. v7의 실측은 부하 시험 `cargo test --release -p meteus-server --test load_2000 -- --ignored --nocapture`(2,000봇)와 `docs/PERF.md`의 마이크로벤치뿐이며, 운영 정원 표는 아직 없다.

## 2. 호스트 조정 스크립트 (`tools/windows-tuning.ps1`)

관리자 PowerShell에서:

```powershell
powershell -ExecutionPolicy Bypass -File tools\windows-tuning.ps1          # 바꿀 내용과 현재 값만 보기
powershell -ExecutionPolicy Bypass -File tools\windows-tuning.ps1 -Apply   # 적용
```

| 항목 | 내용 | 되돌리기 |
|---|---|---|
| 전원 계획 | 고성능 + 프로세서 최소 100% (부스트 클럭 유지, 틱 지연 감소) | 제어판 → 전원 옵션에서 "균형 조정" 선택 |
| Defender 예외 | `%USERPROFILE%\meteus-runtime`(월드·로그·DB), `meteus.exe`·`postgres.exe` — 월드 저장·DB 쓰기마다 실시간 검사가 끼면 디스크 지연이 틱으로 번진다 | `Remove-MpPreference -ExclusionPath <경로>` / `-ExclusionProcess <이름>` |
| 방화벽 | `METEUS proxy` 규칙: 25565/TCP 인바운드만 허용. v7은 리스너 하나만 열고 DB(5432)는 로컬에서만 접근한다 | `Remove-NetFirewallRule -DisplayName "METEUS proxy"` |
| 큰 페이지 권한 | v6 JVM 잔재 — v7은 커스텀 할당자·큰 페이지를 쓰지 않으므로 이 단계는 효과가 없다. 스크립트는 v6 되돌리기 대칭을 위해 그대로 둔다 | 로컬 보안 정책(secpol.msc) → 사용자 권한 할당 → 메모리에 페이지 잠금에서 제거 |

## 3. 운영 명령 (v7)

```powershell
.\target\release\meteus.exe --bind 0.0.0.0:25565 --profile full --guard enforce   # 정식 기동
.\target\release\meteus.exe --bind 0.0.0.0:25565 --profile full --guard log       # 오탐 확인용 LogOnly
.\target\release\meteus.exe content check --content content                        # 콘텐츠 검사(읽기 전용)
cargo xtask check                                                                  # fmt · clippy(-D warnings) · 테스트 · 의존 계층
cargo xtask check-deps                                                             # 크레이트 계층만
```

- **정지·드레인**: 운영자 트리거가 없다 — 프로세스를 종료하면 멈춘다. `ServerControl`(`Open → Draining → Stopped`) 상태 기계와 `admit`의 드레인 거부는 코드에 있지만, 콘솔 명령 루프나 신호 처리에서 `begin_drain()`을 호출하는 곳이 없다(`docs/DEFECTS.md` D112).
- **지표**: `ops::metrics_summary`가 인스턴스별 틱·평균/최악 MSPT·동시 접속자를 문자열로 만들지만, 이를 출력하는 주기 로그나 CLI가 없다(같은 D112). 운영 중 지표는 부하 시험 출력으로만 확인한다.

## 4. 확인

- 기동 로그에 `PostgreSQL persistence connected (...)`가 있으면 DB 연결 성공, 없으면 인메모리 폴백 경고가 떠 있다.
- `meteus content check`가 종료 코드 0인지(`content check OK: ...`).
- 부하 시험과 성능 비교는 **빌드 유휴 상태**에서 잰다 — 다른 cargo 빌드가 CPU를 쓰면 수치가 오염된다.

## 5. 역사 기록 — v6 Java 스택

아래는 v6(프록시 1 + 게임 서버 15 + PostgreSQL, JVM)의 구성 기록이다. v7에서는 해당하지 않는다.

`start-prod.bat`(= `python tools/run.py start --profile prod --bundled`)은 `devOnly`도 `onDemand`도 아닌 인스턴스 **18대**를 띄운다. v6 `gc.log` 실사용량(라이브 셋 151~343 MB)을 근거로 힙을 재산정해 총 힙을 43.5G → 36.5G(프록시 포함, 총 RSS ≈ 50G ≤ 56G 예산)로 줄이면서 소프트 정원을 2,160명 → **2,760명**으로 늘렸다.

| 역할 | 대수 | 소프트 정원 | 최대 | 힙 | 합계(소프트) |
|---|---|---|---|---|---|
| lobby | 4 (`lobby-1..4`) | 120 | 200 | 1.5G (1,536M) | 480 |
| pvp | 4 (`pvp-1..4`) | 200 | 300 | 2.5G (2,560M) | 800 |
| bedwars | 4 (`bedwars-1..4`) | 160 | 250 | 2.0G (2,048M) | 640 |
| skywars | 3 (`skywars-1..3`) | 140 | 220 | 1.75G (1,792M) | 420 |
| arcade (브릿지·빌드배틀·TNT런) | 3 (`arcade-1..3`) | 140 | 220 | 1.75G (1,792M) | 420 |
| **합계** | **18** | | **4,320** | **34.5G (+프록시 2G = 36.5G)** | **2,760** |

- 역할별 기본값은 `roleDefaults`, 인스턴스는 다른 점만 적는다. 단독 미니게임 서버(`bridge-1`·`buildbattle-1`·`tntrun-1`)는
  `"start": "onDemand"` 예비로, 필요할 때 `python tools/run.py start --only bridge-1` 처럼 이름으로 띄운다.
- 프록시는 정원 미만인 서버를 순서대로 채운다(소프트 정원 → 최대 정원). 인원이 흩어지지 않아 매치가 빨리 잡힌다.
- 프록시 힙 2G(`gc.log` 순환 기록·`--enable-native-access=ALL-UNNAMED` 포함), PostgreSQL은 별도 설정(shared_buffers 2~4GB 권장).

### 프로세스 설정 (v6 실행기가 자동 적용)

| 항목 | 값 | 이유 |
|---|---|---|
| `backendCpus` | 4 (`-XX:ActiveProcessorCount=4`) | JVM 18개가 각자 16코어인 줄 알고 GC·JIT 스레드를 만들면 호스트가 스레드로 넘친다. 메인 스레드 성능과는 무관 |
| 프록시 | `-XX:ActiveProcessorCount=8` | 프록시는 연결 2000개의 Netty 입출력이 몰리는 곳 |
| `highPriorityProfiles` | prod → 우선순위 "보통 초과" | 같은 호스트의 다른 프로그램보다 게임 서버가 먼저. 시스템보다 위는 아님 |
| `cdsProfiles` | prod → 클래스 아카이브 | Paperclip을 한 번 풀어(`runtime/_server`) 클래스 경로로 직접 띄우고, 인스턴스마다 `meteus.jsa`를 쓴다. 첫 실행(서버 JAR·JDK·JVM 옵션이 바뀐 뒤)은 기록하느라 부팅이 느리고 정지 때 아카이브를 쓴다(~15초). 이후 부팅 17.8초 → 약 11.6초, 서버당 메모리 약 400MB 감소(MEPER 실측) |
| Velocity `compression-level` | 2 (기존 4) | 윈도우용 Velocity에는 네이티브 압축이 없다(자바 구현). 레벨 2는 압축률 차이가 작고 CPU는 크게 줄어든다 |
| 프록시 JAR | `vendor/proxy/velocity-meteus.jar` (v6) | 순정 Velocity 4.1.1에 교체 클래스를 넣은 빌드(`tools/proxy_patch.py`): 백엔드 패킷 묶음 릴레이, 플러시당 한 버퍼로 프레임·압축, 같은 내용의 큰 패킷은 압축 결과 재사용, **AES-NI 암호화**(윈도우에 네이티브가 없던 부분, 이 PC 자바 51MB/s → 90MB/s). 시작 로그에 `AES-NI (METEUS, Windows x86_64) ciphers`가 보여야 한다. 문제 시 `run.py start --proxy-stock` |
| GC 로그 | 서버마다 `logs/gc.log` (20MB × 5 순환) | 틱 끝자락 지연이 보이면 MSPT보다 GC 정지를 먼저 확인한다 |

### v6 운영 명령 (현존하지 않음)

```
python tools/run.py start --profile prod --bundled        # 전체 기동 (start-prod.bat)
python tools/run.py supervise --interval 5                 # 감독자: 죽거나 멈춘 서버 재시작(멈춤은 스레드 덤프 후)
python tools/run.py drain pvp-2                            # 신규 유입 차단, 경기 끝나면 비움
python tools/run.py restart --rolling --wait               # 유저를 내쫓지 않고 순서대로 전체 갱신
python tools/run.py stop                                   # 전체 정지(프록시는 콘솔 종료, 서버는 비운 뒤 정지)
```

- 기동 후 각 서버 `logs/latest.log`에 `JIT workaround: C2 excludes ...`가 있어야 한다(JDK 25 크래시 우회, `tools/boot_check.py`가 확인).
- `python tools/run.py status`로 15대 모두 `OPEN`인지 본다.
- 첫 CDS 기록 실행 뒤에는 한 번 정상 정지(`run.py stop`)해야 아카이브가 저장된다. 강제 종료하면 다음 기동이 다시 기록한다.
