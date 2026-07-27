# 1.20.4+ 프록시 운영 메모

## 단일 JAR 내장 방식 (2026-06-22 갱신)

**이제 Velocity + ViaVersion + ViaBackwards가 빌드된 JAR 안에 내장된다. JAR 하나만 실행하면
프록시 전체 스택이 자동으로 함께 뜬다 — 별도 다운로드/준비 단계가 필요 없다.**

- 빌드 시 `scripts/fetch-proxy-binaries.ps1`(Maven `prepare-package` 단계에서 자동 실행)가
  Velocity/ViaVersion/ViaBackwards JAR을 `proxy-bundle/`로 넣어 shaded JAR에 포함시킨다.
  (로컬 `proxy-runtime/`에 이미 받아둔 JAR이 있으면 그걸 복사 — 재다운로드 없음.)
- 실행 시 `ProxyLauncher.prepareRuntime`가 JAR 안의 `proxy-bundle/`를 `proxy-runtime/`로 풀고
  (이미 있으면 보존), `forwarding.secret`을 자동 생성/공유하고, `velocity.toml`을 만들고,
  실행 중인 JAR 자신을 `meteus-version-bridge` 플러그인으로 복사한 뒤 Velocity를 자식 프로세스로 띄운다.
- 즉 운영자가 할 일은 `java -jar <빌드된 JAR>` 한 줄이다.

## 현재 구성

- 백엔드 Minestom 서버는 `config.yml`의 `proxy.type: velocity`(기본값)로 Velocity modern forwarding으로 동작한다.
  - `proxy.forwarding-secret`이 비어 있으면 `proxy-runtime/forwarding.secret`을 읽거나 **자동 생성**해서
    백엔드 Auth와 Velocity가 같은 secret을 쓰도록 맞춘다. 수동 secret 입력이 필요 없다.
- `scripts/prepare-proxy-runtime.ps1`는 이제 **선택 사항**이다 — 내장된 Velocity/Via 버전을 더 최신으로
  올리고 싶을 때만 실행한다(실행 후 `proxy-runtime/`의 새 JAR이 다음 빌드에 내장된다). 다음을 준비한다.
  - 최신 안정 Velocity 빌드
  - 최신 listed ViaVersion 빌드
  - 최신 listed ViaBackwards 빌드
  - `forwarding.secret`
  - `velocity.toml`
  - 백엔드 JAR 안에 포함된 `meteus-version-bridge` Velocity 플러그인 복사
- `meteus-version-bridge`는 로그인 단계에서 실제 클라이언트 프로토콜 버전을 백엔드로 전달한다.

## 왜 브리지 플러그인이 필요한가

Velocity 앞단에서 ViaVersion/ViaBackwards가 프로토콜을 번역하면,
백엔드 Minestom은 번역된 최신 프로토콜만 보게 된다.

이 상태로는 1.20.4 클라이언트와 1.21+ 클라이언트를 서버가 구분하지 못해서,
1.21 전용 콘텐츠를 잘못 노출할 수 있다.

그래서 `meteus:client_version` 로그인 플러그인 메시지 채널을 통해
원래 클라이언트 버전을 백엔드로 전달하고,
그 정보로 기능 노출과 진입을 안전하게 제어한다.

## 현재 보호 중인 항목

- `PVPKit.MACE`
  - 1.21+ 클라이언트만 사용 가능
  - 1.20.4 같은 구버전 클라이언트에서는 GUI에 안전한 `BARRIER` 아이콘으로 표시
  - FFA 선택, 듀얼 대기열, 듀얼 초대, 파티 배틀, 커스터마이즈 진입 모두 서버 측에서 차단

이유:
- MACE 키트는 `mace`, `wind_charge`, `density`, `breach`, `wind_burst` 같은 1.21 전용 콘텐츠를 사용한다.
- 이를 구버전 클라이언트에 그대로 보내면 표시 오류나 플레이 불능이 생길 수 있다.

## ViaVersion / ViaBackwards 설치 정책

- 현재 스크립트는 GitHub 최신 stable 대신 Modrinth의 최신 `listed` 빌드를 사용한다.
- 기본 채널은 `beta`다.
  - `ViaVersionChannel=beta`
  - `ViaBackwardsChannel=beta`
- 이유:
  - 최신 Java 클라이언트 지원은 stable보다 beta/snapshot에 먼저 들어오는 경우가 많다.
  - 현재 목표가 `1.20.4 이상` 접속 호환성 극대화이기 때문이다.
- 스크립트는 같은 플러그인의 구버전 JAR을 자동 삭제해서 중복 로드를 막는다.

### 2026-06-19 기준 확인된 상한

- ViaVersion Modrinth listed beta 메타데이터: `26.1`, `26.1.1`, `26.1.2` 포함
- ViaBackwards Modrinth listed beta 메타데이터: `26.1`, `26.1.1`, `26.1.2` 포함
- 아직 공식 listed 메타데이터에 `26.2` 표기는 확인되지 않았다.

즉, 현재 증거 기준으로는:
- `1.20.4` ~ `26.1.2`: 대응 목표 범위
- `26.2`: 아직 “완벽 지원”이라고 단정하면 안 됨

## 실행 순서 (단일 JAR)

1. `mvn clean package`  ← 빌드 시 Velocity/Via가 JAR에 내장됨
2. `java --enable-native-access=ALL-UNNAMED -jar target/minestom-pvp-1.0-SNAPSHOT.jar`

이 한 줄이면 백엔드 + Velocity + ViaVersion + ViaBackwards가 모두 함께 뜬다.
첫 실행 시 JAR이 자동으로 `proxy-runtime/`를 풀고 `forwarding.secret`/`velocity.toml`을 만든다.

유저 접속은 `25565` 프록시 포트로 받고,
백엔드는 기본적으로 `25566`에서만 받도록 구성한다(둘 다 `config.yml`에서 변경 가능).

### Via 버전을 더 최신으로 올리고 싶을 때 (선택)

1. `powershell -ExecutionPolicy Bypass -File scripts/prepare-proxy-runtime.ps1`  ← 최신 Velocity/Via를 `proxy-runtime/`로 받음
2. `mvn clean package`  ← 받아둔 새 JAR이 빌드에 내장됨

## 검증 (2026-06-22 실측)

빈 임시 디렉터리에서 단일 JAR 실행만으로:
- `proxy-runtime/`가 자동 생성되고 `velocity.jar`/`ViaVersion.jar`/`ViaBackwards.jar`/`forwarding.secret`/`velocity.toml`/
  `plugins/meteus-version-bridge.jar`가 풀림
- Velocity 부팅 → `meteus-version-bridge` + `viaversion` + `viabackwards` 로드, `Done`
- ViaVersion 지원 범위 `1.13 (393) ~ 1.21.11 (774)` 로그 확인
- 상태 핑 765/769/774 전부 OK(백엔드 MOTD 패스스루)
- mineflayer 실봇으로 `1.20.4`(ViaBackwards 경유) / `1.21.11`(네이티브) **로그인→스폰→이동** 전부 OK
  (`serverBrand=Minestom (Velocity)` 확인 = Velocity modern forwarding 경유 입증)

## 스크립트 보강 내용

- `config.yml`은 UTF-8로 다시 저장해서 인코딩 깨짐 재발을 막는다.
- 기존 `config.yml`이 UTF-8이 아니면 `MS949`로 읽은 뒤 UTF-8로 정규화한다.
- Velocity 다운로드 후 실제 JAR 존재 여부를 다시 확인한다.
- 생성되는 `start-backend.ps1`은 `--enable-native-access=ALL-UNNAMED`를 포함해
  JDK 25 환경의 SQLite 경고와 향후 제약에 대비한다.
- 생성되는 시작 스크립트는 스크립트 상대경로를 사용해 한글 경로 환경에서도 깨지지 않게 한다.

## 현재 검증된 내용

- Maven 컴파일 성공
- Maven 패키징 성공
- `target/minestom-pvp-1.0-SNAPSHOT.jar`에 `velocity-plugin.json` 포함 확인
- Velocity 부팅 시 다음 플러그인 로드 확인
  - `meteus-version-bridge`
  - `ViaVersion 5.9.2-SNAPSHOT`
  - `ViaBackwards 5.9.2-SNAPSHOT`
- 백엔드 부팅 시 Velocity modern forwarding 모드 활성화 로그 확인
- 프록시 자동 준비 스크립트가 최신 listed beta 빌드를 선택하는 것 확인

## 남은 실제 검증

- 실제 1.20.4 클라이언트 접속
- 실제 1.21.x 클라이언트 접속
- 실제 26.1.2 클라이언트 접속
- 각 버전에서 GUI, FFA, 듀얼, 파티 배틀, MACE 차단/허용 경로 확인
- 온라인모드로 Mojang 인증이 정상 강제되는지 실사용 검증
- ViaVersion / ViaBackwards가 `26.2`를 공식 listed 메타데이터에 올리는지 추적
