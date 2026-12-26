//! Block entities with inventories and the blocks that open menus: chests (and double
//! chests, trapped and copper chests), barrels, ender chests, shulker boxes, crafting tables,
//! furnaces, blast furnaces and smokers. Opening counts viewers (lid block events, sounds,
//! barrel `open` state), menus of one container stay in step, map chests fill from their
//! loot table on first open, broken containers spill their items (shulker boxes keep them),
//! and furnaces smelt when the instance ticks block entities.

use super::Instance;
use super::placement::{Dir, off};
use crate::item::{Comp, CompKind, ItemStack};
use crate::menu::{Inventory, Menu, MenuKind, MenuSource};
use crate::recipes::CookKind;
use mc_data::blocks::BlockState;
use mc_nbt::{Compound, List, Tag};
use mc_proto::ProtocolVersion;
use mc_proto::packets::inventory::{ContainerCloseOut, OpenScreen};
use mc_proto::packets::play::BlockEvent;
use mc_types::BlockPos;
use std::collections::HashSet;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BeKind {
    Chest,
    Barrel,
    Shulker,
    Furnace(CookKind),
}

/// A container block entity.
#[derive(Clone, Debug)]
pub struct BlockEntity {
    pub kind: BeKind,
    pub items: Vec<ItemStack>,
    viewers: HashSet<Uuid>,
    /// `LootTable` not unpacked yet (map chests).
    pub(super) loot: Option<String>,
    pub(super) loot_seed: i64,
    /// `lock` item predicate of a locked container.
    pub(super) lock: Option<Compound>,
    pub(super) custom_name: Option<mc_text::Component>,
    /// Furnace: burn ticks left, burn ticks of the fuel, cooking progress, cooking total.
    lit: i32,
    lit_total: i32,
    cook: i32,
    cook_total: i32,
    /// Experience of the smelted items not yet awarded (`recipesUsed`).
    xp: f32,
}

impl BlockEntity {
    fn new(kind: BeKind) -> Self {
        let n = if matches!(kind, BeKind::Furnace(_)) { 3 } else { 27 };
        Self {
            kind,
            items: vec![ItemStack::EMPTY; n],
            viewers: HashSet::new(),
            loot: None,
            loot_seed: 0,
            lock: None,
            custom_name: None,
            lit: 0,
            lit_total: 0,
            cook: 0,
            cook_total: 0,
            xp: 0.0,
        }
    }
}

impl Instance {
    /// The block entity a block state has, by class.
    fn be_kind(&self, s: BlockState) -> Option<BeKind> {
        if self.is_class(s, "ChestBlock") {
            Some(BeKind::Chest)
        } else if self.is_class(s, "BarrelBlock") {
            Some(BeKind::Barrel)
        } else if self.is_class(s, "ShulkerBoxBlock") {
            Some(BeKind::Shulker)
        } else if self.is_class(s, "BlastFurnaceBlock") {
            Some(BeKind::Furnace(CookKind::Blasting))
        } else if self.is_class(s, "SmokerBlock") {
            Some(BeKind::Furnace(CookKind::Smoking))
        } else if self.is_class(s, "FurnaceBlock") {
            Some(BeKind::Furnace(CookKind::Smelting))
        } else {
            None
        }
    }

    /// The block entity at `pos`, made on first use (from the map's data if it has one).
    fn container_at(&mut self, pos: BlockPos) -> Option<&mut BlockEntity> {
        let kind = self.be_kind(self.block_at(pos))?;
        if !self.block_entities.contains_key(&pos) {
            let be = self.template_block_entity(pos, kind);
            self.block_entities.insert(pos, be);
        }
        self.block_entities.get_mut(&pos)
    }

    /// Items, loot table and name of a container stored with the map.
    fn template_block_entity(&self, pos: BlockPos, kind: BeKind) -> BlockEntity {
        let mut be = BlockEntity::new(kind);
        let cp = mc_types::ChunkPos::new(pos.x >> 4, pos.z >> 4);
        let Some(chunk) = self.world.chunk(cp) else {
            return be;
        };
        let Some(raw) = chunk
            .block_entities
            .iter()
            .find(|b| b.x == pos.x && b.y == pos.y && b.z == pos.z)
        else {
            return be;
        };
        let d = &raw.data;
        if let Some(list) = d.get_list("Items") {
            for c in list.compounds() {
                let slot = c.get_i32("Slot").unwrap_or(0) as usize;
                if let Some(s) = self.stack_from_nbt(c)
                    && slot < be.items.len()
                {
                    be.items[slot] = s;
                }
            }
        }
        be.loot = d.get_str("LootTable").map(str::to_owned);
        be.loot_seed = d.get_i64("LootTableSeed").unwrap_or(0);
        be.lock = d.get_compound("lock").cloned();
        be.custom_name = d
            .get_str("CustomName")
            .map(|n| mc_text::Component::text(n.trim_matches('"')));
        be
    }

    /// An item stack from disk NBT (`id`, `count`/`Count`; components beyond the basics
    /// come with the item codec).
    fn stack_from_nbt(&self, c: &Compound) -> Option<ItemStack> {
        let id = self.globals.items.get(c.get_str("id")?)?;
        let count = c.get_i32("count").or_else(|| c.get_i32("Count")).unwrap_or(1);
        Some(ItemStack::new(id, count))
    }

    fn redstone_conductor(&self, p: BlockPos) -> bool {
        self.maps.blocks.info(self.block_at(p)).redstone_conductor
    }

    /// The other half of a double chest and which half comes first (`ChestType.RIGHT`).
    fn chest_halves(&self, pos: BlockPos) -> Vec<BlockPos> {
        let st = self.st(self.block_at(pos));
        let Some(facing) = st.get("facing").and_then(Dir::parse) else {
            return vec![pos];
        };
        let other = match st.get("type") {
            Some("left") => Some(off(pos, facing.cw())),
            Some("right") => Some(off(pos, facing.ccw())),
            _ => None,
        };
        match other {
            Some(o) if self.st(self.block_at(o)).name == st.name => {
                if st.get("type") == Some("right") {
                    vec![pos, o]
                } else {
                    vec![o, pos]
                }
            }
            _ => vec![pos],
        }
    }

    /// `useWithoutItem` of container blocks and crafting tables. Returns true if used.
    pub(super) fn use_container(&mut self, i: usize, hand: i32, pos: BlockPos) -> bool {
        let p = &self.players[i];
        let has_items =
            !p.inventory.selected_item().is_empty() || !p.inventory.items[crate::menu::OFFHAND].is_empty();
        if hand != 0 || (p.sneaking && has_items) {
            return false;
        }
        let spectator = p.game_mode == 3;
        let s = self.block_at(pos);
        let name = self.maps.blocks.block_of(s).name.clone();
        if self.open_station(i, pos, &name) {
            return true;
        }
        if name == "minecraft:crafting_table" {
            if !spectator {
                self.open_menu(
                    i,
                    MenuKind::Crafting,
                    MenuSource::Station(pos),
                    "container.crafting",
                );
            }
            return true;
        }
        if name == "minecraft:ender_chest" {
            if !self.redstone_conductor(off(pos, Dir::Up)) && !spectator {
                self.open_menu(
                    i,
                    MenuKind::Chest { rows: 3 },
                    MenuSource::Ender,
                    "container.enderchest",
                );
                self.ender_viewers_changed(pos, 1);
                self.players[i].ender_at = Some(pos);
            }
            return true;
        }
        let Some(kind) = self.be_kind(s) else { return false };
        // `RandomizableContainerBlockEntity.createMenu`: spectators cannot roll the loot.
        if spectator && self.container_at(pos).is_some_and(|be| be.loot.is_some()) {
            return true;
        }
        match kind {
            BeKind::Chest => {
                let halves = self.chest_halves(pos);
                if halves.iter().any(|h| self.redstone_conductor(off(*h, Dir::Up))) {
                    return true;
                }
                let (rows, title) = if halves.len() == 2 {
                    (6, "container.chestDouble")
                } else {
                    (3, "container.chest")
                };
                self.open_menu(i, MenuKind::Chest { rows }, MenuSource::Blocks(halves), title);
            }
            BeKind::Barrel => self.open_menu(
                i,
                MenuKind::Chest { rows: 3 },
                MenuSource::Blocks(vec![pos]),
                "container.barrel",
            ),
            BeKind::Shulker => {
                if !self.shulker_can_open(pos, s) {
                    return true;
                }
                self.open_menu(
                    i,
                    MenuKind::ShulkerBox,
                    MenuSource::Blocks(vec![pos]),
                    "container.shulkerBox",
                );
            }
            BeKind::Furnace(k) => {
                let title = match k {
                    CookKind::Blasting => "container.blast_furnace",
                    CookKind::Smoking => "container.smoker",
                    _ => "container.furnace",
                };
                self.open_menu(i, MenuKind::Furnace(k), MenuSource::Blocks(vec![pos]), title);
            }
        }
        true
    }

    /// `ShulkerBoxBlock.canOpen`: the lid needs half a block of free space.
    fn shulker_can_open(&self, pos: BlockPos, s: BlockState) -> bool {
        if self
            .block_entities
            .get(&pos)
            .is_some_and(|b| !b.viewers.is_empty())
        {
            return true;
        }
        let facing = self.st(s).get("facing").and_then(Dir::parse).unwrap_or(Dir::Up);
        let v = facing.v();
        let n = off(pos, facing);
        let t = &self.maps.blocks;
        // The lid's sweep inside the neighbour: half a block from the shared face.
        let mut area = [0.0f64, 0.0, 0.0, 1.0, 1.0, 1.0];
        for k in 0..3 {
            if v[k] > 0 {
                area[k + 3] = 0.5;
            } else if v[k] < 0 {
                area[k] = 0.5;
            }
        }
        let area = crate::physics::inflate(area, -1.0E-6, -1.0E-6, -1.0E-6);
        !t.shapes[t.info(self.block_at(n)).collision as usize]
            .iter()
            .any(|b| crate::physics::intersects(b, &area))
    }

    /// `ServerPlayer.openMenu`: closes what is open, makes the menu, sends the screen and
    /// its contents, counts the viewer.
    pub fn open_menu(&mut self, i: usize, kind: MenuKind, source: MenuSource, title_key: &str) {
        if self.players[i].open_menu.is_some() {
            let id = self.players[i].open_menu.as_ref().map(|m| m.id).unwrap_or(0);
            self.players[i].send(&ContainerCloseOut(id));
            self.close_menu(i, id);
        }
        let g = self.globals.clone();
        // Containers: unpack loot, count the viewer, read the contents.
        let mut items = Vec::new();
        let mut custom: Option<mc_text::Component> = None;
        let viewer = self.players[i].uuid();
        if let MenuSource::Blocks(list) = &source {
            for &pos in list {
                if self.container_at(pos).is_some() {
                    self.unpack_loot(pos);
                }
                if let Some(be) = self.container_at(pos) {
                    custom = custom.or(be.custom_name.clone());
                    items.extend(be.items.iter().cloned());
                }
            }
            // `ContainerOpenersCounter`: spectators look without moving the lid.
            if self.players[i].game_mode != 3 {
                for &pos in list {
                    self.viewer_changed(pos, viewer, true);
                }
            }
        } else if source == MenuSource::Ender {
            items = self.players[i].carry.ender.clone();
        }
        let expected_block = match &source {
            MenuSource::Blocks(list) => list
                .first()
                .map(|p| self.maps.blocks.block_of(self.block_at(*p)).name.clone()),
            MenuSource::Station(p) => Some(self.maps.blocks.block_of(self.block_at(*p)).name.clone()),
            MenuSource::Ender => Some("minecraft:ender_chest".to_owned()),
            MenuSource::None => None,
        };
        // Furnace data must be in the first full-state packet, not a tick later.
        let furnace_data = match &source {
            MenuSource::Blocks(list) => list
                .first()
                .and_then(|pos| self.block_entities.get(pos))
                .filter(|be| matches!(be.kind, BeKind::Furnace(_)))
                .map(|be| vec![be.lit, be.lit_total, be.cook, be.cook_total]),
            _ => None,
        };
        let p = &mut self.players[i];
        p.menu_generation = p.menu_generation.wrapping_add(1);
        let id = p.next_menu_id;
        p.next_menu_id = p.next_menu_id % 100 + 1;
        let mut menu = Menu::new(id, kind, p.carry.version >= ProtocolVersion::V768);
        if matches!(kind, MenuKind::Crafting | MenuKind::Furnace(_)) {
            menu = menu.with_recipes(g.recipes.clone());
        }
        if !items.is_empty() {
            menu.boxed = items;
            menu.boxed.resize(
                menu.boxed.len().max(match kind {
                    MenuKind::Chest { rows } => rows as usize * 9,
                    MenuKind::ShulkerBox => 27,
                    MenuKind::Furnace(_) => 3,
                    _ => 0,
                }),
                ItemStack::EMPTY,
            );
        }
        menu.source = source;
        menu.expected_block = expected_block;
        if let Some(data) = furnace_data {
            menu.data = data;
        }
        let v = p.carry.version;
        let title = custom
            .unwrap_or_else(|| mc_text::Component::translatable(title_key, vec![]))
            .to_nbt(v.number());
        let menu_id = g.ids[&v].menus.get(kind.menu_type()).copied().unwrap_or(0);
        p.send(&OpenScreen {
            container_id: id,
            menu: menu_id,
            title,
        });
        let mut out = Vec::new();
        menu.full_state(&p.inventory, &mut out);
        p.open_menu = Some(menu);
        Self::send_syncs(&g, &self.players[i], out);
    }

    /// Opens a virtual chest menu (no backing block entity) with explicit title component and items.
    pub fn open_custom_chest(
        &mut self,
        u: Uuid,
        rows: u8,
        title: mc_text::Component,
        items: Vec<ItemStack>,
    ) -> Option<i32> {
        self.open_virtual(
            u,
            MenuKind::Chest {
                rows: rows.clamp(1, 6),
            },
            title,
            items,
            true,
        )
    }

    /// Opens a server-owned display. Client predictions are resynchronized and the
    /// synthetic slots never participate in vanilla recipes, drops, or cursor transfers.
    pub fn open_display_menu(
        &mut self,
        u: Uuid,
        rows: u8,
        title: mc_text::Component,
        items: Vec<ItemStack>,
    ) -> Option<i32> {
        self.open_virtual(
            u,
            MenuKind::Chest {
                rows: rows.clamp(1, 6),
            },
            title,
            items,
            false,
        )
    }

    /// Opens an editor: its chest slots and a copy of an inventory (`view`) in place of the
    /// player's own. Clicks work as in a chest unless a hook cancels them, but nothing in it
    /// ever reaches the real inventory, and what it throws is gone.
    pub fn open_editor_menu(
        &mut self,
        u: Uuid,
        rows: u8,
        title: mc_text::Component,
        items: Vec<ItemStack>,
        view: Inventory,
    ) -> Option<i32> {
        let kind = MenuKind::Chest {
            rows: rows.clamp(1, 6),
        };
        self.open_viewed(u, kind, title, items, true, Some(view))
    }

    /// The open editor or display with this id. The next synchronization shows the changes.
    pub fn edit_menu(&mut self, u: Uuid, id: i32) -> Option<&mut Menu> {
        let i = self.index(u)?;
        self.players[i]
            .open_menu
            .as_mut()
            .filter(|m| m.id == id && (m.view.is_some() || !m.interactive))
    }

    pub fn open_input_anvil(
        &mut self,
        u: Uuid,
        title: mc_text::Component,
        input: ItemStack,
        result: ItemStack,
    ) -> Option<i32> {
        self.open_virtual(
            u,
            MenuKind::Anvil,
            title,
            vec![input, ItemStack::EMPTY, result],
            false,
        )
    }

    pub fn menu_id(&self, u: Uuid) -> Option<i32> {
        Some(self.players[self.index(u)?].open_menu.as_ref()?.id)
    }

    /// Monotonic identity independent of the small wire container id (which wraps at 100).
    pub fn menu_generation(&self, u: Uuid) -> Option<u64> {
        Some(self.players[self.index(u)?].menu_generation)
    }

    pub fn menu_items(&self, u: Uuid) -> Option<&[ItemStack]> {
        Some(&self.players[self.index(u)?].open_menu.as_ref()?.boxed)
    }

    pub fn menu_kind(&self, u: Uuid) -> Option<MenuKind> {
        Some(self.players[self.index(u)?].open_menu.as_ref()?.kind)
    }

    pub fn update_display_item(&mut self, u: Uuid, id: i32, slot: usize, item: ItemStack) -> bool {
        let Some(i) = self.index(u) else {
            return false;
        };
        let g = self.globals.clone();
        let p = &mut self.players[i];
        let Some(menu) = &mut p.open_menu else {
            return false;
        };
        if menu.interactive || menu.id != id {
            return false;
        }
        let Some(stack) = menu.boxed.get_mut(slot) else {
            return false;
        };
        *stack = item;
        let ip = &g.ids[&p.carry.version].items;
        let mut out = Vec::new();
        menu.broadcast_changes(&p.inventory, ip, &mut out);
        if !out.is_empty() {
            Self::send_syncs(&g, &self.players[i], out);
        }
        true
    }

    pub fn close_display(&mut self, u: Uuid, id: i32) {
        if let Some(i) = self.index(u)
            && self.menu_id(u) == Some(id)
        {
            self.players[i].send(&ContainerCloseOut(id));
            self.close_menu(i, id);
        }
    }

    /// `Player.closeInventory`: closes the open menu and returns cursor and crafting-grid items.
    pub fn close_inventory(&mut self, u: Uuid) {
        if let Some(id) = self.menu_id(u) {
            self.close_display(u, id);
        }
        if let Some(i) = self.index(u) {
            self.close_menu(i, 0);
        }
    }

    /// Swaps the player's ender chest contents (they follow the player between instances) and
    /// returns the previous ones.
    pub fn replace_ender_chest(&mut self, u: Uuid, mut items: Vec<ItemStack>) -> Vec<ItemStack> {
        let Some(i) = self.index(u) else {
            return Vec::new();
        };
        items.resize(27, ItemStack::EMPTY);
        std::mem::replace(&mut self.players[i].carry.ender, items)
    }

    fn open_virtual(
        &mut self,
        u: Uuid,
        kind: MenuKind,
        title: mc_text::Component,
        items: Vec<ItemStack>,
        interactive: bool,
    ) -> Option<i32> {
        self.open_viewed(u, kind, title, items, interactive, None)
    }

    fn open_viewed(
        &mut self,
        u: Uuid,
        kind: MenuKind,
        title: mc_text::Component,
        mut items: Vec<ItemStack>,
        interactive: bool,
        view: Option<Inventory>,
    ) -> Option<i32> {
        let i = self.index(u)?;
        if self.players[i].open_menu.is_some() {
            let old_id = self.players[i].open_menu.as_ref().map(|m| m.id).unwrap_or(0);
            self.players[i].send(&ContainerCloseOut(old_id));
            self.close_menu(i, old_id);
        }
        let g = self.globals.clone();
        let p = &mut self.players[i];
        p.menu_generation = p.menu_generation.wrapping_add(1);
        let id = p.next_menu_id;
        p.next_menu_id = p.next_menu_id % 100 + 1;
        let mut menu = Menu::new(id, kind, p.carry.version >= ProtocolVersion::V768);
        menu.interactive = interactive;
        menu.view = view;
        items.resize(menu.boxed.len(), ItemStack::EMPTY);
        menu.boxed = items;
        menu.source = MenuSource::None;
        let v = p.carry.version;
        let menu_id = g.ids[&v].menus.get(kind.menu_type()).copied().unwrap_or(0);
        p.send(&OpenScreen {
            container_id: id,
            menu: menu_id,
            title: title.to_nbt(v.number()),
        });
        let mut out = Vec::new();
        menu.full_state(&p.inventory, &mut out);
        p.open_menu = Some(menu);
        Self::send_syncs(&g, &self.players[i], out);
        Some(id)
    }

    /// Populates a container block entity at `pos` with `items` (e.g. SkyWars chest loot).
    pub fn set_container_items(&mut self, pos: BlockPos, mut items: Vec<ItemStack>) -> bool {
        let Some(be) = self.container_at(pos) else {
            return false;
        };
        be.loot = None;
        items.resize(be.items.len(), ItemStack::EMPTY);
        be.items = items;
        // A viewer's next click would write the old contents back.
        self.refresh_viewers(&[pos], None);
        true
    }

    /// A menu of a container changed: store it and refresh the other viewers.
    pub(super) fn container_menu_changed(&mut self, i: usize) {
        let Some(menu) = self.players[i].open_menu.as_ref() else {
            return;
        };
        let (source, boxed) = (menu.source.clone(), menu.boxed.clone());
        match source {
            MenuSource::None => {}
            MenuSource::Ender => self.players[i].carry.ender = boxed,
            MenuSource::Station(_) => {}
            MenuSource::Blocks(list) => {
                let mut at = 0;
                let g = self.globals.clone();
                let player_pos = self.players[i].pos;
                let mut award = 0.0f32;
                for &pos in &list {
                    if let Some(be) = self.block_entities.get_mut(&pos) {
                        let n = be.items.len();
                        let new = boxed[at..(at + n).min(boxed.len())].to_vec();
                        // `FurnaceResultSlot.checkTakeAchievements`: taking results pays out
                        // everything smelted so far.
                        if matches!(be.kind, BeKind::Furnace(_))
                            && new.len() == 3
                            && new[2].count < be.items[2].count
                            && be.xp > 0.0
                        {
                            award += std::mem::take(&mut be.xp);
                        }
                        // `AbstractFurnaceBlockEntity.setItem(0)`: a new input restarts cooking.
                        if let BeKind::Furnace(k) = be.kind
                            && !new.is_empty()
                            && !be.items[0].same_item_same_components(&new[0])
                        {
                            be.cook = 0;
                            be.cook_total = g.recipes.cooking(k, &new[0]).map(|r| r.time).unwrap_or(200);
                        }
                        be.items = new;
                        at += n;
                    }
                }
                self.refresh_viewers(&list, Some(i));
                if award > 0.0 {
                    self.award_fractional(player_pos, award);
                }
            }
        }
    }

    /// Copies the stored contents into every viewer's menu except `except`.
    fn refresh_viewers(&mut self, list: &[BlockPos], except: Option<usize>) {
        for k in 0..self.players.len() {
            if Some(k) == except {
                continue;
            }
            let Some(src) = self.players[k].open_menu.as_ref().map(|m| m.source.clone()) else {
                continue;
            };
            let MenuSource::Blocks(theirs) = src else { continue };
            if !theirs.iter().any(|p| list.contains(p)) {
                continue;
            }
            // A source without a materialized block entity has no contents to copy; its
            // menu keeps whatever slots it owns.
            if !theirs.iter().any(|p| self.block_entities.contains_key(p)) {
                continue;
            }
            let mut items = Vec::new();
            let mut data = None;
            for p in &theirs {
                if let Some(be) = self.block_entities.get(p) {
                    items.extend(be.items.iter().cloned());
                    if matches!(be.kind, BeKind::Furnace(_)) {
                        data = Some(vec![be.lit, be.lit_total, be.cook, be.cook_total]);
                    }
                }
            }
            if let Some(m) = self.players[k].open_menu.as_mut() {
                let need = m.kind.boxed_size();
                if items.len() < need {
                    items.resize(need, ItemStack::EMPTY);
                }
                if m.boxed != items {
                    m.boxed = items;
                }
                if let Some(d) = data
                    && m.data != d
                {
                    m.data = d;
                }
            }
        }
    }

    /// A container menu closed (`stopOpen`).
    pub(super) fn container_closed(&mut self, i: usize, source: &MenuSource) {
        let viewer = self.players[i].uuid();
        match source {
            MenuSource::Blocks(list) => {
                for &pos in list {
                    self.viewer_changed(pos, viewer, false);
                }
            }
            MenuSource::Ender => {
                if let Some(pos) = self.players[i].ender_at.take() {
                    self.ender_viewers_changed(pos, -1);
                }
            }
            MenuSource::Station(_) | MenuSource::None => {}
        }
    }

    /// `ContainerOpenersCounter`: the lid opens with the first viewer and closes with the
    /// last (block event, sound; barrels change their `open` state).
    fn viewer_changed(&mut self, pos: BlockPos, viewer: Uuid, open: bool) {
        let Some(be) = self.block_entities.get_mut(&pos) else {
            return;
        };
        let before = be.viewers.len();
        if open {
            be.viewers.insert(viewer);
        } else {
            be.viewers.remove(&viewer);
        }
        let after = be.viewers.len();
        let kind = be.kind;
        if before == after {
            return;
        }
        let s = self.block_at(pos);
        let name = self.maps.blocks.block_of(s).name.clone();
        let c = [pos.x as f64 + 0.5, pos.y as f64 + 0.5, pos.z as f64 + 0.5];
        let pitch = self.rng.next_f32() * 0.1 + 0.9;
        match kind {
            BeKind::Chest | BeKind::Shulker => {
                self.block_event(pos, &name, 1, after as u8);
                let first = before == 0 && after > 0;
                let last = before > 0 && after == 0;
                if first || last {
                    let shulker = kind == BeKind::Shulker;
                    let st = self.st(s);
                    // A double chest plays once, from the left half, at the middle.
                    if !shulker && st.get("type") == Some("right") {
                        return;
                    }
                    let mut at = c;
                    if !shulker
                        && st.get("type") == Some("left")
                        && let Some(f) = st.get("facing").and_then(Dir::parse)
                    {
                        let d = f.cw().v();
                        at = [c[0] + d[0] as f64 * 0.5, c[1], c[2] + d[2] as f64 * 0.5];
                    }
                    let sound = match (shulker, first) {
                        (true, true) => "minecraft:block.shulker_box.open",
                        (true, false) => "minecraft:block.shulker_box.close",
                        (false, true) => "minecraft:block.chest.open",
                        (false, false) => "minecraft:block.chest.close",
                    };
                    self.play_sound(at, sound, 4, 0.5, pitch);
                }
            }
            BeKind::Barrel => {
                let open = after > 0;
                if (before == 0) == open || after == 0 {
                    if let Some(next) = self.with_prop(s, "open", &open.to_string()) {
                        self.set_block(pos, next);
                    }
                    let f = self
                        .st(s)
                        .get("facing")
                        .and_then(Dir::parse)
                        .unwrap_or(Dir::Up)
                        .v();
                    let at = [
                        c[0] + f[0] as f64 * 0.5,
                        c[1] + f[1] as f64 * 0.5,
                        c[2] + f[2] as f64 * 0.5,
                    ];
                    let sound = if open {
                        "minecraft:block.barrel.open"
                    } else {
                        "minecraft:block.barrel.close"
                    };
                    self.play_sound(at, sound, 4, 0.5, pitch);
                }
            }
            BeKind::Furnace(_) => {}
        }
    }

    fn ender_viewers_changed(&mut self, pos: BlockPos, delta: i32) {
        let n = self.ender_viewers.entry(pos).or_insert(0);
        let before = *n;
        *n = (*n + delta).max(0);
        let after = *n;
        if after == 0 {
            self.ender_viewers.remove(&pos);
        }
        self.block_event(pos, "minecraft:ender_chest", 1, after as u8);
        let c = [pos.x as f64 + 0.5, pos.y as f64 + 0.5, pos.z as f64 + 0.5];
        let pitch = self.rng.next_f32() * 0.1 + 0.9;
        if before == 0 && after > 0 {
            self.play_sound(c, "minecraft:block.ender_chest.open", 4, 0.5, pitch);
        } else if before > 0 && after == 0 {
            self.play_sound(c, "minecraft:block.ender_chest.close", 4, 0.5, pitch);
        }
    }

    fn block_event(&self, pos: BlockPos, block: &str, action: u8, param: u8) {
        for o in &self.players {
            let d2: f64 = (0..3)
                .map(|k| (o.pos[k] - [pos.x, pos.y, pos.z][k] as f64).powi(2))
                .sum();
            if d2 > 64.0 * 64.0 {
                continue;
            }
            let id = self.globals.ids[&o.carry.version]
                .block_ids
                .get(block)
                .copied()
                .unwrap_or(0);
            o.send(&BlockEvent {
                pos,
                action,
                param,
                block: id,
            });
        }
    }

    /// `RandomizableContainer.unpackLootTable`.
    fn unpack_loot(&mut self, pos: BlockPos) {
        // Use the existing block entity when present (it may have been materialized from the
        // template before the block was removed); otherwise try to create it from the block.
        if !self.block_entities.contains_key(&pos) && self.container_at(pos).is_none() {
            return;
        }
        let Some(id) = self.block_entities.get_mut(&pos).and_then(|be| {
            let id = be.loot.take();
            if id.is_some() {
                be.loot_seed = 0;
            }
            id
        }) else {
            return;
        };
        let g = self.globals.clone();
        let Some(table) = g.loot.get(&id) else { return };
        let tag = |item: &str, tag: &str| g.combat.item_in_tag(item, tag);
        let none = |_: i32, _: i32, _: i32| None;
        let cx = vanilla_loot::Context {
            tool: None,
            block: None,
            explosion_radius: None,
            // `RandomizableContainer.unpackLootTable` only sets `THIS_ENTITY` for an opening
            // player; the container loot tables only test that it exists.
            this_entity: Some(vanilla_loot::EntityCtx::default()),
            item_in_tag: &tag,
            block_at: &none,
            attacker: None,
            direct_attacker: None,
            killed_by_player: false,
            damage_source: None,
            biome: None,
        };
        let drops = g.loot.roll(table, &cx, &mut super::drops::LootRng(&mut self.rng));
        let mut stacks: Vec<ItemStack> = drops.into_iter().filter_map(|d| self.loot_stack(&d)).collect();
        let be = self.block_entities.get(&pos).cloned();
        let Some(mut be) = be else { return };
        // `LootTable.fill`: shuffled free slots, stacks split to spread them out.
        let mut slots: Vec<usize> = (0..be.items.len()).filter(|&k| be.items[k].is_empty()).collect();
        for k in (1..slots.len()).rev() {
            let j = self.rng.next_int(k as i32 + 1) as usize;
            slots.swap(k, j);
        }
        let mut split: Vec<ItemStack> = Vec::new();
        stacks.retain(|s| {
            if s.count > 1 {
                split.push(s.clone());
                false
            } else {
                !s.is_empty()
            }
        });
        while slots.len() as i64 - stacks.len() as i64 - split.len() as i64 > 0 && !split.is_empty() {
            let k = self.rng.next_int(split.len() as i32) as usize;
            let mut s = split.remove(k);
            let n = 1 + self.rng.next_int((s.count / 2).max(1));
            let part = s.split(n.min(s.count - 1).max(1));
            if s.count > 1 && self.rng.next_int(2) == 0 {
                split.push(s);
            } else {
                stacks.push(s);
            }
            if part.count > 1 && self.rng.next_int(2) == 0 {
                split.push(part);
            } else {
                stacks.push(part);
            }
        }
        stacks.extend(split);
        for k in (1..stacks.len()).rev() {
            let j = self.rng.next_int(k as i32 + 1) as usize;
            stacks.swap(k, j);
        }
        for s in stacks {
            let Some(slot) = slots.pop() else { break };
            be.items[slot] = s;
        }
        self.block_entities.insert(pos, be);
    }

    /// The block entity is gone with its block: containers spill (`Containers.dropContents`),
    /// viewers' menus close.
    pub(super) fn block_entity_removed(&mut self, pos: BlockPos, old: BlockState, new: BlockState) {
        let Some(kind) = self.be_kind(old) else { return };
        if self.be_kind(new) == Some(kind) {
            return;
        }
        // Block entities are materialized lazily on open; a container broken before anyone
        // opened it must still spill its template contents and rolled loot.
        if !self.block_entities.contains_key(&pos) {
            let be = self.template_block_entity(pos, kind);
            self.block_entities.insert(pos, be);
        }
        if let Some(be) = self.block_entities.get(&pos).cloned() {
            self.unpack_loot(pos);
            let be = self.block_entities.remove(&pos).unwrap_or(be);
            if be.xp > 0.0 {
                self.award_fractional(
                    [pos.x as f64 + 0.5, pos.y as f64 + 0.5, pos.z as f64 + 0.5],
                    be.xp,
                );
            }
            if be.kind != BeKind::Shulker {
                for s in be.items.into_iter().filter(|s| !s.is_empty()) {
                    self.spill(pos, s);
                }
            }
        }
        for k in 0..self.players.len() {
            let hit = matches!(
                self.players[k].open_menu.as_ref().map(|m| &m.source),
                Some(MenuSource::Blocks(l)) if l.contains(&pos)
            );
            if hit {
                let id = self.players[k].open_menu.as_ref().map(|m| m.id).unwrap_or(0);
                self.players[k].send(&ContainerCloseOut(id));
                self.close_menu(k, id);
            }
        }
    }

    /// `Containers.dropItemStack`: random spot in the block, random stack sizes.
    fn spill(&mut self, pos: BlockPos, mut s: ItemStack) {
        let w = 0.25 / 2.0;
        let r = 1.0 - 0.25;
        let (x, y, z) = (
            pos.x as f64 + w + self.rng.next_f64() * r,
            pos.y as f64 + self.rng.next_f64() * r,
            pos.z as f64 + w + self.rng.next_f64() * r,
        );
        while !s.is_empty() {
            let n = (self.rng.next_int(21) + 10).min(s.count);
            let part = s.split(n);
            let vel = [
                (self.rng.next_f64() - self.rng.next_f64()) * 0.11485000171139836 * 0.5,
                0.2,
                (self.rng.next_f64() - self.rng.next_f64()) * 0.11485000171139836 * 0.5,
            ];
            self.spawn_item([x, y, z], vel, part, 10);
        }
    }

    /// Shulker box drops carry their contents (`copy_components` of `minecraft:container`).
    pub(super) fn shulker_contents(&self, pos: BlockPos) -> Option<Comp> {
        let owned;
        let be = match self.block_entities.get(&pos) {
            Some(be) => be,
            None => {
                owned = self.template_block_entity(pos, BeKind::Shulker);
                &owned
            }
        };
        if be.kind != BeKind::Shulker {
            return None;
        }
        let list: Vec<(u8, ItemStack)> = be
            .items
            .iter()
            .enumerate()
            .filter(|(_, s)| !s.is_empty())
            .map(|(k, s)| (k as u8, s.clone()))
            .collect();
        (!list.is_empty()).then_some(Comp::Container(list))
    }

    /// A placed container takes the item's contents, name, lock and unresolved loot.
    pub(super) fn placed_container(&mut self, pos: BlockPos, item: &ItemStack) {
        self.placed_block_entity(pos, item);
        let name = match item.get(CompKind::CustomName) {
            Some(Comp::CustomName(c)) => Some(c.clone()),
            _ => None,
        };
        let contents = match item.get(CompKind::Container).cloned() {
            Some(Comp::Container(list)) => Some(list),
            _ => None,
        };
        let lock = match item.get(CompKind::Lock) {
            Some(Comp::Lock(c)) => Some(c.clone()),
            _ => None,
        };
        let loot = match item.get(CompKind::ContainerLoot) {
            Some(Comp::ContainerLoot { loot_table, seed }) => Some((loot_table.clone(), *seed)),
            _ => None,
        };
        if name.is_none() && contents.is_none() && lock.is_none() && loot.is_none() {
            return;
        }
        let Some(be) = self.container_at(pos) else {
            return;
        };
        if let Some(c) = name {
            be.custom_name = Some(c);
        }
        if let Some(list) = contents {
            for (k, s) in list {
                if (k as usize) < be.items.len() {
                    be.items[k as usize] = s;
                }
            }
        }
        if let Some(c) = lock {
            be.lock = Some(c);
        }
        if let Some((loot_table, seed)) = loot {
            be.loot = Some(loot_table);
            be.loot_seed = seed;
        }
    }

    /// Block entity fields of placed non-container blocks: banner patterns, beehive bees
    /// and the note block sound of a head.
    fn placed_block_entity(&mut self, pos: BlockPos, item: &ItemStack) {
        let state = self.block_at(pos);
        let Some(id) = self.maps.blocks.block_of(state).block_entity.clone() else {
            return;
        };
        let mut data = match id.as_str() {
            "minecraft:banner" => {
                let Some(Comp::BannerPatterns(layers)) = item.get(CompKind::BannerPatterns) else {
                    return;
                };
                let mut data = Compound::new();
                let patterns: List = layers
                    .iter()
                    .map(|layer| {
                        let mut tag = Compound::new();
                        tag.insert("pattern", layer.pattern.clone());
                        tag.insert("color", layer.color.as_str());
                        Tag::Compound(tag)
                    })
                    .collect();
                data.insert("patterns", patterns);
                data
            }
            "minecraft:beehive" => {
                let Some(Comp::Bees(bees)) = item.get(CompKind::Bees) else {
                    return;
                };
                let mut data = Compound::new();
                let list: List = bees
                    .iter()
                    .map(|bee| {
                        let mut tag = Compound::new();
                        tag.insert("entity_data", Tag::Compound(bee.entity_data.clone()));
                        tag.insert("min_ticks_in_hive", bee.min_ticks_in_hive);
                        tag.insert("ticks_in_hive", bee.ticks_in_hive);
                        Tag::Compound(tag)
                    })
                    .collect();
                data.insert("bees", list);
                data
            }
            "minecraft:skull" => {
                let Some(Comp::NoteBlockSound(sound)) = item.get(CompKind::NoteBlockSound) else {
                    return;
                };
                let mut data = Compound::new();
                data.insert("note_block_sound", sound.as_str());
                data
            }
            _ => return,
        };
        data.insert("id", id.as_str());
        data.insert("x", pos.x);
        data.insert("y", pos.y);
        data.insert("z", pos.z);
        self.world.set_block_entity(mc_world::chunk::BlockEntity {
            x: pos.x,
            y: pos.y,
            z: pos.z,
            id,
            data,
        });
        self.broadcast_block_entity(pos);
    }

    /// `stillValid`: menus of blocks close when the player is too far or the block changed.
    pub(super) fn check_open_containers(&mut self) {
        for k in 0..self.players.len() {
            if !self.menu_still_valid(k) {
                let id = self.players[k].open_menu.as_ref().map(|m| m.id).unwrap_or(0);
                self.players[k].send(&ContainerCloseOut(id));
                self.close_menu(k, id);
            }
        }
    }

    /// `AbstractContainerMenu.stillValid` of the open menu: its block is there, still has its
    /// contents, and is near enough. Menus without a block are always valid.
    pub(super) fn menu_still_valid(&self, k: usize) -> bool {
        let Some(m) = self.players[k].open_menu.as_ref() else {
            return true;
        };
        let pos = match &m.source {
            MenuSource::Blocks(l) => {
                if l.iter().any(|p| !self.block_entities.contains_key(p)) {
                    return false;
                }
                l.first().copied()
            }
            MenuSource::Station(p) => Some(*p),
            MenuSource::Ender => self.players[k].ender_at,
            MenuSource::None => None,
        };
        let Some(pos) = pos else { return true };
        let changed = m.expected_block.as_deref().is_some_and(|want| {
            !self.menu_block_valid(pos, want)
                || matches!(&m.source, MenuSource::Blocks(l)
                    if l.iter().any(|p| !self.menu_block_valid(*p, want)))
        });
        !changed && self.near_block(k, pos)
    }

    /// `isWithinBlockInteractionRange(pos, 4.0)`.
    pub(super) fn near_block(&self, k: usize, pos: BlockPos) -> bool {
        let p = &self.players[k];
        let range = p.living.attrs.value(self.globals.attrs.block_interaction_range) + 4.0;
        let eye = [p.pos[0], p.pos[1] + 1.62, p.pos[2]];
        let d2: f64 = (0..3)
            .map(|a| {
                let lo = [pos.x, pos.y, pos.z][a] as f64;
                (eye[a] - eye[a].clamp(lo, lo + 1.0)).powi(2)
            })
            .sum();
        d2 <= range * range
    }

    /// Closes every menu that shows a block's contents (the world is about to be reset).
    pub(super) fn close_block_menus(&mut self) {
        for k in 0..self.players.len() {
            let Some(m) = self.players.get(k).and_then(|p| p.open_menu.as_ref()) else {
                continue;
            };
            if m.source != MenuSource::None {
                let id = m.id;
                self.players[k].send(&ContainerCloseOut(id));
                self.close_menu(k, id);
            }
        }
    }

    /// The block behind a menu must still be the block that opened it.
    fn menu_block_valid(&self, pos: BlockPos, expected: &str) -> bool {
        let actual = self.maps.blocks.block_of(self.block_at(pos)).name.as_str();
        if actual == expected {
            return true;
        }
        // Anvils degrade to chipped/damaged while their menu stays valid.
        matches!(
            expected,
            "minecraft:anvil" | "minecraft:chipped_anvil" | "minecraft:damaged_anvil"
        ) && matches!(
            actual,
            "minecraft:anvil" | "minecraft:chipped_anvil" | "minecraft:damaged_anvil"
        )
    }

    // ------------------------------------------------------------ furnaces

    /// `AbstractFurnaceBlockEntity.serverTick` for every furnace (UHC).
    pub(super) fn tick_furnaces(&mut self) {
        if !self.profile.block_entity_ticks {
            return;
        }
        let g = self.globals.clone();
        let furnaces: Vec<BlockPos> = self
            .block_entities
            .iter()
            .filter(|(_, b)| matches!(b.kind, BeKind::Furnace(_)))
            .map(|(p, _)| *p)
            .collect();
        for pos in furnaces {
            let Some(mut be) = self.block_entities.remove(&pos) else {
                continue;
            };
            let BeKind::Furnace(kind) = be.kind else {
                self.block_entities.insert(pos, be);
                continue;
            };
            let was_lit = be.lit > 0;
            let before = furnace_signature(&be);
            if be.lit > 0 {
                be.lit -= 1;
            }
            let (input, fuel) = (be.items[0].clone(), be.items[1].clone());
            let recipe = (!input.is_empty())
                .then(|| g.recipes.cooking(kind, &input).cloned())
                .flatten();
            let can_burn = |be: &BlockEntity| -> bool {
                let Some(r) = &recipe else { return false };
                let out = &be.items[2];
                if out.is_empty() {
                    return true;
                }
                if out.item != r.result.0 {
                    return false;
                }
                out.count + r.result.1 <= out.max_stack_size(&g.items).min(99)
            };
            if be.lit > 0 || (!fuel.is_empty() && !input.is_empty()) {
                if be.lit <= 0 && can_burn(&be) {
                    be.lit = g.recipes.fuel(&fuel);
                    be.lit_total = be.lit;
                    if be.lit > 0 {
                        let item = be.items[1].item;
                        be.items[1].shrink(1);
                        if be.items[1].is_empty() {
                            be.items[1] = g
                                .recipes
                                .remainder(item)
                                .map(|r| ItemStack::new(r, 1))
                                .unwrap_or_default();
                        }
                    }
                }
                if be.lit > 0 && can_burn(&be) {
                    if be.cook_total == 0 {
                        be.cook_total = recipe.as_ref().map(|r| r.time).unwrap_or(200);
                    }
                    be.cook += 1;
                    if be.cook >= be.cook_total {
                        be.cook = 0;
                        be.cook_total = recipe.as_ref().map(|r| r.time).unwrap_or(200);
                        if let Some(r) = &recipe {
                            be.xp += r.experience;
                            if be.items[2].is_empty() {
                                be.items[2] = ItemStack::new(r.result.0, r.result.1);
                            } else {
                                be.items[2].grow(r.result.1);
                            }
                            be.items[0].shrink(1);
                            be.items[0] = std::mem::take(&mut be.items[0]).normalized();
                        }
                    }
                } else {
                    be.cook = 0;
                }
            } else if be.lit <= 0 && be.cook > 0 {
                be.cook = (be.cook - 2).clamp(0, be.cook_total);
            }
            if input.is_empty() || recipe.is_none() {
                be.cook_total = recipe.as_ref().map(|r| r.time).unwrap_or(0);
            }
            let lit = be.lit > 0;
            let changed = furnace_signature(&be) != before;
            self.block_entities.insert(pos, be);
            if was_lit != lit {
                let s = self.block_at(pos);
                if let Some(next) = self.with_prop(s, "lit", &lit.to_string()) {
                    self.set_block(pos, next);
                }
            }
            if changed {
                self.refresh_viewers(&[pos], None);
            }
        }
    }
}

/// The furnace fields a tick can change; idle furnaces skip viewer refreshes.
fn furnace_signature(be: &BlockEntity) -> (i32, i32, i32, i32, u32, [(u16, i32); 3]) {
    (
        be.lit,
        be.lit_total,
        be.cook,
        be.cook_total,
        be.xp.to_bits(),
        [0, 1, 2].map(|k| {
            let s = &be.items[k];
            (s.item.0, s.count)
        }),
    )
}

/// Shared PvE-free instance scaffolding for the block/container unit tests in sibling
/// modules (`tests.rs` keeps its own `Driver` private).
#[cfg(test)]
pub(super) mod test_support {
    use super::*;
    use crate::globals::Globals;
    use crate::hooks::Setup;
    use crate::maps::MapStore;
    use crate::{CarryCore, PlayerCarry, SimContext};
    use mc_proto::packets::login::GameProfile;
    use mc_types::ChunkPos;
    use mc_world::chunk::{Dimension, Template};
    use meteus_net::{OutMsg, SessionTx};
    use std::sync::{Arc, OnceLock};
    use tokio::sync::mpsc::UnboundedReceiver;

    pub fn context() -> &'static SimContext {
        static CONTEXT: OnceLock<SimContext> = OnceLock::new();
        CONTEXT.get_or_init(|| {
            let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
            let data = root.join("data");
            let sched = meteus_runtime::Scheduler::start(1, |_| {});
            sched.shutdown();
            SimContext {
                sched,
                globals: Arc::new(Globals::load(&data).unwrap()),
                maps: Arc::new(MapStore::load(&data, &root.join("content")).unwrap()),
                hub: crossbeam_channel::unbounded().0,
            }
        })
    }

    pub fn instance() -> Instance {
        let ctx = context();
        let mut setup = Setup::dev();
        setup.profile.default_game_mode = 0;
        let template = Arc::new(Template {
            name: "unit-void".into(),
            dim: Dimension::OVERWORLD,
            chunks: Arc::new(
                (-1..=1)
                    .flat_map(|x| {
                        (-1..=1).map(move |z| {
                            let pos = ChunkPos::new(x, z);
                            (pos, Arc::new(ctx.maps.void_chunk(pos, Dimension::OVERWORLD)))
                        })
                    })
                    .collect(),
            ),
            void_biome: 0,
            unknown_blocks: 0,
        });
        Instance::new(ctx, "unit", template, ([0.5, 70.0, 0.5], 0.0), &setup)
    }

    /// Attaches a protocol 774 player at `pos` with `game_mode` and an empty inventory.
    pub fn attach(
        inst: &mut Instance,
        name: &str,
        pos: [f64; 3],
        game_mode: u8,
    ) -> (Uuid, UnboundedReceiver<OutMsg>) {
        attach_as(inst, name, pos, game_mode, ProtocolVersion::V774)
    }

    /// The same with a client of `version`.
    pub fn attach_as(
        inst: &mut Instance,
        name: &str,
        pos: [f64; 3],
        game_mode: u8,
        version: ProtocolVersion,
    ) -> (Uuid, UnboundedReceiver<OutMsg>) {
        let ctx = context();
        let uuid = Uuid::from_u128(name.bytes().map(u128::from).sum::<u128>() + 10_000);
        let (tx, output) = SessionTx::channel(version);
        let core = CarryCore {
            profile: GameProfile {
                id: uuid,
                name: name.into(),
                properties: vec![],
            },
            version,
            client_info: Default::default(),
            tx,
            entity_id: ctx.globals.allocate_entity_ids(1),
            perms: 0,
        };
        inst.attach(Box::new(PlayerCarry::fresh(&core)));
        let p = inst.players.last_mut().unwrap();
        p.pos = pos;
        p.game_mode = game_mode;
        p.load_timer = 0;
        p.pending_teleport = None;
        p.view.pending.clear();
        p.view.sent.insert(ChunkPos::new(0, 0));
        (uuid, output)
    }
}

#[cfg(test)]
mod tests {
    use super::test_support;
    use super::*;
    use mc_proto::Direction;
    use mc_proto::State;
    use mc_proto::ids::PacketKind as K;
    use mc_proto::packets::{decode, split};
    use meteus_net::OutMsg;

    #[test]
    fn station_menu_keeps_boxed_slots_and_closes_when_block_changes() {
        let mut inst = test_support::instance();
        let pos = BlockPos::new(2, 70, 2);
        let anvil = inst
            .maps
            .blocks
            .state("minecraft:anvil", &[("facing".into(), "north".into())])
            .unwrap();
        inst.set_block(pos, anvil);
        let stone = inst.globals.items.get("stone").unwrap();
        test_support::attach(&mut inst, "A", [2.5, 70.0, 2.5], 0);
        test_support::attach(&mut inst, "B", [2.5, 70.0, 2.5], 0);
        assert!(inst.open_station(0, pos, "minecraft:anvil"));
        assert!(inst.open_station(1, pos, "minecraft:anvil"));
        let menu = inst.players[0].open_menu.as_ref().unwrap();
        assert_eq!(menu.source, MenuSource::Station(pos));
        assert_eq!(menu.expected_block.as_deref(), Some("minecraft:anvil"));
        assert_eq!(menu.boxed.len(), MenuKind::Anvil.boxed_size());
        // A container change and a viewer refresh for the same position must not replace
        // the station's own slots (no block entity backs an anvil).
        inst.container_menu_changed(0);
        inst.station_after_click(0);
        inst.refresh_viewers(&[pos], None);
        assert_eq!(inst.players[0].open_menu.as_ref().unwrap().boxed.len(), 3);
        assert_eq!(inst.players[1].open_menu.as_ref().unwrap().boxed.len(), 3);
        inst.players[0].open_menu.as_mut().unwrap().boxed[0] = ItemStack::new(stone, 4);
        inst.station_after_click(0);
        assert_eq!(inst.players[0].open_menu.as_ref().unwrap().boxed[0].count, 4);
        // Replacing the block closes both menus on the next validity check.
        inst.set_block(pos, BlockState::AIR);
        inst.check_open_containers();
        assert!(inst.players[0].open_menu.is_none());
        assert!(inst.players[1].open_menu.is_none());
    }

    #[test]
    fn furnace_menu_sends_current_data_before_the_first_tick() {
        let mut inst = test_support::instance();
        let pos = BlockPos::new(0, 70, 0);
        let furnace = inst
            .maps
            .blocks
            .state(
                "minecraft:furnace",
                &[("facing".into(), "north".into()), ("lit".into(), "true".into())],
            )
            .unwrap();
        inst.set_block(pos, furnace);
        {
            let be = inst.container_at(pos).expect("furnace block entity");
            be.lit = 7;
            be.lit_total = 100;
            be.cook = 3;
            be.cook_total = 200;
        }
        let (_u, mut rx) = test_support::attach(&mut inst, "F", [0.5, 70.0, 0.5], 0);
        inst.open_menu(
            0,
            MenuKind::Furnace(CookKind::Smelting),
            MenuSource::Blocks(vec![pos]),
            "container.furnace",
        );
        let menu = inst.players[0].open_menu.as_ref().unwrap();
        assert_eq!(menu.data, vec![7, 100, 3, 200]);
        let menu_id = menu.id;
        let mut data_packets = Vec::new();
        while let Ok(msg) = rx.try_recv() {
            match msg {
                OutMsg::Body(body) => {
                    let (kind, reader) =
                        split(&body, ProtocolVersion::V774, State::Play, Direction::Clientbound).unwrap();
                    if kind == K::PlayClientboundContainerSetData {
                        let packet: mc_proto::packets::inventory::ContainerSetData =
                            decode(reader, ProtocolVersion::V774).unwrap();
                        data_packets.push((packet.container_id, packet.id, packet.value));
                    }
                }
                OutMsg::Flush => {}
                OutMsg::Close(_) => panic!("unit player disconnected"),
            }
        }
        assert!(
            data_packets.contains(&(menu_id, 0, 7)),
            "initial furnace data must be in the first packets: {data_packets:?}"
        );
        assert!(data_packets.contains(&(menu_id, 2, 3)));
        assert!(data_packets.contains(&(menu_id, 3, 200)));
    }

    #[test]
    fn a_reset_empties_filled_chests_and_closing_returns_the_cursor() {
        let mut inst = test_support::instance();
        let (u, _rx) = test_support::attach(&mut inst, "Looter", [4.5, 70.0, 4.5], 0);
        let i = inst.index(u).unwrap();
        let stone = inst.globals.items.get("stone").unwrap();
        // A chest filled without any block change in its chunk since the last reset.
        let pos = BlockPos::new(20, 70, 4);
        let chest = inst.maps.blocks.state("minecraft:chest", &[]).unwrap();
        inst.set_block(pos, chest);
        inst.container_at(pos).unwrap().items[0] = ItemStack::new(stone, 9);
        let cp = mc_types::ChunkPos::new(1, 0);
        let chunk = inst.world.chunks[&cp].clone();
        let mut template = (*inst.template).clone();
        let mut chunks = (*template.chunks).clone();
        chunks.insert(cp, chunk);
        template.chunks = std::sync::Arc::new(chunks);
        inst.template = std::sync::Arc::new(template);
        assert_eq!(inst.reset_sections_to_template(), 0);
        assert!(inst.block_entities.is_empty());

        inst.players[i].inv_menu.carried = ItemStack::new(stone, 3);
        inst.close_inventory(u);
        let held: i32 = inst.inventory(u).unwrap().items.iter().map(|s| s.count).sum();
        assert_eq!(held, 3);

        let old = inst.replace_ender_chest(u, vec![ItemStack::new(stone, 2)]);
        assert!(old.iter().all(ItemStack::is_empty));
        let old = inst.replace_ender_chest(u, Vec::new());
        assert_eq!((old.len(), old[0].count), (27, 2));
    }

    /// Games decide about drinks and buckets before anything changes.
    #[test]
    fn consume_and_bucket_events_can_cancel_or_take_the_container() {
        use crate::hooks::Registry;
        let mut inst = test_support::instance();
        let (u, _rx) = test_support::attach(&mut inst, "Drinker", [4.5, 70.0, 4.5], 0);
        let i = inst.index(u).unwrap();
        let mut reg = Registry::default();
        reg.hooks.item_consume.on(|_, ev| ev.cancelled = true);
        reg.hooks.bucket_use.on(|_, ev| {
            ev.cancelled = ev.pos.x == 4;
            ev.keep_bucket = false;
        });
        inst.registry = std::sync::Arc::new(reg);

        let apple = inst.globals.items.get("golden_apple").unwrap();
        inst.players[i].inventory.items[0] = ItemStack::new(apple, 1);
        inst.players[i].inventory.selected = 0;
        assert!(inst.start_using(i, 0));
        for _ in 0..40 {
            inst.tick_using();
        }
        assert_eq!(inst.players[i].inventory.items[0].count, 1);
        assert!(!inst.has_effect(u, "minecraft:absorption"));

        let water = inst.globals.items.get("water_bucket").unwrap();
        let stone = inst.maps.blocks.state("minecraft:stone", &[]).unwrap();
        for (x, placed) in [(4, false), (6, true)] {
            inst.set_block(BlockPos::new(x, 68, 4), stone);
            inst.players[i].pos = [f64::from(x) + 0.5, 70.0, 4.5];
            inst.players[i].pitch = 90.0;
            inst.players[i].inventory.items[0] = ItemStack::new(water, 1);
            assert!(inst.use_bucket(i, 0));
            let wet = inst.block_at(BlockPos::new(x, 69, 4)) != BlockState::AIR;
            assert_eq!(wet, placed, "x={x}");
            assert_eq!(inst.players[i].inventory.items[0].is_empty(), placed);
        }
    }

    #[test]
    fn placed_shulker_box_drops_with_name_and_contents() {
        let mut inst = test_support::instance();
        let pos = BlockPos::new(4, 70, 4);
        let shulker = inst
            .maps
            .blocks
            .state("minecraft:shulker_box", &[("facing".into(), "north".into())])
            .unwrap();
        inst.set_block(pos, shulker);
        let item_id = inst.globals.items.get("shulker_box").unwrap();
        let stone = inst.globals.items.get("stone").unwrap();
        let item = ItemStack::new(item_id, 1)
            .with(Comp::CustomName(mc_text::Component::text("Named")))
            .with(Comp::Container(vec![(0u8, ItemStack::new(stone, 5))]));
        inst.placed_container(pos, &item);
        let be = inst.block_entities.get(&pos).expect("shulker block entity");
        assert_eq!(be.custom_name, Some(mc_text::Component::text("Named")));
        assert_eq!(be.items[0].item, stone);
        assert_eq!(be.items[0].count, 5);
        let drops = inst.block_drops(pos, shulker, Some(&ItemStack::EMPTY), true, None);
        assert_eq!(drops.len(), 1);
        let drop = &drops[0];
        assert_eq!(drop.item, item_id);
        assert_eq!(
            drop.get(CompKind::CustomName),
            Some(&Comp::CustomName(mc_text::Component::text("Named")))
        );
        match drop.get(CompKind::Container) {
            Some(Comp::Container(list)) => {
                assert_eq!(list.len(), 1);
                assert_eq!(list[0].0, 0);
                assert_eq!(list[0].1.item, stone);
                assert_eq!(list[0].1.count, 5);
            }
            other => panic!("missing container component: {other:?}"),
        }
    }

    #[test]
    fn furnace_signature_tracks_only_tick_changes() {
        let mut be = BlockEntity::new(BeKind::Furnace(CookKind::Smelting));
        let idle = be.clone();
        assert_eq!(furnace_signature(&be), furnace_signature(&idle));
        be.cook += 1;
        assert_ne!(furnace_signature(&be), furnace_signature(&idle));
        be.cook = 0;
        be.lit = 1;
        assert_ne!(furnace_signature(&be), furnace_signature(&idle));
    }

    #[test]
    fn placed_banner_keeps_patterns_on_drop() {
        use crate::item::BannerPatternLayer;
        let mut inst = test_support::instance();
        let pos = BlockPos::new(3, 70, 3);
        let banner = inst
            .maps
            .blocks
            .state("minecraft:white_banner", &[("rotation".into(), "0".into())])
            .unwrap();
        inst.set_block(pos, banner);
        let item_id = inst.globals.items.get("white_banner").unwrap();
        let layers = vec![
            BannerPatternLayer {
                pattern: Tag::String("minecraft:stripe_top".into()),
                color: "red".into(),
            },
            BannerPatternLayer {
                pattern: Tag::String("minecraft:creeper".into()),
                color: "black".into(),
            },
        ];
        let item = ItemStack::new(item_id, 1).with(Comp::BannerPatterns(layers.clone()));
        inst.placed_container(pos, &item);
        let be = inst
            .world
            .block_entity(pos.x, pos.y, pos.z)
            .expect("banner block entity");
        let patterns = be.data.get_list("patterns").expect("patterns list");
        let first = patterns.compounds().next().expect("first pattern");
        assert_eq!(first.get_str("pattern"), Some("minecraft:stripe_top"));
        assert_eq!(first.get_str("color"), Some("red"));
        let drops = inst.block_drops(pos, banner, Some(&ItemStack::EMPTY), true, None);
        assert_eq!(drops.len(), 1);
        assert_eq!(drops[0].item, item_id);
        assert_eq!(
            drops[0].get(CompKind::BannerPatterns),
            Some(&Comp::BannerPatterns(layers))
        );
    }

    #[test]
    fn placed_beehive_keeps_bees_and_honey_level_on_drop() {
        use crate::item::Bee;
        let mut inst = test_support::instance();
        let pos = BlockPos::new(5, 70, 5);
        let hive = inst
            .maps
            .blocks
            .state(
                "minecraft:beehive",
                &[
                    ("facing".into(), "north".into()),
                    ("honey_level".into(), "3".into()),
                ],
            )
            .unwrap();
        inst.set_block(pos, hive);
        let item_id = inst.globals.items.get("beehive").unwrap();
        let mut entity_data = Compound::new();
        entity_data.insert("id", "minecraft:bee");
        entity_data.insert("Health", 10.0f32);
        let bees = vec![Bee {
            entity_data,
            ticks_in_hive: 10,
            min_ticks_in_hive: 60,
        }];
        let item = ItemStack::new(item_id, 1).with(Comp::Bees(bees.clone()));
        inst.placed_container(pos, &item);
        let be = inst
            .world
            .block_entity(pos.x, pos.y, pos.z)
            .expect("beehive block entity");
        let list = be.data.get_list("bees").expect("bees list");
        let first = list.compounds().next().expect("first bee");
        let data = first.get_compound("entity_data").expect("entity_data");
        assert_eq!(data.get_str("id"), Some("minecraft:bee"));
        assert_eq!(first.get_i32("ticks_in_hive"), Some(10));
        assert_eq!(first.get_i32("min_ticks_in_hive"), Some(60));

        let axe = inst.globals.items.get("iron_axe").unwrap();
        let tool = ItemStack::new(axe, 1).with(Comp::Enchantments(vec![("minecraft:silk_touch".into(), 1)]));
        let drops = inst.block_drops(pos, hive, Some(&tool), true, None);
        assert_eq!(drops.len(), 1);
        assert_eq!(drops[0].item, item_id);
        assert_eq!(drops[0].get(CompKind::Bees), Some(&Comp::Bees(bees)));
        assert_eq!(
            drops[0].get(CompKind::BlockState),
            Some(&Comp::BlockState(vec![("honey_level".into(), "3".into())]))
        );
    }

    #[test]
    fn placed_head_keeps_note_block_sound_on_drop() {
        let mut inst = test_support::instance();
        let pos = BlockPos::new(6, 70, 6);
        let head = inst
            .maps
            .blocks
            .state("minecraft:player_head", &[("rotation".into(), "0".into())])
            .unwrap();
        inst.set_block(pos, head);
        let item_id = inst.globals.items.get("player_head").unwrap();
        let item = ItemStack::new(item_id, 1).with(Comp::NoteBlockSound("minecraft:entity.bee.loop".into()));
        inst.placed_container(pos, &item);
        let be = inst
            .world
            .block_entity(pos.x, pos.y, pos.z)
            .expect("skull block entity");
        assert_eq!(be.id, "minecraft:skull");
        assert_eq!(
            be.data.get_str("note_block_sound"),
            Some("minecraft:entity.bee.loop")
        );
        let drops = inst.block_drops(pos, head, Some(&ItemStack::EMPTY), true, None);
        assert_eq!(drops.len(), 1);
        assert_eq!(drops[0].item, item_id);
        assert_eq!(
            drops[0].get(CompKind::NoteBlockSound),
            Some(&Comp::NoteBlockSound("minecraft:entity.bee.loop".into()))
        );
    }

    #[test]
    fn placed_shulker_box_keeps_lock_and_container_loot_on_drop() {
        let mut inst = test_support::instance();
        let pos = BlockPos::new(7, 70, 7);
        let shulker = inst
            .maps
            .blocks
            .state("minecraft:shulker_box", &[("facing".into(), "north".into())])
            .unwrap();
        inst.set_block(pos, shulker);
        let item_id = inst.globals.items.get("shulker_box").unwrap();
        let mut lock = Compound::new();
        lock.insert("items", "minecraft:stone");
        let item = ItemStack::new(item_id, 1)
            .with(Comp::Lock(lock.clone()))
            .with(Comp::ContainerLoot {
                loot_table: "minecraft:chests/simple_dungeon".into(),
                seed: 42,
            });
        inst.placed_container(pos, &item);
        {
            let be = inst.block_entities.get(&pos).expect("shulker block entity");
            assert_eq!(be.lock.as_ref(), Some(&lock));
            assert_eq!(be.loot.as_deref(), Some("minecraft:chests/simple_dungeon"));
            assert_eq!(be.loot_seed, 42);
        }
        let drops = inst.block_drops(pos, shulker, Some(&ItemStack::EMPTY), true, None);
        assert_eq!(drops.len(), 1);
        assert_eq!(drops[0].item, item_id);
        assert_eq!(drops[0].get(CompKind::Lock), Some(&Comp::Lock(lock)));
        assert_eq!(
            drops[0].get(CompKind::ContainerLoot),
            Some(&Comp::ContainerLoot {
                loot_table: "minecraft:chests/simple_dungeon".into(),
                seed: 42,
            })
        );
    }

    use crate::menu::{CLICKED_OUTSIDE, OFFHAND, Sync};
    use mc_proto::packets::inventory::{ClickType, ClientStack, ContainerClick, Decoded};

    fn put(inst: &mut Instance, pos: BlockPos, name: &str) {
        let s = inst.maps.blocks.state(name, &[]).unwrap();
        assert!(inst.set_block(pos, s), "{name}");
    }

    fn item(inst: &Instance, name: &str, n: i32) -> ItemStack {
        ItemStack::new(inst.globals.items.get(name).unwrap(), n)
    }

    fn click(inst: &mut Instance, u: Uuid, slot: i16, button: i8, click: ClickType) {
        let i = inst.index(u).unwrap();
        let p = &inst.players[i];
        let menu = p.open_menu.as_ref().unwrap_or(&p.inv_menu);
        let c = ContainerClick {
            container_id: menu.id,
            state_id: menu.state_id(),
            slot,
            button,
            click,
            changed: Decoded::Known(vec![]),
            carried: Decoded::Known(ClientStack::Empty),
        };
        inst.container_click(i, &c);
    }

    /// Items of one kind in inventories, menus and on the ground (containers not counted).
    fn held(inst: &Instance, name: &str) -> i32 {
        let id = inst.globals.items.get(name).unwrap();
        let mut n = 0;
        for p in &inst.players {
            let mut all: Vec<ItemStack> = p.inventory.items.clone();
            all.extend(p.inv_menu.peek_transient());
            all.extend(p.open_menu.iter().flat_map(|m| m.peek_transient()));
            n += all.iter().filter(|s| s.item == id).map(|s| s.count).sum::<i32>();
        }
        n + inst
            .items
            .iter()
            .filter(|e| !e.removed && e.stack.item == id)
            .map(|e| e.stack.count)
            .sum::<i32>()
    }

    #[test]
    fn a_drop_hook_that_closes_the_chest_does_not_duplicate_the_thrown_stack() {
        let mut inst = test_support::instance();
        let mut reg = crate::hooks::Registry::default();
        reg.hooks.item_drop.on(|inst, ev| {
            let i = inst.index(ev.player).unwrap();
            if let Some(id) = inst.menu_id(ev.player) {
                inst.close_menu(i, id);
            }
        });
        inst.registry = std::sync::Arc::new(reg);
        let pos = BlockPos::new(2, 70, 2);
        put(&mut inst, pos, "minecraft:chest");
        let diamonds = item(&inst, "diamond", 5);
        inst.set_container_items(pos, vec![diamonds]);
        let (u, _rx) = test_support::attach(&mut inst, "A", [2.5, 71.0, 2.5], 0);
        assert!(inst.use_container(0, 0, pos));
        click(&mut inst, u, 0, 1, ClickType::Throw);
        assert!(inst.players[0].open_menu.is_none());
        assert_eq!(held(&inst, "diamond"), 5);
        assert!(inst.block_entities[&pos].items[0].is_empty());
    }

    #[test]
    fn refilled_reset_and_rebuilt_containers_do_not_leak_old_contents() {
        let mut inst = test_support::instance();
        let pos = BlockPos::new(2, 70, 2);
        put(&mut inst, pos, "minecraft:chest");
        let (u, _rx) = test_support::attach(&mut inst, "A", [2.5, 71.0, 2.5], 0);
        // Refill under a viewer: the next click must not write the old contents back.
        assert!(inst.use_container(0, 0, pos));
        let gold = item(&inst, "gold_ingot", 7);
        inst.set_container_items(pos, vec![gold]);
        click(&mut inst, u, 0, 0, ClickType::QuickMove);
        assert_eq!(held(&inst, "gold_ingot"), 7);
        assert!(inst.block_entities[&pos].items.iter().all(ItemStack::is_empty));

        // Contents gone while the menu is still open (before the tick's check): no items.
        let gold = item(&inst, "gold_ingot", 7);
        inst.set_container_items(pos, vec![gold]);
        inst.block_entities.clear();
        click(&mut inst, u, 0, 0, ClickType::QuickMove);
        assert_eq!(held(&inst, "gold_ingot"), 7);
        assert!(inst.players[0].open_menu.is_none());

        // An arena rebuilt over a used chest: a new chest there starts empty.
        let gold = item(&inst, "gold_ingot", 7);
        inst.set_container_items(pos, vec![gold]);
        inst.build_region(|place| place(pos, BlockState::AIR));
        put(&mut inst, pos, "minecraft:chest");
        assert!(inst.use_container(0, 0, pos));
        assert!(inst.players[0].open_menu.as_ref().unwrap().boxed[0].is_empty());

        // A map reset closes the menu and forgets the contents even with no edited chunk.
        inst.template = std::sync::Arc::new(mc_world::chunk::Template {
            name: "used".into(),
            dim: inst.template.dim,
            chunks: std::sync::Arc::new(inst.world.chunks.iter().map(|(p, c)| (*p, c.clone())).collect()),
            void_biome: 0,
            unknown_blocks: 0,
        });
        let gold = item(&inst, "gold_ingot", 7);
        inst.set_container_items(pos, vec![gold]);
        inst.reset_sections_to_template();
        assert!(inst.players[0].open_menu.is_none());
        assert!(inst.block_entities.is_empty());
    }

    #[test]
    fn crafting_table_menu_closes_with_its_block_and_returns_the_grid() {
        let mut inst = test_support::instance();
        let pos = BlockPos::new(2, 70, 2);
        put(&mut inst, pos, "minecraft:crafting_table");
        let (u, _rx) = test_support::attach(&mut inst, "A", [2.5, 71.0, 2.5], 0);
        assert!(inst.use_container(0, 0, pos));
        inst.players[0].inventory.items[0] = item(&inst, "diamond", 3);
        click(&mut inst, u, 37, 0, ClickType::Pickup);
        click(&mut inst, u, 1, 1, ClickType::Pickup);
        assert!(inst.players[0].inventory.items[0].is_empty());
        inst.check_open_containers();
        assert!(inst.players[0].open_menu.is_some());
        inst.set_block(pos, BlockState::AIR);
        inst.check_open_containers();
        assert!(inst.players[0].open_menu.is_none());
        assert_eq!(inst.players[0].inventory.items[0].count, 3);
    }

    #[test]
    fn leaving_with_items_on_the_cursor_and_grid_puts_them_back_before_the_leave_hook() {
        #[derive(Default)]
        struct Seen(i32);
        let mut inst = test_support::instance();
        inst.insert_resource(Seen::default());
        let mut reg = crate::hooks::Registry::default();
        reg.hooks.leave.on(|inst, ev| {
            let n = inst
                .inventory(ev.player)
                .unwrap()
                .items
                .iter()
                .map(|s| s.count)
                .sum();
            inst.resource_mut::<Seen>().unwrap().0 = n;
        });
        inst.registry = std::sync::Arc::new(reg);
        let (u, _rx) = test_support::attach(&mut inst, "A", [2.5, 71.0, 2.5], 0);
        inst.players[0].inventory.items[0] = item(&inst, "diamond", 3);
        click(&mut inst, u, 36, 0, ClickType::Pickup);
        click(&mut inst, u, 1, 1, ClickType::Pickup);
        let p = inst.remove(u, crate::hooks::LeaveReason::Disconnect).unwrap();
        assert_eq!(inst.resource::<Seen>().unwrap().0, 3);
        assert_eq!(p.inventory.items[0].count, 3);
    }

    #[test]
    fn spectators_open_chests_without_moving_the_lid_and_cannot_take() {
        let mut inst = test_support::instance();
        let pos = BlockPos::new(2, 70, 2);
        put(&mut inst, pos, "minecraft:chest");
        let diamonds = item(&inst, "diamond", 5);
        inst.set_container_items(pos, vec![diamonds]);
        let (u, _rx) = test_support::attach(&mut inst, "A", [2.5, 71.0, 2.5], 3);
        assert!(inst.use_container(0, 0, pos));
        assert!(inst.players[0].open_menu.is_some());
        assert!(inst.block_entities[&pos].viewers.is_empty());
        click(&mut inst, u, 0, 0, ClickType::QuickMove);
        assert_eq!(held(&inst, "diamond"), 0);
    }

    /// An editor works on its copy: no click, throw, close or leave moves a stack into or out
    /// of the player's inventory, and the client gets its own items back afterwards.
    #[test]
    fn an_editor_never_touches_the_real_inventory() {
        for mode in [0, 1, 3] {
            let mut inst = test_support::instance();
            let (u, _rx) = test_support::attach(&mut inst, "A", [2.5, 71.0, 2.5], mode);
            let stone = item(&inst, "stone", 7);
            inst.players[0].inventory.items[0] = stone.clone();
            let mut view = Inventory::default();
            view.items[0] = item(&inst, "diamond", 64);
            let sword = item(&inst, "netherite_sword", 1);
            let id = inst
                .open_editor_menu(u, 1, mc_text::Component::text("e"), vec![sword], view)
                .unwrap();
            // Take the sword, put it over the diamonds, throw them, shift the sword around.
            click(&mut inst, u, 0, 0, ClickType::Pickup);
            click(&mut inst, u, 9 + 27, 0, ClickType::Pickup);
            assert_eq!(inst.edit_menu(u, id).unwrap().carried.count, 64);
            assert_eq!(held(&inst, "diamond"), 0, "nothing real is on the cursor");
            click(&mut inst, u, CLICKED_OUTSIDE, 0, ClickType::Pickup);
            click(&mut inst, u, 9 + 27, 0, ClickType::QuickMove);
            click(&mut inst, u, 0, 40, ClickType::Swap);
            let menu = inst.edit_menu(u, id).unwrap();
            assert!(!menu.view.as_ref().unwrap().items[OFFHAND].is_empty());
            menu.carried = ItemStack::new(menu.view.as_ref().unwrap().items[OFFHAND].item, 1);
            assert!(inst.items.is_empty(), "a thrown editor stack is no item entity");
            inst.close_inventory(u);
            let p = &mut inst.players[0];
            assert_eq!(p.inventory.items[0], stone);
            assert_eq!(p.inventory.items.iter().filter(|s| !s.is_empty()).count(), 1);
            let ip = &inst.globals.ids[&p.carry.version].items;
            let mut out = Vec::new();
            p.inv_menu.broadcast_changes(&p.inventory, ip, &mut out);
            assert!(
                out.iter()
                    .any(|s| matches!(s, Sync::Slot { slot: 36, item, .. } if *item == stone))
            );
        }
    }

    /// Two players click at random in one shared container (and their inventories): nothing
    /// appears, nothing is lost, and both see the same contents.
    #[test]
    fn two_viewers_clicking_at_random_conserve_items() {
        let mut rng = mc_types::JavaRandom::new(11);
        for (name, slots) in [
            ("minecraft:chest", 63),
            ("minecraft:barrel", 63),
            ("minecraft:shulker_box", 63),
            ("minecraft:furnace", 39),
            ("minecraft:ender_chest", 63),
            ("minecraft:anvil", 39),
            ("minecraft:grindstone", 39),
            ("minecraft:smithing_table", 40),
        ] {
            let mut inst = test_support::instance();
            let pos = BlockPos::new(2, 70, 2);
            put(&mut inst, pos, name);
            let (a, mut ra) = test_support::attach(&mut inst, "A", [2.5, 71.0, 2.5], 0);
            let (b, mut rb) = test_support::attach(&mut inst, "B", [2.5, 71.0, 2.5], 0);
            for k in 0..2 {
                for (at, (what, n)) in [
                    ("cobblestone", 64),
                    ("ender_pearl", 9),
                    ("cobblestone", 20),
                    ("apple", 3),
                ]
                .into_iter()
                .enumerate()
                {
                    inst.players[k].inventory.items[at] = item(&inst, what, n);
                }
            }
            let total = |inst: &Instance, what: &str| {
                let id = inst.globals.items.get(what).unwrap();
                let stored: i32 = inst
                    .block_entities
                    .values()
                    .flat_map(|b| &b.items)
                    .chain(inst.players.iter().flat_map(|p| &p.carry.ender))
                    .filter(|s| s.item == id)
                    .map(|s| s.count)
                    .sum();
                stored + held(inst, what)
            };
            for step in 0..4000 {
                let k = rng.next_int_bounded(2) as usize;
                if inst.players[k].open_menu.is_none() {
                    assert!(inst.use_container(k, 0, pos), "{name}");
                } else if rng.next_int_bounded(60) == 0 {
                    let id = inst.players[k].open_menu.as_ref().unwrap().id;
                    inst.close_menu(k, id);
                }
                let (button, kind) = match rng.next_int_bounded(9) {
                    0..=2 => (rng.next_int_bounded(2), ClickType::Pickup),
                    3 | 4 => (0, ClickType::QuickMove),
                    5 => (rng.next_int_bounded(9), ClickType::Swap),
                    6 => (40, ClickType::Swap),
                    7 => (rng.next_int_bounded(6), ClickType::QuickCraft),
                    _ => (0, ClickType::PickupAll),
                };
                let slot = rng.next_int_bounded(slots) as i16;
                click(&mut inst, [a, b][k], slot, button as i8, kind);
                for what in [("cobblestone", 168), ("ender_pearl", 18), ("apple", 6)] {
                    assert_eq!(total(&inst, what.0), what.1, "{name} step {step} {kind:?} {slot}");
                }
                let shown: Vec<_> = inst
                    .players
                    .iter()
                    .filter_map(|p| p.open_menu.as_ref())
                    .filter(|m| matches!(m.source, MenuSource::Blocks(_)))
                    .map(|m| &m.boxed)
                    .collect();
                if let [x, y] = shown[..] {
                    assert_eq!(x, y);
                }
                while ra.try_recv().is_ok() {}
                while rb.try_recv().is_ok() {}
            }
        }
    }
}
