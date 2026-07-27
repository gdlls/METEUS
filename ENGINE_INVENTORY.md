# ENGINE_INVENTORY.md

> **Phase 0 산출물** — 158개 엔진 파일 전수 분류 + 활성 킷 매트릭스 + 체감 가능/불가능 경계
>
> **목적**: Phase 1(체감 가능 영역 바닐라 1:1 감사), Phase 2(체감 불가능 영역 정밀 일치),
> Phase 3(비활성 엔진 코드 정리)의 작업 큐를 도출하기 위한 인벤토리.
>
> **기준 바닐라**: Minecraft 1.21.11 (`Minestom 2026.04.13-1.21.11`)
> **대상 서버**: METEUS (한국어 FFA PvP)

---

## 1. 엔진 범위 정의

**포함** (총 **158개 파일**):
- `src/main/java/io/github/togar2/pvp/` — 임베드된 Minestom PvP 라이브러리 (135 files)
- `src/main/java/org/qoneq/minestom/combat/` — 커스텀 폭발 서플라이어 (1 file)
- `src/main/java/org/qoneq/minestom/listener/CombatListener.java` — 전투 리스너 (1 file)
- `src/main/java/org/qoneq/minestom/model/` — 전투 관련 모델 (3 files)

**제외** ("엔진"이 아닌 "시스템"):
- 안티치트, 매니저, GUI, DB, 스코어보드, 명령어, 프록시, 부트스트랩, 유틸리티, I18n, 이코노미, 길드, 파티, 퀘스트, 랭크, 코즈메틱, 듀얼, 게임모드, AFK, 채팅

---

## 2. 활성 킷 자원 매트릭스 (8개)

`PVPKit.java` 기반. 각 자원이 발동하는 바닐라 시스템 코드 경로를 식별.

| 자원 | SWORD | AXE | DPOT | NPOT | UHC | SMP | MACE | CRYSTAL |
|------|:-----:|:---:|:----:|:----:|:---:|:---:|:----:|:-------:|
| **갑옷 (재질)** | 다이아 | 다이아 | 다이아 | 네테 | 다이아 | 네테 | 네테 | 네테 |
| **갑옷 (Prot 레벨)** | 3 | 0 | 4 | 4 | 2~3 | 4 | 4 | 4 |
| **Blast Prot** | - | - | - | - | - | - | - | 4 (레그) |
| **Feather Falling** | - | - | - | - | - | 4 (부츠) | - | 4 (부츠) |
| **Respiration / Aqua** | - | - | - | - | - | - | - | 3 / 1 |
| **Depth Strider / Soul Speed** | - | - | - | - | - | - | - | 3 / 3 |
| **Mending / Unbreaking** | - | - | U3 | U3+M1 | - | U3+M1 | U3+M1 | U3+M1 |
| **검 (재질)** | 다이아 | 다이아/네테 | 네테 | 네테 | 다이아 | 네테 | 네테 | 네테 |
| **Sharpness** | 0 | 0 | 5 | 5 | 4 (검), 1 (도끼) | 5 (검/도끼) | 5 (검/도끼) | 5 (검/도끼) |
| **Fire Aspect** | - | - | - | 2 | - | 2 (검만) | - | - |
| **Knockback** | - | - | - | - | - | 1 (검만) | - | 1 |
| **Sweeping Edge** | - | - | - | - | - | - | - | 3 |
| **Density (메이스)** | - | - | - | - | - | - | 4 | - |
| **Wind Burst (메이스)** | - | - | - | - | - | - | 2 | - |
| **Breach (메이스)** | - | - | - | - | - | - | 3 | - |
| **도끼** | - | 다이아 | - | - | 다이아 (Eff 3) | 네테 (Sh5) | 네테 (Sh5) | 네테 (Sh5) |
| **활 / 쇠뇌** | - | 둘 다 | 활 (Power 5, Punch 2) | - | 둘 다 | - | - | 쇠뇌 (MC, QC) |
| **화살** | - | 6 | 20 (P5) | - | 16 | - | - | 슬로우폴링 64 |
| **Efficiency / Fortune** | - | - | - | - | Eff 3 (도끼) | - | - | Eff 5, Fort 3 (픽) |
| **방패** | - | ✓ | - | - | ✓ | - | ✓ (U3+M1) | ✓ (U3+M1) |
| **토템** | - | - | - | 4 | - | 1 | 2 | 7 |
| **메이스** | - | - | - | - | - | - | 2개 (Den4, Bre3) | - |
| **Elytra** | - | - | - | - | - | - | ✓ | - |
| **Wind Charge** | - | - | - | - | - | - | 128 (스택 2개) | - |
| **엔드 크리스탈** | - | - | - | - | - | - | - | 128 (스택 2개) |
| **리스폰 앵커 / 발광석** | - | - | - | - | - | - | - | 64 / 64 |
| **경험치 병** | - | - | - | 128 | - | 192 | - | 192 |
| **진주** | - | - | - | - | - | 32 | 48 | 96 |
| **용암 / 물 / 조약돌** | - | - | - | - | ✓ | - | - | - |
| **곡괭이 (다이아)** | - | - | - | - | Eff 3 | - | - | 네테 (Eff 5, Fort 3) |
| **거미줄** | - | - | - | - | 8 | - | - | 64 |
| **참나무** | - | - | - | - | 64 | - | - | - |
| **금사과 / 인챈트 금사과** | - | - | - | 64 (오프) | 13 (인벤) | 192 (인벤) | 192 (인벤) | 64 (인벤) |
| **고기** | - | - | 20 (오프) | - | 32 | - | - | - |
| **포션 (강화 효과)** | - | - | H2/S2/St2/R2 | H2/S2 | - | S2/Sp2/FR | St2/Sp2/Lp2 | St2/Sp2 |

**약어**: H=Healing, S=Speed, St=Strength, R=Regen, FR=FireRes, Sp=Swiftness, Lp=Leaping. 숫자=amplifier. U3=Unbreaking 3, M1=Mending 1, P5=Power 5, Pu2=Punch 2, Pi1=Piercing 1, MC=Multishot, QC=Quick Charge.

---

## 3. 28개 피처 시스템 매트릭스

`CombatFeatures.java`에 등록된 전체 28개 피처. 각 피처의 **활성/비활성 여부** = 8개 킷 중 1개 이상에서 발동되는지.

| # | 피처 | 인터페이스 | Vanilla 구현 | 활성? | 발동 경로 |
|---|------|-----------|-------------|:----:|----------|
| 1 | Armor | ArmorFeature | VanillaArmorFeature | ✅ | 갑옷 데미지 감소, EPF 캡 (25) |
| 2 | Attack | AttackFeature | VanillaAttackFeature | ✅ | 근접 공격 전체 (검/도끼/메이스), Mace Smash, Wind Burst |
| 3 | Critical | CriticalFeature | VanillaCriticalFeature | ✅ | 낙하 공격 (Mace Smash 포함) |
| 4 | Sweeping | SweepingFeature | VanillaSweepingFeature | ✅ | CRYSTAL 킷 Sweeping Edge 3 |
| 5 | Equipment | EquipmentFeature | VanillaEquipmentFeature | ✅ | 인챈트/방어구 attribute 적용 |
| 6 | Block | BlockFeature | VanillaBlockFeature | ✅ | 방패 차단 (Axe Shield Disable 포함) |
| 7 | Attack Cooldown | AttackCooldownFeature | VanillaAttackCooldownFeature | ✅ | 1.9+ 쿨다운 |
| 8 | Item Cooldown | ItemCooldownFeature | VanillaItemCooldownFeature | ✅ | 풍화, 진주 쿨다운 |
| 9 | Damage | DamageFeature | VanillaDamageFeature | ✅ | 데미지 파이프라인 (armor/ench/resist/absorption) |
| 10 | Effect | EffectFeature | VanillaEffectFeature | ✅ | 포션 효과 적용/만료 |
| 11 | Enchantment | EnchantmentFeature | VanillaEnchantmentFeature | ✅ | 인챈트 효과 전체 (Sharpness, Protection 등) |
| 12 | Explosion | ExplosionFeature | VanillaExplosionFeature | ✅ | 크리스탈/앵커/TNT 폭발 |
| 13 | Explosive | ExplosiveFeature | VanillaExplosiveFeature | ✅ | TNT/Wind Charge 엔티티 |
| 14 | Fall | FallFeature | VanillaFallFeature | ✅ | 낙하 데미지, Wind Charge/Mace fall protection |
| 15 | Exhaustion | ExhaustionFeature | VanillaExhaustionFeature | ✅ | 배고픔 소모 (스프린트/공격) |
| 16 | Food | FoodFeature | VanillaFoodFeature | ✅ | 음식 회복 (FoodPolicy로 대부분 차단) |
| 17 | Regeneration | RegenerationFeature | VanillaRegenerationFeature | ✅ | 자연 회복 (Regen 포션) |
| 18 | Item Damage | ItemDamageFeature | VanillaItemDamageFeature | ✅ | 무기/갑옷 내구도 |
| 19 | Knockback | KnockbackFeature | VanillaKnockbackFeature | ✅ | 공격/폭발/엔드진 넉백 |
| 20 | Potion | PotionFeature | VanillaPotionFeature | ✅ | 포션 적용 (Splash/Lingering) |
| 21 | Bow | BowFeature | VanillaBowFeature | ✅ | 활 발사 (AXE/DPOT/UHC 킷) |
| 22 | Crossbow | CrossbowFeature | VanillaCrossbowFeature | ✅ | 쇠뇌 발사 (AXE/UHC/CRYSTAL) |
| 23 | Misc Projectile | MiscProjectileFeature | VanillaMiscProjectileFeature | ✅ | 풍화, 진주, 경험치병 던지기 |
| 24 | Projectile Item | ProjectileItemFeature | VanillaProjectileItemFeature | ✅ | 투사체 아이템 발사 |
| 25 | Spectate | SpectateFeature | VanillaSpectateFeature | ✅ | 관전 (CombatListener/SpectateCommand) |
| 26 | Player State | PlayerStateFeature | VanillaPlayerStateFeature | ✅ | 플레이어 상태 (낙하거리, 임펄스 컨텍스트) |
| 27 | Totem | TotemFeature | VanillaTotemFeature | ✅ | 토템 사용 (모든 킷) |
| 28 | Death Message | TrackingFeature | VanillaDeathMessageFeature | ✅ | 사망 메시지 (DeathMessageListener) |

**결과: 28/28 모두 활성.** 1.21.11 모던 바닐라 풀세트가 FFA PvP의 전 영역을 커버해요.

---

## 4. 158개 파일 전수 분류

### 4.1 디렉토리별 카운트

| 디렉토리 | 파일 수 | 주요 역할 |
|---------|:------:|----------|
| `io/github/togar2/pvp/` (루트) | 1 | 진입점 (MinestomPvP) |
| `damage/` | 3 | 데미지 타입 매핑, combat log |
| `enchantment/` (루트) | 3 | 인챈트 베이스, EntityGroup, 레지스트리 |
| `enchantment/enchantments/` | 4 | Damage/Protection/Mace/WindBurst 인챈트 구현 |
| `entity/explosion/` | 1 | EndCrystal 엔티티 |
| `entity/projectile/` | 8 | 화살/진주/포션/경험치/바람구슬 추상 |
| `enums/` | 3 | ArmorMaterial, Tool, ToolMaterial |
| `events/` | 17 | 커스텀 이벤트 (라이브러리 후크) |
| `feature/` (루트) | 5 | Feature 베이스, FeatureType, FeatureSet, Config, Registry |
| `feature/{armor,attack,attributes,block,cooldown,damage,effect,enchantment,explosion,fall,food,item,knockback,potion,projectile,provider,spectate,state,totem,tracking}/` | ~70 | 피처 인터페이스 + Vanilla 구현 |
| `player/` | 4 | CombatPlayer 추상/구현, 운동학, 플레이어 규칙 |
| `potion/effect/` | 5 | 포션 효과 베이스, 특수 효과 |
| `potion/item/` | 2 | 포션 타입 베이스/레지스트리 |
| `utils/` | 14 | 수학, 유틸, 정확도 향상 |
| `org/qoneq/minestom/combat/` | 1 | 1.21 폭발 서플라이어 (커스텀) |
| `org/qoneq/minestom/listener/CombatListener.java` | 1 | 전투 게이팅 (FFA/듀얼/파티) |
| `org/qoneq/minestom/model/` | 3 | 전투 관련 데이터 (PlayerStats, MatchResult, Elo) |
| **합계** | **158** | |

### 4.2 시스템별 파일 매트릭스

각 파일은 어느 피처 시스템에 속하는지, 활성 킷에서 발동되는지, 체감 가능 여부를 표시.

| 파일 | 시스템 | 활성? | 체감? | 비고 |
|------|--------|:----:|:----:|------|
| **damage/** | | | | |
| DamageTypeInfo.java | 데미지 메타 | ✅ | ✅ | 모든 damage type의 속성 매핑 (24개 타입 정의) |
| combat/CombatEntry.java | combat log | ✅ | ❌ | 킬 크레딧용 |
| combat/CombatManager.java | combat log | ✅ | ❌ | 킬 크레딧 추적 (DeathMessageListener 사용) |
| **enchantment/** | | | | |
| CombatEnchantment.java | 인챈트 베이스 | ✅ | ✅ | 41개 인챈트 베이스 클래스 |
| CombatEnchantments.java | 인챈트 레지스트리 | ✅ | ✅ | 41개 인챈트 등록 |
| EntityGroup.java | 데미지 분류 | 부분 | ❌ | UNDEAD/ARTHROPOD — Smite/Bane 용, PvE 없음 |
| enchantments/DamageEnchantment.java | 인챈트 | ✅ | ✅ | Sharp/Smite/Bane — Sharp 5 = 핵심 |
| enchantments/ProtectionEnchantment.java | 인챈트 | ✅ | ✅ | Prot/FF/Blast/PP/FP — EPF 계산 |
| enchantments/MaceEnchantment.java | 인챈트 | ✅ | ✅ | Density/Breach — 메이스 데미지 |
| enchantments/WindBurstEnchantment.java | 인챈트 | ✅ | ✅ | Wind Burst — 메이스 발차기 |
| **entity/explosion/** | | | | |
| CrystalEntity.java | 폭발 | ✅ | ✅ | End Crystal — CRYSTAL 킷 |
| **entity/projectile/** | | | | |
| AbstractArrow.java | 투사체 | ✅ | ✅ | 화살 베이스 (Power, Punch, Piercing) |
| Arrow.java | 투사체 | ✅ | ✅ | 일반 화살 |
| CustomEntityProjectile.java | 투사체 베이스 | ✅ | ✅ | 모든 커스텀 투사체 상위 |
| ItemHoldingProjectile.java | 투사체 인터페이스 | ✅ | ✅ | 진주/포션용 |
| ThrownEnderpearl.java | 투사체 | ✅ | ✅ | 진주 (쿨다운, 텔레포트, 5HP 대미지) |
| ThrownExperienceBottle.java | 투사체 | ✅ | ✅ | 경험치병 (NPOT/SMP/CRYSTAL) |
| ThrownPotion.java | 투사체 | ✅ | ✅ | 스플래시 포션 (DPOT/NPOT/SMP/MACE/CRYSTAL) |
| WindChargeProjectile.java | 투사체 | ✅ | ✅ | Wind Charge (MACE 킷) |
| **enums/** | | | | |
| ArmorMaterial.java | 도구 | ✅ | ❌ | 가죽/체인/철/다이아/네테/황금 재질 |
| Tool.java | 도구 | ✅ | ❌ | 도구 종류 (검, 도끼, 곡괭이 등) |
| ToolMaterial.java | 도구 | ✅ | ❌ | 갑옷 강도, 인챈트 가능 여부 |
| **events/** | | | | |
| AnchorChargeEvent.java | 앵커 | ✅ | ❌ | 리스폰 앵커 충전 |
| AnchorExplodeEvent.java | 앵커 | ✅ | ✅ | 앵커 폭발 (CRYSTAL 킷) |
| CrystalPlaceEvent.java | 크리스탈 | ✅ | ❌ | 크리스탈 설치 (이벤트 hook) |
| DamageBlockEvent.java | 블록 | ✅ | ❌ | 블록 데미지 (TNT) |
| EntityKnockbackEvent.java | 넉백 | ✅ | ✅ | 모든 넉백 발생 |
| EntityPreDeathEvent.java | 사망 | ✅ | ❌ | 사망 직전 |
| EquipmentDamageEvent.java | 내구도 | ✅ | ✅ | 장비 내구도 (갑옷/무기) |
| ExplosionEvent.java | 폭발 | ✅ | ✅ | 모든 폭발 (블록/엔티티 데미지 결정) |
| FinalAttackEvent.java | 공격 | ✅ | ✅ | 최종 공격 데미지 결정 직전 |
| FinalDamageEvent.java | 데미지 | ✅ | ✅ | 최종 데미지 결정 직전 |
| PickupEntityEvent.java | 픽업 | ✅ | ❌ | 화살/아이템 픽업 |
| PlayerExhaustEvent.java | 배고픔 | ✅ | ❌ | 허기 소모 |
| PlayerRegenerateEvent.java | 회복 | ✅ | ❌ | 자연/포션 회복 |
| PlayerSpectateEvent.java | 관전 | ✅ | ❌ | 관전 모드 |
| PotionVisibilityEvent.java | 포션 | ✅ | ❌ | 파티클 표시 여부 |
| PrepareAttackEvent.java | 공격 | ✅ | ✅ | 공격 가능 여부 (CombatListener 게이트) |
| TotemUseEvent.java | 토템 | ✅ | ✅ | 토템 발동 (모든 킷) |
| **feature/ (루트)** | | | | |
| CombatFeature.java | 베이스 | ✅ | - | 마커 인터페이스 |
| CombatFeatures.java | 레지스트리 | ✅ | - | 28개 피처 등록 |
| CombatFeatureSet.java | 컨테이너 | ✅ | - | 피처 묶음 |
| FeatureType.java | 메타 | ✅ | - | 29개 피처 타입 정의 |
| RegistrableFeature.java | 인터페이스 | ✅ | - | 이벤트 리스너 등록 베이스 |
| **feature/armor/** | | | | |
| ArmorFeature.java | 인챈트 | ✅ | ✅ | EPF 캡 (25), 갑옷 강도 |
| VanillaArmorFeature.java | 인챈트 | ✅ | ✅ | EPF 계산식 |
| **feature/attack/** | | | | |
| AttackFeature.java | 공격 | ✅ | ✅ | 공격 베이스 |
| AttackValues.java | 공격 | ✅ | ✅ | 공격 데미지/넉백 데이터 |
| CriticalFeature.java | 공격 | ✅ | ✅ | 크리티컬 1.5배 |
| SweepingFeature.java | 공격 | ✅ | ✅ | Sweeping Edge (CRYSTAL) |
| VanillaAttackFeature.java | 공격 | ✅ | ✅ | **핵심**: Sword/Axe/Mace + Mace Smash + Wind Burst |
| VanillaCriticalFeature.java | 공격 | ✅ | ✅ | 크리티컬 1.5배 |
| VanillaSweepingFeature.java | 공격 | ✅ | ✅ | Sweeping Edge 공식 |
| **feature/attributes/** | | | | |
| EquipmentFeature.java | 속성 | ✅ | ❌ | attribute 인챈트 합산 |
| VanillaEquipmentFeature.java | 속성 | ✅ | ❌ | attribute 계산 |
| **feature/block/** | | | | |
| BlockFeature.java | 블록 | ✅ | ✅ | 방패 차단 (Axe Disable 5초) |
| VanillaBlockFeature.java | 블록 | ✅ | ✅ | 방패 차단 공식 |
| **feature/config/** | | | | |
| CombatConfiguration.java | 메타 | ✅ | - | 피처 빌더 |
| CombatFeatureRegistry.java | 메타 | ✅ | - | 이벤트 노드 빌더 |
| DefinedFeature.java | 메타 | ✅ | - | 피처 정의 (deps) |
| FeatureConfiguration.java | 메타 | ✅ | - | 의존성 주입 |
| **feature/cooldown/** | | | | |
| AttackCooldownFeature.java | 쿨다운 | ✅ | ✅ | 1.9+ 쿨다운 |
| ItemCooldownFeature.java | 쿨다운 | ✅ | ✅ | 풍화/진주 쿨다운 |
| VanillaAttackCooldownFeature.java | 쿨다운 | ✅ | ✅ | 쿨다운 계산 |
| VanillaItemCooldownFeature.java | 쿨다운 | ✅ | ✅ | 쿨다운 적용 |
| **feature/damage/** | | | | |
| DamageFeature.java | 데미지 | ✅ | ✅ | 데미지 파이프라인 진입점 |
| VanillaDamageFeature.java | 데미지 | ✅ | ✅ | **핵심**: armor/ench/resist/absorption/EPF |
| **feature/effect/** | | | | |
| EffectFeature.java | 효과 | ✅ | ✅ | 포션 효과 적용/만료 |
| PotionColorUtils.java | 효과 | ✅ | ❌ | 포션 색상 (파티클) |
| VanillaEffectFeature.java | 효과 | ✅ | ✅ | 포션 효과 적용 |
| **feature/enchantment/** | | | | |
| EnchantmentFeature.java | 인챈트 | ✅ | ✅ | 인챈트 효과 합산 |
| VanillaEnchantmentFeature.java | 인챈트 | ✅ | ✅ | **핵심**: 인챈트 효과 전체 |
| **feature/explosion/** | | | | |
| ExplosionFeature.java | 폭발 | ✅ | ✅ | 폭발 진입점 |
| ExplosiveFeature.java | 폭발 | ✅ | ✅ | 폭발 엔티티 (TNT 등) |
| VanillaExplosionFeature.java | 폭발 | ✅ | ✅ | 폭발 등록 |
| VanillaExplosionSupplier.java | 폭발 | ✅ | ✅ | **핵심**: 크리스탈/앵커 데미지 ray-march |
| VanillaExplosiveFeature.java | 폭발 | ✅ | ❌ | TNT/크리스탈 explode 트리거 |
| **feature/fall/** | | | | |
| FallFeature.java | 낙하 | ✅ | ✅ | 낙하 데미지 베이스 |
| VanillaFallFeature.java | 낙하 | ✅ | ✅ | **핵심**: 낙하 + Wind/Mace fall protect |
| **feature/food/** | | | | |
| ExhaustionFeature.java | 배고픔 | ✅ | ❌ | 허기 소모 |
| FoodFeature.java | 음식 | ✅ | ❌ | 음식 회복 (FoodPolicy로 대부분 차단) |
| RegenerationFeature.java | 회복 | ✅ | ✅ | 자연/포션 회복 (Regen) |
| VanillaExhaustionFeature.java | 배고픔 | ✅ | ❌ | |
| VanillaFoodFeature.java | 음식 | ✅ | ❌ | |
| VanillaRegenerationFeature.java | 회복 | ✅ | ✅ | |
| **feature/item/** | | | | |
| ItemDamageFeature.java | 내구도 | ✅ | ✅ | 무기/갑옷 내구도 |
| VanillaItemDamageFeature.java | 내구도 | ✅ | ✅ | 내구도 적용 |
| **feature/knockback/** | | | | |
| KnockbackFeature.java | 넉백 | ✅ | ✅ | 넉백 베이스 |
| KnockbackSettings.java | 넉백 | ✅ | ✅ | 넉백 설정값 |
| VanillaKnockbackFeature.java | 넉백 | ✅ | ✅ | **핵심**: 1.9+ 넉백 공식 |
| **feature/potion/** | | | | |
| PotionFeature.java | 포션 | ✅ | ✅ | 포션 적용 베이스 |
| VanillaPotionFeature.java | 포션 | ✅ | ✅ | 스플래시/잔류 포션 |
| **feature/projectile/** | | | | |
| BowFeature.java | 활 | ✅ | ✅ | 활 베이스 |
| CrossbowFeature.java | 쇠뇌 | ✅ | ✅ | 쇠뇌 베이스 |
| MiscProjectileFeature.java | 투사체 | ✅ | ✅ | 풍화/진주/경험치 |
| ProjectileItemFeature.java | 투사체 | ✅ | ✅ | 투사체 아이템 |
| VanillaBowFeature.java | 활 | ✅ | ✅ | **핵심**: 활 발사 (Power, Punch, Flame, Infinity) |
| VanillaCrossbowFeature.java | 쇠뇌 | ✅ | ✅ | **핵심**: 쇠뇌 (Quick Charge, Multishot) |
| VanillaMiscProjectileFeature.java | 투사체 | ✅ | ✅ | 풍화/진주 쿨다운, 텔레포트 |
| VanillaProjectileItemFeature.java | 투사체 | ✅ | ✅ | 투사체 발사 |
| **feature/provider/** | | | | |
| DifficultyProvider.java | 메타 | ✅ | ❌ | 난이도 |
| **feature/spectate/** | | | | |
| SpectateFeature.java | 관전 | ✅ | ❌ | 관전 베이스 |
| VanillaSpectateFeature.java | 관전 | ✅ | ❌ | 관전 처리 |
| **feature/state/** | | | | |
| PlayerStateFeature.java | 상태 | ✅ | ✅ | 플레이어 태그 (낙하거리 등) |
| VanillaPlayerStateFeature.java | 상태 | ✅ | ✅ | 태그 관리 |
| **feature/totem/** | | | | |
| TotemFeature.java | 토템 | ✅ | ✅ | 토템 사용 |
| VanillaTotemFeature.java | 토템 | ✅ | ✅ | 토템 발동 |
| **feature/tracking/** | | | | |
| TrackingFeature.java | 추적 | ✅ | ❌ | 추적 베이스 |
| VanillaDeathMessageFeature.java | 사망 | ✅ | ❌ | 사망 메시지 |
| **player/** | | | | |
| CombatMovementMath.java | 운동학 | ✅ | ✅ | 1.9+ 운동 공식 |
| CombatPlayer.java | 추상화 | ✅ | ✅ | 플레이어 인터페이스 (afterSprintAttack 등) |
| CombatPlayerImpl.java | 구현 | ✅ | ✅ | **핵심**: 커스텀 플레이어 (sprint knockback, velocity no-update) |
| VanillaPlayerRules.java | 규칙 | ✅ | ❌ | 게임모드 규칙 |
| **potion/effect/** | | | | |
| AbsorptionPotionEffect.java | 효과 | ✅ | ❌ | Absorption (Heart) |
| CombatPotionEffect.java | 효과 베이스 | ✅ | ✅ | 포션 효과 attribute 매핑 |
| CombatPotionEffects.java | 레지스트리 | ✅ | ✅ | 38개 포션 효과 등록 |
| GlowingPotionEffect.java | 효과 | ✅ | ❌ | Glowing (외곽선) |
| HealthBoostPotionEffect.java | 효과 | ✅ | ❌ | Health Boost (추가 HP) |
| **potion/item/** | | | | |
| CombatPotionType.java | 타입 베이스 | ✅ | ✅ | 포션 아이템 베이스 |
| CombatPotionTypes.java | 레지스트리 | ✅ | ✅ | 40개 포션 타입 |
| **utils/** | | | | |
| AccurateLatencyListener.java | 핑 | ✅ | ❌ | keep-alive 핑 정밀도 |
| CombatTargetFilter.java | 격리 | ✅ | ✅ | **격리 시스템**: duel 간 투사체/폭발 격리 (PvP 체감) |
| CombatVersion.java | 메타 | ✅ | - | 1.9/1.21 버전 enum |
| EffectUtil.java | 효과 | ✅ | ❌ | 효과 유틸 |
| EntityUtil.java | 엔티티 | ✅ | ❌ | 이름/팀 컬러 |
| FluidUtil.java | 유체 | ✅ | ❌ | 물/용암 검사 |
| KnownMovement.java | 운동 | ✅ | ✅ | 클라이언트 위치 추측 (velocity no-update 핵심) |
| ModifierId.java | 메타 | ✅ | - | attribute modifier id |
| PotionFlags.java | 메타 | ✅ | - | 포션 NBT flag |
| ProjectileUtil.java | 투사체 | ✅ | ❌ | 투사체 유틸 |
| VanillaCobwebPhysics.java | 거미줄 | ✅ | ❌ | 거미줄 슬로우 |
| VanillaExplosionMath.java | 폭발 | ✅ | ✅ | 폭발 사운드 pitch 공식 |
| VanillaProjectileMath.java | 투사체 | ✅ | ✅ | 발사체 trajectory/물리 |
| ViewUtil.java | 유틸 | ✅ | ❌ | viewers + self |
| **org/qoneq/minestom/** | | | | |
| combat/Vanilla121ExplosionSupplier.java | 폭발 | ✅ | ✅ | **커스텀**: 1.21 폭발 (격리 시스템, KN/방화) |
| listener/CombatListener.java | 게이트 | ✅ | ✅ | **커스텀**: PrepareAttack/EntityDamage 게이트 |
| model/EloCalculator.java | 통계 | ✅ | ❌ | Elo 레이팅 |
| model/KitEloCodec.java | 통계 | ✅ | ❌ | 킷별 Elo |
| model/MatchResult.java | 결과 | ✅ | ❌ | 매치 결과 |
| model/PlayerStats.java | 통계 | ✅ | ❌ | 플레이어 통계 |

---

## 5. 체감 가능 / 불가능 경계

**체감 가능 (Phase 1)**: 활성 킷 8개에서 발동되는 모든 코드 경로. 위 매트릭스에서 `체감? = ✅` 인 100여 개 파일.

**체감 불가능 (Phase 2)**: 등록은 되어 있으나 활성 킷에서 발동되지 않는 경로.
- 비활성 인챈트 (Smite, Bane, Thorns, Frost Walker, Silk Touch, Flame, Infinity, Trident 인챈트, Lunge, Fishing 인챈트, Swift Sneak, Vanishing/Binding Curse) — **레지스트리 보존 필요** (NBT 정확도)
- 비활성 포션 효과 (Slowness, Haste, Mining Fatigue, Poison, Wither, Luck 등) — **레지스트리 보존 필요**
- 관전/사망 메시지/내구도 UI 등 — 사용자에게 안 보이지만 1:1 정확도 유지

**비활성 코드 (Phase 3 정리 대상)**: **현재 없음**. 28/28 피처가 활성이라 제거할 게 없음. 단, 다음 항목은 1.21.11 풀세트 유지를 위해 명시적 표시 + dead path 가드 대상:
- Trident (Loyalty/Channeling/Riptide/Impaling/Lunge)
- Fishing (Luck of the Sea/Lure)
- Bane/Smite (EntityGroup 의존, PvE 전용)
- Thorns (`CombatEnchantments`에 주석으로 명시)
- Frost Walker, Silk Touch
- Breeze Rod (1.21) — 미구현이지만 향후 MACE 확장 시 필요

---

## 6. Phase 1~3 작업 큐 (초안)

### Phase 1 — 체감 가능 영역 (깊고 깊은 바닐라 1:1 감사)

| 우선순위 | 영역 | 핵심 파일 | 비고 |
|:--------:|------|-----------|------|
| 🔴 P1 | Mace Smash + Wind Burst | VanillaAttackFeature, MaceEnchantment, WindBurstEnchantment | M3 미완 + 메이스 1.21 정밀 |
| 🔴 P1 | Sweeping Edge (1.21 reach 스케일링) | VanillaSweepingFeature, VanillaAttackFeature | M3 |
| 🔴 P1 | Wind Charge 폭발 + fall protect | WindChargeProjectile, VanillaExplosionSupplier, VanillaFallFeature | M2 일부, MACE 킷 핵심 |
| 🔴 P1 | End Crystal 폭발 ray-march | Vanilla121ExplosionSupplier, VanillaExplosionSupplier | CRYSTAL 킷 핵심, M2 일부 |
| 🟠 P2 | Ender Pearl 쿨다운 + 5HP | ThrownEnderpearl, VanillaItemCooldownFeature | M2 일부 |
| 🟠 P2 | 인챈트별 디테일 (Sharp 5, Fire Aspect 2, Knock 1, Sweep 3, Density 4, Breach 3, Wind Burst 2) | VanillaEnchantmentFeature, *Enchantment.java | 각 공식·난수·NBT |
| 🟠 P2 | 갑옷 인챈트 EPF 캡 (25) | VanillaArmorFeature, ProtectionEnchantment | |
| 🟠 P2 | 포션 효과별 (H2, St2, S2, R2, FR, Slowness) | VanillaPotionFeature, CombatPotionEffects | |
| 🟠 P2 | Bow (Power 5, Punch 2) + Crossbow (Quick Charge, Multishot) | VanillaBowFeature, VanillaCrossbowFeature | |
| 🟡 P3 | Arrow (피어싱, 인피니티, 픽업 타이밍) | AbstractArrow, Arrow | |
| 🟡 P3 | Trident, Mace attribute (난수, sweep, knockback) | VanillaKnockbackFeature | |
| 🟡 P3 | Totem 발동 (사망 방지, 인챈트 부여) | VanillaTotemFeature | |
| 🟡 P3 | Attack Cooldown (1.9+ 공식) | VanillaAttackCooldownFeature | |
| 🟡 P3 | Fall Damage (Wind Charge/Mace 보호) | VanillaFallFeature | |
| 🟢 P4 | Knockback (스프린트, 점프, 임팩트) | VanillaKnockbackFeature | |
| 🟢 P4 | Item Damage (내구도, Unbreaking, Mending) | VanillaItemDamageFeature | |
| 🟢 P4 | 폭발 데미지 (앵커, TNT) | VanillaExplosionSupplier | |
| 🟢 P4 | Shield block (Axe Disable 5초) | VanillaBlockFeature | |

### Phase 2 — 체감 불가능 영역 (정밀 일치)

| 영역 | 핵심 파일 | 비고 |
|------|-----------|------|
| NBT 직렬화 (아이템, 엔티티, 블록) | Minestom 표준 — 우리는 직렬화 안 함 | 1:1 검증만 |
| 패킷 인코딩 | Minestom 표준 | |
| 인챈트 NBT (41개 전수) | CombatEnchantments, CombatEnchantment | 비활성 인챈트도 NBT 정확도 유지 |
| 포션 NBT (40개) | CombatPotionTypes, CombatPotionEffect | 비활성 포션도 NBT 정확도 |
| Death Message | VanillaDeathMessageFeature, DeathMessageListener | |
| Spectate | VanillaSpectateFeature, SpectateCommand | |

### Phase 3 — 비활성 경로 명시 + 가드

비활성 인챈트/포션 코드는 **삭제하지 않음** (1.21.11 풀세트 보존 + NBT 정확도). 대신:
- 비활성 경로 코드에 `@VanillaParity kept, no active kit path` 주석
- `CombatEnchantments.registerAll()`의 기존 주석(Thorns) 패턴 확장
- 통합 테스트는 활성 경로만 검증

---

## 7. 다음 단계 (Phase 1 진입 준비)

1. **P1 영역부터 매 수정마다 `VANILLA_AUDIT_KO.md`에 diff 추가**
2. **M3 (Sweeping Edge) 마저 완료**
3. **단위 테스트**: 각 인챈트/포션/공격별 1:1 비교 (바닐라 서버 시뮬레이터)
4. **킷별 회귀 테스트**: 8개 킷의 체감 가능 경로 100% 커버

**예상 분량**: 체감 가능 100여 파일 × 평균 5~20개 핵심 공식 = 500~2000개 검증 포인트
**예상 기간**: 풀타임 1~2주 (이전 추정 유지)

---

*Last updated: Phase 0 — 파일 인벤토리 + 활성 킷 매트릭스 + Phase 1~3 큐 도출*
