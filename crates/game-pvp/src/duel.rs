//! Duels, Practice Hub (`pvp_ffa`), `MatchSpawns`, isolated `Cell` allocator & rollback
//! (including Decision 8 `MACE` shulker box place/open & round-end restore), active
//! `CREEPER` TNT/spawn-egg priming, `COMBO`/`BOXING`/`SUMO`/`UNDERWATER` mechanics,
//! `PartyBattle` (`RANDOM`/`VERSUS`/`LEAGUE`), and Spectator support.

use crate::kits::{ArenaShape, KitDef, KitRegistry};
use mc_text::{Component, Named};
mod battle;
pub use battle::{PartyBattleSession, league_schedule, league_teams};
use mc_types::BlockPos;
use meteus_hub::cosmetics;
use meteus_sim::hooks::{self as hk, Priority, Registry};
use meteus_sim::instance::{Instance, RegionSnapshot};
use meteus_sim::profile::SimProfile;
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

pub const PAIR_SLOTS: usize = 16;
pub const FFA_CLUSTER_RADIUS: f64 = 2.4;
pub const PRACTICE_CHALLENGE_TTL_TICKS: u64 = 15 * 20; // 15 seconds
pub const BOXING_HIT_LIMIT: i32 = 100;
pub const MAX_PARTY_BATTLE_TEAMS: usize = 8;

/// Position + yaw helper matching `MatchSpawns.java`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpawnLoc {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,
}

impl SpawnLoc {
    pub fn pos(self) -> [f64; 3] {
        [self.x, self.y, self.z]
    }
}

pub struct MatchSpawns;

impl MatchSpawns {
    pub fn yaw_toward(x: f64, z: f64, tx: f64, tz: f64) -> f32 {
        let dx = tx - x;
        let dz = tz - z;
        if dx == 0.0 && dz == 0.0 {
            return 0.0;
        }
        (-dx).atan2(dz).to_degrees() as f32
    }

    /// True when `from` looks toward `to` within a 60° cone (`cos > 0.5`).
    pub fn looks_toward(from: SpawnLoc, to: SpawnLoc) -> bool {
        let dx = to.x - from.x;
        let dz = to.z - from.z;
        let len = dx.hypot(dz);
        if len < 1.0e-6 {
            return true;
        }
        let rad = (from.yaw as f64).to_radians();
        let look_x = -rad.sin();
        let look_z = rad.cos();
        (look_x * dx + look_z * dz) / len > 0.5
    }

    pub fn facing_pair(center_x: f64, y: f64, center_z: f64, slot: usize, radius: f64) -> [SpawnLoc; 2] {
        let ring = slot / PAIR_SLOTS;
        let r = (radius - ring as f64 * 3.0).max(6.0);
        let theta =
            ((slot % PAIR_SLOTS) as f64 + ring as f64 * 0.5) * (std::f64::consts::PI / PAIR_SLOTS as f64);
        let dx = theta.cos() * r;
        let dz = theta.sin() * r;
        let x1 = center_x + dx;
        let z1 = center_z + dz;
        let x2 = center_x - dx;
        let z2 = center_z - dz;
        [
            SpawnLoc {
                x: x1,
                y,
                z: z1,
                yaw: Self::yaw_toward(x1, z1, x2, z2),
            },
            SpawnLoc {
                x: x2,
                y,
                z: z2,
                yaw: Self::yaw_toward(x2, z2, x1, z1),
            },
        ]
    }

    pub fn ffa_cluster(center: SpawnLoc, index: usize) -> SpawnLoc {
        let mut x = center.x;
        let mut z = center.z;
        if index > 0 {
            let angle = index as f64 * 2.399963229728653;
            let ring = (1.15 + (index % 4) as f64 * 0.4).min(FFA_CLUSTER_RADIUS);
            x += angle.cos() * ring;
            z += angle.sin() * ring;
        }
        SpawnLoc {
            x,
            y: center.y,
            z,
            yaw: Self::yaw_toward(x, z, center.x, center.z),
        }
    }
}

/// Isolated duel / party battle cell in `meteus_ffa` grid.
#[derive(Clone, Debug)]
pub struct Cell {
    pub index: usize,
    pub center_x: i32,
    pub center_z: i32,
    pub radius: i32,
    pub floor_y: i32,
    pub floor_thickness: i32,
    pub ceiling_y: i32,
    pub barrier_enabled: bool,
    pub shape: ArenaShape,
    pub underwater: bool,
    pub occupied: bool,
    pub owner_kit: Option<String>,
    pub spawn1: SpawnLoc,
    pub spawn2: SpawnLoc,
    /// The cell as it was built; every rollback returns to exactly this.
    built: Option<RegionSnapshot>,
}

impl Cell {
    pub fn new(index: usize, center_x: i32, center_z: i32, kit: &KitDef) -> Self {
        let radius = kit.isolation_radius.max(6);
        let floor_y = kit.floor_y;
        let ceiling_y = 256;
        let (spawn1, spawn2) =
            Self::compute_spawns(center_x, center_z, radius, floor_y, ceiling_y, kit.underwater);
        Self {
            index,
            center_x,
            center_z,
            radius,
            floor_y,
            floor_thickness: kit.floor_thickness,
            ceiling_y,
            barrier_enabled: kit.barrier_enabled,
            shape: kit.arena_shape,
            underwater: kit.underwater,
            occupied: false,
            owner_kit: Some(kit.id.clone()),
            spawn1,
            spawn2,
            built: None,
        }
    }

    pub fn compute_spawns(
        center_x: i32,
        center_z: i32,
        radius: i32,
        floor_y: i32,
        ceiling_y: i32,
        underwater: bool,
    ) -> (SpawnLoc, SpawnLoc) {
        if underwater {
            let max_h = (ceiling_y - floor_y - 2).max(8);
            let h = (radius * 2).min(max_h);
            let spawn_y = floor_y as f64 + 1.0 + (h as f64 / 2.0) - 1.0;
            let off = (radius - 2).clamp(2, 12);
            (
                SpawnLoc {
                    x: center_x as f64,
                    y: spawn_y,
                    z: (center_z - off) as f64,
                    yaw: 0.0,
                },
                SpawnLoc {
                    x: center_x as f64,
                    y: spawn_y,
                    z: (center_z + off) as f64,
                    yaw: 180.0,
                },
            )
        } else {
            let off = (radius - 2).clamp(2, 10);
            (
                SpawnLoc {
                    x: center_x as f64 + 0.5,
                    y: (floor_y + 1) as f64,
                    z: (center_z - off) as f64 + 0.5,
                    yaw: 0.0,
                },
                SpawnLoc {
                    x: center_x as f64 + 0.5,
                    y: (floor_y + 1) as f64,
                    z: (center_z + off) as f64 + 0.5,
                    yaw: 180.0,
                },
            )
        }
    }

    pub fn contains_block(&self, pos: BlockPos) -> bool {
        if pos.y < self.floor_y - self.floor_thickness + 1 || pos.y >= self.ceiling_y {
            return false;
        }
        let dx = pos.x - self.center_x;
        let dz = pos.z - self.center_z;
        match self.shape {
            ArenaShape::Square => dx.abs() <= self.radius && dz.abs() <= self.radius,
            ArenaShape::Circle => dx * dx + dz * dz <= self.radius * self.radius,
        }
    }

    pub fn party_team_spawn(&self, team_idx: usize, slot: usize, count: usize) -> SpawnLoc {
        let off = ((self.radius - 2).clamp(2, 10)) as f64;
        let base_z = if team_idx == 0 {
            self.center_z as f64 - off + 0.5
        } else {
            self.center_z as f64 + off + 0.5
        };
        let other_z = if team_idx == 0 {
            self.center_z as f64 + off + 0.5
        } else {
            self.center_z as f64 - off + 0.5
        };
        let spread = if count <= 1 {
            0.0
        } else {
            (slot as f64 - (count - 1) as f64 / 2.0) * 2.0
        };
        let max_spread = if self.shape == ArenaShape::Circle {
            ((self.radius as f64 - 1.5).powi(2) - off * off).max(0.0).sqrt()
        } else {
            off
        };
        let spread = spread.clamp(-max_spread, max_spread);
        let x = self.center_x as f64 + 0.5 + spread;
        let yaw = MatchSpawns::yaw_toward(x, base_z, self.center_x as f64 + 0.5, other_z);
        SpawnLoc {
            x,
            y: self.spawn1.y,
            z: base_z,
            yaw,
        }
    }

    /// Builds the cell onto `inst` and remembers it for [`Cell::rollback`].
    pub fn ensure_floor(&mut self, inst: &mut Instance) {
        let floor_name = if self.underwater {
            "minecraft:prismarine_bricks"
        } else {
            "minecraft:quartz_block"
        };
        let Some(floor_blk) = inst.block_table().state(floor_name, &[]) else {
            return;
        };
        let barrier = inst.block_table().state("minecraft:barrier", &[]).unwrap();
        let water = inst.block_table().state("minecraft:water", &[]).unwrap();
        let r = self.radius;
        inst.build_region(|place| {
            for dx in -r..=r {
                for dz in -r..=r {
                    if self.shape == ArenaShape::Circle && dx * dx + dz * dz > r * r {
                        continue;
                    }
                    let at = |y| BlockPos::new(self.center_x + dx, y, self.center_z + dz);
                    for dy in 0..self.floor_thickness {
                        place(at(self.floor_y - dy), floor_blk);
                    }
                    if self.underwater {
                        for y in self.floor_y + 1..=self.floor_y + 2 * r {
                            place(
                                at(y),
                                if dx.abs() == r || dz.abs() == r || y == self.floor_y + 2 * r {
                                    barrier
                                } else {
                                    water
                                },
                            );
                        }
                    }
                }
            }
        });
        // Fluids spill a few blocks past the floor edge.
        let r = r + 16;
        self.built = Some(inst.snapshot_region(
            [self.center_x - r, self.center_z - r],
            [self.center_x + r, self.center_z + r],
        ));
    }

    /// Brings a player who fell off the platform back to their spawn for the result phase.
    fn rescue(&self, inst: &mut Instance, p: Uuid, side: usize) {
        if inst
            .position(p)
            .is_some_and(|pos| pos[1] < self.floor_y as f64 - 5.0)
        {
            let loc = [self.spawn1, self.spawn2][side];
            inst.teleport(p, loc.pos(), Some((loc.yaw, 0.0)));
        }
    }

    fn out_of_bounds(&self, [x, y, z]: [f64; 3], sumo: bool) -> bool {
        let dx = x - self.center_x as f64 - 0.5;
        let dz = z - self.center_z as f64 - 0.5;
        let margin = if sumo { 0.0 } else { 6.0 };
        let radius = self.radius as f64 + margin;
        let outside = if self.shape == ArenaShape::Circle {
            dx.hypot(dz) > radius
        } else {
            dx.abs().max(dz.abs()) > radius
        };
        outside
            || y < self.floor_y as f64 - if sumo { 0.5 } else { 12.0 }
            || (self.underwater && y >= (self.floor_y + 2 * self.radius + 1) as f64)
    }

    /// Puts the terrain back as built, then removes every entity the round left behind.
    pub fn rollback(&mut self, inst: &mut Instance) {
        if let Some(built) = &self.built {
            inst.restore_region(built);
        }
        let min = [
            (self.center_x - self.radius - 8) as f64,
            (self.floor_y - 16) as f64,
            (self.center_z - self.radius - 8) as f64,
        ];
        let max = [
            (self.center_x + self.radius + 9) as f64,
            (self.ceiling_y + 16) as f64,
            (self.center_z + self.radius + 9) as f64,
        ];
        inst.clear_entities_in_aabb(min, max);
    }
}

/// Configurable duel toggles & BO goal (`DuelSettings.java`).
#[derive(Clone, Debug, PartialEq)]
pub struct DuelSettings {
    pub kit_id: String,
    pub target_wins: i32,
    pub show_hp: bool,
    pub hunger_locked: bool,
    pub natural_regen: bool,
    pub exp_absorption: bool,
    pub attribute_swap: bool,
    pub shield_stun: bool,
}

impl DuelSettings {
    pub fn from_kit(kit: &KitDef, target_wins: i32) -> Self {
        Self {
            kit_id: kit.id.clone(),
            target_wins: target_wins.clamp(1, 10),
            show_hp: kit.show_hp,
            hunger_locked: kit.hunger_locked,
            natural_regen: kit.natural_regen,
            exp_absorption: kit.exp_absorption,
            attribute_swap: kit.attribute_swap,
            shield_stun: kit.shield_stun,
        }
    }

    /// Swaps only the kit id while preserving user toggles (`DuelSettings.withKit`).
    pub fn with_kit(&self, kit: &KitDef) -> Self {
        Self {
            kit_id: kit.id.clone(),
            ..self.clone()
        }
    }

    pub fn with_target_wins(&self, wins: i32) -> Self {
        Self {
            target_wins: wins.clamp(1, 10),
            ..self.clone()
        }
    }
}

#[derive(Clone, Debug)]
pub struct Challenge {
    pub challenger: Uuid,
    pub target: Uuid,
    pub settings: DuelSettings,
    pub expires_at_tick: u64,
    pub practice_hit: bool,
}

#[derive(Default)]
pub struct ChallengeTracker {
    pending: HashMap<Uuid, Challenge>,
}

impl ChallengeTracker {
    pub fn record(
        &mut self,
        challenger: Uuid,
        target: Uuid,
        settings: DuelSettings,
        now_tick: u64,
        ttl_ticks: u64,
        practice_hit: bool,
    ) {
        self.pending.insert(
            challenger,
            Challenge {
                challenger,
                target,
                settings,
                expires_at_tick: now_tick + ttl_ticks,
                practice_hit,
            },
        );
    }

    pub fn get_incoming(&mut self, target: Uuid, challenger: Uuid, now_tick: u64) -> Option<Challenge> {
        self.prune(now_tick);
        let c = self.pending.get(&challenger)?;
        if c.target == target { Some(c.clone()) } else { None }
    }

    pub fn take_incoming(&mut self, target: Uuid, challenger: Uuid, now_tick: u64) -> Option<Challenge> {
        let found = self.get_incoming(target, challenger, now_tick)?;
        self.pending.remove(&challenger);
        Some(found)
    }

    pub fn latest_incoming(&mut self, target: Uuid, now_tick: u64) -> Option<Challenge> {
        self.prune(now_tick);
        self.pending
            .values()
            .filter(|c| c.target == target)
            .max_by_key(|c| c.expires_at_tick)
            .cloned()
    }

    pub fn clear_player(&mut self, u: Uuid) {
        self.pending.retain(|&from, c| from != u && c.target != u);
    }

    pub fn prune(&mut self, now_tick: u64) {
        self.pending.retain(|_, c| c.expires_at_tick >= now_tick);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FightState {
    Countdown,
    Fighting,
    Result,
    Ended,
}

#[derive(Clone, Debug)]
pub struct FightSession {
    pub id: u64,
    pub p1: Uuid,
    pub p2: Uuid,
    pub settings: DuelSettings,
    pub cell_index: Option<usize>,
    pub spawn_slot: Option<usize>,
    pub practice: bool,
    pub ranked: bool,
    pub state: FightState,
    pub countdown_ticks: u64,
    pub started_tick: u64,
    pub current_round: i32,
    pub p1_wins: i32,
    pub p2_wins: i32,
    pub p1_round_hits: i32,
    pub p2_round_hits: i32,
    pub p1_total_hits: i32,
    pub p2_total_hits: i32,
    pub total_damage: f64,
}

impl FightSession {
    pub fn has(&self, p: Uuid) -> bool {
        self.p1 == p || self.p2 == p
    }

    pub fn opponent(&self, p: Uuid) -> Option<Uuid> {
        if p == self.p1 {
            Some(self.p2)
        } else if p == self.p2 {
            Some(self.p1)
        } else {
            None
        }
    }

    /// Records a round win and returns `Some(match_winner)` once `target_wins` is reached.
    pub fn record_round_win(&mut self, winner: Uuid) -> Option<Uuid> {
        if winner == self.p1 {
            self.p1_wins += 1;
            if self.p1_wins >= self.settings.target_wins {
                self.state = FightState::Ended;
                return Some(self.p1);
            }
        } else if winner == self.p2 {
            self.p2_wins += 1;
            if self.p2_wins >= self.settings.target_wins {
                self.state = FightState::Ended;
                return Some(self.p2);
            }
        }
        self.current_round += 1;
        self.p1_round_hits = 0;
        self.p2_round_hits = 0;
        None
    }
}

/// Active `CREEPER` kit auto-priming settings (`CreeperKitListener.java`).
#[derive(Clone, Debug)]
pub struct CreeperSettings {
    pub tnt_auto_prime: bool,
    pub tnt_fuse_ticks: i32,
    pub tnt_rise: f64,
    pub tnt_jump: bool,
    pub creeper_fuse_ticks: i32,
}

impl Default for CreeperSettings {
    fn default() -> Self {
        Self {
            tnt_auto_prime: true,
            tnt_fuse_ticks: 20,
            tnt_rise: 0.5,
            tnt_jump: true,
            creeper_fuse_ticks: 20,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BattleMode {
    Random,
    Versus,
    League,
}

impl BattleMode {
    pub fn label(self) -> &'static str {
        match self {
            BattleMode::Random => "내전",
            BattleMode::Versus => "파티 대항전",
            BattleMode::League => "리그전",
        }
    }
}

const COUNTDOWN: u64 = 60;
pub const RESULT_TICKS: u64 = 60;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ReturnTo {
    Stay,
    Practice,
    Lobby,
}

struct Release {
    at: u64,
    cell: Option<usize>,
    slot: Option<usize>,
}

pub fn show_countdown(inst: &mut Instance, p: Uuid, ticks: u64) {
    if !ticks.is_multiple_of(20) {
        return;
    }
    let starting = ticks == 0;
    let (title, subtitle) = if starting {
        (
            Component::text("시작!").color(Named::Green).bold(true),
            Component::text(""),
        )
    } else {
        (
            Component::text((ticks / 20).to_string())
                .color(Named::Yellow)
                .bold(true),
            Component::text("곧 시작합니다").color(Named::Gray),
        )
    };
    if let Some(mut hud) = inst.hud(p) {
        hud.title(&title, &subtitle, (0, 14, 4));
    }
    inst.sound_to(
        p,
        "minecraft:block.note_block.hat",
        1.0,
        if ticks >= 60 { 1.2 } else { 1.6 },
    );
}

/// The title at the end of a round or of the whole match (`last`), with its sound.
fn result_title(
    inst: &mut Instance,
    p: Uuid,
    won: Option<bool>,
    title: &str,
    subtitle: Component,
    last: bool,
) {
    let color = match won {
        Some(true) => Named::Green,
        Some(false) => Named::Red,
        None => Named::Gray,
    };
    if let Some(mut hud) = inst.hud(p) {
        hud.title(
            &Component::text(title).color(color).bold(true),
            &subtitle,
            if last { (4, 50, 6) } else { (0, 24, 8) },
        );
    }
    inst.sound_to(
        p,
        if won == Some(true) {
            "minecraft:entity.player.levelup"
        } else {
            "minecraft:entity.villager.no"
        },
        0.8,
        1.0,
    );
}

fn protect_result(inst: &mut Instance, u: Uuid) {
    inst.clear_hazards(u);
    inst.set_velocity(u, [0.0; 3]);
    inst.clear_player_effects(u);
}

/// The hits of both sides in a boxing match; `label` is `나` or `우리팀`.
fn boxing_bar(label: &str, own: i32, other: i32) -> Component {
    let lead = match own - other {
        0 => "<gray>0</gray>".to_owned(),
        n if n > 0 => format!("<green>+{n}</green>"),
        n => format!("<red>{n}</red>"),
    };
    mc_text::minimessage::parse(&format!(
        "<yellow><bold>{label}:</bold> <green>{own}</green></yellow> <gray>|</gray> <gold><bold>상대:</bold> <red>{other}</red></gold> <gray>({lead})</gray> <dark_gray>[<aqua>목표: {BOXING_HIT_LIMIT}</aqua>]</dark_gray>"
    ))
}

fn boxing_score(inst: &mut Instance, label: &str, a: Uuid, b: Uuid, mine: i32, theirs: i32) {
    for (p, own, other) in [(a, mine, theirs), (b, theirs, mine)] {
        if let Some(mut hud) = inst.hud(p) {
            hud.action_bar(&boxing_bar(label, own, other));
        }
    }
}

/// Instance resource powering `pvp_ffa` (Practice Hub + Isolated Cells + Duels + Party Battles).
pub struct PvpArenaState {
    pub registry: KitRegistry,
    pub hub_center: SpawnLoc,
    pub selected_kits: HashMap<Uuid, String>,
    pub custom_layouts: HashMap<Uuid, HashMap<String, std::collections::BTreeMap<usize, usize>>>,
    pub default_goals: HashMap<Uuid, i32>,
    pub challenges: ChallengeTracker,
    pub fights: HashMap<u64, FightSession>,
    pub by_player: HashMap<Uuid, u64>,
    pub cells: Vec<Cell>,
    pub spectators: HashSet<Uuid>,
    pub creeper: CreeperSettings,
    pub used_spawn_slots: HashSet<usize>,
    pub party_battles: HashMap<u64, PartyBattleSession>,
    pub by_party_player: HashMap<Uuid, u64>,
    returns: HashMap<Uuid, (u64, ReturnTo)>,
    release: Vec<Release>,
    refresh_effects: HashSet<Uuid>,
    last_golden_head: HashMap<Uuid, u64>,
    next_id: u64,
}

impl PvpArenaState {
    pub fn new(hub_center: SpawnLoc) -> Self {
        Self {
            registry: KitRegistry::new(),
            hub_center,
            selected_kits: HashMap::new(),
            custom_layouts: HashMap::new(),
            default_goals: HashMap::new(),
            challenges: ChallengeTracker::default(),
            fights: HashMap::new(),
            by_player: HashMap::new(),
            cells: Vec::new(),
            spectators: HashSet::new(),
            creeper: CreeperSettings::default(),
            used_spawn_slots: HashSet::new(),
            party_battles: HashMap::new(),
            by_party_player: HashMap::new(),
            returns: HashMap::new(),
            release: Vec::new(),
            refresh_effects: HashSet::new(),
            last_golden_head: HashMap::new(),
            next_id: 1,
        }
    }

    pub fn select_kit(&mut self, inst: &mut Instance, player: Uuid, kit_id: &str) -> bool {
        if !self.available(player) || self.returns.contains_key(&player) {
            return false;
        }
        let Some(kit) = self.registry.find(kit_id) else {
            return false;
        };
        let layout = self.custom_layouts.get(&player).and_then(|m| m.get(&kit.id));
        kit.apply(inst, player, layout);
        self.selected_kits.insert(player, kit.id.clone());
        crate::network::context(inst).game.lock().select(player, &kit.id);
        self.challenges.clear_player(player);
        self.kit_bar(inst, player);
        true
    }

    pub fn available(&self, p: Uuid) -> bool {
        !self.spectators.contains(&p)
            && !self.by_player.contains_key(&p)
            && !self.by_party_player.contains_key(&p)
    }

    pub fn in_result(&self, p: Uuid) -> bool {
        self.returns.contains_key(&p)
    }

    fn kit_bar(&self, inst: &mut Instance, p: Uuid) {
        if let Some(mut hud) = inst.hud(p) {
            hud.action_bar(
                &Component::text(format!("선택된 킷: {}", self.active_kit(p).display_name))
                    .color(crate::hud::kit_color(&self.active_kit(p).id)),
            );
        }
    }

    fn equip(&self, inst: &mut Instance, p: Uuid, k: &KitDef) {
        inst.set_game_mode_of(p, 0);
        let layout = self.custom_layouts.get(&p).and_then(|m| m.get(&k.id));
        k.apply(inst, p, layout);
    }

    fn return_player(&self, inst: &mut Instance, p: Uuid, dest: ReturnTo) {
        self.equip(inst, p, self.active_kit(p));
        if dest != ReturnTo::Stay {
            inst.teleport(p, self.hub_center.pos(), Some((self.hub_center.yaw, 0.0)));
        }
        if dest == ReturnTo::Lobby {
            inst.transfer(p, "pvp_lobby");
        } else {
            self.kit_bar(inst, p);
        }
    }

    pub fn active_kit(&self, player: Uuid) -> &KitDef {
        let id = self
            .selected_kits
            .get(&player)
            .map(String::as_str)
            .unwrap_or("SWORD");
        self.registry
            .get(id)
            .or_else(|| self.registry.get("SWORD"))
            .expect("SWORD kit registered")
    }

    fn alloc_cell(&mut self, inst: &mut Instance, kit: &KitDef) -> usize {
        // A cell is immutable terrain between leases. Never reuse a flooded cell for a dry kit.
        if let Some(cell) = self
            .cells
            .iter_mut()
            .find(|c| !c.occupied && c.owner_kit.as_ref() == Some(&kit.id))
        {
            cell.occupied = true;
            return cell.index;
        }
        let i = self.cells.len();
        let col = (i % 8) as i32;
        let row = (i / 8) as i32;
        let cx = 2000 + col * 300;
        let cz = 2000 + row * 300;
        let mut cell = Cell::new(i, cx, cz, kit);
        cell.occupied = true;
        cell.ensure_floor(inst);
        self.cells.push(cell);
        i
    }

    fn alloc_spawn_slot(&mut self) -> usize {
        let mut slot = 0;
        while !self.used_spawn_slots.insert(slot) {
            slot += 1;
        }
        slot
    }

    /// Updates pairwise visibility isolation across `inst`: players in an active duel
    /// see only their duel opponent (and spectators); hub players see other hub players.
    pub fn sync_visibility(&self, inst: &mut Instance) {
        let players = inst.players();
        for &viewer in &players {
            let v_fight = self.by_player.get(&viewer).copied();
            let v_party = self.by_party_player.get(&viewer).copied();
            let v_spec = self.spectators.contains(&viewer);
            for &target in &players {
                if viewer == target {
                    continue;
                }
                let t_spec = self.spectators.contains(&target)
                    || self
                        .battle(target)
                        .is_some_and(|b| b.in_pair(target) && !b.alive.contains(&target));
                let visible = if v_spec {
                    !t_spec
                } else if t_spec {
                    false
                } else if let Some(fid) = v_fight {
                    self.by_player.get(&target).copied() == Some(fid)
                } else if let Some(pid) = v_party {
                    self.by_party_player.get(&target).copied() == Some(pid)
                } else {
                    !self.by_player.contains_key(&target) && !self.by_party_player.contains_key(&target)
                };
                inst.set_visible(viewer, target, visible);
            }
        }
    }

    /// Starts a duel or Practice Hit fight between `p1` and `p2`.
    pub fn start_fight(
        &mut self,
        inst: &mut Instance,
        p1: Uuid,
        p2: Uuid,
        settings: DuelSettings,
        practice: bool,
    ) -> Option<u64> {
        if p1 == p2 || [p1, p2].iter().any(|&p| !self.available(p) || !inst.is_alive(p)) {
            return None;
        }
        let kit = self.registry.get(&settings.kit_id).cloned()?;
        let id = self.next_id;
        self.next_id += 1;

        let (cell_index, spawn_slot, loc1, loc2) = if kit.requires_isolation || kit.is_sumo() || !practice {
            let ci = self.alloc_cell(inst, &kit);
            let s1 = self.cells[ci].spawn1;
            let s2 = self.cells[ci].spawn2;
            (Some(ci), None, s1, s2)
        } else {
            let slot = self.alloc_spawn_slot();
            let pair = MatchSpawns::facing_pair(
                self.hub_center.x,
                self.hub_center.y,
                self.hub_center.z,
                slot,
                14.0,
            );
            (None, Some(slot), pair[0], pair[1])
        };

        let countdown_ticks = COUNTDOWN;
        let session = FightSession {
            id,
            p1,
            p2,
            settings: settings.clone(),
            cell_index,
            spawn_slot,
            practice,
            ranked: false,
            state: FightState::Countdown,
            countdown_ticks,
            started_tick: inst.ticks(),
            current_round: 1,
            p1_wins: 0,
            p2_wins: 0,
            p1_round_hits: 0,
            p2_round_hits: 0,
            p1_total_hits: 0,
            p2_total_hits: 0,
            total_damage: 0.0,
        };
        self.fights.insert(id, session);
        self.by_player.insert(p1, id);
        self.by_player.insert(p2, id);

        for (p, spot) in [(p1, loc1), (p2, loc2)] {
            self.returns.remove(&p);
            self.challenges.clear_player(p);
            self.selected_kits.insert(p, kit.id.clone());
            self.prepare_duelist(inst, p, spot, &settings);
        }
        if settings.show_hp {
            let hp1 = inst.health(p1).unwrap_or(20.0).ceil() as i32;
            let hp2 = inst.health(p2).unwrap_or(20.0).ceil() as i32;
            crate::update_hp_below_name(inst, p1, p2, hp2, true);
            crate::update_hp_below_name(inst, p2, p1, hp1, true);
        }
        self.sync_visibility(inst);
        Some(id)
    }

    fn prepare_duelist(&mut self, inst: &mut Instance, p: Uuid, loc: SpawnLoc, settings: &DuelSettings) {
        self.last_golden_head.remove(&p);
        inst.teleport(p, loc.pos(), Some((loc.yaw, 0.0)));
        let kit = self.active_kit(p).clone();
        self.equip(inst, p, &kit);
        kit.apply_rules(inst, p, settings);
        show_countdown(inst, p, COUNTDOWN);
    }

    fn restart(&mut self, inst: &mut Instance, id: u64) {
        let Some(f) = self.fights.get_mut(&id) else { return };
        f.state = FightState::Countdown;
        f.countdown_ticks = COUNTDOWN;
        let (p1, p2, settings) = (f.p1, f.p2, f.settings.clone());
        let spots = if let Some(i) = f.cell_index {
            [self.cells[i].spawn1, self.cells[i].spawn2]
        } else {
            let h = self.hub_center;
            MatchSpawns::facing_pair(h.x, h.y, h.z, f.spawn_slot.unwrap_or_default(), 14.0)
        };
        self.prepare_duelist(inst, p1, spots[0], &settings);
        self.prepare_duelist(inst, p2, spots[1], &settings);
        if settings.show_hp {
            let hp1 = inst.health(p1).unwrap_or(20.0).ceil() as i32;
            let hp2 = inst.health(p2).unwrap_or(20.0).ceil() as i32;
            crate::update_hp_below_name(inst, p1, p2, hp2, true);
            crate::update_hp_below_name(inst, p2, p1, hp1, true);
        }
    }

    pub fn end_round_or_match(&mut self, inst: &mut Instance, loser: Uuid) -> Option<Uuid> {
        self.resolve(inst, loser, false)
    }

    fn resolve(&mut self, inst: &mut Instance, loser: Uuid, quit: bool) -> Option<Uuid> {
        let fid = *self.by_player.get(&loser)?;
        let f = self.fights.get_mut(&fid)?;
        if !quit && f.state != FightState::Fighting {
            return None;
        }
        let winner = f.opponent(loser)?;
        let abort = quit && f.state == FightState::Countdown && f.current_round == 1;
        if let Some(ci) = f.cell_index {
            self.cells[ci].rollback(inst);
        }
        let last = if quit {
            true
        } else {
            f.record_round_win(winner).is_some()
        };
        let (a, b) = if winner == f.p1 {
            (f.p1_wins, f.p2_wins)
        } else {
            (f.p2_wins, f.p1_wins)
        };
        let victor = inst.player_name(winner).unwrap_or("상대").to_owned();
        let other = inst.player_name(loser).unwrap_or("상대").to_owned();
        let message = if abort {
            Component::text("시작 전에 상대가 나가 경기가 취소되었습니다.")
        } else {
            Component::text(format!("{victor} 승리 · {other} 패배  {a} : {b}"))
        };
        if f.practice && !abort {
            inst.broadcast_message(&message);
        }
        for (p, won, mine, theirs, name) in [(winner, true, a, b, other), (loser, false, b, a, victor)] {
            if quit && p == loser {
                continue;
            }
            protect_result(inst, p);
            if !f.practice || abort {
                inst.send_message(p, &message);
            }
            if !abort && !(last && f.ranked) {
                let (title, subtitle) = match (last, won) {
                    (true, true) => ("승리", (name, " 처치".to_owned())),
                    (true, false) => ("패배", (name, "에게 패배".to_owned())),
                    (false, _) => (
                        if won {
                            "라운드 승리"
                        } else {
                            "라운드 패배"
                        },
                        (
                            format!("{mine} : {theirs}"),
                            format!(" · {}선승", f.settings.target_wins),
                        ),
                    ),
                };
                let subtitle = Component::text(subtitle.0)
                    .color(Named::White)
                    .append(Component::text(subtitle.1).color(Named::Gray));
                result_title(inst, p, Some(won), title, subtitle, last);
            }
            if let Some(ci) = f.cell_index {
                self.cells[ci].rescue(inst, p, usize::from(p == f.p2));
            }
        }
        if !last {
            f.state = FightState::Result;
            f.countdown_ticks = 20;
            return None;
        }
        let f = self.fights.remove(&fid)?;
        crate::update_hp_below_name(inst, f.p1, f.p2, 0, false);
        crate::update_hp_below_name(inst, f.p2, f.p1, 0, false);
        crate::network::complete(inst, &f, winner, loser, abort, quit);
        let at = inst.ticks() + if abort { 1 } else { RESULT_TICKS };
        for p in [f.p1, f.p2] {
            self.by_player.remove(&p);
            if quit && p == loser {
                continue;
            }
            let dest = if f.practice && p == winner {
                if f.cell_index.is_some() {
                    ReturnTo::Practice
                } else {
                    ReturnTo::Stay
                }
            } else {
                ReturnTo::Lobby
            };
            self.returns.insert(p, (at, dest));
        }
        self.release.push(Release {
            at,
            cell: f.cell_index,
            slot: f.spawn_slot,
        });
        self.sync_visibility(inst);
        if !abort {
            cosmetics::on_win(inst, &[winner]);
        }
        (!abort).then_some(winner)
    }

    /// Both left the platform in the same tick: nobody scores and the round is played again.
    fn draw_round(&mut self, inst: &mut Instance, id: u64) {
        let Some(f) = self.fights.get_mut(&id) else {
            return;
        };
        f.state = FightState::Result;
        f.countdown_ticks = 20;
        f.current_round += 1;
        f.p1_round_hits = 0;
        f.p2_round_hits = 0;
        if let Some(ci) = f.cell_index {
            self.cells[ci].rollback(inst);
        }
        let score = [(f.p1, f.p1_wins, f.p2_wins), (f.p2, f.p2_wins, f.p1_wins)];
        for (i, (p, mine, theirs)) in score.into_iter().enumerate() {
            protect_result(inst, p);
            inst.send_message(p, &Component::text("무승부 · 라운드를 다시 진행합니다."));
            let score = Component::text(format!("{mine} : {theirs}")).color(Named::White);
            result_title(inst, p, None, "무승부", score, false);
            if let Some(ci) = f.cell_index {
                self.cells[ci].rescue(inst, p, i);
            }
        }
    }

    pub fn set_spectator(&mut self, inst: &mut Instance, player: Uuid, enabled: bool) -> bool {
        if enabled && (self.by_player.contains_key(&player) || self.by_party_player.contains_key(&player)) {
            return false;
        }
        self.challenges.clear_player(player);
        self.returns.remove(&player);
        if enabled {
            self.spectators.insert(player);
            inst.set_game_mode_of(player, 3);
        } else {
            self.spectators.remove(&player);
            self.return_player(inst, player, ReturnTo::Practice);
        }
        self.sync_visibility(inst);
        true
    }

    pub fn fight(&self, p: Uuid) -> Option<&FightSession> {
        self.fights.get(self.by_player.get(&p)?)
    }

    pub fn scope(&self, p: Uuid) -> Option<hk::CombatScope> {
        if let Some(f) = self.fight(p) {
            return (f.state == FightState::Fighting).then_some(hk::CombatScope {
                session: f.id,
                round: f.current_round as u32,
                team: u8::from(f.p2 == p),
            });
        }
        let b = self.battle(p)?;
        if !b.fighting(p) {
            return None;
        }
        Some(hk::CombatScope {
            session: b.id,
            round: b.match_index as u32,
            team: b.team_of(p)? as u8,
        })
    }

    fn frozen(&self, p: Uuid) -> bool {
        self.fight(p)
            .is_some_and(|f| !f.practice && f.state == FightState::Countdown)
            || self
                .battle(p)
                .is_some_and(|b| b.alive.contains(&p) && b.state == FightState::Countdown)
    }

    fn cell_for(&self, p: Uuid) -> Option<(usize, &KitDef)> {
        self.scope(p)?;
        if let Some(b) = self.battle(p) {
            return Some((b.cell_index, self.registry.get(&b.kit_id)?));
        }
        Some((self.fight(p)?.cell_index?, self.active_kit(p)))
    }

    /// Whether `p` may change this block of their cell right now. The rollback needs no record.
    fn may_edit(&self, p: Uuid, pos: BlockPos, shulker: bool) -> bool {
        self.cell_for(p).is_some_and(|(ci, kit)| {
            (kit.map_damaging || kit.allow_shulker_in_cell && shulker) && self.cells[ci].contains_block(pos)
        })
    }

    fn damage(&mut self, inst: &mut Instance, ev: &mut hk::EntityDamage) {
        let v = ev.victim;
        let Some(vs) = self.scope(v) else {
            ev.cancelled = true;
            return;
        };
        let enemy = ev.attacker.filter(|&u| u != v);
        if let Some(a) = enemy
            && (self
                .scope(a)
                .is_none_or(|s| !s.same_round(vs) || s.team == vs.team)
                || !inst.can_see(a, v))
        {
            ev.cancelled = true;
            return;
        }
        let kit = self
            .battle(v)
            .and_then(|b| self.registry.get(&b.kit_id))
            .unwrap_or_else(|| self.active_kit(v));
        let boxing = kit.is_boxing();
        if kit.undying || boxing {
            ev.damage = 0.0;
        }
        if let Some(f) = self.fights.get_mut(&vs.session) {
            f.total_damage += f64::from(ev.damage);
            let Some(a) = enemy else {
                return;
            };
            let (mine, theirs) = if a == f.p1 {
                f.p1_round_hits += 1;
                f.p1_total_hits += 1;
                (f.p1_round_hits, f.p2_round_hits)
            } else {
                f.p2_round_hits += 1;
                f.p2_total_hits += 1;
                (f.p2_round_hits, f.p1_round_hits)
            };
            if boxing {
                boxing_score(inst, "나", a, v, mine, theirs);
                if mine >= BOXING_HIT_LIMIT {
                    self.end_round_or_match(inst, v);
                }
            }
        } else if let Some(b) = self.party_battles.get_mut(&vs.session)
            && let Some(a) = enemy
        {
            b.hit(inst, a, v);
        }
    }

    fn tick(&mut self, inst: &mut Instance) {
        let now = inst.ticks();
        self.challenges.prune(now);
        let mut restart = Vec::new();
        let mut eliminated: Vec<Uuid> = Vec::new();
        let mut draws = Vec::new();
        for f in self.fights.values_mut() {
            match f.state {
                FightState::Countdown => {
                    f.countdown_ticks = f.countdown_ticks.saturating_sub(1);
                    for p in [f.p1, f.p2] {
                        show_countdown(inst, p, f.countdown_ticks);
                    }
                    if f.countdown_ticks == 0 {
                        f.state = FightState::Fighting;
                        for p in [f.p1, f.p2] {
                            inst.set_no_damage_ticks(p, 0);
                        }
                    }
                }
                FightState::Result => {
                    f.countdown_ticks = f.countdown_ticks.saturating_sub(1);
                    if f.countdown_ticks == 0 {
                        restart.push(f.id);
                    }
                }
                FightState::Fighting => {
                    let out = [f.p1, f.p2].map(|p| {
                        inst.position(p).is_some_and(|pos| {
                            if let Some(i) = f.cell_index {
                                self.cells[i].out_of_bounds(pos, f.settings.kit_id == "SUMO")
                            } else {
                                pos[1] < self.hub_center.y - 12.0
                            }
                        })
                    });
                    // A kill ends the round at once, but two players leaving the platform in the
                    // same tick have no order: neither may lose for being listed first.
                    match out {
                        [true, true] => draws.push(f.id),
                        [true, false] => eliminated.push(f.p1),
                        [false, true] => eliminated.push(f.p2),
                        [false, false] => {}
                    }
                }
                FightState::Ended => {}
            }
        }
        if now.is_multiple_of(4) {
            let hp_pairs: Vec<_> = self
                .fights
                .values()
                .filter(|f| f.state == FightState::Fighting && f.settings.show_hp)
                .map(|f| (f.p1, f.p2))
                .collect();
            for (p1, p2) in hp_pairs {
                let hp1 = inst.health(p1).unwrap_or(20.0).ceil() as i32;
                let hp2 = inst.health(p2).unwrap_or(20.0).ceil() as i32;
                crate::update_hp_below_name(inst, p1, p2, hp2, true);
                crate::update_hp_below_name(inst, p2, p1, hp1, true);
            }
        }
        for id in restart {
            self.restart(inst, id);
        }
        for p in eliminated {
            self.end_round_or_match(inst, p);
        }
        for id in draws {
            self.draw_round(inst, id);
        }
        self.tick_battles(inst);
        self.release.retain(|r| {
            if now < r.at {
                return true;
            }
            if let Some(i) = r.cell {
                self.cells[i].occupied = false;
            }
            if let Some(i) = r.slot {
                self.used_spawn_slots.remove(&i);
            }
            false
        });
        let mut due = Vec::new();
        self.returns.retain(|&p, &mut (at, dest)| {
            if at <= now {
                due.push((p, dest));
                false
            } else {
                true
            }
        });
        for (p, dest) in due {
            if self.available(p) && inst.is_alive(p) {
                self.return_player(inst, p, dest);
            }
        }
        for p in std::mem::take(&mut self.refresh_effects) {
            if self.cell_for(p).is_some_and(|(_, kit)| kit.underwater) {
                crate::kits::apply_underwater_effects(inst, p);
            }
        }
        if now.is_multiple_of(8) {
            for p in inst.players() {
                if self.available(p) && !self.in_result(p) {
                    self.kit_bar(inst, p);
                }
            }
        }
    }

    /// Handles Practice Hit-to-Challenge (`pvp_ffa`): same-kit 15s mutual hit starts 3-2-1 match.
    pub fn handle_practice_hit(&mut self, inst: &mut Instance, attacker: Uuid, victim: Uuid) -> Option<u64> {
        if attacker == victim
            || [attacker, victim]
                .iter()
                .any(|&p| !self.available(p) || self.in_result(p))
        {
            return None;
        }
        // Their queued or accepted match starts as soon as everyone has arrived.
        {
            let ctx = crate::network::context(inst);
            let game = ctx.game.lock();
            if game.reserved(attacker) || game.reserved(victim) {
                return None;
            }
        }
        let now = inst.ticks();
        let a_kit = self.active_kit(attacker).id.clone();
        let v_kit = self.active_kit(victim).id.clone();
        if !a_kit.eq_ignore_ascii_case(&v_kit) {
            inst.send_message(
                attacker,
                &Component::text("[연습장] 상대와 같은 킷을 선택해야 대전을 시작할 수 있습니다."),
            );
            return None;
        }
        if self
            .challenges
            .get_incoming(attacker, victim, now)
            .is_some_and(|c| c.practice_hit && c.settings.kit_id == a_kit)
        {
            let kit = self.registry.get(&a_kit).cloned()?;
            let settings = DuelSettings::from_kit(&kit, 1);
            return self.start_fight(inst, victim, attacker, settings, true);
        }
        let repeated = self
            .challenges
            .get_incoming(victim, attacker, now)
            .is_some_and(|c| c.practice_hit && c.settings.kit_id == a_kit);
        let kit = self.registry.get(&a_kit).cloned()?;
        let settings = DuelSettings::from_kit(&kit, 1);
        self.challenges.record(
            attacker,
            victim,
            settings,
            now,
            PRACTICE_CHALLENGE_TTL_TICKS,
            true,
        );
        if repeated {
            return None; // Every hit renews the 15 seconds; only the first one is announced.
        }
        inst.send_message(
            attacker,
            &Component::text(format!(
                "[연습장] {}님에게 연습 대전을 신청했습니다. (15초 이내 맞대응 시 3-2-1 시작)",
                inst.player_name(victim).unwrap_or("상대")
            )),
        );
        None
    }
}

/// Water and lava flow in the cells (the UHC, CREEPER and SMP kits carry buckets), as in the
/// original world; the hub map itself cannot be edited, so nothing else ever moves.
pub fn ffa_profile() -> SimProfile {
    SimProfile {
        scheduled_ticks: true,
        ..SimProfile::pvp()
    }
}

pub fn install_ffa_hooks(r: &mut Registry) {
    r.combat_scope = Some(|inst, p| inst.resource::<PvpArenaState>()?.scope(p));
    r.hooks.join.on(|inst, ev| {
        inst.resource_scope(|inst, st: &mut PvpArenaState| {
            let p = ev.player;
            let spot = MatchSpawns::ffa_cluster(st.hub_center, inst.players().len().saturating_sub(1));
            inst.teleport(p, spot.pos(), Some((spot.yaw, 0.0)));
            st.equip(inst, p, st.active_kit(p));
            st.kit_bar(inst, p);
            st.sync_visibility(inst);
        });
    });
    r.hooks.leave.on(|inst, ev| {
        let p = ev.player;
        inst.resource_scope(|inst, st: &mut PvpArenaState| {
            st.resolve(inst, p, true);
            st.withdraw(inst, p, false);
            st.challenges.clear_player(p);
            st.spectators.remove(&p);
            st.returns.remove(&p);
            st.refresh_effects.remove(&p);
            st.selected_kits.remove(&p);
            st.custom_layouts.remove(&p);
            st.default_goals.remove(&p);
            st.last_golden_head.remove(&p);
        });
    });
    r.hooks.item_drop.on(|inst, ev| {
        if !matches!(
            inst.item_table().info(ev.stack.item).name.as_str(),
            "minecraft:glass_bottle" | "minecraft:bowl"
        ) {
            ev.cancelled = true;
        }
    });
    r.hooks.item_pickup.on(|inst, ev| {
        // Only the thrower ever touches a trident; without this a loyalty trident flies back
        // and can never be caught.
        let own_trident = inst.combat_scope(ev.player).is_some()
            && inst.item_table().info(ev.stack.item).name == "minecraft:trident";
        if !own_trident {
            ev.cancelled = true;
        }
    });
    r.hooks.attack.add(Priority::High, true, |inst, ev| {
        let (a, v) = (ev.attacker, ev.victim);
        if a != v && inst.can_affect(Some(a), inst.combat_scope(a), v, true) {
            return;
        }
        ev.cancelled = true;
        if inst.can_see(a, v) {
            inst.resource_scope(|inst, st: &mut PvpArenaState| {
                st.handle_practice_hit(inst, a, v);
            });
        }
    });
    r.hooks.damage.add(Priority::Normal, true, |inst, ev| {
        inst.resource_scope(|inst, st: &mut PvpArenaState| st.damage(inst, ev));
    });
    r.hooks.player_move.on(|inst, ev| {
        if ev.from != ev.to
            && inst
                .resource::<PvpArenaState>()
                .is_some_and(|st| st.frozen(ev.player))
        {
            ev.cancelled = true;
        }
    });
    r.hooks.projectile_launch.on(|inst, ev| {
        if ev.owner.is_some_and(|p| inst.combat_scope(p).is_none()) {
            ev.cancelled = true;
        }
    });
    r.hooks.block_break.on(|inst, ev| {
        let shulker = inst
            .block_table()
            .block_of(ev.state)
            .name
            .ends_with("shulker_box");
        if !inst
            .resource::<PvpArenaState>()
            .is_some_and(|st| st.may_edit(ev.player, ev.pos, shulker))
        {
            ev.cancelled = true;
        }
    });
    r.hooks.explode.on(|inst, ev| {
        inst.resource_scope(|_, st: &mut PvpArenaState| {
            let cell = ev
                .owner
                .and_then(|p| st.cell_for(p))
                .filter(|(_, k)| k.map_damaging)
                .map(|(i, _)| i)
                .or_else(|| {
                    if ev.owner.is_some() {
                        return None;
                    }
                    let pos = BlockPos::new(
                        ev.center[0].floor() as i32,
                        ev.center[1].floor() as i32,
                        ev.center[2].floor() as i32,
                    );
                    st.by_player
                        .keys()
                        .chain(st.by_party_player.keys())
                        .find_map(|&u| {
                            let (i, k) = st.cell_for(u)?;
                            (k.map_damaging && st.cells[i].contains_block(pos)).then_some(i)
                        })
                });
            let Some(ci) = cell else {
                ev.blocks.clear();
                return;
            };
            ev.blocks.retain(|&pos| st.cells[ci].contains_block(pos));
        });
    });
    r.hooks.block_place.on(|inst, ev| {
        let player = ev.player;
        let pos = ev.pos;
        let name = inst.block_table().block_of(ev.state).name.clone();
        let is_shulker = name.ends_with("shulker_box");
        let is_tnt = name == "minecraft:tnt";

        enum Action {
            Cancel,
            Allow,
            PrimeTnt(i32, f64, bool),
        }
        let act = inst
            .resource_scope(|_, st: &mut PvpArenaState| {
                let Some((ci, kit)) = st.cell_for(player) else {
                    return Action::Cancel;
                };
                if !st.cells[ci].contains_block(pos) {
                    return Action::Cancel;
                }
                if kit.map_damaging || (kit.allow_shulker_in_cell && is_shulker) {
                    if kit.is_creeper() && is_tnt && st.creeper.tnt_auto_prime {
                        return Action::PrimeTnt(
                            st.creeper.tnt_fuse_ticks,
                            st.creeper.tnt_rise,
                            st.creeper.tnt_jump,
                        );
                    }
                    Action::Allow
                } else {
                    Action::Cancel
                }
            })
            .unwrap_or(Action::Cancel);
        match act {
            Action::Cancel => ev.cancelled = true,
            Action::Allow => {}
            Action::PrimeTnt(fuse, rise, jump) => {
                ev.cancelled = true;
                if inst.game_mode(player) != Some(1)
                    && let Some(inv) = inst.inventory_mut(player)
                {
                    let idx = if ev.hand == 1 {
                        meteus_sim::menu::OFFHAND
                    } else {
                        inv.selected
                    };
                    if !inv.items[idx].is_empty() {
                        inv.items[idx].count -= 1;
                        if inv.items[idx].count <= 0 {
                            inv.items[idx] = meteus_sim::item::ItemStack::EMPTY;
                        }
                    }
                }
                let id = inst.spawn_tnt(
                    [pos.x as f64 + 0.5, pos.y as f64 + rise, pos.z as f64 + 0.5],
                    Some(player),
                    Some(fuse),
                );
                let _ = (id, jump);
            }
        }
    });

    r.hooks.interact.on(|inst, ev| {
        if !matches!(
            ev.action,
            hk::InteractAction::RightClickBlock | hk::InteractAction::RightClickAir
        ) {
            return;
        }
        let p = ev.player;
        if inst
            .resource::<PvpArenaState>()
            .is_none_or(|st| st.scope(p).is_none())
        {
            ev.cancelled = true;
            return;
        }
        let slot_idx = inst
            .inventory(p)
            .map(|inv| {
                if ev.hand == 1 {
                    meteus_sim::menu::OFFHAND
                } else {
                    inv.selected
                }
            })
            .unwrap_or(0);
        let stack = inst
            .inventory(p)
            .map(|inv| inv.items[slot_idx].clone())
            .unwrap_or(meteus_sim::item::ItemStack::EMPTY);
        let held = if stack.is_empty() {
            String::new()
        } else {
            inst.item_table().info(stack.item).name.clone()
        };

        // Golden Head consumption in `pvp_ffa`.
        if !stack.is_empty() && crate::kits::is_golden_head(&stack) {
            ev.cancelled = true;
            let now = inst.ticks();
            let ready = inst
                .resource_scope(|_, st: &mut PvpArenaState| {
                    if let Some(&last) = st.last_golden_head.get(&p)
                        && now.saturating_sub(last) < crate::uhc::GOLDEN_HEAD_COOLDOWN_TICKS as u64
                    {
                        return false;
                    }
                    st.last_golden_head.insert(p, now);
                    true
                })
                .unwrap_or(false);
            if !ready {
                return;
            }
            if inst.game_mode(p) != Some(1)
                && let Some(inv) = inst.inventory_mut(p)
                && !inv.items[slot_idx].is_empty()
            {
                inv.items[slot_idx].count -= 1;
                if inv.items[slot_idx].count <= 0 {
                    inv.items[slot_idx] = meteus_sim::item::ItemStack::EMPTY;
                }
            }
            inst.add_effect(p, "minecraft:regeneration", 1, 100);
            inst.add_effect(p, "minecraft:absorption", 0, 2400);
            inst.set_cooldown(p, stack.item, crate::uhc::GOLDEN_HEAD_COOLDOWN_TICKS);
            return;
        }

        // Enforce bucket restriction on BOTH RightClickAir and RightClickBlock.
        let is_bucket = held.ends_with("_bucket") || held == "minecraft:bucket";
        let Some(pos) = ev.pos else {
            if is_bucket
                && inst
                    .resource::<PvpArenaState>()
                    .is_none_or(|st| st.cell_for(p).is_none_or(|(_, k)| !k.map_damaging))
            {
                ev.cancelled = true;
            }
            return;
        };

        let is_shulker_block = inst
            .block_table()
            .block_of(inst.block(pos))
            .name
            .ends_with("shulker_box");

        enum InteractResult {
            Cancel,
            Allow,
            Creeper,
        }
        let outcome = inst
            .resource_scope(|_, st: &mut PvpArenaState| {
                let cell = st.cell_for(p).filter(|(i, _)| st.cells[*i].contains_block(pos));
                if is_shulker_block
                    && !cell.is_some_and(|(_, kit)| kit.allow_shulker_in_cell || kit.map_damaging)
                {
                    return InteractResult::Cancel;
                }
                if is_bucket {
                    return if cell.is_some_and(|(_, kit)| kit.map_damaging) {
                        InteractResult::Allow
                    } else {
                        InteractResult::Cancel
                    };
                }
                if held == "minecraft:creeper_spawn_egg" {
                    if cell.is_some_and(|(_, k)| k.is_creeper()) {
                        return InteractResult::Creeper;
                    }
                    return InteractResult::Cancel;
                }
                InteractResult::Allow
            })
            .unwrap_or(InteractResult::Cancel);

        match outcome {
            InteractResult::Cancel => ev.cancelled = true,
            InteractResult::Allow => {}
            InteractResult::Creeper => {
                ev.cancelled = true;
                if inst.game_mode(p) != Some(1)
                    && let Some(inv) = inst.inventory_mut(p)
                    && !inv.items[slot_idx].is_empty()
                {
                    inv.items[slot_idx].count -= 1;
                    if inv.items[slot_idx].count <= 0 {
                        inv.items[slot_idx] = meteus_sim::item::ItemStack::EMPTY;
                    }
                }
                let id = inst.spawn_creeper([pos.x as f64 + 0.5, pos.y as f64 + 1.0, pos.z as f64 + 0.5]);
                inst.ignite_creeper(id);
            }
        }
    });

    r.hooks.death.on(|inst, ev| {
        let p = ev.player;
        ev.cancelled = true;
        ev.keep_inventory = true;
        ev.drops.clear();
        ev.message = None;
        cosmetics::on_kill(inst, ev.killer, p, cosmetics::KillLine::Between);
        inst.resource_scope(|inst, st: &mut PvpArenaState| {
            if st.by_party_player.contains_key(&p) {
                st.eliminate(inst, p);
            } else {
                st.end_round_or_match(inst, p);
            }
        });
    });
    r.hooks.resurrect.add(Priority::Monitor, true, |inst, ev| {
        if let Some(st) = inst.resource_mut::<PvpArenaState>() {
            st.refresh_effects.insert(ev.player);
        }
    });
    r.hooks.tick.on(|inst, _| {
        inst.resource_scope(|inst, st: &mut PvpArenaState| st.tick(inst));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{attach, spawn_instance};
    use meteus_runtime::Runnable;

    fn arena() -> Instance {
        spawn_instance("pvp_ffa", crate::setup_ffa(), ([311.5, 65.0, 497.5], 0.0))
    }

    fn start(inst: &mut Instance, a: Uuid, b: Uuid, kit: &str, wins: i32) -> usize {
        inst.resource_scope(|inst, st: &mut PvpArenaState| {
            let settings = DuelSettings::from_kit(st.registry.get(kit).unwrap(), wins);
            let id = st.start_fight(inst, a, b, settings, false).unwrap();
            st.fights[&id].cell_index.unwrap()
        })
        .unwrap()
    }

    fn ticks(inst: &mut Instance, n: usize) {
        for _ in 0..n {
            inst.tick();
        }
    }

    /// Water spreads from a bucket in a UHC cell, and the round end takes back everything the
    /// round changed, including fluid and fire no player placed.
    #[test]
    fn uhc_cell_fluids_flow_and_every_change_is_rolled_back() {
        let mut inst = arena();
        let a = attach(&mut inst, "FlowA");
        let b = attach(&mut inst, "FlowB");
        let ci = start(&mut inst, a, b, "UHC", 2);
        ticks(&mut inst, 60);
        let (cx, y, cz) = {
            let c = &inst.resource::<PvpArenaState>().unwrap().cells[ci];
            (c.center_x, c.floor_y + 1, c.center_z)
        };
        let state = |inst: &Instance, name: &str| inst.block_table().state(name, &[]).unwrap();
        let (water, planks, fire) = (
            state(&inst, "minecraft:water"),
            state(&inst, "minecraft:oak_planks"),
            state(&inst, "minecraft:fire"),
        );
        let quartz = state(&inst, "minecraft:quartz_block");
        let at = |x: i32, z: i32| BlockPos::new(cx + x, y, cz + z);
        inst.place(at(0, 0), water);
        inst.place(at(20, 0), planks);
        inst.place(at(21, 0), fire);
        inst.place(BlockPos::new(cx + 30, y - 1, cz), state(&inst, "minecraft:air"));
        ticks(&mut inst, 12);
        assert_ne!(
            inst.block(at(1, 0)),
            mc_data::blocks::BlockState::AIR,
            "the water spreads to the neighbour"
        );
        inst.resource_scope(|inst, st: &mut PvpArenaState| st.end_round_or_match(inst, b));
        for pos in [at(0, 0), at(1, 0), at(20, 0), at(21, 0)] {
            assert_eq!(inst.block(pos), mc_data::blocks::BlockState::AIR, "{pos:?}");
        }
        assert_eq!(inst.block(BlockPos::new(cx + 30, y - 1, cz)), quartz);
        ticks(&mut inst, 30);
        assert_eq!(
            inst.block(at(1, 0)),
            mc_data::blocks::BlockState::AIR,
            "no pending fluid tick brings the water back"
        );
        assert_eq!(
            inst.resource::<PvpArenaState>().unwrap().fight(a).unwrap().state,
            FightState::Countdown
        );
    }

    #[test]
    fn leaving_the_platform_in_the_same_tick_replays_the_round() {
        let mut inst = arena();
        let a = attach(&mut inst, "SumoA");
        let b = attach(&mut inst, "SumoB");
        let ci = start(&mut inst, a, b, "SUMO", 1);
        ticks(&mut inst, 60);
        let low = {
            let c = &inst.resource::<PvpArenaState>().unwrap().cells[ci];
            [c.center_x as f64, c.floor_y as f64 - 8.0, c.center_z as f64]
        };
        inst.teleport(a, low, None);
        inst.teleport(b, low, None);
        inst.tick();
        let f = inst.resource::<PvpArenaState>().unwrap().fight(a).unwrap();
        assert_eq!((f.state, f.p1_wins, f.p2_wins), (FightState::Result, 0, 0));
        assert!(inst.position(a).unwrap()[1] > low[1], "both wait on the platform");
        ticks(&mut inst, 81);
        assert_eq!(
            inst.resource::<PvpArenaState>().unwrap().fight(b).unwrap().state,
            FightState::Fighting
        );
        inst.teleport(b, low, None);
        inst.tick();
        assert!(inst.resource::<PvpArenaState>().unwrap().fights.is_empty());
    }

    #[test]
    fn a_returning_trident_can_be_caught_during_the_round_only() {
        let mut inst = arena();
        let a = attach(&mut inst, "SpearA");
        let b = attach(&mut inst, "SpearB");
        start(&mut inst, a, b, "UNDERWATER", 1);
        let caught = |inst: &mut Instance, item: &str| {
            let id = inst.item_table().get(item).unwrap();
            let mut ev = hk::ItemPickup {
                item_entity: 0,
                player: a,
                stack: meteus_sim::item::ItemStack::new(id, 1),
                cancelled: false,
            };
            inst.fire(&mut ev);
            !ev.cancelled
        };
        assert!(!caught(&mut inst, "minecraft:trident"), "countdown");
        ticks(&mut inst, 60);
        assert!(caught(&mut inst, "minecraft:trident"));
        assert!(!caught(&mut inst, "minecraft:arrow"));
    }

    #[test]
    fn spectate_by_name_goes_to_the_match_and_back() {
        let mut inst = arena();
        let a = attach(&mut inst, "WatchA");
        let b = attach(&mut inst, "WatchB");
        let w = attach(&mut inst, "Watcher");
        start(&mut inst, a, b, "SWORD", 1);
        inst.execute_command(w, "관전 Nobody");
        assert_eq!(inst.game_mode(w), Some(0));
        inst.execute_command(w, "관전 WatchA");
        assert_eq!(inst.game_mode(w), Some(3));
        assert_eq!(inst.position(w), inst.position(a));
        assert!(inst.can_see(w, a) && !inst.can_see(a, w));
        inst.execute_command(w, "관전 WatchB");
        assert_eq!(inst.position(w), inst.position(b), "switching keeps watching");
        inst.execute_command(a, "관전 WatchB");
        assert_eq!(inst.game_mode(a), Some(0), "a player in a match cannot leave it");
        inst.execute_command(w, "관전");
        assert_eq!(inst.game_mode(w), Some(0));
        assert!(!inst.can_see(w, a), "back in the hub the match is hidden again");
    }
}
