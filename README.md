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
| `combat` | 도끼 쉴드 무효화 등 컴뱃 룰 |
| `proxy` | Velocity/ViaVersion 설정, 자동 실행 |
| `performance` | MSPT 로깅, 디스패처 스레드 수 |
| `scoreboard` | 사이드바 표기 |
| `replay` | 리플레이/신고 시스템 (아래 참조) |
| `rncp` | RNCP 안티치트 (아래 참조) |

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
    ├── rncp/                     # RNCP 안티치트 (속도/비행/NoFall/클립/킬아우라/모드클라이언트)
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
| 안티치트(관리자) | `/a ac`, `/a ac <플레이어>`, `/a ac reset <플레이어>`, `/a ac toggle <체크>` |
| 리플레이(관리자) | `/reports`, `/reports <id>`, `/replay <id> \| pause \| resume \| speed <n> \| follow <닉> \| stop` |

**관리자 명령어는 모두 `/a`(`/admin`, `/관리자`) 아래로 통합**되어 있습니다.
기존의 `/op`, `/deop`, `/kick`, `/gamemode`, `/stealth`, `/spectate`,
`/proxy-rotate-secret` 최상위 명령어는 제거되고 `/a` 서브명령어로 대체됩니다
(`/a op`, `/a deop`, `/a kick`, `/a gm`, `/a stealth`, `/a spectate`, `/a proxysecret`).
`/stop`, `cban/give/setrank/setcoins/settokens` 은 콘솔 전용으로 유지됩니다.

### 운영진 역할 / 권한

권한 판정은 `OpManager`(순수 매트릭스 `canModerate/canAdmin/canOwner`)가
단일 진실의 원천이며, permission level 은 `Rank.getPermissionLevel()`
(OWNER=4, ADMIN=3, MOD=2) 로 통일합니다. ops.json 의 OP 는 항상 최상위 권한.

| 권한 | OWNER / OP | ADMIN | MODERATOR |
|------|:---:|:---:|:---:|
| `/a op`, `/a deop` | ✓ | | |
| `/a coin`, `/a token`, `/a rank` | ✓ | | |
| `/a proxysecret` | ✓ | | |
| `/a ban`, `/a unban`, `/a ipban`, `/a unbanip` | ✓ | ✓ | |
| `/a gm`, `/a statedit`, `/a elo`, `/a clanstatedit` | ✓ | ✓ | |
| `/a motd`, `/a stealth`, `/a boost`, `/a perf`, `/a axeshield` | ✓ | ✓ | |
| `/a spectate` | ✓ | ✓ | |
| `/a mute`, `/a unmute`, `/a tempban`, `/a kick` | ✓ | ✓ | ✓ |
| `/reports`, `/replay` (신고 처리/리플레이) | ✓ | ✓ | ✓ |
| `/a ac` (안티치트 상태/위반 조회) | ✓ | ✓ | ✓ |
| `/where` 타인 위치 조회 | ✓ | ✓ | ✓ |
| AFK 추방 면제 | ✓ | ✓ | ✓ |

> 과거 버그: ADMIN 랭크에 permission level 4 를 부여해 `isOp()` 로 오인되어
> 오너 전용 작업(op/deop/코인/랭크)까지 가능했던 권한 승격 누수를 수정했다.

## RNCP 안티치트 시스템

서버의 1.21.11 바닐라 패리티 물리 엔진에 맞춘 **서버 권위 검증 계층**이
`org.qoneq.minestom.rncp` 에 구현되어 있다 (이름: **RNCP**).

### 탐지 체크

| 체크 | 대상 핵 | 원리 | 기본 행동 |
|------|--------|------|:---:|
| `speed` | 과속/스피드 | **바닐라 물리 재시뮬레이션 대조** — 입력·마찰·충돌·스텝업까지 재현한 예측 위치와 보고 위치 비교 (시뮬레이션이 판정 가능한 순간만) | 자동 킥 + **롤백** |
| `flight` | 비행/호버/활공 | 점프 궤적을 지나치게 오래 공중 체공하며 낙하하지 않음 (물/엘리트라/레비테이션 제외) | 자동 킥 |
| `vertical` | 하이점프/에어점프/그래비티 | **바닐라 물리 재시뮬레이션 대조** — 수직 예측(중력·점프·입력)과 보고 dy 비교, 예측 불가 편차만 판정 | 자동 킥 + **롤백** |
| `groundspoof` | NoFall | 추락 중 착지 위장(onGround=true) 연속 감지 | 자동 킥 |
| `phase` | 블록 관통/클립 | 발·몸·눈이 완전 고체 내부로 진입 시 감지 | 자동 킥 + 롤백 |
| `reach` | 리치 핵 | 엔진이 이미 6.0 으로 거부하지만, 초과 공격 반복 시도 감지 (모니터링) | 알림만 |
| `killaura` | 킬아우라 | 시선 미정렬 연속 공격 / 1초 내 다중 타깃 스냅 / ≤150ms 내 120°+ 급회전 재공격 / **1.5초 내 22회+ 연타(쿨다운 무시 넉백 락)** | 알림만 |
| `aim` | 에임봇 | 이동 중 타깃 중심 1.5° 이내 정밀 조준이 6회 지속 | 알림만 |
| `velocity` | 안티노크백 | 서버가 준 넉백의 기대 상승 궤적(물리 모델) 대비 실제 상승이 50% 미만 (2회 연속 확인) | 알림 → **자동 킥**(8회 누적) |
| `rotation` | 비정상 회전/시선 | NaN/Inf 회전, 피치 ±90° 초과 — 바닐라 클램프를 벗어난 불가능한 값 | 알림만 |
| `badpacket` | 비정상 좌표 | NaN/Inf 좌표, 월드 경계 초과(±6e7) — 물리적으로 불가능한 값 | 알림만 |
| `timer` | 이동 타이머 가속 | 초당 이동 패킷 수(기본 80/s) 초과 지속 — 게임을 빠르게 돌리는 위변조 | 알림만 |
| `modclient` | 치트 클라이언트 | 접속 시 브랜드 페이로드에서 알려진 치트 클라이언트 식별 | 알림만 |

### 오탐 방지 (핵심 설계)

- **넉백 임펄스 = 판정 중지 + 착지 재기준선** — 서버가 넉백/폭발/윈드차지 속도를 준
  시점과 클라이언트가 속도 패킷을 받아 적용하는 시점 사이에는 핑만큼의 차이가 있고,
  그 사이 클라이언트는 이미 중력/항력을 적용받는다. 시뮬레이션이 원본 속도를 늦게
  주입하면 감쇠가 어긋나 <b>정상 넉백마저 오탐</b>한다(실제로 잡힌 버그). 따라서
  임펄스 직후부터 착지(또는 최대 80틱)까지 시뮬레이션 판정을 중지하고, 플레이어의
  실제 위치로 재기준선을 세운다. 안티노크백은 이 윈도우에서 Velocity 트래커(기대
  상승 vs 실제 상승, 핑 인지)가 담당한다.
- **상태 전환 후보** — 클라이언트는 서버보다 1~2틱 먼저 아이템 사용(0.2×)/스니킹
  속도를 적용한다(이 서버의 골든애플/포션/경험치 병 등 사용 빈도가 높다). 서버가
  감지하기 전 틱의 이동은 "이전 상태로도" 예측해 어느 쪽이든 맞으면 정상으로 본다.
- **텔레포트 자동 예외** — 엔더펄/리스폰/관전/인스턴스 전환(`EntityTeleportEvent`,
  대규모 점프)은 유예 후 기준선 재설정.
- **비정상 상황 제외** — 물/사다리·넝쿨/엘리트라(MACE 키트)/레비테이션/슬로우폴링
  (VANILLA 키트)/크리에이티브 비행/탈것/스펙테이터/OP 는 전부 제외. 얼음·슬라임·
  거미줄·소울샌드·꿀은 시뮬레이션 게이트에서 배제, 반블록·펜스·계단 표면은 충돌
  스텝업으로 재현, 카펫·압력판 위도 오탐하지 않는다.
- **롤백은 2회 연속 위반에서만** — 시뮬레이션/수직 롤백 모두 "물리적으로 불가능한
  편차"가 <b>2틱 연속</b>일 때만 수행한다. 패킷 정렬·상태 전환·입력 순서로 인한
  일시적 블립이 즉시 렉백을 만들지 않는다. 상태 전환/입력 지연이 감지되면 누적 위반을
  소거해 킥 누적도 막는다.
- **위반 레벨 감쇠** — 일시적인 오탐 블립은 0.5초마다 1씩 자연 감쇠.
- **행동 정책** — 물리적으로 확실한 이동 계열만 높은 임계값에서 자동 추방,
  확률적 신호(전투/모드 클라이언트)는 기본적으로 **스태프 알림만** 발생.
  자동 밴은 기본 꺼져 있어 억울한 밴이 없다.

### 성능 최적화

- **회전-only 이동 스킵** — `PlayerMoveEvent`는 위치가 실제로 변한 경우에만
  `isInWater`/`isClimbing`/`groundedCached` 블록 조회를 수행하고, 회전만 한 이동은
  `ACPlayerData.lastInWater`/`lastClimbing` 캐시를 재사용해 블록 조회를 **0회**로 줄인다.
  서버 입장에서 대부분의 이동 패킷이 회전만 바뀌는 경우가 많아 **hot-path 부하를 크게
  낮춘다**.
- **저비용 센서 우선** — 모든 이동 패킷에 대해 `runBadPacketCheck`(NaN/Inf 좌표),
  `runRotationCheck`(NaN/Inf 피치)를 가장 먼저 실행한다. 이 둘은 오탐이 불가능하고
  계산량이 매우 적어 핫패스에서 큰 오버헤드가 없다.
- **서버 틱 모델** — 착지/공중 틱, 상승 허용량(바닐라 물리 재귀), Velocity 트래커,
  타이머/거리 윈도우는 `endTick`에서 **서버 틱당 1회**만 갱신한다. 고프레임
  클라이언트가 이동 패킷을 여러 번 보내도 체공 틱/허용량이 부풀지 않는다.
- **상태 캐시 일관성** — 위치 불변 → 상태(물/사다리) 불변이므로 캐시 재사용이
  안전하다. 캐시 히트 시 `groundedCached`만 1회 호출한다.

### 프리캠 / 체력 인디케이터에 관해

- **프리캠(Freecam)** — 순수 클라이언트 렌더링 모드라 서버가 직접 "켜짐"을
  확인·차단할 수 없다(클라이언트측 렌더링을 강제로 끌 수 없고, 브랜드 페이로드는 개별
  모드를 담지 않는다). 이에 따라 **별도 차단하지 않고 RNCP 탐지 범위에서 제외**한다.
  프리캠을 통한 벽 너머 공격·시선 미정렬 공격 같은 일반 킬아우라는 `killaura` 체크가
  잡는다. 순수 렌더 모드 의심은 `/report` + 리플레이로 확인한다.
- **체력 인디케이터(Health Indicator)** — 다른 엔티티의 `LIVING_ENTITY_HEALTH`
  엔티티 메타데이터(`EntityMetaDataPacket`)를 읽어 정확한 HP를 노출한다. 서버가 막으려면
  이 메타데이터를 위장/누락시켜야 하는데, **현 프로젝트가 쓰는 Minestom 2026.04.13 은
  아웃고잉 패킷을 수정하거나 엔티티 메타데이터를 가로챌 공개 API가 없다**(패킷 수정
  이벤트 부재, `PlayerPacketOutEvent`는 cancel-only이며 viewer 엔티티 메타데이터는
  이벤트에서 제외, 체력은 엔진 내부 `LivingEntity#setHealth`가 메타데이터에 기록하고
  `EntityDamageEvent` 순서상 재마스킹 경쟁이 발생). 즉 **안전·확실한 차단은 엔진
  내부(메타데이터 기록부) 개조가 필요**하다. 억지로 만들면 정확 HP가 랜덤 누출되고
  남/자기 체력 UI가 깨질 수 있어, "억울한 피해 없음" 원칙상 **차단을 넣지 않는다**.
  근거: 엔진 소스 `MetadataImpl`/`MetadataHolder`/`LivingEntity#setHealth`,
  `PlayerPacketOutEvent`(cancel-only, viewable 제외).

### 설정 (`config.yml` `rncp.*`)

| 키 | 기본값 | 설명 |
|----|--------|------|
| `enabled` | `true` | 전체 on/off |
| `exempt-ops` | `true` | OP 면제 |
| `alert-staff` | `true` | 스태프 알림 |
| `alert-cooldown-seconds` | `30` | 체크당 알림 쿨다운 |
| `alert-min-level` | `3` | 알림 최소 레벨 |
| `<체크>.enabled` | `true` | 체크별 on/off |
| `<체크>.alert-threshold` | 체크별 | 알림 임계값 |
| `<체크>.kick-threshold` | 이동계열만 | 자동 추방 임계값 (0 = 끔) |
| `<체크>.ban-threshold` | `0` | 자동 밴 임계값 (기본 끔) |
| `speed.ground-buffer-blocks-per-tick` | `0.06` | 지면 과속 여유분 |
| `speed.air-buffer-blocks-per-tick` | `0.05` | 공중 과속 여유분 |
| `speed.air-carry-factor` | `0.96` | 공중 속도 핑 캐리 계수 |
| `speed.rubberband` | `true` | 불가능 과속 시 서버 권위 위치로 롤백 |
| `speed.impossible-overflow-blocks-per-tick` | `0.6` | 한계 + 이 값(b/t)을 넘는 속도는 물리적으로 불가능 → 롤백 판정 |
| `speed.rubberband-required-ticks` | `3` | 롤백 판정 연속 위반 틱 |
| `vertical.buffer-blocks-per-tick` | `0.04` | 수직 예측 허용오차 (예측값 대비 편차) |
| `vertical.rubberband` | `true` | 수직 예측 위반 시 서버 권위 위치로 롤백 |
| `flight.required-ticks` | `15` | 체공 판정 틱 |
| `groundspoof.required-ticks` | `3` | 착지 위장 연속 틱 |
| `phase.rubberband` | `true` | 클립 시 서버 롤백 |
| `sim.enabled` | `true` | 이동 재시뮬레이션 판정 on/off (임계값 체크의 상위 검증) |
| `sim.tolerance-blocks-per-tick` | `0.08` | 예측 대조 허용오차 — 부동소수 + 극미한 정렬 오차만 허용 |
| `sim.rollback` | `true` | 시뮬레이션 불일치 시 서버 권위 위치(예측 위치)로 롤백 |
| `sim.kick-threshold` | `6` | 시뮬레이션 위반 누적 킥 임계값 (0 = 끔) |
| `timer.max-moves-per-second` | `80` | 초당 이동 패킷 상한 — 이보다 많으면 시간 가속 의심 |
| `timer.moves-per-tick-threshold` | `4` | 틱당 이동 패킷 상한 — 지속 초과 시 시간 가속 의심 |
| `velocity.min-impulse-vy-blocks-per-tick` | `0.18` | 안티노크백 추적 시작 임펄스 최소 상향 속도 |
| `velocity.ratio-threshold` | `0.5` | 기대 상승 대비 실제 상승 비율 상한 (이보다 못 미치면 위반) |
| `omnisprint.required-ticks` | `3` | 방향/자세 위장 스프린트 연속 틱 |
| `aim.max-angle-degrees` | `1.5` | 이동 중 조준각 상한 (에임봇) |
| `aim.min-samples` | `6` | 에임봇 판정 최소 샘플 수 |
| `modclient.banned-brands` | (목록) | 치트 클라이언트 브랜드 |

**RNCP v4 — 이동 재시뮬레이션 (임계값 제거)** — 이동 검증을 "상한 + 여유분"이 아니라
<b>바닐라 1.21.11 이동 물리의 서버측 재시뮬레이션</b>으로 바꿨다.
`MovementSimulator` 는 뚜따 소스에서 이식한 수식을 그대로 쓴다:

- **입력 처리** — `KeyboardInput.tick` 정규화 → ×0.98 → 아이템 사용 배율(방패 1.0,
  그 외 0.2) → 스니킹 속도 → 방향 보정.
- **수평 가속** — mcpk.wiki 실측 수식(드래그 먼저): `V_t = V_{t-1}×0.546 + 가속`.
  단위 테스트로 바닐라 실측값을 정확히 재현한다: 걷기 4.317 b/s, 달리기 5.612 b/s,
  스니킹 1.295 b/s, 점프 정점 1.25블록.
- **충돌** — 바닐라 `Entity.move` 이식: 축 순서(Y → 지배 수평축) 스윕 + 스텝업 0.6.
  계단/반블록/울타리/천장을 실제로 시뮬레이션하므로 임계값이 필요 없다.
- **수직** — 중력 0.08/틱, 항력 0.98/틱, 점프 0.42+0.1×(부스트+1), 종단 −3.92 b/t.

`MovementSim` 이 이를 실제 이동에 연결한다: `ClientInputPacket` 변경 이력을 서버 틱
간격으로 복원해 클라이언트 입력을 재구성하고, 넉백/폭발/윈드차지 임펄스는 <b>판정
중지 + 착지 재기준선</b>으로 처리하며(v5, 아래), "검증 가능한 순간"(예외 환경·상태
변경·블록 변경·임펄스 유예 게이트 밖)에서만 예측 위치와 보고 위치를 대조한다.
어긋나면 <b>물리적으로 불가능한 이동</b>이므로 위반 + 2회 연속 시 서버 권위 위치
(예측 위치)로 롤백한다. 클라이언트는 입력이 바뀔 때만 입력 패킷을 보내므로 정지
구간 입력은 이력에서 복원한다.

**RNCP v5 — 이 서버 정상 움직임 전수 검증** — 키트/아레나/엔진을 직접 분석해
이 서버의 모든 정상 움직임이 시뮬레이션과 정확히 일치하는지 검증했다:

- **Speed II 포션**(DPOT/NPOT/SMP/MACE 키트) — 속성 기반으로 자동 반영, 단위 테스트로
  4.317×1.4 / 5.612×1.4 b/s 실측 재현.
- **넉백/윈드차지/폭발**(검·도끼 넉백, SMP·MACE 윈드차지, CRYSTAL 크리스탈,
  VANILLA 리스폰 앵커) — 임펄스 직후 판정을 중지하고 착지 시 재기준선. 시뮬레이션이
  원본 속도를 늦게 주입하던 감쇠 버그(정상 넉백 오탐)를 수정.
- **아이템 사용**(골든애플/포션/경험치 병) — 상태 전환 후보 + 사용 중 0.2× 속도
  실측 재현(방패 1.0× 유지).
- **엘리트라**(MACE)/느린낙하 화살(VANILLA)/엔더펄/물·용암·거미줄(UHC/SMP) —
  게이트/텔레포트/블록변경 예외.
- **건축**(UHC 플랭크, CRYSTAL/VANILLA 흑요석) — 블록 변경 게이트로 타워링/빌드
  오탐 차단.

**RNCP v6 — 실서버 봇 실전 검증** — 실제 서버 인스턴스(오프라인 테스트 config
`config-test.yml`, 포트 25577)에 mineflayer 봇을 연결해 안티치트를 종단 간 검증했다.
실전 테스트에서 **시뮬레이션이 아예 판정하지 못하던 버그 2건과 위반 누적이 킥에
도달하지 못하던 버그 4건을 발견·수정**했다:

- **시뮬레이션 미기동 (치명)** — `ClientInputPacket` 처리기가 `computeIfAbsent`로
  `ready=false` 상태의 `SimPlayer`를 먼저 만들고, `processMove`는 "sp가 null일 때만
  기준선"을 세워 `!sp.ready`에서 매번 조기 반환했다. → **`!ready`도 첫 이동으로
  취급해 기준선을 세우도록 수정**. 실제로 모든 이동이 "기준선만 갱신" 상태였고
  핵 신호가 전혀 잡히지 않았다.
- **위반 누적 소거 4건 (킥 불가)** — ① 같은 틱에 도착하는 정상 `player_input`이
  `serverTick <= lastSimServerTick` 판정으로 매번 누적을 0으로 리셋 → **3틱 이상
  늦은 입력일 때만 소거**로 완화. ② 같은 서버 틱에 중복 이동 패킷이 오면
  `elapsed<1`에서 기준선을 다시 세워 핵 속도를 흡수하고 누적을 지웠다 → **중복 틱은
  무시(판정도 재기준선도 안 함)**. ③ 시뮬레이션 롤백 텔레포트가 onMove의 5틱
  텔레포트 유예를 만들어 그 사이 이동을 흡수하고 `inputChangesInGap>1` 기준선을
  유발 → **롤백 텔레포트는 유예를 건너뛰고, `justRolledBack` 상태에선 재기준선 대신
  위반 누적을 유지**. ④ 경과 구간 입력 변화를 "패킷 수"로 세어 같은 상태 반복
  전송도 변화로 오인 → **실제 입력 상태 전환만 카운트**.

실전 검증 결과 (clean 빌드, `scripts/bots/ac-test.js`):

| 시나리오 | 결과 |
|------|------|
| 핵 봇 — 과속(+2b/t) / 에어점프(+1b/t) / 비행 호버 | **6회 위반 누적 → 자동 킥** (과속 단계에서 즉시) |
| 정상 봇 — 걷기/달리기/점프달리기/옆걸음/제자리점프 | **오탐 0** — 롤백·킥·알림 전무 |

`sim.kick-threshold`(기본 6)는 이제 핵을 실제로 추방하고, 정상 이동은 시뮬레이션과
정확히 일치해 전혀 건드리지 않는다. 봇 하네스 재현: 서버를
`java -Dmeteus.config=config-test.yml -jar target/minestom-pvp-1.0-SNAPSHOT.jar`로
띄운 뒤 `node scripts/bots/ac-test.js legit|hack` 실행.

**RNCP v3 기반 유지** — 수직 예측(중력 재귀 `(v−0.08)×0.98`)과 속도 한계는
시뮬레이션이 판정 불가능한 순간(구버전 클라이언트·예외 환경·임펄스 윈도우)의 알림용
폴백으로만 남는다. 신규 체크 `velocity`(안티노크백), `omnisprint`, `aim` 은 기본
모두 스태프 알림 전용이다.

**서버 특화 원칙** — 범용 안티치트가 아니라 이 프로젝트의 실제 위협만 검증한다.
이 서버는 1.21.11 쿨다운 전투라 클릭 속도가 이점을 주지 않아 **AutoClicker 를
제외**했고, 아레나에 물 게임플레이가 없어 **Jesus 를 제외**했다. 모든 이동/전투 검증은
넉백·폭발·윈드차지·텔레포트를 자동 예외 처리한다.

**롤백(러버밴드) 원칙 — 핵은 못 쓰게, 정상 유저는 안 건드리게** — 롤백은
"물리적으로 불가능한 신호"에서만 작동한다: 시뮬레이션 불일치(`rncp.sim.*` — 예측
위치와 보고 위치의 어긋남 자체가 불가능한 이동이므로 임계값 불필요), `phase`(발·몸·눈이
전부 완전 고체 내부), 폴백으로 남은 `speed`/`vertical` 임계값 롤백(한계 + 0.6 b/t
초과 등 절대 불가 여유). 전부 기본 **켜짐**이라 핵 유저는 서버 권위 위치로 되돌려져
이득을 볼 수 없고, 정상 유저는 시뮬레이션이 재현하는 움직임과 정확히 일치하므로
렉백되지 않는다. `velocity`(안티노크백)는 임펄스 수신 유예 + 2회 연속 확인으로 신호가
확실하므로 8회 누적 시 자동 킥(≈16회 넉백 무시 = 명백한 무한 콤보 핵). 확률적
신호(킬아우라/리치/에임/모드 클라이언트)는 기본 알림 전용으로 둔다.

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
