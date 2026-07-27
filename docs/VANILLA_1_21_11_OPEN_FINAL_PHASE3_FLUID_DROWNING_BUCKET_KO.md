# Vanilla 1.21.11 Open Final Phase 3 - Fluid / Drowning / Bucket

작성일: 2026-07-01

## 기준 자료

이번 Phase 3는 기존 프로젝트 보고서를 참고하지 않고 새로 확인했다.

- Mojang official 1.21.11 version JSON: https://piston-meta.mojang.com/v1/packages/e80b2fd4510abc6373058c3d96860009079e68c8/1.21.11.json
- Mojang official 1.21.11 server/client jar + official mappings
  - `server.jar` SHA1: `64bb6d763bed0a9f1d632ec347938594144943ed`
  - `server_mappings.txt` SHA1: `5621e9253f05fd57872bbe7f8ddf5f9a7d525955`
  - `client.jar` SHA1: `ba2df812c2d12e0219c489c4cd9a5e1f0760f5bd`
  - `client_mappings.txt` SHA1: `031a68bebf55d824f66d6573d8c752f0e1bf232a`
- Fabric Yarn `1.21.11+build.6`
  - Maven index: https://maven.fabricmc.net/net/fabricmc/yarn/
  - local artifact SHA1: `623a9304295dc0128e0543b558bb46c01ac81959`
- Decompiled official classes checked:
  - `Entity`, `LivingEntity`, `ExperienceOrb`, `ItemEntity`, `PrimedTnt`
  - `BaseFireBlock`, `BubbleColumnBlock`, `LiquidBlock`, `MagmaBlock`
  - `FlowingFluid`, `WaterFluid`, `LavaFluid`, `FluidState`
  - `BucketItem` mapping identified as `net.minecraft.world.item.BucketItem -> dkh`
- Official tags extracted from server data:
  - `entity_type/can_breathe_under_water.json`
  - `entity_type/dismounts_underwater.json`
  - `entity_type/undead.json`, `skeletons.json`, `zombies.json`
  - `block/doors.json`, `block/signs.json`

## 확인 결과

| 영역 | 1.21.11 기준 | 현재 상태 |
| --- | --- | --- |
| 물/용암 흐름 | 물 5t, 용암 overworld 30t, nether 10t, 물 drop-off 1, 용암 drop-off 2/1 | `FluidSimulation` 일치 확인 |
| 유체 벡터 | `FlowingFluid.getFlow`: 수평 샘플링, falling 유체 y `-6.0`, 정규화 | `FluidFlowVectorCalculator` 일치 확인 |
| 물-용암 상호작용 | source lava + water -> obsidian, flowing lava -> cobblestone, falling lava on water -> stone, basalt 조건 포함 | 구현 및 테스트 일치 확인 |
| bubble column | source water only, soul sand up, magma down, inside/above cap 분리 | `BubbleColumnHandler` / `FluidPhysicsListener` 일치 확인 |
| item/orb fluid motion | Item water `0.99`, lava `0.95`; XP orb underwater rise cap/step, lava random bounce | 구현 및 테스트 일치 확인 |
| drowning math | max air 300, underwater -1 with respiration random gate, land +4, `<= -20` at 2 damage | `DrowningListener` math 일치 확인 |
| underwater tags | 1.21.11 `can_breathe_under_water`, `dismounts_underwater` 전체 expansion | 테스트로 전체 expansion 고정 |
| bucket clicked face | vanilla/minestom block-click packet carries clicked face; placement is not always top | Phase 3에서 수정 |

## 변경 사항

### 1. Bucket block-click path vanilla sync

`GeneralProtectionListener`에 `PlayerUseItemOnBlockEvent` 기반 버킷 경로를 추가했다.

- 물/용암 버킷은 클릭한 블록이 유체로 교체 가능하면 그 위치에 배치한다.
- 교체 불가능한 블록이면 `clickedPos.relative(clickedFace)`에 배치한다.
- 그래서 옆면 클릭은 옆에, 아랫면 클릭은 아래에, 윗면 클릭은 위에 놓인다.
- 기존 `can_build`/보호구역 정책은 유지했다.
- 정상 블록 클릭은 Minestom `PlayerUseItemOnBlockEvent`, 비정상적인 use-item-only packet은 fallback 경로로 분리했다.

추가로 버킷 사용 후 아이템 전환도 최소 범위에서 바닐라화했다.

- source water/lava pickup: empty bucket -> filled bucket
- water/lava placement: filled bucket -> empty bucket
- stack이 2개 이상인 비정상/커스텀 스택은 결과 버킷을 인벤토리에 넣을 수 있을 때만 처리한다.

### 2. Fluid velocity packet/RAM churn optimization

`FluidPhysicsListener.shouldUpdateVelocity`가 같은 값의 새 `Vec` 객체를 받을 때도 velocity update를 스킵하게 했다.

- 기존: 같은 객체만 스킵
- 변경: 같은 객체 또는 `equals` 값이 같은 벡터 스킵
- 플레이 물리값은 그대로이고, 불필요한 velocity set/packet churn만 줄인다.

### 3. Drowning tag regression tests

`DrowningListenerAlignmentTest`에 1.21.11 official tag expansion 전체를 고정했다.

- `can_breathe_under_water`: undead expansion, aquatic mobs, armor stand, copper golem, nautilus 포함
- `dismounts_underwater`: camel, chicken, donkey, happy ghast, horse, llama, mule, pig, ravager, spider, strider, trader llama, zombie horse

### 4. Bucket helper tests

`GeneralProtectionListenerBucketAlignmentTest`를 추가했다.

- solid block side/top/bottom face placement
- replaceable non-solid block replacement
- existing liquid non-replacement
- `can_build` + protected block gate

## 정책 확인 필요

다음은 바닐라 기준과 차이가 있지만, 사용자가 말한 "의도적 통제"일 가능성이 있어 코드 변경하지 않았다.

1. `DrowningListener`는 구현과 테스트가 있으나 `LifecycleListeners`에 등록되어 있지 않다.
   - 질문: 수중 공기 감소/익사 피해를 실제로 켤까, 아니면 현재처럼 보호 목적으로 꺼둘까?

2. 플레이어의 일반 유체 push는 `FluidPhysicsListener`에서 건드리지 않는다.
   - 현재 구조상 플레이어 이동은 클라이언트 예측/안티치트 경로가 담당한다.
   - 질문: 플레이어 유체 push까지 서버에서 강제 적용할까, 아니면 현 구조를 유지할까?

3. `FluidDamageListener`의 lava/fire/magma damage는 플레이어 중심으로 제한되어 있다.
   - 바닐라는 living entity 전반에 적용된다.
   - 질문: 커스텀 living entity까지 바닐라 피해를 확대할까, 아니면 PvP 보호/엔티티 보호 정책으로 유지할까?

## 제거 후보

이번 Phase 3에서는 삭제하지 않았다. 사용자의 "검증 후 결정" 정책을 따른다.

- `DrowningListener`: 미등록이지만 바닐라 구현과 테스트가 이미 있어 삭제보다 정책 확인이 우선이다.
- boat/minecart bubble/fluid support: 현재 kit 핵심은 아니지만 바닐라 유체 시스템 일부이고 비용이 낮아 유지했다.
- fallback bucket path: 정상 클라이언트는 block-click path를 타지만, 비정상 packet/호환 경로로 남겼다.

## 테스트

Targeted:

```powershell
mvn -q "-Dtest=org.qoneq.minestom.listener.GeneralProtectionListenerBucketAlignmentTest,org.qoneq.minestom.listener.FluidPhysicsListenerAlignmentTest,org.qoneq.minestom.listener.DrowningListenerAlignmentTest,org.qoneq.minestom.listener.FluidDamageListenerAlignmentTest,org.qoneq.minestom.util.FluidSimulationTest,io.github.togar2.pvp.utils.FluidUtilAlignmentTest" test
```

결과: 통과. Mockito/ByteBuddy dynamic agent 경고와 Minestom `Unsafe` deprecation 경고만 출력됨.

Full:

```powershell
mvn -q test
```

결과: 통과. 일부 기존 테스트의 stdout, Mockito/ByteBuddy dynamic agent 경고, Minestom `Unsafe` deprecation 경고만 출력됨.
