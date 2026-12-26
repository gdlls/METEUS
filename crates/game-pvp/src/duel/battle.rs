//! One active pairing per leased cell. Membership outlives elimination in a league.
use super::*;
use crate::content::{self, Battles};
use platform_ui::lang::Messages;
use platform_ui::table::{self, Row};

const TEAM_COLORS: [Named; MAX_PARTY_BATTLE_TEAMS] = [
    Named::Aqua,
    Named::Red,
    Named::Yellow,
    Named::Green,
    Named::LightPurple,
    Named::Gold,
    Named::Blue,
    Named::White,
];
/// Points of the drawn sumo ring.
const RING_POINTS: usize = 36;

fn settings() -> &'static Battles {
    &content::get().battles
}

/// "2팀" in the colour of the team.
fn team_name(inst: &Instance, team: usize) -> Placeholder {
    let number = [("team", Placeholder::Text((team + 1).to_string()))];
    let color = TEAM_COLORS[team % TEAM_COLORS.len()];
    Placeholder::Component(text(inst, "battle.team", &number).color(color))
}

/// Where a member of one of the two sides starts: rows of ten (five in sumo) on both sides of
/// the middle, never outside the field.
pub fn team_spawn(cell: &Cell, side: usize, slot: usize, size: usize, sumo: bool) -> SpawnLoc {
    let radius = f64::from(cell.radius);
    let [cx, cz] = cell.middle();
    let (per_row, col_step, row_step, offset) = if sumo {
        (5, 1.5, 1.5, (radius * 0.25).clamp(2.0, 4.0))
    } else {
        (10, 1.8, 2.5, (radius * 0.5).min(16.0))
    };
    let (row, col) = (slot / per_row, slot % per_row);
    let in_row = size.saturating_sub(row * per_row).clamp(1, per_row);
    let dx = (col as f64 - (in_row - 1) as f64 / 2.0) * col_step;
    let dz = offset + row as f64 * row_step;
    let dz = if side == 0 { -dz } else { dz };
    let scale = ((radius - 2.0).max(2.0) / dx.hypot(dz)).min(1.0);
    SpawnLoc {
        x: cx + dx * scale,
        y: cell.spawn1.y,
        z: cz + dz * scale,
        yaw: if side == 0 { 0.0 } else { 180.0 },
    }
}

/// The ring a sumo battle is fought in: larger with larger teams, within the field.
fn sumo_ring(cell: &Cell, largest_team: usize) -> f64 {
    (8.0 + largest_team as f64 * 1.2)
        .max(10.0)
        .min(f64::from(cell.radius) * 0.5)
}

pub fn league_schedule(count: usize) -> Vec<[usize; 2]> {
    (0..count)
        .flat_map(|a| (a + 1..count).map(move |b| [a, b]))
        .collect()
}

pub fn league_teams(players: &[Uuid], size: usize) -> Option<Vec<Vec<Uuid>>> {
    let size = size.clamp(1, settings().max_team_size);
    let count = players.len().div_ceil(size);
    if !(2..=MAX_PARTY_BATTLE_TEAMS).contains(&count) {
        return None;
    }
    Some(players.chunks(size).map(<[Uuid]>::to_vec).collect())
}

#[derive(Clone, Debug)]
pub struct PartyBattleSession {
    pub id: u64,
    pub mode: BattleMode,
    pub kit_id: String,
    pub teams: Vec<Vec<Uuid>>,
    pub alive: HashSet<Uuid>,
    pub withdrawn: HashSet<Uuid>,
    pub cell_index: usize,
    pub state: FightState,
    pub countdown_ticks: u64,
    /// Ticks the current match has been fought.
    fought_ticks: u64,
    pub team_scores: Vec<i32>,
    pub losses: Vec<i32>,
    pub hit_counts: Vec<i32>,
    pub winner_team: Option<usize>,
    pub schedule: Vec<[usize; 2]>,
    pub match_index: usize,
}

impl PartyBattleSession {
    pub fn team_of(&self, p: Uuid) -> Option<usize> {
        self.teams.iter().position(|team| team.contains(&p))
    }

    pub fn current(&self) -> [usize; 2] {
        self.schedule[self.match_index]
    }

    pub fn in_pair(&self, p: Uuid) -> bool {
        !self.withdrawn.contains(&p) && self.team_of(p).is_some_and(|i| self.current().contains(&i))
    }

    pub fn fighting(&self, p: Uuid) -> bool {
        self.state == FightState::Fighting && self.alive.contains(&p)
    }

    pub fn ranking(&self) -> Vec<usize> {
        let mut order: Vec<_> = (0..self.teams.len()).collect();
        order.sort_by_key(|&i| (std::cmp::Reverse(self.team_scores[i]), self.losses[i], i));
        order
    }

    /// Every team with its place, wins and losses, best first.
    fn table(&self, messages: &Messages) -> Vec<(usize, Row)> {
        let order = self.ranking();
        let results: Vec<_> = order
            .iter()
            .map(|&i| (self.team_scores[i], self.losses[i]))
            .collect();
        order
            .iter()
            .zip(table::places(&results))
            .zip(&results)
            .map(|((&team, place), (wins, losses))| {
                let row = Row::new(place, format!("{}팀", team + 1))
                    .value(messages, format!("{wins}승"))
                    .value(messages, format!("{losses}패"));
                (team, row)
            })
            .collect()
    }

    pub fn champions(&self) -> Vec<usize> {
        let mut order = self.ranking();
        if let Some(&first) = order.first() {
            order.retain(|&i| {
                self.team_scores[i] == self.team_scores[first] && self.losses[i] == self.losses[first]
            });
        }
        order
    }

    pub fn status(&self, p: Uuid) -> &'static str {
        if self.withdrawn.contains(&p) {
            return "이탈";
        }
        if !self.in_pair(p) {
            return "대기";
        }
        match self.state {
            FightState::Countdown => "준비",
            FightState::Fighting if self.alive.contains(&p) => "생존",
            FightState::Fighting => "탈락",
            FightState::Result | FightState::Ended => "결과",
        }
    }

    fn members(&self) -> impl Iterator<Item = Uuid> + '_ {
        self.teams
            .iter()
            .flatten()
            .copied()
            .filter(|id| !self.withdrawn.contains(id))
    }

    fn announce(&self, inst: &Instance, text: &Component) {
        for p in self.members() {
            inst.send_message(p, text);
        }
    }

    fn is_sumo(&self) -> bool {
        self.kit_id == "SUMO"
    }

    fn start(&mut self, inst: &mut Instance, st: &PvpArenaState) {
        let cell = &st.cells[self.cell_index];
        let Some(kit) = st.registry.get(&self.kit_id) else {
            return;
        };
        self.alive.clear();
        self.hit_counts.fill(0);
        self.winner_team = None;
        self.state = FightState::Countdown;
        self.countdown_ticks = settings().countdown_seconds * 20;
        self.fought_ticks = 0;
        let pair = self.current();
        let rosters = pair.map(|team| -> Vec<Uuid> {
            self.teams[team]
                .iter()
                .copied()
                .filter(|p| !self.withdrawn.contains(p) && inst.is_alive(*p))
                .collect()
        });
        // Nobody showed up on one side: the other wins without a fight.
        if rosters.iter().any(Vec::is_empty) {
            let winner = (0..2)
                .find(|&side| !rosters[side].is_empty())
                .map(|side| pair[side]);
            self.resolve(inst, winner, true);
            return;
        }
        let line = text(
            inst,
            "battle.match",
            &[
                ("n", Placeholder::Text((self.match_index + 1).to_string())),
                ("left", team_name(inst, pair[0])),
                ("right", team_name(inst, pair[1])),
                ("kit", Placeholder::text(&kit.display_name)),
            ],
        );
        self.announce(inst, &line);
        for (side, roster) in rosters.iter().enumerate() {
            for (slot, &p) in roster.iter().enumerate() {
                let spot = team_spawn(cell, side, slot, roster.len(), self.is_sumo());
                inst.teleport(p, spot.pos(), Some((spot.yaw, 0.0)));
                if inst.position(p) != Some(spot.pos()) {
                    continue;
                }
                self.alive.insert(p);
                st.equip(inst, p, kit);
                show_countdown(inst, p, self.countdown_ticks);
            }
        }
        self.resolve_if_empty(inst);
    }

    fn resolve_if_empty(&mut self, inst: &mut Instance) {
        if !matches!(self.state, FightState::Fighting | FightState::Countdown) {
            return;
        }
        let pair = self.current();
        let survives = pair.map(|t| self.teams[t].iter().any(|u| self.alive.contains(u)));
        let winner = match survives {
            [true, true] => return,
            [false, false] => None,
            [true, false] => Some(pair[0]),
            [false, true] => Some(pair[1]),
        };
        self.resolve(inst, winner, false);
    }

    fn resolve(&mut self, inst: &mut Instance, winner: Option<usize>, walkover: bool) {
        if !matches!(self.state, FightState::Fighting | FightState::Countdown) {
            return;
        }
        self.state = FightState::Result;
        self.winner_team = winner;
        let seconds = if self.mode == BattleMode::League {
            settings().league_gap_seconds
        } else {
            settings().result_seconds
        };
        self.countdown_ticks = seconds * 20;
        let next = if self.match_index + 1 < self.schedule.len() {
            "battle.next"
        } else {
            "battle.lobby"
        };
        let mut args = vec![
            ("seconds", Placeholder::Text(seconds.to_string())),
            ("next", Placeholder::Component(text(inst, next, &[]))),
        ];
        let key = if let Some(w) = winner {
            let [a, b] = self.current();
            self.team_scores[w] += 1;
            self.losses[if w == a { b } else { a }] += 1;
            if !walkover {
                cosmetics::on_win(inst, &self.teams[w]);
            }
            args.push(("winner", team_name(inst, w)));
            if walkover { "battle.walkover" } else { "battle.won" }
        } else {
            "battle.draw"
        };
        self.announce(inst, &text(inst, key, &args));
        let subtitle = if self.mode == BattleMode::League {
            let n = Placeholder::Text((self.match_index + 1).to_string());
            text(inst, "battle.match-end", &[("n", n)])
        } else {
            text(inst, "battle.end", &[])
        };
        let shown: Vec<Uuid> = self.members().filter(|&p| self.in_pair(p)).collect();
        for p in shown {
            protect_result(inst, p);
            let won = winner.map(|w| self.teams[w].contains(&p));
            let title = match won {
                Some(true) => "result.won",
                Some(false) => "result.lost",
                None => "result.draw",
            };
            let title = text(inst, title, &[]);
            if let Some(mut hud) = inst.hud(p) {
                hud.title(&title, &subtitle, (0, 24, 8));
            }
            result_sound(inst, p, won == Some(true), 0.8, 1.0);
        }
    }

    /// Out of this match: they watch the rest from above the middle.
    fn eliminate(&mut self, inst: &mut Instance, p: Uuid, killer: Option<Uuid>, middle: [f64; 3]) {
        if self.state != FightState::Fighting || !self.alive.remove(&p) {
            return;
        }
        defeat_effects(inst, p);
        let line = kill_line(inst, killer, p, None);
        self.announce(inst, &line);
        protect_result(inst, p);
        inst.set_game_mode_of(p, 3);
        inst.teleport(p, middle, None);
    }

    pub(super) fn hit(&mut self, inst: &mut Instance, attacker: Uuid, victim: Uuid) {
        let (Some(a), Some(b)) = (self.team_of(attacker), self.team_of(victim)) else {
            return;
        };
        if a == b || !self.fighting(attacker) || !self.fighting(victim) {
            return;
        }
        self.hit_counts[a] += 1;
        if self.kit_id == "BOXING" {
            let (mine, theirs) = (self.hit_counts[a], self.hit_counts[b]);
            boxing_score(inst, "boxing.team-bar", attacker, victim, mine, theirs);
            if mine >= BOXING_HIT_LIMIT {
                self.resolve(inst, Some(a), false);
            }
        }
    }

    /// The time is over: more players left win, as many are a draw.
    fn time_up(&mut self, inst: &mut Instance) {
        let pair = self.current();
        let left = pair.map(|t| self.teams[t].iter().filter(|p| self.alive.contains(p)).count());
        if left.contains(&0) {
            return;
        }
        self.announce(inst, &text(inst, "battle.timeout", &[]));
        let winner = match left[0].cmp(&left[1]) {
            std::cmp::Ordering::Greater => Some(pair[0]),
            std::cmp::Ordering::Less => Some(pair[1]),
            std::cmp::Ordering::Equal => None,
        };
        self.resolve(inst, winner, false);
    }

    fn finish(&mut self, inst: &mut Instance, st: &mut PvpArenaState) {
        self.state = FightState::Ended;
        if self.mode == BattleMode::League {
            let champions = self.champions();
            let title = if champions.len() > 1 {
                "공동 우승"
            } else {
                "우승"
            };
            let names: Vec<String> = champions.iter().map(|t| format!("{}팀", t + 1)).collect();
            let messages = crate::network::context(inst).messages.clone();
            let head = messages.parse(
                "<aqua><bold>리그전 결과</bold></aqua>\n<gold><bold><title></bold></gold> <arrow> <yellow><teams>",
                &[
                    ("title", Placeholder::text(title)),
                    ("teams", Placeholder::Text(names.join(", "))),
                ],
            );
            let rows = self.table(&messages);
            for p in self.members() {
                let own = self.team_of(p);
                let rows: Vec<Row> = rows
                    .iter()
                    .map(|(team, row)| row.clone().mine(own == Some(*team)))
                    .collect();
                inst.send_message(
                    p,
                    &table::result(&messages, vec![head.clone()], &rows, rows.len()),
                );
            }
        }
        for p in self.members() {
            if st.by_party_player.get(&p) == Some(&self.id) {
                st.by_party_player.remove(&p);
                st.return_player(inst, p, ReturnTo::Lobby);
            }
        }
        st.cells[self.cell_index].occupied = false;
    }

    fn tick(&mut self, inst: &mut Instance, st: &mut PvpArenaState) {
        match self.state {
            FightState::Countdown => {
                self.countdown_ticks = self.countdown_ticks.saturating_sub(1);
                for &p in &self.alive {
                    show_countdown(inst, p, self.countdown_ticks);
                }
                if self.countdown_ticks == 0 {
                    self.state = FightState::Fighting;
                    for &p in &self.alive {
                        show_start(inst, p, false);
                        inst.set_velocity(p, [0.0; 3]);
                        inst.set_no_damage_ticks(p, 0);
                    }
                }
            }
            FightState::Fighting => {
                self.fought_ticks += 1;
                let cell = &st.cells[self.cell_index];
                let ring = self.is_sumo().then(|| {
                    let largest = self.current().map(|t| self.teams[t].len()).into_iter().max();
                    sumo_ring(cell, largest.unwrap_or(1))
                });
                if let Some(ring) = ring
                    && self.fought_ticks.is_multiple_of(5)
                {
                    cell.draw_ring(inst, ring);
                }
                let out: Vec<_> = self
                    .alive
                    .iter()
                    .copied()
                    .filter(|&p| {
                        !inst.is_alive(p) || inst.position(p).is_none_or(|pos| cell.out_of_battle(pos, ring))
                    })
                    .collect();
                let middle = cell.above_middle();
                for p in out {
                    self.eliminate(inst, p, None, middle);
                }
                if self.fought_ticks >= settings().match_timeout_seconds * 20 {
                    self.time_up(inst);
                }
                self.resolve_if_empty(inst);
            }
            FightState::Result => {
                self.countdown_ticks = self.countdown_ticks.saturating_sub(1);
                if self.countdown_ticks > 0 {
                    return;
                }
                st.cells[self.cell_index].rollback(inst);
                if self.match_index + 1 < self.schedule.len() && self.members().next().is_some() {
                    // Returning to the waiting area is not a withdrawal. A withdrawn or
                    // subsequently re-queued player must never be touched by the old session.
                    for p in self.members().filter(|&p| self.in_pair(p)) {
                        if st.by_party_player.get(&p) == Some(&self.id) {
                            st.enter_hall(inst, p);
                            inst.teleport(p, st.hub_center.pos(), Some((st.hub_center.yaw, 0.0)));
                        }
                    }
                    self.match_index += 1;
                    self.start(inst, st);
                } else {
                    self.finish(inst, st);
                }
            }
            FightState::Ended => {}
        }
    }
}

impl Cell {
    fn middle(&self) -> [f64; 2] {
        // A tank is an even number of blocks across.
        let half = if self.underwater { 0.0 } else { 0.5 };
        [f64::from(self.center_x) + half, f64::from(self.center_z) + half]
    }

    fn above_middle(&self) -> [f64; 3] {
        let [x, z] = self.middle();
        [x, f64::from(self.floor_y + 9), z]
    }

    /// Whether a fighter of a battle left the sumo ring or the field.
    fn out_of_battle(&self, [x, y, z]: [f64; 3], ring: Option<f64>) -> bool {
        let [cx, cz] = self.middle();
        let (dx, dz) = ((x - cx).abs(), (z - cz).abs());
        let floor = f64::from(self.floor_y);
        if let Some(ring) = ring {
            return y < floor - 0.5 || dx.hypot(dz) > ring;
        }
        let away = if self.shape == ArenaShape::Circle {
            dx.hypot(dz)
        } else {
            dx.max(dz)
        };
        y < floor - 12.0 || away > f64::from(self.radius) + 6.0
    }

    fn draw_ring(&self, inst: &mut Instance, radius: f64) {
        let [cx, cz] = self.middle();
        for i in 0..RING_POINTS {
            let angle = std::f64::consts::TAU * i as f64 / RING_POINTS as f64;
            let at = [
                cx + angle.cos() * radius,
                f64::from(self.floor_y) + 1.15,
                cz + angle.sin() * radius,
            ];
            inst.spawn_particle(at, "minecraft:end_rod", [0.0; 3], 0.0, 1, false);
        }
    }
}

/// Tells a fighter of a battle why a hit on this player does nothing.
pub(super) fn refuse_hit(inst: &mut Instance, attacker: Uuid, victim: Uuid) {
    let refused = inst.resource::<PvpArenaState>().is_some_and(|st| {
        st.battle(attacker).is_some_and(|b| b.fighting(attacker))
            && st.by_party_player.get(&attacker) == st.by_party_player.get(&victim)
    });
    if refused {
        let line = text(inst, "battle.own-team", &[]);
        if let Some(mut hud) = inst.hud(attacker) {
            hud.action_bar(&line);
        }
    }
}

impl PvpArenaState {
    pub fn start_party_battle(
        &mut self,
        inst: &mut Instance,
        mode: BattleMode,
        kit_id: &str,
        teams: Vec<Vec<Uuid>>,
    ) -> Option<u64> {
        let count = teams.len();
        if !(2..=MAX_PARTY_BATTLE_TEAMS).contains(&count)
            || (mode != BattleMode::League && count != 2)
            || teams.iter().any(Vec::is_empty)
        {
            return None;
        }
        let kit = self.registry.find(kit_id)?.clone();
        let mut roster = HashSet::new();
        if teams
            .iter()
            .flatten()
            .any(|&p| !self.available(p) || !inst.is_alive(p) || !roster.insert(p))
        {
            return None;
        }
        let id = self.next_id;
        self.next_id += 1;
        // Every kit but the one of the water fights on the same round field.
        let field = if kit.underwater {
            kit.clone()
        } else {
            KitDef {
                id: "PARTY_BATTLE".into(),
                arena_shape: ArenaShape::Circle,
                isolation_radius: settings().arena_radius,
                barrier_enabled: true,
                floor_y: 1,
                floor_thickness: 3,
                ..kit.clone()
            }
        };
        let cell_index = self.alloc_cell(inst, &field);
        let mut battle = PartyBattleSession {
            id,
            mode,
            kit_id: kit.id,
            teams,
            alive: HashSet::new(),
            withdrawn: HashSet::new(),
            cell_index,
            state: FightState::Countdown,
            countdown_ticks: 0,
            fought_ticks: 0,
            team_scores: vec![0; count],
            losses: vec![0; count],
            hit_counts: vec![0; count],
            winner_team: None,
            schedule: league_schedule(count),
            match_index: 0,
        };
        for p in roster {
            self.practice_hits.remove(&p);
            self.returns.remove(&p);
            self.by_party_player.insert(p, id);
        }
        battle.start(inst, self);
        self.party_battles.insert(id, battle);
        self.sync_visibility(inst);
        Some(id)
    }

    pub fn battle(&self, p: Uuid) -> Option<&PartyBattleSession> {
        self.party_battles.get(self.by_party_player.get(&p)?)
    }

    pub fn withdraw(&mut self, inst: &mut Instance, p: Uuid, return_to_lobby: bool) -> bool {
        let Some(id) = self.by_party_player.remove(&p) else {
            return false;
        };
        let Some(b) = self.party_battles.get_mut(&id) else {
            return false;
        };
        b.withdrawn.insert(p);
        b.alive.remove(&p);
        b.resolve_if_empty(inst);
        inst.set_game_mode_of(p, 0);
        if return_to_lobby {
            self.return_player(inst, p, ReturnTo::Lobby);
        }
        self.sync_visibility(inst);
        true
    }

    pub(super) fn eliminate(&mut self, inst: &mut Instance, p: Uuid, killer: Option<Uuid>) {
        if let Some(&id) = self.by_party_player.get(&p)
            && let Some(b) = self.party_battles.get_mut(&id)
        {
            let middle = self.cells[b.cell_index].above_middle();
            b.eliminate(inst, p, killer, middle);
            b.resolve_if_empty(inst);
            self.sync_visibility(inst);
        }
    }

    pub(super) fn tick_battles(&mut self, inst: &mut Instance) {
        if self.party_battles.is_empty() {
            return;
        }
        let mut visibility = false;
        for (id, mut b) in std::mem::take(&mut self.party_battles) {
            let phase = (b.state, b.alive.len());
            b.tick(inst, self);
            visibility |= (b.state, b.alive.len()) != phase;
            if b.state != FightState::Ended {
                self.party_battles.insert(id, b);
            }
        }
        if visibility {
            self.sync_visibility(inst);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_league_table_is_sorted_and_lined_up() {
        let lang = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content/lang");
        let messages = Messages::load_dir(&lang).unwrap();
        let battle = PartyBattleSession {
            id: 1,
            mode: BattleMode::League,
            kit_id: "SWORD".into(),
            teams: vec![Vec::new(); 4],
            alive: HashSet::new(),
            withdrawn: HashSet::new(),
            cell_index: 0,
            state: FightState::Ended,
            countdown_ticks: 0,
            fought_ticks: 0,
            team_scores: vec![0, 12, 1, 1],
            losses: vec![13, 0, 2, 2],
            hit_counts: vec![0; 4],
            winner_team: None,
            schedule: league_schedule(4),
            match_index: 0,
        };
        let rows: Vec<Row> = battle.table(&messages).into_iter().map(|(_, row)| row).collect();
        let text = table::result(&messages, Vec::new(), &rows, rows.len());
        let lines = mc_text::layout::split_lines(&text);
        let lines: Vec<_> = lines.iter().filter(|l| l.plain().contains('|')).collect();
        let plain: Vec<String> = lines.iter().map(|l| l.plain().trim().to_owned()).collect();
        println!("{}", plain.join("\n"));
        assert_eq!(
            plain,
            [
                "1. | 2팀 |  12승 |   0패",
                "2. | 3팀 |   1승 |   2패",
                "2. | 4팀 |   1승 |   2패",
                "4. | 1팀 |   0승 |  13패",
            ]
        );
        for l in &lines {
            assert_eq!(
                mc_text::layout::stops(l, '|'),
                mc_text::layout::stops(lines[0], '|')
            );
        }
    }
}
