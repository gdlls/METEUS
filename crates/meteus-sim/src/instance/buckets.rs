//! Buckets (`BucketItem.use`): a look ray from the eyes, picking up a water or lava source
//! (or the water of a waterlogged block), placing water or lava (waterlogging, replacing
//! replaceable blocks with their drops), creative keeping the bucket.

use super::Instance;
use super::fluids::SIDES;
use crate::item::ItemStack;
use crate::maps::flags;
use crate::physics;
use mc_data::blocks::BlockState;
use mc_types::BlockPos;

fn off(p: BlockPos, d: [i32; 3]) -> BlockPos {
    BlockPos::new(p.x + d[0], p.y + d[1], p.z + d[2])
}

impl Instance {
    /// The block a player looks at within reach and the empty side in front of it (where a bucket
    /// would pick up and pour), or `None` for the air.
    pub fn look_target(&self, u: uuid::Uuid, fluids: bool) -> Option<(BlockPos, BlockPos)> {
        let hit = self.look_hit(self.index(u)?, fluids)?;
        Some((hit.pos, off(hit.pos, SIDES[hit.face as usize])))
    }

    fn look_hit(&self, i: usize, fluids: bool) -> Option<physics::RayHit> {
        let p = &self.players[i];
        let eye = [p.pos[0], p.pos[1] + p.eye_height(), p.pos[2]];
        let range = p.living.attrs.value(self.globals.attrs.block_interaction_range);
        let (y, x) = (p.yaw.to_radians(), p.pitch.to_radians());
        let dir = [
            (-y.sin() * x.cos()) as f64,
            (-x.sin()) as f64,
            (y.cos() * x.cos()) as f64,
        ];
        let end = [
            eye[0] + dir[0] * range,
            eye[1] + dir[1] * range,
            eye[2] + dir[2] * range,
        ];
        physics::clip_outline(&self.world, &self.maps.blocks, eye, end, fluids)
    }

    /// `BucketItem.use` on `use_item`. Returns true if the held item was a bucket.
    pub(super) fn use_bucket(&mut self, i: usize, hand: i32) -> bool {
        let g = self.globals.clone();
        let p = &self.players[i];
        let slot = if hand == 1 {
            crate::menu::OFFHAND
        } else {
            p.inventory.selected
        };
        let stack = p.inventory.items[slot].clone();
        if stack.is_empty() {
            return false;
        }
        let content = match g.items.info(stack.item).name.as_str() {
            "minecraft:bucket" => None,
            "minecraft:water_bucket" => Some(false),
            "minecraft:lava_bucket" => Some(true),
            _ => return false,
        };
        let creative = p.game_mode == 1;
        let uuid = p.uuid();
        let Some(hit) = self.look_hit(i, content.is_none()) else {
            return true;
        };
        if self.restricted(i) || !self.in_world_border(hit.pos) || !self.guard.block_action(uuid, hit.pos) {
            self.send_block(i, hit.pos);
            return true;
        }
        let state = self.block_at(hit.pos);
        let beside = off(hit.pos, SIDES[hit.face as usize]);
        match content {
            None => {
                if self.fluid_of(state).is_some_and(|f| f.source) {
                    let lava = self.fluid_of(state).is_some_and(|f| f.lava);
                    let ev = self.bucket_event(uuid, hit.pos, true, lava, hand);
                    if ev.cancelled {
                        self.send_block(i, hit.pos);
                        return true;
                    }
                }
                let Some(i) = self.index(uuid) else { return true };
                // `BucketPickup.pickupBlock`.
                let flag = self.maps.state_flags.get(state.0 as usize).copied().unwrap_or(0);
                let name = self.maps.blocks.block_of(state).name.clone();
                let filled = if flag & flags::WATERLOGGED != 0 {
                    if let Some(dry) = self.with_prop(state, "waterlogged", "false") {
                        self.set_block(hit.pos, dry);
                    }
                    Some("minecraft:water_bucket")
                } else if (name == "minecraft:water" || name == "minecraft:lava")
                    && self.fluid_of(state).is_some_and(|f| f.source)
                {
                    self.set_block(hit.pos, BlockState::AIR);
                    Some(if name == "minecraft:water" {
                        "minecraft:water_bucket"
                    } else {
                        "minecraft:lava_bucket"
                    })
                } else {
                    None
                };
                let Some(filled) = filled else {
                    self.send_block(i, hit.pos);
                    return true;
                };
                let sound = if filled == "minecraft:lava_bucket" {
                    "minecraft:item.bucket.fill_lava"
                } else {
                    "minecraft:item.bucket.fill"
                };
                let at = [
                    hit.pos.x as f64 + 0.5,
                    hit.pos.y as f64 + 0.5,
                    hit.pos.z as f64 + 0.5,
                ];
                self.play_sound(at, sound, 7, 1.0, 1.0);
                if let Some(id) = g.items.get(filled) {
                    self.fill_result(i, slot, ItemStack::new(id, 1), creative);
                }
            }
            Some(lava) => {
                let water_into_container = !lava
                    && self.maps.state_flags.get(state.0 as usize).copied().unwrap_or(0)
                        & flags::WATERLOGGABLE
                        != 0;
                let target = if water_into_container { hit.pos } else { beside };
                let ev = self.bucket_event(uuid, target, false, lava, hand);
                let Some(i) = self.index(uuid) else { return true };
                if ev.cancelled {
                    self.send_block(i, hit.pos);
                    self.send_block(i, beside);
                    self.force_held_slot(i);
                    return true;
                }
                if !self.empty_bucket(lava, target, Some(beside)) {
                    self.send_block(i, hit.pos);
                    self.send_block(i, beside);
                    return true;
                }
                if !creative && let Some(id) = g.items.get("minecraft:bucket") {
                    self.players[i].inventory.items[slot] = if ev.keep_bucket {
                        ItemStack::new(id, 1)
                    } else {
                        ItemStack::EMPTY
                    };
                }
            }
        }
        true
    }

    fn bucket_event(
        &mut self,
        player: uuid::Uuid,
        pos: BlockPos,
        fill: bool,
        lava: bool,
        hand: i32,
    ) -> crate::hooks::BucketUse {
        let mut ev = crate::hooks::BucketUse {
            player,
            pos,
            fill,
            lava,
            hand,
            keep_bucket: true,
            cancelled: false,
        };
        self.fire(&mut ev);
        ev
    }

    /// `ItemUtils.createFilledResult`.
    fn fill_result(&mut self, i: usize, slot: usize, filled: ItemStack, creative: bool) {
        let g = self.globals.clone();
        let inv = &mut self.players[i].inventory;
        if creative {
            if !inv.items.iter().any(|s| s.same_item_same_components(&filled)) {
                let mut f = filled;
                inv.add(&mut f, &g.items);
            }
            return;
        }
        if inv.items[slot].count <= 1 {
            inv.items[slot] = filled;
            return;
        }
        inv.items[slot].shrink(1);
        let mut f = filled;
        if !inv.add(&mut f, &g.items) {
            let pos = self.players[i].pos;
            self.spawn_item(pos, [0.0; 3], f, 40);
        }
    }

    /// `BucketItem.emptyContents`: true if the fluid was placed.
    fn empty_bucket(&mut self, lava: bool, pos: BlockPos, fallback: Option<BlockPos>) -> bool {
        let state = self.block_at(pos);
        let info = self.maps.blocks.info(state);
        let flag = self.maps.state_flags.get(state.0 as usize).copied().unwrap_or(0);
        // `canBeReplaced(fluid)`: replaceable or not solid, excluding NO_FLUID blocks (portals, signs, doors, ladders).
        let no_fluid = flag & flags::NO_FLUID != 0;
        let replaceable = !no_fluid && (info.replaceable || !info.blocks_motion);
        let container_ok =
            !lava && flag & (flags::WATERLOGGABLE | flags::WATERLOGGED) == flags::WATERLOGGABLE;
        if !(info.is_air || replaceable || container_ok) {
            return match fallback {
                Some(f) if f != pos => self.empty_bucket(lava, f, None),
                _ => false,
            };
        }
        let at = [pos.x as f64 + 0.5, pos.y as f64 + 0.5, pos.z as f64 + 0.5];
        let sound = if lava {
            "minecraft:item.bucket.empty_lava"
        } else {
            "minecraft:item.bucket.empty"
        };
        if flag & flags::WATERLOGGABLE != 0 && !lava {
            if container_ok && let Some(wet) = self.with_prop(state, "waterlogged", "true") {
                self.set_block(pos, wet);
                self.play_sound(at, sound, 4, 1.0, 1.0);
                return true;
            }
            return false;
        }
        if replaceable && !info.is_air && info.fluid.is_none() {
            // `destroyBlock(pos, true)`: the replaced plant drops.
            for s in self.block_drops(pos, state, None, false, None) {
                self.pop_resource(pos, s);
            }
        }
        let name = if lava { "minecraft:lava" } else { "minecraft:water" };
        let Some(block) = self.maps.blocks.state(name, &[("level".into(), "0".into())]) else {
            return false;
        };
        let already_source = self.fluid_of(state).is_some_and(|f| f.source);
        if !self.set_block(pos, block) && !already_source {
            return false;
        }
        self.play_sound(at, sound, 4, 1.0, 1.0);
        true
    }
}
