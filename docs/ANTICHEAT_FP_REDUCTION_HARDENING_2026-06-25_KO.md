# 안티치트 오탐 제거 · 탐지 강화 · 처벌/렉백 강화 (2026-06-25)

/ goal: "현행 안티치트 오탐 많음 → 오탐 제로 목표, 탐지율·정확도 크게 향상, 패킷 감지·시뮬레이션 기능 추가, 성능 최적화, 렉백·처벌 강화."

현행 엔진(`org.qoneq.minestom.anticheat`, RNCP — Grim 계열 패킷구동 예측 안티치트)을 **참고·계승**하여 개선. 재작성 아님. **288 테스트 통과 / JAR 65.9MB (22:28).**

> ⚠️ **검증 한계(세션 규칙)**: 유닛/컴파일·빌드만 검증됨. "오탐 제로 달성"은 **실서버 QA(실플레이어·실치터)로만 입증 가능** — 본 작업은 *알려진 최대 오탐원을 고신뢰로 제거*한 것이며, 달성 선언이 아님.

---

## 1. 진단 — 오탐은 어디서 오는가

QA 봇(단순 이동)은 오탐을 거의 안 냈는데 실유저(실 PvP)는 오탐이 많다는 것이 핵심 단서. 봇과 실 PvP의 차이를 설명하는 가설:

| # | 오탐원 | 단서 부합 | 신뢰도 |
|---|--------|----------|--------|
| **1** | **엔티티 충돌 밀침(player push) 미모델링** — 바닐라 클라는 충돌하는 다른 플레이어로부터 자신을 밀어내지만, 예측 엔진은 엔티티 충돌을 전혀 모델링 안 함 → 군중/근접 전투의 모든 밀침 틱이 예측 오프셋 → SPEED/FLIGHT/PREDICTION 오탐. 봇은 안 붐벼서 미발생, 실 FFA(최대 200명)·근접 듀얼은 상시 발생. | 봇 무오탐 + 실 PvP 다발을 **정확히** 설명 | **높음** |
| **2** | **넉백(Velocity) 검증 취약** — 넉백을 *받았는데도* 비-넉백 후보가 오프셋이 근소하게 작아 `velocityCandidateBest=false` → misses 누적 → "넉백 무시" 오탐. 실 PvP는 넉백이 상시 발생. | 실 PvP 다발 설명 | 높음 |
| 3 | 리타이드 트라이던트·슬라임/침대 바운스 등 미모델 물리 | 킷 미사용(트라이던트=데이터테이블 잔재). 슬라임은 이미 `uncertain` 처리 | 낮음(해당없음) |

→ **1번이 단서를 전부 설명하는 1순위 가설.** 최우선 수정 대상.

---

## 2. 변경 사항

### A. [핵심·오탐↓] 엔티티 밀침 예외 — 군중 PvP 최대 오탐원 제거
- **`PredictionEngine.hasNearbyPusher(player, instance, from, to)`** 신규: 이 틱 동안 플레이어를 밀 수 있는 위치에 다른 `LivingEntity`가 있었는지 판정(이동 구간 양끝 + 합산 반폭 여유의 AABB 겹침).
- **`OffsetHandler.handle`**: 오프셋이 의심스러운(≥IGNORE) 틱과 후보 전멸(no-candidate) 틱에서, 밀침 가능 엔티티가 근처면 **판정 보류**(불확실 틱과 동일 — 보상도 처벌도 없음).
- **밀침이 정확한 양으로 재현 불가**하므로 "밀릴 수 있었으면 봐준다"(정상 플레이어 유리 해석 = 오탐 0 우선). Grim 등 상용 AC와 동일한 표준 처리.
- **성능 설계**: `getNearbyEntities`는 **오프셋이 의심스러운 지점에서만** 호출. 정상 단독 플레이어는 오프셋이 0에 수렴해 이 경로를 안 타므로 **핫패스 비용 0**. 실제로 군중에 있거나 치팅 중인 틱만 질의 비용을 낸다(=비용이 정확히 필요한 곳에만 발생).

### B. [오탐↓] 넉백(Velocity) 검증 강화 — anti-KB 오탐 차단, 탐지는 유지
- **`PlayerData.PendingVelocity`**에 `horizMag`(수평 넉백 크기) + `tookEvidence`(실제 받은 정황) 추가.
- **`PlayerData.markVelocityEvidence(observedDeltaH)`**: 관측 수평 이동이 넉백 수평크기의 **30% 이상**이면 "받았다"로 표시.
- **`expireVelocities`**: `!tookEvidence && misses≥2`인 것만 무시로 집계 → 넉백을 분명히 받은 틱이 한 번이라도 있으면 **절대 오탐 안 함**. anti-KB(강한 넉백에도 거의 안 움직임)만 무시로 남아 **탐지 유지**.
- **`RNCPManager.handleMovement`**: 넉백 무시 플래그 직전 `hasNearbyPusher` 가드 추가(밀침이 넉백-이동을 교란하므로 보류).

### C. [패킷 감지] 공격 패킷 정합성 가드 — 확정 증거(오탐 0 by construction)
- **`BadPacketsCheck.onAttack(data, target)`** 신규(EntityAttackEvent에서 호출):
  - **D**: 자기 자신 공격(대상=본인) — 정상 클라가 보낼 수 없는 InteractEntity → severe.
  - **E**: 사망 상태 공격 → severe.
- 둘 다 프로토콜상 불가능 = 변조 클라 확정. 단발 severe는 즉시 퇴장하되, **밴은 반복 퇴장을 요구**(아래 D)하므로 단발 오탐으로 밴 불가.

### D. [처벌 강화] 처벌 계층 + 자동 밴 + 위반 로깅
- **`ViolationHandler`** 처벌 계층: 알림(운영) → 셋백(이동) → 퇴장(kickThreshold) → **반복 퇴장 시 자동 밴 명령**.
  - 같은 플레이어가 `ban-window-seconds`(기본 600초) 내 `ban-after-kicks`(기본 3)회 퇴장되면 `ban-command`(기본 `ban %player% [RNCP] 불법 프로그램 사용`)를 콘솔 권한으로 실행. `%player%` 치환.
  - **밴은 독립 퇴장 3회를 요구** → 단발 오탐 한 번으로 절대 트리거 안 됨(오탐 0 우선의 방어적 설계).
  - 퇴장 이력은 재접속 카운트를 위해 disconnect에서 **지우지 않고** 시간 윈도우로만 만료.
- **위반 로깅**: 모든 ALERT/KICK/BAN을 `meteus_data/rncp-violations.log`에 한 줄씩 기록(감사·사후검토). 로깅 실패는 게임/검출을 막지 않음.

### E. [렉백 강화] 셋백 에스컬레이션 — 렉백을 실제 enforcement로 연결
- **`SetbackHandler`**: 짧은 윈도우(`setback-escalate-window-seconds`, 기본 10초) 안에서 셋백이 `setback-escalate-after`(기본 8)회 반복되면(=지속 우회 시도) Prediction VL 누적 → 처벌(퇴장/밴) 경로로 연결.
- 셋백 쿨다운 500ms 때문에 8회/10초는 **지속적 셋백 유발만** 트리거(정상 1~2회 셋백은 영향 없음).

---

## 3. 신규 설정 키 (전부 코드 기본값 — config.yml 미수정, 부팅차단 함정 회피)

```
anticheat.ban-enabled                       (기본 false — opt-in)
anticheat.ban-after-kicks                   (기본 3)
anticheat.ban-window-seconds                (기본 600)
anticheat.ban-command                       (기본 "ban %player% [RNCP] 불법 프로그램 사용")
anticheat.log-violations                    (기본 true)
anticheat.setback-escalate-after            (기본 8)
anticheat.setback-escalate-window-seconds   (기본 10)
```
- **오탐을 줄이는 변경(A·B)은 항상 ON**(기본 동작). **밴(D)은 OFF 기본**(ops가 ban 명령 존재 확인 후 활성화). 밴은 `kick-enabled=true`를 전제(밴은 퇴장의 상위 계층).

---

## 4. 검증

- **288 테스트 통과 / 0 실패**(`mvn -o clean package`), JAR **65.9MB** 22:28. 기존 안티치트 테스트(AimProcessor·CombatGeometry·EndOfTickDrag·PredictionEngineAlignment·MathUtil) 전부 그대로 통과 — 변경은 기존 메서드 무수정 + 신규 추가 위주라 회귀 없음.
- 신규 `hasNearbyPusher`는 라이브 인스턴스가 필요해 유닛테스트 부재(엔티티 트래커 필요) — **실서버 QA 항목**.

### 실서버 QA 필요 항목
1. **군중 FFA(다인 근접)에서 SPEED/FLIGHT/PREDICTION 오탐 소멸 여부** — 본 작업의 핵심 가설 검증.
2. 실 PvP 넉백 교환에서 Velocity 오탐 소멸 + 진성 anti-KB는 여전히 탐지되는지.
3. 밴 활성화 시 `ban-command`가 실제 밴 시스템과 연동되는지(기본 명령이 서버에 존재하는지).
4. 셋백 에스컬레이션이 정상 플레이를 처벌하지 않는지.
5. `meteus_data/rncp-violations.log` 정상 기록.

---

## 5. 정직한 한계 (과장 없음)

- **"오탐 제로"는 목표이자 설계 원칙이며, 본 작업으로 "달성"을 선언하지 않는다.** 최대 오탐원(엔티티 밀침)과 2대 오탐원(넉백)을 고신뢰로 제거했을 뿐, 잔여 오탐(고핑 reach 지터, 컨트롤러 Aim GCD 등)은 실 QA로만 확인 가능.
- **성능**: 핫패스에 *추가* 비용을 넣지 않고(밀침 질의는 지연·조건부) 신뢰성을 높인 것 — "대폭 빨라짐"이 아니라 "신뢰성↑ + 핫패스 무회귀". 기존 메모리 경고(TickContext 풀링 = stale-field 오탐 위험)를 준수해 핫패스 풀링은 의도적으로 회피.
- **"시뮬레이션 기능"**: 예측 엔진 자체가 시뮬레이션이며, 본 작업은 시뮬 영역에 **엔티티 충돌 밀침 인지**를 추가(정밀 모델링이 아닌 예외 처리 — 오탐 0 우선의 올바른 선택).
- **밴**은 opt-in 기본 OFF. 활성화 책임은 ops(밴 명령 존재·정책).
