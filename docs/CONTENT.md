# METEUS 콘텐츠 가이드 (`CONTENT.md`)

모든 맵·아레나·킷·상점·치장·파쿠르·퀘스트·리더보드 설정은 `content/` 아래에 UTF-8 JSON(BedWars 상점/업그레이드/아레나는 `content/bedwars/data/*.yml`)으로 관리되며, 한국어 메시지 번들은 각 모듈의 `src/main/resources/meteus/lang/*.properties`에 위치한다.

콘텐츠를 수정한 뒤에는 반드시 아래 정적 검증기(S16)를 실행해 참조 무결성(맵·아이템·파티클·사운드·번역 키)을 확인한다:

```powershell
python tools/validate_content.py
```

---

## 1. 디렉터리 구조 (`content/`)

| 경로 | 설명 | 변환/생성 스크립트 |
|---|---|---|
| `content/maps/*.slime` | 239개 슬라임 월드 템플릿(1.21.11 데이터 버전 4671, 레거시 블록 엔티티 아이템 평탄화 완료) | `tools/content-import/import_maps.py`, `convert_worlds.py` |
| `content/lobby.json` | 메인 로비(`lobby2`) 스폰·런치패드·더블점프·NPC 12개·홀로그램 8개 | `tools/content-import/convert_lobby.py` |
| `content/cosmetics.json` | 통합 치장품 256종(PvP 69종 + SkyWars 103종 + GadgetsMenu 모자·배너·슈트·망토/오라 84종) | `tools/content-import/convert_cosmetics.py`, `convert_skywars.py` |
| `content/leaderboards.json` | 통합 리더보드 정의(PvP 킷 12종·통계 3종, BedWars, SkyWars, Bridge, BuildBattle, TNTRun, 파쿠르 5종) | 직접 편집 |
| `content/parkour.json` | 코스형 파쿠르 4코스(`lobby2`, `nice`, `bwlobby`, `swlobby7` 시작·체크포인트·도착 발판) | `tools/content-import/convert_parkour.py` |
| `content/parkour-endless.json` | 무한 파쿠르 영역(`tntlobby1`의 `tnt1` 영역 및 블록 팔레트 32종) | `tools/content-import/convert_endless.py` |
| `content/quests.json` | 일일/주간 퀘스트 5종 및 도전 과제 3종 | `tools/content-import/convert_quests.py` |
| `content/bedwars/` | `lobby.json`(`bwlobby` NPC·홀로그램) + `data/`(아레나 32개, 상점, 팀 업그레이드, 한국어 번역) | `tools/content-import/convert_bedwars.py` |
| `content/skywars/` | `skywars.json`, `lobby.json`, `maps/*.json`(8개), `loot/*.json`(6개), `kits/*.json`(3개) | `tools/content-import/convert_skywars.py` |
| `content/bridge/` | `bridge.json`, `lobby.json`, `kits.json`(9개), `arenas/*.json`(12개: 1v1~4v4) | `tools/content-import/convert_bridge.py` |
| `content/buildbattle/` | `buildbattle.json`, `lobby.json`, `themes.json`(솔로/팀/GTB 주제), `options.json`(투표·바이옴·파티클·머리), `arenas/*.json`(15개) | `tools/content-import/convert_buildbattle.py` |
| `content/tntrun/` | `tntrun.json`, `lobby.json`, `arenas/*.json`(3개: `tnt`, `tnt1`, `tnt2`) | `tools/content-import/convert_tntrun.py` |

---

## 2. 맵 편집 (`build` 역할 + WorldEdit)

맵 블록이나 구조물을 수정할 때는 공개 라우팅에서 분리된 `build` 역할 인스턴스를 사용한다(`role.build=core,worldedit`).

1. `content/maps/<월드>.slime`은 템플릿으로 보관되며, 게임 중에는 `Worlds.lease(template, cloneName)`로 메모리 복제본만 생성·폐기하므로 원본 파일이 오염되지 않는다.
2. 새 바닐라 월드를 슬라임 포맷으로 가져올 때는 `tools/content-import/convert_worlds.py`를 사용하며, 상자·호퍼 속 구버전 아이템 ID 검사는 `tools/slime` 도구가 자동으로 수행한다.

---

## 3. 번역 번들 (`meteus/lang/*.properties`)

모든 사용자 노출 문구는 MiniMessage 포맷을 사용하는 한국어 `.properties` 번들에 있다:
- 공통: `platform/common/src/main/resources/meteus/lang/ko.properties`
- 코어: `platform/core/src/main/resources/meteus/lang/core.properties`
- 프록시: `platform/proxy/src/main/resources/meteus/lang/proxy.properties`
- 각 모듈: `platform/<module>/src/main/resources/meteus/lang/<module>.properties`

코드에서 `msg("키")` 또는 `text().get("키")`로 참조하는 모든 키는 `python tools/validate_content.py`가 정적 스캔하여 누락 시 즉시 오류를 보고한다.
