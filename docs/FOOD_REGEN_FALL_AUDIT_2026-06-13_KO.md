# 음식·재생·낙하 데미지 감사 보고서 (2026-06-13)

바닐라 Java 1.21.11 디컴파일 소스 (`FoodData.java`, `LivingEntity.java`, `Entity.java`, `Player.java`, `ExperienceOrb.java`) 직접 대조 기준.

## 1. 수정 사항

### 1.1 포화 재생 치유량 공식 (VanillaRegenerationFeature.java)

| | 수정 전 | 수정 후 (바닐라) |
|---|---|---|
| 치유량 | 고정 `1.0F` | `Math.min(saturation, 6.0F) / 6.0F` |
| saturation=3 | 1.0 HP | 0.5 HP |
| saturation=6+ | 1.0 HP | 1.0 HP |

**근거**: `FoodData.java:51-52` — `float $$4 = Math.min(this.saturationLevel, 6.0F); $$0.heal($$4 / 6.0F);`

소모 피로도는 기존 코드가 이미 `Math.min(saturation, 6)` 으로 올바름.

### 1.2 음식 킷 포화도 초기값 (FoodPolicy.java)

| | 수정 전 | 수정 후 |
|---|---|---|
| `FOOD_KIT_SATURATION` | `5f` | `20f` |

유저 명시 요구: 음식 킷은 풀 포화도(20.0f)로 시작.

### 1.3 자연 재생 킷별 활성화 (GeneralProtectionListener → FoodPolicyListener)

**문제**: `GeneralProtectionListener`가 `PlayerRegenerateEvent`를 **일괄 취소** — 음식 킷도 자연 재생 불가.

**수정**:
- `GeneralProtectionListener`에서 재생 이벤트 리스너 제거
- `FoodPolicyListener`에 조건부 리스너 추가: `shouldLockFood()` = true인 킷(비음식)만 취소

결과: 음식 킷(SMP, UHC 등)은 바닐라 자연 재생 동작, 비음식 킷(SWORD, AXE 등)은 재생 차단 유지.

### 1.4 용암 내 낙하 거리 누적 (VanillaFallFeature.java)

**문제**: 용암 감지 시 `return` (early exit) → 낙하 거리가 영원히 0.

**바닐라 동작**:
- `baseTick()`: `fallDistance *= 0.5` (매 틱 반감)
- `checkFallDamage()`: `fallDistance += abs(dy)` (독립적으로 누적, 물만 차단)

**수정**: `return;` 제거 → 반감 후 누적 계속 진행.

## 2. 검증 완료 항목 (수정 불필요)

| 시스템 | 검증 내용 | 결과 |
|---|---|---|
| 일반 재생 | food>=18, 80틱, 1.0F 치유, 6.0F 피로 | 일치 |
| 기아 데미지 | food<=0, 80틱, 난이도별 HP 하한 (Easy>10, Normal>1, Hard=무제한) | 일치 |
| 피로 상수 | 블록파괴 0.005, 점프 0.05, 스프린트점프 0.2, 스프린트미터 0.1, 수영 0.01, 공격 0.1, 허기효과 0.005/틱, 임계 4.0, 최대 40.0 | 일치 |
| 음식 포화도 복원 | `nutrition * saturationModifier * 2.0F` | 일치 |
| 낙하 공식 | `floor((distance + 1e-6 - safeFallDistance) * fallDamageMultiplier)` | 일치 |
| 임펄스 컨텍스트 | `Math.min(fallDistance, impactY - landingY)`, 40틱 유예 | 일치 |
| 방어구 내구도 | `max(1, (int)(damage / 4.0F))` | 일치 |
| 언브레이킹 | 도구: `nextInt(level+1) > 0`, 방어구: 60% 실패 후 도구 공식 | 일치 |
| 멘딩 | 2 내구도/XP, 잔여 XP 재귀 분배, `leftover = xp - repaired * xp / potential` | 일치 |
| 방패 차단 | 5초 도끼 비활성, 0.25초 차단 지연, 90° 차단 각도 | 일치 |
| 토템 | HP 1 복원, DeathProtection 효과 적용, void 바이패스 | 일치 |
| 유체 시뮬레이션 | 물 5틱/용암 30틱(오버월드), dropOff 물1/용암2, 소스 변환 | 일치 |
| 킷 무관 삭제 | 10파일 삭제, 잔여 참조 0건 | 확인 |

## 3. 테스트

- **277개 전체 통과**, 0 실패
- 신규/수정 테스트: `saturatedRegenerationHealsVariableAmountBasedOnSaturation`
- `mvn clean package` BUILD SUCCESS

## 4. 잔여 편차 (변동 없음)

이전 보고서의 편차 목록 유지 — 이번 감사에서 추가/해소된 편차 없음:
- 윈드차지 AIM_DEFLECT 미구현
- 엔더마이트 스폰 없음
- 폭발 블록 드랍 생략
- 유체 canPassThroughWall 미구현
- waterlogged 유체 자체 확산 안 함
