//! Pieces shared by the arena minigames (SkyWars, The Bridge, TNT Run, Build Battle): tagged tool
//! items and button menus, per-player sidebars, the match end titles (`Effects.java`), the command
//! filter of a running match, and the one record per match (`Elo.placementChanges`,
//! `StatsRepository.record`, coin rewards).

use crate::HubService;
use crate::elo;
use crate::matchflow;
use crate::routing::InstanceRole;
use crate::runtime::{SharedHub, now_ms};
use crate::social::Channel;
use crate::sound;
use mc_nbt::{Compound, Tag};
use mc_proto::packets::display::{TeamParams, TeamRule};
use mc_proto::packets::inventory::ClickType;
use mc_text::layout::marked;
use mc_text::minimessage::Placeholder;
use mc_text::{Component, Named};
use meteus_sim::hooks as hk;
use meteus_sim::instance::Instance;
use meteus_sim::item::{Comp, CompKind, FireworkExplosion, FireworkShape, Fireworks, ItemStack};
use platform_db::economy::{CoinChange, CounterOp, MatchParticipant, MatchRecord};
use platform_db::ranks::Rank;
use platform_ui::chat::format_chat_line;
use platform_ui::display::{BoardView, TabListView, framed, ranked_name};
use platform_ui::lang::Messages;
use platform_ui::table::{self, Row};
use std::collections::HashMap;
use uuid::Uuid;

/// Commands the network answers itself in every instance (`ProxyCommands.NAMES`): a running match
/// never blocks them.
const NETWORK_COMMANDS: &[&str] = &[
    "lobby",
    "hub",
    "l",
    "로비",
    "msg",
    "w",
    "tell",
    "whisper",
    "m",
    "귓",
    "r",
    "reply",
    "답장",
    "friend",
    "f",
    "친구",
    "block",
    "차단",
    "unblock",
    "차단해제",
    "ban",
    "unban",
    "pardon",
    "mute",
    "unmute",
    "staff",
    "운영",
    "운영진",
    "kick",
    "party",
    "p",
    "파티",
    "pc",
    "파티채팅",
    "rejoin",
    "재접속",
    "리조인",
    "report",
    "신고",
    "reports",
    "server",
    "leave",
    "again",
    "다시하기",
];

const TAG_ACTION: &str = "meteus_action";

/// Seconds a player may stand in a waiting arena without a seat before they are seated: long enough
/// for a transfer to a lobby to go through after a match.
const STRAY_SECONDS: i32 = 5;

// ---- tagged items and button menus ----------------------------------------------------------------

/// A tool or button item: the action it runs travels in its custom data.
pub fn action_item(inst: &Instance, material: &str, count: i32, action: &str, name: Component) -> ItemStack {
    let items = inst.item_table();
    let key = if material.contains(':') {
        material.to_owned()
    } else {
        format!("minecraft:{}", material.to_ascii_lowercase())
    };
    let id = items
        .get(&key)
        .or_else(|| items.get("minecraft:paper"))
        .unwrap_or_default();
    let mut nbt = Compound::new();
    nbt.insert(TAG_ACTION, Tag::String(action.to_owned()));
    ItemStack::new(id, count)
        .with(Comp::ItemName(name.italic(false)))
        .with(Comp::CustomData(nbt))
}

/// The action of a tool or button, or `None` for an ordinary item.
pub fn item_action(stack: &ItemStack) -> Option<&str> {
    match stack.get(CompKind::CustomData) {
        Some(Comp::CustomData(nbt)) => nbt.get_str(TAG_ACTION),
        _ => None,
    }
}

/// The action of the tool a main-hand right click used. A click that the client repeats for the
/// off hand carries `hand == 1` and must not run the tool a second time.
pub fn tool_action(inst: &Instance, ev: &hk::Interact) -> Option<String> {
    if !matches!(
        ev.action,
        hk::InteractAction::RightClickAir | hk::InteractAction::RightClickBlock
    ) || ev.hand != 0
    {
        return None;
    }
    inst.inventory(ev.player)
        .and_then(|inv| item_action(inv.selected_item()))
        .map(str::to_owned)
}

/// Item lore as it is written: a line for every line of the texts, and not in italics.
pub fn lore(texts: impl IntoIterator<Item = Component>) -> Comp {
    Comp::Lore(
        texts
            .into_iter()
            .flat_map(|text| text.lines())
            .map(|line| line.italic(false))
            .collect(),
    )
}

/// One button of a [`open_buttons`] menu.
pub struct Button {
    pub icon: String,
    pub label: Component,
    pub lore: Vec<Component>,
    pub action: String,
}

impl Button {
    pub fn new(icon: &str, label: Component, action: impl Into<String>) -> Self {
        Self {
            icon: icon.to_owned(),
            label,
            lore: Vec::new(),
            action: action.into(),
        }
    }

    pub fn lore(mut self, line: Component) -> Self {
        self.lore.push(line);
        self
    }
}

/// Opens a chest of buttons, filled from the first slot (up to 54).
pub fn open_buttons(
    inst: &mut Instance,
    player: Uuid,
    title: Component,
    buttons: Vec<Button>,
) -> Option<i32> {
    let rows = buttons.len().div_ceil(9).clamp(1, 6) as u8;
    let items = buttons
        .into_iter()
        .take(54)
        .map(|b| {
            let mut stack = action_item(inst, &b.icon, 1, &b.action, b.label);
            if !b.lore.is_empty() {
                stack.set(lore(b.lore));
            }
            stack
        })
        .collect();
    inst.open_display_menu(player, rows, title, items)
}

/// The action of a clicked menu button. Clicks on the viewer's own inventory never match.
pub fn clicked_button(inst: &Instance, ev: &hk::InventoryClick) -> Option<String> {
    if !matches!(ev.click, ClickType::Pickup | ClickType::QuickMove)
        || ev.slot < 0
        || inst.menu_id(ev.player) != Some(ev.container)
    {
        return None;
    }
    inst.menu_items(ev.player)?
        .get(ev.slot as usize)
        .and_then(item_action)
        .map(str::to_owned)
}

// ---- arenas between matches -------------------------------------------------------------------------

/// The arenas an instance plays in turn. The next one is loaded once everybody who goes to the
/// lobby has left, so every match starts on an untouched copy of its map.
#[derive(Debug, Default)]
pub struct Rotation {
    arenas: Vec<String>,
    index: usize,
    due: bool,
    /// Seconds the next arena has waited for players on their way out.
    waited: i32,
    strays: HashMap<Uuid, i32>,
}

impl Rotation {
    /// Without arenas the instance keeps the world it was made with.
    pub fn new(arenas: Vec<String>) -> Self {
        Self {
            arenas,
            ..Self::default()
        }
    }

    /// Whether this instance plays on its arenas' own maps.
    pub fn active(&self) -> bool {
        !self.arenas.is_empty()
    }

    /// A match ended: the next idle moment moves on to the next arena.
    pub fn match_over(&mut self) {
        self.due = !self.arenas.is_empty();
        self.waited = 0;
    }

    /// Between two matches: nobody is seated until the next arena stands.
    pub fn due(&self) -> bool {
        self.due
    }

    /// The arena to load now, once per ended match: called once a second, it waits a moment for
    /// those on their way to the lobby. Whoever plays again (or could not leave) stays inside.
    pub fn next_arena(&mut self, inst: &Instance) -> Option<String> {
        if !self.due {
            return None;
        }
        self.waited += 1;
        if self.waited <= STRAY_SECONDS && !inst.players().iter().all(|&u| matchflow::wants_again(inst, u)) {
            return None;
        }
        self.due = false;
        self.index = (self.index + 1) % self.arenas.len();
        Some(self.arenas[self.index].clone())
    }

    /// Called once a second while the arena waits, with the players who have no seat: those to seat
    /// now. Players who chose to play again come at once; the others were left over from the last
    /// match or turned away while it was full, and only come while there is `room`.
    pub fn strays(&mut self, inst: &Instance, unseated: &[Uuid], room: usize) -> Vec<Uuid> {
        self.strays.retain(|u, _| unseated.contains(u));
        if self.due {
            for &u in unseated {
                *self.strays.entry(u).or_insert(0) += 1;
            }
            return Vec::new();
        }
        let mut ready: Vec<Uuid> = unseated
            .iter()
            .copied()
            .filter(|&u| matchflow::wants_again(inst, u))
            .collect();
        for &u in unseated {
            if ready.len() >= room || matchflow::wants_again(inst, u) {
                continue;
            }
            let seconds = self.strays.entry(u).or_insert(0);
            *seconds += 1;
            if *seconds > STRAY_SECONDS {
                *seconds = 0;
                ready.push(u);
            }
        }
        ready
    }
}

/// The value for the arenas of an instance named `game-mode[-n]`: the part after the game, if any.
pub fn instance_mode(name: &str) -> Option<&str> {
    name.split(['-', '_'])
        .nth(1)
        .filter(|m| !m.is_empty() && m.parse::<u32>().is_err())
}

// ---- sidebars, titles, sounds -----------------------------------------------------------------------

/// The game's sidebar of every player in the instance, and the texts around their tab list.
#[derive(Default)]
pub struct Boards {
    views: HashMap<Uuid, (BoardView, TabListView)>,
}

impl Boards {
    /// Shows a player the game's own lines in the frame every sidebar has ([`framed`]).
    pub fn show(
        &mut self,
        inst: &mut Instance,
        messages: &Messages,
        player: Uuid,
        title: &Component,
        body: Vec<Component>,
    ) {
        let name = inst.name().to_owned();
        let online = online(inst);
        let lines = framed(messages, &name, now_ms(), body);
        if let Some(mut hud) = inst.hud(player) {
            let (board, tab) = self
                .views
                .entry(player)
                .or_insert_with(|| (BoardView::new("meteus_game"), TabListView::default()));
            board.update_custom(&mut hud, title, &lines);
            tab.refresh(&mut hud, messages, online, &name);
        }
    }

    /// The title and the lines a player sees.
    pub fn shown(&self, player: Uuid) -> Option<(&Component, &[Component])> {
        self.views.get(&player).and_then(|(board, _)| board.shown())
    }

    /// The title and the lines a player sees, written out with their looks and without the day,
    /// for tests.
    pub fn written(&self, player: Uuid) -> Vec<String> {
        let Some((title, lines)) = self.shown(player) else {
            return Vec::new();
        };
        let today = platform_ui::display::seoul_date_string(now_ms());
        std::iter::once(title.plain())
            .chain(lines.iter().map(|l| marked(l).replace(&today, "오늘")))
            .collect()
    }

    /// The client's copy is cleared by its mirror when it changes instance.
    pub fn forget(&mut self, player: Uuid) {
        self.views.remove(&player);
    }
}

/// The player's rank in front of their name in the tab list, for games without teams: the colour of
/// a team would be gone under it.
pub fn show_list_name(inst: &mut Instance, messages: &Messages, player: Uuid) {
    let rank = inst
        .service::<SharedHub>()
        .map_or(Rank::Default, |h| h.lock().rank(player));
    if let Some(name) = inst.player_name(player).map(str::to_owned) {
        inst.set_player_list_name(player, Some(ranked_name(messages, rank, &name)));
    }
}

/// Everyone on the network.
pub fn online(inst: &Instance) -> usize {
    inst.service::<SharedHub>()
        .map_or(0, |h| h.lock().snapshot.read().total_online())
        .max(inst.players().len())
        .max(1)
}

/// A player's name, also shortly after they left.
pub fn name_of(inst: &Instance, player: Uuid) -> String {
    if let Some(name) = inst.player_name(player) {
        return name.to_owned();
    }
    inst.service::<SharedHub>()
        .map(|h| h.lock().name(player).to_owned())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "알 수 없음".to_owned())
}

// ---- the result of a match ----------------------------------------------------------------------------

/// Rows of the result box everyone sees.
const RESULT_TOP: usize = 3;

/// A player or team in the result of a match.
#[derive(Clone, Debug)]
pub struct Standing {
    pub ids: Vec<Uuid>,
    pub name: String,
    /// What decides the place: more is better, earlier numbers count first.
    pub key: Vec<i64>,
    /// The columns, with their units (`3킬`).
    pub values: Vec<String>,
}

/// The standings from best to worst as table rows; equal ones share a place.
pub fn standing_rows(messages: &Messages, standings: &mut [Standing]) -> Vec<Row> {
    standings.sort_by(|a, b| b.key.cmp(&a.key).then_with(|| a.name.cmp(&b.name)));
    let keys: Vec<&Vec<i64>> = standings.iter().map(|s| &s.key).collect();
    standings
        .iter()
        .zip(table::places(&keys))
        .map(|(s, place)| {
            s.values
                .iter()
                .fold(Row::new(place, &s.name), |row, v| row.value(messages, v))
        })
        .collect()
}

/// The end of a match in chat: head lines and standings.
#[derive(Clone, Debug, Default)]
pub struct MatchResult {
    pub head: Vec<Component>,
    pub standings: Vec<Standing>,
}

impl MatchResult {
    /// The result box of one viewer: the head lines, the best three and the viewer's own row.
    pub fn render(&self, messages: &Messages, viewer: Uuid) -> Component {
        let mut standings = self.standings.clone();
        let rows = standing_rows(messages, &mut standings);
        let rows: Vec<Row> = rows
            .into_iter()
            .zip(&standings)
            .map(|(r, s)| r.mine(s.ids.contains(&viewer)))
            .collect();
        table::result(messages, self.head.clone(), &rows, RESULT_TOP)
    }

    /// Shows everyone in the instance their box.
    pub fn send(&self, inst: &Instance, messages: &Messages) {
        for viewer in inst.players() {
            inst.send_message(viewer, &self.render(messages, viewer));
        }
    }
}

/// A team as every viewer sees it above heads and in the tab list.
pub struct TeamTag {
    pub id: String,
    pub prefix: Component,
    pub color: Named,
    pub members: Vec<Uuid>,
}

/// Shows the teams' coloured name tags to everyone in the instance.
pub fn show_team_tags(inst: &mut Instance, tags: &[TeamTag]) {
    let names: Vec<Vec<String>> = tags
        .iter()
        .map(|t| {
            t.members
                .iter()
                .filter_map(|&u| inst.player_name(u).map(str::to_owned))
                .collect()
        })
        .collect();
    for viewer in inst.players() {
        let Some(mut hud) = inst.hud(viewer) else { continue };
        let proto = hud.protocol();
        for (tag, names) in tags.iter().zip(&names) {
            hud.team(
                &tag.id,
                TeamParams {
                    display: Component::text(&tag.id).to_nbt(proto),
                    options: 0,
                    nametag: TeamRule::Always,
                    collision: TeamRule::Always,
                    color: tag.color as i32,
                    prefix: tag.prefix.to_nbt(proto),
                    suffix: Component::text("").to_nbt(proto),
                },
            );
            if !names.is_empty() {
                hud.team_join(&tag.id, names.clone());
            }
        }
    }
}

/// A chat line that only `to` hears, with a scope tag in front. The network's mute, filter and
/// block rules still apply, but not the wait between two public lines. False without a hub, where there is no chat to replace.
pub fn scoped_chat(inst: &Instance, player: Uuid, raw: &str, scope: &Component, to: &[Uuid]) -> bool {
    let Some(shared) = inst.service::<SharedHub>() else {
        return false;
    };
    let scope = if scope.plain().is_empty() {
        scope.clone()
    } else {
        scope.clone().append(Component::text(" "))
    };
    let mut hub = shared.lock();
    let Some(line) = hub.profile(player).map(|p| {
        format_chat_line(
            p.active_rank(now_ms()),
            p.display_name(),
            Some(&scope),
            raw,
            &hub.messages,
        )
    }) else {
        return false;
    };
    hub.send_chat(player, raw, Channel::Team, to, Some(line));
    true
}

/// Whether the player talks in the instance's own chat (not in party or friend chat).
pub fn in_local_chat(inst: &Instance, player: Uuid) -> bool {
    inst.service::<SharedHub>().is_none_or(|h| {
        h.lock()
            .channels
            .get(&player)
            .is_none_or(|c| *c == Channel::Global)
    })
}

pub fn title(
    inst: &mut Instance,
    player: Uuid,
    title: &Component,
    subtitle: &Component,
    times: (i32, i32, i32),
) {
    if let Some(mut hud) = inst.hud(player) {
        hud.title(title, subtitle, times);
    }
}

pub fn action_bar(inst: &mut Instance, player: Uuid, text: &Component) {
    if let Some(mut hud) = inst.hud(player) {
        hud.action_bar(text);
    }
}

/// `Sounds.countdown`: 3, 2, 1 rise in pitch.
pub fn countdown_sound(inst: &Instance, player: Uuid, remaining: i32) {
    let pitch = match remaining {
        3.. => 1.0,
        2 => 1.2,
        _ => 1.5,
    };
    inst.sound_to(player, "minecraft:block.note_block.pling", 0.9, pitch);
}

/// One second of a countdown: the number as a title, with its sound.
pub fn countdown(
    inst: &mut Instance,
    messages: &Messages,
    player: Uuid,
    remaining: i32,
    subtitle: &Component,
) {
    let own = format!("countdown.{remaining}");
    let key = if messages.has(&own) { &own } else { "countdown" };
    let number = messages.get(key, &[("seconds", Placeholder::text(remaining))]);
    title(inst, player, &number, subtitle, (0, 22, 4));
    countdown_sound(inst, player, remaining);
}

/// `Sounds.queueJoin`.
pub fn join_sound(inst: &Instance, player: Uuid) {
    inst.sound_to(player, "minecraft:block.note_block.pling", 0.8, 1.2);
}

/// `Sounds.fightStart`.
pub fn start_sound(inst: &Instance, player: Uuid) {
    inst.sound_to(player, "minecraft:block.note_block.pling", 1.0, 2.0);
}

/// How a match ended for one player.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Finish {
    Victory,
    Defeat,
    Draw,
}

/// `Effects.victory` / `defeat` / `draw`: the end title with its line under it and its sound.
pub fn finish_effect(inst: &mut Instance, messages: &Messages, player: Uuid, finish: Finish, line: &str) {
    let text = match finish {
        Finish::Victory => "<gradient:#FFEB84:#FFB908><bold>✪ 승리 ✪</bold></gradient>",
        Finish::Defeat => "<red><bold>패배</bold>",
        Finish::Draw => "<yellow><bold>⚔ 무승부 ⚔</bold>",
    };
    let sub = if line.is_empty() {
        Component::text("")
    } else {
        messages.parse("<gray><line>", &[("line", Placeholder::Text(line.to_owned()))])
    };
    title(inst, player, &messages.parse(text, &[]), &sub, (6, 60, 14));
    match finish {
        Finish::Victory => {
            sound::win(inst, player);
            victory_firework(inst, player);
        }
        Finish::Defeat => inst.sound_to(player, "minecraft:block.note_block.bass", 0.9, 0.6),
        Finish::Draw => sound::round_score(inst, player),
    }
}

/// One large yellow firework at the player.
pub fn victory_firework(inst: &mut Instance, player: Uuid) {
    let (Some(pos), Some(id)) = (
        inst.position(player),
        inst.item_table().get("minecraft:firework_rocket"),
    ) else {
        return;
    };
    if let Ok(fw) = Fireworks::new(
        1,
        vec![FireworkExplosion {
            shape: FireworkShape::LargeBall,
            colors: vec![0xFFFF55, 0xFFAA00],
            fade_colors: vec![0xFFFFFF],
            trail: false,
            twinkle: true,
        }],
    ) {
        inst.spawn_firework(player, pos, ItemStack::new(id, 1).with(Comp::Fireworks(fw)));
    }
}

/// `m:ss`, never negative.
pub fn clock(seconds: i32) -> String {
    let s = seconds.max(0);
    format!("{}:{:02}", s / 60, s % 60)
}

// ---- network ------------------------------------------------------------------------------------------

/// Back from a match: to the game's own lobby (`skywars-lobby`), or else to the main lobby.
pub fn send_to_lobby(inst: &Instance, player: Uuid) {
    let own = format!(
        "{}-lobby",
        inst.name().split(['-', '_']).next().unwrap_or_default()
    );
    let target = inst.service::<SharedHub>().and_then(|h| {
        let mut hub = h.lock();
        if inst.name() != own && hub.router.get(&own).is_some() {
            return Some(own);
        }
        hub.router.choose_instance(InstanceRole::Lobby, 1, now_ms())
    });
    inst.transfer(player, target.as_deref().unwrap_or("lobby-1"));
}

pub use platform_ui::cosmetics::sky_wars_level as skywars_level;

/// The Bridge level for an amount of experience.
pub fn bridge_level(xp: i64) -> i32 {
    let mut level = 0;
    while (xp as f64) > (50.0 * f64::from(level)).powf(1.5) {
        level += 1;
    }
    level
}

pub fn rank(inst: &Instance, player: Uuid) -> Rank {
    inst.service::<SharedHub>()
        .and_then(|h| h.lock().profile(player).map(|p| p.active_rank(now_ms())))
        .unwrap_or(Rank::Default)
}

/// A total such as `("bridge", "xp")`, 0 without one.
pub fn stat(inst: &Instance, player: Uuid, game: &str, stat: &str) -> i64 {
    inst.service::<SharedHub>()
        .map_or(0, |h| h.lock().stat_counter(player, game, stat))
}

/// Files a report about something a player made and shows it to the staff who are online.
pub fn file_report(inst: &Instance, reporter: Uuid, target: Uuid, reason: &str) {
    let Some(shared) = inst.service::<SharedHub>() else {
        return;
    };
    let mut hub = shared.lock();
    let (from, about) = (hub.name(reporter).to_owned(), hub.name(target).to_owned());
    let report = hub
        .moderation
        .file_report(reporter, &from, target, &about, reason, now_ms());
    let staff: Vec<Uuid> = {
        let online = hub.snapshot.read();
        online
            .players
            .keys()
            .copied()
            .filter(|u| hub.rank(*u).is_staff())
            .collect()
    };
    for u in staff {
        let line = format!(
            "[신고 #{}] {from} → {about} ({}) {reason}",
            report.id,
            inst.name()
        );
        hub.tell(u, line);
    }
}

/// Party members of `player` (the player included), empty without a party.
pub fn party_members(inst: &Instance, player: Uuid) -> Vec<Uuid> {
    inst.service::<SharedHub>()
        .and_then(|h| h.lock().parties.party_of(player).map(|p| p.members.clone()))
        .unwrap_or_default()
}

/// The players in groups that belong together: each party, and everyone else alone. The largest
/// groups come first, otherwise in the order given.
pub fn party_groups(inst: &Instance, players: &[Uuid]) -> Vec<Vec<Uuid>> {
    let mut groups: Vec<Vec<Uuid>> = Vec::new();
    for &u in players {
        if groups.iter().any(|g| g.contains(&u)) {
            continue;
        }
        let party = party_members(inst, u);
        let mut group = vec![u];
        group.extend(players.iter().filter(|p| **p != u && party.contains(p)));
        groups.push(group);
    }
    groups.sort_by_key(|g| std::cmp::Reverse(g.len()));
    groups
}

/// Whether a running match lets this command line through: the game's list (whole lines such as
/// `sw quit` or labels), its own commands, and the network's. Staff may always.
pub fn command_allowed(inst: &Instance, player: Uuid, line: &str, allowed: &[String], own: &[&str]) -> bool {
    let line = line.trim_start_matches('/').trim().to_lowercase();
    let label = line.split_whitespace().next().unwrap_or("");
    let label = label.rsplit(':').next().unwrap_or(label);
    NETWORK_COMMANDS.contains(&label)
        || own.contains(&label)
        || allowed.iter().any(|a| {
            let a = a.to_lowercase();
            label == a || line == a || line.strip_prefix(a.as_str()).is_some_and(|r| r.starts_with(' '))
        })
        || rank(inst, player).is_staff()
}

// ---- the match record ------------------------------------------------------------------------------

/// One player's part of a finished match.
#[derive(Clone, Debug)]
pub struct MemberResult {
    pub uuid: Uuid,
    pub won: bool,
    pub coins: i64,
    /// `(stat, op, value)` under the outcome's game.
    pub counters: Vec<(&'static str, CounterOp, i64)>,
}

/// One side (a team, a plot or a single player) and its place, 1 = first.
#[derive(Clone, Debug)]
pub struct SideResult {
    pub team: String,
    pub placement: i32,
    pub members: Vec<MemberResult>,
}

/// Everything recorded about one finished match.
#[derive(Clone, Debug)]
pub struct Outcome {
    pub match_id: Uuid,
    /// Counter namespace (`skywars`).
    pub game: &'static str,
    /// Rating mode (`skywars:solo`).
    pub mode: String,
    pub map: String,
    pub started_at_ms: i64,
    pub data: serde_json::Value,
    pub sides: Vec<SideResult>,
}

impl HubService {
    /// Levels per game, for cosmetics that unlock with them.
    pub fn game_levels(&self, player: Uuid) -> HashMap<String, i32> {
        let xp = |game| self.stat_counter(player, game, "xp");
        HashMap::from([
            ("skywars".to_owned(), skywars_level(xp("skywars"))),
            ("bridge".to_owned(), bridge_level(xp("bridge"))),
        ])
    }

    /// Rates, records and rewards one finished match. A match without two sides counts for nothing.
    pub fn finish_minigame(&mut self, server: &str, outcome: &Outcome) -> Option<MatchRecord> {
        let sides: Vec<&SideResult> = outcome.sides.iter().filter(|s| !s.members.is_empty()).collect();
        if sides.len() < 2 {
            return None;
        }
        let ratings: Vec<(i32, i32)> = sides
            .iter()
            .map(|s| {
                let sum: i32 = s.members.iter().map(|m| self.rating(m.uuid, &outcome.mode)).sum();
                (sum / s.members.len() as i32, s.placement)
            })
            .collect();
        let changes = elo::placement_changes(&ratings);
        let participants = sides
            .iter()
            .zip(&changes)
            .flat_map(|(side, change)| side.members.iter().map(move |m| (side, *change, m)))
            .map(|(side, change, m)| {
                let before = self.rating(m.uuid, &outcome.mode);
                MatchParticipant {
                    uuid: m.uuid,
                    team: Some(side.team.clone()),
                    placement: side.placement,
                    elo_before: Some(before),
                    elo_after: Some(elo::apply(before, change)),
                    won: m.won,
                    coins: m.coins,
                    counters: m
                        .counters
                        .iter()
                        .filter(|(_, _, v)| *v != 0)
                        .map(|(stat, op, v)| (outcome.game.to_owned(), (*stat).to_owned(), *op, *v))
                        .collect(),
                }
            })
            .collect();
        let record = MatchRecord {
            match_id: outcome.match_id,
            mode: outcome.mode.clone(),
            map: Some(outcome.map.clone()),
            server: server.to_owned(),
            started_at_ms: outcome.started_at_ms,
            ended_at_ms: now_ms(),
            data: outcome.data.clone(),
            participants,
        };
        self.record_match(&record);
        for p in record.participants.iter().filter(|p| p.coins > 0) {
            self.apply_coin_change(CoinChange {
                uuid: p.uuid,
                delta: p.coins,
                reason: "match".into(),
                reference: record.match_id.to_string(),
            });
        }
        Some(record)
    }
}

/// [`HubService::finish_minigame`] on the instance's hub, if it has one.
pub fn record_outcome(inst: &Instance, outcome: &Outcome) {
    if let Some(hub) = inst.service::<SharedHub>() {
        hub.lock().finish_minigame(inst.name(), outcome);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::Arc;

    #[test]
    fn levels_follow_experience() {
        assert_eq!(
            [0, 6, 7, 16, 352, 353, 1507, 1508].map(skywars_level),
            [0, 0, 1, 2, 16, 16, 31, 31]
        );
        assert_eq!([0, 1, 354].map(bridge_level), [0, 1, 2]);
    }

    fn member(id: u128, won: bool, coins: i64) -> MemberResult {
        MemberResult {
            uuid: Uuid::from_u128(id),
            won,
            coins,
            counters: vec![
                ("games", CounterOp::Add, 1),
                ("wins", CounterOp::Add, i64::from(won)),
            ],
        }
    }

    #[test]
    fn a_match_is_rated_recorded_and_paid_once() {
        let lang = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../content/lang");
        let mut hub = HubService::new(Arc::new(Messages::load_dir(&lang).unwrap()));
        let (a, b) = (Uuid::from_u128(1), Uuid::from_u128(2));
        let mut outcome = Outcome {
            match_id: Uuid::from_u128(77),
            game: "skywars",
            mode: "skywars:solo".into(),
            map: "mushroom".into(),
            started_at_ms: 0,
            data: serde_json::json!({}),
            sides: vec![SideResult {
                team: "1".into(),
                placement: 1,
                members: vec![member(1, true, 6)],
            }],
        };
        assert!(
            hub.finish_minigame("skywars", &outcome).is_none(),
            "one side is no match"
        );
        assert_eq!(hub.stat_counter(a, "skywars", "games"), 0);

        outcome.sides.push(SideResult {
            team: "2".into(),
            placement: 2,
            members: vec![member(2, false, 0)],
        });
        let rec = hub.finish_minigame("skywars", &outcome).unwrap();
        assert_eq!(rec.participants[0].elo_after, Some(1016));
        assert_eq!(hub.rating(a, "skywars:solo"), 1016);
        assert_eq!(hub.rating(b, "skywars:solo"), 984);
        assert_eq!(hub.stat_counter(a, "skywars", "wins"), 1);
        assert_eq!(hub.stat_counter(b, "skywars", "wins"), 0);
        // The ledger refuses the same match a second time.
        let again = hub.apply_coin_change(CoinChange {
            uuid: a,
            delta: 6,
            reason: "match".into(),
            reference: outcome.match_id.to_string(),
        });
        assert_eq!(again, platform_db::economy::LedgerOutcome::Duplicate);
    }
}
