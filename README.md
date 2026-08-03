# Minestom-PvP (METEUS)

> Minestom 기반 한국어 FFA PvP 서버. Minecraft 1.20+/1.21.11 바닐라 컴뱃 1:1 패리티를 목표로 함.

## 개요

**Minestom-PvP**는 [Minestom](https://github.com/Minestom/Minestom) 위에 빌드된
한국어 FFA PvP 서버 프로젝트입니다. 서버 브랜드명은 **METEUS**입니다.

핵심 목표:

- **바닐라 1:1 컴뱃 패리티** — 디컴파일된 Fabric/바닐라 소스를 직접 분석해
  넉백, 속도, 공격 쿨다운, 히트박스, 리치, 틱 스케줄링까지 동일하게 재현.
- **멀티스레드 성능 최적화** — Minestom 비동기 파이프라인을 살리면서도
  플레이어 체감을 깨지 않는 선에서 처리량 극대화.
- **보안 강화** — 패켓 위변조 검증, 청크/엔티티 델로딩, 메모리 누수 방지.
- **커스텀 안티치트** — 엔진 파이프라인에 직접 통합된 Movement/Combat 검증.
- **PvP 메타 시스템** — 키트, 코스메틱, 길드, 파티, 랭킹, 퀘스트, 듀얼, 토너먼트.

## 요구 사항

- **JDK 25** (`maven.compiler.release=25`)
- **Maven 3.9+**
- Windows / macOS / Linux

## 빌드 & 실행

```bash
# 빌드 (shaded fat jar)
mvn clean package

# 실행 (build/libs 또는 target/)
java -jar target/minestom-pvp-1.0-SNAPSHOT.jar
```

빌드 시점에 Maven `prepare-package` 페이즈에서 다음 두 PowerShell 스크립트가
자동으로 호출됩니다 (`-Pwin-ps` 프로필이 활성화된 경우):

- `scripts/prepare-proxy-runtime.ps1` — Velocity 프록시 런타임을 `proxy-runtime/`에 채움
- `scripts/fetch-proxy-binaries.ps1` — `velocity.jar`, `ViaVersion`, `ViaBackwards`를
  `target/classes/proxy-bundle/`에 임베드하여 fat jar 하나로 완결

> 첫 실행 시 임베드된 프록시가 자동 추출되어 별도 다운로드 없이 켜집니다.

### 설정

서버 설정은 `config.yml` 한 파일로 관리합니다. 주요 섹션:

| 섹션 | 설명 |
|------|------|
| `server` | 바인드 호스트/포트, 최대 인원, 온라인 모드 |
| `cluster` | 로비/백엔드 분산 모드 |
| `anticheat` | 안티치트 on/off, 경계값, setback |
| `combat` | 도끼 쉴드 무효화 등 컴뱃 룰 |
| `proxy` | Velocity/ViaVersion 설정, 자동 실행 |
| `performance` | MSPT 로깅, 디스패처 스레드 수 |
| `scoreboard` | 사이드바 표기 |

## 프로젝트 구조

```
src/main/java/
├── io/github/togar2/pvp/        # Minestom PvP 엔진 포크 (1.20+/1.21+ 어댑트)
│   ├── damage/                  # 데미지/인벌너러빌리티/소울스피드
│   ├── enchantment/             # 인챈트 (날카로움, 강타, 밀수, 인챈트 커스터마이즈)
│   ├── entity/                  # 엔티티 + 폭발/발사체 (윈드차지, 엔더크리스탈)
│   ├── feature/                 # 컴뱃/블록/아이템/포션/넉백/스펙테이트 등 feature 묶음
│   ├── player/                  # 플레이어/리스폰/탬프어웨이
│   └── utils/                   # 정확 레이턴시, 무브먼트, modifier id
└── org/qoneq/minestom/          # METEUS 커스텀 레이어
    ├── Main.java                # 부트스트랩
    ├── combat/                  # 1.21.11 컴뱃 엔진 (넉백/탐지/리스너)
    ├── anticheat/               # 커스텀 안티치트 (체크/매니저/예측)
    ├── command/                 # 명령어 38종 (관리자/일반/유틸)
    ├── cosmetic/                # 파티클 코스메틱
    ├── database/                # HikariCP + SQLite 영속화
    ├── duel/                    # 1:1 듀얼 + 비저빌리티 모델
    ├── game/                    # 게임 모드 (FFA 등) + GameManager
    ├── gui/                     # 키트/메인메뉴/교환/스코어보드 GUI
    ├── guild/                   # 길드 시스템
    ├── i18n/                    # 다국어 메시지 (한/영/일 등)
    ├── kit/                     # PVPKit + 키트 컴뱃 기능
    ├── listener/                # 전투/사망/푸드/청소/유틸 리스너
    ├── manager/                 # 35+ 매니저 (AFK/길드/친구/랭킹/Economy/...)
    ├── model/                   # PlayerStats, Elo, MatchResult
    ├── party/                   # 파티 + 파티 배틀
    ├── proxy/                   # TCP 프록시 런처 + HAProxy 프로토콜
    ├── quest/                   # 일일/주간 퀘스트
    ├── rank/                    # 랭크 시스템 + 상점
    ├── rule/                    # 룰북
    ├── security/                # 보안 매니저
    └── util/                    # 버블 컬럼, 유체 시뮬레이션, 유틸
```

```
src/main/resources/
└── proxy-bundle/                # 빌드 시 채워지는 임베드 프록시 산출물
```

```
src/test/java/                   # JUnit 5 테스트 (컴뱃/Elo/코스메틱/검증)
```

## 명령어 (대표)

| 카테고리 | 명령어 |
|---------|--------|
| 기본 | `/lobby`, `/spawn`, `/kit`, `/stats`, `/help` |
| PvP | `/duel`, `/spectate`, `/kit`, `/matchresult` |
| 소셜 | `/friend`, `/party`, `/guild`, `/msg`, `/r` |
| 코스메틱 | `/cosmetic`, `/nick`, `/sit`, `/rank` |
| 유틸 | `/shop`, `/exchange`, `/rules`, `/where` |
| 관리자 | `/op`, `/deop`, `/kick`, `/stop`, `/gamemode` |

## 테스트

```bash
mvn test
```

`src/test/java/`에 JUnit 5 + Mockito 기반 단위/통합 테스트가 있습니다
(컴뱃 수치, Elo 계산, 코스메틱 무브먼트 상태, 마일스톤 게이트 검증 등).

## 데이터 디렉터리

| 경로 | 설명 |
|------|------|
| `assets/` `data/` | 서버 리소스팩/데이터팩 (바닐라 추출) |
| `lobby/` `kit_arena/` `pvp_arena/` | 인스턴스 월드 데이터 |
| `meteus.db` | SQLite 영속 데이터 (유저/길드/랭킹/Economy/...) |
| `proxy-runtime/` | 임베드된 Velocity 프록시 런타임 (첫 실행 시 채워짐) |
| `logs/` `crash-reports/` | 런타임 로그 |

## 라이선스

Private. 외부 배포 금지.
