//! PvP inventory views. A click resolves to an action stored with that exact view.
//! No UI operation is allowed to move real inventory items or execute inside a click.
mod commands;
mod cosmetics;
mod kits;
mod matches;
mod social;

#[cfg(test)]
mod tests;

use crate::duel::{BattleMode, DuelSettings, PvpArenaState};
use crate::network::{PvpNetwork, action_restriction, context};
use mc_proto::packets::inventory::ClickType;
use mc_proto::packets::login::{GameProfile, Property};
use mc_text::{Component, Named};
use meteus_hub::HubService;
use meteus_sim::hooks::{Priority, Registry};
use meteus_sim::instance::Instance;
use meteus_sim::item::{Comp, ItemStack};
use platform_ui::cosmetics::CosmeticCategory;
use platform_ui::lang::Messages;
use std::collections::{BTreeMap, HashMap};
use uuid::Uuid;

const GRID: [usize; 28] = [
    10, 11, 12, 13, 14, 15, 16, 19, 20, 21, 22, 23, 24, 25, 28, 29, 30, 31, 32, 33, 34, 37, 38, 39, 40, 41,
    42, 43,
];

#[derive(Clone, Debug)]
pub enum Request {
    Friend,
    Invite,
    Duel,
    Versus { kit: String },
}
#[derive(Clone, Copy, Debug)]
pub enum PartyPage {
    Home,
    Members,
    Settings,
    Public,
    Member(Uuid),
}
#[derive(Clone, Copy, Debug)]
pub enum DuelPage {
    Overview,
    Kits,
    Rules,
    Rounds,
    Custom,
}
#[derive(Clone, Debug)]
pub enum TeamPage {
    Mode,
    Size,
    Kits(BattleMode, usize),
    Confirm {
        mode: BattleMode,
        size: usize,
        kit: String,
        opponent: Option<Uuid>,
        party: Uuid,
        opponent_party: Option<Uuid>,
    },
}
#[derive(Clone, Debug)]
pub enum Confirm {
    Party {
        group: Uuid,
        action: &'static str,
        member: Option<Uuid>,
    },
    Withdraw(u64),
    RemoveFriend(Uuid),
}
#[derive(Clone, Debug)]
pub enum Page {
    Main,
    Play,
    Ranked,
    Stats(Uuid),
    History(Uuid, usize),
    RankStats(Uuid),
    Total(Uuid),
    Settings(Box<Page>),
    Input(Request, Box<Page>),
    Heads(Request, Box<Page>, usize),
    Anvil(Request, Box<Page>),
    Friends(usize, usize),
    Party(PartyPage, usize),
    Confirm(Confirm, Box<Page>),
    Team(TeamPage),
    Duel {
        target: Uuid,
        settings: DuelSettings,
        tab: DuelPage,
    },
    Kits(bool),
    Editor(kits::Editor),
    Vanilla(kits::Editor, usize),
    Rules,
    Cosmetics {
        category: Option<CosmeticCategory>,
        page: usize,
    },
}

#[derive(Clone, Debug)]
enum Action {
    Open(Page),
    Close,
    Rule(bool),
    Route(&'static str),
    Submit(Uuid),
    InputMode(bool),
    Social(&'static str, Option<Uuid>),
    Confirm,
    Rank(String),
    DuelSend,
    BattleSend,
    VersusReply(bool),
    Kit(String),
    Save,
    Swap(usize),
    VanillaItem(usize),
    Cosmetic(String),
}

#[derive(Default)]
pub struct MenuState {
    views: HashMap<Uuid, View>,
    pending: HashMap<Uuid, Pending>,
}
impl MenuState {
    pub fn page(&self, p: Uuid) -> Option<&Page> {
        self.views.get(&p).map(|v| &v.page)
    }
}

struct View {
    id: i32,
    generation: u64,
    page: Page,
    buttons: HashMap<(usize, i8), Action>,
}
struct Pending {
    generation: u64,
    id: Option<i32>,
    action: Action,
    page: Page,
}

pub fn valid_nickname(text: &str) -> bool {
    (1..=16).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

fn label<'a>(messages: &'a Messages, key: &'a str) -> &'a str {
    // Some callers pass a text of their own.
    messages.raw_in("pvp", key).unwrap_or_else(|| {
        if key.is_ascii() && key.contains('.') {
            platform_ui::lang::missing("pvp", key);
            return "";
        }
        key
    })
}

pub(crate) fn icon(inst: &Instance, item: &str, name: &str, lore: &[String]) -> ItemStack {
    let items = inst.item_table();
    let key = if item.contains(':') {
        item.to_owned()
    } else {
        format!("minecraft:{item}")
    };
    let id = items
        .get(&key)
        .or_else(|| items.get("minecraft:paper"))
        .expect("paper");
    let mut stack = ItemStack::new(id, 1).with(Comp::CustomName(
        Component::text(name).color(Named::Aqua).italic(false),
    ));
    if !lore.is_empty() {
        stack.set(Comp::Lore(
            lore.iter()
                .map(|l| Component::text(l).color(Named::Gray).italic(false))
                .collect(),
        ));
    }
    stack
}

fn head(inst: &Instance, hub: &HubService, p: Uuid, lore: &[String]) -> ItemStack {
    named_head(inst, hub, p, hub.name(p), lore)
}

fn named_head(inst: &Instance, hub: &HubService, p: Uuid, name: &str, lore: &[String]) -> ItemStack {
    let mut item = icon(inst, "player_head", name, lore);
    if valid_nickname(name) {
        let properties = hub
            .profile(p)
            .and_then(|prof| {
                prof.skin_value.as_ref().map(|value| Property {
                    name: "textures".into(),
                    value: value.clone(),
                    signature: prof.skin_signature.clone(),
                })
            })
            .into_iter()
            .collect();
        item.set(Comp::Profile(Box::new(GameProfile {
            id: p,
            name: name.into(),
            properties,
        })));
    }
    item
}

struct Panel<'a> {
    inst: &'a Instance,
    messages: &'a Messages,
    title: &'static str,
    custom_title: Option<Component>,
    items: Vec<ItemStack>,
    buttons: HashMap<(usize, i8), Action>,
}
impl<'a> Panel<'a> {
    fn new(inst: &'a Instance, messages: &'a Messages, title: &'static str, size: usize) -> Self {
        Self {
            inst,
            messages,
            title,
            custom_title: None,
            items: vec![ItemStack::EMPTY; size],
            buttons: HashMap::new(),
        }
    }
    fn set(&mut self, slot: usize, item: ItemStack) {
        self.items[slot] = item;
    }
    fn display(&mut self, slot: usize, item: &str, text: &str, lore: &[String]) {
        self.set(slot, icon(self.inst, item, label(self.messages, text), lore));
    }
    fn click(&mut self, slot: usize, action: Action) {
        self.buttons.insert((slot, 0), action);
    }
    fn right(&mut self, slot: usize, action: Action) {
        self.buttons.insert((slot, 1), action);
    }
    fn button(&mut self, slot: usize, item: &str, title: &str, action: Action) {
        self.display(slot, item, title, &[]);
        self.click(slot, action);
    }
    fn link(&mut self, slot: usize, item: &str, title: &str, page: Page) {
        self.button(slot, item, title, Action::Open(page));
    }
    fn back(&mut self, slot: usize, page: Page) {
        self.link(slot, "arrow", "control.back", page);
    }
    fn close(&mut self, slot: usize) {
        self.button(slot, "barrier", "control.close", Action::Close);
    }
    fn pages(&mut self, prev: usize, next: usize, page: usize, pages: usize, make: impl Fn(usize) -> Page) {
        if page > 0 {
            self.link(prev, "arrow", "control.previous", make(page - 1));
        }
        if page + 1 < pages {
            self.link(next, "arrow", "control.next", make(page + 1));
        }
    }
    fn border(&mut self) {
        let pane = icon(self.inst, "gray_stained_glass_pane", " ", &[]);
        let len = self.items.len();
        for (i, s) in self.items.iter_mut().enumerate() {
            if s.is_empty() && (i < 9 || i >= len - 9 || matches!(i % 9, 0 | 8)) {
                *s = pane.clone();
            }
        }
    }
}

fn main_page(panel: &mut Panel<'_>, h: &HubService, p: Uuid, small: bool) {
    panel.title = if small { "menu.play" } else { "menu.main" };
    panel.set(4, head(panel.inst, h, p, &[]));
    panel.click(4, Action::Open(Page::Stats(p)));
    panel.button(
        if small { 10 } else { 20 },
        "golden_apple",
        "play.uhc",
        Action::Route("pvp_uhc"),
    );
    panel.button(
        if small { 12 } else { 24 },
        "splash_potion",
        "play.pot",
        Action::Route("pvp_pot"),
    );
    panel.link(
        if small { 14 } else { 22 },
        "nether_star",
        "play.ranked",
        Page::Ranked,
    );
    panel.button(
        if small { 16 } else { 29 },
        "diamond_sword",
        "play.ffa",
        Action::Route("pvp_ffa"),
    );
    panel.button(
        if small { 22 } else { 45 },
        "ender_eye",
        "play.lobby",
        Action::Route("pvp_lobby"),
    );
    if !small {
        panel.button(16, "trident", "play.underwater", Action::Route("pvp_underwater"));
        panel.link(
            28,
            "player_head",
            "play.duel",
            Page::Input(Request::Duel, Box::new(Page::Main)),
        );
        panel.link(30, "chest", "play.kit", Page::Kits(false));
        panel.link(31, "crafting_table", "play.edit", Page::Kits(true));
        panel.link(32, "name_tag", "play.friends", Page::Friends(0, 0));
        panel.link(33, "book", "play.stats", Page::Stats(p));
        panel.link(34, "iron_sword", "play.party", Page::Party(PartyPage::Home, 0));
        panel.link(
            51,
            "comparator",
            "play.settings",
            Page::Settings(Box::new(Page::Main)),
        );
        panel.close(49);
    }
}

pub fn open(inst: &mut Instance, p: Uuid, page: Page) {
    if !inst.is_alive(p) {
        return;
    }
    let ctx = context(inst);
    let h = ctx.hub.lock();
    let g = ctx.game.lock();
    let page = match page {
        Page::Input(req, back)
            if h.profile(p)
                .is_some_and(|prof| prof.settings.request_head_selection) =>
        {
            Page::Heads(req, back, 0)
        }
        Page::Input(req, back) => Page::Anvil(req, back),
        other => other,
    };
    let size = match page {
        Page::Anvil(..) => 3,
        Page::Cosmetics { category: None, .. } => 36,
        Page::Play
        | Page::Rules
        | Page::Settings(_)
        | Page::Confirm(..)
        | Page::Ranked
        | Page::Stats(_)
        | Page::Total(_)
        | Page::RankStats(_) => 27,
        _ => 54,
    };
    let mut panel = Panel::new(inst, &ctx.messages, "menu.main", size);
    match &page {
        Page::Main | Page::Play => main_page(&mut panel, &h, p, matches!(page, Page::Play)),
        Page::Rules => rules_page(&mut panel),
        Page::Kits(_) | Page::Editor(_) | Page::Vanilla(..) => kits::render(&mut panel, &g, p, &page),
        Page::Team(_)
        | Page::Duel { .. }
        | Page::Ranked
        | Page::Stats(_)
        | Page::History(..)
        | Page::RankStats(_)
        | Page::Total(_) => matches::render(&mut panel, &h, &g, p, &page),
        Page::Cosmetics { .. } => cosmetics::render(&mut panel, &h, p, &page),
        _ => social::render(&mut panel, &h, &g, p, &page),
    }
    drop(g);
    drop(h);
    if size > 3 && !matches!(page, Page::Heads(..) | Page::Editor(..)) {
        panel.border();
    }
    let title = panel
        .custom_title
        .clone()
        .unwrap_or_else(|| ctx.messages.get_in("pvp", panel.title, &[]));
    let Panel {
        mut items, buttons, ..
    } = panel;
    let id = if size == 3 {
        let input = std::mem::take(&mut items[0]);
        inst.open_input_anvil(p, title, input, std::mem::take(&mut items[2]))
    } else {
        inst.open_display_menu(p, (size / 9) as u8, title, items)
    };
    if let (Some(id), Some(generation)) = (id, inst.menu_generation(p))
        && let Some(state) = inst.resource_mut::<MenuState>()
    {
        state.pending.remove(&p);
        state.views.insert(
            p,
            View {
                id,
                generation,
                page,
                buttons,
            },
        );
    }
}

pub fn current_page(inst: &Instance, p: Uuid) -> Option<Page> {
    inst.resource::<MenuState>()?.page(p).cloned()
}

pub fn close(inst: &mut Instance, p: Uuid) {
    if let Some(id) = inst.menu_id(p) {
        inst.close_display(p, id);
    }
}

fn rules_page(panel: &mut Panel<'_>) {
    panel.title = "menu.rules";
    let pane = icon(panel.inst, "gray_stained_glass_pane", " ", &[]);
    for slot in &mut panel.items {
        *slot = pane.clone();
    }
    panel.set(
        11,
        mini_icon(
            panel.inst,
            "lime_concrete",
            "<green><bold>[ 규칙에 동의합니다 ]</bold></green>",
            &[
                "<gray>클릭하면 서버 이용 규칙에 동의하고</gray>".to_owned(),
                "<gray>서버 플레이를 즉시 시작합니다.</gray>".to_owned(),
                String::new(),
                "<green><bold>▶ 클릭하여 동의 완료하기</bold></green>".to_owned(),
            ],
        ),
    );
    panel.click(11, Action::Rule(true));

    let mut book_lore = vec![
        "<gray>아래 규칙을 반드시 읽고 준수해 주십시오.</gray>".to_owned(),
        String::new(),
    ];
    for (i, line) in crate::lobby::DEFAULT_RULES_LIST.iter().enumerate() {
        book_lore.push(format!(
            "<yellow><bold>{}. </bold></yellow><white>{line}</white>",
            i + 1
        ));
    }
    book_lore.push(String::new());
    book_lore.push("<dark_gray>규칙을 준수하여 깨끗하고 즐거운 서버를 만들어주세요.</dark_gray>".to_owned());
    panel.set(
        13,
        mini_icon(
            panel.inst,
            "book",
            "<gold><bold>📜 METEUS 서버 이용 규칙</bold></gold>",
            &book_lore,
        ),
    );

    panel.set(
        15,
        mini_icon(
            panel.inst,
            "red_concrete",
            "<red><bold>[ 동의하지 않음 ]</bold></red>",
            &[
                "<gray>서버 규칙에 동의하지 않는 경우</gray>".to_owned(),
                "<gray>서버 플레이가 불가능하며 접속이 종료됩니다.</gray>".to_owned(),
                String::new(),
                "<red><bold>▶ 클릭 시 접속 종료 (퇴장)</bold></red>".to_owned(),
            ],
        ),
    );
    panel.click(15, Action::Rule(false));
}

fn mini_icon(inst: &Instance, item: &str, name_mm: &str, lore_mm: &[String]) -> ItemStack {
    let key = if item.contains(':') {
        item.to_owned()
    } else {
        format!("minecraft:{item}")
    };
    let id = inst
        .item_table()
        .get(&key)
        .or_else(|| inst.item_table().get("minecraft:paper"))
        .expect("paper");
    let mut stack = ItemStack::new(id, 1).with(Comp::CustomName(mc_text::minimessage::parse(&format!(
        "<!italic>{name_mm}</!italic>"
    ))));
    if !lore_mm.is_empty() {
        stack.set(Comp::Lore(
            lore_mm
                .iter()
                .map(|l| {
                    if l.is_empty() {
                        mc_text::Component::empty()
                    } else {
                        mc_text::minimessage::parse(&format!("<!italic>{l}</!italic>"))
                    }
                })
                .collect(),
        ));
    }
    stack
}

fn perform(inst: &mut Instance, p: Uuid, page: Page, action: Action) {
    if !inst.is_alive(p) {
        return;
    }
    match action {
        Action::Open(to) => open(inst, p, to),
        Action::Close => close(inst, p),
        Action::Rule(accept) => {
            if accept {
                crate::lobby::accept_rules(inst, p);
            } else {
                crate::lobby::decline_rules(inst, p);
            }
        }
        Action::Route(target) => {
            if let Some(reason) = action_restriction(inst, p, false) {
                inst.send_message(p, &Component::text(reason));
                return;
            }
            close(inst, p);
            if target != inst.name() {
                inst.transfer(p, target);
            }
        }
        Action::Submit(_) | Action::InputMode(_) | Action::Social(..) | Action::Confirm => {
            social::act(inst, p, page, action)
        }
        Action::Kit(_) | Action::Swap(_) | Action::Save | Action::VanillaItem(_) => {
            kits::act(inst, p, page, action)
        }
        Action::Cosmetic(id) => cosmetics::click(inst, p, page, &id),
        _ => matches::act(inst, p, page, action),
    }
}

pub(crate) fn install(r: &mut Registry) {
    commands::install(r);
    r.hooks.anvil_rename.on(social::rename);
    r.hooks.inventory_click.add(Priority::Highest, false, |inst, ev| {
        let p = ev.player;
        let generation = inst.menu_generation(p);
        let Some(state) = inst.resource_mut::<MenuState>() else {
            return;
        };
        let Some(view) = state.views.get(&p) else {
            return;
        };
        if ev.container != view.id || Some(view.generation) != generation {
            return;
        }
        let was_cancelled = ev.cancelled;
        ev.cancelled = true;
        if was_cancelled || ev.slot < 0 || ev.click != ClickType::Pickup || state.pending.contains_key(&p) {
            return;
        }
        let Some(action) = view.buttons.get(&(ev.slot as usize, ev.button)).cloned() else {
            return;
        };
        state.pending.insert(
            p,
            Pending {
                generation: view.generation,
                id: Some(view.id),
                action,
                page: view.page.clone(),
            },
        );
    });
    r.hooks.client_menu_close.on(|inst, ev| {
        let reopen_action = inst
            .resource::<MenuState>()
            .and_then(|s| s.views.get(&ev.player))
            .filter(|view| ev.container == view.id)
            .and_then(|view| match &view.page {
                Page::Anvil(_, back) => {
                    Some((view.generation, view.page.clone(), Action::Open(*back.clone())))
                }
                Page::Rules => {
                    let keep_open = inst.resource::<crate::lobby::PvpLobbyState>().is_some_and(|st| {
                        st.rules.enabled
                            && !st.rules.is_accepted(ev.player)
                            && !st.reopening_rule_gui.contains(&ev.player)
                    });
                    keep_open.then(|| (view.generation, view.page.clone(), Action::Open(Page::Rules)))
                }
                _ => None,
            });
        if let Some((generation, page, action)) = reopen_action
            && let Some(s) = inst.resource_mut::<MenuState>()
        {
            s.pending.insert(
                ev.player,
                Pending {
                    generation,
                    id: None,
                    page,
                    action,
                },
            );
        }
    });
    r.hooks.inventory_close.on(|inst, ev| {
        if let Some(s) = inst.resource_mut::<MenuState>()
            && s.views.get(&ev.player).is_some_and(|v| v.id == ev.container)
        {
            s.views.remove(&ev.player);
        }
    });
    r.hooks.leave.on(|inst, ev| {
        if let Some(s) = inst.resource_mut::<MenuState>() {
            s.views.remove(&ev.player);
            s.pending.remove(&ev.player);
        }
    });
    r.hooks.tick.on(|inst, _| {
        let Some(s) = inst.resource_mut::<MenuState>() else {
            return;
        };
        if s.pending.is_empty() {
            return;
        }
        let work = std::mem::take(&mut s.pending);
        for (p, pending) in work {
            if inst.menu_generation(p) == Some(pending.generation) && inst.menu_id(p) == pending.id {
                inst.sound_to(p, "minecraft:ui.button.click", 0.5, 1.1);
                perform(inst, p, pending.page, pending.action);
            }
        }
    });
}
