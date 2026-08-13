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
- **PvP 메타 시스템** — 키트, 치장품(코스메틱), 길드, 파티, 랭킹, 퀘스트, 듀얼, 토너먼트, 단일 코인 경제.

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
| `combat` | 도끼 쉴드 무효화 등 컴뱃 룰 |
| `proxy` | Velocity/ViaVersion 설정, 자동 실행 |
| `performance` | MSPT 로깅, 디스패처 스레드 수 |
| `scoreboard` | 사이드바 표기 |
| `replay` | 리플레이/신고 시스템 (아래 참조) |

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
    ├── command/                 # 명령어 30종+ (관리자/일반/유틸)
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
| PvP | `/duel`, `/kit`, `/matchresult` |
| 소셜 | `/friend`, `/party`, `/guild`, `/msg`, `/r` |
| 코스메틱 | `/cosmetic`, `/nick`, `/sit`, `/rank` |
| 유틸 | `/shop`, `/exchange`, `/rules`, `/where` |
| 신고 | `/report <닉> <사유...> [N분전]` |
| 관리자 | `/a <서브>`, `/stop` (콘솔) — 아래 표 참조 |
| 리플레이(관리자) | `/reports`, `/reports <id>`, `/replay <id> \| pause \| resume \| speed <n> \| follow <닉> \| stop` |

**관리자 명령어는 모두 `/a`(`/admin`, `/관리자`) 아래로 통합**되어 있습니다.
기존의 `/op`, `/deop`, `/kick`, `/gamemode`, `/stealth`, `/spectate`,
`/proxy-rotate-secret` 최상위 명령어는 제거되고 `/a` 서브명령어로 대체됩니다
(`/a op`, `/a deop`, `/a kick`, `/a gm`, `/a stealth`, `/a spectate`, `/a proxysecret`).
`/stop`, `cban/give/setrank/setcoins` 은 콘솔 전용으로 유지됩니다.

### 운영진 역할 / 권한

권한 판정은 `OpManager`(순수 매트릭스 `canModerate/canAdmin/canOwner`)가
단일 진실의 원천이며, permission level 은 `Rank.getPermissionLevel()`
(OWNER=4, ADMIN=3, MOD=2) 로 통일합니다. ops.json 의 OP 는 항상 최상위 권한.

| 권한 | OWNER / OP | ADMIN | MODERATOR |
|------|:---:|:---:|:---:|
| `/a op`, `/a deop` | ✓ | | |
| `/a coin`, `/a rank` | ✓ | | |
| `/a proxysecret` | ✓ | | |
| `/a ban`, `/a unban`, `/a ipban`, `/a unbanip` | ✓ | ✓ | |
| `/a gm`, `/a statedit`, `/a elo`, `/a clanstatedit` | ✓ | ✓ | |
| `/a motd`, `/a stealth`, `/a perf`, `/a axeshield` | ✓ | ✓ | |
| `/a spectate` | ✓ | ✓ | |
| `/a mute`, `/a unmute`, `/a tempban`, `/a kick` | ✓ | ✓ | ✓ |
| `/reports`, `/replay` (신고 처리/리플레이) | ✓ | ✓ | ✓ |
| `/where` 타인 위치 조회 | ✓ | ✓ | ✓ |
| AFK 추방 면제 | ✓ | ✓ | ✓ |

> 과거 버그: ADMIN 랭크에 permission level 4 를 부여해 `isOp()` 로 오인되어
> 오너 전용 작업(op/deop/코인/랭크)까지 가능했던 권한 승격 누수를 수정했다.

## 패킷/상호작용 홍수 가드 (PacketGuard)

`org.qoneq.minestom.security.PacketGuard` — 패킷 스팸으로 서버를 다운시키는 **테러
공격**을 차단한다. Minestom 은 큐 크기 초과 킥과 틱당 처리 패킷 수(기본 50 = 초당
1,000)를 이미 제한하지만, 그 한도 안에서도 값비싼 액션(블록 설치/파괴, 아이템 사용,
엔티티 상호작용, NBT 조회, 탭 완성, 플러그인 메시지 바이트)을 무한정 반복하면 처리
비용이 누적된다. 이 가드는 **패킷 종류별 초당 상한**과 **플러그인 메시지 바이트
예산**으로 그 지점을 막는다.

| 버킷 | 초당 상한 | 대상 패킷 |
|------|:---:|------|
| 블록 설치 | 60 | `ClientPlayerBlockPlacementPacket` |
| 블록 파괴/액션 | 100 | `ClientPlayerActionPacket` |
| 아이템 사용 | 60 | `ClientUseItemPacket` |
| 엔티티 상호작용 | 60 | `ClientInteractEntityPacket` |
| 슬롯 변경 | 30 | `ClientHeldItemChangePacket` |
| 탭 완성 | 30 | `ClientTabCompletePacket` |
| NBT 조회 | 30 | `ClientQueryBlockNbtPacket`/`ClientQueryEntityNbtPacket` |
| 채팅/명령어 | 10 | 채팅·명령어 계열 패킷 |
| 이동 | 150 | 위치/입력/차량 이동 계열 |
| 기타 총량 | 400 | 위에 속하지 않는 모든 패킷 |

- **행동** — 초당 상한을 3초 연속 초과하거나, 상한의 5배를 한 윈도우 안에 돌파하면
  킥. 2초 연속 초과 시 콘솔 경고. 모든 상한은 바닐라 실전 최대치의 3~5배라 정상
  플레이를 건드리지 않는다.
- **플러그인 메시지** — 단일 64 KiB 초과 또는 초당 256 KiB 예산을 3초 연속 초과 시
  킥 (브랜드/리소스팩 계열은 수십 바이트).
- **설정** — `security.packet-guard.enabled` (기본 `true`)로 전체 on/off.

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
| `meteus.db` | SQLite 영속 데이터 (유저/길드/랭킹/Economy/신고/...) |
| `replays/` | 신고 시 캡처된 gzip 리플레이 파일 |
| `proxy-runtime/` | 임베드된 Velocity 프록시 런타임 (첫 실행 시 채워짐) |
| `logs/` `crash-reports/` | 런타임 로그 |

## 리플레이 / 신고 시스템

유저가 `/report` 로 신고하면 **해당 시점 직전의 전투가 자동으로 녹화·저장**되고,
관리자가 `/reports` GUI 또는 `/replay` 로 그 시간대를 NPC 재생으로 확인할 수 있다.

- **녹화** — 인스턴스 단위 10Hz 샘플링(2틱), 위치/회전(0.01°)/체력 + 화살·펄·포션 발사체.
  유휴 구간은 프레임을 생략(최대 5초 1프레임)해 메모리/디스크 비용을 대폭 절감.
  채팅/데미지/킬/입퇴장/블록 파괴·설치/무기·갑옷 교체는 밀리초 단위 이벤트로 기록.
- **신고** — `/report <닉> <사유...>` (최근 90초), 마지막 인자로 `N분전` 을 주면 그 시점부터.
  FFA/듀얼 인스턴스에서만 접수, 쿨다운 30초. 파일은 `replays/` 에 gzip 저장.
- **재생** — 녹화 당시 세계 템플릿(FFA 스키마틱 / 듀얼 평지 / SUMO)을 재현한 전용
  인스턴스에 스킨 입힌 NPC(무기/갑옷·스니킹 자세 반영) + 발사체를 보간 재생.
  재생/일시정지/배속(0.25~8x)/카메라 팔로우 지원. 진행률은 액션바로 표시.

`config.yml` 의 `replay.*` 키로 튜닝:

| 키 | 기본값 | 설명 |
|----|--------|------|
| `replay.enabled` | `true` | 기능 on/off |
| `replay.interval-ticks` | `2` | 샘플링 간격 (1 = 20Hz, 2 = 10Hz) |
| `replay.retention-seconds` | `300` | 링버퍼 보존 시간 (이보다 과거는 신고 불가) |
| `replay.default-capture-seconds` | `90` | 기본 캡처 구간 |
| `replay.max-capture-seconds` | `300` | 시간대 지정 상한 |
| `replay.cooldown-seconds` | `30` | 신고 쿨다운 |
| `replay.directory` | `replays` | 저장 디렉터리 |

> 한계: 캡처 시점 **이전에** 설치된 블록은 재생 세계에 복원되지 않으며(스키마틱
> 기준 신규 상태에서 시작), SUMO 듀얼은 평지 아레나 대신 SUMO 템플릿으로 재생된다.
> NPC 스킨은 비동기 로드라 늦게 반영될 수 있다.

## 라이선스

Private. 외부 배포 금지.
