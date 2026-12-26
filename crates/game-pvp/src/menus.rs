//! PvP inventory views. A click resolves to an action stored with that exact view.
//! No UI operation is allowed to move real inventory items or execute inside a click.
mod admin;
mod commands;
mod cosmetics;
mod editor;
mod kits;
mod matches;
mod prompt;
mod ranked;
mod social;

use crate::duel::{BattleMode, DuelSettings, PvpArenaState};
use crate::network::{Cue, PvpNetwork, TEXTS, context, customize_restriction, restriction};
use mc_proto::packets::inventory::ClickType;
use mc_proto::packets::login::{GameProfile, Property};
use mc_text::Component;
use mc_text::minimessage::Placeholder;
use meteus_hub::HubService;
use meteus_sim::hooks::{Priority, Registry};
use meteus_sim::instance::Instance;
use meteus_sim::item::{Comp, ItemStack, TooltipHide};
use meteus_sim::menu::Inventory;
use platform_ui::cosmetics::CosmeticCategory;
use platform_ui::lang::Messages;
pub(crate) use prompt::Prompt;
use std::collections::HashMap;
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
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DuelPage {
    Overview,
    Kits(usize),
    Rules,
    Rounds,
}
#[derive(Clone, Debug)]
pub enum TeamPage {
    Mode,
    Size,
    /// Mode, players a team, page.
    Kits(BattleMode, usize, usize),
    Confirm {
        mode: BattleMode,
        size: usize,
        kit: String,
        opponent: Option<Uuid>,
        party: Uuid,
        opponent_party: Option<Uuid>,
    },
}
/// The rooms of the `VANILLA` kit editor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Room {
    /// The preset itself.
    Kit,
    /// The contents of the shulker box being edited.
    Box,
    Item,
    Enchantments,
    Material,
    Trim,
}
#[derive(Clone, Debug)]
pub enum Confirm {
    Party {
        group: Uuid,
        action: &'static str,
        member: Option<Uuid>,
    },
    Withdraw(u64),
}
#[derive(Clone, Debug)]
pub enum Page {
    Main,
    Play,
    Ranked,
    /// Every kit but the four of [`Page::Ranked`].
    RankedOther,
    Stats(Uuid),
    History(Uuid, usize),
    RankStats(Uuid),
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
    /// Choosing a kit to play with.
    Kits(usize),
    /// Choosing a kit to edit.
    Customize(usize),
    Layout,
    Presets,
    Editor(Room),
    Admin(admin::AdminPage),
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
    /// Whoever is typed into the anvil.
    SubmitName(String),
    InputMode(bool),
    Social(&'static str, Option<Uuid>),
    /// Invites a friend, to a new party when there is none.
    InviteFriend(Uuid),
    Confirm,
    Rank(String),
    /// Another version of the duel page, with the sound of the change.
    Duel(DuelSettings, DuelPage, (&'static str, f32, f32)),
    DuelGoal,
    DuelSend,
    BattleSend,
    VersusReply(bool),
    Kit(String),
    ResetLayout(String),
    Layout(String),
    LayoutReset,
    LayoutSave,
    Preset(usize),
    EditPreset(usize),
    DeletePreset(usize),
    Edit(editor::Edit),
    Admin(admin::AdminAction),
    Cosmetic(String),
}

/// How a slot was clicked.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Press {
    Left,
    Right,
    ShiftRight,
}

#[derive(Default)]
pub struct MenuState {
    views: HashMap<Uuid, View>,
    pending: HashMap<Uuid, Pending>,
    editing: HashMap<Uuid, editor::Editing>,
    layouts: HashMap<Uuid, kits::Layout>,
    stocks: HashMap<Uuid, admin::Stock>,
    pub(crate) prompts: HashMap<Uuid, Prompt>,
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
    title: Component,
    size: usize,
    buttons: HashMap<(usize, Press), Action>,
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

/// A value put into a menu text.
#[derive(Clone)]
enum Arg {
    /// Shown as it is.
    Text(String),
    /// MiniMessage of our own. A line that is only an empty one disappears; one with line breaks
    /// becomes several.
    Mini(String),
    Part(Component),
}

fn txt(value: impl ToString) -> Arg {
    Arg::Text(value.to_string())
}

fn mini(value: impl Into<String>) -> Arg {
    Arg::Mini(value.into())
}

type Args<'a> = &'a [(&'a str, Arg)];

/// The lines of a menu text: the name of an icon and its lore.
fn lines(messages: &Messages, key: &str, args: Args<'_>) -> Vec<Component> {
    let Some(raw) = messages.raw_in(TEXTS, key) else {
        platform_ui::lang::missing(TEXTS, key);
        return Vec::new();
    };
    let mut out = Vec::new();
    for line in raw.split('\n') {
        let mut text = line.to_owned();
        let mut gone = false;
        for (name, arg) in args {
            if let Arg::Mini(value) = arg {
                let tag = format!("<{name}>");
                gone |= value.is_empty() && line.trim() == tag;
                text = text.replace(&tag, value);
            }
        }
        if gone {
            continue;
        }
        let values: Vec<(&str, Placeholder)> = args
            .iter()
            .filter_map(|(name, arg)| match arg {
                Arg::Text(value) => Some((*name, Placeholder::text(value))),
                Arg::Part(value) => Some((*name, Placeholder::Component(value.clone()))),
                Arg::Mini(_) => None,
            })
            .collect();
        out.extend(text.split('\n').map(|l| messages.parse(l, &values).italic(false)));
    }
    out
}

fn line(messages: &Messages, key: &str, args: Args<'_>) -> Component {
    lines(messages, key, args)
        .into_iter()
        .next()
        .unwrap_or_else(Component::empty)
}

/// A stack to look at: `item`, or `item:potion` for a potion.
pub(crate) fn plain_icon(inst: &Instance, item: &str) -> ItemStack {
    let name = item.strip_prefix("minecraft:").unwrap_or(item);
    let (name, potion) = match name.split_once(':') {
        Some((name, potion)) => (name, Some(potion)),
        None => (name, None),
    };
    let items = inst.item_table();
    let id = items
        .get(name)
        .or_else(|| items.get("paper"))
        .expect("the item table has paper");
    let mut stack = ItemStack::new(id, 1).with(Comp::Tooltip(TooltipHide::Details));
    if let Some(potion) = potion {
        stack.set(Comp::Potion(format!("minecraft:{potion}")));
    }
    stack
}

fn named(mut stack: ItemStack, text: Vec<Component>) -> ItemStack {
    let mut text = text.into_iter();
    if let Some(name) = text.next() {
        stack.set(Comp::CustomName(name));
    }
    let lore: Vec<_> = text.collect();
    if !lore.is_empty() {
        stack.set(Comp::Lore(lore));
    }
    stack
}

fn pane(inst: &Instance, color: &str) -> ItemStack {
    plain_icon(inst, &format!("{color}_stained_glass_pane"))
        .with(Comp::CustomName(Component::empty()))
        .with(Comp::Tooltip(TooltipHide::All))
}

/// Puts a player's face on a head.
fn skin(item: &mut ItemStack, hub: &HubService, p: Uuid, name: &str) {
    if !valid_nickname(name) {
        return;
    }
    let texture = hub.profile(p).and_then(|prof| {
        Some(Property {
            name: "textures".into(),
            value: prof.skin_value.clone()?,
            signature: prof.skin_signature.clone(),
        })
    });
    item.set(Comp::Profile(Box::new(GameProfile {
        id: p,
        name: name.into(),
        properties: texture.into_iter().collect(),
    })));
}

/// `■■■□□` in MiniMessage.
fn bar(ratio: f64) -> String {
    let filled = (ratio.clamp(0.0, 1.0) * 10.0).round() as usize;
    format!(
        "<green>{}</green><dark_gray>{}</dark_gray>",
        "■".repeat(filled),
        "□".repeat(10 - filled)
    )
}

fn percent(ratio: f64) -> String {
    format!("{:.1}%", ratio.clamp(0.0, 1.0) * 100.0)
}

/// `방금 전`, `5분 전`, `3시간 전`, `2일 전`.
fn ago(ms: i64) -> String {
    let minutes = ms.max(0) / 60_000;
    match minutes {
        0 => "방금 전".to_owned(),
        1..60 => format!("{minutes}분 전"),
        60..1440 => format!("{}시간 전", minutes / 60),
        _ => format!("{}일 전", minutes / 1440),
    }
}

struct Panel<'a> {
    inst: &'a Instance,
    messages: &'a Messages,
    title: Component,
    items: Vec<ItemStack>,
    buttons: HashMap<(usize, Press), Action>,
    /// An editor: what the player's own slots show, and what is on the cursor.
    view: Option<(Inventory, ItemStack)>,
}
impl<'a> Panel<'a> {
    fn new(inst: &'a Instance, messages: &'a Messages, size: usize) -> Self {
        Self {
            inst,
            messages,
            title: Component::empty(),
            items: vec![ItemStack::EMPTY; size],
            buttons: HashMap::new(),
            view: None,
        }
    }
    fn title(&mut self, key: &str, args: Args<'_>) {
        self.title = line(self.messages, key, args);
    }
    fn set(&mut self, slot: usize, item: ItemStack) {
        self.items[slot] = item;
    }
    fn text(&self, key: &str, args: Args<'_>) -> Vec<Component> {
        lines(self.messages, key, args)
    }
    /// An icon with the text of `key`.
    fn show(&mut self, slot: usize, item: &str, key: &str, args: Args<'_>) {
        let text = self.text(key, args);
        self.set(slot, named(plain_icon(self.inst, item), text));
    }
    fn face(&mut self, slot: usize, h: &HubService, p: Uuid, name: &str, key: &str, args: Args<'_>) {
        self.show(slot, "player_head", key, args);
        skin(&mut self.items[slot], h, p, name);
    }
    fn glint(&mut self, slot: usize) {
        self.items[slot].set(Comp::GlintOverride(true));
    }
    fn click(&mut self, slot: usize, action: Action) {
        self.buttons.insert((slot, Press::Left), action);
    }
    fn right(&mut self, slot: usize, action: Action) {
        self.buttons.insert((slot, Press::Right), action);
    }
    /// Any click opens a page.
    fn go(&mut self, slot: usize, page: Page) {
        self.act(slot, Action::Open(page));
    }
    fn act(&mut self, slot: usize, action: Action) {
        self.right(slot, action.clone());
        self.click(slot, action);
    }
    fn close(&mut self, slot: usize, key: &str) {
        self.show(slot, "barrier", key, &[]);
        self.act(slot, Action::Close);
    }
    fn turn(&mut self, slot: usize, key: &str, page: Page) {
        self.show(slot, "arrow", key, &[]);
        self.go(slot, page);
    }
    fn fill(&mut self, color: &str) {
        let pane = pane(self.inst, color);
        self.items.fill(pane);
    }
    /// Panes around the edge.
    fn border(&mut self, color: &str) {
        let pane = pane(self.inst, color);
        let len = self.items.len();
        for (i, s) in self.items.iter_mut().enumerate() {
            if s.is_empty() && (i < 9 || i >= len - 9 || matches!(i % 9, 0 | 8)) {
                *s = pane.clone();
            }
        }
    }
}

/// How many players are in an instance.
fn present(h: &HubService, instance: &str) -> usize {
    h.snapshot
        .read()
        .instance_counts
        .get(instance)
        .copied()
        .unwrap_or(0)
}

fn uhc_args(h: &HubService, g: &PvpNetwork) -> [(&'static str, Arg); 2] {
    let seconds = g.uhc_reset_seconds();
    [
        ("count", txt(present(h, "pvp_uhc"))),
        ("left", txt(format!("{:02}:{:02}", seconds / 60, seconds % 60))),
    ]
}

/// The four game buttons both menus share.
fn games(
    panel: &mut Panel<'_>,
    h: &HubService,
    g: &PvpNetwork,
    p: Uuid,
    [uhc, pot, ranked, ffa]: [usize; 4],
) {
    let now = meteus_hub::runtime::now_ms();
    panel.show(uhc, "golden_apple", "game.uhc", &uhc_args(h, g));
    panel.act(uhc, Action::Route("pvp_uhc"));
    panel.show(
        pot,
        "splash_potion",
        "game.pot",
        &[("count", txt(present(h, "pvp_pot")))],
    );
    panel.act(pot, Action::Route("pvp_pot"));
    let view = g.ranked.overall_view(p, now);
    let progress = if view.placed() {
        view.ui_label_with_rating()
    } else {
        format!(
            "<gray>배치 <white>{} / {}</white></gray>",
            view.placement_played, view.placement_total
        )
    };
    let state = if g.ranked.queue.contains(p) {
        "<aqua>상대 탐색 중</aqua>"
    } else {
        "<gray>클릭하여 종목 선택</gray>"
    };
    panel.show(
        ranked,
        "nether_star",
        "game.ranked",
        &[("progress", mini(progress)), ("state", mini(state))],
    );
    panel.go(ranked, Page::Ranked);
    panel.show(
        ffa,
        "diamond_sword",
        "game.ffa",
        &[("count", txt(present(h, "pvp_ffa")))],
    );
    panel.act(ffa, Action::Route("pvp_ffa"));
}

fn main_page(panel: &mut Panel<'_>, h: &HubService, g: &PvpNetwork, p: Uuid) {
    panel.title("main.title", &[]);
    panel.border("black");
    let now = meteus_hub::runtime::now_ms();
    let s = g.stats.get(&p).cloned().unwrap_or_default();
    let view = g.ranked.overall_view(p, now);
    let (wins, losses) = g.ranked.record(p);
    let tier = if view.placed() {
        view.ui_label_with_rating()
    } else {
        format!(
            "<yellow>배치 {}/{}판 진행 중</yellow>",
            view.placement_played, view.placement_total
        )
    };
    let ratio = |a: u64, b: u64| {
        if a + b == 0 {
            0.0
        } else {
            a as f64 / (a + b) as f64
        }
    };
    let name = h.name(p).to_owned();
    panel.face(
        4,
        h,
        p,
        &name,
        "main.profile",
        &[
            ("name", txt(&name)),
            ("tier", mini(tier)),
            ("wins", txt(wins)),
            ("losses", txt(losses)),
            ("winrate", txt(percent(ratio(wins as u64, losses as u64)))),
            ("kills", txt(s.kills)),
            ("deaths", txt(s.deaths)),
            ("killrate", txt(percent(ratio(s.kills, s.deaths)))),
            ("streak", txt(s.streak)),
            ("best", txt(s.best_streak)),
        ],
    );
    panel.go(4, Page::Stats(p));
    games(panel, h, g, p, [20, 24, 22, 29]);
    let duel = Page::Input(Request::Duel, Box::new(Page::Main));
    let settings = Page::Settings(Box::new(Page::Main));
    for (slot, item, key, page) in [
        (28, "player_head", "main.duel", duel),
        (30, "chest", "main.kit", Page::Kits(0)),
        (31, "crafting_table", "main.edit", Page::Customize(0)),
        (32, "name_tag", "main.friends", Page::Friends(0, 0)),
        (33, "book", "main.stats", Page::Stats(p)),
        (34, "iron_sword", "main.party", Page::Party(PartyPage::Home, 0)),
        (51, "comparator", "main.settings", settings),
    ] {
        panel.show(slot, item, key, &[]);
        panel.go(slot, page);
    }
    panel.show(45, "ender_eye", "main.lobby", &[]);
    panel.act(45, Action::Route("pvp_lobby"));
    main_lobby(panel, 53);
    panel.close(49, "common.close");
}

/// The way out of PvP, to the lobby of the whole server.
fn main_lobby(panel: &mut Panel<'_>, slot: usize) {
    panel.show(slot, "nether_star", "common.main-lobby", &[]);
    panel.act(slot, Action::Route("lobby"));
}

fn play_page(panel: &mut Panel<'_>, h: &HubService, g: &PvpNetwork, p: Uuid) {
    panel.title("play.title", &[]);
    panel.fill("black");
    games(panel, h, g, p, [10, 12, 14, 16]);
    panel.show(22, "ender_eye", "main.lobby", &[]);
    panel.act(22, Action::Route("pvp_lobby"));
}

pub fn open(inst: &mut Instance, p: Uuid, page: Page) {
    if !inst.is_alive(p) {
        return;
    }
    editor::moving(inst, p, &page);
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
        Page::RankedOther | Page::RankStats(_) | Page::Editor(Room::Enchantments) => 45,
        Page::Play
        | Page::Rules
        | Page::Settings(_)
        | Page::Confirm(..)
        | Page::Ranked
        | Page::Stats(_)
        | Page::Editor(Room::Material) => 27,
        Page::Admin(ref page) => page.size(),
        _ => 54,
    };
    let mut panel = Panel::new(inst, &ctx.messages, size);
    match &page {
        Page::Main => main_page(&mut panel, &h, &g, p),
        Page::Play => play_page(&mut panel, &h, &g, p),
        Page::Rules => rules_page(&mut panel),
        Page::Kits(_) | Page::Customize(_) | Page::Layout | Page::Presets => {
            kits::render(&mut panel, &h, &g, p, &page)
        }
        Page::Editor(room) => editor::render(&mut panel, p, *room),
        Page::Ranked | Page::RankedOther | Page::Stats(_) | Page::History(..) | Page::RankStats(_) => {
            ranked::render(&mut panel, &h, &g, p, &page)
        }
        Page::Team(_) | Page::Duel { .. } => matches::render(&mut panel, &h, &g, p, &page),
        Page::Cosmetics { .. } => cosmetics::render(&mut panel, &h, p, &page),
        Page::Admin(page) => admin::render(&mut panel, &g, p, page),
        _ => social::render(&mut panel, &h, &g, p, &page),
    }
    drop(g);
    drop(h);
    let Panel {
        title,
        mut items,
        buttons,
        view,
        ..
    } = panel;
    let Some(state) = inst.resource_mut::<MenuState>() else {
        return;
    };
    state.pending.remove(&p);
    // The same menu with other contents stays open: the client's cursor does not jump.
    let old = state
        .views
        .get(&p)
        .filter(|v| v.size == size && size > 3 && v.title == title)
        .map(|v| (v.id, v.generation));
    if let Some((id, generation)) = old
        && inst.menu_generation(p) == Some(generation)
        && let Some(menu) = inst.edit_menu(p, id)
        && menu.view.is_some() == view.is_some()
    {
        menu.boxed = items;
        if let Some((view, carried)) = view {
            menu.view = Some(view);
            menu.carried = carried;
        }
        if let Some(view) = inst.resource_mut::<MenuState>().and_then(|s| s.views.get_mut(&p)) {
            view.page = page;
            view.buttons = buttons;
        }
        return;
    }
    // Going from one of our menus to another is not leaving it.
    if let Some(state) = inst.resource_mut::<MenuState>() {
        state.views.remove(&p);
    }
    let shown = title.clone();
    let id = if size == 3 {
        let input = std::mem::take(&mut items[0]);
        inst.open_input_anvil(p, shown, input, std::mem::take(&mut items[2]))
    } else if let Some((view, carried)) = view {
        let id = inst.open_editor_menu(p, (size / 9) as u8, shown, items, view);
        if let Some(menu) = id.and_then(|id| inst.edit_menu(p, id)) {
            menu.carried = carried;
        }
        id
    } else {
        inst.open_display_menu(p, (size / 9) as u8, shown, items)
    };
    if let (Some(id), Some(generation)) = (id, inst.menu_generation(p))
        && let Some(state) = inst.resource_mut::<MenuState>()
    {
        state.views.insert(
            p,
            View {
                id,
                generation,
                page,
                title,
                size,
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
    panel.title("rules.title", &[]);
    panel.fill("gray");
    panel.show(11, "lime_concrete", "rules.agree", &[]);
    panel.act(11, Action::Rule(true));
    let rules: Vec<String> = crate::lobby::DEFAULT_RULES_LIST
        .iter()
        .enumerate()
        .map(|(i, rule)| format!("<yellow><bold>{}.</bold></yellow> <white>{rule}</white>", i + 1))
        .collect();
    panel.show(13, "book", "rules.book", &[("rules", mini(rules.join("\n")))]);
    panel.show(15, "red_concrete", "rules.refuse", &[]);
    panel.act(15, Action::Rule(false));
}

/// A red line in chat, for a refusal.
fn refuse(inst: &Instance, p: Uuid, text: &str) {
    inst.send_message(p, &Component::text(text).color(mc_text::Named::Red));
}

fn say(inst: &Instance, p: Uuid, key: &str, args: Args<'_>) {
    let messages = context(inst).messages;
    for text in lines(&messages, key, args) {
        inst.send_message(p, &text);
    }
}

/// The answer to something a player asked for, with the prefix of its `kind`. An empty text has been
/// said already. Returns whether it worked.
fn reply(h: &mut HubService, p: Uuid, kind: &str, outcome: Result<&'static str, &'static str>) -> bool {
    let (state, text) = match outcome {
        Ok(text) => ("ok", text),
        Err(text) => ("error", text),
    };
    if !text.is_empty() {
        let line = h.messages.get_in(
            TEXTS,
            &format!("{kind}.{state}"),
            &[("text", Placeholder::text(text))],
        );
        h.notify(p, line);
    }
    outcome.is_ok()
}

/// Moves the player to another part of the server, unless they are in the middle of something.
fn route(inst: &mut Instance, p: Uuid, target: &'static str) {
    if let Some(reason) = restriction(inst, p, "메뉴를 사용할", false) {
        refuse(inst, p, &reason);
        close(inst, p);
        return;
    }
    close(inst, p);
    if target == inst.name() {
        return;
    }
    if target == "lobby" {
        inst.execute_command(p, "/lobby");
        return;
    }
    let ctx = context(inst);
    let pitch = if target == "pvp_uhc" || target == "pvp_lobby" {
        1.0
    } else {
        1.2
    };
    ctx.game
        .lock()
        .cue(p, Cue::Sound("minecraft:entity.enderman.teleport", 1.0, pitch));
    if target == "pvp_ffa" {
        say(inst, p, "game.ffa-joined", &[]);
    }
    inst.transfer(p, target);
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
        Action::Route(target) => route(inst, p, target),
        Action::Submit(_)
        | Action::SubmitName(_)
        | Action::InputMode(_)
        | Action::Social(..)
        | Action::InviteFriend(_)
        | Action::Confirm => social::act(inst, p, page, action),
        Action::Kit(_)
        | Action::ResetLayout(_)
        | Action::Layout(_)
        | Action::LayoutReset
        | Action::LayoutSave
        | Action::Preset(_)
        | Action::EditPreset(_)
        | Action::DeletePreset(_) => kits::act(inst, p, page, action),
        Action::Edit(edit) => editor::act(inst, p, edit),
        Action::Admin(action) => admin::act(inst, p, action),
        Action::Cosmetic(id) => cosmetics::click(inst, p, page, &id),
        _ => matches::act(inst, p, page, action),
    }
}

/// The button a click presses.
fn press(
    ev: &meteus_sim::hooks::InventoryClick,
    buttons: &HashMap<(usize, Press), Action>,
) -> Option<Action> {
    let slot = usize::try_from(ev.slot).ok()?;
    let get = |press| buttons.get(&(slot, press)).cloned();
    match (ev.click, ev.button) {
        (ClickType::Pickup | ClickType::QuickMove, 0) => get(Press::Left),
        (ClickType::Pickup, 1) => get(Press::Right),
        (ClickType::QuickMove, 1) => get(Press::ShiftRight).or_else(|| get(Press::Right)),
        _ => None,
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
        if was_cancelled || state.pending.contains_key(&p) {
            return;
        }
        let page = view.page.clone();
        let action = press(ev, &view.buttons);
        let pending = match page {
            Page::Editor(Room::Kit | Room::Box) => editor::click(inst, p, ev),
            Page::Layout | Page::Admin(admin::AdminPage::Items)
                if (0..41).contains(&ev.slot) || ev.slot >= 54 || ev.slot < 0 =>
            {
                kits::layout_click(inst, p, ev);
                None
            }
            Page::Admin(admin::AdminPage::Stock(_)) if !matches!(ev.slot, 41..54) => {
                admin::stock_click(inst, p, ev);
                None
            }
            page => action.map(|action| (page, action)),
        };
        if let Some((page, action)) = pending
            && let Some(state) = inst.resource_mut::<MenuState>()
            && let Some(view) = state.views.get(&p)
        {
            let pending = Pending {
                generation: view.generation,
                id: Some(view.id),
                action,
                page,
            };
            state.pending.insert(p, pending);
        }
    });
    r.hooks.client_menu_close.on(|inst, ev| {
        let reopen_action = inst
            .resource::<MenuState>()
            .and_then(|s| s.views.get(&ev.player))
            .filter(|view| ev.container == view.id)
            .and_then(|view| {
                let back = match &view.page {
                    Page::Anvil(_, back) => *back.clone(),
                    Page::Layout => Page::Customize(0),
                    // Closing a room of the editor leads back to the one before.
                    Page::Editor(room) => editor::parent(inst, ev.player, *room)?,
                    Page::Admin(page) => page.parent()?,
                    Page::Rules => {
                        let keep_open = inst.resource::<crate::lobby::PvpLobbyState>().is_some_and(|st| {
                            st.rules.enabled
                                && !st.rules.is_accepted(ev.player)
                                && !st.reopening_rule_gui.contains(&ev.player)
                        });
                        keep_open.then_some(Page::Rules)?
                    }
                    _ => return None,
                };
                Some((view.generation, view.page.clone(), Action::Open(back)))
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
        let Some(s) = inst.resource_mut::<MenuState>() else {
            return;
        };
        if s.views.get(&ev.player).is_some_and(|v| v.id == ev.container) {
            let page = s.views.remove(&ev.player).map(|v| v.page);
            left(inst, ev.player, page);
        }
    });
    r.hooks.chat.add(Priority::Lowest, false, prompt::chat);
    r.hooks.command.add(Priority::Lowest, false, prompt::command);
    r.hooks.leave.on(|inst, ev| {
        editor::finish(inst, ev.player);
        if let Some(s) = inst.resource_mut::<MenuState>() {
            s.views.remove(&ev.player);
            s.pending.remove(&ev.player);
            s.prompts.remove(&ev.player);
            s.layouts.remove(&ev.player);
            s.stocks.remove(&ev.player);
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
                if matches!(
                    pending.action,
                    Action::Open(_) | Action::Close | Action::InputMode(_) | Action::LayoutSave
                ) {
                    inst.sound_to(p, "minecraft:ui.button.click", 0.7, 1.2);
                }
                perform(inst, p, pending.page, pending.action);
            }
        }
    });
}

/// A menu was closed for good: editors keep what was made in them.
fn left(inst: &mut Instance, p: Uuid, page: Option<Page>) {
    match page {
        Some(Page::Editor(Room::Kit)) => editor::finish(inst, p),
        // Closing a room leads back to the one before, and a question comes back to it.
        Some(Page::Editor(_)) => editor::save(inst, p),
        Some(Page::Layout | Page::Admin(admin::AdminPage::Items)) => kits::layout_left(inst, p),
        Some(Page::Admin(admin::AdminPage::Stock(_))) => admin::stock_left(inst, p),
        _ => {}
    }
}

#[cfg(test)]
mod tests;
