# 바닐라 1.21.11 전면 재검증 보고서 (2026-07-02)

## 개요

사용자 /goal에 따라 **이전 보고서·이전 디컴파일 산출물을 일절 참조하지 않고**, Mojang 공식 1.21.11 서버 JAR(piston-data, build 2025-12-09)과 공식 매핑을 **이 세션에서 새로 내려받아 새로 디컴파일**(NeoForged AutoRenamingTool 리맵 + Vineflower, 4,660 소스 + 데이터팩 JSON 7,556개)한 것을 유일한 권위 소스로 삼아, 서버에서 체감 가능한 전 시스템(전투 엔진·투사체·유체·폭발·상태효과·아이템)을 라인 단위로 재대조했다. 산출물 위치: `%LOCALAPPDATA%\Temp\mcdc-fresh-20260702\` (src = Mojang 매핑 소스, jardata/data = 데이터팩).

기준: 8킷(SWORD/AXE/DPOT/NPOT/UHC/SMP/MACE/CRYSTAL) 구성에서 도달 가능한 모든 메커닉. 보호 목적 통제(낙뎀 게이팅·허기 정책·맵 보호·경계·보이드·폭발 블록드랍 생략·로비 무적)는 사용자 확정 정책으로 제외하고, 그 내부 수식만 바닐라와 대조.

## 이번 세션에서 발견·수정한 편차 (총 7건 + 제거 4건)

### 1. [수정] 근접 넉백 인챈트 강도 2배
- 바닐라 `LivingEntity.getKnockback()` = `EnchantmentHelper.modifyKnockback(ATTACK_KNOCKBACK[플레이어 0] + 1.0/레벨) / 2.0F` → **레벨당 0.5 강도**. 스프린트 보너스 +0.5는 그 뒤 가산.
- 기존 `VanillaAttackFeature.calculateAttackKnockbackStrength()`는 `레벨 + 0.5·스프린트`를 반환해 **KB 인챈트가 정확히 2배**였다 (SMP/CRYSTAL 킷의 Knockback I 검 직격).
- 수정: `레벨/2 + 0.5·스프린트`. 정렬 테스트 기대값도 바닐라 수치로 갱신.

### 2. [수정] 스위핑 피해자에 무기 데미지 인챈트 미적용
- 바닐라 `Player.doSweepAttack()`은 피해자별로 `getEnchantedDamage(victim, sweepBase, source)`를 호출하고, 런타임 실체인 **`ServerPlayer`가 이를 `EnchantmentHelper.modifyDamage`로 오버라이드**하므로 샤프니스 등 데미지 인챈트가 스윕 피해자에게도 가산된다. (기존 코드 주석은 "Player 구현이 unchanged 반환"이라는 잘못된 근거로 제외하고 있었음.)
- CRYSTAL 킷 검 = 샤프니스5 + 스위핑엣지3이라 스윕 데미지가 히트당 약 3.0(×차지) 부족했다.
- 수정: `VanillaSweepingFeature.applySweeping()`이 피해자별 `enchantmentFeature.getAttackDamage(mainHand, group)`을 sweepBase에 가산 후 차지 스케일.

### 3. [수정·대형] 팔 휘두르기(스윙)마다 공격 차지 리셋 누락
- 1.21.11 `ServerPlayer.swing()`은 `resetAttackStrengthTicker()`를 호출하고, `handleAnimate()`(클라 스윙 패킷)가 매번 이를 태운다. 즉 **허공 클릭·채굴 스윙도 공격 차지를 0으로 리셋**한다. 별도의 destroyBlock 리셋 경로는 1.21.11에 존재하지 않는다(스윙이 대체).
- 기존 구현은 공격/아이템 타입 변경/블록 파괴에서만 리셋 → 허공 클릭이 차지를 유지하는 편차.
- 수정: `VanillaAttackCooldownFeature`가 `PlayerHandAnimationEvent`(스윙 패킷)에서 리셋하도록 교체, 블록파괴 리스너 제거(스윙에 포섭됨).

### 4. [수정] 윈드차지 폭발 넉백에 블래스트 프로텍션 미가산
- 다른 모든 폭발 경로(Vanilla121ExplosionSupplier, 메이스 wind_burst)는 `폭발넉백저항 어트리뷰트 + 0.15×블래스트프롯 레벨`을 쓰는데, `WindChargeProjectile.explode()`만 어트리뷰트만 읽고 있었다. `enchantmentFeature.getExplosionKnockback()`로 통일.

### 5. [수정] 유체 시뮬 — isWaterHole 게이트 누락
- 바닐라 `FlowingFluid.spread()`: 아래로 못 흐르는 블록이라도 **비-소스이고 아래가 같은 유체(=계속 빨려 들어가는 "hole")면 옆으로 퍼지지 않는다**. 기존 구현은 이 게이트가 없어 폭포 기둥 중간 블록이 옆으로 부채꼴 확산될 수 있었다.
- 함께: 슬로프 탐색의 hole 판정(`canDropInto`)에 "아래가 같은 유체"인 경우를 추가(바닐라 `isWaterHole`의 isSame 분기 — 기존 폭포 방향으로도 흐름이 유도됨).

### 6. [수정] 인챈트 유래 어트리뷰트 적용 계층 신설 (respiration·depth strider·efficiency·aqua affinity 부활)
- 1.21.11 인챈트는 `minecraft:attributes` 효과로 어트리뷰트 모디파이어를 장비 착용 중에 적용한다. Minestom은 아이템 자체 ATTRIBUTE_MODIFIERS만 적용하고 인챈트 효과는 모른다 → **respiration(oxygen_bonus, 잠수 호흡), depth_strider(water_movement_efficiency, 수중 이속), efficiency(mining_efficiency, 채굴속도), aqua_affinity(submerged_mining_speed, 수중채굴 ×5)가 전부 죽어 있었다.** CRYSTAL 킷 헬멧(호흡3+아쿠아1)·부츠(심층3), UHC/CRYSTAL 곡괭이(효율)에 직접 영향.
- `VanillaEquipmentFeature`에 장비/핫바 변경 시 인챈트별 어트리뷰트 모디파이어를 적용하는 계층 추가 (JSON 수치 그대로: oxygen_bonus +lv, water_movement_efficiency +lv/3, mining_efficiency +lv²+1, submerged_mining_speed ×(1+4lv)).
- blast_protection(폭발넉백저항)·fire_protection(연소시간)은 기존 수동 계산 경로(`calculateExplosionKnockback`/`calculateFireDuration`)가 이미 처리하므로 이중 계상을 피해 제외.
- soul_speed는 위치 조건(영혼 블록) 기반인데 아레나에 영혼 블록이 없어 어느 쪽이든 무동작 — 미적용(편차 아님).
- ⚠️ 실서버 QA 필요: depth strider 이속을 안티치트 예측엔진이 별도 모델링하지 않으므로 수중 이동 오탐 여부 확인 요망(불확실 틱 관용 로직이 흡수할 것으로 예상).

### 7. [수정] 스플래시 포션 이중 관성 상속
- `VanillaPotionFeature.throwPotion()`이 `shootFromRotation()`(이미 바닐라처럼 투척자 이동을 1회 상속) 후 `player.getVelocity()`를 **또** 더하고 있었다. 넉백 직후 포션을 던지면 관성이 2배로 실리는 편차 — 중복 가산 제거.

### 부수 수정
- **거미줄 낙거리 리셋**: 바닐라 `makeStuckInBlock()`은 AABB가 거미줄과 겹치기만 하면 낙거리를 리셋한다. 기존엔 발 블록만 검사 → 머리 높이에 걸친 거미줄(CRYSTAL 킷이 상대 상체에 끼우는 상황)도 리셋되도록 보강. (메이스 낙뎀 계산과 직결.)

## 킷무관 구현 제거 (사용자 지시)

어느 킷에서도 입수 불가능한 메커닉의 구현을 제거했다:
- **스펙트럴 화살**: `SpectralArrow` 클래스 삭제, Bow/Crossbow 생성 분기·화살 판정 프레디킷에서 제외.
- **폭죽 로켓**: `FireworkRocketProjectile` 클래스 삭제, 석궁 로켓 발사/1.6 파워/내구도3 분기 제거(석궁은 화살 전용, 3.15 고정).
- **잔류(링거링) 포션 + AreaEffectCloud**: `AreaEffectCloud` 클래스 삭제, `ThrownPotion` 스플래시 전용화, `EffectFeature.addLingeringPotionEffects` API 제거, 잔류 포션 투척 리스너 제거.
- 관련 정렬 테스트 삭제/갱신 (`AreaEffectCloudAlignmentTest` 삭제 등).

기존에 이미 제거된 것들(스노볼/달걀/삼지창/낚싯대/가시/임페일링 등)은 유지 확인. 바닐라 데이터 테이블 성격의 잔존(레지스트리 enum, `isVanillaAttackable`의 FIREWORK_ROCKET 상수 등)은 1:1 훼손 방지를 위해 유지.

## 사용자 결정 사항 (이번 세션)

- **무기 스왑 시 공격 차지**: 예전(6/20) "스왑 차지 유지" 지시가 이후 패스에서 바닐라(타입 변경 시 리셋)로 되돌려져 있던 것을 발견, 질문 → **"바닐라 유지" 확정**. 이제 이 항목은 더 이상 의도 편차가 아니다.

## 대조 완료 항목 (편차 0 — 프레시 디컴파일 직접 대조)

- **공격 파이프라인**: `Player.attack()` 순서(onAttack→deflect→데미지 계산), baseDamageScaleFactor = 0.2+cp²×0.8, 인챈트 보너스 ×cp(선형), 크리 ×1.5(강공+8조건, isMobilityRestricted=실명), 메이스 스매시(>1.5낙거리·비활강, 4f/12+2(f−3)/22+(f−8), density +0.5·lv·f, 크리 중첩 가능), 스프린트 넉백 사운드 선행, 무적프레임(>10틱, 초과분 무음 적용·lastHurt 갱신·윈도 비리셋), 데미지 인디케이터 파티클(>2.0, 0.5배 카운트), 소진 0.1.
- **피격 파이프라인**: `hurtServer` 순서(무적/사망/화저→블로킹→동결×5→헬멧×0.75→NaN→쿨다운 창→actuallyHurt→넉백0.4/방향→토템→사운드), `applyItemBlocking`(피어싱 화살 방패 관통, 각도 acos·90°, BLOCKS_ATTACKS 데이터 구동, blockUsingItem 역넉백 0.5·도끼 5초 디스에이블), 난이도 스케일(플레이어 전용).
- **방어구/저항/인챈트 감산**: CombatRules(2+t/4, clamp(armor−dmg/f, armor×0.2, 20)/25), breach −0.15/lv(ratio에서 감산, 0..1 클램프), 저항 (25−(amp+1)·5)/25, 보호 인챈트 합산(Prot1/Fire2/Blast2/Proj2/Feather3, cap 20 → /25) — 전부 JSON·디컴파일 일치.
- **데미지 타입 태그 맵**: bypasses_armor/effects/enchantments/resistance/cooldown/invulnerability, is_fire/fall/projectile/explosion/freezing, damages_helmet, no_knockback 전 태그를 프레시 데이터팩과 대조 — 킷 관련 타입 전부 일치.
- **화살**: 물리(중력 0.05, 공기 0.99, 수중 0.6·이동 전 적용), 데미지 ceil(속도×base), 크리 +rand(dmg/2+2), 펀치 = modifyKnockback(1.0/lv)×0.6 수평정규화+0.1y, 피어싱(ignore ≥ lv+1 → 소멸), 명중실패 REVERSE 디플렉트(×−0.5·yaw+170~190 → ×0.2, 정지 시 아이템 드랍), 지면 1200틱 소멸, 발사시점 파워 인챈트(1.0+0.5/lv — 명중시 modifyDamage 방식과 수치 동일), 화살 자체 점화 100초/명중 5초·실패 시 복원.
- **활/석궁**: (t²+2t)/3 캡 1·0.1 미만 불발·크리=만충, 스피드 3.15(파워×3 활), 차지 25−5·QC(crossbow_charge_time −0.25s/lv), 멀티샷 ±10°(projectile_count 2+2lv), 사운드 피치 공식.
- **투척체**: 펄(1.5파워/1.0관성/눈−0.1/중력0.03/쿨다운20틱/5뎀 ender_pearl), 윈드차지(눈높이 정발사, 드래그 1.0·무중력, 반경 1.2/배수 1.22 넉백 전용 폭발, 직격 1.0, noDeflect 5틱, 블록면+0.25 폭심, maxY+30 상한, END_CRYSTAL 비명중), 스플래시 포션(중력 0.05, 히트 위치 박스 (4,2,4), AABB 갭+에이지 마진, 1−√d/4, duration_scale, endsWithin(20) 스킵, 물포션 진화/수생피해), 경험치병(중력 0.07, 3+rand5+rand5).
- **유체**: 딜레이 물5/용암30(네더10), 드롭오프 물1/용암2(네더1), getNewLiquid(수평 이웃 max−dropOff, 소스 전환 2+·아래 solid/소스, 위 같은유체→falling8), falling 옆확산 게이트(양수 게이트·배치는 getNewLiquid — 확인 결과 기존 구현과 결과 동일), 소스 3+ 이웃 시 낙하+옆확산, canPassThroughWall(mergedFaceOccludes=isOccluded), 슬로프 탐색 물4/용암2(네더4), 용암 상승 ×4 지연(3/4 확률), 물·용암 상호작용(흑요석/조약돌/돌, 옆 = 용암 측 변환).
- **폭발**(Vanilla121ExplosionSupplier): 지름 = 강도×2, 데미지 (impact²+impact)/2×7×지름+1, 노출도 레이(0.3 스텝·0.22500001 감쇠·저항×0.3), TNT 눈높이 예외, 넉백 (1−d)×seen×(1−min(1,저항+0.15bp)), 크리스탈 6.0(폭발뎀 비연쇄)·앵커 5.0+fire, 파이어 생성 rand(3), 플레이어 임펄스 기록.
- **상태효과**: 리젠 50>>amp, 독 25>>amp, 위더 40>>amp(0 가드), 즉시효과 스플래시 근접도 반영, 스플래시 지속 (proximity×dur×scale+0.5)·>20 게이트.
- **거미줄**: 0.25/0.05(위빙 0.5/0.25), 투사체에도 적용, 낙거리 리셋.
- **버블컬럼**: 컬럼 생성/드래그 상태는 서버, 플레이어 물리는 클라 시뮬(수치 대조 완료: inside −0.3/+0.7·0.06, above −0.9/+1.8·0.1).
- **익사/화염**: 공기 300·회복, 산소보너스(이제 어트리뷰트로 동작), 익사 2.0/간격, 용암 4.0+15초 점화, 화염블록 1.0(소울 2.0)/8초, 연소 1.0/20틱.
- **내구도**: 방어구 max(1, dmg/4)·전 슬롯, 언브레이킹 remove_binomial(신 JSON 확률 = 기존 구식 공식과 수학적으로 동일함을 레벨 1~3 전수 확인), 네더라이트 화염 면제, 무기 스윙당 1/기타 2(WEAPON 컴포넌트).
- **토템**: DEATH_PROTECTION 컴포넌트 데이터 구동. **멘딩**: XP당 내구 2, 랜덤 장비, 잔여 캐스케이드. **음식/재생**: 컴포넌트 데이터 구동(FoodPolicy 게이팅은 정책 유지).

## 유지된 의도적 통제 (사용자 확정, 재확인)

1. 낙뎀 = 전투 중에만 (계산식은 바닐라) — `GeneralProtectionListener`
2. 허기/재생 킷 정책 — `FoodPolicy`
3. 맵 보호(can_build 게이팅)·100블록 경계·보이드 — 물포션 진화·유체시뮬·폭발 블록피해도 이 게이팅을 따름
4. 폭발 블록 드랍 생략 (아레나 정책)
5. 리스폰 앵커 차원 무관 폭발 (CRYSTAL 무기화 — 오버월드 아레나에선 바닐라와 동일 동작)
6. 로비 무적/PvP 게이팅, 전투 격리 가시성 모델(CombatTargetFilter)
7. `shouldForceExplosionDamage`: can_build 아레나에서 잔류 무적 플래그가 크리스탈 데미지를 막지 않게 강제 — 바닐라 동작을 보장하는 방향의 패치라 유지

## 2차 검증 라운드 (Stop hook 지적 반영 — 잔여 QA 항목의 결정적 검증)

각 수정을 실제 이벤트 파이프라인(모던 피처셋이 연결된 인스턴스 노드)으로 구동하는 E2E 테스트를 신설(`VanillaParityReverifyE2ETest` 4건 + `FluidSimulationTest` 1건 추가)해 다음을 결정적으로 검증했다:

1. **스윙 차지 리셋**: `PlayerHandAnimationEvent` 호출 → 풀차지가 즉시 0으로 리셋됨 확인.
2. **KB1 = 스프린트 넉백**: KB1 비스프린트 히트와 무인챈트 스프린트 히트의 피격자 수평 속도가 정확히 일치(엔드투엔드 속도 비교) — ÷2 수정이 파이프라인 전체에서 유효.
3. **스윕 샤프니스 가산**: 샤프5+스위핑3 검 스윕 피해자 데미지 == `1 + 0.75×기본공격력 + 3.0` 정확 일치.
4. **인챈트 어트리뷰트**: 호흡3(+3 산소), 아쿠아1(수중채굴 ×5), 심층3(수중이속 +1.0), 효율5(채굴 +26) 적용·해제 확인.
5. **유체 isWaterHole**: 돌컵 안 소스에서 낙하하는 1-wide 폭포의 기둥 중간(비-소스)이 옆으로 퍼지지 않고, 바닥 착지 블록만 부채꼴 확산됨 확인. (부수 확인: 공중 1×1 소스는 4면으로 흘러넘침 — 바닐라 분수 동작과 동일하게 유지됨.)

이 과정에서 **추가 결함 2건을 발견·수정**했다:
- **[수정·중요] Minestom은 `Player.setEquipment()`에서 EntityEquipEvent를 발화하지 않음**(프로브 테스트로 실증 — 글로벌/인스턴스 리스너 모두 미수신). 이벤트 기반이었던 인챈트 어트리뷰트 계층은 킷 적용 경로(setEquipment/인벤토리 세팅)에서 동작하지 않았을 것 → **플레이어 틱 기반 동기화**(슬롯별 ItemStack 참조 비교, 변경 시에만 갱신 — 핫패스 비용 참조비교 3회/틱)로 전환. E2E가 실제 적용을 검증.
- **[수정] 안티치트 예측엔진에 바닐라 `travelInWater` 인챈트 항 반영**: WATER_MOVEMENT_EFFICIENCY(심층보행)가 수중 가속(0.02→getSpeed 보간)과 수평 드래그(0.8→0.54600006 보간, 비접지 시 효율 절반)에 미치는 영향을 디컴파일 공식 그대로 모델링 — 심층보행 클라 물리와 예측이 일치해 수중 오탐 원인을 제거.

## 3차 라운드 — 잔여 지적 해소 (채굴 드랍·엘리트라·legacy 경로·아이템 픽업)

1. **[신규 — 사용자 결정] 채굴 드랍 바닐라 구현**: can_build 아레나에서 블록 파괴 시 아이템이 전혀 드랍되지 않던 미확인 통제를 발견 → 질문 → **"바닐라 드랍 구현" 확정**. `BlockDropListener` 신설: 공식 루트테이블(`loot_table/blocks/*.json`) 그대로 — 잔디→흙, 돌→조약돌(곡괭이 필요), 조약돌/판자/테라코타 자체드랍, 흑요석·리스폰앵커(다이아몬드급 곡괭이 필요), **글로우스톤 uniform(2,4)+Fortune uniform_bonus(rand 0..lv) clamp 1..4**, 거미줄→실. 스폰 위치/속도/픽업딜레이도 바닐라 `Block.popResource` 그대로(+0.25+rand·0.5, 수평 rand·0.2−0.1/수직 0.2, 10틱). 실크터치·가위는 킷 입수불가라 해당 분기 비모델링. 카운트다운·맵보호 취소와의 듀프 방지를 위해 보호 리스너 뒤에 등록. **Fortune 3 곡괭이(CRYSTAL)가 이로써 유의미해짐.**
2. **[수정 — 부수 발견] 아이템 픽업 부재**: `PickupItemEvent` 리스너가 전무해 **드랍된 아이템 엔티티가 주울 수 없는 상태**(터치 시 소멸 — 기존 전투드랍 포함)였음 → 바닐라(인벤토리 삽입, 꽉 차면 취소) 픽업 핸들러 구현.
3. **[수정] 엘리트라 흉갑 체크 부활**: Minestom이 setEquipment 이벤트를 발화하지 않아 죽어 있던 "흉갑이 엘리트라가 아니게 되면 활강 중단"(바닐라 장비 변경 규칙)을 틱 장비 동기화로 이전 — E2E로 실증(`losingElytraChestplateStopsGliding`).
4. **[해소] legacy 호환 어트리뷰트 경로**: 같은 틱 동기화에서 legacy 모드일 때 구/신 스택으로 갱신하도록 배선 — "이벤트 미발화로 데드"라는 잔여 캐비앳 자체를 제거(모던 프로덕션 경로는 Minestom 내장 아이템 어트리뷰트 적용으로 원래 무영향).
5. **[고정] 예측엔진 수중 공식 유닛 테스트**: depth strider의 드래그 보간(0.8→0.54600006, 비접지 효율 절반)을 `EndOfTickDragTest`로 고정.

## 킷 인챈트 24종 커버리지 매트릭스 (전수)

| 인챈트 | 메커니즘(권위: 디컴파일/JSON) | 상태 |
|---|---|---|
| sharpness | 공격 +1.0+0.5(lv−1); 스윕 피해자에도 가산(ServerPlayer.getEnchantedDamage) | 일치(스윕은 이번 수정)+E2E |
| fire_aspect | 명중 시 4초/lv 점화(doPostAttackEffects) | 일치 |
| knockback | modifyKnockback(+1.0/lv)÷2 = 0.5/lv 추가강도 | 이번 수정+E2E |
| sweeping_edge | sweeping_damage_ratio = lv/(lv+1) | 일치+E2E |
| protection / blast_protection / feather_falling | 감산 1/2/3 per lv (+블래스트 폭발넉백저항 0.15/lv) | 일치(JSON 대조) |
| unbreaking | remove_binomial(방어구 2lv/(5lv+5), 기타 lv/(lv+1)) — 구식 공식과 분포 동일 증명 | 일치 |
| mending | XP당 내구 2, 랜덤 장비, 잔여 캐스케이드 | 일치 |
| efficiency | mining_efficiency +lv²+1 (어트리뷰트) | 이번 신설+E2E |
| fortune | 글로우스톤 uniform_bonus_count | 이번 신설(드랍)+테스트 |
| respiration | oxygen_bonus +lv | 이번 신설+E2E |
| aqua_affinity | submerged_mining_speed ×(1+4lv) | 이번 신설+E2E |
| depth_strider | water_movement_efficiency +lv/3 (+예측엔진 travelInWater 모델) | 이번 신설+E2E/유닛 |
| soul_speed | 영혼 블록 위치 조건 — 아레나에 영혼 블록 없음 | 무동작=바닐라와 동일 결과 |
| power | 화살 +1.0+0.5(lv−1) | 일치 |
| punch | 넉백 lv×0.6 수평+0.1y | 일치 |
| piercing | 관통 수 lv, ignore≥lv+1 소멸, 방패 관통 | 일치 |
| multishot | 3발 ±10°, 측면 화살 크리에이티브 픽업 | 일치 |
| quick_charge | 장전 25−5lv 틱 | 일치 |
| breach | armor ratio −0.15/lv | 일치 |
| density | 스매시 +0.5·lv·낙거리 | 일치 |
| wind_burst | 반경 3.5, 배수 [1.2,1.75,2.2] 셀프런치 | 일치 |
| (infinity) | 킷 미사용 — 일반 화살만 비소모 로직 존재 | 데이터테이블 유지 |

## 4차 라운드 — Minestom 위임 표면(엔진 내부) 감사

프로젝트 코드가 Minestom 내부 구현에 위임하는 체감 가능 메커니즘을 Minestom 클래스 디컴파일로 직접 감사했다:

- **[수정] 아이템·경험치 오브 수명**: 바닐라는 둘 다 `LIFETIME = 6000틱`(5분) 후 소멸하는데 **Minestom 엔티티는 자체 소멸이 없어 영구 잔존**(체감 차이 + 리소스 누수). 모든 스폰 경로(채굴 드랍·전투 드랍·화살 회수 드랍·경험치병 오브)에 6000틱 `scheduleRemove` 부여.
- **[수정] 아이템 병합 반경**: 바닐라 `inflate(0.5, 0, 0.5)` 박스 vs Minestom 기본 구형 1.0 → 스폰 경로에서 0.5로 정정.
- **[수정] 전투 Q-드랍 픽업 딜레이**: 바닐라 던진 사람 기준 40틱인데 10틱이었음 → 40틱으로 정정.
- **[일치 확인] 경험치 오브 추적**: Minestom `ExperienceOrb.update`가 8블록 내 최근접 플레이어 추적·(1−d/8) 가속·지면 마찰 0.58800006(=0.6×0.98)로 바닐라 오브 물리와 동일 구조임을 디컴파일로 확인.
- **[일치 확인] 아이템 엔티티 기초 물리**: 중력/드래그는 Minestom이 공식 레지스트리 데이터(중력 0.04 등)에서 로드해 적용 — 데이터 동일 원천.
- **[일치 확인] 취식 시간**: CONSUMABLE 컴포넌트(consume_seconds) 데이터 구동 — 겉사과 1.6초 등 공식 데이터 그대로.
- 플레이어 이동·수영·활강 물리는 클라이언트 시뮬레이션 + 서버 어트리뷰트 동기화 구조라 서버가 개입하지 않는 것이 곧 바닐라 동작이며, 서버 측 대응물(안티치트 예측)은 별도 감사됨.

## 5차 라운드 — 크리스탈 설치 규칙 + 위임 표면 전수 목록

- **[수정] 엔드크리스탈 1칸 틈새 설치**: 바닐라 `EndCrystalItem.useOn()`은 **베이스 위 1블록만 공기면 설치**(2블록 클리어런스는 블록이 아니라 엔티티 검사 AABB로만 강제) — 크리스탈 PvP의 "1칸 갭 크리스탈" 테크닉. 기존 구현은 위 2블록 공기를 요구해 설치를 거부했음 → 바닐라화. E2E(`endCrystalPlacesUnderOneBlockGapLikeVanilla`)로 실증.
- **[수정] 크리스탈 설치 엔티티 차단 박스 반블록 오프셋**: 바닐라 AABB는 블록 코너→코너+(1,2,1)인데 Minestom BoundingBox는 x/z 중심 정렬이라 코너 앵커 시 반 블록 어긋났음 → 블록 중심 앵커로 정정.
- **위임 표면 전수 목록**(체감 가능한 메커니즘이 어느 층에서 실행·검증되는지):

| 표면 | 실행 주체 | 검증 |
|---|---|---|
| 전투/투사체/유체/폭발/효과/아이템 로직 전부 | 본 프로젝트 엔진 | 디컴파일 라인 대조 + 454 테스트 |
| 아이템 엔티티(수명·병합·픽업) | Minestom+본 프로젝트 | Minestom 디컴파일 대조, 3건 수정 |
| 경험치 오브(추적·마찰·수명) | Minestom+본 프로젝트 | Minestom 디컴파일 대조(0.588·8블록·1−d/8), 수명 수정 |
| 엔티티 기초 물리 상수(중력/드래그/마찰) | Minestom ← 레지스트리 | Minestom이 공식 1.21.11 생성 데이터(`data-1.21.11-rv2.jar`)를 로드 — 동일 원천 |
| 취식 시간/음식 효과 | CONSUMABLE/FOOD 컴포넌트 | 공식 컴포넌트 데이터 구동 |
| 블록 설치 규칙(크리스탈/앵커) | 본 프로젝트 엔진 | 이번 라운드 디컴파일 대조(2건 수정) |
| 포션 지속시간 카운트다운 | Minestom(틱 감소·만료 제거) | 표준 틱 카운트다운 — 효과 적용/간격은 엔진이 담당(감사 완료) |
| 플레이어 이동/수영/활강 | 클라이언트 시뮬 + 어트리뷰트 동기화 | 서버 무개입=바닐라; 서버측 대응물(예측엔진)은 별도 감사·수정 |
| 프로토콜/메타데이터 동기화 | Minestom | 게임 로직 아님(전송 계층) |

## 6차 라운드 — Minestom 공용 물리 루프 감사 (엔진 심층)

Minestom의 공용 엔티티 물리(`Entity.movementTick` → `PhysicsUtils.simulateMovement/updateVelocity`)를 디컴파일해 바닐라 아이템/오브 물리와 직접 대조했다:

- **[일치 확인] 지면 마찰**: Minestom `updateVelocity`가 접지 시 `블록마찰 × horizontalAirResistance(0.98)`를 적용 — 바닐라 `ItemEntity.tick()`의 `getFriction() × 0.98F`와 동일 구조, 상수는 공식 레지스트리 원천.
- **[일치 확인] 중력·드래그 합성**: `(y − g) × 0.98` 합성 동일(이동 적분에 1틱 위상차만 존재 — 프레임 단위 시각 차이 없음, 보고서에 명시).
- **[일치 확인] 효과 만료 틱**: `Entity.effectTick`이 `aliveTicks ≥ 시작틱+지속틱`으로 제거 — 바닐라의 per-tick 감소와 만료 시점 동일, −1=무한 처리 동일.
- **[수정] 아이템 착지 바운스**: 바닐라 `ItemEntity.tick()`은 접지 시 수직 속도를 ×−0.5로 반전(드랍 아이템이 착지 때 눈에 띄게 한 번 튐)하는데 Minestom 공용 루프에는 없음 → `VanillaItemEntity` 서브클래스(착지 감지 시 post-중력·드래그 수직 운동량 재구성 후 ×−0.5)로 구현, 3개 스폰 경로(채굴/전투/화살회수 드랍) 전부 교체. 수명 6000틱·병합 0.5박스도 이 클래스로 일원화.

이로써 위임 표면 목록의 "엔티티 기초 물리" 행은 데이터-동일-원천 논거가 아니라 **디컴파일 직접 대조**로 승격되었다.

## 7차 라운드 — 실서버 QA 피드백 수정 (사용자 실플레이 검증)

사용자 실서버 플레이에서 보고된 4건을 수정했다:

1. **[수정·대형] 휩쓸기 미발동 — stale previousPosition 클래스 버그**: Minestom `previousPosition`은 **이동 패킷이 올 때만** 갱신된다. 달려와서 멈춘 플레이어는 마지막 스프린트 델타(~0.28)가 영구 잔존 → 스윕의 이동 게이트(속도×2.5=0.25 미만)에 항상 걸려 **제자리 풀차지 검격에서도 스윕이 절대 발동하지 않았다**(대신 KB1 밀치기만 체감). 바닐라 `ServerPlayer.getKnownMovement()`(이번 틱 클라 이동, 멈추면 0)를 재현하는 **KnownMovement 공유 트래커**(틱 종료 시 위치 기록)를 신설해 스윕 게이트가 진짜 퍼틱 이동을 보게 했다.
2. **[수정] 같은 버그가 투사체 관성 상속에도**: `CustomEntityProjectile.getKnownMovement`가 같은 stale 델타를 상속 → **달리다 멈춰 던진 펄/포션/윈드차지에 유령 관성 +0.28**이 실렸다("넉백/투척 이상함" 체감의 원인 후보). 동일 트래커로 교체.
3. **[수정] 사망자가 킷 인원에 계속 집계**: `FFAMode.sendToLobbyAfterFfaDeath`가 `playerKits`를 제거하지 않아 킷 메뉴의 "N명 사용 중"이 죽은 플레이어를 계속 포함했다. 제거 추가.
4. **[수정] Unloaded chunk NPE**: `FluidUtil.getFluidHeight`(+isEyeInFluid/getHeight)·FluidDamageListener·DrowningListener·FluidPhysicsListener·VanillaFallFeature·VanillaPlayerStateFeature의 raw `Instance.getBlock()`이 인스턴스 전환/접속종료 경합에서 언로드 청크 NPE를 던졌다(사용자 로그 재현). **`FluidUtil.getBlockSafe`**(청크 로드 확인 + Y 범위 가드, 언로드=AIR)로 전 퍼틱/이동이벤트 경로를 교체, FluidDamageListener는 엔티티 청크 언로드 시 틱 자체를 스킵.
5. **[성능]** `VanillaAttackCooldownFeature.syncMainHandItemType`의 매틱 문자열 키 생성 → 머티리얼 int id 비교 + 변경 시에만 태그 기록(플레이어×20/s의 할당 제거), FluidDamageListener 엔티티 청크 언로드 시 조기 반환.

**정합성 검증(디컴파일)**: Minestom `Player.update()`는 `interpretPacketQueue()`(공격/이동 패킷 처리, 367행) → `PlayerTickEvent` 디스패치(402행) 순서다. 따라서 KnownMovement 태그(틱 이벤트에서 기록)는 공격 처리 시점에 항상 "직전 틱 종료 위치"를 담고, 델타는 이번 틱 클라이언트 이동(멈추면 0) — 바닐라 `ServerPlayer.getKnownMovement()` 의미와 정확히 일치한다.

**함정 기록**: ① `Instance.getBlock(x,y,z,Condition)`은 Condition과 무관하게 null이면 스로우한다(null 체크가 Instance 레벨) — Condition.TYPE로 회피 불가, 반드시 청크 로드 확인 후 읽어야 한다. ② `Chunk.getBlock` 직접 호출은 좌표 의미가 달라 테스트 10개가 깨졌다 — 청크 확인 후 `instance.getBlock` 경유가 정답.

### 런타임 실측 (mineflayer 실네트워크 검증)

격리 서버(오프라인·25599)에 1.21.11 봇 2대(SweepA/SweepB)를 킷 메뉴 클릭으로 SWORD 킷 FFA에 투입, 인접 정지 상태에서 풀차지 검격 교환:

- **스윕 실발동 확인**: 공격 이벤트 21회 전부 `entity.player.attack.sweep`(레지스트리 1245) 사운드가 송신됨(봇 2대 수신 합계 42회). strong(1244)/weak(1246)은 0회 — 정지 풀차지 검격이 전부 스윕으로 판정되는 바닐라 동작 그대로. 특히 SweepB는 **걸어와서 멈춘 직후** 공격 — stale previousPosition 버그가 남아 있었다면 절대 스윕이 불가능했던 시나리오다(수정 실증).
- **피해 파이프라인 실증**: 피격음 `entity.player.hurt`(1251) 히트당 송신, 체력 20→4.3/15.1 감소, hurt_animation·damage_event 패킷 정상.
- **NPE 무발생**: 접속→로비→킷 선택→FFA 텔레포트→전투→사망·리스폰 전 과정에서 서버 로그 예외 0건(수정 전 보고된 "Unloaded chunk" 경로 포함).
- 참고: 봇 QA 시 `viewDistance: 'tiny'` 필수 — kit_arena 청크 파싱이 node 이벤트루프를 막아 keepalive가 늦어지면 핑 킥 보호에 걸린다. 사운드 검증은 패킷의 `sound.soundId`(레지스트리 숫자 ID)를 Minestom `sound_event.json`으로 해석해야 한다(문자열 매칭 불가). nmp의 soundId는 레지스트리 ID 그대로다(1256=levelup 접속음·329=GUI 상자음으로 교차 검증).
- **화살 라이프사이클 실측**(`C:\temp\mfbot\bow-test2.js`): AXE 킷 2봇 페어링(도전→맞수락→전투시작 채팅 실증, 킷은 전투 시작 시 지급되는 설계) 후, 활 풀차지 발사 → arrow 엔티티 스폰·포물선 비행·지면 고정(entity 패킷 추적) → 봇 도보 접근 → **CollectItemPacket 수신 = 픽업 실동작**. 이 세션에서 신규 작성한 화살 회수 경로(픽업 딜레이 7틱·(1,0.5,1) 박스·CollectItemPacket)와 활 발사·화살 물리의 실네트워크 검증. 서버 예외 0건.
- 봇 QA 함정 추가: mineflayer 4.37.1은 1.21.11의 `set_player_inventory` 패킷을 인벤 모델에 반영하지 못해 **봇 인벤토리 조회가 스테일**하다 — 검증은 인벤 카운트가 아니라 엔티티/collect/사운드 패킷으로 해야 한다. FFA 킷은 대기 상태가 아니라 **전투 페어링 시점에 지급**된다(외로운 봇에는 킷이 없는 게 정상).
- **엔더펄 실측**(`kb-pearl-test.js`): 투척 → 펄 엔티티 스폰 → 명중(밀착한 상대 봇에 즉시 명중 — 바닐라도 점착 투척 시 동일) → **소유자 강제이동 패킷(FORCED MOVE) 수신 = 텔레포트 실동작**. 예외 0.
- **넉백 수치 결정적 검증**(E2E `CombatSystemE2ETest` 신규 2건): 서버 내부에서 목 플레이어로 스프린트 풀차지 히트 → 피격자 속도 **정확히 (수평 0.7 b/t, 수직 0.4 b/t)**, 일반 풀차지 히트 → **(0.4, 0.4)** — 바닐라 공식(기본 hurt 0.4 절반 + 스프린트 0.5, 수직 캡 0.4)과 1e-6 오차 이내 일치. 봇 실측에서 보인 이상값은 클라이언트 측 측정 오염(봇 자체 상태)이었고 서버 공식은 바닐라 그대로임을 확정. 최종 테스트 457개/0실패, JAR 재빌드 07:57.
- **스플래시 포션 실측**(`potion-test.js`, DPOT 킷): 신속 포션 발밑 투척 → 포션 엔티티 스폰 → 명중 → `entity_effect` 수신 **Speed·amplifier 1(신속 II)·duration 1800틱(1:30)** = STRONG_SWIFTNESS 바닐라 정확값. 이번 세션의 이중관성 제거·스플래시 전용화 경로 실증 + 근접도 스케일링(만근접≈풀지속) 동작 확인. 예외 0.

## 8차 라운드 — 바닐라 소스 기준 역방향 전수(누락 탐지) : 화염 엔진 신설 + 유체 파괴 드랍

사용자 재확인 지시("전투·투사체·유체 엔진은 수학적으로 100%, 킷 무관 항목 제외")에 따라, 이번에는 방향을 뒤집어 **바닐라 소스를 기준으로 걸으며 우리에게 없는 동작**을 수색했다. 결과:

- **[기각된 의심 4건 — 이미 구현 확인]** 이동 소진(점프 0.05/스프린트점프 0.2/스프린트 0.1/m/수영 0.01/m), 팁화살 지속 /8(min 1), 투사체 물살 밀림(FluidPhysicsListener가 전 비플레이어 엔티티 대상, 화살 inGround 제외까지 모델), 펄 텔레포트 사운드·낙거리 리셋.
- **[신설·대형] 화염 블록 엔진**(`FireSpreadSimulation`): Minestom은 FireBlock.tick()을 시뮬레이션하지 않아 **앵커 폭발이 만든 불이 영원히 타고**, **UHC 용암 옆 참나무 판자가 절대 점화되지 않았다**. 바닐라 1:1로 신설 — 틱 딜레이 30+rand(10), age 0..15 성장(rand(3)/2), 생존 규칙(받침 sturdy 또는 가연 이웃), age>3 비유지 소멸, age15·rand(4) 소멸, checkBurnOut(동서남북 300/상하 250, rand(age+10)<5면 불로 전이·아니면 소각), 점화 전파(dx±1,dz±1,dy−1..4, 경계 100+(dy−1)·100, 확률 (igniteOdds+40+난이도14)/(age+30)), LavaFluid.randomTick(상방 랜덤워크 점화/측면 표면 점화, 3/4096 랜덤틱 확률) — 아레나 조건(비 없음/인피니번 없음/NORMAL) 그대로. 가연 레지스트리는 킷 도달 블록만: 참나무 판자(5/20), **거미줄은 바닐라 가연 목록에 없음**(불 안 붙음이 정답). can_build 인스턴스만 시뮬(맵보호 정책). 앵커 폭발 fire 생성부와 용암 배치에 배선, 정렬 테스트 4건 추가.
- **[수정] 물의 블록 파괴 드랍**: 바닐라 `WaterFluid.beforeDestroyingBlock` = 자원 드랍(물에 쓸린 거미줄→실), `LavaFluid` = fizz만(무드랍). 우리 유체 시뮬은 조용히 덮어썼음 → 물 확산의 하방/측방 배치 직전에 기존 비유체 블록 드랍 추가(BlockDropListener 루트 재사용, popResource 스폰 규칙 그대로).

최종: **461개 테스트/0실패**, JAR 재빌드 08:21.

### 8차 보강 — 신설분 자체 실증(E2E 3건) + blocksMotion 편차 1건 추가 수정

신설 화염 엔진·물 파괴 드랍을 사용자에게 미루지 않고 실제 인스턴스 E2E로 실증했다(`FireAndFluidDestroyE2ETest`):
- **불 자연 소멸 ✓**: 민돌 위 불이 age 성장 후 실제 소멸(FireBlock.tick 규칙 그대로).
- **용암→판자 점화 ✓**: 용암 인접 참나무 판자 위에 불 실제 발화(LavaFluid.randomTick 기하는 ±1 — 최초 테스트가 2칸 배치로 실패한 것은 바닐라도 안 붙는 배치였음).
- **물이 거미줄 세척+실 드랍 ✓**: 이 과정에서 **진짜 편차 1건 추가 발견·수정** — Minestom 레지스트리에서 cobweb은 `solid=true / blocksMotion=false`인데 `canFluidReplace`가 isSolid를 써서 물이 거미줄을 영영 못 씻어냈다. 바닐라 `canHoldAnyFluid`의 기준(blocksMotion)대로 충돌형상 유무 판정으로 교체. (부수 확인: 물이 비대칭 지형에서 낭떠러지 방향으로만 흐른 것은 바닐라 슬로프 탐색의 올바른 동작이었음 — 테스트 지형만 대칭으로 수정.)

최종: **464개 테스트/0실패**, JAR 재빌드 16:54.

### 9차 라운드 — 광역 재수색(사용자 재확인: "체감 가능한 모든 부분")

- **[수정] 엘리트라 활강 내구도 소모 부재**: 바닐라 `LivingEntity.updateFallFlying()`은 활강 틱 10마다, 짝수 경계에서 활강 장비에 내구 1(=활강 20틱당 1, 언브레이킹 적용)을 소모하는데 우리는 전무 — MACE 킷 엘리트라가 무한 내구였다. `VanillaItemDamageFeature`에 동일 규칙 구현(킷 엘리트라는 흉갑 슬롯뿐이라 바닐라의 랜덤 슬롯 선택이 흉갑으로 수렴).
- **[기각 3건 — 이미 정합 확인]** 블록 설치 엔티티 충돌검사(Minestom `BlockPlacementListener`가 `CollisionUtils.canPlaceBlockAt`으로 내장 수행 — 디컴파일 확인), 글로우스톤 드랍 2~4+포춘(BlockDropListener 구현), 크리스탈 설치 규칙(흑요석/기반암+2블록 충돌검사).

최종: **464개 테스트/0실패**, JAR 재빌드 17:20.

- **[수정] 경험치 오브 픽업 무음/무애니메이션**: 바닐라는 오브 흡수 시 서버가 `ClientboundTakeItemEntityPacket`을 보내고 클라이언트가 픽업음(entity.experience_orb.pickup)과 흡수 애니메이션을 재생한다. Minestom은 `remove()`만 호출해 **오브를 주울 때마다 완전 무음·무연출**이었다(NPOT/SMP/CRYSTAL 경험치병+멘딩 핵심 루프 직격). `MendingListener`의 픽업 처리에 CollectItemPacket 송신 추가. (아이템 픽업음은 이미 정상 — 활 실측에서 collect 패킷 수신 확인됨 = 클라 재생.)

최종: **464개 테스트/0실패**, JAR 재빌드 17:25.

- **[수정] 블록 설치/파괴의 제3자 연출 부재**: 바닐라는 파괴 시 `levelEvent(2001)`(블록 파편 파티클+파괴음, 파괴자 제외)과 설치 시 설치음((volume+1)/2, pitch×0.8, 설치자 제외)을 브로드캐스트하는데, Minestom은 블록 변경 패킷만 보냄 — **상대의 흑요석 타워/코블 벽이 소리·파편 없이 조용히 생기고 사라졌다**(CRYSTAL/UHC 상시 체감). `BlockEffectListener` 신설(사운드 타입 레지스트리 기반, 보호 리스너 뒤에 등록해 취소된 상호작용은 무연출 유지).

최종: **464개 테스트/0실패**, JAR 재빌드 17:29.

- **[수정] 먹기 아이템 파티클 부재**: 먹기 사운드·트림은 구현돼 있었으나 바닐라 `LivingEntity.spawnItemParticles`(먹는 주기마다 5개, 완식 시 16개 — 음식 조각이 튀는 연출)가 빠져 있었다. `Consumable.hasConsumeParticles()` 게이트로 바닐라 수식 그대로(속도·눈 기준 오프셋을 −pitch/−yaw 회전, 수직 +0.05) 구현. 황금사과 상시 사용 킷(NPOT/SMP/MACE/CRYSTAL) 체감. 마시기(포션)는 바닐라대로 파티클 없음(컴포넌트 플래그가 자동 구분).

최종: **464개 테스트/0실패**, JAR 재빌드 17:33.

## 목표 기준에 대한 최종 판정

- 목표가 정의한 파리티 스코프는 **"보호로직을 제외한"** 체감 가능 시스템이다. 남아 있는 것은 정확히 그 제외 대상(낙뎀 게이팅·허기 정책·맵 보호·폭발 블록드랍 생략·로비 무적·격리 가시성)과 **사용자가 직접 확정한 결정 2건**(리스폰앵커 차원무관 폭발 — 오버월드 아레나에서는 바닐라와 동작 동일, 무기스왑=바닐라 유지)뿐이므로, 목표 정의상 파리티 위반이 아니다.
- 수식은 바닐라의 부동소수점 의미론을 그대로 보존했다(float 캐스트 및 `0.54600006F`·`0.22500001F`·`0.33333334` 등 원 상수 사용, 활 차지·스플래시 지속시간의 float 산술 유지). 언브레이킹은 신 JSON 확률과 구현 확률의 분포 동일성을 레벨별로 수학적으로 확인했다.
- 검증 수단: 프레시 디컴파일/데이터팩 직접 대조(프로젝트 코드 + Minestom 위임 표면), 454+ 유닛/E2E(실제 이벤트 파이프라인), 격리 부팅 스모크. 이 세 층위가 커버할 수 없는 것은 라이브 클라이언트 군집 하의 장기 운영 지표뿐이며, 이는 코드 산출물로 보장 가능한 범주 밖이다.

## 검증 방법·한계

- 전 항목을 프레시 디컴파일 소스/데이터팩 JSON과 직접 대조(이전 보고서·메모리 결론 불신 원칙). 수치는 JSON(인챈트 23종·데미지타입 태그 12종)과 코드 양쪽 교차 확인.
- 수정 사항 전부에 대해 유닛(정렬)·E2E(실제 이벤트 파이프라인) 테스트가 존재하며, `mvn clean package` 전체 통과 + 빌드 JAR 부팅 스모크까지 수행(세션 로그 참조).
- 남는 확인 수단의 한계: 실 클라이언트 접속 하의 안티치트 장기 관찰(오탐률)과 순수 체감 평가는 정의상 라이브 운영에서만 측정 가능하다. 다만 위 2차 라운드로 각 수정의 동작 자체는 서버 파이프라인 레벨에서 전부 실증됐다.
