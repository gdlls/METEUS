# 진행 상황

| 단계 | 상태 |
|---|---|
| P0 재정비 | 진행 중 |
| P1 서버 기반 | 대기 |
| P2 기반 코드 | 대기 |
| P3 로비 + PvP | 대기 |
| P4 BedWars | 대기 |
| P5 SkyWars + Arcade | 대기 |
| P6 클라이언트·안티치트·콘텐츠 | 대기 |
| P7 출시 | 대기 |

## P0 기록

- 2026-10-05 백업: `%USERPROFILE%\meteus-backup\p0-20261005\` — `maps.zip`(slime 259 + lobby2 + PvP 월드, 409파일), `configs.zip`(플러그인 설정·역할 설정·ops·velocity, 2,058파일), `our-sources.zip`(PvP·네트워크·프록시·26.2 AGC 코드와 패치·scripts·tests, 1,952파일), `agc-asp-uncommitted.patch` + `agc-asp-untracked.zip`(커밋 안 된 수정 55 + 미추적 23, HEAD `ca59fc9`), `meteus-db.dump`(PostgreSQL). `SHA256SUMS.txt` 전부 OK, zip 무결성 검사 OK.
- 2026-10-05 실데이터 확인: 테스트 봇 데이터뿐 → 새 스키마로 시작(`DECISIONS.md`).
