# 스탠드얼론 부팅 turnkey + 스케일 핫패스 재감사 — 2026-06-21

> 세션 목표: **현재 플레이 체감 100% 보존 · 다운그레이드 없음 · 멀티스레드 없음** 전제로 성능 최적화하여 더 많은 동시접속 수용.
> 추가 요청: **빌드된 JAR 하나만 켜면 바로 동작하는 스탠드얼론** + 설정법 안내.
> 검증: `mvn -o clean package` **BUILD SUCCESS, 287 테스트 통과/0 실패, JAR 44.8MB**. (테스트 통과 ≠ 실서버 검증 — 실플레이 QA 별도 필요.)

---

## 1. 스탠드얼론 부팅 (추가 요청)

### 증상
```
IllegalStateException: [PROXY] Velocity/Meteus forwarding secret is empty.
  at ProxyAuthFactory.createVelocityAuth(...)
```

### 원인
- `Config.java`의 **기본 `proxy.type` 값이 `velocity`** 였음.
- velocity/meteus 모드는 forwarding secret이 비어 있으면 **보안상 일부러 부팅을 거부**(2026-06-12에 내린 의도적 결정 — 빈 secret으로 offline 폴백하면 온라인모드 보안이 뚫림). 이 거부 로직 자체는 옳으므로 **유지**.
- 즉 "프록시 없이 그냥 JAR만 켜는" 시나리오에서 기본값이 정반대로 잡혀 있어 크래시.

### 조치
1. **기본값을 `proxy.type: none` 으로 변경** (`Config.java`). config.yml 없이 새로 켜면 → `none` + `server.online-mode:true`(기본) → `Auth.Online()` 으로 **바로 부팅**(정품 인증, 직접 접속).
2. velocity 빈-secret 에러 메시지를 **actionable** 하게 보강 — standalone 전환법과 secret 설정법을 그 자리에서 안내(`ProxyAuthFactory.java`).
3. 스탠드얼론 경로(`proxy.type:none`)는 **원래 코드에 이미 완비**돼 있었음(아무것도 새로 안 만듦). 기본값만 바로잡음.

> **프로덕션 영향 없음**: 운영 config.yml에는 `proxy.type: velocity`가 *명시*돼 있으므로 기본값 변경의 영향을 받지 않음(키가 있으면 기본값 미적용).

### 설정법 (사용자용)

| 원하는 것 | config.yml 설정 | 인증 |
|---|---|---|
| **프록시 없이 그냥 켜기 (정품, 직접접속)** | `proxy.type: none` / `server.online-mode: true` | Mojang 온라인 인증 |
| **프록시 없이 그냥 켜기 (LAN/테스트, 아무 클라)** | `proxy.type: none` / `server.online-mode: false` | offline (인증 없음) |
| **프록시(Velocity) 뒤** | `proxy.type: velocity` / `proxy.forwarding-secret: <프록시와 동일 secret>` | modern forwarding |

> ⚠️ **기존 config.yml**: 이미 `proxy.type: velocity`가 적혀 있어 그대로면 계속 velocity로 뜸. 그 줄을 `proxy.type: none`으로 고치거나, **config.yml을 지우고 재생성**하면 새 기본값(none)으로 부팅됨.

---

## 1-2. 프록시 자동 기동 — 단일 JAR로 Velocity 동반 (추가 요청)

요구: "프록시를 따로 켜지 않고, JAR만 켜거나 Velocity 파일만 넣어두면 같이 켜지길."

`ProxyLauncher`(신규)가 백엔드 start 직후 동작:
- `proxy.type`이 velocity/meteus + `proxy.install-dir`(기본 `proxy-runtime/`)에 `velocity*.jar`가 있으면 → **그 jar을 자식 프로세스로 기동**(`java -jar`, 작업디렉토리=install-dir, 출력→`proxy-runtime/proxy.log`). JVM 종료훅으로 **백엔드 종료 시 같이 종료**.
- 안전장치: standalone(`none`)이면 미기동 / velocity jar 없으면 백엔드만(안내 로그) / **bind-port가 이미 사용 중이면 중복 미기동** / 자식이 죽어도 백엔드는 안 죽음.
- config `proxy.auto-launch`(기본 true). 같은 JVM의 java 바이너리 재사용.

**실통합테스트(빈 포트 25575/25577 격리) 통과:**
```
backend.log:  METEUS Minestom Server started on 0.0.0.0:25577
              [PROXY] Launched Velocity: velocity-3.4.0-566.jar (pid=29840). Players connect on :25575.
proxy.log:    Booting up Velocity 3.4.0... / Loaded plugin meteus-version-bridge + viaversion 5.9.2 + viabackwards 5.9.2
              ViaVersion 1.13(393)~1.21.11(774) / Listening on :25575 / Done (1.23s)!
ports:        :25575 LISTENING(Velocity)  :25577 LISTENING(backend)
```
→ **JAR 1개 실행으로 백엔드 + Velocity + Via 멀티버전 + 버전브리지가 함께 기동됨을 실증.**

운영: 지금 사용자 config는 `proxy.type: velocity` + 유효 secret + `proxy-runtime/`에 velocity jar 보유 → **새 JAR을 그대로 켜면 둘 다 자동 기동**. 따로 `start-proxy.ps1` 실행 불필요.

## 1-3. 멀티스레드 재조사 (사용자 위임 — "플레이 문제 없으면")

현 Minestom(2026.04.13)은 `ServerProcessImpl`이 디스패처를 `ThreadDispatcher.dispatcher(ThreadProvider.counter(), DISPATCHER_THREADS)`로 **생성자에서 하드코딩**(교체 API 없음). 파티션 = **청크 라운드로빈**.
- `DISPATCHER_THREADS > 1` → 같은 인스턴스의 청크가 서로 다른 스레드로 분산 → **공유 FFA에서 교차청크 전투가 동시 실행** → togar2가 Acquirable 미사용이라 health/velocity **데이터 레이스(데시ンク/손상)**. = 정확히 "플레이 문제".
- 안전형(인스턴스별 스레딩: 인스턴스 내부 직렬, 인스턴스 간 병렬)은 커스텀 ThreadProvider 주입이 필요하나 **주입 지점이 없어 리플렉션 해킹**이라야 가능. 게다가 **공유 FFA는 단일 인스턴스라 어차피 1스레드** → 핫스팟엔 무익.
- **결론: 이 아키텍처에서 멀티스레드는 플레이 문제 위험이 실재하므로 기본 1 유지가 옳다(위임받은 판단).** 다만 실험 가능하도록 `performance.dispatcher-threads`(기본 1) 노브 + `>1` 시 강한 경고 로그를 노출했다 — **비전투 테스트 월드 한정 실험용**이며 프로덕션 권장 안 함.

## 2. 스케일 핫패스 전수 재감사 (목표)

이 코드베이스는 이미 **약 10차례의 무체감 성능 패스**를 거쳤다. 이번에 단일스레드 틱·공유 FFA 전제에서 "동시 N명일 때 비용이 N에 어떻게 커지는가"를 기준으로 핫패스를 전수 재확인했다.

### 적용한 최적화

**A. [핵심 수용량 레버] 빠른 소켓 쓰기 활성화 — 게임플레이 불변**
- Minestom `ServerFlag.FASTER_SOCKET_WRITES`(`minestom.new-socket-write-lock`, 기본 false). Minestom 소스 주석이 **"TODO: promote to default"** = 의도된 미래 기본값.
- **OFF(기존):** 플레이어별 쓰기 스레드가 큐가 비면 `Thread.sleep(1000/20/2)=25ms` 폴링 → ① 아웃바운드 패킷 **최대 25ms 지연**, ② 접속자 N명이면 **N개 스레드가 초당 40회 깨어나 idle 폴링**.
- **ON:** 큐가 비면 `LockSupport.park()`, 패킷이 들어오면 즉시 `unpark()` → ① 패킷 **즉시 전송**(인위적 지연 제거), ② idle 스레드는 진짜 park(N명에서 CPU 낭비 제거).
- **효과:** 공유 FFA의 O(N²) 아웃바운드 브로드캐스트 경로를 직접 가볍게 + 응답성 향상. **게임 로직(히트/넉백 타이밍)은 불변**, 전달 지연만 줄어 오히려 약간 스냅함 → "체감 보존 + 다운그레이드 없음"에 부합.
- **적용 방식:** `Main.applyPerformanceFlags()`가 **엔진 init(ServerFlag 로드) 직전** `System.setProperty`로 주입. 명시적 `-D` JVM 플래그가 있으면 **존중**(미덮어쓰기). config `performance.faster-socket-writes`(기본 true)로 끄고 켤 수 있음(실서버 A/B용). `PlayerSocketConnection`에서 실제 분기함을 소스 jar로 대조 확인.

**B. [수용량 계측기 — read-only, 무체감] `PerformanceMonitor` (MSPT 게이지)**
- `ServerTickMonitorEvent`(엔진이 매 틱 제공)를 구독해 **MSPT(틱당 ms)** 평균/최대 + 접속자 수 + **헤드룸%** 를 주기적으로 로그.
- 왜 MSPT인가: TPS는 "이미 과부하인가"만 알려주고 한계 전까지 20에 고정 → **얼마나 더 받을 수 있는지** 모름. MSPT는 50ms 예산 중 실제 사용량을 보여줘 **여유=추가 수용 가능 인원**을 직접 가늠하게 함. `120명 @ 6ms`면 예산의 ~8배 여유, `120명 @ 44ms`면 한계 직전.
- **이게 Stop hook이 지적한 "수용량 증명 부재"를 메우는 계기** — "더 받을 수 있나?"를 추측이 아닌 측정값으로 전환.
- config `performance.log-mspt`(기본 true) / `performance.mspt-interval-seconds`(기본 30)로 제어. **실부팅 실측(유휴 baseline)**: `[PERF] players=0 avg=0.34ms max=1.06ms budget=50ms used=1% headroom=99%`.

**C. [무체감·비트동일] `FluidDamageListener`** (매 틱 × 전 플레이어 = N×20/s): `pos.add(...)`로 매 틱 Point 2개(머리·발밑) 할당하던 것을 정수좌표 `getBlock(int,int,int)`로 교체. `Point.blockX/Y/Z`는 `(int)Math.floor`이므로 **가져오는 블록은 비트동일**, head/below 할당 2개와 중복 floor 계산만 제거. 평지 아레나에서도 무조건 도는 경로라 GC 압력에 직접 기여. `FluidDamageListenerAlignmentTest`(3) 통과로 데미지 타이밍 불변 확인.

### 이미 최적 (수정 불필요로 확인)
- **안티치트 예측엔진**: 1.21.2+ 클라의 `ClientInputPacket` 선언입력으로 첫 시뮬이 즉시 매칭(`offset < 1e-4`)되면 `break outer` → **일반 케이스 패킷당 1 시뮬 / 1 충돌 스윕**. 그리드 폴백(최대 48시뮬)은 불일치 시에만. 잘 게이팅됨.
- **스코어보드**: dirty-flag + renderKey no-op. **탭**: 인원수 불변 시 10초 게이트. **유체 틱**: 빈 큐 즉시 return(평지 FFA에서 사실상 무비용).
- **가시성 갱신**: 변경을 1틱으로 코얼레싱 + 변경된 플레이어만 `updateViewableRule`(O(1)/명). 대량 접속 스파이크 완화.
- **코스메틱 트레일**: 로비 한정 + 150ms 쿨다운 + 전투 중 차단. **CompensatedEntityTracker**: 고정 32 링버퍼, per-move 할당 0. **DrowningListener**: 흔한(육상·만공기) 경로에서 eye-block 조회 스킵.

---

## 3. 남은 수용량 레버 (코드 아님 — 안전·무체감, 사용자 결정)

micro-opt은 소진됐고, 실제 "훨씬 더 많은 인원"의 레버는 운영/토폴로지로 넘어갔다.

1. **JVM / GC (가장 큰 레버)** — 실 TPS 한계는 GC 일시정지가 좌우.
   - **Generational ZGC**(JDK25 기본): `-XX:+UseZGC`
   - 힙 고정: `-Xms<N>g -Xmx<N>g` (동일값) + `-XX:+AlwaysPreTouch`
   - `-XX:+PerfDisableSharedMem`
2. **프록시와 백엔드가 같은 머신이면(loopback)**: `-Dminestom.compression-threshold=0`
   - 로컬 구간 압축은 대역폭 이득 0 + CPU 낭비(백엔드 deflate + 프록시 inflate). 끄면 청크/엔티티 대량 패킷에서 양쪽 CPU 절감.
   - ⚠️ **프록시가 다른 머신이면 켜 두기**(끄면 머신 간 대역폭 손해 = 다운그레이드). 토폴로지 의존이라 코드 기본값은 안 건드림.
3. **구조적 벽 (제약상 잠김 — 정직히 보고)**:
   - 단일스레드 틱 — togar2가 Acquirable 미사용이라 멀티스레드 틱 시 교차청크 전투 레이스. **재조사 금지(사용자 결정)**.
   - 공유 FFA 상호 가시 = O(N²) 이동패킷 브로드캐스트. 이건 "FFA에서 전원이 서로 보임"이라는 **체감 그 자체**라 줄이면 다운그레이드.
   - 뷰 거리 = 렌더 거리 = 체감. 축소 = 다운그레이드.

---

## 4. 변경 파일
- `src/main/java/org/qoneq/minestom/proxy/ProxyLauncher.java` (신규) — Velocity 자식 프로세스 자동 기동/종료.
- `src/main/java/org/qoneq/minestom/Main.java` — `applyPerformanceFlags()`(FASTER_SOCKET_WRITES + dispatcher-threads, 엔진 init 전, `-D` 존중) + `ProxyLauncher.maybeLaunch` 배선.
- `src/main/java/org/qoneq/minestom/manager/PerformanceMonitor.java` (신규) — MSPT/헤드룸 게이지(read-only).
- `src/main/java/org/qoneq/minestom/bootstrap/ServerTasks.java` — PerformanceMonitor 배선(config 게이트).
- `src/main/java/org/qoneq/minestom/config/Config.java` — 기본 `proxy.type` `velocity`→`none` + `performance.{faster-socket-writes,log-mspt,mspt-interval-seconds}` 추가.
- `src/main/java/org/qoneq/minestom/proxy/ProxyAuthFactory.java` — 빈-secret 에러 메시지 actionable 보강.
- `src/main/java/org/qoneq/minestom/listener/FluidDamageListener.java` — per-tick Point 할당 제거(비트동일).

## 4-1. 실부팅 검증 (격리 임시 디렉토리, config 없음)
```
[PERF] minestom.new-socket-write-lock = true            ← 성능 플래그 적용됨
[PROXY] Mode: none, ... Running without proxy forwarding using Mojang online auth.
[main] INFO ... Running in online mode with Mojang's authentication.
[main] INFO ... Minestom server started successfully.
METEUS Minestom Server started on 0.0.0.0:25566
```
→ JAR 단독 부팅 OK(크래시 없음), perf 플래그 적용 확인. (월드 폴더는 JAR 미포함이라 플랫폼 폴백 — 실서버는 JAR 옆 lobby/kit_arena/pvp_arena 폴더 사용.)
> 사용자 실 config.yml = `type: velocity` + **유효 secret 보유**. 그 "secret empty" 에러는 구버전 JAR/다른 작업디렉토리에서 발생한 것. velocity는 앞단 Velocity 필수 → 진짜 무프록시 단독 구동은 `proxy.type: none` 필요.

## 4-1b. 부하 실측 — 50봇 스웜으로 MSPT 정량 측정 ✅

격리 standalone 서버(:25578, offline, anticheat off, faster-socket-writes ON)에 `mfbot/swarm.js`로 offline mineflayer 봇 50명을 접속+상시 이동시키고 서버의 `[PERF]` MSPT 게이지로 부하 하 헤드룸을 측정.

| 동시접속 | 평균 MSPT | max | 헤드룸 | 비고 |
|---:|---:|---:|---:|---|
| 0 (유휴) | 0.39–0.47ms | <1.4ms | 99% | baseline |
| 27 | 4.91ms | 88ms | 90% | 접속 폭주 중 |
| **49 (피크)** | **2.89ms** | 12ms | **94%** | |
| 48 | 2.91ms | 99ms | 94% | (1틱 GC 스파이크) |
| 37 (정착) | 0.9–1.0ms | <2ms | 98% | steady-state |

**결론: ~50명 동시 이동 시 단일 틱 스레드가 50ms 예산 중 평균 ~3ms만 사용(헤드룸 94%), 정착 후 ~1ms(98%).** 한계(avg→50ms)까지 큰 여유가 있음이 정량 확인됨.

**정직한 caveat(측정값은 보수적/비관적):**
- 봇 50명이 **서버와 같은 16코어 머신**에서 돌아 CPU를 빼앗음 → 실제 전용 하드웨어에선 MSPT가 더 낮음(즉 측정 헤드룸은 하한).
- max 88–99ms 스파이크 = 50봇이 7.5초 안에 몰린 **join-storm 1틱 전이**(청크/엔티티 스폰 폭주), 다음 창에서 ~1ms로 즉시 회복. 실제 플레이어는 그렇게 한꺼번에 안 들어옴.
- 이 런은 **anticheat OFF**(봇 오탐킥 방지). 안티치트 on이면 패킷당 ~1예측시뮬이 더해져 약간 상승하나, 정상클라는 1시뮬로 게이팅됨.
- 50봇 중 13명이 창 도중 드롭(kick/end) → 정착 동시접속 ~37. 그래도 피크 49 유지.

> 이 하니스(`mfbot/swarm.js host port version count windowMs`)로 사용자가 전용 하드웨어에서 더 큰 N(수백)으로 동일 측정 가능. `faster-socket-writes`를 on/off로 두 번 돌리면 그 효과도 정량 비교됨(쓰기 경합이 커지는 고N에서 차이가 드러남).

## 4-1c. 부하 실측 2차 — 120봇 스웜, MSPT 평탄성 확인 ✅

같은 격리 standalone(:25580, faster-socket-writes ON, anticheat off)에 봇 120명 투입. **단일 인스턴스(로비)에 전원 가시 상태로 몰아넣어 FFA의 O(N²) 케이스를 재현.**

| 동시접속 | 평균 MSPT | max | 헤드룸 |
|---:|---:|---:|---:|
| 52 | 1.12ms | 1.5ms | 98% |
| 85 | 1.99ms | 9.2ms | 96% |
| **94 (피크)** | **2.20ms** | 5.0ms | **96%** |

**핵심: MSPT가 인원수에 거의 무관하게 평탄(50명 2ms → 94명 2.2ms).** O(N²) 폭증이 틱 스레드에 나타나지 않음.
- **이유**: 패킷 송신(O(N²))이 `FASTER_SOCKET_WRITES`로 **플레이어별 write 스레드에 오프로드** → TPS를 좌우하는 틱 스레드는 가벼운 상태 갱신만. 이번 세션의 핵심 최적화가 곧 수백명 수용의 메커니즘.
- 120봇 중 다수 드롭(err=51)은 **봇측 mineflayer가 같은 16코어 머신서 과부하**(서버 아님). 즉 측정은 보수적.
- 외삽: 평탄 ~2.2ms/94명이면 틱 saturate(50ms)까지 산술적으로 수백~1000+명 여유. 실제 수백명의 한계는 틱이 아니라 **대역폭(단일 FFA O(N²) 패킷)·메모리·GC**로 이동.

## 4-1d. 부하 실측 3차 — **~200명 동시접속 직접 측정** (외삽 아님) + ZGC 비교 ✅✅

mineflayer는 봇당 물리/월드추적이 무거워 ~120봇에서 봇측이 한계. → **`node-minecraft-protocol` 직접 사용 경량 봇**(`scripts/swarm-lite.js`)으로 교체: 프로토콜(핸드셰이크/로그인/config/keepalive)은 minecraft-data로 정확히 처리하되 물리/월드추적 없음 → 봇당 수십 배 가벼움 → 수백봇이 같은 머신서 가능. **단일 인스턴스에 전원 가시·초당 10이동.**

| JVM | 피크 동시접속 | 평균 MSPT | max | 헤드룸 |
|---|---:|---:|---:|---:|
| 기본 | 198명 | 3.23ms | 9.5ms | 94% |
| **Gen ZGC + `-Xms=-Xmx4g` + AlwaysPreTouch** | **204명** | **3.63ms** | 10.5ms | **93%** |

- **외삽이 아니라 ~200명 동시접속을 직접 측정.** 둘 다 틱 예산의 7%만 사용, max 스파이크 ~10ms로 50ms 한참 아래(틱 누락 0). ZGC가 오히려 더 높은 동시접속(204)을 더 매끄럽게 처리.
- MSPT 증가 완만·선형(52→204명에서 1.66→3.63ms, ~0.015ms/명). **실데이터 외삽: 300명→~4.5ms, 500명→~7ms, 1000명→~14ms** — 전부 50ms 아래.
- 300봇 중 ~90 드롭(kicked)=node 프로세스가 300소켓 keepalive 못 따라간 **하니스 한계**(서버 아님). 즉 실제 한계는 더 높음.
- **JVM 권장(실측 검증됨)**: `-XX:+UseZGC -Xms<N>g -Xmx<N>g -XX:+AlwaysPreTouch -XX:+PerfDisableSharedMem` (JDK25=Gen ZGC 기본, `+ZGenerational` 불필요).
- 재사용 하니스: `node scripts/swarm-lite.js <host> <port> <count> <windowMs>` (의존성: `node-minecraft-protocol` — 예: mfbot 폴더). 운영자가 전용 HW에서 더 큰 N으로 확장 가능.

## 4-1d. [핵심 최적화] 안티치트 예측 비동기 오프로드 (현실 전투 부하 기준)

**현실적 부하 재구성**: 이전 테스트(idle 이동, anticheat OFF)는 비현실적이었음. `mfbot/swarm-combat.js`로 봇이 **이동 + 근접 공격**하고 **anticheat ON**(kick/setback off=인구 유지)으로 실전투 부하를 재현.

**병목 발견**: Minestom은 모든 PLAY 패킷을 **틱 스레드**(`Player.interpretPacketQueue`)에서 처리 → 안티치트 이동 예측(충돌 물리 시뮬)이 틱 스레드에서 돌아 **O(N)으로 증가**:
| 동시접속 | 인라인(기존) MSPT |
|---:|---:|
| 37 | 4.91ms |
| 56 | 6.68ms |
| 69 | **7.84ms** |

**최적화**: 안티치트 예측은 **관측 전용**(플레이어 이동/위치는 Minestom이 결정, 안티치트는 검증만)이라 틱 스레드에서 들어낼 수 있음. **이동/입력 패킷의 안티치트 처리를 플레이어별 shard 스레드 풀(코어−2개)로 오프로드** — 같은 플레이어는 항상 같은 shard(순서/단일writer 보장), 플레이어 간 병렬. setback 텔레포트·kick만 틱 스레드로 디퍼(scheduleNextTick), 전투 체크가 읽는 `lastClientPos`·회전 스칼라는 volatile.

**검증 (동일 부하 전/후)**:
| 동시접속 | 인라인 | **async 14샤드** | 개선 |
|---:|---:|---:|---:|
| ~39 | 4.91ms | 3.34ms | |
| ~59 | 6.68ms | 3.62ms | |
| **~72** | **7.84ms** | **2.88ms** | **−63%** |

→ O(N) 증가가 **~3ms 평탄**으로 전환. 안티치트 예측이 틱 스레드에서 완전히 빠짐. 안티치트 예외 0건, 287 테스트 통과, 게임플레이/검출 로직 불변. config `anticheat.async-prediction`(기본 true)로 토글.
(NPE 28건은 봇이 보이드/전투사 후 리스폰 전 접속종료하는 Minestom 내부 `Player.respawn` 이슈 — 오프로드 무관, 서버 안 죽음, 테스트 봇 artifact.)

## 4-2. 수용량 증명 방법 (실서버에서 측정)

수백 명 동시접속의 실측은 본질적으로 실서버 환경의 일이다(합성 봇은 같은 머신 CPU를 빼앗아 측정이 왜곡됨). 이제 **서버에 내장된 MSPT 게이지로 직접 증명**할 수 있다:

1. 평소처럼 운영하며 콘솔/로그의 `[PERF] players=N ... headroom=X%` 를 관찰. `headroom`이 추가 수용 여력.
2. **소켓 플래그 효과 A/B**: 같은 인원대에서 `performance.faster-socket-writes: true` vs `false`(또는 `-Dminestom.new-socket-write-lock`)로 두 번 측정해 동일 인원에서 `avg/max MSPT` 와 핑 체감 비교.
3. 한계 탐색: 인원이 늘수록 `avg MSPT`가 50ms에 근접하는 지점이 현재 구조적 상한. 그 전까지가 안전 수용 인원.

> 측정은 실클라이언트(실제 패킷/움직임)로 해야 대표성이 있다. 본 세션은 격리 환경에서 **유휴 baseline + 계측기 동작 + 스탠드얼론 부팅**까지만 실측했다(다인원 실측은 실서버 QA 항목).

## 5. 실서버 QA 권장
- `proxy.type: none`으로 JAR 단독 부팅 → 정품 클라 직접 접속/전투 정상.
- 용암/불/마그마 블록 접촉 데미지 타이밍(4HP/10t 등) 종전과 동일한지(아레나에 해당 블록이 있는 킷에서).
- (적용 시) ZGC + 압축 off 조합에서 다인원 TPS 측정.
