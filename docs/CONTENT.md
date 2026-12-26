# METEUS 콘텐츠 가이드 (`CONTENT.md`)

모든 맵·아레나·킷·상점·치장·파쿠르·퀘스트·리더보드 설정은 `content/` 아래에 UTF-8 JSON(BedWars 상점·업그레이드·아레나는 `content/bedwars/data/*.yml`)으로 관리되며, 사용자 노출 문구 번들은 `content/lang/*.toml`에 있다.

콘텐츠를 수정한 뒤에는 반드시 아래 정적 검사를 실행한다:

```powershell
.\target\release\meteus.exe content check --content content
```

검사는 ① `content/` 아래 모든 `.json`의 문법과 금지 문자열 `examplemc`, ② `content/lang/*.toml` 번들 로드(중복 키·색 정의), ③ `content/maps/*.slime`의 Slime v13 헤더, ④ `parkour-endless.json`의 월드 참조를 확인한다. 오류가 없으면 `content check OK: <파일 수> files checked (<맵 수> Slime maps)`와 종료 코드 0, 있으면 `ERROR: ...` 목록과 종료 코드 1이다.

검사는 읽기 전용이며 **런타임 핫 리로드는 아니다** — 살아 있는 인스턴스는 기동 시 읽은 설정·번역·맵을 그대로 쓰므로 반영하려면 프로세스를 재시작한다. 검사 범위는 `.json`·`.toml`·`.slime`뿐이라 BedWars의 `.yml` 오류는 여기서 드러나지 않고 서버 기동 시 드러난다(`docs/DEFECTS.md` D112).

---

## 1. 디렉터리 구조 (`content/`)

| 경로 | 내용 |
|---|---|
| `content/maps/*.slime` | Slime v13 월드 템플릿 241개(1.21.11, 데이터 버전 4671). `manifest.json`·`converted.json`은 변환 기록 |
| `content/lobby/lobby.json` | 메인 로비 `lobby2`: 스폰·런치패드·더블점프·NPC 7개(모두 `npcLookAt` 지점을 본다)·홀로그램 6개 |
| `content/lobby/decor.json` | 모든 로비의 장식: 맵별 쿠션(4개 묶음, 앉을 수 있고 부서지지 않음)과 달마다 날리는 계절 파티클 |
| `content/pvp/pvp.json` | `game-pvp`가 시작할 때 읽는다: 로비·연습장 월드와 스폰, POT 낙사 높이, 전투 태그 초, 규칙 동의 게이트(`rules.enabled`). 없는 항목은 코드 기본값을 쓴다 |
| `content/cosmetics.json` | 통합 치장품 275종 |
| `content/inventory.json` | 임포트 도구가 남긴 원본 맵·메뉴 목록 — 런타임이 읽지 않는다(`cargo xtask scan-maps`가 제외) |
| `content/leaderboards.json` | 통합 리더보드 정의 41개 |
| `content/quests.json` | 퀘스트 11종 + 일일 도전 10종(Asia/Seoul, 주간 초기화 금요일) |
| `content/parkour.json` | 코스형 파쿠르 4코스(`lobby2`, `nice`, `bwlobby`, `swlobby7`) |
| `content/parkour-endless.json` | 무한 파쿠르 영역 3개(`lobby2`, `tblobby`, `tntlobby1`), 블록 팔레트 14종 |
| `content/bedwars/` | `lobby.json` + `data/`(`config.yml`, `Arenas/*.yml` 32개, `shop.yml`, `upgrades2.yml`, `levels.yml`, `rewards.yml`) |
| `content/skywars/` | `skywars.json`, `lobby.json`, `maps/*.json`(8개), `loot/*.json`(6개), `kits/*.json`(10개) |
| `content/bridge/` | `bridge.json`, `lobby.json`, `kits.json`, `arenas/*.json`(12개) |
| `content/buildbattle/` | `buildbattle.json`, `lobby.json`, `themes.json`, `options.json`(새 블록 메뉴 = `palette`), `arenas/*.json`(15개) |
| `content/tntrun/` | `tntrun.json`(황금 민들레 = `pickup`), `lobby.json`, `arenas/*.json`(3개) |
| `content/lang/*.toml` | 문구 번들 10개 — 3장 |

### 런타임이 읽지 않는 파일

| 파일 | 이유 |
|---|---|
| `content/bedwars/data/generators.yml` | 생성기 타이밍·상한은 `game-bedwars::generators`의 하이픽셀 기준 상수다(`docs/SCOPE.md:405` 결정 6). 이 파일을 고쳐도 동작이 바뀌지 않는다 |
| `content/bedwars/data/Languages/messages_en.yml` | v7 문구는 `content/lang/bedwars.toml`에서 온다 |
| `content/bedwars/data/sounds.yml` | v7이 읽지 않는다 — 이벤트 사운드 미구현(`docs/DEFECTS.md` D111) |
| `content/bedwars/unfinished-arenas/` | 미완성 아레나 보관용. 로더는 `data/Arenas`만 읽는다 |
| `content/pvp/pvp.json`, `content/inventory.json` | 위 표 참조 |

### 26.2~26.4 신규 요소 수치

| 게임 | 파일 | 항목 |
|---|---|---|
| 베드워즈 | `bedwars/data/shop.yml` | `shop-specials.ice-ball`, `shop-specials.brittle-ice`, 상점 `ice-ball`·`brittle-ice`; 함정은 `upgrades2.yml`의 `base-trap-5` |
| 스카이워즈 | `skywars/skywars.json` | `frost`(얼음 공·살얼음), `frostEvent`(한파) |
| 더 브릿지 | `bridge/bridge.json` | `frost`, `goalEffect`(득점 연출) |
| TNT 런 | `tntrun/tntrun.json` | `pickup` |
| 빌드배틀 | `buildbattle/options.json`, `buildbattle.json` | `palette`, `cushionsPerPlot` |

구버전 클라이언트에는 ViaBackwards 대체 블록·아이템으로 보이고, 아이템 이름은 `data/vanilla-26.4.1/names_ko.json`의 한국어 이름이 붙는다.

---

## 2. 맵 편집 (`build` 역할)

맵 블록이나 구조물을 수정할 때는 공개 라우팅에서 분리된 `build` 역할 인스턴스(`--profile full`)를 사용한다.

1. `content/maps/<월드>.slime`은 템플릿으로만 읽힌다. 인스턴스는 `Template::instantiate()`로 만든 복제본을 쓰고, 아레나 리셋도 템플릿에서 다시 복제하므로 원본 파일은 오염되지 않는다.
2. v6의 변환 스크립트(`tools/content-import/*.py`, `tools/slime`)는 v7 재작성에서 제거됐다. v7에는 범용 바닐라 월드→Slime 변환 명령이 없으므로 새 맵은 Slime v13 템플릿 파일로 직접 공급해야 한다. 읽기·검사 도구는 `cargo xtask map-info <맵 이름 | anvil 차원 디렉터리> [--full-only]`와 `cargo xtask scan-maps [--uhc <차원 디렉터리>]`이고, Slime 쓰기는 `mc_world::slime::write`와 이를 쓰는 전용 명령 `cargo xtask bake-pvp <POT.schem> <uhc dir>`(POT·uhc_world 두 맵만 굽는다)뿐이다.

---

## 3. 번역 번들 (`content/lang/*.toml`)

모든 사용자 노출 문구는 MiniMessage 포맷을 쓰는 TOML 번들에 있고, `platform-ui::lang::Messages::load_dir`가 `content/lang`의 모든 `*.toml`을 읽는다.

- 공유 번들(전역 네임스페이스): `ko.toml`, `core.toml`, `proxy.toml` — 셋 사이 또는 번들 안에서 키가 겹치면 로드 오류
- 모듈 번들(모듈 범위): `lobby.toml`, `minigame.toml`(미니게임 공통: 관전·다시 하기·자리 비움), `pvp.toml`, `bedwars.toml`, `skywars.toml`, `bridge.toml`, `buildbattle.toml`, `tntrun.toml` — 번들 안에서 키가 겹치면 로드 오류

공유 번들의 `prefix`·`brand`·`tag.*`는 접두사와 색 정의이며, 모듈 번들은 `<prefix>`·`<brand>`·`tag.*`로 참조한다. `meteus content check`가 같은 로더로 번들을 검사하므로 키 중복과 잘못된 색 값은 검사에서 드러난다. 코드에서 참조하는 키가 번들에 있는지는 테스트(`crates/platform-ui/tests/lang_keys.rs`)가 모든 크레이트의 소스를 읽어 확인한다. 폴더에 없는 문구는 실행 파일에 내장된 번들에서 가져오고, 키 자체가 화면에 나오는 일은 없다.

화면의 모양은 `theme.toml` 하나에서 바꾼다. 게임 이름의 색(`theme.*`), 사이드바 틀(`sidebar.*`·`board.info`), 탭(`tab.*`), NPC 위 글(`npc.*`), 순위 홀로그램(`table.*`·`top.*`), 입장·퇴장 알림(`join.announce`·`leave.announce`), 서버 목록(`motd.*`)이 모두 거기에 있다.

- `address`: 접속 주소. 사이드바·탭·환영 문구·차단 화면과 호스트 라우팅(`pvp.<address>` → PvP 로비)이 모두 이 값을 쓴다. 예전 주소의 `pvp.meteus.xgs.kr`·`pvp.meteus.kr`도 계속 PvP 로비로 간다.
- `motd.banner`: `on`이면 1.21.9 이상 클라이언트에 `content/motd/motd-textures.json`의 그림 배너(33×2 머리 66개, 원본 `264x16.png`)를, 그보다 낮은 버전에는 `motd.line1`·`motd.line2` 글을 보낸다. `off`이면 모두에게 글을 보낸다. 서버 아이콘은 `content/motd/server-icon.png`이다.
