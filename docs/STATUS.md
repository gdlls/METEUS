# 진행 상황

| 단계 | 상태 |
|---|---|
| P0 재정비 | 완료 |
| P1 서버 기반 | 진행 중 |
| P2 기반 코드 | 대기 |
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
- 남은 것: 실험 ②③④⑤, 스키마 v1, 프록시 스켈레톤, 맵 오프라인 업그레이드.
