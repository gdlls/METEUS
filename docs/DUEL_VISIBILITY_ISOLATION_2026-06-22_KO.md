# 공용맵 가시성 시스템 점검 + 듀얼 완전 격리 — 2026-06-22

/goal: "가시 FFA 시스템을 공용맵 쓰는 모든 콘텐츠에 적용 확인/적용 + 상호작용 정상 차단 + 듀얼은 비참가자 관전 싹 차단 + 체감 지키며 더 나은 방안 권장"

## 0. 한 줄 결론

가시성 시스템(공용맵=전원가시 / 듀얼=격리 / 효과=실상대만)이 **모든 공용맵 콘텐츠에 일관 적용됨을 확인**했고, **듀얼이 같은 공유 pvp_arena의 다른 듀얼 페어에게 새어 보이던 실버그(누수 2종)를 닫았다**. 핵심 해법 = **가시성 예측 규칙을 단일 권위로 만들고, 그 규칙을 기본값("전원 가시")으로 리셋하던 raw 우회를 전부 제거**. 인스턴스 토폴로지(메모리상 버그 다발 지점)는 미변경 → 체감/안정성 보존.

**테스트 287 통과 / 0 실패, JAR 44.8MB. 실서버 QA(동시 2듀얼 격리) 별도 필요.**

## 1. 토폴로지 확인 — 공용맵 콘텐츠별 가시성

| 콘텐츠 | 인스턴스 | 가시성 | 상태 |
|--------|---------|--------|------|
| 로비 | `lobby`(공유) | 전원 가시 | 정상(예측규칙 true) |
| **Kit FFA**(SWORD/AXE/DPOT/NPOT/SMP) | `ffa`=kit_arena(**공유**) | **전원 가시**(대기자 관전 O) | 정상 |
| **비맵손상 듀얼**(SWORD/AXE/DPOT/NPOT/SMP) | `pvp_arena`(**여러 듀얼이 공유**) | **페어 격리**(관전 X) | **누수 발견 → 수정** |
| UHC/CRYSTAL/MACE 듀얼·맵손상 FFA | 풀 인스턴스(개별) | 인스턴스 격리 | 정상(맵손상이라 공유 불가) |
| 파티전 | 풀 인스턴스(`acquireInstanceAsync`, 개별) | 인스턴스 격리 | 정상 |

→ **"공용맵 쓰는 모든거"** = kit_arena(FFA) + pvp_arena(듀얼). 가시성 예측 규칙은 첫 스폰(`LifecycleListeners`)에서 **모든 플레이어에 적용**되며 이후 리셋되지 않음(아래 수정). 풀 인스턴스 콘텐츠는 인스턴스 분리로 자동 격리.

## 2. 발견한 실버그 — 듀얼 가시성 누수 2종 (공유 pvp_arena)

여러 비맵손상 듀얼이 **하나의 pvp_arena**를 공유하고, 격리를 **GameManager 예측 규칙에만** 의존(WorldManager 주석에 명시). 그런데 규칙을 우회/리셋하는 경로가 있었다:

1. **`DuelManager.setInvisible(player, false)`가 `player.updateViewableRule()`(인자 없음 = 기본값 "전원 가시"로 리셋)** 호출 → 듀얼 격리 규칙이 날아감. 호출처: `resetForNextRound`(멀티라운드 2R+), `handleDeath` 멀티라운드 리스폰, `restoreLobbyState`. → **멀티라운드 듀얼이 2라운드부터 같은 pvp_arena의 다른 듀얼에게 노출**. + `hideDefeatedPlayer`의 raw `updateViewableRule(viewer -> false)`도 예측 규칙과 충돌(리프레시 시 패배자가 다시 보일 수 있음).
2. **듀얼 종료 후 승자 3초 누수**: `endDuel`이 playerArenas에서 제거 → `isInDuel=false` → 승자의 예측 규칙이 `return true`(전원 가시)로 떨어짐 → 로비 TP까지 3초간 **동시 진행 중인 다른 듀얼 페어에게 승자가 보임**(패배자는 hidden이지만 승자는 아니었음).

## 3. 적용한 수정 — 예측 규칙을 단일 권위로 (체감 불변)

**원칙: 가시성은 오직 `GameManager.applyVisibilityRule` 예측 규칙이 결정한다. 어떤 코드도 규칙을 기본값으로 리셋하지 않는다.**

- **`GameManager.applyVisibilityRule`**: 은신 체크 뒤에 **`duelManager.isHiddenDueler(playerUuid)` → false** 추가. 패배/종료한 듀얼러를 규칙 자체가 숨김 → 이후 어떤 리프레시(새 듀얼 페어 입장 등)도 이들을 다시 드러낼 수 없음.
- **`DuelManager`**: `Set<UUID> hiddenDuelers` 신설 + `isHiddenDueler`/`onDisconnect` 노출.
  - `setInvisible(p, false)`의 **`updateViewableRule()`(기본값 리셋) 제거** → `hiddenDuelers`에서 빼고 **`gameManager.refreshVisibility(p)`(예측 규칙 재적용)**. 듀얼 중이면 "같은 아레나만", 로비면 "전원 가시"로 정확히 복원(리셋 아님).
  - `hideDefeatedPlayer`의 **raw `updateViewableRule(viewer -> false)` 제거** → `setInvisible(p, true)`가 `hiddenDuelers`에 넣고 예측 규칙 재적용(규칙이 false 반환).
  - `endDuel`: playerArenas 제거 직후 **승자·패자 둘 다 `hiddenDuelers`에 추가** 후 인스턴스 리프레시 → 종료한 페어가 진행 중 듀얼에서 즉시 사라짐(무승부/이탈 경로 포함). `restoreLobbyState`의 `setInvisible(false)`가 로비 복귀 시 해제.
- **`LifecycleListeners` 디스커넥트**: `duelManager.onDisconnect(player)` 추가 → 패배 hidden 상태에서 끊겨도 `hiddenDuelers`에 잔류 안 함(재접속 시 안 보이는 버그 차단).

**시너지**: 직전 세션의 코스메틱 파티클 수정(`sendPacketToViewersAndSelf`)도 viewer 규칙을 따르므로, 듀얼 중 트레일 파티클이 **상대에게만** 감(예전엔 pvp_arena 전체 = 누수였음).

## 4. 상호작용 차단 확인 — 이미 정상 (변경 0)

`상호작용도 정상적으로 막아야하고`:
- `LifecycleListeners`가 `CombatTargetFilter.setFilter(... gameManager.canInteract ...)` 설정. 폭발/스윕/투사체/스플래시/윈드차지/근접 전부 `CombatTargetFilter.canAffect` 통과.
- `GameManager.canInteract`: 듀얼이면 **같은 아레나만** interact, 한쪽만 듀얼이면 차단, FFA는 전투 페어만(미페어=챌린지 허용). → 비참가자에게 효과(메이스 AoE/폭발 등) 안 닿음. **이미 올바름.**
- 듀얼은 어차피 pvp_arena(FFA=kit_arena와 별 인스턴스)이고 효과는 같은 인스턴스 내에서만 → 크로스 인스턴스 효과 누수도 없음.

## 5. "더 나은 방안" 선택 근거 (예측 규칙 권위화 vs 인스턴스 격리)

- 가장 견고한 이론적 방안 = **듀얼마다 pvp_arena의 SharedInstance**(인스턴스 분리=절대 격리). 그러나 메모리에 **듀얼 인스턴스 생명주기가 버그 다발**(허공낙하/죽은 인스턴스/`/lobby` 미작동)로 기록됨 — 현 공유-본체 방식이 그 버그들의 수정 결과. 인스턴스당 전투피처 재적용·생성/해제 타이밍 리스크 실재.
- 채택한 **예측 규칙 권위화**는 ① 관측된 누수를 전 시나리오(단일/멀티라운드/무승부/동시진행/종료-시작 중첩)에서 닫고 ② raw 우회 제거로 "모든 플레이어가 항상 규칙 보유" 불변식 성립 → 견고 ③ 토폴로지 미변경 = 체감/안정성 보존. **"체감은 지키면서 더 나은 방안"에 부합**(흩어진 raw 규칙 → 단일 소스).
- 향후 최대 견고성을 원하면 SharedInstance-per-duel을 별도 작업으로 추진 가능(생명주기 신중 설계 필요). 현재는 미권장(리스크 대비 이득 = 예측 규칙이 이미 전 시나리오 격리).

## 6. 실서버 QA (테스트 통과 ≠ 실플레이 검증)

- **동시 2개 이상 SWORD/AXE 듀얼**을 pvp_arena에 띄워 서로 **안 보이는지**(가장 중요).
- **멀티라운드 듀얼 2R+**에서 다른 듀얼에 안 보이는지(리셋 누수 회귀 확인).
- 듀얼 종료 후 승자/패자가 진행 중 듀얼에게 **3초간도 안 보이는지**.
- 패배자 hidden 중 **디스커넥트→재접속** 시 정상으로 보이는지(hiddenDuelers 잔류 없음).
- Kit FFA는 여전히 **전원 가시**(대기자가 전투 관전), 효과는 **상대만** 영향.
- 듀얼 중 코스메틱 트레일이 상대에게만(관전자 X).
