//! Per-server PvP coordinator. Commands only reserve players. Simulation ticks perform
//! transfers and start a match exactly once after every participant has arrived.
use crate::duel::{BattleMode, DuelSettings, FightSession, PvpArenaState, league_teams};
use crate::kits::{KitLayouts, KitRegistry};
use crate::ranked::{AntiAbuseTracker, Frozen, QueueTicket, RankedService, Tier, normalize_kit};
use mc_text::Component;
use mc_text::minimessage::Placeholder;
use meteus_hub::runtime::{SharedHub, now_ms};
use meteus_hub::{
    HubService,
    social::{Outcome, allowed},
};
use meteus_sim::hooks::{LeaveReason, Priority, Registry};
use meteus_sim::instance::Instance;
use parking_lot::Mutex;
use platform_db::economy::CounterOp;
use platform_ui::lang::Messages;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, OnceLock};
use uuid::Uuid;

#[derive(Clone, Default, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Stats {
    pub kills: u64,
    pub deaths: u64,
    pub streak: u64,
    pub best_streak: u64,
    pub day: String,
    pub month: String,
    pub today: [u64; 2],
    pub monthly: [u64; 2],
    /// The overall rating's tier state and peak ([`RankedService::overall`]).
    pub overall: crate::ranked::OverallState,
    /// The chosen `VANILLA` preset, from 0.
    pub vanilla_active: usize,
    /// Rounds to win the player last chose for a duel; 0 is the default of one.
    pub duel_goal: i32,
}

impl Stats {
    pub fn rollover(&mut self, now: i64) {
        let date = platform_ui::display::seoul_date_string(now);
        if self.day != date {
            self.today = [0, 0];
            self.day = date.clone();
        }
        if !date.starts_with(&self.month) || self.month.is_empty() {
            self.monthly = [0, 0];
            self.month = date[..7].into();
        }
    }
    fn record(&mut self, kill: bool, now: i64) {
        self.rollover(now);
        let i = usize::from(!kill);
        self.today[i] += 1;
        self.monthly[i] += 1;
        if kill {
            self.kills += 1;
            self.streak += 1;
            self.best_streak = self.best_streak.max(self.streak);
        } else {
            self.deaths += 1;
            self.streak = 0;
        }
    }
}

#[derive(Clone, Debug)]
pub struct MatchRecord {
    pub winner: Uuid,
    pub loser: Uuid,
    pub kit: String,
    pub score: [i32; 2],
    pub ranked: bool,
    pub at: i64,
}

#[derive(Clone, Debug)]
pub enum Plan {
    Duel {
        a: Uuid,
        b: Uuid,
        settings: DuelSettings,
        ranked: bool,
    },
    Team {
        mode: BattleMode,
        kit: String,
        teams: Vec<Vec<Uuid>>,
    },
}

impl Plan {
    pub fn members(&self) -> Vec<Uuid> {
        match self {
            Self::Duel { a, b, .. } => vec![*a, *b],
            Self::Team { teams, .. } => teams.iter().flatten().copied().collect(),
        }
    }
}

#[derive(Clone, Debug)]
struct Transfer {
    expires: i64,
    plan: Plan,
    members: Vec<Uuid>,
    sent: HashSet<Uuid>,
    /// Members who disconnected or left the PvP hubs while the match was being set up.
    quitters: HashSet<Uuid>,
}

/// Something a player sees or hears, wherever in the PvP hubs they are by then.
#[derive(Clone, Debug)]
pub(crate) enum Cue {
    Bar(Component),
    Title {
        title: Box<Component>,
        subtitle: Box<Component>,
        ticks: (i32, i32, i32),
    },
    Sound(&'static str, f32, f32),
}

#[derive(Clone, Debug)]
struct Invitation<T> {
    sender: Uuid,
    target: Uuid,
    expires: i64,
    payload: T,
}

#[derive(Clone, Debug)]
struct PartyRequest {
    from: Uuid,
    to: Uuid,
    kit: String,
}

#[derive(Default)]
pub struct PvpNetwork {
    pub kits: KitRegistry,
    pub ranked: RankedService,
    pub stats: HashMap<Uuid, Stats>,
    pub layouts: HashMap<Uuid, KitLayouts>,
    /// `VANILLA` presets by index.
    pub vanilla: HashMap<Uuid, std::collections::BTreeMap<usize, crate::vanilla::Preset>>,
    pub invalid_layouts: HashSet<Uuid>,
    pub selected: HashMap<Uuid, String>,
    pub history: Vec<MatchRecord>,
    pub busy: HashSet<Uuid>,
    /// Everyone in the PvP arenas and how their name is shown ([`crate::hud`]).
    pub(crate) present: HashMap<Uuid, mc_text::Component>,
    reserved: HashSet<Uuid>,
    transfers: Vec<Transfer>,
    duels: Vec<Invitation<DuelSettings>>,
    versus: Vec<Invitation<PartyRequest>>,
    dodge_until: HashMap<Uuid, i64>,
    cues: HashMap<Uuid, Vec<Cue>>,
    pings: HashMap<Uuid, i32>,
    /// When the free-for-all world is rebuilt (Unix ms).
    uhc_reset_at: i64,
    seats_refreshed: i64,
    pub(crate) last_calibration: Option<i64>,
    pub(crate) kill_log: crate::store::KillLog,
    /// Last known names, so boards and history can show players who are offline.
    pub(crate) names: HashMap<Uuid, String>,
    pub(crate) writer: Option<platform_db::Writer>,
    /// The rules gate is on: players who have not agreed cannot be pulled into a match.
    pub(crate) rules_required: bool,
    /// Players in a ranked match right now.
    pub(crate) in_ranked: usize,
    /// Counts changes to `kits`, so that every instance knows when to copy them.
    pub(crate) kits_version: u64,
}

#[derive(Clone)]
pub struct Context {
    pub hub: Arc<SharedHub>,
    pub game: Arc<Mutex<PvpNetwork>>,
    pub messages: Arc<Messages>,
    local: bool,
}

pub fn register(services: &mut meteus_sim::Services) {
    services.insert(Arc::new(Mutex::new(PvpNetwork::default())));
}

/// [`register`] with the ratings, statistics and layouts of the previous run.
pub fn register_with(
    services: &mut meteus_sim::Services,
    data: platform_db::pvp::PvpData,
    writer: platform_db::Writer,
) {
    let mut game = PvpNetwork::default();
    game.restore(data, writer, now_ms());
    services.insert(Arc::new(Mutex::new(game)));
}

pub fn context(inst: &Instance) -> Context {
    inst.resource::<Context>().expect("PvP context").clone()
}

pub(crate) fn init(inst: &mut Instance) {
    let shared = inst.service::<SharedHub>();
    let local = shared.is_none();
    let hub = shared.unwrap_or_else(|| {
        static MESSAGES: OnceLock<Arc<Messages>> = OnceLock::new();
        let msgs = MESSAGES.get_or_init(|| {
            Arc::new(Messages::load_dir(&crate::content::dir().join("lang")).expect("PvP language"))
        });
        Arc::new(Mutex::new(HubService::new(msgs.clone())))
    });
    let messages = hub.lock().messages.clone();
    let game = inst.service::<Mutex<PvpNetwork>>().unwrap_or_default();
    if !local && crate::content::get().rules.enabled {
        game.lock().rules_required = true;
    }
    inst.insert_resource(Context {
        hub,
        game,
        messages,
        local,
    });
    inst.insert_resource(crate::menus::MenuState::default());
    inst.insert_resource(crate::hud::HudState::default());
}

/// Why the player cannot do something now, in their words: `action` is what they tried, like
/// "킷을 변경할".
pub fn restriction(inst: &Instance, p: Uuid, action: &str, spectating_allowed: bool) -> Option<String> {
    if crate::lobby::needs_rules(inst, p) {
        return Some("먼저 서버 규칙에 동의해 주세요. (/동의)".to_owned());
    }
    let arena = inst.resource::<PvpArenaState>();
    if arena.is_some_and(|st| st.by_party_player.contains_key(&p)) {
        return Some(format!(
            "팀전 중에는 {action} 수 없습니다. 팀전이 끝난 뒤 다시 시도하세요."
        ));
    }
    if crate::arena::tag_time(inst, p) > 0 {
        return Some(format!(
            "전투 태그가 걸려 있어 {action} 수 없습니다. 전투가 끝난 뒤 다시 시도하세요."
        ));
    }
    if arena.is_some_and(|st| st.by_player.contains_key(&p) || st.in_result(p)) {
        return Some(format!(
            "1v1 전투 중에는 {action} 수 없습니다. 경기가 끝난 뒤 다시 시도하세요."
        ));
    }
    if spectating_allowed {
        return None;
    }
    if arena.is_some_and(|st| st.spectators.contains(&p)) {
        return Some(format!(
            "관전 중에는 {action} 수 없습니다. /관전 으로 관전을 먼저 종료하세요."
        ));
    }
    // Wandering off now would cancel the match and, if it is ranked, count as a dodge.
    let matched = inst
        .resource::<Context>()
        .is_some_and(|c| c.game.lock().reserved(p));
    matched.then(|| format!("매칭된 경기가 곧 시작되어 {action} 수 없습니다."))
}

/// [`restriction`] of editing a kit, which the fighting worlds do not allow either.
pub fn customize_restriction(inst: &Instance, p: Uuid) -> Option<String> {
    const ACTION: &str = "킷을 편집할";
    restriction(inst, p, ACTION, true).or_else(|| {
        let place = match inst.name() {
            "pvp_uhc" => "난투장에서는",
            "pvp_pot" => "POT 아레나에서는",
            "pvp_underwater" => "수중전에서는",
            _ => return None,
        };
        Some(format!(
            "{place} {ACTION} 수 없습니다. 연습장이나 로비에서 편집하세요."
        ))
    })
}

pub fn action_restriction(inst: &Instance, p: Uuid, editing: bool) -> Option<&'static str> {
    if crate::lobby::needs_rules(inst, p) {
        return Some("먼저 서버 규칙에 동의해 주세요. (/동의)");
    }
    if crate::arena::tag_time(inst, p) > 0 {
        return Some("전투 중에는 이 작업을 할 수 없습니다.");
    }
    if editing && matches!(inst.name(), "pvp_uhc" | "pvp_pot" | "pvp_underwater") {
        return Some("킷 편집은 로비나 연습장에서만 할 수 있습니다.");
    }
    // Wandering off now would cancel the match and, if it is ranked, count as a dodge.
    if !editing
        && inst
            .resource::<Context>()
            .is_some_and(|c| c.game.lock().reserved(p))
    {
        return Some("매칭된 경기가 곧 시작됩니다.");
    }
    if let Some(st) = inst.resource::<PvpArenaState>() {
        if st.by_party_player.contains_key(&p) {
            return Some("팀전이 진행 중입니다. 팀전 메뉴에서 이탈할 수 있습니다.");
        }
        if st.by_player.contains_key(&p) {
            return Some("대전이 진행 중입니다.");
        }
        if st.in_result(p) {
            return Some("경기 결과를 확인한 뒤 다시 시도해 주세요.");
        }
        if !editing && st.spectators.contains(&p) {
            return Some("관전을 종료한 뒤 다시 시도해 주세요.");
        }
    }
    None
}

/// Whether two players are in one party that keeps its members from hurting each other.
pub(crate) fn same_party(inst: &Instance, a: Uuid, b: Uuid) -> bool {
    let ctx = context(inst);
    let hub = ctx.hub.lock();
    hub.parties
        .party_of(a)
        .is_some_and(|party| !party.friendly_fire && party.members.contains(&b))
}

/// The language file of the PvP menus, commands and ranked messages.
pub(crate) const TEXTS: &str = "pvpui";

/// `1분 5초`, `45초`.
pub fn format_seconds(seconds: i64) -> String {
    let s = seconds.max(0);
    if s >= 60 {
        format!("{}분 {}초", s / 60, s % 60)
    } else {
        format!("{s}초")
    }
}

pub fn kit_for_ranked(id: &str) -> &str {
    if id == "POT" { "DPOT" } else { id }
}

impl PvpNetwork {
    pub fn tier(&self, p: Uuid, kit: &str) -> Tier {
        self.ranked.kit_view(p, kit, now_ms()).tier
    }
    /// Players waiting for or playing a ranked match.
    pub fn ranked_players(&self) -> usize {
        self.ranked.queue.len() + self.in_ranked
    }
    pub fn reserved(&self, p: Uuid) -> bool {
        self.reserved.contains(&p)
    }
    pub fn available(&self, h: &HubService, p: Uuid) -> bool {
        h.snapshot
            .read()
            .players
            .get(&p)
            .is_some_and(|who| matches!(who.instance.as_str(), "pvp_lobby" | "pvp_ffa"))
            && !self.busy.contains(&p)
            && !self.reserved(p)
            && !self.ranked.queue.contains(p)
            && (!self.rules_required || h.profile(p).is_some_and(|prof| prof.rules_agreed_at_ms.is_some()))
    }

    /// A player with PvP records by name, online or not.
    pub fn known_id(&self, name: &str) -> Option<Uuid> {
        self.names
            .iter()
            .find(|(_, n)| n.eq_ignore_ascii_case(name))
            .map(|(&id, _)| id)
    }

    /// A display name that also works for players who have not joined since the last restart.
    pub fn name(&self, h: &HubService, p: Uuid) -> String {
        h.profile(p)
            .map(|prof| prof.name.as_str())
            .filter(|n| !n.is_empty())
            .or_else(|| self.names.get(&p).map(String::as_str))
            .unwrap_or_else(|| h.name(p))
            .to_owned()
    }

    pub fn can_duel(&self, h: &HubService, a: Uuid, b: Uuid) -> bool {
        a != b
            && self.available(h, a)
            && self.available(h, b)
            && !h.friends.blocked_either_way(a, b)
            && h.profile(b)
                .is_some_and(|prof| allowed(prof.settings.duel_requests, h.friends.are_friends(a, b)))
    }

    pub fn eligible(&self, h: &HubService, leader: Uuid) -> Vec<Uuid> {
        h.parties
            .party_of(leader)
            .filter(|g| g.leader == leader)
            .map_or_else(Vec::new, |party| {
                party
                    .members
                    .iter()
                    .copied()
                    .filter(|&p| self.available(h, p) && !h.friends.blocked_either_way(p, leader))
                    .collect()
            })
    }

    /// Why `a` cannot challenge `b` to a duel now.
    pub fn duel_refusal(&self, h: &HubService, a: Uuid, b: Uuid) -> Option<&'static str> {
        let snap = h.snapshot.read();
        let (Some(_), Some(there)) = (snap.players.get(&a), snap.players.get(&b)) else {
            return Some("상대방이 오프라인 상태가 되었습니다.");
        };
        let fights = |p| self.busy.contains(&p) || self.reserved(p);
        if a == b {
            Some("자기 자신에게는 대결을 신청할 수 없습니다.")
        } else if h.friends.blocked_either_way(a, b) {
            Some("차단 관계인 플레이어에게는 대결을 신청할 수 없습니다.")
        } else if !self.available(h, a) {
            Some("현재 모드나 전투 태그 상태에서는 대결을 신청할 수 없습니다.")
        } else if there.instance.starts_with("pvp_") && fights(b) {
            Some("상대방이 현재 전투 중이거나 관전 중입니다.")
        } else if !self.available(h, b) {
            Some("상대방이 지금은 대결할 수 없는 상태입니다.")
        } else if !self.can_duel(h, a, b) {
            Some("상대방이 대결 신청을 받지 않습니다.")
        } else {
            None
        }
    }

    /// The text `key` with `<player>` in its click commands standing for `from`.
    fn invitation(&self, h: &HubService, from: Uuid, key: &str, args: &[(&str, Placeholder)]) -> Component {
        let name = h.name(from);
        let safe = if crate::menus::valid_nickname(name) {
            name
        } else {
            ""
        };
        let text = h.messages.raw_in(TEXTS, key).unwrap_or_default();
        let mut all = vec![("name", Placeholder::text(name))];
        all.extend_from_slice(args);
        h.messages.parse(&text.replace("{player}", safe), &all)
    }

    pub fn duel_request(&mut self, h: &mut HubService, a: Uuid, b: Uuid, settings: DuelSettings) -> Outcome {
        if let Some(reason) = self.duel_refusal(h, a, b) {
            return Err(reason);
        }
        let kit = self
            .kits
            .get(&settings.kit_id)
            .filter(|_| (1..=10).contains(&settings.target_wins))
            .ok_or("먼저 킷을 선택하세요.")?;
        let args = [
            ("kit", Placeholder::text(&kit.display_name)),
            ("wins", Placeholder::Text(settings.target_wins.to_string())),
        ];
        let now = now_ms();
        self.duels.retain(|d| d.expires > now);
        if self.duels.iter().any(|d| d.sender == a && d.target != b) {
            return Err("이미 다른 플레이어에게 보낸 대결 신청이 있습니다. 잠시 후 다시 시도하세요.");
        }
        self.duels.retain(|d| d.sender != a);
        let line = self.invitation(h, a, "duel.invite", &args);
        h.notify(b, line);
        let line = self.invitation(h, b, "duel.sent", &args);
        h.notify(a, line);
        self.cue(b, Cue::Sound("minecraft:block.note_block.pling", 1.0, 1.0));
        self.duels.push(Invitation {
            sender: a,
            target: b,
            expires: now + crate::content::get().fights.challenge_timeout_ticks as i64 * 50,
            payload: settings,
        });
        Ok("")
    }

    /// Who is waiting for this player's answer to a duel.
    pub fn challengers(&self, p: Uuid) -> Vec<Uuid> {
        let now = now_ms();
        self.duels
            .iter()
            .filter(|d| d.target == p && d.expires > now)
            .map(|d| d.sender)
            .collect()
    }

    /// The kit of the open duel request from `sender` to `target`.
    pub fn duel_offer(&self, sender: Uuid, target: Uuid) -> Option<String> {
        let now = now_ms();
        self.duels
            .iter()
            .find(|d| d.sender == sender && d.target == target && d.expires > now)
            .map(|d| d.payload.kit_id.clone())
    }

    pub fn duel_reply(&mut self, h: &mut HubService, p: Uuid, sender: Option<Uuid>, accept: bool) -> Outcome {
        let now = now_ms();
        let i = self
            .duels
            .iter()
            .rposition(|d| d.target == p && d.expires > now && sender.is_none_or(|s| s == d.sender))
            .ok_or("수락하거나 거절할 대기 중인 대결 신청이 없습니다.")?;
        let d = self.duels.remove(i);
        if !accept {
            let line = self.invitation(h, p, "duel.declined-sender", &[]);
            h.notify(d.sender, line);
            let line = self.invitation(h, d.sender, "duel.declined-target", &[]);
            h.notify(p, line);
            return Ok("");
        }
        if h.friends.blocked_either_way(d.sender, p) {
            return Err("차단 관계인 플레이어의 대결은 수락할 수 없습니다.");
        }
        if !self.can_duel(h, d.sender, p) {
            return Err("상대방이 지금은 대결할 수 없는 상태입니다.");
        }
        self.reserve(
            Plan::Duel {
                a: d.sender,
                b: p,
                settings: d.payload,
                ranked: false,
            },
            now,
        )
    }

    pub fn challenge(&mut self, h: &mut HubService, from: Uuid, to: Uuid, kit: &str) -> Outcome {
        let party = |u| h.parties.party_of(u);
        let own = party(from).ok_or("먼저 파티를 만들거나 참가하세요.")?;
        if own.leader != from {
            return Err("팀전은 파티장만 시작할 수 있습니다.");
        }
        if h.friends.blocked_either_way(from, to) {
            return Err("차단 관계인 플레이어에게는 도전장을 보낼 수 없습니다.");
        }
        let other = party(to).ok_or("대상 파티를 찾을 수 없습니다.")?;
        if other.id == own.id {
            return Err("자기 자신과는 대전할 수 없습니다.");
        }
        if other.leader != to {
            return Err("상대 파티장에게만 도전할 수 있습니다.");
        }
        if !self.can_versus(h, from, to) {
            return Err("전투·관전 중에는 시작할 수 없습니다. 먼저 전투를 마치세요.");
        }
        let (from_id, to_id) = (own.id, other.id);
        let kit = self.kits.find(kit).ok_or("해당 킷을 찾을 수 없습니다.")?;
        let args = [
            ("kit", Placeholder::text(&kit.display_name)),
            ("count", Placeholder::text(self.eligible(h, from).len())),
        ];
        let kit = kit.id.clone();
        let now = now_ms();
        self.versus.retain(|v| v.target != to && v.expires > now);
        self.versus.push(Invitation {
            sender: from,
            target: to,
            expires: now + crate::content::get().battles.challenge_expire_seconds as i64 * 1000,
            payload: PartyRequest {
                from: from_id,
                to: to_id,
                kit,
            },
        });
        let line = self.invitation(h, from, "battle.invite", &args);
        h.notify(to, line);
        let line = self.invitation(h, to, "battle.sent", &[]);
        h.notify(from, line);
        self.cue(to, Cue::Sound("minecraft:block.note_block.pling", 1.0, 1.0));
        Ok("")
    }
    pub fn can_versus(&self, h: &HubService, a: Uuid, b: Uuid) -> bool {
        a != b
            && self.available(h, a)
            && self.available(h, b)
            && !h.friends.blocked_either_way(a, b)
            && [a, b]
                .iter()
                .all(|&u| h.parties.party_of(u).is_some_and(|party| party.leader == u))
    }
    pub fn pending_versus(&self, p: Uuid) -> bool {
        self.versus.iter().any(|v| v.target == p && v.expires > now_ms())
    }

    pub fn challenge_reply(&mut self, h: &mut HubService, p: Uuid, accept: bool) -> Outcome {
        let now = now_ms();
        let i = self
            .versus
            .iter()
            .position(|v| v.target == p && v.expires > now)
            .ok_or("대기 중인 도전장이 없습니다.")?;
        let v = self.versus.remove(i);
        if !accept {
            let line = self.invitation(h, p, "battle.declined", &[]);
            h.notify(v.sender, line);
            return Ok("도전장을 거절했습니다.");
        }
        if !self.can_versus(h, v.sender, p)
            || h.parties.party_of(v.sender).map(|g| g.id) != Some(v.payload.from)
            || h.parties.party_of(p).map(|g| g.id) != Some(v.payload.to)
        {
            return Err("파티 또는 파티장이 변경되었습니다.");
        }
        let teams = vec![self.eligible(h, v.sender), self.eligible(h, p)];
        self.reserve(
            Plan::Team {
                mode: BattleMode::Versus,
                kit: v.payload.kit,
                teams,
            },
            now,
        )?;
        Ok("경기가 접수되었습니다. 아레나 준비 후 이동합니다.")
    }

    pub fn start_team(
        &mut self,
        h: &HubService,
        p: Uuid,
        mode: BattleMode,
        kit: &str,
        size: usize,
    ) -> Outcome {
        let party = h.parties.party_of(p).ok_or("먼저 파티를 만들거나 참가하세요.")?;
        if party.leader != p {
            return Err("팀전은 파티장만 시작할 수 있습니다.");
        }
        let mut players = self.eligible(h, p);
        if !players.contains(&p) {
            return Err("전투·관전 중에는 시작할 수 없습니다. 먼저 전투를 마치세요.");
        }
        if players.len() < 2 {
            return Err("출전 인원이 부족합니다. (최소 2명)");
        }
        let kit = self
            .kits
            .find(kit)
            .ok_or("해당 킷을 찾을 수 없습니다.")?
            .id
            .clone();
        players.sort_by_cached_key(|_| Uuid::new_v4());
        let teams = match mode {
            BattleMode::Random => {
                let second = players.split_off(players.len().div_ceil(2));
                vec![players, second]
            }
            BattleMode::League => match league_teams(&players, size) {
                Some(teams) => teams,
                None if players.len().div_ceil(size.max(1)) > 8 => {
                    return Err("최대 8팀까지 가능합니다. 팀당 인원을 늘려 주세요.");
                }
                None => return Err("출전 인원이 부족합니다. (최소 2팀)"),
            },
            BattleMode::Versus => return Err("상대 파티장을 선택해 주세요."),
        };
        self.reserve(Plan::Team { mode, kit, teams }, now_ms())?;
        Ok("경기가 접수되었습니다. 아레나 준비 후 이동합니다.")
    }

    /// The rounds a player last chose to play for are offered again next time.
    pub fn set_duel_goal(&mut self, p: Uuid, wins: i32) {
        let stats = self.stats.entry(p).or_default();
        if (1..=10).contains(&wins) && stats.duel_goal != wins {
            stats.duel_goal = wins;
            self.save_stats(p);
        }
    }

    /// The last known ping of a player in the PvP hubs.
    pub fn ping(&self, p: Uuid) -> i32 {
        self.pings.get(&p).copied().unwrap_or(0)
    }

    /// Changes a kit for everybody and remembers it. Running matches keep the kit they started
    /// with; the instances pick the change up on their next tick.
    pub fn edit_kit(&mut self, id: &str, f: impl FnOnce(&mut crate::kits::KitDef)) -> bool {
        if !self.kits.admin_update(id, f) {
            return false;
        }
        self.kits_changed();
        true
    }

    /// Nobody holds or queues for a deleted kit any more.
    pub(crate) fn forget_kit(&mut self, id: &str) {
        self.selected.retain(|_, kit| kit != id);
        let queued: Vec<_> = self
            .ranked
            .queue
            .tickets()
            .iter()
            .filter(|t| t.kit == id)
            .map(|t| t.player)
            .collect();
        for p in queued {
            self.ranked.queue.remove(p);
        }
        self.duels.retain(|d| d.payload.kit_id != id);
        self.versus.retain(|v| v.payload.kit != id);
    }

    pub(crate) fn kits_changed(&mut self) {
        self.kits_version += 1;
        self.save_kits();
    }

    pub fn uhc_reset_seconds(&self) -> i64 {
        ((self.uhc_reset_at - now_ms()) / 1000).clamp(0, crate::uhc::RESET_INTERVAL_SECONDS as i64)
    }

    pub(crate) fn cue(&mut self, p: Uuid, cue: Cue) {
        self.cues.entry(p).or_default().push(cue);
    }

    /// A chat line of the PvP texts, wherever the player is.
    pub(crate) fn chat(&self, h: &mut HubService, p: Uuid, key: &str, args: &[(&str, Placeholder)]) {
        let line = h.messages.get_in(TEXTS, key, args);
        h.notify(p, line);
    }

    /// Joins the ranked queue of a kit, switches to it, or leaves it when it is the same.
    /// Returns whether the player waits for a match afterwards.
    pub fn queue_toggle(&mut self, h: &mut HubService, p: Uuid, kit: &str) -> bool {
        let kit = normalize_kit(kit);
        match self.ranked.queue.ticket(p).map(|t| t.kit.clone()) {
            Some(old) if old == kit => {
                self.queue_leave(h, p);
                false
            }
            Some(_) if self.ranked_kit(&kit).is_some() => {
                self.queue_leave(h, p);
                self.queue(h, p, &kit)
            }
            Some(_) => {
                self.unknown_ranked_kit(h, p, &kit);
                true
            }
            None => self.queue(h, p, &kit),
        }
    }

    pub fn queue_leave(&mut self, h: &mut HubService, p: Uuid) -> bool {
        let left = self.ranked.queue.remove(p);
        if left {
            self.chat(h, p, "ranked.queue-left", &[]);
            self.cue(p, Cue::Sound("minecraft:block.note_block.bass", 1.0, 0.8));
        }
        left
    }

    /// The kit a ranked queue id plays with.
    pub fn ranked_kit(&self, id: &str) -> Option<&crate::kits::KitDef> {
        self.kits.get(kit_for_ranked(id))
    }

    /// `RankedService.kitDisplay`: the queue's name with its symbol.
    pub fn ranked_display(&self, id: &str) -> String {
        let id = normalize_kit(id);
        let symbol = match id.as_str() {
            "SWORD" => return "🗡 소드".to_owned(),
            "AXE" => return "🪓 도끼".to_owned(),
            "UHC" => return "🪣 UHC".to_owned(),
            "POT" => return "🧪 POT".to_owned(),
            "NPOT" => "🧪 ",
            _ => "",
        };
        let name = self.ranked_kit(&id).map_or("", |k| &k.display_name);
        format!("{symbol}{name}")
    }

    fn unknown_ranked_kit(&self, h: &mut HubService, p: Uuid, kit: &str) {
        self.chat(h, p, "ranked.unknown-kit", &[("kit", Placeholder::text(kit))]);
    }

    pub fn queue(&mut self, h: &mut HubService, p: Uuid, kit: &str) -> bool {
        let now = now_ms();
        let refusal = if self.ranked.queue.contains(p) {
            Some("ranked.already-queued")
        } else if self.reserved(p) {
            Some("ranked.already-matched")
        } else if !self.available(h, p) {
            Some("ranked.busy")
        } else {
            None
        };
        if let Some(key) = refusal {
            self.chat(h, p, key, &[]);
            return false;
        }
        if let Some(until) = self.dodge_until.get(&p).copied().filter(|&t| t > now) {
            let left = format_seconds((until - now + 999) / 1000);
            self.chat(h, p, "ranked.locked", &[("time", Placeholder::Text(left))]);
            self.cue(p, Cue::Sound("minecraft:block.note_block.bass", 1.0, 0.6));
            return false;
        }
        let kit = normalize_kit(kit);
        if self.ranked_kit(&kit).is_none() {
            self.unknown_ranked_kit(h, p, &kit);
            return false;
        }
        let (rating, rd) = self.ranked.matchmaking_rating(p, &kit, now);
        let name = self.ranked_display(&kit);
        self.ranked.queue.enqueue(QueueTicket {
            player: p,
            kit,
            rating,
            rd,
            joined_at_ms: now,
        });
        self.chat(h, p, "ranked.queued", &[("kit", Placeholder::Text(name))]);
        self.cue(p, Cue::Sound("minecraft:block.note_block.pling", 1.0, 1.2));
        true
    }

    fn match_found(&mut self, h: &mut HubService, p: Uuid, opponent: Uuid, kit: &str) {
        let args = [
            ("kit", Placeholder::Text(self.ranked_display(kit))),
            ("name", Placeholder::Text(self.name(h, opponent))),
            (
                "ping",
                Placeholder::text(self.pings.get(&opponent).copied().unwrap_or(0)),
            ),
        ];
        self.chat(h, p, "ranked.found", &args);
        self.cue(
            p,
            Cue::Title {
                title: Box::new(h.messages.get_in(TEXTS, "ranked.found-title", &[])),
                subtitle: Box::new(h.messages.get_in(TEXTS, "ranked.found-subtitle", &args)),
                ticks: (4, 32, 10),
            },
        );
        self.cue(p, Cue::Sound("minecraft:entity.ender_dragon.growl", 0.7, 1.2));
    }

    /// Locks the queue for somebody who left a found match, and tells the others.
    fn dodge(&mut self, h: &mut HubService, p: Uuid, others: &[Uuid], now: i64) {
        let ranked = &mut self.ranked;
        let seconds = ranked.anti_abuse.record_dodge(p, now, &ranked.config.anti_abuse);
        self.dodge_until.insert(p, now + seconds * 1000);
        let time = Placeholder::Text(format_seconds(seconds));
        self.chat(h, p, "ranked.dodge-penalty", &[("time", time)]);
        for &other in others.iter().filter(|&&o| o != p) {
            self.chat(h, other, "ranked.dodged", &[]);
        }
    }

    /// Tells everybody about a new first place and stores the overall states that follow a match.
    fn announce_seats(&mut self, h: &mut HubService, before: &HashMap<String, Uuid>, now: i64) {
        for (scope, holder) in self.ranked.new_holders(before, now) {
            let place = if scope == crate::ranked::SCOPE_OVERALL {
                "서버 종합".to_owned()
            } else {
                format!("{} 종목", self.ranked_display(&scope))
            };
            let tier = mc_text::minimessage::parse(&Tier::Ht1.ui_prefix());
            let args = [
                ("name", Placeholder::Text(self.name(h, holder))),
                ("scope", Placeholder::Text(place)),
                ("tier", Placeholder::Component(tier)),
            ];
            let online: Vec<Uuid> = h.snapshot.read().players.keys().copied().collect();
            for p in online {
                self.chat(h, p, "ranked.new-first", &args);
                self.cue(p, Cue::Sound("minecraft:entity.firework_rocket.launch", 0.8, 1.2));
            }
        }
    }

    /// Places are recounted now and then: idle players lose theirs without anybody playing.
    fn refresh_seats(&mut self, h: &mut HubService, now: i64) {
        const EVERY_MS: i64 = 5 * 60_000;
        if now - self.seats_refreshed < EVERY_MS {
            return;
        }
        let first = self.seats_refreshed == 0;
        self.seats_refreshed = now;
        let before = self.ranked.holders();
        self.ranked.refresh_seats(now);
        if !first {
            self.announce_seats(h, &before, now);
        }
    }

    /// Once a second: what the matchmaker is doing, for the waiting players of this instance.
    fn searching_bars(&mut self, h: &HubService, here: &[Uuid], now: i64) {
        for &p in here {
            let Some(t) = self.ranked.queue.ticket(p) else {
                continue;
            };
            let radius = t.search_radius(now, &self.ranked.config).round() as i64;
            let args = [
                ("kit", Placeholder::Text(self.ranked_display(&t.kit))),
                ("seconds", Placeholder::text(t.waited_seconds(now))),
                ("radius", Placeholder::text(radius)),
            ];
            let bar = h.messages.get_in(TEXTS, "ranked.searching", &args);
            self.cue(p, Cue::Bar(bar));
        }
    }

    fn reserve(&mut self, plan: Plan, now: i64) -> Outcome {
        let members = plan.members();
        let ids: HashSet<_> = members.iter().copied().collect();
        if ids.len() != members.len()
            || members
                .iter()
                .any(|p| self.reserved.contains(p) || self.busy.contains(p))
        {
            return Err("이미 다른 경기에 참가 중인 멤버가 있습니다.");
        }
        self.reserved.extend(&members);
        self.duels
            .retain(|d| !ids.contains(&d.sender) && !ids.contains(&d.target));
        self.versus
            .retain(|d| !ids.contains(&d.sender) && !ids.contains(&d.target));
        self.transfers.push(Transfer {
            expires: now + 15_000,
            plan,
            members,
            sent: HashSet::new(),
            quitters: HashSet::new(),
        });
        Ok("경기장으로 이동합니다.")
    }

    pub fn record(&mut self, victim: Uuid, killer: Option<Uuid>) {
        let now = now_ms();
        self.stats.entry(victim).or_default().record(false, now);
        self.save_stats(victim);
        if let Some(k) = killer {
            let stats = self.stats.entry(k).or_default();
            stats.record(true, now);
            let streak = stats.streak;
            self.kill_log.add(k, now, streak);
            self.save_stats(k);
            self.save_kill(k, victim, now, streak);
        }
    }
}

/// Runs the daily threshold calibration at most once per KST 05:00 day boundary.
///
/// A disabled calibration must not mark the day as processed: consuming the daily slot while it
/// is off would make a later enable skip that whole day.
fn maybe_run_daily_calibration(g: &mut PvpNetwork, now: i64) {
    if !g.ranked.calibration_enabled() {
        return;
    }
    let day = (now + 4 * 3_600_000).div_euclid(crate::ranked::DAY_MS);
    if g.last_calibration == Some(day) {
        return;
    }
    calibrate(g, now);
    g.last_calibration = Some(day);
    g.save_calibration();
}

/// Moves the tier thresholds towards the ratings of today and stores what changed.
pub(crate) fn calibrate(g: &mut PvpNetwork, now: i64) -> HashMap<String, crate::ranked::CalibrationResult> {
    let before: HashMap<(Uuid, String), i32> = g
        .ranked
        .profiles
        .iter()
        .flat_map(|(&p, kits)| kits.iter().map(move |(k, r)| ((p, k.clone()), r.tier_state)))
        .collect();
    let overall = g.ranked.overall.clone();
    let results = g.ranked.run_daily_calibration(now);
    let changed: Vec<Uuid> = g
        .ranked
        .overall
        .iter()
        .filter(|(p, state)| overall.get(p) != Some(state))
        .map(|(&p, _)| p)
        .collect();
    for p in changed {
        g.save_stats(p);
    }
    for ((p, kit), state) in before {
        if g.ranked.kit_rating(p, &kit).tier_state != state {
            g.save_rating(p, &kit);
        }
    }
    g.save_calibration();
    results
}

fn play(inst: &mut Instance, p: Uuid, cue: Cue) {
    match cue {
        Cue::Sound(name, volume, pitch) => inst.sound_to(p, name, volume, pitch),
        Cue::Bar(text) => {
            if let Some(mut hud) = inst.hud(p) {
                hud.action_bar(&text);
            }
        }
        Cue::Title {
            title,
            subtitle,
            ticks,
        } => {
            if let Some(mut hud) = inst.hud(p) {
                hud.title(&title, &subtitle, ticks);
            }
        }
    }
}

/// Which [`PvpNetwork::kits_version`] an instance's own copy of the kits is.
struct KitsVersion(u64);

/// Shows the cues of this instance's players, and brings its kits up to date.
fn deliver(inst: &mut Instance) {
    let players = inst.players();
    let reset = inst
        .resource::<crate::uhc::UhcState>()
        .map(|st| now_ms() + st.ticks_until_reset as i64 * 50);
    let cues: Vec<_> = {
        let ctx = context(inst);
        let mut g = ctx.game.lock();
        if let Some(at) = reset {
            g.uhc_reset_at = at;
        }
        let known = inst.resource::<KitsVersion>().map_or(0, |v| v.0);
        if g.kits_version != known {
            inst.insert_resource(KitsVersion(g.kits_version));
            if let Some(st) = inst.resource_mut::<PvpArenaState>() {
                st.registry = g.kits.clone();
            }
        }
        if g.cues.is_empty() {
            return;
        }
        players
            .iter()
            .filter_map(|p| Some((*p, g.cues.remove(p)?)))
            .collect()
    };
    for (p, cues) in cues {
        for cue in cues {
            play(inst, p, cue);
        }
    }
}

fn poll(inst: &mut Instance) {
    let ctx = context(inst);
    let players = inst.players();
    let arena = inst.resource::<PvpArenaState>();
    let now = now_ms();
    let mut actions = Vec::new();
    let mut move_to_ffa = Vec::new();
    {
        let mut h = ctx.hub.lock();
        let mut g = ctx.game.lock();
        if let Some(st) = arena {
            g.in_ranked = 2 * st.fights.values().filter(|f| f.ranked).count();
            for &p in &players {
                if !st.available(p) || st.in_result(p) {
                    g.busy.insert(p);
                    if g.ranked.queue.remove(p) {
                        g.chat(&mut h, p, "ranked.queue-dropped", &[]);
                    }
                } else {
                    g.busy.remove(&p);
                }
            }
            if !g.ranked.queue.is_empty() {
                let snapshot = h.snapshot.read();
                g.ranked.queue.retain(|p| {
                    snapshot
                        .players
                        .get(&p)
                        .is_some_and(|who| matches!(who.instance.as_str(), "pvp_lobby" | "pvp_ffa"))
                });
            }
            if g.ranked.queue.len() > 1 {
                while let Some((a, b)) = {
                    let ranked = &mut g.ranked;
                    let abuse = &ranked.anti_abuse;
                    ranked.queue.pop_allowed(
                        now,
                        &ranked.config,
                        |a, b| !h.friends.blocked_either_way(a, b),
                        |a, b| abuse.last_opponent(a) == Some(b),
                    )
                } {
                    let Some(kit) = g.ranked_kit(&a.kit) else {
                        for p in [a.player, b.player] {
                            g.chat(&mut h, p, "ranked.missing-kit", &[]);
                        }
                        continue;
                    };
                    let settings = DuelSettings::from_kit(kit, 2);
                    if g.reserve(
                        Plan::Duel {
                            a: a.player,
                            b: b.player,
                            settings,
                            ranked: true,
                        },
                        now,
                    )
                    .is_ok()
                    {
                        g.match_found(&mut h, a.player, b.player, &a.kit);
                        g.match_found(&mut h, b.player, a.player, &a.kit);
                    } else {
                        for ticket in [a, b] {
                            if !g.busy.contains(&ticket.player) && !g.reserved(ticket.player) {
                                g.ranked.queue.enqueue(ticket);
                            }
                        }
                    }
                }
            }
            maybe_run_daily_calibration(&mut g, now);
            g.refresh_seats(&mut h, now);
        }
        if inst.ticks().is_multiple_of(20) {
            for &p in &players {
                g.pings.insert(p, inst.latency(p).unwrap_or(0));
            }
            g.searching_bars(&h, &players, now);
        }
        if g.transfers.is_empty() {
            return;
        }
        let snapshot = h.snapshot.read().clone();
        for mut transfer in std::mem::take(&mut g.transfers) {
            let expired = now >= transfer.expires;
            let member_bad: Vec<(Uuid, bool)> = transfer
                .members
                .iter()
                .map(|&p| {
                    let bad = snapshot
                        .players
                        .get(&p)
                        .is_none_or(|who| !matches!(who.instance.as_str(), "pvp_lobby" | "pvp_ffa"))
                        || g.busy.contains(&p)
                        || transfer.quitters.contains(&p);
                    (p, bad)
                })
                .collect();
            let cancelled = expired || member_bad.iter().any(|&(_, bad)| bad);
            let ready = arena.is_some() && transfer.members.iter().all(|&p| inst.is_alive(p));
            if cancelled || ready {
                let is_ranked = matches!(transfer.plan, Plan::Duel { ranked: true, .. });
                for &(p, bad) in &member_bad {
                    g.reserved.remove(&p);
                    if cancelled {
                        if is_ranked && bad {
                            g.dodge(&mut h, p, &transfer.members, now);
                        } else if !is_ranked || expired {
                            g.chat(&mut h, p, "match.cancelled", &[]);
                        }
                    } else {
                        g.busy.insert(p);
                    }
                }
                if !cancelled {
                    actions.push(transfer.plan);
                }
            } else {
                if arena.is_none() {
                    for &p in &transfer.members {
                        if inst.is_alive(p) && transfer.sent.insert(p) {
                            move_to_ffa.push(p);
                        }
                    }
                }
                g.transfers.push(transfer);
            }
        }
    }
    for p in move_to_ffa {
        inst.transfer(p, "pvp_ffa");
    }
    for plan in actions {
        let ids = plan.members();
        let started = inst
            .resource_scope(|inst, st: &mut PvpArenaState| match plan {
                Plan::Duel {
                    a,
                    b,
                    settings,
                    ranked,
                } => {
                    let id = st.start_fight(inst, a, b, settings, false)?;
                    st.fights.get_mut(&id)?.ranked = ranked;
                    if !ranked {
                        st.introduce(inst, id);
                    }
                    Some(id)
                }
                Plan::Team { mode, kit, teams } => st.start_party_battle(inst, mode, &kit, teams),
            })
            .flatten();
        if started.is_none() {
            let mut g = ctx.game.lock();
            for p in ids {
                g.busy.remove(&p);
                inst.send_message(p, &Component::text("경기를 시작하지 못했습니다."));
            }
        }
    }
}

struct MatchMeta<'a> {
    match_id: Uuid,
    kit: &'a str,
    server: &'a str,
    ranked: bool,
    practice: bool,
    quit: bool,
    score: [i32; 2],
    started_at_ms: i64,
    ended_at_ms: i64,
    winner: Uuid,
    loser: Uuid,
    /// `[(elo_before, elo_after)]` for winner then loser; `None` when unranked.
    elo: [Option<(i32, i32)>; 2],
    abnormal: bool,
    winner_streak: i64,
}

/// `match_record.mode` as `content/leaderboards.json` names the PvP boards (`pvp:sword`).
/// The ranked `POT` kit is the `DPOT` board.
fn board_mode(kit: &str) -> String {
    format!("pvp:{}", kit_for_ranked(kit).to_ascii_lowercase())
}

fn build_match_record(meta: MatchMeta<'_>) -> platform_db::economy::MatchRecord {
    let participant = |uuid: Uuid, placement: i32, won: bool, elo: Option<(i32, i32)>| {
        platform_db::economy::MatchParticipant {
            uuid,
            team: None,
            placement,
            elo_before: elo.map(|(before, _)| before),
            elo_after: elo.map(|(_, after)| after),
            won,
            coins: 0,
            counters: if won {
                let add = |stat: &str| ("pvp".to_owned(), stat.to_owned(), CounterOp::Add, 1);
                vec![
                    add("kills"),
                    add("duel_wins"),
                    (
                        "pvp".into(),
                        "best_streak".into(),
                        CounterOp::Max,
                        meta.winner_streak,
                    ),
                ]
            } else {
                Vec::new()
            },
        }
    };
    platform_db::economy::MatchRecord {
        match_id: meta.match_id,
        mode: board_mode(meta.kit),
        map: None,
        server: meta.server.to_owned(),
        started_at_ms: meta.started_at_ms,
        ended_at_ms: meta.ended_at_ms,
        data: serde_json::json!({
            "kit": meta.kit,
            "ranked": meta.ranked,
            "practice": meta.practice,
            "quit": meta.quit,
            "score": meta.score,
            "abnormal": meta.abnormal,
            "winner": meta.winner.to_string(),
            "loser": meta.loser.to_string(),
        }),
        participants: vec![
            participant(meta.winner, 1, true, meta.elo[0]),
            participant(meta.loser, 2, false, meta.elo[1]),
        ],
    }
}

pub(crate) fn complete(
    inst: &mut Instance,
    f: &FightSession,
    winner: Uuid,
    loser: Uuid,
    abort: bool,
    quit: bool,
) {
    let ctx = context(inst);
    let mut hub = ctx.hub.lock();
    let mut game = ctx.game.lock();
    let now = now_ms();
    if abort {
        if f.ranked {
            game.dodge(&mut hub, loser, &[winner], now);
        }
        return;
    }
    let kit = if f.ranked {
        normalize_kit(&f.settings.kit_id)
    } else {
        f.settings.kit_id.clone()
    };
    let (mut a, b) = if f.p1 == winner {
        (f.p1_wins, f.p2_wins)
    } else {
        (f.p2_wins, f.p1_wins)
    };
    if quit {
        a = f.settings.target_wins;
    }
    game.record(loser, Some(winner));
    let winner_streak = game.stats.get(&winner).map_or(1, |s| s.streak as i64);
    game.push_history(MatchRecord {
        winner,
        loser,
        kit: kit.clone(),
        score: [a, b],
        ranked: f.ranked,
        at: now,
    });
    // Counted from the end of the first countdown.
    let fought = inst.ticks().saturating_sub(f.started_tick);
    let elapsed_ms = fought as i64 * 50;
    let started_at_ms = now.saturating_sub(elapsed_ms);
    let server = inst.name().to_owned();
    if !f.ranked {
        let record = build_match_record(MatchMeta {
            match_id: Uuid::new_v4(),
            kit: &kit,
            server: &server,
            ranked: false,
            practice: f.practice,
            quit,
            score: [a, b],
            started_at_ms,
            ended_at_ms: now,
            winner,
            loser,
            elo: [None, None],
            abnormal: false,
            winner_streak,
        });
        drop(game);
        hub.record_match(&record);
        return;
    }
    let abnormal = AntiAbuseTracker::is_abnormal_match(
        kit == "SUMO" || game.ranked_kit(&kit).is_some_and(|k| k.void_elimination_enabled),
        elapsed_ms as f64 / 1000.0,
        a + b,
        Some(f.p1_total_hits + f.p2_total_hits),
        &game.ranked.config.anti_abuse,
    );
    let holders = game.ranked.holders();
    let out = game
        .ranked
        .record_match_with(winner, loser, &kit, [a, b], now, abnormal && !quit);
    if out.frozen.is_none() {
        for p in [winner, loser] {
            game.save_rating(p, &kit);
            game.save_stats(p);
        }
        game.announce_seats(&mut hub, &holders, now);
    }
    let sides = [&out.winner, &out.loser];
    let elo = sides.map(|s| Some((s.before.rating.round() as i32, s.after.rating.round() as i32)));
    let record = build_match_record(MatchMeta {
        match_id: Uuid::new_v4(),
        kit: &kit,
        server: &server,
        ranked: true,
        practice: f.practice,
        quit,
        score: [a, b],
        started_at_ms,
        ended_at_ms: now,
        winner,
        loser,
        elo,
        abnormal,
        winner_streak,
    });
    let names = [
        ("winner", Placeholder::Text(game.name(&hub, winner))),
        ("loser", Placeholder::Text(game.name(&hub, loser))),
    ];
    for (won, p, side) in [(true, winner, &out.winner), (false, loser, &out.loser)] {
        if quit && !won {
            continue;
        }
        // 이긴 쪽·진 쪽 제목과 소리, 티어가 바뀌면 그 제목.
        let (title, stay, sound) = if side.ranked_up() {
            (
                "ranked.promoted",
                50,
                ("minecraft:entity.player.levelup", 1.0, 1.2),
            )
        } else if side.ranked_down() {
            ("ranked.demoted", 50, ("minecraft:entity.wither.spawn", 0.6, 0.8))
        } else if won {
            (
                "ranked.victory",
                46,
                ("minecraft:entity.player.levelup", 1.0, 1.5),
            )
        } else {
            ("ranked.defeat", 46, ("minecraft:entity.villager.no", 1.0, 0.8))
        };
        let title = Cue::Title {
            title: Box::new(hub.messages.get_in(TEXTS, title, &[])),
            subtitle: Box::new(Component::empty()),
            ticks: (4, stay, 10),
        };
        game.cue(p, title);
        game.cue(p, Cue::Sound(sound.0, sound.1, sound.2));
        game.chat(&mut hub, p, "ranked.result", &names);
        if side.after.streak > 0 {
            let streak = [("streak", Placeholder::text(side.after.streak))];
            game.chat(&mut hub, p, "ranked.result-streak", &streak);
        }
        let note = match out.frozen {
            Some(Frozen::PairLimit) => "ranked.note-pair",
            Some(Frozen::Abnormal) => "ranked.note-abnormal",
            None => continue,
        };
        game.chat(&mut hub, p, note, &[]);
    }
    drop(game);
    hub.record_match(&record);
}

pub(crate) fn install(r: &mut Registry) {
    r.hooks.join.add(Priority::Low, false, |inst, ev| {
        let p = ev.player;
        let ctx = context(inst);
        if ctx.local {
            ctx.hub
                .lock()
                .attach(p, inst.player_name(p).unwrap_or_default(), inst.name());
        }
        // The rules gate stands in the PvP lobby; whoever arrives elsewhere first goes through it.
        if ctx.game.lock().rules_required && inst.name() != "pvp_lobby" {
            let mut h = ctx.hub.lock();
            if h.profile(p).is_some_and(|prof| prof.rules_agreed_at_ms.is_none()) {
                h.tell(p, "먼저 서버 규칙에 동의해 주세요. (/동의)");
                drop(h);
                inst.transfer(p, "pvp_lobby");
            }
        }
        let mut g = ctx.game.lock();
        g.busy.remove(&p);
        let now = now_ms();
        g.stats.entry(p).or_default().rollover(now);
        if let Some(name) = inst.player_name(p) {
            g.names.insert(p, name.to_owned());
        }
        if let Some(state) = inst.resource_mut::<PvpArenaState>() {
            if let Some(layouts) = g.layouts.get(&p) {
                state.custom_layouts.insert(p, layouts.clone());
            }
            if let Some(kit) = g.selected.get(&p) {
                state.selected_kits.insert(p, kit.clone());
            }
        } else if let Some(pot) = inst.resource_mut::<crate::pot::PotState>() {
            if let Some(kit) = g.selected.get(&p)
                && matches!(kit.as_str(), "NPOT" | "DPOT")
            {
                pot.selected_kit.insert(p, kit.clone());
            }
        } else if inst.name() != "pvp_lobby" {
            g.busy.insert(p);
            g.ranked.queue.remove(p);
        }
    });
    r.hooks.leave.add(Priority::Highest, false, |inst, ev| {
        let ctx = context(inst);
        let p = ev.player;
        let mut g = ctx.game.lock();
        g.busy.remove(&p);
        // Moving between the lobby and the practice hub keeps the queue; `poll` drops players who
        // turned up anywhere else.
        if ev.reason == LeaveReason::Disconnect {
            g.ranked.queue.remove(p);
            g.duels.retain(|r| r.sender != p && r.target != p);
            g.versus.retain(|r| r.sender != p && r.target != p);
            for transfer in &mut g.transfers {
                if transfer.members.contains(&p) {
                    transfer.expires = 0;
                    // The hub snapshot is updated later on this thread; `poll` may run on
                    // another instance before that and would miss who dodged.
                    transfer.quitters.insert(p);
                }
            }
            drop(g);
            if ctx.local {
                ctx.hub.lock().remove_online_player(p);
            }
        }
    });
    r.hooks.tick.add(Priority::High, false, |inst, _| {
        deliver(inst);
        if matches!(inst.name(), "pvp_lobby" | "pvp_ffa") {
            poll(inst);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use meteus_runtime::Runnable;

    #[test]
    fn disabled_calibration_does_not_consume_the_daily_slot() {
        let mut g = PvpNetwork::default();
        let now = 1_700_000_000_000i64;
        let day = (now + 4 * 3_600_000).div_euclid(crate::ranked::DAY_MS);

        g.ranked.config.calibration.enabled = false;
        maybe_run_daily_calibration(&mut g, now);
        assert!(
            g.last_calibration.is_none(),
            "a disabled calibration must not mark the day as processed"
        );

        g.ranked.config.calibration.enabled = true;
        maybe_run_daily_calibration(&mut g, now);
        assert_eq!(g.last_calibration, Some(day));

        maybe_run_daily_calibration(&mut g, now + 1_000);
        assert_eq!(g.last_calibration, Some(day), "the same day must not run twice");

        let next = now + crate::ranked::DAY_MS;
        maybe_run_daily_calibration(&mut g, next);
        assert_eq!(
            g.last_calibration,
            Some((next + 4 * 3_600_000).div_euclid(crate::ranked::DAY_MS))
        );
    }

    #[test]
    fn match_record_maps_kit_score_elo_and_participants() {
        let winner = Uuid::from_u128(1);
        let loser = Uuid::from_u128(2);
        let match_id = Uuid::from_u128(9);
        let record = build_match_record(MatchMeta {
            match_id,
            kit: "SWORD",
            server: "pvp_ffa",
            ranked: true,
            practice: false,
            quit: false,
            score: [2, 1],
            started_at_ms: 1_000,
            ended_at_ms: 61_000,
            winner,
            loser,
            elo: [Some((1500, 1516)), Some((1500, 1484))],
            abnormal: false,
            winner_streak: 4,
        });
        assert_eq!(record.match_id, match_id);
        assert_eq!(record.mode, "pvp:sword");
        assert_eq!(record.map, None);
        assert_eq!(record.server, "pvp_ffa");
        assert_eq!(record.started_at_ms, 1_000);
        assert_eq!(record.ended_at_ms, 61_000);
        assert_eq!(record.data["kit"], "SWORD");
        assert_eq!(record.data["score"], serde_json::json!([2, 1]));
        assert_eq!(record.data["ranked"], true);
        assert_eq!(record.participants.len(), 2);
        let w = &record.participants[0];
        assert_eq!((w.uuid, w.placement, w.won), (winner, 1, true));
        assert_eq!((w.elo_before, w.elo_after), (Some(1500), Some(1516)));
        assert!(
            w.counters
                .contains(&("pvp".into(), "best_streak".into(), CounterOp::Max, 4))
                && w.counters
                    .contains(&("pvp".into(), "duel_wins".into(), CounterOp::Add, 1))
        );
        assert_eq!(
            board_mode("POT"),
            "pvp:dpot",
            "the ranked POT kit has the DPOT board"
        );
        let l = &record.participants[1];
        assert_eq!((l.uuid, l.placement, l.won), (loser, 2, false));
        assert_eq!((l.elo_before, l.elo_after), (Some(1500), Some(1484)));

        let unranked = build_match_record(MatchMeta {
            match_id,
            kit: "AXE",
            server: "pvp_lobby",
            ranked: false,
            practice: true,
            quit: true,
            score: [1, 0],
            started_at_ms: 2_000,
            ended_at_ms: 3_000,
            winner,
            loser,
            elo: [None, None],
            abnormal: false,
            winner_streak: 1,
        });
        assert!(
            unranked
                .participants
                .iter()
                .all(|p| p.elo_before.is_none() && p.elo_after.is_none())
        );
        assert_eq!(unranked.data["practice"], true);
        assert_eq!(unranked.data["quit"], true);
    }

    #[test]
    fn completing_a_duel_records_history_without_database() {
        use crate::duel::{DuelSettings, PvpArenaState};
        use crate::test_support::{attach, spawn_instance};

        let mut inst = spawn_instance("pvp_ffa", crate::setup_ffa(), ([0.5, 2.0, 0.5], 0.0));
        let p1 = attach(&mut inst, "MatchOne");
        let p2 = attach(&mut inst, "MatchTwo");
        let settings = {
            let ctx = context(&inst);
            let g = ctx.game.lock();
            DuelSettings::from_kit(g.kits.get("SWORD").expect("SWORD kit"), 1)
        };
        let started = inst
            .resource_scope(|inst, st: &mut PvpArenaState| st.start_fight(inst, p1, p2, settings, false))
            .flatten();
        assert!(started.is_some(), "duel starts");
        for _ in 0..71 {
            inst.tick();
        }
        let winner = inst
            .resource_scope(|inst, st: &mut PvpArenaState| st.end_round_or_match(inst, p2))
            .flatten();
        assert_eq!(winner, Some(p1));
        let ctx = context(&inst);
        let g = ctx.game.lock();
        let last = g.history.last().expect("match history entry");
        assert_eq!((last.winner, last.loser), (p1, p2));
        assert_eq!(last.kit, "SWORD");
        assert_eq!(last.score, [1, 0]);
        assert!(!last.ranked);
    }

    /// The PvP lobby and the practice hub of one process, sharing the hub like the real server.
    struct Network {
        lobby: Instance,
        ffa: Instance,
        ctx: Context,
    }

    impl Network {
        fn new() -> Self {
            let messages = Arc::new(Messages::load_dir(&crate::content::dir().join("lang")).unwrap());
            let mut services = meteus_sim::Services::default();
            services.insert(meteus_hub::runtime::build(
                messages,
                ["pvp_lobby", "pvp_ffa"].into_iter(),
            ));
            services.install(meteus_hub::runtime::install);
            register(&mut services);
            let services = Arc::new(services);
            let ctx = crate::test_support::sim_ctx();
            let template = || ctx.maps.template("lobby2").unwrap();
            let make = |name: &str, setup| {
                Instance::new_with_services(ctx, name, template(), ([0.0; 3], 0.0), &setup, services.clone())
            };
            let lobby = make("pvp_lobby", crate::setup_lobby());
            let ffa = make("pvp_ffa", crate::setup_ffa());
            let ctx = context(&ffa);
            Self { lobby, ffa, ctx }
        }

        fn join(&mut self, name: &str) -> Uuid {
            let p = crate::test_support::attach(&mut self.lobby, name);
            crate::lobby::accept_rules(&mut self.lobby, p);
            p
        }

        /// What the sim hub does for `Instance::transfer`.
        fn move_to_ffa(&mut self, p: Uuid, name: &str) {
            self.lobby
                .push_input(meteus_sim::InMsg::Detach { player: p, ticket: 0 });
            self.lobby.drain();
            crate::test_support::attach_as(&mut self.ffa, name, p);
        }

        fn queue(&self, p: Uuid, kit: &str) -> bool {
            let mut h = self.ctx.hub.lock();
            self.ctx.game.lock().queue(&mut h, p, kit)
        }

        fn ticks(&mut self, n: usize) {
            for _ in 0..n {
                self.lobby.tick();
                self.ffa.tick();
            }
        }

        fn drop_player(inst: &mut Instance, p: Uuid) {
            inst.push_input(meteus_sim::InMsg::Disconnected { player: p });
            inst.drain();
        }
    }

    #[test]
    fn ranked_queue_survives_the_move_to_the_practice_hub_and_starts_once() {
        let mut n = Network::new();
        let (a, b) = (n.join("RankA"), n.join("RankB"));
        assert!(n.queue(a, "SWORD"));
        assert!(!n.queue(a, "AXE"), "one ticket per player");
        n.move_to_ffa(a, "RankA");
        n.ticks(1);
        assert!(n.ctx.game.lock().ranked.queue.contains(a));
        assert!(n.queue(b, "sword"));
        n.ticks(1);
        {
            let g = n.ctx.game.lock();
            assert!(g.reserved(a) && g.reserved(b) && g.ranked.queue.is_empty());
        }
        assert!(
            action_restriction(&n.ffa, a, false).is_some(),
            "nothing may pull a matched player away"
        );
        n.move_to_ffa(b, "RankB");
        n.ticks(2);
        let st = n.ffa.resource::<PvpArenaState>().unwrap();
        assert_eq!(st.fights.len(), 1);
        assert!(st.fight(a).unwrap().ranked);
        let g = n.ctx.game.lock();
        assert!(!g.reserved(a) && !g.reserved(b) && g.busy.contains(&a) && g.busy.contains(&b));
        assert!(g.dodge_until.is_empty());
    }

    #[test]
    fn leaving_before_the_first_round_is_a_dodge_and_later_a_loss() {
        let mut n = Network::new();
        let (a, b, c) = (n.join("DodgeA"), n.join("DodgeB"), n.join("DodgeC"));
        for (p, name) in [(a, "DodgeA"), (b, "DodgeB"), (c, "DodgeC")] {
            n.move_to_ffa(p, name);
        }
        assert!(n.queue(a, "UHC"));
        assert!(n.queue(b, "UHC"));
        n.ticks(2);
        assert!(n.ffa.resource::<PvpArenaState>().unwrap().fight(a).is_some());
        Network::drop_player(&mut n.ffa, b);
        {
            let g = n.ctx.game.lock();
            assert!(g.dodge_until.contains_key(&b) && !g.dodge_until.contains_key(&a));
            assert_eq!(g.ranked.kit_rating(a, "UHC").games(), 0);
        }
        n.ticks(3);
        let st = n.ffa.resource::<PvpArenaState>().unwrap();
        assert!(st.by_player.is_empty() && st.cells.iter().all(|c| !c.occupied));

        // The same exit once the fight is on is a normal loss.
        assert!(n.queue(a, "UHC"));
        assert!(n.queue(c, "UHC"));
        n.ticks(80);
        assert_eq!(
            n.ffa.resource::<PvpArenaState>().unwrap().fight(c).unwrap().state,
            crate::duel::FightState::Fighting
        );
        Network::drop_player(&mut n.ffa, c);
        {
            let g = n.ctx.game.lock();
            assert!(!g.dodge_until.contains_key(&c));
            let (win, loss) = (g.ranked.kit_rating(a, "UHC"), g.ranked.kit_rating(c, "UHC"));
            assert_eq!((win.wins, loss.losses), (1, 1));
            assert!(win.rating > 1500.0 && loss.rating < 1500.0);
        }
        n.ticks(62);
        let st = n.ffa.resource::<PvpArenaState>().unwrap();
        assert!(st.cells.iter().all(|c| !c.occupied) && !st.in_result(a));
    }

    #[test]
    fn a_disconnect_during_setup_is_a_dodge_before_the_hub_forgets_the_player() {
        let mut n = Network::new();
        let (a, b) = (n.join("SetupA"), n.join("SetupB"));
        assert!(n.queue(a, "AXE"));
        assert!(n.queue(b, "AXE"));
        n.ffa.tick();
        assert!(n.ctx.game.lock().reserved(b));
        Network::drop_player(&mut n.lobby, b);
        // `poll` of the other instance may still see the player online.
        n.ctx.hub.lock().attach(b, "SetupB", "pvp_lobby");
        n.ffa.tick();
        let g = n.ctx.game.lock();
        assert!(!g.reserved(a) && !g.reserved(b));
        assert!(g.dodge_until.contains_key(&b), "the one who left is locked out");
        assert!(!g.dodge_until.contains_key(&a));
    }

    #[test]
    fn duel_requests_expire_and_refuse_unavailable_players() {
        let mut n = Network::new();
        let (a, b, c) = (n.join("ReqA"), n.join("ReqB"), n.join("ReqC"));
        let ctx = n.ctx.clone();
        let mut h = ctx.hub.lock();
        let mut g = ctx.game.lock();
        let settings = DuelSettings::from_kit(g.kits.get("CLASSIC").unwrap(), 3);
        assert!(g.duel_request(&mut h, a, a, settings.clone()).is_err());
        assert!(
            g.duel_request(&mut h, a, Uuid::new_v4(), settings.clone())
                .is_err()
        );
        g.duel_request(&mut h, a, b, settings.clone()).unwrap();
        let asked = h.mailbox[&b].last().unwrap().plain();
        assert_eq!(asked, "[듀얼] ReqA · 클래식 · 3선승제  [수락] [거절]");
        g.duels[0].expires = now_ms() - 1;
        assert!(g.duel_reply(&mut h, b, Some(a), true).is_err(), "expired");
        g.duel_request(&mut h, a, b, settings.clone()).unwrap();
        assert!(g.duel_reply(&mut h, b, Some(c), true).is_err(), "wrong sender");
        g.busy.insert(a);
        assert!(
            g.duel_reply(&mut h, b, Some(a), true).is_err(),
            "the sender is in a match by now"
        );
        g.busy.remove(&a);
        g.duel_request(&mut h, a, b, settings.clone()).unwrap();
        g.duel_request(&mut h, c, b, settings.clone()).unwrap();
        g.duel_reply(&mut h, b, Some(a), true).unwrap();
        assert!(g.reserved(a) && g.reserved(b) && !g.reserved(c));
        assert!(
            g.duel_reply(&mut h, b, Some(c), true).is_err(),
            "other requests to a matched player are gone"
        );
        // Nobody who has not agreed to the rules can be challenged.
        h.clear_rules_agreed(c);
        assert!(!g.available(&h, c));
    }
}
