# 진행 상황

| 단계 | 상태 |
|---|---|
| P0 재정비 | 완료 |
| P1 서버 기반 | 완료 |
| P2 기반 코드 | 진행 중 |
| P3 로비 + PvP | 대기 |
| P4 BedWars | 대기 |
| P5 SkyWars + Arcade | 대기 |
| P6 클라이언트·안티치트·콘텐츠 | 대기 |
| P7 출시 | 대기 |

## P0 기록

- 2026-10-05 백업: `%USERPROFILE%\meteus-backup\p0-20261005\` — `maps.zip`(slime 259 + lobby2 + PvP 월드, 409파일), `configs.zip`(플러그인 설정·역할 설정·ops·velocity, 2,058파일), `our-sources.zip`(PvP·네트워크·프록시·26.2 AGC 코드와 패치·scripts·tests, 1,952파일), `agc-asp-uncommitted.patch` + `agc-asp-untracked.zip`(커밋 안 된 수정 55 + 미추적 23, HEAD `ca59fc9`), `meteus-db.dump`(PostgreSQL). `SHA256SUMS.txt` 전부 OK, zip 무결성 검사 OK.
- 2026-10-05 실데이터 확인: 테스트 봇 데이터뿐 → 새 스키마로 시작(`DECISIONS.md`).

## P1 기록

- 서버(`server/`): agc-asp 정리본. 제거 패치 26개 + ServerLevel 3 hunk(패킷 배칭·아웃박스·웨이포인트·청크 패킷 캐시 등), 유지 패치는 `DECISIONS.md`. 컴파일 OK, core 계약 테스트 239/239(맵 236개 패리티), 저장 큐 127 assertion, module-runtime 9/9.
- 모듈 로더: `MeteusModuleSource` + 역할 카탈로그(`META-INF/meteus/modules.properties`). dev 역할로 폴더·번들 JAR 양쪽에서 MeteusCore 활성화 확인, `plugins/`에 JAR 있으면 부팅 거부 확인(실험 ①).
- vendor: ViaVersion·ViaBackwards 5.11.0, Grim v2.3.73을 소스에서 빌드(`tools/vendor.py`). ViaVersion `shutdownLoaderExecutor` 경합 1건 소스 수정.
- 실행: `tools/run.py start|stop|status`(`deploy/network.json`, 템플릿 `deploy/templates/common`). lobby-1 + pvp-1 + 테스트 프록시 기동, 로그 ERROR 0. 1.21.11·1.21.4 봇이 프록시 경유 접속(Grim + 백엔드 Via 공존, 실험 ⑥).
- 실험(`platform/probe` 모듈, dev 역할 전용 / `tests/bots/probe.js`), 2026-10-06:
  - ② Dialog: 1.21.11 봇이 `show_dialog` 수신 → 콜백 버튼(`DialogAction.customClick(callback)`)과 키 버튼(`PlayerCustomClickEvent`) 모두 텍스트 입력값과 함께 서버 도달. Paper는 콜백을 다음 틱에 등록하므로 같은 틱 안의 클릭은 무시됨(사람 입력엔 영향 없음).
  - ③ 1.21.4 봇: ViaBackwards가 상자 화면(책 = 텍스트 입력, 버튼 2개)으로 대체, 두 버튼 모두 같은 콜백 도달. 텍스트 편집은 모루 화면(ViaBackwards 설계).
  - ④ slime: `Aegis` 템플릿 클론 30회 로드 → 플레이어 입장·퇴장 → 언로드, 월드 수 2→2, ASP 로드 0→0, 언로드한 월드 30개 전부 GC 회수.
  - ⑤ Mannequin: 저장된 서명 textures로 생성(Mojang 조회 없음), 클라이언트 메타데이터에 서명 포함 프로필 전달 확인. 실제 화면 표시는 화면 체크리스트에서.
- 맵 오프라인 업그레이드: slime 맵 236개는 이미 1.21.11(데이터 버전 4671). 바닐라 월드 3개를 원본에서 변환(`tools/content-import/convert_worlds.py`): `lobby2`(원본 1.8 팩, 1,303청크), `pvp_lobby`(421), `pvp_kit_arena`(547) → `content/maps/converted.json`. 서버에서 로드 시 오류 0, 스폰·블록 확인.
- ④ 재확인: 처음 "회수 안 됨"으로 보인 것은 `-XX:+DisableExplicitGC`로 `System.gc()`가 무시된 탓(live 힙 덤프 시점에 클론 월드 0개). probe는 GC.run 진단 명령을 쓰도록 수정, 변환 맵 3종 각 5회 + Aegis 30회 임대·반납 후 전부 회수. 힙 경로 분석기 `tools/heap/HeapPath.java` 추가.
- 완료 확인(2026-10-06): lobby·pvp·bedwars·skywars·arcade 역할을 하나씩 부팅 → 각각 core + ViaVersion + ViaBackwards + Grim, ERROR 0. Grim은 알림·로그·셋백만(자동 킥/밴 없음, 웹훅 꺼짐).
- P2로 넘김: 스키마 v1·제어 링크·프록시(계획상 P2), `kr.meteus.engine.*` 훅 API(처음 필요한 모듈과 함께), build 역할의 WorldEdit(아레나 설정 작업 때).
