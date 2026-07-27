# 게임플레이 수정 8건 (2026-06-12)

실서버 QA 피드백 기반 버그픽스/UX 수정. 핵심은 **⑤⑥이 같은 근본 원인**(듀얼 공유 아레나 본체 파괴)이었다는 것.

## ⑤⑥ [핵심 버그] 듀얼 매칭 시 허공 낙하 + /lobby 미이동 — 공유 아레나 파괴

**근본 원인**: `WorldManager.createDuelSharedInstance()`는 이름과 달리 SharedInstance가 아니라
**공유 pvp_arena 본체(InstanceContainer)** 를 반환한다 (격리는 가시성 룰이 담당). 그런데
`DuelManager.endDuel()`의 인스턴스 정리가 `instanceof`로 분기해서:

```java
} else if (arena.getInstance() instanceof InstanceContainer container) {
    instancePoolManager.releaseInstance(container);  // ← unregisterInstance() = 파괴!
}
```

SWORD/AXE류 듀얼이 **한 판 끝날 때마다 pvp_arena 본체가 unregister(청크 전부 언로드)** 되고,
`duelInstances` 캐시는 죽은 인스턴스를 계속 반환 →
- **다음 듀얼은 청크 없는 죽은 인스턴스에 스폰 → 클라이언트가 허공에서 낙하** ("하늘에서 떨어짐")
- 죽은 인스턴스는 틱이 돌지 않아 **`setInstance(lobby)` future가 완료되지 않음 → /lobby 쳐도 게임만 끝나고 로비 미이동**

**수정 2중**:
1. `endDuel`: 정리 분기를 `arena.isSharedInstance()` 플래그 기준으로 — 공유 본체는 절대 정리하지
   않고, 개별(UHC/CRYSTAL/MACE) 풀 인스턴스만 `releaseInstance`. (기존 SharedInstance unregister
   분기는 현 구조상 도달 불가라 제거)
2. `createDuelSharedInstance`: 캐시에서 **등록 해제된 인스턴스를 걷어내고 재로드**하는 자가 복구
   가드 추가 — 혹시 다른 경로로 본체가 파괴돼도 다음 듀얼이 정상 인스턴스를 받는다.

## ① 화분 우클릭 시 꽃 인벤 유입 차단

기존 차단 코드는 블록만 재동기화(`BlockChangePacket`)하고 인벤토리는 그대로 둬서, 클라이언트
예측으로 들어온 **고스트 꽃이 인벤에 남았다**. cancel 시 `player.getInventory().update()`로
서버 인벤토리를 재전송해 고스트 아이템 제거. (`GeneralProtectionListener`)

## ② Kit FFA 스코어보드 — 전투 중에도 레이아웃 불변

`updateKitFfaScoreboard`가 전투 진입 시 상대 닉네임/거리 줄을 끼워 넣어 화면이 출렁였다.
해당 블록 제거 — 킷 FFA 스코어보드는 전투 여부와 무관하게 항상 동일. (`ScoreboardManager`)

## ③ FFA 전투 진입 시 듀얼 큐 자동 해제

`GameManager.startCombat()`에서 양측 모두 `duelManager.leaveQueue(player, true)` — 전투 중
매칭이 잡혀 끌려가는 상황 방지. 큐에 있었다면 "대기열에서 나갔습니다" 안내.

## ④ 듀얼 스코어보드 "목표: N점" 제거

`win_score` 라인 삭제. `score`(점수) 라인은 **목표 2점 이상 다회전 듀얼에서만** 표시
(기본 1점 듀얼은 항상 0-0이라 무의미). 파티전 스코어보드는 변경 없음.

## ⑦ 듀얼 승리 직후 듀얼 아이템 유입 차단

`LobbyManager.updateAllLobbyDuelItems()`의 대상 조건(`로비 || isWaitingInFFA`)에서 **FFA 출신
듀얼 참가자는 `isWaitingInFFA`가 true로 남아**, 승리 세리머니 중 인벤 슬롯 1에 듀얼 아이템이
꽂혔다. `duelManager.isInDuel(player)`이면 스킵 — 아이템은 로비 복귀 시 `giveLobbyItems`로만.

## ⑧ 로비 기본템 4종 이름 색상 다양화

클릭 라우팅이 Material 기준(`UtilityListener.isLobbyItem`)이라 이름 색 변경은 라우팅에 안전.

| 아이템 | 기존 | 변경 |
|--------|------|------|
| 킷 선택 (철검) | §e§l | **§a§l** (연두) |
| 듀얼 (다이아검) | §e§l | **§b§l** (아쿠아) |
| 통합 메뉴 (네더의 별) | §f§l | **§d§l** (연보라) |
| 치장품 (상자) | §f§l | **§6§l** (금색) |

KO/EN/JA 3개 언어 동일 적용. lore(§7)는 유지. (`i18n/Messages`)

## 실서버 QA 체크리스트

1. **SWORD류 듀얼 연속 2판 이상** — 2판째부터 정상 스폰(낙하 없음), 종료 후 로비 복귀 확인 ★핵심
2. 듀얼 중 `/lobby` — 게임 종료 + 즉시 로비 이동 + 핫바 지급
3. UHC/CRYSTAL/MACE 듀얼 — 풀 인스턴스 정상 회수(릴리즈 후 풀 보충 로그)
4. 화분 우클릭 — 꽃 안 들어옴 (이미 든 꽃도 사라짐)
5. Kit FFA 전투 진입/이탈 — 스코어보드 변화 없음
6. FFA 전투 시작 — 듀얼 큐 자동 이탈 메시지
7. 듀얼 승리 세리머니 3초 — 인벤에 듀얼 아이템 안 들어옴, 로비 도착 후 4종 지급
8. 로비 핫바 색상 — 4색 확인 + 우클릭 GUI 4종 정상 (라우팅)
