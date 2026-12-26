//! PvP game modes (`crates/game-pvp`): Practice Hub (`pvp_ffa`), Duels, Isolated Cells
//! (`MACE` shulker box place/open restored at round end), Ranked (Glicko-2, 10 tiers,
//! daily 05:00 calibration, `SeatTable`, `AntiAbuse`, official kits `SWORD/AXE/UHC/POT`),
//! 15 kits + `VANILLA` custom kit editor, Party Battles (`RANDOM/VERSUS/LEAGUE`),
//! UHC (`pvp_uhc`: 500×500 border `(0,-116)`, `Y=202`, 10m template reset, Decision 9
//! blocked vanilla mechanics), POT (`pvp_pot`), and PvP Lobby (`pvp_lobby`).

mod arena;
pub mod content;
pub mod duel;
pub mod hud;
pub mod kits;
pub mod lobby;
pub mod lobby_visuals;
pub mod menus;
pub mod network;
pub mod pot;
pub mod ranked;
pub mod store;
pub mod uhc;
pub mod underwater;
pub mod vanilla;

use duel::{PvpArenaState, SpawnLoc, ffa_profile, install_ffa_hooks};
use lobby::{init_pvp_lobby, install_pvp_lobby_hooks, lobby_profile};
use mc_proto::packets::display::{SetObjective, TeamParams, TeamRule};
use mc_text::Component;
use meteus_sim::commands::ROOT;
use meteus_sim::hooks::{CommandFn, Registry, Setup};
use meteus_sim::instance::Instance;
use pot::{init_pot, install_pot_hooks, pot_profile};
use std::collections::{BTreeMap, HashMap};
use uhc::{init_uhc, install_uhc_hooks, uhc_profile};
use uuid::Uuid;

/// Commands of the PvP hubs. `/discord` and `/youtube` belong to the whole network and are not
/// registered here again.
pub const REGISTERED_COMMANDS: &[&str] = &[
    "kit",
    "duel",
    "ranked",
    "spec",
    "uhc",
    "pot",
    "ffa",
    "pvplobby",
    "rules",
    "battle",
    "underwater",
    "수중전",
    "team",
    "pb",
    "partybattle",
    "팀전",
    "파티전",
    "파티배틀",
    "menu",
    "games",
    "stats",
    "kitedit",
    "kits",
    "requestsettings",
    "cosmetics",
    "치장",
    "cosmetic",
    "규칙",
    "rule",
    "동의",
    "agree",
    "accept",
    "규칙동의",
    "kitadmin",
    "hubnpc",
];

// ========================================================================= Korean/English SubCommands

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubEntry {
    pub canonical: String,
    pub korean: String,
    pub args: String,
    pub description: String,
}

#[derive(Clone, Debug, Default)]
pub struct SubCommands {
    entries: Vec<SubEntry>,
    index: BTreeMap<String, String>,
}

impl SubCommands {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add(
        mut self,
        canonical: &str,
        korean: &str,
        args: &str,
        description: &str,
        aliases: &[&str],
    ) -> Self {
        let canon = canonical.to_owned();
        let ko = korean.to_owned();
        self.entries.push(SubEntry {
            canonical: canon.clone(),
            korean: ko.clone(),
            args: args.to_owned(),
            description: description.to_owned(),
        });
        self.index.insert(canon.to_lowercase(), canon.clone());
        if !ko.is_empty() {
            self.index.insert(ko.to_lowercase(), canon.clone());
        }
        for a in aliases {
            self.index.insert(a.to_lowercase(), canon.clone());
        }
        self
    }

    pub fn entries(&self) -> &[SubEntry] {
        &self.entries
    }

    pub fn is_known(&self, raw: Option<&str>) -> bool {
        let Some(raw) = raw else { return false };
        let k = raw.trim().to_lowercase();
        !k.is_empty() && self.index.contains_key(&k)
    }

    pub fn resolve(&self, raw: &str) -> String {
        let k = raw.trim().to_lowercase();
        self.index.get(&k).cloned().unwrap_or(k)
    }

    /// Tab completion ordered Korean-first then English canonical.
    pub fn completion(&self, prefix: &str) -> Vec<String> {
        let p = prefix.trim().to_lowercase();
        let mut out = Vec::new();
        for e in &self.entries {
            if !e.korean.is_empty() && e.korean.to_lowercase().starts_with(&p) {
                out.push(e.korean.clone());
            }
            if e.canonical.to_lowercase().starts_with(&p) && !out.contains(&e.canonical) {
                out.push(e.canonical.clone());
            }
        }
        out
    }

    /// Nearest typo suggestion (`distance <= 1` for length <= 4, `<= 2` otherwise).
    pub fn nearest(&self, raw: &str) -> Option<String> {
        let k = raw.trim().to_lowercase();
        let k_len = k.chars().count();
        if k_len < 2 {
            return None;
        }
        let mut best: Option<String> = None;
        let mut best_dist = usize::MAX;
        for alias in self.index.keys() {
            let a_len = alias.chars().count();
            if a_len.abs_diff(k_len) > 2 {
                continue;
            }
            let d = levenshtein(&k, alias);
            if d < best_dist {
                best_dist = d;
                best = Some(alias.clone());
            }
        }
        let limit = if k_len <= 4 { 1 } else { 2 };
        if best_dist <= limit { best } else { None }
    }

    /// MiniMessage, one line a subcommand; `command` without its slash.
    pub fn help_lines(&self, command: &str) -> Vec<String> {
        self.entries
            .iter()
            .map(|e| {
                let base = if e.korean.is_empty() {
                    command.to_owned()
                } else {
                    format!("{command} {}", e.korean)
                };
                let head = if e.args.is_empty() {
                    base
                } else {
                    format!("{base} {}", e.args)
                };
                format!(
                    "<white>/{head}</white> <dark_gray>—</dark_gray> <gray>{}</gray>",
                    e.description
                )
            })
            .collect()
    }
}

fn levenshtein(a: &str, b: &str) -> usize {
    let av: Vec<char> = a.chars().collect();
    let bv: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=bv.len()).collect();
    let mut cur = vec![0; bv.len() + 1];
    for (i, &ca) in av.iter().enumerate() {
        cur[0] = i + 1;
        for (j, &cb) in bv.iter().enumerate() {
            let cost = usize::from(ca != cb);
            cur[j + 1] = (cur[j] + 1).min(prev[j + 1] + 1).min(prev[j] + cost);
        }
        prev.copy_from_slice(&cur);
    }
    prev[bv.len()]
}

pub fn friend_subcommands() -> SubCommands {
    SubCommands::new()
        .add("menu", "메뉴", "", "친구 메뉴 열기", &["gui"])
        .add(
            "add",
            "추가",
            "[닉네임]",
            "친구 요청 보내기 (닉네임 생략 시 목록에서 고르기)",
            &["request", "요청"],
        )
        .add(
            "accept",
            "수락",
            "[닉네임]",
            "받은 요청 수락 (생략 시 가장 최근 요청)",
            &["a", "승낙"],
        )
        .add("deny", "거절", "[닉네임]", "받은 요청 거절", &["reject", "d"])
        .add("cancel", "취소", "[닉네임]", "보낸 요청 취소", &[])
        .add("remove", "삭제", "[닉네임]", "친구 삭제", &["delete", "del"])
        .add("list", "목록", "", "채팅창에 친구 목록 보기", &[])
        .add("block", "차단", "[닉네임]", "차단 (요청 · 파티 초대 차단)", &[])
        .add("unblock", "해제", "[닉네임]", "차단 해제", &[])
        .add("chat", "채팅", "", "친구 전용 채팅 켜기/끄기", &[])
        .add("help", "도움말", "", "명령어 목록 보기", &["?", "명령어"])
}

pub fn party_subcommands() -> SubCommands {
    SubCommands::new()
        .add("menu", "메뉴", "", "파티 메뉴 열기", &["gui"])
        .add("create", "생성", "", "파티 만들기", &["new", "만들기"])
        .add("invite", "초대", "[닉네임]", "파티원 초대 (파티장)", &["inv"])
        .add("join", "참가", "[파티장]", "공개 파티 참가", &["입장"])
        .add("accept", "수락", "", "받은 초대 수락", &["승낙"])
        .add("deny", "거절", "", "받은 초대 거절", &["reject"])
        .add("leave", "나가기", "", "파티 나가기", &["탈퇴", "quit"])
        .add("kick", "추방", "[닉네임]", "파티원 추방 (파티장)", &["강퇴"])
        .add(
            "transfer",
            "위임",
            "[닉네임]",
            "파티장 넘겨주기 (파티장)",
            &["leader"],
        )
        .add("public", "공개", "", "공개 파티로 전환 (누구나 참가)", &["open"])
        .add("private", "비공개", "", "비공개 파티로 전환", &["close"])
        .add("info", "정보", "", "파티 상태 보기", &["상태"])
        .add("disband", "해산", "", "파티 해산 (파티장)", &["해체"])
        .add("warp", "소환", "", "로비의 파티원 부르기 (파티장)", &["부르기"])
        .add(
            "battle",
            "팀전",
            "[하위명령]",
            "팀전 메뉴 (/pb 와 동일)",
            &["전투", "배틀"],
        )
        .add("chat", "채팅", "", "파티 전용 채팅 켜기/끄기", &[])
        .add("help", "도움말", "", "명령어 목록 보기", &["?", "명령어"])
}

pub fn battle_subcommands() -> SubCommands {
    SubCommands::new()
        .add("menu", "메뉴", "", "팀전 메뉴 열기", &["gui"])
        .add(
            "random",
            "내전",
            "[킷]",
            "파티 내전 (무작위 팀 분할)",
            &["랜덤", "r"],
        )
        .add(
            "invite",
            "도전",
            "[상대 파티장] [킷]",
            "파티 대항전 도전장 보내기",
            &["challenge", "vs", "도전장"],
        )
        .add("accept", "수락", "", "받은 도전장 수락", &["승낙"])
        .add("deny", "거절", "", "받은 도전장 거절", &["reject"])
        .add(
            "league",
            "리그",
            "[팀당 인원] [킷]",
            "풀리그 진행 (예: /팀전 리그 2 uhc)",
            &["리그전"],
        )
        .add(
            "leave",
            "이탈",
            "",
            "진행 중인 팀전에서 나가기",
            &["나가기", "quit"],
        )
        .add("status", "상태", "", "내 팀전 상태 보기", &["info"])
        .add("help", "도움말", "", "명령어 목록 보기", &["?", "명령어"])
}

pub fn channel_subcommands() -> SubCommands {
    SubCommands::new()
        .add("global", "전체", "", "전체 채팅으로 되돌리기", &["g", "all"])
        .add("friend", "친구", "", "접속 중인 친구에게만 보이기", &["f"])
        .add("party", "파티", "", "같은 파티원에게만 보이기", &["p"])
}

pub fn ignore_subcommands() -> SubCommands {
    SubCommands::new()
        .add(
            "menu",
            "목록",
            "",
            "차단 목록 열기 (GUI에서 클릭하면 해제)",
            &["list"],
        )
        .add(
            "add",
            "추가",
            "[닉네임]",
            "차단 — 채팅 · 귓속말 · 친구 요청 · 파티 초대",
            &["block", "차단", "차단하기"],
        )
        .add(
            "remove",
            "해제",
            "[닉네임]",
            "차단 해제",
            &["unblock", "delete", "삭제", "해제하기"],
        )
        .add("help", "도움말", "", "명령어 목록 보기", &["?", "명령어"])
}

pub fn subcommands_for(label: &str) -> Option<SubCommands> {
    match label {
        "friend" => Some(friend_subcommands()),
        "party" => Some(party_subcommands()),
        "battle" | "team" | "팀전" | "pb" | "partybattle" | "파티전" | "파티배틀" => {
            Some(battle_subcommands())
        }
        "channel" => Some(channel_subcommands()),
        "ignore" => Some(ignore_subcommands()),
        _ => None,
    }
}

// ========================================================================= PvP HUD (Sidebar / Nametag / HP)

pub fn update_pvp_sidebar(inst: &mut Instance, player: Uuid, title: &str, lines: &[&str]) {
    if let Some(mut hud) = inst.hud(player) {
        hud.objective("pvp_sb", &Component::text(title), None);
        hud.display(1, "pvp_sb");
        for (i, line) in lines.iter().enumerate() {
            let prefix = "§r".repeat(i / 16);
            let digit = char::from_digit((i % 16) as u32, 16).unwrap_or('f');
            let entry = format!("{prefix}§{digit}");
            hud.score(
                &entry,
                "pvp_sb",
                (lines.len() - i) as i32,
                Some(&Component::text(*line)),
            );
        }
    }
}

pub fn update_hp_below_name(inst: &mut Instance, viewer: Uuid, target: Uuid, hp: i32, show_hp: bool) {
    let Some(target_name) = inst.player_name(target).map(str::to_owned) else {
        return;
    };
    if let Some(mut hud) = inst.hud(viewer) {
        if show_hp {
            hud.objective("pvp_hp", &Component::text("❤"), None);
            hud.display(2, "pvp_hp");
            hud.score(&target_name, "pvp_hp", hp, None);
        } else {
            hud.remove_objective("pvp_hp");
        }
    }
}

pub fn set_ranked_nametag(inst: &mut Instance, viewer: Uuid, target: Uuid, tier_prefix: &str) {
    let Some(target_name) = inst.player_name(target).map(str::to_owned) else {
        return;
    };
    if let Some(mut hud) = inst.hud(viewer) {
        let team_id = format!("t_{}", target_name.chars().take(12).collect::<String>());
        let proto = hud.protocol();
        hud.team(
            &team_id,
            TeamParams {
                display: SetObjective::blank_title(&team_id, proto),
                options: 0,
                nametag: TeamRule::Always,
                collision: TeamRule::Always,
                color: 15,
                prefix: Component::text(format!("{tier_prefix} ")).to_nbt(proto),
                suffix: Component::text("").to_nbt(proto),
            },
        );
        hud.team_join(&team_id, vec![target_name]);
    }
}

trait ObjectiveHelper {
    fn blank_title(s: &str, proto: i32) -> mc_nbt::Tag;
}

impl ObjectiveHelper for SetObjective {
    fn blank_title(s: &str, proto: i32) -> mc_nbt::Tag {
        Component::text(s).to_nbt(proto)
    }
}

// ========================================================================= Setups & Wiring

pub fn setup_lobby() -> Setup {
    Setup {
        profile: lobby_profile(),
        install: install_lobby_all,
        init: |inst| {
            network::init(inst);
            init_pvp_lobby(inst);
        },
        guard: || Box::new(meteus_sim::guard::NoGuard),
    }
}

pub fn setup_ffa() -> Setup {
    Setup {
        profile: ffa_profile(),
        install: install_ffa_all,
        init: |inst| {
            network::init(inst);
            init_ffa(inst);
        },
        guard: || Box::new(meteus_sim::guard::NoGuard),
    }
}

pub fn setup_uhc() -> Setup {
    Setup {
        profile: uhc_profile(),
        install: install_uhc_all,
        init: |inst| {
            network::init(inst);
            init_uhc(inst);
        },
        guard: || Box::new(meteus_sim::guard::NoGuard),
    }
}

pub fn setup_pot() -> Setup {
    Setup {
        profile: pot_profile(),
        install: install_pot_all,
        init: |inst| {
            network::init(inst);
            init_pot(inst);
        },
        guard: || Box::new(meteus_sim::guard::NoGuard),
    }
}

pub fn setup_underwater() -> Setup {
    Setup {
        profile: arena::profile(meteus_sim::profile::SimProfile::pvp()),
        install: |r| {
            underwater::install(r);
            install_shared_commands(r);
        },
        init: |inst| {
            network::init(inst);
            underwater::init(inst);
        },
        guard: || Box::new(meteus_sim::guard::NoGuard),
    }
}

pub fn setups() -> Vec<(String, Setup)> {
    vec![
        ("pvp_lobby".into(), setup_lobby()),
        ("pvp_ffa".into(), setup_ffa()),
        ("pvp_uhc".into(), setup_uhc()),
        ("pvp_pot".into(), setup_pot()),
        ("pvp_underwater".into(), setup_underwater()),
    ]
}

fn init_ffa(inst: &mut Instance) {
    let content = content::get();
    inst.use_map(&content.ffa_world)
        .expect("validated practice hub map");
    let spot = content.ffa_spawn;
    inst.insert_resource(PvpArenaState::new(SpawnLoc {
        x: spot.x,
        y: spot.y,
        z: spot.z,
        yaw: spot.yaw,
    }));
}

/// Tells the player when a staff command is not for them.
fn is_staff(inst: &Instance, player: Uuid) -> bool {
    let staff = network::context(inst).hub.lock().rank(player).is_staff();
    if !staff {
        inst.send_message(player, &Component::text("관리 권한이 필요합니다."));
    }
    staff
}

fn install_shared_commands(r: &mut Registry) {
    network::install(r);
    r.hooks.command.on(|inst, ev| {
        let cmd = ev
            .line
            .split_whitespace()
            .next()
            .unwrap_or_default()
            .trim_start_matches('/')
            .rsplit(':')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        let remaining = arena::tag_time(inst, ev.player);
        if remaining > 0
            && matches!(
                cmd.as_str(),
                "server"
                    | "lobby"
                    | "spawn"
                    | "hub"
                    | "warp"
                    | "leave"
                    | "rejoin"
                    | "재접속"
                    | "l"
                    | "로비"
                    | "pvplobby"
                    | "pvp"
                    | "uhc"
                    | "난투"
                    | "난투장"
                    | "pot"
                    | "포션"
                    | "ffa"
                    | "연습장"
                    | "연습"
                    | "underwater"
                    | "수중전"
                    | "duel"
                    | "대결"
                    | "1v1"
                    | "ranked"
                    | "rank"
                    | "랭크"
                    | "랭크전"
                    | "spec"
                    | "관전"
                    | "practice"
                    | "team"
                    | "battle"
                    | "pb"
                    | "partybattle"
                    | "팀전"
                    | "파티전"
                    | "파티배틀"
                    | "games"
                    | "game"
                    | "모드"
                    | "menu"
                    | "메뉴"
                    | "tp"
                    | "home"
                    | "back"
                    | "kitadmin"
            )
        {
            ev.cancelled = true;
            inst.send_message(
                ev.player,
                &mc_text::minimessage::parse(&format!(
                    "<red>전투 중에는 이동 명령어를 사용할 수 없습니다! (남은 시간: {:.1}초)</red>",
                    remaining as f64 / 20.0
                )),
            );
            inst.sound_to(ev.player, "minecraft:entity.villager.no", 1.0, 1.0);
        }
    });
    menus::install(r);
    hud::install(r);
    let rules_exec = CommandFn(|inst, player, args| {
        let raw = args.str("args").trim();
        let sub = raw.to_ascii_lowercase();
        match sub.as_str() {
            "gui" | "창" => {
                menus::open(inst, player, menus::Page::Rules);
            }
            "agree" | "accept" | "동의" => {
                lobby::accept_rules(inst, player);
            }
            _ if matches!(sub.split_whitespace().next(), Some("reset" | "초기화")) => {
                if !is_staff(inst, player) {
                    return;
                }
                let target = match raw.split_whitespace().nth(1) {
                    None => Some(player),
                    Some(name) => network::context(inst).hub.lock().online_id(name),
                };
                let Some(target) = target else {
                    inst.send_message(player, &Component::text("플레이어를 찾을 수 없습니다."));
                    return;
                };
                lobby::reset_rules(inst, target);
                inst.send_message(
                    player,
                    &mc_text::minimessage::parse("<yellow>[규칙] 규칙 동의 상태를 초기화했습니다.</yellow>"),
                );
            }
            _ => {
                lobby::send_rules_chat(inst, player);
            }
        }
    });
    for name in ["rules", "규칙", "rule"] {
        let root = r.commands.literal(ROOT, name);
        r.commands.executes(root, rules_exec);
        let arg = r
            .commands
            .argument(root, "args", meteus_sim::commands::Parser::Greedy);
        r.commands.executes(arg, rules_exec);
    }

    let agree_exec = CommandFn(|inst, player, _| {
        lobby::accept_rules(inst, player);
    });
    for name in ["동의", "agree", "accept", "규칙동의"] {
        let cmd = r.commands.literal(ROOT, name);
        r.commands.executes(cmd, agree_exec);
    }

    let hubnpc_exec = CommandFn(|inst, player, args| {
        if !is_staff(inst, player) {
            return;
        }
        // The positions belong to the lobby map; anywhere else this would leave the arena.
        if inst.resource::<lobby::PvpLobbyState>().is_none() {
            inst.send_message(player, &Component::text("PvP 로비에서 실행해 주세요."));
            return;
        }
        let sub = args.str("args").trim();
        if let Some(kind) = lobby::PvpNpcKind::from_alias(sub) {
            let (pos, yaw) = kind.default_pos();
            inst.teleport(player, pos, Some((yaw, 0.0)));
            inst.send_message(
                player,
                &mc_text::minimessage::parse(&format!(
                    "<green>[HubNPC]</green> <white>{}</white> NPC 위치로 이동했습니다.",
                    kind.id()
                )),
            );
            return;
        }
        inst.send_message(
            player,
            &mc_text::minimessage::parse("<gold><bold>[HubNPC 목록]</bold></gold>"),
        );
        for kind in lobby::PvpNpcKind::ALL {
            let (pos, _) = kind.default_pos();
            inst.send_message(
                player,
                &mc_text::minimessage::parse(&format!(
                    "<gray>- <yellow>{}</yellow> ({:.1}, {:.1}, {:.1})</gray>",
                    kind.id(),
                    pos[0],
                    pos[1],
                    pos[2]
                )),
            );
        }
    });
    let hubnpc_cmd = r.commands.literal(ROOT, "hubnpc");
    r.commands.requires(hubnpc_cmd, meteus_sim::perms::STAFF);
    r.commands.executes(hubnpc_cmd, hubnpc_exec);
    let hubnpc_arg = r
        .commands
        .argument(hubnpc_cmd, "args", meteus_sim::commands::Parser::Greedy);
    r.commands.executes(hubnpc_arg, hubnpc_exec);
}

fn install_lobby_all(r: &mut Registry) {
    install_pvp_lobby_hooks(r);
    install_shared_commands(r);
}

fn install_ffa_all(r: &mut Registry) {
    install_ffa_hooks(r);
    install_shared_commands(r);
}

fn install_uhc_all(r: &mut Registry) {
    install_uhc_hooks(r);
    install_shared_commands(r);
}

fn install_pot_all(r: &mut Registry) {
    install_pot_hooks(r);
    install_shared_commands(r);
}

pub fn world_spawn_mapping() -> HashMap<&'static str, &'static str> {
    HashMap::from([
        ("pvp_lobby", "pvp_lobby"),
        ("pvp_ffa", "pvp_kit_arena"),
        ("pvp_uhc", uhc::WORLD_NAME),
        ("pvp_pot", "POT"),
        ("pvp_underwater", underwater::WORLD_NAME),
    ])
}

#[cfg(test)]
pub(crate) mod test_support {
    //! Shared harness for the in-crate unit tests (mirrors `tests/pvp_specs.rs` helpers).
    use super::*;
    use meteus_net::SessionTx;
    use meteus_runtime::Runnable;
    use meteus_sim::{CarryCore, InMsg, PlayerCarry, SimContext};
    use std::path::PathBuf;
    use std::sync::OnceLock;

    pub(crate) fn sim_ctx() -> &'static SimContext {
        static CTX: OnceLock<SimContext> = OnceLock::new();
        CTX.get_or_init(|| {
            let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
            let sched = meteus_runtime::Scheduler::start(1, |_| {});
            sched.shutdown();
            let data = root.join("data");
            let content = root.join("content");
            SimContext {
                sched,
                globals: meteus_sim::globals::Globals::shared(&data).unwrap(),
                maps: meteus_sim::maps::MapStore::shared(&data, &content).unwrap(),
                hub: crossbeam_channel::unbounded().0,
            }
        })
    }

    pub(crate) fn spawn_instance(name: &str, setup: Setup, spawn: ([f64; 3], f32)) -> Instance {
        let ctx = sim_ctx();
        let tpl = ctx.maps.template("lobby2").unwrap();
        Instance::new(ctx, name, tpl, spawn, &setup)
    }

    pub(crate) fn attach(inst: &mut Instance, name: &str) -> Uuid {
        attach_as(inst, name, Uuid::new_v4())
    }

    pub(crate) fn attach_as(inst: &mut Instance, name: &str, uuid: Uuid) -> Uuid {
        let (tx, _rx) = SessionTx::channel(mc_proto::ProtocolVersion::LATEST);
        let core = CarryCore {
            profile: mc_proto::packets::login::GameProfile {
                id: uuid,
                name: name.into(),
                properties: Vec::new(),
            },
            version: mc_proto::ProtocolVersion::LATEST,
            client_info: meteus_net::ClientInformation::default(),
            tx,
            entity_id: sim_ctx().globals.allocate_entity_ids(1),
            perms: 0,
        };
        let mut carry = PlayerCarry::fresh(&core);
        carry.joined = true;
        inst.push_input(InMsg::Attach(Box::new(carry)));
        inst.drain();
        inst.tick();
        uuid
    }

    pub(crate) fn attach_with_rx(
        inst: &mut Instance,
        name: &str,
    ) -> (Uuid, tokio::sync::mpsc::UnboundedReceiver<meteus_net::OutMsg>) {
        let uuid = Uuid::new_v4();
        let (tx, rx) = SessionTx::channel(mc_proto::ProtocolVersion::LATEST);
        let core = CarryCore {
            profile: mc_proto::packets::login::GameProfile {
                id: uuid,
                name: name.into(),
                properties: Vec::new(),
            },
            version: mc_proto::ProtocolVersion::LATEST,
            client_info: meteus_net::ClientInformation::default(),
            tx,
            entity_id: sim_ctx().globals.allocate_entity_ids(1),
            perms: 0,
        };
        let mut carry = PlayerCarry::fresh(&core);
        carry.joined = true;
        inst.push_input(InMsg::Attach(Box::new(carry)));
        inst.drain();
        inst.tick();
        (uuid, rx)
    }

    pub(crate) fn drain_packets(
        rx: &mut tokio::sync::mpsc::UnboundedReceiver<meteus_net::OutMsg>,
    ) -> Vec<(mc_proto::ids::PacketKind, Vec<u8>)> {
        let mut out = Vec::new();
        while let Ok(msg) = rx.try_recv() {
            if let meteus_net::OutMsg::Body(body) = msg
                && let Ok((kind, mut reader)) = mc_proto::packets::split(
                    &body,
                    mc_proto::ProtocolVersion::LATEST,
                    mc_proto::State::Play,
                    mc_proto::Direction::Clientbound,
                )
            {
                out.push((kind, reader.rest().to_vec()));
            }
        }
        out
    }

    pub(crate) fn decode_packets<P: mc_proto::packets::Packet>(
        pkts: &[(mc_proto::ids::PacketKind, Vec<u8>)],
    ) -> Vec<P> {
        pkts.iter()
            .filter(|(kind, _)| *kind == P::KIND)
            .filter_map(|(_, payload)| {
                mc_proto::packets::decode::<P>(
                    mc_proto::Reader::new(payload),
                    mc_proto::ProtocolVersion::LATEST,
                )
                .ok()
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_ranked_nametag_handles_multibyte_names() {
        use mc_proto::ids::PacketKind as K;
        let mut inst = test_support::spawn_instance("pvp_lobby", setup_lobby(), ([0.0; 3], 0.0));
        let (viewer, mut rx) = test_support::attach_with_rx(&mut inst, "RankViewer");
        // 13 bytes total; byte 12 falls inside `글`, which used to panic on a byte slice.
        let target = test_support::attach(&mut inst, "abcdefg한글");
        let _ = test_support::drain_packets(&mut rx);
        set_ranked_nametag(&mut inst, viewer, target, "[LT1]");
        let pkts = test_support::drain_packets(&mut rx);
        assert!(
            pkts.iter().any(|(k, _)| *k == K::PlayClientboundSetPlayerTeam),
            "nametag team update is sent without panicking on a multibyte name"
        );
    }
}
