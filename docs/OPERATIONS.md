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

## 3. 인스턴스 증설 및 인기 게임 서버 분리

1. **인스턴스 증설**: `deploy/network.json`의 `instances` 배열에 새 항목(예: `bedwars-3`, 포트 `25633`)을 추가하고 `python tools/run.py start --only bedwars-3`를 실행하면 프록시에 즉시 연결된다.
2. **아케이드 인기 게임 단독 서버 분리**:
   - `platform/roles.properties`에서 예를 들어 `role.buildbattle=core,buildbattle,viaversion,viabackwards,grim`을 추가하고 `role.arcade`에서 제외한다.
   - `deploy/network.json`에 `"role": "buildbattle"` 인스턴스를 추가한다(코드 변경 불필요).

---

## 4. 장애 대응

- **PostgreSQL 일시 장애**:
  - 매치 결과는 각 백엔드 인스턴스의 `spool/matches/<matchId>.json`에 자동 저장된다.
  - PostgreSQL 복구 후 30초 주기로 자동 반영되며, 즉시 반영하려면 `python tools/run.py cmd <인스턴스> "meteuscore drain"`을 실행한다.
- **프록시 재시작**:
  - 백엔드 서버를 끄지 않고 프록시만 재시작해도 모든 백엔드의 `BackendLink`가 2초 주기로 재연결하여 제어 링크와 파티 사본을 자동 복구한다(S20 검증 완료).
- **외부 플러그인 JAR 혼입 오류(`plugins/ must not contain jars`)**:
  - METEUS는 `plugins/` 폴더의 외부 JAR 로드를 금지한다. 인스턴스 폴더의 `plugins/*.jar`를 삭제한 뒤 다시 시작한다.

---

## 5. 정식 출시 전 실제 클라이언트 화면 체크리스트 (10분)

봇 시나리오가 패킷·데이터·규칙을 검증한 뒤, 실제 마인크래프트 클라이언트(`1.21.11` 및 `1.20.4`)로 아래 시각 요소를 최종 확인한다:

1. **메인 로비(`lobby2`)**: Mannequin NPC 12개 스킨·자세·두 줄 이름표(실시간 인원), 홀로그램 줄 간격, 사이드바·탭 헤더/푸터 그라데이션, 런치패드·더블점프 시 Grim 오탐/셋백 없음.
2. **Dialog 메뉴**: `1.21.11`에서 네이티브 대화창 레이아웃·버튼·입력창 확인, `1.20.4`에서 ViaBackwards 상자 GUI 대체 화면 확인.
3. **PvP(`pvp-1`)**: 킷 배치 편집기(왼손 슬롯 포함), 콤보 킷 교전 시 부양 넉백 및 Grim 오탐 없음, 처치 시 킬 메시지 스타일(무기 아이콘 hover) 및 승리 폭죽.
4. **BedWars / SkyWars / Arcade**: 각 게임 로비(`bwlobby`, `swlobby7`, `tblobby`, `nice`, `tntlobby1`)의 상위 10명 홀로그램 및 파쿠르 발판 동작.
