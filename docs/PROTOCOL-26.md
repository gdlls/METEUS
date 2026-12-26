# 26.1 ~ 26.4.1 프로토콜 변경점 (775 ~ 779)

1.21.11(774) 이후 와이어에서 달라진 것과 이 서버가 쓰는지 여부. 출처는 ViaVersion·ViaBackwards 소스와
PrismarineJS `pc/26.1` 스키마이며, 26.x 서버/클라이언트 jar 로 직접 확인한 것은 없다.

- 사용 `O`: 서버가 보내거나 받으며 버전별로 인코딩한다. `–`: 이 서버에 해당 패킷·기능이 없다.
- 인코더: `crates/mc-proto`(패킷), `mc-world/src/encode.rs`(청크), `meteus-sim/src/item.rs`(아이템),
  `mc-proto/src/entity_data.rs`(메타데이터 직렬화 번호), `meteus-net/src/session_keys.rs`(26.4 암호화).
- 패킷 번호: `tools/protocol/derive_packets.py` 가 Via enum 에서 `data/versions/<p>/packets.json` 을 만든다.
  같은 방법으로 774 를 만들면 공식 보고서와 정확히 같다. 이후 `cargo xtask gen`.

## 774 → 775 (26.1 ~ 26.1.2)

| 변경 | 사용 | 처리 |
|---|---|---|
| 서버행 `attack`(엔티티), `spectate_entity` 분리. `interact` 는 손·위치(LpVec3)·보조키를 한 번에 | O | 공격/상호작용 경로로 합침 |
| `set_time`: 게임 시각 + 시계 목록(`world_clock` 번호, 틱, 소수, 속도) | O | 월드별 시계 1개 |
| 청크 섹션에 유체 블록 수(i16) 추가 | O | |
| 메타데이터 직렬화 번호: 소리 변형 4종 삽입 → vector3 39, quaternion 40, 프로필(마네킹) 41, 팔 42 | O | 홀로그램·NPC |
| 메타데이터 칸 삽입: 동물(나이 잠금 17, 소리 변형), 주민 19/20, 좀비 주민 21 | – | 해당 칸을 보내는 몹 없음 |
| 아이템 안의 아이템은 템플릿(id, 개수, 패치): `container`, `charged_projectiles`, 발전 과제 아이콘, 아이템 입자 | O | `put_template` |
| 컴포넌트: `jukebox_playable`·`instrument`·`provides_trim_material`·`damage_type`·닭/노틸러스 변형의 either 제거, `damage_resistant`·`provides_banner_patterns` 집합화, `blocks_attacks.bypassed_by` | – | 서버가 보내지 않는 컴포넌트 |
| 새 레지스트리: `world_clock`, 소리 변형, 타임라인 시계, 차원 `default_clock` | O | `data/versions/<p>/synced_registries.json` |
| `game_rule_values`, `set_game_rule`, `low_disk_space_warning`, `client_command` 2 | – | 받으면 무시 |

## 775 → 776 (26.2)

| 변경 | 사용 | 처리 |
|---|---|---|
| `set_player_team`: 표시명·접두·접미·이름표·충돌·색(선택)·플래그 순서 | O | |
| `login_finished` 에 세션 UUID, `login` 에 `online_mode` | O | |
| `spectate_entity` 는 선택 varint, 엔티티 번호 0 불가 | O | |
| 슬라임·마그마 큐브 메타데이터 16/17 삽입 | – | |
| 침대 블록 엔티티 삭제 | O | 775 이하 청크에는 침대마다 빈 블록 엔티티를 채워 보냄 |
| 입자 `geyser*`, 컴포넌트 `sulfur_cube_content` | – | 옵션이 필요한 입자는 보내지 않음 |

## 776 → 777 (26.3)

| 변경 | 사용 | 처리 |
|---|---|---|
| `login`·`respawn` 게임 모드 varint, 이전 모드 선택 varint | O | |
| 이동: varint 플래그(지면, 단계 수<<1) + 단계별 틱·변위, 회전은 뒤. `entity_position_sync` 는 경로형 | O | 1단계 3틱 |
| `accept_teleportation` 에 좌표·회전 포함, 뒤따르던 이동 패킷 없음 | O | 확인 후 이동 1회로 처리(안티치트 포함) |
| 서버행 `punch` 가 `swing` 대체. 클라이언트는 때리기만 보고 | O | 우클릭 성공 시 서버가 다른 사람에게 팔 휘두르기를 보냄 |
| `animate` 번호 재배치, 팔 휘두르기는 `swing_animation`(종류·길이) | O | 창은 찌르기 |
| `player_action` 1 = 캐는 면 변경 | O | |
| 캐는 동안의 입자·소리: 레벨 이벤트 2019(매 틱)/2020(4틱마다)을 서버가 보내야 함 | O | `mining_feedback` |
| 물약 깨짐 소리: 레벨 이벤트 1053/1054 분리 | O | `splash_effect` |
| `level_particles`: 입자가 맨 앞, 축별 속도, 개수 varint, 난수 방식 | O | |
| `explode` 끝에 소리 재생 여부, 표지판 편집 면 varint, 조명 마스크는 바이트 비트셋 | O | |
| 발전 과제 좌표 위치 이동 | O | 토스트 인코더(현재 미전송) |
| 장식된 도자기 `sherds` 가 면 이름 컴파운드 | O | 청크 블록 엔티티 |
| 컴포넌트: `swing_animation` → `attack_animation`/`interact_animation`, `map_color` 삭제, 갑옷 장식 `palette_id`, 악기·도자기·소비 효과 | – | |
| 양조기 데이터 2/3, `update_recipes` 양조 집합 | – | 양조기·조합법 패킷 없음 |
| `post_effects`, `add_transient_block`, `player_chat` 필터 비트셋 | – | 채팅은 시스템 메시지 |

## 777 → 778 (26.4)

| 변경 | 사용 | 처리 |
|---|---|---|
| 로그인 키 교환: X25519 + HKDF-SHA256, 방향별 AES/CFB8 키, HMAC 증명, 세션 해시 base32hex | O | `session_keys.rs` |
| `apply_options`/`options_applied`: 암호화·압축을 켜기 전 확인을 기다림 | O | |
| 핸드셰이크 주소에 `?…` 가 붙고 255자를 넘을 수 있음 | O | 길이 허용, 뒷부분 버림 |
| `login`·`respawn` 에서 시드 해시와 디버그 여부 삭제 | O | |
| 생물 군계가 블록 단위(4096칸) | O | |
| 이동 단계에 즉시 시작 여부, 위치 동기화에 머리 방향 | O | |
| 폭발 밀침이 `add_entity_motion` 으로 분리, 입자·소리 선택 | O | 폭발 직전에 전송 |
| 명령 인자 이름 변경, 문자열 3종 분리, 추천 종류 번호 | O | `ArgTypeIds::load` |
| 긴 툴팁 줄 자동 나눔: `tooltip_display.split_lines` | O | 이름·설명이 있는 아이템은 끔 |
| `item_snowball` 입자 삭제 | O | 눈덩이 아이템 입자로 대체 |
| `player_action` 7 = 사용 취소 | O | |
| 입자 `current_down`·`bubble_column_up` 에 값 | O | |
| 레벨 이벤트 1002·1004·1051 삭제 | – | 서버가 보내지 않음 |
| `transfer` 속성, 설정 단계 `commands`, `minecraft:mod_list`, 좀비 메타데이터 19 | – | `mod_list` 는 무시 |

## 778 → 779 (26.4.1)

| 변경 | 사용 | 처리 |
|---|---|---|
| 서버행 `set_game_rule` 키가 번호로 | – | |

암호화 정보에 프로토콜 번호가 들어가므로 778 과 779 의 세션 해시는 서로 다르다.

## 검증

- `mc-proto/tests/hostile_input.rs`: 전 버전 왕복·잘린 입력·변조 입력.
- `meteus-net`: Via 의 `SessionKeys26_4` 를 JDK 에서 돌려 얻은 값과 비교, 온라인 모드 로그인(가짜 세션 서버) 두 방식.
- `meteus-server/tests/schema.rs`: `mc-proto` 와 코드를 공유하지 않는 해석기로 775 ~ 779 가 받은 모든 패킷을
  끝 바이트까지 다시 읽음(로그인·레지스트리·청크 내용·아이템·메타데이터·명령·팀·점수판). 26.1 은 PrismarineJS 스키마,
  26.2 이후는 Via 를 보고 쓴 차이 파일(`meteus-testkit/schema`)이라 독립성이 더 낮다.
- `meteus-server/tests/client_matrix.rs`: 전 버전 접속·이동·전투·이동 서버·메뉴·서버 목록.
- 765 ~ 774: 변경 전 커밋과 설정 묶음·청크·아이템·번호표·실제 접속 패킷을 바이트 단위로 비교해 같음.
  예외는 침대 블록 엔티티가 빠져 있던 맵(`ship`)의 청크뿐이며, 이제 침대가 보인다.

## 실제 클라이언트로만 확인할 수 있는 것

- 모장 세션 서버를 거친 26.4+ 온라인 모드 로그인.
- 26.1·26.1.1 처럼 팩 버전이 다른 클라이언트에게 보내는 레지스트리 전체 내용의 해석.
- 화면에 보이는 것: 보간, 팔 휘두르기, 캐는 입자·소리, 툴팁 줄, 하늘·시각.
- 26.3+ 클라이언트가 우클릭 때 정말 `punch` 를 보내지 않는지(Via 동작에서 추론).
- 아이템 클릭 해시: 26.x 의 해시 규칙이 1.21.11 과 같다고 보고 처리(다르면 서버가 칸을 다시 보내 고침).
