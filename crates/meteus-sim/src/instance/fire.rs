//! Fire (`FireBlock`, `SoulFireBlock`, `BaseFireBlock`): placement state, survival checks,
//! the scheduled fire tick (ageing, burning neighbours, spreading when the game rule allows
//! it, burning out), flint and steel / fire charges on blocks, and what fire and lava do to
//! players standing in them. Rain does not put fire blocks out.

use super::Instance;
use super::fluids::SIDES;
use super::ticks::Scheduled;
use mc_data::blocks::BlockState;
use mc_types::BlockPos;
use std::collections::HashMap;
use std::path::Path;
use vanilla_combat::DamageSource;

/// `FireBlock.igniteOdds` / `burnOdds` by block id (extracted `block_loot.json`).
pub fn load_flammable(data_dir: &Path) -> Result<HashMap<String, (i32, i32)>, String> {
    let p = mc_data::reference_dir(data_dir).join("extracted/block_loot.json");
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&p).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    Ok(v["flammable"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(k, o)| {
            (
                k.clone(),
                (
                    o["ignite"].as_i64().unwrap_or(0) as i32,
                    o["burn"].as_i64().unwrap_or(0) as i32,
                ),
            )
        })
        .collect())
}

fn off(p: BlockPos, d: [i32; 3]) -> BlockPos {
    BlockPos::new(p.x + d[0], p.y + d[1], p.z + d[2])
}

const BELOW: [i32; 3] = [0, -1, 0];

/// `Player.getFireImmuneTicks`.
const FIRE_IMMUNE_TICKS: i32 = 20;

impl Instance {
    fn is_fire(&self, s: BlockState) -> bool {
        self.maps.blocks.block_of(s).name == "minecraft:fire"
    }

    fn is_soul_fire(&self, s: BlockState) -> bool {
        self.maps.blocks.block_of(s).name == "minecraft:soul_fire"
    }

    fn odds(&self, s: BlockState) -> (i32, i32) {
        if self
            .maps
            .state_flags
            .get(s.0 as usize)
            .is_some_and(|f| f & crate::maps::flags::WATERLOGGED != 0)
        {
            return (0, 0);
        }
        self.globals
            .flammable
            .get(&self.maps.blocks.block_of(s).name)
            .copied()
            .unwrap_or((0, 0))
    }

    fn with_prop_value(&self, s: BlockState, key: &str) -> Option<String> {
        self.state_props(s)
            .into_iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v)
    }

    fn can_burn(&self, s: BlockState) -> bool {
        self.odds(s).0 > 0
    }

    /// `isFaceSturdy(UP)` from the collision shape: the top face is fully covered.
    fn sturdy_top(&self, s: BlockState) -> bool {
        let t = &self.maps.blocks;
        let shape = &t.shapes[t.info(s).collision as usize];
        let mut rects: Vec<[f64; 4]> = shape
            .iter()
            .filter(|b| b[4] >= 1.0 - 1.0E-7)
            .map(|b| [b[0], b[2], b[3], b[5]])
            .collect();
        rects.retain(|r| r[2] > r[0] && r[3] > r[1]);
        !rects.is_empty()
            && rects
                .iter()
                .any(|r| r[0] <= 1.0E-7 && r[1] <= 1.0E-7 && r[2] >= 1.0 - 1.0E-7 && r[3] >= 1.0 - 1.0E-7)
    }

    fn valid_fire_location(&self, p: BlockPos) -> bool {
        SIDES.iter().any(|d| self.can_burn(self.block_at(off(p, *d))))
    }

    fn fire_can_survive(&self, p: BlockPos, s: BlockState) -> bool {
        let below = self.block_at(off(p, BELOW));
        if self.is_soul_fire(s) {
            return self.soul_base(below);
        }
        self.sturdy_top(below) || self.valid_fire_location(p)
    }

    fn soul_base(&self, s: BlockState) -> bool {
        matches!(
            self.maps.blocks.block_of(s).name.as_str(),
            "minecraft:soul_sand" | "minecraft:soul_soil"
        )
    }

    /// `BaseFireBlock.getState`: soul fire on soul blocks, else fire with the faces that touch
    /// burnable blocks when it does not stand on something.
    pub(super) fn fire_state_at(&self, p: BlockPos, age: i32) -> Option<BlockState> {
        let t = &self.maps.blocks;
        let below = self.block_at(off(p, BELOW));
        if self.soul_base(below) {
            return t.state("minecraft:soul_fire", &[]);
        }
        let mut props = vec![("age".to_owned(), age.to_string())];
        let hanging = !self.can_burn(below) && !self.sturdy_top(below);
        for (name, d) in [
            ("north", [0, 0, -1]),
            ("east", [1, 0, 0]),
            ("south", [0, 0, 1]),
            ("west", [-1, 0, 0]),
            ("up", [0, 1, 0]),
        ] {
            let on = hanging && self.can_burn(self.block_at(off(p, d)));
            props.push((name.to_owned(), on.to_string()));
        }
        t.state("minecraft:fire", &props)
    }

    fn fire_age(&self, s: BlockState) -> i32 {
        self.with_prop_value(s, "age")
            .and_then(|a| a.parse().ok())
            .unwrap_or(0)
    }

    fn fire_delay(&mut self) -> u64 {
        30 + self.rng.next_int(10) as u64
    }

    /// `BaseFireBlock.canBePlacedAt` + placing it (flint and steel, fire charges, lava).
    pub(super) fn try_place_fire(&mut self, p: BlockPos) -> bool {
        if !self.maps.blocks.info(self.block_at(p)).is_air {
            return false;
        }
        let Some(s) = self.fire_state_at(p, 0) else {
            return false;
        };
        if !self.fire_can_survive(p, s) {
            return false;
        }
        self.set_block(p, s);
        true
    }

    /// `FlintAndSteelItem.useOn` / `FireChargeItem.useOn` on a block face. Returns true if
    /// the held item was one of them (the click is used up).
    pub(super) fn use_fire_item(&mut self, i: usize, hand: i32, clicked: BlockPos, face: i32) -> bool {
        let g = self.globals.clone();
        let p = &self.players[i];
        let slot = if hand == 1 {
            crate::menu::OFFHAND
        } else {
            p.inventory.selected
        };
        let stack = &p.inventory.items[slot];
        if stack.is_empty() {
            return false;
        }
        let name = g.items.info(stack.item).name.as_str();
        let flint = name == "minecraft:flint_and_steel";
        if !flint && name != "minecraft:fire_charge" {
            return false;
        }
        let creative = p.game_mode == 1;
        let d = SIDES[face.clamp(0, 5) as usize];
        let at = off(clicked, d);
        if !self.try_place_fire(at) {
            return true;
        }
        let c = [at.x as f64 + 0.5, at.y as f64 + 0.5, at.z as f64 + 0.5];
        if flint {
            let pitch = self.rng.next_f32() * 0.4 + 0.8;
            self.play_sound(c, "minecraft:item.flintandsteel.use", 4, 1.0, pitch);
            if !creative {
                self.damage_slot(i, slot, 1);
            }
        } else {
            let pitch = (self.rng.next_f32() - self.rng.next_f32()) * 0.2 + 1.0;
            self.play_sound(c, "minecraft:item.firecharge.use", 4, 1.0, pitch);
            if !creative {
                self.players[i].inventory.items[slot].shrink(1);
            }
        }
        true
    }

    /// `onPlace` of new fire and `updateShape` of fire next to a change.
    pub(super) fn fire_neighbours(&mut self, p: BlockPos) {
        let s = self.block_at(p);
        if self.is_fire(s) || self.is_soul_fire(s) {
            if !self.fire_can_survive(p, s) {
                self.set_block(p, BlockState::AIR);
                return;
            }
            if self.is_fire(s) {
                let delay = self.fire_delay();
                self.schedule(p, Scheduled::Fire, delay);
            }
        }
        for d in SIDES {
            let n = off(p, d);
            let ns = self.block_at(n);
            if !self.is_fire(ns) && !self.is_soul_fire(ns) {
                continue;
            }
            if !self.fire_can_survive(n, ns) {
                self.set_block(n, BlockState::AIR);
            } else if self.is_fire(ns)
                && let Some(next) = self.fire_state_at(n, self.fire_age(ns))
                && next != ns
            {
                self.set_block(n, next);
            }
        }
    }

    /// `FireBlock.tick`.
    pub(super) fn tick_fire_block(&mut self, p: BlockPos) {
        let state = self.block_at(p);
        if !self.is_fire(state) {
            return;
        }
        let delay = self.fire_delay();
        self.schedule(p, Scheduled::Fire, delay);
        if !self.profile.rules.fire_spread {
            return;
        }
        if !self.fire_can_survive(p, state) {
            self.set_block(p, BlockState::AIR);
        }
        let below = self.block_at(off(p, BELOW));
        let infiniburn = matches!(
            self.maps.blocks.block_of(below).name.as_str(),
            "minecraft:netherrack" | "minecraft:magma_block"
        );
        let age = self.fire_age(state);
        let aged = 15.min(age + self.rng.next_int(3) / 2);
        if aged != age
            && self.is_fire(self.block_at(p))
            && let Some(s) = self.with_prop(self.block_at(p), "age", &aged.to_string())
        {
            // `UPDATE_NONE`: no neighbour reactions.
            self.set_block_quiet(p, s);
        }
        if !infiniburn {
            if !self.valid_fire_location(p) {
                if !self.sturdy_top(below) || age > 3 {
                    self.set_block(p, BlockState::AIR);
                }
                return;
            }
            if age == 15 && self.rng.next_int(4) == 0 && !self.can_burn(below) {
                self.set_block(p, BlockState::AIR);
                return;
            }
        }
        for (d, chance) in [
            ([1, 0, 0], 300),
            ([-1, 0, 0], 300),
            ([0, -1, 0], 250),
            ([0, 1, 0], 250),
            ([0, 0, -1], 300),
            ([0, 0, 1], 300),
        ] {
            self.check_burn_out(off(p, d), chance, age);
        }
        let difficulty = self.profile.difficulty as i32;
        for dx in -1..=1 {
            for dz in -1..=1 {
                for dy in -1..=4 {
                    if dx == 0 && dy == 0 && dz == 0 {
                        continue;
                    }
                    let bound = if dy > 1 { 100 + (dy - 1) * 100 } else { 100 };
                    let q = BlockPos::new(p.x + dx, p.y + dy, p.z + dz);
                    let ignite = self.ignite_odds_at(q);
                    if ignite <= 0 {
                        continue;
                    }
                    let chance = (ignite + 40 + difficulty * 7) / (age + 30);
                    if chance > 0 && self.rng.next_int(bound) <= chance {
                        let new_age = 15.min(age + self.rng.next_int(5) / 4);
                        if !self.is_fire(self.block_at(q))
                            && let Some(s) = self.fire_state_at(q, new_age)
                        {
                            self.set_block(q, s);
                        }
                    }
                }
            }
        }
    }

    fn ignite_odds_at(&self, q: BlockPos) -> i32 {
        if !self.maps.blocks.info(self.block_at(q)).is_air {
            return 0;
        }
        SIDES
            .iter()
            .map(|d| self.odds(self.block_at(off(q, *d))).0)
            .max()
            .unwrap_or(0)
    }

    /// `checkBurnOut`: a burning neighbour is destroyed or catches fire; TNT primes.
    fn check_burn_out(&mut self, q: BlockPos, chance: i32, age: i32) {
        let s = self.block_at(q);
        let burn = self.odds(s).1;
        if self.rng.next_int(chance) >= burn {
            return;
        }
        let tnt = self.maps.blocks.block_of(s).name == "minecraft:tnt";
        if self.rng.next_int(age + 10) < 5 {
            let new_age = 15.min(age + self.rng.next_int(5) / 4);
            if let Some(f) = self.fire_state_at(q, new_age) {
                self.set_block(q, f);
            }
        } else if !tnt {
            self.set_block(q, BlockState::AIR);
        }
        if tnt {
            self.set_block(q, BlockState::AIR);
            let at = [q.x as f64 + 0.5, q.y as f64, q.z as f64 + 0.5];
            if self.profile.rules.tnt_explodes {
                self.spawn_tnt(at, None, None);
                self.play_sound(at, "minecraft:entity.tnt.primed", 4, 1.0, 1.0);
            }
        }
    }

    // ------------------------------------------------------------ players in fire and lava

    /// `applyEffectsFromBlocks` for fire and lava: ignite, then hurt (fire 1, soul fire 2,
    /// lava 4). Returns whether the player touches lava (no burning damage then).
    pub(super) fn fire_and_lava_contact(&mut self, i: usize) -> bool {
        let p = &self.players[i];
        if p.game_mode == 3 || p.living.dead {
            return false;
        }
        let h = p.height();
        let b = crate::physics::inflate(
            crate::physics::entity_box(p.pos, 0.6, h),
            -1.0E-5,
            -1.0E-5,
            -1.0E-5,
        );
        let (mut fire, mut lava) = (0.0f32, false);
        for x in b[0].floor() as i32..=b[3].floor() as i32 {
            for y in b[1].floor() as i32..=b[4].floor() as i32 {
                for z in b[2].floor() as i32..=b[5].floor() as i32 {
                    let s = self.block_at(BlockPos::new(x, y, z));
                    if self.is_fire(s) {
                        fire = fire.max(1.0);
                    } else if self.is_soul_fire(s) {
                        fire = fire.max(2.0);
                    } else if let Some(f) = self.maps.blocks.info(s).fluid
                        && f.lava
                        && b[1] < y as f64 + f.height as f64
                    {
                        lava = true;
                    }
                }
            }
        }
        if fire > 0.0 {
            // `BaseFireBlock.fireIgnite`.
            let invulnerable = p.game_mode == 1;
            let roll = 1 + self.rng.next_int(2);
            let l = &mut self.players[i].living;
            l.fire_ticks += if l.fire_ticks < 0 { 1 } else { roll };
            if invulnerable {
                l.fire_ticks = l.fire_ticks.min(1);
            }
            if l.fire_ticks >= 0 {
                self.ignite(i, 160);
            }
        }
        if lava {
            self.ignite(i, 300);
        }
        if fire == 0.0 && !lava && self.players[i].living.fire_ticks <= 0 {
            // Out of the flames and not burning: `setRemainingFireTicks(-getFireImmuneTicks())`.
            // A player has to stay in fire for 20 ticks before it keeps burning.
            self.players[i].living.fire_ticks = -FIRE_IMMUNE_TICKS;
        }
        let uuid = self.players[i].uuid();
        if fire > 0.0 {
            let ty = self.globals.combat.damage.index("minecraft:in_fire").unwrap_or(0);
            self.hurt(i, block_source(ty), fire);
        }
        if lava && let Some(i) = self.index(uuid) {
            let ty = self.globals.combat.damage.index("minecraft:lava").unwrap_or(0);
            if self.hurt(i, block_source(ty), 4.0)
                && let Some(i) = self.index(uuid)
            {
                let pos = self.players[i].pos;
                let pitch = 2.0 + self.rng.next_f32() * 0.4;
                self.play_sound(pos, "minecraft:entity.generic.burn", 7, 0.4, pitch);
            }
        }
        lava
    }
}

fn block_source(ty: usize) -> DamageSource {
    DamageSource {
        ty,
        causing: None,
        direct: None,
        position: None,
    }
}
