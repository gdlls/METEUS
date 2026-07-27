# Vanilla 1.21.11 Open Final Phase 2 - Projectile/Explosion

작성일: 2026-07-01

## 기준

- 기준 버전: Minecraft Java 1.21.11
- 공식 Mojang version JSON: `https://piston-meta.mojang.com/v1/packages/e80b2fd4510abc6373058c3d96860009079e68c8/1.21.11.json`
- Fabric/Yarn 교차확인: `yarn-1.21.11+build.6`
- 로컬 검증 산출물:
  - `.scratch/vanilla-1.21.11-open-final-phase1/server-1.21.11-inner.jar`
  - `.scratch/vanilla-1.21.11-open-final-phase1/server_mappings.txt`
  - `.scratch/vanilla-1.21.11-open-final-phase2/decompiled/*.java`
- 기존 프로젝트 보고서/감사 문서는 근거로 사용하지 않았다.

## 범위

이번 페이즈는 키트 체감에 직접 닿는 투사체/폭발 표면만 닫았다.

- 활/석궁/화살/스펙트럴 화살
- 엔더 펄/포션/경험치 병
- 윈드 차지/폭죽 로켓
- 엔드 크리스탈/리스폰 앵커 폭발 경로
- 런타임 폭발 공급자와 테스트용 vanilla supplier 정합성

`can_build`, 격리 전투 필터, 맵 보호, 물 포션의 블록 소화처럼 보호 정책과 충돌할 수 있는 동작은 수정하지 않고 확인 대기 항목으로 분리했다.

## 적용 변경

### P2-PROJ-01 Projectile owner collision range

파일:

- `src/main/java/io/github/togar2/pvp/entity/projectile/CustomEntityProjectile.java`
- `src/test/java/io/github/togar2/pvp/entity/projectile/CustomEntityProjectileAlignmentTest.java`

공식 `Projectile.isOutsideOwnerCollisionRange()`는 projectile AABB를 이동 방향으로 확장하고 1블록 inflate한 뒤, owner 단일 엔티티가 아니라 owner의 root vehicle 및 passengers 전체와 교차하는지 본다.

기존 구현은 shooter 단일 bounding box만 검사해서, 탑승/동승 상태에서는 vanilla보다 빨리 `leftOwner=true`가 될 수 있었다. 이를 root vehicle passenger tree 검사로 맞췄다.

추가 테스트:

- owner가 차량 passenger일 때 projectile이 root vehicle 범위와 겹치면 아직 owner collision range를 벗어난 것으로 보지 않는다.

### P2-EXP-01 Runtime explosion non-living knockback

파일:

- `src/main/java/org/qoneq/minestom/combat/Vanilla121ExplosionSupplier.java`
- `src/test/java/io/github/togar2/pvp/feature/explosion/VanillaExplosionSupplierBlockDestructionTest.java`

공식 `ServerExplosion.hurtEntities()`는 living 여부와 무관하게 entity를 폭발 영향 후보로 보고, living entity에는 damage/ enchantment knockback 보정을 적용한다. non-living entity도 exposure와 거리 기반 knockback은 받는다.

기존 라이브 공급자(`Vanilla121ExplosionSupplier`)는 `LivingEntity`가 아닌 엔티티를 초반에 건너뛰었다. 기존 `io.github.togar2...VanillaExplosionSupplier` 경로와 공식 동작에 맞게:

- 모든 entity를 폭발 후보로 유지
- damage는 `LivingEntity`에만 적용
- non-living knockback은 raw impact 사용
- event가 damage source를 바꾼 경우 격리 필터도 `damageObj.getAttacker()` 기준으로 적용

추가 테스트:

- 런타임 공급자 폭발이 `EntityType.ITEM` 같은 non-living entity에도 velocity를 부여한다.

## 공식 대조 결과: 변경 불필요

- Crossbow projectile search:
  - `CrossbowItem.getSupportedHeldProjectiles()`는 arrow + firework.
  - `CrossbowItem.getAllSupportedProjectiles()`는 arrow only.
  - 따라서 손에 든 폭죽만 석궁 장전 후보가 되고, 일반 인벤토리 자동 검색은 화살만 찾는 현 구현이 맞다.
- Bow draw curve / crossbow power:
  - bow: `(t^2 + 2t) / 3`, max 1.0, min shot 0.1
  - crossbow arrow: 3.15, firework: 1.6
- Thrown potion:
  - splash effect range는 potion AABB와 victim AABB distance squared `<16.0`.
  - water potion은 4/2/4 AABB 검색 후 entity distance `<16.0`로 water-sensitive damage 및 fire extinguish.
- XP bottle:
  - XP amount `3 + rand(5) + rand(5)`, impact direction 기반 orb spawn.
- Wind charge:
  - radius 1.2, player-thrown knockback multiplier 1.22, direct hit 1 HP, no-deflect 5 ticks.
- Firework rocket:
  - lifetime `10 * (1 + flightDuration) + rand(6) + rand(7)`.
  - direct entity hit은 payload와 무관하게 explode/remove.
  - block hit은 explosion payload가 있을 때만 explode/remove.

## 정책 확인 대기

아래 항목은 바닐라와 차이가 있거나 런타임 gap이지만, 보호/맵 정책에 걸릴 가능성이 있어 수정하지 않았다.

- `ExplosionProtectionListener`: `can_build=false/null`이면 explosion affected blocks를 비움.
- `CombatTargetFilter`: 투사체/폭발/포션이 같은 instance 내 다른 결투에 영향을 주지 않도록 필터링.
- 물 포션 block hit:
  - 공식은 candle/campfire 등 일부 블록 소화 훅을 호출한다.
  - 현재 맵 보호/블록 변경 정책과 충돌할 수 있어 보류.
- Firework block hit:
  - 공식은 payload 유무와 관계없이 block `onProjectileHit` 훅을 호출한다.
  - Minestom public API와 맵 보호 정책 둘 다 확인 필요.
- Axolotl rehydrate:
  - 공식 물 포션은 axolotl rehydrate를 호출한다.
  - 현재 런타임에서 동일 air-supply API 노출 여부 확인 필요.

## 검증

대상 테스트:

```text
mvn -q "-Dtest=io.github.togar2.pvp.entity.projectile.CustomEntityProjectileAlignmentTest,io.github.togar2.pvp.feature.explosion.VanillaExplosionSupplierBlockDestructionTest" test
```

결과: 통과.

전체 테스트는 페이즈 종료 직전에 별도 실행한다.
