# Vanilla 1.21.11 Open Final Completion Sweep

작성일: 2026-07-01

## 기준 소스

이번 스윕은 기존 보고서의 결론을 재사용하지 않고, 1-5페이즈에서 새로 받은 공식/준공식 기준만 다시 대조했다.

- Mojang Piston Meta version manifest: https://piston-meta.mojang.com/mc/game/version_manifest_v2.json
- Mojang 1.21.11 version JSON: https://piston-meta.mojang.com/v1/packages/e80b2fd4510abc6373058c3d96860009079e68c8/1.21.11.json
- 로컬 공식 아티팩트: `.scratch/vanilla-1.21.11-open-final-phase1/`
- Fabric Yarn Maven index: https://maven.fabricmc.net/net/fabricmc/yarn/
- Fabric Yarn `LivingEntity` 1.21.11 Javadoc: https://maven.fabricmc.net/docs/yarn-1.21.11%2Bbuild.4/net/minecraft/entity/LivingEntity.html
- Fabric Yarn `PotionItem` 1.21.11 Javadoc: https://maven.fabricmc.net/docs/yarn-1.21.11%2Bbuild.3/net/minecraft/item/PotionItem.html

확인한 SHA1:

- `server.jar`: `64bb6d763bed0a9f1d632ec347938594144943ed`
- `server_mappings.txt`: `5621e9253f05fd57872bbe7f8ddf5f9a7d525955`
- `client.jar`: `ba2df812c2d12e0219c489c4cd9a5e1f0760f5bd`
- `client_mappings.txt`: `031a68bebf55d824f66d6573d8c752f0e1bf232a`
- `yarn-1.21.11+build.6-v2.jar`: `623a9304295dc0128e0543b558bb46c01ac81959`

추가로 직접 대조한 매핑/바이트코드:

- `net.minecraft.world.entity.projectile.AbstractThrownPotion -> dey`
- `AbstractThrownPotion.onHitBlock`, `onHit`, `onHitAsWater`, `dowseFire`
- `net.minecraft.world.entity.animal.axolotl.Axolotl -> ctr`
- `Axolotl.REHYDRATE_AIR_SUPPLY -> 1800`
- `Axolotl.rehydrate() -> getAirSupply() + 1800`, `Math.min(..., getMaxAirSupply())`
- `Axolotl.getMaxAirSupply() -> 6000`

## 실제 미완성으로 확인되어 마감한 항목

### 1. 익사 시스템 등록 누락

`DrowningListener`는 1.21.11 기준 계산/테스트가 있었지만, 전역 lifecycle에 등록되지 않아 실제 서버 tick에서 동작하지 않을 수 있었다.

변경:

- `LifecycleListeners.registerGlobal`에 `DrowningListener.register(globalEventHandler)` 추가

영향:

- 물속 눈 잠김, 물 호흡/도관/nautilus 효과, 버블 컬럼, 수중 탈것 dismount 처리가 실제 런타임에 적용된다.
- 허기/낙뎀/맵 보호 같은 보호 정책은 변경하지 않았다.

### 2. 유체 피해가 플레이어에게만 적용되던 문제

기존 `FluidDamageListener`는 `PlayerTickEvent`만 처리해 좀비/동물/몹 같은 living entity가 lava/fire/magma 피해를 받지 못할 수 있었다. 바닐라의 피해 처리는 `LivingEntity` 전반에 적용되므로 `EntityTickEvent`를 추가했다.

변경:

- non-player `LivingEntity`는 `EntityTickEvent`에서 처리
- 플레이어는 기존처럼 `PlayerTickEvent`에서 처리
- 공통 처리 함수를 `LivingEntity` 기준으로 통합

영향:

- lava, fire, soul fire, magma, burning 피해가 플레이어 외 생명체에도 동일한 tick 규칙으로 적용된다.
- spectator/player 정책은 기존 listener 경계 안에서 유지된다.

### 3. 물 투척 물약의 블록 소화 누락

공식 `AbstractThrownPotion.onHitAsWater`는 water potion 충돌 시 엔티티 효과뿐 아니라 fire, soul fire, lit campfire, lit candle을 끈다. 기존 구현은 엔티티 물 효과 중심이라 블록 쪽 체감이 빠질 수 있었다.

변경:

- water potion 충돌 시 fire/soul fire는 air로 변경
- lit campfire/lit candle은 `lit=false`로 변경
- 공식처럼 충돌 face 주변 수평 4방향과 hit block을 확인
- Minestom 충돌 벡터가 다축으로 들어오는 경우에도 바닐라 block hit face처럼 단일 주축 face로 정규화

정책 제한:

- 이 변경은 `can_build=true` 인스턴스에서만 블록을 바꾼다.
- `can_build=false/null` 보호맵에서 물약이 불/캠프파이어/양초를 끄게 하는 것은 맵 보호 정책을 깨는 변경이므로 진행하지 않았다.

### 4. 물 투척 물약의 Axolotl rehydrate 누락

공식 `Axolotl.rehydrate()`는 물 효과를 받은 axolotl의 air supply를 `+1800` 하고 최대 `6000`으로 제한한다. Minestom 자체에는 해당 API가 없어 1-5페이즈 중 런타임 gap으로 남아 있었지만, 우리 `DrowningListener`가 이미 `air_supply` 태그를 추적하므로 정책 충돌 없이 구현할 수 있었다.

변경:

- `DrowningListener.rehydrateAxolotl(LivingEntity)` 추가
- water potion 범위 안의 axolotl에 대해 `air_supply = min(current + 1800, 6000)` 적용
- axolotl이 아닌 엔티티에는 적용하지 않음

영향:

- water splash potion의 axolotl 재수화 체감이 1.21.11 공식 수치와 맞는다.

### 5. 폭발 후보 엔티티 스캔 최적화

`io.github.togar2` 기본 폭발 공급자에는 폭발마다 `instance.getEntities()` 전체를 훑은 뒤 AABB 교차를 확인하는 경로가 남아 있었다. 실제 서버용 `Vanilla121ExplosionSupplier`와 공통으로 쓸 수 있는 후보 수집 helper를 만들고, 바닐라 폭발 AABB를 완전히 덮는 주변 쿼리 후 동일한 AABB 교차 필터를 적용하도록 정리했다.

변경:

- `VanillaExplosionSupplier.collectExplosionEntityCandidates(...)` 추가
- `VanillaExplosionSupplier.createExplosionEntityCandidateBox(...)` 추가
- `Vanilla121ExplosionSupplier`가 같은 후보 수집 기준을 재사용
- 후보 쿼리 반경이 바닐라 검색 box corner를 덮는지 테스트 추가

영향:

- 폭발 피해/넉백/이벤트 후보 의미는 유지하면서, 큰 인스턴스에서 폭발마다 전체 엔티티 컬렉션을 할당/순회하는 비용을 줄였다.

### 6. 운영 로그 보안/성능 하드닝

운영 중 예외가 발생할 때 `printStackTrace()`가 그대로 콘솔에 출력되는 경로를 제거했다. 전체 stack trace는 내부 경로, SQL 상태, 스레드 상태를 과하게 노출하고 로그 I/O와 메모리 압력을 키울 수 있으므로, 기본적으로 짧은 예외 요약만 남기도록 바꿨다.

변경:

- `SafeLog.warn(...)` 추가
- `printStackTrace()` 호출 제거
- 사망 로그를 `logging.death=false` 기본값으로 게이트
- `logging.chat=false`, `logging.unknown-commands=false`와 같은 기존 운영 로그 정책과 일관화

영향:

- 플레이 체감은 바꾸지 않고, 콘솔/로그를 통한 정보 노출과 반복 I/O를 줄였다.

## 정책상 일부러 남긴 항목

아래는 “바닐라 1:1”만 보면 더 열어야 하지만, 사용자가 미리 말한 보호/운영 통제와 충돌할 수 있어 임의로 바꾸지 않았다.

- `can_build=false/null` 맵에서 폭발 블록 파괴를 바닐라처럼 허용할지 여부
- `can_build=false/null` 맵에서 물 bucket, lava bucket, water potion block dowse를 바닐라처럼 허용할지 여부
- `CombatTargetFilter`가 duel/party/FFA 격리를 위해 splash, explosion, projectile 피해 대상을 제한하는 동작을 바닐라처럼 전부 해제할지 여부
- 허기 통제, 낙뎀 통제, void/border/respawn 보호처럼 서버 운영 안전장치로 보이는 정책을 바닐라로 되돌릴지 여부

이 항목들은 코드가 부족해서 못 한 것이 아니라, 보호 의도를 깨는지 확인이 필요한 항목이다.

## 검증

통과:

- `mvn -q "-Dtest=org.qoneq.minestom.listener.DrowningListenerAlignmentTest,org.qoneq.minestom.listener.FluidDamageListenerAlignmentTest,io.github.togar2.pvp.entity.projectile.ThrownPotionAlignmentTest,io.github.togar2.pvp.entity.projectile.ThrownPotionBlockDowseAlignmentTest" test`
- `mvn -q "-Dtest=io.github.togar2.pvp.feature.explosion.VanillaExplosionSupplierAlignmentTest,io.github.togar2.pvp.feature.explosion.VanillaExplosionSupplierBlockDestructionTest,org.qoneq.minestom.config.ConfigSanitizationTest,org.qoneq.minestom.security.SecurityManagerTest,org.qoneq.minestom.listener.DrowningListenerAlignmentTest,org.qoneq.minestom.listener.FluidDamageListenerAlignmentTest,io.github.togar2.pvp.entity.projectile.ThrownPotionAlignmentTest,io.github.togar2.pvp.entity.projectile.ThrownPotionBlockDowseAlignmentTest" test`

추가/보강된 테스트:

- `DrowningListenerAlignmentTest.axolotlRehydrateAddsOfficialAirSupplyAndCapsAtMax`
- `DrowningListenerAlignmentTest.axolotlRehydrateUpdatesTrackedAirSupplyOnlyForAxolotls`
- `FluidDamageListenerAlignmentTest.nonPlayerLivingEntitiesAlsoReceiveLavaDamageLikeVanilla`
- `VanillaExplosionSupplierAlignmentTest.explosionCandidateQueryRadiusCoversVanillaSearchBoxCorners`
- `ThrownPotionBlockDowseAlignmentTest.waterPotionBlockDowseIsRestrictedToCanBuildInstances`
- `ThrownPotionBlockDowseAlignmentTest.waterPotionBlockDowseUsesSingleCollisionFaceLikeVanilla`
- `ThrownPotionBlockDowseAlignmentTest.waterPotionDowseRemovesFireBlocksLikeVanilla`
- `ThrownPotionBlockDowseAlignmentTest.waterPotionDowseUnlightsCampfiresAndCandlesLikeVanilla`
- `ThrownPotionBlockDowseAlignmentTest.waterPotionDowseLeavesOtherLitBlocksUntouched`

마지막 전체 테스트 통과:

- `mvn -q test`

테스트 중 Mockito dynamic agent와 Minestom `sun.misc.Unsafe` 관련 JDK 경고가 출력되었지만 실패는 없었다.
