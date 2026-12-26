//! Duels, the practice hall (`pvp_ffa`), `MatchSpawns`, isolated `Cell` allocator & rollback,
//! active `CREEPER` TNT/spawn-egg priming, `COMBO`/`BOXING`/`SUMO`/`UNDERWATER` mechanics,
//! `PartyBattle` (`RANDOM`/`VERSUS`/`LEAGUE`), and Spectator support.

use crate::kits::{ArenaShape, KitDef, KitRegistry};
use mc_text::minimessage::Placeholder;
use mc_text::{Component, Named};
mod battle;
pub(crate) mod hall;
pub use battle::{PartyBattleSession, league_schedule, league_teams, team_spawn};
pub use hall::SPAWN as HALL_SPAWN;
use hall::{name_of, tagged, text};
use mc_types::BlockPos;
use meteus_hub::cosmetics;
use meteus_sim::hooks::{self as hk, Priority, Registry};
use meteus_sim::instance::{Instance, RegionSnapshot};
use meteus_sim::profile::SimProfile;
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

pub const PAIR_SLOTS: usize = 16;
pub const FFA_CLUSTER_RADIUS: f64 = 2.4;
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

/// Cells lie on a grid far away from the hall.
const CELL_ORIGIN: i32 = 2048;
const CELL_SPACING: i32 = 2000;
const CELL_COLUMNS: usize = 16;
/// Height of the barrier walls of a dry cell; the ceiling lies on top.
const CELL_WALL_HEIGHT: i32 = 18;

/// Isolated duel / party battle cell in `meteus_ffa` grid: a grass field or a tank of water in a
/// box of barriers.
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
        let radius = kit.isolation_radius.max(5);
        let floor_y = kit.floor_y;
        let ceiling_y = 320;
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

    /// Built for this kit as it is now: `/kitadmin` can change a kit's cell while cells stand.
    fn fits(&self, kit: &KitDef) -> bool {
        self.owner_kit.as_ref() == Some(&kit.id)
            && self.radius == kit.isolation_radius.max(5)
            && (self.floor_y, self.floor_thickness) == (kit.floor_y, kit.floor_thickness)
            && (self.barrier_enabled, self.underwater) == (kit.barrier_enabled, kit.underwater)
            && self.shape == kit.arena_shape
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

    /// Blocks of water above the floor of a tank.
    fn water_height(&self) -> i32 {
        (self.radius * 2).min(self.ceiling_y - 2 - self.floor_y).max(1)
    }

    /// Whether the column belongs to the field, without the walls.
    fn inside(&self, dx: i32, dz: i32, radius: i32) -> bool {
        if self.underwater {
            // An even number of blocks across: the middle lies on a block corner.
            return (-radius..radius).contains(&dx) && (-radius..radius).contains(&dz);
        }
        match self.shape {
            ArenaShape::Square => dx.abs() <= radius && dz.abs() <= radius,
            ArenaShape::Circle => hall::in_circle(dx, dz, radius),
        }
    }

    pub fn contains_block(&self, pos: BlockPos) -> bool {
        let heights = if self.underwater {
            self.floor_y + 1..self.floor_y + self.water_height() + 1
        } else {
            -63..self.ceiling_y
        };
        heights.contains(&pos.y) && self.inside(pos.x - self.center_x, pos.z - self.center_z, self.radius)
    }

    /// Every block of the cell as it is built.
    pub fn plan(&self, mut set: impl FnMut(BlockPos, &'static str)) {
        let outer = self.radius + 1;
        let top = self.floor_y
            + if self.underwater {
                self.water_height()
            } else {
                CELL_WALL_HEIGHT
            };
        for dx in -outer..=outer {
            for dz in -outer..=outer {
                let inside = self.inside(dx, dz, self.radius);
                let wall = self.barrier_enabled && !inside && self.inside(dx, dz, outer);
                let mut column = |from: i32, to: i32, block| {
                    for y in from..=to {
                        set(BlockPos::new(self.center_x + dx, y, self.center_z + dz), block);
                    }
                };
                let (floor, above) = (self.floor_y, self.floor_y + 1);
                if self.underwater {
                    if inside || wall {
                        column(floor, floor, "minecraft:barrier");
                    }
                    if inside {
                        column(above, top, "minecraft:water");
                    }
                } else if inside {
                    column(floor - self.floor_thickness, floor - 1, "minecraft:dirt");
                    column(floor, floor, "minecraft:grass_block");
                }
                if wall {
                    column(above, top, "minecraft:barrier");
                }
                if self.barrier_enabled && (inside || wall) {
                    column(top + 1, top + 1, "minecraft:barrier");
                }
            }
        }
    }

    /// Builds the cell onto `inst` and remembers it for [`Cell::rollback`].
    pub fn ensure_floor(&mut self, inst: &mut Instance) {
        let state = |name: &str| {
            inst.block_table()
                .state(name, &[])
                .unwrap_or(mc_data::blocks::BlockState::AIR)
        };
        let blocks = [
            "minecraft:barrier",
            "minecraft:water",
            "minecraft:dirt",
            "minecraft:grass_block",
        ]
        .map(|name| (name, state(name)));
        inst.build_region(|place| {
            self.plan(|pos, name| {
                if let Some(&(_, state)) = blocks.iter().find(|(known, _)| *known == name) {
                    place(pos, state);
                }
            });
        });
        // Fluids spill a few blocks past the floor edge of a cell without walls.
        let r = self.radius + 16;
        self.built = Some(inst.snapshot_region(
            [self.center_x - r, self.center_z - r],
            [self.center_x + r, self.center_z + r],
        ));
    }

    /// Puts the terrain back as built, then removes every entity the round left behind.
    pub fn rollback(&mut self, inst: &mut Instance) {
        if let Some(built) = &self.built {
            inst.restore_region(built);
        }
        let min = [
            (self.center_x - self.radius - 8) as f64,
            (self.floor_y - 40) as f64,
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
    /// Where each round starts.
    pub spawns: [SpawnLoc; 2],
    /// Where the two were before, for a cancelled match.
    homes: [SpawnLoc; 2],
    pub practice: bool,
    pub ranked: bool,
    pub state: FightState,
    pub countdown_ticks: u64,
    /// Ticks both still wait after the countdown.
    grace_ticks: u64,
    /// The first countdown is over: from here on leaving is a defeat.
    pub fought: bool,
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

    /// A practice fight on the spot: nobody is moved or held.
    fn on_the_spot(&self) -> bool {
        self.practice && self.cell_index.is_none() && self.settings.kit_id != "SUMO"
    }

    fn side(&self, p: Uuid) -> usize {
        usize::from(p == self.p2)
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

/// What leaving a running match means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeavePenalty {
    Forfeit,
    Dodge,
    Abort,
}

/// Before the first countdown is over a match is only called off; later it is lost, in ranked
/// matches always and otherwise when `combat_log_is_loss`.
pub fn leave_penalty(combat_log_is_loss: bool, ranked: bool, fought: bool) -> LeavePenalty {
    match (fought, ranked) {
        (false, true) => LeavePenalty::Dodge,
        (true, _) if ranked || combat_log_is_loss => LeavePenalty::Forfeit,
        _ => LeavePenalty::Abort,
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

/// How long a result shows before everybody goes.
pub const RESULT_TICKS: u64 = 60;

#[derive(Clone, Copy, PartialEq)]
enum ReturnTo {
    /// The winner of a practice fight goes on where they stand.
    Stay,
    Home(SpawnLoc),
    Lobby,
}

struct Release {
    at: u64,
    cell: Option<usize>,
    slot: Option<usize>,
}

/// The number of a countdown, once a second.
pub fn show_countdown(inst: &mut Instance, p: Uuid, ticks: u64) {
    if ticks == 0 || !ticks.is_multiple_of(20) {
        return;
    }
    let seconds = ticks / 20;
    let title = Component::text(seconds.to_string())
        .color(Named::Yellow)
        .bold(true);
    let subtitle = text(inst, "fight.soon", &[]);
    if let Some(mut hud) = inst.hud(p) {
        hud.title(&title, &subtitle, (0, 14, 4));
    }
    let pitch = if seconds >= 3 { 1.2 } else { 1.6 };
    inst.sound_to(p, "minecraft:block.note_block.hat", 1.0, pitch);
}

/// "시작!" with the sound of a duel or of an open fight.
pub fn show_start(inst: &mut Instance, p: Uuid, duel: bool) {
    let title = text(inst, "fight.start", &[]);
    if let Some(mut hud) = inst.hud(p) {
        hud.title(&title, &Component::text(""), (2, 24, 6));
    }
    if duel {
        inst.sound_to(p, "minecraft:block.note_block.pling", 1.0, 1.5);
    } else {
        inst.sound_to(p, "minecraft:entity.player.attack.sweep", 1.0, 1.0);
    }
}

/// The kill line, in the style the killer equipped, with the score or the hearts left.
fn kill_line(inst: &mut Instance, killer: Option<Uuid>, victim: Uuid, detail: Option<String>) -> Component {
    let killer = killer.filter(|&k| k != victim);
    let line = killer
        .and_then(|k| cosmetics::equipped_kill_message(inst, k, victim))
        .unwrap_or_else(|| {
            let mut names = vec![("victim", name_of(inst, victim))];
            let key = if let Some(k) = killer {
                names.push(("killer", name_of(inst, k)));
                "kill.by"
            } else {
                "kill.alone"
            };
            text(inst, key, &names)
        });
    match detail {
        Some(detail) => Component::empty().append(line).append(text(
            inst,
            "kill.detail",
            &[("detail", Placeholder::Text(detail))],
        )),
        None => line,
    }
}

/// Cloud and death sound where a round was lost.
fn defeat_effects(inst: &mut Instance, p: Uuid) {
    if let Some([x, y, z]) = inst.position(p) {
        inst.spawn_particle(
            [x, y + 1.0, z],
            "minecraft:cloud",
            [0.3, 0.5, 0.3],
            0.1,
            20,
            false,
        );
        inst.play_sound([x, y, z], "minecraft:entity.player.death", 7, 1.0, 1.0);
    }
}

fn result_sound(inst: &Instance, p: Uuid, won: bool, volume: f32, pitch: f32) {
    let sound = if won {
        "minecraft:entity.player.levelup"
    } else {
        "minecraft:entity.villager.no"
    };
    inst.sound_to(p, sound, volume, if won { pitch } else { 1.0 });
}

fn protect_result(inst: &mut Instance, u: Uuid) {
    inst.clear_hazards(u);
    inst.set_velocity(u, [0.0; 3]);
    inst.clear_player_effects(u);
}

fn boxing_score(inst: &mut Instance, key: &str, a: Uuid, b: Uuid, mine: i32, theirs: i32) {
    for (p, own, other) in [(a, mine, theirs), (b, theirs, mine)] {
        let lead = own - other;
        let lead = Component::text(format!("{lead:+}").replace("+0", "0")).color(match lead {
            1.. => Named::Green,
            0 => Named::Gray,
            _ => Named::Red,
        });
        let number = |n: i32| Placeholder::Text(n.to_string());
        let args = [
            ("mine", number(own)),
            ("theirs", number(other)),
            ("lead", Placeholder::Component(lead)),
            ("goal", number(BOXING_HIT_LIMIT)),
        ];
        let line = text(inst, key, &args);
        if let Some(mut hud) = inst.hud(p) {
            hud.action_bar(&line);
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
    /// Who hit whom last, and when, among the waiting players.
    practice_hits: HashMap<Uuid, (Uuid, u64)>,
    mismatch_notice: HashMap<Uuid, u64>,
    hall_since: HashMap<Uuid, u64>,
    hotbar_used: HashMap<Uuid, u64>,
    pub fights: HashMap<u64, FightSession>,
    pub by_player: HashMap<Uuid, u64>,
    pub cells: Vec<Cell>,
    pub spectators: HashSet<Uuid>,
    pub creeper: crate::content::Creeper,
    pub used_spawn_slots: HashSet<usize>,
    pub party_battles: HashMap<u64, PartyBattleSession>,
    pub by_party_player: HashMap<Uuid, u64>,
    returns: HashMap<Uuid, (u64, ReturnTo)>,
    release: Vec<Release>,
    refresh_effects: HashSet<Uuid>,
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
            practice_hits: HashMap::new(),
            mismatch_notice: HashMap::new(),
            hall_since: HashMap::new(),
            hotbar_used: HashMap::new(),
            fights: HashMap::new(),
            by_player: HashMap::new(),
            cells: Vec::new(),
            spectators: HashSet::new(),
            creeper: crate::content::get().creeper,
            used_spawn_slots: HashSet::new(),
            party_battles: HashMap::new(),
            by_party_player: HashMap::new(),
            returns: HashMap::new(),
            release: Vec::new(),
            refresh_effects: HashSet::new(),
            next_id: 1,
        }
    }

    pub fn available(&self, p: Uuid) -> bool {
        !self.spectators.contains(&p)
            && !self.by_player.contains_key(&p)
            && !self.by_party_player.contains_key(&p)
    }

    pub fn in_result(&self, p: Uuid) -> bool {
        self.returns.contains_key(&p)
    }

    fn equip(&self, inst: &mut Instance, p: Uuid, k: &KitDef) {
        inst.set_game_mode_of(p, 0);
        let layout = self.custom_layouts.get(&p).and_then(|m| m.get(&k.id));
        k.apply(inst, p, layout);
    }

    fn return_player(&mut self, inst: &mut Instance, p: Uuid, dest: ReturnTo) {
        self.enter_hall(inst, p);
        let spot = match dest {
            ReturnTo::Stay => return,
            ReturnTo::Home(spot) => spot,
            ReturnTo::Lobby => self.hub_center,
        };
        inst.teleport(p, spot.pos(), Some((spot.yaw, 0.0)));
        if dest == ReturnTo::Lobby {
            inst.transfer(p, "pvp_lobby");
        }
    }

    /// The kit a player fights with, or the one they chose for the next fight.
    pub fn active_kit(&self, player: Uuid) -> &KitDef {
        let id = self
            .fight(player)
            .map(|f| f.settings.kit_id.as_str())
            .or_else(|| self.battle(player).map(|b| b.kit_id.as_str()))
            .or_else(|| self.selected_kits.get(&player).map(String::as_str))
            .unwrap_or("SWORD");
        self.registry
            .get(id)
            .or_else(|| self.registry.get("SWORD"))
            .expect("SWORD kit registered")
    }

    fn alloc_cell(&mut self, inst: &mut Instance, kit: &KitDef) -> usize {
        // A cell is immutable terrain between leases. Never reuse a flooded cell for a dry kit.
        if let Some(cell) = self.cells.iter_mut().find(|c| !c.occupied && c.fits(kit)) {
            cell.occupied = true;
            return cell.index;
        }
        let i = self.cells.len();
        let at = |n: usize| CELL_ORIGIN + n as i32 * CELL_SPACING;
        let mut cell = Cell::new(i, at(i % CELL_COLUMNS), at(i / CELL_COLUMNS), kit);
        cell.occupied = true;
        cell.ensure_floor(inst);
        self.cells.push(cell);
        i
    }

    /// Builds the cells the first fights will need while nobody is here yet.
    pub(crate) fn prepare_cells(&mut self, inst: &mut Instance) {
        let kits: Vec<KitDef> = self.registry.display_kits().into_iter().cloned().collect();
        for kit in kits.iter().filter(|k| k.requires_isolation) {
            for _ in 0..crate::content::get().fights.cells_per_isolation_kit {
                self.alloc_cell(inst, kit);
            }
        }
        for cell in &mut self.cells {
            cell.occupied = false;
        }
    }

    fn alloc_spawn_slot(&mut self) -> usize {
        let mut slot = 0;
        while !self.used_spawn_slots.insert(slot) {
            slot += 1;
        }
        slot
    }

    /// Updates pairwise visibility across `inst`: fighters see nobody but their opponent (or
    /// their battle), everybody waiting sees the fights around them, and watchers are unseen.
    pub fn sync_visibility(&self, inst: &mut Instance) {
        let players = inst.players();
        for &viewer in &players {
            let fight = self.by_player.get(&viewer);
            let battle = self.by_party_player.get(&viewer);
            for &target in &players {
                if viewer == target {
                    continue;
                }
                let unseen = self.spectators.contains(&target)
                    || self
                        .battle(target)
                        .is_some_and(|b| b.in_pair(target) && !b.alive.contains(&target));
                let visible = !unseen
                    && if fight.is_some() {
                        self.by_player.get(&target) == fight
                    } else {
                        battle.is_none() || self.by_party_player.get(&target) == battle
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

        let homes = [p1, p2].map(|p| {
            let [x, y, z] = inst.position(p).unwrap_or(self.hub_center.pos());
            let yaw = inst.rotation(p).map_or(0.0, |(yaw, _)| yaw);
            SpawnLoc { x, y, z, yaw }
        });
        let (mut cell_index, mut spawn_slot) = (None, None);
        let spawns = if kit.requires_isolation {
            let ci = self.alloc_cell(inst, &kit);
            cell_index = Some(ci);
            [self.cells[ci].spawn1, self.cells[ci].spawn2]
        } else if kit.is_sumo() {
            hall::SUMO_SPAWNS
        } else if practice {
            homes
        } else {
            let slot = self.alloc_spawn_slot();
            spawn_slot = Some(slot);
            let hub = self.hub_center;
            MatchSpawns::facing_pair(hub.x, hub.y, hub.z, slot, hall::FIGHT_RADIUS)
        };
        let session = FightSession {
            id,
            p1,
            p2,
            settings: settings.clone(),
            cell_index,
            spawn_slot,
            spawns,
            homes,
            practice,
            ranked: false,
            state: FightState::Countdown,
            countdown_ticks: 0,
            grace_ticks: 0,
            fought: false,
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

        for p in [p1, p2] {
            self.returns.remove(&p);
            self.practice_hits.remove(&p);
        }
        self.begin_round(inst, id);
        self.sync_visibility(inst);
        if practice && (cell_index.is_some() || kit.is_sumo()) {
            self.introduce(inst, id);
        }
        Some(id)
    }

    /// Tells both whom they are about to fight; ranked matches have their own announcement.
    pub(crate) fn introduce(&self, inst: &Instance, id: u64) {
        let Some(f) = self.fights.get(&id) else { return };
        for (p, other) in [(f.p1, f.p2), (f.p2, f.p1)] {
            let name = name_of(inst, other);
            inst.send_message(p, &tagged(inst, "fight.with", &[("name", name)]));
        }
    }

    /// Puts both on their spawns with a fresh kit and starts counting down.
    fn begin_round(&mut self, inst: &mut Instance, id: u64) {
        let timing = &crate::content::get().fights;
        let Some(f) = self.fights.get_mut(&id) else { return };
        let seconds = if f.cell_index.is_some() && !f.fought {
            timing.isolated_countdown_seconds
        } else {
            timing.countdown_seconds
        };
        f.state = FightState::Countdown;
        f.countdown_ticks = seconds * 20;
        f.grace_ticks = if f.on_the_spot() { 0 } else { timing.grace_ticks };
        let (stay, countdown) = (f.on_the_spot(), f.countdown_ticks);
        let (p1, p2, spawns, settings) = (f.p1, f.p2, f.spawns, f.settings.clone());
        let Some(kit) = self.registry.get(&settings.kit_id).cloned() else {
            return;
        };
        for (p, spot) in [(p1, spawns[0]), (p2, spawns[1])] {
            if !stay {
                inst.teleport(p, spot.pos(), Some((spot.yaw, 0.0)));
            }
            inst.set_player_invisible(p, false);
            inst.set_allow_flight(p, false);
            self.equip(inst, p, &kit);
            kit.apply_rules(inst, p, &settings);
            show_countdown(inst, p, countdown);
        }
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
        let counts = crate::content::get().fights.combat_log_counts_as_loss;
        let abort = quit && leave_penalty(counts, f.ranked, f.fought) != LeavePenalty::Forfeit;
        if let Some(ci) = f.cell_index {
            self.cells[ci].rollback(inst);
        }
        let last = quit || f.record_round_win(winner).is_some();
        let (a, b) = if winner == f.p1 {
            (f.p1_wins, f.p2_wins)
        } else {
            (f.p2_wins, f.p1_wins)
        };
        if abort {
            inst.send_message(winner, &tagged(inst, "fight.cancelled", &[]));
        } else {
            defeat_effects(inst, loser);
            let detail = if f.settings.target_wins > 1 {
                format!("{a} : {b}")
            } else {
                format!("{:.2} ❤", inst.health(winner).unwrap_or(0.0).max(0.0) / 2.0)
            };
            let line = kill_line(inst, Some(winner), loser, Some(detail));
            // Practice fights are everybody's business, the others only of the two.
            if f.practice {
                inst.broadcast_message(&line);
            } else {
                inst.send_message(winner, &line);
                inst.send_message(loser, &line);
            }
        }
        for (p, won, mine, theirs) in [(winner, true, a, b), (loser, false, b, a)] {
            if quit && p == loser {
                continue;
            }
            protect_result(inst, p);
            if abort {
                continue;
            }
            if !last {
                let title = text(inst, if won { "round.won" } else { "round.lost" }, &[]);
                let number = |n: i32| Placeholder::Text(n.to_string());
                let score = [
                    ("mine", number(mine)),
                    ("theirs", number(theirs)),
                    ("wins", number(f.settings.target_wins)),
                ];
                let subtitle = text(inst, "round.score", &score);
                if let Some(mut hud) = inst.hud(p) {
                    hud.title(&title, &subtitle, (0, 24, 8));
                }
                result_sound(inst, p, won, 1.0, 1.6);
                // Whoever fell off the field watches the result from their spawn.
                let floor = f.cell_index.map_or(hall::FLOOR_Y, |ci| self.cells[ci].floor_y);
                if inst.position(p).is_some_and(|pos| pos[1] < f64::from(floor - 5)) {
                    let spot = f.spawns[f.side(p)];
                    inst.teleport(p, spot.pos(), Some((spot.yaw, 0.0)));
                }
            } else if !f.ranked {
                let (title, subtitle, other) = if won {
                    ("result.won", "result.beat", loser)
                } else {
                    ("result.lost", "result.beaten", winner)
                };
                let title = text(inst, title, &[]);
                let subtitle = text(inst, subtitle, &[("name", name_of(inst, other))]);
                if let Some(mut hud) = inst.hud(p) {
                    hud.title(&title, &subtitle, (4, 50, 6));
                }
                result_sound(inst, p, won, 1.0, 1.0);
            }
        }
        if !last {
            f.state = FightState::Result;
            f.countdown_ticks = crate::content::get().fights.round_restart_ticks;
            return None;
        }
        let f = self.fights.remove(&fid)?;
        crate::update_hp_below_name(inst, f.p1, f.p2, 0, false);
        crate::update_hp_below_name(inst, f.p2, f.p1, 0, false);
        crate::network::complete(inst, &f, winner, loser, abort, quit);
        let result_ticks = crate::content::get().fights.result_ticks;
        let at = inst.ticks() + if abort { 1 } else { result_ticks };
        for p in [f.p1, f.p2] {
            self.by_player.remove(&p);
            if quit && p == loser {
                continue;
            }
            let dest = if abort {
                ReturnTo::Home(f.homes[f.side(p)])
            } else if !(f.practice && p == winner) {
                ReturnTo::Lobby
            } else if f.on_the_spot() {
                ReturnTo::Stay
            } else {
                ReturnTo::Home(f.homes[f.side(p)])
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
        f.countdown_ticks = crate::content::get().fights.round_restart_ticks;
        f.current_round += 1;
        f.p1_round_hits = 0;
        f.p2_round_hits = 0;
        if let Some(ci) = f.cell_index {
            self.cells[ci].rollback(inst);
        }
        let title = text(inst, "result.draw", &[]);
        for (p, spot) in [(f.p1, f.spawns[0]), (f.p2, f.spawns[1])] {
            protect_result(inst, p);
            inst.send_message(p, &text(inst, "fight.draw", &[]));
            if let Some(mut hud) = inst.hud(p) {
                hud.title(&title, &Component::text(""), (0, 24, 8));
            }
            inst.teleport(p, spot.pos(), Some((spot.yaw, 0.0)));
        }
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

    /// Held on the spawn until the fight begins; practice and party battles let players move.
    fn frozen(&self, p: Uuid) -> bool {
        self.fight(p)
            .is_some_and(|f| !f.practice && f.state == FightState::Countdown)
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
        let kit = self.active_kit(v);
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
                boxing_score(inst, "boxing.bar", a, v, mine, theirs);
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
        let mut restart = Vec::new();
        let mut eliminated: Vec<Uuid> = Vec::new();
        let mut draws = Vec::new();
        for f in self.fights.values_mut() {
            match f.state {
                FightState::Countdown => {
                    if f.countdown_ticks > 0 {
                        f.countdown_ticks -= 1;
                        for p in [f.p1, f.p2] {
                            show_countdown(inst, p, f.countdown_ticks);
                        }
                    } else {
                        f.grace_ticks = f.grace_ticks.saturating_sub(1);
                    }
                    if f.countdown_ticks == 0 && f.grace_ticks == 0 {
                        f.state = FightState::Fighting;
                        if !f.fought {
                            f.fought = true;
                            f.started_tick = now;
                        }
                        let duel = !f.on_the_spot();
                        for p in [f.p1, f.p2] {
                            show_start(inst, p, duel);
                            inst.set_no_damage_ticks(p, 0);
                            if duel {
                                inst.set_velocity(p, [0.0; 3]);
                            }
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
                    let cell = f.cell_index.map(|i| &self.cells[i]);
                    let sumo = f.settings.kit_id == "SUMO";
                    let out =
                        [f.p1, f.p2].map(|p| inst.position(p).is_some_and(|pos| fell_out(cell, sumo, pos)));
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
            self.begin_round(inst, id);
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
        self.tick_hall(inst);
    }
}

/// Whether a fighter left their field: out of the sumo ring or far below any floor.
fn fell_out(cell: Option<&Cell>, sumo: bool, [x, y, z]: [f64; 3]) -> bool {
    let floor = f64::from(cell.map_or(hall::FLOOR_Y, |c| c.floor_y));
    if !sumo {
        return y < floor - 20.0;
    }
    let ([cx, cz], radius) = match cell {
        Some(c) => ([c.center_x, c.center_z], c.radius),
        None => (hall::SUMO_CENTER, hall::SUMO_RADIUS),
    };
    let away = (x - f64::from(cx) - 0.5).hypot(z - f64::from(cz) - 0.5);
    away > f64::from(radius) || y < floor - 4.0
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
            st.enter_hall(inst, p);
            st.sync_visibility(inst);
        });
    });
    r.hooks.leave.on(|inst, ev| {
        let p = ev.player;
        inst.resource_scope(|inst, st: &mut PvpArenaState| {
            st.resolve(inst, p, true);
            st.withdraw(inst, p, false);
            st.practice_hits
                .retain(|&by, (target, _)| by != p && *target != p);
            st.mismatch_notice.remove(&p);
            st.hall_since.remove(&p);
            st.hotbar_used.remove(&p);
            st.spectators.remove(&p);
            st.returns.remove(&p);
            st.refresh_effects.remove(&p);
            st.selected_kits.remove(&p);
            st.custom_layouts.remove(&p);
            st.default_goals.remove(&p);
        });
    });
    r.hooks.item_drop.on(|inst, ev| {
        if inst.combat_scope(ev.player).is_none()
            || !matches!(
                inst.item_table().info(ev.stack.item).name.as_str(),
                "minecraft:glass_bottle" | "minecraft:bowl"
            )
        {
            ev.cancelled = true;
        }
    });
    // Cells lie far apart: what a fighter can reach belongs to their own fight.
    r.hooks.item_pickup.on(|inst, ev| {
        if inst.combat_scope(ev.player).is_none() {
            ev.cancelled = true;
        }
    });
    // The hotbar between fights stays where it is.
    r.hooks.inventory_click.add(Priority::High, true, |inst, ev| {
        if ev.container == 0
            && inst
                .resource::<PvpArenaState>()
                .is_some_and(|st| st.fight(ev.player).is_none() && st.battle(ev.player).is_none())
        {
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
            hall::challenge_hit(inst, a, v);
            battle::refuse_hit(inst, a, v);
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
        ev.drop_items = false;
    });
    r.hooks.explode.on(|inst, ev| {
        ev.yield_ = 0.0;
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
            PrimeTnt(i32, f64),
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
                        return Action::PrimeTnt(st.creeper.tnt_fuse_ticks, st.creeper.tnt_rise);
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
            Action::PrimeTnt(fuse, rise) => {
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
                // Primed TNT hops up a little with a random drift by itself.
                inst.spawn_tnt(
                    [pos.x as f64 + 0.5, pos.y as f64 + rise, pos.z as f64 + 0.5],
                    Some(player),
                    Some(fuse),
                );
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
            if ev.hand == 0 {
                hall::use_hotbar(inst, p);
            }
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
            crate::kits::eat_golden_head(inst, p, slot_idx);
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
                let [dx, dy, dz] = match ev.face {
                    0 => [0, -2, 0],
                    2 => [0, 0, -1],
                    3 => [0, 0, 1],
                    4 => [-1, 0, 0],
                    5 => [1, 0, 0],
                    _ => [0, 1, 0],
                };
                let id = inst.spawn_creeper([
                    f64::from(pos.x + dx) + 0.5,
                    f64::from(pos.y + dy),
                    f64::from(pos.z + dz) + 0.5,
                ]);
                let creeper = crate::content::get().creeper;
                let fuse = creeper.creeper_fuse_ticks.max(1) + creeper.creeper_fuse_offset_ticks.max(0);
                inst.prime_creeper(id, fuse, p);
            }
        }
    });

    r.hooks.death.on(|inst, ev| {
        let p = ev.player;
        ev.cancelled = true;
        ev.keep_inventory = true;
        ev.drops.clear();
        ev.message = None;
        cosmetics::on_kill(inst, ev.killer, p, cosmetics::KillLine::Silent);
        inst.resource_scope(|inst, st: &mut PvpArenaState| {
            if st.by_party_player.contains_key(&p) {
                st.eliminate(inst, p, ev.killer);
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
pub(crate) mod tests;
