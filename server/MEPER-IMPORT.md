# MEPER 엔진 흡수 기록

이 엔진(ASP 1.21.11 포크)은 같은 워크스페이스의 MEPER(Paper 1.21.11 성능 포크)의 변경을 통째로 흡수했다.
MEPER 폴더는 읽기만 했고 수정하지 않았다. MEPER에 새 변경이 생기면 아래 기준 이후의 차이만 다시 가져온다.

## 기준 (2026-11-13)

- Paper 기준 커밋: `paperRef=c5eb0790f199da6c38d0a650e1e5cd5415b28185` (MEPER와 같음, 이전 METEUS는 3f5728e)
- MEPER 내부 생성 소스(`MEPER/paper-server/src/minecraft/java`) HEAD `60b9748` + 그 작업 트리의 미반영 변경 3개
  (`weirdhub_ffa` → `meteus_ffa` 이름 변경, MEPER의 넉백 근사 계산을 바닐라 식으로 되돌림 — MEPER 패치 파일과 같은 상태)
- MEPER `paper-server/src` 작업 트리(추적 파일 43개 변경 + 새 파일 39개)
- MEPER 기능 패치 0034~0050 파일 해시(앞 16자리):

    fb028a84aea03586  0034-Meteus-and-PvP-server-performance-optimizations.patch
    e186ec33aa43dc0c  0035-Server-memory-optimization-and-main-thread-CPU-impro.patch
    96079057c0eba355  0036-Meteus-extreme-core-optimization-and-next-gen-adapti.patch
    f07c48a46ec1374b  0037-MEPER-bug-fixes-plugin-compatibility-and-meteus-focu.patch
    746610382a411824  0038-Port-Leaf-DivineMC-micro-optimizations.patch
    cb0f5c9ff0b9290b  0039-MEPER-memory-chunk-sending-and-startup-fixes.patch
    33041a0e1d0a77ef  0040-MEPER-measured-memory-and-main-thread-optimizations.patch
    94da53bccd97b4f3  0041-MEPER-idle-chunk-and-ticking-cost-reductions.patch
    f0a9b6caca121456  0042-MEPER-share-empty-neighbour-collections-across-chunk.patch
    85cfd9252072885e  0043-MEPER-combat-tracker-cap-physics-event-gating-and-of.patch
    a45e081e00372775  0044-MEPER-tick-container-parking-nearby-player-and-waypo.patch
    15662193780d8b6b  0045-MEPER-compact-block-storage-and-no-DataFixerUpper-bu.patch
    4db681d036e31e1d  0046-MEPER-block-entity-sleeping-enchantment-tick-skip-an.patch
    f81d5df7636aa567  0047-MEPER-heap-reductions-found-by-heap-dump-analysis.patch
    9472614d62fa9734  0048-MEPER-lazy-structure-templates-and-exact-tracker-pai.patch
    63263cc33de7291b  0049-MEPER-compact-identity-maps-of-frozen-small-registri.patch
    5a2f628b2a4b6bac  0050-MEPER-serialise-stronghold-and-nether-fortress-piece.patch

## 가져온 방법

1. METEUS 생성 소스의 "순정 Paper 끝" 커밋(`Fix Comparator State Issues`)과 MEPER 최종 상태의 차이(157개 파일)를
   `git apply -3`으로 METEUS 쪽(ASP + METEUS 패치 위)에 적용, 충돌 10개 파일은 수동 병합.
2. MEPER `paper-server/src` 변경을 METEUS `server/paper-server`에 `git apply -3 -p2`로 적용, 충돌 2개 수동 병합.
3. `fixupMinecraftSourcePatches rebuildMinecraftSourcePatches fixupPaperServerFilePatches rebuildPaperServerFilePatches`.

## 충돌을 이렇게 풀었다

| 파일 | 결정 |
|---|---|
| NearbyPlayers | 같은 최적화(미사용 GENERAL 맵 추적 중단) — MEPER 쪽 채택, METEUS `agcSpawnSquare`는 유지 |
| Profiler | MEPER(비활성 프로파일러를 세지 않음) 채택, METEUS의 LAST_ACTIVE 보조 코드 제거 |
| ChunkHolderManager | MEPER(만료 버킷·자동저장 수정·disposable 월드) 채택, METEUS의 재사용 버퍼는 유지 |
| ChunkMap | MEPER의 가시성 캐시 경로 채택(METEUS의 추적 루프 내 canSee 제거) |
| PlayerList.broadcast | METEUS(같은 월드·근처 플레이어만) + MEPER/Paper(소리 출처를 못 보는 사람에게 엔티티 소리 미전송) |
| ServerGamePacketListenerImpl | MEPER의 이동 이벤트 생략 빠른 경로 + METEUS 이동 규칙을 두 분기 모두에서 실행 |
| ServerChunkCache.tickChunks | METEUS 역할 판정 + MEPER 아레나 월드 생략 둘 다 |
| ServerLevel | 블록틱: 빈 월드 생략(MEPER) + 역할 판정(METEUS). 블록엔티티: MEPER 구조 + 역할 판정. 파티클 거리: 바닐라와 같은 METEUS(블록 중심 기준). 월드보더 캐시: 저장소가 바뀌면 다시 읽는 METEUS. POI: 역할 판정 + MEPER의 POI 없는 상태 생략 |
| ServerPlayer | 시간 통계: 통계를 쓰는 역할(pvp·dev)에서만 MEPER 일괄 지급 |
| LevelChunk | 높이맵: MEPER의 플래그 차이 갱신 + 역할 판정(MOTION_BLOCKING 외 3종), 아레나 리셋용 블록 기록 유지 |
| CraftPlayer | MEPER의 플레이어 가시성 빠른 경로 채택, METEUS `agcCanSee` 유지 |
| ServerBuildInfoImpl | 브랜딩은 기존(ASP) 유지 |

## 가져오지 않은 것

- MEPER의 `paper-server/build.gradle.kts` 브랜딩(MAPER), `build-data/reobf-mappings-patch.tiny`(reobf jar 전용, METEUS는 mojmap만 씀)
