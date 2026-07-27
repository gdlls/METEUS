# RNCP 안티치트 v2 전면 재작성 보고서 (2026-06-12)

> 본 보고서는 2026-06-12 세션에서 수행한 안티치트 전면 재작성의 단일 기준 문서입니다.
> 이전에 휴면 상태였던 52파일 구버전 안티치트에 대한 과거 기록은 본 보고서로 대체됩니다.

---

## 1. 배경 — 구버전(휴면 52파일) 감사 결과

구버전은 `RNCPManager`가 어디서도 인스턴스화되지 않아 **완전 휴면**이었고, 코드 자체도
배선했다면 즉시 대량 오탐을 냈을 상태였습니다. 주요 결함:

### 배선 결함 (치명)
| # | 결함 | 영향 |
|---|------|------|
| 1 | `RNCPManager` 생성 0곳 | 전체 휴면 |
| 2 | `recordClick` 호출 0곳 | 오토클리커 체크 영구 무작동 (CPS 항상 0) |
| 3 | `addVelocity` 호출 0곳 | 넉백 보정 전무 → 피격 시마다 이동 체크 오탐 |
| 4 | `setLastTeleportTime` 호출 0곳 | 엔더펄(SMP/NPOT 킷) 텔레포트가 "Invalid motion"으로 오탐 |
| 5 | `PlayerMoveEvent`에서 `sameBlock` 스킵 | **서브블록 이동(대부분의 틱)이 기록 자체가 안 됨** — 히스토리/예측 전체 무력화 |

### 물리 모델 결함
- 시작 속도로 raw 위치델타 사용 (전 틱 말 마찰·중력 미적용) → 체계적 수직 오프셋
- 공중 가속이 바닐라의 1/10 (`0.1×0.026` vs 실제 `0.026`)
- 이속 포션 이중 계산 — togar2가 attribute modifier로 이미 적용하는데 상수에 또 곱함 (**DPOT/NPOT 킷 오탐 확정**)
- 물 수영 상승 0.4 (실제 0.04), 유체 흐름 밀림 ×20 과적용 (틱당 0.28 주입), 사다리 0.2/-0.3 (실제 ±0.15 클램프)
- 스텝(0.6) 미모델링

### 오탐 공장 체크 (대표 예)
- **Timer-A**: 2초 게이트당 카운터 1증가 → **접속 50초마다 전원 플래그** (완파)
- **Flight-D "Jetpack"**: 낙하 12틱이면 플래그 → 모든 낙하가 "제트팩"
- **Jump-A**: 틱당 ΔY>1.3 플래그 → **메이스 윈드버스트(2.2 발사) 오탐 확정**
- **NoSlow-A**: 웅크리기 속도 0.05 임계 (실제 정상 ≈0.065) → 웅크리는 전원 플래그
- **Jesus-C**: 수면 부유(트레딩) = 정상인데 호버링 플래그
- Motion-D/F, BadPackets-C~F, Timer-B, Invalid/Crash/HackedClient/Baritone 등: 빈 스텁
- 자체 KeepAlive 발송 — Minestom 내장 keepalive 검증과 충돌 (미인식 id 응답 → 강제퇴장 리스크)

---

## 2. v2 아키텍처 — "서버에 박힌 엔진을 기준으로"

### 핵심 설계: 패킷 구동 + 단일 시뮬 + 엔진 재사용

```
클라 이동 패킷 4종 (위치/위치+회전/회전/지면상태)
   │  = 클라이언트 틱 1회
   ▼
[수집] ClientInputPacket(1.21.2+ WASD/점프/스프린트 선언) · 스윙 · Pong · 텔레포트확인
[캡처] PlayerPacketOutEvent: EntityVelocityPacket(교체형 넉백, 1/8000 양자화 재현)
       · ExplosionPacket.playerKnockback(가산형) · PlayerPositionAndLookPacket(텔레포트 id)
   ▼
PredictionEngine.sampleContext()  ← 블록/유체/속성 조회 틱당 1회
PredictionEngine.predict()        ← 틱당 시뮬 1회, 모든 체크가 결과 공유
   ▼
OffsetHandler (버퍼) → Speed/Flight/Jesus/Prediction 문맥 분류 → VL/셋백
+ 경량 체크: NoSlow·Sprint·GroundSpoof·Timer·PingSpoof (스냅샷만 읽음)
+ 전투 체크 (EntityAttackEvent): Reach·Hitbox·KillAura·AutoClicker·AutoBlock·Aim
```

### 서버 엔진 1:1 정합 (이번 요청의 핵심)
| 물리 요소 | 사용한 서버 엔진 |
|-----------|----------------|
| 충돌/스텝 | Minestom `CollisionUtils.handlePhysics` + 바닐라 스텝(0.6) 재현 |
| 블록 마찰/속도계수 | Minestom 블록 **레지스트리** (`registry().friction()/speedFactor()`) — 얼음/슬라임/소울샌드/꿀 자동 |
| 유체 밀림 | 서버 유체 엔진 `FluidFlowVectorCalculator.getFlowVector` + 바닐라 push(0.014/0.00233/네더 0.007) |
| 거미줄 | 전투 엔진 `VanillaCobwebPhysics.applyMovementMultiplier` (Weaving 포함) |
| 이속/점프 포션 | attribute(`MOVEMENT_SPEED`) — togar2 `CombatPotionEffects` modifier 그대로 반영 |
| 넉백 | togar2 `setVelocity`→`EntityVelocityPacket` 송신을 그대로 캡처 (라이브러리 무수정) |
| 사거리 | togar2와 동일한 `ENTITY_INTERACTION_RANGE` 속성 기반 |

### 바닐라 틱 순서 재현 (1.21.11 디컴파일 기준)
```
입력 임펄스(±1 → 웅크림×0.3 → 아이템사용×0.2 → ×0.98)
→ 점프(0.42+부스트, 스프린트 점프 ×0.2 yaw 부스트) / 수영 상승(0.04)
→ 지면 가속 speed×0.216/마찰³ · 공중 0.02(스프린트 0.026)
→ 사다리 클램프(±0.15) → 거미줄 이동배수
→ 충돌 이동(스텝 0.6) → 블록 speedFactor
→ 틱말 드래그: (x×마찰×0.91, (y−0.08)×0.98, z×마찰×0.91)
   ※ 드래그 마찰은 이동 "전" 지면 상태(f1) 기준 — 점프 틱도 지면 마찰
물: 0.8(스프린트 0.9) 드래그 + 0.005 중력 스텝 / 용암: 0.5 드래그
공중부양: y+=(0.05×(amp+1)−y)×0.2 / 저속낙하: 하강 시 중력 0.01
```

### 정확도 핵심 장치
1. **선언 입력 우선**: 1.21.2+ 클라가 보내는 `ClientInputPacket`을 1순위 후보로 — 보통 **틱당 시뮬 1회**로 1e-4 미만 일치. 입력을 속이는 치트는 격자 폴백(최대 48시뮬)과의 불일치로 잡힘.
2. **carry 자기보정**: 다음 틱 시작 속도는 예측이 아닌 **실측 이동 + 충돌 플래그**로 재구성 → 미세 오차 비누적.
3. **넉백 양자화 재현**: 클라가 받는 값 그대로 `(short)(v×8000)/8000` 적용.
4. **불확실 틱 무처벌**: 스텝 사용, 유체 경계, 시뮬 한도 초과 틱은 처벌·보상 모두 없음.
5. **면제 명시화**: 텔레포트(id 추적), 입장 40틱, 인스턴스 전환, 청크 미로딩, 탑승/비행.

---

## 3. 체크 구성 (52 → 24파일, 활성 12체크)

### 이동 (예측 엔진이 흡수 — 오프셋 문맥 분류로 운영 알림 유지)
- **Prediction/Speed/Flight/Jesus**: OffsetHandler가 오프셋을 상황 분류 (수평 우세=Speed, 공중 상승=Flight, 유체=Jesus). 버퍼 6 도달 시 VL, 10 도달 시 셋백.
- **Velocity**: 넉백 패킷이 윈도우(RTT+250ms) 내 한 번도 최적 후보가 못 되면 "넉백 무시" 증거 — 3회 누적 시 플래그. (구버전은 공격자에게 등록돼 방향이 거꾸로였음)
- **NoSlow**: 아이템 사용 중 지면 연속 6틱 평형속도 1.5배 초과 (속성 기반 → 포션 자동 반영)
- **Sprint**: 후진 스프린트(옴니스프린트) 연속 5틱
- **GroundSpoof**: onGround 클레임 vs 충돌 시뮬 불일치 연속 4틱

### 전투
- **Reach**: 눈→피격자 AABB 최단거리, 지연보상 ±1틱 후보 중 **최소값** 채택(정상에게 유리). 3.02 지속/3.35 즉시/생존식 초과 즉시.
- **Hitbox**: 보고된 시선 광선이 AABB+0.3 관용과 전혀 교차하지 않는 공격 (시야 밖 킬오라)
- **KillAura**: A 다중대상(300ms 내 3개) · B 스윙 없는 공격(패킷 순서 위반) · C 스냅-복귀 회전
- **AutoClicker**: 스윙 간격 통계 — CPS 22 지속/30 즉시, 간격 표준편차 <4ms (지터클릭 오탐 방지 여유)
- **AutoBlock**: 아이템 사용 중 공격 반복 (핑 지연 고려 버퍼 3회)
- **Aim**: 민감도 격자(GCD) — 회전이 step(f³×1.2°)의 정수배인지 2^24 고정소수점으로 판정.
  스무딩=격자 이탈, 지속 스무딩=격자 수렴 불능(전투 중에만 신호). 민감도 변경은 자동 재수렴.

### 패킷
- **Timer**: 초 버킷 — 연속 3초 22패킷/s 이상 (서버 스톨 버스트에 면역)
- **BadPackets**: 피치 ±90 초과(변조 클라 확정), NaN/Inf
- **PingSpoof**: 이동 패킷은 흐르는데 트랜잭션(play Ping/Pong) 15개+ 무응답

### 삭제 (27파일)
오탐 공장/스텁/서버 무관(블록 설치·파괴·탈것·엘리트라 없음): BoatFly, Elytra, EntitySpeed,
FastClimb, WallClimb, Strafe, Jump, Step, Motion, Jesus, Flight, Speed, Physics(파일),
Scaffold, Tower, FastBreak/Place/Use, Inventory, Baritone, HackedClient, Crash, Invalid,
Improbable, Criticals(서버 권위라 위조 불가, GroundSpoof가 커버), Velocity(파일 — OffsetHandler로 이동),
RotationAnalysisData, MovementSimulator.

---

## 4. 성능 최적화

| 항목 | 구버전 | v2 |
|------|--------|-----|
| 이동당 시뮬 | predict ×3회 이상 (체크마다 재실행) | **틱당 1회** (선언 입력 적중 시 충돌 계산 1회) |
| 클릭/공격/회전 기록 | `Deque<Long>` 박싱 + 매 틱 정리 | 프리미티브 링버퍼 (long[]/float[]) |
| 체크별 상태 | `Map<String,Object>` 박싱+문자열 키 | 타입드 필드 (조회·할당 0) |
| 블록 조회 | 체크마다 중복 `getBlock` | 틱당 1회 샘플링 공유 (`TickContext`) |
| 체크 디스패치 | 카테고리 맵→리스트 순회 + instanceof | 타입드 직접 호출 |
| 알림 | 매 플래그 스트림 생성 | 임계 도달 시에만, 스트림 제거 |
| 레이턴시 | 자체 KeepAlive 1초마다 전원 발송 (충돌 위험) | play Ping/Pong (id 대역 분리), Minestom keepalive 폴백 |
| 문자열 | 핫패스 String.format | 플래그 시점에만 |
| 스레딩 | OffsetHandler HashMap (워커 경합) | ConcurrentHashMap + 체크 인스턴스 무상태화 |

패킷 핫패스: 이동 패킷 4종을 instanceof 체인 최상단에 배치, PacketOut은 3개 instanceof 후 즉시 탈출.

---

## 5. 세션 중 발견-수정한 v2 자체 결함 (테스트가 잡음)

1. **틱말 드래그 마찰 시점**: 바닐라는 이동 "전" 지면 상태로 f1 결정 — 초기 구현은 이동 후 상태 사용 → 점프 틱마다 0.91 vs 0.546 불일치(스프린트 점프당 ~0.036 오프셋). 수정 완료.
2. **Aim 격자 붕괴 회피**: 치팅 샘플이 GCD 자체를 붕괴시켜 탐지를 빠져나가는 구조 → 수렴 후 이탈 샘플은 격자에 반영하지 않도록 분리 + "수렴 불능 반복" 자체를 전투 중 신호로 추가.
3. **MIN_PLAUSIBLE 하한**: GCD 노이즈 바닥(0.00098°)과 겹쳐 붕괴 판정 불능 → 바닐라 최소 step(0.0096°) 직하인 0.008°로 상향.
4. **겹친 넉백 소비**: 윈도우 내 2건 동시 대기 시 첫 매칭이 둘 다 삭제 → 매칭 항목만 소비.

## 6. 검증 결과

- `mvn test`: **270개 통과 / 0 실패** (기존 기준선 251 유지 + 신규 19: AimProcessor 6, 전투 기하 7, 틱말 드래그 6)
- `mvn clean package`: 성공 (shaded JAR 44.8MB)
- 부팅 스모크: `[RNCP] AntiCheat v2 initialized` → 인스턴스풀 15/15 → 포트 25566 오픈, 무예외

**테스트 통과 확인 — 실서버 QA는 별도로 필요합니다** (아래 §8).

## 7. 설정 (config.yml)

```yaml
anticheat:
  enabled: true          # 본 세션에서 true로 전환됨
  kick-enabled: true     # VL 임계 도달 시 퇴장
  kick-threshold: 60
  alerts-enabled: true   # OP 알림
  alert-interval: 5      # 누적 VL 5마다 알림
  setback-enabled: true  # 이동 위반 시 검증 위치로 되돌림
  checks:                # 체크별 토글 (선택)
    combat: {reach: true, hitbox: true, killaura: true, autoclicker: true, autoblock: true, aim: true}
    movement: {noslow: true, sprint: true}
    player: {groundspoof: true, timer: true, badpackets: true, pingspoof: true}
```

면제: OP, 크리에이티브/관전, allowFlying. 운영 중 오탐 의심 시 `kick-enabled: false`로 알림만 받는 관찰 모드 권장.

## 8. 실서버 QA 체크리스트 (필수)

정상 플레이 오탐 0 확인 (관찰 모드로 1세션 권장):
- [ ] 스프린트 점프 연속 (브릿지 무빙) — Speed/Prediction 알림 0
- [ ] DPOT/NPOT 신속 II 전투 — 이속 포션 정합
- [ ] 메이스 스매시 + 윈드버스트 자기점프 — Flight 오탐 0 (폭발 가산 넉백 캡처 확인)
- [ ] 크리스탈/윈드차지 넉백 피격 직후 무빙 — Velocity/Prediction 오탐 0
- [ ] 엔더펄 텔레포트 (SMP/NPOT) — 면제 동작
- [ ] UHC 물(버킷) 입수/수영/탈출 — Jesus 오탐 0
- [ ] 웅크리기·방패 들고 이동·먹으며 점프 — NoSlow 오탐 0
- [ ] 버터플라이/지터 클릭 고CPS 유저 — AutoClicker 오탐 0
- [ ] 핑 150ms+ 유저 전투 — Reach 오탐 0
- [ ] 듀얼 카운트다운 프리즈 → 시작 직후 — 텔레포트 면제 연쇄 정상
- [ ] (가능하면) 치트 클라이언트로 Speed/Fly/KillAura/Reach 탐지 확인

## 9. [2026-06-12 2차] 정밀도·처벌·성능 패스 — 핑 상한 전제 타이트닝

운영 정책: `PingKickManager`가 서버 평균 핑(25초 평활) 초과자를 퇴장 —
**핑 상한이 시스템적으로 보장**되므로 안티치트의 핑 관용을 전부 조임.
(3차에서 정책 자체를 평균+50ms·5초 검사 2회 연속으로 강화 — §11 참조)

### 보상 윈도우 타이트닝 (핑 상한 전제)
- 넉백 적용 윈도우: `max(150,RTT)+250ms` → `max(100,RTT)+150ms` (넉백 무시 탐지 ~2배 가속)
- PingSpoof 미응답 한계: 15 → **6** (정상은 1~2 이상 불가능)

### 오탐 0 수렴 (정확도)
- **아이템 사용 핑 스큐 제거**: 서버의 `isUsingItem`은 핑만큼 늦음 — 사용 중이면 감속 적용/미적용
  입력을 둘 다 시도해 예측 오탐 차단. NoSlow 실탐지는 NoSlowCheck(연속 6틱 통계)가 전담.
- 슬라임 착지(바운스 미모델), 물가 점프-탈출(+0.3 부스트 미모델) → 불확실 틱 처리
- 비유한(NaN/Inf) 좌표·회전이 시뮬 carry/회전 링버퍼를 오염시키지 않도록 진입 차단

### 빠른 감지 + 신규 탐지
- **Blink/패킷 보류 (Timer-B 신설)**: 트랜잭션 Pong은 도착하는데 이동 패킷 2.5초+ 공백 —
  바닐라는 매 틱 이동 패킷을 보냄. 로딩(클라틱 40+ 요구)/사망/텔레포트 중 제외로 오탐 차단.
- **BadPackets 확정 증거 즉시 퇴장 (`flagSevere`)**: 비유한 좌표/피치(B), 월드 한계 ±3.0e7 밖(C),
  피치 ±90 초과(A) — 누적 없이 즉시 킥 (kick-enabled=false면 VL 10 폴백)

### 완벽한 렉백 (셋백 강화)
- 단일 틱 1블록+ 이탈(EXTREME) → 누적 대기 없이 **즉시 셋백** (500ms 쿨다운 내장)
- 넉백 무시 확정 시 즉시 셋백 (안티KB 이득 박탈)
- 셋백 에스컬레이션 버퍼 10 → 8

### 성능
- 핫패스 변형 배열 정적화 (`new boolean[]` 틱당 할당 제거)
- 폭발 델타 0일 때 `Vec.add` 할당 생략, 넉백 큐 비었을 때 만료 스캔 생략

### 검증 (2차)
- `mvn test` 270/270, `mvn clean package` 성공, 부팅 스모크 예외 0건

## 10. [2026-06-12 3차] 핑 정책 강화 + 비상 듀얼 처리 (안티치트 외 서버 시스템)

### PingKickManager — 평균+50ms, 2회 연속 검사 시 퇴장
- 임계: 평균 **+100ms → +50ms**
- 판정: 단발 초과 즉시 처리 → **5초 검사 2회 연속 초과 시** 퇴장 (≈10초 지속 — 순간 스파이크 면제)
- 1회차 초과 시 본인에게 경고 메시지 ("지속되면 퇴장됩니다")
- 전투 중이면 **패배 처리(forceLoss) 후 퇴장** — 의도적 랙으로 전투 이탈 악용 차단
  (기존: 전투 중엔 퇴장 없이 패배만)
- 검사 통과 시 연속 카운트 리셋, 오프라인 엔트리 자동 정리, OP 면제 유지
- 킥 메시지의 "서버 평균(10s)" 오표기 → "(25s)" 수정 (실제 평활 구간)

### EmergencyManager — 듀얼도 전투처럼 처리
- 기존: TPS<15 + 핑>300 시 FFA 전투만 강제 종료, **듀얼은 방치**
- 변경: 동일 조건에서 해당 플레이어의 듀얼을 **무승부 중단**(`endDuel(arena, null)`,
  TPS 비상 분기와 동일한 처리) + 양측 메시지

### 검증 (3차)
- `mvn test` 270/270, 컴파일 무오류

## 11. 남은 한계 (의도적)

- 거미줄 진입 "첫 틱"의 부분 배수, 버블컬럼 상승, 수면 점프-탈출 0.3 부스트 — 불확실 틱으로 흡수 (킷 아레나에 해당 지형 희박)
- 1.8 레거시 클라(ViaVersion 등) 미고려 — 서버가 1.21.11 전용
- 시네마틱 카메라(F8)는 비전투 중 격자 신호에서 제외되나, F8 켠 채 전투하면 Aim-B 버퍼가 느리게 참 — VL 1.0/회라 킥 위험은 낮음
- Timer는 3초 윈도우라 1.1배 미만 미세 타이머는 관용 (정밀화는 트랜잭션 브래킷 필요 — 후속 과제)
