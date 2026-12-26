//! Block placement (`BlockItem.place`, `BlockPlaceContext`, `getStateForPlacement`,
//! `canSurvive`): the state a block takes from the click (face, click height, the player's
//! facing, neighbours), stacking items (slabs, snow, candles, pickles, eggs), standing or
//! wall variants (torches, signs, banners, heads, coral fans), two-block blocks (doors, beds,
//! tall plants), and which blocks need support.

use super::Instance;
use crate::item::{Comp, CompKind, ItemStack};
use mc_data::blocks::BlockState;
use mc_types::BlockPos;

/// `Direction` by 3D data value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Dir {
    Down = 0,
    Up = 1,
    North = 2,
    South = 3,
    West = 4,
    East = 5,
}

impl Dir {
    pub(super) const ALL: [Dir; 6] = [Dir::Down, Dir::Up, Dir::North, Dir::South, Dir::West, Dir::East];
    /// `Direction.Plane.HORIZONTAL` order.
    pub(super) const HORIZONTAL: [Dir; 4] = [Dir::North, Dir::East, Dir::South, Dir::West];

    pub(super) fn from_index(i: usize) -> Dir {
        Dir::ALL[i.min(5)]
    }
    pub(super) fn v(self) -> [i32; 3] {
        match self {
            Dir::Down => [0, -1, 0],
            Dir::Up => [0, 1, 0],
            Dir::North => [0, 0, -1],
            Dir::South => [0, 0, 1],
            Dir::West => [-1, 0, 0],
            Dir::East => [1, 0, 0],
        }
    }
    pub(super) fn name(self) -> &'static str {
        match self {
            Dir::Down => "down",
            Dir::Up => "up",
            Dir::North => "north",
            Dir::South => "south",
            Dir::West => "west",
            Dir::East => "east",
        }
    }
    pub(super) fn parse(s: &str) -> Option<Dir> {
        Dir::ALL.into_iter().find(|d| d.name() == s)
    }
    pub(super) fn opposite(self) -> Dir {
        match self {
            Dir::Down => Dir::Up,
            Dir::Up => Dir::Down,
            Dir::North => Dir::South,
            Dir::South => Dir::North,
            Dir::West => Dir::East,
            Dir::East => Dir::West,
        }
    }
    /// Clockwise around Y (north -> east -> south -> west).
    pub(super) fn cw(self) -> Dir {
        match self {
            Dir::North => Dir::East,
            Dir::East => Dir::South,
            Dir::South => Dir::West,
            Dir::West => Dir::North,
            d => d,
        }
    }
    pub(super) fn ccw(self) -> Dir {
        self.cw().cw().cw()
    }
    pub(super) fn axis(self) -> &'static str {
        match self {
            Dir::West | Dir::East => "x",
            Dir::Down | Dir::Up => "y",
            _ => "z",
        }
    }
    pub(super) fn horizontal(self) -> bool {
        !matches!(self, Dir::Down | Dir::Up)
    }
    /// `Direction.fromYRot`.
    pub(super) fn from_yaw(yaw: f32) -> Dir {
        match ((yaw as f64 / 90.0 + 0.5).floor() as i32) & 3 {
            0 => Dir::South,
            1 => Dir::West,
            2 => Dir::North,
            _ => Dir::East,
        }
    }
    pub(super) fn bit(self) -> u8 {
        1 << self as u8
    }
}

/// The property that counts the quarters of a `SegmentableBlock`.
fn segment_property(st: &St) -> &'static str {
    if st.has("flower_amount") {
        "flower_amount"
    } else {
        "segment_amount"
    }
}

pub(crate) fn off(p: BlockPos, d: Dir) -> BlockPos {
    let v = d.v();
    BlockPos::new(p.x + v[0], p.y + v[1], p.z + v[2])
}

/// `Direction.orderedByNearest`.
fn ordered_by_nearest(yaw: f32, pitch: f32) -> [Dir; 6] {
    let f = pitch.to_radians();
    let f1 = -yaw.to_radians();
    let (sin, cos, sin1, cos1) = (f.sin(), f.cos(), f1.sin(), f1.cos());
    let (flag, flag1, flag2) = (sin1 > 0.0, sin < 0.0, cos1 > 0.0);
    let f2 = if flag { sin1 } else { -sin1 };
    let f3 = if flag1 { -sin } else { sin };
    let f4 = if flag2 { cos1 } else { -cos1 };
    let (f5, f6) = (f2 * cos, f4 * cos);
    let d = if flag { Dir::East } else { Dir::West };
    let d1 = if flag1 { Dir::Up } else { Dir::Down };
    let d2 = if flag2 { Dir::South } else { Dir::North };
    let mk = |a: Dir, b: Dir, c: Dir| [a, b, c, c.opposite(), b.opposite(), a.opposite()];
    if f2 > f4 {
        if f3 > f5 {
            mk(d1, d, d2)
        } else if f6 > f3 {
            mk(d, d2, d1)
        } else {
            mk(d, d1, d2)
        }
    } else if f3 > f6 {
        mk(d1, d2, d)
    } else if f5 > f3 {
        mk(d2, d, d1)
    } else {
        mk(d2, d1, d)
    }
}

/// A block state being built: name and properties.
#[derive(Clone, Debug)]
pub(crate) struct St {
    pub(crate) name: String,
    pub(crate) props: Vec<(String, String)>,
}

impl St {
    pub(super) fn get(&self, k: &str) -> Option<&str> {
        self.props.iter().find(|(pk, _)| pk == k).map(|(_, v)| v.as_str())
    }
    /// Sets a property the block has (others are ignored).
    pub(super) fn set(&mut self, k: &str, v: impl ToString) -> &mut Self {
        if let Some(slot) = self.props.iter_mut().find(|(pk, _)| pk == k) {
            slot.1 = v.to_string();
        }
        self
    }
    pub(super) fn has(&self, k: &str) -> bool {
        self.props.iter().any(|(pk, _)| pk == k)
    }
}

/// `BlockPlaceContext`.
#[derive(Clone)]
pub(super) struct PlaceCx {
    /// The block the ray hit and its face.
    pub hit: BlockPos,
    pub face: Dir,
    /// Absolute click location.
    pub click: [f64; 3],
    pub item: ItemStack,
    pub yaw: f32,
    pub pitch: f32,
    pub sneaking: bool,
    pub creative: bool,
    /// `replaceClicked`.
    pub replace_clicked: bool,
}

impl PlaceCx {
    pub(super) fn pos(&self) -> BlockPos {
        if self.replace_clicked {
            self.hit
        } else {
            off(self.hit, self.face)
        }
    }
    fn horizontal(&self) -> Dir {
        Dir::from_yaw(self.yaw)
    }
    fn nearest(&self) -> [Dir; 6] {
        let mut d = ordered_by_nearest(self.yaw, self.pitch);
        if !self.replace_clicked {
            let want = self.face.opposite();
            if let Some(i) = d.iter().position(|x| *x == want)
                && i > 0
            {
                d[..=i].rotate_right(1);
            }
        }
        d
    }
    fn click_y(&self) -> f64 {
        self.click[1] - self.pos().y as f64
    }
}

impl Instance {
    pub(super) fn st(&self, s: BlockState) -> St {
        St {
            name: self.maps.blocks.block_of(s).name.clone(),
            props: self.state_props(s),
        }
    }

    pub(super) fn st_default(&self, name: &str) -> Option<St> {
        let s = self.maps.blocks.state(name, &[])?;
        Some(self.st(s))
    }

    pub(super) fn resolve(&self, st: &St) -> Option<BlockState> {
        self.maps.blocks.state(&st.name, &st.props)
    }

    pub(super) fn is_class(&self, s: BlockState, class: &str) -> bool {
        let b = self.maps.blocks.info(s).block as usize;
        self.maps
            .block_classes
            .get(b)
            .is_some_and(|c| c.iter().any(|x| x == class))
    }

    fn class_of(&self, name: &str) -> Vec<String> {
        self.maps
            .blocks
            .state(name, &[])
            .map(|s| {
                let b = self.maps.blocks.info(s).block as usize;
                self.maps.block_classes.get(b).cloned().unwrap_or_default()
            })
            .unwrap_or_default()
    }

    pub(super) fn in_tag(&self, s: BlockState, tag: &str) -> bool {
        let b = self.maps.blocks.info(s).block;
        self.maps.block_tags.get(tag).is_some_and(|t| t.contains(&b))
    }

    pub(super) fn sturdy(&self, s: BlockState, d: Dir) -> bool {
        self.maps.blocks.info(s).sturdy & d.bit() != 0
    }

    /// Whether a block's collision shape has a non-empty top face (sea pickles).
    fn collision_nonempty(&self, s: BlockState) -> bool {
        let shapes = &self.maps.blocks.shapes[self.maps.blocks.info(s).collision as usize];
        shapes.iter().any(|b| b[3] > b[0] && b[4] > b[1] && b[5] > b[2])
    }

    /// `WallHangingSignBlock.canPlace`: the sign chains off another wall hanging sign on
    /// the same axis or attaches to a sturdy side face.
    fn wall_hanging_can_attach(&self, st: &St, pos: BlockPos) -> bool {
        let Some(facing) = st.get("facing").and_then(Dir::parse) else {
            return false;
        };
        let attaches = |attach_pos: BlockPos, attach_face: Dir| {
            let a = self.block_at(attach_pos);
            if self.is_class(a, "WallHangingSignBlock") {
                self.st(a)
                    .get("facing")
                    .and_then(Dir::parse)
                    .is_some_and(|af| af.axis() == facing.axis())
            } else {
                self.sturdy(a, attach_face)
            }
        };
        attaches(off(pos, facing.cw()), facing.ccw()) || attaches(off(pos, facing.ccw()), facing.cw())
    }
    fn sturdy_center(&self, s: BlockState, d: Dir) -> bool {
        self.maps.blocks.info(s).sturdy_center & d.bit() != 0
    }
    fn sturdy_rigid(&self, s: BlockState, d: Dir) -> bool {
        self.maps.blocks.info(s).sturdy_rigid & d.bit() != 0
    }

    fn water_source_at(&self, p: BlockPos) -> bool {
        self.fluid_of(self.block_at(p))
            .is_some_and(|f| !f.lava && f.source)
    }

    // ------------------------------------------------------------ replacing

    /// `BlockBehaviour.canBeReplaced(state, context)` with the stacking blocks.
    pub(super) fn can_be_replaced(&self, s: BlockState, cx: &PlaceCx, clicked: bool) -> bool {
        let st = self.st(s);
        let same_item = self.globals.items.info(cx.item.item).block.as_deref() == Some(st.name.as_str());
        let c = self.class_of(&st.name);
        let class = c.first().map(String::as_str).unwrap_or("");
        let int = |k: &str| st.get(k).and_then(|v| v.parse::<i32>().ok()).unwrap_or(0);
        match class {
            "SlabBlock" | "WeatheringCopperSlabBlock" => {
                if st.get("type") == Some("double") || !same_item {
                    return false;
                }
                if !clicked {
                    return true;
                }
                let upper = cx.click[1] - cx.hit.y as f64 > 0.5;
                if st.get("type") == Some("bottom") {
                    cx.face == Dir::Up || upper && cx.face.horizontal()
                } else {
                    cx.face == Dir::Down || !upper && cx.face.horizontal()
                }
            }
            "SnowLayerBlock" => {
                let layers = int("layers");
                if !same_item || layers >= 8 {
                    layers == 1
                } else if clicked {
                    cx.face == Dir::Up
                } else {
                    true
                }
            }
            "CandleBlock" if !cx.sneaking && same_item && int("candles") < 4 => true,
            // `SegmentableBlock`: petals, wildflowers and leaf litter fill up to four quarters.
            "FlowerBedBlock" | "LeafLitterBlock"
                if !cx.sneaking && same_item && int(segment_property(&st)) < 4 =>
            {
                true
            }
            "SeaPickleBlock" if !cx.sneaking && same_item && int("pickles") < 4 => true,
            "TurtleEggBlock" if !cx.sneaking && same_item && int("eggs") < 4 => true,
            "VineBlock" | "GlowLichenBlock" | "MultifaceBlock" if same_item => {
                Dir::ALL
                    .iter()
                    .filter(|d| st.get(d.name()) == Some("true"))
                    .count()
                    < 6
            }
            _ => {
                let info = self.maps.blocks.info(s);
                let destroyable = !matches!(
                    st.name.as_str(),
                    "minecraft:bedrock"
                        | "minecraft:barrier"
                        | "minecraft:end_portal_frame"
                        | "minecraft:end_portal"
                );
                info.replaceable && (cx.item.is_empty() || !same_item) && (destroyable || cx.creative)
            }
        }
    }

    // ------------------------------------------------------------ placement states

    /// Wall variant of a standing-and-wall item block (`torch` -> `wall_torch`).
    fn wall_variant(&self, block: &str) -> Option<String> {
        let b = block.strip_prefix("minecraft:")?;
        let candidates = [
            ("hanging_sign", "wall_hanging_sign"),
            ("sign", "wall_sign"),
            ("torch", "wall_torch"),
            ("banner", "wall_banner"),
            ("skull", "wall_skull"),
            ("head", "wall_head"),
            ("fan", "wall_fan"),
        ];
        for (suffix, wall) in candidates {
            if let Some(stem) = b.strip_suffix(suffix) {
                let name = format!("minecraft:{stem}{wall}");
                if self.maps.blocks.state(&name, &[]).is_some() {
                    return Some(name);
                }
            }
        }
        None
    }

    /// `BlockItem.getPlacementState` (with `StandingAndWallBlockItem`): `None` if the block
    /// cannot go here.
    pub(super) fn placement_state(&self, cx: &PlaceCx, block: &str) -> Option<St> {
        if let Some(wall) = self.wall_variant(block) {
            // Hanging signs attach up, everything else down.
            let attach = if block.ends_with("hanging_sign") {
                Dir::Up
            } else {
                Dir::Down
            };
            let wall_state = self.state_for(cx, &wall);
            for d in cx.nearest() {
                if d == attach.opposite() {
                    continue;
                }
                let st = if d == attach {
                    self.state_for(cx, block)
                } else {
                    wall_state.clone()
                };
                if let Some(mut st) = st {
                    self.apply_block_state(cx, &mut st);
                    if self.can_survive_st(&st, cx.pos()) {
                        return Some(st);
                    }
                }
            }
            return None;
        }
        let mut st = self.state_for(cx, block)?;
        self.apply_block_state(cx, &mut st);
        self.can_survive_st(&st, cx.pos()).then_some(st)
    }

    /// `minecraft:block_state` forces properties that exist on the placed state.
    fn apply_block_state(&self, cx: &PlaceCx, st: &mut St) {
        let Some(Comp::BlockState(props)) = cx.item.get(CompKind::BlockState) else {
            return;
        };
        for (key, value) in props {
            if st.has(key) {
                st.set(key, value);
            }
        }
    }

    /// `Block.getStateForPlacement` by class.
    fn state_for(&self, cx: &PlaceCx, block: &str) -> Option<St> {
        let classes = self.class_of(block);
        let has = |c: &str| classes.iter().any(|x| x == c);
        let class = classes.first().map(String::as_str).unwrap_or("");
        let pos = cx.pos();
        let here = self.block_at(pos);
        let mut st = self.st_default(block)?;
        let water = self.water_source_at(pos);
        st.set("waterlogged", water);
        let hdir = cx.horizontal();
        let bottom_half = cx.face != Dir::Down && (cx.face == Dir::Up || cx.click_y() <= 0.5);

        if has("SlabBlock") {
            if self.st(here).name == st.name {
                let mut d = self.st(here);
                d.set("type", "double").set("waterlogged", false);
                return Some(d);
            }
            st.set("type", if bottom_half { "bottom" } else { "top" });
            return Some(st);
        }
        if has("StairBlock") {
            st.set("facing", hdir.name())
                .set("half", if bottom_half { "bottom" } else { "top" });
            let shape = self.stairs_shape(&st, pos);
            st.set("shape", shape);
            return Some(st);
        }
        if has("RotatedPillarBlock") {
            st.set("axis", cx.face.axis());
            return Some(st);
        }
        if has("PointedDripstoneBlock") {
            return self.place_spike(cx, &mut st).then_some(st);
        }
        if has("FlowerBedBlock") || has("LeafLitterBlock") {
            let old = self.st(here);
            let key = segment_property(&st);
            if old.name == st.name {
                let n = old.get(key).and_then(|v| v.parse::<i32>().ok()).unwrap_or(1);
                let mut more = old.clone();
                more.set(key, (n + 1).min(4));
                return Some(more);
            }
            st.set("facing", hdir.opposite().name());
            return Some(st);
        }
        if has("AmethystClusterBlock") || (has("ShelfMushroomBlock") && cx.face.horizontal()) {
            st.set("facing", cx.face.name());
            return Some(st);
        }
        if has("DoorBlock") {
            let max_y = self.world.dim.min_y() + self.world.dim.height() - 1;
            let above = off(pos, Dir::Up);
            if pos.y >= max_y || !self.can_be_replaced(self.block_at(above), cx, false) {
                return None;
            }
            st.set("facing", hdir.name())
                .set("hinge", self.door_hinge(cx, pos, hdir))
                .set("powered", false)
                .set("open", false)
                .set("half", "lower");
            return Some(st);
        }
        if has("TrapDoorBlock") {
            if !cx.replace_clicked && cx.face.horizontal() {
                st.set("facing", cx.face.name())
                    .set("half", if cx.click_y() > 0.5 { "top" } else { "bottom" });
            } else {
                st.set("facing", hdir.opposite().name())
                    .set("half", if cx.face == Dir::Up { "bottom" } else { "top" });
            }
            return Some(st);
        }
        if has("FenceGateBlock") {
            st.set("facing", hdir.name());
            st.set("in_wall", self.gate_in_wall(pos, hdir));
            return Some(st);
        }
        if has("FenceBlock") || has("IronBarsBlock") {
            self.cross_connections(&mut st, pos);
            return Some(st);
        }
        if has("WallBlock") {
            self.wall_connections(&mut st, pos);
            return Some(st);
        }
        if has("ChestBlock") {
            self.chest_placement(&mut st, cx, pos, hdir);
            return Some(st);
        }
        if has("BedBlock") {
            let head = off(pos, hdir);
            if !self.can_be_replaced(self.block_at(head), cx, false) {
                return None;
            }
            st.set("facing", hdir.name()).set("part", "foot");
            return Some(st);
        }
        if has("DoublePlantBlock") {
            let max_y = self.world.dim.min_y() + self.world.dim.height() - 1;
            let above = off(pos, Dir::Up);
            if pos.y >= max_y || !self.can_be_replaced(self.block_at(above), cx, false) {
                return None;
            }
            st.set("half", "lower");
            return Some(st);
        }
        if has("FaceAttachedHorizontalDirectionalBlock") {
            for d in cx.nearest() {
                let mut s = st.clone();
                if d.horizontal() {
                    s.set("face", "wall").set("facing", d.opposite().name());
                } else {
                    s.set("face", if d == Dir::Up { "ceiling" } else { "floor" })
                        .set("facing", hdir.name());
                }
                if self.can_survive_st(&s, pos) {
                    return Some(s);
                }
            }
            return None;
        }
        if has("LadderBlock") {
            if !cx.replace_clicked {
                let here_st = self.st(here);
                if here_st.name == st.name && here_st.get("facing") == Some(cx.face.name()) {
                    return None;
                }
            }
            for d in cx.nearest() {
                if d.horizontal() {
                    let mut s = st.clone();
                    s.set("facing", d.opposite().name());
                    if self.can_survive_st(&s, pos) {
                        return Some(s);
                    }
                }
            }
            return None;
        }
        if has("WallHangingSignBlock") {
            for d in cx.nearest() {
                if d.horizontal() {
                    let mut s = st.clone();
                    s.set("facing", d.opposite().name());
                    if self.can_survive_st(&s, pos) {
                        return Some(s);
                    }
                }
            }
            return None;
        }
        if has("WallTorchBlock")
            || has("WallSignBlock")
            || has("WallBannerBlock")
            || has("WallSkullBlock")
            || has("BaseCoralWallFanBlock")
        {
            for d in cx.nearest() {
                if d.horizontal() {
                    let mut s = st.clone();
                    s.set("facing", d.opposite().name());
                    if self.can_survive_st(&s, pos) {
                        return Some(s);
                    }
                }
            }
            return None;
        }
        if has("CeilingHangingSignBlock") {
            let above_pos = off(pos, Dir::Up);
            let above = self.block_at(above_pos);
            let above_st = self.st(above);
            let dir = Dir::from_yaw(cx.yaw);
            let mut attached = !self.sturdy(above, Dir::Down) || cx.sneaking;
            if !cx.sneaking
                && (self.is_class(above, "CeilingHangingSignBlock")
                    || self.is_class(above, "WallHangingSignBlock"))
            {
                if let Some(af) = above_st.get("facing").and_then(Dir::parse) {
                    if af.axis() == dir.axis() {
                        attached = false;
                    }
                } else if let Some(r) = above_st.get("rotation").and_then(|v| v.parse::<i32>().ok())
                    && r % 4 == 0
                    && ((r % 8 == 4) == (dir.axis() == "x"))
                {
                    attached = false;
                }
            }
            let mut s = st.clone();
            s.set("attached", attached);
            let r = if attached {
                (((cx.yaw + 180.0) * 16.0 / 360.0) as f64 + 0.5).floor() as i32 & 15
            } else {
                let deg: f64 = match dir.opposite() {
                    Dir::South => 0.0,
                    Dir::West => 90.0,
                    Dir::North => 180.0,
                    Dir::East => -90.0,
                    _ => 0.0,
                };
                (deg * 16.0 / 360.0 + 0.5).floor() as i32 & 15
            };
            s.set("rotation", r);
            return self.can_survive_st(&s, pos).then_some(s);
        }
        if st.has("rotation") {
            // Standing signs, banners, heads: 16 steps from the player's facing.
            let r = (((cx.yaw + 180.0) * 16.0 / 360.0) as f64 + 0.5).floor() as i32 & 15;
            st.set("rotation", r);
            return Some(st);
        }
        if has("LanternBlock") {
            for d in cx.nearest() {
                if d.horizontal() {
                    continue;
                }
                let mut s = st.clone();
                s.set("hanging", d == Dir::Up);
                if self.can_survive_st(&s, pos) {
                    return Some(s);
                }
            }
            return None;
        }
        match class {
            "SnowLayerBlock" => {
                let h = self.st(here);
                if h.name == st.name {
                    let n = h.get("layers").and_then(|v| v.parse::<i32>().ok()).unwrap_or(1);
                    let mut h = h;
                    h.set("layers", (n + 1).min(8));
                    return Some(h);
                }
                return Some(st);
            }
            "CandleBlock" | "SeaPickleBlock" | "TurtleEggBlock" => {
                let key = match class {
                    "CandleBlock" => "candles",
                    "SeaPickleBlock" => "pickles",
                    _ => "eggs",
                };
                let h = self.st(here);
                if h.name == st.name {
                    let n = h.get(key).and_then(|v| v.parse::<i32>().ok()).unwrap_or(1);
                    let mut h = h;
                    h.set(key, (n + 1).min(4));
                    return Some(h);
                }
                return Some(st);
            }
            "HopperBlock" => {
                let d = cx.face.opposite();
                st.set("facing", if d.horizontal() { d } else { Dir::Down }.name());
                return Some(st);
            }
            "PistonBaseBlock" | "DispenserBlock" | "DropperBlock" | "CrafterBlock" | "BarrelBlock"
            | "CommandBlock" => {
                st.set("facing", cx.nearest()[0].opposite().name());
                return Some(st);
            }
            "ObserverBlock" => {
                st.set("facing", cx.nearest()[0].name());
                return Some(st);
            }
            "EndRodBlock" | "LightningRodBlock" | "WeatheringLightningRodBlock" => {
                let behind = self.st(self.block_at(off(pos, cx.face.opposite())));
                let d = if behind.name == st.name && behind.get("facing") == Some(cx.face.name()) {
                    cx.face.opposite()
                } else {
                    cx.face
                };
                st.set("facing", d.name());
                return Some(st);
            }
            "ShulkerBoxBlock" | "AmethystClusterBlock" => {
                st.set("facing", cx.face.name());
                return Some(st);
            }
            "AnvilBlock" => {
                st.set("facing", hdir.cw().name());
                return Some(st);
            }
            "DecoratedPotBlock" | "BigDripleafBlock" => {
                st.set("facing", hdir.name());
                return Some(st);
            }
            "CocoaBlock" => {
                for d in cx.nearest() {
                    if !d.horizontal() {
                        continue;
                    }
                    let mut s = st.clone();
                    s.set("facing", d.name());
                    if self.can_survive_st(&s, pos) {
                        return Some(s);
                    }
                }
                return None;
            }
            "CampfireBlock" => {
                let hay = self.st(self.block_at(off(pos, Dir::Down))).name == "minecraft:hay_block";
                st.set("facing", hdir.opposite().name())
                    .set("signal_fire", hay)
                    .set("lit", !water);
                return Some(st);
            }
            "RailBlock" | "PoweredRailBlock" | "DetectorRailBlock" => {
                let ew = matches!(hdir, Dir::East | Dir::West);
                st.set("shape", if ew { "east_west" } else { "north_south" });
                return Some(st);
            }
            "VineBlock" | "GlowLichenBlock" | "MultifaceBlock" | "SculkVeinBlock" | "ResinClumpBlock" => {
                let h = self.st(here);
                let base = if h.name == st.name { h } else { st.clone() };
                for d in cx.nearest() {
                    if class == "VineBlock" && d == Dir::Down {
                        continue;
                    }
                    if base.get(d.name()) == Some("true") {
                        continue;
                    }
                    if self.sturdy(self.block_at(off(pos, d)), d.opposite()) {
                        let mut s = base.clone();
                        s.set(d.name(), true);
                        return Some(s);
                    }
                }
                return None;
            }
            "HugeMushroomBlock" => {
                for d in Dir::ALL {
                    let n = self.st(self.block_at(off(pos, d)));
                    st.set(d.name(), n.name != st.name);
                }
                return Some(st);
            }
            _ => {}
        }
        if has("LeavesBlock") {
            st.set("persistent", true);
            let dist = self.leaf_distance(pos);
            st.set("distance", dist);
            return Some(st);
        }
        if has("ScaffoldingBlock") {
            let dist = self.scaffolding_distance(pos);
            if dist == 7 {
                return None;
            }
            let below = self.st(self.block_at(off(pos, Dir::Down)));
            st.set("distance", dist)
                .set("bottom", dist > 0 && below.name != "minecraft:scaffolding");
            return Some(st);
        }
        // Any other block with a horizontal `facing`: it looks at the player.
        if let Some(f) = st.get("facing").map(str::to_owned) {
            let six = self
                .maps
                .blocks
                .state(&st.name, &[("facing".into(), "up".into())])
                .is_some();
            if six {
                st.set("facing", cx.nearest()[0].opposite().name());
            } else if Dir::parse(&f).is_some_and(Dir::horizontal) {
                st.set("facing", hdir.opposite().name());
            }
        }
        if st.has("axis") {
            st.set("axis", cx.face.axis());
        }
        Some(st)
    }

    // ------------------------------------------------------------ neighbour-dependent parts

    /// `StairBlock.getStairsShape`.
    pub(super) fn stairs_shape(&self, st: &St, pos: BlockPos) -> &'static str {
        let facing = st.get("facing").and_then(Dir::parse).unwrap_or(Dir::North);
        let half = st.get("half").unwrap_or("bottom");
        let stair = |p: BlockPos| {
            let s = self.block_at(p);
            self.is_class(s, "StairBlock").then(|| self.st(s))
        };
        let can_take = |face: Dir| {
            stair(off(pos, face))
                .is_none_or(|o| o.get("facing") != st.get("facing") || o.get("half") != Some(half))
        };
        if let Some(front) = stair(off(pos, facing))
            && front.get("half") == Some(half)
            && let Some(d1) = front.get("facing").and_then(Dir::parse)
            && d1.axis() != facing.axis()
            && can_take(d1.opposite())
        {
            return if d1 == facing.ccw() {
                "outer_left"
            } else {
                "outer_right"
            };
        }
        if let Some(back) = stair(off(pos, facing.opposite()))
            && back.get("half") == Some(half)
            && let Some(d2) = back.get("facing").and_then(Dir::parse)
            && d2.axis() != facing.axis()
            && can_take(d2)
        {
            return if d2 == facing.ccw() {
                "inner_left"
            } else {
                "inner_right"
            };
        }
        "straight"
    }

    fn door_hinge(&self, cx: &PlaceCx, pos: BlockPos, h: Dir) -> &'static str {
        let above = off(pos, Dir::Up);
        let full = |p: BlockPos| self.maps.blocks.info(self.block_at(p)).collision_full_block;
        let (l, r) = (h.ccw(), h.cw());
        let i = -(full(off(pos, l)) as i32) - (full(off(above, l)) as i32)
            + full(off(pos, r)) as i32
            + full(off(above, r)) as i32;
        let lower_door = |p: BlockPos| {
            let s = self.block_at(p);
            self.is_class(s, "DoorBlock") && self.st(s).get("half") == Some("lower")
        };
        let (flag, flag1) = (lower_door(off(pos, l)), lower_door(off(pos, r)));
        if (!flag || flag1) && i <= 0 {
            if (!flag1 || flag) && i >= 0 {
                let v = h.v();
                let d = cx.click[0] - pos.x as f64;
                let d1 = cx.click[2] - pos.z as f64;
                let left = (v[0] >= 0 || d1 >= 0.5)
                    && (v[0] <= 0 || d1 <= 0.5)
                    && (v[2] >= 0 || d <= 0.5)
                    && (v[2] <= 0 || d >= 0.5);
                if left { "left" } else { "right" }
            } else {
                "left"
            }
        } else {
            "right"
        }
    }

    pub(super) fn gate_in_wall(&self, pos: BlockPos, facing: Dir) -> bool {
        let wall = |d: Dir| self.in_tag(self.block_at(off(pos, d)), "minecraft:walls");
        if facing.axis() == "z" {
            wall(Dir::West) || wall(Dir::East)
        } else {
            wall(Dir::North) || wall(Dir::South)
        }
    }

    /// Fences (`FenceBlock.connectsTo`) and panes/bars (`IronBarsBlock.attachsTo`).
    pub(super) fn cross_connections(&self, st: &mut St, pos: BlockPos) {
        self.shape_ctx().cross_connections(st, pos);
    }

    /// `WallBlock.getStateForPlacement` / `updateShape`: sides low or tall, the post.
    pub(super) fn wall_connections(&self, st: &mut St, pos: BlockPos) {
        self.shape_ctx().wall_connections(st, pos);
    }

    fn shape_ctx(&self) -> BlockShapeCtx<'_, impl Fn(BlockPos) -> BlockState + '_> {
        BlockShapeCtx {
            maps: &self.maps,
            block_at: |p| self.block_at(p),
        }
    }
}

/// Shared neighbor shape lookup for live instances and map-load connection repair.
pub(crate) struct BlockShapeCtx<'a, F> {
    pub(crate) maps: &'a crate::maps::MapStore,
    pub(crate) block_at: F,
}

impl<F: Fn(BlockPos) -> BlockState> BlockShapeCtx<'_, F> {
    fn block_at(&self, pos: BlockPos) -> BlockState {
        (self.block_at)(pos)
    }

    pub(crate) fn st(&self, s: BlockState) -> St {
        St {
            name: self.maps.blocks.block_of(s).name.clone(),
            props: super::drops::parse_state_props(&self.maps.blocks, s),
        }
    }

    pub(crate) fn resolve(&self, st: &St) -> Option<BlockState> {
        self.maps.blocks.state(&st.name, &st.props)
    }

    fn is_class(&self, s: BlockState, class: &str) -> bool {
        let b = self.maps.blocks.info(s).block as usize;
        self.maps
            .block_classes
            .get(b)
            .is_some_and(|c| c.iter().any(|x| x == class))
    }

    fn in_tag(&self, s: BlockState, tag: &str) -> bool {
        let b = self.maps.blocks.info(s).block;
        self.maps.block_tags.get(tag).is_some_and(|t| t.contains(&b))
    }

    fn sturdy(&self, s: BlockState, d: Dir) -> bool {
        self.maps.blocks.info(s).sturdy & d.bit() != 0
    }

    fn exception_for_connection(&self, s: BlockState) -> bool {
        self.is_class(s, "LeavesBlock")
            || self.in_tag(s, "minecraft:shulker_boxes")
            || matches!(
                self.maps.blocks.block_of(s).name.as_str(),
                "minecraft:barrier"
                    | "minecraft:carved_pumpkin"
                    | "minecraft:jack_o_lantern"
                    | "minecraft:melon"
                    | "minecraft:pumpkin"
            )
    }

    fn gate_connects(&self, s: BlockState, d: Dir) -> bool {
        self.is_class(s, "FenceGateBlock")
            && self
                .st(s)
                .get("facing")
                .and_then(Dir::parse)
                .is_some_and(|f| f.axis() == d.cw().axis())
    }

    /// Fences (`FenceBlock.connectsTo`) and panes/bars (`IronBarsBlock.attachsTo`).
    pub(crate) fn cross_connections(&self, st: &mut St, pos: BlockPos) {
        let me = self.maps.blocks.state(&st.name, &[]).unwrap_or(BlockState::AIR);
        let fence = self.is_class(me, "FenceBlock");
        let wooden = self.in_tag(me, "minecraft:wooden_fences");
        for d in Dir::HORIZONTAL {
            let n = self.block_at(off(pos, d));
            let solid = !self.exception_for_connection(n) && self.sturdy(n, d.opposite());
            let on = if fence {
                let same =
                    self.in_tag(n, "minecraft:fences") && self.in_tag(n, "minecraft:wooden_fences") == wooden;
                solid || same || self.gate_connects(n, d)
            } else {
                solid || self.is_class(n, "IronBarsBlock") || self.in_tag(n, "minecraft:walls")
            };
            st.set(d.name(), on);
        }
    }

    /// `WallBlock.getStateForPlacement` / `updateShape`: sides low or tall, the post.
    pub(crate) fn wall_connections(&self, st: &mut St, pos: BlockPos) {
        let mut conn = [false; 4];
        for (k, d) in Dir::HORIZONTAL.iter().enumerate() {
            let n = self.block_at(off(pos, *d));
            conn[k] = self.in_tag(n, "minecraft:walls")
                || (!self.exception_for_connection(n) && self.sturdy(n, d.opposite()))
                || self.is_class(n, "IronBarsBlock")
                || self.gate_connects(n, *d);
        }
        let above = self.block_at(off(pos, Dir::Up));
        // The bottom face of the block above, as rectangles in x/z.
        let t = &self.maps.blocks;
        let face: Vec<[f64; 4]> = t.shapes[t.info(above).collision as usize]
            .iter()
            .filter(|b| b[1] <= 1.0E-7)
            .map(|b| [b[0], b[2], b[3], b[5]])
            .collect();
        let covered = |r: [f64; 4]| {
            face.iter().any(|f| {
                f[0] <= r[0] + 1.0E-7
                    && f[1] <= r[1] + 1.0E-7
                    && f[2] >= r[2] - 1.0E-7
                    && f[3] >= r[3] - 1.0E-7
            })
        };
        let (a, b) = (7.0 / 16.0, 9.0 / 16.0);
        let tests = [
            [a, 0.0, b, 9.0 / 16.0], // north
            [7.0 / 16.0, a, 1.0, b], // east
            [a, 7.0 / 16.0, b, 1.0], // south
            [0.0, a, 9.0 / 16.0, b], // west
        ];
        let mut sides = ["none"; 4];
        for k in 0..4 {
            if conn[k] {
                sides[k] = if covered(tests[k]) { "tall" } else { "low" };
            }
            st.set(Dir::HORIZONTAL[k].name(), sides[k]);
        }
        let above_st = self.st(above);
        let up = if self.is_class(above, "WallBlock") && above_st.get("up") == Some("true") {
            true
        } else {
            let (n, e, s, w) = (sides[0], sides[1], sides[2], sides[3]);
            let (sn, ss, sw, se) = (n == "none", s == "none", w == "none", e == "none");
            if (sn && ss && sw && se) || sn != ss || sw != se {
                true
            } else {
                let tall = (n == "tall" && s == "tall") || (e == "tall" && w == "tall");
                !tall && (self.in_tag(above, "minecraft:wall_post_override") || covered([a, a, b, b]))
            }
        };
        st.set("up", up);
    }
}

impl Instance {
    fn chest_placement(&self, st: &mut St, cx: &PlaceCx, pos: BlockPos, hdir: Dir) {
        let mut facing = hdir.opposite();
        let mut ty = "single";
        let partner = |d: Dir| {
            let s = self.block_at(off(pos, d));
            let o = self.st(s);
            (o.name == st.name && o.get("type") == Some("single"))
                .then(|| o.get("facing").and_then(Dir::parse))
                .flatten()
        };
        if cx.face.horizontal()
            && cx.sneaking
            && let Some(d) = partner(cx.face.opposite())
            && d.axis() != cx.face.axis()
        {
            facing = d;
            ty = if d.ccw() == cx.face.opposite() {
                "right"
            } else {
                "left"
            };
        }
        if ty == "single" && !cx.sneaking {
            if partner(facing.cw()) == Some(facing) {
                ty = "left";
            } else if partner(facing.ccw()) == Some(facing) {
                ty = "right";
            }
        }
        st.set("facing", facing.name()).set("type", ty);
    }

    /// `LeavesBlock.updateDistance`: 1 next to a log, else neighbours + 1, at most 7.
    pub(super) fn leaf_distance(&self, pos: BlockPos) -> i32 {
        let mut best = 7;
        for d in Dir::ALL {
            let n = self.block_at(off(pos, d));
            let dist = if self.in_tag(n, "minecraft:prevent_leaf_decay") || self.in_tag(n, "minecraft:logs") {
                0
            } else if self.is_class(n, "LeavesBlock") {
                self.st(n)
                    .get("distance")
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(7)
            } else {
                7
            };
            best = best.min(dist + 1);
            if best == 1 {
                break;
            }
        }
        best
    }

    /// `ScaffoldingBlock.getDistance`: zero on a sturdy top face; otherwise the distance
    /// below or one more than the closest horizontal scaffold, capped at seven.
    pub(super) fn scaffolding_distance(&self, pos: BlockPos) -> i32 {
        let below = self.block_at(off(pos, Dir::Down));
        let below_state = self.st(below);
        let mut best = if below_state.name == "minecraft:scaffolding" {
            below_state
                .get("distance")
                .and_then(|v| v.parse::<i32>().ok())
                .unwrap_or(7)
        } else if self.sturdy(below, Dir::Up) {
            return 0;
        } else {
            7
        };
        for d in Dir::HORIZONTAL {
            let neighbour = self.st(self.block_at(off(pos, d)));
            if neighbour.name == "minecraft:scaffolding" {
                let distance = neighbour
                    .get("distance")
                    .and_then(|v| v.parse::<i32>().ok())
                    .unwrap_or(7);
                best = best.min(distance + 1);
            }
        }
        best.min(7)
    }

    // ------------------------------------------------------------ survival

    /// `BlockBehaviour.canSurvive` for the blocks that need support.
    pub(super) fn can_survive_st(&self, st: &St, pos: BlockPos) -> bool {
        let classes = self.class_of(&st.name);
        let has = |c: &str| classes.iter().any(|x| x == c);
        if has("PointedDripstoneBlock") {
            return self.spike_survives(st, pos);
        }
        let below = self.block_at(off(pos, Dir::Down));
        let facing = st.get("facing").and_then(Dir::parse);
        let behind = |f: Dir| self.block_at(off(pos, f.opposite()));
        let info_below = self.maps.blocks.info(below);
        if has("DoorBlock") {
            return if st.get("half") == Some("lower") {
                self.sturdy(below, Dir::Up)
            } else {
                self.st(below).name == st.name
            };
        }
        if has("DoublePlantBlock") && st.get("half") == Some("upper") {
            let b = self.st(below);
            return b.name == st.name && b.get("half") == Some("lower");
        }
        if has("WallTorchBlock")
            || has("LadderBlock")
            || has("BaseCoralWallFanBlock")
            || has("AmethystClusterBlock")
            || has("ShelfMushroomBlock")
        {
            return facing.is_some_and(|f| self.sturdy(behind(f), f));
        }
        if has("WallSignBlock") || has("WallBannerBlock") {
            return facing.is_some_and(|f| self.maps.blocks.info(behind(f)).solid);
        }
        if has("WallHangingSignBlock") {
            return self.wall_hanging_can_attach(st, pos);
        }
        if has("CeilingHangingSignBlock") {
            return self.sturdy_center(self.block_at(off(pos, Dir::Up)), Dir::Down);
        }
        if has("CocoaBlock") {
            return facing.is_some_and(|f| self.in_tag(self.block_at(off(pos, f)), "minecraft:jungle_logs"));
        }
        if has("MultifaceBlock") {
            let mut any = false;
            for d in Dir::ALL {
                if st.get(d.name()) != Some("true") {
                    continue;
                }
                any = true;
                if !self.sturdy(self.block_at(off(pos, d)), d.opposite()) {
                    return false;
                }
            }
            return any;
        }
        if has("TorchBlock") || has("RedstoneTorchBlock") {
            return self.sturdy_center(below, Dir::Up);
        }
        if has("StandingSignBlock") || has("BannerBlock") {
            return info_below.solid;
        }
        if has("FaceAttachedHorizontalDirectionalBlock") {
            let attached = match st.get("face") {
                Some("floor") => Dir::Down,
                Some("ceiling") => Dir::Up,
                _ => facing.map(Dir::opposite).unwrap_or(Dir::Down),
            };
            let n = self.block_at(off(pos, attached));
            return self.sturdy(n, attached.opposite());
        }
        if has("BasePressurePlateBlock") {
            return self.sturdy_rigid(below, Dir::Up) || self.sturdy_center(below, Dir::Up);
        }
        if has("BaseRailBlock") {
            if !self.sturdy_rigid(below, Dir::Up) {
                return false;
            }
            let raised = match st.get("shape") {
                Some("ascending_north") => Some(Dir::North),
                Some("ascending_south") => Some(Dir::South),
                Some("ascending_west") => Some(Dir::West),
                Some("ascending_east") => Some(Dir::East),
                _ => None,
            };
            return raised.is_none_or(|d| self.sturdy(self.block_at(off(pos, d)), Dir::Up));
        }
        if has("DiodeBlock") || has("RedStoneWireBlock") {
            return self.sturdy_rigid(below, Dir::Up);
        }
        if has("ScaffoldingBlock") {
            return self.scaffolding_distance(pos) < 7;
        }
        if has("CarpetBlock") {
            return !info_below.is_air;
        }
        if has("LanternBlock") {
            return if st.get("hanging") == Some("true") {
                self.sturdy_center(self.block_at(off(pos, Dir::Up)), Dir::Down)
            } else {
                self.sturdy_center(below, Dir::Up)
            };
        }
        if has("CandleBlock") {
            return self.sturdy_center(below, Dir::Up);
        }
        if has("SnowLayerBlock") {
            let n = self.maps.blocks.block_of(below).name.as_str();
            if matches!(n, "minecraft:ice" | "minecraft:packed_ice" | "minecraft:barrier") {
                return false;
            }
            if matches!(n, "minecraft:honey_block" | "minecraft:soul_sand") {
                return true;
            }
            let b = self.st(below);
            return self.sturdy(below, Dir::Up)
                || (b.name == "minecraft:snow" && b.get("layers") == Some("8"));
        }
        if has("NetherWartBlock") {
            return self.maps.blocks.block_of(below).name == "minecraft:soul_sand";
        }
        if has("RootsBlock") {
            let bname = self.maps.blocks.block_of(below).name.as_str();
            return self.in_tag(below, "minecraft:nylium")
                || bname == "minecraft:soul_soil"
                || self.in_tag(below, "minecraft:substrate_overworld")
                || bname == "minecraft:farmland";
        }
        if has("SeaPickleBlock") {
            return self.sturdy(below, Dir::Up) || self.collision_nonempty(below);
        }
        if has("SmallDripleafBlock") {
            let bname = self.maps.blocks.block_of(below).name.as_str();
            let wet = self.water_source_at(pos) || self.water_source_at(off(pos, Dir::Up));
            return self.in_tag(below, "minecraft:supports_small_dripleaf")
                || (wet
                    && (self.in_tag(below, "minecraft:substrate_overworld")
                        || bname == "minecraft:farmland"));
        }
        if has("CropBlock") || has("StemBlock") || has("AttachedStemBlock") {
            return self.maps.blocks.block_of(below).name == "minecraft:farmland";
        }
        if has("SugarCaneBlock") {
            let n = self.st(below);
            if n.name == st.name {
                return true;
            }
            if !(self.in_tag(below, "minecraft:substrate_overworld") || self.in_tag(below, "minecraft:sand"))
            {
                return false;
            }
            let bp = off(pos, Dir::Down);
            return Dir::HORIZONTAL.iter().any(|d| {
                let s = self.block_at(off(bp, *d));
                self.fluid_of(s).is_some_and(|f| !f.lava)
                    || self.maps.blocks.block_of(s).name == "minecraft:frosted_ice"
            });
        }
        if has("CactusBlock") {
            for d in Dir::HORIZONTAL {
                let s = self.block_at(off(pos, d));
                if self.maps.blocks.info(s).solid || self.fluid_of(s).is_some_and(|f| f.lava) {
                    return false;
                }
            }
            let n = self.maps.blocks.block_of(below).name.as_str();
            return (n == "minecraft:cactus" || self.in_tag(below, "minecraft:sand"))
                && !self.maps.blocks.info(self.block_at(off(pos, Dir::Up))).liquid;
        }
        if has("MushroomBlock") {
            return self.in_tag(below, "minecraft:overrides_mushroom_light_requirement")
                || self.sturdy(below, Dir::Up);
        }
        if has("LeafLitterBlock") {
            return self.sturdy(below, Dir::Up);
        }
        if has("CactusFlowerBlock") {
            let n = self.maps.blocks.block_of(below).name.as_str();
            return n == "minecraft:cactus" || self.sturdy_center(below, Dir::Up);
        }
        if has("HangingMossBlock") {
            let above = self.block_at(off(pos, Dir::Up));
            return self.sturdy(above, Dir::Down) || self.st(above).name == st.name;
        }
        if has("DryVegetationBlock") || st.name == "minecraft:dead_bush" {
            return self.in_tag(below, "minecraft:supports_dry_vegetation");
        }
        if has("BaseCoralPlantTypeBlock") || has("BaseCoralFanBlock") || has("BaseCoralPlantBlock") {
            return self.sturdy(below, Dir::Up);
        }
        if has("WaterlilyBlock") {
            let f = self.fluid_of(below);
            return f.is_some_and(|f| !f.lava && f.source)
                || self.maps.blocks.block_of(below).name == "minecraft:ice";
        }
        if has("VegetationBlock") || has("BushBlock") {
            return self.in_tag(below, "minecraft:substrate_overworld")
                || self.maps.blocks.block_of(below).name == "minecraft:farmland";
        }
        if has("VineBlock") {
            return Dir::ALL
                .iter()
                .filter(|d| **d != Dir::Down && st.get(d.name()) == Some("true"))
                .all(|d| self.sturdy(self.block_at(off(pos, *d)), d.opposite()) || *d == Dir::Up)
                && Dir::ALL.iter().any(|d| st.get(d.name()) == Some("true"));
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nearest_directions_and_yaw() {
        // Looking straight down: down first.
        assert_eq!(ordered_by_nearest(0.0, 90.0)[0], Dir::Down);
        // Yaw 0 looks south (+z), 90 west, 180 north, -90 east.
        assert_eq!(ordered_by_nearest(0.0, 0.0)[0], Dir::South);
        assert_eq!(Dir::from_yaw(0.0), Dir::South);
        assert_eq!(Dir::from_yaw(90.0), Dir::West);
        assert_eq!(Dir::from_yaw(180.0), Dir::North);
        assert_eq!(Dir::from_yaw(-90.0), Dir::East);
        assert_eq!(Dir::North.cw(), Dir::East);
        assert_eq!(Dir::North.ccw(), Dir::West);
    }

    fn state(inst: &Instance, name: &str, props: &[(&str, &str)]) -> BlockState {
        let props: Vec<(String, String)> = props
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        inst.maps
            .blocks
            .state(name, &props)
            .unwrap_or_else(|| panic!("missing block state {name} {props:?}"))
    }

    fn put(inst: &mut Instance, pos: BlockPos, name: &str, props: &[(&str, &str)]) -> BlockState {
        let s = state(inst, name, props);
        inst.set_block(pos, s);
        s
    }

    #[test]
    fn hanging_signs_and_cocoa_break_without_their_attachments() {
        use crate::instance::containers::test_support;
        let mut inst = test_support::instance();
        let stone = state(&inst, "minecraft:stone", &[]);
        let air = BlockState::AIR;
        // Wall hanging sign: attaches to the east face of the support when facing north.
        let support = BlockPos::new(2, 70, 2);
        let sign_pos = BlockPos::new(1, 70, 2);
        inst.set_block(support, stone);
        let wall = state(
            &inst,
            "minecraft:oak_wall_hanging_sign",
            &[("facing", "north"), ("waterlogged", "false")],
        );
        assert!(inst.can_survive_st(&inst.st(wall), sign_pos));
        inst.set_block(sign_pos, wall);
        inst.set_block(support, air);
        assert_eq!(inst.block_at(sign_pos), air, "wall hanging sign lost its support");

        // Ceiling hanging sign: only a sturdy block above keeps it attached.
        let above = BlockPos::new(2, 74, 2);
        let ceiling_pos = BlockPos::new(2, 73, 2);
        let ceiling = state(
            &inst,
            "minecraft:oak_hanging_sign",
            &[("attached", "true"), ("rotation", "0"), ("waterlogged", "false")],
        );
        assert!(!inst.can_survive_st(&inst.st(ceiling), ceiling_pos));
        inst.set_block(above, stone);
        assert!(inst.can_survive_st(&inst.st(ceiling), ceiling_pos));
        inst.set_block(ceiling_pos, ceiling);
        inst.set_block(above, air);
        assert_eq!(
            inst.block_at(ceiling_pos),
            air,
            "ceiling hanging sign lost its support"
        );

        // Cocoa: only jungle logs hold it; another log type does not.
        let log_pos = BlockPos::new(8, 70, 8);
        let cocoa_pos = BlockPos::new(9, 70, 8);
        let cocoa = state(&inst, "minecraft:cocoa", &[("facing", "west"), ("age", "0")]);
        inst.set_block(log_pos, state(&inst, "minecraft:oak_log", &[]));
        assert!(!inst.can_survive_st(&inst.st(cocoa), cocoa_pos));
        inst.set_block(log_pos, state(&inst, "minecraft:jungle_log", &[]));
        assert!(inst.can_survive_st(&inst.st(cocoa), cocoa_pos));
        inst.set_block(cocoa_pos, cocoa);
        inst.set_block(log_pos, air);
        assert_eq!(
            inst.block_at(cocoa_pos),
            air,
            "cocoa must break without a jungle log"
        );
    }

    #[test]
    fn survival_rules_for_wart_roots_pickle_and_dripleaf() {
        use crate::instance::containers::test_support;
        let mut inst = test_support::instance();
        let base = BlockPos::new(0, 70, 0);
        let here = BlockPos::new(0, 71, 0);
        let top = BlockPos::new(0, 72, 0);
        // Nether wart needs soul sand.
        let wart = state(&inst, "minecraft:nether_wart", &[]);
        let wart_st = inst.st(wart);
        put(&mut inst, base, "minecraft:soul_sand", &[]);
        assert!(inst.can_survive_st(&wart_st, here));
        put(&mut inst, base, "minecraft:dirt", &[]);
        assert!(!inst.can_survive_st(&wart_st, here));
        // Roots grow on nylium, soul soil, dirt and farmland.
        let roots = state(&inst, "minecraft:warped_roots", &[]);
        let roots_st = inst.st(roots);
        for name in [
            "minecraft:warped_nylium",
            "minecraft:soul_soil",
            "minecraft:dirt",
            "minecraft:farmland",
        ] {
            put(&mut inst, base, name, &[]);
            assert!(
                inst.can_survive_st(&roots_st, here),
                "roots should survive on {name}"
            );
        }
        put(&mut inst, base, "minecraft:stone", &[]);
        assert!(!inst.can_survive_st(&roots_st, here));
        // Sea pickles sit on a sturdy top or any non-empty collision (e.g., a slab).
        let pickle = state(
            &inst,
            "minecraft:sea_pickle",
            &[("pickles", "1"), ("waterlogged", "false")],
        );
        let pickle_st = inst.st(pickle);
        put(&mut inst, base, "minecraft:sand", &[]);
        assert!(inst.can_survive_st(&pickle_st, here));
        put(
            &mut inst,
            base,
            "minecraft:oak_slab",
            &[("type", "bottom"), ("waterlogged", "false")],
        );
        assert!(inst.can_survive_st(&pickle_st, here));
        inst.set_block(base, BlockState::AIR);
        assert!(!inst.can_survive_st(&pickle_st, here));
        // Small dripleaf: clay/moss, or dirt/farmland with water at the plant or above.
        let dripleaf = state(
            &inst,
            "minecraft:small_dripleaf",
            &[("facing", "north"), ("half", "lower"), ("waterlogged", "false")],
        );
        let dripleaf_st = inst.st(dripleaf);
        put(&mut inst, base, "minecraft:clay", &[]);
        assert!(inst.can_survive_st(&dripleaf_st, here));
        put(&mut inst, base, "minecraft:dirt", &[]);
        assert!(!inst.can_survive_st(&dripleaf_st, here));
        put(&mut inst, top, "minecraft:water", &[("level", "0")]);
        assert!(inst.can_survive_st(&dripleaf_st, here));
        put(&mut inst, base, "minecraft:stone", &[]);
        assert!(!inst.can_survive_st(&dripleaf_st, here));
        inst.set_block(top, BlockState::AIR);
    }

    #[test]
    fn glow_lichen_drops_only_its_unsupported_face() {
        use crate::instance::containers::test_support;
        let mut inst = test_support::instance();
        let base = BlockPos::new(0, 80, 0);
        let lichen_pos = BlockPos::new(0, 81, 0);
        let top = BlockPos::new(0, 82, 0);
        let stone = state(&inst, "minecraft:stone", &[]);
        let single = state(
            &inst,
            "minecraft:glow_lichen",
            &[
                ("down", "true"),
                ("up", "false"),
                ("north", "false"),
                ("south", "false"),
                ("west", "false"),
                ("east", "false"),
                ("waterlogged", "false"),
            ],
        );
        inst.set_block(base, stone);
        assert!(inst.can_survive_st(&inst.st(single), lichen_pos));
        inst.set_block(lichen_pos, single);
        inst.set_block(base, BlockState::AIR);
        assert_eq!(
            inst.block_at(lichen_pos),
            BlockState::AIR,
            "the last face must break the lichen"
        );
        // Two faces: removing one support keeps the remaining face.
        inst.set_block(top, stone);
        inst.set_block(base, stone);
        let both = state(
            &inst,
            "minecraft:glow_lichen",
            &[
                ("down", "true"),
                ("up", "true"),
                ("north", "false"),
                ("south", "false"),
                ("west", "false"),
                ("east", "false"),
                ("waterlogged", "false"),
            ],
        );
        inst.set_block(lichen_pos, both);
        inst.set_block(base, BlockState::AIR);
        let kept = inst.block_at(lichen_pos);
        assert_ne!(kept, BlockState::AIR, "upper face is still attached");
        let kept_st = inst.st(kept);
        assert_eq!(kept_st.get("up"), Some("true"));
        assert_eq!(kept_st.get("down"), Some("false"));
        inst.set_block(top, BlockState::AIR);
        assert_eq!(inst.block_at(lichen_pos), BlockState::AIR);
    }

    #[test]
    fn block_state_component_overrides_placed_properties() {
        use crate::instance::containers::test_support;
        let inst = test_support::instance();
        let hive = inst.globals.items.get("beehive").unwrap();
        let cx = PlaceCx {
            hit: BlockPos::new(0, 70, 0),
            face: Dir::Up,
            click: [0.5, 71.0, 0.5],
            item: ItemStack::new(hive, 1).with(Comp::BlockState(vec![
                ("honey_level".into(), "4".into()),
                ("unknown".into(), "x".into()),
            ])),
            yaw: 0.0,
            pitch: 0.0,
            sneaking: false,
            creative: false,
            replace_clicked: false,
        };
        let st = inst.placement_state(&cx, "minecraft:beehive").expect("placeable");
        assert_eq!(st.get("honey_level"), Some("4"));
        assert!(!st.has("unknown"), "properties the state lacks must be ignored");
        assert!(inst.resolve(&st).is_some());
        // Without the component the default state property survives.
        let plain = PlaceCx {
            item: ItemStack::new(hive, 1),
            ..cx
        };
        let st = inst
            .placement_state(&plain, "minecraft:beehive")
            .expect("placeable");
        assert_eq!(st.get("honey_level"), Some("0"));
    }
}

#[cfg(test)]
mod new_blocks {
    use super::super::containers::test_support::{context, instance};
    use super::*;
    use crate::item::ItemStack;
    use std::collections::HashSet;

    /// Item names of every block 1.20.4 did not have.
    fn added() -> Vec<String> {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let old = mc_data::VersionData::load(&root.join("data"), 765).unwrap();
        let known: HashSet<&String> = old.static_ids["minecraft:item"].keys().collect();
        let items = &context().globals.items;
        (0..items.len() as u16)
            .map(|i| items.info(mc_data::items::ItemId(i)))
            .filter(|i| i.block.is_some() && !known.contains(&i.name))
            .map(|i| i.name.clone())
            .collect()
    }

    fn block(inst: &Instance, name: &str) -> BlockState {
        inst.maps.blocks.state(&format!("minecraft:{name}"), &[]).unwrap()
    }

    /// Places `name` against `support` from `face`; the state that stands there afterwards.
    fn place(inst: &mut Instance, name: &str, support: &str, face: Dir) -> Option<BlockState> {
        let hit = BlockPos::new(0, 75, 0);
        let s = block(inst, support);
        inst.set_block(hit, s);
        let cx = PlaceCx {
            hit,
            face,
            click: [0.5, 75.5, 0.5],
            item: ItemStack::new(inst.globals.items.get(name).unwrap(), 1),
            yaw: 0.0,
            pitch: if face == Dir::Down { -60.0 } else { 60.0 },
            sneaking: false,
            creative: true,
            replace_clicked: false,
        };
        let b = inst.globals.items.info(cx.item.item).block.clone().unwrap();
        let st = inst.placement_state(&cx, &b)?;
        let state = inst.resolve(&st)?;
        inst.set_block(cx.pos(), state);
        Some(inst.block_at(cx.pos()))
    }

    #[test]
    fn every_block_newer_than_1_20_4_can_be_placed() {
        let names = added();
        assert!(names.len() > 200, "{}", names.len());
        let mut bad = Vec::new();
        for name in &names {
            let short = name.trim_start_matches("minecraft:");
            let mut placed = false;
            for support in ["grass_block", "stone", "cactus", "farmland"] {
                for face in [Dir::Up, Dir::Down, Dir::North] {
                    let mut inst = instance();
                    if let Some(s) = place(&mut inst, short, support, face)
                        && inst
                            .maps
                            .blocks
                            .block_of(s)
                            .name
                            .contains(short.trim_end_matches("s"))
                    {
                        placed = true;
                    }
                }
            }
            if !placed {
                bad.push(short.to_owned());
            }
        }
        assert!(bad.is_empty(), "cannot be placed anywhere: {bad:?}");
    }

    #[test]
    fn attached_and_segmented_blocks_follow_their_support() {
        let support = BlockPos::new(0, 75, 0);
        for (name, face, prop) in [
            ("ice_crystal", Dir::North, Some(("facing", "north"))),
            ("ice_crystal", Dir::Down, Some(("facing", "down"))),
            ("shelf_mushroom", Dir::North, Some(("facing", "north"))),
            ("pale_hanging_moss", Dir::Down, None),
            ("leaf_litter", Dir::Up, None),
            ("cactus_flower", Dir::Up, None),
        ] {
            let mut inst = instance();
            let s = place(&mut inst, name, "stone", face).unwrap_or_else(|| panic!("{name}"));
            if let Some((k, v)) = prop {
                assert_eq!(inst.st(s).get(k), Some(v), "{name}");
            }
            inst.set_block(support, BlockState::AIR);
            assert_eq!(
                inst.block_at(off(support, face)),
                BlockState::AIR,
                "{name} stays in the air"
            );
        }
        // The bed's two halves go together.
        let mut inst = instance();
        let foot = place(&mut inst, "straw_bed", "stone", Dir::Up).unwrap();
        assert!(inst.is_class(foot, "BedBlock"));
        // Four leaves of litter fit into one block.
        let mut inst = instance();
        for n in 1..=4 {
            let hit = off(support, Dir::Up);
            let s = if n == 1 {
                place(&mut inst, "leaf_litter", "stone", Dir::Up).unwrap()
            } else {
                let cx = PlaceCx {
                    hit,
                    face: Dir::Up,
                    click: [0.5, 76.0, 0.5],
                    item: ItemStack::new(inst.globals.items.get("leaf_litter").unwrap(), 1),
                    yaw: 0.0,
                    pitch: 60.0,
                    sneaking: false,
                    creative: true,
                    replace_clicked: true,
                };
                assert!(inst.can_be_replaced(inst.block_at(hit), &cx, true));
                let st = inst.placement_state(&cx, "minecraft:leaf_litter").unwrap();
                let s = inst.resolve(&st).unwrap();
                inst.set_block(hit, s);
                s
            };
            assert_eq!(inst.st(s).get("segment_amount"), Some(n.to_string().as_str()));
        }
    }
}
