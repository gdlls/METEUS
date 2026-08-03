# Project: Minestom-PvP 1.20+/1.21+ Engine Overhaul

## Architecture
The project is built on Minestom and contains a custom implementation of `io.github.togar2.pvp` adapted for 1.20+/1.21+ mechanics, alongside `org.qoneq.minestom` packages covering Combat, AntiCheat, Kits, Cosmetics, Guilds, Parties, and Commands.

The primary objective is achieving 100% theory & feel parity with Vanilla 1.20+/1.21+ Minecraft combat/physics from direct decompiled Fabric/vanilla source code, optimizing multi-threaded performance & server security, fixing KDR calculation & particle cosmetic movement bugs, and building an engine-tailored custom anti-cheat.

## Milestones
| # | Name | Scope | Dependencies | Status |
|---|------|-------|-------------|--------|
| 1 | Vanilla 1.20+/1.21+ Combat & Physics Parity | Direct manual analysis of decompiled vanilla code (`.vanilla-reference-20260726/decompiled`) for knockback, velocity, attack cooldown, hitbox computation, reach calculation, and tick scheduling. Implement and verify 100% parity. | none | DONE |
| 2 | Multi-threaded Performance Optimization & Security Hardening | Minestom multi-threading & async pipelines optimization maintaining player feel and tick accuracy; server security hardening (packet manipulation validation, vulnerability patches, chunk/entity deloading, memory leak prevention). | M1 | IN_PROGRESS |
| 3 | Engine Bug Fixes (KDR, Particle Cosmetics) | Fix KDR calculation overflow/logic bug where kills decrease KDR; fix particle cosmetic movement state bug (working on walking vs jumping across movement states). | M1 | PLANNED |
| 4 | Engine-tailored Custom AntiCheat Overhaul | Implement custom anti-cheat (Movement/Combat Validation) integrated directly into Minestom PvP pipeline (`org.qoneq.minestom.anticheat`). | M1, M2 | PLANNED |
| 5 | Final E2E Pass, Adversarial Hardening & Final Report | Run Tier 1-4 E2E tests, Tier 5 white-box adversarial testing, write comprehensive Korean report (`REPORT.md`), and notify Sentinel. | M1, M2, M3, M4 | PLANNED |

## Interface Contracts
### `org.qoneq.minestom.combat` ↔ `io.github.togar2.pvp`
- Combat feature set handling attack cooldowns, knockback, velocity, hitboxes, and reach calculations aligned with Vanilla 1.20+/1.21+ decompiled math.

### `org.qoneq.minestom.anticheat` ↔ Minestom PvP Pipeline
- Movement & Combat validation listeners intercepting player input packets, position updates, and combat events in real-time with zero false positives for legit vanilla mechanics.

### `org.qoneq.minestom.stats` ↔ `PlayerStats`
- KDR calculation logic guaranteeing correct kill/death ratio updates without overflow or logic inversion.

## Code Layout
- `src/main/java/org/qoneq/minestom/`
  - `anticheat/` (Custom anti-cheat manager, checks, compensated world, movement predictor)
  - `combat/` (Vanilla 1.21 explosion supplier, verifier, listeners)
  - `cosmetic/` (Particle cosmetics, cosmetic type listeners)
  - `kit/` (Kit selection, customization, and kit combat features)
  - `model/` (PlayerStats, player data models)
  - `io/github/togar2/pvp/` (Adapted PvP library for Minestom: damage, entity, enchantment, feature, projectile)
