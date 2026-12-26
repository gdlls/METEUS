//! Pieces shared by the arena minigames (SkyWars, The Bridge, TNT Run, Build Battle): tagged tool
//! items and button menus, per-player sidebars, the match end titles (`Effects.java`), the command
//! filter of a running match, and the one record per match (`Elo.placementChanges`,
//! `StatsRepository.record`, coin rewards).

use crate::HubService;
use crate::routing::InstanceRole;
use crate::runtime::{SharedHub, now_ms};
use crate::social::Channel;
use crate::sound;
use mc_nbt::{Compound, Tag};
use mc_proto::packets::display::{TeamParams, TeamRule};
use mc_proto::packets::inventory::ClickType;
use mc_text::minimessage::Placeholder;
use mc_text::{Component, Named};
use meteus_sim::hooks as hk;
use meteus_sim::instance::Instance;
use meteus_sim::item::{Comp, CompKind, FireworkExplosion, FireworkShape, Fireworks, ItemStack};
use platform_db::economy::{CoinChange, CounterOp, MatchParticipant, MatchRecord};
use platform_db::ranks::Rank;
use platform_ui::chat::format_chat_line;
use platform_ui::display::BoardView;
use platform_ui::lang::Messages;
use std::collections::HashMap;
use uuid::Uuid;

/// `Elo.START`: the rating of a player without rated games in a mode.
pub const ELO_START: i32 = 1000;
const ELO_MAX: i32 = 5000;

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
                stack.set(Comp::Lore(b.lore.into_iter().map(|l| l.italic(false)).collect()));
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

/// The arenas an instance plays in turn. The next one is loaded once everybody has left, so every
/// match starts on an untouched copy of its map.
#[derive(Debug, Default)]
pub struct Rotation {
    arenas: Vec<String>,
    index: usize,
    due: bool,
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
    }

    /// The arena to load now, once per ended match and only while nobody is inside.
    pub fn next_arena(&mut self, inst: &Instance) -> Option<String> {
        if !self.due || !inst.players().is_empty() {
            return None;
        }
        self.due = false;
        self.index = (self.index + 1) % self.arenas.len();
        Some(self.arenas[self.index].clone())
    }

    /// Called once a second while the arena waits, with the players who have no seat: those to seat
    /// now (left over from the last match, or turned away while it was full).
    pub fn strays(&mut self, unseated: &[Uuid]) -> Vec<Uuid> {
        self.strays.retain(|u, _| unseated.contains(u));
        let mut ready = Vec::new();
        for &u in unseated {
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

/// The game's sidebar of every player in the instance.
#[derive(Default)]
pub struct Boards {
    views: HashMap<Uuid, BoardView>,
}

impl Boards {
    pub fn show(&mut self, inst: &mut Instance, player: Uuid, title: &Component, lines: &[Component]) {
        if let Some(mut hud) = inst.hud(player) {
            self.views
                .entry(player)
                .or_insert_with(|| BoardView::new("meteus_game"))
                .update_custom(&mut hud, title, lines);
        }
    }

    /// The client's copy is cleared by its mirror when it changes instance.
    pub fn forget(&mut self, player: Uuid) {
        self.views.remove(&player);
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
/// block rules still apply. False without a hub, where there is no chat to replace.
pub fn scoped_chat(inst: &Instance, player: Uuid, raw: &str, scope: &Component, to: &[Uuid]) -> bool {
    let Some(shared) = inst.service::<SharedHub>() else {
        return false;
    };
    let mut hub = shared.lock();
    let Some(line) = hub.profile(player).map(|p| {
        format_chat_line(
            p.active_rank(now_ms()),
            p.display_name(),
            Some(scope),
            raw,
            &hub.messages,
        )
    }) else {
        return false;
    };
    hub.send_chat(player, raw, Channel::Global, to, Some(line));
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

/// The SkyWars level for an amount of experience.
pub fn skywars_level(xp: i64) -> i32 {
    let root = |a: f64, b: f64, c: f64| (-b + (b * b - 4.0 * a * c).sqrt()) / (2.0 * a);
    let xp = xp.max(0) as f64;
    let level = if xp <= 352.0 {
        root(1.0, 6.0, -xp)
    } else if xp <= 1507.0 {
        root(2.5, -40.5, 360.0 - xp)
    } else {
        root(4.5, -162.5, 2220.0 - xp)
    };
    level.floor() as i32
}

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

fn expected_score(rating: i32, opponent: i32) -> f64 {
    1.0 / (1.0 + 10f64.powf(f64::from(opponent.clamp(0, ELO_MAX) - rating.clamp(0, ELO_MAX)) / 400.0))
}

fn k_factor(rating: i32) -> f64 {
    match rating {
        ..1600 => 32.0,
        1600..2000 => 24.0,
        2000..2400 => 16.0,
        _ => 10.0,
    }
}

/// `Elo.placementChanges`: the rating change of each side from the finishing places (equal places
/// are a draw between them). The sole winner always gains, the sole last place always loses.
pub fn placement_changes(ratings: &[i32], places: &[i32]) -> Vec<i32> {
    let n = ratings.len().min(places.len());
    if n < 2 {
        return vec![0; n];
    }
    (0..n)
        .map(|i| {
            let total: f64 = (0..n)
                .filter(|&j| j != i)
                .map(|j| {
                    let actual = match places[i].cmp(&places[j]) {
                        std::cmp::Ordering::Less => 1.0,
                        std::cmp::Ordering::Equal => 0.5,
                        std::cmp::Ordering::Greater => 0.0,
                    };
                    k_factor(ratings[i]) * (actual - expected_score(ratings[i], ratings[j]))
                })
                .sum();
            // Java's `Math.round`: halves go up.
            let change = (total / (n - 1) as f64 + 0.5).floor() as i32;
            let best = (0..n).all(|j| j == i || places[j] >= places[i]);
            let worst = (0..n).all(|j| j == i || places[j] <= places[i]);
            match (best, worst) {
                (true, false) => change.max(1),
                (false, true) => change.min(-1),
                _ => change,
            }
        })
        .collect()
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
        let ratings: Vec<i32> = sides
            .iter()
            .map(|s| {
                let sum: i32 = s.members.iter().map(|m| self.rating(m.uuid, &outcome.mode)).sum();
                sum / s.members.len() as i32
            })
            .collect();
        let places: Vec<i32> = sides.iter().map(|s| s.placement).collect();
        let changes = placement_changes(&ratings, &places);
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
                    elo_after: Some((before + change).clamp(0, ELO_MAX)),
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

    #[test]
    fn placement_changes_match_the_original_rules() {
        assert_eq!(placement_changes(&[1000, 1000], &[1, 2]), vec![16, -16]);
        assert_eq!(placement_changes(&[1000, 1000], &[1, 1]), vec![0, 0]);
        // A favourite far ahead still gains one point, the underdog still loses one.
        assert_eq!(placement_changes(&[3000, 1000], &[1, 2]), vec![1, -1]);
        let four = placement_changes(&[1000; 4], &[1, 2, 3, 4]);
        assert_eq!(four, vec![16, 5, -5, -16]);
        assert_eq!(placement_changes(&[1000], &[1]), vec![0]);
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
