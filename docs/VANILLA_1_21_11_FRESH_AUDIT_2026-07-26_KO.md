# Minecraft Java 1.21.11 신규 엔진 감사 보고서

작성일: 2026-07-26  
대상: `minestom-pvp`의 실제 서버 플레이 경로  
기준: Minecraft Java Edition 1.21.11

## 감사 원칙과 신규 기준 자료

이번 감사에서는 저장소에 있던 과거 보고서, 과거 역공학 산출물, 기존 감사 메모를
근거로 사용하지 않았다. Mojang 버전 매니페스트에서 1.21.11 서버 JAR와 공식 서버
매핑을 새로 받고, Fabric Yarn 1.21.11 매핑을 별도로 받아 교차검증했다.

| 신규 입력 | 검증값 |
|---|---|
| Mojang 1.21.11 `server.jar` | SHA-1 `64bb6d763bed0a9f1d632ec347938594144943ed` |
| Mojang 1.21.11 server mappings | SHA-1 `5621e9253f05fd57872bbe7f8ddf5f9a7d525955` |
| Fabric Yarn `1.21.11+build.3` v2 mappings | SHA-256 `e8112359716235dc4fd7f0bd4a6162fd728e0d1067d9fa02f289edaaccd37718` |

공식 서버 JAR는 저장소 밖의 신규 임시 디렉터리에서 Vineflower로 전체
디컴파일했다. 공식 매핑의 이름, 디컴파일된 실제 수식·분기, Yarn의 공개 클래스
문서를 서로 대조한 뒤 활성화된 서버 경로와 비교했다.

## 실제 범위

활성 킷은 `SWORD`, `AXE`, `DPOT`, `NPOT`, `UHC`, `SMP`, `MACE`,
`CRYSTAL`이다. 따라서 다음처럼 플레이어가 실제로 체감할 수 있는 경로를
포함했다.

- 공격 충전, 치명타, 휩쓸기, 방패, 갑옷, 인챈트, 내구도, 피격 무적 시간
- 활·쇠뇌·관통·화살, 엔더 진주, 윈드 차지
- 포션·물약 구름, 황금사과, 경험치 병, 수선
- Mace smash, Density, Breach, Wind Burst, 낙하와 넉백
- UHC 설치·채굴·방패·용암·물·폭발·유체·낙하
- 크리스털 설치·소유권·폭발 노출도·피해·넉백
- 결투·FFA·파티·관전·카운트다운 사이의 전투 격리
- 쿨다운, 플레이어 저장, 아레나 준비와 실제 서버 시작 경로

킷에서 지급되지 않고 서버 명령이나 메뉴에서도 진입할 수 없는 낚싯대, 삼지창,
눈덩이, 달걀 기능과 엔티티, pre-1.9 방패/넉백 구현 및 공개 진입점은 제거했다.
1.21.11의 창(spear)은 현재 킷에서 지급되지 않아 이 서버의 구현 범위에서
제외했다.

## 유지한 의도적 서버 정책

다음 항목은 바닐라와 다른 오류가 아니라 운영자가 명시한 보호 정책이므로
그대로 유지했다.

- 비음식 킷의 허기·포만도·자연 재생 잠금과 음식 사용 제한
- 커스텀 자연 재생 이벤트의 전역 차단
- 로비 및 보호 FFA 맵의 설치·채굴·유체·폭발 블록 피해 차단
- `can_build=true`인 UHC/CRYSTAL 플레이에서만 설치·채굴·유체·폭발 허용
- 경계, 보이드 복구, 카운트다운 중 상호작용 차단
- 엔더 진주, 윈드 차지, 폭발과 낙하에 적용된 기존 안전 통제

검사 중 “통제한다고 명시되어 있지만 실제로 적용되지 않는” 확정 사례는
발견하지 못했다. 따라서 운영자 확인 없이 보호 정책의 범위를 변경하지 않았다.

## 주요 바닐라 일치 수정

### 전투 격리

직접 공격뿐 아니라 휩쓸기, 관통 화살, 일반 투사체 충돌, Mace 광역 효과,
Wind Burst, 윈드 차지, 두 폭발 공급자, 투척 물약, 물병, 물약 구름까지 하나의
전투 대상 판정으로 연결했다. 크리스털 설치자와 투사체·효과의 소유권도
추적한다.

다른 인스턴스, 다른 결투, 대기·카운트다운, 같은 파티, 차단 관계, 관전자에게는
간접 피해와 효과도 전달되지 않는다. FFA와 결투가 같은 맵을 공유하는 경우도
게임 상태와 참가 관계를 함께 검사한다.

### 근접 공격·방패·피격 계산

- 강공격 판정을 공식 `attackStrengthScale > 0.9`로 수정했다.
- 상호작용 사거리는 눈 위치에서 대상 AABB까지의 정확한 거리와 공식 `+3.0`
  허용치를 사용한다.
- Fire Aspect 전처리의 중첩 반복으로 같은 대상을 여러 번 점화하던 버그를
  제거했다.
- Mace smash는 일반 공격이 아닌 `MACE_SMASH` 피해 유형을 사용한다.
- 방패는 실제 수평 방향각, `blocks_attacks` 컴포넌트, 여러 감소 항목의 합산,
  공식 `Math.round` 내구도 피해를 사용한다.
- 방패로 전부 막거나 흡수 하트가 피해를 전부 흡수한 경우에는 피해 허기 소모를
  적용하지 않는다. 공식 `Player.actuallyHurt`의 적용 순서를 따른다.
- 피격 무적 시간은 공식 20틱 카운터의 `> 10` 분기와 같은 10틱 차등 피해
  창으로 유지했다.

### Mace, Wind Burst, 폭발

- Mace smash 반경 `3.5`, 기본 넉백 `0.7`, 수직 거리 5 초과 시 배율 2,
  수평 거리가 0인 경우의 수직 넉백을 공식 계산과 맞췄다.
- Wind Burst I/II/III 배율 `1.2/1.75/2.2`, 노출도, 거리 감쇠, 폭발 넉백
  저항, 비행·관전자 예외를 구현했다.
- 폭발 피해는 `(impact² + impact) / 2 * 7 * radius + 1`을 사용한다.
  보조 폭발 공급자의 잘못된 선형 피해식과 대상 AABB 중심 거리 계산을 실제
  엔티티 위치 기반 공식 식으로 교체했다.

### 포션, 경험치 병, 수선

- 투척 물약은 충돌 지점 대신 이동한 투사체 AABB와 대상 AABB 사이의 거리를
  사용해 `1 - sqrt(distance²) / 4`로 감쇠한다.
- `potion_duration_scale` 컴포넌트를 투척·구름 효과에 전달한다.
- 물약 구름은 반경에 따라 변하는 수평 AABB, 높이 `0.5`, 소유권과 전투
  격리를 사용한다.
- 킷에는 지급되지만 발사 경로가 없었던 경험치 병을 복구했다. 공식 Y축 보정
  `-20°`, 속도 `0.7`, 부정확도 `1.0`, 중력 `0.07`, 경험치
  `3 + rand(5) + rand(5)` 규칙을 적용한다.
- 비어 있던 수선 리스너를 구현했다. 장착 중인 손상된 수선 아이템 하나를
  무작위로 골라 경험치 1당 내구도 2를 수리하고 남은 경험치만 지급한다.

### 쿨다운·설정·데이터

- 아이템 쿨다운은 벽시계가 아닌 플레이어 생존 틱을 사용한다.
- `combat.tag-duration`과 `combat.axe-shield-disable` 설정을 실제
  런타임에 반영한다.
- 이름으로 밴을 해제할 때 존재하지 않는 `player_data`를 조회하던 코드를
  `player_stats`의 대소문자 무시 조회로 수정했다.
- 길드 마이그레이션 순서를 테이블 생성 이후로 옮겼다.

## 성능과 동시성

Minestom 엔티티·인스턴스 상태는 임의의 작업 스레드에서 동시에 변경하면 순서
보장이 깨질 수 있다. 따라서 전투 틱 자체는 병렬화하지 않고, 순서를 보존할 수
있는 준비 작업과 I/O에만 제한적으로 병렬화를 적용했다.

- SQLite 연결 수: `availableProcessors / 2`, 최소 2, 최대 8
- 아레나 풀: CPU와 최대 힙을 함께 사용해 4~50개 사이에서 자동 산정
- 아레나 초기화: CPU 기반 1~4개의 제한된 플랫폼 스레드
- 풀 공개 전 모든 아레나의 모든 청크 로딩 future 완료 보장
- 서로 다른 플레이어 저장은 병렬 처리하되 같은 UUID의 저장은 future chain으로
  순서를 보장
- 종료 시 진행 중인 저장 chain을 모두 기다림
- 월드 ZIP 해제 시 정규화된 루트 경계 검사로 Zip Slip 차단

## 보안과 빌드 구성

- SnakeYAML `SafeConstructor`
- 중복 키 금지, alias 20, 중첩 깊이 32, 코드 포인트 1,000,000 제한
- HikariCP 7.0.2, sqlite-jdbc 3.53.2.0, Adventure/MiniMessage 4.26.1,
  SLF4J 2.0.17, SnakeYAML 2.6
- Maven Compiler 3.15.0, Shade 3.6.2, `maven.compiler.release=25`
- 모든 의존성이 Maven Central에서 해결되므로 불필요한 JitPack 저장소를 제거
- 동적 SQL 값은 `PreparedStatement`로 바인딩하며 랭킹 열 이름은 고정
  허용 목록만 통과
- shaded JAR에서 서명 파일과 중복 `module-info`를 제외하고 서비스 등록 파일을
  병합

## 최종 검증 기록

- 메인 Java 소스: 384개
- 테스트 Java 소스: 0개 (`src/test` 제거)
- 최종 패키지 명령: `mvn -Dmaven.test.skip=true -DskipTests package`
- 최종 JAR: `target/minestom-pvp-1.0-SNAPSHOT.jar`
- Main-Class: `org.qoneq.minestom.Main`
- JAR 크기: `45,623,409` bytes
- JAR SHA-256:
  `745063723612ee8e31d9bcecd57897abe1087bb8e1d9926af8b83e49db4f9e65`
- JAR 내부 검사: 서비스 파일 10개 병합, `module-info` 0개, 서명 파일 0개
- 제거 대상 클래스 6개 부재와 신규 경험치 병·전투 대상 필터 클래스 존재 확인
- OWASP Dependency-Check 12.2.2: NVD 370,416건 및 CISA KEV 갱신 후
  Java 의존성 35개 분석, 취약 의존성 0개, 보고된 CVE 0개
- OWASP 보조 분석 한계: sqlite-jdbc에 포함된 네이티브 바이너리의 .NET Assembly
  Analyzer는 로컬 .NET 8 런타임 부재로 실행되지 않았다. JAR/CPE/NVD/CISA
  분석은 정상 완료됐다.
- 스모크 실행: `-Xms256m -Xmx1g`, 포트 0, 프록시·안티치트 비활성의 격리
  디렉터리에서 로비/킷 맵 각 169청크, 자원 감지형 UHC/CRYSTAL 인스턴스 4개를
  모두 준비하고 `Minestom server started successfully`까지 확인

## 보장 경계

공식 서버 구현과 수식·분기를 대조해 구체적인 불일치를 수정할 수는 있지만,
미래의 JVM·운영체제·Minestom 결함, 모든 네트워크 순서, 모든 가능한 게임 상태를
유한한 코드 감사만으로 “수학적으로 100% 무결”하다고 증명할 수는 없다. 특히
요청에 따라 테스트 소스를 제거했으므로 자동 회귀 증명의 수단도 줄었다.

이 보고서는 새로 확보한 공식 1.21.11 입력, 전체 활성 경로 정적 감사, 성공한
최종 빌드와 실행 검증이라는 재현 가능한 근거만 기록하며, 검증하지 않은 상태를
100%라고 과장하지 않는다.

## 공개 기준 링크

- Mojang 1.21.11 릴리스 노트:
  <https://www.minecraft.net/en-us/article/minecraft-java-edition-1-21-11>
- Fabric Yarn 1.21.11 매핑 저장소:
  <https://maven.fabricmc.net/net/fabricmc/yarn/1.21.11%2Bbuild.3/>
- Yarn `PlayerEntity` 문서:
  <https://maven.fabricmc.net/docs/yarn-1.21.11%2Bbuild.1/net/minecraft/entity/player/PlayerEntity.html>
- Yarn `PersistentProjectileEntity` 문서:
  <https://maven.fabricmc.net/docs/yarn-1.21.11%2Bbuild.3/net/minecraft/entity/projectile/PersistentProjectileEntity.html>
