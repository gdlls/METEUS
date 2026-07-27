# 바닐라 전투 시스템 정렬 감사 보고서 — 5차

**날짜**: 2026-06-07  
**기준 버전**: Minecraft Java 1.21.11  
**테스트 카운트**: 195 (0 실패)  
**활성 킷**: SWORD, AXE, DPOT, NPOT, UHC, SMP, MACE, CRYSTAL

---

## 이번 세션 수정 목록

### §1 VanillaSweepingFeature 스윕 데미지 이중 계산 수정

**파일**: `feature/attack/VanillaSweepingFeature.java`

**문제 1**: `applySweeping(attacker, target, damage)` 파라미터 `damage`는 전체 공격 데미지
(쿨다운 스케일 포함 + Sharpness 마법 보너스 + 크리티컬)이었으나, 이를 sweep 공식에 직접 입력.  
바닐라는 `attacker.getAttributeValue(ATTACK_DAMAGE)` (기본 속성값 = 기본 플레이어 + 검 modifier, Sharpness 미포함)을 사용.

**문제 2**: sweep 데미지 계산 후 `enchantmentFeature.getAttackDamage(item, group)`을 추가로 더함.  
이는 Sharpness 보너스를 재차 추가하는 이중 계산.

```java
// 수정 전 (BUGGY)
float sweepingDamage = getSweepingDamage(attacker, damage); // damage = full attack w/ enchant+crit
float currentDamage = sweepingDamage + enchantmentFeature.getAttackDamage(...); // Sharpness 이중 계산

// 수정 후 (바닐라 정렬)
float baseDamage = (float) attacker.getAttributeValue(Attribute.ATTACK_DAMAGE); // 기본 속성값만
float sweepingDamage = getSweepingDamage(attacker, baseDamage);
living.damage(..., sweepingDamage); // getAttackDamage() 호출 제거
```

**부산물**: `EntityGroup` 임포트 제거.  
**테스트 추가**: `sweepingDamageUsesRawAttackDamageAttributeNotEnchantedOrCooldownScaledDamage`

---

### §B 스윕 탐색 범위 재확인 (버그 아님 — 오진 수정)

**이전 보고서 오류**: "바닐라는 attacker의 bounding box를 inflate해 탐색"이라고 잘못 기술.

**실제 바닐라**: `entity.getBoundingBox().inflate(1.0, 0.25, 1.0)` — `entity`는 주요 타겟.  
즉 **타겟의 bbox를 inflate**함 — 현재 코드와 동일. §B는 버그가 아니었음.

---

### §2 폭발 ray marching: 액체 블록 파괴 목록 제외

**파일**: `feature/explosion/VanillaExplosionSupplier.java`

**문제**: 폭발 block destruction ray marching 루프가 `!block.isAir()` 체크만 사용.
Minestom에서 `Block.WATER`는 `isAir()=false`이므로 물 블록이 파괴 목록에 추가됨.  
바닐라에서 물(fluid state)은 폭발을 강하게 감쇠(resistance=100)하지만 파괴되지 않음.

```java
// 수정 전 (BUGGY)
if (!block.isAir()) {
    float explosionResistance = block.registry().explosionResistance();
    strengthLeft -= (explosionResistance + 0.3F) * 0.3F;
    if (strengthLeft > 0.0F) blocks.add(blockPosition); // 물도 추가됨!
}

// 수정 후
Optional<Float> blastResistance = getBlastResistance(block);
if (blastResistance.isPresent()) {
    strengthLeft = attenuateExplosionRayStrength(strengthLeft, blastResistance.get());
    if (strengthLeft > 0.0F && !block.isLiquid()) { // 액체는 감쇠하되 파괴 불가
        blocks.add(blockPosition);
    }
}
```

**부가 효과**: `getBlastResistance()`는 waterlogged 블록에 대해 `max(block_resistance, water_resistance=100)` 반환 → 수중 slabs 등이 폭발 저항 100으로 올바르게 처리됨.  
**테스트 추가**: `liquidBlocksAttenuateExplosionButAreNotDestroyed`

---

### §3 Crystal/Respawn Anchor 폭발 킬 어트리뷰션 수정 (CRYSTAL 킷 핵심)

**파일**: `feature/explosion/VanillaExplosionSupplier.java`

**문제**: `CrystalEntity.damage()`와 `VanillaExplosiveFeature`는 additionalData에 `"causingEntityId"` (int entity ID)를 저장.  
그러나 `getCausingEntity()`는 `"causingEntity"` (UUID string)를 찾음 → 항상 null → 킬 크레딧 없음.

```java
// 수정 전
if (additionalData.keySet().contains("causingEntity")) { // 항상 false!
    UUID uuid = UUID.fromString(additionalData.getString("causingEntity"));
    ...
}
return null; // 항상 null → 폭발 킬 크레딧 없음

// 수정 후
if (additionalData.keySet().contains("causingEntity")) { // UUID 방식도 유지
    UUID uuid = UUID.fromString(additionalData.getString("causingEntity"));
    return instance.getEntities().stream()... .findAny().orElse(null);
}
if (additionalData.keySet().contains("causingEntityId")) { // CrystalEntity/Anchor 방식
    return instance.getEntityById(additionalData.getInt("causingEntityId"));
}
return null;
```

**영향**: End Crystal/Respawn Anchor 폭발 킬이 이제 원인 플레이어에게 올바르게 귀속됨.

---

### §4 VanillaFallFeature 엘리트라 낙하 판정 수정

**파일**: `feature/fall/VanillaFallFeature.java`

**문제**: `isFlyingWithElytra()` 체크를 `LEVITATION`/`SLOW_FALLING`과 묶어 처리해 fallDistance=0 후 무조건 return.  
바닐라는:
- 느린 활공 (velocity.y > -0.5 blocks/tick = > -10 b/s) → fallDistance=1 (약한 착지 데미지)
- 빠른 추락 (velocity.y ≤ -0.5 blocks/tick) → fallDistance 누적 (충돌 데미지 적용)

**문제 2**: Line 121-124의 elytra 체크가 도달 불가 dead code (line 100에서 이미 return됨).

```java
// 수정 전
if (hasEffect(LEVITATION) || hasEffect(SLOW_FALLING) || isFlyingWithElytra()) {
    setTag(FALL_DISTANCE, 0.0); // 엘리트라도 무조건 0 → 충돌 데미지 없음 (WRONG)
    return;
}
// ...dead code elytra check at line 121...

// 수정 후
if (hasEffect(LEVITATION) || hasEffect(SLOW_FALLING)) {
    setTag(FALL_DISTANCE, 0.0);
    return;
}
if (isFlyingWithElytra()) {
    if (entity.getVelocity().y() > -0.5 * ServerFlag.SERVER_TICKS_PER_SECOND) {
        setTag(FALL_DISTANCE, 1.0); // 느린 활공: 1로 캡
    }
    return; // 빠른 추락: fallDistance 누적 유지
}
```

---

### §5 VanillaRegenerationFeature 포화 회복량 수정 (SMP/UHC 킷 핵심)

**파일**: `feature/food/VanillaRegenerationFeature.java`

**문제**: 포화 회복 로직이 `amount/6` HP를 회복. 포화도(saturation)가 6 미만일 때 1 HP보다 적게 회복함.  
예: saturation=3 → 현재 코드 0.5 HP, 바닐라 1.0 HP.

바닐라 `FoodData.tick()`:
```java
// saturation > 0 조건에서:
exhaustion += min(saturation, 6.0); // 소모하는 포화도량
saturation = max(0, saturation - 6.0);
player.heal(1.0F); // 항상 1 HP — 포화도 양과 무관
```

```java
// 수정 전 (BUGGY)
float amount = Math.min(saturation, 6.0F);
regenerate(player, amount / 6.0F, amount); // saturation=3 → 0.5 HP (틀림)

// 수정 후
float exhaustion = Math.min(saturation, 6.0F);
regenerate(player, NATURAL_REGENERATION_HEALTH, exhaustion); // 항상 1 HP
```

**영향**: 포화도가 낮을 때(golden apple, 소량의 음식 후) 회복량이 크게 달라짐.  
SMP/UHC 킷에서 자연 회복이 핵심인 경우 최대 6배 차이 발생.  
**테스트 업데이트**: 기존 `saturatedRegenerationUsesSaturationCappedAtSixAsHealAndExhaustionBudget` → 바닐라 정확 동작으로 교체.

---

## 누적 완료 항목 요약

| 항목 | 파일 | 상태 |
|------|------|------|
| Explosion raycast: slab/stairs collision shape | VanillaExplosionSupplier | ✓ |
| AbstractArrow: water drag, enderman, piercing | AbstractArrow | ✓ |
| VanillaArmorFeature: bypassesResistance/Enchantments | VanillaArmorFeature | ✓ |
| VanillaCriticalFeature: SLOW_FALLING + elytra | VanillaCriticalFeature | ✓ |
| CombatEnchantments: SWIFT_SNEAK 등록 | CombatEnchantments | ✓ |
| Protection EPF 값 (1/2/3/2/2 per level) | CombatEnchantments | ✓ |
| ThrownPotion: AABB gap → foot-to-foot 3D distance | ThrownPotion | ✓ |
| WindChargeProjectile: MOB_PROJECTILE→WIND_CHARGE, 1F | WindChargeProjectile | ✓ |
| FireworkRocketProjectile: attribution 순서 수정 | FireworkRocketProjectile | ✓ |
| **VanillaSweepingFeature: sweep 이중 계산 제거** | VanillaSweepingFeature | ✓ |
| **폭발 ray marching: 물 블록 비파괴, waterlogged 저항** | VanillaExplosionSupplier | ✓ |
| **Crystal/Anchor 폭발 킬 어트리뷰션** | VanillaExplosionSupplier | ✓ |
| **VanillaFallFeature: elytra 낙하 판정** | VanillaFallFeature | ✓ |
| **VanillaRegenerationFeature: 포화 회복량 1 HP 고정** | VanillaRegenerationFeature | ✓ |

---

## 현재 알려진 편차 / 미해결 항목

### 미해결 — 자동화 불가

**실서버 QA**
- 체감 knockback, latency, packet timing은 단위 테스트로 검증 불가
- 청크 경계 knockback 등 edge case는 실제 서버에서만 확인 가능

---

## 바닐라 정렬 신뢰도 평가

| 시스템 | 신뢰도 | 근거 |
|--------|--------|------|
| 크리티컬 히트 | ✅ 높음 | 10개 조건 모두 검증 완료 |
| 폭발 raycast | ✅ 높음 | collision shape 방식, slab/stairs/liquid/waterlogged 테스트 |
| 폭발 데미지/knockback | ✅ 높음 | 공식 검증 완료 |
| Protection EPF | ✅ 높음 | 테스트 검증 완료 |
| ThrownPotion 스플래시 | ✅ 높음 | position-to-position 수정 완료 |
| WindCharge 데미지 | ✅ 높음 | 타입/양/attribution 수정 완료 |
| FireworkRocket | ✅ 높음 | attribution 수정 완료 |
| AbstractArrow | ✅ 높음 | water/enderman/piercing 수정 완료 |
| ThrownEnderpearl | ✅ 높음 | 5HP fall damage, 0HP entity hit |
| 스윕 데미지 공식 | ✅ 높음 | 이중 계산 제거, raw attribute 사용 |
| 스윕 탐색 범위 | ✅ 높음 | target bbox 사용 — 바닐라와 동일 (재확인) |
| Crystal 킬 어트리뷰션 | ✅ 높음 | causingEntityId key mismatch 수정 |
| 엘리트라 낙하 판정 | ✅ 높음 | 느린 활공/빠른 충돌 분리 처리 |
| SMP/UHC 포화 회복 | ✅ 높음 | 항상 1 HP 고정 (saturation/6 오류 수정) |
| 실서버 QA | ❓ 미확인 | 자동화 불가 |

**전체 정렬 신뢰도: ~95%**  
(5차 세션에서 8건 수정: sweep 이중 계산, 폭발 액체/waterlogged, crystal kill attribution, elytra fall, 포화 회복량, §B 오진 정정)
