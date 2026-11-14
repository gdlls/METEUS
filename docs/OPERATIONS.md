# METEUS 운영 가이드 (`OPERATIONS.md`)

## 1. 진입점 스크립트 (`tools/`)

모든 빌드는 모듈·프록시·번들 서버 JAR을 생성하고, 모든 실행은 `deploy/network.json`과 `deploy/templates/`를 기준으로 설정을 생성해 기동한다.

| 스크립트 | 용도 | 예시 |
|---|---|---|
| `tools/build.ps1` | 플랫폼 모듈·프록시 빌드 및 단일 번들 서버 JAR 조립 | `pwsh tools/build.ps1` (번들 JAR 포함: `pwsh tools/build.ps1 -Bundled`) |
| `tools/run.ps1` | 네트워크 시작·정지·상태 확인·콘솔 명령 실행 (`tools/run.py` 래퍼) | `pwsh tools/run.ps1 start --profile prod --bundled` |
| `tools/test.ps1` | 단위 테스트·콘텐츠 검사(S16)·명령 트리 검사(S17)·봇 시나리오 실행 | `pwsh tools/test.ps1` |
| `tools/db.ps1` | PostgreSQL 상태 확인·SQL 실행·백업(`pg_dump`)·복원 | `pwsh tools/db.ps1 status`, `pwsh tools/db.ps1 backup` |

Python 직접 호출도 동일하게 동작한다:

```powershell
# 정식 운영 기동 (online-mode=true, 단일 번들 JAR 사용)
python tools/run.py start --profile prod --bundled

# 로컬 오프라인 봇 테스트 기동 (127.0.0.1:25565, online-mode=false)
python tools/run.py start --profile test

# 특정 인스턴스만 기동 / 정지
python tools/run.py start --profile test --only lobby-1,pvp-1
python tools/run.py stop

# 실행 상태 및 포트 확인
python tools/run.py status
```

---

## 2. 운영자 콘솔 명령 및 랭크 부여

프록시 및 각 백엔드 서버에 런타임 콘솔 명령을 보낼 수 있다(프록시는 제어 링크 HMAC 인증, 백엔드는 루프백 RCON 사용):

```powershell
# 운영진/VIP 랭크 부여 및 회수 (프록시 콘솔 전용)
python tools/run.py cmd proxy "rank <닉네임> set admin"
python tools/run.py cmd proxy "rank <닉네임> set vip 30d"
python tools/run.py cmd proxy "rank <닉네임> remove vip"
python tools/run.py cmd proxy "rank <닉네임>"

# 신고 목록 확인 및 처리
python tools/run.py cmd proxy "reports"
python tools/run.py cmd proxy "reports accept <신고ID>"
python tools/run.py cmd proxy "reports reject <신고ID>"

# 백엔드 진단 명령 (슬라임 복제 월드 누수 확인·스풀 즉시 반영·안티치트 면제 상태)
python tools/run.py cmd arcade-1 "meteuscore worlds"
python tools/run.py cmd pvp-1 "meteuscore drain"
python tools/run.py cmd pvp-1 "meteuscore anticheat <닉네임>"
```

지원 랭크(`Rank` 열거형):
- 일반/후원: `default`, `vip`, `mvp`, `diamond`, `elite`, `master`
- 특별/운영진: `youtuber`, `streamer`, `helper`, `mod`, `admin`, `dev`, `owner`

---

## 3. 인스턴스 증설·비우기·순차 재시작

1. **증설**: `deploy/network.json`의 `instances`에 항목(예: `{"id": "bedwars-4", "role": "bedwars", "port": 25634}`)을 추가하고 `python tools/run.py start --only bedwars-4`. 힙·정원은 `roleDefaults`에서 오고, 백엔드가 제어 링크로 인사하면 프록시가 동적으로 등록한다(프록시 재시작 불필요).
2. **예비 서버**: `"start": "onDemand"` 인스턴스(`bridge-1`·`buildbattle-1`·`tntrun-1`)는 전체 기동에서 빠지고 이름으로만 뜬다.
3. **비우기**: `python tools/run.py drain pvp-2` → 새 유저 배정 중지(경기 중인 유저는 그대로), `undrain`으로 되돌림. 프록시 콘솔 `backend list|drain|open|evacuate`.
4. **순차 재시작**: `python tools/run.py restart --rolling --wait 600` — 한 대씩 비우고, 유저를 다른 서버로 옮기고, 재시작하고, 열리면 다음 서버.
5. **감독자**: `python tools/run.py supervise --interval 5` — 죽은 서버·멈춘 서버(상태 보고 끊김)를 재시작(멈춤은 스레드 덤프를 남김). `start-prod.bat`이 기동 후 함께 띄운다.
6. **아케이드 게임 단독 서버 분리**: `platform/roles.properties`에 역할을 추가하고(`role.buildbattle=...`) `network.json`에 그 역할 인스턴스를 넣는다(코드 변경 불필요).

---

## 4. 장애 대응

- **PostgreSQL 일시 장애**:
  - 매치 결과는 각 백엔드 인스턴스의 `spool/matches/<matchId>.json`에 자동 저장된다(연결 오류일 때만). DB가 거절한 경기(제약 위반 등)는 `<matchId>.failed` + 사유 `.failed.txt`로 따로 두고 나머지는 계속 반영된다 — `.failed`는 사람이 사유를 보고 처리한다.
  - PostgreSQL 복구 후 30초 주기로 자동 반영되며, 즉시 반영하려면 `python tools/run.py cmd <인스턴스> "meteuscore drain"`을 실행한다.
  - PvP 서버(플러그인)는 전적을 메모리에 들고 5초마다 저장하며, DB가 없는 동안 실패한 저장은 복구 후 다시 쓴다(S19). 킬 기록(`pvp.kill_log`) 한 줄씩은 장애 중 유실될 수 있다.
- **서버가 죽거나 멈춤**: 그 서버 유저는 로비로 대피하고(접속 유지), 감독자가 재시작한다. 멈춘 서버는 5초 안에 배정에서 빠진다.
- **프록시 재시작**:
  - 백엔드 서버를 끄지 않고 프록시만 재시작해도 모든 백엔드의 `BackendLink`가 2초 주기로 재연결하여 제어 링크와 파티 사본을 자동 복구한다(S20 검증 완료).
- **외부 플러그인 JAR 혼입 오류(`plugins/ must not contain jars`)**:
  - METEUS는 `plugins/` 폴더의 외부 JAR 로드를 금지한다. 인스턴스 폴더의 `plugins/*.jar`를 삭제한 뒤 다시 시작한다.

---

## 4-1. PvP 서버(플러그인 `meteus`)

- 데이터: PostgreSQL `pvp` 스키마(전적·랭크전·킷 배치·경기 기록·킬 기록·규칙 동의). 친구·차단·파티·랭크 4종·뮤트는 네트워크 공용(`net`).
- 랭크: PvP의 `/setrank`(소유자·OP 4단계·콘솔만)와 프록시 콘솔 `rank`는 같은 랭크(YOUTUBER·MODERATOR·ADMIN·OWNER)를 바꾼다. `/staff mute`는 네트워크 뮤트.
- 원본 따라가기: `python tools/sync_pvp.py --dry-run` → `python tools/sync_pvp.py` → `gradlew :pvp:verifyPlugin` + PvP 봇 시나리오 → 커밋 → `platform/pvp/UPSTREAM.md`의 Base commit 갱신. METEUS가 고친 원본 파일 목록과 원본에도 보낼 수정(D48)이 그 문서에 있다.
- MineSkin API 키(이미지 MOTD 생성용, 네트워크에선 미사용)는 `deploy/secrets/mineskin.key`에 있다. 저장소에 올라갔던 키라 **새로 발급받기를 권한다.**
- 네트워크 리더보드의 PvP 보드(킷 14종 레이팅·킬·최고 연속 킬·전투 승리)는 PvP 서버 한 대가 1분마다 플러그인 데이터에서 옮긴다.

---

## 5. 정식 출시 전 실제 클라이언트 화면 체크리스트 (10분)

봇 시나리오가 패킷·데이터·규칙을 검증한 뒤, 실제 마인크래프트 클라이언트(`1.21.11` 및 `1.20.4`)로 아래 시각 요소를 최종 확인한다:

1. **메인 로비(`lobby2`)**: Mannequin NPC 12개 스킨·자세·두 줄 이름표(실시간 인원), 홀로그램 줄 간격, 사이드바·탭 헤더/푸터 그라데이션, 런치패드·더블점프 시 Grim 오탐/셋백 없음.
2. **Dialog 메뉴**: `1.21.11`에서 네이티브 대화창 레이아웃·버튼·입력창 확인, `1.20.4`에서 ViaBackwards 상자 GUI 대체 화면 확인.
3. **PvP(`pvp-1`, 플러그인 `meteus`)**: 첫 접속 규칙 동의 창 → `/동의`; 로비(lobby.schem)·NPC 5종(마네킹)·리더보드 홀로그램; `/friend`·`/party`가 플러그인 화면(4탭·머리)으로 열리는지; 연습장에서 서로 때려 전투 시작, 결과; **바닐라 킷 편집기**(원본에서도 실제 화면 확인 전 — 다계층 편집기의 아이템 배치·저장·되돌리기를 꼭 확인); 크리퍼 킷으로 TNT를 놓으면 점화된 TNT 1개·아이템 1개 감소, 킷을 바꾸거나 로비로 가면 다시 일반 TNT; 1대1 스폰이 마주 보는지; 전체 채팅이 `ADMIN 이름: 내용` 모양인지; 난투장 사망 시 아이템이 떨어지지 않는지; 다른 서버 친구에게 친구 요청이 가는지.
4. **BedWars / SkyWars / Arcade**: 각 게임 로비(`bwlobby`, `swlobby7`, `tblobby`, `nice`, `tntlobby1`)의 상위 10명 홀로그램 및 파쿠르 발판 동작.
5. **v6 전송 경로(정품 접속으로)**: 봇은 오프라인·Grim 면제라 아래는 사람 눈으로만 확인된다.
   - 정품 계정으로 접속(프록시 AES-NI 암호화 경로): 접속·서버 이동·재접속이 끊기지 않는지.
   - PvP 연습장·난투장에서 1~2분 교전: Grim 알림·셋백·넉백 이상이 없는지(`/grim alerts` 켠 운영진 계정으로).
   - 사람이 붐비는 로비에서 다른 유저 움직임이 끊기거나 늦게 나타나지 않는지, 멀리 갔다가 돌아왔을 때 유저가 다시 보이는지(트래커).
   - 서버 이동 직후 청크·조명이 깨지지 않는지, BedWars 블록 설치/파괴·SkyWars 눈 날씨 뒤 다른 유저가 들어와도 블록이 맞는지(청크 패킷 캐시).
   - 이상하면 해당 장치만 끄고 다시 본다: `-Dmeteus.wire.fast=false`(서버 묶음 경로), `-Dmeteus.grim.fast=false`(Grim 분배), `-Dmeteus.chunkcache=false`, `-Dmeteus.tracker.margin=false`, 프록시는 `run.py start --proxy-stock`(순정 Velocity).
