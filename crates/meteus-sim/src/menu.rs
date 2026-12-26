//! Player inventory and container menus: a port of `Inventory`, `AbstractContainerMenu`
//! (`doClick`, `moveItemStackTo`, remote-slot synchronization), `Slot`/`ArmorSlot` rules and
//! the `quickMoveStack` of `InventoryMenu` and `ChestMenu`, with Paper's click handling
//! (`ServerGamePacketListenerImpl.handleContainerClick`) around it.
//!
//! Container menus beyond chests: `CraftingMenu` (3x3 and the inventory's 2x2 with
//! `ResultSlot`: taking the result uses up one of each ingredient and leaves buckets and
//! bottles behind), `ShulkerBoxMenu` (no shulker boxes inside), `AbstractFurnaceMenu`
//! (fuel slot, result slot, the four progress values as `container_set_data`).

use crate::item::{Comp, CompKind, ItemProtocol, ItemStack};
use crate::recipes::{CookKind, Recipes};
use mc_data::items::{EquipSlot, ItemTable};
use mc_proto::packets::inventory::{ClickType, ClientStack, ContainerClick, Decoded};
use std::sync::Arc;

/// `Container.MAX_STACK`.
pub const MAX_STACK: i32 = 99;
/// Inventory indices: 0-8 hotbar, 9-35 main, 36-39 armor (feet, legs, chest, head), 40 offhand.
pub const INV_SIZE: usize = 41;
pub const OFFHAND: usize = 40;
/// `AbstractContainerMenu.SLOT_CLICKED_OUTSIDE`.
pub const CLICKED_OUTSIDE: i16 = -999;

/// `net.minecraft.world.entity.player.Inventory` (the parts the server uses).
#[derive(Clone, Debug)]
pub struct Inventory {
    pub items: Vec<ItemStack>,
    pub selected: usize,
}

impl Default for Inventory {
    fn default() -> Self {
        Self {
            items: vec![ItemStack::EMPTY; INV_SIZE],
            selected: 0,
        }
    }
}

fn is_damaged(s: &ItemStack, t: &ItemTable) -> bool {
    s.max_damage(t) > 0 && matches!(s.get(CompKind::Damage), Some(Comp::Damage(d)) if *d > 0)
}

impl Inventory {
    pub fn selected_item(&self) -> &ItemStack {
        &self.items[self.selected]
    }

    fn max_for(&self, s: &ItemStack, t: &ItemTable) -> i32 {
        MAX_STACK.min(s.max_stack_size(t))
    }

    fn has_space_for(&self, dest: &ItemStack, s: &ItemStack, t: &ItemTable) -> bool {
        !dest.is_empty()
            && dest.same_item_same_components(s)
            && dest.is_stackable(t)
            && dest.count < self.max_for(dest, t)
    }

    /// `getSlotWithRemainingSpace`: selected slot, then offhand, then 0..36.
    pub fn slot_with_space(&self, s: &ItemStack, t: &ItemTable) -> Option<usize> {
        if self.has_space_for(&self.items[self.selected], s, t) {
            return Some(self.selected);
        }
        if self.has_space_for(&self.items[OFFHAND], s, t) {
            return Some(OFFHAND);
        }
        (0..36).find(|&i| self.has_space_for(&self.items[i], s, t))
    }

    /// `getFreeSlot`: first empty of the 36 main slots.
    pub fn free_slot(&self) -> Option<usize> {
        (0..36).find(|&i| self.items[i].is_empty())
    }

    /// `addResource(slot, stack)`: returns how many of `s` did not fit.
    fn add_resource_at(&mut self, slot: usize, s: &ItemStack, t: &ItemTable) -> i32 {
        let cur = &self.items[slot];
        let (max, have) = if cur.is_empty() {
            (self.max_for(s, t), 0)
        } else {
            (self.max_for(cur, t), cur.count)
        };
        let n = s.count.min(max - have);
        if n <= 0 {
            return s.count;
        }
        if cur.is_empty() {
            self.items[slot] = s.copy_with_count(n);
        } else {
            self.items[slot].grow(n);
        }
        s.count - n
    }

    fn add_resource(&mut self, s: &ItemStack, t: &ItemTable) -> i32 {
        match self.slot_with_space(s, t).or_else(|| self.free_slot()) {
            Some(slot) => self.add_resource_at(slot, s, t),
            None => s.count,
        }
    }

    /// `Inventory.add(slot, stack)`: moves what fits out of `s`; true if anything moved.
    pub fn add_at(&mut self, slot: Option<usize>, s: &mut ItemStack, t: &ItemTable, infinite: bool) -> bool {
        if s.is_empty() {
            return false;
        }
        if is_damaged(s, t) {
            let slot = slot.or_else(|| self.free_slot());
            return match slot {
                Some(i) => {
                    self.items[i] = std::mem::take(s).normalized();
                    true
                }
                None if infinite => {
                    *s = ItemStack::EMPTY;
                    true
                }
                None => false,
            };
        }
        let start = s.count;
        loop {
            let before = s.count;
            let left = match slot {
                None => self.add_resource(s, t),
                Some(i) => self.add_resource_at(i, s, t),
            };
            s.count = left;
            if left <= 0 || left >= before {
                break;
            }
        }
        if s.count == start && infinite {
            *s = ItemStack::EMPTY;
            return true;
        }
        let moved = s.count < start;
        if s.count <= 0 {
            *s = ItemStack::EMPTY;
        }
        moved
    }

    /// `Inventory.add(stack)`: moves what fits; true if anything moved.
    pub fn add(&mut self, s: &mut ItemStack, t: &ItemTable) -> bool {
        self.add_at(None, s, t, false)
    }

    /// `placeItemBackInInventory`: returns the inventory indices that changed and what did
    /// not fit (to drop).
    pub fn place_back(&mut self, mut s: ItemStack, t: &ItemTable) -> (Vec<usize>, Option<ItemStack>) {
        let mut changed = Vec::new();
        while !s.is_empty() {
            let Some(slot) = self.slot_with_space(&s, t).or_else(|| self.free_slot()) else {
                return (changed, Some(s));
            };
            let room = s.max_stack_size(t) - self.items[slot].count;
            let mut part = s.split(room.max(1));
            if self.add_at(Some(slot), &mut part, t, false) {
                changed.push(slot);
            }
            if !part.is_empty() {
                // Only possible for stack sizes above 99; give the rest back to the caller.
                if s.is_empty() {
                    s = part;
                } else {
                    s.grow(part.count);
                }
                return (changed, Some(s));
            }
        }
        (changed, None)
    }
}

/// What a remote (client-side) slot is known to hold (`RemoteSlot.Synchronized`).
#[derive(Clone, Debug)]
enum Remote {
    Stack(ItemStack),
    Client(ClientStack),
    Unknown,
}

impl Remote {
    fn matches(&mut self, s: &ItemStack, ip: &ItemProtocol) -> bool {
        match self {
            Remote::Stack(r) => r == s,
            Remote::Client(c) => {
                if ip.matches(c, s) {
                    *self = Remote::Stack(s.clone());
                    true
                } else {
                    false
                }
            }
            Remote::Unknown => false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuKind {
    /// `InventoryMenu` (container id 0).
    Player,
    /// `ChestMenu` (`generic_9xN`).
    Chest {
        rows: u8,
    },
    ShulkerBox,
    /// `CraftingMenu` (crafting table).
    Crafting,
    /// `FurnaceMenu`, `BlastFurnaceMenu`, `SmokerMenu`.
    Furnace(CookKind),
    /// `EnchantmentMenu`: item, lapis.
    Enchantment,
    /// `AnvilMenu`: left, right, result.
    Anvil,
    /// `GrindstoneMenu`: input, additional, result.
    Grindstone,
    /// `SmithingMenu`: template, base, addition, result.
    Smithing,
}

impl MenuKind {
    /// `minecraft:menu` registry key.
    pub fn menu_type(self) -> &'static str {
        match self {
            MenuKind::Player => "minecraft:inventory",
            MenuKind::Chest { rows } => match rows {
                1 => "minecraft:generic_9x1",
                2 => "minecraft:generic_9x2",
                3 => "minecraft:generic_9x3",
                4 => "minecraft:generic_9x4",
                5 => "minecraft:generic_9x5",
                _ => "minecraft:generic_9x6",
            },
            MenuKind::ShulkerBox => "minecraft:shulker_box",
            MenuKind::Crafting => "minecraft:crafting",
            MenuKind::Furnace(CookKind::Blasting) => "minecraft:blast_furnace",
            MenuKind::Furnace(CookKind::Smoking) => "minecraft:smoker",
            MenuKind::Furnace(_) => "minecraft:furnace",
            MenuKind::Enchantment => "minecraft:enchantment",
            MenuKind::Anvil => "minecraft:anvil",
            MenuKind::Grindstone => "minecraft:grindstone",
            MenuKind::Smithing => "minecraft:smithing",
        }
    }

    /// The result slot of a workstation (`ItemCombinerMenu`, grindstone).
    pub fn output_slot(self) -> Option<usize> {
        match self {
            MenuKind::Anvil | MenuKind::Grindstone => Some(2),
            MenuKind::Smithing => Some(3),
            _ => None,
        }
    }

    /// Size of the menu's own container (`boxed`).
    pub(crate) fn boxed_size(self) -> usize {
        match self {
            MenuKind::Player | MenuKind::Crafting => 0,
            MenuKind::Chest { rows } => rows as usize * 9,
            MenuKind::ShulkerBox => 27,
            MenuKind::Furnace(_) => 3,
            MenuKind::Enchantment => 2,
            MenuKind::Anvil | MenuKind::Grindstone => 3,
            MenuKind::Smithing => 4,
        }
    }

    fn grid_width(self) -> usize {
        match self {
            MenuKind::Player => 2,
            MenuKind::Crafting => 3,
            _ => 0,
        }
    }
}

/// How taking a workstation result uses up the inputs (set by the instance, which knows the
/// player's levels); `taken` tells it afterwards to charge levels, play sounds, refresh.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Station {
    /// The result may be taken (anvil: enough levels and a cost of at least 0).
    pub pickup_ok: bool,
    /// Anvil: right-hand items a repair uses up (0 = all).
    pub repair_count: i32,
    /// Anvil: only renaming (the right slot stays).
    pub only_renaming: bool,
    pub taken: bool,
    /// Anvil name field (`setItemName`).
    pub name: Option<String>,
    /// Grindstone: experience base of the inputs (sum of minimum costs of non-curses).
    pub grind_xp: i32,
}

/// What a container menu shows (shared with other viewers through the instance).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MenuSource {
    None,
    /// Block entity positions (two for a double chest, the right half first).
    Blocks(Vec<mc_types::BlockPos>),
    /// A workstation block (enchanting table, anvil, grindstone, smithing table); its
    /// slots live only in the player's own menu, never in a block entity.
    Station(mc_types::BlockPos),
    /// The player's own ender chest.
    Ender,
}

/// Where a menu slot's stack lives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum At {
    Inv(usize),
    Grid(usize),
    Result,
    Box(usize),
}

/// Synchronization the instance turns into packets for the player's protocol.
#[derive(Clone, Debug, PartialEq)]
pub enum Sync {
    Slot {
        container: i32,
        state_id: i32,
        slot: i16,
        item: ItemStack,
    },
    /// The cursor stack (`set_cursor_item` on 1.21.2+, slot -1 of container -1 before).
    Carried { state_id: i32, item: ItemStack },
    Content {
        container: i32,
        state_id: i32,
        items: Vec<ItemStack>,
        carried: ItemStack,
    },
    /// `container_set_data` (furnace progress).
    Data { container: i32, id: i16, value: i16 },
}

pub struct Menu {
    pub id: i32,
    pub kind: MenuKind,
    /// The menu's own slots (chest contents).
    pub boxed: Vec<ItemStack>,
    grid: Vec<ItemStack>,
    /// The crafting result (`ResultContainer`).
    result: ItemStack,
    recipes: Option<Arc<Recipes>>,
    /// Data slots (furnace: lit time, lit duration, cooking progress, cooking total).
    pub data: Vec<i32>,
    remote_data: Vec<Option<i32>>,
    /// Where `boxed` lives (the instance keeps viewers of one container in step).
    pub source: MenuSource,
    /// The block that must still be at the menu's position for the menu to stay open
    /// (`stillValid`).
    pub expected_block: Option<String>,
    /// Workstation result rules the instance sets before each click.
    pub station: Station,
    pub carried: ItemStack,
    state_id: i32,
    remote: Vec<Remote>,
    remote_carried: Remote,
    suppress: bool,
    quickcraft_status: i32,
    quickcraft_type: i32,
    quickcraft_slots: Vec<usize>,
    /// Clicks are applied (false = a GUI whose clicks the game handles; Paper DENY).
    pub interactive: bool,
    /// An editor's own copy of what the player's slots show: clicks move stacks between it,
    /// `boxed` and the cursor, and never reach the real inventory.
    pub view: Option<Inventory>,
    /// The protocol has `set_cursor_item` (cursor changes do not bump the state id).
    cursor_packet: bool,
}

/// Per-click environment.
pub struct ClickCx<'a> {
    pub inv: &'a mut Inventory,
    pub items: &'a ItemTable,
    pub ip: &'a ItemProtocol,
    /// `hasInfiniteMaterials` (creative).
    pub creative: bool,
    /// Stacks the player throws or that did not fit (to spawn as item entities).
    pub drops: &'a mut Vec<ItemStack>,
    pub out: &'a mut Vec<Sync>,
}

impl Menu {
    pub fn new(id: i32, kind: MenuKind, cursor_packet: bool) -> Self {
        let n = Self::slot_count_of(kind);
        let boxed = vec![ItemStack::EMPTY; kind.boxed_size()];
        let w = kind.grid_width();
        let data_len = match kind {
            MenuKind::Furnace(_) => 4,
            MenuKind::Enchantment => 10,
            MenuKind::Anvil => 1,
            _ => 0,
        };
        Self {
            id,
            kind,
            boxed,
            grid: vec![ItemStack::EMPTY; w * w],
            result: ItemStack::EMPTY,
            recipes: None,
            data: vec![0; data_len],
            remote_data: vec![None; data_len],
            source: MenuSource::None,
            expected_block: None,
            station: Station::default(),
            carried: ItemStack::EMPTY,
            state_id: 0,
            remote: vec![Remote::Unknown; n],
            remote_carried: Remote::Unknown,
            suppress: false,
            quickcraft_status: 0,
            quickcraft_type: -1,
            quickcraft_slots: Vec::new(),
            interactive: true,
            view: None,
            cursor_packet,
        }
    }

    /// Crafting menus need the recipes for their result slot.
    pub fn with_recipes(mut self, r: Arc<Recipes>) -> Self {
        self.recipes = Some(r);
        self.refresh_result();
        self
    }

    fn slot_count_of(kind: MenuKind) -> usize {
        match kind {
            MenuKind::Player => 46,
            MenuKind::Crafting => 46,
            MenuKind::Furnace(_) => 39,
            _ => kind.boxed_size() + 36,
        }
    }

    /// `CraftingMenu.slotsChanged`: the result of the grid.
    fn refresh_result(&mut self) {
        let w = self.kind.grid_width();
        self.result = match (&self.recipes, w) {
            (Some(r), w) if w > 0 => r.craft(&self.grid, w).unwrap_or_default(),
            _ => ItemStack::EMPTY,
        };
    }

    /// `ResultSlot.onTake`: one of each ingredient goes; remainders stay or go to the
    /// inventory.
    fn take_result(&mut self, cx: &mut ClickCx<'_>) {
        let Some(r) = self.recipes.clone() else { return };
        for k in 0..self.grid.len() {
            let rem = if self.grid[k].is_empty() {
                ItemStack::EMPTY
            } else {
                r.remainder(self.grid[k].item)
                    .map(|id| ItemStack::new(id, 1))
                    .unwrap_or_default()
            };
            if !self.grid[k].is_empty() {
                self.grid[k].shrink(1);
                self.grid[k] = std::mem::take(&mut self.grid[k]).normalized();
            }
            if rem.is_empty() {
                continue;
            }
            let mut rem = rem;
            if self.grid[k].is_empty() {
                self.grid[k] = rem;
            } else if self.grid[k].same_item_same_components(&rem) {
                rem.grow(self.grid[k].count);
                self.grid[k] = rem;
            } else if !cx.inv.add(&mut rem, cx.items) {
                cx.drops.push(rem);
            }
        }
        self.refresh_result();
    }

    /// Furnace fuel check (`AbstractFurnaceMenu.isFuel`).
    pub fn is_fuel(&self, s: &ItemStack) -> bool {
        self.recipes.as_ref().is_some_and(|r| r.fuel(s) > 0)
    }

    pub fn slot_count(&self) -> usize {
        self.remote.len()
    }

    pub fn state_id(&self) -> i32 {
        self.state_id
    }

    fn increment_state_id(&mut self) -> i32 {
        self.state_id = (self.state_id + 1) & 32767;
        self.state_id
    }

    fn at(&self, i: usize) -> At {
        match self.kind {
            MenuKind::Player => match i {
                0 => At::Result,
                1..=4 => At::Grid(i - 1),
                5..=8 => At::Inv(39 - (i - 5)),
                9..=35 => At::Inv(i),
                36..=44 => At::Inv(i - 36),
                _ => At::Inv(OFFHAND),
            },
            MenuKind::Crafting => match i {
                0 => At::Result,
                1..=9 => At::Grid(i - 1),
                10..=36 => At::Inv(9 + i - 10),
                _ => At::Inv(i - 37),
            },
            kind => {
                let n = kind.boxed_size();
                if i < n {
                    At::Box(i)
                } else if i < n + 27 {
                    At::Inv(9 + i - n)
                } else {
                    At::Inv(i - n - 27)
                }
            }
        }
    }

    pub fn get<'a>(&'a self, inv: &'a Inventory, i: usize) -> &'a ItemStack {
        match self.at(i) {
            At::Inv(k) => &inv.items[k],
            At::Grid(k) => &self.grid[k],
            At::Result => &self.result,
            At::Box(k) => &self.boxed[k],
        }
    }

    fn set(&mut self, inv: &mut Inventory, i: usize, s: ItemStack) {
        let s = s.normalized();
        match self.at(i) {
            At::Inv(k) => inv.items[k] = s,
            At::Grid(k) => {
                self.grid[k] = s;
                self.refresh_result();
            }
            At::Result => self.result = s,
            At::Box(k) => self.boxed[k] = s,
        }
    }

    /// `Slot.setByPlayer` from outside a click (creative inventory, game code).
    pub fn set_slot(&mut self, inv: &mut Inventory, i: usize, s: ItemStack) {
        if i < self.slot_count() {
            self.set(inv, i, s);
        }
    }

    fn armor_slot(&self, i: usize) -> Option<EquipSlot> {
        match self.at(i) {
            At::Inv(36) => Some(EquipSlot::Feet),
            At::Inv(37) => Some(EquipSlot::Legs),
            At::Inv(38) => Some(EquipSlot::Chest),
            At::Inv(39) => Some(EquipSlot::Head),
            _ => None,
        }
    }

    /// `Slot.mayPlace` (`ArmorSlot`: only items equippable there; result slots: never).
    fn may_place(&self, i: usize, s: &ItemStack, t: &ItemTable) -> bool {
        if self.at(i) == At::Result {
            return false;
        }
        match (self.kind, self.at(i)) {
            // `FurnaceResultSlot`, `FurnaceFuelSlot` (fuel, or an empty bucket).
            (MenuKind::Furnace(_), At::Box(2)) => return false,
            (MenuKind::Furnace(_), At::Box(1)) => {
                return self.is_fuel(s) || t.info(s.item).name == "minecraft:bucket";
            }
            // `ShulkerBoxSlot`: no shulker box in a shulker box.
            (MenuKind::ShulkerBox, At::Box(_)) => return !t.info(s.item).name.ends_with("shulker_box"),
            (MenuKind::Enchantment, At::Box(1)) => return t.info(s.item).name == "minecraft:lapis_lazuli",
            (kind, At::Box(k)) if kind.output_slot() == Some(k) => return false,
            // Grindstone inputs: damageable or enchanted items.
            (MenuKind::Grindstone, At::Box(_)) => {
                return t.info(s.item).max_damage > 0
                    || s.get(CompKind::Enchantments).is_some()
                    || s.get(CompKind::StoredEnchantments).is_some();
            }
            _ => {}
        }
        match self.armor_slot(i) {
            Some(slot) => t.info(s.item).equip == Some(slot),
            None => true,
        }
    }

    /// `Slot.mayPickup` (`ArmorSlot`: binding curse holds outside creative; anvil result:
    /// enough levels).
    fn may_pickup(&self, i: usize, cx: &ClickCx<'_>) -> bool {
        if let At::Box(k) = self.at(i)
            && self.kind.output_slot() == Some(k)
            && self.kind == MenuKind::Anvil
            && !self.station.pickup_ok
        {
            return false;
        }
        if self.armor_slot(i).is_some() && !cx.creative {
            let s = self.get(cx.inv, i);
            if let Some(Comp::Enchantments(list)) = s.get(CompKind::Enchantments)
                && list.iter().any(|(k, _)| k == "minecraft:binding_curse")
            {
                return false;
            }
        }
        true
    }

    fn slot_max(&self, i: usize) -> i32 {
        if self.armor_slot(i).is_some() || (self.kind == MenuKind::Enchantment && self.at(i) == At::Box(0)) {
            1
        } else {
            MAX_STACK
        }
    }

    /// The workstation result was taken: the inputs go (`onTake`).
    fn take_station_output(&mut self) {
        match self.kind {
            MenuKind::Anvil => {
                let n = self.station.repair_count;
                if n > 0 {
                    if self.boxed[1].count > n {
                        self.boxed[1].shrink(n);
                    } else {
                        self.boxed[1] = ItemStack::EMPTY;
                    }
                } else if !self.station.only_renaming {
                    self.boxed[1] = ItemStack::EMPTY;
                }
                self.boxed[0] = ItemStack::EMPTY;
            }
            MenuKind::Grindstone => {
                self.boxed[0] = ItemStack::EMPTY;
                self.boxed[1] = ItemStack::EMPTY;
            }
            MenuKind::Smithing => {
                for k in 0..3 {
                    self.boxed[k].shrink(1);
                    self.boxed[k] = std::mem::take(&mut self.boxed[k]).normalized();
                }
            }
            _ => return,
        }
        self.station.taken = true;
    }

    fn is_station_output(&self, i: usize) -> bool {
        matches!(self.at(i), At::Box(k) if self.kind.output_slot() == Some(k))
    }

    fn max_for(&self, i: usize, s: &ItemStack, t: &ItemTable) -> i32 {
        self.slot_max(i).min(s.max_stack_size(t))
    }

    fn is_result(&self, i: usize) -> bool {
        self.at(i) == At::Result
    }

    // ------------------------------------------------------------ Slot helpers

    /// `Slot.safeInsert(stack, increment)`: returns what is left of `s`.
    fn safe_insert(&mut self, cx: &mut ClickCx<'_>, i: usize, mut s: ItemStack, inc: i32) -> ItemStack {
        if s.is_empty() || !self.may_place(i, &s, cx.items) {
            return s;
        }
        let mut cur = self.get(cx.inv, i).clone();
        let n = inc.min(s.count).min(self.max_for(i, &s, cx.items) - cur.count);
        if n <= 0 {
            return s;
        }
        if cur.is_empty() {
            let part = s.split(n);
            self.set(cx.inv, i, part);
        } else if cur.same_item_same_components(&s) {
            s.shrink(n);
            cur.grow(n);
            self.set(cx.inv, i, cur);
        }
        s.normalized()
    }

    /// `Slot.tryRemove(count, decrement, player)`.
    fn try_remove(
        &mut self,
        cx: &mut ClickCx<'_>,
        i: usize,
        count: i32,
        decrement: i32,
    ) -> Option<ItemStack> {
        if !self.may_pickup(i, cx) {
            return None;
        }
        let cur = self.get(cx.inv, i).clone();
        let allow_modification = self.may_place(i, &cur, cx.items);
        if !allow_modification && decrement < cur.count {
            return None;
        }
        // `ResultContainer.removeItem` hands out the whole stack whatever the amount.
        let n = if self.is_result(i) || self.is_station_output(i) {
            cur.count
        } else {
            count.min(decrement)
        };
        let mut cur = cur;
        let taken = cur.split(n);
        if taken.is_empty() {
            return None;
        }
        self.set(cx.inv, i, cur);
        if self.is_result(i) {
            self.take_result(cx);
        }
        if self.is_station_output(i) {
            self.take_station_output();
        }
        Some(taken)
    }

    fn safe_take(&mut self, cx: &mut ClickCx<'_>, i: usize, count: i32, decrement: i32) -> ItemStack {
        self.try_remove(cx, i, count, decrement)
            .unwrap_or_default()
            .normalized()
    }

    /// `AbstractContainerMenu.canItemQuickReplace`.
    fn can_quick_replace(
        &self,
        cx: &ClickCx<'_>,
        i: Option<usize>,
        s: &ItemStack,
        size_matters: bool,
    ) -> bool {
        let empty = match i {
            None => true,
            Some(i) => self.get(cx.inv, i).is_empty(),
        };
        if !empty && let Some(i) = i {
            let cur = self.get(cx.inv, i);
            if s.same_item_same_components(cur) {
                return cur.count + if size_matters { 0 } else { s.count } <= s.max_stack_size(cx.items);
            }
        }
        empty
    }

    /// `moveItemStackTo(stack, start, end, reverse)`.
    fn move_to(
        &mut self,
        cx: &mut ClickCx<'_>,
        s: &mut ItemStack,
        start: usize,
        end: usize,
        reverse: bool,
    ) -> bool {
        let mut moved = false;
        let order: Vec<usize> = if reverse {
            (start..end).rev().collect()
        } else {
            (start..end).collect()
        };
        if s.is_stackable(cx.items) {
            for &i in &order {
                if s.is_empty() {
                    break;
                }
                let mut cur = self.get(cx.inv, i).clone();
                if !cur.is_empty() && s.same_item_same_components(&cur) {
                    let total = cur.count + s.count;
                    let max = self.max_for(i, &cur, cx.items);
                    if total <= max {
                        s.count = 0;
                        cur.count = total;
                        self.set(cx.inv, i, cur);
                        moved = true;
                    } else if cur.count < max {
                        s.shrink(max - cur.count);
                        cur.count = max;
                        self.set(cx.inv, i, cur);
                        moved = true;
                    }
                }
            }
        }
        if s.count > 0 && !s.is_empty() {
            for &i in &order {
                if self.get(cx.inv, i).is_empty() && self.may_place(i, s, cx.items) {
                    let max = self.max_for(i, s, cx.items);
                    let part = s.split(s.count.min(max));
                    self.set(cx.inv, i, part);
                    moved = true;
                    break;
                }
            }
        }
        if s.count <= 0 {
            *s = ItemStack::EMPTY;
        }
        moved
    }

    /// `quickMoveStack` of the menu type.
    fn quick_move(&mut self, cx: &mut ClickCx<'_>, i: usize) -> ItemStack {
        let cur = self.get(cx.inv, i).clone();
        if cur.is_empty() {
            return ItemStack::EMPTY;
        }
        let original = cur.clone();
        let mut item = cur;
        match self.kind {
            MenuKind::Player => {
                let equip = cx.items.info(original.item).equip;
                if i == 0 {
                    if !self.move_to(cx, &mut item, 9, 45, true) {
                        return ItemStack::EMPTY;
                    }
                    return self.finish_quick_move(cx, i, item, &original);
                }
                let ok = if (1..9).contains(&i) {
                    self.move_to(cx, &mut item, 9, 45, false)
                } else if let Some(a) = equip.and_then(EquipSlot::armor_index)
                    && self.get(cx.inv, 8 - a).is_empty()
                {
                    self.move_to(cx, &mut item, 8 - a, 9 - a, false)
                } else if equip == Some(EquipSlot::Offhand) && self.get(cx.inv, 45).is_empty() {
                    self.move_to(cx, &mut item, 45, 46, false)
                } else if (9..36).contains(&i) {
                    self.move_to(cx, &mut item, 36, 45, false)
                } else if (36..45).contains(&i) {
                    self.move_to(cx, &mut item, 9, 36, false)
                } else {
                    self.move_to(cx, &mut item, 9, 45, false)
                };
                if !ok {
                    return ItemStack::EMPTY;
                }
                let left = item.clone();
                self.set(cx.inv, i, item);
                if left.count == original.count {
                    return ItemStack::EMPTY;
                }
                original
            }
            MenuKind::Chest { .. } | MenuKind::ShulkerBox => {
                let n = self.kind.boxed_size();
                let total = self.slot_count();
                let ok = if i < n {
                    self.move_to(cx, &mut item, n, total, true)
                } else {
                    self.move_to(cx, &mut item, 0, n, false)
                };
                if !ok {
                    return ItemStack::EMPTY;
                }
                self.set(cx.inv, i, item);
                original
            }
            MenuKind::Crafting => {
                let ok = if i == 0 {
                    self.move_to(cx, &mut item, 10, 46, true)
                } else if (10..46).contains(&i) {
                    self.move_to(cx, &mut item, 1, 10, false)
                        || if i < 37 {
                            self.move_to(cx, &mut item, 37, 46, false)
                        } else {
                            self.move_to(cx, &mut item, 10, 37, false)
                        }
                } else {
                    self.move_to(cx, &mut item, 10, 46, false)
                };
                if !ok {
                    return ItemStack::EMPTY;
                }
                self.finish_quick_move(cx, i, item, &original)
            }
            MenuKind::Enchantment | MenuKind::Anvil | MenuKind::Grindstone | MenuKind::Smithing => {
                let original2 = original.clone();
                self.quick_move_station(cx, i, item, &original2)
            }
            MenuKind::Furnace(kind) => {
                let can_smelt = self
                    .recipes
                    .as_ref()
                    .is_some_and(|r| r.cooking(kind, &item).is_some());
                let ok = if i == 2 {
                    self.move_to(cx, &mut item, 3, 39, true)
                } else if i != 1 && i != 0 {
                    if can_smelt {
                        self.move_to(cx, &mut item, 0, 1, false)
                    } else if self.is_fuel(&item) {
                        self.move_to(cx, &mut item, 1, 2, false)
                    } else if (3..30).contains(&i) {
                        self.move_to(cx, &mut item, 30, 39, false)
                    } else {
                        (30..39).contains(&i) && self.move_to(cx, &mut item, 3, 30, false)
                    }
                } else {
                    self.move_to(cx, &mut item, 3, 39, false)
                };
                if !ok {
                    return ItemStack::EMPTY;
                }
                self.finish_quick_move(cx, i, item, &original)
            }
        }
    }

    /// `ItemCombinerMenu` / `GrindstoneMenu` / `EnchantmentMenu` `quickMoveStack`.
    fn quick_move_station(
        &mut self,
        cx: &mut ClickCx<'_>,
        i: usize,
        mut item: ItemStack,
        original: &ItemStack,
    ) -> ItemStack {
        let n = self.kind.boxed_size();
        let (inv, hot, end) = (n, n + 27, n + 36);
        let ok = match self.kind {
            MenuKind::Enchantment => {
                if i < 2 {
                    self.move_to(cx, &mut item, inv, end, true)
                } else if cx.items.info(item.item).name == "minecraft:lapis_lazuli" {
                    self.move_to(cx, &mut item, 1, 2, true)
                } else {
                    if !self.boxed[0].is_empty() || !self.may_place(0, &item, cx.items) {
                        return ItemStack::EMPTY;
                    }
                    self.boxed[0] = item.split(1);
                    true
                }
            }
            _ => {
                let out = self.kind.output_slot().unwrap_or(n);
                if i == out {
                    self.move_to(cx, &mut item, inv, end, true)
                } else if i < n {
                    self.move_to(cx, &mut item, inv, end, false)
                } else if (0..out).any(|k| self.boxed[k].is_empty() && self.may_place(k, &item, cx.items))
                    || (self.kind == MenuKind::Anvil && self.may_place(0, &item, cx.items))
                {
                    self.move_to(cx, &mut item, 0, out, false)
                } else if i < hot {
                    self.move_to(cx, &mut item, hot, end, false)
                } else {
                    self.move_to(cx, &mut item, inv, hot, false)
                }
            }
        };
        if !ok {
            return ItemStack::EMPTY;
        }
        let output = self.is_station_output(i);
        if item.count == original.count {
            return ItemStack::EMPTY;
        }
        if output {
            self.set(cx.inv, i, ItemStack::EMPTY);
            self.take_station_output();
            if !item.is_empty() {
                cx.drops.push(item);
            }
        } else {
            self.set(cx.inv, i, item);
        }
        original.clone()
    }

    /// The common tail of `quickMoveStack`: write back, `onTake` for results, leftovers of
    /// a crafting result are dropped.
    fn finish_quick_move(
        &mut self,
        cx: &mut ClickCx<'_>,
        i: usize,
        item: ItemStack,
        original: &ItemStack,
    ) -> ItemStack {
        let moved = item.count != original.count;
        let result = self.is_result(i);
        if result {
            // The result slot itself is recomputed by `take_result`.
            self.result = ItemStack::EMPTY;
        } else {
            self.set(cx.inv, i, item.clone());
        }
        if !moved {
            if result {
                self.refresh_result();
            }
            return ItemStack::EMPTY;
        }
        if result {
            self.take_result(cx);
            if !item.is_empty() {
                cx.drops.push(item);
            }
        }
        original.clone()
    }

    fn reset_quickcraft(&mut self) {
        self.quickcraft_status = 0;
        self.quickcraft_slots.clear();
    }

    fn drop_item(cx: &mut ClickCx<'_>, s: ItemStack) {
        if !s.is_empty() {
            cx.drops.push(s);
        }
    }

    /// `AbstractContainerMenu.doClick`.
    fn do_click(&mut self, cx: &mut ClickCx<'_>, slot: i16, button: i32, click: ClickType) {
        let n = self.slot_count();
        let idx = (slot >= 0 && (slot as usize) < n).then_some(slot as usize);
        if click == ClickType::QuickCraft {
            let prev = self.quickcraft_status;
            self.quickcraft_status = button & 3;
            // A header out of sequence, or nothing on the cursor, cancels the drag.
            if ((prev != 1 || self.quickcraft_status != 2) && prev != self.quickcraft_status)
                || self.carried.is_empty()
            {
                self.reset_quickcraft();
            } else if self.quickcraft_status == 0 {
                self.quickcraft_type = (button >> 2) & 3;
                let valid = match self.quickcraft_type {
                    0 | 1 => true,
                    2 => cx.creative,
                    _ => false,
                };
                if valid {
                    self.quickcraft_status = 1;
                    self.quickcraft_slots.clear();
                } else {
                    self.reset_quickcraft();
                }
            } else if self.quickcraft_status == 1 {
                let Some(i) = idx else { return };
                let carried = self.carried.clone();
                if self.can_quick_replace(cx, Some(i), &carried, true)
                    && self.may_place(i, &carried, cx.items)
                    && (self.quickcraft_type == 2 || carried.count as usize > self.quickcraft_slots.len())
                    && self.can_drag_to(i)
                    && !self.quickcraft_slots.contains(&i)
                {
                    self.quickcraft_slots.push(i);
                }
            } else if self.quickcraft_status == 2 {
                if !self.quickcraft_slots.is_empty() {
                    if self.quickcraft_slots.len() == 1 {
                        let only = self.quickcraft_slots[0];
                        let ty = self.quickcraft_type;
                        self.reset_quickcraft();
                        self.do_click(cx, only as i16, ty, ClickType::Pickup);
                        return;
                    }
                    let template = self.carried.clone();
                    if template.is_empty() {
                        self.reset_quickcraft();
                        return;
                    }
                    let mut count = self.carried.count;
                    let slots = self.quickcraft_slots.clone();
                    let k = slots.len() as i32;
                    for &i in &slots {
                        let carried = self.carried.clone();
                        if self.can_quick_replace(cx, Some(i), &carried, true)
                            && self.may_place(i, &carried, cx.items)
                            && (self.quickcraft_type == 2 || carried.count >= k)
                            && self.can_drag_to(i)
                        {
                            let have = self.get(cx.inv, i).count;
                            let max = template
                                .max_stack_size(cx.items)
                                .min(self.max_for(i, &template, cx.items));
                            let place = match self.quickcraft_type {
                                0 => template.count / k,
                                1 => 1,
                                _ => template.max_stack_size(cx.items),
                            };
                            let total = (place + have).min(max);
                            count -= total - have;
                            self.set(cx.inv, i, template.copy_with_count(total));
                        }
                    }
                    self.carried = template.copy_with_count(count).normalized();
                }
                self.reset_quickcraft();
            } else {
                self.reset_quickcraft();
            }
            return;
        }
        if self.quickcraft_status != 0 {
            self.reset_quickcraft();
            return;
        }
        match click {
            ClickType::Pickup | ClickType::QuickMove if button == 0 || button == 1 => {
                let primary = button == 0;
                if slot == CLICKED_OUTSIDE {
                    if !self.carried.is_empty() {
                        if primary {
                            let c = std::mem::take(&mut self.carried);
                            Self::drop_item(cx, c);
                        } else {
                            let one = self.carried.split(1);
                            Self::drop_item(cx, one);
                        }
                    }
                    return;
                }
                let Some(i) = idx else { return };
                if click == ClickType::QuickMove {
                    if !self.may_pickup(i, cx) {
                        return;
                    }
                    let mut moved = self.quick_move(cx, i);
                    while !moved.is_empty() && self.get(cx.inv, i).same_item(&moved) {
                        moved = self.quick_move(cx, i);
                    }
                    return;
                }
                let clicked = self.get(cx.inv, i).clone();
                let carried = self.carried.clone();
                if clicked.is_empty() {
                    if !carried.is_empty() {
                        let inc = if primary { carried.count } else { 1 };
                        self.carried = self.safe_insert(cx, i, carried, inc);
                    }
                } else if self.may_pickup(i, cx) {
                    if carried.is_empty() {
                        let n = if primary {
                            clicked.count
                        } else {
                            (clicked.count + 1) / 2
                        };
                        if let Some(taken) = self.try_remove(cx, i, n, i32::MAX) {
                            self.carried = taken;
                        }
                    } else if self.may_place(i, &carried, cx.items) {
                        if clicked.same_item_same_components(&carried) {
                            let inc = if primary { carried.count } else { 1 };
                            self.carried = self.safe_insert(cx, i, carried, inc);
                        } else if carried.count <= self.max_for(i, &carried, cx.items) {
                            self.carried = clicked;
                            self.set(cx.inv, i, carried);
                        }
                    } else if clicked.same_item_same_components(&carried) {
                        let room = carried.max_stack_size(cx.items) - carried.count;
                        if let Some(taken) = self.try_remove(cx, i, clicked.count, room) {
                            self.carried.grow(taken.count);
                        }
                    }
                }
                // CraftBukkit: slots with a stack limit other than 99 are resent at once.
                if self.slot_max(i) != MAX_STACK {
                    let state_id = self.increment_state_id();
                    let item = self.get(cx.inv, i).clone();
                    cx.out.push(Sync::Slot {
                        container: self.id,
                        state_id,
                        slot: i as i16,
                        item,
                    });
                    if self.kind == MenuKind::Player {
                        let state_id = self.increment_state_id();
                        cx.out.push(Sync::Slot {
                            container: self.id,
                            state_id,
                            slot: 0,
                            item: ItemStack::EMPTY,
                        });
                    }
                }
            }
            ClickType::Swap if (0..9).contains(&button) || button == 40 => {
                let Some(i) = idx else { return };
                let b = button as usize;
                let mut held = cx.inv.items[b].clone();
                let clicked = self.get(cx.inv, i).clone();
                if held.is_empty() && clicked.is_empty() {
                    return;
                }
                if held.is_empty() {
                    if self.may_pickup(i, cx) {
                        cx.inv.items[b] = clicked;
                        self.set(cx.inv, i, ItemStack::EMPTY);
                        if self.is_result(i) {
                            self.take_result(cx);
                        }
                        if self.is_station_output(i) {
                            self.take_station_output();
                        }
                    }
                } else if clicked.is_empty() {
                    if self.may_place(i, &held, cx.items) {
                        let max = self.max_for(i, &held, cx.items);
                        if held.count > max {
                            let part = held.split(max);
                            cx.inv.items[b] = held;
                            self.set(cx.inv, i, part);
                        } else {
                            cx.inv.items[b] = ItemStack::EMPTY;
                            self.set(cx.inv, i, held);
                        }
                    }
                } else if self.may_pickup(i, cx) && self.may_place(i, &held, cx.items) {
                    let max = self.max_for(i, &held, cx.items);
                    if held.count > max {
                        let part = held.split(max);
                        cx.inv.items[b] = held;
                        self.set(cx.inv, i, part);
                        let mut back = clicked;
                        if !cx.inv.add(&mut back, cx.items) || !back.is_empty() {
                            Self::drop_item(cx, back);
                        }
                    } else {
                        cx.inv.items[b] = clicked;
                        self.set(cx.inv, i, held);
                    }
                }
            }
            ClickType::Clone if cx.creative && self.carried.is_empty() => {
                let Some(i) = idx else { return };
                let s = self.get(cx.inv, i).clone();
                if !s.is_empty() {
                    let max = s.max_stack_size(cx.items);
                    self.carried = s.copy_with_count(max);
                }
            }
            ClickType::Throw if self.carried.is_empty() => {
                let Some(i) = idx else { return };
                let n = if button == 0 { 1 } else { self.get(cx.inv, i).count };
                let taken = self.safe_take(cx, i, n, i32::MAX);
                let mut last = taken.clone();
                Self::drop_item(cx, taken);
                if button == 1 {
                    while !last.is_empty() && self.get(cx.inv, i).same_item(&last) {
                        let n = self.get(cx.inv, i).count;
                        last = self.safe_take(cx, i, n, i32::MAX);
                        if last.is_empty() {
                            break;
                        }
                        Self::drop_item(cx, last.clone());
                    }
                }
            }
            ClickType::PickupAll => {
                let Some(i) = idx else { return };
                let carried = self.carried.clone();
                if carried.is_empty() || (!self.get(cx.inv, i).is_empty() && self.may_pickup(i, cx)) {
                    return;
                }
                let (start, step): (i64, i64) = if button == 0 { (0, 1) } else { (n as i64 - 1, -1) };
                for pass in 0..2 {
                    let mut k = start;
                    while k >= 0
                        && (k as usize) < n
                        && self.carried.count < self.carried.max_stack_size(cx.items)
                    {
                        let j = k as usize;
                        k += step;
                        let cur = self.get(cx.inv, j).clone();
                        let carried = self.carried.clone();
                        if !cur.is_empty()
                            && self.can_quick_replace(cx, Some(j), &carried, true)
                            && self.may_pickup(j, cx)
                            && !self.is_result(j)
                            && !(self.kind == MenuKind::Smithing && self.is_station_output(j))
                            && (pass != 0 || cur.count != cur.max_stack_size(cx.items))
                        {
                            let room = carried.max_stack_size(cx.items) - carried.count;
                            let taken = self.safe_take(cx, j, cur.count, room);
                            self.carried.grow(taken.count);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    /// `canDragTo`: not the crafting result.
    fn can_drag_to(&self, i: usize) -> bool {
        !self.is_result(i)
    }

    // ------------------------------------------------------------ synchronization

    /// `broadcastChanges`: one slot packet per slot the client may have wrong.
    pub fn broadcast_changes(&mut self, inv: &Inventory, ip: &ItemProtocol, out: &mut Vec<Sync>) {
        if self.suppress {
            return;
        }
        if let Some(view) = self.view.take() {
            self.broadcast_changes(&view, ip, out);
            self.view = Some(view);
            return;
        }
        for i in 0..self.slot_count() {
            // Almost every slot on almost every tick: unchanged, nothing to clone.
            if let Remote::Stack(r) = &self.remote[i]
                && r == self.get(inv, i)
            {
                continue;
            }
            let s = self.get(inv, i).clone();
            if !self.remote[i].matches(&s, ip) {
                self.remote[i] = Remote::Stack(s.clone());
                let state_id = self.increment_state_id();
                out.push(Sync::Slot {
                    container: self.id,
                    state_id,
                    slot: i as i16,
                    item: s,
                });
            }
        }
        for k in 0..self.data.len() {
            if self.remote_data[k] != Some(self.data[k]) {
                self.remote_data[k] = Some(self.data[k]);
                out.push(Sync::Data {
                    container: self.id,
                    id: k as i16,
                    value: self.data[k] as i16,
                });
            }
        }
        if !self.remote_carried.matches(&self.carried, ip) {
            let carried = self.carried.clone();
            self.remote_carried = Remote::Stack(carried.clone());
            let state_id = if self.cursor_packet {
                self.state_id
            } else {
                self.increment_state_id()
            };
            out.push(Sync::Carried {
                state_id,
                item: carried,
            });
        }
    }

    /// `transferState`: what the client saw of the player's own slots through a menu that closes.
    /// An item gained there and lost before the next comparison would stay in the client otherwise.
    pub fn transfer_state(&mut self, closed: &Menu) {
        if closed.view.is_some() {
            // The client's own slots still hold the editor's stacks.
            self.remote.fill(Remote::Unknown);
            self.remote_carried = Remote::Unknown;
            return;
        }
        for i in 0..self.slot_count() {
            let at = self.at(i);
            if matches!(at, At::Inv(_))
                && let Some(j) = (0..closed.slot_count()).find(|&j| closed.at(j) == at)
            {
                self.remote[i] = closed.remote[j].clone();
            }
        }
    }

    /// `sendAllDataToRemote` / `broadcastFullState`.
    pub fn full_state(&mut self, inv: &Inventory, out: &mut Vec<Sync>) {
        if let Some(view) = self.view.take() {
            self.full_state(&view, out);
            self.view = Some(view);
            return;
        }
        let items: Vec<ItemStack> = (0..self.slot_count()).map(|i| self.get(inv, i).clone()).collect();
        for (r, s) in self.remote.iter_mut().zip(&items) {
            *r = Remote::Stack(s.clone());
        }
        self.remote_carried = Remote::Stack(self.carried.clone());
        let state_id = self.increment_state_id();
        out.push(Sync::Content {
            container: self.id,
            state_id,
            items,
            carried: self.carried.clone(),
        });
        for k in 0..self.data.len() {
            self.remote_data[k] = Some(self.data[k]);
            out.push(Sync::Data {
                container: self.id,
                id: k as i16,
                value: self.data[k] as i16,
            });
        }
    }

    /// Paper's `handleContainerClick` around `doClick`.
    pub fn handle_click(&mut self, cx: &mut ClickCx<'_>, c: &ContainerClick) {
        if c.container_id != self.id {
            return;
        }
        if let Some(mut view) = self.view.take() {
            let mut discarded = Vec::new();
            self.handle_click(
                &mut ClickCx {
                    inv: &mut view,
                    items: cx.items,
                    ip: cx.ip,
                    creative: false,
                    drops: &mut discarded,
                    out: cx.out,
                },
                c,
            );
            self.view = Some(view);
            return;
        }
        let n = self.slot_count() as i16;
        if !(c.slot == -1 || c.slot == CLICKED_OUTSIDE || (0..n).contains(&c.slot)) {
            return;
        }
        let mut stale = c.state_id != self.state_id;
        self.suppress = true;
        if self.interactive {
            self.do_click(cx, c.slot, c.button as i32, c.click);
        }
        match &c.changed {
            Decoded::Known(list) => {
                for (slot, s) in list {
                    if let Some(r) = self.remote.get_mut(*slot as usize) {
                        *r = Remote::Client(s.clone());
                    }
                }
            }
            Decoded::Unknown => stale = true,
        }
        self.remote_carried = match &c.carried {
            Decoded::Known(s) => Remote::Client(s.clone()),
            Decoded::Unknown => Remote::Unknown,
        };
        self.suppress = false;
        let inv: &Inventory = cx.inv;
        if stale {
            self.full_state(inv, cx.out);
        } else {
            self.broadcast_changes(inv, cx.ip, cx.out);
        }
    }

    pub(crate) fn peek_transient(&self) -> Vec<ItemStack> {
        if self.view.is_some() {
            return Vec::new();
        }
        let mut out = Vec::new();
        if !self.carried.is_empty() {
            out.push(self.carried.clone());
        }
        for s in &self.grid {
            if !s.is_empty() {
                out.push(s.clone());
            }
        }
        if self.interactive
            && matches!(
                self.kind,
                MenuKind::Enchantment | MenuKind::Anvil | MenuKind::Grindstone | MenuKind::Smithing
            )
        {
            let input_end = self.kind.output_slot().unwrap_or(self.boxed.len());
            for s in self.boxed.iter().take(input_end) {
                if !s.is_empty() {
                    out.push(s.clone());
                }
            }
        }
        out
    }

    pub(crate) fn clear_transient(&mut self) {
        self.carried = ItemStack::EMPTY;
        for s in &mut self.grid {
            *s = ItemStack::EMPTY;
        }
        if self.interactive
            && matches!(
                self.kind,
                MenuKind::Enchantment | MenuKind::Anvil | MenuKind::Grindstone | MenuKind::Smithing
            )
        {
            let input_end = self.kind.output_slot().unwrap_or(self.boxed.len());
            for s in self.boxed.iter_mut().take(input_end) {
                *s = ItemStack::EMPTY;
            }
        }
        self.refresh_result();
    }

    /// `AbstractContainerMenu.removed` (+ `InventoryMenu` returning the crafting grid):
    /// everything held goes back into the inventory; returns what did not fit.
    pub fn removed(&mut self, inv: &mut Inventory, t: &ItemTable) -> Vec<ItemStack> {
        if self.view.is_some() {
            return Vec::new();
        }
        let mut drops = Vec::new();
        let mut back = vec![std::mem::take(&mut self.carried)];
        back.extend(self.grid.iter_mut().map(std::mem::take));
        if self.interactive
            && matches!(
                self.kind,
                MenuKind::Enchantment | MenuKind::Anvil | MenuKind::Grindstone | MenuKind::Smithing
            )
        {
            let input_end = self.kind.output_slot().unwrap_or(self.boxed.len());
            for slot in self.boxed.iter_mut().take(input_end) {
                back.push(std::mem::take(slot));
            }
        }
        self.refresh_result();
        for s in back {
            if !s.is_empty()
                && let (_, Some(left)) = inv.place_back(s, t)
            {
                drops.push(left);
            }
        }
        drops
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mc_data::VersionData;
    use mc_proto::ProtocolVersion;
    use mc_proto::packets::inventory::ClientPatch;

    struct Env {
        t: ItemTable,
        ip: ItemProtocol,
    }

    fn env() -> &'static Env {
        static E: std::sync::OnceLock<Env> = std::sync::OnceLock::new();
        E.get_or_init(|| {
            let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
            let t = ItemTable::load(&data).unwrap();
            let d = VersionData::load(&data, 774).unwrap();
            let ip = ItemProtocol::new(&t, &d, ProtocolVersion::V774);
            Env { t, ip }
        })
    }

    fn stack(name: &str, n: i32) -> ItemStack {
        ItemStack::new(env().t.get(name).unwrap(), n)
    }

    struct Rig {
        menu: Menu,
        inv: Inventory,
        drops: Vec<ItemStack>,
        out: Vec<Sync>,
    }

    impl Rig {
        fn new() -> Self {
            Rig {
                menu: Menu::new(0, MenuKind::Player, true),
                inv: Inventory::default(),
                drops: vec![],
                out: vec![],
            }
        }
        fn send(&mut self, c: &ContainerClick) {
            let e = env();
            let mut cx = ClickCx {
                inv: &mut self.inv,
                items: &e.t,
                ip: &e.ip,
                creative: false,
                drops: &mut self.drops,
                out: &mut self.out,
            };
            self.menu.handle_click(&mut cx, c);
        }
        fn click(&mut self, slot: i16, button: i8, click: ClickType) {
            let c = ContainerClick {
                container_id: self.menu.id,
                state_id: self.menu.state_id(),
                slot,
                button,
                click,
                changed: Decoded::Known(vec![]),
                carried: Decoded::Known(ClientStack::Empty),
            };
            self.send(&c);
        }
        fn at(&self, slot: usize) -> &ItemStack {
            self.menu.get(&self.inv, slot)
        }
    }

    #[test]
    fn pickup_split_place_merge_swap() {
        let mut r = Rig::new();
        r.inv.items[0] = stack("stone", 10); // menu slot 36
        r.click(36, 1, ClickType::Pickup); // right click: take half (5)
        assert_eq!((r.menu.carried.count, r.at(36).count), (5, 5));
        r.click(9, 1, ClickType::Pickup); // right click on empty: place one
        assert_eq!((r.menu.carried.count, r.at(9).count), (4, 1));
        r.click(36, 0, ClickType::Pickup); // left click same item: merge all
        assert_eq!((r.menu.carried.count, r.at(36).count), (0, 9));
        r.inv.items[1] = stack("dirt", 3); // slot 37
        r.click(37, 0, ClickType::Pickup);
        r.click(36, 0, ClickType::Pickup); // different item: swap
        assert_eq!(r.at(36).item, env().t.get("dirt").unwrap());
        assert_eq!(
            (r.menu.carried.count, r.menu.carried.item),
            (9, env().t.get("stone").unwrap())
        );
    }

    #[test]
    fn armor_slots_and_shift_click() {
        let mut r = Rig::new();
        r.inv.items[0] = stack("stone", 5);
        r.click(36, 0, ClickType::Pickup);
        r.click(5, 0, ClickType::Pickup); // stone does not go on the head
        assert!(r.at(5).is_empty() && r.menu.carried.count == 5);
        r.click(36, 0, ClickType::Pickup);
        r.inv.items[2] = stack("diamond_helmet", 1); // slot 38
        r.click(38, 0, ClickType::QuickMove); // shift-click armor -> head slot
        assert_eq!(r.at(5).item, env().t.get("diamond_helmet").unwrap());
        assert!(r.inv.items[2].is_empty());
        r.click(36, 0, ClickType::QuickMove); // hotbar stone -> main inventory
        assert_eq!(r.at(9).count, 5);
        assert!(r.at(36).is_empty());
        r.inv.items[3] = stack("shield", 1);
        r.click(39, 0, ClickType::QuickMove); // shield -> offhand
        assert_eq!(r.at(45).item, env().t.get("shield").unwrap());
    }

    #[test]
    fn number_key_drag_collect_throw() {
        let mut r = Rig::new();
        r.inv.items[9] = stack("stone", 7);
        r.click(9, 2, ClickType::Swap); // number key 3 -> hotbar index 2
        assert_eq!(r.inv.items[2].count, 7);
        assert!(r.inv.items[9].is_empty());

        // Drag 10 items over 3 slots (even split): 3 each, 1 stays on the cursor.
        r.inv.items[0] = stack("dirt", 10);
        r.click(36, 0, ClickType::Pickup);
        r.click(-999, 0, ClickType::QuickCraft); // start, left
        for s in [10, 11, 12] {
            r.click(s, 1, ClickType::QuickCraft);
        }
        r.click(-999, 2, ClickType::QuickCraft); // end
        assert_eq!(
            [
                r.at(10).count,
                r.at(11).count,
                r.at(12).count,
                r.menu.carried.count
            ],
            [3, 3, 3, 1]
        );

        // Double click collects the same item back onto the cursor.
        r.click(13, 0, ClickType::PickupAll);
        assert_eq!(r.menu.carried.count, 10);

        // Q does nothing while the cursor holds items.
        r.click(38, 0, ClickType::Throw);
        assert!(r.drops.is_empty());
        r.click(14, 0, ClickType::Pickup);
        // Q on a slot drops one; ctrl+Q the rest.
        r.click(38, 0, ClickType::Throw);
        r.click(38, 1, ClickType::Throw);
        assert_eq!(r.drops.iter().map(|d| d.count).collect::<Vec<_>>(), vec![1, 6]);
        assert!(r.inv.items[2].is_empty());
    }

    #[test]
    fn sync_follows_client_prediction() {
        let e = env();
        let mut r = Rig::new();
        r.inv.items[0] = stack("stone", 4);
        r.menu.full_state(&r.inv, &mut r.out);
        r.out.clear();
        // The client predicts the pickup correctly: slot 36 empty, cursor 4 stone.
        let carried = ClientStack::Item {
            id: e.ip.item_id(e.t.get("stone").unwrap()),
            count: 4,
            patch: ClientPatch::Hashed {
                added: vec![],
                removed: vec![],
            },
        };
        let c = ContainerClick {
            container_id: 0,
            state_id: r.menu.state_id(),
            slot: 36,
            button: 0,
            click: ClickType::Pickup,
            changed: Decoded::Known(vec![(36, ClientStack::Empty)]),
            carried: Decoded::Known(carried),
        };
        r.send(&c);
        assert!(
            r.out.is_empty(),
            "correct prediction needs no packets: {:?}",
            r.out
        );

        // Wrong prediction (client thinks the cursor is empty after placing): corrected.
        let c2 = ContainerClick {
            state_id: r.menu.state_id(),
            slot: 9,
            changed: Decoded::Known(vec![(9, ClientStack::Empty)]),
            carried: Decoded::Known(ClientStack::Empty),
            ..c.clone()
        };
        r.send(&c2);
        assert!(
            r.out.iter().any(|s| matches!(s, Sync::Slot { slot: 9, .. })),
            "{:?}",
            r.out
        );

        // Stale state id: full resync.
        r.out.clear();
        let c3 = ContainerClick {
            state_id: r.menu.state_id().wrapping_add(5),
            ..c
        };
        r.send(&c3);
        assert!(matches!(r.out.last(), Some(Sync::Content { .. })));
    }

    #[test]
    fn right_click_takes_half_of_a_furnace_result_and_all_of_a_crafting_result() {
        let mut r = Rig::new();
        r.menu = Menu::new(1, MenuKind::Furnace(CookKind::Smelting), true);
        r.menu.boxed[2] = stack("iron_ingot", 9);
        r.click(2, 1, ClickType::Pickup);
        assert_eq!((r.menu.carried.count, r.at(2).count), (5, 4));
        // The rest fits on the cursor; a stack that does not fit whole stays.
        r.click(2, 0, ClickType::Pickup);
        assert_eq!((r.menu.carried.count, r.at(2).count), (9, 0));
        r.menu.carried.count = 60;
        r.menu.boxed[2] = stack("iron_ingot", 9);
        r.click(2, 0, ClickType::Pickup);
        assert_eq!((r.menu.carried.count, r.at(2).count), (60, 9));
        // Q throws one.
        r.menu.carried = ItemStack::EMPTY;
        r.click(2, 0, ClickType::Throw);
        assert_eq!((r.drops[0].count, r.at(2).count), (1, 8));

        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let recipes = Arc::new(Recipes::load(&data, &env().t).unwrap());
        for click in [ClickType::Pickup, ClickType::Throw] {
            let mut r = Rig::new();
            r.menu = Menu::new(0, MenuKind::Player, true).with_recipes(recipes.clone());
            r.menu.set_slot(&mut r.inv, 1, stack("oak_log", 2));
            assert_eq!(r.at(0).count, 4);
            let button = i8::from(click == ClickType::Pickup);
            r.click(0, button, click);
            let got = if click == ClickType::Pickup {
                r.menu.carried.count
            } else {
                r.drops.iter().map(|s| s.count).sum()
            };
            assert_eq!((got, r.at(1).count, r.at(0).count), (4, 1, 4), "{click:?}");
        }
    }

    /// Random clicks of every kind neither create nor destroy items.
    #[test]
    fn random_clicks_conserve_items() {
        let mut rng = mc_types::JavaRandom::new(7);
        for kind in [
            MenuKind::Player,
            MenuKind::Chest { rows: 3 },
            MenuKind::ShulkerBox,
            MenuKind::Crafting,
            MenuKind::Furnace(CookKind::Smelting),
            MenuKind::Enchantment,
            MenuKind::Anvil,
            MenuKind::Grindstone,
            MenuKind::Smithing,
        ] {
            let mut r = Rig::new();
            r.menu = Menu::new(0, kind, true);
            for (k, (name, n)) in [
                ("stone", 64),
                ("stone", 33),
                ("ender_pearl", 16),
                ("ender_pearl", 5),
                ("diamond_helmet", 1),
                ("shield", 1),
                ("shulker_box", 1),
                ("lapis_lazuli", 40),
                ("coal", 64),
                ("lava_bucket", 1),
            ]
            .into_iter()
            .enumerate()
            {
                r.inv.items[k * 3] = stack(name, n);
            }
            let total = |r: &Rig| {
                let mut m = std::collections::BTreeMap::new();
                let grid = r.menu.peek_transient();
                let boxed: &[ItemStack] = match kind {
                    // `peek_transient` lists the workstation inputs already.
                    MenuKind::Chest { .. } | MenuKind::ShulkerBox | MenuKind::Furnace(_) => &r.menu.boxed,
                    _ => &[],
                };
                for s in r.inv.items.iter().chain(&r.drops).chain(&grid).chain(boxed) {
                    if !s.is_empty() {
                        assert!(s.count <= s.max_stack_size(&env().t), "{s:?}");
                        *m.entry(s.item.0).or_insert(0) += s.count;
                    }
                }
                m
            };
            let before = total(&r);
            let n = r.menu.slot_count() as i32;
            for step in 0..20_000 {
                let slot = match rng.next_int_bounded(12) {
                    0 => CLICKED_OUTSIDE,
                    1 => -1,
                    _ => rng.next_int_bounded(n) as i16,
                };
                let (button, click) = match rng.next_int_bounded(8) {
                    0 | 1 => (rng.next_int_bounded(2), ClickType::Pickup),
                    2 => (rng.next_int_bounded(2), ClickType::QuickMove),
                    3 => (
                        [0, 1, 2, 5, 8, 40, 41, -1][rng.next_int_bounded(8) as usize],
                        ClickType::Swap,
                    ),
                    4 => (2, ClickType::Clone),
                    5 if step % 40 == 0 => (rng.next_int_bounded(2), ClickType::Throw),
                    5 | 6 => (rng.next_int_bounded(11), ClickType::QuickCraft),
                    _ => (rng.next_int_bounded(2), ClickType::PickupAll),
                };
                r.click(slot, button as i8, click);
                r.out.clear();
                assert_eq!(
                    total(&r),
                    before,
                    "{kind:?} step {step}: {slot} {button} {click:?}"
                );
                // Thrown stacks come back so the run does not dry out.
                if step % 50 == 0 {
                    for mut s in std::mem::take(&mut r.drops) {
                        r.inv.add(&mut s, &env().t);
                        if !s.is_empty() {
                            r.drops.push(s);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn closing_returns_cursor_and_grid() {
        let e = env();
        let mut r = Rig::new();
        r.inv.items[0] = stack("stone", 64);
        r.click(36, 0, ClickType::Pickup);
        r.click(1, 1, ClickType::Pickup); // one into the crafting grid
        let drops = r.menu.removed(&mut r.inv, &e.t);
        assert!(drops.is_empty());
        assert_eq!(r.inv.items[0].count, 64);
        assert!(r.menu.carried.is_empty() && r.at(1).is_empty());
    }

    #[test]
    fn workstation_returns_inputs_and_place_back_respects_empty_slots() {
        let e = env();
        let mut r = Rig {
            menu: Menu::new(1, MenuKind::Anvil, true),
            inv: Inventory::default(),
            drops: vec![],
            out: vec![],
        };
        r.inv.items[0] = stack("stone", 2);
        r.click(30, 0, ClickType::Pickup); // anvil slot 30 = hotbar 0
        r.click(0, 0, ClickType::Pickup); // place into anvil left slot
        assert_eq!(r.at(0).count, 2);
        let drops = r.menu.removed(&mut r.inv, &e.t);
        assert!(drops.is_empty());
        assert_eq!(r.inv.items[0].count, 2);
        assert!(r.at(0).is_empty());

        // place_back into empty slots with oversized stack creates valid stack (not AIR)
        let mut inv = Inventory::default();
        let (_slots, leftover) = inv.place_back(stack("stone", 70), &e.t);
        assert!(leftover.is_none());
        assert_eq!(inv.items[0].count, 64);
        assert_eq!(inv.items[1].count, 6);
        assert!(!inv.items[0].is_empty() && !inv.items[1].is_empty());
    }
}
