//! PvP Hub Lobby (`pvp_lobby`): hub spawn `(10.5, 101.0, -90.0, yaw=0.0)`, Hypixel-style
//! `LobbyLaunchPad` (`forward=2.6, upward=1.02, cooldown=500ms`), `RuleService` agreement gate,
//! 6 lobby NPCs (including `UNDERWATER` / `r1oe` and space-excluding gradient `STATS`), and
//! interactive leaderboard holograms.

use crate::lobby_visuals::{LobbyVisuals, build_leaderboard_lines, leaderboard_pos};
use crate::menus::{self, Page};
use crate::network::{action_restriction, context};
use mc_text::minimessage::parse as mini;
use mc_text::{ClickEvent, Color, Component, Named};
use mc_types::BlockPos;
use meteus_hub::HubService;
use meteus_sim::hooks::{InteractAction, Priority, Registry};
use meteus_sim::instance::Instance;
use meteus_sim::item::{Comp, ItemStack};
use meteus_sim::profile::SimProfile;
use platform_ui::hologram::HologramRegistry;
use platform_ui::lang::Messages;
use platform_ui::npc::{NpcAction, NpcRegistry, NpcSpec};
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

pub const VOID_RECOVERY_Y: f64 = 50.0;
pub const LAUNCH_TRAIL_MAX_TICKS: u64 = 24;
pub const LAUNCH_TRAIL_GROUND_DELAY_TICKS: u64 = 3;
/// Commands a player may use before agreeing: the rules themselves and the way out.
const RULE_GATE_COMMANDS: [&str; 18] = [
    "rules",
    "rule",
    "규칙",
    "동의",
    "agree",
    "accept",
    "규칙동의",
    "lobby",
    "hub",
    "로비",
    "discord",
    "디스코드",
    "dc",
    "youtube",
    "유튜브",
    "yt",
    "rejoin",
    "재접속",
];
const RULE_REMINDER_INTERVAL_TICKS: u64 = 80; // 4s

pub const DEFAULT_RULES_LIST: [&str; 7] = [
    "서버에 들어오면 규칙에 동의한 것으로 간주됩니다.",
    "욕설, 무단홍보, 차별적 발언 등 서버 내 분쟁을 조장할 만한 발언 및 행동은 금지됩니다.",
    "티밍과 러닝, 트롤링 등 플레이를 고의적으로 방해하고 해치는 행동은 금지됩니다.",
    "버그를 악용하는 것 또한 금지됩니다. 바로 신고해주십시오.",
    "핵을 포함한 비인가 프로그램의 사용은 금지됩니다.",
    "상대방의 동의 없이 지속적으로 공격하는 무단공격은 금지됩니다.",
    "운영진은 합당한 증거나 이유 없이 합리적 판단을 통해 처벌할 권한이 있습니다.",
];

pub const HUB_SPAWN: [f64; 3] = [10.5, 101.0, -90.0];
pub const HUB_YAW: f32 = 0.0;

pub const DEFAULT_FORWARD_SPEED: f64 = 2.6;
pub const DEFAULT_UPWARD_SPEED: f64 = 1.02;
pub const PAD_DETECTION_FOOTPRINT: f64 = 0.3;
pub const PAD_SURFACE_TOLERANCE: f64 = 0.45;
pub const FALL_PROTECTION_TICKS: u64 = 200; // 10s
/// Clicks on NPCs closer together than this count as one.
const NPC_CLICK_TICKS: u64 = 5;

const NPC_ENTITY_BASE: i32 = 200_000;
const LEADERBOARD_ENTITY_BASE: i32 = 210_000;

/// Space-excluding RGB linear gradient matching upstream `Text.gradient`.
pub fn visible_gradient(text: &str, from_rgb: u32, to_rgb: u32) -> Component {
    let visible = text.chars().filter(|&ch| ch != ' ').count();
    let [fr, fg, fb] = [
        ((from_rgb >> 16) & 0xFF) as f64,
        ((from_rgb >> 8) & 0xFF) as f64,
        (from_rgb & 0xFF) as f64,
    ];
    let [tr, tg, tb] = [
        ((to_rgb >> 16) & 0xFF) as f64,
        ((to_rgb >> 8) & 0xFF) as f64,
        (to_rgb & 0xFF) as f64,
    ];
    let mut out = Component::empty().bold(true);
    let mut index = 0usize;
    for ch in text.chars() {
        if ch == ' ' {
            out = out.append(Component::text(" "));
            continue;
        }
        let t = if visible <= 1 {
            0.0
        } else {
            index as f64 / (visible - 1) as f64
        };
        let r = (fr + (tr - fr) * t).round() as u32;
        let g = (fg + (tg - fg) * t).round() as u32;
        let b = (fb + (tb - fb) * t).round() as u32;
        let rgb = (r << 16) | (g << 8) | b;
        out = out.append(Component::text(ch.to_string()).color(Color::Rgb(rgb)));
        index += 1;
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PvpNpcKind {
    FieldFight,
    Ranked,
    Pot,
    Underwater,
    Ffa,
    Stats,
}

impl PvpNpcKind {
    pub const ALL: [Self; 6] = [
        Self::FieldFight,
        Self::Ranked,
        Self::Pot,
        Self::Underwater,
        Self::Ffa,
        Self::Stats,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::FieldFight => "난투장",
            Self::Ranked => "랭크전",
            Self::Pot => "pot",
            Self::Underwater => "수중전",
            Self::Ffa => "연습장",
            Self::Stats => "전적",
        }
    }

    pub fn from_alias(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_uppercase().as_str() {
            "FIELDFIGHT" | "NANTOU" | "UHC" | "난투장" | "난투" => Some(Self::FieldFight),
            "DUEL" | "RANKED" | "랭크전" | "랭크" => Some(Self::Ranked),
            "FFA" | "PRACTICE" | "연습장" | "연습" => Some(Self::Ffa),
            "POT" | "DPOT" | "포션" => Some(Self::Pot),
            "UNDERWATER" | "WATER" | "수중전" | "수중" => Some(Self::Underwater),
            "STATS" | "STAT" | "전적" | "내전적" | "내 전적" => Some(Self::Stats),
            _ => None,
        }
    }

    pub fn default_pos(self) -> ([f64; 3], f32) {
        match self {
            Self::FieldFight => ([10.5, 95.0, -42.5], 180.0),
            Self::Ranked => ([5.0, 95.0, -42.0], 180.0),
            Self::Pot => ([16.0, 95.0, -42.0], 180.0),
            Self::Underwater => ([19.0, 95.0, -43.0], 180.0),
            Self::Ffa => ([2.0, 95.0, -43.0], 180.0),
            Self::Stats => ([28.5, 101.0625, -93.5], 90.0),
        }
    }

    /// The large title over its head.
    pub fn title(self, messages: &Messages) -> Component {
        let key = match self {
            Self::FieldFight => "pvp.title.uhc",
            Self::Ranked => "pvp.title.ranked",
            Self::Pot => "pvp.title.pot",
            Self::Underwater => "pvp.title.underwater",
            Self::Ffa => "pvp.title.ffa",
            Self::Stats => return visible_gradient("내 전적", 0xFFF4C2, 0xFFA21A).bold(true),
        };
        messages.get(key, &[])
    }

    fn name(self) -> &'static str {
        match self {
            Self::Pot => "POT",
            Self::Stats => "내 전적",
            other => other.id(),
        }
    }

    pub fn subtitle_component(self, count: usize) -> Component {
        match self {
            Self::Stats => Component::text("▶ ")
                .color(Named::Gold)
                .append(Component::text("클릭하여 전적 확인").color(Named::Gray)),
            _ => Component::text("온라인: ").color(Named::White).append(
                Component::text(count.to_string()).color(match self {
                    Self::FieldFight => Named::Green,
                    Self::Ranked => Named::Gold,
                    Self::Pot => Named::LightPurple,
                    Self::Underwater | Self::Ffa => Named::Aqua,
                    Self::Stats => Named::Yellow,
                }),
            ),
        }
    }

    pub fn online_count(self, hub: &HubService, queue_len: usize) -> usize {
        let snap = hub.snapshot.read();
        let in_inst = |name: &str| snap.players.values().filter(|who| who.instance == name).count();
        match self {
            Self::FieldFight => in_inst("pvp_uhc"),
            Self::Ranked => queue_len,
            Self::Pot => in_inst("pvp_pot"),
            Self::Underwater => in_inst("pvp_underwater"),
            Self::Ffa => in_inst("pvp_ffa"),
            Self::Stats => 0,
        }
    }

    fn to_spec(self) -> NpcSpec {
        let (pos, yaw) = self.default_pos();
        let action = match self {
            Self::FieldFight => NpcAction::Game {
                game: "pvp_uhc".into(),
                mode: None,
            },
            Self::Pot => NpcAction::Game {
                game: "pvp_pot".into(),
                mode: None,
            },
            Self::Underwater => NpcAction::Game {
                game: "pvp_underwater".into(),
                mode: None,
            },
            Self::Ffa => NpcAction::Game {
                game: "pvp_ffa".into(),
                mode: None,
            },
            Self::Ranked => NpcAction::Menu {
                menu: "ranked".into(),
            },
            Self::Stats => NpcAction::Menu { menu: "stats".into() },
        };
        NpcSpec {
            id: self.id().into(),
            x: pos[0],
            y: pos[1],
            z: pos[2],
            yaw,
            pitch: 0.0,
            title: self.name().to_owned(),
            action,
        }
    }
}

#[derive(Clone, Debug)]
pub struct PvpLeaderboard {
    pub id: String,
    pub entity_id: i32,
    pub title: String,
    pub filters: Vec<String>,
    pub current_index: usize,
    pub pos: [f64; 3],
}

impl PvpLeaderboard {
    pub fn current_filter(&self) -> &str {
        self.filters
            .get(self.current_index)
            .map(String::as_str)
            .unwrap_or("")
    }

    pub fn cycle(&mut self, forward: bool) -> &str {
        if self.filters.len() > 1 {
            self.current_index = if forward {
                (self.current_index + 1) % self.filters.len()
            } else {
                (self.current_index + self.filters.len() - 1) % self.filters.len()
            };
        }
        self.current_filter()
    }
}

pub fn sanitize_speed(raw: f64, fallback: f64) -> f64 {
    if raw.is_finite() && raw >= 0.0 {
        raw
    } else {
        fallback
    }
}

/// Computes velocity vector along facing `yaw` matching `LobbyLaunchPad.computeLaunchVelocity`.
pub fn compute_launch_velocity(yaw_deg: f32, forward_speed: f64, upward_speed: f64) -> [f64; 3] {
    let fwd = sanitize_speed(forward_speed, 0.0);
    let up = sanitize_speed(upward_speed, 0.0);
    let yaw = if yaw_deg.is_finite() { yaw_deg as f64 } else { 0.0 };
    let rad = yaw.to_radians();
    [-rad.sin() * fwd, up, rad.cos() * fwd]
}

/// Whether the feet at `pos` rest on a slime block. The body is 0.6 wide, so a pad also works
/// from its edge; from half a block above it (a slab beside the pad) it does not.
pub fn is_stepping_on_slime_pad(inst: &Instance, [x, y, z]: [f64; 3]) -> bool {
    if y - y.floor() > PAD_SURFACE_TOLERANCE {
        return false;
    }
    let Some(slime) = inst.block_table().state("minecraft:slime_block", &[]) else {
        return false;
    };
    let below = y.floor() as i32 - 1;
    let edges = [-PAD_DETECTION_FOOTPRINT, PAD_DETECTION_FOOTPRINT];
    edges.iter().any(|dx| {
        edges.iter().any(|dz| {
            let pos = BlockPos::new((x + dx).floor() as i32, below, (z + dz).floor() as i32);
            inst.block(pos) == slime
        })
    })
}

/// PvP Rules Agreement state machine (`RuleService.java`). `accepted` mirrors the hub profile
/// (`players.rules_agreed_at`) of the players in this lobby.
pub struct RuleState {
    pub enabled: bool,
    pub accepted: HashSet<Uuid>,
    pub decision_epoch: HashMap<Uuid, u64>,
}

impl Default for RuleState {
    fn default() -> Self {
        Self {
            enabled: crate::content::get().rules.enabled,
            accepted: HashSet::new(),
            decision_epoch: HashMap::new(),
        }
    }
}

impl RuleState {
    /// Takes over what the player's profile says; an agreement is asked for only once.
    fn sync(&mut self, player: Uuid, agreed: bool) {
        if agreed {
            self.accepted.insert(player);
        } else {
            self.accepted.remove(&player);
        }
    }

    pub fn is_accepted(&self, player: Uuid) -> bool {
        !self.enabled || self.accepted.contains(&player)
    }

    pub fn accept(&mut self, player: Uuid) -> u64 {
        let ep = self.decision_epoch.entry(player).or_insert(0);
        *ep += 1;
        self.accepted.insert(player);
        *ep
    }

    pub fn reset(&mut self, player: Uuid) -> u64 {
        let ep = self.decision_epoch.entry(player).or_insert(0);
        *ep += 1;
        self.accepted.remove(&player);
        *ep
    }
}

#[derive(Clone, Copy, Debug)]
struct LaunchTrail {
    started_tick: u64,
    expires_tick: u64,
}

pub struct PvpLobbyState {
    pub enabled: bool,
    pub forward_speed: f64,
    pub upward_speed: f64,
    pub cooldown_ticks: u64,
    pub give_hotbar: bool,
    pub allow_flight: bool,
    pub last_launch_tick: HashMap<Uuid, u64>,
    pub fall_protection_until: HashMap<Uuid, u64>,
    launch_trails: HashMap<Uuid, LaunchTrail>,
    pub rules: RuleState,
    rule_reminders: HashMap<Uuid, u64>,
    pub reopening_rule_gui: HashSet<Uuid>,
    pub npcs: NpcRegistry,
    pub npc_entities: HashMap<i32, PvpNpcKind>,
    pub holograms: HologramRegistry,
    pub leaderboards: Vec<PvpLeaderboard>,
    pub leaderboard_entities: HashMap<i32, usize>,
    pub visuals: LobbyVisuals,
    last_interact: HashMap<(Uuid, i32, bool), u64>,
    npc_clicked: HashMap<Uuid, u64>,
}

impl Default for PvpLobbyState {
    fn default() -> Self {
        let specs: Vec<_> = PvpNpcKind::ALL.iter().map(|k| k.to_spec()).collect();
        let npcs = NpcRegistry::from_specs(specs);
        let mut npc_entities = HashMap::new();
        let mut npc_id_map = HashMap::new();
        let mut holograms = HologramRegistry::new(NPC_ENTITY_BASE + 100);
        for (idx, kind) in PvpNpcKind::ALL.into_iter().enumerate() {
            let eid = NPC_ENTITY_BASE + idx as i32;
            npc_entities.insert(eid, kind);
            npc_id_map.insert(kind, eid);
            let (pos, _) = kind.default_pos();
            holograms.upsert(
                format!("pvp_npc_{}", kind.id()),
                "pvp_lobby",
                [pos[0], pos[1] + 2.35, pos[2]],
                vec![kind.name().to_owned()],
                false,
            );
        }
        let content = crate::content::get();
        let pads = content.launchpad;
        let leaderboards = vec![
            PvpLeaderboard {
                id: "kills".into(),
                entity_id: LEADERBOARD_ENTITY_BASE,
                title: "처치 순위".into(),
                filters: vec!["1일".into(), "1달".into(), "1년".into(), "전체".into()],
                current_index: 0,
                pos: leaderboard_pos("kills").unwrap_or(HUB_SPAWN),
            },
            PvpLeaderboard {
                id: "streak".into(),
                entity_id: LEADERBOARD_ENTITY_BASE + 1,
                title: "연킬 순위".into(),
                filters: vec!["1일".into(), "1달".into(), "1년".into(), "전체".into()],
                current_index: 0,
                pos: leaderboard_pos("streak").unwrap_or(HUB_SPAWN),
            },
            PvpLeaderboard {
                id: "category_rating".into(),
                entity_id: LEADERBOARD_ENTITY_BASE + 2,
                title: "종목별 레이팅".into(),
                filters: vec!["SWORD".into(), "AXE".into(), "UHC".into(), "POT".into()],
                current_index: 0,
                pos: leaderboard_pos("category_rating").unwrap_or(HUB_SPAWN),
            },
            PvpLeaderboard {
                id: "overall_rating".into(),
                entity_id: LEADERBOARD_ENTITY_BASE + 3,
                title: "종합 레이팅".into(),
                filters: vec!["종합".into()],
                current_index: 0,
                pos: leaderboard_pos("overall_rating").unwrap_or(HUB_SPAWN),
            },
        ];
        let mut leaderboard_entities = HashMap::new();
        let mut lb_id_map = HashMap::new();
        for (idx, lb) in leaderboards.iter().enumerate() {
            leaderboard_entities.insert(lb.entity_id, idx);
            lb_id_map.insert(lb.id.clone(), lb.entity_id);
            holograms.upsert(
                format!("pvp_lb_{}", lb.id),
                "pvp_lobby",
                lb.pos,
                vec![lb.title.clone(), lb.current_filter().to_owned()],
                false,
            );
        }
        let mut visuals = LobbyVisuals::default();
        visuals.init(220_000, &npc_id_map, &lb_id_map);
        Self {
            enabled: pads.enabled,
            forward_speed: sanitize_speed(pads.forward_speed, DEFAULT_FORWARD_SPEED),
            upward_speed: sanitize_speed(pads.upward_speed, DEFAULT_UPWARD_SPEED),
            cooldown_ticks: pads.cooldown_ms.div_ceil(50),
            give_hotbar: content.give_hotbar,
            allow_flight: content.allow_flight,
            last_launch_tick: HashMap::new(),
            fall_protection_until: HashMap::new(),
            launch_trails: HashMap::new(),
            rules: RuleState::default(),
            rule_reminders: HashMap::new(),
            reopening_rule_gui: HashSet::new(),
            npcs,
            npc_entities,
            holograms,
            leaderboards,
            leaderboard_entities,
            visuals,
            last_interact: HashMap::new(),
            npc_clicked: HashMap::new(),
        }
    }
}

impl PvpLobbyState {
    pub fn npc_entity_id(&self, kind: PvpNpcKind) -> Option<i32> {
        self.npc_entities
            .iter()
            .find_map(|(&eid, &k)| (k == kind).then_some(eid))
    }

    pub fn leaderboard(&self, id: &str) -> Option<&PvpLeaderboard> {
        self.leaderboards.iter().find(|lb| lb.id == id)
    }

    pub fn leaderboard_entity_id(&self, id: &str) -> Option<i32> {
        self.leaderboard(id).map(|lb| lb.entity_id)
    }

    pub fn npc_count(&self, inst: &Instance, kind: PvpNpcKind) -> usize {
        let ctx = context(inst);
        let h = ctx.hub.lock();
        let q_len = ctx.game.lock().ranked_players();
        kind.online_count(&h, q_len)
    }

    pub fn collect_npc_counts(&self, inst: &Instance) -> HashMap<PvpNpcKind, usize> {
        let ctx = context(inst);
        let h = ctx.hub.lock();
        let q_len = ctx.game.lock().ranked_players();
        PvpNpcKind::ALL
            .into_iter()
            .map(|k| (k, k.online_count(&h, q_len)))
            .collect()
    }

    pub fn collect_lb_lines(&self, inst: &Instance) -> HashMap<String, Vec<Component>> {
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        self.leaderboards
            .iter()
            .map(|lb| (lb.id.clone(), build_leaderboard_lines(inst, lb, now_ms)))
            .collect()
    }

    pub fn try_launch(&mut self, inst: &mut Instance, player: Uuid, to: [f64; 3], yaw: f32) -> bool {
        if !self.enabled || !self.rules.is_accepted(player) {
            return false;
        }
        if inst.is_flying(player) || inst.game_mode(player) == Some(3) || inst.seat_of(player).is_some() {
            return false;
        }
        if !is_stepping_on_slime_pad(inst, to) {
            return false;
        }
        let now = inst.ticks();
        if let Some(&last) = self.last_launch_tick.get(&player)
            && now.saturating_sub(last) < self.cooldown_ticks
        {
            return false;
        }
        self.last_launch_tick.insert(player, now);
        self.fall_protection_until
            .insert(player, now + FALL_PROTECTION_TICKS);
        self.launch_trails.insert(
            player,
            LaunchTrail {
                started_tick: now,
                expires_tick: now + LAUNCH_TRAIL_MAX_TICKS,
            },
        );
        let vel = compute_launch_velocity(yaw, self.forward_speed, self.upward_speed);
        inst.set_velocity(player, vel);
        inst.play_sound(to, "minecraft:entity.slime.jump", 0, 1.0, 1.0);
        inst.play_sound(to, "minecraft:entity.slime.squish", 0, 0.8, 1.15);
        inst.play_sound(to, "minecraft:entity.bat.takeoff", 0, 0.7, 0.9);
        let burst = [to[0], to[1] + 0.1, to[2]];
        inst.spawn_particle(burst, "minecraft:item_slime", [0.35, 0.1, 0.35], 0.08, 24, false);
        inst.spawn_particle(burst, "minecraft:cloud", [0.3, 0.1, 0.3], 0.06, 14, false);
        inst.spawn_particle(burst, "minecraft:poof", [0.25, 0.08, 0.25], 0.04, 8, false);
        true
    }
}

fn lobby_hotbar_item(inst: &Instance, item: &str, name_mm: &str, lore_mm: &str) -> ItemStack {
    let id = inst
        .item_table()
        .get(item)
        .or_else(|| inst.item_table().get("minecraft:paper"))
        .expect("paper");
    let mut stack = ItemStack::new(id, 1);
    stack.set(Comp::CustomName(mini(&format!("<!italic>{name_mm}</!italic>"))));
    stack.set(Comp::Lore(vec![mini(&format!(
        "<!italic><gray>{lore_mm}</gray></!italic>"
    ))]));
    stack
}

fn apply_lobby_player_state(inst: &mut Instance, player: Uuid, give_hotbar: bool, allow_flight: bool) {
    inst.set_game_mode_of(player, 2);
    inst.clear_hazards(player);
    inst.clear_player_effects(player);
    inst.set_player_invisible(player, false);
    inst.set_attack_speed_base(player, 4.0);
    inst.set_max_health(player, 20.0);
    inst.set_health(player, 20.0);
    inst.set_food(player, 20, 5.0);
    inst.set_no_damage_ticks(player, 0);
    if allow_flight {
        inst.set_allow_flight(player, true);
    }
    if give_hotbar {
        let compass = lobby_hotbar_item(
            inst,
            "minecraft:compass",
            "<aqua><bold>게임 선택</bold></aqua>",
            "통합 게임 모드 선택 (/games)",
        );
        let star = lobby_hotbar_item(
            inst,
            "minecraft:nether_star",
            "<gradient:#FFAA00:#FF5500><bold>랭크전</bold></gradient>",
            "1v1 랭크 큐 등록 / 취소",
        );
        let gapple = lobby_hotbar_item(
            inst,
            "minecraft:golden_apple",
            "<green><bold>난투장</bold></green>",
            "UHC 오픈월드 입장",
        );
        let pot = lobby_hotbar_item(
            inst,
            "minecraft:splash_potion",
            "<light_purple><bold>POT</bold></light_purple>",
            "POT 아레나 입장",
        );
        let book = lobby_hotbar_item(
            inst,
            "minecraft:book",
            "<yellow><bold>내 전적</bold></yellow>",
            "내 티어 및 전체 전적",
        );
        if let Some(inv) = inst.inventory_mut(player) {
            inv.items.fill(ItemStack::EMPTY);
            inv.items[0] = compass;
            inv.items[1] = star;
            inv.items[4] = gapple;
            inv.items[5] = pot;
            inv.items[8] = book;
        }
    } else if let Some(inv) = inst.inventory_mut(player) {
        inv.items.fill(ItemStack::EMPTY);
    }
}

fn apply_rule_restrictions(inst: &mut Instance, player: Uuid) {
    let _ = inst.add_effect(player, "minecraft:blindness", 0, 1200);
    let _ = inst.add_effect(player, "minecraft:slowness", 4, 1200);
}

/// A line of the rules' texts.
fn rule_line(inst: &Instance, player: Uuid, key: &str) {
    let line = context(inst)
        .messages
        .get_in(crate::network::TEXTS, &format!("rules.{key}"), &[]);
    inst.send_message(player, &line);
}

fn agree_button(inst: &Instance) -> Component {
    let text = |key: &str| context(inst).messages.get_in(crate::network::TEXTS, key, &[]);
    Component::text("  ").append(
        text("rules.agree-button")
            .click(ClickEvent::RunCommand("/동의".into()))
            .hover(text("rules.agree-hover")),
    )
}

pub fn send_rules_chat(inst: &mut Instance, player: Uuid) {
    let gap = Component::empty();
    inst.send_message(player, &gap);
    rule_line(inst, player, "header");
    inst.send_message(player, &gap);
    for (i, line) in DEFAULT_RULES_LIST.iter().enumerate() {
        inst.send_message(
            player,
            &mini(&format!(
                "<yellow><bold>{}.</bold></yellow> <white>{line}</white>",
                i + 1
            )),
        );
    }
    inst.send_message(player, &gap);
    rule_line(inst, player, "footer");
    inst.send_message(player, &gap);
    if needs_rules(inst, player) {
        inst.send_message(player, &agree_button(inst));
        inst.send_message(player, &gap);
    }
}

/// Asks a player who has to agree again.
fn send_rules_prompt(inst: &mut Instance, player: Uuid) {
    let gap = Component::empty();
    let messages = context(inst).messages;
    let text = |key: &str| messages.get_in(crate::network::TEXTS, key, &[]);
    inst.send_message(player, &gap);
    rule_line(inst, player, "header");
    inst.send_message(player, &gap);
    rule_line(inst, player, "prompt");
    rule_line(inst, player, "prompt-how");
    inst.send_message(player, &gap);
    let gui = text("rules.gui-button")
        .click(ClickEvent::RunCommand("/규칙 gui".into()))
        .hover(text("rules.gui-hover"));
    let buttons = agree_button(inst).append(Component::text("   ")).append(gui);
    inst.send_message(player, &buttons);
    inst.send_message(player, &gap);
    rule_line(inst, player, "footer");
    inst.send_message(player, &gap);
    let (title, subtitle) = (text("rules.needed-title"), text("rules.needed-subtitle"));
    if let Some(mut hud) = inst.hud(player) {
        hud.title(&title, &subtitle, (4, 30, 6));
    }
}

/// Whether the rules gate of this lobby still holds the player.
pub fn needs_rules(inst: &Instance, player: Uuid) -> bool {
    inst.resource::<PvpLobbyState>()
        .is_some_and(|st| !st.rules.is_accepted(player))
}

pub fn accept_rules(inst: &mut Instance, player: Uuid) {
    let newly = context(inst)
        .hub
        .lock()
        .record_rules_agreed(player, meteus_hub::runtime::now_ms());
    let was_accepted = inst
        .resource_scope(|_, st: &mut PvpLobbyState| {
            let already = st.rules.accepted.contains(&player);
            st.rules.accept(player);
            st.rule_reminders.remove(&player);
            st.reopening_rule_gui.remove(&player);
            already
        })
        .unwrap_or(!newly);
    if !was_accepted {
        inst.remove_effect(player, "minecraft:blindness");
        inst.remove_effect(player, "minecraft:slowness");
    }
    if matches!(menus::current_page(inst, player), Some(Page::Rules)) {
        menus::close(inst, player);
    }
    if was_accepted {
        rule_line(inst, player, "already");
        return;
    }
    if let Some(mut hud) = inst.hud(player) {
        hud.title(
            &mini("<green><bold>동의 완료!</bold></green>"),
            &mini("<gray>METEUS 서버에 오신 것을 환영합니다.</gray>"),
            (4, 40, 10),
        );
    }
    rule_line(inst, player, "accepted");
}

pub fn decline_rules(inst: &mut Instance, player: Uuid) {
    if matches!(menus::current_page(inst, player), Some(Page::Rules)) {
        inst.resource_scope(|_, st: &mut PvpLobbyState| {
            st.reopening_rule_gui.insert(player);
        });
        menus::close(inst, player);
    }
    inst.kick_player(
        player,
        &mini("<red><bold>서버 이용 규칙에 동의하지 않아 접속이 종료되었습니다.</bold>\n<gray>다시 접속하여 규칙에 동의하신 후 서버를 이용하실 수 있습니다.</gray></red>"),
    );
}

pub fn reset_rules(inst: &mut Instance, player: Uuid) {
    // A player in another instance is asked again on the next visit to the PvP lobby.
    context(inst).hub.lock().clear_rules_agreed(player);
    let (enabled, give_hotbar, allow_flight) = inst
        .resource_scope(|_, st: &mut PvpLobbyState| {
            st.rules.reset(player);
            st.rule_reminders.remove(&player);
            (st.rules.enabled, st.give_hotbar, st.allow_flight)
        })
        .unwrap_or((false, false, true));
    if enabled && inst.is_alive(player) {
        apply_lobby_player_state(inst, player, give_hotbar, allow_flight);
        apply_rule_restrictions(inst, player);
        send_rules_prompt(inst, player);
        menus::open(inst, player, Page::Rules);
    }
}

pub fn init_pvp_lobby(inst: &mut Instance) {
    inst.use_map(&crate::content::get().hub_world)
        .expect("validated pvp_lobby map");
    inst.insert_resource(PvpLobbyState::default());
}

pub fn lobby_profile() -> SimProfile {
    SimProfile::lobby()
}

pub fn install_pvp_lobby_hooks(r: &mut Registry) {
    r.hooks.join.on(|inst, ev| {
        let p = ev.player;
        let hub = crate::content::get().hub_spawn;
        inst.teleport(p, [hub.x, hub.y, hub.z], Some((hub.yaw, 0.0)));
        let agreed = context(inst)
            .hub
            .lock()
            .profile(p)
            .is_some_and(|prof| prof.rules_agreed_at_ms.is_some());
        let (give_hotbar, allow_flight, needs_rules) = inst
            .resource_scope(|inst, st: &mut PvpLobbyState| {
                st.rules.sync(p, agreed);
                let needs_rules = !st.rules.is_accepted(p);
                let counts = st.collect_npc_counts(inst);
                let lbs = st.collect_lb_lines(inst);
                st.visuals.spawn_all_for(inst, p, &counts, &lbs);
                (st.give_hotbar, st.allow_flight, needs_rules)
            })
            .unwrap_or((false, true, false));
        apply_lobby_player_state(inst, p, give_hotbar, allow_flight);
        if needs_rules {
            apply_rule_restrictions(inst, p);
            menus::open(inst, p, Page::Rules);
        } else {
            inst.send_message(
                p,
                &Component::text(
                    "[PvP 로비] 연습장(/ffa), UHC(/uhc), POT(/pot), 수중전(/수중전)을 선택할 수 있습니다.",
                ),
            );
        }
    });

    r.hooks.tick.on(|inst, _| {
        let now = inst.ticks();
        inst.resource_scope(|inst, st: &mut PvpLobbyState| {
            let mut active_trails = Vec::new();
            st.launch_trails.retain(|&p, tr| {
                if now > tr.expires_tick
                    || !inst.is_alive(p)
                    || inst.is_flying(p)
                    || inst.game_mode(p) == Some(3)
                {
                    return false;
                }
                if now.saturating_sub(tr.started_tick) > LAUNCH_TRAIL_GROUND_DELAY_TICKS
                    && inst.on_ground(p) == Some(true)
                {
                    return false;
                }
                active_trails.push(p);
                true
            });
            for p in active_trails {
                if let Some(pos) = inst.position(p) {
                    let tpos = [pos[0], pos[1] + 0.15, pos[2]];
                    inst.spawn_particle(tpos, "minecraft:cloud", [0.15, 0.08, 0.15], 0.02, 3, false);
                    if now % 2 == 0 {
                        inst.spawn_particle(tpos, "minecraft:item_slime", [0.15, 0.08, 0.15], 0.02, 2, false);
                    }
                }
            }

            let update_npcs = now % 20 == 0;
            let update_lbs = now % 60 == 0;
            if update_npcs || update_lbs || !st.visuals.unlisting.is_empty() {
                let counts = if update_npcs {
                    st.collect_npc_counts(inst)
                } else {
                    HashMap::new()
                };
                let lbs = if update_lbs {
                    st.collect_lb_lines(inst)
                } else {
                    HashMap::new()
                };
                st.visuals.tick_sync(inst, &counts, &lbs, update_npcs, update_lbs);
            }

            if st.rules.enabled && now % 20 == 0 {
                let players: Vec<Uuid> = inst.players().to_vec();
                for p in players {
                    if !st.rules.is_accepted(p) && inst.is_alive(p) {
                        if !inst.has_effect(p, "minecraft:blindness")
                            || !inst.has_effect(p, "minecraft:slowness")
                        {
                            apply_rule_restrictions(inst, p);
                        }
                        let last = st.rule_reminders.get(&p).copied().unwrap_or(0);
                        if now.saturating_sub(last) >= RULE_REMINDER_INTERVAL_TICKS {
                            st.rule_reminders.insert(p, now);
                            inst.sound_to(p, "minecraft:block.note_block.pling", 0.6, 1.2);
                            if let Some(mut hud) = inst.hud(p) {
                                hud.action_bar(&mini(
                                    "<yellow><bold>⚠ 서버 규칙에 동의해야 플레이할 수 있습니다. (/동의)</bold></yellow>",
                                ));
                            }
                        }
                    }
                }
            }
        });
    });

    r.hooks.player_move.on(|inst, ev| {
        let p = ev.player;
        let to = ev.to;
        let from = ev.from;
        let yaw = inst.rotation(p).map(|r| r.0).unwrap_or(0.0);
        let moved_block_dist =
            ((to[0] - from[0]).powi(2) + (to[1] - from[1]).powi(2) + (to[2] - from[2]).powi(2)) > 0.0004;
        let blocked_by_rules = inst
            .resource::<PvpLobbyState>()
            .is_some_and(|st| st.rules.enabled && !st.rules.is_accepted(p));
        if blocked_by_rules {
            if moved_block_dist {
                // Cancelling makes the move handler teleport back to `from` once.
                ev.cancelled = true;
            }
            return;
        }
        if to[1] < crate::content::get().hub_void_y {
            // The move handler teleports to `ev.to` when it differs from the requested position;
            // calling `teleport` here would be overwritten by the handler's `p.pos = pos`.
            let hub = crate::content::get().hub_spawn;
            ev.to = [hub.x, hub.y, hub.z];
            return;
        }
        inst.resource_scope(|inst, st: &mut PvpLobbyState| {
            let _ = st.try_launch(inst, p, to, yaw);
        });
    });

    r.hooks.leave.on(|inst, ev| {
        let p = ev.player;
        inst.resource_scope(|inst, st: &mut PvpLobbyState| {
            st.last_launch_tick.remove(&p);
            st.fall_protection_until.remove(&p);
            st.launch_trails.remove(&p);
            st.rule_reminders.remove(&p);
            st.reopening_rule_gui.remove(&p);
            st.last_interact.retain(|&(u, _, _), _| u != p);
            st.npc_clicked.remove(&p);
            st.holograms.remove_player(p);
            st.visuals.despawn_for(inst, p);
        });
        if !matches!(inst.game_mode(p), Some(1 | 3)) {
            inst.set_allow_flight(p, false);
        }
    });

    r.hooks.chat.add(Priority::Low, false, |inst, ev| {
        if inst
            .resource::<PvpLobbyState>()
            .is_some_and(|st| st.rules.enabled && !st.rules.is_accepted(ev.player))
        {
            ev.cancelled = true;
            rule_line(inst, ev.player, "chat-blocked");
        }
    });

    // Before the party/friend interception and every command of its own.
    r.hooks.command.add(Priority::Low, true, |inst, ev| {
        if !needs_rules(inst, ev.player) {
            return;
        }
        let first = ev.line.split_whitespace().next().unwrap_or_default();
        let cmd = first
            .trim_start_matches('/')
            .rsplit(':')
            .next()
            .unwrap_or_default()
            .to_lowercase();
        if !RULE_GATE_COMMANDS.contains(&cmd.as_str()) {
            ev.cancelled = true;
            rule_line(inst, ev.player, "command-blocked");
        }
    });

    r.hooks.interact.add(Priority::High, false, |inst, ev| {
        if !matches!(
            ev.action,
            InteractAction::RightClickAir | InteractAction::RightClickBlock
        ) || ev.hand != 0
        {
            return;
        }
        let p = ev.player;
        let (needs_rules, give_hotbar) = inst
            .resource::<PvpLobbyState>()
            .map(|st| (st.rules.enabled && !st.rules.is_accepted(p), st.give_hotbar))
            .unwrap_or((false, false));
        if needs_rules {
            ev.cancelled = true;
            return;
        }
        if !give_hotbar {
            return;
        }
        let slot = inst.inventory(p).map(|inv| inv.selected).unwrap_or(99);
        if matches!(slot, 4 | 5)
            && let Some(reason) = action_restriction(inst, p, false)
        {
            ev.cancelled = true;
            inst.send_message(p, &Component::text(reason));
            return;
        }
        match slot {
            0 => {
                ev.cancelled = true;
                menus::open(inst, p, Page::Play);
            }
            1 => {
                ev.cancelled = true;
                menus::open(inst, p, Page::Ranked);
            }
            4 => {
                ev.cancelled = true;
                inst.transfer(p, "pvp_uhc");
            }
            5 => {
                ev.cancelled = true;
                inst.transfer(p, "pvp_pot");
            }
            8 => {
                ev.cancelled = true;
                menus::open(inst, p, Page::Stats(p));
            }
            _ => {}
        }
    });

    // Leaderboard clicks run at Lowest so left-click (`attack = true`) is processed before lobby protection cancels it.
    r.hooks.entity_interact.add(Priority::Lowest, false, |inst, ev| {
        let p = ev.player;
        let eid = ev.entity_id;
        if !ev.attack && ev.hand != 0 {
            return;
        }
        let now = inst.ticks();
        let forward = !ev.attack;
        let hit = inst
            .resource_scope(|inst, st: &mut PvpLobbyState| {
                let idx = st.leaderboard_entities.get(&eid).copied().or_else(|| {
                    let id = st.visuals.entity_to_lb.get(&eid)?;
                    st.leaderboards.iter().position(|lb| &lb.id == id)
                });
                let Some(idx) = idx else {
                    return false;
                };
                if st.last_interact.get(&(p, eid, ev.attack)) == Some(&now) {
                    return true;
                }
                st.last_interact.insert((p, eid, ev.attack), now);
                if !st.rules.is_accepted(p) || !inst.reaches(p, st.leaderboards[idx].pos) {
                    return true;
                }
                let lb = &mut st.leaderboards[idx];
                let filter = lb.cycle(forward).to_owned();
                let id = lb.id.clone();
                let title = lb.title.clone();
                let pos = lb.pos;
                st.holograms.upsert(
                    format!("pvp_lb_{id}"),
                    "pvp_lobby",
                    pos,
                    vec![title, filter],
                    false,
                );
                let lbs = st.collect_lb_lines(inst);
                st.visuals.tick_sync(inst, &HashMap::new(), &lbs, false, true);
                true
            })
            .unwrap_or(false);
        if hit {
            ev.cancelled = true;
            if inst
                .resource::<PvpLobbyState>()
                .is_none_or(|st| st.rules.is_accepted(p))
            {
                inst.sound_to(p, "minecraft:ui.button.click", 1.0, 1.2);
            }
        }
    });

    // NPC clicks run at Low with ignore_cancelled = true, before High lobby protection.
    r.hooks.entity_interact.add(Priority::Low, true, |inst, ev| {
        let p = ev.player;
        if !ev.attack && ev.hand != 0 {
            return;
        }
        let now = inst.ticks();
        let Some((kind, accepted, duplicate)) = inst.resource_mut::<PvpLobbyState>().and_then(|st| {
            let k = st
                .npc_entities
                .get(&ev.entity_id)
                .copied()
                .or_else(|| st.visuals.entity_to_npc.get(&ev.entity_id).copied())?;
            let dup = st
                .npc_clicked
                .get(&p)
                .is_some_and(|&last| now.saturating_sub(last) < NPC_CLICK_TICKS);
            if !dup {
                st.npc_clicked.insert(p, now);
            }
            Some((k, st.rules.is_accepted(p), dup))
        }) else {
            return;
        };
        ev.cancelled = true;
        if duplicate || !inst.reaches(p, kind.default_pos().0) {
            return;
        }
        if !accepted {
            inst.send_message(p, &Component::text("먼저 /rules 로 서버 규칙에 동의해 주세요."));
            return;
        }
        if let Some(reason) = action_restriction(inst, p, false) {
            inst.send_message(p, &Component::text(reason));
            return;
        }
        match kind {
            PvpNpcKind::FieldFight => {
                inst.sound_to(p, "minecraft:entity.enderman.teleport", 1.0, 1.0);
                inst.transfer(p, "pvp_uhc");
            }
            PvpNpcKind::Pot => {
                inst.sound_to(p, "minecraft:entity.enderman.teleport", 1.0, 1.0);
                inst.transfer(p, "pvp_pot");
            }
            PvpNpcKind::Underwater => {
                inst.sound_to(p, "minecraft:entity.enderman.teleport", 1.0, 1.0);
                inst.transfer(p, "pvp_underwater");
            }
            PvpNpcKind::Ffa => {
                inst.sound_to(p, "minecraft:entity.enderman.teleport", 1.0, 1.2);
                inst.transfer(p, "pvp_ffa");
            }
            PvpNpcKind::Ranked => menus::open(inst, p, Page::Ranked),
            PvpNpcKind::Stats => {
                inst.sound_to(p, "minecraft:item.book.page_turn", 1.0, 1.2);
                menus::open(inst, p, Page::Stats(p));
            }
        }
    });

    // Lobby protection at High priority.
    r.hooks.block_damage.add(Priority::High, false, |inst, ev| {
        if inst.game_mode(ev.player) != Some(1) {
            ev.cancelled = true;
        }
    });
    r.hooks.block_break.add(Priority::High, false, |inst, ev| {
        if inst.game_mode(ev.player) != Some(1) {
            ev.cancelled = true;
        }
    });
    r.hooks.block_place.add(Priority::High, false, |inst, ev| {
        if inst.game_mode(ev.player) != Some(1) {
            ev.cancelled = true;
        }
    });
    r.hooks.item_drop.add(Priority::High, false, |inst, ev| {
        if inst.game_mode(ev.player) != Some(1) {
            ev.cancelled = true;
        }
    });
    r.hooks.entity_interact.add(Priority::High, false, |inst, ev| {
        if inst.game_mode(ev.player) != Some(1) {
            ev.cancelled = true;
        }
    });

    r.hooks.damage.add(Priority::High, false, |inst, ev| {
        if ev.damage_type == "minecraft:fall" {
            let now = inst.ticks();
            let immune = inst
                .resource_scope(|_, st: &mut PvpLobbyState| {
                    // One landing per launch.
                    st.fall_protection_until
                        .remove(&ev.victim)
                        .is_some_and(|until| now <= until)
                })
                .unwrap_or(false);
            if immune {
                ev.cancelled = true;
                return;
            }
        }
        if inst.game_mode(ev.victim) != Some(1) {
            ev.cancelled = true;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{attach, attach_with_rx, drain_packets, spawn_instance};
    use mc_proto::ids::PacketKind as K;
    use meteus_runtime::Runnable;

    fn lobby_instance() -> Instance {
        spawn_instance("pvp_lobby", crate::setup_lobby(), (HUB_SPAWN, HUB_YAW))
    }

    #[test]
    fn lobby_void_recovery_redirects_move_to_hub_spawn() {
        let mut inst = lobby_instance();
        let p = attach(&mut inst, "VoidFall");
        accept_rules(&mut inst, p);
        let mut falling = meteus_sim::hooks::PlayerMove {
            player: p,
            from: [10.5, 51.0, -90.0],
            to: [10.5, 49.0, -90.0],
            cancelled: false,
        };
        inst.fire(&mut falling);
        assert!(!falling.cancelled);
        assert_eq!(
            falling.to, HUB_SPAWN,
            "void move must be redirected to the hub spawn"
        );

        let mut above = meteus_sim::hooks::PlayerMove {
            player: p,
            from: [10.5, 80.0, -90.0],
            to: [10.5, 79.0, -90.0],
            cancelled: false,
        };
        inst.fire(&mut above);
        assert!(!above.cancelled);
        assert_eq!(above.to, [10.5, 79.0, -90.0]);
    }

    #[test]
    fn the_lobby_inventory_is_empty_and_the_hotbar_is_a_setting() {
        let mut inst = lobby_instance();
        let p = attach(&mut inst, "HotbarPlayer");
        accept_rules(&mut inst, p);
        assert!(inst.inventory(p).unwrap().items.iter().all(ItemStack::is_empty));
        assert!(inst.allow_flight(p), "lobby flight");
        let click = |inst: &mut Instance| {
            let mut ev = meteus_sim::hooks::Interact {
                player: p,
                action: meteus_sim::hooks::InteractAction::RightClickAir,
                pos: None,
                face: 1,
                hand: 0,
                cancelled: false,
            };
            inst.fire(&mut ev);
            ev.cancelled
        };
        assert!(!click(&mut inst));
        assert!(menus::current_page(&inst, p).is_none());

        inst.resource_mut::<PvpLobbyState>().unwrap().give_hotbar = true;
        apply_lobby_player_state(&mut inst, p, true, true);
        let inv = inst.inventory(p).unwrap();
        let names: Vec<_> = [0usize, 1, 4, 5, 8]
            .map(|slot| inst.item_table().info(inv.items[slot].item).name.as_str())
            .to_vec();
        assert_eq!(
            names,
            [
                "minecraft:compass",
                "minecraft:nether_star",
                "minecraft:golden_apple",
                "minecraft:splash_potion",
                "minecraft:book",
            ]
        );
        inst.inventory_mut(p).unwrap().selected = 0;
        assert!(click(&mut inst));
        assert!(matches!(menus::current_page(&inst, p), Some(Page::Play)));
    }

    /// `LobbyLaunchPadTest`: direction, pads felt from their edge, cooldown and the guards.
    #[test]
    fn launch_velocity_follows_the_facing_yaw() {
        let near = |a: [f64; 3], b: [f64; 3]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1.0e-6);
        let d = 2.6 / 2f64.sqrt();
        for (yaw, want) in [
            (0.0, [0.0, 1.02, 2.6]),
            (90.0, [-2.6, 1.02, 0.0]),
            (180.0, [0.0, 1.02, -2.6]),
            (-90.0, [2.6, 1.02, 0.0]),
            (45.0, [-d, 1.02, d]),
        ] {
            let got = compute_launch_velocity(yaw, 2.6, 1.02);
            assert!(near(got, want), "yaw {yaw}: {got:?}");
        }
        assert!(near(compute_launch_velocity(f32::NAN, -5.0, f64::NAN), [0.0; 3]));
        assert_eq!(sanitize_speed(-1.0, 2.6), 2.6);
        assert_eq!(sanitize_speed(f64::INFINITY, 2.6), 2.6);
        assert_eq!(sanitize_speed(0.0, 2.6), 0.0);
    }

    #[test]
    fn pads_of_the_lobby_map_launch_once_per_cooldown() {
        let mut inst = lobby_instance();
        let p = attach(&mut inst, "PadPlayer");
        // The 3 x 3 pad in front of the spawn (9..=11, 100, -86..=-84).
        for (pos, on) in [
            ([10.5, 101.0, -85.0], true),
            ([10.5, 101.0625, -85.0], true),
            ([12.25, 101.0, -85.0], true),
            ([12.35, 101.0, -85.0], false),
            ([11.5, 101.5, -85.0], false),
        ] {
            assert_eq!(is_stepping_on_slime_pad(&inst, pos), on, "{pos:?}");
        }
        let pad = [10.5, 101.0, -84.5];
        let launch = |inst: &mut Instance| {
            inst.resource_scope(|inst, st: &mut PvpLobbyState| st.try_launch(inst, p, pad, -90.0))
                .unwrap()
        };
        inst.resource_mut::<PvpLobbyState>().unwrap().rules.enabled = true;
        assert!(!launch(&mut inst), "rules first");
        accept_rules(&mut inst, p);
        inst.set_allow_flight(p, true);
        inst.set_flying(p, true);
        assert!(!launch(&mut inst), "flying");
        inst.set_flying(p, false);
        inst.set_game_mode_of(p, 3);
        assert!(!launch(&mut inst), "spectator");
        inst.set_game_mode_of(p, 2);
        inst.set_flying(p, false);
        assert!(launch(&mut inst));
        assert!(!launch(&mut inst), "cooldown");
        for _ in 0..10 {
            inst.tick();
        }
        assert!(launch(&mut inst));
        // One landing is free per launch.
        let protected = |inst: &mut Instance| {
            inst.resource::<PvpLobbyState>()
                .unwrap()
                .fall_protection_until
                .contains_key(&p)
        };
        assert!(protected(&mut inst));
        let mut fall = meteus_sim::hooks::EntityDamage {
            victim: p,
            attacker: None,
            damage_type: "minecraft:fall".into(),
            damage: 4.0,
            final_damage: 4.0,
            cancelled: false,
        };
        inst.fire(&mut fall);
        assert!(fall.cancelled && !protected(&mut inst));
        inst.resource_mut::<PvpLobbyState>().unwrap().enabled = false;
        for _ in 0..10 {
            inst.tick();
        }
        assert!(!launch(&mut inst), "switched off");
    }

    /// Everything placed in the lobby stands on the ground of its map, in the open.
    #[test]
    fn spawn_npcs_and_boards_fit_the_lobby_map() {
        let inst = lobby_instance();
        let solid = |x: f64, y: f64, z: f64| {
            let state = inst.block(BlockPos::new(
                x.floor() as i32,
                y.floor() as i32,
                z.floor() as i32,
            ));
            inst.block_table().info(state).blocks_motion
        };
        let mut spots = vec![("spawn", HUB_SPAWN)];
        spots.extend(PvpNpcKind::ALL.map(|k| (k.id(), k.default_pos().0)));
        for (name, [x, y, z]) in spots {
            assert!(solid(x, y - 0.1, z), "{name} stands on nothing");
            assert!(
                !solid(x, y + 0.9, z) && !solid(x, y + 1.7, z),
                "{name} is walled in"
            );
        }
        for id in ["kills", "streak", "category_rating", "overall_rating"] {
            let [x, y, z] = leaderboard_pos(id).unwrap();
            for up in [2.0, 3.0, 4.0, 5.0] {
                assert!(!solid(x, y + up, z), "{id} is inside a wall at +{up}");
            }
        }
    }

    #[test]
    fn lobby_rules_blocked_move_cancels_without_extra_teleport_packet() {
        let mut inst = lobby_instance();
        let (p, mut rx) = attach_with_rx(&mut inst, "RuleBlocked");
        let _ = drain_packets(&mut rx);
        inst.resource_mut::<PvpLobbyState>().unwrap().rules.enabled = true;
        let mut blocked = meteus_sim::hooks::PlayerMove {
            player: p,
            from: HUB_SPAWN,
            to: [HUB_SPAWN[0] + 1.0, HUB_SPAWN[1], HUB_SPAWN[2]],
            cancelled: false,
        };
        inst.fire(&mut blocked);
        assert!(blocked.cancelled);
        let pkts = drain_packets(&mut rx);
        assert!(
            !pkts.iter().any(|(k, _)| *k == K::PlayClientboundPlayerPosition),
            "cancelled move must let the move handler teleport back once, not twice"
        );
    }

    #[test]
    fn accepting_rules_records_agreement_in_profile_without_database() {
        let mut inst = lobby_instance();
        let p = attach(&mut inst, "RuleAgree");
        inst.resource_mut::<PvpLobbyState>().unwrap().rules.enabled = true;
        assert!(
            context(&inst)
                .hub
                .lock()
                .profile(p)
                .is_some_and(|prof| prof.rules_agreed_at_ms.is_none()),
            "profile starts without a persisted rules agreement"
        );
        accept_rules(&mut inst, p);
        let agreed = context(&inst)
            .hub
            .lock()
            .profile(p)
            .is_some_and(|prof| prof.rules_agreed_at_ms.is_some());
        assert!(agreed, "accepting rules must update the hub profile");
        assert!(inst.resource::<PvpLobbyState>().unwrap().rules.is_accepted(p));
    }

    #[test]
    fn rules_gate_holds_newcomers_and_remembers_the_agreement() {
        let mut inst = lobby_instance();
        let p = attach(&mut inst, "GateNew");
        assert!(
            needs_rules(&inst, p),
            "the gate is on by default (content/pvp/pvp.json)"
        );
        assert!(matches!(menus::current_page(&inst, p), Some(Page::Rules)));
        inst.execute_command(p, "menu");
        assert!(
            matches!(menus::current_page(&inst, p), Some(Page::Rules)),
            "commands other than the rules do nothing before agreeing"
        );
        inst.execute_command(p, "동의");
        assert!(!needs_rules(&inst, p));
        inst.execute_command(p, "menu");
        assert!(matches!(menus::current_page(&inst, p), Some(Page::Main)));

        // A profile that already carries the agreement (loaded at login) is not asked again.
        let back = Uuid::new_v4();
        let mut profile = platform_db::profiles::PlayerProfile::new(back, "GateBack");
        profile.rules_agreed_at_ms = Some(1);
        context(&inst).hub.lock().cache_profile(profile);
        crate::test_support::attach_as(&mut inst, "GateBack", back);
        assert!(!needs_rules(&inst, back));
        assert!(menus::current_page(&inst, back).is_none());
    }

    #[test]
    fn rules_reset_and_hubnpc_are_staff_commands() {
        let mut inst = lobby_instance();
        let p = attach(&mut inst, "PlainUser");
        let victim = attach(&mut inst, "ResetMe");
        accept_rules(&mut inst, p);
        accept_rules(&mut inst, victim);
        let before = inst.position(p);
        inst.execute_command(p, "rules reset ResetMe");
        inst.execute_command(p, "hubnpc uhc");
        assert!(!needs_rules(&inst, victim));
        assert_eq!(inst.position(p), before);

        let grant = platform_db::ranks::RankGrant {
            rank: platform_db::ranks::Rank::Moderator,
            source: "staff".into(),
            granted_by: None,
            expires_at_ms: None,
        };
        context(&inst).hub.lock().grant_rank(p, grant, 0);
        inst.set_perms(p, meteus_sim::perms::STAFF);
        inst.execute_command(p, "rules reset Nobody");
        assert!(
            !needs_rules(&inst, p),
            "an unknown name must not reset the caller"
        );
        inst.execute_command(p, "rules reset ResetMe");
        assert!(needs_rules(&inst, victim));
        assert!(
            context(&inst)
                .hub
                .lock()
                .profile(victim)
                .unwrap()
                .rules_agreed_at_ms
                .is_none(),
            "the reset reaches the profile, so the next visit asks again"
        );
        inst.execute_command(p, "hubnpc uhc");
        assert_eq!(inst.position(p), Some(PvpNpcKind::FieldFight.default_pos().0));
    }
}
