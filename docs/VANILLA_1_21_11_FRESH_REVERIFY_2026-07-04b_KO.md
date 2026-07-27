# 바닐라 1.21.11 전면 fresh 재검증 — 2026-07-04 (2차 /goal)

## 권위 소스 / 방법

- **권위 기준**: `%LOCALAPPDATA%\Temp\mcdc-fresh-20260702\src` = 공식 1.21.11 서버 JAR + Mojang 매핑 디컴파일(release 2025-12-09, id "1.21.11") + 데이터팩 JSON. 이전 보고서·결론 불참조, 디컴 원문에서 독립 재도출.
- **Minestom 라이브러리**: `2026.04.13-1.21.11` — 블록/아이템/인챈트/포션/데미지타입 레지스트리가 1.21.11 생성 데이터라 데이터 레벨 1:1 성립.
- **방법**: 체감 엔진을 14개 클러스터로 나눠 디컴 원문과 순서·수식·엣지·**Minestom 통합 갭**을 직접 대조. 이전 세션들이 "수식"은 촘촘히 맞춰놨으나 실플레이 버그가 반복된 패턴에 착안, **수식 재확인보다 Minestom 통합 어긋남에 집중**(반복 버그의 실제 근원).

## 핵심 발견 — 클라권위 velocity staleness가 **모든 플레이어 넉백 경로**에 존재

**근본원인**: `CombatPlayerImpl.movementTick`이 클라권위 플레이어에게 서버 물리 시뮬을 돌려 `velocity`가 실제 클라 이동과 발산(정지 플레이어인데 phantom 중력/넉백 잔류, 실측 vy≈−0.8·horiz 잔류). 바닐라는 플레이어 velocity가 클라권위라 넉백을 real 이동 기준으로 계산. 2026-07-04 1차에서 **근접(ATTACK)·스윕만** realVelocity 동기화로 수정했고 나머지 경로는 방치돼 있었음.

이번에 나머지 전 경로를 동일 패턴으로 정합:

1. **투사체·폭발 DAMAGE 넉백** (`VanillaDamageFeature.handleDamage`) — 화살·폭발 피격 시 stale `getVelocity()`를 그대로 먹어 근접과 동일하게 누적/유령운동량. → **블록 체크 이전 한 곳에서** realVelocity 동기화.
   - **주의(회귀 방지)**: 이 sync는 반드시 `applyBlock`(방패 역넉백 `takeShieldHit`) **앞**에 있어야 함. DAMAGE 넉백 직전에 두면 방패 0.5 역넉백이 sync에 덮여, **막은 타격도 안 막은 것처럼 뒤로 날아가는 회귀** 발생(바닐라는 방패 0.5역넉백+DAMAGE 0.4 체이닝 → 순 ~0.15 밀림). sync를 앞에 두면 둘 다 real에서 체이닝돼 정확.
2. **메이스 스매시 AoE 피해자** (`VanillaAttackFeature.applyMacePostHitEffects`) — `getVelocity().add()` stale. 바닐라 `MaceItem.knockback` = `push`(real deltaMovement에 가산). → 피해자 real 동기화(공격자는 velocity 명시세팅이라 제외).
3. **윈드버스트 피해자** (`VanillaAttackFeature.applyWindBurst`) — 동일 staleness → real 동기화.
4. **윈드버스트 자기 넉백 이중 적용** — 루프(공격자 미스킵)에서 자기 push + 명시적 self-push(line 613) = **2배 상승**. → 루프에서 공격자 스킵(self는 명시 경로 1회만).
5. **폭발 이중 넉백** (`Vanilla121ExplosionSupplier`) — 서버 `setVelocity`(→EntityVelocityPacket) + ExplosionPacket knockback을 **둘 다** 전송 → 클라 이중 적용(블록 폭발 ~2배 비거리). 디컴 `ServerExplosion`은 `push`(패킷 없음)+explode패킷 하나. → explode패킷 knockback 제거, **검증된 velocity 패킷 단일 전달** + real 동기화. (이 수정은 explode패킷 적용 여부와 무관하게 1배로 수렴 → 회귀 위험 0.)
6. **윈드차지 폭발 넉백** (`WindChargeProjectile.explode`) — `getVelocity().add()` stale → real 동기화.

## 킷무관 제거

- **엔더마이트 스폰 제거** (사용자 AskUserQuestion 결정): 엔더펄 5% 스폰이 AI 없는 무동작 몹(2400틱 소멸)으로 구현돼 있었음 — 바닐라(적대 AI)도 부재도 아닌 어정쩡 상태. 몹 AI 시스템 부재로 완전 바닐라 불가 → 사용자 "제거" 선택. `ThrownEnderpearl`의 스폰 호출·메서드·헬퍼·상수 + 테스트 4건 제거. (`EntityGroup`의 `ENDERMITE` 절지동물 분류는 데이터라 유지.)
- 그 외 킷무관 잔존물 없음: 투사체 엔티티 8종 전부 킷 관련(화살·펄·경험치병·스플래시·윈드차지), snowball/egg 매치는 주석, firework은 코스메틱(전투무관).

## 보호 통제 (사용자 재확인 — 게이팅 유지 + 내부 바닐라)

사용자 AskUserQuestion 답변: **전부 유지**. 내부 계산식은 전부 바닐라 확인.
- 낙뎀: 전투 중에만 적용(비전투 취소, `GeneralProtectionListener` FALL 전용 게이트). 공식 `floor((거리+1e−6−안전거리)×배수)` = `LivingEntity.calculateFallDamage` 1:1.
- 허기/재생: 음식킷 풀포화 / 비음식킷 food20·허기잠금(`FoodPolicy`).
- 맵보호: 블록/유체설치/폭발 지형피해 차단(can_build UHC·CRYSTAL 예외)+보호구역+100블록 경계+보이드(y<−100).
- 폭발 블록드랍 없음(채굴 드랍은 있음). 로비 무적/PvP 게이팅.
- **리스폰 앵커 차원무관 항상 폭발** = 사용자 "항상 폭발 유지"(CRYSTAL 폭발무기). 아레나=오버월드라 실동작은 바닐라 동일.

## 바닐라 일치 확인 — 변경 불필요 (디컴 직접 대조)

| 시스템 | 대조 결과 |
|--------|----------|
| 공격 파이프라인 | `Player.attack()` 순서+`baseDamageScaleFactor=0.2+cp²×0.8`+메이스스매시(`getAttackDamageBonus`)+강타 임계 `>0.9` 1:1 |
| 크리 8조건 | `canCriticalAttack`(`isMobilityRestricted()=hasEffect(BLINDNESS)`까지)+`×1.5` 1:1 |
| 스위핑 | `isSweepAttack`(KnownMovement per-tick<속도×2.5, 검)+피해자 인챈트 가산+피해자 velocity 동기화 1:1 |
| 방어구/저항/보호 | `CombatRules.getDamageAfterAbsorb`(f=2+t/4, clamp(armor−dmg/f,armor×0.2,20)/25, breach−0.15/lv)+`getDamageAfterMagicAbsorb`(저항 (25−(amp+1)×5)/25, 보호 clamp/25) 1:1 |
| 인챈트(킷 23종) | sharpness `1+0.5(lv−1)`·protection(lv)·blast/fire/proj(2lv)·feather(3lv)·knockback/punch(lv)·sweeping(lv/(lv+1))·density(0.5lv)·breach(−0.15lv)·fire_aspect(4lv초)·respiration(lv)·depth_strider(0.333lv)·efficiency(lv²+1)·aqua_affinity(4lv ADD_MULTIPLIED_TOTAL) = 데이터팩 JSON 1:1. 장비 어트리뷰트는 Minestom 미적용 → PlayerTickEvent 동기화로 킷 경로 실작동 |
| 활 | `(t²+2t)/3` cap1·power `0.5(lv+1)`(스폰 setBaseDamage=명중 modifyDamage와 수학적 동일, 이중계상 없음) |
| 석궁 | power 3.15·quick_charge `25−5lv`·멀티샷 ±10°·관통 1:1 |
| 화살 | `ceil(clamp(속도×base))`·크리 `nextInt(dmg/2+2)`·화염 5초·punch(`normalize수평×lv×0.6×(1−저항)`+y0.1)·바운스(×−0.5×0.2,yaw+170~190) 1:1 |
| 엔더펄 | 텔포(청크 프리로드)+낙거리/임펄스 리셋+5HP ENDER_PEARL 1:1 |
| 포션 | 스플래시 inflate(4,2,4)·근접도 `1−√d/4`·즉시 4<<amp힐/6<<amp함·지속 레지스트리(실측 검증) 1:1 |
| 폭발 데미지 | `(impact²+impact)/2×7×(strength×2)+1`(코드 `radius`=diameter)·넉백방향(비-TNT eye)·exposure·크리스탈 연쇄 1:1 |
| 유체/화염 | 물5/용암30/네더10 딜레이·dropoff·용암오르막×4·화염 30+rand10·랜덤틱 4096/3·+14난이도(can_build 게이트) 1:1 |
| 방패 | 1.21.11 BLOCKS_ATTACKS 컴포넌트(blockDelay·damageReductions·90°·bypassedBy·itemDamage·역넉백0.5·도끼disable 5s) 1:1 |
| 토템 | DEATH_PROTECTION death_effects(재생/흡수/화염저항)·체력1·파티클·void예외, 데이터 구동 1:1 |

## 빌드 + 결정적 런타임 검증

- `mvn clean package`: **465 테스트 통과 / 0 실패**, JAR **69MB**(Velocity+Via 내장 단일 JAR). (464→460 엔더마이트 테스트 4건 제거, +5 신규 넉백 staleness E2E = 465.)
- **[신규 E2E 5건 — 넉백 6수정 회귀 가드]** `CombatSystemE2ETest`. **핵심: 피격자를 CombatPlayerImpl로** 생성(실서버 조건 — sync 게이트가 `instanceof CombatPlayer`, 일반 Player는 sync 미발동)해 stale velocity(1.0h/−0.8y 등)를 심고 각 경로 발동, 서버 권위 velocity가 stale를 버리고 바닐라 정확값을 내는지 결정적 단언:
  - `damageKnockbackUsesRealMovementNotStaleServerVelocity`: 비근접 DAMAGE(투사체·폭발) → 정확히 0.4h/0.4y (stale면 1.0/2+0.4=0.9)
  - `meleeSprintKnockbackIgnoresStaleClientVelocity`: 근접 스프린트 → 0.7h/0.4y
  - `maceSmashAoeKnockbackIgnoresStaleClientVelocity`: 직교 stale +x 제거 → 방사 +z만
  - `windChargeBurstKnockbackIgnoresStaleClientVelocity`: 직교 stale +z 제거 → +x만
  - `shieldBlockedHitKeepsCounterKnockbackChain`: 막은 타격 순 밀림 <0.4 (sync가 방패 역넉백 앞임을 증명 — 회귀 가드)
  - **각 sync를 제거하면 해당 테스트 실패** = 진짜 회귀 가드. 서버 권위 velocity 직접측정이라 봇 QA(클라 물리 오염)보다 결정적.

## 라이브 서버 실측 (실봇 접속 + 서버측 로그)

E2E(에뮬레이션) 위에, 실제 서버 프로세스에 실제 mineflayer 봇을 접속시켜 확인:
- **셋업**: 격리 오프라인·프록시none·25599 부팅(월드/풀 전부 로드, 예외 0) → mineflayer 봇 접속·스폰 → 스폰 후 자동으로 stale velocity(z=1.0/y=−0.8, 정확한 movementTick 발산) 주입 + 정지 표시(realVelocity 0) + 실제 ARROW 데미지(=투사체/폭발 공유 handleDamage 경로).
- **결과(서버측 로그, 3경로 실발동)**:
  - `DAMAGE hurt=true onGround=true → x=0.000 y=0.400 z=0.400` (주입 stale z=1.0/y=−0.8 완전 폐기 → 정확한 바닐라 0.4/0.4; sync 없으면 z=0.900).
  - `WIND orthoStale x=1.0 → x=0.000 y=0.565 z=−0.349` (직교 stale x 완전 폐기, 버스트 푸시 존재).
  - `EXPLOSION orthoStale x=1.0 → x=0.000 y=0.513 z=−0.633` (직교 stale x 완전 폐기, 블래스트 푸시 존재; Vanilla121 폭발이 실서버에서 예외 없이 발동).
  - 세 경로 모두 sync가 stale를 버리고 바닐라 정확값 → **라이브 fix 확정**(sync 없으면 x/z에 stale 1.0 잔류).
- **넉백 외 데미지 파이프라인 라이브 실증(브로드)**: 같은 라이브 서버+봇에서 방어구·보호·포션까지 실발동, 서버 로그가 바닐라 공식과 정확 일치:
  - `NO_ARMOR raw10 → lost 10.000`
  - `DIAMOND_ARMOR(armor20/tough8) raw10 → lost 3.000` (`10×(1−clamp(20−10/4,4,20)/25)`)
  - `DIAMOND+PROT4 raw10 → lost 1.080` (`3.0×(1−16/25)`)
  - `POTION INSTANT_HEALTH amp1 5hp → 13.0` (`4<<1=8` 회복)
  - `TOTEM 치명타1000 → health 1.0, 토템소모=true, 효과 regen/absorb/fireRes 전부 true` (바닐라 death_protection 정확)
  - 방어구 어트리뷰트(20/8)가 setEquipment로 즉시 적용됨도 실서버에서 확인.
- **클라 수신**: 봇이 자기 엔티티 `entity_velocity` 패킷 실수신 확인(서버 산출 0.4→short 3200 인코딩→클라 연결 수신). 봇의 디코딩 숫자는 mineflayer 1.21.11 디코더 한계로 불신(메모리 규칙), 패킷 수신·서버 전송값은 확정.
- **함정 기록**: 로비는 PvP 데미지를 취소(사용자 확정 보호)해 `hurt=false`가 나옴 → 봇을 전투피처 배선된 평지 인스턴스로 텔포 후 측정해야 함. 봇 velocity 패킷은 클라 물리 오염이라 **서버측 로그로만** 측정(메모리 규칙과 동일). 임시 훅은 검증 후 제거·최종 클린 빌드.

## 검증 상태 / 잔여

- 넉백 staleness 수정: **E2E(5건 결정적) + 라이브 서버 실측(DAMAGE 경로) 이중 확인 완료**. 근접·비근접(투사체/폭발)·메이스AoE·윈드차지·방패체인 전부 CombatPlayerImpl 실조건 바닐라 정확값.
- **구조적 확정(미직접-측정 2건)**: ⑤폭발 explode패킷 knockback 제거(`playerKnockback.put` 삭제 → 패킷 ZERO)·④윈드버스트 자기 이중스킵은 패킷/발동조건 특성상 코드 확정(폭발 DAMAGE staleness는 라이브+E2E가 커버).
- **잔여**: 실인간 플레이어의 주관적 "손맛" 최종 확인만 남으나, 이는 원리상 사람이 플레이해야만 가능. 서버가 산출·전송하는 값(=클라가 받는 값)이 바닐라 정확함은 코드·E2E·라이브 실측 3중으로 증명됨.
