//! Pointed dripstone and its younger siblings, icicles (26.4) and sulfur spikes (26.2):
//! placing them from the floor or the ceiling, the thickness of a column, and hanging ones
//! that fall and hurt whoever stands below (`PointedDripstoneBlock`).

use super::Instance;
use super::placement::{Dir, PlaceCx, St, off};
use super::projectiles::Kind;
use super::ticks::Scheduled;
use crate::physics;
use mc_data::blocks::BlockState;
use mc_types::BlockPos;
use vanilla_combat::DamageSource;

/// `PointedDripstoneBlock.MAX_GROWTH_LENGTH`-like bound for looking along a column.
const LONGEST: i32 = 32;

fn tip_dir(st: &St) -> Option<Dir> {
    st.get("vertical_direction").and_then(Dir::parse)
}

impl Instance {
    pub(super) fn is_spike(&self, s: BlockState) -> bool {
        self.is_class(s, "PointedDripstoneBlock")
    }

    fn spike_at(&self, pos: BlockPos, name: &str, tip: Dir) -> Option<St> {
        let st = self.st(self.block_at(pos));
        (st.name == name && tip_dir(&st) == Some(tip)).then_some(st)
    }

    /// `isValidPointedDripstonePlacement`: on a sturdy face or on the same spike.
    pub(super) fn spike_survives(&self, st: &St, pos: BlockPos) -> bool {
        let Some(tip) = tip_dir(st) else { return true };
        let behind = off(pos, tip.opposite());
        self.sturdy(self.block_at(behind), tip) || self.spike_at(behind, &st.name, tip).is_some()
    }

    /// `calculateDripstoneThickness`.
    pub(super) fn spike_thickness(&self, pos: BlockPos, name: &str, tip: Dir, merge: bool) -> &'static str {
        let ahead = off(pos, tip);
        let next = self.st(self.block_at(ahead));
        if next.name != name {
            return "tip";
        }
        let next_dir = tip_dir(&next);
        let thickness = next.get("thickness");
        if next_dir == Some(tip.opposite()) {
            return if merge || thickness == Some("tip_merge") {
                "tip_merge"
            } else {
                "tip"
            };
        }
        if matches!(thickness, Some("tip" | "tip_merge")) {
            return "frustum";
        }
        if self.spike_at(off(pos, tip.opposite()), name, tip).is_some() {
            "middle"
        } else {
            "base"
        }
    }

    /// `PointedDripstoneBlock.getStateForPlacement`.
    pub(super) fn place_spike(&self, cx: &PlaceCx, st: &mut St) -> bool {
        let pos = cx.pos();
        let looking = if cx.pitch < 0.0 { Dir::Up } else { Dir::Down };
        let wanted = looking.opposite();
        for tip in [wanted, wanted.opposite()] {
            st.set("vertical_direction", tip.name());
            if self.spike_survives(st, pos) {
                let thickness = self.spike_thickness(pos, &st.name, tip, !cx.sneaking);
                st.set("thickness", thickness);
                if st.has("attached") {
                    st.set(
                        "attached",
                        self.spike_at(off(pos, tip.opposite()), &st.name, tip).is_none(),
                    );
                }
                return true;
            }
        }
        false
    }

    /// `updateShape`: the column's thickness changes; what lost its hold breaks (standing) or
    /// falls two ticks later (hanging).
    pub(super) fn update_spike(&mut self, pos: BlockPos, s: BlockState, side: Dir) -> Option<BlockState> {
        if side.horizontal() {
            return None;
        }
        let mut st = self.st(s);
        let tip = tip_dir(&st)?;
        if side == tip.opposite() && !self.spike_survives(&st, pos) {
            if tip == Dir::Down && self.profile.scheduled_ticks {
                self.schedule(pos, Scheduled::DropSpike, 2);
                return None;
            }
            return Some(BlockState::AIR);
        }
        let merge = st.get("thickness") == Some("tip_merge");
        let thickness = self.spike_thickness(pos, &st.name, tip, merge);
        st.set("thickness", thickness);
        self.resolve(&st)
    }

    /// `spawnFallingStalactite`: the whole column below comes down.
    pub(super) fn drop_spike(&mut self, pos: BlockPos) {
        let st = self.st(self.block_at(pos));
        if !self.is_spike(self.block_at(pos))
            || tip_dir(&st) != Some(Dir::Down)
            || self.spike_survives(&st, pos)
        {
            return;
        }
        let mut column = vec![];
        let mut at = pos;
        while column.len() < LONGEST as usize && self.spike_at(at, &st.name, Dir::Down).is_some() {
            column.push((at, self.block_at(at)));
            at = off(at, Dir::Down);
        }
        for &(p, s) in &column {
            let center = [f64::from(p.x) + 0.5, f64::from(p.y), f64::from(p.z) + 0.5];
            self.spawn_spike(center, s, column.len() as i32);
        }
        // From the tip up, so that no segment sees another one unsupported.
        for &(p, _) in column.iter().rev() {
            self.set_block(p, BlockState::AIR);
        }
    }

    fn spawn_spike(&mut self, pos: [f64; 3], state: BlockState, length: i32) {
        self.spawn_loose_projectile(
            Kind::Spike {
                state,
                from_y: pos[1],
                length,
            },
            pos,
        );
    }

    /// `FallingBlockEntity.causeFallDamage` with `setHurtsEntities(length, 40)`, then the
    /// spike breaks.
    pub(super) fn spike_land(&mut self, k: usize) {
        let Kind::Spike {
            state,
            from_y,
            length,
        } = self.projectiles[k].kind
        else {
            return;
        };
        self.projectiles[k].removed = true;
        let pos = self.projectiles[k].pos;
        let name = self.maps.blocks.block_of(state).name.clone();
        let short = name.trim_start_matches("minecraft:");
        let sound = format!("minecraft:block.{short}.land");
        self.play_sound(pos, &sound, 4, 1.0, 1.0);
        self.spike_shards(pos, state);
        let distance = (from_y - pos[1] - 1.0).ceil();
        if distance <= 0.0 {
            return;
        }
        let damage = ((distance * f64::from(length)).floor() as f32).min(40.0);
        let area = physics::entity_box(pos, 0.98, 0.98);
        let ty = self
            .globals
            .combat
            .damage
            .index("minecraft:falling_stalactite")
            .unwrap_or(0);
        let below: Vec<_> = self
            .players
            .iter()
            .filter(|p| p.game_mode != 3 && !p.living.dead)
            .filter(|p| physics::intersects(&area, &physics::entity_box(p.pos, 0.6, p.height())))
            .map(|p| p.uuid())
            .collect();
        for u in below {
            if let Some(i) = self.index(u) {
                let src = DamageSource {
                    ty,
                    causing: None,
                    direct: None,
                    position: None,
                };
                self.hurt(i, src, damage);
            }
        }
    }

    /// Break particles where a spike hit the ground (no block stands there).
    fn spike_shards(&self, pos: [f64; 3], state: BlockState) {
        let at = BlockPos::new(
            pos[0].floor() as i32,
            pos[1].floor() as i32,
            pos[2].floor() as i32,
        );
        for o in &self.players {
            let d2: f64 = (0..3).map(|a| (o.pos[a] - pos[a]).powi(2)).sum();
            if d2 < 64.0 * 64.0 {
                o.send(&mc_proto::packets::play::LevelEvent {
                    event: 2001,
                    pos: at,
                    data: self.proto_state(state, o.carry.version),
                    global: false,
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::containers::test_support::{attach, instance};
    use super::*;
    use meteus_runtime::Runnable;

    fn block(inst: &Instance, name: &str) -> BlockState {
        inst.maps.blocks.state(&format!("minecraft:{name}"), &[]).unwrap()
    }

    fn cx(inst: &Instance, name: &str, hit: BlockPos, face: Dir, pitch: f32) -> PlaceCx {
        PlaceCx {
            hit,
            face,
            click: [f64::from(hit.x) + 0.5, f64::from(hit.y), f64::from(hit.z) + 0.5],
            item: crate::item::ItemStack::new(inst.globals.items.get(name).unwrap(), 1),
            yaw: 0.0,
            pitch,
            sneaking: false,
            creative: false,
            replace_clicked: false,
        }
    }

    fn put(inst: &mut Instance, name: &str, hit: BlockPos, face: Dir, pitch: f32) -> Option<St> {
        let cx = cx(inst, name, hit, face, pitch);
        let st = inst.placement_state(&cx, &format!("minecraft:{name}"))?;
        let s = inst.resolve(&st)?;
        inst.set_block(cx.pos(), s);
        Some(st)
    }

    #[test]
    fn icicles_hang_grow_fall_and_hurt_whoever_stands_below() {
        for name in ["icicle", "sulfur_spike", "pointed_dripstone"] {
            let mut inst = instance();
            std::sync::Arc::make_mut(&mut inst.profile).scheduled_ticks = true;
            let stone = block(&inst, "stone");
            let ceiling = BlockPos::new(0, 80, 0);
            inst.set_block(ceiling, stone);
            inst.set_block(BlockPos::new(0, 69, 0), stone);
            let st = put(&mut inst, name, ceiling, Dir::Down, -90.0).unwrap();
            assert_eq!(tip_dir(&st), Some(Dir::Down));
            assert_eq!(st.get("thickness"), Some("tip"));
            put(&mut inst, name, BlockPos::new(0, 79, 0), Dir::Down, -90.0).unwrap();
            let upper = inst.st(inst.block_at(BlockPos::new(0, 79, 0)));
            assert_eq!(
                upper.get("thickness"),
                Some("frustum"),
                "{name}: the column thickens"
            );
            // Nothing holds one in the open air.
            assert!(put(&mut inst, name, BlockPos::new(5, 75, 5), Dir::North, 0.0).is_none());
            let (_u, _rx) = attach(&mut inst, "Below", [0.5, 70.0, 0.5], 0);
            inst.players[0].may_fly = true;
            inst.set_block(ceiling, BlockState::AIR);
            for _ in 0..60 {
                inst.tick();
            }
            assert_eq!(inst.block_at(BlockPos::new(0, 79, 0)), BlockState::AIR);
            assert_eq!(inst.block_at(BlockPos::new(0, 78, 0)), BlockState::AIR);
            assert!(inst.projectiles.is_empty(), "{name}: landed and broke");
            let hp = inst.players[0].living.health;
            assert!(hp <= 4.0, "{name}: 8 blocks deep, 2 long: {hp}");
        }
    }

    #[test]
    fn standing_spikes_break_without_a_floor() {
        let mut inst = instance();
        let stone = block(&inst, "stone");
        let floor = BlockPos::new(2, 70, 2);
        inst.set_block(floor, stone);
        let st = put(&mut inst, "sulfur_spike", floor, Dir::Up, 60.0).unwrap();
        assert_eq!(tip_dir(&st), Some(Dir::Up));
        inst.set_block(floor, BlockState::AIR);
        assert_eq!(inst.block_at(BlockPos::new(2, 71, 2)), BlockState::AIR);
    }
}
