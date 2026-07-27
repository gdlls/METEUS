# E2E Test Infra: minestom-pvp

## Test Philosophy
- Opaque-box, requirement-driven. No dependency on implementation design.
- Methodology: Category-Partition + BVA + Pairwise + Workload Testing.

## Feature Inventory
| # | Feature | Source (requirement) | Tier 1 | Tier 2 | Tier 3 |
|---|---------|---------------------|:------:|:------:|:------:|
| 1 | 1.21.11 Combat System (Knockback, Damage, Invulnerability, Sweeping Edge, Mace, Wind Charge) | ORIGINAL_REQUEST R1 | 5 | 5 | ✓ |
| 2 | 1.21.11 Projectile System (Trajectories, Hitboxes, Enderman invulnerability) | ORIGINAL_REQUEST R1 | 5 | 5 | ✓ |
| 3 | Kit System (Selection, Customization GUI) | ORIGINAL_REQUEST R2 | 5 | 5 | ✓ |

## Test Architecture
- Test runner: `mvn test`
- Test cases should be written using JUnit/Mockito targeting Minestom simulated instances.
- Directory layout: `src/test/java/org/qoneq/minestom/`

## Real-World Application Scenarios (Tier 4)
| # | Scenario | Features Exercised | Complexity |
|---|----------|--------------------|------------|
| 1 | Full PvP Dual (Kit selection -> Combat -> Projectiles -> Mace/Wind Charge finish) | 1, 2, 3 | High |

## Coverage Thresholds
- Tier 1: ≥5 per feature
- Tier 2: ≥5 per feature (where boundaries exist)
- Tier 3: pairwise coverage of major feature interactions
- Tier 4: ≥5 realistic application scenarios
