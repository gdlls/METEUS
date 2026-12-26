//! One active pairing per leased cell. Membership outlives elimination in a league.
use super::*;
use mc_text::minimessage::Placeholder;
use platform_ui::lang::Messages;
use platform_ui::table::{self, Row};

pub const TEAM_RESULT_TICKS: u64 = 5 * 20;
pub const LEAGUE_GAP_TICKS: u64 = 7 * 20;

pub fn league_schedule(count: usize) -> Vec<[usize; 2]> {
    (0..count)
        .flat_map(|a| (a + 1..count).map(move |b| [a, b]))
        .collect()
}

pub fn league_teams(players: &[Uuid], size: usize) -> Option<Vec<Vec<Uuid>>> {
    let size = size.clamp(1, 8);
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

    fn announce(&self, inst: &Instance, text: String) {
        let c = Component::text(text);
        for p in self.members() {
            inst.send_message(p, &c);
        }
    }

    fn start(&mut self, inst: &mut Instance, st: &PvpArenaState) {
        let cell = &st.cells[self.cell_index];
        let kit = st.registry.get(&self.kit_id).expect("registered kit");
        self.alive.clear();
        self.hit_counts.fill(0);
        self.winner_team = None;
        self.state = FightState::Countdown;
        self.countdown_ticks = COUNTDOWN;
        let pair = self.current();
        self.announce(
            inst,
            format!(
                "{}경기 · {}팀 vs {}팀 · {}",
                self.match_index + 1,
                pair[0] + 1,
                pair[1] + 1,
                kit.display_name
            ),
        );
        for (side, idx) in pair.into_iter().enumerate() {
            let roster: Vec<_> = self.teams[idx]
                .iter()
                .copied()
                .filter(|p| !self.withdrawn.contains(p) && inst.is_alive(*p))
                .collect();
            for (slot, &p) in roster.iter().enumerate() {
                let spot = cell.party_team_spawn(side, slot, roster.len());
                inst.teleport(p, spot.pos(), Some((spot.yaw, 0.0)));
                if inst.position(p) != Some(spot.pos()) {
                    continue;
                }
                self.alive.insert(p);
                st.equip(inst, p, kit);
                show_countdown(inst, p, COUNTDOWN);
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
        self.resolve(inst, winner);
    }

    fn resolve(&mut self, inst: &mut Instance, winner: Option<usize>) {
        if !matches!(self.state, FightState::Fighting | FightState::Countdown) {
            return;
        }
        self.state = FightState::Result;
        self.winner_team = winner;
        self.countdown_ticks = if self.mode == BattleMode::League {
            LEAGUE_GAP_TICKS
        } else {
            TEAM_RESULT_TICKS
        };
        let (a, b) = (self.current()[0], self.current()[1]);
        let result = if let Some(w) = winner {
            self.team_scores[w] += 1;
            self.losses[if w == a { b } else { a }] += 1;
            cosmetics::on_win(inst, &self.teams[w]);
            format!("{}팀 승리!", w + 1)
        } else {
            "무승부".into()
        };
        let next = if self.match_index + 1 < self.schedule.len() {
            "다음 경기"
        } else {
            "로비 복귀"
        };
        self.announce(
            inst,
            format!("{result} · {}초 뒤 {next}", self.countdown_ticks / 20),
        );
        for p in self.members().filter(|&p| self.in_pair(p)) {
            protect_result(inst, p);
            let subtitle = if self.mode == BattleMode::League {
                format!("{}경기 종료", self.match_index + 1)
            } else {
                "팀전 종료".into()
            };
            let won = winner.map(|w| self.teams[w].contains(&p));
            let title = match won {
                Some(true) => "승리!",
                Some(false) => "패배",
                None => "무승부",
            };
            let subtitle = Component::text(subtitle).color(Named::Gray);
            result_title(inst, p, won, title, subtitle, false);
        }
    }

    fn eliminate(&mut self, inst: &mut Instance, p: Uuid) {
        if self.state != FightState::Fighting || !self.alive.remove(&p) {
            return;
        }
        protect_result(inst, p);
        inst.set_game_mode_of(p, 3);
        self.announce(inst, format!("{} 탈락", inst.player_name(p).unwrap_or("참가자")));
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
            boxing_score(
                inst,
                "우리팀",
                attacker,
                victim,
                self.hit_counts[a],
                self.hit_counts[b],
            );
            if self.hit_counts[a] >= BOXING_HIT_LIMIT {
                self.resolve(inst, Some(a));
            }
        }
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
                        inst.set_no_damage_ticks(p, 0);
                    }
                }
            }
            FightState::Fighting => {
                let cell = &st.cells[self.cell_index];
                let out: Vec<_> = self
                    .alive
                    .iter()
                    .copied()
                    .filter(|&p| {
                        !inst.is_alive(p)
                            || inst
                                .position(p)
                                .is_none_or(|pos| cell.out_of_bounds(pos, self.kit_id == "SUMO"))
                    })
                    .collect();
                for p in out {
                    self.eliminate(inst, p);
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
                            inst.set_game_mode_of(p, 0);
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
        let cell_index = self.alloc_cell(inst, &kit);
        let mut battle = PartyBattleSession {
            id,
            mode,
            kit_id: kit.id,
            teams,
            alive: HashSet::new(),
            withdrawn: HashSet::new(),
            cell_index,
            state: FightState::Countdown,
            countdown_ticks: COUNTDOWN,
            team_scores: vec![0; count],
            losses: vec![0; count],
            hit_counts: vec![0; count],
            winner_team: None,
            schedule: league_schedule(count),
            match_index: 0,
        };
        for p in roster {
            self.challenges.clear_player(p);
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

    pub(super) fn eliminate(&mut self, inst: &mut Instance, p: Uuid) {
        if let Some(&id) = self.by_party_player.get(&p)
            && let Some(b) = self.party_battles.get_mut(&id)
        {
            b.eliminate(inst, p);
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
                "1 | 2팀 |  12승 |   0패",
                "2 | 3팀 |   1승 |   2패",
                "2 | 4팀 |   1승 |   2패",
                "4 | 1팀 |   0승 |  13패",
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
