//! Neighbour shape updates (`BlockBehaviour.updateShape`): stairs re-shape, fences, panes
//! and walls connect, gates sit lower in walls, chests pair and unpair, the two halves of
//! doors, beds and tall plants stay together, grass turns snowy, leaves track their log
//! distance, and blocks that lose their support break with their drops. Also opening doors,
//! trapdoors and fence gates by hand.

use super::Instance;
use super::placement::{Dir, St, off};
use mc_data::blocks::BlockState;
use mc_proto::packets::play::LevelEvent;
use mc_types::BlockPos;

impl Instance {
    /// The six neighbours of a changed block react (`updateNeighbourShapes`).
    pub(super) fn shape_neighbours(&mut self, p: BlockPos) {
        for d in Dir::ALL {
            let n = off(p, d);
            let s = self.block_at(n);
            if self.maps.blocks.info(s).is_air {
                continue;
            }
            // From the neighbour's view the change is on its `d.opposite()` side.
            let next = if self.is_spike(s) {
                self.update_spike(n, s, d.opposite())
            } else {
                self.update_shape(n, s, d.opposite(), p)
            };
            let Some(next) = next else {
                continue;
            };
            if next == s {
                continue;
            }
            if self.maps.blocks.info(next).is_air {
                self.destroy_naturally(n, s);
            } else {
                self.set_block(n, next);
            }
        }
    }

    /// `Level.destroyBlock(pos, true)`: break particles and sound, drops, air.
    pub(super) fn destroy_naturally(&mut self, p: BlockPos, s: BlockState) {
        for o in &self.players {
            let d2: f64 = (0..3)
                .map(|k| (o.pos[k] - [p.x, p.y, p.z][k] as f64).powi(2))
                .sum();
            if d2 < 64.0 * 64.0 {
                let id = self.proto_state(s, o.carry.version);
                o.send(&LevelEvent {
                    event: 2001,
                    pos: p,
                    data: id,
                    global: false,
                });
            }
        }
        for item in self.block_drops(p, s, None, false, None) {
            self.pop_resource(p, item);
        }
        // `destroyBlock` leaves the block's fluid: a waterlogged ladder leaves its water.
        self.set_block(p, self.legacy_block(self.fluid_of(s)));
    }

    /// The new state of `s` at `pos` after its neighbour on side `d` (at `from`) changed;
    /// `None` = no rule for this block, air = it breaks.
    fn update_shape(&self, pos: BlockPos, s: BlockState, d: Dir, from: BlockPos) -> Option<BlockState> {
        let mut st = self.st(s);
        let neighbour = self.block_at(from);
        let n = self.st(neighbour);
        let class = |c: &str| self.is_class(s, c);
        // Two-block blocks: the other half must still be there.
        if class("DoorBlock") {
            let lower = st.get("half") == Some("lower");
            if (lower && d == Dir::Up) || (!lower && d == Dir::Down) {
                if n.name == st.name && n.get("half") != st.get("half") {
                    let mut copy = n.clone();
                    copy.set("half", if lower { "lower" } else { "upper" });
                    return self.resolve(&copy);
                }
                return Some(BlockState::AIR);
            }
            if lower && d == Dir::Down && !self.can_survive_st(&st, pos) {
                return Some(BlockState::AIR);
            }
            return None;
        }
        if class("BedBlock") {
            let facing = st.get("facing").and_then(Dir::parse)?;
            let foot = st.get("part") == Some("foot");
            let toward = if foot { facing } else { facing.opposite() };
            if d == toward {
                let ok = n.name == st.name && n.get("part") != st.get("part");
                return Some(if ok { s } else { BlockState::AIR });
            }
            return None;
        }
        if class("DoublePlantBlock") {
            let lower = st.get("half") == Some("lower");
            if (lower && d == Dir::Up) || (!lower && d == Dir::Down) {
                let ok = n.name == st.name && n.get("half") != st.get("half");
                return Some(if ok { s } else { BlockState::AIR });
            }
            if lower && d == Dir::Down && !self.can_survive_st(&st, pos) {
                return Some(BlockState::AIR);
            }
            return None;
        }
        if class("WallHangingSignBlock") {
            let facing = st.get("facing").and_then(Dir::parse)?;
            if d.axis() == facing.cw().axis() && !self.can_survive_st(&st, pos) {
                return Some(BlockState::AIR);
            }
            return None;
        }
        if class("CeilingHangingSignBlock") {
            return (d == Dir::Up && !self.can_survive_st(&st, pos)).then_some(BlockState::AIR);
        }
        if class("CocoaBlock") {
            let facing = st.get("facing").and_then(Dir::parse);
            return (facing == Some(d) && !self.can_survive_st(&st, pos)).then_some(BlockState::AIR);
        }
        if class("MultifaceBlock") {
            if !Dir::ALL.iter().any(|dir| st.get(dir.name()) == Some("true")) {
                return Some(BlockState::AIR);
            }
            if st.get(d.name()) == Some("true") && !self.sturdy(neighbour, d.opposite()) {
                st.set(d.name(), false);
                if !Dir::ALL.iter().any(|dir| st.get(dir.name()) == Some("true")) {
                    return Some(BlockState::AIR);
                }
                return self.resolve(&st);
            }
            return None;
        }
        if !self.can_survive_st(&st, pos) {
            return Some(BlockState::AIR);
        }
        if class("ScaffoldingBlock") {
            let distance = self.scaffolding_distance(pos);
            let below = self.st(self.block_at(off(pos, Dir::Down)));
            st.set("distance", distance)
                .set("bottom", distance > 0 && below.name != "minecraft:scaffolding");
            return self.resolve(&st);
        }
        if class("BaseRailBlock") {
            return Some(self.rail_state(pos, s));
        }
        if class("RedStoneWireBlock") {
            return Some(self.redstone_wire_state(pos, s));
        }
        if class("StairBlock") && d.horizontal() {
            let shape = self.stairs_shape(&st, pos);
            st.set("shape", shape);
            return self.resolve(&st);
        }
        if (class("FenceBlock") || class("IronBarsBlock")) && d.horizontal() {
            self.cross_connections(&mut st, pos);
            return self.resolve(&st);
        }
        if class("WallBlock") && d != Dir::Down {
            self.wall_connections(&mut st, pos);
            return self.resolve(&st);
        }
        if class("FenceGateBlock") {
            let facing = st.get("facing").and_then(Dir::parse)?;
            if d.horizontal() && d.axis() != facing.axis() {
                st.set("in_wall", self.gate_in_wall(pos, facing));
                return self.resolve(&st);
            }
            return None;
        }
        if class("ChestBlock") && d.horizontal() {
            return self.chest_update(&mut st, &n, d, neighbour);
        }
        if class("SnowyDirtBlock") && d == Dir::Up {
            let snowy = self.in_tag(neighbour, "minecraft:snow");
            st.set("snowy", snowy);
            return self.resolve(&st);
        }
        if class("LeavesBlock") {
            let dist = self.leaf_distance(pos);
            if st.get("distance") != Some(&dist.to_string()) {
                st.set("distance", dist);
                return self.resolve(&st);
            }
            return None;
        }
        None
    }

    fn rail_near(&self, pos: BlockPos, direction: Dir) -> bool {
        let beside = off(pos, direction);
        [beside, off(beside, Dir::Up), off(beside, Dir::Down)]
            .into_iter()
            .any(|p| self.is_class(self.block_at(p), "BaseRailBlock"))
    }

    /// `RailState.place`: choose curves for ordinary rails, straight lines for powered
    /// families, then prefer an ascending connection when the neighbour is one block up.
    fn rail_state(&self, pos: BlockPos, state: BlockState) -> BlockState {
        let mut st = self.st(state);
        let n = self.rail_near(pos, Dir::North);
        let s = self.rail_near(pos, Dir::South);
        let w = self.rail_near(pos, Dir::West);
        let e = self.rail_near(pos, Dir::East);
        let current = st.get("shape").unwrap_or("north_south");
        let curves = self.is_class(state, "RailBlock")
            && !self.is_class(state, "PoweredRailBlock")
            && !self.is_class(state, "DetectorRailBlock");
        let has_ns = n || s;
        let has_ew = e || w;
        let mut shape = if has_ns && !has_ew {
            "north_south"
        } else if has_ew && !has_ns {
            "east_west"
        } else if !has_ns && !has_ew {
            if current.contains("east") || current.contains("west") {
                "east_west"
            } else {
                "north_south"
            }
        } else if curves && s && e {
            "south_east"
        } else if curves && s && w {
            "south_west"
        } else if curves && n && e {
            "north_east"
        } else if curves && n && w {
            "north_west"
        } else if current.contains("east") || current.contains("west") {
            "east_west"
        } else {
            "north_south"
        };
        if shape == "north_south" {
            if self.is_class(self.block_at(off(off(pos, Dir::North), Dir::Up)), "BaseRailBlock") {
                shape = "ascending_north";
            } else if self.is_class(self.block_at(off(off(pos, Dir::South), Dir::Up)), "BaseRailBlock") {
                shape = "ascending_south";
            }
        } else if shape == "east_west" {
            if self.is_class(self.block_at(off(off(pos, Dir::East), Dir::Up)), "BaseRailBlock") {
                shape = "ascending_east";
            } else if self.is_class(self.block_at(off(off(pos, Dir::West), Dir::Up)), "BaseRailBlock") {
                shape = "ascending_west";
            }
        }
        st.set("shape", shape);
        self.resolve(&st).unwrap_or(state)
    }

    fn wire_connection(&self, pos: BlockPos, direction: Dir) -> &'static str {
        let beside = off(pos, direction);
        if self.is_class(self.block_at(beside), "RedStoneWireBlock") {
            return "side";
        }
        let above = off(beside, Dir::Up);
        if self.maps.blocks.info(self.block_at(beside)).redstone_conductor
            && !self
                .maps
                .blocks
                .info(self.block_at(off(pos, Dir::Up)))
                .redstone_conductor
            && self.is_class(self.block_at(above), "RedStoneWireBlock")
        {
            return "up";
        }
        let below = off(beside, Dir::Down);
        if !self.maps.blocks.info(self.block_at(beside)).redstone_conductor
            && self.is_class(self.block_at(below), "RedStoneWireBlock")
        {
            return "side";
        }
        "none"
    }

    /// `RedStoneWireBlock.getConnectionState`; power propagation is a separate rule, but
    /// the four visual connections must update immediately for clients and collision rays.
    fn redstone_wire_state(&self, pos: BlockPos, state: BlockState) -> BlockState {
        let mut st = self.st(state);
        let mut sides = [
            self.wire_connection(pos, Dir::North),
            self.wire_connection(pos, Dir::East),
            self.wire_connection(pos, Dir::South),
            self.wire_connection(pos, Dir::West),
        ];
        let has_ns = sides[0] != "none" || sides[2] != "none";
        let has_ew = sides[1] != "none" || sides[3] != "none";
        if has_ns && !has_ew {
            sides[0] = if sides[0] == "none" { "side" } else { sides[0] };
            sides[2] = if sides[2] == "none" { "side" } else { sides[2] };
        } else if has_ew && !has_ns {
            sides[1] = if sides[1] == "none" { "side" } else { sides[1] };
            sides[3] = if sides[3] == "none" { "side" } else { sides[3] };
        }
        for (direction, side) in ["north", "east", "south", "west"].into_iter().zip(sides) {
            st.set(direction, side);
        }
        self.resolve(&st).unwrap_or(state)
    }

    /// Refreshes a newly placed rail or wire; neighbour refresh is handled by the normal
    /// block-change queue.
    pub(super) fn refresh_connected_shape(&mut self, pos: BlockPos) {
        let state = self.block_at(pos);
        let next = if self.is_class(state, "BaseRailBlock") {
            self.rail_state(pos, state)
        } else if self.is_class(state, "RedStoneWireBlock") {
            self.redstone_wire_state(pos, state)
        } else {
            state
        };
        if next != state {
            self.set_block(pos, next);
        }
    }

    /// `ChestBlock.updateShape`.
    fn chest_update(&self, st: &mut St, n: &St, d: Dir, neighbour: BlockState) -> Option<BlockState> {
        let facing = st.get("facing").and_then(Dir::parse)?;
        let connected = |ty: Option<&str>, f: Dir| match ty {
            Some("left") => Some(f.cw()),
            Some("right") => Some(f.ccw()),
            _ => None,
        };
        let _ = neighbour;
        if n.name == st.name {
            let nt = n.get("type");
            let nf = n.get("facing").and_then(Dir::parse)?;
            if st.get("type") == Some("single")
                && nt != Some("single")
                && st.get("facing") == n.get("facing")
                && connected(nt, nf) == Some(d.opposite())
            {
                st.set("type", if nt == Some("left") { "right" } else { "left" });
                return self.resolve(st);
            }
        } else if connected(st.get("type"), facing) == Some(d) {
            st.set("type", "single");
            return self.resolve(st);
        }
        None
    }

    /// `playerWillDestroy` in creative: the other half of a door or tall plant (broken from
    /// the top) or of a bed (broken at the foot) goes without drops.
    pub(super) fn creative_partner(&mut self, pos: BlockPos, s: BlockState) {
        let st = self.st(s);
        let partner = if (self.is_class(s, "DoorBlock") || self.is_class(s, "DoublePlantBlock"))
            && st.get("half") == Some("upper")
        {
            Some(off(pos, Dir::Down))
        } else if self.is_class(s, "BedBlock") && st.get("part") == Some("foot") {
            st.get("facing").and_then(Dir::parse).map(|f| off(pos, f))
        } else {
            None
        };
        let Some(q) = partner else { return };
        let other = self.block_at(q);
        if self.st(other).name != st.name {
            return;
        }
        let water = self.fluid_of(other).is_some_and(|f| !f.lava && f.source);
        let next = if water {
            self.maps
                .blocks
                .state("minecraft:water", &[("level".into(), "0".into())])
                .unwrap_or(BlockState::AIR)
        } else {
            BlockState::AIR
        };
        for o in &self.players {
            let id = self.proto_state(other, o.carry.version);
            o.send(&LevelEvent {
                event: 2001,
                pos: q,
                data: id,
                global: false,
            });
        }
        self.set_block(q, next);
    }

    // ------------------------------------------------------------ using blocks by hand

    /// `useWithoutItem` of doors, trapdoors and fence gates. Returns true if used.
    pub(super) fn use_openable(&mut self, i: usize, hand: i32, pos: BlockPos) -> bool {
        let p = &self.players[i];
        let has_items =
            !p.inventory.selected_item().is_empty() || !p.inventory.items[crate::menu::OFFHAND].is_empty();
        if hand != 0 || (p.sneaking && has_items) || p.game_mode == 3 {
            return false;
        }
        let (yaw, who) = (p.yaw, p.uuid());
        let s = self.block_at(pos);
        let mut st = self.st(s);
        let name = st.name.clone();
        let wood = |n: &str| {
            if n.contains("copper") {
                "copper"
            } else if n.contains("bamboo") {
                "bamboo_wood"
            } else if n.contains("cherry") {
                "cherry_wood"
            } else if n.contains("crimson") || n.contains("warped") {
                "nether_wood"
            } else {
                ""
            }
        };
        let (kind, sound_base) = if self.is_class(s, "DoorBlock") {
            if name == "minecraft:iron_door" {
                return false;
            }
            let w = wood(&name);
            (
                "door",
                if w.is_empty() {
                    "wooden_door".to_owned()
                } else {
                    format!("{w}_door")
                },
            )
        } else if self.is_class(s, "TrapDoorBlock") {
            if name == "minecraft:iron_trapdoor" {
                return false;
            }
            let w = wood(&name);
            (
                "trapdoor",
                if w.is_empty() {
                    "wooden_trapdoor".to_owned()
                } else {
                    format!("{w}_trapdoor")
                },
            )
        } else if self.is_class(s, "FenceGateBlock") {
            let w = wood(&name);
            (
                "gate",
                if w.is_empty() || w == "copper" {
                    "fence_gate".to_owned()
                } else {
                    format!("{w}_fence_gate")
                },
            )
        } else {
            return false;
        };
        let open = st.get("open") != Some("true");
        if kind == "gate" && open {
            // Opening from behind turns the gate toward the player.
            let pd = Dir::from_yaw(yaw);
            if st.get("facing") == Some(pd.opposite().name()) {
                st.set("facing", pd.name());
            }
        }
        st.set("open", open);
        let Some(next) = self.resolve(&st) else {
            return false;
        };
        self.set_block(pos, next);
        let sound = format!(
            "minecraft:block.{sound_base}.{}",
            if open { "open" } else { "close" }
        );
        let pitch = self.rng.next_f32() * 0.1 + 0.9;
        let c = [pos.x as f64 + 0.5, pos.y as f64 + 0.5, pos.z as f64 + 0.5];
        self.play_sound_except(who, c, &sound, 4, 1.0, pitch);
        true
    }

    /// `Level.playSound(player, ...)`: everyone near but the player (whose client plays it).
    pub(super) fn play_sound_except(
        &self,
        except: uuid::Uuid,
        pos: [f64; 3],
        name: &str,
        category: i32,
        volume: f32,
        pitch: f32,
    ) {
        use mc_proto::packets::play::Sound;
        let range = 16.0 * volume.max(1.0) as f64;
        let seed = self.ticks as i64 ^ (pos[2] as i64) << 20;
        for o in &self.players {
            if o.uuid() == except {
                continue;
            }
            let d2: f64 = (0..3).map(|k| (o.pos[k] - pos[k]).powi(2)).sum();
            if d2 > range * range {
                continue;
            }
            if let Some(&id) = self.globals.ids[&o.carry.version].sounds.get(name) {
                o.send(&Sound {
                    id,
                    category,
                    pos,
                    volume,
                    pitch,
                    seed,
                });
            }
        }
    }
}
