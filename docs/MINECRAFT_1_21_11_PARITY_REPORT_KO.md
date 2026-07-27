# Minestom PvP 1.21.11 바닐라 정렬 보고서

작성일: 2026-06-06

## 기준

- 대상 서버: Minestom `2026.04.13-1.21.11`
- 목표 버전: Minecraft Java Edition 1.21.11
- 기준 자료: `minecraft.wiki`, Yarn/Mojang 1.21.11 로컬 바이트코드, Minestom 1.21.11 API
- 현재 킷 범위: `SWORD`, `AXE`, `DPOT`, `NPOT`, `UHC`, `SMP`, `MACE`, `CRYSTAL`
- 제외 범위: 현재 킷에 직접 쓰이지 않는 낚싯대 전투, 투척 삼지창, 삼지창 전용 마법, 낚싯대 전용 마법

## 이번 정렬 요약

현재 킷과 관련된 전투 엔진, 투사체, 폭발, 방패, 물/용암/거미줄 상호작용, 포션, 마법, 내구도, 회복/허기 계열을 1.21.11 바닐라 동작 기준으로 정리했다. 테스트 환경도 인스턴스 이벤트 노드에 `CombatFeatures.modernVanilla()`를 붙이도록 수정해, E2E 전투 테스트가 실제 전투 feature를 거치도록 만들었다.

낚싯대와 투척 삼지창은 Minecraft Wiki 기준 전투에 사용될 수 있는 아이템이지만, 현재 킷 장비 표면에는 포함되지 않는다. 따라서 기본 `VANILLA` feature set에서 `VANILLA_FISHING_ROD`, `VANILLA_TRIDENT`를 제외했다. 관련 클래스 자체는 아직 코드에 남아 있지만 기본 전투 엔진 초기화 경로에서는 빠진다.

## 핵심 구현

- 피해 타입 정렬: projectile, fire, explosion, armor/effect/enchantment 우회, difficulty scaling 플래그를 1.21.11 damage type tag 기준으로 보강했다.
- 근접 전투: 공격 충전 임계값, 치명타 조건, sweep 검색 범위/피해식, mace 계열 피해 타입 처리, fire aspect 적용 대상을 정리했다.
- 방패: Java Edition 기준 5 tick 방어 지연, 전방 판정, projectile/explosion 차단 보조 메서드, 완전 차단 시 projectile 반동 처리를 테스트 가능하게 분리했다.
- 투사체: 화살/스펙트럴/포션/경험치병/엔더 진주/윈드 차지/폭죽 로켓의 drag, water, cobweb, hitbox margin, owner collision, 지속 시간, 피해 보정 상수를 바닐라 기준으로 보강했다.
- 포션/효과: splash 거리 감쇠, lingering cloud 반경/대기 시간/지속 시간 스케일, hidden effect chain, 즉시 회복/피해량 계산을 정렬했다.
- 폭발: ray marching, air skip, blast resistance, waterlogged/fluid 보호, respawn anchor/end crystal 폭발 power와 배치 조건을 정리했다.
- 생존 계열: fall damage, exhaustion, food, regeneration, starvation, fluid damage, drowning, mending 내구도 수리 보조 로직을 바닐라 공식과 맞췄다.
- 유체/이동: 물 흐름 스케줄, source/level 처리, lava/water 상호작용, basalt 조건, bubble/fluid vector 보조 계산을 테스트로 고정했다.
- 테스트 인프라: Mockito 기반 Minestom player mock과 combat feature 초기화를 추가해 E2E 전투 테스트가 실제 feature 이벤트를 검증하도록 만들었다.

## 제거/제외한 항목

- `CombatFeatures.VANILLA` 기본 목록에서 낚싯대 feature 제외
- `CombatFeatures.VANILLA` 기본 목록에서 삼지창 feature 제외
- 현재 킷과 무관한 낚싯대/삼지창 전용 마법 등록 제외: `LUCK_OF_THE_SEA`, `LURE`, `LOYALTY`, `IMPALING`, `RIPTIDE`, `CHANNELING`

남아 있는 `FishingBobber`, `ThrownTrident`, `VanillaFishingRodFeature`, `VanillaTridentFeature`는 기본 엔진에서 비활성화된 잔존 구현이다. 완전 삭제는 공개 API와 참조 타입까지 정리해야 해서 별도 커밋 단위로 처리하는 편이 안전하다.

## 검증

실행 명령:

```powershell
mvn test
```

결과:

- 총 테스트: 185
- 실패: 0
- 에러: 0
- 스킵: 0
- `CombatSystemE2ETest`: 5개 통과
- 전체 빌드: `BUILD SUCCESS`

주의 로그:

- Mockito inline mock maker의 동적 agent 경고가 출력된다. 현재 테스트 실패 원인은 아니지만, 장기적으로는 Surefire/JVM 설정에서 Mockito agent를 명시하는 방식으로 정리할 수 있다.
- Minestom 내부 `Unsafe` 사용 경고가 출력된다. 외부 라이브러리 경고이며 현재 테스트 실패 원인은 아니다.

## 참고 자료

- Minecraft Wiki: Armor - https://minecraft.wiki/w/Armor
- Minecraft Wiki: Damage - https://minecraft.wiki/w/Damage
- Minecraft Wiki: Blocking - https://minecraft.wiki/w/Blocking
- Minecraft Wiki: Bow - https://minecraft.wiki/w/Bow
- Minecraft Wiki: Crossbow - https://minecraft.wiki/w/Crossbow
- Minecraft Wiki: Splash Potion - https://minecraft.wiki/w/Splash_Potion
- Minecraft Wiki: Lingering Potion - https://minecraft.wiki/w/Lingering_Potion
- Minecraft Wiki: Explosion - https://minecraft.wiki/w/Explosion
- Minecraft Wiki: Tutorial Combat - https://minecraft.wiki/w/Tutorial:Combat
- Yarn/로컬 1.21.11 바이트코드: `LivingEntity`, `PersistentProjectileEntity`, `SplashPotionEntity`, `AreaEffectCloudEntity`, `Explosion`

## 남은 작업

- 낚싯대/삼지창 잔존 클래스 완전 삭제 여부 결정
- 낚싯대/삼지창 잔존 구현을 공개 API까지 포함해 완전 삭제할지 결정
- Mockito agent 경고 정리
- 현재 185개 테스트는 통과하지만, 실제 서버 플레이 테스트는 별도 필요
