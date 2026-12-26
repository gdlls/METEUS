//! The `VANILLA` kit editor and its rooms (`KitEditorMenu`, `ItemEditorMenu`,
//! `EnchantmentsMenu`, `MaterialMenu`, `ArmorTrimMenu`, `ShulkerEditorMenu`).
//!
//! Everything a player does here happens in [`Editing`], a copy of the preset: the client only
//! says which slot it clicked and how, and gets a drawing of the result. The stacks it sees are
//! never items of the game.
use super::*;
use crate::vanilla::{
    BOX_SIZE, CATEGORIES, Class, DEFAULT_TRIM, Preset, PresetItem, TRIM_MATERIALS, TRIM_PATTERNS, catalog,
    enchantment, fits, is_box, materials,
};
use mc_data::items::ItemTable;
use meteus_sim::hooks::InventoryClick;

const BANNER: usize = 8;
const TABS: [usize; 3] = [17, 26, 35];
const BACK: usize = 53;
/// Helmet to boots, then the off hand: menu slot and inventory index.
const WORN: [(usize, u8, &str, &str); 5] = [
    (47, 39, "iron_helmet", "투구 슬롯"),
    (48, 38, "iron_chestplate", "흉갑 슬롯"),
    (49, 37, "iron_leggings", "레깅스 슬롯"),
    (50, 36, "iron_boots", "부츠 슬롯"),
    (51, 40, "shield", "보조무기 슬롯"),
];
const TOP: usize = 54;
const PREVIEW: usize = 13;
const RING: [usize; 8] = [3, 4, 5, 12, 14, 21, 22, 23];

pub(super) struct Editing {
    index: usize,
    preset: Preset,
    /// The item being edited: its slot, and its slot in the shulker box there.
    at: Option<u8>,
    inside: Option<u8>,
    cursor: Option<PresetItem>,
    /// The cursor holds a copy: it may be dropped without losing anything.
    copy: bool,
    category: usize,
    drag: Vec<u8>,
    /// What the trim room will apply next.
    trim: (String, String),
}

impl Editing {
    fn new(index: usize, preset: Preset) -> Self {
        Self {
            index,
            preset,
            at: None,
            inside: None,
            cursor: None,
            copy: false,
            category: 0,
            drag: Vec::new(),
            trim: (DEFAULT_TRIM.0.to_owned(), DEFAULT_TRIM.1.to_owned()),
        }
    }

    /// The slots the player's inventory stands for: the kit's, or those of the open box.
    fn slots(&self, room: Room) -> &std::collections::BTreeMap<u8, PresetItem> {
        static EMPTY: std::collections::BTreeMap<u8, PresetItem> = std::collections::BTreeMap::new();
        match room {
            Room::Box => self
                .at
                .and_then(|at| self.preset.items.get(&at))
                .map_or(&EMPTY, |i| &i.contents),
            _ => &self.preset.items,
        }
    }

    fn slots_mut(&mut self, room: Room) -> Option<&mut std::collections::BTreeMap<u8, PresetItem>> {
        match room {
            Room::Box => Some(&mut self.preset.items.get_mut(&self.at?)?.contents),
            _ => Some(&mut self.preset.items),
        }
    }

    pub(super) fn target(&self) -> Option<&PresetItem> {
        let item = self.preset.items.get(&self.at?)?;
        match self.inside {
            Some(slot) => item.contents.get(&slot),
            None => Some(item),
        }
    }

    pub(super) fn target_mut(&mut self) -> Option<&mut PresetItem> {
        let item = self.preset.items.get_mut(&self.at?)?;
        match self.inside {
            Some(slot) => item.contents.get_mut(&slot),
            None => Some(item),
        }
    }

    /// How many slots the room's inventory part has.
    fn capacity(room: Room) -> u8 {
        if room == Room::Box { BOX_SIZE } else { 36 }
    }

    fn free(&self, room: Room) -> Option<u8> {
        let slots = self.slots(room);
        (0..Self::capacity(room)).find(|s| !slots.contains_key(s))
    }

    /// Puts what is on the cursor into the room, merging it with equal stacks first.
    fn settle(&mut self, room: Room, items: &ItemTable) {
        let Some(mut held) = self.cursor.take().filter(|_| !self.copy) else {
            self.copy = false;
            return;
        };
        if room == Room::Box && is_box(&held.item) {
            return;
        }
        let max = max_stack(items, &held);
        if let Some(slots) = self.slots_mut(room) {
            for slot in 0..Self::capacity(room) {
                if let Some(there) = slots.get_mut(&slot).filter(|i| i.same_kind(&held)) {
                    let moved = held.count.min(max - there.count).max(0);
                    there.count += moved;
                    held.count -= moved;
                }
            }
        }
        if held.count > 0
            && let Some(free) = self.free(room)
            && let Some(slots) = self.slots_mut(room)
        {
            slots.insert(free, held);
        }
    }
}

fn max_stack(items: &ItemTable, item: &PresetItem) -> i32 {
    items
        .get(&item.item)
        .map_or(1, |id| items.info(id).max_stack_size.min(64))
}

/// What a click in [`Room::Kit`] or [`Room::Box`] did.
#[derive(Debug, PartialEq)]
enum Done {
    Nothing,
    Changed(Option<(&'static str, f32, f32)>),
    Refused(&'static str),
    /// Leads to another room.
    Enter(Room),
    /// Back to the presets.
    Leave,
}

const PICKUP: Option<(&str, f32, f32)> = Some(("minecraft:entity.item.pickup", 0.7, 1.2));
const COPY: Option<(&str, f32, f32)> = Some(("minecraft:entity.item.pickup", 0.6, 1.4));
const BREAK: Option<(&str, f32, f32)> = Some(("minecraft:entity.item.break", 0.7, 1.6));
const PAGE: Option<(&str, f32, f32)> = Some(("minecraft:ui.button.click", 0.7, 1.2));

impl Editing {
    fn click(&mut self, room: Room, slot: i16, button: i8, click: ClickType, items: &ItemTable) -> Done {
        if click == ClickType::QuickCraft {
            return self.dragged(room, slot, button, items);
        }
        self.drag.clear();
        let Ok(slot) = usize::try_from(slot) else {
            // Outside the window: what is on the cursor is thrown away.
            let throws = matches!(click, ClickType::Pickup | ClickType::Throw);
            return if throws && self.cursor.take().is_some() {
                self.copy = false;
                Done::Changed(None)
            } else {
                Done::Nothing
            };
        };
        if slot < TOP {
            return self.top(room, slot, button, click, items);
        }
        // The client shows the main inventory first, then the hotbar.
        let Some(slot) = inventory_slot(room, slot - TOP) else {
            return Done::Nothing;
        };
        self.own(room, slot, button, click, items)
    }

    fn top(&mut self, room: Room, slot: usize, button: i8, click: ClickType, items: &ItemTable) -> Done {
        let tab = TABS.iter().position(|t| *t == slot);
        let second = self.category == CATEGORIES - 1;
        match slot {
            BANNER => {
                self.category = if second { 0 } else { CATEGORIES - 1 };
                return Done::Changed(PAGE);
            }
            BACK if room == Room::Box => {
                return if self.cursor.is_some() {
                    Done::Refused("editor.cursor-full")
                } else {
                    Done::Enter(Room::Item)
                };
            }
            BACK => return Done::Leave,
            _ => {}
        }
        if let Some(tab) = tab {
            if !second {
                self.category = tab;
                return Done::Changed(PAGE);
            }
            return Done::Nothing;
        }
        if room == Room::Kit
            && let Some(&(_, worn, ..)) = WORN.iter().find(|w| w.0 == slot)
        {
            return self.worn(worn, click, items);
        }
        let (row, col) = (slot / 9, slot % 9);
        if !(1..=3).contains(&row) || !(1..=6).contains(&col) {
            return Done::Nothing;
        }
        let Some(item) = catalog(self.category).into_iter().nth((row - 1) * 6 + col - 1) else {
            return Done::Nothing;
        };
        if room == Room::Box && is_box(&item.item) {
            return Done::Refused("editor.no-nesting");
        }
        match click {
            ClickType::QuickMove => {
                let Some(free) = self.free(room) else {
                    return Done::Refused(if room == Room::Box {
                        "editor.box-full"
                    } else {
                        "editor.full"
                    });
                };
                if let Some(slots) = self.slots_mut(room) {
                    slots.insert(free, item);
                }
                Done::Changed(PICKUP)
            }
            ClickType::Pickup if (0..=1).contains(&button) && self.cursor.is_none() => {
                self.cursor = Some(item);
                self.copy = true;
                Done::Changed(PICKUP)
            }
            _ => Done::Nothing,
        }
    }

    /// An armor slot or the off hand.
    fn worn(&mut self, slot: u8, click: ClickType, items: &ItemTable) -> Done {
        if let Some(held) = &self.cursor {
            let swap = self.preset.items.contains_key(&slot);
            // What comes off needs a place should the editor close now.
            if click != ClickType::Pickup || !fits(slot, &held.item) || swap && self.free(Room::Kit).is_none()
            {
                return Done::Nothing;
            }
            let mut held = held.clone();
            // One piece of armor; the off hand takes the whole stack.
            if slot != 40 {
                held.count = 1.min(max_stack(items, &held));
            }
            self.cursor = self.preset.items.insert(slot, held);
            self.copy = false;
            return Done::Changed(PICKUP);
        }
        if click == ClickType::Throw {
            return match self.preset.items.remove(&slot) {
                Some(_) => Done::Changed(BREAK),
                None => Done::Nothing,
            };
        }
        if !self.preset.items.contains_key(&slot) {
            return Done::Nothing;
        }
        self.at = Some(slot);
        self.inside = None;
        Done::Enter(Room::Item)
    }

    /// A slot of the kit or the box, shown as the player's inventory.
    fn own(&mut self, room: Room, slot: u8, button: i8, click: ClickType, items: &ItemTable) -> Done {
        let there = self.slots(room).get(&slot).cloned();
        match click {
            ClickType::QuickMove if self.cursor.is_none() && there.is_some() => {
                if room == Room::Box {
                    self.inside = Some(slot);
                } else {
                    (self.at, self.inside) = (Some(slot), None);
                }
                return Done::Enter(Room::Item);
            }
            ClickType::Throw if there.is_some() => {
                if let Some(slots) = self.slots_mut(room) {
                    slots.remove(&slot);
                }
                return Done::Changed(BREAK);
            }
            ClickType::Swap if room == Room::Kit && (0..9).contains(&button) && self.cursor.is_none() => {
                let hotbar = button as u8;
                let other = self.preset.items.remove(&hotbar);
                if let Some(item) = there.filter(|_| hotbar != slot) {
                    self.preset.items.remove(&slot);
                    self.preset.items.insert(hotbar, item);
                }
                if let Some(other) = other {
                    self.preset.items.insert(slot, other);
                }
                return Done::Changed(None);
            }
            ClickType::Pickup if (0..=1).contains(&button) => {}
            _ => return Done::Nothing,
        }
        let Some(mut held) = self.cursor.take() else {
            let Some(there) = there else {
                return Done::Nothing;
            };
            self.copy = button == 1;
            self.cursor = Some(there);
            if self.copy {
                return Done::Changed(COPY);
            }
            if let Some(slots) = self.slots_mut(room) {
                slots.remove(&slot);
            }
            return Done::Changed(None);
        };
        if room == Room::Box && is_box(&held.item) {
            self.cursor = Some(held);
            return Done::Refused("editor.no-nesting");
        }
        let max = max_stack(items, &held);
        let put = if button == 1 { 1 } else { held.count };
        match there {
            Some(there) if !there.same_kind(&held) => {
                if self.free(room).is_none() || held.count > max {
                    self.cursor = Some(held);
                    return Done::Nothing;
                }
                if let Some(slots) = self.slots_mut(room) {
                    slots.insert(slot, held);
                }
                self.cursor = Some(there);
                // A real item is on the cursor now.
                self.copy = false;
            }
            there => {
                let had = there.map_or(0, |i| i.count);
                let moved = put.min(max - had).max(0);
                if moved > 0
                    && let Some(slots) = self.slots_mut(room)
                {
                    let mut item = held.clone();
                    item.count = had + moved;
                    slots.insert(slot, item);
                    held.count -= moved;
                }
                if held.count > 0 {
                    self.cursor = Some(held);
                } else {
                    self.copy = false;
                }
            }
        }
        Done::Changed(None)
    }

    /// Spreading a stack over several slots: button 0-2 with the left mouse button, 4-6 with the
    /// right one, for the start, each slot and the end.
    fn dragged(&mut self, room: Room, slot: i16, button: i8, items: &ItemTable) -> Done {
        match button & 3 {
            0 => {
                self.drag.clear();
                Done::Nothing
            }
            1 => {
                let slot = usize::try_from(slot)
                    .ok()
                    .and_then(|s| inventory_slot(room, s.checked_sub(TOP)?));
                if let Some(slot) = slot.filter(|s| !self.drag.contains(s)) {
                    self.drag.push(slot);
                }
                Done::Nothing
            }
            _ => {
                let over = std::mem::take(&mut self.drag);
                let Some(mut held) = self.cursor.clone().filter(|_| !self.copy) else {
                    return Done::Changed(None);
                };
                if over.is_empty() || room == Room::Box && is_box(&held.item) {
                    return Done::Changed(None);
                }
                let max = max_stack(items, &held);
                let each = if button & 4 != 0 {
                    1
                } else {
                    held.count / over.len() as i32
                };
                let Some(slots) = self.slots_mut(room) else {
                    return Done::Changed(None);
                };
                for slot in over {
                    let had = match slots.get(&slot) {
                        Some(there) if !there.same_kind(&held) => continue,
                        there => there.map_or(0, |i| i.count),
                    };
                    let moved = each.min(max - had).min(held.count);
                    if moved > 0 {
                        let mut item = held.clone();
                        item.count = had + moved;
                        slots.insert(slot, item);
                        held.count -= moved;
                    }
                }
                self.cursor = (held.count > 0).then_some(held);
                Done::Changed(None)
            }
        }
    }
}

/// The preset or box slot behind a slot of the player's part of the window (0-26 main, then the
/// hotbar). A box has no hotbar.
fn inventory_slot(room: Room, i: usize) -> Option<u8> {
    match (room, i) {
        (Room::Box, 0..27) => Some(i as u8),
        (Room::Box, _) => None,
        (_, 0..27) => Some(i as u8 + 9),
        (_, 27..36) => Some(i as u8 - 27),
        _ => None,
    }
}

fn editing(inst: &Instance, p: Uuid) -> Option<&Editing> {
    inst.resource::<MenuState>()?.editing.get(&p)
}

fn editing_mut(inst: &mut Instance, p: Uuid) -> Option<&mut Editing> {
    inst.resource_mut::<MenuState>()?.editing.get_mut(&p)
}

pub(super) fn start(inst: &mut Instance, p: Uuid, index: usize, preset: Preset) {
    if let Some(state) = inst.resource_mut::<MenuState>() {
        state.editing.insert(p, Editing::new(index, preset));
    }
    open(inst, p, Page::Editor(Room::Kit));
}

/// Writes the preset as it is now.
pub(super) fn save(inst: &mut Instance, p: Uuid) {
    let Some((index, preset)) = editing(inst, p).map(|e| (e.index, e.preset.clone())) else {
        return;
    };
    context(inst).game.lock().save_preset(p, index, preset);
}

/// The editor is over: the preset is kept and becomes the one the player fights with.
pub(super) fn finish(inst: &mut Instance, p: Uuid) {
    let ctx = context(inst);
    let Some(mut e) = inst
        .resource_mut::<MenuState>()
        .and_then(|s| s.editing.remove(&p))
    else {
        return;
    };
    let room = if e.at.is_some() && e.inside.is_none() && e.target().is_some_and(|i| is_box(&i.item)) {
        Room::Box
    } else {
        Room::Kit
    };
    e.settle(room, inst.item_table());
    let saved = {
        let mut g = ctx.game.lock();
        g.save_preset(p, e.index, e.preset) && {
            g.activate_preset(p, e.index);
            true
        }
    };
    if !inst.is_alive(p) {
        return;
    }
    if saved {
        kits::wear(inst, p, "VANILLA");
    } else {
        say(inst, p, "layout.corrupt", &[]);
    }
}

/// Where closing a room leads.
pub(super) fn parent(inst: &Instance, p: Uuid, room: Room) -> Option<Page> {
    let e = editing(inst, p)?;
    Some(Page::Editor(match room {
        Room::Kit => return None,
        Room::Item if e.inside.is_some() => Room::Box,
        Room::Item => Room::Kit,
        _ => Room::Item,
    }))
}

/// Runs `f` on the working copy with the item table at hand.
fn with<R>(inst: &mut Instance, p: Uuid, f: impl FnOnce(&mut Editing, &ItemTable) -> R) -> Option<R> {
    let mut e = inst.resource_mut::<MenuState>()?.editing.remove(&p)?;
    let result = f(&mut e, inst.item_table());
    inst.resource_mut::<MenuState>()?.editing.insert(p, e);
    Some(result)
}

/// Enters a room, leaving the one before in order.
fn enter(inst: &mut Instance, p: Uuid, to: Room) {
    with(inst, p, |e, table| {
        match to {
            Room::Kit => (e.at, e.inside) = (None, None),
            Room::Box => e.inside = None,
            Room::Trim => {
                let trim = e.target().and_then(|i| i.trim.clone());
                e.trim = trim.unwrap_or_else(|| (DEFAULT_TRIM.0.to_owned(), DEFAULT_TRIM.1.to_owned()));
            }
            // From the kit or out of a box: nothing stays on the cursor.
            Room::Item => e.settle(if e.inside.is_some() { Room::Box } else { Room::Kit }, table),
            _ => {}
        }
    });
    save(inst, p);
}

/// A click in the kit or the box. Answers with what has to wait for the next tick.
pub(super) fn click(inst: &mut Instance, p: Uuid, ev: &InventoryClick) -> Option<(Page, Action)> {
    let page = inst.resource::<MenuState>()?.page(p)?.clone();
    let Page::Editor(room) = page else {
        return None;
    };
    let done = with(inst, p, |e, table| {
        e.click(room, ev.slot, ev.button, ev.click, table)
    })?;
    match done {
        Done::Nothing => None,
        Done::Changed(sound) => {
            if let Some((name, volume, pitch)) = sound {
                inst.sound_to(p, name, volume, pitch);
            }
            open(inst, p, page);
            None
        }
        Done::Refused(key) => {
            inst.sound_to(p, "minecraft:entity.villager.no", 0.7, 1.0);
            say(inst, p, key, &[]);
            None
        }
        Done::Enter(to) => Some((page, Action::Open(Page::Editor(to)))),
        Done::Leave => Some((page, Action::Open(Page::Presets))),
    }
}

/// Before a page opens: rooms are entered, and leaving the kit for another menu ends the editing.
pub(super) fn moving(inst: &mut Instance, p: Uuid, to: &Page) {
    let Some(state) = inst.resource::<MenuState>() else {
        return;
    };
    let from = state.page(p).cloned();
    match (from, to) {
        (from, Page::Editor(to)) if !matches!(&from, Some(Page::Editor(f)) if f == to) => enter(inst, p, *to),
        (_, Page::Editor(_)) => {}
        (Some(Page::Editor(_)), _) => {
            let name = editing(inst, p).map(|e| e.preset.name.clone());
            finish(inst, p);
            if let Some(name) = name {
                say(inst, p, "presets.saved", &[("name", txt(name))]);
            }
        }
        _ => {}
    }
}

// ------------------------------------------------------------------ drawing

fn layer(pattern: &str, color: &str) -> meteus_sim::item::BannerPatternLayer {
    meteus_sim::item::BannerPatternLayer {
        pattern: mc_nbt::Tag::String(pattern.into()),
        color: color.into(),
    }
}

/// The item with the editor's hints under it.
fn drawn(panel: &Panel<'_>, item: &PresetItem, hints: &str) -> ItemStack {
    let mut stack = item.to_stack(panel.inst.item_table());
    if !hints.is_empty() {
        stack.set(Comp::Lore(panel.text(hints, &[])));
    }
    stack
}

fn catalogue(panel: &mut Panel<'_>, e: &Editing) {
    for (i, item) in catalog(e.category).into_iter().take(18).enumerate() {
        let slot = (1 + i / 6) * 9 + 1 + i % 6;
        panel.set(slot, drawn(panel, &item, "editor.hint-catalog"));
    }
    let second = e.category == CATEGORIES - 1;
    let (key, color, end) = if second {
        ("editor.page-up", "red", "minecraft:triangle_top")
    } else {
        ("editor.page-down", "lime", "minecraft:triangle_bottom")
    };
    panel.show(BANNER, "black_banner", key, &[]);
    panel.items[BANNER].set(Comp::BannerPatterns(vec![
        layer("minecraft:stripe_center", color),
        layer(end, color),
    ]));
    let tabs: &[(usize, &str, &str)] = if second {
        &[(17, "nether_star", "editor.tab-3")]
    } else {
        &[
            (17, "diamond_sword", "editor.tab-0"),
            (26, "ender_pearl", "editor.tab-1"),
            (35, "splash_potion:long_fire_resistance", "editor.tab-2"),
        ]
    };
    for &(slot, item, key) in tabs {
        panel.show(slot, item, key, &[]);
    }
}

pub(super) fn render(panel: &mut Panel<'_>, p: Uuid, room: Room) {
    let inst = panel.inst;
    let Some(e) = editing(inst, p) else {
        return;
    };
    match room {
        Room::Kit | Room::Box => {
            catalogue(panel, e);
            let mut view = Inventory::default();
            if room == Room::Box {
                panel.title("editor.box-title", &[]);
                panel.show(BACK, "barrier", "editor.back-box", &[]);
                view.items[..9].fill(pane(inst, "pink"));
            } else {
                panel.title("editor.title", &[("name", txt(&e.preset.name))]);
                panel.show(BACK, "barrier", "editor.back-kit", &[]);
                for (slot, worn, empty, name) in WORN {
                    match e.preset.items.get(&worn) {
                        Some(item) => panel.set(slot, drawn(panel, item, "editor.hint-worn")),
                        None => panel.show(slot, empty, "editor.empty-worn", &[("name", txt(name))]),
                    }
                }
            }
            for (&slot, item) in e.slots(room).range(..Editing::capacity(room)) {
                let at = usize::from(slot) + if room == Room::Box { 9 } else { 0 };
                view.items[at] = drawn(panel, item, "editor.hint-own");
            }
            let cursor = e.cursor.as_ref().map(|c| c.to_stack(inst.item_table()));
            panel.view = Some((view, cursor.unwrap_or_default()));
        }
        _ => {
            let Some(item) = e.target() else {
                return;
            };
            match room {
                Room::Enchantments => enchantments(panel, item),
                Room::Material => material(panel, item),
                Room::Trim => trims(panel, e, item),
                _ => {
                    let back = if e.inside.is_some() { Room::Box } else { Room::Kit };
                    item_room(panel, item, back);
                }
            }
        }
    }
}

/// Buttons of the item room, spread around slot 40.
fn item_buttons(item: &PresetItem) -> Vec<(usize, Room)> {
    let class = Class::of(&item.item);
    let mut rooms = Vec::new();
    if class.is_some_and(Class::is_armor) {
        rooms.push(Room::Trim);
    }
    if class.is_some() {
        rooms.push(Room::Enchantments);
    }
    if !materials(&item.item).is_empty() {
        rooms.push(Room::Material);
    }
    if is_box(&item.item) {
        rooms.push(Room::Box);
    }
    let first = 41 - rooms.len();
    rooms
        .into_iter()
        .enumerate()
        .map(|(i, room)| (first + 2 * i, room))
        .collect()
}

fn item_room(panel: &mut Panel<'_>, item: &PresetItem, back: Room) {
    panel.title("editor.item-title", &[]);
    let ring = pane(panel.inst, "light_blue");
    for slot in RING {
        panel.set(slot, ring.clone());
    }
    panel.set(PREVIEW, drawn(panel, item, "editor.hint-rename"));
    panel.act(PREVIEW, Action::Edit(Edit::Rename));
    for (slot, room) in item_buttons(item) {
        let (icon, key) = match room {
            Room::Trim => ("netherite_upgrade_smithing_template", "editor.to-trim"),
            Room::Enchantments => ("enchanting_table", "editor.to-enchantments"),
            Room::Material => ("netherite_scrap", "editor.to-material"),
            _ => ("shulker_box", "editor.to-box"),
        };
        panel.show(slot, icon, key, &[]);
        panel.go(slot, Page::Editor(room));
    }
    panel.show(BACK, "barrier", "editor.back-item", &[]);
    panel.go(BACK, Page::Editor(back));
}

fn enchantments(panel: &mut Panel<'_>, item: &PresetItem) {
    panel.title("editor.enchantments-title", &[]);
    let list = Class::of(&item.item).map_or(&[][..], Class::enchantments);
    for (i, &name) in list.iter().take(14).enumerate() {
        let Some((max, icon)) = enchantment(name) else {
            continue;
        };
        let slot = 10 + i / 7 * 9 + i % 7;
        let level = item.level(name);
        let conflict = item.conflict(name).map(enchantment_name);
        panel.show(
            slot,
            icon,
            if conflict.is_some() {
                "editor.enchantment-conflict"
            } else {
                "editor.enchantment"
            },
            &[
                ("name", Arg::Part(enchantment_name(name))),
                ("other", Arg::Part(conflict.unwrap_or_else(Component::empty))),
                (
                    "level",
                    mini(format!("<{}>{level}", if level > 0 { "green" } else { "red" })),
                ),
                ("max", txt(max)),
            ],
        );
        if level > 0 {
            panel.glint(slot);
        }
        panel.act(slot, Action::Edit(Edit::Cycle(name)));
    }
    panel.show(39, "grindstone", "editor.reset", &[]);
    panel.act(39, Action::Edit(Edit::ClearEnchantments));
    panel.show(41, "barrier", "common.back-arrow", &[]);
    panel.go(41, Page::Editor(Room::Item));
}

/// The client's own name of an enchantment, in its language.
fn enchantment_name(name: &str) -> Component {
    Component::translatable(format!("enchantment.minecraft.{name}"), vec![])
}

fn material(panel: &mut Panel<'_>, item: &PresetItem) {
    panel.title("editor.material-title", &[]);
    for (i, material) in materials(&item.item).into_iter().enumerate() {
        panel.set(10 + i, plain_icon(panel.inst, &material));
        if material == item.item {
            panel.glint(10 + i);
        }
        panel.act(10 + i, Action::Edit(Edit::Material(material)));
    }
}

fn trims(panel: &mut Panel<'_>, e: &Editing, item: &PresetItem) {
    panel.title("editor.trim-title", &[]);
    let (material, pattern) = &e.trim;
    let choice = |panel: &mut Panel<'_>, slot: usize, icon: &str, on: bool, name: Component, edit: Edit| {
        let key = if on { "editor.choice-on" } else { "editor.choice" };
        panel.show(slot, icon, key, &[("name", Arg::Part(name))]);
        if on {
            panel.glint(slot);
        }
        panel.act(slot, Action::Edit(edit));
    };
    for (i, name) in TRIM_PATTERNS.into_iter().enumerate() {
        let title = Component::translatable(format!("trim_pattern.minecraft.{name}"), vec![]);
        let icon = format!("{name}_armor_trim_smithing_template");
        choice(panel, i, &icon, name == pattern, title, Edit::Pattern(name));
    }
    for (i, (name, icon)) in TRIM_MATERIALS.into_iter().enumerate() {
        let title = Component::translatable(format!("trim_material.minecraft.{name}"), vec![]);
        choice(
            panel,
            27 + i,
            icon,
            name == material,
            title,
            Edit::TrimMaterial(name),
        );
    }
    let preview = drawn(panel, item, "");
    panel.set(22, preview);
    panel.show(40, "grindstone", "editor.remove-trim", &[]);
    panel.act(40, Action::Edit(Edit::RemoveTrim));
    panel.show(44, "barrier", "editor.back-item", &[]);
    panel.go(44, Page::Editor(Room::Item));
}

/// A change to the item being edited.
#[derive(Clone, Debug)]
pub enum Edit {
    Rename,
    Cycle(&'static str),
    ClearEnchantments,
    Material(String),
    Pattern(&'static str),
    TrimMaterial(&'static str),
    RemoveTrim,
}

pub(super) fn act(inst: &mut Instance, p: Uuid, edit: Edit) {
    let Some(Page::Editor(room)) = inst.resource::<MenuState>().and_then(|s| s.page(p)).cloned() else {
        return;
    };
    let Some(e) = editing_mut(inst, p) else {
        return;
    };
    let trim = &mut e.trim;
    match &edit {
        Edit::Pattern(name) => (*name).clone_into(&mut trim.1),
        Edit::TrimMaterial(name) => (*name).clone_into(&mut trim.0),
        _ => {}
    }
    let trim = trim.clone();
    let Some(item) = e.target_mut() else {
        return;
    };
    let mut to = room;
    let sound = match edit {
        Edit::Rename => {
            prompt::ask(inst, p, Prompt::ItemName);
            return;
        }
        Edit::Cycle(name) => match item.cycle(name) {
            Some(0) => ("minecraft:ui.button.click", 0.5, 0.8),
            Some(_) => ("minecraft:block.enchantment_table.use", 0.8, 1.2),
            None => ("minecraft:entity.villager.no", 0.5, 1.0),
        },
        Edit::ClearEnchantments => {
            item.enchants.clear();
            ("minecraft:block.grindstone.use", 1.0, 1.0)
        }
        Edit::Material(material) => {
            if !item.change_material(&material) {
                return;
            }
            to = Room::Item;
            ("minecraft:ui.button.click", 0.8, 1.2)
        }
        Edit::Pattern(_) | Edit::TrimMaterial(_) => {
            item.trim = Some(trim);
            ("minecraft:ui.button.click", 0.6, 1.2)
        }
        Edit::RemoveTrim => {
            item.trim = None;
            ("minecraft:block.grindstone.use", 1.0, 1.0)
        }
    };
    inst.sound_to(p, sound.0, sound.1, sound.2);
    open(inst, p, Page::Editor(to));
}

/// The new name typed in chat, or `None` when the player gave up. Reopens the item.
pub(super) fn renamed(inst: &mut Instance, p: Uuid, text: Option<&str>) {
    if let Some(item) = editing_mut(inst, p).and_then(Editing::target_mut) {
        match text.map(str::trim) {
            Some("reset" | "초기화") => item.name = None,
            Some(text) => {
                if !item.rename(text) {
                    say(inst, p, "editor.bad-name", &[]);
                }
            }
            None => {}
        }
        open(inst, p, Page::Editor(Room::Item));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kits::KitRegistry;

    const L: (i8, ClickType) = (0, ClickType::Pickup);
    const R: (i8, ClickType) = (1, ClickType::Pickup);
    const SHIFT: (i8, ClickType) = (0, ClickType::QuickMove);
    const Q: (i8, ClickType) = (0, ClickType::Throw);

    fn table() -> &'static ItemTable {
        &crate::test_support::sim_ctx().globals.items
    }

    fn editor() -> Editing {
        let kits = KitRegistry::new();
        Editing::new(0, Preset::from_kit(kits.get("VANILLA").unwrap(), 0))
    }

    impl Editing {
        fn press(&mut self, room: Room, slot: usize, (button, click): (i8, ClickType)) -> Done {
            self.click(room, slot as i16, button, click, table())
        }
    }

    /// Hotbar slot `i` in the window.
    fn hotbar(i: usize) -> usize {
        TOP + 27 + i
    }

    #[test]
    fn items_come_from_the_catalogue_and_leave_by_throwing() {
        let mut e = editor();
        e.preset.items.clear();
        assert_eq!(e.press(Room::Kit, 10, SHIFT), Done::Changed(PICKUP));
        assert_eq!(e.preset.items[&0].item, "minecraft:netherite_helmet");
        assert_eq!(e.press(Room::Kit, 16, L), Done::Nothing, "not a catalogue slot");
        assert_eq!(e.press(Room::Kit, 26, L), Done::Changed(PAGE));
        e.press(Room::Kit, 10, L);
        assert_eq!(e.cursor.as_ref().unwrap().count, 16, "ender pearls");
        assert_eq!(e.press(Room::Kit, 11, L), Done::Nothing, "the hand is full");
        e.press(Room::Kit, hotbar(3), R);
        e.press(Room::Kit, hotbar(3), L);
        assert_eq!(e.preset.items[&3].count, 16);
        assert!(e.cursor.is_none());
        // Right click copies, a click outside throws the copy away.
        e.press(Room::Kit, hotbar(3), R);
        assert!(e.copy && e.preset.items.contains_key(&3));
        assert_eq!(
            e.click(Room::Kit, -999, 0, ClickType::Pickup, table()),
            Done::Changed(None)
        );
        assert!(e.cursor.is_none());
        assert_eq!(e.press(Room::Kit, hotbar(3), Q), Done::Changed(BREAK));
        assert!(!e.preset.items.contains_key(&3));
        // Fill the kit: the 37th item is refused.
        while e.free(Room::Kit).is_some() {
            e.press(Room::Kit, 13, SHIFT);
        }
        assert_eq!(e.press(Room::Kit, 13, SHIFT), Done::Refused("editor.full"));
        assert_eq!(e.press(Room::Kit, BANNER, L), Done::Changed(PAGE));
        assert_eq!(e.category, 3);
        assert_eq!(
            e.press(Room::Kit, 26, L),
            Done::Nothing,
            "one category on the second page"
        );
    }

    #[test]
    fn armor_slots_take_only_their_piece() {
        let mut e = editor();
        e.press(Room::Kit, 11, L);
        assert_eq!(
            e.press(Room::Kit, 47, L),
            Done::Nothing,
            "a chestplate is no helmet"
        );
        assert_eq!(
            e.press(Room::Kit, 48, L),
            Done::Nothing,
            "no room for the old one"
        );
        e.preset.items.remove(&20);
        assert_eq!(e.press(Room::Kit, 48, L), Done::Changed(PICKUP));
        assert!(!e.copy, "the old chestplate is on the cursor");
        e.settle(Room::Kit, table());
        assert!(e.preset.items[&20].item.ends_with("_chestplate"));
        assert_eq!(e.press(Room::Kit, 48, L), Done::Enter(Room::Item));
        assert_eq!(e.at, Some(38));
        assert_eq!(e.press(Room::Kit, 48, Q), Done::Changed(BREAK));
        assert_eq!(e.press(Room::Kit, 48, L), Done::Nothing);
    }

    #[test]
    fn boxes_hold_27_items_and_no_boxes() {
        let mut e = editor();
        e.preset.items.clear();
        e.category = 3;
        // The shulker box is the 11th item.
        e.press(Room::Kit, 23, SHIFT);
        assert!(is_box(&e.preset.items[&0].item));
        (e.at, e.inside) = (Some(0), None);
        assert_eq!(e.press(Room::Box, 23, SHIFT), Done::Refused("editor.no-nesting"));
        e.cursor = Some(e.preset.items[&0].clone());
        assert_eq!(e.press(Room::Box, TOP, L), Done::Refused("editor.no-nesting"));
        assert_eq!(e.press(Room::Box, BACK, L), Done::Refused("editor.cursor-full"));
        e.settle(Room::Box, table());
        assert!(e.preset.items[&0].contents.is_empty());
        for _ in 0..27 {
            assert_eq!(e.press(Room::Box, 10, SHIFT), Done::Changed(PICKUP));
        }
        assert_eq!(e.press(Room::Box, 10, SHIFT), Done::Refused("editor.box-full"));
        assert_eq!(
            e.press(Room::Box, hotbar(0), L),
            Done::Nothing,
            "the hotbar is locked"
        );
        assert_eq!(e.press(Room::Box, TOP + 5, SHIFT), Done::Enter(Room::Item));
        assert_eq!(e.target().unwrap().item, "minecraft:oak_log");
        assert!(e.preset.valid(KitRegistry::new().get("VANILLA").unwrap()));
    }

    #[test]
    fn dragging_spreads_a_stack_without_making_more() {
        let mut e = editor();
        e.preset.items.clear();
        e.category = 1;
        e.press(Room::Kit, 11, SHIFT);
        e.press(Room::Kit, hotbar(0), L);
        let drag = |e: &mut Editing, kind: i8, slots: &[usize]| {
            e.click(Room::Kit, -999, kind, ClickType::QuickCraft, table());
            for s in slots {
                e.click(Room::Kit, *s as i16, kind + 1, ClickType::QuickCraft, table());
            }
            e.click(Room::Kit, -999, kind + 2, ClickType::QuickCraft, table())
        };
        // The catalogue is no place to spread over.
        drag(&mut e, 0, &[hotbar(0), hotbar(1), hotbar(2), 10]);
        let count = |e: &Editing| {
            let held = e.cursor.as_ref().map_or(0, |c| c.count);
            held + e.preset.items.values().map(|i| i.count).sum::<i32>()
        };
        assert_eq!((e.preset.items[&1].count, count(&e)), (21, 64));
        drag(&mut e, 4, &[hotbar(3)]);
        assert_eq!((e.preset.items[&3].count, count(&e)), (1, 64));
        // Every other click on every slot, at random: nothing appears from nowhere, everything
        // stays a valid preset.
        let kits = KitRegistry::new();
        let kit = kits.get("VANILLA").unwrap();
        let mut seed = 7u32;
        let clicks = [
            L,
            R,
            SHIFT,
            Q,
            (1, ClickType::QuickMove),
            (4, ClickType::Swap),
            (40, ClickType::Swap),
        ];
        for _ in 0..20_000 {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let slot = (seed >> 8) as i16 % 95 - 3;
            let (button, click) = clicks[(seed >> 24) as usize % clicks.len()];
            e.click(Room::Kit, slot, button, click, table());
            (e.at, e.inside) = (None, None);
        }
        e.settle(Room::Kit, table());
        assert!(e.preset.valid(kit));
        assert!(e.preset.items.len() <= 41);
    }
}
