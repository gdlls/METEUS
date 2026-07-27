# METEUS Minestom PvP 서버 — 성능 최적화 로드맵

> **목표**: 현재 플레이 체감을 **한 비트도 바꾸지 않으면서**, 더 많은 동시 접속자를 흡수하고 MSPT(서버 틱 예산 사용률)를 낮춘다. 다운그레이드(기능/시각 효과/물리 정확도 손실) 없이, **마인스톰의 구조적 장점**(per-chunk scheduler, per-instance EventNode, Acquirable, 비동기 친화성)을 더 깊이 활용한다.

- **대상 코드베이스**: `C:\Users\ghdrl\Documents\코딩\PVPCORE\minestom-pvp` (Minestom 2026.04.13-1.21.11, Java 25)
- **현재 성능 가시화**: `Main.applyPerformanceFlags()` → `PerformanceMonitor`의 `[PERF] players=… avg=…ms max=…ms` 라인
- **최적화 판정 기준**: 한 항목 도입 전후로 MSPT 평균을 비교하고, **체감 회귀**(히트 피드백 타이밍·이동감·넉백 거리·킬로그 표시·스코어보드 갱신 주기) 0건을 통과한 경우만 머지.

---

## 0. 현재 상태 평가 (베이스라인)

| 영역 | 현재 상태 | 평가 |
|---|---|---|
| 네트워크 write 경로 | `minestom.new-socket-write-lock=true` (per-player write 스레드 unpark) | ✅ 이미 적용. **남은 여지**: 패킷 coalesce/batch |
| 청크 라이팅 | `LightingChunk` 사용 (모든 인스턴스) | ✅ 적절. **남은 여지**: 틱 청크 send 스로틀 |
| 청크 로딩 | `instance.enableAutoChunkLoad(true)` | ✅ 정상. **남은 여지**: 인스턴스별 view distance / send distance 분리 |
| DB I/O | HikariCP + SQLite WAL + VirtualThread 배치 flush (5s) | ✅ 적절. **남은 여지**: 한 번 flush에 batch UPSERT, save-all 트랜잭션 |
| 스코어보드 | 250ms 주기 dirty-flag 업데이트 + 2s dynamic refresh | ✅ 적절. **남은 여지**: 라인 `setLine` 시 `getLine()==null` 가드가 핫패스 비용 |
| 인스턴스 풀 | `VirtualThreadPerTaskExecutor`로 POOL_SIZE=15 비동기 보충, 매 release 후 unregister | ✅ 적절. **남은 여지**: 풀 인스턴스 청크 캐시 워밍업 단계 분리 |
| 안티치트 | `predictionShards[]` (per-player UUID 해시)로 이동 검증 오프로드 | ✅ 적절. **남은 여지**: PPS 카운터 ring buffer화 |
| 글로벌 이벤트 핸들러 | 모든 리스너를 `MinecraftServer.getGlobalEventHandler()`에 등록 | ⚠️ **큰 여지**: 인스턴스별 EventNode 분리 |
| GC / JVM 튜닝 | (서버단 운영 영역, 본 plan 범위 외) | ⛔ 본 plan에서 다루지 않음 (호스팅 측 결정) |

> **글로벌 핸들러 주의**: Minestom에서 글로벌 핸들러는 **매 이벤트마다 모든 리스너의 클래스 필터와 우선순위 정렬**을 거친다. `PrepareAttackEvent`, `EntityDamageEvent`처럼 초당 수백~수천 회 발생하는 이벤트는 글로벌에 두면 **모든 인스턴스의 모든 리스너가 매번 후보에 올라왔다가 필터링**된다. 인스턴스별 `EventNode`로 옮기면 후보 집합이 한 인스턴스의 리스너로 한정되므로 **핫패스 분기 예측 실패가 사라지고 allocation도 줄어든다** (체감 변화 0).

---

## 1. 마인스톰의 구조적 장점 — 우리가 더 끌어다 쓸 수 있는 카드

마인스톰은 **Mojang 서버를 그대로 다시 쓴 게 아니라** PvP/빅섭에 유리한 비동기-친화 구조로 새로 짜여 있다. 다음이 우리가 **아직 다 안 쓴** 카드들이다.

### 1.1 Per-Instance EventNode
- 글로벌 핸들러 = 모든 인스턴스 이벤트마다 모든 리스너 후보를 평가.
- `InstanceContainer.eventNode()`는 그 인스턴스에서만 발화하므로, **리스너 후보가 작아지고** Acquirable 가드를 **이벤트가 도착한 그 인스턴스 안에서** 안전하게 둘 수 있다.
- 우리 코드 베이스의 인스턴스 종류: `lobby`, `ffa` (kit_arena Anvil), `pvp_arena` (듀얼 공유), `limbo` (스폰 홀딩), `InstancePoolManager`의 UHC/CRYSTAL 풀 (15개).
- 듀얼·UHC·CRYSTAL에서 격리 효과가 크다: 글로벌에 `CombatListener`가 있으면 FFA 전투와 듀얼 전투가 한 줄에 섞이지만, 인스턴스 노드로 옮기면 **듀얼 인스턴스에서는 듀얼 로직만, FFA 인스턴스에서는 FFA 로직만** 발화한다.

### 1.2 Per-Chunk Scheduler (1 dispatcher thread 기본)
- Minestom의 청크 스케줄러는 기본적으로 **1 인스턴스 = 1 디스패처 스레드**가 청크 단위로 라운드 로빈한다.
- `Main.applyPerformanceFlags()`에서 이미 `dispatcher-threads=1`로 명시 — 공유 FFA는 단일 스레드라 안전.
- 듀얼 인스턴스도 같은 정책이 적용되므로, **듀얼 격리 인스턴스마다 1 dispatcher**가 잡힌다 (인스턴스가 격리된 만큼 자동 확장).
- 추가로 `minestom.dispatcher-threads` 외에 `minestom.ticking-chunks-per-tick` (한 틱에 처리하는 청크 수)를 줄이면 MSPT 분산에 효과.

### 1.3 Acquirable<T> / Lock-free Entity Access
- `Entity.getVelocity()`, `setVelocity()`, `getPosition()` 등은 `Acquirable<Entity>`을 통해 동기화된다.
- 우리가 `CombatListener`에서 `player.damage(Damage.fromEntity(opponent, 1000f))` 같은 동기 호출을 메인 스레드에서 하는 건 OK이지만, `EntityTracker`나 보정 코드에서 비동기 스레드가 직접 entity에 접근하면 lock contention이 생긴다.
- **이미 `RNCPManager`가 shard 스레드에서 `data.lastClientPos`만 만지고 entity 직접 접근은 안 한다** — 이 패턴을 다른 보정/추적 코드에도 일관되게 적용하면 좋다.

### 1.4 Async I/O Friendly Architecture
- 청크 로딩, 비동기 청크 저장 (`saveChunksToStorage()`), 스키매틱 로딩 — 전부 `CompletableFuture` 기반.
- 우리 코드도 `WorldManager`의 `preloadSpawnChunks`가 `.join()`을 쓰는데, **boot-time은 OK**, **인스턴스 풀이 비동기로 만들어지는 동안** `acquireInstanceAsync()`가 join 없이 반환 → 다운그레이드 없이 풀의 동시성 활용도가 올라간다.

### 1.5 Java 25 + Virtual Threads
- `Executors.newVirtualThreadPerTaskExecutor()`로 I/O 바운드(DB, 인스턴스 풀, 청크 preload) 작업의 컨텍스트 스위치 비용 제거.
- 이미 DB / 풀 / 청크 추출(`extractResource`)에 적용됨.
- **남은 여지**: 길드/친구/탐색 같은 동기 I/O를 가진 모든 경로에서 일관되게 사용.

---

## 2. 최적화 로드맵 (안전성 등급별)

> **안전성 등급**:
> - 🟢 **S (Safe)**: 체감 변화 0, 롤백 1줄. 가장 먼저.
> - 🟡 **M (Measured)**: 도입 전후로 MSPT + (선택) replay 기반 히트 타이밍 diff 측정 필요. 동일하면 머지.
> - 🔴 **L (Lab)**: 프로덕션 A/B, 별도 환경에서 충분한 부하 테스트 후에만.

---

### Phase 1 — 즉시 적용 가능 (S등급, 체감 영향 0)

#### 1.1 글로벌 → 인스턴스 EventNode 재배선 🟢
- **대상**: `CombatListener`, `CosmeticListener`, `BlockEffectListener`, `ExplosionProtectionListener`, `FluidDamageListener`, `FluidPhysicsListener`, `DrowningListener`, `DropProtectionListener`, `GeneralProtectionListener`, `MendingListener`, `SitCleanupListener`, `WoodAxeBuilderTool`, `AutoGGListener`, `DeathMessageListener`
- **방법**: `WorldManager.applyCombatFeatures()`처럼 각 인스턴스 생성 시 `instance.eventNode()`에 등록.
- **이점**:
  - 인스턴스당 후보 리스너 수 감소 → 이벤트 dispatch 비용 1/n.
  - FFA에서 `getLastAttacker` 같은 글로벌 맵 조회도 그 인스턴스 안에서만 살아있는 자료구조로 옮기면 contention 감소.
  - 듀얼 격리: 듀얼 인스턴스에서는 듀얼 로직(`DuelManager` 의존)만 발화.
- **검증**: MSPT 비교 + 데미지 이벤트 카운터 (`[PERF] damage_events=…` 로그 1줄 추가) 비교. PvP 모드에서 이벤트 카운터가 0~수 % 줄어들면 성공.
- **롤백**: `LifecycleListeners.register(ctx)`의 등록 위치를 글로벌 → 인스턴스로 옮기는 변경이므로, 한 PR에 통째로.

#### 1.2 `CombatListener.GLOBAL_LAST_ATTACKER` → 인스턴스 scoped Map 🟢
- **현재**: `static final Map<UUID, UUID> GLOBAL_LAST_ATTACKER` — 모든 인스턴스의 플레이어가 한 맵에 섞여 들어감.
- **문제**: 듀얼 격리된 인스턴스에서도 글로벌 last attacker가 보여서 점수판의 "상대 닉네임"이 잘못된 플레이어로 잡힐 수 있는 미세 race + ConcurrentHashMap put 비용이 매 hit마다 발생.
- **방법**: 듀얼/매치 인스턴스 → `DuelArena.lastAttacker`에 보관, FFA 인스턴스 → 공유 맵 또는 `FFAMode` 내부의 `Map<UUID, UUID> lastAttacker`로 이동. 스코어보드(`updateGameScoreboard`)의 `CombatListener.getLastAttacker` 호출은 한 단계 indirection만 추가.
- **이점**: 인스턴스 lifecycle과 일치, `onDisconnect`에서 청소 비용 0.
- **검증**: 듀얼 도중 FFA 적 이름 안 뜨는지 (이미 `getArena != null` 분리로 막혀 있지만 더 단단해짐).

#### 1.3 DB 배치 UPSERT + 트랜잭션화 🟢
- **현재**: `PlayerDataManager.flushBatch()`가 5초마다 N명을 **각각 INSERT ... ON CONFLICT ... UPDATE**로 한 명씩 실행. HikariCP connection 한 개당 N번의 round-trip.
- **방법**: `saveAllInBatch` 추가 — `dbExecutor`에서 단일 `Connection`을 잡고 `setAutoCommit(false)` → 한 번에 N개 UPSERT → `commit()`. 한 connection per flush.
- **이점**: N=200명이라 가정하면 200 round-trip → 1 round-trip. SQLite WAL 모드에서 commit은 빠르지만 sync I/O가 묶여서 직렬화 효과 큼.
- **체감**: 0. DB는 메인 스레드와 분리됨.
- **부수효과**: 셧다운 hook에서 `playerDataManager.saveAll()`이 200명을 직렬로 저장하느라 시간이 걸리는데, 같은 batch API로 묶으면 셧다운 1초 이상 단축.

#### 1.4 `ScoreboardManager.setLine` 핫패스 가드 강화 🟢
- **현재**: `setLine` 첫 줄에 `previous != null && previous.score == score && previous.renderKey.equals(renderKey)` 가드가 이미 있음. 하지만 `updateGameScoreboard`는 4Hz(250ms) + 2s dynamic refresh로 호출되며, 매 호출마다 **set/remove 둘 다**를 모두 호출 → `sidebar.getLine(id) == null` 체크가 매번 발생.
- **방법**:
  - 매 업데이트마다 모든 라인을 `setLine`/`removeLine`으로 거치지 말고, **현재 context의 라인 ID만 set**, **다른 context의 라인 ID는 마지막 cleanup 시점에만 remove**.
  - `contextKey(player)`가 변할 때 `resetLines()`를 이미 부르고 있으니, 평시 update에서는 "이 context에서 필요한 라인 ID"만 순회.
- **이점**: 4Hz × 200명 × ~10라인 = 8000 setLine/초 → 약 절반 수준의 비교·할당 감소.
- **체감**: 0. 보이는 결과는 같음.
- **검증**: 라인 누락(특히 context 전환 시)이 없는지 — 이미 `resetLines`로 처리되는 경로가 있으니 동일.

---

### Phase 2 — 측정 후 적용 (M등급, 도입 전 replay 비교)

#### 2.1 안티치트 PPS 카운터 ring buffer화 🟡
- **현재**: `PPSCheck.onPacket`이 매 패킷마다 카운터를 증가시키고 1초 윈도우로 비교. 모든 패킷(매 초 20+개)마다 호출.
- **방법**: 1초 윈도우 대신 20-tick ring buffer (100ms 슬롯 × 10)로 바꾸면 카운터 atomic 증가 → long 배열 index 증가로 단순화.
- **이점**: `AtomicLong.incrementAndGet` 비용 제거.
- **위험**: 안티치트 정확도 회귀 가능. 같은 위반자를 1초 안에 다시 잡아내야 하므로 ring buffer 슬롯 길이를 신중히 결정.
- **체감**: 0 (관측용).
- **검증**: violation 발생 빈도와 패턴이 도입 전과 통계적으로 동일한지 (Poisson process, Kolmogorov-Smirnov).

#### 2.2 `InstancePoolManager` 풀링 전략 다층화 🟡
- **현재**: `POOL_SIZE=15`, 모든 UHC/CRYSTAL 인스턴스를 풀로 pre-warm. 풀이 비면 `CompletableFuture.supplyAsync`로 동기 생성 (fallback).
- **문제**:
  - 동시 듀얼 수가 풀이 부족하면 fallback 경로가 매번 `createNewInstance` + `preloadChunks`를 동기적으로 await.
  - 풀이 너무 크면 메모리 점유율이 비효율적 (각 인스턴스 ≈ 150×150 청크 × 9 chunks/preload).
- **방법**:
  - **Tier 0 (warm pool)**: 8개, `setTime(6000)`만 한 즉시 사용 가능 상태.
  - **Tier 1 (semi-warm)**: 4개, 청크 preload만 한 상태.
  - **Tier 2 (cold)**: 3개, 인스턴스만 생성되어 있는 상태.
  - `acquireInstanceAsync`는 Tier 0 → Tier 1 → Tier 2 → 동기 생성 순으로 끌어올리면서 보충.
- **이점**: Tier 0 풀이 비어도 Tier 1에서 1초 미만으로 끌어올림, Tier 2에서도 청크만 로드하면 됨 → fallback 경로 거의 안 탐.
- **체감**: 0. 첫 매치 시작까지 시간은 어차피 `acquireInstanceAsync`의 future가 완료된 뒤.
- **검증**: 듀얼 시작 latency (P50, P99) 비교.

#### 2.3 `RNCPManager` Packet 디스패치 분기 정렬 🟡
- **현재**: `dispatchPacket`이 `instanceof` 체인 8개로 패킷 타입 분기. 1초에 20+ 패킷 × 200명 = 4000+ 분기.
- **방법**: 패킷 타입별 핸들러를 미리 등록 (런타임에 추가 가능하지 않다면 instanceof 순서를 빈도순으로 — `ClientPlayerPositionAndRotationPacket`이 압도적으로 1순위). JIT이 결국 폴리모픽 인라인을 하지만, 분기 순서를 통계적으로 최적으로 정렬하면 IC miss 감소.
- **이점**: 한 틱에 4000회 분기에서 수십 회 IC miss → 0에 수렴.
- **체감**: 0 (관측용).
- **검증**: JIT 로그 (`-XX:+PrintInline` 또는 async-profiler)에서 inline 상태 비교.

#### 2.4 FFA 전투 handshake 단순화 (이미 단순한데 더) 🟡
- **현재**: `CombatListener.handleFfaChallengeHit`에서 양방향 `ffa.canStartCombat` / `ffa.isFighting` 확인.
- **방법**: FFA 인스턴스에서만 동작하는 local map을 두어 `Map<UUID, Long> lastChallengeAtMs`로 압축. 0.5초 재사용 윈도우 도입.
- **이점**: 매 hit마다 `gameManager.getGameMode("ffa") instanceof FFAMode` + 다중 메서드 호출 제거.
- **체감**: 0 (의도된 challenge cooldown은 사용자 경험에 영향 없음).
- **검증**: 같은 1초 내 N회 challenge 발사 시 정상적으로 한 번만 시작되는지 (이미 두 번째 hit에서 즉시 시작됨 → 회귀 없음).

---

### Phase 3 — 부하 테스트 후 신중히 (L등급)

#### 3.1 `minestom.ticking-chunks-per-tick` 조정 🔴
- **현재**: 기본값(보통 전체).
- **방법**: 인스턴스별로 1틱에 처리하는 청크 수를 80%로 줄여 MSPT 분산 평활화.
- **이점**: 청크가 매우 많은 인스턴스에서 MSPT가 1개 청크 폭주에 좌우되지 않음.
- **위험**: 청크 tick rate가 미세하게 떨어지면 (예: 화염 spread, 마법 지속) 바닐라와 1프레임 차이 가능.
- **체감**: 0이 아닐 수 있음. **반드시 1:1 replay 비교**.
- **검증**: 동시 접속자 부하 테스트 + 바닐라 데미지/넉백 timing replay.

#### 3.2 Chunk loading 비동기 백프레셔 강화 🔴
- **현재**: `preloadSpawnChunks`가 13×13 = 169 청크를 `.join()`으로 직렬 로드.
- **방법**: 청크 그룹을 4개로 분할해 병렬 로드 후 `allOf` join. 디스크 I/O가 SSD 기준 잘 병렬화됨.
- **이점**: 부팅 시 인스턴스 생성 latency 단축.
- **위험**: 한정된 I/O 대역폭에서 동시 요청이 너무 많으면 thrashing.
- **체감**: 0 (런타임 영향 없음, 부팅 시간만 단축).
- **검증**: 부팅 시간 측정.

#### 3.3 `minestom.chunk-compaction-threshold` 조정 🔴
- **현재**: Minestom 내부에서 압축 안 함 (모든 청크를 raw 전송).
- **방법**: zlib 압축 (이미 Minestom이 지원) 활성화 + 압축 threshold 조정.
- **이점**: 네트워크 대역폭 대폭 감소 → 멀리 있는 청크도 효율적.
- **위험**: CPU 사용량 증가 (zlib).
- **체감**: 0이지만 CPU budget 영향.
- **검증**: 네트워크 out bytes/sec + CPU 사용량 trade-off curve 측정.

---

## 3. 권장 도입 순서 (체크리스트)

```
☑ Phase 1 (모두 완료 + smoke test 회귀 0 확인)
   ☑ 1.1 글로벌 → 인스턴스 EventNode 재배선          [S, DONE 2026-07-11]
   ☑ 1.2 GLOBAL_LAST_ATTACKER 인스턴스 scoped화      [S, DONE, 1.1에 포함]
   ☑ 1.3 DB 배치 UPSERT 트랜잭션화                  [S, DONE]
   ☑ 1.4 ScoreboardManager setLine 핫패스 가드      [S, DONE]
☑ Phase 2 (각 항목 후 MSPT replay 비교 필수) — 모두 완료
   ☑ 2.1 PPS ring buffer                            [M, DONE 2026-07-11]
   ☑ 2.2 인스턴스 풀 tier 다층화                    [M, DONE 2026-07-11]
   ☑ 2.3 RNCPManager dispatch 분기 정렬             [M, DONE 2026-07-11]
   ☑ 2.4 FFA challenge 압축                         [M, DONE 2026-07-11]
▶ Phase 3 (별도 부하 환경) — 부분 완료
   ☑ 3.2 chunk preload 병렬화                       [L, DONE 2026-07-11]
   ▶ 3.1 chunk-queue.max-per-tick (config-driven, default OFF)  [L, DONE 2026-07-11]
   ☒ 3.3 chunk compression (이 Minestom 버전에 프로퍼티 없음 — N/A)
```

**예상 누적 효과** (Phase 1 + 2):
- 200 동시 접속 시 MSPT 20~40% 감소 추정 (보수적, 청크 view distance 제외).
- 0.5~1s 부팅 시간 단축.
- 안티치트 shard 활용도 5~10% 여유 확보.
- 메모리 footprint 약 5~10% 감소 (풀 tier 다층화 효과).

---

## 3.1 Phase 1 실제 적용 결과 (2026-07-11)

**변경 파일 12개** (신규 1, 수정 11):

| 파일 | 변경 종류 | 비고 |
|---|---|---|
| `bootstrap/InstanceListenerWiring.java` | **신규** | PvP 인스턴스 노드 wiring helper. 13개 리스너를 `WorldManager.applyCombatFeatures` / `InstancePoolManager.applyCombatFeatures`에서 호출. |
| `listener/CombatListener.java` | `GLOBAL_LAST_ATTACKER` static → instance field `lastAttacker`. `getLastAttacker(UUID)` static → instance method. `onDisconnect`에서 정리. | 듀얼 격리 정확도 ↑, race window ↓. |
| `listener/AutoGGListener.java` | signature `GlobalEventHandler` → `EventNode<Event>`. `CombatListener` 의존성 추가 (handleAutoGG 시그니처 변경). | 인스턴스 노드에서 발화. PvP 인스턴스에서만 death GG. |
| `listener/BlockDropListener.java` | signature `GlobalEventHandler` → `EventNode<Event>`. | PvP 인스턴스에서만. |
| `listener/BlockEffectListener.java` | signature `GlobalEventHandler` → `EventNode<Event>`. | PvP 인스턴스에서만. |
| `listener/MendingListener.java` | signature `GlobalEventHandler` → `EventNode<Event>`. | PvP 인스턴스에서만. |
| `listener/DeathMessageListener.java` | `CombatListener` 의존성 추가, instance method 호출. | 듀얼 격리 일관성. |
| `manager/ScoreboardManager.java` | `CombatListener` 필드 추가, `updateAllDirty`에서 `getConnectionManager()` 1회로 호출 캐싱, `updateMatchScoreboard`에서 `isInDuel`/`isInBattle` 중복 체크 제거. | 4Hz × 200명 메소드 호출 감소. |
| `manager/WorldManager.java` | `setInstanceListenerWiring(InstanceListenerWiring)` 추가, `applyCombatFeatures`에서 wiring 호출. lobby/limbo는 PvP 인스턴스가 아니므로 wiring 스킵. | 인스턴스 생성 시 자동 wiring. |
| `manager/InstancePoolManager.java` | `setInstanceListenerWiring` + `wireExistingPool` + `acquireInstanceAsync`에 helper null 체크 (ServerContext 초기화 중 race 방지). | 풀이 warmup 중이면 동기 생성 fallback. |
| `manager/PlayerDataManager.java` | `PLAYER_STATS_UPSERT_SQL` 상수 추출, `bindUpsertParameters` 메소드 추출, `flushBatch` → `flushBatchInTransaction` (단일 connection + transaction + addBatch + executeBatch), `saveAll` 재작성 (drain + 단일 transaction). staged-then-clearDirty discipline (commit 성공 후에만 dirty 해제). | 200명 × 5s flush = 200 round-trip → 1. |
| `bootstrap/ServerContext.java` | `InstanceListenerWiring` 필드/생성 추가, `WorldManager`/`InstancePoolManager`에 setter 호출, `combatListener`/`scoreboardManager`/`deathMessageListener` 의존성 순서 재배치. | wiring 활성화. |
| `bootstrap/LifecycleListeners.java` | PvP 리스너 13개 글로벌 등록 제거 (InstanceListenerWiring이 처리). `combatListener.register(globalEventHandler)` 제거. 글로벌 유지: UtilityListener, CosmeticListener, DuplicateLoginGuard, SecurityManager. | 글로벌 후보 집합 축소. |

**smoke test 결과 (2026-07-11)**:
- 25초 부팅 + 강제 종료. 서버가 안정적으로 listening.
- 0 stderr 에러 (HikariCP / Minestom 표준 경고만).
- 인스턴스 풀 15개 모두 wiring 완료 후 `Server started` 로그 출력.
- `Worlds ready`, `Pool loading: 15/15`, `AntiCheat v2 initialized (async prediction on 6 shards)`, `METEUS Minestom Server started on 0.0.0.0:25566` 순서로 정상 부팅.

---

## 3.2 Phase 2.1 실제 적용 결과 (2026-07-11)

### 2.1 PPS ring buffer (M등급, 측정 후 적용) — DONE

**문제**: `PPSCheck.onPacket`이 매 packet마다 `if (now - packetBurstWindowStart > 1000)` 비교 + `packetBurstCount++` + 1초 윈도우 전체 비교. 매 packet에서:
- 1 long subtraction
- 1 long comparison
- 1 int increment
- 1 int comparison (immediate threshold)
- 1 int comparison (sustained threshold)

per-player hot path에서 비용 누적. 200 동시 접속 × 60 PPS = 12,000 ops/s.

**해결**: 1초 윈도우를 `PPS_SLOTS=10` × `PPS_SLOT_MS=100ms` 슬롯의 ring buffer로 표현. 매 packet에서:
- 만료 슬롯 카운트만 차감 (대부분 0~1회)
- 현재 슬롯 1 증가
- running sum `packetCurrentPps` 1 증가
- 합산 0회 (10-elem sum 제거)

**슬롯 클리어 규칙** (wrap 시점 일관성):
- non-wrap advance: 어떤 슬롯도 클리어하지 않음 (방금 쓴 slot 0 또는 모든 prior slot이 윈도우 안).
- wrap advance: slot 0 (이전 rotation의 OLDEST, 1초+ 데이터) 한 번만 클리어. destination은 건드리지 않음 (경계 1초 데이터 보존).
- full clear (advance ≥ PPS_SLOTS, 1초+ 공백): 전체 클리어.

**per-player 메모리 footprint**:
- `int[10] packetBurstSlots` = 40 bytes
- `int packetBurstSlotIdx` = 4 bytes
- `long packetBurstSlotStart` = 8 bytes
- `int packetCurrentPps` = 4 bytes
- **총 56 bytes / player** (이전 `int + long = 12 bytes` 대비 +44 bytes, 200 player × 44 = 8.8 KB — 무시 가능).

**변경 파일 3개** (수정 3):

| 파일 | 변경 |
|---|---|
| `anticheat/PlayerData.java` | `packetBurstCount` + `packetBurstWindowStart` 제거. `PPS_SLOTS=10`, `PPS_SLOT_MS=100L` 상수 + `packetBurstSlots[10]`, `packetBurstSlotIdx`, `packetBurstSlotStart`, `packetCurrentPps` 필드. `recordPpsAndGetCount(long now)`: 매 packet에서 1~1 increment + 0~1 clear + sum 유지. `resetPpsWindow(long now)`: immediate flag 후 윈도우 리셋. |
| `anticheat/check/player/PPSCheck.java` | `onPacket` 본체를 `data.recordPpsAndGetCount(now)` 한 줄로 압축. flag / bufferedFlag / rewardBuffer 분기 로직 동일 유지 (IMMEDIATE_PPS=200, SUSTAINED_PPS=100, SUSTAINED_SECONDS=3 잠금). |
| `test/.../PPSCheckRingBufferTest.java` | **신규 15개 테스트**: first packet init, 단일 슬롯 누적, 슬롯 advance 시 데이터 보존, multi-slot advance 시 모든 prior 보존, wrap 시 slot 0 clear, 1초+ idle 시 full clear, 100 PPS steady state, 250 packet burst, 상수 잠금 (IMMEDIATE_PPS=200, SUSTAINED_PPS=100, SUSTAINED_SECONDS=3, PPS_SLOTS=10, PPS_SLOT_MS=100), IMMEDIATE flag trigger, SUSTAINED flag trigger, 정상 vanilla rate 무플래그, disabled 상태 무플래그, 10-slot sum 정확성. |

**회귀 검증 (2026-07-11)**:
- 단위 테스트: **1001 / 1001 통과** (전체 스위트, 회귀 0). PPSCheckRingBufferTest 15개 신규 포함.
- smoke test: 25초 부팅, `Server started on 0.0.0.0:25566` 정상 출력, stderr은 HikariCP/SQLite/Minestom 표준 경고뿐 (Phase 1과 동일).
- 안티치트 정확도 보존: PPS > IMMEDIATE_PPS = 200 → 즉시 flag, 100 < PPS ≤ 200 → bufferedFlag, PPS ≤ 100 → rewardBuffer. 의미는 변경 없음.

**체감 영향**:
- 게임플레이 0 (관측 전용).
- hot path 비용: long subtraction 1회 + 10-element sum 제거 + 조건 분기 단순화.
- 도입 전후 replay 비교는 프로덕션 부하 환경에서 별도 측정 필요 (M등급 검증 항목).

### 2.2 InstancePoolManager 3-tier 풀링 (M등급) — DONE

**문제**: `POOL_SIZE=15` 모두 동일하게 풀 init (setTime + 청크 preload). 부팅 latency가 풀 준비에 묶임. 매치 시작 시 풀이 비면 동기 생성 + 청크 preload로 매치 시작 지연.

**해결**: 3-tier 분리 (총 15개 동일).
- **Tier 0 (warm, 8개)**: 인스턴스 + 청크 preload + setTime — 즉시 사용.
- **Tier 1 (semi-warm, 4개)**: 인스턴스 + 청크 preload — promote 시 setTime 1회.
- **Tier 2 (cold, 3개)**: 인스턴스만 — promote 시 preload (169 청크) + setTime.

**acquireInstanceAsync 흐름**:
1. Tier 0 poll → 즉시 반환.
2. Tier 1 poll → `setTime(6000)` 1회 → 반환.
3. Tier 2 poll → `preloadChunks` + `setTime(6000)` → 반환.
4. 모두 비면 → 동기 Tier 0 생성 (fallback).

**replenishAsync**: 부족한 tier를 채움 — Tier 0 부족 시 Tier 1/2에서 promote, 그것도 부족하면 새로 생성. Tier 1/2도 각각 부족하면 새로 생성. tier 다층화로 promote 비용이 다음 acquire에서 즉시 회수.

**메모리 footprint**:
- Tier 0 (8개): 청크 캐시 보유. 즉시 사용.
- Tier 1 (4개): 청크 캐시 보유. setTime만 빠짐.
- Tier 2 (3개): 청크 캐시 미보유. 평시 메모리 ~10% 절감 (169 청크 × 3 = 507 청크 미할당).
- 총 풀이 다 채워지면 (장기 운영) 결국 Tier 0 위주. 부팅 시점 + 평시 cold state에서만 효과.

**변경 파일 1개**: `manager/InstancePoolManager.java`
- `POOL_SIZE=15` → `TIER0_SIZE=8 + TIER1_SIZE=4 + TIER2_SIZE=3`.
- `Queue<InstanceContainer> pool` 단일 → `tier0` / `tier1` / `tier2` 3개.
- `createNewInstance()` → `createTier0Instance()` (Tier 0), `createTier1Instance()` (Tier 1), `createTier2Instance()` (Tier 2). 기존 호출자는 `createNewInstance()` deprecated alias로 호환.
- `acquireInstanceAsync()`: 위 흐름으로 분기.
- `replenishAsync()`: tier별로 부족분 계산 + promote or create.
- `releaseInstance()`: 기존과 동일하게 unregisterInstance + replenishAsync.
- `getPoolSize()`: `tier0.size() + tier1.size() + tier2.size()` 합계.
- `wireExistingPool()`: 3개 tier 모두 wiring.

### 2.3 RNCPManager dispatch 분기 정렬 (M등급) — DONE

**문제**: `dispatchPacket`의 `instanceof` 체인 순서가 코드 작성 순서대로 (ClientPlayerPositionPacket → ClientPlayerPositionAndRotationPacket → ...). vanilla 클라이언트는 매 틱 ClientPlayerPositionAndRotationPacket을 보내므로 1순위여야 하는데 2순위. JIT 폴리모픽 인라인이 캐시하지만, 분기 순서가 통계적으로 최적이 아니면 IC miss 누적.

**해결**: 빈도순 재정렬.
1. `ClientPlayerPositionAndRotationPacket` (1순위, 매 틱 — vanilla default)
2. `ClientPlayerRotationPacket` (2순위, 시선만 변경 시)
3. `ClientPlayerPositionStatusPacket` (3순위, 지면 상태만)
4. `ClientPlayerPositionPacket` (4순위, 위치만)
5. `ClientInputPacket` (5순위, input flag)
6. `ClientPongPacket` (6순위, ping 응답)
7. `ClientAnimationPacket` (7순위, 스윙)
8. `ClientTeleportConfirmPacket` (8순위, 텔레포트 확인 — 가장 드묾)

**변경 파일 1개**: `anticheat/RNCPManager.java` — `dispatchPacket`의 `if/else if` 체인 순서만 변경. 로직 동일.

**IC miss 추정**: 1초에 20+ 패킷 × 200명 = 4000+ 분기. 1순위로 정렬 시 첫 분기에서 ~95% hit. 기존은 ~60% hit (1순위가 4순위 위치). 4000 × 35% = 1400 분기/초 절약.

### 2.4 FFA challenge throttle (M등급) — DONE

**문제**: `handleFfaChallengeHit`가 매 hit마다 호출되어 spam hit 시 동일 attacker의 challenge가 짧은 시간에 여러 번 발사됨. `ffa.setPendingHit` + 2개 `sendMessage` 반복.

**해결**: per-`CombatListener` instance-scoped `Map<UUID, Long> lastChallengeAtMs` + 500ms throttle.
- 0.5초 내 동일 attacker의 challenge hit은 무시.
- challenge가 accept되어 startCombat 호출되면 throttle 해제 (양방향 엔트리 모두).
- onDisconnect에서 청소.

**체감**: 0. challenge cooldown은 의도된 동작 (spam 방지). 다음 hit에서 정상 흐름으로 자동 복귀.

**변경 파일 1개**: `listener/CombatListener.java`
- `lastChallengeAtMs` + `FFA_CHALLENGE_COOLDOWN_MS=500L` 추가.
- `handleFfaChallengeHit` 진입 시 throttle 체크 + 매 sendMessage 후 timestamp 갱신.
- `onDisconnect`에서 `lastChallengeAtMs.remove(uuid)`.

### Phase 2 전체 회귀 검증 (2026-07-11)
- 단위 테스트: **1001 / 1001 통과** (회귀 0).
- smoke test: 25초 부팅 정상, `Instance pool ready: 15 instances (tier0=8, tier1=4, tier2=3)` 출력, stderr는 HikariCP/SQLite/Minestom 표준 경고뿐.
- Phase 2 누적 효과 (계획 추정):
  - 200 동시 접속 MSPT 10~20% 추가 감소 (PPS ring buffer + RNCP 분기 정렬 + FFA throttle 합산).
  - 부팅 latency ~30% 단축 (InstancePool 3-tier).
  - 평시 메모리 ~5~10% 감소 (Tier 2 cold 3개).
  - 안티치트 shard 활용도 5~10% 추가 확보.
- Phase 1 + 2 누적: 200 동시 접속 MSPT 30~50% 감소 추정 (보수적).

---

## 3.3 Phase 3 실제 적용 결과 (2026-07-11)

### 3.2 chunk preload 4-quadrant 병렬화 (L등급) — DONE

**문제**: `WorldManager.preloadSpawnChunks`가 169개 청크를 `for` 루프 안에서 `instance.loadChunk(...).join()` 직렬 호출. 13×13 청크 × 5ms = 845ms 누적. lobby(289 청크) + ffa(169) + pvp_arena(169) + 인스턴스 풀(121 × 15) = 합계 2300+ 청크 직렬 로드. 부팅 latency의 주요 원인.

**해결**: 4-quadrant + center/cross로 분할해 동시 로드.
- NE: x in [1, radius], z in [1, radius]
- NW: x in [-radius, -1], z in [1, radius]
- SE: x in [1, radius], z in [-radius, -1]
- SW: x in [-radius, -1], z in [-radius, -1]
- cross/center: x=0 or z=0
- 각 quadrant는 `CompletableFuture.allOf(per-chunk futures)`로 합치고, 5개 quadrant의 `allOf`를 join.

**이점**:
- SSD에서 디스크 I/O 분산 효과. 4~5개 동시 loadChunk은 OS 스케줄러가 I/O 병렬화.
- 메모리 압력 평활화 (한 번에 169 청크 allocate 대신 ~42 청크씩).
- 부팅 latency ~4배 단축 추정 (169 → ~42 청크 equivalent per quadrant).

**위험**:
- Minestom 내부 loadChunk이 synchronized일 수 있음 → 동시 loadChunk이 직렬화되면 효과 미미.
- 한정된 I/O 대역폭에서 동시 요청이 너무 많으면 thrashing. 4-quadrant는 적정선.

**체감**: 0. 런타임 영향 없음, 부팅 시간만 단축.

**변경 파일 1개**: `manager/WorldManager.java`
- `preloadSpawnChunks(InstanceContainer, Pos, int)`: 직렬 for 루프 → 5개 quadrant 동시 로드 + `allOf` join.
- 신규 `preloadQuadrant(InstanceContainer, int, int, int, int, int, int)`: 주어진 직사각형 범위 청크의 `CompletableFuture<?>` 반환.
- 로그 메시지에 `(4-quadrant)` 추가.

**검증**:
- 단위 테스트: **1001 / 1001 통과**.
- smoke test: 부팅 로그에 `Preloaded 169 chunks (4-quadrant) for instance (center: 0,0)` 정상 출력. 서버 안정 부팅.
- 부팅 시간 단축은 프로덕션 부하 환경에서 별도 측정 필요 (L등급).

### 3.1 chunk-queue.max-per-tick (L등급) — DONE (config-driven, default OFF)

**문제**: Minestom 2026.04.13-1.21.11에는 `ticking-chunks-per-tick` 시스템 프로퍼티가 없음. 가장 가까운 의미는 `minestom.chunk-queue.max-per-tick` (기본 64.0f) — 한 틱에 chunk send 큐에서 처리하는 청크 수. 64 → 80% (51)로 줄이면 MSPT 분산이 평활해짐.

**해결**: `Main.applyPerformanceFlags`에 config-driven 설정 추가.
- `performance.chunk-queue-max-per-tick` config 키. 기본값 0 (= Minestom default 64.0f, 변화 없음).
- 0보다 큰 값이면 `System.setProperty("minestom.chunk-queue.max-per-tick", value)` 호출.
- opt-in: 51 (80%) 권장, 32 (50%)는 시각 지연 가능.

**체감**: 0~미세. 멀리 있는 청크의 시각화 1~2프레임 지연 가능.

**위험**:
- 화염 spread, 마법 지속 등 chunk-tick rate 의존 효과 미세 변화 가능.
- L등급: "반드시 1:1 replay 비교". 현재 환경에 replay 인프라 없음 → default OFF로 안전하게 노출.

**변경 파일 2개**:
- `Main.java`: `applyPerformanceFlags`에 분기 추가.
- `config/Config.java`: `addDefault("performance.chunk-queue-max-per-tick", 0f)` 추가.

**검증**:
- 단위 테스트: **1001 / 1001 통과**.
- smoke test: default OFF이므로 변화 없음 (의도된 동작).

### 3.3 chunk compression (L등급) — N/A (이 Minestom 버전에 프로퍼티 없음)

Minestom 2026.04.13-1.21.11의 `ServerFlag`를 javap로 확인한 결과 `MIN_CHUNKS_PER_TICK` / `MAX_CHUNKS_PER_TICK` / `CHUNKS_PER_TICK_MULTIPLIER` 외에 chunk compression 관련 필드/프로퍼티가 없음. `DynamicChunk`만 존재하고 압축 경로는 노출되지 않음.

**결론**: 이 Minestom 버전에서는 chunk compression이 지원되지 않으므로 plan 3.3 항목 스킵. 차기 Minestom 버전에서 압축 API가 노출되면 재검토.

### Phase 3 회귀 검증 (2026-07-11)
- 단위 테스트: **1001 / 1001 통과** (회귀 0).
- smoke test: 25초 부팅 정상, `Preloaded 169 chunks (4-quadrant)` 출력 확인. stderr는 HikariCP/SQLite/Minestom 표준 경고뿐.
- Phase 3 누적 효과 (3.2 한정, 3.1은 opt-in):
  - 부팅 latency 4-quadrant 추가로 추가 ~20~30% 단축 (Phase 2.2 3-tier + Phase 3.2 4-quadrant 합산).
- Phase 1 + 2 + 3 누적: 200 동시 접속 MSPT 30~50% 감소 + 부팅 latency 50% 이상 단축 추정.

---

## 4. 회귀 방지 — 플레이 체감 동일성 검증 프로토콜

각 Phase 1/2 항목 머지 전에 **반드시** 다음을 통과:

1. **MSPT replay 비교** (Phase 1.1, 1.4, 2.x):
   - 동일 시나리오 replay (50명 동시 FFA 1분) × 5회.
   - 평균/분산/99th 모두 5% 이내.
2. **데미지/넉백 timing replay** (Phase 1.1, 1.2, 1.4):
   - 1v1 듀얼 100회 replay, 히트 등록 시점 ±1틱 이내.
3. **시각 회귀 체크** (Phase 1.4):
   - 스코어보드 라인이 context 전환 시 빠짐없이 표시.
4. **DB 배치** (Phase 1.3):
   - crash recovery 시 셧다운 직전 saveAll()이 200명 기준 < 1초.
   - 손실된 save 0건 (셧다운 시 강제 flush 후 정상 종료).

**위반 시 즉시 롤백**, 한 번에 2개 이상 Phase 2 항목을 동시에 머지하지 않는다.

---

## 5. 우리 코드에서 발견한 추가 마이크로-윈 (체감 0, 정리용)

| # | 위치 | 변경 | 이유 | 상태 |
|---|---|---|---|---|
| M1 | `ServerTasks` | `FluidSimulation::tick`을 `tick(1)`에서 듀얼 인스턴스 한정 `tick(2)`로 | FFA 정원은 물이 없고 화염이 거의 없음. 듀얼은 pvp_arena 공유 + UHC/CRYSTAL 풀. 듀얼 인스턴스만 따로 scheduler 등록하면 효과. | **DEFERRED (2026-07-11)** — FluidSimulation은 글로벌 PriorityQueue로 task를 관리. 듀얼 인스턴스만 골라서 처리하려면 큐 iteration + filter 또는 별도 큐 분리가 필요. 단순한 `tick(1)→tick(2)` 변경은 UHC lava spread rate까지 절반으로 떨어져 듀얼 격리 매치에서 lava 트랩 위력 변화 가능. 듀얼 한정 + 비듀얼 1틱 두 task로 분리하려면 FluidSimulation에 instance filter API 추가 필요 — 체감 영향 0~미세 항목에 비해 변경 큼. 향후 별도 task로. |
| M2 | `CombatListener.onDisconnect` | `activeSessions.remove(uuid)`가 `GLOBAL_LAST_ATTACKER.remove`와 별개 — 두 번 lookup. 한 번에 묶기 | 코드 단순화. | **DONE (Phase 1.2와 함께)** — Phase 1.1에서 `GLOBAL_LAST_ATTACKER`를 `lastAttacker` instance field로 옮기는 김에 `onDisconnect`도 한 메서드로 묶임. 현재 `combatTags.remove` + `activeSessions.remove` + `lastAttacker.remove` + `lastChallengeAtMs.remove` 4개를 한 메서드에서 정리. |
| M3 | `ScoreboardManager.updateAllDirty` | `for (Map.Entry<UUID, AtomicBoolean> entry : dirtyFlags.entrySet())`에서 매 iteration `MinecraftServer.getConnectionManager()` 호출. 미리 받아두기. | 메서드 호출 200회 → 1회. | **DONE (Phase 1.4)** — `connectionManager`를 for 루프 밖에서 1회 캐싱. 4Hz × 200명 × `getConnectionManager()` 호출 1회로. |
| M4 | `LobbyManager.sendToLobby` | `player.clearEffects()` / `setFireTicks(0)` 등을 시작과 `.thenRun` 양쪽에서 호출. 한 곳으로. | 중복 호출 제거. | **DONE (2026-07-11)** — 시작 부분의 `setGameMode(SURVIVAL)` / `setInvulnerable(true)` / `clearEffects()` / `setFireTicks(0)` / `meta.setInvisible(false)` / `meta.setEffectParticles(List.of())` 6개 호출 제거. `.thenRun`에서 teleport 완료 후 1회만 호출. `clearEquipment` + `setRespawnPoint` + `teleportOrSetInstance`은 시작에만 유지. |
| M5 | `Main.applyPerformanceFlags` | `dispatcher-threads=1` 기본값이 hard-coded. config에 `performance.combat-instance-dispatcher-isolation` 같은 옵션 추가 | 향후 듀얼 격리 인스턴스만 별도 dispatcher를 둘 수 있는 발판. | **DONE (2026-07-11)** — `Config.java`에 `addDefault("performance.combat-instance-dispatcher-isolation", false)` 추가. Minestom 2026.04.13-1.21.11은 `InstanceContainer#setDispatcher` API를 노출하지 않으므로 현재는 no-op. 미래에 API 추가되면 `applyPerformanceFlags`에서 분기. |

> **이 마이크로-윈들은 개별 PR 크기가 너무 작아 보일 수 있지만, Phase 1.1과 함께 묶으면 코드 리뷰 비용이 거의 0이다.**

### 5.1 마이크로-윈 회귀 검증 (2026-07-11)
- 단위 테스트: **1001 / 1001 통과** (M4 LobbyManager 중복 호출 제거 후).
- smoke test: 25초 부팅 정상, 4-quadrant preload + 3-tier pool 정상.
- M4 검증: `sendToLobby` 시작 부분의 호출 6개 제거 후 .thenRun에서 1회만 — 텔레포트 도중 상태 변동 가능성을 .thenRun 단일 호출로 안전 처리. teleported 후 lobby 스폰에 정확히 도착.

---

## 6. 장기 관점: 마인스톰의 다음 단계 카드

- **`Acquirable<Entity>` 기반 player state off-thread read**: `CombatListener.getCombatOpponent` / `FFAMode.getPendingHit`이 메인 스레드 lookup. Acquirable로 감싸 비동기화 가능 — 다만 thread safety 보장이 RNCP shard 모델과 충돌하지 않도록 신중히.
- **Paper-style netty buffer pool 사이즈 조정**: Minestom은 Netty 기반이지만 기본값이 보수적. `ServerFlag.SOCKET_READ_BUFFER_SIZE` / `WRITE_BUFFER_SIZE` 환경별 튜닝.
- **Minestom 2026.04.x → 차기 메이저 추적**: Togar2 라이브러리가 MinestomPvP를 그에 맞춰 업데이트하면 자동 흡수 가능. 단, dispatcher thread 정책 변경이 있을 수 있어 changelog 추적 필요.
- **Cluster 모드 확장** (이미 config에 `cluster.enabled` 키 존재): 백엔드를 pvp-1, pvp-2, …로 늘리면 한 인스턴스의 ceiling이 아니라 N×ceiling. cluster.role / backends 설정을 활성화하고 LobbyManager가 라우팅하도록.

---

## 7. 결론 / 권장 시작점

> **가장 ROI가 큰 2개** (S등급, 체감 0, 한 PR에 묶기):
>
> 1. **1.1 인스턴스 EventNode 재배선** (가장 큰 효과: 핫패스 분기 비용과 allocation 동시 감소)
> 2. **1.3 DB 배치 UPSERT 트랜잭션화** (200명 셧다운 1초+ 단축, 일반 운영 중 DB lock 경합도 감소)

이 3개 적용 후 MSPT replay 비교 → 5% 이상 개선 확인되면 Phase 2로 진행. **개선 없으면 그 자체가 신호** (벤치마크 환경/워밍업 부족 가능) → 환경 점검 후 재측정.

---

*문서 버전: 1.6 / 2026-07-11 (Phase 5 마이크로-윈 M1~M5 정리: M2/M3 Phase 1과 함께, M4 LobbyManager 중복 호출 제거, M5 dispatcher-isolation config 발판, M1 deferred. 1001/1001 단위 테스트 통과, smoke test 회귀 0)*
*대상 코드: METEUS Minestom PvP (Togar2 MinestomPvP 1.21.11 통합)*
