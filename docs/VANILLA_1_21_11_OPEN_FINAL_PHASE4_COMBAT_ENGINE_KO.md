# Vanilla 1.21.11 Open Final Phase 4 - Combat Engine

## 기준 소스

- Mojang 공식 version manifest: https://piston-meta.mojang.com/mc/game/version_manifest_v2.json
- Mojang 공식 1.21.11 version JSON: https://piston-meta.mojang.com/v1/packages/e80b2fd4510abc6373058c3d96860009079e68c8/1.21.11.json
- Fabric Yarn 공식 Maven index: https://maven.fabricmc.net/net/fabricmc/yarn/
- Fabric Yarn 1.21.11+build.6 v2 jar: https://maven.fabricmc.net/net/fabricmc/yarn/1.21.11%2Bbuild.6/yarn-1.21.11%2Bbuild.6-v2.jar
- 로컬 공식 아티팩트:
  - `.scratch/vanilla-1.21.11-open-final-phase1/server.jar`
  - `.scratch/vanilla-1.21.11-open-final-phase1/server_mappings.txt`
  - `.scratch/vanilla-1.21.11-open-final-phase2/decompiled/data/minecraft/enchantment/*.json`
  - `.scratch/vanilla-1.21.11-open-final-phase2/decompiled/data/minecraft/tags/damage_type/*.json`

## 재검증 범위

- `LivingEntity` 피해 처리 흐름, armor/toughness/resistance/enchantment 적용 순서
- `CombatRules`, armor EPF cap, Breach armor effectiveness, Blast Protection knockback resistance
- `Player.attack`, attack cooldown, crit, sweep, knockback, Fire Aspect, mace smash, wind burst
- `EnchantmentHelper` post attack path, 특히 `bane_of_arthropods.json`
- projectile direct/indirect damage source 조건
- hot path allocation: enchantment equipment scan, protection/attack damage sum, armor durability damage

## 공식 대조 결과

- `bane_of_arthropods.json`
  - damage: arthropod 대상 `2.5 * level`
  - post_attack: affected victim, `minecraft:apply_mob_effect`, Slowness, amplifier `3.0`
  - duration: `min_duration = 1.5`, `max_duration = 1.5 + 0.5 * (level - 1)`
  - requirement: victim is `#minecraft:sensitive_to_bane_of_arthropods`, damage source `is_direct = true`
- Mojang mapping:
  - `net.minecraft.world.item.enchantment.effects.ApplyMobEffect -> dtc`
  - `net.minecraft.world.item.enchantment.LevelBasedValue -> dsv`
  - `net.minecraft.util.Mth -> bgj`
- 공식 `ApplyMobEffect` 바이트코드 확인:
  - duration은 `Mth.randomBetween(random, minDuration, maxDuration) * 20.0F` 후 `Math.round`
  - amplifier도 `Mth.randomBetween(minAmplifier, maxAmplifier)` 후 `Math.round`, 최소 0 보정
- 기존 구현 차이:
  - Bane Slowness가 `20 + random.nextInt(10 * level)`로 적용되어 1.21.11보다 짧았다.
  - projectile hit에서도 `onTargetDamaged`가 direct처럼 호출되어 Bane 후속 효과가 화살/윈드차지에 묻을 수 있었다.

## 수정 내용

- `DamageEnchantment`
  - Bane Slowness duration을 1.21.11 `ApplyMobEffect` 공식과 동일하게 변경했다.
  - Bane 후속 효과를 direct damage + arthropod victim 조건에서만 적용하도록 분리했다.
- `EnchantmentFeature` / `CombatEnchantment` / `VanillaEnchantmentFeature`
  - `onTargetDamaged(user, target, directDamage)` 경로를 추가했다.
  - 기존 직접 근접 공격은 direct `true`를 유지하고, projectile hit는 direct `false`로 넘긴다.
- `AbstractArrow`, `WindChargeProjectile`
  - projectile 피해 성공 후 enchantment post target 효과를 indirect로 전달한다.
- `VanillaEnchantmentFeature`
  - protection amount와 attack damage 합산에서 `AtomicInteger`, `AtomicReference`, 임시 armor list 할당을 제거했다.
  - `Arrays.asList(...)` 장비 스캔을 고정 slot 배열 순회로 바꿔 반복 전투 할당을 줄였다.
- `CombatEnchantment`
  - equipment level 조회와 random equipment pick에서 임시 `HashMap`/`ArrayList`를 만들지 않는 경로를 추가했다.
- `VanillaItemDamageFeature`
  - armor durability damage에서 damage type lookup을 slot 루프 밖으로 이동했다.
  - fire damage + netherite 판정의 `toLowerCase()` 문자열 할당을 `regionMatches(true, ...)` 기반 무할당 검사로 바꿨다.

## 정책성 보호 로직

- 허기 통제, 낙뎀 통제, 맵 보호, `can_build`, duel/FFA target isolation은 Phase 4에서 변경하지 않았다.
- `CombatTargetFilter`로 격리된 전투만 영향받게 하는 프로젝트 정책도 유지했다.
- Thorns는 현재 kit에 실제 행동이 없고 registry 안전용 no-op row만 유지되어 있어 이번 Phase에서는 삭제하지 않았다.

## 테스트

- 통과:
  - `mvn -q "-Dtest=io.github.togar2.pvp.enchantment.enchantments.DamageEnchantmentAlignmentTest,io.github.togar2.pvp.feature.enchantment.VanillaEnchantmentFeatureAlignmentTest,io.github.togar2.pvp.feature.damage.VanillaDamageFeatureAlignmentTest,io.github.togar2.pvp.feature.attack.VanillaAttackFeatureAlignmentTest,io.github.togar2.pvp.feature.cooldown.VanillaCombatAlignmentTest,io.github.togar2.pvp.feature.knockback.VanillaKnockbackAlignmentTest,io.github.togar2.pvp.entity.projectile.AbstractArrowAlignmentTest,io.github.togar2.pvp.entity.projectile.ProjectileIntegrationTest" test`
- 전체 테스트:
  - 통과: `mvn -q test`

## 남은 판단

- 이번 단계에서 보호 정책으로 보이는 로직은 건드리지 않았기 때문에 새 질문은 없다.
- Phase 5에서는 기존 플레이 체감 유지 조건 아래 보안/성능/RAM 측면을 더 넓게 보고, 정책성 통제처럼 보이는 항목이 나오면 변경 전에 확인한다.
