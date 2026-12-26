//! PvP Sidebar, Ranked ActionBar, Rank-Sorted Nametag, and TabList HUD (`DisplayService.java` port).

use crate::duel::{FightSession, PvpArenaState};
use crate::network::context;
use crate::ranked::{KitRating, OverallRating, Tier, TierPolicy, TierStatus, TierView};
use mc_proto::packets::display::{TeamParams, TeamRule};
use mc_text::minimessage::{Placeholder, parse as mini};
use mc_text::{Component, Named};
use meteus_hub::runtime::now_ms;
use meteus_sim::hooks::Registry;
use meteus_sim::instance::Instance;
use platform_db::ranks::Rank;
use platform_ui::display::{BoardView, named_color_for_rank, rank_tag, ranked_name};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use uuid::Uuid;

pub const MAX_SIDEBAR_LINES: usize = 15;

const LOBBY_KITS: [(&str, &str); 4] = [
    ("SWORD", "🗡 소드"),
    ("AXE", "🪓 도끼"),
    ("UHC", "🪣 UHC"),
    ("POT", "🧪 POT"),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BattleParticipant {
    pub name: String,
    pub ping: i32,
    pub alive: bool,
}

fn escape_mm(s: &str) -> String {
    s.replace('\\', "\\\\").replace('<', "\\<")
}

/// The colour and weight a tier has wherever it is shown (`Tier.uiPrefix`): light enough to be read
/// on a dark ground.
fn tier_look(tier: Tier) -> (Named, bool) {
    match tier {
        Tier::Unranked | Tier::Lt5 => (Named::Gray, false),
        Tier::Ht5 => (Named::White, true),
        Tier::Lt4 => (Named::Green, false),
        Tier::Ht4 => (Named::Green, true),
        Tier::Lt3 => (Named::Aqua, false),
        Tier::Ht3 => (Named::Aqua, true),
        Tier::Lt2 => (Named::LightPurple, false),
        Tier::Ht2 => (Named::LightPurple, true),
        Tier::Lt1 => (Named::Gold, true),
        Tier::Ht1 => (Named::Red, true),
    }
}

/// `[HT3]`, `[RHT3]` for a tier at rest, or `[배치 2/5]` (`TierView.uiLabel`).
pub fn tier_badge_component(view: &TierView) -> Component {
    let (text, (color, bold)) = match view.status {
        TierStatus::Unplaced => (
            format!("[배치 {}/{}]", view.placement_played, view.placement_total),
            (Named::Gray, false),
        ),
        TierStatus::Retired => (format!("[R{}]", view.tier.short_name()), (Named::Gray, false)),
        _ => (format!("[{}]", view.tier.short_name()), tier_look(view.tier)),
    };
    let badge = Component::text(text).color(color);
    if bold { badge.bold(true) } else { badge }
}

/// Formats `랭크: [티어]` without appending tier flavor titles (matches upstream `tierLine`).
pub fn tier_line(view: &TierView) -> Component {
    Component::text("랭크: ")
        .color(Named::Gray)
        .append(tier_badge_component(view))
}

/// Inserts the shared tier line below a leading blank line (or at the top) while
/// keeping total lines within the Minecraft 15-line sidebar limit.
pub fn with_tier_line(mut lines: Vec<Component>, tier: Option<Component>) -> Vec<Component> {
    if let Some(t) = tier {
        let idx = usize::from(lines.first().is_some_and(|c| c.plain().trim().is_empty()));
        lines.insert(idx, t);
    }
    while lines.len() > MAX_SIDEBAR_LINES {
        if lines.last().is_some_and(|c| c.plain().trim().is_empty()) {
            lines.pop();
        } else if let Some(pos) = lines.iter().rposition(|c| c.plain().trim().is_empty()) {
            lines.remove(pos);
        } else {
            lines.pop();
        }
    }
    lines
}

/// The colour of a kit behind the names of those who chose it (`Kit.color`).
pub(crate) fn kit_color(id: &str) -> Named {
    match id.to_ascii_uppercase().as_str() {
        "SWORD" | "SWORD_PVP" | "UNDERWATER" => Named::Aqua,
        "CREEPER" | "SMP" | "BOW" => Named::Green,
        "SUMO" | "UHC" => Named::Gold,
        "COMBO" | "NPOT" => Named::DarkPurple,
        "BOXING" | "MACE" => Named::Yellow,
        "AXE" => Named::Red,
        "DPOT" => Named::LightPurple,
        "VANILLA" => Named::DarkAqua,
        _ => Named::White,
    }
}

/// The key of the title an arena's sidebar has (`content/lang/theme.toml`).
fn arena_title(instance_name: &str) -> &'static str {
    match instance_name {
        "pvp_uhc" => "pvp.title.uhc",
        "pvp_pot" => "pvp.title.pot",
        "pvp_underwater" => "pvp.title.underwater",
        "pvp_ffa" => "pvp.title.ffa",
        _ => "sidebar.title",
    }
}

/// Ticks per second an instance can hold with ticks of this length.
fn tps_text(tick_ms: f64) -> String {
    format!("{:.1}", (1000.0 / tick_ms.max(1.0)).min(20.0))
}

fn kv_line(label: &str, value: &str, value_color: Named) -> Component {
    Component::text(label)
        .color(Named::White)
        .append(Component::text(value).color(value_color))
}

fn address_line(server_address: &str) -> Component {
    Component::text(server_address).color(Named::Gray)
}

fn append_team_block(
    out: &mut Vec<Component>,
    label: &str,
    color: Named,
    members: &[BattleParticipant],
    show_individual: bool,
) {
    let alive = members.iter().filter(|m| m.alive).count();
    out.push(
        Component::text(format!("{label} : "))
            .color(color)
            .append(Component::text(alive.to_string()).color(Named::Green))
            .append(Component::text("/").color(Named::Gray))
            .append(Component::text(format!("{}명", members.len())).color(Named::White)),
    );
    if show_individual {
        for member in members {
            let mut row = Component::text("  ")
                .append(Component::text(&member.name).color(Named::White))
                .append(Component::text(" : ").color(Named::White))
                .append(Component::text(format!("{}ms", member.ping)).color(Named::Green));
            if !member.alive {
                row = row.append(Component::text(" 탈락").color(Named::Gray));
            }
            out.push(row);
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn build_battle_lines(
    mode_label: &str,
    kit_name: &str,
    status: &str,
    team_a_label: &str,
    team_b_label: &str,
    team_a: &[BattleParticipant],
    team_b: &[BattleParticipant],
    match_num: usize,
    total_matches: usize,
    server_address: &str,
) -> Vec<Component> {
    let show_individual = team_a.len() + team_b.len() <= 4;
    let mut out = Vec::with_capacity(14);
    out.push(Component::text(" "));
    out.push(kv_line("킷 : ", kit_name, Named::Yellow));
    out.push(kv_line("방식 : ", mode_label, Named::Yellow));
    out.push(kv_line("상태 : ", status, Named::Yellow));
    append_team_block(&mut out, team_a_label, Named::Aqua, team_a, show_individual);
    append_team_block(&mut out, team_b_label, Named::Red, team_b, show_individual);
    if total_matches > 1 {
        out.push(
            Component::text("경기 : ")
                .color(Named::White)
                .append(Component::text(match_num.to_string()).color(Named::Gold))
                .append(Component::text("/").color(Named::Gray))
                .append(Component::text(total_matches.to_string()).color(Named::Gold)),
        );
    }
    out.push(Component::text("  "));
    out.push(address_line(server_address));
    out.push(Component::text("   "));
    out
}

pub fn build_lobby_lines(
    kills: u64,
    deaths: u64,
    streak: u64,
    best_streak: u64,
    kit_views: &[(&str, Option<TierView>)],
    tps: &str,
    server_address: &str,
) -> Vec<Component> {
    let mut out = Vec::with_capacity(14);
    out.push(Component::text(" "));
    out.push(kv_line("킬 : ", &kills.to_string(), Named::Yellow));
    out.push(kv_line("데스 : ", &deaths.to_string(), Named::Yellow));
    out.push(kv_line("현재 연킬 : ", &streak.to_string(), Named::Green));
    out.push(kv_line("최대 연킬 : ", &best_streak.to_string(), Named::Green));
    out.push(Component::text("  "));
    for (label, view) in kit_views {
        let mut line = Component::text(format!("{label} : ")).color(Named::White);
        if let Some(v) = view {
            line = line.append(tier_badge_component(v));
            if v.status != TierStatus::Unplaced {
                line =
                    line.append(Component::text(format!(" {}", v.rating.round() as i64)).color(Named::Aqua));
            }
        } else {
            line = line.append(Component::text("-").color(Named::Gray));
        }
        out.push(line);
    }
    out.push(Component::text("   "));
    out.push(kv_line("TPS : ", tps, Named::Green));
    out.push(address_line(server_address));
    out.push(Component::text("    "));
    out
}

pub fn build_practice_lines(
    kills: u64,
    deaths: u64,
    streak: u64,
    best_streak: u64,
    tps: &str,
    server_address: &str,
) -> Vec<Component> {
    let total = kills + deaths;
    let win_rate = if total > 0 {
        (kills as f64 / total as f64) * 100.0
    } else {
        0.0
    };
    vec![
        Component::text(" "),
        kv_line("킬 : ", &kills.to_string(), Named::Yellow),
        kv_line("데스 : ", &deaths.to_string(), Named::Yellow),
        kv_line("승률 : ", &format!("{win_rate:.1}%"), Named::Yellow),
        Component::text("  "),
        kv_line("현재 연킬 : ", &streak.to_string(), Named::Green),
        kv_line("최대 연킬 : ", &best_streak.to_string(), Named::Green),
        Component::text("   "),
        kv_line("TPS : ", tps, Named::Green),
        address_line(server_address),
        Component::text("    "),
    ]
}

pub fn build_arena_lines(
    kills: u64,
    deaths: u64,
    streak: u64,
    best_streak: u64,
    players: usize,
    tps: &str,
    server_address: &str,
) -> Vec<Component> {
    let total = kills + deaths;
    let win_rate = if total > 0 {
        (kills as f64 / total as f64) * 100.0
    } else {
        0.0
    };
    vec![
        Component::text(" "),
        kv_line("킬 : ", &kills.to_string(), Named::Yellow),
        kv_line("데스 : ", &deaths.to_string(), Named::Yellow),
        kv_line("승률 : ", &format!("{win_rate:.1}%"), Named::Yellow),
        Component::text("  "),
        kv_line("현재 연킬 : ", &streak.to_string(), Named::Green),
        kv_line("최대 연킬 : ", &best_streak.to_string(), Named::Green),
        kv_line("플레이 인원 수 : ", &format!("{players}명"), Named::Green),
        Component::text("   "),
        kv_line("TPS : ", tps, Named::Green),
        address_line(server_address),
        Component::text("    "),
    ]
}

fn build_duel_lines(
    f: &FightSession,
    kit_name: &str,
    p1_name: &str,
    p1_ping: i32,
    p2_name: &str,
    p2_ping: i32,
    server_address: &str,
) -> Vec<Component> {
    vec![
        Component::text(" "),
        kv_line("킷 : ", kit_name, Named::Yellow),
        Component::text("레드팀 :").color(Named::Red),
        Component::text("  ")
            .append(Component::text(format!("{p1_name} : ")).color(Named::White))
            .append(Component::text(format!("{p1_ping}ms")).color(Named::Green)),
        Component::text("블루팀 :").color(Named::Blue),
        Component::text("  ")
            .append(Component::text(format!("{p2_name} : ")).color(Named::White))
            .append(Component::text(format!("{p2_ping}ms")).color(Named::Green)),
        Component::text(" "),
        kv_line(
            "현재 스코어 : ",
            &format!("{} - {}", f.p1_wins, f.p2_wins),
            Named::Gold,
        ),
        kv_line("승리 점수 : ", &f.settings.target_wins.to_string(), Named::Yellow),
        Component::text("  "),
        address_line(server_address),
        Component::text("   "),
    ]
}

/// Last team payload sent to a viewer for a target, used to skip redundant team packets.
#[derive(Clone, PartialEq)]
struct KnownTeam {
    team_id: String,
    prefix: Component,
    suffix: Component,
    color: i32,
}

#[derive(Default)]
pub struct HudState {
    boards: HashMap<Uuid, BoardView>,
    suppressed_actionbar_until: HashMap<Uuid, u64>,
    last_tab_online: HashMap<Uuid, usize>,
    known_teams: HashMap<Uuid, HashMap<Uuid, KnownTeam>>,
    /// The current tag of each player.
    tags: HashMap<Uuid, Arc<NameTag>>,
}

/// Suppresses the Ranked match score ActionBar briefly so combat/GoldenHead/Boxing feedback remains visible.
pub fn suppress_action_bar(inst: &mut Instance, player: Uuid, ticks: u64) {
    if ticks == 0 {
        return;
    }
    let until = inst.ticks() + ticks;
    if let Some(s) = inst.resource_mut::<HudState>() {
        s.suppressed_actionbar_until
            .entry(player)
            .and_modify(|cur| *cur = (*cur).max(until))
            .or_insert(until);
    }
}

fn is_action_bar_suppressed(inst: &Instance, player: Uuid) -> bool {
    let now = inst.ticks();
    inst.resource::<HudState>()
        .and_then(|s| s.suppressed_actionbar_until.get(&player))
        .is_some_and(|&until| now < until)
}

fn rank_sort_key(rank: Rank) -> &'static str {
    match rank {
        Rank::Owner => "00",
        Rank::Admin => "10",
        Rank::Moderator => "20",
        Rank::Youtuber => "30",
        Rank::Default => "90",
    }
}

fn rank_team_id(rank: Rank, uuid: Uuid) -> String {
    let hex = format!("{:08x}", (uuid.as_u128() >> 96) as u32);
    format!("{}_{}", rank_sort_key(rank), hex)
}

/// ` | 킷` behind the name of a player in the practice arena.
fn selected_kit_suffix(inst: &Instance, player: Uuid) -> Option<Component> {
    if inst.name() != "pvp_ffa" {
        return None;
    }
    let arena = inst.resource::<PvpArenaState>()?;
    let kit_id = arena.selected_kits.get(&player)?;
    let kit = arena.registry.get(kit_id)?;
    let name = Component::text(&kit.display_name).color(kit_color(kit_id));
    Some(Component::text(" | ").color(Named::Gray).append(name))
}

/// The rank tag of a player as the viewers get it.
struct NameTag {
    name: String,
    known: KnownTeam,
}

/// Recomputes the player's tab name and tag, and sends the tag to everyone who has another one.
fn sync_nametag_and_list(inst: &mut Instance, target: Uuid) {
    let Some(target_name) = inst.player_name(target).map(str::to_owned) else {
        return;
    };
    let rank = {
        let ctx = context(inst);
        let h = ctx.hub.lock();
        h.rank(target)
    };
    let suffix = selected_kit_suffix(inst, target).unwrap_or_else(Component::empty);
    let messages = context(inst).messages.clone();
    let list_name = ranked_name(&messages, rank, &target_name).append(suffix.clone());
    inst.set_player_list_name(target, Some(list_name));

    let tag = Arc::new(NameTag {
        name: target_name,
        known: KnownTeam {
            team_id: rank_team_id(rank, target),
            prefix: rank_tag(&messages, rank),
            suffix,
            color: named_color_for_rank(rank) as i32,
        },
    });
    if let Some(s) = inst.resource_mut::<HudState>() {
        s.tags.insert(target, tag.clone());
    }
    for viewer in inst.players() {
        show_nametag(inst, viewer, target, &tag);
    }
}

fn show_nametag(inst: &mut Instance, viewer: Uuid, target: Uuid, tag: &NameTag) {
    let Some(state) = inst.resource_mut::<HudState>() else {
        return;
    };
    let known = state.known_teams.entry(viewer).or_default();
    if known.get(&target) == Some(&tag.known) {
        return;
    }
    let previous = known.insert(target, tag.known.clone());
    let team_id = &tag.known.team_id;
    let stale_team = previous.map(|old| old.team_id).filter(|old| old != team_id);
    if let Some(mut hud) = inst.hud(viewer) {
        if let Some(old) = stale_team {
            hud.team_leave(&old, vec![tag.name.clone()]);
        }
        let proto = hud.protocol();
        hud.team(
            team_id,
            TeamParams {
                display: Component::text(team_id).to_nbt(proto),
                options: 0,
                nametag: TeamRule::Always,
                collision: TeamRule::Never,
                color: tag.known.color,
                prefix: tag.known.prefix.to_nbt(proto),
                suffix: tag.known.suffix.to_nbt(proto),
            },
        );
        hud.team_join(team_id, vec![tag.name.clone()]);
    }
}

fn sync_tab_header_footer(inst: &mut Instance, player: Uuid) {
    let online = context(inst)
        .hub
        .lock()
        .snapshot
        .read()
        .players
        .len()
        .max(inst.players().len());
    let unchanged = inst
        .resource::<HudState>()
        .and_then(|s| s.last_tab_online.get(&player))
        .is_some_and(|&prev| prev == online);
    if unchanged {
        return;
    }
    if let Some(s) = inst.resource_mut::<HudState>() {
        s.last_tab_online.insert(player, online);
    }
    let messages = context(inst).messages.clone();
    let header = messages.get("pvp.tab.header", &[]);
    let footer = messages.get("tab.footer", &[("online", Placeholder::text(online))]);
    if let Some(mut hud) = inst.hud(player) {
        hud.tab_list(&header, &footer);
    }
}

fn compute_tier_line(inst: &Instance, player: Uuid, now: i64) -> Option<Component> {
    let ctx = context(inst);
    let g = ctx.game.lock();
    let profiles = g.ranked.profiles.get(&player)?;
    let cfg = &g.ranked.config;
    let res = OverallRating::compute(profiles, cfg, now);
    let thresholds = g.ranked.overall_thresholds_for(profiles, now);
    let input = OverallRating::input(&res, 0, cfg);
    let view = TierPolicy::view(
        &input,
        &thresholds,
        cfg.demotion_buffer,
        cfg.retired_after_days,
        None,
        now,
    );
    Some(tier_line(&view))
}

fn compute_lobby_kit_views(inst: &Instance, player: Uuid, now: i64) -> Vec<(&'static str, Option<TierView>)> {
    let ctx = context(inst);
    let g = ctx.game.lock();
    let cfg = &g.ranked.config;
    let profiles = g.ranked.profiles.get(&player);
    LOBBY_KITS
        .iter()
        .map(|&(kit_id, label)| {
            let view = profiles.map(|m| {
                let kr = m.get(kit_id).cloned().unwrap_or_else(|| KitRating::initial(cfg));
                let input = TierPolicy::kit_input(&kr, cfg);
                let thresholds = g.ranked.thresholds_for(kit_id);
                let seat = g.ranked.seats.get(kit_id).and_then(|s| s.seat_of(player));
                TierPolicy::view(
                    &input,
                    &thresholds,
                    cfg.demotion_buffer,
                    cfg.retired_after_days,
                    seat,
                    now,
                )
            });
            (label, view)
        })
        .collect()
}

/// `이름 : 승 / 상대 : 승`: a ranked match has this in place of a sidebar.
fn ranked_bar(own: &str, wins: i32, opponent: &str, losses: i32) -> Component {
    mini(&format!(
        "<white>{}</white> <gray>:</gray> <green><bold>{wins}</bold></green> <dark_gray>/</dark_gray> <white>{}</white> <gray>:</gray> <red><bold>{losses}</bold></red>",
        escape_mm(own),
        escape_mm(opponent)
    ))
}

fn render_player(inst: &mut Instance, player: Uuid) {
    let now = now_ms();
    let inst_name = inst.name().to_owned();
    let player_count = inst.players().len();
    let tps = tps_text(inst.last_tick_ms());

    // In 1v1 Ranked matches (`f.ranked`), hide sidebar and show score ActionBar instead.
    if let Some(st) = inst.resource::<PvpArenaState>()
        && let Some(fid) = st.by_player.get(&player)
        && let Some(f) = st.fights.get(fid)
        && f.ranked
    {
        let opp = if f.p1 == player { f.p2 } else { f.p1 };
        let self_name = inst.player_name(player).unwrap_or("나").to_owned();
        let opp_name = inst.player_name(opp).unwrap_or("상대").to_owned();
        let (my_wins, opp_wins) = if f.p1 == player {
            (f.p1_wins, f.p2_wins)
        } else {
            (f.p2_wins, f.p1_wins)
        };
        let boxing = f.settings.kit_id.eq_ignore_ascii_case("BOXING");
        if let Some(s) = inst.resource_mut::<HudState>() {
            s.boards.remove(&player);
        }
        let suppressed = is_action_bar_suppressed(inst, player);
        if let Some(mut hud) = inst.hud(player) {
            hud.remove_objective("pvp_sb");
            if !boxing && !suppressed {
                hud.action_bar(&ranked_bar(&self_name, my_wins, &opp_name, opp_wins));
            }
        }
        sync_tab_header_footer(inst, player);
        return;
    }

    let tier = compute_tier_line(inst, player, now);
    let messages = context(inst).messages.clone();
    let site = messages.address().to_owned();
    let (title, raw_lines) = if let Some(st) = inst.resource::<PvpArenaState>()
        && let Some(b) = st.battle(player)
    {
        let pair = b.current();
        let kit_name = st
            .registry
            .get(&b.kit_id)
            .map_or(b.kit_id.as_str(), |k| k.display_name.as_str())
            .to_owned();
        let make_team = |idx: usize| -> Vec<BattleParticipant> {
            b.teams[idx]
                .iter()
                .map(|&uid| BattleParticipant {
                    name: inst.player_name(uid).unwrap_or("참가자").to_owned(),
                    ping: inst.latency(uid).unwrap_or(0),
                    alive: b.alive.contains(&uid),
                })
                .collect()
        };
        let label_of = |idx: usize| -> String {
            let base = format!("{}팀", idx + 1);
            if b.teams[idx].contains(&player) {
                format!("{base} (내 팀)")
            } else {
                base
            }
        };
        let lines = build_battle_lines(
            b.mode.label(),
            &kit_name,
            b.status(player),
            &label_of(pair[0]),
            &label_of(pair[1]),
            &make_team(pair[0]),
            &make_team(pair[1]),
            b.match_index + 1,
            b.schedule.len(),
            &site,
        );
        ("pvp.title.battle", lines)
    } else if let Some(st) = inst.resource::<PvpArenaState>()
        && let Some(fid) = st.by_player.get(&player)
        && let Some(f) = st.fights.get(fid)
        && !f.practice
    {
        let p1_name = inst.player_name(f.p1).unwrap_or("레드").to_owned();
        let p2_name = inst.player_name(f.p2).unwrap_or("블루").to_owned();
        let p1_ping = inst.latency(f.p1).unwrap_or(0);
        let p2_ping = inst.latency(f.p2).unwrap_or(0);
        let kit_name = st
            .registry
            .get(&f.settings.kit_id)
            .map_or(f.settings.kit_id.as_str(), |k| k.display_name.as_str())
            .to_owned();
        (
            "pvp.title.duel",
            build_duel_lines(f, &kit_name, &p1_name, p1_ping, &p2_name, p2_ping, &site),
        )
    } else {
        let stats = context(inst)
            .game
            .lock()
            .stats
            .get(&player)
            .cloned()
            .unwrap_or_default();
        if inst_name == "pvp_lobby" {
            let kit_views = compute_lobby_kit_views(inst, player, now);
            (
                arena_title(&inst_name),
                build_lobby_lines(
                    stats.kills,
                    stats.deaths,
                    stats.streak,
                    stats.best_streak,
                    &kit_views,
                    &tps,
                    &site,
                ),
            )
        } else if inst_name == "pvp_ffa" {
            (
                arena_title(&inst_name),
                build_practice_lines(
                    stats.kills,
                    stats.deaths,
                    stats.streak,
                    stats.best_streak,
                    &tps,
                    &site,
                ),
            )
        } else {
            (
                arena_title(&inst_name),
                build_arena_lines(
                    stats.kills,
                    stats.deaths,
                    stats.streak,
                    stats.best_streak,
                    player_count,
                    &tps,
                    &site,
                ),
            )
        }
    };

    let title = messages.get(title, &[]);
    let lines = with_tier_line(raw_lines, tier);
    let mut board = inst
        .resource_mut::<HudState>()
        .and_then(|s| s.boards.remove(&player))
        .unwrap_or_else(|| BoardView::new("pvp_sb"));
    if let Some(mut hud) = inst.hud(player) {
        board.update_custom(&mut hud, &title, &lines);
    }
    if let Some(s) = inst.resource_mut::<HudState>() {
        s.boards.insert(player, board);
    }
    sync_tab_header_footer(inst, player);
}

/// `+ RANK name` to everyone in PvP when someone comes to it and `- RANK name` when they are gone
/// (`ConnectionListener`); not on the way from one arena to another, and not between players who
/// blocked each other.
fn announce_presence(inst: &Instance) {
    let ctx = context(inst);
    let mut hub = ctx.hub.lock();
    let mut game = ctx.game.lock();
    let here: HashSet<Uuid> = {
        let snapshot = hub.snapshot.read();
        let players = snapshot.players.iter();
        players
            .filter(|(_, who)| who.instance.starts_with("pvp_"))
            .map(|(&u, _)| u)
            .collect()
    };
    let mut news = Vec::new();
    for &u in here.iter().filter(|u| !game.present.contains_key(u)) {
        let name = ranked_name(&ctx.messages, hub.rank(u), hub.name(u));
        news.push((u, "join.announce", name));
    }
    for (u, _, name) in &news {
        game.present.insert(*u, name.clone());
    }
    game.present.retain(|u, name| {
        let stays = here.contains(u);
        if !stays {
            news.push((*u, "leave.announce", name.clone()));
        }
        stays
    });
    drop(game);
    for (who, key, name) in news {
        let line = ctx.messages.get(key, &[("who", Placeholder::Component(name))]);
        for &viewer in &here {
            if viewer == who || !hub.friends.blocked_either_way(viewer, who) {
                hub.notify(viewer, line.clone());
            }
        }
    }
}

pub(crate) fn install(r: &mut Registry) {
    r.hooks.join.on(|inst, ev| {
        if inst.resource::<crate::network::Context>().is_some() {
            sync_nametag_and_list(inst, ev.player);
            // The tags of the others are new to this viewer only. Syncing everyone with everyone
            // on each join took over 10 seconds when hundreds arrived at once.
            for other in inst.players() {
                if other == ev.player {
                    continue;
                }
                let tag = inst
                    .resource::<HudState>()
                    .and_then(|s| s.tags.get(&other).cloned());
                match tag {
                    Some(tag) => show_nametag(inst, ev.player, other, &tag),
                    None => sync_nametag_and_list(inst, other),
                }
            }
            render_player(inst, ev.player);
        }
    });
    r.hooks.leave.on(|inst, ev| {
        let p = ev.player;
        let name = inst.player_name(p).map(str::to_owned);
        inst.set_player_list_name(p, None);
        if let Some(s) = inst.resource_mut::<HudState>() {
            s.boards.remove(&p);
            s.suppressed_actionbar_until.remove(&p);
            s.last_tab_online.remove(&p);
            s.known_teams.remove(&p);
            s.tags.remove(&p);
        }
        if let Some(pname) = name {
            for viewer in inst.players() {
                if viewer == p {
                    continue;
                }
                let stale = inst
                    .resource_mut::<HudState>()
                    .and_then(|s| s.known_teams.get_mut(&viewer)?.remove(&p));
                if let Some(team) = stale
                    && let Some(mut hud) = inst.hud(viewer)
                {
                    hud.team_leave(&team.team_id, vec![pname.clone()]);
                }
            }
        }
    });
    r.hooks.tick.on(|inst, _| {
        if inst.name() == "pvp_lobby"
            && inst.ticks().is_multiple_of(20)
            && inst.resource::<crate::network::Context>().is_some()
        {
            announce_presence(inst);
        }
        if !inst.ticks().is_multiple_of(10) || inst.resource::<crate::network::Context>().is_none() {
            return;
        }
        let players = inst.players();
        let sync_tags = inst.ticks().is_multiple_of(40);
        for p in players {
            if sync_tags {
                sync_nametag_and_list(inst, p);
            }
            render_player(inst, p);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lobby::{HUB_SPAWN, HUB_YAW};
    use crate::test_support::{attach_with_rx, decode_packets, drain_packets, spawn_instance};
    use mc_proto::ids::PacketKind as K;
    use mc_proto::packets::display::{SetPlayerTeam, TeamAction};
    use mc_text::layout::marked;
    use meteus_runtime::Runnable;

    #[test]
    fn tps_line_follows_the_tick_length() {
        assert_eq!(tps_text(0.0), "20.0");
        assert_eq!(tps_text(50.0), "20.0");
        assert_eq!(tps_text(100.0), "10.0");
    }

    /// The title and the lines a player sees, with their looks.
    fn sidebar(inst: &Instance, player: Uuid) -> (String, Vec<String>) {
        let state = inst.resource::<HudState>().unwrap();
        let (title, lines) = state.boards[&player].shown().unwrap();
        let first = title.extra.first().and_then(|c| c.style.bold);
        assert_eq!(title.style.bold.or(first), Some(true));
        println!("[{}]\n{}", title.plain(), {
            let lines: Vec<String> = lines.iter().map(marked).collect();
            lines.join("\n")
        });
        (title.plain(), lines.iter().map(marked).collect())
    }

    /// Someone with 3 kills, a death and the ratings of a newcomer in an arena of its own.
    fn arena(name: &str, setup: meteus_sim::hooks::Setup) -> (Instance, Uuid) {
        let mut inst = spawn_instance(name, setup, (HUB_SPAWN, HUB_YAW));
        let player = crate::test_support::attach(&mut inst, "Hero");
        {
            let ctx = context(&inst);
            let mut game = ctx.game.lock();
            let stats = game.stats.entry(player).or_default();
            (stats.kills, stats.deaths, stats.streak, stats.best_streak) = (3, 1, 2, 3);
            game.ranked.profiles.entry(player).or_default();
        }
        render_player(&mut inst, player);
        (inst, player)
    }

    const TOTALS: [&str; 7] = [
        "<white> ",
        "<gray>랭크: [배치 0/5]",
        "<white>킬 : <yellow>3",
        "<white>데스 : <yellow>1",
        "<white>승률 : <yellow>75.0%",
        "<white>  ",
        "<white>현재 연킬 : <green>2",
    ];
    const FOOT: [&str; 4] = [
        "<white>   ",
        "<white>TPS : <green>20.0",
        "<gray>meteus.ggm.kr",
        "<white>    ",
    ];

    #[test]
    fn the_sidebars_of_the_lobby_and_every_arena_are_the_ones_of_the_plugin() {
        let (inst, p) = arena("pvp_lobby", crate::setup_lobby());
        let (title, lines) = sidebar(&inst, p);
        assert_eq!(title, "METEUS");
        assert_eq!(
            lines,
            [
                "<white> ",
                "<gray>랭크: [배치 0/5]",
                "<white>킬 : <yellow>3",
                "<white>데스 : <yellow>1",
                "<white>현재 연킬 : <green>2",
                "<white>최대 연킬 : <green>3",
                "<white>  ",
                "<white>🗡 소드 : <gray>[배치 0/5]",
                "<white>🪓 도끼 : <gray>[배치 0/5]",
                "<white>🪣 UHC : <gray>[배치 0/5]",
                "<white>🧪 POT : <gray>[배치 0/5]",
                "<white>   ",
                "<white>TPS : <green>20.0",
                "<gray>meteus.ggm.kr",
                "<white>    ",
            ]
        );
        let (inst, p) = arena("pvp_ffa", crate::setup_ffa());
        let (title, lines) = sidebar(&inst, p);
        assert_eq!(title, "연습장");
        let own = ["<white>최대 연킬 : <green>3"];
        assert_eq!(lines, [&TOTALS[..], &own, &FOOT].concat());
        for (name, setup, titled) in [
            ("pvp_uhc", crate::setup_uhc(), "난투장"),
            ("pvp_pot", crate::setup_pot(), "POT"),
            ("pvp_underwater", crate::setup_underwater(), "수중전"),
        ] {
            let (inst, p) = arena(name, setup);
            let (title, lines) = sidebar(&inst, p);
            assert_eq!(title, titled);
            let own = [
                "<white>최대 연킬 : <green>3",
                "<white>플레이 인원 수 : <green>1명",
            ];
            assert_eq!(lines, [&TOTALS[..], &own, &FOOT].concat(), "{name}");
        }
    }

    #[test]
    fn duels_team_battles_and_ranked_matches_show_their_score() {
        let (mut inst, red) = arena("pvp_ffa", crate::setup_ffa());
        let blue = crate::test_support::attach(&mut inst, "Rival");
        inst.resource_scope(|inst, st: &mut PvpArenaState| {
            let settings = crate::duel::DuelSettings::from_kit(st.registry.get("SWORD").unwrap(), 3);
            st.start_fight(inst, red, blue, settings, false).unwrap()
        });
        render_player(&mut inst, red);
        let (title, lines) = sidebar(&inst, red);
        assert_eq!(title, "듀얼");
        assert_eq!(
            lines,
            [
                "<white> ",
                "<gray>랭크: [배치 0/5]",
                "<white>킷 : <yellow>소드",
                "<red>레드팀 :",
                "<white>  Hero : <green>0ms",
                "<blue>블루팀 :",
                "<white>  Rival : <green>0ms",
                "<white> ",
                "<white>현재 스코어 : <gold>0 - 0",
                "<white>승리 점수 : <yellow>3",
                "<white>  ",
                "<gray>meteus.ggm.kr",
                "<white>   ",
            ]
        );

        let member = |name: &str, alive| BattleParticipant {
            name: name.into(),
            ping: 30,
            alive,
        };
        let (a, b) = ([member("Hero", true)], [member("Rival", false)]);
        let site = "meteus.ggm.kr";
        let lines = build_battle_lines(
            "리그전",
            "소드",
            "1팀 vs 2팀",
            "1팀 (내 팀)",
            "2팀",
            &a,
            &b,
            2,
            3,
            site,
        );
        let lines: Vec<String> = lines.iter().map(marked).collect();
        println!("[팀전]\n{}", lines.join("\n"));
        assert_eq!(
            lines,
            [
                "<white> ",
                "<white>킷 : <yellow>소드",
                "<white>방식 : <yellow>리그전",
                "<white>상태 : <yellow>1팀 vs 2팀",
                "<aqua>1팀 (내 팀) : <green>1<gray>/<white>1명",
                "<white>  Hero : <green>30ms",
                "<red>2팀 : <green>0<gray>/<white>1명",
                "<white>  Rival : <green>30ms<gray> 탈락",
                "<white>경기 : <gold>2<gray>/<gold>3",
                "<white>  ",
                "<gray>meteus.ggm.kr",
                "<white>   ",
            ]
        );
        assert_eq!(
            marked(&ranked_bar("He<ro", 1, "Rival", 0)),
            "<white>He<ro<white> <gray>:<white> <green*>1<white> <dark_gray>/<white> Rival <gray>:<white> <red*>0"
                .replace("He<ro<white> ", "He<ro ")
        );
    }

    #[test]
    fn tier_badges_have_the_bright_colours() {
        let view = |tier, status| TierView {
            tier,
            status,
            rating: 1500.0,
            state: 0,
            placement_played: 2,
            placement_total: 5,
            verify_played: 0,
            verify_total: 0,
            seat_rank: 0,
            next_threshold: 0.0,
            demotion_line: 0.0,
        };
        for (tier, look) in [
            (Tier::Lt5, "<gray>[LT5]"),
            (Tier::Ht5, "<white*>[HT5]"),
            (Tier::Lt4, "<green>[LT4]"),
            (Tier::Ht4, "<green*>[HT4]"),
            (Tier::Lt3, "<aqua>[LT3]"),
            (Tier::Ht3, "<aqua*>[HT3]"),
            (Tier::Lt2, "<light_purple>[LT2]"),
            (Tier::Ht2, "<light_purple*>[HT2]"),
            (Tier::Lt1, "<gold*>[LT1]"),
            (Tier::Ht1, "<red*>[HT1]"),
        ] {
            assert_eq!(
                marked(&tier_badge_component(&view(tier, TierStatus::Placed))),
                look
            );
            let rest = marked(&tier_badge_component(&view(tier, TierStatus::Retired)));
            assert_eq!(rest, format!("<gray>[R{}]", tier.short_name()));
        }
        let new = view(Tier::Unranked, TierStatus::Unplaced);
        assert_eq!(marked(&tier_line(&new)), "<gray>랭크: [배치 2/5]");
    }

    #[test]
    fn coming_and_going_is_announced_once_to_everyone_in_pvp() {
        let mut inst = spawn_instance("pvp_lobby", crate::setup_lobby(), (HUB_SPAWN, HUB_YAW));
        let watcher = crate::test_support::attach(&mut inst, "Watcher");
        // What the hub delivers with the next tick of the network.
        let chat = |inst: &Instance| -> Vec<String> {
            let ctx = context(inst);
            let lines = ctx.hub.lock().mailbox.remove(&watcher).unwrap_or_default();
            lines.iter().map(marked).filter(|l| l.contains("Guest")).collect()
        };
        for _ in 0..40 {
            inst.tick();
        }
        assert!(chat(&inst).is_empty());
        let guest = crate::test_support::attach(&mut inst, "Guest");
        for _ in 0..60 {
            inst.tick();
        }
        assert_eq!(chat(&inst), ["<green>+ <gray>Guest"]);
        inst.push_input(meteus_sim::InMsg::Disconnected { player: guest });
        inst.drain();
        for _ in 0..60 {
            inst.tick();
        }
        assert_eq!(chat(&inst), ["<red>- <gray>Guest"]);
    }

    #[test]
    fn a_newcomer_gets_every_tag_and_the_others_only_the_new_one() {
        let mut inst = spawn_instance("pvp_lobby", crate::setup_lobby(), (HUB_SPAWN, HUB_YAW));
        let (_, mut first) = attach_with_rx(&mut inst, "HudFirst");
        for n in 0..4 {
            crate::test_support::attach(&mut inst, &format!("HudOther{n}"));
        }
        let _ = drain_packets(&mut first);
        let (_, mut last) = attach_with_rx(&mut inst, "HudLast");
        let added = |rx: &mut _| -> usize {
            let teams: Vec<SetPlayerTeam> = decode_packets(&drain_packets(rx));
            let add = |t: &&SetPlayerTeam| matches!(t.action, TeamAction::Add(..));
            teams.iter().filter(add).count()
        };
        assert_eq!(added(&mut last), 6);
        assert_eq!(added(&mut first), 1);
    }

    #[test]
    fn nametag_team_cache_initializes_dedups_and_cleans_up() {
        let mut inst = spawn_instance("pvp_lobby", crate::setup_lobby(), (HUB_SPAWN, HUB_YAW));
        let (viewer, mut rx) = attach_with_rx(&mut inst, "HudViewer");
        let target = crate::test_support::attach(&mut inst, "HudTarget");
        let _ = drain_packets(&mut rx);

        // Join bookkeeping is now populated (`known_teams` used to stay empty forever).
        assert!(
            inst.resource::<HudState>()
                .unwrap()
                .known_teams
                .get(&viewer)
                .is_some_and(|known| known.contains_key(&target)),
            "known_teams must record viewer -> target after join sync"
        );

        // Re-syncing unchanged rank/kit must not re-send team packets.
        sync_nametag_and_list(&mut inst, target);
        let pkts = drain_packets(&mut rx);
        assert!(
            !pkts.iter().any(|(k, _)| *k == K::PlayClientboundSetPlayerTeam),
            "unchanged nametag team must not be re-sent"
        );

        // A changed payload (e.g. kit suffix in `pvp_ffa`) is sent once.
        inst.resource_mut::<HudState>()
            .unwrap()
            .known_teams
            .get_mut(&viewer)
            .unwrap()
            .get_mut(&target)
            .unwrap()
            .suffix = Component::text(" | SWORD");
        sync_nametag_and_list(&mut inst, target);
        let pkts = drain_packets(&mut rx);
        let teams: Vec<SetPlayerTeam> = decode_packets(&pkts);
        let expected_team = rank_team_id(platform_db::ranks::Rank::Default, target);
        assert_eq!(teams.len(), 2, "changed team sends update + join");
        assert!(teams.iter().all(|team| team.name == expected_team));

        // Leaving removes the cached team and tells viewers to leave the old team.
        inst.push_input(meteus_sim::InMsg::Disconnected { player: target });
        inst.drain();
        assert!(
            !inst
                .resource::<HudState>()
                .unwrap()
                .known_teams
                .get(&viewer)
                .is_some_and(|known| known.contains_key(&target)),
            "leaving target must be removed from viewer cache"
        );
        let pkts = drain_packets(&mut rx);
        let teams: Vec<SetPlayerTeam> = decode_packets(&pkts);
        assert!(
            teams
                .iter()
                .any(|team| matches!(team.action, TeamAction::Leave(_))),
            "leaving target must emit a team leave packet"
        );
    }
}
