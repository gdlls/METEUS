# Velocity 내장 단일 JAR — 2026-06-22

## 사용자 목표

> "벨로시티 아예 내장 시켜서 빌드된 jar 하나 딱 키면 프록시랑 viaversion으로 1.20.4 이상 완벽하게 다 들어올 수 있게 해줘"

즉 빌드된 JAR **하나만** 실행하면 백엔드 + Velocity 프록시 + ViaVersion/ViaBackwards가 모두 함께
떠서 1.20.4 이상 모든 버전 클라이언트가 접속 가능해야 함. 별도 프록시 다운로드/준비 단계 제거.

## 이전 상태와 차이

- **이전**: `scripts/prepare-proxy-runtime.ps1`로 Velocity/Via를 `proxy-runtime/`에 미리 받아둬야
  `ProxyLauncher`가 그걸 자식 프로세스로 띄울 수 있었음. 즉 "단일 JAR"이 아니라 "JAR + 미리 받아둔 런타임".
  또 `forwarding-secret`도 스크립트가 생성해서 `config.yml`에 동기화해야 했음.
- **이번**: Velocity/Via 바이너리를 **빌드 JAR 안에 내장**하고, 실행 시 자동으로 풀어서 띄움.
  secret도 자동 생성/공유. → 진짜 "JAR 하나 실행 = 전체 스택 기동".

## 변경 내용

### 빌드 측 — 바이너리 내장

- **신규 `scripts/fetch-proxy-binaries.ps1`**: `target/classes/proxy-bundle/`에 정규 이름으로 3개 JAR을 채운다.
  - `velocity.jar`, `plugins/ViaVersion.jar`, `plugins/ViaBackwards.jar`
  - 우선순위: 로컬 `proxy-runtime/`에 이미 받아둔 JAR이 있으면 **복사**(재다운로드 없음, 오프라인 빌드 가능),
    없으면 업스트림(Fill/Modrinth API)에서 다운로드. 멱등(이미 있으면 스킵).
  - 다운로드 실패는 빌드를 깨지 않음(exit 0) — 단 런타임이 내장 누락을 크게 경고.
- **`pom.xml`**: `exec-maven-plugin`을 `prepare-package` 단계에 바인딩해 위 스크립트를 자동 실행.
  `target/classes/proxy-bundle/`에 들어간 내용은 shade가 그대로 JAR에 포함.

### 런타임 측 — 자동 풀기 + 자동 설정 + 기동

- **`ProxyLauncher` 재작성** — 2단계로 분리(secret을 Auth 생성 전에 알아야 하므로):
  - `prepareRuntime(config, settings)` → 해석된 forwarding secret 반환. Auth 생성 **전** 호출.
    - 내장 바이너리를 `proxy-runtime/`로 풀기(이미 있으면 보존 — 운영자가 받아둔 더 최신 Via 유지).
    - forwarding secret 해석: config 값 → 없으면 `forwarding.secret` 파일 → 없으면 **자동 생성**.
      해석된 값을 `forwarding.secret`에 기록(Velocity가 읽음). config.yml은 건드리지 않음.
    - `velocity.toml` 생성(파일 없을 때만 — 운영자 수정 보존). config 값에서 포트/모드 등 파생.
    - 실행 중인 JAR 자신을 `plugins/meteus-version-bridge.jar`로 복사(항상 갱신 = 백엔드와 일치).
  - `maybeLaunch(config, settings)` → Velocity 자식 프로세스 기동. 백엔드 listening **후** 호출.
- **`ProxySettings.withForwardingSecret`**: 해석된 secret을 record에 반영해 `Auth.Velocity`가
  Velocity와 동일한 secret을 쓰게 함.
- **`Main`**: `prepareRuntime` 호출 → secret을 settings에 반영 → `createAuth`. 순서 보장.
- **`Config` 기본값 `proxy.type`: `none` → `velocity`**. 이제 바이너리 내장 + secret 자동생성이라
  fresh config로도 velocity 모드가 안전하게 부팅(빈 secret 크래시 없음). 기존 config는 키가 있으므로 무영향.

## 검증

### 빌드
- `mvn clean package` BUILD SUCCESS, **287 테스트 통과 / 0 실패**.
- 최종 JAR **67.7MB**(이전 44.8MB + 내장 프록시 ~25.6MB). 내장 확인:
  `proxy-bundle/velocity.jar`(17.8MB) + `plugins/ViaVersion.jar`(6.4MB) + `plugins/ViaBackwards.jar`(1.4MB)
  + 루트 `velocity-plugin.json`(브리지 플러그인 디스크립터).

### 단일 JAR 실기동 (격리 임시 디렉터리, 포트 25595/25596, 사용자 실서버 25565/25566 미접촉)
- 빈 디렉터리에 JAR 하나만 두고 `java -jar`:
  - 백엔드 로그: `Extracted embedded Velocity/ViaVersion/ViaBackwards` → `Generated a new forwarding secret`
    → `Wrote velocity.toml` → `Modern forwarding enabled` → `started on 0.0.0.0:25596`
    → `Launched Velocity: velocity.jar`.
  - Velocity 로그: `Loaded plugin meteus-version-bridge / viaversion / viabackwards` →
    `version bridge is ready on channel meteus:client_version` →
    **`ViaVersion ... 1.13 (393) ~ 1.21.11 (774)`** → `Listening on :25595` → `Done (1.53s)`.
- 상태 핑(의존성0 스크립트) 765/769/774 전부 `OK`(백엔드 MOTD 패스스루).
- mineflayer 실봇 PLAY:
  - `1.20.4`(ViaBackwards 경유): SPAWN OK → 9.80블록 이동 → **PLAY OK**.
  - `1.21.11`(네이티브): SPAWN OK → 12.18블록 이동 → **PLAY OK**.
  - 둘 다 `serverBrand=Minestom (Velocity)` = Velocity modern forwarding 경유 입증.
  - (health/food undefined는 임시 디렉터리에 월드가 없어서 — 실서버 lobby 월드에선 정상. 프록시 스택과 무관.)

### 기존 운영(사용자 실 config.yml: `proxy.type: velocity` + 실 secret + 25565/25566)과의 호환
- `prepareRuntime`이 기존 `proxy-runtime/velocity-3.4.0-566.jar`·Via·`velocity.toml`을 **보존**(풀지 않음),
  기존 secret 유지(파일 동기화만), 브리지 플러그인만 갱신. 즉 기존 설정 무해.

## 남은 실서버 QA (세션 규칙: 테스트 통과 ≠ 완전 완료)

- 정품 계정 실클라 1.20.4 / 1.21.x 로그인(온라인모드 강제) — 본 환경은 offline 모드로만 PLAY 실측.
- 실 lobby 월드에서 health/food/스폰 정상, GUI/FFA/듀얼/MACE 차단·허용 경로.
- 단일 JAR 첫 실행 시 25565/25566 동시 기동(사용자 호스트), 종료 시 Velocity 자식 정리.
