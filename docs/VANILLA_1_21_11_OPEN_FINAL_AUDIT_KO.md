# Minecraft Java 1.21.11 Open-Final Fresh Audit

작성일: 2026-07-01

## 요약

- 1페이즈 완료 범위: 공식 아티팩트 확보/검증, 현재 코드 연결 지점 감사, 킷 관련성 분류, 보호정책 충돌 목록화.
- 코드 동작 변경 없음. 제거 없음.
- 기준 문서: `docs/VANILLA_1_21_11_OPEN_FINAL_SOURCE_MATRIX_KO.md`
- 현재 `mvn -q test`는 1페이즈 시작 전 기준으로 통과했다.
- 작업트리는 기존 변경이 매우 많으므로, 이번 phase 산출물은 새 문서 2개만 추가한다.

## 감사 규칙

- 기존 `docs/VANILLA_*`, `*_AUDIT_*`, `*_REPORT_*` 문서는 근거로 사용하지 않았다.
- 공식 source matrix에 적은 Mojang/Fabric 아티팩트와 현재 `src/main`, `src/test`, `pom.xml`, `config.yml`만 사용했다.
- "킷과 무관한 구현 제거"는 사용자가 `검증 후 결정`을 선택했으므로 이번 문서에서 후보만 분류한다.
- "보호정책과 바닐라가 충돌하면" 사용자가 `매건 확인`을 선택했으므로 이후 구현 phase에서 항목별 질문 후 변경한다.

## 현재 주요 사실

| 항목 | 현재 사실 |
| --- | --- |
| Minecraft 기준 | `1.21.11` release |
| Minestom 기준 | `2026.04.13-1.21.11` |
| JDK 설정 | Maven compiler source/target 25, 공식 MC 런타임 요구는 Java 21 |
| Combat feature 부착 | `WorldManager`와 `InstancePoolManager`에서 각 instance event node에 `CombatFeatures.modernVanilla()` 부착 |
| Global listener | 보호/유체피해/유체물리/음식정책/보안/전투격리 리스너가 global에 등록됨 |
| Drowning listener | `DrowningListener`와 테스트는 존재하지만 global 등록은 확인되지 않음 |
| 킷 | SWORD, AXE, DPOT, NPOT, UHC, SMP, MACE, CRYSTAL 8종 |
| 맵 파괴 킷 | `PVPKit.isMapDamaging()`은 UHC, CRYSTAL만 true |
| 개별 FFA instance | UHC, CRYSTAL, MACE |
| can_build 정책 | UHC/CRYSTAL 계열에서 블록/유체/폭발 파괴 허용 축으로 사용 |

## Phase 2 대상: 투사체/폭발 감사표

| ID | 공식 기준 | 현재 대조 위치 | 판정 | 다음 작업 |
| --- | --- | --- | --- | --- |
| P2-PROJ-01 | `Projectile`, `ProjectileUtil`, `AABB` | `CustomEntityProjectile`, `ProjectileUtil` | 핵심 경로 사용 중 | owner immunity, leftOwner, deflection, hit ordering, AABB clip, pick radius를 javap 기준으로 재검증 |
| P2-PROJ-02 | `AbstractArrow`, `Arrow`, `SpectralArrow` | `AbstractArrow`, `Arrow`, `SpectralArrow` | 킷 직접 사용 | despawn, pickup, stuck/unstuck, fire tick restore, critical/random damage, pierce, water drag 재검증 |
| P2-PROJ-03 | `BowItem`, `CrossbowItem` | `VanillaBowFeature`, `VanillaCrossbowFeature` | 킷 직접 사용 | charge duration, projectile consume, multishot spread, quick charge sound, firework power 재검증 |
| P2-PROJ-04 | `ThrownEnderpearl`, `EnderpearlItem`, `ServerPlayer` pearl ticket methods | `ThrownEnderpearl`, `VanillaMiscProjectileFeature` | 킷 직접 사용 | teleport order, 5 HP damage, fall/impulse reset, chunk ticket equivalent, cooldown 20t 재검증 |
| P2-PROJ-05 | `AbstractThrownPotion`, `ThrownSplashPotion`, `ThrownLingeringPotion`, `SplashPotionItem` | `ThrownPotion`, `VanillaPotionFeature` | 킷 직접 사용 | splash radius, lingering cloud, water potion special damage, effect scaling, owner/self filtering 재검증 |
| P2-PROJ-06 | `ThrownExperienceBottle`, `ExperienceBottleItem` | `ThrownExperienceBottle`, `MendingListener` | NPOT/SMP/CRYSTAL 직접 사용 | XP amount distribution, orb split, velocity, mending pickup, sound/level event 재검증 |
| P2-PROJ-07 | `FireworkRocketEntity`, `CrossbowItem` | `FireworkRocketProjectile` | CRYSTAL charged crossbow 경로 | lifetime, collision explosion, attached target, firework damage scaling 재검증 |
| P2-PROJ-08 | `AbstractWindCharge`, `WindCharge`, `WindChargeItem` | `WindChargeProjectile`, `VanillaMiscProjectileFeature` | MACE 직접 사용 | no-drag/no-gravity, 1 HP direct hit, knockback-only explosion, fall protection, deflect behavior 재검증 |
| P2-EXP-01 | `ServerExplosion`, `Explosion` | `VanillaExplosionSupplier`, `Vanilla121ExplosionSupplier` | UHC/CRYSTAL/MACE 직접 영향 | exposure sample, damage, knockback, block resistance, fire, particle/sound, player packet knockback 재검증 |
| P2-EXP-02 | End crystal behavior | `CrystalEntity`, `VanillaExplosiveFeature` | CRYSTAL 직접 사용 | dragon immunity, explosion damage source, placement legality, protected target filtering 재검증 |
| P2-EXP-03 | Respawn anchor behavior | `VanillaExplosiveFeature`, `Vanilla121ExplosionSupplier` | CRYSTAL 직접 사용 | charge/use order, BAD_RESPAWN_POINT damage type, block interaction policy 재검증 |

## Phase 3 대상: 유체/음식/낙뎀/환경 감사표

| ID | 공식 기준 | 현재 대조 위치 | 판정 | 다음 작업 |
| --- | --- | --- | --- | --- |
| P3-FLUID-01 | `FlowingFluid`, `WaterFluid`, `LavaFluid`, `LiquidBlock` | `FluidSimulation`, `FluidUtil`, `FluidFlowVectorCalculator` | UHC/CRYSTAL 직접 사용 | level/height/spread delay/source conversion/lava-water interaction/bucket pickup 재검증 |
| P3-FLUID-02 | `Entity.updateFluidHeightAndDoFluidPushing`, `BubbleColumnBlock` | `FluidPhysicsListener`, `BubbleColumnHandler` | 플레이 체감 영향 | player vs non-player fluid push 분담, bubble column, item/orb/arrow push 재검증 |
| P3-FLUID-03 | `LavaFluid.entityInside`, fire/magma damage | `FluidDamageListener` | UHC/CRYSTAL 직접 사용 | lava initial tick, 10t interval, fire ticks, fire resistance/protection, magma frost walker 재검증 |
| P3-DROWN-01 | `Entity.DATA_AIR_SUPPLY_ID`, `LivingEntity`, water eye checks | `DrowningListener` | 파일/테스트 존재, 등록 미확인 | 고의 비등록인지 확인 필요. 등록한다면 bubble column, Respiration, water breathing, drown interval 검증 |
| P3-FOOD-01 | `FoodData`, `Consumable`, server player regen | `VanillaFoodFeature`, `VanillaExhaustionFeature`, `VanillaRegenerationFeature`, `FoodPolicyListener` | 보호정책 충돌 | no-food kit 허기 잠금과 바닐라 exhaustion/regen 충돌. 변경 전 사용자 확인 필요 |
| P3-FALL-01 | `LivingEntity.calculateFallDamage`, `ServerPlayer` fall tracking | `VanillaFallFeature`, `CombatMovementMath`, `VanillaPlayerRules` | MACE/윈드차지 직접 영향 | fall distance, fall variants, cobweb/fluid/ladder, wind charge/mace impulse protection 재검증 |
| P3-ENV-01 | block/fluid/place/break vanilla interaction | `GeneralProtectionListener`, `ExplosionProtectionListener` | 보호정책 충돌 | lobby/FFA/duel/can_build/map protection은 변경 전 사용자 확인 필요 |
| P3-ENV-02 | void/border/death/respawn vanilla flow | `GeneralProtectionListener`, `CombatListener`, game managers | 보호정책 충돌 | border clamp, void teleport/death, immediate respawn, inventory clear는 변경 전 사용자 확인 필요 |

## Phase 4 대상: 전투엔진/보안/성능 감사표

| ID | 공식 기준 | 현재 대조 위치 | 판정 | 다음 작업 |
| --- | --- | --- | --- | --- |
| P4-COMBAT-01 | `LivingEntity.hurtServer`, `CombatRules`, `EnchantmentHelper` | `VanillaDamageFeature`, `VanillaArmorFeature`, `VanillaEnchantmentFeature` | 모든 킷 핵심 | armor/toughness/protection/magic/resistance/item damage 순서 재검증 |
| P4-COMBAT-02 | `MaceItem`, attack cooldown, shield, sweeping | `VanillaAttackFeature`, `VanillaCriticalFeature`, `VanillaSweepingFeature`, `AttackValues` | 모든 근접 킷 핵심 | attack strength, crit, sprint reset, mace smash/density/breach/wind burst, shield disable 재검증 |
| P4-COMBAT-03 | `CombatTracker`, death message types | `CombatManager`, `VanillaDeathMessageFeature`, `DeathMessageListener` | 플레이 체감 영향 | assist/fall variants, explosive/projectile attribution, match result snapshot과 충돌 확인 |
| P4-COMBAT-04 | Totem/effects/equipment | `VanillaTotemFeature`, `VanillaEffectFeature`, `VanillaEquipmentFeature` | SMP/MACE/CRYSTAL 직접 사용 | totem order, absorption/regeneration/fire resistance, attribute modifier IDs 재검증 |
| P4-AC-01 | Vanilla movement/combat geometry | `RNCPManager`, prediction/checks | 오픈 안정성 | false positive 줄이되 vanilla movement와 kit feel 유지. 위험 튜닝은 smoke 후 적용 |
| P4-PERF-01 | 서버 tick/heap behavior | per-tick listeners, managers, `PerformanceMonitor` | 오픈 안정성 | tag/object allocation, repeated registry lookup, session cleanup, fluid queue memory 최적화 |
| P4-SEC-01 | Auth/proxy/session safety | `ProxyAuthFactory`, `ProxySettings`, `SecurityManager`, `DuplicateLoginGuard` | 오픈 안정성 | online/Velocity secret, duplicate login, malformed packet/rate surfaces, op/admin paths 점검 |

## 킷 관련성 분류

### 반드시 유지

| 시스템 | 이유 |
| --- | --- |
| `CustomEntityProjectile`, arrow/potion/pearl/xp/firework/wind charge classes | 현재 킷 아이템이 직접 사용 |
| `VanillaBowFeature`, `VanillaCrossbowFeature`, `VanillaMiscProjectileFeature`, `VanillaProjectileItemFeature` | AXE/DPOT/UHC/MACE/CRYSTAL/SMP 직접 사용 |
| `VanillaExplosionSupplier`, `Vanilla121ExplosionSupplier`, `VanillaExplosiveFeature`, `CrystalEntity` | CRYSTAL/UHC/MACE 핵심 |
| `FluidSimulation`, `FluidUtil`, `FluidFlowVectorCalculator`, `FluidDamageListener`, `FluidPhysicsListener` | UHC/CRYSTAL 물/용암/버킷/피해/흐름 직접 사용 |
| `VanillaAttackFeature`, `VanillaDamageFeature`, armor/enchant/knockback/cooldown/food/fall/effect/totem features | 모든 전투 킷 기반 |
| `CombatTargetFilter`, `CombatListener` | FFA/duel/party/block 격리 정책과 투사체/AoE 안전장치 |
| `FoodPolicy`, `FoodPolicyListener` | no-food kit 보호정책과 현재 플레이 체감 유지 |

### 간접 유지

| 시스템 | 이유 |
| --- | --- |
| `VanillaSpectateFeature`, spectate/game visibility | 전투 중 관전/격리 체감 유지 |
| `BlockCompatibilityUtils.registerLegacyBlockAliases()` | 맵/스키매틱 호환 가능성이 있어 전투 직접 시스템은 아니지만 오픈 안정성에 영향 |
| `MendingListener` | NPOT/SMP/CRYSTAL 경험치 병과 장비 내구도 체감에 영향 |
| `PerformanceMonitor` | 플레이에는 직접 영향 없지만 오픈 전 성능 관측에 필요 |
| `DrowningListener` | 현재 미등록이나 유체/전투 환경과 관련. 고의 비등록인지 확인 전 제거 금지 |

### 승인 전 제거 금지 후보

사용자 선택이 `검증 후 결정`이므로 아래는 아직 제거하지 않는다.

| 후보 | 근거 | 권장 처리 |
| --- | --- | --- |
| `FluidPhysicsListener`의 boat/minecart 특화 분기 | 현재 킷은 보트/마인카트를 지급하지 않음 | 3페이즈에서 vanilla fluid 검증 보조로 유지할지, RAM/분기 절약을 위해 제거할지 확인 |
| `DrowningListener` | 파일/테스트는 있으나 등록 미확인 | 고의 비등록이면 제거 또는 테스트-only로 격리, 누락이면 등록 |
| legacy combat API (`CombatVersion.LEGACY`, `setLegacyAttack`, legacy modifiers 일부) | 서버 목표는 modern 1.21.11 | 외부 API 호환 필요 여부 확인 후 제거 또는 deprecated 유지 |
| `CheckType`의 삭제된 anticheat check enum 값 | 여러 check class는 삭제된 상태이나 enum명 일부 남음 | 설정/로그/DB 호환 확인 후 정리 |
| debug/probe 테스트 및 루트 `.class`/scratch성 파일 | 오픈 런타임과 무관 | 별도 cleanup phase에서 사용자 승인 후 정리 |
| 낚싯대/삼지창/눈덩이/달걀 계열 구현 | 관련 클래스 다수가 이미 삭제된 상태 | 남은 참조가 있으면 컴파일/테스트 기준으로 제거 확정 가능 |

## 보호정책 충돌: 구현 전 질문 필요

아래 항목은 바닐라와 다르더라도 의도된 서버 보호일 수 있으므로, 변경 전에 반드시 사용자에게 묻는다.

| ID | 현재 정책 | 바닐라 충돌 가능성 |
| --- | --- | --- |
| Q-POLICY-01 | no-food kit에서 `FoodPolicy.lock()`으로 food 20, saturation 0, exhaustion 제거, regen/eat 차단 | vanilla hunger/exhaustion/regen과 다름 |
| Q-POLICY-02 | 비전투 상태 fall damage 취소 | vanilla fall damage와 다름 |
| Q-POLICY-03 | lobby/shared FFA/duel/protected region block break/place 차단 | vanilla block interaction과 다름 |
| Q-POLICY-04 | `can_build` false instance에서 explosion affected blocks clear | vanilla explosion block destruction과 다름 |
| Q-POLICY-05 | bucket placement/pickup을 can_build/protection에 종속 | vanilla bucket interaction과 다름 |
| Q-POLICY-06 | countdown 이동/공격/블록 상호작용 동결 | vanilla movement/action과 다름 |
| Q-POLICY-07 | FFA challenge handshake, party/block/no-interact filtering | vanilla player-vs-player damage와 다름 |
| Q-POLICY-08 | border clamp, void teleport/death routing | vanilla world border/void와 다름 |
| Q-POLICY-09 | lobby invulnerability와 immediate respawn/inventory clear | vanilla death screen/respawn flow와 다름 |
| Q-POLICY-10 | `DrowningListener` 미등록 상태 | 고의로 수중 피해를 막은 것인지, 누락인지 확인 필요 |

## 테스트 기준

현재 확인된 테스트 표면은 충분히 넓지만, Phase 2-4에서 다음 항목은 추가/보강해야 한다.

| 영역 | 보강 테스트 |
| --- | --- |
| projectile core | owner immunity, leftOwner transition, entity hit sorting, shield/failed damage deflect, stuck despawn |
| arrows | tipped arrow 600t clearing, pierce bookkeeping, pickup modes, crossbow critical flag |
| pearl | chunk ticket equivalent, teleport damage order, endermite toggle if monsters disabled |
| potion | water potion extinguish/clean water damage, lingering cloud radius/duration, splash distance scaling |
| firework | lifetime random bounds, direct collision explosion, damage by explosion count |
| wind charge | no drag/gravity, deflection, fall protection, knockback resistance |
| explosion | exposure sample grid, block resistance, can_build policy branch, player packet knockback |
| fluid | source conversion, falling levels, bucket source pickup, lava-water stone/cobble/obsidian results |
| drowning | air supply sync, bubble column, Respiration RNG, water breathing/conduit/nautilus |
| food/fall | no-food policy branch vs vanilla branch, regeneration cadence, fall variant death messages |
| anticheat | vanilla-valid sprint/no-slow/fluid/cobweb/elytra/mace/wind-charge scenarios |

## 1페이즈 결론

- 2페이즈는 투사체/폭발부터 진행한다.
- 현재 가장 큰 확인 필요점은 `DrowningListener` 미등록과 보호정책 충돌 10건이다.
- 승인 없이 제거할 항목은 아직 없다.
- 기존 플레이 체감 보존을 위해, 바닐라화가 보호정책을 바꾸는 순간에는 구현 전에 질문한다.
