# METEUS (v7 Rust)

Minecraft `1.20.3/1.20.4` ~ `1.21.11`(프로토콜 `765..=774`, 10종)을 지원하는 **단일 Rust 프로세스(`meteus`)** 통합 게임 네트워크다. 접속·인증·암호화·압축·라우팅·소셜·안티치트·8개 게임/유틸 역할(`lobby`, `pvp`, `bedwars`, `skywars`, `bridge`, `buildbattle`, `tntrun`, `build`)이 하나의 실행 파일 안에서 인스턴스로 동작한다.

## 문서 안내

- 아키텍처: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)
- 운영 가이드: [docs/OPERATIONS.md](docs/OPERATIONS.md)
- 구현 범위·단계 기록: [docs/SCOPE.md](docs/SCOPE.md)
- 결함 대장(D01~D75): [docs/DEFECTS.md](docs/DEFECTS.md)
- 성능·부하 측정 기록: [docs/PERF.md](docs/PERF.md)
- 결정 기록: [docs/DECISIONS.md](docs/DECISIONS.md)
- 콘텐츠 목록: [docs/CONTENT.md](docs/CONTENT.md)
- Windows 호스트 튜닝: [docs/WINDOWS-TUNING.md](docs/WINDOWS-TUNING.md)

## 디렉터리 구성

| 폴더 | 내용 |
|---|---|
| `crates/` | Rust 워크스페이스 크레이트(L0~L9): `mc-*`, `meteus-runtime`, `meteus-net`, `meteus-sim`, `meteus-guard`, `vanilla-*`, `platform-*`, `meteus-hub`, `game-*`, `meteus-server`, `meteus-testkit` |
| `xtask/` | Rust 작업 자동화(`cargo xtask check`, `check-deps`, `scan-maps`, `gen`, `corpus`, `map-info`) |
| `content/` | 맵(`.slime`·UHC 템플릿)·아레나·킷·메뉴·NPC·홀로그램·치장·랭크·TOML 번역(`content/lang/`) |
| `data/` | 10종 버전 바닐라 데이터·`data/via/viabackwards/` 매핑 테이블·1.21.11 추출 표 |
| `deploy/` | 운영 설정 및 비밀 키(`deploy/secrets/`) |
| `tools/` | `windows-tuning.ps1`(Windows 고해상도 타이머·전원 설정) |
| `tests/recordings/` | 프로토콜 코퍼스/녹화 데이터 |
| `docs/` | 설계·범위·결함·성능·운영 문서 |

## 빠른 실행 및 검증

```powershell
# 전체 정적 검사 + 단위/통합 테스트 + 계층 검사
cargo xtask check

# 릴리스 바이너리 빌드 및 콘텐츠 전수 검증
cargo build --release --bin meteus
.\target\release\meteus.exe content check --content content

# 전체 역할 서버 실행(포트 25565, 안티치트 적용)
.\target\release\meteus.exe --bind 0.0.0.0:25565 --profile full --guard enforce
```

> `meteus.exe`는 기본적으로 `data/`와 `content/`를 내부에 압축 내장하고 있어, 실행 파일만 다른 폴더나 PC로 옮겨 실행해도 없는 자산 폴더를 실행 파일 옆에 자동으로 풀어 기동한다. 실행 위치에 `data/`·`content/`가 이미 있으면 기존 폴더를 우선 사용한다.
