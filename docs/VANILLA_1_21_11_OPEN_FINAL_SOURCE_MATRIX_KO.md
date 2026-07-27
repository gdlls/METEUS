# Minecraft Java 1.21.11 Open-Final Source Matrix

작성일: 2026-07-01

## 원칙

- 기존 저장소 보고서와 과거 감사 문서는 이번 근거로 사용하지 않았다.
- 기준 버전은 Minecraft Java Edition `1.21.11` release이다.
- 1차 근거는 Mojang 공식 manifest, 공식 server/client jar, 공식 server/client mappings이다.
- Fabric Yarn은 사람이 읽기 쉬운 이름 교차검증용으로만 사용한다. 충돌 시 Mojang 공식 아티팩트를 우선한다.
- 이번 1페이즈는 감사와 분류만 수행했다. 전투/보호/킷 동작 변경과 제거 작업은 하지 않았다.

## 공식 아티팩트

Mojang version manifest에서 `1.21.11`은 release로 확인했다.

| 항목 | 값 |
| --- | --- |
| Version JSON | `https://piston-meta.mojang.com/v1/packages/e80b2fd4510abc6373058c3d96860009079e68c8/1.21.11.json` |
| Manifest SHA1 | `e80b2fd4510abc6373058c3d96860009079e68c8` |
| Release time | `2025-12-09T12:23:30+00:00` |
| Manifest time | `2026-06-30T06:38:25+00:00` |
| Java version | 21 |
| Minestom dependency | `net.minestom:minestom:2026.04.13-1.21.11` |

다운로드 및 SHA1 검증 위치: `.scratch/vanilla-1.21.11-open-final-phase1/`

| 파일 | 바이트 | SHA1 | 검증 |
| --- | ---: | --- | --- |
| `server.jar` | 56,327,581 | `64bb6d763bed0a9f1d632ec347938594144943ed` | Mojang JSON과 일치 |
| `server_mappings.txt` | 8,678,606 | `5621e9253f05fd57872bbe7f8ddf5f9a7d525955` | Mojang JSON과 일치 |
| `client_mappings.txt` | 11,779,287 | `031a68bebf55d824f66d6573d8c752f0e1bf232a` | Mojang JSON과 일치 |
| `client.jar` | 31,152,600 | `ba2df812c2d12e0219c489c4cd9a5e1f0760f5bd` | Mojang JSON과 일치 |
| `yarn-1.21.11+build.6-v2.jar` | 1,697,619 | `623a9304295dc0128e0543b558bb46c01ac81959` | Fabric Maven에서 수신 |

공식 server bundler에서 실제 서버 jar를 추출했다.

| 파일 | 위치 | 바이트 |
| --- | --- | ---: |
| Inner server jar | `.scratch/vanilla-1.21.11-open-final-phase1/server-1.21.11-inner.jar` | 19,781,420 |
| 관련 mapping 섹션 | `.scratch/vanilla-1.21.11-open-final-phase1/relevant-server-mapping-sections.txt` | 공식 class/method map 발췌 |
| javap 출력 | `.scratch/vanilla-1.21.11-open-final-phase1/javap/*.javap.txt` | 1페이즈 신규 생성 |

## 공식 클래스 매트릭스

| 영역 | Mojang 공식 클래스 | Obf | 이번 javap | 현재 구현 대조 위치 |
| --- | --- | --- | --- | --- |
| 투사체 공통 | `net.minecraft.world.entity.projectile.Projectile` | `dec` | `dec.javap.txt` | `CustomEntityProjectile`, `ProjectileUtil` |
| 투사체 충돌 | `net.minecraft.world.entity.projectile.ProjectileUtil` | `dee` | `dee.javap.txt` | `ProjectileUtil`, `CustomEntityProjectile` |
| 화살 공통 | `net.minecraft.world.entity.projectile.arrow.AbstractArrow` | `deh` | `deh.javap.txt` | `AbstractArrow` |
| 일반 화살 | `net.minecraft.world.entity.projectile.arrow.Arrow` | `dei` | `dei.javap.txt` | `Arrow` |
| 스펙트럴 화살 | `net.minecraft.world.entity.projectile.arrow.SpectralArrow` | `dej` | `dej.javap.txt` | `SpectralArrow` |
| 폭죽 | `net.minecraft.world.entity.projectile.FireworkRocketEntity` | `ddy` | `ddy.javap.txt` | `FireworkRocketProjectile` |
| 던지는 투사체 | `net.minecraft.world.entity.projectile.ThrowableProjectile` | `deg` | `deg.javap.txt` | `ThrownEnderpearl`, `ThrownPotion`, `ThrownExperienceBottle` |
| 아이템 투사체 | `net.minecraft.world.entity.projectile.throwableitemprojectile.ThrowableItemProjectile` | `dfa` | `dfa.javap.txt` | `ItemHoldingProjectile` 구현체 |
| 투척 물약 공통 | `...throwableitemprojectile.AbstractThrownPotion` | `dey` | `dey.javap.txt` | `ThrownPotion` |
| 엔더펄 | `...throwableitemprojectile.ThrownEnderpearl` | `dfc` | `dfc.javap.txt` | `ThrownEnderpearl` |
| 경험치 병 | `...throwableitemprojectile.ThrownExperienceBottle` | `dfd` | `dfd.javap.txt` | `ThrownExperienceBottle` |
| 잔류 물약 | `...throwableitemprojectile.ThrownLingeringPotion` | `dfe` | `dfe.javap.txt` | `ThrownPotion` lingering 경로 |
| 투척 물약 | `...throwableitemprojectile.ThrownSplashPotion` | `dff` | `dff.javap.txt` | `ThrownPotion` splash 경로 |
| 윈드차지 공통 | `...hurtingprojectile.windcharge.AbstractWindCharge` | `det` | `det.javap.txt` | `WindChargeProjectile` |
| 윈드차지 | `...hurtingprojectile.windcharge.WindCharge` | `dev` | `dev.javap.txt` | `WindChargeProjectile` |
| 활 아이템 | `net.minecraft.world.item.BowItem` | `dkf` | `dkf.javap.txt` | `VanillaBowFeature` |
| 석궁 아이템 | `net.minecraft.world.item.CrossbowItem` | `dkm` | `dkm.javap.txt` | `VanillaCrossbowFeature` |
| 메이스 | `net.minecraft.world.item.MaceItem` | `dmf` | `dmf.javap.txt` | `VanillaAttackFeature`, `AttackValues`, mace tests |
| 엔더펄 아이템 | `net.minecraft.world.item.EnderpearlItem` | `dky` | `dky.javap.txt` | `VanillaMiscProjectileFeature` |
| 윈드차지 아이템 | `net.minecraft.world.item.WindChargeItem` | `dnm` | `dnm.javap.txt` | `VanillaMiscProjectileFeature` |
| 투척 물약 아이템 | `net.minecraft.world.item.SplashPotionItem` | `dnc` | `dnc.javap.txt` | `VanillaPotionFeature`, `ThrownPotion` |
| 경험치 병 아이템 | `net.minecraft.world.item.ExperienceBottleItem` | `dkz` | `dkz.javap.txt` | `VanillaProjectileItemFeature`, `ThrownExperienceBottle` |
| 인챈트 훅 | `net.minecraft.world.item.enchantment.EnchantmentHelper` | `dsq` | `dsq.javap.txt` | `VanillaEnchantmentFeature`, `CombatEnchantments` |
| 엔티티 기본 | `net.minecraft.world.entity.Entity` | `cgk` | mapping only | `CombatPlayerImpl`, fluid/fall/projectile helpers |
| 생명체 전투 | `net.minecraft.world.entity.LivingEntity` | `chl` | `chl.javap.txt` | damage, armor, knockback, fall, travel |
| 서버 플레이어 | `net.minecraft.server.level.ServerPlayer` | `axg` | `axg.javap.txt` | food regen, pearl ticket, fall tracking |
| 방어/마법 피해 | `net.minecraft.world.damagesource.CombatRules` | `cet` | `cet.javap.txt` | `VanillaDamageFeature`, armor tests |
| 전투 추적 | `net.minecraft.world.damagesource.CombatTracker` | `ceu` | `ceu.javap.txt` | `CombatManager`, death messages |
| 폭발 서버 로직 | `net.minecraft.world.level.ServerExplosion` | `dxe` | `dxe.javap.txt` | `VanillaExplosionSupplier`, `Vanilla121ExplosionSupplier` |
| 폭발 인터페이스 | `net.minecraft.world.level.Explosion` | `dwi` | `dwi.javap.txt` | `ExplosionFeature`, `ExplosionEvent` |
| 유체 공통 | `net.minecraft.world.level.material.FlowingFluid` | `fkz` | `fkz.javap.txt` | `FluidSimulation`, `FluidUtil`, `FluidFlowVectorCalculator` |
| 물 | `net.minecraft.world.level.material.WaterFluid` | `flh` | `flh.javap.txt` | `FluidSimulation`, `FluidPhysicsListener` |
| 용암 | `net.minecraft.world.level.material.LavaFluid` | `fle` | `fle.javap.txt` | `FluidSimulation`, `FluidDamageListener` |
| 유체 블록 | `net.minecraft.world.level.block.LiquidBlock` | `eeo` | `eeo.javap.txt` | bucket placement/pickup, `GeneralProtectionListener` |
| 버블 컬럼 | `net.minecraft.world.level.block.BubbleColumnBlock` | `dzx` | `dzx.javap.txt` | `BubbleColumnHandler`, `FluidPhysicsListener` |
| 허기 | `net.minecraft.world.food.FoodData` | `dhe` | `dhe.javap.txt` | `VanillaFoodFeature`, `FoodPolicyListener` |
| 소비 컴포넌트 | `net.minecraft.world.item.component.Consumable` | `dob` | `dob.javap.txt` | food/potion/item use features |
| AABB | `net.minecraft.world.phys.AABB` | `fth` | `fth.javap.txt` | `ProjectileUtil`, hitbox/reach tests |

## 현재 서버 연결 지점

| 연결 지점 | 현재 상태 |
| --- | --- |
| 엔진 초기화 | `Main`에서 `MinestomPvP.init()` 호출 |
| 전투 기능 부착 | `WorldManager.applyCombatFeatures`, `InstancePoolManager.applyCombatFeatures`가 instance event node에 `CombatFeatures.modernVanilla()` 부착 |
| 폭발 공급자 | 위 두 경로에서 `org.qoneq.minestom.combat.Vanilla121ExplosionSupplier` 설정 |
| 글로벌 보호 리스너 | `LifecycleListeners`가 `GeneralProtection`, `FoodPolicy`, `ExplosionProtection`, `FluidDamage`, `FluidPhysics`, `Security`, `CombatListener` 등록 |
| 미등록 확인 | `DrowningListener`는 파일과 테스트가 있으나 `LifecycleListeners` 등록 목록에는 없음 |
| 반복 작업 | `ServerTasks`가 `FluidSimulation.tick()`을 매 tick 예약 |
| 킷 | `PVPKit` 기준 SWORD, AXE, DPOT, NPOT, UHC, SMP, MACE, CRYSTAL |

## 킷이 직접 요구하는 바닐라 표면

| 킷 | 직접 관련 바닐라 시스템 |
| --- | --- |
| SWORD | 근접 공격, 방어구, 인챈트, 크리티컬/스윕, 넉백, 내구도 |
| AXE | 도끼/검, 방패, 활/석궁/화살, 방어구, 쿨다운 |
| DPOT | 투척 물약, 활/화살, 포션 효과, 음식/재생 정책 |
| NPOT | 투척 물약, 경험치 병, 토템, 음식/재생, fire aspect |
| UHC | 활/석궁/화살, 방패, 물/용암 버킷, 블록 설치/파괴, 유체 확산, 음식, 낙뎀 |
| SMP | 엔더펄, 경험치 병, 토템, 포션, 음식/재생, 검/도끼 |
| MACE | 메이스, 윈드차지, 엔더펄, 엘리트라, 토템, fall/impulse protection |
| CRYSTAL | 엔드 크리스탈, 리스폰 앵커, 폭발, 엔더펄, 경험치 병, 거미줄, 물/용암/블록, 토템, tipped arrow/crossbow |

## 다음 페이즈 기준

- 2페이즈는 이 문서의 projectile/explosion 공식 클래스만 기준으로 고친다.
- 3페이즈는 이 문서의 fluid/food/fall/environment 공식 클래스만 기준으로 고친다.
- 사용자 선택에 따라 보호정책 충돌은 각 변경 전에 질문한다.
- 사용자 선택에 따라 제거 후보는 검증 분류 후 승인 전까지 제거하지 않는다.
