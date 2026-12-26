//! Choosing a kit, arranging its items (`KitSelectorMenu`, `KitCustomizeSelectMenu`,
//! `KitCustomizeMenu`) and the list of `VANILLA` presets (`VanillaKitsMenu`).
use super::*;
use crate::kits::{KitDef, completed_layout};
use crate::vanilla::{PRESETS, Preset};
use meteus_sim::hooks::InventoryClick;
use meteus_sim::menu::INV_SIZE;
use std::collections::BTreeMap;

pub(super) const SLOTS: [usize; 21] = [
    10, 11, 12, 13, 14, 15, 16, 19, 20, 21, 22, 23, 24, 25, 28, 29, 30, 31, 32, 33, 34,
];
const PRESET_SLOTS: [usize; PRESETS] = [11, 13, 15, 29, 31, 33];

/// The item that stands for a kit.
pub(super) fn symbol(kit: &KitDef) -> String {
    match &kit.icon_potion {
        Some(potion) => {
            let potion = potion.strip_prefix("minecraft:").unwrap_or(potion);
            format!("{}:{potion}", kit.icon)
        }
        None => kit.icon.clone(),
    }
}

/// Personal arrangement of a kit's items, or the common one for administrators.
#[derive(Clone, Debug)]
pub struct Layout {
    pub(super) kit: String,
    pub(super) common: bool,
    /// Which of the kit's items lies in each slot.
    placed: [Option<u8>; INV_SIZE],
    cursor: Option<u8>,
    dirty: bool,
}

impl Layout {
    fn load(g: &PvpNetwork, p: Uuid, kit: &KitDef, common: bool) -> Self {
        let own = g.layouts.get(&p).and_then(|m| m.get(&kit.id));
        let layout = own.filter(|_| !common).unwrap_or(&kit.layout);
        Self::arrange(kit, layout, common)
    }

    fn arrange(kit: &KitDef, layout: &BTreeMap<usize, usize>, common: bool) -> Self {
        let mut placed = [None; INV_SIZE];
        let to = completed_layout(layout);
        for origin in 0..INV_SIZE {
            if spec(kit, origin).is_some() {
                placed[to[origin]] = Some(origin as u8);
            }
        }
        Self {
            kit: kit.id.clone(),
            common,
            placed,
            cursor: None,
            dirty: false,
        }
    }

    /// Puts what is on the cursor back into a free slot.
    fn settle(&mut self) {
        if let Some(origin) = self.cursor.take() {
            let home = usize::from(origin);
            let free = std::iter::once(home)
                .chain(0..36)
                .chain([40])
                .find(|&s| self.placed[s].is_none());
            if let Some(slot) = free {
                self.placed[slot] = Some(origin);
            }
        }
    }

    fn map(&self) -> BTreeMap<usize, usize> {
        self.placed
            .iter()
            .enumerate()
            .filter_map(|(slot, origin)| Some((usize::from((*origin)?), slot)))
            .filter(|(origin, slot)| origin != slot)
            .collect()
    }
}

/// The kit's item with an index of 0-40.
fn spec(kit: &KitDef, origin: usize) -> Option<&crate::kits::KitItemSpec> {
    match origin {
        0..36 => kit.items.get(origin)?.as_ref(),
        36..40 => kit.armor[39 - origin].as_ref(),
        _ => kit.offhand.as_ref(),
    }
}

/// Players in the practice hub who hold each kit.
fn users(h: &HubService, g: &PvpNetwork, kit: &str) -> usize {
    let snap = h.snapshot.read();
    snap.players
        .values()
        .filter(|who| who.instance == "pvp_ffa")
        .filter(|who| g.selected.get(&who.uuid).map_or("SWORD", String::as_str) == kit)
        .count()
}

fn selector(panel: &mut Panel<'_>, h: &HubService, g: &PvpNetwork, p: Uuid, index: usize, edit: bool) {
    panel.title(if edit { "customize.title" } else { "kits.title" }, &[]);
    panel.border("black");
    let inner = pane(panel.inst, "gray");
    for item in panel.items.iter_mut().filter(|i| i.is_empty()) {
        *item = inner.clone();
    }
    let selected = g.selected.get(&p).map_or("SWORD", String::as_str);
    if edit {
        panel.show(4, "crafting_table", "customize.info", &[]);
    } else {
        let name = g.kits.get(selected).map_or("없음", |k| &k.display_name);
        panel.show(4, "book", "kits.info", &[("kit", txt(name))]);
        panel.show(45, "crafting_table", "kits.customize", &[]);
        panel.go(45, Page::Customize(0));
    }
    let kits = g.kits.display_kits();
    let pages = kits.len().div_ceil(SLOTS.len()).max(1);
    let index = index.min(pages - 1);
    for (slot, kit) in SLOTS.into_iter().zip(kits.iter().skip(index * SLOTS.len())) {
        let name = format!(
            "<{0}><bold>{1}<name></bold></{0}>",
            kit.color,
            if selected == kit.id && !edit { "✔ " } else { "" }
        );
        // The name goes in as a value: administrators may write anything into it.
        let args = |name: String| [("title", mini(name)), ("name", txt(&kit.display_name))];
        let edit_action = if kit.id == "VANILLA" {
            Action::Open(Page::Presets)
        } else {
            Action::Layout(kit.id.clone())
        };
        if edit {
            panel.show(slot, &symbol(kit), "customize.kit", &args(name));
            panel.act(slot, edit_action);
            continue;
        }
        let [title, name] = args(name);
        let chosen = if selected == kit.id {
            "<green>현재 선택된 킷</green>"
        } else {
            ""
        };
        let right = if kit.id == "VANILLA" {
            "바닐라 프리셋 관리"
        } else {
            "개인 배치 커스터마이징"
        };
        panel.show(
            slot,
            &symbol(kit),
            "kits.kit",
            &[
                title,
                name,
                ("selected", mini(chosen)),
                ("count", txt(users(h, g, &kit.id))),
                ("right", txt(right)),
            ],
        );
        panel.click(slot, Action::Kit(kit.id.clone()));
        panel.right(slot, edit_action);
        panel
            .buttons
            .insert((slot, Press::ShiftRight), Action::ResetLayout(kit.id.clone()));
    }
    let (previous, next) = if edit { (45, 53) } else { (47, 51) };
    let to = |i| if edit { Page::Customize(i) } else { Page::Kits(i) };
    if index > 0 {
        panel.turn(previous, "common.previous-page", to(index - 1));
    }
    if index + 1 < pages {
        panel.turn(next, "common.next-page", to(index + 1));
    }
    panel.close(49, "common.close-bold");
}

fn presets(panel: &mut Panel<'_>, g: &PvpNetwork, p: Uuid) {
    let name = g.kits.get("VANILLA").map_or("", |k| &k.display_name);
    panel.title("presets.title", &[("kit", txt(name))]);
    let own = g.vanilla.get(&p);
    let active = g.active_preset(p).map(|(i, _)| i);
    for (index, slot) in PRESET_SLOTS.into_iter().enumerate() {
        if let Some(preset) = own.and_then(|o| o.get(&index)) {
            let on = active == Some(index);
            panel.show(
                slot,
                "writable_book",
                if on { "presets.active" } else { "presets.other" },
                &[("name", txt(&preset.name))],
            );
            if on {
                panel.glint(slot);
            }
            panel.click(slot, Action::Preset(index));
            panel.right(slot, Action::EditPreset(index));
            panel
                .buttons
                .insert((slot, Press::ShiftRight), Action::DeletePreset(index));
        } else {
            let (item, key) = if index < 3 {
                ("writable_book", "presets.empty")
            } else {
                ("pink_stained_glass_pane", "presets.free")
            };
            panel.show(slot, item, key, &[("number", txt(index + 1))]);
            panel.act(slot, Action::EditPreset(index));
        }
    }
    panel.show(49, "barrier", "common.back-arrow", &[]);
    panel.go(49, Page::Customize(0));
}

pub(super) fn layout_page(panel: &mut Panel<'_>, g: &PvpNetwork, p: Uuid) {
    let state = panel.inst.resource::<MenuState>();
    let Some(layout) = state.and_then(|s| s.layouts.get(&p)).cloned() else {
        return;
    };
    let Some(kit) = g.kits.get(&layout.kit) else {
        return;
    };
    let name = [("kit", txt(&kit.display_name))];
    let (title, reset, save) = if layout.common {
        ("layout.title-common", "layout.reset-common", "layout.save-common")
    } else {
        ("layout.title", "layout.reset", "layout.save")
    };
    panel.title(title, &name);
    let items = panel.inst.item_table();
    let stack = |origin: Option<u8>| {
        origin
            .and_then(|o| spec(kit, usize::from(o))?.to_item_stack(items))
            .unwrap_or_default()
    };
    for (slot, origin) in layout.placed.iter().enumerate() {
        panel.set(slot, stack(*origin));
    }
    let filler = pane(panel.inst, "gray");
    for slot in 41..54 {
        panel.set(slot, filler.clone());
    }
    for slot in 41..45 {
        panel.show(slot, "gray_stained_glass_pane", "layout.guide", &[]);
    }
    panel.show(45, "barrier", reset, &[]);
    panel.click(45, Action::LayoutReset);
    panel.show(49, "lime_dye", save, &[]);
    panel.click(49, Action::LayoutSave);
    let own = panel.inst.inventory(p).cloned().unwrap_or_default();
    panel.view = Some((own, stack(layout.cursor)));
}

pub(super) fn render(panel: &mut Panel<'_>, h: &HubService, g: &PvpNetwork, p: Uuid, page: &Page) {
    match page {
        Page::Kits(index) => selector(panel, h, g, p, *index, false),
        Page::Customize(index) => selector(panel, h, g, p, *index, true),
        Page::Presets => presets(panel, g, p),
        _ => layout_page(panel, g, p),
    }
}

/// Moves an item inside the arrangement: left clicks on its own 41 slots.
pub(super) fn layout_click(inst: &mut Instance, p: Uuid, ev: &InventoryClick) {
    let slot = usize::try_from(ev.slot).ok().filter(|s| *s < INV_SIZE);
    let Some(state) = inst.resource_mut::<MenuState>() else {
        return;
    };
    let (Some(slot), Some(layout), Some(page)) = (
        slot.filter(|_| ev.click == ClickType::Pickup && ev.button == 0),
        state.layouts.get_mut(&p),
        state.views.get(&p).map(|v| v.page.clone()),
    ) else {
        return;
    };
    let foreign = layout.cursor.is_some_and(|origin| usize::from(origin) != slot);
    if (36..40).contains(&slot) && foreign {
        inst.sound_to(p, "minecraft:entity.villager.no", 0.7, 1.0);
        say(inst, p, "layout.armor", &[]);
        return;
    }
    if layout.cursor.is_none() && layout.placed[slot].is_none() {
        return;
    }
    std::mem::swap(&mut layout.cursor, &mut layout.placed[slot]);
    layout.dirty = true;
    open(inst, p, page);
}

/// Keeps a changed arrangement when its menu goes away.
pub(super) fn layout_left(inst: &mut Instance, p: Uuid) {
    let layout = inst
        .resource_mut::<MenuState>()
        .and_then(|s| s.layouts.remove(&p));
    if let Some(layout) = layout.filter(|l| l.dirty) {
        store(inst, p, layout);
    }
}

fn store(inst: &mut Instance, p: Uuid, mut layout: Layout) {
    layout.settle();
    let map = layout.map();
    let ctx = context(inst);
    let admin = admin::allowed(&ctx.hub.lock(), p);
    let name = {
        let mut g = ctx.game.lock();
        let Some(kit) = g.kits.get(&layout.kit) else {
            return;
        };
        let name = kit.display_name.clone();
        let saved = if layout.common {
            admin && g.edit_kit(&layout.kit, |k| k.layout = map.clone())
        } else {
            g.save_layout(p, &layout.kit, map)
        };
        if !saved {
            drop(g);
            say(inst, p, "layout.corrupt", &[]);
            return;
        }
        name
    };
    let key = if layout.common {
        "layout.saved-common"
    } else {
        "layout.saved"
    };
    say(inst, p, key, &[("kit", txt(name))]);
    wear(inst, p, &layout.kit);
}

/// Gives the changed kit to a player of the practice hub who wears it and is not fighting.
pub(super) fn wear(inst: &mut Instance, p: Uuid, id: &str) {
    let own = context(inst)
        .game
        .lock()
        .layouts
        .get(&p)
        .cloned()
        .unwrap_or_default();
    inst.resource_scope(|inst, st: &mut PvpArenaState| {
        let map = own.get(id).cloned();
        st.custom_layouts.insert(p, own);
        if st.available(p) && st.active_kit(p).id == id {
            st.active_kit(p).apply(inst, p, map.as_ref());
        }
    });
}

/// `킷 선택`: takes the kit to the practice hub, or to the POT arena for its own kit.
fn select(inst: &mut Instance, p: Uuid, id: &str) {
    let ctx = context(inst);
    let shown = {
        let g = ctx.game.lock();
        let Some(kit) = g.kits.get(id) else {
            return;
        };
        let preset = g.active_preset(p).filter(|_| kit.id == "VANILLA");
        preset.map_or_else(|| kit.display_name.clone(), |(_, preset)| preset.name.clone())
    };
    close(inst, p);
    let pot = id == "NPOT";
    if inst.name() == "pvp_ffa" && !pot {
        let ok = inst
            .resource_scope(|inst, st: &mut PvpArenaState| st.select_kit(inst, p, id))
            .unwrap_or(false);
        if !ok {
            return;
        }
    } else if inst.name() == "pvp_pot" && matches!(id, "NPOT" | "DPOT") {
        ctx.game.lock().select(p, id);
        inst.resource_scope(|inst, st: &mut crate::pot::PotState| {
            st.selected_kit.insert(p, id.to_owned());
            st.give_pot_kit(inst, p);
        });
    } else {
        ctx.game.lock().select(p, id);
        inst.transfer(p, if pot { "pvp_pot" } else { "pvp_ffa" });
    }
    say(inst, p, "kits.selected", &[("kit", txt(shown))]);
    inst.sound_to(p, "minecraft:entity.player.levelup", 0.8, 1.5);
}

/// Opens the arrangement of a kit, or the presets for `VANILLA`.
pub(super) fn open_layout(inst: &mut Instance, p: Uuid, id: &str, common: bool) {
    let layout = {
        let ctx = context(inst);
        let g = ctx.game.lock();
        g.kits.get(id).map(|kit| Layout::load(&g, p, kit, common))
    };
    let (Some(layout), Some(state)) = (layout, inst.resource_mut::<MenuState>()) else {
        return;
    };
    state.layouts.insert(p, layout);
    let page = if common {
        Page::Admin(admin::AdminPage::Items)
    } else {
        Page::Layout
    };
    open(inst, p, page);
}

pub(super) fn act(inst: &mut Instance, p: Uuid, page: Page, action: Action) {
    let playing = matches!(action, Action::Kit(_) | Action::Preset(_));
    let reason = if playing {
        restriction(inst, p, "킷을 변경할", false)
    } else {
        customize_restriction(inst, p)
    };
    if let Some(reason) = reason {
        refuse(inst, p, &reason);
        return;
    }
    let ctx = context(inst);
    match action {
        Action::Kit(id) => select(inst, p, &id),
        Action::Layout(id) => open_layout(inst, p, &id, false),
        Action::ResetLayout(id) => {
            let name = {
                let mut g = ctx.game.lock();
                g.clear_layout(p, &id);
                g.kits.get(&id).map(|k| k.display_name.clone())
            };
            say(
                inst,
                p,
                "layout.cleared",
                &[("kit", txt(name.unwrap_or_default()))],
            );
            inst.sound_to(p, "minecraft:entity.item.break", 1.0, 1.0);
            wear(inst, p, &id);
            open(inst, p, page);
        }
        Action::LayoutReset => {
            let Some(old) = inst.resource::<MenuState>().and_then(|s| s.layouts.get(&p)) else {
                return;
            };
            let (id, common) = (old.kit.clone(), old.common);
            let admin = admin::allowed(&ctx.hub.lock(), p);
            let fresh = {
                let mut g = ctx.game.lock();
                if common {
                    if !admin || !g.edit_kit(&id, |k| k.layout.clear()) {
                        return;
                    }
                } else {
                    g.clear_layout(p, &id);
                }
                g.kits
                    .get(&id)
                    .map(|k| (Layout::load(&g, p, k, common), k.display_name.clone()))
            };
            if let (Some((layout, name)), Some(state)) = (fresh, inst.resource_mut::<MenuState>()) {
                state.layouts.insert(p, layout);
                let key = if common {
                    "layout.cleared-common"
                } else {
                    "layout.cleared"
                };
                say(inst, p, key, &[("kit", txt(name))]);
            }
            wear(inst, p, &id);
            open(inst, p, page);
        }
        Action::LayoutSave => {
            let layout = inst
                .resource_mut::<MenuState>()
                .and_then(|s| s.layouts.remove(&p));
            let back = match page {
                Page::Admin(page) => page.parent().unwrap_or(Page::Main),
                _ => Page::Customize(0),
            };
            if let Some(layout) = layout {
                store(inst, p, layout);
            }
            open(inst, p, back);
        }
        Action::Preset(index) => {
            {
                let mut g = ctx.game.lock();
                if !g.vanilla.get(&p).is_some_and(|o| o.contains_key(&index)) {
                    return;
                }
                g.activate_preset(p, index);
            }
            select(inst, p, "VANILLA");
        }
        Action::EditPreset(index) if index < PRESETS => {
            let preset = {
                let g = ctx.game.lock();
                let own = g.vanilla.get(&p).and_then(|o| o.get(&index)).cloned();
                own.or_else(|| Some(Preset::from_kit(g.kits.get("VANILLA")?, index)))
            };
            if let Some(preset) = preset {
                editor::start(inst, p, index, preset);
            }
        }
        Action::DeletePreset(index) => {
            let gone = ctx.game.lock().delete_preset(p, index);
            if let Some(preset) = gone {
                say(inst, p, "presets.deleted", &[("name", txt(preset.name))]);
                inst.sound_to(p, "minecraft:entity.item.break", 1.0, 1.0);
                wear(inst, p, "VANILLA");
            }
            open(inst, p, page);
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kits::{KitRegistry, validate_layout};

    #[test]
    fn an_arrangement_is_a_permutation_that_keeps_armor_in_place() {
        let registry = KitRegistry::new();
        for kit in registry.display_kits() {
            let mut l = Layout::arrange(kit, &BTreeMap::from([(0, 5), (5, 0)]), false);
            assert_eq!(l.map().get(&0).copied(), spec(kit, 0).map(|_| 5));
            // Take the first item, forget it on the cursor: nothing is lost.
            let count = l.placed.iter().flatten().count();
            std::mem::swap(&mut l.cursor, &mut l.placed[5]);
            l.settle();
            assert_eq!(l.placed.iter().flatten().count(), count, "{}", kit.id);
            assert!(validate_layout(&l.map()));
            let again = Layout::arrange(kit, &l.map(), false);
            assert_eq!(again.placed, l.placed, "{} comes back as it was", kit.id);
        }
    }
}
