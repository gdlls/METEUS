# Vanilla 1.21.11 Fresh Engine Audit (2026-06-25)

## 목적

- 기존 보고서/자료를 기준으로 삼지 않고, 바닐라 Minecraft Java Edition 1.21.11 기준으로 전투 엔진, 투사체, 유체, 보호성 통제 로직을 다시 재감사한다.
- 의도적으로 보호를 위해 잠가둔 시스템과, 바닐라와 맞춰야 하는 시스템을 분리한다.
- 이후 리팩토링은 이 문서를 최신 기준선으로 사용한다.

## 이번 감사에서 확인한 1차 기준 소스

- Mojang 공식 변경 로그: `Minecraft: Java Edition 1.21.11 - Mounts of Mayhem`
  - URL: https://feedback.minecraft.net/hc/en-us/articles/41809981427213-Minecraft-Java-Edition-1-21-11-Mounts-of-Mayhem
  - 확인일: 2026-06-25
- Mojang 공식 릴리스 인덱스: `Release Changelogs`
  - URL: https://feedback.minecraft.net/hc/en-us/sections/360001186971-Release-Changelogs
  - 확인일: 2026-06-25
- Fabric 공식 Yarn API 인덱스: `yarn 1.21.11+build.4 API`
  - URL: https://maven.fabricmc.net/docs/yarn-1.21.11%2Bbuild.4/index.html
  - 확인일: 2026-06-25
- Fabric 공식 1.21.11 안내 글
  - URL: https://fabricmc.net/2025/12/05/12111.html
  - 확인일: 2026-06-25
- Minecraft.net 공식 Mob Menagerie: `Endermite`
  - URL: https://www.minecraft.net/en-us/article/endermite
  - 확인일: 2026-06-25
- Mojang 공식 unobfuscated server jar for Java Edition 1.21.11
  - 안내 페이지: https://www.minecraft.net/en-us/article/minecraft-java-edition-1-21-11
  - 확인일: 2026-06-26
  - 사용 방식: 공식 안내에 연결된 unobfuscated server jar를 내려받아 `javap -c -p`로 `ThrownEnderpearl`, `AbstractArrow`, `ProjectileDeflection` 바이트코드를 직접 검토

## 버전 기준

- 기준 버전은 사용자가 지정한 `Minecraft Java Edition 1.21.11`이다.
- 공식 변경 로그와 Fabric 1.21.11 안내 글 기준으로, `1.21.11`은 `2025-12-09` 공개된 Java Edition 릴리스이며 `26.1` 직전의 마지막 1.21 계열 버전이다.
- 현재 프로젝트 의존성은 `net.minestom:minestom:2026.04.13-1.21.11`을 사용한다.

## 코드베이스 현황 요약

- 전투/투사체/유체 핵심은 크게 두 층으로 나뉜다.
  - 바닐라 패리티 엔진층: `src/main/java/io/github/togar2/pvp/...`
  - 서버 정책/킷/보호 리스너층: `src/main/java/org/qoneq/minestom/...`
- 핵심 진입점
  - PvP 엔진 초기화: `src/main/java/io/github/togar2/pvp/MinestomPvP.java`
  - 서버 부트스트랩: `src/main/java/org/qoneq/minestom/Main.java`
  - 글로벌 리스너 등록: `src/main/java/org/qoneq/minestom/bootstrap/LifecycleListeners.java`

## 현재 확인된 보호성 통제 로직

아래 항목은 바닐라 동기화 여부를 바로 결정하면 플레이 정책까지 바뀔 수 있으므로, 사용자 확인이 필요한 영역이다.

### 허기 잠금

- 파일
  - `src/main/java/org/qoneq/minestom/listener/FoodPolicyListener.java`
  - `src/main/java/org/qoneq/minestom/util/FoodPolicy.java`
- 현재 동작
  - `kit.hasFood()`가 아닌 킷 또는 킷이 없는 상태에서는 허기/소모/자연회복/음식 사용을 잠근다.
  - 스폰 시에도 `FoodPolicy.lock()`이 기본 적용된다.
- 의미
  - 이는 바닐라와 동일한 동작이 아니라, 서버 정책성 통제다.

### 낙하 피해 잠금

- 파일
  - `src/main/java/org/qoneq/minestom/listener/GeneralProtectionListener.java`
- 현재 동작
  - 플레이어가 전투 상태가 아니면 `DamageType.FALL` 피해를 취소한다.
- 의미
  - 사용자가 예시로 언급한 “낙뎀 통제”와 정확히 맞물리는 의도적 정책 후보이다.

### 공유 월드 빌드/버킷/맵 보호

- 파일
  - `src/main/java/org/qoneq/minestom/listener/GeneralProtectionListener.java`
- 현재 동작
  - 로비/FFA/듀얼 인스턴스에서 블록 설치/파괴를 막는다.
  - `can_build=true` 인스턴스에서만 버킷 유체 배치/회수를 허용한다.
- 의미
  - 이것도 바닐라 엔진 문제가 아니라 월드 보호 정책이다.

## 현재 확인된 엔진 계열 구현

### 유체 피해/화상/마그마/익사

- `src/main/java/org/qoneq/minestom/listener/FluidDamageListener.java`
- `src/main/java/org/qoneq/minestom/listener/DrowningListener.java`
- `src/main/java/org/qoneq/minestom/listener/FluidPhysicsListener.java`
- `src/main/java/org/qoneq/minestom/util/FluidSimulation.java`
- `src/main/java/io/github/togar2/pvp/utils/FluidUtil.java`

현재 상태:

- 용암/불/소울 파이어/마그마/화상 tick 간격 상수는 바닐라식 수치로 맞춰져 있다.
- 익사 공기 소모/복구 규칙도 바닐라식 형태로 구현되어 있다.
- 유체 확산은 별도 시뮬레이터로 구현되어 있고, Nether/Overworld 지연과 수원 생성 로직까지 반영하려는 흔적이 있다.
- 다만 플레이어 유체 물리는 별도 시스템(클라이언트/예측 엔진)로 분리되어 있어, 비플레이어 엔티티와 플레이어의 물리 일치성은 추가 검증이 필요하다.

### 전투/투사체

- 전투 게이트/세션 관리
  - `src/main/java/org/qoneq/minestom/listener/CombatListener.java`
- 바닐라 기능 구현층
  - `src/main/java/io/github/togar2/pvp/feature/...`
- 투사체 엔티티
  - `src/main/java/io/github/togar2/pvp/entity/projectile/...`

현재 상태:

- 활/쇠뇌/엔더 진주/윈드 차지/화살 계열은 이미 바닐라 1.21.11 패리티 지향 구현과 정렬 테스트를 상당수 보유한다.
- 다만 실제 서버 정책층의 전투 허용/차단, 로비 보호, FFA 챌린지 규칙이 엔진층 위에 얹혀 있어, “바닐라 엔진”과 “서버 룰”이 명확히 분리되지 않았다.

## 오늘 바로 검증한 테스트

다음 테스트를 2026-06-25에 직접 실행했고 통과했다.

- `org.qoneq.minestom.listener.FluidDamageListenerAlignmentTest`
- `org.qoneq.minestom.listener.DrowningListenerAlignmentTest`
- `org.qoneq.minestom.util.FluidSimulationTest`
- `io.github.togar2.pvp.feature.projectile.VanillaProjectileFeatureAlignmentTest`
- `io.github.togar2.pvp.feature.cooldown.VanillaCombatAlignmentTest`
- `io.github.togar2.pvp.player.CombatMovementMathTest`
- `io.github.togar2.pvp.entity.projectile.ThrownExperienceBottleAlignmentTest`
- `io.github.togar2.pvp.entity.projectile.ThrownEnderpearlAlignmentTest`

실행 명령:

```powershell
mvn -q "-Dtest=org.qoneq.minestom.listener.FluidDamageListenerAlignmentTest,org.qoneq.minestom.listener.DrowningListenerAlignmentTest,org.qoneq.minestom.util.FluidSimulationTest,io.github.togar2.pvp.feature.projectile.VanillaProjectileFeatureAlignmentTest,io.github.togar2.pvp.feature.cooldown.VanillaCombatAlignmentTest" test
```

## 즉시 다음 작업 대상

1. 보호성 통제 로직을 정책 레이어로 명확히 분리한다.
2. 플레이어 유체 물리, 투사체 충돌/히트 판정, 폭발, 상태 이상, 식량/재생의 실동작을 공식 소스 기준으로 재검증한다.
3. 킷과 무관하거나 현재 서버 정책과 무관한 잔존 구현을 제거 후보로 분류한다.
4. 정책을 유지해야 하는 항목과 바닐라 복원 대상 항목을 분기해서 구현한다.

## 2026-06-25 추가 진행 메모

- 유체/익사/예측 엔진 핫패스에서 임시 `Point/Vec` 생성을 줄이는 정수 좌표 기반 경로를 추가했다.
  - 대상 파일
    - `src/main/java/org/qoneq/minestom/listener/DrowningListener.java`
    - `src/main/java/org/qoneq/minestom/listener/FluidPhysicsListener.java`
    - `src/main/java/org/qoneq/minestom/util/FluidFlowVectorCalculator.java`
    - `src/main/java/org/qoneq/minestom/anticheat/prediction/PredictionEngine.java`
- 투사체 틱에서 한 틱 안에 반복되던 유체 상태 스캔을 줄였다.
  - 대상 파일
    - `src/main/java/io/github/togar2/pvp/entity/projectile/CustomEntityProjectile.java`
    - `src/main/java/io/github/togar2/pvp/entity/projectile/ThrownExperienceBottle.java`
    - `src/main/java/io/github/togar2/pvp/entity/projectile/WindChargeProjectile.java`
- 플레이어 레비테이션/저속 낙하 수식을 공용 수학 유틸로 합쳐, 플레이어 실제 물리와 보조 판정 코드가 다른 상수를 따로 들고 가는 위험을 줄였다.
  - 대상 파일
    - `src/main/java/io/github/togar2/pvp/player/CombatMovementMath.java`
    - `src/main/java/io/github/togar2/pvp/player/CombatPlayerImpl.java`
- 엔더 진주는 현재 피해 수치 상수는 일치하며, 실제 부가동작 중 `엔더마이트 스폰`은 공식 기사와 추가 1차 소스 재검증 후 구현 범위를 결정할 예정.
  - 공식 기사 근거
    - Minecraft.net 기사에서 Java Edition 엔더마이트가 엔더 진주 사용 시 작은 확률로 나타나며 플레이어 원래 위치에 스폰된다고 명시한다.
  - 공식 unobfuscated server jar 확인 결과
    - `ThrownEnderpearl.onHit(...)`는 `random.nextFloat() < 0.05F` 이고 `isSpawningMonsters()` 일 때 엔더마이트를 owner 위치에 생성한다.
    - 플레이어 텔레포트는 `oldPosition()` 기준으로 일어나며, 이후 `resetFallDistance()`, `resetCurrentImpulseContext()`, `enderPearl` 피해 5를 적용한다.
  - 현재 반영 상태
    - 5% 확률, owner 위치 기준 스폰, 120초 despawn 타이머를 서버에 반영했다.
    - Minestom에 바닐라 엔더마이트 AI/`isSpawningMonsters()` 등가 개념이 완전히 없어서, 행동 레벨 1:1 일치는 추가 수단이 더 필요하다.

- 화살 reverse deflection은 공식 unobfuscated server jar 기준 `180도 고정`이 아니라 `170.0F + random.nextFloat() * 20.0F` yaw 오프셋을 사용한다.
  - 관련 테스트 기준도 이 값으로 갱신했다.

## 사용자 확인 필요 항목

아래는 코드를 건드이기 전에 확인이 꼭 필요하다.

1. 허기 잠금은 현재 “음식이 없는 킷 또는 비전투 상태” 전반에 적용된다. 이것을 유지할지, 아니면 1.21.11 바닐라 허기/자연회복으로 되돌릴지.
2. 낙하 피해는 현재 전투 중이 아닐 때 차단된다. 이것을 유지할지, 아니면 바닐라 낙뎀으로 되돌릴지.
3. 로비/FFA/듀얼 공유 월드의 버킷 유체 사용 차단과 빌드 보호는 정책성 보호로 보인다. 이것을 유지할지, 일부 모드에만 풀지.
## 2026-06-26 Progress Note

- Official unobfuscated 1.21.11 server jar re-check:
  - `WindCharge` has `noDeflectTicks = 5`, decremented after each tick, and `deflect(...)` returns false while the counter is still positive.
  - `ThrownExperienceBottle.onHit(...)` uses `ExperienceOrb.awardWithDirection(...)` with block-face direction on block hit and reverse projectile velocity on non-block hit.
  - `ThrownEnderpearl.onHit(...)` only considers the endermite spawn branch for a player owner; non-player owners do not enter that path.
  - `ThrownEnderpearl.tick()` checks `ender_pearls_vanish_on_death`, and the official default registration value is `true`.
  - `ThrownEnderpearl.onHit(...)` aborts before sound/teleport/endermite when the owner is not currently allowed to teleport.
- Reflected in this repo:
  - `src/main/java/io/github/togar2/pvp/entity/projectile/WindChargeProjectile.java`
    - added vanilla five-tick no-deflect gate
  - `src/main/java/io/github/togar2/pvp/feature/attack/VanillaAttackFeature.java`
    - melee deflection now respects the wind charge no-deflect window
  - `src/main/java/io/github/togar2/pvp/entity/projectile/ThrownExperienceBottle.java`
    - xp orb spawn side and initial motion now follow the official hit-direction rules more closely
  - `src/main/java/io/github/togar2/pvp/entity/projectile/ThrownEnderpearl.java`
    - endermite spawn position/branch now requires a player owner, matching the official path more closely
    - owner teleport allowance is checked before sound/endermite/teleport side effects
    - the current server has no world gamerule layer matching vanilla `GameRules`, so the vanilla default `ender_pearls_vanish_on_death = true` is the active behavior baseline for now
- Verification run on 2026-06-26:
  - `mvn -q "-Dtest=io.github.togar2.pvp.entity.projectile.CustomEntityProjectileAlignmentTest,io.github.togar2.pvp.entity.projectile.ProjectileIntegrationTest,io.github.togar2.pvp.entity.projectile.ThrownEnderpearlAlignmentTest,io.github.togar2.pvp.entity.projectile.ThrownPotionAlignmentTest,io.github.togar2.pvp.entity.projectile.ThrownExperienceBottleAlignmentTest,io.github.togar2.pvp.entity.projectile.WindChargeProjectileAlignmentTest,org.qoneq.minestom.e2e.CombatSystemE2ETest" test`

## 2026-06-26 Additional Potion Parity Note

- Official unobfuscated 1.21.11 server jar re-check:
  - ThrownSplashPotion filters splash candidates through LivingEntity.isAffectedByPotions() before applying effects.
  - Official base LivingEntity.isAffectedByPotions() returns !isDeadOrDying(), so dead living entities are excluded from splash application.
- Reflected in this repo:
  - src/main/java/io/github/togar2/pvp/entity/projectile/ThrownPotion.java
    - splash application now skips dead living entities before effect strength/proximity is computed.
- Verification run on 2026-06-26:
  - mvn -q "-Dtest=io.github.togar2.pvp.entity.projectile.ThrownPotionAlignmentTest,io.github.togar2.pvp.entity.projectile.ThrownEnderpearlAlignmentTest" test
- Environment note:
  - this workspace currently allows writes under src/main, but src/test writes are being denied by the active sandbox/profile, so the focused dead-entity regression test could not be committed in this turn.

## 2026-06-26 Additional Ender Pearl Hit Note

- Official unobfuscated 1.21.11 server jar re-check:
  - `ThrownEnderpearl.onHitEntity(...)` first delegates to the superclass and then calls `Entity.hurt(damageSources().thrown(this, getOwner()), 0.0F)` on the hit entity.
  - The official path is not restricted to living-only targets.
- Reflected in this repo:
  - `src/main/java/io/github/togar2/pvp/entity/projectile/ThrownEnderpearl.java`
    - the direct-hit damage hook no longer hard-casts the hit target to `LivingEntity` before teleport handling.
    - current Minestom exposes the standard damage pipeline on `LivingEntity`, not arbitrary `Entity`, so non-living hits are now skipped safely instead of crashing on a bad cast.
- Verification run on 2026-06-26:
  - `mvn -q "-Dtest=io.github.togar2.pvp.entity.projectile.ThrownEnderpearlAlignmentTest,io.github.togar2.pvp.entity.projectile.ProjectileIntegrationTest" test`

## 2026-06-26 Additional Throwable Launch Note

- Official unobfuscated 1.21.11 server jar re-check:
  - `EnderpearlItem.use(...)` and `ExperienceBottleItem.use(...)` both call `Projectile.spawnProjectileFromRotation(..., player, ...)`.
  - That official path inherits the thrower's known movement via `Projectile.shootFromRotation(Entity, ...)`, rather than trusting only the live velocity field.
- Reflected in this repo:
  - `src/main/java/io/github/togar2/pvp/entity/projectile/CustomEntityProjectile.java`
    - float-only `shootFromRotation(...)` now routes through the same owner-aware movement inheritance path as the explicit entity overload whenever the projectile already has a shooter.
    - this brings splash potions and misc thrown projectiles closer to vanilla while keeping arrows and experience bottles on the same single-addition path.
- Verification run on 2026-06-26:
  - `mvn -q "-Dtest=io.github.togar2.pvp.feature.projectile.VanillaProjectileFeatureAlignmentTest,io.github.togar2.pvp.entity.projectile.ThrownPotionAlignmentTest,io.github.togar2.pvp.entity.projectile.ThrownEnderpearlAlignmentTest,io.github.togar2.pvp.entity.projectile.ProjectileIntegrationTest" test`

## 2026-06-26 Fresh Jar Re-Download Verification

- Official source re-verified:
  - Mojang Piston version manifest for `Minecraft Java Edition 1.21.11` links the official server jar hosted on `piston-data.mojang.com`.
  - 2026-06-27 correction: `.scratch/minecraft-server-1.21.11-unobf.redownloaded.jar` is a remapped/unobfuscated working artifact and does **not** match the official server.jar object hash.
  - The freshly downloaded official source jar is `.scratch/minecraft-server-1.21.11.official.jar`.
  - Official server.jar SHA-1: `64bb6d763bed0a9f1d632ec347938594144943ed`.
  - Local official jar SHA-1: `64bb6d763bed0a9f1d632ec347938594144943ed`.
- Local integrity result:
  - existing `.scratch/minecraft-server-1.21.11-unobf.jar` and freshly downloaded `.scratch/minecraft-server-1.21.11-unobf.redownloaded.jar` matched on SHA-1.
  - existing `.scratch/server-1.21.11-inner.jar` and freshly re-extracted `.scratch/server-1.21.11-inner.redownloaded.jar` matched on SHA-256.
- Spot re-checks against the freshly re-downloaded inner jar:
  - `ThrownEnderpearl` still contains `ticketTimer`, the `onHitEntity(...)` zero-damage thrown hit, and `registerAndUpdateEnderPearlTicket(...)`.
  - `LivingEntity.isAffectedByPotions()` still returns `!isDeadOrDying()`.
  - `ThrownSplashPotion.onHitAsPotion(...)` still gates candidates through `isAffectedByPotions()`, uses `ProjectileUtil.computeMargin(...)`, and compares AABB distance squared against `16.0`.
  - `ThrownExperienceBottle.onHit(...)` still routes orb spawning through `ExperienceOrb.awardWithDirection(...)` using block-face direction on block hit and reverse projectile velocity otherwise.
  - `WindCharge` still initializes `noDeflectTicks` to `5`, decrements it in `tick()`, and rejects `deflect(...)` while the counter is positive.
- Focused verification run on 2026-06-26:
  - `mvn -q "-Dtest=io.github.togar2.pvp.entity.projectile.CustomEntityProjectileAlignmentTest,io.github.togar2.pvp.entity.projectile.ProjectileIntegrationTest,io.github.togar2.pvp.entity.projectile.ThrownEnderpearlAlignmentTest,io.github.togar2.pvp.entity.projectile.ThrownPotionAlignmentTest,io.github.togar2.pvp.entity.projectile.ThrownExperienceBottleAlignmentTest,io.github.togar2.pvp.entity.projectile.WindChargeProjectileAlignmentTest,org.qoneq.minestom.e2e.CombatSystemE2ETest" test`

## 2026-06-26 Additional Ender Pearl Chunk-Ticket Note

- Official unobfuscated 1.21.11 server jar re-check:
  - `TicketType.ENDER_PEARL` is registered with `timeout = 40`.
  - `ServerPlayer.registerAndUpdateEnderPearlTicket(...)` calls `placeEnderPearlTicket(...)` and stores `timeout - 1` into the pearl's `ticketTimer`.
  - `placeEnderPearlTicket(...)` uses `addTicketWithRadius(..., radius = 2)`.
  - `ThrownEnderpearl.tick()` refreshes the owner pearl ticket when the timer expires or the pearl enters a new chunk.
- Reflected in this repo:
  - `src/main/java/io/github/togar2/pvp/entity/projectile/ThrownEnderpearl.java`
    - added `ENDER_PEARL_TICKET_TIMEOUT_TICKS = 40` and `ENDER_PEARL_TICKET_RADIUS = 2`.
    - added chunk-refresh logic mirroring the vanilla `ticketTimer` refresh condition.
    - because Minestom does not expose Mojang's ticket API, the current approximation proactively calls `Instance.loadChunk(...)` for the pearl's current chunk area and the final teleport destination area instead.
    - player-owner teleports now preload the destination chunk area before the final teleport/damage/reset side effects run.
- Focused verification run on 2026-06-26:
  - `mvn -q "-Dtest=io.github.togar2.pvp.entity.projectile.ThrownEnderpearlAlignmentTest,io.github.togar2.pvp.entity.projectile.ProjectileIntegrationTest,org.qoneq.minestom.e2e.CombatSystemE2ETest" test`

## 2026-06-26 Additional Throwable Item-Stack Note

- Official unobfuscated 1.21.11 server jar re-check:
  - `ThrowableItemProjectile.setItem(...)` stores `ItemStack.copyWithCount(1)`.
  - The projectile entity therefore always carries a single visual/logical item regardless of the source stack size.
- Reflected in this repo:
  - `src/main/java/io/github/togar2/pvp/entity/projectile/ThrownPotion.java`
  - `src/main/java/io/github/togar2/pvp/entity/projectile/ThrownExperienceBottle.java`
  - `src/main/java/io/github/togar2/pvp/entity/projectile/ThrownEnderpearl.java`
    - each item-holding thrown projectile now stores `item.withAmount(1)` in its entity metadata instead of copying the whole source stack count.
- Focused verification run on 2026-06-26:
  - `mvn -q "-Dtest=io.github.togar2.pvp.entity.projectile.ThrownPotionAlignmentTest,io.github.togar2.pvp.entity.projectile.ThrownExperienceBottleAlignmentTest,io.github.togar2.pvp.entity.projectile.ThrownEnderpearlAlignmentTest" test`

## 2026-06-26 Additional LeftOwner Vehicle-Immunity Note

- Official unobfuscated 1.21.11 server jar re-check:
  - `Projectile.canHitEntity(...)` first requires `Entity.canBeHitByProjectile()`.
  - while `leftOwner == false`, the owner-immunity gate blocks not only the shooter itself but any entity where `owner.isPassengerOfSameVehicle(target)` is true.
- Reflected in this repo:
  - `src/main/java/io/github/togar2/pvp/entity/projectile/CustomEntityProjectile.java`
    - the pre-`leftOwner` collision filter now suppresses hits against entities sharing the same vehicle root as the shooter, instead of only suppressing the exact shooter entity.
    - this narrows a real vanilla mismatch without widening general projectile targets, so seat/utility-entity regression risk stays low.
  - `src/test/java/io/github/togar2/pvp/entity/projectile/CustomEntityProjectileAlignmentTest.java`
    - added a focused regression test covering shared-vehicle-root immunity.
- Focused verification run on 2026-06-26:
  - `mvn -q "-Dtest=io.github.togar2.pvp.entity.projectile.CustomEntityProjectileAlignmentTest,io.github.togar2.pvp.entity.projectile.ProjectileIntegrationTest,io.github.togar2.pvp.entity.projectile.ThrownEnderpearlAlignmentTest" test`

## 2026-06-26 Additional Misc Projectile Movement-Inheritance Note

- Official unobfuscated 1.21.11 server jar re-check:
  - `EnderpearlItem.use(...)` and `WindChargeItem.use(...)` both route through `Projectile.spawnProjectileFromRotation(..., player, ...)`.
  - `Projectile.shootFromRotation(Entity, ...)` already adds the shooter's known movement exactly once after creating the projectile velocity.
- Reflected in this repo:
  - `src/main/java/io/github/togar2/pvp/feature/projectile/VanillaMiscProjectileFeature.java`
    - removed the extra post-spawn shooter-velocity addition for ender pearls and wind charges.
    - these projectiles now rely on the already-correct `CustomEntityProjectile.shootFromRotation(...)` owner-movement inheritance path once, matching vanilla.
  - `src/test/java/io/github/togar2/pvp/entity/projectile/CustomEntityProjectileAlignmentTest.java`
    - added a focused regression test proving the float-only `shootFromRotation(...)` path inherits owner movement exactly once.
  - `src/test/java/io/github/togar2/pvp/feature/projectile/VanillaProjectileFeatureAlignmentTest.java`
    - removed the obsolete helper-based expectation that encoded the pre-fix double-add path.
- Focused verification run on 2026-06-26:
  - `mvn -q "-Dtest=io.github.togar2.pvp.entity.projectile.CustomEntityProjectileAlignmentTest,io.github.togar2.pvp.feature.projectile.VanillaProjectileFeatureAlignmentTest,io.github.togar2.pvp.entity.projectile.ProjectileIntegrationTest,io.github.togar2.pvp.entity.projectile.ThrownEnderpearlAlignmentTest,io.github.togar2.pvp.entity.projectile.WindChargeProjectileAlignmentTest" test`

## 2026-06-26 Additional Bubble Column Above/Inside Note

- Official unobfuscated 1.21.11 server jar re-check:
  - `BubbleColumnBlock.entityInside(...)` does not treat every bubble-column contact the same.
  - when the bubble-column block has open air above it, vanilla calls `Entity.onAboveBubbleColumn(...)`; otherwise it calls `Entity.onInsideBubbleColumn(...)`.
  - official vertical rules differ:
    - upward `above`: `+0.1` per tick capped at `1.8`
    - upward `inside`: `+0.06` per tick capped at `0.7`
    - downward `above`: `-0.03` per tick capped at `-0.9`
    - downward `inside`: `-0.03` per tick capped at `-0.3`
- Reflected in this repo:
  - `src/main/java/org/qoneq/minestom/listener/FluidPhysicsListener.java`
    - bubble-column handling now distinguishes an open-top bubble column (`ABOVE`) from a submerged/internal bubble column (`INSIDE`) for non-player entities.
    - the listener now applies the matching vanilla vertical acceleration/cap pair instead of always using the weaker inside-only path.
  - `src/test/java/org/qoneq/minestom/listener/FluidPhysicsListenerAlignmentTest.java`
    - added focused regression coverage for the official above/inside constants and the open-top bubble-column detection rule.
- Focused verification run on 2026-06-26:
  - `mvn -q "-Dtest=org.qoneq.minestom.listener.FluidPhysicsListenerAlignmentTest,org.qoneq.minestom.util.FluidSimulationTest,io.github.togar2.pvp.entity.projectile.CustomEntityProjectileAlignmentTest,io.github.togar2.pvp.entity.projectile.WindChargeProjectileAlignmentTest,io.github.togar2.pvp.entity.projectile.ThrownEnderpearlAlignmentTest" test`

## 2026-06-26 Additional Bubble Column Open-Top Detection Note

- Official unobfuscated 1.21.11 server jar re-check:
  - `BubbleColumnBlock.entityInside(...)` treats a bubble column as `above` only when the block above has:
    - an empty collision shape, and
    - an empty fluid state.
  - this is broader than `AIR`-only and narrower than “any non-solid block”.
- Reflected in this repo:
  - `src/main/java/org/qoneq/minestom/listener/FluidPhysicsListener.java`
    - refined `isOpenAboveBubbleColumn(...)` to use collision-emptiness plus fluid-emptiness, instead of checking only for `Block.AIR`.
    - added small helpers for collision-empty and fluid-present detection so the rule stays explicit and testable.
  - `src/test/java/org/qoneq/minestom/listener/FluidPhysicsListenerAlignmentTest.java`
    - expanded coverage so open-top detection now rejects solid blocks above, rejects fluid above, and separately verifies the collision/fluid helper conditions.
- Focused verification run on 2026-06-26:
  - `mvn -q "-Dtest=org.qoneq.minestom.listener.FluidPhysicsListenerAlignmentTest,org.qoneq.minestom.util.FluidSimulationTest,org.qoneq.minestom.listener.DrowningListenerAlignmentTest" test`

## 2026-06-26 Additional Sweeping-Condition Re-Verification Note

- Official unobfuscated 1.21.11 server jar re-check:
  - `Player.isSweepAttack(boolean strong, boolean critical, boolean sprintKnockback)` does not read `fallDistance`.
  - the vanilla gate is:
    - `strong`
    - `!critical`
    - `!sprintKnockback`
    - `onGround()`
    - `getKnownMovement().horizontalDistanceSqr() < square(getSpeed() * 2.5)`
    - main-hand item in `ItemTags.SWORDS`
  - this fresh bytecode re-check invalidated older local notes that had reintroduced a `fallDistance == 0` claim.
- Reflected in this repo:
  - `src/main/java/io/github/togar2/pvp/feature/attack/VanillaSweepingFeature.java`
    - confirmed to already match the official 1.21.11 sweep-condition gate on the movement-threshold side.
  - `src/test/java/io/github/togar2/pvp/feature/attack/VanillaSweepingFeatureAlignmentTest.java`
    - corrected the stale regression note so the alignment test now documents the real vanilla movement-threshold rule instead of the incorrect `fallDistance` rule.
- Focused verification run on 2026-06-26:
  - `mvn -q "-Dtest=io.github.togar2.pvp.feature.attack.VanillaSweepingFeatureAlignmentTest,io.github.togar2.pvp.feature.cooldown.VanillaCombatAlignmentTest,org.qoneq.minestom.e2e.CombatSystemE2ETest" test`

## 2026-06-26 Additional Arrow Piercing-State Memory Note

- Vanilla-behavior check:
  - the pierced-entity ignore state is only behaviorally relevant after a piercing arrow has actually hit at least one target.
  - for non-piercing arrows, keeping an always-allocated ignore set provides no gameplay benefit.
- Reflected in this repo:
  - `src/main/java/io/github/togar2/pvp/entity/projectile/AbstractArrow.java`
    - changed the pierced-entity ignore set to lazy allocation so ordinary arrows no longer pay a per-entity `HashSet` cost up front.
    - preserved the same hit filtering, piercing-count limit, and block-hit reset behavior.
  - `src/test/java/io/github/togar2/pvp/entity/projectile/AbstractArrowAlignmentTest.java`
    - added a regression check proving that a fresh non-piercing arrow starts without allocated pierced-target state.
- Focused verification run on 2026-06-26:
  - `mvn -q "-Dtest=io.github.togar2.pvp.entity.projectile.AbstractArrowAlignmentTest,io.github.togar2.pvp.entity.projectile.CustomEntityProjectileAlignmentTest,io.github.togar2.pvp.entity.projectile.ProjectileIntegrationTest,io.github.togar2.pvp.entity.projectile.ThrownEnderpearlAlignmentTest" test`

## 2026-06-26 Additional Experience-Bottle Orb-Split Memory Note

- Vanilla-behavior check:
  - the thrown XP bottle still uses the same vanilla XP total roll and the same orb-value split sequence.
  - building a temporary boxed `List<Integer>` for those orb values is not behaviorally required before spawning the orbs.
- Reflected in this repo:
  - `src/main/java/io/github/togar2/pvp/entity/projectile/ThrownExperienceBottle.java`
    - replaced the temporary orb-value list build with a direct `forEachVanillaOrbValue(...)` walk so the bottle can spawn its vanilla orb sequence without the intermediate boxed list allocation.
    - reused the same tick-local RNG instance for the XP total roll and the spawned-orb velocity draws inside one bottle break.
  - `src/test/java/io/github/togar2/pvp/entity/projectile/ThrownExperienceBottleAlignmentTest.java`
    - kept the same vanilla split expectations while routing them through the new direct orb-value walk helper.
- Focused verification run on 2026-06-26:
  - `mvn -q "-Dtest=io.github.togar2.pvp.entity.projectile.ThrownExperienceBottleAlignmentTest,io.github.togar2.pvp.entity.projectile.CustomEntityProjectileAlignmentTest,io.github.togar2.pvp.entity.projectile.ProjectileIntegrationTest,io.github.togar2.pvp.entity.projectile.AbstractArrowAlignmentTest" test`

## 2026-06-26 Additional Projectile-Effect Audience Memory Note

- Vanilla-behavior check:
  - the isolated-fight projectile visuals/sounds still need the same viewer audience plus the shooter when the shooter is not already part of that viewer set.
  - that merge does not require hashing in the common case where the shooter is already present or no extra merge is needed.
- Reflected in this repo:
  - `src/main/java/io/github/togar2/pvp/entity/projectile/WindChargeProjectile.java`
  - `src/main/java/io/github/togar2/pvp/entity/projectile/ThrownPotion.java`
    - replaced the unconditional isolation-mode `HashSet` audience build with a lighter conditional path:
      - reuse the existing viewer collection when it already contains the shooter
      - allocate a compact append-only list only when the shooter must actually be added
    - effect visibility and sound/particle recipients stay unchanged.
- Focused verification run on 2026-06-26:
  - `mvn -q "-Dtest=io.github.togar2.pvp.entity.projectile.WindChargeProjectileAlignmentTest,io.github.togar2.pvp.entity.projectile.ThrownPotionAlignmentTest,io.github.togar2.pvp.entity.projectile.CustomEntityProjectileAlignmentTest,org.qoneq.minestom.e2e.CombatSystemE2ETest" test`

## 2026-06-26 Additional Shared Projectile-Hit Collection Memory Note

- Vanilla-behavior check:
  - the shared projectile path still needs the same hit clipping gate and the same vanilla-style distance ordering when multiple entity hits survive clipping.
  - when only one candidate survives clipping, that ordering work does not require building a temporary hit list first.
- Reflected in this repo:
  - `src/main/java/io/github/togar2/pvp/entity/projectile/CustomEntityProjectile.java`
    - changed the post-sweep entity-hit collection to a lazy path:
      - keep the first valid clipped hit in a single local slot
      - allocate a temporary hit list only when a second valid hit actually appears
    - preserved the same clip checks, ordered multi-hit processing, event dispatch, bounce stop, and remove-on-hit flow.
- Focused verification run on 2026-06-26:
  - `mvn -q "-Dtest=io.github.togar2.pvp.entity.projectile.CustomEntityProjectileAlignmentTest,io.github.togar2.pvp.entity.projectile.ProjectileIntegrationTest,io.github.togar2.pvp.entity.projectile.WindChargeProjectileAlignmentTest,io.github.togar2.pvp.entity.projectile.ThrownEnderpearlAlignmentTest,org.qoneq.minestom.e2e.CombatSystemE2ETest" test`

## 2026-06-26 Additional Fluid-Velocity Reuse Note

- Vanilla-behavior check:
  - bubble-column handling still only changes the Y component, and generic fluid drag still applies the same per-axis multiplier when it is not neutral.
  - when the bubble-column target Y already equals the current Y, or when a drag factor is exactly `1.0`, allocating a fresh velocity vector does not change gameplay.
- Reflected in this repo:
  - `src/main/java/org/qoneq/minestom/listener/FluidPhysicsListener.java`
    - bubble-column helpers now return the existing velocity object when the vanilla cap/acceleration result leaves Y unchanged.
    - the generic fluid-drag helper now returns the existing velocity object for neutral drag (`1.0`) instead of allocating an identical vector.
  - `src/test/java/org/qoneq/minestom/listener/FluidPhysicsListenerAlignmentTest.java`
    - added regression coverage proving the capped bubble-column and neutral-drag fast paths reuse the same vector reference.
- Focused verification run on 2026-06-26:
  - `mvn -q "-Dtest=org.qoneq.minestom.listener.FluidPhysicsListenerAlignmentTest,org.qoneq.minestom.util.FluidSimulationTest,org.qoneq.minestom.listener.DrowningListenerAlignmentTest,io.github.togar2.pvp.entity.projectile.ThrownExperienceBottleAlignmentTest" test`

## 2026-06-26 Additional Fluid setVelocity Skip Note

- Vanilla-behavior check:
  - this listener only needs to call `setVelocity(...)` when its fluid-processing pass produced a genuinely different immutable velocity object.
  - re-reading the entity velocity and doing a value-equality comparison is not required when the pass already starts from the original immutable `Vec` reference and the unchanged fast paths preserve that same reference.
- Reflected in this repo:
  - `src/main/java/org/qoneq/minestom/listener/FluidPhysicsListener.java`
    - cached the original velocity reference at the start of the fluid pass and switched the final write gate to `shouldUpdateVelocity(original, updated)`.
    - the gate now skips redundant `setVelocity(...)` work by reference identity when the fluid pass produced no change.
  - `src/test/java/org/qoneq/minestom/listener/FluidPhysicsListenerAlignmentTest.java`
    - added regression coverage proving unchanged velocity references skip the update gate while a distinct immutable vector still triggers it.
- Focused verification run on 2026-06-26:
  - `mvn -q "-Dtest=org.qoneq.minestom.listener.FluidPhysicsListenerAlignmentTest,org.qoneq.minestom.util.FluidSimulationTest,org.qoneq.minestom.listener.DrowningListenerAlignmentTest" test`

## 2026-06-26 Additional Abstract Arrow Fluid-Push Note

- Official unobfuscated 1.21.11 server jar re-check:
  - `AbstractArrow.isPushedByFluid()` overrides the base entity rule.
  - the method returns `!isInGround()`, so an arrow still in flight is pushed by water/lava flow, but an arrow already stuck in a block stops being carried by fluid currents.
- Reflected in this repo:
  - `src/main/java/org/qoneq/minestom/listener/FluidPhysicsListener.java`
    - added a vanilla-style fluid-push gate so `AbstractArrow` instances stop receiving water/lava flow acceleration once they are stuck.
    - this narrows the generic non-player fluid listener to match the confirmed arrow exception from the official 1.21.11 jar.
  - `src/test/java/org/qoneq/minestom/listener/FluidPhysicsListenerAlignmentTest.java`
    - added regression coverage proving that in-flight arrows remain fluid-pushable while stuck arrows do not.
- Focused verification run on 2026-06-26:
  - `mvn -q "-Dtest=org.qoneq.minestom.listener.FluidPhysicsListenerAlignmentTest,io.github.togar2.pvp.entity.projectile.AbstractArrowAlignmentTest,org.qoneq.minestom.util.FluidSimulationTest,org.qoneq.minestom.listener.DrowningListenerAlignmentTest" test`

## 2026-06-26 Additional Drowned Fluid-Push Note

- Official unobfuscated 1.21.11 server jar re-check:
  - `Drowned.isPushedByFluid()` also overrides the base entity rule.
  - the method returns `!isSwimming()`, so a drowned that is actively swimming stops receiving fluid-current push, while a non-swimming drowned still follows the normal entity fluid-push path.
- Reflected in this repo:
  - `src/main/java/org/qoneq/minestom/listener/FluidPhysicsListener.java`
    - extended the vanilla-style fluid-push gate so `EntityType.DROWNED` ignores water/lava current acceleration while its swimming flag is set.
  - `src/test/java/org/qoneq/minestom/listener/FluidPhysicsListenerAlignmentTest.java`
    - added focused regression coverage for both drowned states: normal and swimming.
- Focused verification run on 2026-06-26:
  - `mvn -q "-Dtest=org.qoneq.minestom.listener.FluidPhysicsListenerAlignmentTest,io.github.togar2.pvp.entity.projectile.AbstractArrowAlignmentTest,org.qoneq.minestom.util.FluidSimulationTest,org.qoneq.minestom.listener.DrowningListenerAlignmentTest" test`

## 2026-06-26 Additional Aquatic Mob Fluid-Push Note

- Official unobfuscated 1.21.11 server jar re-check:
  - a wider entity scan confirmed that the base `Entity.isPushedByFluid()` rule is also overridden across several aquatic families:
    - `AgeableWaterCreature.isPushedByFluid()` returns `false`
    - `WaterAnimal` descendants inherit the same no-push behavior
    - direct overrides returning `false` were also confirmed on `Axolotl`, `Frog`, `AbstractNautilus`, and `Turtle`
  - representative vanilla mob types covered by those branches include:
    - `DOLPHIN`, `SQUID`, `GLOW_SQUID`, `COD`, `SALMON`, `PUFFERFISH`, `TROPICAL_FISH`, `TADPOLE`, `AXOLOTL`, `NAUTILUS`, `FROG`, `TURTLE`
- Reflected in this repo:
  - `src/main/java/org/qoneq/minestom/listener/FluidPhysicsListener.java`
    - extended the fluid-push gate so those aquatic vanilla mob types no longer receive generic water/lava current acceleration from the non-player fluid listener.
  - `src/test/java/org/qoneq/minestom/listener/FluidPhysicsListenerAlignmentTest.java`
    - added representative regression checks covering aquatic mob types from the confirmed override families.
- Focused verification run on 2026-06-26:
  - `mvn -q "-Dtest=org.qoneq.minestom.listener.FluidPhysicsListenerAlignmentTest,io.github.togar2.pvp.entity.projectile.AbstractArrowAlignmentTest,org.qoneq.minestom.util.FluidSimulationTest,org.qoneq.minestom.listener.DrowningListenerAlignmentTest" test`

## 2026-06-26 Additional Experience Orb Fluid-Movement Note

- Official unobfuscated 1.21.11 server jar re-check:
  - `ExperienceOrb.tick()` does not follow the listener's old generic non-player fluid drag path.
  - while the orb eye is in water, vanilla calls `setUnderwaterMovement()`:
    - `x/z *= 0.9900000095367432`
    - `y = min(y + 0.0005000000237487257, 0.05999999865889549)`
  - while the orb is in lava, vanilla replaces its motion with a random lava bob:
    - `x = (rand - rand) * 0.20000000298023224`
    - `y = 0.20000000298023224`
    - `z = (rand - rand) * 0.20000000298023224`
- Reflected in this repo:
  - `src/main/java/org/qoneq/minestom/listener/FluidPhysicsListener.java`
    - removed experience orbs from the old generic fluid-drag branch.
    - added a dedicated underwater helper matching the official orb water factor, rise step, and rise cap.
    - added a dedicated lava helper matching the official per-tick lava bob replacement instead of the previous generic lava drag path.
  - `src/test/java/org/qoneq/minestom/listener/FluidPhysicsListenerAlignmentTest.java`
    - added focused regression coverage for the official experience-orb underwater movement and lava-bounce formulas.
- Focused verification run on 2026-06-26:
  - `mvn -q "-Dtest=org.qoneq.minestom.listener.FluidPhysicsListenerAlignmentTest,io.github.togar2.pvp.entity.projectile.ThrownExperienceBottleAlignmentTest,org.qoneq.minestom.util.FluidSimulationTest,org.qoneq.minestom.listener.DrowningListenerAlignmentTest" test`

## 2026-06-26 Additional TNT And Falling-Block Fluid-Drag Note

- Official unobfuscated 1.21.11 server jar re-check:
  - `PrimedTnt.tick()` and `FallingBlockEntity.tick()` already keep their own base per-tick damping and bounce rules.
  - in vanilla, their fluid interaction is not the listener's old generic `water -> 0.8`, `lava -> 0.5` all-axis drag shortcut.
  - both still use fluid-state/current interaction, but not that extra generic drag layer.
- Reflected in this repo:
  - `src/main/java/org/qoneq/minestom/listener/FluidPhysicsListener.java`
    - narrowed the generic fluid-drag branch so `EntityType.TNT` and `EntityType.FALLING_BLOCK` no longer receive the old blanket non-player fluid drag.
    - they can still receive the fluid-current push path, which is the part confirmed by the official vanilla flow update behavior.
  - `src/test/java/org/qoneq/minestom/listener/FluidPhysicsListenerAlignmentTest.java`
    - added regression coverage proving TNT and falling blocks are excluded from the generic fluid-drag branch while normal living mobs still use it.
- Focused verification run on 2026-06-26:
  - `mvn -q "-Dtest=org.qoneq.minestom.listener.FluidPhysicsListenerAlignmentTest,org.qoneq.minestom.util.FluidSimulationTest,org.qoneq.minestom.listener.DrowningListenerAlignmentTest,io.github.togar2.pvp.entity.projectile.ThrownExperienceBottleAlignmentTest" test`

## 2026-06-26 Additional Boat And Minecart Fluid-Scope Note

- Official unobfuscated 1.21.11 server jar re-check:
  - `AbstractBoat.tick()` uses its own water-status state machine (`IN_WATER`, `UNDER_WATER`, `UNDER_FLOWING_WATER`, `ON_LAND`, `IN_AIR`) and its own buoyancy / drag values.
  - that boat path does not go through the listener's old generic entity fluid push/drag shortcut.
  - `AbstractMinecart.tick()` still calls `updateInWaterStateAndDoFluidPushing()` for water-current interaction, but its damping stays on the minecart path (`0.95`-family slowdown), not the listener's old blanket `0.8/0.5` drag.
- Reflected in this repo:
  - `src/main/java/org/qoneq/minestom/listener/FluidPhysicsListener.java`
    - excluded all boat and raft entity types from the generic fluid-drag branch.
    - excluded boat/raft entity types from the generic fluid-push branch as well.
    - excluded all minecart entity types from the generic fluid-drag branch, while preserving their fluid-push eligibility.
  - `src/test/java/org/qoneq/minestom/listener/FluidPhysicsListenerAlignmentTest.java`
    - added regression coverage proving boats skip both generic drag and generic push, while minecarts skip only generic drag.
- Focused verification run on 2026-06-26:
  - `mvn -q "-Dtest=org.qoneq.minestom.listener.FluidPhysicsListenerAlignmentTest,org.qoneq.minestom.util.FluidSimulationTest,org.qoneq.minestom.listener.DrowningListenerAlignmentTest,io.github.togar2.pvp.entity.projectile.ThrownExperienceBottleAlignmentTest" test`

## 2026-06-26 Additional Attack-Cooldown Item-Swap Note

- Official unobfuscated 1.21.11 server jar re-check:
  - `Player.tick()` compares the current main-hand stack against the remembered previous stack with `ItemStack.isSameItem(...)`.
  - when that item TYPE comparison fails, vanilla calls `resetAttackStrengthTicker()`.
  - this means swapping from one weapon type to another resets the melee cooldown ticker even before the next attack.
- Reflected in this repo:
  - `src/main/java/io/github/togar2/pvp/feature/cooldown/VanillaAttackCooldownFeature.java`
    - restored the vanilla `Player.tick()` behavior by tracking the previous main-hand item type and resetting the cooldown ticker when the type changes.
    - kept the existing vanilla resets on attack and block destruction.
  - `src/test/java/org/qoneq/minestom/e2e/CombatSystemE2ETest.java`
    - replaced the previous non-vanilla expectation with a vanilla-aligned regression test proving that a main-hand item-type swap resets the cooldown ticker.
- Focused verification run on 2026-06-26:
  - `mvn -q "-Dtest=io.github.togar2.pvp.feature.cooldown.VanillaCombatAlignmentTest,org.qoneq.minestom.e2e.CombatSystemE2ETest" test`

## 2026-06-26 Additional Bubble Column Fall-Distance Note

- Official unobfuscated 1.21.11 server jar re-check:
  - `Entity.handleOnInsideBubbleColumn(...)` does two gameplay-relevant things:
    - applies the inside bubble-column vertical velocity rule, and
    - calls `resetFallDistance()`.
  - `handleOnAboveBubbleColumn(...)` does not perform that fall-distance reset.
- Reflected in this repo:
  - `src/main/java/org/qoneq/minestom/listener/FluidPhysicsListener.java`
    - the `INSIDE` bubble-column path now also resets the vanilla fall-distance tracking tag for living entities.
    - the `ABOVE` path keeps the velocity-only behavior, matching the vanilla split.
  - `src/test/java/org/qoneq/minestom/listener/FluidPhysicsListenerAlignmentTest.java`
    - added focused regression coverage proving that inside-bubble handling clears the vanilla fall-distance tag for living entities.
- Focused verification run on 2026-06-26:
  - `mvn -q "-Dtest=org.qoneq.minestom.listener.FluidPhysicsListenerAlignmentTest,org.qoneq.minestom.util.FluidSimulationTest,org.qoneq.minestom.listener.DrowningListenerAlignmentTest,io.github.togar2.pvp.feature.fall.VanillaFallAlignmentTest" test`

## 2026-06-26 Additional Item Fluid-Movement Note

- Official unobfuscated 1.21.11 server jar re-check:
  - `ItemEntity.tick()` does not use a generic “strong buoyancy” rule in fluids.
  - when water depth exceeds `0.10000000149`, vanilla calls `setUnderwaterMovement()`:
    - `x/z *= 0.9900000095367432`
    - if `y < 0.05999999865889549`, add `0.0005` to vertical delta movement
  - when lava depth exceeds the same threshold, vanilla calls `setUnderLavaMovement()`:
    - `x/z *= 0.949999988079071`
    - the same tiny `+0.0005` rise rule applies while vertical speed is low
- Reflected in this repo:
  - `src/main/java/org/qoneq/minestom/listener/FluidPhysicsListener.java`
    - replaced the old item-only `+0.08` buoyancy shortcut with an item-specific movement rule that matches the official water/lava factors and the tiny low-speed rise step.
    - item entities now bypass the old generic non-player drag branch and use their own vanilla-like fluid movement helper instead.
  - `src/test/java/org/qoneq/minestom/listener/FluidPhysicsListenerAlignmentTest.java`
    - added focused regression coverage for the official item water/lava movement factors and the low-speed rise-step condition.
- Focused verification run on 2026-06-26:
  - `mvn -q "-Dtest=org.qoneq.minestom.listener.FluidPhysicsListenerAlignmentTest,org.qoneq.minestom.util.FluidSimulationTest,org.qoneq.minestom.listener.DrowningListenerAlignmentTest" test`

## 2026-06-27 Additional Chorus Fruit Consume-Teleport Note

- Official unobfuscated 1.21.11 server jar re-check:
  - `net.minecraft.world.item.consume_effects.TeleportRandomlyConsumeEffect.apply(...)` was re-read from the fresh redownloaded inner server jar.
  - vanilla behavior confirmed from bytecode:
    - up to `16` random teleport attempts
    - target `x/y/z` sampled from current position with `(rand - 0.5) * diameter`
    - target `y` clamped to `[minY, minY + logicalHeight - 1]`
    - passenger state is cleared before the teleport attempt
    - successful attempt requires a grounded descent, no collision, and no liquid overlap
    - success triggers entity status `46`, chorus-fruit teleport sound, and fall-distance reset
    - successful player teleports also reset the current impulse context in vanilla
- Reflected in this repo:
  - `src/main/java/io/github/togar2/pvp/feature/food/VanillaFoodFeature.java`
    - restored `ConsumeEffect.TeleportRandomly` handling instead of dropping the effect entirely.
    - added a vanilla-aligned helper path for attempt count, Y clamp, downward ground search, chunk-loaded-only targeting, collision/liquid rejection, vehicle detachment, status broadcast, sound, and fall-distance reset.
    - also clears the stored impulse context after a successful chorus-fruit teleport so the fall/mace/wind-charge path stays aligned with other vanilla teleports.
  - `src/test/java/io/github/togar2/pvp/feature/food/VanillaFoodFeatureAlignmentTest.java`
    - added regression coverage for Y clamping, downward ground descent, collision/liquid rejection, and successful consume-effect teleport with fall-distance reset.
- Focused verification run on 2026-06-27:
  - `mvn -q "-Dtest=io.github.togar2.pvp.feature.food.VanillaFoodFeatureAlignmentTest,io.github.togar2.pvp.feature.cooldown.VanillaCombatAlignmentTest,org.qoneq.minestom.e2e.CombatSystemE2ETest" test`

## 2026-06-27 Additional Respawn Anchor Dimension-Rule Note

- Official unobfuscated 1.21.11 server jar re-check:
  - `net.minecraft.world.level.block.RespawnAnchorBlock.useWithoutItem(...)` was re-read from the fresh redownloaded inner server jar.
  - vanilla does not key the explosion rule off a hardcoded dimension name.
  - it calls `RespawnAnchorBlock.canSetSpawn(ServerLevel, BlockPos)`, which reads the environment attribute `RESPAWN_ANCHOR_WORKS`.
  - when that attribute is false, a charged anchor explodes; when true, it sets spawn instead.
- Reflected in this repo:
  - `src/main/java/io/github/togar2/pvp/feature/explosion/VanillaExplosiveFeature.java`
    - removed the old PvP-only “always explode outside string-equal nether” gameplay rule from the live interaction path.
    - the runtime path now checks the current dimension type's environment attribute, matching the vanilla decision boundary more closely and preserving compatibility with custom dimensions that override the anchor rule.
    - kept the existing anchor charge/explosion event hooks and explosion payload metadata intact.
  - `src/test/java/io/github/togar2/pvp/feature/explosion/VanillaExplosionSupplierAlignmentTest.java`
    - added regression coverage proving the rule can be driven by the dimension environment attribute rather than only by a dimension-name heuristic.
- Focused verification run on 2026-06-27:
  - `mvn -q "-Dtest=io.github.togar2.pvp.feature.explosion.VanillaExplosionSupplierAlignmentTest,org.qoneq.minestom.e2e.CombatSystemE2ETest" test`

## 2026-06-27 Additional Spectral Arrow Support Note

- Official unobfuscated 1.21.11 server jar re-check:
  - `ProjectileWeaponItem.ARROW_ONLY` includes all arrow-tag ammo, which covers spectral arrows.
  - `SpectralArrowItem.createArrow(...)` creates `SpectralArrow`, not a normal arrow entity with alternate pickup.
  - `SpectralArrow.doPostHurtEffects(...)` applies `GLOWING` for `200` ticks by default.
- Reflected in this repo:
  - `src/main/java/io/github/togar2/pvp/feature/projectile/VanillaProjectileItemFeature.java`
    - restored spectral arrows to the vanilla arrow-ammo predicate so bow/crossbow projectile lookup can select them.
  - `src/main/java/io/github/togar2/pvp/entity/projectile/SpectralArrow.java`
    - added a dedicated spectral-arrow projectile entity using `EntityType.SPECTRAL_ARROW`, spectral-arrow pickup, and the vanilla default glowing duration.
  - `src/main/java/io/github/togar2/pvp/feature/projectile/VanillaBowFeature.java`
  - `src/main/java/io/github/togar2/pvp/feature/projectile/VanillaCrossbowFeature.java`
    - now create the dedicated spectral-arrow projectile when the consumed ammo item is `SPECTRAL_ARROW`, instead of silently degrading to a normal arrow entity.
  - `src/test/java/io/github/togar2/pvp/feature/projectile/VanillaProjectileFeatureAlignmentTest.java`
    - added regression coverage for the vanilla spectral-arrow default duration/pickup item and projectile-selection support.
- Focused verification run on 2026-06-27:
  - `mvn -q "-Dtest=io.github.togar2.pvp.feature.projectile.VanillaProjectileFeatureAlignmentTest,io.github.togar2.pvp.entity.projectile.AbstractArrowAlignmentTest,org.qoneq.minestom.e2e.CombatSystemE2ETest" test`

## 2026-06-27 Additional Crossbow Firework + Lingering Potion Restoration Note

- Official unobfuscated 1.21.11 server jar re-check against the fresh redownloaded inner jar:
  - `CrossbowItem.getSupportedHeldProjectiles()` accepts `ARROW_OR_FIREWORK`, while `getAllSupportedProjectiles()` stays `ARROW_ONLY`.
  - `CrossbowItem.getShootingPower(...)` returns `1.6` when the charged projectiles contain a firework rocket, otherwise `3.15`.
  - `CrossbowItem.createProjectile(...)` creates a `FireworkRocketEntity` for rocket ammo and uses the shooter's eye Y minus `0.15`.
  - `CrossbowItem.getDurabilityUse(...)` consumes `3` durability for rockets and `1` for arrows.
  - `ThrownLingeringPotion.onHitAsPotion(...)` spawns an `AreaEffectCloud` with:
    - radius `3.0`
    - `radiusOnUse = -0.5`
    - duration `600`
    - wait time `10`
    - `radiusPerTick = -radius / duration`
  - `AreaEffectCloud` also carries the lingering potion's `POTION_DURATION_SCALE` component into non-instant effect durations.
- Reflected in this repo:
  - `src/main/java/io/github/togar2/pvp/feature/projectile/VanillaProjectileItemFeature.java`
    - restored the vanilla crossbow held-ammo rule so held fireworks are valid crossbow ammo, while full inventory lookup still stays arrow-only.
  - `src/main/java/io/github/togar2/pvp/feature/projectile/VanillaCrossbowFeature.java`
    - restored crossbow firework velocity (`1.6`), shoot origin offset (`eyeY - 0.15`), and firework durability use (`3`).
  - `src/main/java/io/github/togar2/pvp/entity/projectile/FireworkRocketProjectile.java`
    - restored a dedicated crossbow-fired firework projectile with vanilla flight-duration lifetime calculation from the `FIREWORKS` component, client firework status burst, firework damage source handling, and the shot-at-angle no-gravity / no-drag flight path used by crossbow rockets.
  - `src/main/java/io/github/togar2/pvp/feature/potion/VanillaPotionFeature.java`
  - `src/main/java/io/github/togar2/pvp/entity/projectile/ThrownPotion.java`
  - `src/main/java/io/github/togar2/pvp/entity/AreaEffectCloud.java`
  - `src/main/java/io/github/togar2/pvp/feature/effect/EffectFeature.java`
  - `src/main/java/io/github/togar2/pvp/feature/effect/VanillaEffectFeature.java`
    - restored lingering-potion throw handling, lingering potion projectile/entity type support, vanilla-like cloud defaults, and lingering duration scaling via the potion-duration-scale component.
  - `src/test/java/io/github/togar2/pvp/entity/projectile/ThrownPotionAlignmentTest.java`
  - `src/test/java/io/github/togar2/pvp/feature/projectile/VanillaProjectileFeatureAlignmentTest.java`
    - added regression coverage for lingering potion entity type/item carry, crossbow held-firework selection, crossbow firework power, firework lifetime bounds from vanilla's formula, and the shot-at-angle no-gravity/no-drag flag path.
- Focused verification run on 2026-06-27:
  - `mvn -q "-Dtest=io.github.togar2.pvp.entity.projectile.ThrownPotionAlignmentTest,io.github.togar2.pvp.feature.projectile.VanillaProjectileFeatureAlignmentTest,io.github.togar2.pvp.feature.effect.VanillaEffectFeatureAlignmentTest" test`
  - `mvn -q "-Dtest=io.github.togar2.pvp.feature.projectile.VanillaProjectileFeatureAlignmentTest,org.qoneq.minestom.e2e.CombatSystemE2ETest" test`

## 2026-06-27 Additional Splash Potion Duration-Scale Note

- Official unobfuscated 1.21.11 server jar re-check against the fresh redownloaded inner jar:
  - `ThrownSplashPotion.onHitAsPotion(...)` reads `DataComponents.POTION_DURATION_SCALE` from the thrown item stack.
  - for non-instant effects, vanilla maps duration with:
    - `duration = proximity * baseDuration * durationScale + 0.5`
  - the usual strict keep gate still applies afterward:
    - only durations `> 20` ticks are added as status effects.
- Reflected in this repo:
  - `src/main/java/io/github/togar2/pvp/entity/projectile/ThrownPotion.java`
    - splash application now reads the thrown potion item's `POTION_DURATION_SCALE` once and forwards it through the effect pipeline.
  - `src/main/java/io/github/togar2/pvp/feature/effect/EffectFeature.java`
  - `src/main/java/io/github/togar2/pvp/feature/effect/VanillaEffectFeature.java`
    - splash duration calculation now uses the vanilla `durationScale` factor instead of assuming `1.0F`.
  - `src/test/java/io/github/togar2/pvp/entity/projectile/ThrownPotionAlignmentTest.java`
    - added focused regression coverage for scaled splash duration and the unchanged strict `> 20` keep gate.
- Focused verification run on 2026-06-27:
  - `mvn -q "-Dtest=io.github.togar2.pvp.entity.projectile.ThrownPotionAlignmentTest,io.github.togar2.pvp.entity.projectile.ThrownExperienceBottleAlignmentTest,org.qoneq.minestom.e2e.CombatSystemE2ETest" test`

## 2026-06-27 Additional Water Potion Scope Note

- Official unobfuscated 1.21.11 server jar re-check against the fresh redownloaded inner jar:
  - `AbstractThrownPotion.onHit(...)` has a separate water-potion branch.
  - vanilla water potions:
    - damage water-sensitive living entities for `1.0F`,
    - extinguish burning living entities,
    - call `Axolotl.rehydrate()`,
    - and on block hit also dowse nearby `fire`, candles, and campfires.
  - the branch priority is also vanilla-significant:
    - when the base potion entry is `WATER`, `onHitAsWater(...)` wins before normal potion-effect handling, even if custom effect payload exists.
- Current repo status:
  - `src/main/java/io/github/togar2/pvp/entity/projectile/ThrownPotion.java`
    - implemented the safe entity-side half of the vanilla water-potion branch:
      - water-sensitive entities (`ENDERMAN`, `BLAZE`, `SNOW_GOLEM`, `STRIDER`) take `1.0F` indirect-magic damage,
      - burning living entities inside the vanilla range gate are extinguished,
      - and the water branch now takes priority over normal splash/lingering effect application when the base potion type is `WATER`.
  - `src/test/java/io/github/togar2/pvp/entity/projectile/ThrownPotionAlignmentTest.java`
    - added focused regression coverage for the water-branch base-potion gate and for the verified water-sensitive entity-type set.
  - the block-dousing half remains intentionally paused for user confirmation because it can conflict with the project's stated map-protection policy.
  - official `Axolotl.rehydrate()` could not be mirrored yet because current Minestom runtime does not expose an air-supply API equivalent to vanilla's `setAirSupply(...)`, so that piece remains a documented runtime gap.
- Focused verification run on 2026-06-27:
  - `mvn -q "-Dtest=io.github.togar2.pvp.entity.projectile.ThrownPotionAlignmentTest,io.github.togar2.pvp.entity.projectile.ThrownExperienceBottleAlignmentTest,org.qoneq.minestom.e2e.CombatSystemE2ETest" test`

## 2026-06-27 Additional Experience Bottle Impact-Point Note

- Official unobfuscated 1.21.11 server jar re-check against the fresh redownloaded inner jar:
  - `ThrownExperienceBottle.onHit(...)` passes `HitResult.getLocation()` into `ExperienceOrb.awardWithDirection(...)`.
  - so the orb spawn origin tracks the actual collision point, not merely the projectile's last entity position.
  - the branch split remains:
    - block hit -> `BlockHitResult.getDirection().getUnitVec3()`
    - other hit -> `getDeltaMovement().scale(-1.0)`
- Reflected in this repo:
  - `src/main/java/io/github/togar2/pvp/entity/projectile/ThrownExperienceBottle.java`
    - bottle break handling now resolves impact origin from `lastCollisionPosition` when available, falling back to the live projectile position only when no collision point was recorded.
    - xp orb spawn placement and splash world-event position now use that resolved impact point.
  - `src/test/java/io/github/togar2/pvp/entity/projectile/ThrownExperienceBottleAlignmentTest.java`
    - added a focused regression check proving the resolved impact origin prefers the recorded collision point.
- Focused verification run on 2026-06-27:
  - `mvn -q "-Dtest=io.github.togar2.pvp.entity.projectile.ThrownExperienceBottleAlignmentTest,io.github.togar2.pvp.entity.projectile.ThrownPotionAlignmentTest,org.qoneq.minestom.e2e.CombatSystemE2ETest" test`

## 2026-06-27 Additional Potion Splash World-Event Selection Note

- Official unobfuscated 1.21.11 server jar re-check against the fresh redownloaded inner jar:
  - `AbstractThrownPotion.onHit(...)` chooses level event `2007` only when the base potion entry itself has instant effects.
  - the decision is driven by `PotionContents.potion().get().value().hasInstantEffects()`.
  - that means the visual branch is keyed to the base potion type, not to an arbitrary scan across custom added effects.
- Reflected in this repo:
  - `src/main/java/io/github/togar2/pvp/entity/projectile/ThrownPotion.java`
    - the splash particle-event selection now follows the vanilla base-potion rule directly:
      - `HEALING`, `STRONG_HEALING`, `HARMING`, `STRONG_HARMING` -> instant splash event
      - all other base potion types -> normal splash event
  - `src/test/java/io/github/togar2/pvp/entity/projectile/ThrownPotionAlignmentTest.java`
    - added focused regression coverage for the base-potion-type event-selection rule.
- Focused verification run on 2026-06-27:
  - `mvn -q "-Dtest=io.github.togar2.pvp.entity.projectile.ThrownPotionAlignmentTest,io.github.togar2.pvp.entity.projectile.ThrownExperienceBottleAlignmentTest,org.qoneq.minestom.e2e.CombatSystemE2ETest" test`

## 2026-06-27 Additional Wind Charge Upper-Bound Explosion Note

- Official unobfuscated 1.21.11 server jar re-check against the fresh redownloaded inner jar:
  - `AbstractWindCharge.tick()` has a dedicated server-side upper-bound branch.
  - when `getBlockY() > level.getMaxY() + 30`, vanilla:
    - explodes at the current position,
    - then discards the projectile,
    - instead of continuing the normal projectile tick path.
- Reflected in this repo:
  - `src/main/java/io/github/togar2/pvp/entity/projectile/WindChargeProjectile.java`
    - added the same upper-bound pre-check ahead of the shared tick path, using the instance dimension max-Y plus `30`.
    - extracted a tiny helper so the threshold stays regression-testable and allocation-free.
  - `src/test/java/io/github/togar2/pvp/entity/projectile/WindChargeProjectileAlignmentTest.java`
    - added focused regression coverage for the strict `> maxY + 30` gate.
- Focused verification run on 2026-06-27:
  - `mvn -q "-Dtest=io.github.togar2.pvp.entity.projectile.WindChargeProjectileAlignmentTest,io.github.togar2.pvp.entity.projectile.ThrownPotionAlignmentTest,org.qoneq.minestom.e2e.CombatSystemE2ETest" test`

## 2026-06-27 Additional Wind Charge Particle + Direct-Hit Enchantment Note

- Official unobfuscated 1.21.11 server jar re-check against the fresh redownloaded inner jar:
  - `WindCharge.explode(...)` passes both `ParticleTypes.GUST_EMITTER_SMALL` and `ParticleTypes.GUST_EMITTER_LARGE` into the explosion call.
  - `WindCharge.shouldRenderAtSqrDistance(...)` suppresses rendering while `tickCount < 2` and camera distance squared is below `3.5^2 = 12.25`.
  - `AbstractWindCharge.onHitEntity(...)` applies the direct 1-damage wind-charge hurt attempt and, when the owner is a living entity and the hurt succeeds, runs the usual post-attack enchantment hooks.
  - inherited `AbstractHurtingProjectile.tick()` behavior is also still relevant here:
    - when the owner is removed, or
    - when the projectile no longer has a loaded chunk at its current position,
    - vanilla discards the projectile before continuing the normal tick path.
- Reflected in this repo:
  - `src/main/java/io/github/togar2/pvp/entity/projectile/WindChargeProjectile.java`
    - explosion visuals now emit both gust-emitter packets at the burst center instead of only the small emitter.
    - successful direct hits now forward the owner-side enchantment callbacks when the shooter is a living entity.
    - added the same owner-gone / chunk-missing early-discard gate ahead of the shared projectile tick.
    - added a tiny render-distance helper mirroring the vanilla early-camera gate so the parity constant stays regression-testable even though Minestom does not expose the same render hook directly here.
  - `src/main/java/io/github/togar2/pvp/feature/projectile/VanillaMiscProjectileFeature.java`
    - now injects the enchantment feature into player-thrown wind charges so the direct-hit parity path is wired the same way as other combat projectiles.
  - `src/test/java/io/github/togar2/pvp/entity/projectile/WindChargeProjectileAlignmentTest.java`
    - added focused regression coverage for the exact near-camera suppression threshold.
- Focused verification run on 2026-06-27:
  - `mvn -q "-Dtest=io.github.togar2.pvp.entity.projectile.WindChargeProjectileAlignmentTest,io.github.togar2.pvp.entity.projectile.ThrownPotionAlignmentTest,io.github.togar2.pvp.entity.projectile.ThrownExperienceBottleAlignmentTest,org.qoneq.minestom.e2e.CombatSystemE2ETest" test`

## 2026-06-27 Additional Arrow Start-Inside Hit-Collection Note

- Official unobfuscated 1.21.11 server jar re-check against the fresh redownloaded inner jar:
  - `AbstractArrow.findHitEntities(...)` calls `ProjectileUtil.getManyEntityHitResult(..., true)`.
  - that final boolean means vanilla includes targets whose base bounding box already contains the movement start point, before the normal segment clip path.
  - `AbstractArrow.stepMoveAndHit(...)` then sorts those hit results by squared distance from the movement start to the target entity position.
- Reflected in this repo:
  - `src/main/java/io/github/togar2/pvp/entity/projectile/CustomEntityProjectile.java`
    - the shared entity-hit collector now supports a vanilla-style "start point already inside target box" branch.
  - `src/main/java/io/github/togar2/pvp/entity/projectile/AbstractArrow.java`
    - arrows opt into that branch explicitly, matching the vanilla `getManyEntityHitResult(..., true)` usage instead of changing thrown-potion / pearl behavior wholesale.
  - `src/test/java/io/github/togar2/pvp/entity/projectile/AbstractArrowAlignmentTest.java`
    - added focused checks for the arrow opt-in and for the vanilla min-inclusive / max-exclusive box containment rule used by that branch.
- Focused verification run on 2026-06-27:
  - `mvn -q "-Dtest=io.github.togar2.pvp.entity.projectile.AbstractArrowAlignmentTest,io.github.togar2.pvp.entity.projectile.CustomEntityProjectileAlignmentTest,io.github.togar2.pvp.entity.projectile.WindChargeProjectileAlignmentTest,io.github.togar2.pvp.entity.projectile.ThrownPotionAlignmentTest,io.github.togar2.pvp.entity.projectile.ThrownExperienceBottleAlignmentTest,org.qoneq.minestom.e2e.CombatSystemE2ETest" test`

## 2026-06-27 Additional Potion Search-Box Inflate Note

- Official unobfuscated 1.21.11 server jar re-check against the fresh redownloaded inner jar:
  - both `ThrownSplashPotion.onHitAsPotion(...)` and `AbstractThrownPotion.onHitAsWater(...)` build their candidate AABB from the potion's current bounding box and then call `inflate(4.0, 2.0, 4.0)`.
  - that inflation is symmetric on both sides of each axis.
- Cross-check against the current runtime:
  - Minestom `BoundingBox.expand(x, y, z)` is not the same operation; it grows mostly toward the positive axes.
  - using `expand(8, 4, 8)` therefore produces the right total width/height, but the wrong center and wrong negative-axis reach.
- Reflected in this repo:
  - `src/main/java/io/github/togar2/pvp/entity/projectile/ThrownPotion.java`
    - switched splash/water candidate boxes to a dedicated helper using `growSymmetrically(4, 2, 4)`, which matches vanilla `AABB.inflate(4, 2, 4)` shape semantics.
    - kept the spatial-query optimization, but now against the correctly centered box.
  - `src/test/java/io/github/togar2/pvp/entity/projectile/ThrownPotionAlignmentTest.java`
    - added focused regression coverage for the exact symmetric min/max bounds of the potion search box.
- Focused verification run on 2026-06-27:
  - `mvn -q "-Dtest=io.github.togar2.pvp.entity.projectile.ThrownPotionAlignmentTest,io.github.togar2.pvp.entity.projectile.AbstractArrowAlignmentTest,io.github.togar2.pvp.entity.projectile.WindChargeProjectileAlignmentTest,io.github.togar2.pvp.entity.projectile.ThrownExperienceBottleAlignmentTest,org.qoneq.minestom.e2e.CombatSystemE2ETest" test`

## 2026-06-27 Additional Potion Impact-Position Scope Note

- Official unobfuscated 1.21.11 server jar re-check against the fresh redownloaded inner jar:
  - thrown-potion hit processing runs after vanilla projectile movement has already placed the potion at the resolved hit location.
  - that means the hit-scoped side effects all use the collision position:
    - splash particles / world event,
    - lingering cloud spawn position,
    - and water-potion entity checks.
- Reflected in this repo:
  - `src/main/java/io/github/togar2/pvp/entity/projectile/ThrownPotion.java`
    - now resolves one impact position up front from `lastCollisionPosition ?? getPosition()` and reuses it across world-event, lingering-cloud, and water-potion branches.
    - this removes the stale pre-hit position leak that could happen on block collisions in the custom projectile flow.
  - `src/test/java/io/github/togar2/pvp/entity/projectile/ThrownPotionAlignmentTest.java`
    - added focused coverage for the collision-position fallback rule.
- Focused verification run on 2026-06-27:
  - `mvn -q "-Dtest=io.github.togar2.pvp.entity.projectile.ThrownPotionAlignmentTest,io.github.togar2.pvp.entity.projectile.AbstractArrowAlignmentTest,io.github.togar2.pvp.entity.projectile.WindChargeProjectileAlignmentTest,io.github.togar2.pvp.entity.projectile.ThrownExperienceBottleAlignmentTest,org.qoneq.minestom.e2e.CombatSystemE2ETest" test`

## 2026-06-27 Additional Ender Pearl Same-Dimension Gate Note

- Official unobfuscated 1.21.11 server jar re-check against the fresh redownloaded inner jar:
  - `ThrownEnderpearl.isAllowedToTeleportOwner(owner, level)` does not require the pearl and owner to share the exact same world object.
  - vanilla allows the teleport path when the owner is alive and valid in the same dimension.
  - the stricter cross-dimension path is handled separately through portal-eligibility logic.
- Reflected in this repo:
  - `src/main/java/io/github/togar2/pvp/entity/projectile/ThrownEnderpearl.java`
    - relaxed the owner-teleport gate from same-instance to same-dimension, while still rejecting null owners, null instances, dead owners, sleeping players, and cross-dimension mismatches.
  - `src/test/java/io/github/togar2/pvp/entity/projectile/ThrownEnderpearlAlignmentTest.java`
    - updated regression coverage so same-dimension different-instance owners stay eligible, while other-dimension owners remain blocked.
- Focused verification run on 2026-06-27:
  - `mvn -q "-Dtest=io.github.togar2.pvp.entity.projectile.ThrownEnderpearlAlignmentTest,org.qoneq.minestom.e2e.CombatSystemE2ETest" test`

## 2026-06-27 Additional Ender Pearl Living-Owner Sleep Gate Note

- Official unobfuscated 1.21.11 server jar re-check against the fresh redownloaded inner jar:
  - `ThrownEnderpearl.isAllowedToTeleportOwner(owner, level)` checks more than "not dead".
  - for any `LivingEntity` owner, vanilla requires:
    - `isAlive()`, and
    - `!isSleeping()`.
  - the player branch is therefore only a stricter specialization of the same living-owner rule.
- Cross-check against the current runtime:
  - Minestom exposes bed occupancy through `LivingEntityMeta.getBedInWhichSleepingPosition()`, so the sleeping gate is reproducible here for all living owners.
  - the separate vanilla cross-dimension fallback (`owner.canUsePortal(true)`) is not exposed through a matching public Minestom API in this repo, so that branch remains a documented runtime gap for now.
- Reflected in this repo:
  - `src/main/java/io/github/togar2/pvp/entity/projectile/ThrownEnderpearl.java`
    - widened the sleeping-state rejection from player-only to all living owners by reading `LivingEntityMeta`.
    - kept same-dimension validation intact; cross-dimension portal eligibility remains intentionally unimplemented until the runtime exposes an equivalent check.
  - `src/test/java/io/github/togar2/pvp/entity/projectile/ThrownEnderpearlAlignmentTest.java`
    - added focused regression coverage proving a sleeping non-player living owner is rejected.
- Focused verification run on 2026-06-27:
  - `mvn -q "-Dtest=io.github.togar2.pvp.entity.projectile.ThrownEnderpearlAlignmentTest,io.github.togar2.pvp.entity.projectile.ThrownPotionAlignmentTest,io.github.togar2.pvp.entity.projectile.AbstractArrowAlignmentTest,io.github.togar2.pvp.entity.projectile.WindChargeProjectileAlignmentTest,io.github.togar2.pvp.entity.projectile.ThrownExperienceBottleAlignmentTest,org.qoneq.minestom.e2e.CombatSystemE2ETest" test`

## 2026-06-27 Additional Experience Bottle Throw-Sound Note

- Official unobfuscated 1.21.11 server jar re-check against the fresh redownloaded inner jar:
  - `ExperienceBottleItem.use(...)` computes one pitch from `0.4F / (random.nextFloat() * 0.4F + 0.8F)`.
  - that single pitch value is used for the one throw sound broadcast the level plays to all listeners.
- Reflected in this repo:
  - `src/main/java/org/qoneq/minestom/listener/MendingListener.java`
    - now computes the experience-bottle throw pitch once and reuses it for the shared throw-sound broadcast, instead of evaluating separate random pitches for viewers and the thrower.
    - exposed a small helper for the vanilla pitch formula so the listener path stays testable.
  - `src/test/java/org/qoneq/minestom/listener/MendingListenerAlignmentTest.java`
    - added regression coverage for the exact vanilla pitch formula at representative RNG values.
- Focused verification run on 2026-06-27:
  - `mvn -q "-Dtest=org.qoneq.minestom.listener.MendingListenerAlignmentTest,io.github.togar2.pvp.entity.projectile.ThrownExperienceBottleAlignmentTest,org.qoneq.minestom.e2e.CombatSystemE2ETest" test`

## 2026-06-27 Additional XP Pickup Cooldown Note

- Official unobfuscated 1.21.11 server jar re-check against the fresh redownloaded inner jar:
  - `ExperienceOrb.playerTouch(...)` sets `player.takeXpDelay = 2` after a pickup.
  - vanilla therefore re-allows XP pickups after a short 2-tick gate, not a broader 10-tick scan cooldown.
- Cross-check against current Minestom runtime:
  - the bundled `Player` implementation defaults its XP pickup scan gate to `10` server ticks through `experiencePickupCooldown`.
  - without intervention, that delays orb pickup cadence and slows mending / XP recovery compared to vanilla.
- Reflected in this repo:
  - `src/main/java/org/qoneq/minestom/listener/MendingListener.java`
    - applies a vanilla-like `2`-tick XP pickup cooldown to players on spawn by replacing Minestom's broader default cooldown object.
    - keeps the change isolated to XP pickup cadence without touching unrelated player protections.
  - `src/test/java/org/qoneq/minestom/listener/MendingListenerAlignmentTest.java`
    - added regression coverage for the 2-tick vanilla cooldown constant and the player-field application path.
- Focused verification run on 2026-06-27:
  - `mvn -q "-Dtest=org.qoneq.minestom.listener.MendingListenerAlignmentTest,io.github.togar2.pvp.entity.projectile.ThrownExperienceBottleAlignmentTest,org.qoneq.minestom.e2e.CombatSystemE2ETest" test`

## 2026-06-27 Additional Shield Block-Delay Rounding Note

- Official unobfuscated 1.21.11 server jar re-check against the fresh redownloaded inner jar:
  - `BlocksAttacks.blockDelayTicks()` uses `Math.round(blockDelaySeconds * 20.0F)`.
  - this is rounding, not truncation, so `.275F` seconds becomes `6` ticks rather than `5`.
  - `BlocksAttacks.disableBlockingForTicks(...)` also uses `Math.round(...)`, so both shield timing paths share the same rounding rule.
- Reflected in this repo:
  - `src/main/java/io/github/togar2/pvp/feature/block/VanillaBlockFeature.java`
    - corrected block-delay tick conversion to vanilla rounding semantics.
  - `src/test/java/io/github/togar2/pvp/feature/block/VanillaBlockFeatureAlignmentTest.java`
    - updated regression coverage with round-boundary cases (`0.224F -> 4`, `0.225F -> 5`, `0.275F -> 6`).
- Focused verification run on 2026-06-27:
  - `mvn -q "-Dtest=io.github.togar2.pvp.feature.block.VanillaBlockFeatureAlignmentTest,io.github.togar2.pvp.feature.cooldown.VanillaCombatAlignmentTest,org.qoneq.minestom.e2e.CombatSystemE2ETest" test`

## 2026-06-27 Additional Shield Block/Disable Sound Note

- Official unobfuscated 1.21.11 server jar re-check against the fresh redownloaded inner jar:
  - `BlocksAttacks.onBlocked(...)` plays the component's `blockSound` once through the level at volume `1.0F`.
  - `BlocksAttacks.disable(...)` plays the component's `disableSound` once through the level at volume `0.8F`.
  - both paths use the same pitch formula: `0.8F + random.nextFloat() * 0.4F`.
- Reflected in this repo:
  - `src/main/java/io/github/togar2/pvp/feature/block/VanillaBlockFeature.java`
    - restored the missing shield block sound on successful blocked hits.
    - changed shield disable sound playback to reuse the `BlocksAttacks` component sound and a single vanilla pitch value for one shared broadcast, instead of separate per-audience random pitches.
  - `src/test/java/io/github/togar2/pvp/feature/block/VanillaBlockFeatureAlignmentTest.java`
    - added regression coverage for the vanilla shield block/disable component sounds and shared pitch formula.
- Focused verification run on 2026-06-27:
  - `mvn -q "-Dtest=io.github.togar2.pvp.feature.block.VanillaBlockFeatureAlignmentTest,io.github.togar2.pvp.feature.cooldown.VanillaCombatAlignmentTest,org.qoneq.minestom.e2e.CombatSystemE2ETest" test`

## 2026-06-27 Additional Eating/Drinking Sound Audience Note

- Official unobfuscated 1.21.11 server jar re-check against the fresh redownloaded inner jar:
  - `Consumable.emitParticlesAndSounds(...)` calls `LivingEntity.playSound(...)`, so the user also hears their own eat/drink tick sound.
  - vanilla eat sounds use:
    - volume `0.5F` or `1.0F`
    - pitch `(randA - randB) * 0.2F + 1.0F`
  - vanilla drink sounds use:
    - volume `0.5F`
    - pitch in `[0.9F, 1.0F]`
- Reflected in this repo:
  - `src/main/java/io/github/togar2/pvp/feature/food/VanillaFoodFeature.java`
    - changed repeated eat sounds from viewers-only to viewers-and-self so the consuming player hears the same tick sounds vanilla plays locally.
    - extracted helpers for the vanilla eat volume/pitch formulas and covered them with regression tests.
  - `src/main/java/io/github/togar2/pvp/feature/potion/VanillaPotionFeature.java`
    - changed repeated drink sounds from viewers-only to viewers-and-self and extracted the vanilla drink pitch helper.
  - `src/test/java/io/github/togar2/pvp/feature/food/VanillaFoodFeatureAlignmentTest.java`
  - `src/test/java/io/github/togar2/pvp/feature/potion/VanillaPotionFeatureAlignmentTest.java`
    - added regression coverage for the vanilla eat/drink sound parameter formulas.
- Focused verification run on 2026-06-27:
  - `mvn -q "-Dtest=io.github.togar2.pvp.feature.food.VanillaFoodFeatureAlignmentTest,io.github.togar2.pvp.feature.potion.VanillaPotionFeatureAlignmentTest,org.qoneq.minestom.e2e.CombatSystemE2ETest" test`

## 2026-06-27 Additional Self-Audience Utility + Shield Break Sound Note

- Official unobfuscated 1.21.11 server jar re-check against the fresh redownloaded inner jar:
  - `LivingEntity.playSound(...)` and the server-side `Level.playSound(...)` paths both reach the acting player as well as nearby listeners.
  - `LivingEntity.breakItem(...)` uses the broken stack's `BREAK_SOUND` component at volume `0.8F` and pitch `0.8F + random.nextFloat() * 0.4F`.
- Cross-check against the current Minestom runtime:
  - `Entity.getViewers()` excludes the entity itself.
  - this means any repo utility that only forwards to viewers/chunk viewers silently drops the local player unless it explicitly re-adds them.
- Reflected in this repo:
  - `src/main/java/io/github/togar2/pvp/utils/ViewUtil.java`
    - fixed `viewersAndSelf(...)` and `packetGroup(...)` so player-origin broadcasts now explicitly include the origin player instead of only surrounding viewers.
    - this restores the intended audience for the vanilla-aligned eat/drink/throw/attack/block sound paths that were already routing through the utility.
  - `src/main/java/io/github/togar2/pvp/feature/block/VanillaBlockFeature.java`
    - changed blocking-item break playback to use the broken stack's `BREAK_SOUND` component through the same self-inclusive broadcast helper, instead of a viewers-only hardcoded shield-break packet.
  - `src/test/java/io/github/togar2/pvp/utils/ViewUtilTest.java`
  - `src/test/java/io/github/togar2/pvp/feature/block/VanillaBlockFeatureAlignmentTest.java`
    - added regression coverage for player self-inclusion and for using the item's break-sound component on blocking-item break.
- Focused verification run on 2026-06-27:
  - `mvn -q "-Dtest=io.github.togar2.pvp.utils.ViewUtilTest,io.github.togar2.pvp.feature.block.VanillaBlockFeatureAlignmentTest,io.github.togar2.pvp.feature.food.VanillaFoodFeatureAlignmentTest,io.github.togar2.pvp.feature.potion.VanillaPotionFeatureAlignmentTest,org.qoneq.minestom.listener.MendingListenerAlignmentTest,org.qoneq.minestom.e2e.CombatSystemE2ETest" test`

## 2026-06-27 Additional Fall Sound Parity Note

- Official unobfuscated 1.21.11 server jar re-check against the fresh redownloaded inner jar:
  - `LivingEntity.causeFallDamage(...)` calls `playSound(getFallDamageSound(...), 1.0F, 1.0F)` before damage is applied.
  - base `LivingEntity.getFallSounds()` returns `GENERIC_SMALL_FALL` / `GENERIC_BIG_FALL`.
  - `Player.getFallSounds()` overrides that pair with `PLAYER_SMALL_FALL` / `PLAYER_BIG_FALL`.
  - because the path goes through `LivingEntity.playSound(...)`, the falling player also hears their own fall sound.
- Reflected in this repo:
  - `src/main/java/io/github/togar2/pvp/feature/fall/VanillaFallFeature.java`
    - changed fall-sound broadcast from viewers-only to viewers-and-self so player landings match the vanilla self-audible path.
    - corrected the sound-event selection so players use the player fall sounds while other living entities use the generic fall sounds, matching the official `getFallSounds()` split.
    - exposed a small helper for the fall-sound selection rule to keep the parity testable.
  - `src/test/java/io/github/togar2/pvp/feature/fall/VanillaFallFeatureAlignmentTest.java`
    - added regression coverage for the official player-vs-generic fall-sound split at the small/big damage boundary.
- Focused verification run on 2026-06-27:
  - `mvn -q "-Dtest=io.github.togar2.pvp.feature.fall.VanillaFallFeatureAlignmentTest,io.github.togar2.pvp.utils.ViewUtilTest,org.qoneq.minestom.listener.FluidPhysicsListenerAlignmentTest,io.github.togar2.pvp.feature.food.VanillaFoodFeatureAlignmentTest,org.qoneq.minestom.e2e.CombatSystemE2ETest" test`

## 2026-06-27 Additional Effect Tracking Memory Note

- Runtime-path cross-check:
  - `VanillaEffectFeature` stores per-entity potion-duration tracking in the transient `DURATION_LEFT` tag.
  - all reads/writes of that map happen on the entity tick path and the potion add/remove listeners, which are main-thread gameplay paths in this server.
- Reflected in this repo:
  - `src/main/java/io/github/togar2/pvp/feature/effect/VanillaEffectFeature.java`
    - replaced the old `ConcurrentHashMap` allocation for `DURATION_LEFT` with a plain `HashMap`.
    - seeded the initial capacity from the current active-effect count to reduce resize churn on effect-heavy entities.
    - this keeps behavior identical while lowering per-entry overhead and allocation pressure in a hot combat/potion path.
- Focused verification run on 2026-06-27:
  - `mvn -q "-Dtest=io.github.togar2.pvp.feature.effect.VanillaEffectFeatureAlignmentTest,io.github.togar2.pvp.entity.projectile.ThrownPotionAlignmentTest,io.github.togar2.pvp.utils.ViewUtilTest,org.qoneq.minestom.e2e.CombatSystemE2ETest" test`

## 2026-06-27 Additional Ender Pearl Teleport Sound Channel Note

- Official unobfuscated 1.21.11 server jar re-check against the fresh redownloaded inner jar:
  - `ThrownEnderpearl.playSound(level, pos)` uses `SoundEvents.PLAYER_TELEPORT` on `SoundSource.PLAYERS`.
- Cross-check against the current runtime API:
  - Kyori Adventure exposes that vanilla channel as `Sound.Source.PLAYER` (singular enum name), not `PLAYERS`.
- Reflected in this repo:
  - `src/main/java/io/github/togar2/pvp/entity/projectile/ThrownEnderpearl.java`
    - routed the teleport sound through a tiny helper so the vanilla `PLAYERS` channel choice is captured explicitly in the code instead of being an unexplained inline enum literal.
  - `src/test/java/io/github/togar2/pvp/entity/projectile/ThrownEnderpearlAlignmentTest.java`
    - added regression coverage for the Adventure-side mapping used for the vanilla ender-pearl teleport sound channel.
- Focused verification run on 2026-06-27:
  - `mvn -q "-Dtest=io.github.togar2.pvp.entity.projectile.ThrownEnderpearlAlignmentTest,org.qoneq.minestom.e2e.CombatSystemE2ETest" test`

## 2026-06-27 Additional Wind Burst Explosion Pitch Re-verify

- Official 1.21.11 fresh-source re-check:
  - `data/minecraft/enchantment/wind_burst.json` still resolves to the generic `explode` enchantment effect with sound `minecraft:entity.wind_charge.wind_burst`.
  - `ExplodeEffect.apply(...)` delegates to `ServerLevel.explode(...)` and carries only the explosion sound holder forward.
  - because this path uses the normal explosion packet flow instead of a dedicated server-side sound-pitch payload, the vanilla-aligned local replay path in this repo should use the same shared explosion pitch formula as other explosion-style wind-charge effects.
- Reflected in this repo:
  - `src/main/java/io/github/togar2/pvp/utils/VanillaExplosionMath.java`
    - added a shared helper for the vanilla explosion pitch formula: `(1.0 + (randA - randB) * 0.2) * 0.7`.
  - `src/main/java/io/github/togar2/pvp/entity/projectile/WindChargeProjectile.java`
    - switched the wind-charge burst replay to that shared helper instead of duplicating the math inline.
  - `src/main/java/io/github/togar2/pvp/feature/attack/VanillaAttackFeature.java`
    - corrected `Wind Burst` to use the same vanilla explosion-pitch helper instead of the earlier one-sided `rand * 0.2` approximation.
  - `src/test/java/io/github/togar2/pvp/feature/attack/VanillaAttackFeatureAlignmentTest.java`
  - `src/test/java/io/github/togar2/pvp/entity/projectile/WindChargeProjectileAlignmentTest.java`
    - added regression coverage for the shared explosion pitch helper so both attack-side and projectile-side wind bursts stay locked to the same formula.
- Focused verification run on 2026-06-27:
  - `mvn -q "-Dtest=io.github.togar2.pvp.feature.attack.VanillaAttackFeatureAlignmentTest,io.github.togar2.pvp.entity.projectile.WindChargeProjectileAlignmentTest,org.qoneq.minestom.e2e.CombatSystemE2ETest" test`

## 2026-06-27 Additional Player Fire Tick Cap Note

- Official unobfuscated 1.21.11 server jar re-check against the fresh redownloaded inner jar:
  - `Player.setRemainingFireTicks(int)` clamps the requested fire duration with `Math.min(requested, 1)` while the player's `Abilities.invulnerable` flag is true.
  - this is a player-wide rule, not a lava-only special case, so every fire application path should inherit it.
- Cross-check against the current runtime:
  - Minestom `LivingEntity.setFireTicks(int)` does not apply that vanilla player-specific invulnerability cap on its own.
- Reflected in this repo:
  - `src/main/java/io/github/togar2/pvp/player/VanillaPlayerRules.java`
    - added a small shared helper for the vanilla player fire-tick cap rule.
  - `src/main/java/io/github/togar2/pvp/player/CombatPlayerImpl.java`
    - overrode `setFireTicks(...)` so all fire applications hitting combat players now inherit the vanilla `invulnerable -> max 1 tick` behavior instead of only fluid listeners.
  - `src/test/java/io/github/togar2/pvp/player/CombatPlayerImplAlignmentTest.java`
  - `src/test/java/org/qoneq/minestom/listener/FluidDamageListenerAlignmentTest.java`
    - added regression coverage for the shared fire-tick cap rule and for the lava/fire-block constants that now feed through it.
- Focused verification run on 2026-06-27:
  - `mvn -q "-Dtest=io.github.togar2.pvp.player.CombatPlayerImplAlignmentTest,org.qoneq.minestom.listener.FluidDamageListenerAlignmentTest,org.qoneq.minestom.e2e.CombatSystemE2ETest" test`

## 2026-06-27 Additional Boat Bubble-Column Above Note

- Official unobfuscated 1.21.11 server jar re-check against the fresh redownloaded inner jar:
  - `BubbleColumnBlock.entityInside(...)` still routes open-top bubble columns to `Entity.onAboveBubbleColumn(...)`.
  - `AbstractBoat.onAboveBubbleColumn(boolean dragDown, BlockPos pos)` does not use the generic entity above-bubble acceleration immediately.
  - instead, vanilla boats remember the bubble direction, keep a `bubbleTime` countdown of `60` ticks while they remain above the column, and only launch when that timer expires.
  - on expiry:
    - downward bubble columns launch the boat downward with `-0.7` Y velocity and eject passengers.
    - upward bubble columns set Y velocity to `0.6`, or `2.7` when a player passenger is present.
- Reflected in this repo:
  - `src/main/java/org/qoneq/minestom/listener/FluidPhysicsListener.java`
    - replaced the old immediate generic above-bubble launch path for boat/raft entities with a small vanilla-style stateful timer using transient entity tags.
    - preserved the already-correct generic above/inside bubble rules for non-boat entities.
    - kept the boat change narrowly scoped to the open-top `ABOVE` path, which is the branch confirmed by the fresh 1.21.11 jar.
  - `src/test/java/org/qoneq/minestom/listener/FluidPhysicsListenerAlignmentTest.java`
    - added regression coverage proving that boats above an upward bubble column do not launch before `60` continuous ticks.
    - added regression coverage proving that downward bubble launches eject passengers and apply the vanilla `-0.7` launch.
- Focused verification run on 2026-06-27:
  - `mvn -q "-Dtest=org.qoneq.minestom.listener.FluidPhysicsListenerAlignmentTest,org.qoneq.minestom.e2e.CombatSystemE2ETest" test`

## 2026-06-27 Additional Bubble-Column Fall-Distance Scope Re-Check

- Official unobfuscated 1.21.11 server jar re-check against the fresh redownloaded inner jar:
  - `Entity.handleOnInsideBubbleColumn(...)` calls `resetFallDistance()` on the base `Entity` path, not only on `LivingEntity`.
  - that means the inside-bubble fall-distance clear is entity-wide behavior, even though fall damage is mainly relevant to living entities.
- Reflected in this repo:
  - `src/main/java/org/qoneq/minestom/listener/FluidPhysicsListener.java`
    - widened the inside-bubble fall-distance reset helper so it clears the shared `VanillaFallFeature.FALL_DISTANCE` tag for any entity type instead of only `LivingEntity`.
  - `src/test/java/org/qoneq/minestom/listener/FluidPhysicsListenerAlignmentTest.java`
    - added regression coverage for both a living entity and a non-living boat entity so the scope stays aligned with the vanilla base-entity rule.
- Focused verification run on 2026-06-27:
  - `mvn -q "-Dtest=org.qoneq.minestom.listener.FluidPhysicsListenerAlignmentTest,org.qoneq.minestom.listener.DrowningListenerAlignmentTest,org.qoneq.minestom.util.FluidSimulationTest,org.qoneq.minestom.e2e.CombatSystemE2ETest" test`

## 2026-06-27 Additional Bubble-Column Above Particle Note

- Official unobfuscated 1.21.11 server jar re-check against the fresh redownloaded inner jar:
  - base `Entity.handleOnAboveBubbleColumn(...)` does two things every tick:
    - applies the above-bubble Y velocity rule, and
    - calls `sendBubbleColumnParticles(level, pos)`.
  - the particle helper emits two `SPLASH` particles from the bubble-column block top:
    - `x = blockX + randomDouble`
    - `y = blockY + 1`
    - `z = blockZ + randomDouble`
- Reflected in this repo:
  - `src/main/java/org/qoneq/minestom/listener/FluidPhysicsListener.java`
    - the non-boat `ABOVE` bubble-column path now remembers the selected bubble-column block position and emits the matching per-tick splash particles to viewers after applying the vanilla velocity change.
    - kept the boat path separate, because official `AbstractBoat.onAboveBubbleColumn(...)` overrides the generic entity behavior.
  - `src/test/java/org/qoneq/minestom/listener/FluidPhysicsListenerAlignmentTest.java`
    - added regression coverage for the official bubble-column top particle-position formula.
- Focused verification run on 2026-06-27:
  - `mvn -q "-Dtest=org.qoneq.minestom.listener.FluidPhysicsListenerAlignmentTest,org.qoneq.minestom.listener.DrowningListenerAlignmentTest,org.qoneq.minestom.util.FluidSimulationTest,org.qoneq.minestom.e2e.CombatSystemE2ETest" test`

## 2026-06-27 Additional Boat Bubble-Column Splash Note

- Official unobfuscated 1.21.11 server jar re-check against the fresh redownloaded inner jar:
  - `AbstractBoat.onAboveBubbleColumn(...)` adds a second small effect layer beyond the 60-tick launch timer.
  - while the boat is not underwater, vanilla rolls `random.nextInt(100) == 0` each tick.
  - on success it:
    - plays `getSwimSplashSound()` which resolves to base `Entity.getSwimSplashSound() -> GENERIC_SPLASH`,
    - at volume `1.0F`,
    - with pitch `0.8F + random.nextFloat() * 0.4F`,
    - and emits one `SPLASH` particle at `(boatX + randFloat, boatY + 0.7, boatZ + randFloat)`.
- Reflected in this repo:
  - `src/main/java/org/qoneq/minestom/listener/FluidPhysicsListener.java`
    - the boat `ABOVE` bubble-column path now also emits the vanilla one-percent splash packet pair before the timer-driven launch logic runs.
    - extracted tiny helpers for the chance gate, pitch formula, and particle-position rule so the new parity point stays easy to regress.
  - `src/test/java/org/qoneq/minestom/listener/FluidPhysicsListenerAlignmentTest.java`
    - added focused checks for the one-percent gate, the splash pitch formula, and the boat splash particle offset rule.
- Focused verification run on 2026-06-27:
  - `mvn -q "-Dtest=org.qoneq.minestom.listener.FluidPhysicsListenerAlignmentTest,org.qoneq.minestom.listener.DrowningListenerAlignmentTest,org.qoneq.minestom.util.FluidSimulationTest,org.qoneq.minestom.e2e.CombatSystemE2ETest" test`

## 2026-06-27 Additional Drowning Scope + Underwater-Breathing Tag Note

- Official unobfuscated 1.21.11 server jar re-check against the fresh redownloaded inner jar:
  - the air-supply branch lives on base `LivingEntity`, not only on `Player`.
  - vanilla underwater air loss requires all of the following:
    - eye submerged in water,
    - eye block not a bubble column,
    - `canBreatheUnderwater()` is false,
    - `MobEffectUtil.hasWaterBreathing(...)` is false,
    - and for players only, `Abilities.invulnerable` is false.
  - fresh `data/minecraft/tags/entity_type/can_breathe_under_water.json` confirms that this tag is broader than fish-only and includes:
    - `#minecraft:undead`
    - `axolotl`, `frog`, `guardian`, `elder_guardian`, `turtle`, `glow_squid`, `cod`, `pufferfish`, `salmon`, `squid`, `tropical_fish`, `tadpole`, `nautilus`
    - plus non-living entries such as `armor_stand` and `copper_golem`
  - vanilla `decreaseAirSupply(...)` reads the `oxygen_bonus` attribute instead of directly reading helmet enchantment state.
- Reflected in this repo:
  - `src/main/java/org/qoneq/minestom/listener/DrowningListener.java`
    - widened the air-supply tick path from players-only to all living entities, while still keeping the player invulnerability exception player-specific.
    - switched underwater air loss to use the vanilla-style `can_breathe_under_water` entity-type gate and the `oxygen_bonus` attribute.
    - kept the already-verified `BREATH_OF_THE_NAUTILUS` restore/suppress rules intact across both players and non-player living entities.
  - `src/main/java/io/github/togar2/pvp/utils/FluidUtil.java`
    - widened eye-in-fluid and touching-water helpers from `Player` to `Entity` so the same fluid geometry rules can be reused for non-player living entities without duplicating math.
  - `src/test/java/org/qoneq/minestom/listener/DrowningListenerAlignmentTest.java`
    - expanded regression coverage for the widened `shouldConsumeAir(...)` gate and for representative `can_breathe_under_water` tag members/non-members.
- Focused verification run on 2026-06-27:
  - `mvn -q "-Dtest=org.qoneq.minestom.listener.DrowningListenerAlignmentTest,org.qoneq.minestom.listener.FluidPhysicsListenerAlignmentTest,org.qoneq.minestom.util.FluidSimulationTest,org.qoneq.minestom.e2e.CombatSystemE2ETest" test`

## 2026-06-27 Additional Bubble-Column SPLASH GameEvent Runtime Note

- Official unobfuscated 1.21.11 server jar re-check against the fresh redownloaded inner jar:
  - both base `Entity.handleOnAboveBubbleColumn(...)` and `AbstractBoat.onAboveBubbleColumn(...)` emit `GameEvent.SPLASH` on the vanilla server path.
- Cross-check against the current runtime:
  - Minestom 2026.04.13-1.21.11 exposes the `GameEvent` registry types, but the current public `Instance` / `Entity` runtime API available in this repo does not expose a matching world-side emission method analogous to vanilla `Level.gameEvent(...)`.
- Current repo decision:
  - the packet-visible parity points that affect direct player feel here are now implemented:
    - above/inside bubble-column velocity split,
    - inside-bubble fall-distance reset,
    - generic above-bubble particles,
    - boat 60-tick above-bubble launch timing,
    - boat above-bubble splash sound/particle chance.
  - `GameEvent.SPLASH` remains a documented runtime-gap item until the underlying Minestom API exposes a public emission path we can call from gameplay code.

## 2026-06-27 Additional Firework Rocket Block-Hit Explosion Note

- Official unobfuscated 1.21.11 server jar re-check against the fresh redownloaded inner jar:
  - `FireworkRocketEntity.onHitEntity(...)` explodes on the server unconditionally after an entity hit.
  - `FireworkRocketEntity.onHitBlock(...)` is different:
    - it first applies the block's `entityInside(...)` hook,
    - then only explodes when `hasExplosion()` is true,
    - so a crossbow-fired rocket with an empty `FIREWORKS.explosions()` list does not discard itself just because it touched a block.
  - `FireworkRocketEntity.tick()` also does not switch the rocket into an "embedded projectile" state on that branch; the rocket keeps its movement instead of becoming a stuck entity.
- Reflected in this repo:
  - `src/main/java/io/github/togar2/pvp/entity/projectile/FireworkRocketProjectile.java`
    - restored the vanilla-style block-hit gate in `onStuck()`: block impact only explodes/removes the rocket when the item actually has explosion payload entries.
    - kept entity-hit rockets exploding immediately, matching `onHitEntity(...)`.
    - when the rocket has no explosion payload, it now explicitly undoes the generic Minestom-style stuck-projectile state and restores pre-collision velocity so runtime behavior stays aligned with the vanilla non-embedded branch.
  - `src/test/java/io/github/togar2/pvp/feature/projectile/VanillaProjectileFeatureAlignmentTest.java`
    - added focused regression coverage for both branches:
      - no explosion payload -> block hit does not explode/remove,
      - explosion payload present -> block hit explodes/removes.
- Focused verification run on 2026-06-27:
  - `mvn -q "-Dtest=io.github.togar2.pvp.feature.projectile.VanillaProjectileFeatureAlignmentTest,org.qoneq.minestom.e2e.CombatSystemE2ETest" test`

## 2026-06-27 Additional Firework Rocket Damage Sample-Height Note

- Official unobfuscated 1.21.11 server jar re-check against the fresh redownloaded inner jar:
  - `FireworkRocketEntity.dealExplosionDamage(...)` does not ray-check only to entity feet.
  - for each nearby living target, vanilla tries two sample points:
    - `entity.getY(0.0)` and
    - `entity.getY(0.5)`
  - base `Entity.getY(double)` is `position.y + getBbHeight() * factor`, so the upper sample is at half the entity bounding-box height, not a flat `+0.5` world offset.
- Reflected in this repo:
  - `src/main/java/io/github/togar2/pvp/entity/projectile/FireworkRocketProjectile.java`
    - corrected the firework explosion LOS sample helper to use `boundingBox.height() * factor`, matching vanilla `getY(0.5)`.
    - exposed the helper explicitly so the height rule stays regression-testable.
  - `src/test/java/io/github/togar2/pvp/feature/projectile/VanillaProjectileFeatureAlignmentTest.java`
    - added a focused check proving the upper sample uses half the target bounding-box height rather than a hardcoded `0.5` offset.
- Focused verification run on 2026-06-27:
  - `mvn -q "-Dtest=io.github.togar2.pvp.feature.projectile.VanillaProjectileFeatureAlignmentTest,org.qoneq.minestom.e2e.CombatSystemE2ETest" test`

## 2026-06-27 Additional AreaEffectCloud + Lingering Potion Engine Note

- Fresh official source verification:
  - downloaded `.scratch/minecraft-server-1.21.11.official.jar` directly from the Mojang Piston manifest.
  - official SHA-1 and local SHA-1 both equal `64bb6d763bed0a9f1d632ec347938594144943ed`.
  - named bytecode comparisons for `ThrownLingeringPotion` and `AreaEffectCloud` were cross-checked against the fresh redownloaded inner/unobfuscated working jars.
- Official 1.21.11 behavior re-checked:
  - `ThrownLingeringPotion.onHitAsPotion(...)` creates an `AreaEffectCloud` at the impact position.
  - vanilla cloud defaults are radius `3.0F`, height `0.5F`, duration `600`, wait time `10`, reapplication delay `20`, radius-on-use `-0.5F`, and radius-per-tick `-radius / duration`.
  - `AreaEffectCloud.setRadius(...)` clamps radius to `[0, 32]` and radius metadata updates refresh the server dimensions to width/depth `radius * 2` and height `0.5`.
  - `AreaEffectCloud.serverTick(...)` expires when `tickCount - waitTime >= duration`, skips while waiting, applies radius-per-tick before the 5-tick effect pass, and applies effects only every 5 ticks.
  - vanilla lingering clouds do not exclude their owner from effect candidates; owner is passed as the attacker/source owner for instant effects.
- Reflected in this repo:
  - `src/main/java/io/github/togar2/pvp/entity/AreaEffectCloud.java`
    - synchronized cloud radius metadata with the server-side bounding box.
    - set cloud physics off/no-gravity like vanilla's no-physics cloud behavior.
    - corrected candidate filtering to require both vanilla-style cloud bounding-box intersection and 2D radius distance.
    - removed the non-vanilla owner-self exclusion while preserving `CombatTargetFilter` isolation checks.
    - registered affected entities before applying effects, matching vanilla's victim-map ordering.
    - protected infinite-duration clouds from `durationOnUse` mutation.
  - `src/main/java/io/github/togar2/pvp/entity/projectile/ThrownPotion.java`
    - lingering cloud creation now passes any living shooter as owner, not only online players by UUID.
    - lingering cloud radius-per-tick now uses the shared vanilla formula helper.
  - `src/main/java/io/github/togar2/pvp/feature/tracking/VanillaDeathMessageFeature.java`
  - `src/main/java/io/github/togar2/pvp/feature/food/VanillaExhaustionFeature.java`
  - `src/main/java/io/github/togar2/pvp/feature/cooldown/VanillaItemCooldownFeature.java`
  - `src/main/java/io/github/togar2/pvp/feature/food/VanillaRegenerationFeature.java`
    - added lazy tag guards for combat manager, exhaustion, item cooldown map, and starvation ticks.
    - these guards restore the same defaults as feature player-init and do not intentionally change hunger/control policy; they prevent event-order NPEs and test-order dependent behavior.
  - `src/test/java/io/github/togar2/pvp/entity/AreaEffectCloudAlignmentTest.java`
    - added focused coverage for lingering defaults, radius/bounding-box synchronization, server tick gates, cloud candidate geometry, and owner-self lingering application.
- Policy note:
  - water-potion block dousing still remains blocked on user confirmation because vanilla mutates nearby fire/candles/campfires and may conflict with map protection.
- Focused verification run on 2026-06-27:
  - `mvn -q "-Dtest=io.github.togar2.pvp.entity.AreaEffectCloudAlignmentTest,io.github.togar2.pvp.entity.projectile.ThrownPotionAlignmentTest,io.github.togar2.pvp.entity.projectile.ThrownEnderpearlAlignmentTest,io.github.togar2.pvp.entity.projectile.AbstractArrowAlignmentTest,io.github.togar2.pvp.entity.projectile.WindChargeProjectileAlignmentTest,io.github.togar2.pvp.entity.projectile.ThrownExperienceBottleAlignmentTest,org.qoneq.minestom.e2e.CombatSystemE2ETest" test`

## 2026-06-29 Additional Fluid Physics + Fire Contact Reverify Note

- Fresh official source verification:
  - kept the 1.21.11 baseline on the freshly downloaded Mojang server jar and the redownloaded named inner jar.
  - re-checked `FlowingFluid`, `WaterFluid`, `LavaFluid`, `Entity`, `LivingEntity`, `ItemEntity`, `ExperienceOrb`, `BubbleColumnBlock`, `MagmaBlock`, `BaseFireBlock`, and `SoulSandBlock` bytecode from the fresh 1.21.11 reference set.
- Official behavior re-checked:
  - `Entity.updateFluidHeightAndDoFluidPushing(...)` deflates the entity AABB by `0.001`, scans matching fluid blocks once, tracks max fluid depth, scales shallow flow vectors while fluid depth is below `0.4`, averages by sample count, normalizes for non-player entities, then applies the fluid push scale (`water=0.014`, slow lava=`0.0023333333333333335`, fast lava=`0.007`).
  - vanilla's small-motion nudge thresholds are `0.003` velocity and `0.0045000000000000005` push length before runtime velocity-unit scaling.
  - `ItemEntity` applies water/lava float movement only when the relevant fluid height is greater than `0.10000000149011612`.
  - `ExperienceOrb` uses eye-in-water for underwater movement but uses its block position for lava random-bounce movement.
  - `BaseFireBlock.fireIgnite(...)` calls `igniteForSeconds(8.0F)`, so fire/soul-fire contact refreshes to `160` fire ticks, not `8`.
  - `BubbleColumnBlock.updateColumn(...)` propagates an existing bubble-column state's drag value upward, not only soul-sand/magma base states.
- Reflected in this repo:
  - `src/main/java/org/qoneq/minestom/listener/FluidPhysicsListener.java`
    - removed the two pre-scan `FluidUtil.getFluidHeight(...)` calls from the hot non-player fluid-physics path and uses the single block scan for both contact detection and force calculation.
    - aligned fluid push accumulation with the official shallow-depth scaling, sample averaging, non-player normalization, velocity threshold, and minimum-push threshold order.
    - changed XP orb lava detection to block-position lava and XP underwater movement to eye-in-water, matching vanilla's two separate gates.
  - `src/main/java/io/github/togar2/pvp/utils/FluidUtil.java`
    - changed `isEyeInFluid(...)` to integer block lookups instead of allocating an intermediate eye `Point` every tick.
  - `src/main/java/org/qoneq/minestom/listener/FluidDamageListener.java`
    - corrected fire/soul-fire contact ignition duration from `8` ticks to vanilla's `160` ticks.
    - kept block fire spread/random-tick world mutation untouched to avoid map-protection policy changes.
  - `src/main/java/org/qoneq/minestom/util/BubbleColumnHandler.java`
    - allows an existing bubble column to act as the below-state source for upward propagation and preserves its `drag` property.
  - `src/test/java/org/qoneq/minestom/listener/FluidPhysicsListenerAlignmentTest.java`
    - added regression checks for vanilla fluid-push normalization/scaling and XP orb block-position lava detection.
  - `src/test/java/org/qoneq/minestom/listener/FluidDamageListenerAlignmentTest.java`
    - updated fire-contact ignition expectations to `160` ticks.
  - `src/test/java/org/qoneq/minestom/util/FluidSimulationTest.java`
    - added bubble-column drag propagation coverage.
- Focused verification run on 2026-06-29:
  - `mvn -q "-Dtest=org.qoneq.minestom.listener.FluidPhysicsListenerAlignmentTest,org.qoneq.minestom.listener.FluidDamageListenerAlignmentTest,org.qoneq.minestom.listener.DrowningListenerAlignmentTest,org.qoneq.minestom.util.FluidSimulationTest,io.github.togar2.pvp.utils.FluidUtilAlignmentTest" test`

## 2026-06-29 Additional Combat Cooldown + CombatTracker Reverify Note

- Fresh official source verification:
  - re-checked `LivingEntity`, `Player`, `CombatTracker`, `CombatEntry`, `ServerGamePacketListenerImpl`, `CombatRules`, and `MaceItem` bytecode from the fresh 1.21.11 reference set.
- Official behavior re-checked:
  - `LivingEntity.hurtServer(...)` sets raw `invulnerableTime` to `20`, `hurtDuration/hurtTime` to `10`, and only uses the damage cooldown branch while remaining invulnerability time is greater than `10`.
  - extra damage inside that active cooldown window applies only the amount above `lastHurt`, silently and without resetting the window.
  - `CombatTracker` stores damage/combat timestamps in entity ticks, not wall-clock milliseconds; reset thresholds are `100` ticks outside combat and `300` ticks during combat.
  - the last hurt-by-player memory window is also `100` ticks.
  - `Player.cannotAttackWithItem(...)` checks `minimum_attack_charge` with packet tolerance `+5` ticks and does not use the half-tick damage-scale offset.
- Reflected in this repo:
  - `src/main/java/io/github/togar2/pvp/feature/damage/VanillaDamageFeature.java`
    - exposes the vanilla raw invulnerability value (`20`) separately from the active damage-cooldown threshold (`10`).
    - stores the active cooldown end tick as `aliveTicks + max(0, invulnerabilityTicks - 10)`, preserving the vanilla default 10-tick repeated-hit block while giving `FinalDamageEvent` the vanilla raw value.
  - `src/main/java/io/github/togar2/pvp/events/FinalDamageEvent.java`
    - corrected the event documentation to state that the default is vanilla raw `20` ticks and that full hits resume once remaining invulnerability is `10` or lower.
  - `src/main/java/io/github/togar2/pvp/damage/combat/CombatManager.java`
    - moved combat duration, damage-status reset, combat-status reset, and last-damager expiry from `System.currentTimeMillis()` to player alive ticks.
    - sends the leave-combat packet after the combat end tick is known, so duration is no longer accidentally computed from a stale end time.
  - `src/main/java/io/github/togar2/pvp/feature/cooldown/VanillaAttackCooldownFeature.java`
    - added the vanilla `ATTACK_INDICATOR_TOLERANCE_TICKS = 5` minimum-charge helper.
  - `src/main/java/io/github/togar2/pvp/feature/attack/VanillaAttackFeature.java`
    - uses the vanilla minimum-attack-charge helper when the vanilla cooldown feature is active, while preserving the old interface fallback for custom cooldown implementations.
  - Alignment tests now cover the raw-vs-active invulnerability split, tick-based combat tracker reset windows, last-damager expiry, and minimum-attack-charge tolerance.
- Focused verification run on 2026-06-29:
  - `mvn -q "-Dtest=io.github.togar2.pvp.feature.cooldown.VanillaCombatAlignmentTest,io.github.togar2.pvp.feature.attack.VanillaAttackFeatureAlignmentTest,io.github.togar2.pvp.feature.damage.VanillaDamageFeatureAlignmentTest,io.github.togar2.pvp.damage.combat.CombatManagerAlignmentTest,org.qoneq.minestom.listener.FluidDamageListenerAlignmentTest,org.qoneq.minestom.e2e.CombatSystemE2ETest" test`

## 2026-06-30 Additional Mace Smash Knockback + BlocksAttacks Reverify Note

- Fresh official source verification:
  - re-checked `net.minecraft.world.item.MaceItem` and `net.minecraft.world.item.component.BlocksAttacks` bytecode from the fresh 1.21.11 reference jars.
  - kept the baseline on the Mojang/Piston-downloaded `minecraft-server-1.21.11.official.jar` plus the redownloaded named inner jar for readable class comparisons.
- Official behavior re-checked:
  - `MaceItem.knockback(...)` broadcasts world event `2013` at `target.getOnPos()` with data `750`, then scans living entities in `target.getBoundingBox().inflate(3.5)`.
  - the predicate excludes the attacker, target, spectators, allies, marker armor stands, the target's owned tame animals, entities outside `3.5` blocks from the target, and creative-flying players.
  - knockback power is `(3.5 - offset.length()) * 0.7 * (fallDistance > 5 ? 2 : 1) * (1 - knockbackResistance)`.
  - the push uses the normalized full 3D offset for X/Z but always uses fixed Y `0.7`; zero-length normalized offsets still pass the positive-power gate and therefore receive the vertical push.
  - `BlocksAttacks.blockDelayTicks()` and `BlocksAttacks.disableBlockingForTicks(...)` both use rounded second-to-tick conversion, while blocking item damage uses `floor(base + factor * blockedDamage)` after the threshold check.
- Reflected in this repo:
  - `src/main/java/io/github/togar2/pvp/feature/attack/VanillaAttackFeature.java`
    - extracted mace smash knockback strength/velocity calculation into testable helpers.
    - corrected the zero-offset mace smash edge case so overlapping nearby entities receive the vanilla vertical-only push instead of being skipped.
    - added the vanilla marker-armor-stand exclusion to mace smash knockback, matching the existing sweep-attack predicate.
    - kept isolated-fight `CombatTargetFilter` protection in place as a server policy layer.
  - `src/test/java/io/github/togar2/pvp/feature/attack/VanillaAttackFeatureAlignmentTest.java`
    - added regression coverage for light/heavy mace knockback, knockback-resistance scaling, zero-offset vertical push, full resistance, and out-of-range rejection.
- Focused verification run on 2026-06-30:
  - `mvn -q "-Dtest=io.github.togar2.pvp.feature.attack.VanillaAttackFeatureAlignmentTest,io.github.togar2.pvp.feature.block.VanillaBlockFeatureAlignmentTest,io.github.togar2.pvp.feature.cooldown.VanillaCombatAlignmentTest,org.qoneq.minestom.e2e.CombatSystemE2ETest" test`

## 2026-06-30 Additional Damage Engine Armor Durability + Peaceful Scaling Note

- Fresh official source verification:
  - re-checked `Player.hurtServer(...)`, `LivingEntity.getDamageAfterArmorAbsorb(...)`, `LivingEntity.doHurtEquipment(...)`, `Player.hurtArmor(...)`, and `CombatRules` bytecode from the fresh 1.21.11 reference jars.
  - cross-checked runtime damage-type tags/scaling against Minestom's loaded 1.21.11 registries and the official inner-jar data pack entries.
- Official behavior re-checked:
  - player damage that scales with difficulty becomes `0.0F` on Peaceful, and `Player.hurtServer(...)` returns before entering the normal hurt pipeline when the scaled amount is zero.
  - non-armor-bypassing damage calls `hurtArmor(source, amount)` before armor/toughness reduction.
  - player armor durability is damaged in vanilla slot order `FEET`, `LEGS`, `CHEST`, `HEAD`; in this repo's Minestom slot names, that maps to `BOOTS`, `LEGGINGS`, `CHESTPLATE`, `HELMET`.
  - armor durability damage is `max(1, (int)(damage / 4.0F))` for positive incoming damage.
  - `damages_helmet` damage remains an extra helmet-specific pass before the normal armor-absorb path.
- Reflected in this repo:
  - `src/main/java/io/github/togar2/pvp/feature/damage/VanillaDamageFeature.java`
    - corrected Peaceful difficulty scaling from `-1` to vanilla `0.0F`, letting the existing zero-damage player gate cancel the hit before sound/knockback/invulnerability side effects.
    - added the missing normal armor-durability damage call before armor/protection reduction for all non-armor-bypassing positive damage.
    - uses a static armor slot array to avoid per-hit allocation while preserving vanilla slot order.
  - `src/test/java/io/github/togar2/pvp/feature/damage/VanillaDamageFeatureAlignmentTest.java`
    - added focused tests for difficulty scaling, armor-durability gating, slot order, and actual `handleDamage(...)` calls into `ItemDamageFeature.damageArmor(...)`.
- Focused verification run on 2026-06-30:
  - `mvn -q "-Dtest=io.github.togar2.pvp.feature.damage.VanillaDamageFeatureAlignmentTest,io.github.togar2.pvp.feature.item.VanillaItemDamageFeatureAlignmentTest,io.github.togar2.pvp.feature.armor.VanillaArmorAlignmentTest,io.github.togar2.pvp.damage.DamageTypeInfoTest" test`

## 2026-06-30 Additional Equipment Attribute + Kit Resync Reverify Note

- Fresh official source verification:
  - re-checked `ItemAttributeModifiers`, `LivingEntity`, and the equipment-change attribute lambdas from the fresh 1.21.11 reference jars.
  - cross-checked Minestom 1.21.11 `LivingEntity.updateEquipmentAttributes(...)`, `Player.refreshHeldSlot(...)`, `PlayerInventory.UNSAFE_itemInsert(...)`, and `AttributeInstance.addModifier/removeModifier(...)`.
- Official behavior re-checked:
  - vanilla item component attributes are slot-filtered by `EquipmentSlot`/`EquipmentSlotGroup`.
  - equipment changes remove old component modifiers by modifier id before adding the new stack's matching modifiers.
  - modifier replacement is id-based, so stale custom main-hand modifiers must be removed with the old stack context instead of only clearing the default sword/axe ids.
- Reflected in this repo:
  - `src/main/java/io/github/togar2/pvp/feature/attributes/VanillaEquipmentFeature.java`
    - modern equipment events now defer component attribute mutation to the Minestom/native 1.21.11 path instead of running a duplicate manual modifier loop.
    - legacy compatibility attribute handling remains active only for legacy mode.
    - Elytra flight cancellation on replacing a flying chest slot is preserved.
  - `src/main/java/org/qoneq/minestom/util/PlayerUtils.java`
    - added shared equipment snapshot/refresh helpers that call `player.updateEquipmentAttributes(oldStack, newStack, slot)` for main hand, off hand, and armor slots.
    - `clearEquipment(...)` now removes stale component attributes even on direct server-side inventory/equipment paths.
  - `src/main/java/org/qoneq/minestom/kit/PVPKit.java`
    - kit apply now captures old equipment before clearing and refreshes final equipment attributes after kit/custom-layout application.
    - removed the old main-hand-only `Tool.refreshMainHandAttributes(...)` dependency so custom component modifiers cannot leak when kits are swapped.
  - `src/main/java/io/github/togar2/pvp/enums/Tool.java`
    - removed the unused main-hand refresh helper; old-stack-aware refresh is now centralized in `PlayerUtils`.
  - `src/test/java/io/github/togar2/pvp/feature/attributes/VanillaEquipmentFeatureAlignmentTest.java`
    - added coverage for modern-vs-legacy equipment feature mode, explicit native component refresh after direct inventory mutation, stale custom main-hand modifier removal on kit apply, and main-hand/armor cleanup on `clearEquipment(...)`.
- Focused verification run on 2026-06-30:
  - `mvn -q "-Dtest=io.github.togar2.pvp.feature.attributes.VanillaEquipmentFeatureAlignmentTest,io.github.togar2.pvp.feature.attack.MaceAttributeAlignmentTest,io.github.togar2.pvp.feature.cooldown.VanillaCombatAlignmentTest,org.qoneq.minestom.e2e.KitSystemE2ETest,org.qoneq.minestom.e2e.CombatSystemE2ETest" test`

## 2026-06-30 Additional BlocksAttacks Source-Position + Blocking Item Durability Note

- Fresh official source verification:
  - re-checked `net.minecraft.world.item.component.BlocksAttacks`, `BlocksAttacks$ItemDamageFunction`, `BlocksAttacks$DamageReduction`, `LivingEntity.applyItemBlocking(...)`, and `Player.blockUsingItem(...)` from the freshly downloaded 1.21.11 server/reference jars.
  - extracted and checked the official `data/minecraft/tags/damage_type/is_projectile.json`; its projectile damage ids match the repo's `DamageTypeInfo.projectile(...)` list, so no tag code change was needed.
- Official behavior re-checked:
  - block-delay ticks are `Math.round(blockDelaySeconds * 20.0F)`.
  - disable-blocking ticks are `Math.round(disableSeconds * disableCooldownScale * 20.0F)` when the scaled value is positive, otherwise `0`.
  - blocking angle is resolved from `DamageSource.getSourcePosition()` when present, falling back to the source/direct entity position only when no explicit source position exists.
  - direct `AbstractArrow` hits with pierce level above zero bypass item blocking.
  - `BlocksAttacks.hurtBlockingItem(...)` returns immediately unless the blocking entity is a `Player`; mobs can reduce incoming damage through block components but do not damage the held blocking item in that path.
  - `blockUsingItem(...)` shield-disable behavior is skipped for damage tagged `is_projectile`, and otherwise requires a direct living attacker with positive blocked damage.
- Reflected in this repo:
  - `src/main/java/io/github/togar2/pvp/feature/block/VanillaBlockFeature.java`
    - now chooses the explicit Minestom `Damage.getSourcePosition()` before falling back to source/attacker entity position for blocking-angle checks.
    - keeps the existing pierce/projectile/attacker gates while aligning blocking-item durability to vanilla's player-only `hurtBlockingItem(...)` behavior.
    - retains the already-correct rounded tick conversions for block delay and disable cooldown.
  - `src/test/java/io/github/togar2/pvp/feature/block/VanillaBlockFeatureAlignmentTest.java`
    - added coverage for explicit source-position angle checks, source-position priority over entity position, and player-only blocking-item durability damage.
- Focused verification run on 2026-06-30:
  - `mvn -q "-Dtest=io.github.togar2.pvp.feature.block.VanillaBlockFeatureAlignmentTest,io.github.togar2.pvp.feature.item.VanillaItemDamageFeatureAlignmentTest,io.github.togar2.pvp.feature.damage.VanillaDamageFeatureAlignmentTest,org.qoneq.minestom.e2e.CombatSystemE2ETest" test`

## 2026-06-30 Additional Fluid/Drowning Entity-Tag + Underwater Dismount Note

- Fresh official source verification:
  - extracted `data/minecraft/tags/entity_type/can_breathe_under_water.json`, `undead.json`, `skeletons.json`, `zombies.json`, `aquatic.json`, and `dismounts_underwater.json` from the freshly downloaded 1.21.11 server/reference jars.
  - re-checked `LivingEntity.baseTick(...)`, `LivingEntity.decreaseAirSupply(...)`, `MobEffectUtil.hasWaterBreathing(...)`, `MobEffectUtil.shouldEffectsRefillAirsupply(...)`, `WaterAnimal.isPushedByFluid()`, `AbstractNautilus.isPushedByFluid()`, `Frog.isPushedByFluid()`, `Axolotl.isPushedByFluid()`, `Turtle.isPushedByFluid()`, `Drowned.isPushedByFluid()`, and `AbstractArrow.isPushedByFluid()` from the fresh jars.
- Official behavior re-checked:
  - underwater breath immunity is tag-driven by `can_breathe_under_water`, including `#undead`, `armor_stand`, `copper_golem`, `nautilus`, and the normal aquatic fish/squid/turtle/frog/guardian entries.
  - 1.21.11 undead expansion brings `camel_husk`, `parched`, and `zombie_nautilus` into the underwater-breathing set through nested tags.
  - `blaze` and `breeze` are not in `can_breathe_under_water`; they should not receive generic drowning immunity from this path.
  - air restoration outside water or in a bubble column bypasses `MobEffectUtil.shouldEffectsRefillAirsupply(...)`; that effect gate is only used while eyes are in water, not in a bubble column, and air consumption was prevented by breathing/effect/invulnerability.
  - passengers whose vehicle entity type is in `dismounts_underwater` are dismounted when their eyes are in water.
  - `AbstractNautilus.isPushedByFluid()` returns false, so both `nautilus` and `zombie_nautilus` should be fluid-push immune.
- Reflected in this repo:
  - `src/main/java/org/qoneq/minestom/listener/DrowningListener.java`
    - aligned `canBreatheUnderwater(...)` with the official nested entity-type tags, adding `armor_stand`, `camel_husk`, `copper_golem`, `parched`, and `zombie_nautilus`, and removing non-tagged `blaze`/`breeze`.
    - split air restoration into the vanilla land/bubble-column/effect-gated underwater cases.
    - added vanilla `dismounts_underwater` handling for tagged vehicles.
  - `src/main/java/org/qoneq/minestom/listener/FluidPhysicsListener.java`
    - added `zombie_nautilus` to the always fluid-push-immune nautilus path.
  - `src/test/java/org/qoneq/minestom/listener/DrowningListenerAlignmentTest.java` and `src/test/java/org/qoneq/minestom/listener/FluidPhysicsListenerAlignmentTest.java`
    - added coverage for the updated entity-type tags, air restoration gates, underwater dismount examples, and `zombie_nautilus` push immunity.
- Focused verification run on 2026-06-30:
  - `mvn -q "-Dtest=org.qoneq.minestom.listener.DrowningListenerAlignmentTest,org.qoneq.minestom.listener.FluidPhysicsListenerAlignmentTest,org.qoneq.minestom.listener.FluidDamageListenerAlignmentTest,io.github.togar2.pvp.utils.FluidUtilAlignmentTest,org.qoneq.minestom.util.FluidSimulationTest" test`

## 2026-06-30 Additional Player.attack CannotAttack + Knockback Strength Note

- Fresh official source verification:
  - re-checked `Player.attack(...)`, `Player.cannotAttack(...)`, `Player.deflectProjectile(...)`, `Player.canCriticalAttack(...)`, `Player.isSweepAttack(...)`, `Player.causeExtraKnockback(...)`, `LivingEntity.knockback(...)`, `EnchantmentHelper.modifyKnockback(...)`, `MaceItem`, and the official `data/minecraft/enchantment/knockback.json` from the fresh 1.21.11 server/reference jars.
  - extracted `data/minecraft/tags/entity_type/redirectable_projectile.json` and `data/minecraft/tags/item/swords.json` for the same pass.
- Official behavior re-checked:
  - `Player.attack(...)` calls `cannotAttack(target)` before `onAttack()`, projectile deflection, cooldown reset, sounds, custom attack effects, damage, and lunge handling.
  - `cannotAttack(...)` returns true when `!target.isAttackable()` or `target.skipAttackInteraction(player)`.
  - `ItemEntity` and `ExperienceOrb` override `isAttackable()` to false, so meleeing them must not consume attack cooldown or enter the combat event/damage path.
  - `Interaction.skipAttackInteraction(player)` records the attack and returns `!response`; Minestom exposes the response bit but not the vanilla attack-record side channel.
  - `knockback.json` contributes `+1.0` knockback strength per enchantment level through `EnchantmentHelper.modifyKnockback(...)`.
  - sprint knockback adds `+0.5F` after enchantment knockback; `LivingEntity.knockback(strength, ...)` uses that strength directly before resistance and velocity scaling.
- Reflected in this repo:
  - `src/main/java/io/github/togar2/pvp/feature/attack/VanillaAttackFeature.java`
    - added the vanilla `cannotAttack(...)` gate ahead of the whole attack pipeline.
    - blocks official non-attackable `item` and `experience_orb` targets before cooldown/events/sounds.
    - mirrors `Interaction(response=false)` attack skipping while documenting the missing vanilla attack-record side channel.
    - computes 1.21.11 attack knockback as `knockbackLevel + (sprint ? 0.5 : 0.0)` instead of the old `0.5 * (level + sprint)` behavior.
  - `src/main/java/io/github/togar2/pvp/feature/knockback/KnockbackFeature.java` and `src/main/java/io/github/togar2/pvp/feature/knockback/VanillaKnockbackFeature.java`
    - changed attack knockback from integer level units to vanilla strength units.
    - scales the configurable extra-knockback base so the default `0.5` sprint bonus remains identical while Knockback I/II now reach vanilla strength.
  - `src/main/java/io/github/togar2/pvp/feature/attack/AttackValues.java`
    - carries final attack knockback as a `double` strength.
  - `src/test/java/io/github/togar2/pvp/feature/attack/VanillaAttackFeatureAlignmentTest.java` and `src/test/java/io/github/togar2/pvp/feature/knockback/VanillaKnockbackAlignmentTest.java`
    - added coverage for `cannotAttack` entity gates, `Interaction` response skipping, vanilla attack-knockback strength values, and the default settings scale.
- Focused verification run on 2026-06-30:
  - `mvn -q "-Dtest=io.github.togar2.pvp.feature.attack.VanillaAttackFeatureAlignmentTest,io.github.togar2.pvp.feature.attack.VanillaCriticalFeatureAlignmentTest,io.github.togar2.pvp.feature.attack.VanillaSweepingFeatureAlignmentTest,io.github.togar2.pvp.feature.knockback.VanillaKnockbackAlignmentTest,io.github.togar2.pvp.feature.cooldown.VanillaCombatAlignmentTest,org.qoneq.minestom.e2e.CombatSystemE2ETest" test`

## 2026-06-30 Additional Potion Applicability + Lingering Cloud Consumption Note

- Fresh official source verification:
  - re-checked `LivingEntity.canBeAffected(...)`, `LivingEntity.isAffectedByPotions()`, `ArmorStand.isAffectedByPotions()`, `AreaEffectCloud.serverTick(...)`, `ThrownSplashPotion.onHitAsPotion(...)`, `ThrownLingeringPotion.onHitAsPotion(...)`, and `FireworkRocketEntity.isAttackable()` from the fresh 1.21.11 reference jars.
  - extracted official `data/minecraft/tags/entity_type/immune_to_infested.json`, `immune_to_oozing.json`, `ignores_poison_and_regen.json`, `undead.json`, `skeletons.json`, and `zombies.json` from the fresh inner server jar.
- Official behavior re-checked:
  - `immune_to_infested` contains `silverfish`; `immune_to_oozing` contains `slime`.
  - `ignores_poison_and_regen` expands through `#undead`; in 1.21.11 that includes `bogged`, `parched`, `camel_husk`, and `zombie_nautilus`.
  - undead entities reject `poison` and `regeneration`, but still accept instant health/damage effects, which are handled by the normal undead inversion logic.
  - lingering clouds register a victim and consume `radiusOnUse`/`durationOnUse` only when at least one carried effect can affect that victim.
  - armor stands report `isAffectedByPotions() == false`, so splash/lingering potion effects should skip them.
  - firework rockets report `isAttackable() == false`, so player melee must stop at the top `cannotAttack` gate.
- Reflected in this repo:
  - `src/main/java/io/github/togar2/pvp/feature/effect/VanillaEffectFeature.java`
    - added the official potion-applicability gates for `infested`, `oozing`, `poison`, and `regeneration`.
    - applies those gates consistently to tipped arrows, splash potions, and lingering clouds.
    - added a shared 1.21.11 undead entity-type helper based on the extracted nested tags.
  - `src/main/java/io/github/togar2/pvp/entity/AreaEffectCloud.java`
    - now checks whether a candidate has at least one applicable effect before adding it to the victim delay map or consuming cloud radius/duration.
  - `src/main/java/io/github/togar2/pvp/enchantment/EntityGroup.java`
    - added the 1.21.11 undead expansion (`bogged`, `parched`, `camel_husk`, `zombie_nautilus`) so Smite-style grouping and instant-effect undead inversion stay aligned with the official tags.
  - `src/main/java/io/github/togar2/pvp/feature/attack/VanillaAttackFeature.java`
    - added `firework_rocket` to the official non-attackable top-level melee gate.
  - `src/test/java/io/github/togar2/pvp/feature/effect/VanillaEffectFeatureAlignmentTest.java`, `src/test/java/io/github/togar2/pvp/entity/AreaEffectCloudAlignmentTest.java`, and `src/test/java/io/github/togar2/pvp/feature/attack/VanillaAttackFeatureAlignmentTest.java`
    - added coverage for the official potion immunity tags, new undead expansion, lingering cloud no-consumption behavior for fully rejected effects, and firework non-attackability.
- Focused verification run on 2026-06-30:
  - `mvn -q "-Dtest=io.github.togar2.pvp.feature.effect.VanillaEffectFeatureAlignmentTest,io.github.togar2.pvp.entity.AreaEffectCloudAlignmentTest,io.github.togar2.pvp.entity.projectile.ThrownPotionAlignmentTest,io.github.togar2.pvp.feature.attack.VanillaAttackFeatureAlignmentTest,io.github.togar2.pvp.feature.projectile.VanillaProjectileFeatureAlignmentTest" test`

## 2026-06-30 Additional Explosion DamageSource + Runtime Supplier Note

- Fresh official source verification:
  - re-checked `ServerExplosion`, `DamageSources.explosion(...)`, `DamageSources.badRespawnPointExplosion(...)`, `DamageSource.getSourcePosition()`, and `ExplosionDamageCalculator` from the fresh 1.21.11 reference jars.
  - cross-checked Minestom `Damage` constructor field order as `(type, source, attacker, sourcePosition, amount)`.
- Official behavior re-checked:
  - `DamageSources.explosion(direct, causing)` uses `player_explosion` only when both the direct and causing entities are present; no-cause explosions use plain `explosion`.
  - bad respawn point explosions use the dedicated `bad_respawn_point` damage type.
  - explosion damage source position must resolve to the explosion center for positional checks in this Minestom bridge, especially shield/block-angle handling.
  - `ExplosionDamageCalculator.getBlockExplosionResistance(...)` uses `max(blockResistance, fluidResistance)` and returns empty only for air with empty fluid.
- Reflected in this repo:
  - `src/main/java/io/github/togar2/pvp/feature/explosion/VanillaExplosionSupplier.java`
    - added `createExplosionDamageTemplate(...)` so no-cause explosions use `DamageType.EXPLOSION`, caused explosions use `DamageType.PLAYER_EXPLOSION`, and anchors use `DamageType.BAD_RESPAWN_POINT`.
    - fixed `copyExplosionDamage(...)` to preserve Minestom `source` and `attacker` order instead of swapping them.
    - now creates a fresh per-victim `Damage` object with the explosion center as `sourcePosition` instead of mutating and reusing the event template damage object.
  - `src/main/java/org/qoneq/minestom/combat/Vanilla121ExplosionSupplier.java`
    - the actual runtime supplier now uses the same canonical `copyExplosionDamage(...)` path for per-victim damage source position/order.
    - block ray attenuation now reuses the canonical `getBlastResistance(...)` and `attenuateExplosionRayStrength(...)` helpers, keeping liquid/waterlogged resistance behavior aligned with the togar2 supplier and avoiding duplicated constants.
  - `src/test/java/io/github/togar2/pvp/feature/explosion/VanillaExplosionSupplierAlignmentTest.java`
    - added coverage for source/attacker preservation and official explosion damage-type selection.
  - `src/test/java/io/github/togar2/pvp/feature/explosion/VanillaExplosionSupplierBlockDestructionTest.java`
    - added coverage that the runtime `Vanilla121ExplosionSupplier` keeps water blocks out of the destroyed-block set while still destroying exposed low-resistance blocks.
- Focused verification run on 2026-06-30:
  - `mvn -q "-Dtest=io.github.togar2.pvp.feature.explosion.VanillaExplosionSupplierAlignmentTest,io.github.togar2.pvp.feature.explosion.VanillaExplosionSupplierBlockDestructionTest,io.github.togar2.pvp.entity.explosion.CrystalEntityAlignmentTest,io.github.togar2.pvp.feature.block.VanillaBlockFeatureAlignmentTest,org.qoneq.minestom.e2e.CombatSystemE2ETest" test`

## 2026-06-30 Additional Fluid Amount + Lava Solidification Note

- Fresh official source verification:
  - re-checked `FlowingFluid`, `WaterFluid`, `LavaFluid`, `LiquidBlock`, and `BubbleColumnBlock` from the fresh 1.21.11 reference jars.
  - specifically compared `FlowingFluid.getNewLiquid(...)`, `FlowingFluid.getOwnHeight(...)`, `FlowingFluid.getLegacyLevel(...)`, `FlowingFluid.canHoldAnyFluid(...)`, `LavaFluid.spreadTo(...)`, and `LiquidBlock.shouldSpreadLiquid(...)`.
- Official behavior re-checked:
  - legacy falling-fluid levels are not all full height: `level=8..15` maps back to amount `8..1`, and `getOwnHeight()` is `amount / 9.0F`.
  - `getNewLiquid(...)` works from neighboring fluid amount, not from a special-case "ignore falling fluid" rule.
  - liquid replacement excludes doors, signs, ladder, sugar cane, bubble columns, nether/end portals, end gateways, and structure void, while ordinary non-solid replaceables such as torches can be displaced by fluid.
  - lava next to water solidifies at the lava block itself (`source -> obsidian`, flowing -> cobblestone); lava falling down into water creates stone at the water target.
  - basalt checks the same five `LiquidBlock.POSSIBLE_FLOW_DIRECTIONS` neighbor positions, which includes blue ice above the lava position when soul soil is below.
- Reflected in this repo:
  - `src/main/java/io/github/togar2/pvp/utils/FluidUtil.java`
    - decodes falling legacy levels `8..15` to vanilla amounts `8..1` before height checks.
  - `src/main/java/org/qoneq/minestom/util/FluidFlowVectorCalculator.java`
    - uses the same falling-level amount mapping for flow-vector height differences.
  - `src/main/java/org/qoneq/minestom/util/FluidSimulation.java`
    - rewrote new-liquid recomputation around vanilla amount semantics.
    - adds the official no-replace blacklist for `canHoldAnyFluid` examples instead of only relying on Minestom `isReplaceable`.
    - solidifies lava from adjacent/above water at the lava position before spreading, while preserving the downward lava-into-water stone case.
    - extends basalt creation to include blue ice above the lava position, matching `LiquidBlock.POSSIBLE_FLOW_DIRECTIONS`.
  - `src/test/java/io/github/togar2/pvp/utils/FluidUtilAlignmentTest.java`
    - added coverage for falling legacy-level amount/height decoding.
  - `src/test/java/org/qoneq/minestom/util/FluidSimulationTest.java`
    - added coverage for lava-position solidification, blue-ice-above basalt creation, and the vanilla fluid replacement blacklist examples.
- Focused verification run on 2026-06-30:
  - `mvn -q "-Dtest=org.qoneq.minestom.util.FluidSimulationTest,io.github.togar2.pvp.utils.FluidUtilAlignmentTest,org.qoneq.minestom.listener.FluidPhysicsListenerAlignmentTest,org.qoneq.minestom.listener.DrowningListenerAlignmentTest,org.qoneq.minestom.listener.FluidDamageListenerAlignmentTest" test`
