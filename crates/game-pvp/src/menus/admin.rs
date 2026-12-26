//! `/kitadmin` (`KitAdminCommand`, `KitAdminMenu`, `KitAdminEditMenu`, `KitAdminColorMenu`,
//! `KitAdminInventoryEditorMenu`). Every step checks the rank again: a menu may outlive it.
use super::*;
use crate::kits::{ArenaShape, KitDef, KitItemSpec, KitRegistry, is_built_in, is_golden_head};
use meteus_sim::hooks::InventoryClick;
use meteus_sim::item::CompKind;
use meteus_sim::menu::{INV_SIZE, OFFHAND};
use platform_db::ranks::Rank;

const LEVEL_UP: (&str, f32, f32) = ("minecraft:entity.player.levelup", 1.0, 1.0);
const CLICK: (&str, f32, f32) = ("minecraft:ui.button.click", 1.0, 1.0);
const PER_PAGE: usize = 45;

/// Named colours and the block that shows each.
const COLORS: [(&str, &str, &str); 15] = [
    ("white", "white_concrete", "흰색"),
    ("gray", "light_gray_concrete", "회색"),
    ("dark_gray", "gray_concrete", "진회색"),
    ("black", "black_concrete", "검은색"),
    ("red", "red_concrete", "빨간색"),
    ("dark_red", "nether_wart_block", "진빨간색"),
    ("gold", "orange_concrete", "금색"),
    ("yellow", "yellow_concrete", "노란색"),
    ("green", "lime_concrete", "연두색"),
    ("dark_green", "green_concrete", "초록색"),
    ("aqua", "light_blue_concrete", "하늘색"),
    ("dark_aqua", "cyan_concrete", "청록색"),
    ("blue", "blue_concrete", "파란색"),
    ("light_purple", "pink_concrete", "분홍색"),
    ("dark_purple", "purple_concrete", "보라색"),
];

/// What a kit can switch on and off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Switch {
    Undying,
    Regen,
    Hunger,
    ShowHp,
    Exp,
    Swap,
    Stun,
    Void,
    Isolation,
    MapDamage,
    Shape,
    Barrier,
    Underwater,
}

type SwitchRow = (
    &'static str,
    Switch,
    usize,
    [&'static str; 2],
    &'static [&'static str],
);

impl Switch {
    /// Text, switch, slot in the kit's page, icons for on and off, command names.
    const ALL: [SwitchRow; 13] = [
        (
            "undying",
            Self::Undying,
            28,
            ["totem_of_undying", "glass"],
            &["toggleundying"],
        ),
        (
            "regen",
            Self::Regen,
            29,
            ["glistering_melon_slice", "melon_slice"],
            &["togglenaturalregen", "togglenatural", "toggleregen"],
        ),
        (
            "hunger",
            Self::Hunger,
            30,
            ["cooked_beef", "rotten_flesh"],
            &["togglehunger", "togglehungerlock", "togglelockhunger"],
        ),
        (
            "hp",
            Self::ShowHp,
            31,
            ["redstone", "gunpowder"],
            &["toggleshowhp", "togglehp"],
        ),
        (
            "exp",
            Self::Exp,
            32,
            ["experience_bottle", "glass_bottle"],
            &["toggleexp", "toggleexpabsorption", "togglefastxp"],
        ),
        (
            "swap",
            Self::Swap,
            33,
            ["netherite_sword", "wooden_sword"],
            &["toggleswap", "toggleattributeswap"],
        ),
        (
            "stun",
            Self::Stun,
            34,
            ["shield", "structure_void"],
            &["togglestun", "toggleshieldstun"],
        ),
        (
            "void",
            Self::Void,
            35,
            ["lava_bucket", "bucket"],
            &["togglevoidy"],
        ),
        (
            "isolation",
            Self::Isolation,
            37,
            ["obsidian", "glass"],
            &["toggleisolation"],
        ),
        (
            "map-damage",
            Self::MapDamage,
            38,
            ["tnt", "barrier"],
            &["togglemapdmg", "togglemapdamaging"],
        ),
        (
            "shape",
            Self::Shape,
            39,
            ["slime_ball", "smooth_stone"],
            &["toggleshape"],
        ),
        (
            "barrier",
            Self::Barrier,
            43,
            ["shield", "structure_void"],
            &["togglebarrier"],
        ),
        (
            "underwater",
            Self::Underwater,
            44,
            ["water_bucket", "bucket"],
            &["toggleunderwater"],
        ),
    ];

    fn get(self, k: &KitDef) -> bool {
        match self {
            Self::Undying => k.undying,
            Self::Regen => k.natural_regen,
            Self::Hunger => k.hunger_locked,
            Self::ShowHp => k.show_hp,
            Self::Exp => k.exp_absorption,
            Self::Swap => k.attribute_swap,
            Self::Stun => k.shield_stun,
            Self::Void => k.void_elimination_enabled,
            Self::Isolation => k.requires_isolation,
            Self::MapDamage => k.map_damaging,
            Self::Shape => k.arena_shape == ArenaShape::Circle,
            Self::Barrier => k.barrier_enabled,
            Self::Underwater => k.underwater,
        }
    }

    fn set(self, k: &mut KitDef, on: bool) {
        match self {
            Self::Undying => k.undying = on,
            Self::Regen => k.natural_regen = on,
            Self::Hunger => k.hunger_locked = on,
            Self::ShowHp => k.show_hp = on,
            Self::Exp => k.exp_absorption = on,
            Self::Swap => k.attribute_swap = on,
            Self::Stun => k.shield_stun = on,
            Self::Void => k.void_elimination_enabled = on,
            Self::Isolation => k.requires_isolation = on,
            Self::MapDamage => k.map_damaging = on,
            Self::Shape => {
                k.arena_shape = if on {
                    ArenaShape::Circle
                } else {
                    ArenaShape::Square
                };
            }
            Self::Barrier => k.barrier_enabled = on,
            Self::Underwater => k.underwater = on,
        }
    }

    fn state(self, on: bool) -> &'static str {
        match (self, on) {
            (Self::Shape, true) => "<yellow>원형 ⭕",
            (Self::Shape, false) => "<yellow>사각형 ⬛",
            (_, true) => "<green>[켜짐]",
            (_, false) => "<red>[꺼짐]",
        }
    }
}

/// A number of a kit with its limits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Number {
    Radius,
    FloorY,
    Thickness,
    VoidY,
}

impl Number {
    fn range(self) -> (i32, i32) {
        match self {
            Self::Radius => (5, 500),
            Self::FloorY => (-60, 200),
            Self::Thickness => (1, 20),
            Self::VoidY => (-256, 320),
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Radius => "격리 구역 반경",
            Self::FloorY => "아레나 바닥 Y좌표",
            Self::Thickness => "바닥 두께",
            Self::VoidY => "추락 탈락 Y좌표",
        }
    }

    fn set(self, k: &mut KitDef, value: f64) -> bool {
        let (min, max) = self.range();
        if !value.is_finite() || value < f64::from(min) || value > f64::from(max) {
            return false;
        }
        match self {
            Self::Radius => k.isolation_radius = value as i32,
            Self::FloorY => k.floor_y = value.round() as i32,
            Self::Thickness => k.floor_thickness = value as i32,
            Self::VoidY => k.void_y = value,
        }
        true
    }
}

/// What an administrator is asked for in chat.
#[derive(Clone, Debug)]
pub enum Question {
    Create,
    Name(String),
    Number(String, Number),
}

impl Question {
    pub(super) fn text(&self) -> (&'static str, Vec<(&'static str, Arg)>) {
        match self {
            Self::Create => ("kit-admin.ask-id", vec![]),
            Self::Name(_) => ("kit-admin.ask-name", vec![]),
            Self::Number(_, number) => {
                let (min, max) = number.range();
                let args = vec![
                    ("label", txt(number.label())),
                    ("min", txt(min)),
                    ("max", txt(max)),
                ];
                ("kit-admin.ask-number", args)
            }
        }
    }
}

#[derive(Clone, Debug)]
pub enum AdminPage {
    List(usize),
    Kit(String),
    Color(String),
    /// The common arrangement, in the player's own [`kits::Layout`].
    Items,
    /// The items themselves.
    Stock(String),
}

impl AdminPage {
    pub(super) fn size(&self) -> usize {
        if matches!(self, Self::Color(_)) { 27 } else { 54 }
    }

    /// Where closing the page leads.
    pub(super) fn parent(&self) -> Option<Page> {
        match self {
            Self::List(_) | Self::Kit(_) => None,
            Self::Color(id) | Self::Stock(id) => Some(Page::Admin(Self::Kit(id.clone()))),
            Self::Items => Some(Page::Admin(Self::List(0))),
        }
    }
}

#[derive(Clone, Debug)]
pub enum AdminAction {
    Ask(Question),
    Icon(String),
    Color(String, &'static str),
    FromInventory(String),
    OpenStock(String),
    SaveStock,
    CancelStock,
    CommonLayout(String),
    Switch(String, Switch),
    VoidHere(String),
    Delete(String),
}

pub(super) fn allowed(h: &HubService, p: Uuid) -> bool {
    h.rank(p).is_at_least(Rank::Admin)
}

fn permitted(inst: &Instance, p: Uuid) -> bool {
    allowed(&context(inst).hub.lock(), p)
}

// ------------------------------------------------------------------ the items of a kit

/// A kit's items while they are being changed. What the player owns is only ever copied.
#[derive(Clone, Debug)]
pub(super) struct Stock {
    kit: String,
    slots: [Option<KitItemSpec>; INV_SIZE],
    cursor: Option<KitItemSpec>,
    dirty: bool,
}

/// Menu slots 36-40 are helmet to boots and the off hand; the inventory has boots first.
fn inventory_index(slot: usize) -> usize {
    if (36..40).contains(&slot) { 75 - slot } else { slot }
}

impl Stock {
    fn of(kit: &KitDef) -> Self {
        let mut slots = std::array::from_fn(|_| None);
        for (slot, item) in slots.iter_mut().enumerate() {
            *item = match slot {
                0..36 => kit.items.get(slot).cloned().flatten(),
                36..40 => kit.armor[slot - 36].clone(),
                _ => kit.offhand.clone(),
            };
        }
        Self {
            kit: kit.id.clone(),
            slots,
            cursor: None,
            dirty: false,
        }
    }

    fn put_into(mut self, kit: &mut KitDef) {
        // What is still on the cursor finds a place, as in the plugin.
        if let Some(held) = self.cursor.take()
            && let Some(free) = self.slots.iter_mut().find(|s| s.is_none())
        {
            *free = Some(held);
        }
        let mut slots = self.slots.into_iter();
        kit.items = slots.by_ref().take(36).collect();
        for armor in &mut kit.armor {
            *armor = slots.next().flatten();
        }
        kit.offhand = slots.next().flatten();
        // Items may have moved away from under an arrangement.
        kit.layout.clear();
    }

    /// A click in the window: `own` is what lies in the player's own slot there.
    fn click(&mut self, slot: i16, button: i8, click: ClickType, own: Option<KitItemSpec>) -> bool {
        let Ok(slot) = usize::try_from(slot) else {
            return self.cursor.take().is_some();
        };
        if slot >= INV_SIZE {
            if slot < 54 || !matches!(click, ClickType::Pickup | ClickType::QuickMove) {
                return false;
            }
            if click == ClickType::QuickMove {
                let Some(free) = self.slots.iter_mut().take(36).find(|s| s.is_none()) else {
                    return false;
                };
                self.dirty |= own.is_some();
                *free = own;
            } else {
                self.cursor = own;
            }
            return true;
        }
        let there = &mut self.slots[slot];
        match (click, button) {
            (ClickType::Throw, _) | (ClickType::QuickMove, _) => *there = None,
            (ClickType::Pickup, 1) if self.cursor.is_some() && there.is_none() => {
                let Some(held) = &mut self.cursor else {
                    return false;
                };
                *there = Some(KitItemSpec {
                    count: 1,
                    ..held.clone()
                });
                held.count -= 1;
                if held.count <= 0 {
                    self.cursor = None;
                }
            }
            (ClickType::Pickup, 0 | 1) => std::mem::swap(there, &mut self.cursor),
            _ => return false,
        }
        self.dirty = true;
        true
    }
}

/// The kit item a real one is like, or `None` for an empty slot.
fn spec_of(inst: &Instance, stack: &ItemStack, nested: bool) -> Option<KitItemSpec> {
    if stack.is_empty() {
        return None;
    }
    let items = inst.item_table();
    let info = items.info(stack.item);
    let mut spec = KitItemSpec::simple(&info.name, stack.count.clamp(1, info.max_stack_size.max(1)));
    if let Some(Comp::Enchantments(list)) = stack.get(CompKind::Enchantments) {
        spec.enchants.clone_from(list);
    }
    if let Some(Comp::Potion(potion)) = stack.get(CompKind::PotionContents) {
        spec.potion = Some(potion.clone());
    }
    for kind in [CompKind::ItemName, CompKind::CustomName] {
        if let Some(Comp::ItemName(name) | Comp::CustomName(name)) = stack.get(kind) {
            spec.display_name = Some(name.plain());
        }
    }
    spec.golden_head = is_golden_head(stack);
    if let Some(Comp::ChargedProjectiles(list)) = stack.get(CompKind::ChargedProjectiles) {
        spec.charged_projectiles = list.iter().map(|s| items.info(s.item).name.to_string()).collect();
        spec.charged_potion = list.iter().find_map(|s| match s.get(CompKind::PotionContents) {
            Some(Comp::Potion(potion)) => Some(potion.clone()),
            _ => None,
        });
    }
    // The kits' own special items keep their coloured name and lore.
    if let Some(name) = stack.get(CompKind::CustomName) {
        let kits = KitRegistry::new();
        let own = kits
            .all()
            .iter()
            .flat_map(|k| k.items.iter().chain(&k.armor).chain([&k.offhand]))
            .flatten()
            .filter(|s| s.styled_name.is_some() && s.item == spec.item)
            .find(|s| {
                s.to_item_stack(items)
                    .is_some_and(|s| s.get(CompKind::CustomName) == Some(name))
            });
        if let Some(own) = own {
            spec.display_name = None;
            spec.styled_name.clone_from(&own.styled_name);
            spec.lore.clone_from(&own.lore);
        }
    }
    if !nested && let Some(Comp::Container(list)) = stack.get(CompKind::Container) {
        spec.container = list
            .iter()
            .filter_map(|(slot, s)| Some((*slot, spec_of(inst, s, true)?)))
            .collect();
    }
    Some(spec)
}

fn own_items(inst: &Instance, p: Uuid) -> [Option<KitItemSpec>; INV_SIZE] {
    let inventory = inst.inventory(p);
    std::array::from_fn(|slot| {
        debug_assert_eq!(inventory_index(40), OFFHAND);
        spec_of(inst, &inventory?.items[inventory_index(slot)], false)
    })
}

/// A click in [`AdminPage::Stock`] outside its buttons.
pub(super) fn stock_click(inst: &mut Instance, p: Uuid, ev: &InventoryClick) {
    // The window shows the main inventory first, then the hotbar.
    let own = usize::try_from(ev.slot)
        .ok()
        .and_then(|s| s.checked_sub(54))
        .filter(|s| *s < 36)
        .and_then(|s| {
            let index = if s < 27 { s + 9 } else { s - 27 };
            spec_of(inst, &inst.inventory(p)?.items[index], false)
        });
    let Some(state) = inst.resource_mut::<MenuState>() else {
        return;
    };
    let page = state.page(p).cloned();
    let changed = state
        .stocks
        .get_mut(&p)
        .is_some_and(|s| s.click(ev.slot, ev.button, ev.click, own));
    if changed && let Some(page) = page {
        open(inst, p, page);
    }
}

/// The page went away: a changed kit is kept.
pub(super) fn stock_left(inst: &mut Instance, p: Uuid) {
    let stock = inst.resource_mut::<MenuState>().and_then(|s| s.stocks.remove(&p));
    if let Some(stock) = stock.filter(|s| s.dirty) {
        store_stock(inst, p, stock);
    }
}

fn store_stock(inst: &mut Instance, p: Uuid, stock: Stock) {
    let id = stock.kit.clone();
    if !permitted(inst, p) {
        return;
    }
    let saved = context(inst).game.lock().edit_kit(&id, |k| stock.put_into(k));
    if saved {
        say(inst, p, "kit-admin.stock-saved", &[("id", txt(id))]);
        inst.sound_to(p, LEVEL_UP.0, 1.0, 1.2);
    }
}

// ------------------------------------------------------------------ pages

fn count(items: &[Option<KitItemSpec>]) -> usize {
    items.iter().flatten().count()
}

fn yes(on: bool) -> Arg {
    mini(if on { "<green>켜짐" } else { "<red>꺼짐" })
}

fn details(kit: &KitDef) -> Vec<(&'static str, Arg)> {
    let mut args = vec![
        (
            "title",
            mini(format!("<{0}><bold><name></bold></{0}>", kit.color)),
        ),
        ("name", txt(&kit.display_name)),
        ("id", txt(&kit.id)),
        (
            "color",
            mini(
                COLORS
                    .iter()
                    .find(|c| c.0 == kit.color)
                    .map_or_else(|| "흰색".to_owned(), |c| format!("<{0}>{1}</{0}>", c.0, c.2)),
            ),
        ),
        ("items", txt(count(&kit.items))),
        ("armor", txt(count(&kit.armor))),
        (
            "offhand",
            txt(if kit.offhand.is_some() { "있음" } else { "없음" }),
        ),
        ("radius", txt(kit.isolation_radius)),
        ("width", txt(kit.isolation_radius * 2 + 1)),
        ("floor", txt(kit.floor_y)),
        ("thickness", txt(kit.floor_thickness)),
        ("void-y", txt(kit.void_y)),
    ];
    for (name, switch, ..) in Switch::ALL {
        let on = switch.get(kit);
        args.push((
            name,
            if switch == Switch::Shape {
                txt(if on { "원형" } else { "사각형" })
            } else {
                yes(on)
            },
        ));
    }
    args
}

fn list(panel: &mut Panel<'_>, g: &PvpNetwork, index: usize) {
    panel.title("kit-admin.title", &[]);
    panel.fill("black");
    let kits = g.kits.all();
    let pages = kits.len().div_ceil(PER_PAGE).max(1);
    let index = index.min(pages - 1);
    for (slot, kit) in (0..PER_PAGE).zip(kits.iter().skip(index * PER_PAGE)) {
        panel.show(slot, &kits::symbol(kit), "kit-admin.entry", &details(kit));
        panel.go(slot, Page::Admin(AdminPage::Kit(kit.id.clone())));
    }
    panel.show(45, "book", "kit-admin.help", &[]);
    panel.show(49, "emerald_block", "kit-admin.create", &[]);
    panel.act(49, Action::Admin(AdminAction::Ask(Question::Create)));
    if index > 0 {
        panel.turn(
            46,
            "common.previous-page",
            Page::Admin(AdminPage::List(index - 1)),
        );
    }
    if index + 1 < pages {
        panel.turn(52, "common.next-page", Page::Admin(AdminPage::List(index + 1)));
    }
}

fn kit_page(panel: &mut Panel<'_>, kit: &KitDef) {
    let args = details(kit);
    panel.title("kit-admin.kit-title", &args);
    panel.fill("black");
    for (slot, key) in [
        (9, "kit-admin.section-info"),
        (18, "kit-admin.section-items"),
        (27, "kit-admin.section-combat"),
        (36, "kit-admin.section-arena"),
        (45, "kit-admin.section-actions"),
    ] {
        panel.show(slot, "orange_stained_glass_pane", key, &[]);
    }
    panel.show(10, &kits::symbol(kit), "kit-admin.info", &args);
    let id = || kit.id.clone();
    let ask = |n| AdminAction::Ask(Question::Number(kit.id.clone(), n));
    for (slot, icon, key, action) in [
        (12, "item_frame", "kit-admin.icon", AdminAction::Icon(id())),
        (
            14,
            "name_tag",
            "kit-admin.name",
            AdminAction::Ask(Question::Name(id())),
        ),
        (19, "chest", "kit-admin.items", AdminAction::OpenStock(id())),
        (
            24,
            "crafting_table",
            "kit-admin.layout",
            AdminAction::CommonLayout(id()),
        ),
        (41, "beacon", "kit-admin.radius", ask(Number::Radius)),
        (46, "paper", "kit-admin.floor", ask(Number::FloorY)),
        (47, "stone_bricks", "kit-admin.thickness", ask(Number::Thickness)),
        (49, "paper", "kit-admin.void-y", ask(Number::VoidY)),
        (51, "compass", "kit-admin.void-here", AdminAction::VoidHere(id())),
    ] {
        panel.show(slot, icon, key, &args);
        panel.act(slot, Action::Admin(action));
    }
    panel.show(16, "cyan_dye", "kit-admin.color", &args);
    panel.go(16, Page::Admin(AdminPage::Color(id())));
    panel.buttons.insert(
        (19, Press::ShiftRight),
        Action::Admin(AdminAction::FromInventory(id())),
    );
    panel.show(22, "shield", "kit-admin.offhand", &args);
    for (name, switch, slot, icons, _) in Switch::ALL {
        let on = switch.get(kit);
        panel.show(
            slot,
            icons[usize::from(!on)],
            &format!("kit-admin.switch-{name}"),
            &[("state", mini(switch.state(on))), ("void-y", txt(kit.void_y))],
        );
        panel.act(slot, Action::Admin(AdminAction::Switch(id(), switch)));
    }
    if is_built_in(&kit.id) {
        panel.show(52, "lava_bucket", "kit-admin.keep", &[]);
    } else {
        panel.show(52, "lava_bucket", "kit-admin.delete", &[]);
        panel
            .buttons
            .insert((52, Press::ShiftRight), Action::Admin(AdminAction::Delete(id())));
    }
    panel.turn(53, "kit-admin.back", Page::Admin(AdminPage::List(0)));
}

fn colors(panel: &mut Panel<'_>, kit: &KitDef) {
    panel.title("kit-admin.color-title", &[]);
    panel.fill("black");
    for (slot, (color, icon, name)) in COLORS.into_iter().enumerate() {
        let on = kit.color == color;
        let key = if on {
            "kit-admin.color-on"
        } else {
            "kit-admin.color-choice"
        };
        panel.show(
            slot,
            icon,
            key,
            &[("color", mini(format!("<{color}>{name}</{color}>")))],
        );
        panel.act(slot, Action::Admin(AdminAction::Color(kit.id.clone(), color)));
    }
    panel.turn(
        26,
        "kit-admin.back-kit",
        Page::Admin(AdminPage::Kit(kit.id.clone())),
    );
}

fn stock_page(panel: &mut Panel<'_>, p: Uuid) {
    let state = panel.inst.resource::<MenuState>();
    let Some(stock) = state.and_then(|s| s.stocks.get(&p)).cloned() else {
        return;
    };
    let id = [("id", txt(&stock.kit))];
    panel.title("kit-admin.stock-title", &id);
    let filler = pane(panel.inst, "black");
    for slot in 46..53 {
        panel.set(slot, filler.clone());
    }
    for slot in 41..45 {
        panel.show(slot, "gray_stained_glass_pane", "kit-admin.stock-divider", &[]);
    }
    let items = panel.inst.item_table();
    let stack = |spec: &Option<KitItemSpec>| {
        spec.as_ref()
            .and_then(|s| s.to_item_stack(items))
            .unwrap_or_default()
    };
    for (slot, spec) in stock.slots.iter().enumerate() {
        panel.items[slot] = stack(spec);
    }
    panel.show(45, "emerald_block", "kit-admin.stock-save", &id);
    panel.click(45, Action::Admin(AdminAction::SaveStock));
    panel.show(49, "book", "kit-admin.stock-help", &[]);
    panel.show(53, "barrier", "kit-admin.stock-cancel", &[]);
    panel.click(53, Action::Admin(AdminAction::CancelStock));
    let own = panel.inst.inventory(p).cloned().unwrap_or_default();
    panel.view = Some((own, stack(&stock.cursor)));
}

pub(super) fn render(panel: &mut Panel<'_>, g: &PvpNetwork, p: Uuid, page: &AdminPage) {
    match page {
        AdminPage::List(index) => list(panel, g, *index),
        AdminPage::Items => kits::layout_page(panel, g, p),
        AdminPage::Stock(_) => stock_page(panel, p),
        AdminPage::Kit(id) | AdminPage::Color(id) => match g.kits.get(id) {
            Some(kit) if matches!(page, AdminPage::Kit(_)) => kit_page(panel, kit),
            Some(kit) => colors(panel, kit),
            None => {}
        },
    }
}

// ------------------------------------------------------------------ changes

/// `SWORD_2` from what somebody typed.
fn clean_id(text: &str) -> String {
    text.to_ascii_uppercase()
        .chars()
        .filter(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || *c == '_')
        .take(24)
        .collect()
}

fn create(inst: &mut Instance, p: Uuid, text: &str) -> Option<String> {
    let id = clean_id(text);
    let key = {
        let ctx = context(inst);
        let mut g = ctx.game.lock();
        if id.is_empty() {
            "kit-admin.bad-id"
        } else if g.kits.get(&id).is_some() {
            "kit-admin.id-taken"
        } else {
            g.kits.register(KitDef::new(&id));
            g.kits_changed();
            "kit-admin.created"
        }
    };
    say(inst, p, key, &[("id", txt(&id))]);
    if key != "kit-admin.created" {
        return None;
    }
    inst.sound_to(p, LEVEL_UP.0, LEVEL_UP.1, LEVEL_UP.2);
    Some(id)
}

fn edit(inst: &Instance, id: &str, f: impl FnOnce(&mut KitDef)) -> bool {
    context(inst).game.lock().edit_kit(id, f)
}

/// A kit's shown name: one line without control characters or colour codes.
fn rename(inst: &mut Instance, p: Uuid, id: &str, text: &str) {
    let name: String = text
        .chars()
        .filter(|c| !c.is_control() && *c != '§')
        .take(32)
        .collect();
    let name = name.trim().to_owned();
    if name.is_empty() {
        say(inst, p, "editor.bad-name", &[]);
    } else if edit(inst, id, |k| k.display_name.clone_from(&name)) {
        say(
            inst,
            p,
            "kit-admin.renamed",
            &[("id", txt(id)), ("name", txt(name))],
        );
        inst.sound_to(p, "minecraft:entity.experience_orb.pickup", 1.0, 1.0);
    }
}

fn set_number(inst: &mut Instance, p: Uuid, id: &str, number: Number, value: Option<f64>) {
    let (min, max) = number.range();
    let mut ok = false;
    if let Some(value) = value {
        edit(inst, id, |k| ok = number.set(k, value));
    }
    let args = [
        ("id", txt(id)),
        ("label", txt(number.label())),
        ("value", txt(value.unwrap_or_default())),
        ("min", txt(min)),
        ("max", txt(max)),
    ];
    if ok {
        say(inst, p, "kit-admin.number-set", &args);
        inst.sound_to(p, LEVEL_UP.0, 1.0, 1.2);
    } else {
        say(inst, p, "kit-admin.number-range", &args);
    }
}

fn set_icon(inst: &mut Instance, p: Uuid, id: &str) {
    let stack = inst
        .inventory(p)
        .map(|inv| inv.items[inv.selected].clone())
        .unwrap_or_default();
    let (item, potion) = match spec_of(inst, &stack, true) {
        Some(spec) => (spec.item, spec.potion),
        None => ("minecraft:stone".to_owned(), None),
    };
    if edit(inst, id, |k| (k.icon, k.icon_potion) = (item, potion)) {
        say(inst, p, "kit-admin.icon-set", &[("id", txt(id))]);
        inst.sound_to(p, "minecraft:block.anvil.use", 0.8, 1.2);
    }
}

fn set_color(inst: &mut Instance, p: Uuid, id: &str, color: &str) {
    let Some((color, _, name)) = COLORS
        .into_iter()
        .find(|(id, _, name)| id.eq_ignore_ascii_case(color) || *name == color)
    else {
        say(inst, p, "kit-admin.bad-color", &[]);
        return;
    };
    if edit(inst, id, |k| color.clone_into(&mut k.color)) {
        let shown = mini(format!("<{color}>{name}</{color}>"));
        say(
            inst,
            p,
            "kit-admin.color-set",
            &[("id", txt(id)), ("color", shown)],
        );
        inst.sound_to(p, "minecraft:block.note_block.pling", 1.0, 1.2);
    }
}

fn from_inventory(inst: &mut Instance, p: Uuid, id: &str) {
    let stock = Stock {
        kit: id.to_owned(),
        slots: own_items(inst, p),
        cursor: None,
        dirty: true,
    };
    store_stock(inst, p, stock);
}

fn switch(inst: &mut Instance, p: Uuid, id: &str, switch: Switch, to: Option<bool>) -> Option<bool> {
    let mut now = None;
    edit(inst, id, |k| {
        let on = to.unwrap_or(!switch.get(k));
        switch.set(k, on);
        now = Some(on);
    });
    inst.sound_to(p, CLICK.0, CLICK.1, CLICK.2);
    now
}

fn delete(inst: &mut Instance, p: Uuid, id: &str) {
    let gone = {
        let ctx = context(inst);
        let mut g = ctx.game.lock();
        let gone = g.kits.remove(id);
        if gone {
            g.forget_kit(id);
            g.kits_changed();
        }
        gone
    };
    let key = if gone {
        "kit-admin.deleted"
    } else {
        "kit-admin.built-in"
    };
    say(inst, p, key, &[("id", txt(id))]);
    inst.sound_to(p, "minecraft:entity.item.break", 1.0, 1.0);
}

pub(super) fn answer(inst: &mut Instance, p: Uuid, question: Question, text: Option<&str>) {
    if !permitted(inst, p) {
        return;
    }
    let back = match question {
        Question::Create => match text.and_then(|text| create(inst, p, text)) {
            Some(id) => AdminPage::Kit(id),
            None => AdminPage::List(0),
        },
        Question::Name(id) => {
            if let Some(text) = text {
                rename(inst, p, &id, text);
            }
            AdminPage::Kit(id)
        }
        Question::Number(id, number) => {
            if let Some(text) = text {
                set_number(inst, p, &id, number, text.parse::<i32>().ok().map(f64::from));
            }
            AdminPage::Kit(id)
        }
    };
    open(inst, p, Page::Admin(back));
}

fn open_stock(inst: &mut Instance, p: Uuid, id: String) {
    let stock = context(inst).game.lock().kits.get(&id).map(Stock::of);
    if let (Some(stock), Some(state)) = (stock, inst.resource_mut::<MenuState>()) {
        state.stocks.insert(p, stock);
        open(inst, p, Page::Admin(AdminPage::Stock(id)));
    }
}

pub(super) fn act(inst: &mut Instance, p: Uuid, action: AdminAction) {
    if !permitted(inst, p) {
        if let Some(state) = inst.resource_mut::<MenuState>() {
            state.stocks.remove(&p);
        }
        close(inst, p);
        return;
    }
    let id = match action {
        AdminAction::Ask(question) => {
            prompt::ask(inst, p, Prompt::Kit(question));
            return;
        }
        AdminAction::OpenStock(id) => return open_stock(inst, p, id),
        AdminAction::CommonLayout(id) => return kits::open_layout(inst, p, &id, true),
        AdminAction::SaveStock | AdminAction::CancelStock => {
            let stock = inst.resource_mut::<MenuState>().and_then(|s| s.stocks.remove(&p));
            let Some(stock) = stock else {
                return;
            };
            let id = stock.kit.clone();
            if matches!(action, AdminAction::SaveStock) {
                store_stock(inst, p, stock);
            } else {
                say(inst, p, "kit-admin.stock-cancelled", &[]);
                inst.sound_to(p, CLICK.0, 1.0, 0.8);
            }
            id
        }
        AdminAction::Delete(id) => {
            delete(inst, p, &id);
            open(inst, p, Page::Admin(AdminPage::List(0)));
            return;
        }
        AdminAction::Icon(id) => {
            set_icon(inst, p, &id);
            id
        }
        AdminAction::Color(id, color) => {
            set_color(inst, p, &id, color);
            id
        }
        AdminAction::FromInventory(id) => {
            from_inventory(inst, p, &id);
            id
        }
        AdminAction::Switch(id, which) => {
            switch(inst, p, &id, which, None);
            id
        }
        AdminAction::VoidHere(id) => {
            let y = inst.position(p).map(|at| (at[1] * 10.0).round() / 10.0);
            set_number(inst, p, &id, Number::VoidY, y);
            id
        }
    };
    open(inst, p, Page::Admin(AdminPage::Kit(id)));
}

// ------------------------------------------------------------------ /kitadmin

const COMMANDS: [&str; 13] = [
    "menu",
    "create",
    "delete",
    "list",
    "setinv",
    "seticon",
    "setname",
    "setcolor",
    "setvoidy",
    "setfloory",
    "setfloorthickness",
    "setradius",
    "setshape",
];

fn loose_bool(text: &str) -> Option<bool> {
    match text.to_lowercase().as_str() {
        "true" | "on" | "yes" | "y" | "1" | "예" | "켜" | "켜기" | "활성" | "온" => Some(true),
        "false" | "off" | "no" | "n" | "0" | "아니오" | "아니요" | "끔" | "끄기" | "비활성" | "오프" => {
            Some(false)
        }
        _ => None,
    }
}

pub(super) fn command(inst: &mut Instance, p: Uuid, raw: &str) {
    if !permitted(inst, p) {
        say(inst, p, "common.no-permission", &[]);
        return;
    }
    let mut words = raw.split_whitespace();
    let sub = words.next().unwrap_or("menu").to_lowercase();
    match sub.as_str() {
        "menu" | "메뉴" => return open(inst, p, Page::Admin(AdminPage::List(0))),
        "list" | "목록" => {
            let ids = {
                let ctx = context(inst);
                let g = ctx.game.lock();
                let ids: Vec<_> = g.kits.all().iter().map(|k| k.id.as_str()).collect();
                ids.join(", ")
            };
            return say(inst, p, "kit-admin.list", &[("ids", txt(ids))]);
        }
        "create" | "생성" => {
            if let Some(id) = words.next() {
                create(inst, p, id);
            } else {
                say(inst, p, "kit-admin.usage", &[]);
            }
            return;
        }
        _ => {}
    }
    let Some(query) = words.next() else {
        return say(inst, p, "kit-admin.usage", &[]);
    };
    let known = context(inst).game.lock().kits.get(query).map(|k| k.id.clone());
    let Some(id) = known else {
        return say(inst, p, "common.no-kit", &[("name", txt(query))]);
    };
    let rest: Vec<&str> = words.collect();
    let value = rest.first().copied();
    let toggled = Switch::ALL.into_iter().find(|s| s.4.contains(&sub.as_str()));
    if let Some((name, which, ..)) = toggled {
        if let Some(on) = switch(inst, p, &id, which, None) {
            told(inst, p, &id, which, name, on);
        }
        return;
    }
    let here = inst.position(p).map(|at| at[1]);
    let number = match sub.as_str() {
        "setradius" => Some(Number::Radius),
        "setvoidy" => Some(Number::VoidY),
        "setfloory" => Some(Number::FloorY),
        "setfloorthickness" | "setthickness" => Some(Number::Thickness),
        _ => None,
    };
    match (sub.as_str(), value) {
        (_, Some(value)) if number.is_some() => {
            let number = number.unwrap_or(Number::VoidY);
            let value = match value {
                "here" if matches!(number, Number::VoidY | Number::FloorY) => here,
                text => text.parse::<f64>().ok(),
            };
            set_number(inst, p, &id, number, value);
        }
        ("delete" | "삭제", _) => delete(inst, p, &id),
        ("setinv", _) => from_inventory(inst, p, &id),
        ("seticon", _) => set_icon(inst, p, &id),
        ("setname", Some(_)) => rename(inst, p, &id, &rest.join(" ")),
        ("setcolor", Some(color)) => set_color(inst, p, &id, color),
        ("setbarrier", Some(text)) if loose_bool(text).is_some() => {
            if let Some(on) = switch(inst, p, &id, Switch::Barrier, loose_bool(text)) {
                told(inst, p, &id, Switch::Barrier, "barrier", on);
            }
        }
        ("setshape", Some("square" | "사각형" | "s" | "circle" | "원형" | "c")) => {
            let round = matches!(value, Some("circle" | "원형" | "c"));
            if let Some(on) = switch(inst, p, &id, Switch::Shape, Some(round)) {
                told(inst, p, &id, Switch::Shape, "shape", on);
            }
        }
        _ => say(inst, p, "kit-admin.usage", &[]),
    }
}

fn told(inst: &Instance, p: Uuid, id: &str, which: Switch, name: &str, on: bool) {
    let messages = context(inst).messages;
    // The first line of the button is what the switch is called.
    let label = line(&messages, &format!("kit-admin.switch-{name}"), &[]);
    say(
        inst,
        p,
        "kit-admin.switched",
        &[
            ("id", txt(id)),
            ("label", Arg::Part(label)),
            ("state", mini(which.state(on))),
        ],
    );
}

pub(super) fn suggest(g: &PvpNetwork, words: &[&str]) -> Vec<String> {
    let owned = |list: &[&str]| list.iter().map(|s| (*s).to_owned()).collect();
    match words {
        [] | [_] => COMMANDS
            .into_iter()
            .chain(["setbarrier"])
            .chain(Switch::ALL.into_iter().map(|s| s.4[0]))
            .map(str::to_owned)
            .collect(),
        [sub, _] if !matches!(*sub, "menu" | "list" | "create") => {
            g.kits.all().iter().map(|k| k.id.clone()).collect()
        }
        ["setcolor", _, _] => COLORS.iter().map(|c| c.0.to_owned()).collect(),
        ["setradius", _, _] => owned(&["5", "10", "30", "50", "100", "150", "200"]),
        ["setbarrier", _, _] => owned(&["on", "off"]),
        ["setshape", _, _] => owned(&["square", "circle", "사각형", "원형"]),
        ["setvoidy", _, _] => owned(&["here", "-64", "-32", "0", "32", "64", "100"]),
        ["setfloory", _, _] => owned(&["here", "-60", "-30", "0", "30", "64", "100", "150", "200"]),
        ["setfloorthickness", _, _] => owned(&["1", "2", "3", "5", "10", "15", "20"]),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kits::KitRegistry;

    #[test]
    fn every_switch_changes_only_itself() {
        let kit = KitRegistry::new().get("SWORD").unwrap().clone();
        for (_, switch, ..) in Switch::ALL {
            let mut k = kit.clone();
            let was = switch.get(&k);
            switch.set(&mut k, !was);
            assert_ne!(k, kit, "{switch:?}");
            assert_eq!(switch.get(&k), !was);
            switch.set(&mut k, was);
            assert_eq!(k, kit, "{switch:?} touches something else");
        }
    }

    #[test]
    fn numbers_and_ids_are_checked() {
        let mut k = KitDef::new("X");
        assert!(!Number::Radius.set(&mut k, 4.0) && !Number::Radius.set(&mut k, 501.0));
        assert!(!Number::VoidY.set(&mut k, f64::NAN));
        assert!(Number::FloorY.set(&mut k, -59.6));
        assert_eq!(k.floor_y, -60);
        assert_eq!(clean_id("  my kit-2 한글_"), "MYKIT2_");
        assert_eq!(clean_id("한글"), "");
    }

    #[test]
    fn the_special_items_of_the_kits_are_copied_whole() {
        let inst = crate::duel::tests::arena();
        let mut seen = 0;
        for kit in KitRegistry::new().all() {
            for spec in kit.items.iter().chain(&kit.armor).flatten() {
                if spec.styled_name.is_none() && spec.charged_potion.is_none() {
                    continue;
                }
                seen += 1;
                let stack = spec.to_item_stack(inst.item_table()).unwrap();
                let copy = spec_of(&inst, &stack, false).unwrap();
                assert_eq!(copy.styled_name, spec.styled_name);
                assert_eq!(
                    (&copy.lore, &copy.charged_potion),
                    (&spec.lore, &spec.charged_potion)
                );
            }
        }
        assert!(seen > 0);
    }

    #[test]
    fn a_kit_comes_out_of_the_item_page_as_it_went_in() {
        for kit in KitRegistry::new().all() {
            let mut same = kit.clone();
            Stock::of(kit).put_into(&mut same);
            assert_eq!(same.items, kit.items, "{}", kit.id);
            assert_eq!((&same.armor, &same.offhand), (&kit.armor, &kit.offhand));
        }
        let mut s = Stock::of(&KitDef::new("X"));
        let sword = Some(KitItemSpec::simple("minecraft:stone", 3));
        // Copies come from the player's own slots; the buttons and dividers do nothing.
        assert!(s.click(60, 0, ClickType::Pickup, sword.clone()));
        assert!(!s.click(43, 0, ClickType::Pickup, None));
        assert!(s.click(5, 1, ClickType::Pickup, None));
        assert_eq!(s.slots[5].as_ref().unwrap().count, 1);
        assert_eq!(s.cursor.as_ref().unwrap().count, 2);
        let mut kit = KitDef::new("X");
        s.put_into(&mut kit);
        assert_eq!(kit.items[0].as_ref().unwrap().count, 2, "the cursor is kept");
    }
}
