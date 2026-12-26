use super::*;
use crate::kits::{KitItemSpec, VANILLA_CATALOG_ALLOWED, completed_layout};
use meteus_sim::menu::INV_SIZE;

#[derive(Clone, Debug)]
pub struct Editor {
    kit: String,
    /// Absolute source slots, indexed by the visible slot. There is no real cursor stack.
    sources: Vec<usize>,
    selected: Option<usize>,
    changes: BTreeMap<usize, KitItemSpec>,
}
impl Editor {
    fn initial(kit: &str) -> Self {
        Self {
            kit: kit.into(),
            sources: (0..INV_SIZE).collect(),
            selected: None,
            changes: BTreeMap::new(),
        }
    }
    pub(super) fn load(g: &PvpNetwork, p: Uuid, kit: &str) -> Self {
        let mut draft = Self::initial(kit);
        let initial = g
            .layouts
            .get(&p)
            .and_then(|m| m.get(kit))
            .or_else(|| g.kits.get(kit).map(|k| &k.layout));
        if let Some(map) = initial {
            for (src, dest) in completed_layout(map).into_iter().enumerate() {
                draft.sources[dest] = src;
            }
        }
        if kit == "VANILLA" {
            draft.changes = g.vanilla.get(&p).cloned().unwrap_or_default();
        }
        draft
    }
    fn layout(&self) -> BTreeMap<usize, usize> {
        self.sources
            .iter()
            .enumerate()
            .filter_map(|(dst, &src)| (dst != src).then_some((src, dst)))
            .collect()
    }
}

pub(super) fn render(panel: &mut Panel<'_>, g: &PvpNetwork, p: Uuid, page: &Page) {
    match page {
        Page::Kits(edit) => {
            panel.title = if *edit { "menu.edit" } else { "menu.kit" };
            for (slot, k) in GRID.into_iter().zip(g.kits.display_kits()) {
                // Selector icons deliberately have no kit enchantments or item attributes.
                let editor = Page::Editor(Editor::load(g, p, &k.id));
                if *edit {
                    panel.link(slot, &k.icon, &k.display_name, editor);
                } else {
                    panel.button(slot, &k.icon, &k.display_name, Action::Kit(k.id.clone()));
                    panel.right(slot, Action::Open(editor));
                }
            }
            if !edit {
                panel.link(45, "crafting_table", "play.edit", Page::Kits(true));
            }
            panel.close(49);
        }
        Page::Editor(editor) => {
            panel.title = "menu.equipment";
            let Some(kit) = g.kits.get(&editor.kit) else {
                return;
            };
            let originals = kit.loadout(panel.inst.item_table(), Some(&BTreeMap::new()));
            for (slot, &src) in editor.sources.iter().enumerate() {
                let mut item = editor
                    .changes
                    .get(&src)
                    .and_then(|spec| spec.to_item_stack(panel.inst.item_table()))
                    .unwrap_or_else(|| originals[src].clone());
                if editor.selected == Some(slot) && !item.is_empty() {
                    item.set(Comp::GlintOverride(true));
                }
                panel.set(slot, item);
                panel.click(slot, Action::Swap(slot));
                if kit.id == "VANILLA" {
                    panel.right(slot, Action::Open(Page::Vanilla(editor.clone(), slot)));
                }
            }
            let hint = if kit.id == "VANILLA" {
                "우클릭 · 아이템 변경"
            } else {
                "좌클릭 · 두 칸을 차례로 선택"
            };
            let title = editor
                .selected
                .map_or_else(|| kit.display_name.clone(), |i| format!("{}번 슬롯 선택", i + 1));
            panel.display(43, "paper", &title, &[hint.into()]);
            panel.link(
                45,
                "barrier",
                "control.reset",
                Page::Editor(Editor::initial(&editor.kit)),
            );
            panel.button(49, "lime_dye", "control.save", Action::Save);
            panel.back(53, Page::Kits(true));
        }
        Page::Vanilla(editor, _) => {
            panel.title = "menu.vanilla";
            for (slot, (index, key)) in GRID.into_iter().zip(VANILLA_CATALOG_ALLOWED.iter().enumerate()) {
                let mut item = KitItemSpec::simple(key, 1)
                    .to_item_stack(panel.inst.item_table())
                    .unwrap_or_default();
                item.set(Comp::Lore(vec![
                    Component::text("클릭하여 장비 변경").italic(false),
                ]));
                panel.set(slot, item);
                panel.click(slot, Action::VanillaItem(index));
            }
            panel.back(49, Page::Editor(editor.clone()));
        }
        _ => {}
    }
}

fn armor_slot_allows(inv_slot: usize, item_name: &str) -> bool {
    match inv_slot {
        36 => item_name.ends_with("_boots"),
        37 => item_name.ends_with("_leggings"),
        38 => item_name.ends_with("_chestplate") || item_name == "minecraft:elytra",
        39 => {
            item_name.ends_with("_helmet")
                || item_name.ends_with("_head")
                || item_name.ends_with("_skull")
                || item_name == "minecraft:carved_pumpkin"
                || item_name == "minecraft:turtle_helmet"
        }
        _ => true,
    }
}

pub(super) fn act(inst: &mut Instance, p: Uuid, page: Page, action: Action) {
    let ctx = context(inst);
    if let Some(reason) = action_restriction(inst, p, !matches!(action, Action::Kit(_))) {
        inst.send_message(p, &Component::text(reason));
        return;
    }
    match (page, action) {
        (_, Action::Kit(id)) => {
            close(inst, p);
            if inst.name() == "pvp_ffa" {
                if id == "NPOT" {
                    inst.send_message(
                        p,
                        &Component::text("NPOT 킷은 POT 경기장(/pot)에서 사용할 수 있습니다."),
                    );
                    return;
                }
                inst.resource_scope(|inst, st: &mut PvpArenaState| st.select_kit(inst, p, &id));
            } else if inst.name() == "pvp_pot" && matches!(id.as_str(), "NPOT" | "DPOT") {
                ctx.game.lock().selected.insert(p, id.clone());
                inst.resource_scope(|inst, st: &mut crate::pot::PotState| {
                    st.selected_kit.insert(p, id.clone());
                    st.give_pot_kit(inst, p);
                });
            } else if id == "NPOT" {
                ctx.game.lock().selected.insert(p, id);
                inst.transfer(p, "pvp_pot");
            } else {
                ctx.game.lock().selected.insert(p, id);
                inst.transfer(p, "pvp_ffa");
            }
        }
        (Page::Editor(mut e), Action::Swap(slot)) => {
            if let Some(other) = e.selected.take() {
                if other != slot
                    && let Some(kit) = ctx.game.lock().kits.get(&e.kit).cloned()
                {
                    let it = inst.item_table();
                    let base = kit.loadout(it, Some(&BTreeMap::new()));
                    let item_at = |s: usize| {
                        let src = e.sources[s];
                        e.changes
                            .get(&src)
                            .and_then(|spec| spec.to_item_stack(it))
                            .unwrap_or_else(|| base[src].clone())
                    };
                    let a_item = item_at(other);
                    let b_item = item_at(slot);
                    let ok_a = b_item.is_empty() || armor_slot_allows(other, &it.info(b_item.item).name);
                    let ok_b = a_item.is_empty() || armor_slot_allows(slot, &it.info(a_item.item).name);
                    if !ok_a || !ok_b {
                        inst.send_message(
                            p,
                            &Component::text("방어구 슬롯에는 해당 부위의 장비만 배치할 수 있습니다."),
                        );
                        open(inst, p, Page::Editor(e));
                        return;
                    }
                }
                e.sources.swap(slot, other);
            } else {
                e.selected = Some(slot);
            }
            open(inst, p, Page::Editor(e));
        }
        (Page::Vanilla(mut e, slot), Action::VanillaItem(index)) => {
            let Some(&key) = VANILLA_CATALOG_ALLOWED.get(index) else {
                return;
            };
            let Some(item) = inst.item_table().get(key) else {
                return;
            };
            if !armor_slot_allows(slot, &inst.item_table().info(item).name) {
                inst.send_message(
                    p,
                    &Component::text("방어구 슬롯에는 해당 부위의 장비만 배치할 수 있습니다."),
                );
                return;
            }
            let src = e.sources[slot];
            let max = inst.item_table().info(item).max_stack_size;
            let count = e
                .changes
                .get(&src)
                .map_or(1, |previous| previous.count.clamp(1, max));
            e.changes.insert(src, KitItemSpec::simple(key, count));
            e.selected = None;
            open(inst, p, Page::Editor(e));
        }
        (Page::Editor(e), Action::Save) => {
            let map = e.layout();
            {
                let mut g = ctx.game.lock();
                if g.invalid_layouts.contains(&p) {
                    inst.send_message(p, &ctx.messages.get_in("pvp", "kit.corrupt", &[]));
                    return;
                }
                g.layouts.entry(p).or_default().insert(e.kit.clone(), map.clone());
                if e.kit == "VANILLA" {
                    g.vanilla.insert(p, e.changes);
                }
            }
            inst.resource_scope(|inst, st: &mut PvpArenaState| {
                st.custom_layouts
                    .entry(p)
                    .or_default()
                    .insert(e.kit.clone(), map.clone());
                if st.available(p) && st.active_kit(p).id == e.kit {
                    st.active_kit(p).apply(inst, p, Some(&map));
                }
            });
            inst.send_message(p, &ctx.messages.get_in("pvp", "kit.saved", &[]));
            open(inst, p, Page::Kits(true));
        }
        _ => {}
    }
}
