# Minecraft Java 1.21.11 Fresh Engine Audit - 2026-07-01

## 기준

- 기준 버전: Minecraft Java Edition 1.21.11.
- 기존 프로젝트 보고서나 기존 결론은 근거로 사용하지 않고, 이번 작업에서 새로 받은 공식 jar/매핑/데이터팩을 기준으로 재확인했다.
- 공식 확인 자료:
  - Mojang version manifest v2: https://piston-meta.mojang.com/mc/game/version_manifest_v2.json
  - Mojang 1.21.11 server jar, server mappings: manifest에서 직접 받은 `1.21.11.json`, `server.jar`, `server_mappings.txt`
  - 공식 릴리스 페이지: https://www.minecraft.net/en-us/article/minecraft-java-edition-1-21-11
  - Fabric Yarn 1.21.11 build 4: https://maven.fabricmc.net/docs/yarn-1.21.11%2Bbuild.4/ , https://github.com/FabricMC/yarn/tree/1.21.11
- 로컬 검증 자료 위치: `.scratch/vanilla-1.21.11/`

## 이번 마지막 패스에서 확인한 범위

- 공격 엔진: 기본 공격, 치명타, 스윕, 넉백, 방어/방패 블로킹, 방어구/인챈트, 피해 타입 태그.
- 투사체: 활/석궁, 화살, 관통/화염, 엔더 진주, 물약, 경험치 병, 폭죽, 윈드 차지.
- 폭발: 크리스탈/리스폰 앵커/일반 폭발 피해, 노출도, 블록 저항, 폭발 넉백, Blast Protection.
- 유체/환경: 물/용암 접촉, 유체 높이, 유체 흐름, 라바/불/영혼불/마그마 피해, 익사, 버블 컬럼.
- 서버 의도 보호로직: 허기 통제, 로비/맵 보호, 경기 상태 보호, `can_build` 기반 배치 제한, 낙뎀 통제성 초기화는 별도 보호 정책으로 유지했다.
- 사용자 제외 범위: 보호로직, 방패 스턴, 어트리뷰트 스와핑은 바닐라 일치 강제 대상에서 제외했다.

## 반영한 수정

### 1. 스윕 피해

공식 `Player.attack` / `doSweepAttack` bytecode 기준:

- 스윕 조건은 `strong && !critical && !sprint && onGround && horizontalMovement < movementSpeed * 2.5 && sword`.
- 느리게 움직이거나 서 있는 풀차지 검 공격에서 스윕이 자주 나가는 것은 바닐라 동작이다.
- 스윕 피해는 `1 + sweeping_damage_ratio * cooldownScaledBaseDamage`에 `attackStrengthScale`을 곱한다.
- `Player.getEnchantedDamage`는 스윕 피해 입력값을 그대로 반환하므로 Sharpness/Smite/Bane의 일반 공격 보너스는 스윕 피해자에게 더해지지 않는다.

반영:

- `VanillaSweepingFeature`에서 스윕 피해자에게 일반 공격 인챈트 피해가 더해지지 않게 정리.
- `calculateSweepingVictimDamage(sweepBase, cooldownScale)` 추가.
- Sharpness가 스윕 피해자 피해에 섞이지 않는 alignment test 추가.

### 2. 석궁 충전 투사체 수량

공식 `CrossbowItem` 동작 기준으로 충전 컴포넌트에는 발사체 복사본이 1개 단위로 저장되어야 한다.

반영:

- `VanillaCrossbowFeature.loadCrossbowProjectiles`에서 `CHARGED_PROJECTILES`에 원래 스택 수량을 보존하지 않고 `amount = 1` 복사본을 저장.
- 멀티샷도 각 발사체가 1개 복사본으로 저장되는 테스트 추가.

### 3. Fire Protection burning_time

공식 `fire_protection.json`은 `minecraft:burning_time`에 `add_multiplied_base -0.15/level`을 적용한다. 공식 `LivingEntity.igniteForTicks`는 점화 tick에 `BURNING_TIME` 속성값을 곱한 뒤 올림 처리하고, 속성 최솟값은 0이다.

반영:

- `VanillaEnchantmentFeature.calculateFireDuration(duration, fireProtectionLevel)`로 공통 수식화.
- 결과를 0 밑으로 내려가지 않게 고정.
- `FluidDamageListener.getFireTicksAfterFireProtection`도 같은 공통 수식을 사용.
- 공식 JSON 값 기준 alignment test 추가.

### 4. 방어 지연 주석 정정

공식 `BlocksAttacks.blockDelayTicks()` bytecode는 `Math.round(seconds * 20.0F)`이다.

반영:

- 구현은 이미 `Math.round`라 동작은 맞았고, 잘못된 “truncation” 주석만 공식 bytecode에 맞게 정정.

### 5. 버킷 유체 처리 경계

서버가 직접 물/용암 버킷 배치와 픽업을 처리하는 `PlayerUseItemEvent` 경로는 처리 후 이벤트를 취소해 기본 처리와 중복 예측을 막는다.

유지:

- `PlayerUseItemOnBlockEvent`는 현재 Minestom 2026.04.13-1.21.11 API에 cancel 메서드가 없어 직접 취소하지 못한다. 해당 경로는 직접 처리 조건만 유지한다.

## 공식 대조 결과

- Damage type tags: `bypasses_armor`, `bypasses_effects`, `bypasses_enchantments`, `bypasses_resistance`, `bypasses_invulnerability`, `is_fire`, `is_explosion`, `is_projectile`, `is_fall`, `damages_helmet`, `no_knockback` 대조 완료.
- 방어/블로킹: `BlocksAttacks`의 block delay, damage reduction 합산/클램프, 방어 각도, shield item damage, disable cooldown 수식 확인.
- 폭발: 피해 공식 `((impact^2 + impact) / 2 * 7 * diameter) + 1`, 노출도 샘플 그리드, 블록 저항 감쇠, 폭발 넉백 저항/Blast Protection 합산 확인.
- 유체: 용암/불/영혼불/마그마 피해 간격과 점화 tick, 유체 높이와 흐름, 버블 컬럼/익사 산소 로직 확인.
- 투사체: 물 저항, 화살 피해/치명타/관통/화염, 석궁 충전/멀티샷, 물약 범위/거리 감쇠, 윈드 차지 직접 피해/폭발 넉백 확인.

## 검증

- 관련 집중 테스트:
  - `VanillaEnchantmentFeatureAlignmentTest`
  - `FluidDamageListenerAlignmentTest`
  - `VanillaBlockFeatureAlignmentTest`
  - `VanillaAttackFeatureAlignmentTest`
  - `VanillaSweepingFeatureAlignmentTest`
  - `VanillaProjectileFeatureAlignmentTest`
  - `VanillaProjectileMathAlignmentTest`
  - `WindChargeProjectileAlignmentTest`
  - `ThrownPotionAlignmentTest`
  - `FluidSimulationTest`
  - `FluidPhysicsListenerAlignmentTest`
  - `VanillaExplosionSupplierAlignmentTest`
  - `VanillaFallFeatureAlignmentTest`
  - `VanillaDamageFeatureAlignmentTest`
- 전체 테스트:
  - `mvn test`
  - 결과: 성공.

## 남은 주의점

- “서버 전체가 수학적으로 100% 증명됐다”고 표현할 수는 없다. 대신 이번 패스에서 서버 내 체감 가능한 전투/투사체/유체/폭발/환경 피해 경로를 공식 1.21.11 jar, mappings, 데이터팩과 다시 맞대고, 발견된 불일치나 중복 위험을 수정/정리했다.
- 보호로직, 방패 스턴, 어트리뷰트 스와핑은 사용자 지정 정책 또는 제외 범위라 바닐라 강제 수정에서 제외했다.
