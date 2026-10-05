# METEUS

1.8 "Lobby And Minigames" 팩을 Minecraft 1.21.11로 업그레이드하고, 모든 서버를 PvP 서버의 시스템(메시지·메뉴·스코어보드·ELO/티어·랭킹·치장·파티/친구/길드)으로 통일한 네트워크.

- 계획: [docs/PLAN-v4.md](docs/PLAN-v4.md)
- 결정 기록: [docs/DECISIONS.md](docs/DECISIONS.md)
- 진행 상황: [docs/STATUS.md](docs/STATUS.md)
- 결함 대장: [docs/DEFECTS.md](docs/DEFECTS.md)
- 콘텐츠 목록: [docs/CONTENT.md](docs/CONTENT.md)

| 폴더 | 내용 |
|---|---|
| `server/` | ASP(AdvancedSlimePaper) 1.21.11 포크 — 패치 파일이 원본 |
| `platform/` | 우리 코드(Gradle): common · core · proxy · lobby · pvp · bedwars · skywars · bridge · buildbattle · tntrun · parkour |
| `content/` | 맵·아레나·킷·메뉴·NPC·홀로그램·치장·랭크·한국어 문구(데이터만) |
| `vendor/` | ViaVersion·ViaBackwards·Grim·WorldEdit 고정 버전(`SHA256SUMS`로 검증, JAR은 git 제외) |
| `deploy/` | `network.json`(역할·인스턴스·포트·힙), 역할별 설정 템플릿, Velocity 템플릿 |
| `tests/` | 단위 테스트 외의 봇 시나리오 |
| `tools/` | `build.ps1` · `run.ps1` · `test.ps1` · `db.ps1` · `content-import` |

옛 작업 트리(`../agc-asp`, `../agc-plugins`, `../pvp`, `../minigame` 등)는 참고·변환 입력으로만 쓰며 수정하지 않는다.
