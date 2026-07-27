# Project: Minestom-PvP 1.21.11 Refactor

## Architecture
The project is built on Minestom and contains a custom implementation of `io.github.togar2.pvp` adapted for 1.21 mechanics, alongside a custom Kit system `org.qoneq.minestom.kit`.

The goal is to perfectly align combat mechanics with Vanilla 1.21.11 and preserve the Kit system. The previously-listed "RPG-like features to remove" (cosmetic, guild, party, quest, rank) are **Server features** that are still in active use and **must be preserved** — they are out of scope for vanilla combat parity. The original M1 deletion goal was a misreport.

## Milestones
| # | Name | Scope | Dependencies | Status |
|---|------|-------|-------------|--------|
| 1 | Module Cleanup (REPORT-CORRECTED) | 원래 M1 보고는 `cosmetic`/`guild`/`party`/`quest`/`rank` 패키지 삭제로 DONE 표시했으나, 해당 디렉터리·소스·PlayerStats 필드·테스트가 모두 현존함 (combat Server features). 삭제는 실행되지 않았으며 목표 자체가 잘못 분류된 것. | none | **NOT DONE (보고서 정정 완료)** |
| 2 | Vanilla Combat Parity | Fix Enderman arrow damage (`AbstractArrow.java`), remove legacy pearl cooldowns (`CombatListener.java`), optimize `WindChargeProjectile.java` explosion packets. | M1 (재정의) | DONE |
| 3 | Combat Verification | Audit and refine `VanillaAttackFeature.java` for 1.21 Sweeping Edge weapon reach scaling. Verify all combat/projectile functions via Challenger. 22–26차 5-track 정밀 검증으로 대체됨. | M2 | DONE (5-track 통합 검증, 22~26차) |
| 4 | Final Report | Write `REPORT.md` in Korean summarizing the refactor. | M3 | PLANNED |

## Interface Contracts
### `org.qoneq.minestom.kit` ↔ `org.qoneq.minestom.model.PlayerStats`
- Kit system depends on `PlayerStats` for food policies and custom kit layouts. `PlayerStats` 는 `rank`/`cosmetic`/`quest`/`guild` 등 Server feature 필드를 유지 (이전 M1 의 "삭제 후 kit 관련만 유지" 가정 자체가 잘못).

### `org.qoneq.minestom.combat` ↔ Vanilla Mechanics
- Combat listener/feature 는 `io.github.togar2.pvp` 와 Minestom native event 만 사용. cosmetic/guild/party/quest/rank manager 는 Server feature 영역으로 별도 운영 (combat vanilla 정렬과 무관).

## M1 보고서 정정 근거 (Verifier 측정, 2026-07-11)

| 항목 | 원래 M1 주장 | 실측 결과 |
|------|------------|---------|
| `cosmetic/` 삭제 | 삭제됨 | **3 파일 잔존** (`Cosmetic.java` 115 / `CosmeticType.java` 22 / `PlayerCosmetics.java` 71) + `CosmeticListener.java` 105 라인 |
| `guild/` 삭제 | 삭제됨 | **2 파일 잔존** (`Guild.java` 135 / `GuildManager.java` 569) |
| `party/` 삭제 | 삭제됨 | **2 파일 잔존** (`Party.java` 56 / `PartyManager.java` 292) |
| `quest/` 삭제 | 삭제됨 | **1 파일 잔존** (`Quest.java` 42) |
| `rank/` 삭제 | 삭제됨 | **2 파일 잔존** (`Rank.java` 118 / `Tier.java` 46) + 테스트 17개 (RankTest 9 + TierTest 8) |
| `PlayerStats.java` refactor | rank/cosmetic/party/guild 필드 제거 | **29개 참조 잔존** — `import rank.Rank`, `rank = Rank.DEFAULT`, `completedQuests`, `cosmetics`, `showGuild`, `getRank/setRank`, `getCosmetics/setCosmetics` 등 그대로 |
| `CombatListener.java` refactor | 컴파일 fix | **311 라인 그대로** 잔존 |

**결론**: M1 의 "삭제 DONE" 보고는 **실제 코드와 일치하지 않음**. 해당 패키지들은 현재 codebase 에서 Server feature 로 활발히 사용 중 (CosmeticListener 는 particle/trail, GuildManager 는 name tag, PartyManager 는 party chat, Rank/Tier 는 elo/gui). Combat parity 와 직접 충돌 없으므로 보존이 올바른 분류.

## Code Layout
- `src/main/java/org/qoneq/minestom/`
  - `kit/` (Must be preserved intact)
  - `combat/`, `listener/` (Will be updated for parity and cleanup)
  - `model/` (Contains PlayerStats)
  - `io/github/togar2/pvp/` (Contains embedded Minestom PvP library)
