# 킷 메뉴 현지화 + 맵 교체 + 로비 스폰 — 2026-06-23

## 사용자 목표 (3건)

1. "킷 선택 메뉴 킷 이름만 영어로 하고 나머진 다 웬만하면 한국어 다 하고 색도 좀 다른 것들처럼 이쁘게"
2. "맵들도 다 바뀌었으니까 바꿔서 빌드 — 듀얼 맵은 242 43 1410 위치로, 킷 ffa 맵은 kit_arena.schematic"
3. "서버 들어오면 로비 스폰 장소로 가지게 해줘"

## 1. 킷 선택 메뉴 현지화 + 색상

기존 `KitSelectorGUI`는 영어 하드코딩이었고, 프로젝트엔 이미 트라이링궐(KO/EN/JA) i18n(`Messages`/`Lang`)이 있었음(기본 KO). 그 시스템에 맞춰 현지화.

- **킷 이름은 영어 유지 + 킷별 테마 색**: `PVPKit`에 `getColor()`(TextColor) 추가 — 8킷 각각 구분되는 예쁜 색(SWORD=다이아 시안 / AXE=철 실버 / Pot=다이아 블루 / NPot=네더라이트 바이올렛 / UHC=골드 / SMP=실드 그린 / MACE=레드 / CRYSTAL=마젠타). 메뉴에서 이름을 **굵게+비기울임**으로 그 색으로 렌더.
- **본문은 한국어(현지화)**: 제목/로어/채팅을 `Messages` 카탈로그 키로 이전(KO/EN/JA, §e강조·§f본문·§7보조·§8프레임 디자인 규칙 준수). 신규 키: `kit.menu.{title,using,select,customize,reset,blocked_hint}`, `kit.selected`, `kit.layout_reset`, `kit.desc.{8킷}`(한 줄 소개), `kit.block.{unknown_version,needs_1_21,other,other_warn,self_ctx}`.
- **킷 제한 사유 현지화**: `ClientProtocolRegistry.unsupportedReason`이 영어 하드코딩 → `Messages.raw(langOf(player), …)`로 변경. `ensureKitSupported` 3종(단일/대상/컬렉션)의 안내문도 카탈로그 키로 현지화. 메뉴 로어/채팅 양쪽에 적용.
- **가독성**: 로어는 기본 이탤릭을 끔(`crisp()` 헬퍼 = `decoration(ITALIC,false)`).

## 2. 맵 교체

### 듀얼 맵 → 242 43 1410
- `WorldManager.PVP_ARENA_SPAWN`을 `(2.5,2,6.5)` → **`(242.5, 43.0, 1410.5)`**. 재빌드된 `pvp_arena` 월드가 그 위치(region `r.0.2.mca`가 x0~511·z1024~1535 커버)에 있음 확인.
- 적용 범위: 공유-인스턴스 듀얼(SWORD/AXE/DPOT/NPOT/SMP)만 `getPvpArenaSpawn()±20`(Z, 서로 마주봄)로 스폰. 맵손상/MACE 듀얼은 풀 플랫(`(0,2,±20)`)이라 무영향.

### 킷 FFA 맵 → kit_arena.schematic (레거시 WorldEdit 스키매틱)
- 파일은 **pre-1.13 "Alpha" 스키매틱**(숫자 블록ID `Blocks` + 메타 니블 `Data`, 290×106×284 = 비공기 172.3만 블록, 281종 id:data).
- **플래트닝**: minecraft-data의 권위 `legacy.json`(id:data→모던 블록스테이트)을 `src/main/resources/legacy_flatten.txt`(1682줄)로 베이크. 사용 281종 전부 매핑됨(누락0). 1.13 이후 개명은 Java에서 패치(`grass`→`short_grass` 1건; 나머지 전부 1.20.4 이름과 일치 실측).
- **`SchematicLoader`(신규)**: NBT는 Adventure `BinaryTagIO`(unlimitedReader, 17MB)로 읽음. **제너레이터 방식** — 청크가 처음 로드될 때만 스키매틱에서 채움(선해석한 read-only 블록 팔레트 → 병렬 청크생성 안전). `Block.fromState`로 파싱, 실패 시 fromKey 폴백. 스폰은 중앙 컬럼 최저 디딤면 자동 계산.
- **성능 핵심**: 초기엔 172만 블록을 `AbsoluteBlockBatch`로 한 번에 깔았더니 **120초 타임아웃**(342청크 라이팅). 제너레이터로 바꿔 **부팅 2초**(스폰 주변만 선로딩, 나머지 뷰거리 따라 스트리밍).
- `WorldManager.createFfaInstance`가 Anvil `kit_arena` 로드 대신 빈 인스턴스+스키매틱 제너레이터 설치+스폰 선로딩. 실패 시 플랫폼 폴백. `getKitArenaSpawn()`이 계산된 스폰 반환(실측 `(305.5, 65, 528.5)`).
- **번들**: `pom.xml` maven-resources-plugin이 루트 `kit_arena.schematic`을 빌드 시 jar에 포함(루트=단일 진실원천, 맵 교체=파일 교체+재빌드).

## 3. 서버 접속 → 로비 스폰

- `LifecycleListeners`: 접속 시 `setSpawningInstance(FFA)`+FFA 자동참가(`ffa.setKit SWORD`)였음 → **`getLobby()` + 로비 스폰**, 첫 스폰에서 FFA 자동참가 제거하고 로비 아이템+무적(게임 미참가 자유 로비 상태). 플레이어는 로비에서 킷선택/듀얼을 고름.
- **로비 스폰 좌표 정정**: 기존 `LOBBY_SPAWN=(0.5,100,0.5)`는 구 로비용 — 재빌드된 "Japan spawn" 로비의 `level.dat` SpawnX/Y/Z=**(-140,-55,-27)**라 봇이 92블록 낙하 실측. **`(-139.5,-55,-26.5)`로 정정** → 봇이 로비 지면에 정상 스폰(낙하 없음) 실측.

## 검증

- `mvn clean package` **BUILD SUCCESS, 287 통과/0 실패**, JAR **68.3MB**(프록시 내장 25.6 + 스키매틱 0.56 + 플래튼 0.09 포함).
- **단일 JAR 실기동(격리, 포트 25595/25596)**: 부팅 2초, `[SCHEM] 제너레이터 설치 290×106×284 spawn=(305.5,65,528.5)`, Velocity+Via 정상.
- **봇 실측(프록시 1.21.4 경유)**: 접속→**로비 스폰(-139.5)**→지면 위 이동(낙하 없음), `serverBrand=Minestom (Velocity)`. (이전 빌드는 FFA 스폰이었음 — 변경 확인.)
- 초기 배치 172만 블록 = 비공기 블록수와 정확히 일치(매핑·배치 무결성).

## 남은 실서버 QA (테스트통과 ≠ 완료)

- 킷 메뉴 실클라 시각 확인(킷별 색/한국어 로어/이탤릭off), MACE 제한 안내 한국어.
- 듀얼 실제 매치: 242,43,1410 주변 지면/마주봄/±20 스폰.
- 킷 FFA 입장 시 (305.5,65,528.5) 디딤·아레나 외형(라이팅/블록) — 제너레이터가 뷰거리 따라 채우는지.
- 로비 스폰 위치가 맵 의도와 맞는지(level.dat 기준이라 보통 맞음). 필요시 좌표 알려주면 조정.
- FFA 경계(±100)와 290폭 아레나 관계: 현재 중앙 200×200만 활동(보이드 낙하 방지). 더 넓게 쓰려면 `BORDER_RADIUS` 조정 필요(별도 요청 시).
