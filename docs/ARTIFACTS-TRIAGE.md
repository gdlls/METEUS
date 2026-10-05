# artifacts/ 정리 목록

`artifacts/` 전체 233개 항목, 45.55 GB (2026-10-05 측정). 원칙: 아래 "남김" 2개만 두고 나머지는 **사용자 승인 후 삭제**(P7). 백업은 `%USERPROFILE%\meteus-backup\p0-20261005\`에 필요한 원본(맵·설정·소스)만 받아 두었다 — 후보 JAR·게이트 산출물은 재생성 가능한 중간물이라 백업하지 않는다.

## 남김

| 항목 | 크기 | 이유 |
|---|---:|---|
| minecraft-bot-runtime | 0.47 GB | 봇 하네스 런타임(mineflayer) — tests로 옮겨 재사용 |
| bedwars1058-audit | 0.01 GB | BedWars 25.9 디컴파일 비교 자료 — P4 diff 참고 후 삭제 |

## 삭제 대상(분류별)

| 분류 | 항목 수 | 크기 |
|---|---:|---:|
| 후보 서버 JAR(asp-1.21.11-*) | 128 | 15.55 GB |
| 게이트·부하 산출물 | 4 | 26.40 GB |
| AGC 벤치·감사·스모크 | 48 | 2.07 GB |
| 통합 산출물(integration-*) | 7 | 0.20 GB |
| 기타 | 44 | 0.84 GB |

## 큰 항목 상위 15

| 항목 | 크기 | 파일 수 |
|---|---:|---:|
| integration-boot-gate | 11.42 GB | 12858 |
| load-profile | 9.65 GB | 13086 |
| network-integration | 5.33 GB | 7993 |
| agc-network-bundled-smoke | 0.98 GB | 573 |
| agc-bedwars1058-m2 | 0.91 GB | 3569 |
| minecraft-bot-runtime | 0.47 GB | 6513 |
| velocity-agc | 0.25 GB | 12 |
| asp-1.21.11-agc-twenty-modules-attributehider-private | 0.21 GB | 8 |
| asp-1.21.11-agc-eighteen-public-modules-attributehider | 0.21 GB | 8 |
| asp-1.21.11-agc-integration-20261004-r92 | 0.16 GB | 4 |
| asp-1.21.11-agc-integration-20261005-r95 | 0.16 GB | 4 |
| asp-1.21.11-agc-integration-20261005-r94 | 0.16 GB | 4 |
| asp-1.21.11-agc-integration-20261004-r93 | 0.16 GB | 4 |
| asp-1.21.11-agc-integration-20260929-r90 | 0.14 GB | 4 |
| asp-1.21.11-agc-integration-20260928-r86 | 0.14 GB | 4 |
