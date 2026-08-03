# Project: Minestom-PvP 1.20+/1.21+ Engine Overhaul

## Architecture
The project is built on Minestom and contains a custom implementation of `io.github.togar2.pvp` adapted for 1.20+/1.21+ mechanics, alongside `org.qoneq.minestom` packages covering Combat, Security, Kits, Cosmetics, Guilds, Parties, and Commands.

The primary objective is achieving 100% theory & feel parity with Vanilla 1.20+/1.21+ Minecraft combat/physics from direct decompiled Fabric/vanilla source code, optimizing multi-threaded performance & server security, and fixing KDR calculation & particle cosmetic movement bugs.

## Milestones
| # | Name | Scope | Dependencies | Status |
|---|------|-------|-------------|--------|
| 1 | Vanilla 1.20+/1.21+ Combat & Physics Parity | Direct manual analysis of decompiled vanilla code (`.vanilla-reference-20260726/decompiled`) for knockback, velocity, attack cooldown, hitbox computation, reach calculation, and tick scheduling. Implement and verify 100% parity. | none | DONE |
| 2 | Multi-threaded Performance Optimization & Security Hardening | Minestom multi-threading & async pipelines optimization maintaining player feel and tick accuracy; server security hardening (packet manipulation validation, vulnerability patches, chunk/entity deloading, memory leak prevention). | M1 | IN_PROGRESS |
| 3 | Engine Bug Fixes (KDR, Particle Cosmetics, Edge Cases) | Fix KDR calculation logic bug; fix particle cosmetic movement state bug; resolve deadlock risks, memory leaks, and missing listeners across various managers. | M1 | DONE |
| 4 | Engine-tailored Custom AntiCheat Overhaul | Custom anti-cheat (Movement/Combat Validation) integrated into Minestom PvP pipeline. | M1, M2 | CANCELLED (2026-08-03 — anti-cheat scope removed; general security preserved in `org.qoneq.minestom.security`) |
| 5 | Final E2E Pass, Adversarial Hardening & Final Report | Run Tier 1-4 E2E tests, Tier 5 white-box adversarial testing, write comprehensive Korean report (`REPORT.md`), and notify Sentinel. | M1, M2, M3 | PLANNED |

## Interface Contracts
### `org.qoneq.minestom.combat` ↔ `io.github.togar2.pvp`
- Combat feature set handling attack cooldowns, knockback, velocity, hitboxes, and reach calculations aligned with Vanilla 1.20+/1.21+ decompiled math.

### `org.qoneq.minestom.stats` ↔ `PlayerStats`
- KDR calculation logic guaranteeing correct kill/death ratio updates without overflow or logic inversion.

## Code Layout
- `src/main/java/org/qoneq/minestom/`
  - `combat/` (Vanilla 1.21 explosion supplier, verifier, listeners)
  - `security/` (Input validation, chat flood / duplicate spam guard, Mojang username whitelist)
  - `cosmetic/` (Particle cosmetics, cosmetic type listeners)
  - `kit/` (Kit selection, customization, and kit combat features)
  - `model/` (PlayerStats, player data models)
  - `io/github/togar2/pvp/` (Adapted PvP library for Minestom: damage, entity, enchantment, feature, projectile)
