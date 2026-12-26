//! The plugin's commands (`FFACommands`, `DuelCommand`, `RankedCommand`, `SocialCommands`) with
//! their Korean names, help and completion.
use super::social::carry_out;
use super::*;
use crate::ranked::{CalibrationSource, SCOPE_OVERALL, SCOPE_POOLED, Tier, normalize_kit};
use crate::{SubCommands, subcommands_for};
use meteus_hub::runtime::now_ms;
use meteus_hub::social::Channel;
use meteus_sim::commands::{Parser, ROOT};
use meteus_sim::hooks::{CommandFn, CommandPreprocess};

/// The ranked kits commands offer.
const RANKED: [&str; 5] = ["SWORD", "AXE", "NPOT", "UHC", "POT"];

/// Says why the player cannot, or nothing.
fn refused(inst: &Instance, p: Uuid, action: &str, spectating: bool) -> bool {
    match restriction(inst, p, action, spectating) {
        Some(reason) => {
            refuse(inst, p, &reason);
            true
        }
        None => false,
    }
}

fn page(inst: &mut Instance, p: Uuid, action: &str, to: Page) {
    if !refused(inst, p, action, false) {
        open(inst, p, to);
    }
}

/// Somebody with PvP records, online or not.
fn find(inst: &Instance, p: Uuid, name: &str) -> Option<Uuid> {
    let ctx = context(inst);
    let online = ctx.hub.lock().online_id(name);
    let found = online.or_else(|| ctx.game.lock().known_id(name));
    if found.is_none() {
        say(inst, p, "common.no-player", &[("name", txt(name))]);
    }
    found
}

fn find_kit(inst: &Instance, p: Uuid, name: &str) -> Option<String> {
    let kit = context(inst).game.lock().kits.find(name).map(|k| k.id.clone());
    if kit.is_none() {
        say(inst, p, "common.no-kit", &[("name", txt(name))]);
    }
    kit
}

fn is_admin(inst: &Instance, p: Uuid) -> bool {
    let ok = admin::allowed(&context(inst).hub.lock(), p);
    if !ok {
        say(inst, p, "common.no-permission", &[]);
    }
    ok
}

/// Walks to another PvP hub. A spectator may be on the way out.
fn travel(inst: &mut Instance, p: Uuid, target: &'static str, action: &str, spectating: bool) {
    if refused(inst, p, action, spectating) {
        return;
    }
    let watching = inst
        .resource::<PvpArenaState>()
        .is_some_and(|st| st.spectators.contains(&p));
    if watching {
        inst.resource_scope(|inst, st: &mut PvpArenaState| st.set_spectator(inst, p, false));
    }
    close(inst, p);
    if target != inst.name() {
        inst.transfer(p, target);
    }
}

// ------------------------------------------------------------------ duels

fn duel(inst: &mut Instance, p: Uuid, raw: &str) {
    let mut words = raw.split_whitespace();
    let Some(first) = words.next() else {
        page(
            inst,
            p,
            "대결을 신청할",
            Page::Input(Request::Duel, Box::new(Page::Main)),
        );
        return;
    };
    let second = words.next();
    let answer = match first.to_lowercase().as_str() {
        "help" | "도움말" | "?" => return say(inst, p, "duel.help", &[]),
        "accept" | "수락" => Some(true),
        "deny" | "거절" | "decline" => Some(false),
        _ => None,
    };
    let ctx = context(inst);
    let online = |name: &str| {
        let q = ctx.hub.lock().online_id(name);
        if q.is_none() {
            say(inst, p, "common.no-player", &[("name", txt(name))]);
        }
        q
    };
    if let Some(accept) = answer {
        let from = match second.map(online) {
            Some(None) => return,
            Some(from) => from,
            None => None,
        };
        if accept && refused(inst, p, "대결을 수락할", false) {
            return;
        }
        let mut h = ctx.hub.lock();
        let outcome = ctx.game.lock().duel_reply(&mut h, p, from, accept);
        reply(&mut h, p, "duel", outcome);
        return;
    }
    let Some(q) = online(first) else {
        return;
    };
    if refused(inst, p, "대결을 신청할", false) {
        return;
    }
    let to = {
        let mut h = ctx.hub.lock();
        let g = ctx.game.lock();
        if let Some(reason) = g.duel_refusal(&h, p, q) {
            reply(&mut h, p, "duel", Err(reason));
            return;
        }
        let kit = second.map(|name| (name, g.kits.find(name)));
        if let Some((name, None)) = kit {
            drop(g);
            drop(h);
            return say(inst, p, "common.no-kit", &[("name", txt(name))]);
        }
        matches::duel_page(&g, p, q, kit.and_then(|k| k.1))
    };
    open(inst, p, to);
}

// ------------------------------------------------------------------ party battles

fn battle(inst: &mut Instance, p: Uuid, raw: &str) {
    let mut words = raw.split_whitespace();
    let Some(first) = words.next() else {
        return open(inst, p, Page::Team(TeamPage::Mode));
    };
    let subs = crate::battle_subcommands();
    if !subs.is_known(Some(first)) {
        return unknown(inst, p, "battle", first, &subs);
    }
    let sub = subs.resolve(first);
    let ctx = context(inst);
    match sub.as_str() {
        "menu" => return open(inst, p, Page::Team(TeamPage::Mode)),
        "help" => return help(inst, p, "battle", &subs),
        "status" => {
            let status = inst
                .resource::<PvpArenaState>()
                .and_then(|s| s.battle(p))
                .map(|b| (b.mode.label(), b.status(p).to_owned()));
            return match status {
                Some((mode, status)) => {
                    let args = [("mode", txt(mode)), ("status", txt(status))];
                    say(inst, p, "battle.status", &args);
                }
                None => say(inst, p, "battle.no-status", &[]),
            };
        }
        "leave" => return social::withdraw(inst, p, None),
        _ => {}
    }
    if refused(inst, p, "팀전을 시작할", false) {
        return;
    }
    let mut kit_name = words.next();
    let mut size = 2;
    let mut against = None;
    match sub.as_str() {
        "league" => {
            if let Some(text) = kit_name {
                let Ok(n) = text.parse::<usize>() else {
                    return say(inst, p, "battle.usage-league", &[]);
                };
                if !(1..=8).contains(&n) {
                    return say(inst, p, "battle.usage-size", &[]);
                }
                size = n;
                kit_name = words.next();
            }
        }
        "invite" => {
            let Some(name) = kit_name else {
                return say(inst, p, "battle.usage-invite", &[]);
            };
            let Some(q) = ctx.hub.lock().online_id(name) else {
                return say(inst, p, "common.no-player", &[("name", txt(name))]);
            };
            against = Some(q);
            kit_name = words.next();
        }
        _ => {}
    }
    let kit = {
        let g = ctx.game.lock();
        let own = g.selected.get(&p).map_or("SWORD", String::as_str);
        kit_name.unwrap_or(own).to_owned()
    };
    let accepting = matches!(sub.as_str(), "accept" | "deny");
    let Some(kit) = (if accepting {
        Some(kit)
    } else {
        find_kit(inst, p, &kit)
    }) else {
        return;
    };
    let ok = {
        let mut h = ctx.hub.lock();
        let mut g = ctx.game.lock();
        let outcome = match (sub.as_str(), against) {
            ("accept" | "deny", _) => g.challenge_reply(&mut h, p, sub == "accept"),
            (_, Some(q)) => g.challenge(&mut h, p, q, &kit),
            ("league", _) => g.start_team(&h, p, BattleMode::League, &kit, size),
            _ => g.start_team(&h, p, BattleMode::Random, &kit, 1),
        };
        reply(&mut h, p, "battle", outcome)
    };
    let sound = if ok {
        "minecraft:block.anvil.use"
    } else {
        "minecraft:entity.villager.no"
    };
    inst.sound_to(p, sound, 0.7, 1.2);
}

// ------------------------------------------------------------------ ranked

fn is_overall(scope: &str) -> bool {
    scope == "종합" || scope.eq_ignore_ascii_case("overall") || scope == SCOPE_OVERALL
}

fn top(inst: &Instance, p: Uuid, scope: &str) {
    let overall = is_overall(scope);
    let now = now_ms();
    let ctx = context(inst);
    let (title, rows) = {
        let h = ctx.hub.lock();
        let g = ctx.game.lock();
        let rows = if overall {
            g.ranked.top_overall(10, now)
        } else if g.ranked_kit(&normalize_kit(scope)).is_some() {
            g.ranked.top_kit(&normalize_kit(scope), 10, now)
        } else {
            drop((g, h));
            return say(inst, p, "common.no-kit", &[("name", txt(scope))]);
        };
        let title = if overall {
            "서버 종합".to_owned()
        } else {
            g.ranked_display(scope)
        };
        let rows: Vec<_> = rows.into_iter().map(|r| (g.name(&h, r.uuid), r)).collect();
        (title, rows)
    };
    say(inst, p, "rank-top.title", &[("scope", txt(title))]);
    if rows.is_empty() {
        say(inst, p, "rank-top.none", &[]);
    }
    for (i, (name, r)) in rows.into_iter().enumerate() {
        let args = [
            ("place", txt(i + 1)),
            ("name", txt(name)),
            ("tier", mini(r.view.ui_label())),
            ("rating", txt(r.view.display_rating())),
            ("wins", txt(r.wins)),
            ("losses", txt(r.losses)),
        ];
        say(inst, p, "rank-top.row", &args);
    }
}

fn tiers(inst: &Instance, p: Uuid, scope: &str) {
    let overall = is_overall(scope);
    let ctx = context(inst);
    let g = ctx.game.lock();
    let kit = normalize_kit(scope);
    if !overall && g.ranked_kit(&kit).is_none() {
        drop(g);
        return say(inst, p, "common.no-kit", &[("name", txt(scope))]);
    }
    let d = g
        .ranked
        .distribution((!overall).then_some(kit.as_str()), now_ms());
    let cfg = g.ranked.config.clone();
    let title = if overall {
        "서버 종합".to_owned()
    } else {
        g.ranked_display(&kit)
    };
    drop(g);
    say(inst, p, "tier-table.title", &[("scope", txt(title))]);
    let args = [("days", txt(cfg.active_days)), ("count", txt(d.total))];
    say(inst, p, "tier-table.info", &args);
    for tier in Tier::all().rev() {
        let index = tier.index();
        let count = d.counts.get(&tier).copied().unwrap_or(0);
        let ratio = count as f64 / d.total.max(1) as f64;
        let rule = match tier {
            Tier::Ht1 => "LT2 자격자 1위 (딱 1명)".to_owned(),
            Tier::Lt1 => "LT2 자격자 상위 좌석".to_owned(),
            Tier::Ht2 => "LT1 다음 좌석".to_owned(),
            _ => {
                let i = index as usize;
                let share = |i: usize| cfg.target_top_share.get(i).copied().unwrap_or(0.0);
                let above = if i == 0 { 1.0 } else { share(i - 1) };
                let range = if i == 0 {
                    format!("~{:.0}", d.thresholds[0] - 1.0)
                } else {
                    format!("{:.0}+", d.thresholds[i - 1])
                };
                let seats = if tier == Tier::Lt2 { ", 좌석 포함" } else { "" };
                format!(
                    "{range} <dark_gray>(목표 {:.1}%{seats})</dark_gray>",
                    (above - share(i)) * 100.0
                )
            }
        };
        let args = [
            ("tier", mini(tier.ui_prefix())),
            ("title", txt(tier.title())),
            ("count", txt(count)),
            ("percent", txt(percent(ratio))),
            ("rule", mini(rule)),
        ];
        say(inst, p, "tier-table.row", &args);
    }
    let args = [
        ("matches", txt(cfg.high_tier_min_matches)),
        ("buffer", txt(format!("{:.0}", cfg.demotion_buffer))),
    ];
    say(inst, p, "tier-table.footer", &args);
}

fn set_rating(inst: &Instance, p: Uuid, words: &[&str]) {
    let [name, kit, rating, rest @ ..] = words else {
        return say(inst, p, "rank-admin.usage-set", &[]);
    };
    let ctx = context(inst);
    let Some(target) = ctx.hub.lock().online_id(name) else {
        return say(inst, p, "rank-admin.offline", &[("name", txt(name))]);
    };
    let number = |s: &str| s.parse::<f64>().ok().filter(|v| v.is_finite());
    let rating = number(rating).filter(|r| (0.0..=4000.0).contains(r));
    let rd = rest
        .first()
        .map(|s| number(s).filter(|r| (30.0..=500.0).contains(r)));
    let Some(rating) = rating else {
        return say(inst, p, "rank-admin.bad-rating", &[]);
    };
    if rd == Some(None) {
        return say(inst, p, "rank-admin.bad-rd", &[]);
    }
    let kit = normalize_kit(kit);
    let mut h = ctx.hub.lock();
    let mut g = ctx.game.lock();
    if g.ranked_kit(&kit).is_none() {
        drop((g, h));
        return say(inst, p, "common.no-kit", &[("name", txt(kit))]);
    }
    let now = now_ms();
    let k = g.ranked.admin_set(target, &kit, rating, rd.flatten(), now);
    g.save_rating(target, &kit);
    g.save_stats(target);
    let view = g.ranked.kit_view(target, &kit, now);
    let args = [
        ("name", txt(h.name(target))),
        ("kit", txt(g.ranked_display(&kit))),
        ("rating", txt(format!("{:.0}", k.rating))),
        ("rd", txt(format!("{:.0}", k.rd))),
        ("tier", mini(view.ui_label())),
        ("played", txt(view.placement_played)),
        ("total", txt(view.placement_total)),
    ];
    say(inst, p, "rank-admin.set", &args);
    if !view.placed() {
        say(inst, p, "rank-admin.unplaced", &args);
    }
    let told = [
        ("kit", Placeholder::Text(g.ranked_display(&kit))),
        ("rating", Placeholder::Text(format!("{:.0}", k.rating))),
    ];
    g.chat(&mut h, target, "rank-admin.changed", &told);
}

fn reset_rating(inst: &Instance, p: Uuid, words: &[&str]) {
    let Some(name) = words.first() else {
        return say(inst, p, "rank-admin.usage-reset", &[]);
    };
    let Some(target) = find(inst, p, name) else {
        return;
    };
    let ctx = context(inst);
    let kit = words.get(1).map(|k| normalize_kit(k));
    let (name, scope) = {
        let h = ctx.hub.lock();
        let mut g = ctx.game.lock();
        let known: Vec<String> = g
            .ranked
            .profiles
            .get(&target)
            .map(|m| m.keys().cloned().collect())
            .unwrap_or_default();
        g.ranked.admin_reset(target, kit.as_deref(), now_ms());
        for id in known {
            if kit.as_ref().is_none_or(|k| *k == id) {
                g.delete_rating(target, &id);
            }
        }
        g.save_stats(target);
        let scope = kit.map_or_else(|| "전 종목".to_owned(), |k| g.ranked_display(&k));
        (g.name(&h, target), scope)
    };
    let args = [("name", txt(name)), ("kit", txt(scope))];
    say(inst, p, "rank-admin.reset", &args);
}

fn calibrate(inst: &Instance, p: Uuid) {
    say(inst, p, "rank-admin.calibrating", &[]);
    let (mut rows, names) = {
        let ctx = context(inst);
        let mut g = ctx.game.lock();
        let results = crate::network::calibrate(&mut g, now_ms());
        let names: HashMap<String, String> = results
            .keys()
            .map(|scope| {
                let name = match scope.as_str() {
                    SCOPE_POOLED => "공통".to_owned(),
                    SCOPE_OVERALL => "서버 종합".to_owned(),
                    kit => g.ranked_display(kit),
                };
                (scope.clone(), name)
            })
            .collect();
        (results.into_iter().collect::<Vec<_>>(), names)
    };
    rows.sort_by(|a, b| a.0.cmp(&b.0));
    if rows.is_empty() {
        say(inst, p, "rank-admin.calibration-off", &[]);
    }
    for (scope, r) in rows {
        let values: Vec<String> = r.thresholds.iter().map(|t| format!("{t:.0}")).collect();
        let source = match r.source {
            CalibrationSource::Kit => "종목 표본",
            CalibrationSource::Pooled => "공통 표본",
            CalibrationSource::Kept => "표본 부족, 유지",
        };
        let args = [
            ("scope", txt(&names[&scope])),
            ("source", txt(source)),
            ("count", txt(r.sample_size)),
            ("values", txt(values.join(" / "))),
        ];
        say(inst, p, "rank-admin.calibrated", &args);
    }
}

fn rating_info(inst: &Instance, p: Uuid, words: &[&str]) {
    let [name, kit, ..] = words else {
        return say(inst, p, "rank-admin.usage-info", &[]);
    };
    let Some(target) = find(inst, p, name) else {
        return;
    };
    let kit = normalize_kit(kit);
    let now = now_ms();
    let ctx = context(inst);
    let (args, played) = {
        let h = ctx.hub.lock();
        let g = ctx.game.lock();
        let k = g.ranked.kit_rating(target, &kit);
        let view = g.ranked.kit_view(target, &kit, now);
        let args = [
            ("name", txt(g.name(&h, target))),
            ("kit", txt(g.ranked_display(&kit))),
            ("tier", mini(view.ui_label_with_rating())),
            ("mu", txt(format!("{:.1}", k.rating))),
            ("rd", txt(format!("{:.1}", k.rd))),
            ("sigma", txt(format!("{:.4}", k.volatility))),
            ("wins", txt(k.wins)),
            ("losses", txt(k.losses)),
            ("streak", txt(k.streak)),
            ("best", txt(k.best_streak)),
            ("state", txt(k.tier_state)),
            ("peak", mini(k.peak_tier.ui_prefix())),
            ("peak-rating", txt(format!("{:.0}", k.peak_rating))),
            ("ago", txt(ago(now - k.last_played_ms))),
            ("progress", mini(view.progress_line())),
        ];
        (args, k.games() > 0)
    };
    say(inst, p, "rank-admin.info", &args);
    let key = if played {
        "rank-admin.info-details"
    } else {
        "rank-admin.info-none"
    };
    say(inst, p, key, &args);
}

fn ranked(inst: &mut Instance, p: Uuid, raw: &str) {
    let words: Vec<&str> = raw.split_whitespace().collect();
    let Some(sub) = words.first() else {
        return page(inst, p, "랭크 메뉴를 열", Page::Ranked);
    };
    let rest = &words[1..];
    match sub.to_lowercase().as_str() {
        "queue" | "큐" | "매칭" => match rest.first() {
            None => page(inst, p, "랭크 메뉴를 열", Page::Ranked),
            Some(kit) => matches::act(inst, p, Page::Ranked, Action::Rank((*kit).to_owned())),
        },
        "cancel" | "leave" | "취소" | "나가기" => {
            let ctx = context(inst);
            let mut h = ctx.hub.lock();
            ctx.game.lock().queue_leave(&mut h, p);
        }
        "stats" | "전적" | "내정보" => {
            let target = match rest.first() {
                Some(name) => find(inst, p, name),
                None => Some(p),
            };
            if let Some(target) = target {
                open(inst, p, Page::RankStats(target));
            }
        }
        "top" | "순위" | "랭킹" | "leaderboard" => {
            top(inst, p, rest.first().copied().unwrap_or("종합"));
        }
        "tiers" | "티어표" | "분포" => tiers(inst, p, rest.first().copied().unwrap_or("SWORD")),
        "setrating" | "setelo" | "레이팅설정" if is_admin(inst, p) => set_rating(inst, p, rest),
        "reset" | "초기화" if is_admin(inst, p) => reset_rating(inst, p, rest),
        "calibrate" | "보정" if is_admin(inst, p) => calibrate(inst, p),
        "info" | "정보" if is_admin(inst, p) => rating_info(inst, p, rest),
        "setrating" | "setelo" | "레이팅설정" | "reset" | "초기화" | "calibrate" | "보정" | "info"
        | "정보" => {}
        // `/랭크 소드` queues at once.
        _ if rest.is_empty()
            && context(inst)
                .game
                .lock()
                .ranked_kit(&normalize_kit(sub))
                .is_some() =>
        {
            matches::act(inst, p, Page::Ranked, Action::Rank((*sub).to_owned()));
        }
        _ => {
            say(inst, p, "rank-help.player", &[]);
            if admin::allowed(&context(inst).hub.lock(), p) {
                say(inst, p, "rank-help.admin", &[]);
            }
        }
    }
}

// ------------------------------------------------------------------ friends, parties, blocks

/// `─── 친구 명령어 ───` and every subcommand.
fn help(inst: &Instance, p: Uuid, kind: &str, subs: &SubCommands) {
    let command = match kind {
        "friend" => "친구",
        "party" => "파티",
        "ignore" => "차단",
        "channel" => return say(inst, p, "channel.help", &[]),
        _ => "팀전",
    };
    let rows = mini(subs.help_lines(command).join("\n"));
    say(inst, p, &format!("{kind}.help"), &[("commands", rows)]);
}

fn unknown(inst: &Instance, p: Uuid, kind: &str, raw: &str, subs: &SubCommands) {
    say(inst, p, "common.unknown", &[("name", txt(raw))]);
    if let Some(guess) = subs.nearest(raw) {
        say(inst, p, "common.guess", &[("name", txt(guess))]);
    }
    help(inst, p, kind, subs);
}

fn party_info(inst: &Instance, p: Uuid) {
    let ctx = context(inst);
    let info = {
        let h = ctx.hub.lock();
        let snap = h.snapshot.read();
        h.parties.party_of(p).map(|party| {
            let online = |m: &&Uuid| snap.players.contains_key(m);
            let members: Vec<String> = party
                .members
                .iter()
                .map(|m| {
                    let color = if online(&m) { "green" } else { "gray" };
                    let star = if *m == party.leader {
                        "<gold>★</gold>"
                    } else {
                        ""
                    };
                    let name = Some(h.name(*m)).filter(|n| valid_nickname(n)).unwrap_or("?");
                    format!("<{color}>{name}</{color}>{star}")
                })
                .collect();
            let leader = h.name(party.leader);
            [
                ("leader", txt(leader)),
                ("count", txt(party.members.len())),
                ("online", txt(party.members.iter().filter(online).count())),
                (
                    "open",
                    mini(if party.open {
                        "<green>공개</green> <dark_gray>(/파티 참가 <leader>)</dark_gray>"
                    } else {
                        "<red>비공개</red>"
                    }),
                ),
                ("members", mini(members.join("<dark_gray>, </dark_gray>"))),
            ]
        })
    };
    match info {
        Some(args) => say(inst, p, "party.info", &args),
        None => {
            say(inst, p, "party.info-none", &[]);
            if ctx.hub.lock().parties.has_invite(p, now_ms()) {
                say(inst, p, "party.info-invited", &[]);
            }
        }
    }
}

fn friend_list(inst: &Instance, p: Uuid) {
    let ctx = context(inst);
    let (rows, incoming, outgoing) = {
        let h = ctx.hub.lock();
        let snap = h.snapshot.read();
        let mut rows: Vec<_> = h
            .friends
            .friend_ids(p)
            .into_iter()
            .map(|q| (!snap.players.contains_key(&q), h.name(q).to_owned()))
            .collect();
        rows.sort_by_cached_key(|(away, name)| (*away, name.to_lowercase()));
        (
            rows,
            h.friends.pending_requests(p).len(),
            h.friends.outgoing_requests(p).len(),
        )
    };
    say(inst, p, "friend.list", &[("count", txt(rows.len()))]);
    if rows.is_empty() {
        return say(inst, p, "friend.list-empty", &[]);
    }
    for (away, name) in rows {
        let key = if away {
            "friend.list-away"
        } else {
            "friend.list-here"
        };
        say(inst, p, key, &[("name", txt(name))]);
    }
    let args = [("incoming", txt(incoming)), ("outgoing", txt(outgoing))];
    say(inst, p, "friend.list-requests", &args);
}

fn channel(inst: &Instance, p: Uuid, raw: Option<&str>) {
    let subs = crate::channel_subcommands();
    let ctx = context(inst);
    let label = |channel: Option<&Channel>| match channel {
        Some(Channel::Friend) => mini("<aqua>[친구]</aqua>"),
        Some(Channel::Party) => mini("<#55FFFF>[파티]</#55FFFF>"),
        _ => mini("<gray>[전체]</gray>"),
    };
    let guide = || {
        let now = label(ctx.hub.lock().channels.get(&p));
        say(inst, p, "channel.now", &[("channel", now)]);
        say(inst, p, "channel.help", &[]);
    };
    let Some(raw) = raw else {
        return guide();
    };
    if !subs.is_known(Some(raw)) {
        say(inst, p, "common.unknown", &[("name", txt(raw))]);
        return guide();
    }
    let now = {
        let mut h = ctx.hub.lock();
        match subs.resolve(raw).as_str() {
            "global" => {
                h.channels.remove(&p);
            }
            to => {
                let op = if to == "party" {
                    "party.chat"
                } else {
                    "friend.chat"
                };
                if let Err(reason) = h.social_action(p, op, None) {
                    reply(&mut h, p, to, Err(reason));
                    return;
                }
            }
        }
        label(h.channels.get(&p))
    };
    say(inst, p, "channel.changed", &[("channel", now)]);
}

/// `/친구`, `/파티`, `/차단` and `/채팅` inside PvP: the network's own friends and parties in the
/// plugin's words. Answers whether the command was one of them.
fn social_command(inst: &mut Instance, p: Uuid, kind: &str, raw: &str) -> bool {
    let words: Vec<&str> = raw.split_whitespace().collect();
    let first = words.first().copied();
    if kind == "channel" {
        channel(inst, p, first);
        return true;
    }
    let Some(subs) = subcommands_for(kind) else {
        return false;
    };
    let home = || match kind {
        "friend" => Page::Friends(0, 0),
        "party" => Page::Party(PartyPage::Home, 0),
        _ => Page::Friends(3, 0),
    };
    let Some(first) = first else {
        open(inst, p, home());
        return true;
    };
    let ctx = context(inst);
    let lookup = |name: &str| {
        let h = ctx.hub.lock();
        h.online_id(name).or_else(|| h.friends.id_by_name(name))
    };
    let sub = if subs.is_known(Some(first)) {
        subs.resolve(first)
    } else if words.len() == 1 && lookup(first).is_some() {
        // A nickname alone.
        if kind == "party" { "invite" } else { "add" }.to_owned()
    } else {
        unknown(inst, p, kind, first, &subs);
        return true;
    };
    let name = if subs.is_known(Some(first)) {
        words.get(1).copied()
    } else {
        Some(first)
    };
    match (kind, sub.as_str()) {
        (_, "menu") => open(inst, p, home()),
        (_, "help") => help(inst, p, kind, &subs),
        ("party", "battle") => battle(inst, p, &words[1..].join(" ")),
        ("party", "info") => party_info(inst, p),
        ("friend", "list") => friend_list(inst, p),
        ("friend", "chat") => channel(inst, p, Some("friend")),
        ("party", "chat") => channel(inst, p, Some("party")),
        ("friend", "add") if name.is_none() => {
            open(inst, p, Page::Input(Request::Friend, Box::new(home())));
        }
        ("ignore", "add") if name.is_none() => open(inst, p, home()),
        (_, op) => {
            let needs_name = matches!(
                (kind, op),
                ("friend", "cancel" | "remove" | "block" | "unblock")
                    | ("ignore", "remove")
                    | ("party", "invite" | "join" | "kick" | "transfer")
            );
            if needs_name && name.is_none() {
                let korean = subs.entries().iter().find(|e| e.canonical == op);
                let usage = korean.map_or_else(String::new, |e| {
                    let label = match kind {
                        "friend" => "친구",
                        "party" => "파티",
                        _ => "차단",
                    };
                    format!("/{label} {} {}", e.korean, e.args)
                });
                say(inst, p, "common.usage", &[("usage", txt(usage))]);
                return true;
            }
            let target = match name {
                Some(name) => match lookup(name) {
                    Some(q) => Some(q),
                    None => {
                        say(inst, p, "common.no-player", &[("name", txt(name))]);
                        return true;
                    }
                },
                None => None,
            };
            let op = match (kind, op) {
                ("ignore", "add") | ("friend", "block") => "block".to_owned(),
                ("ignore", "remove") | ("friend", "unblock") => "unblock".to_owned(),
                _ => format!("{kind}.{op}"),
            };
            let sound = {
                let mut h = ctx.hub.lock();
                match (op.as_str(), target) {
                    ("party.invite", Some(q)) => social::invite(&mut h, p, q),
                    _ => carry_out(&mut h, p, &op, target, words.get(2).copied()),
                }
            };
            inst.sound_to(p, sound.0, sound.1, sound.2);
        }
    }
    true
}

fn social_kind(cmd: &str) -> Option<&'static str> {
    Some(match cmd {
        "friend" | "f" | "친구" => "friend",
        "party" | "p" | "파티" => "party",
        "ignore" | "차단" | "무시" => "ignore",
        "channel" | "ch" | "채널" | "채팅" | "챗" => "channel",
        _ => return None,
    })
}

/// Before the network's own handlers: here these commands open the PvP screens.
fn intercept(inst: &mut Instance, ev: &mut CommandPreprocess) {
    let line = ev.line.trim_start_matches('/').trim().to_owned();
    let (cmd, args) = line.split_once(' ').unwrap_or((&line, ""));
    if let Some(kind) = social_kind(&cmd.to_lowercase())
        && social_command(inst, ev.player, kind, args)
    {
        ev.cancelled = true;
    }
}

// ------------------------------------------------------------------ everything else

fn spectate(inst: &mut Instance, p: Uuid, raw: &str) {
    if refused(inst, p, "관전 모드를 전환할", true) {
        return;
    }
    if context(inst).game.lock().reserved(p) {
        return refuse(
            inst,
            p,
            "매칭된 경기가 곧 시작되므로 관전 모드로 전환할 수 없습니다.",
        );
    }
    let Some(st) = inst.resource::<PvpArenaState>() else {
        return refuse(inst, p, "연습장에서 관전할 수 있습니다.");
    };
    let watching = st.spectators.contains(&p);
    // `/관전 <닉네임>` goes to that player's match; without a name it toggles.
    let mut to = None;
    if let Some(name) = raw.split_whitespace().next() {
        let q = context(inst).hub.lock().online_id(name);
        to = q
            .filter(|q| *q != p && !st.spectators.contains(q))
            .and_then(|q| inst.position(q));
        if to.is_none() {
            return refuse(inst, p, "연습장에서 경기 중인 플레이어를 선택하세요.");
        }
    }
    if to.is_none() || !watching {
        let changed = inst
            .resource_scope(|inst, st: &mut PvpArenaState| st.set_spectator(inst, p, !watching))
            .unwrap_or(false);
        if !changed {
            return refuse(inst, p, "전투 중에는 관전할 수 없습니다.");
        }
    }
    if let Some(pos) = to {
        inst.teleport(p, pos, None);
    }
}

fn run(inst: &mut Instance, p: Uuid, cmd: &str, args: &str) {
    let raw = args.trim();
    match cmd {
        "menu" => page(inst, p, "메뉴를 열", Page::Main),
        "games" => page(inst, p, "메뉴를 열", Page::Play),
        "cosmetics" => {
            let all = Page::Cosmetics {
                category: None,
                page: 0,
            };
            page(inst, p, "메뉴를 열", all);
        }
        "kits" if raw.is_empty() => page(inst, p, "킷 메뉴를 열", Page::Kits(0)),
        "kits" => {
            if let Some(id) = find_kit(inst, p, raw) {
                kits::act(inst, p, Page::Kits(0), Action::Kit(id));
            }
        }
        "kit" => {
            if let Some(reason) = customize_restriction(inst, p) {
                return refuse(inst, p, &reason);
            }
            if raw.is_empty() {
                return open(inst, p, Page::Customize(0));
            }
            match find_kit(inst, p, raw).as_deref() {
                Some("VANILLA") => open(inst, p, Page::Presets),
                Some(id) => kits::open_layout(inst, p, id, false),
                None => {}
            }
        }
        "requestsettings" => page(inst, p, "메뉴를 열", Page::Settings(Box::new(Page::Main))),
        "stats" => {
            let target = match raw.split_whitespace().next() {
                Some(name) => find(inst, p, name),
                None => Some(p),
            };
            if let Some(target) = target {
                open(inst, p, Page::Stats(target));
            }
        }
        "spec" => spectate(inst, p, raw),
        "ranked" => ranked(inst, p, raw),
        "duel" => duel(inst, p, raw),
        "team" => battle(inst, p, raw),
        "kitadmin" => admin::command(inst, p, raw),
        "uhc" if matches!(raw, "reset" | "초기화") => {
            if is_admin(inst, p)
                && inst
                    .resource_scope(|inst, st: &mut crate::uhc::UhcState| st.trigger_reset(inst))
                    .is_none()
            {
                refuse(inst, p, "난투장에서 실행해 주세요.");
            }
        }
        "uhc" => travel(inst, p, "pvp_uhc", "난투장으로 이동할", false),
        "pot" => travel(inst, p, "pvp_pot", "POT으로 이동할", false),
        "underwater" => travel(inst, p, "pvp_underwater", "수중전으로 이동할", false),
        "ffa" => travel(inst, p, "pvp_ffa", "연습장으로 이동할", true),
        _ => travel(inst, p, "pvp_lobby", "로비로 이동할", true),
    }
}

/// Completion of the word being typed after `cmd`.
pub(super) fn suggest(inst: &Instance, p: Uuid, cmd: &str, typed: &str) -> (usize, Vec<String>) {
    let start = typed.rfind(' ').map_or(0, |i| i + 1);
    let mut words: Vec<&str> = typed[..start].split_whitespace().collect();
    let prefix = typed[start..].to_lowercase();
    words.push(&typed[start..]);
    let ctx = context(inst);
    let h = ctx.hub.lock();
    let g = ctx.game.lock();
    let names = |keep: &dyn Fn(Uuid) -> bool| -> Vec<String> {
        let snap = h.snapshot.read();
        snap.players
            .values()
            .filter(|q| q.uuid != p && keep(q.uuid))
            .map(|q| q.name.clone())
            .collect()
    };
    let of = |ids: Vec<Uuid>| -> Vec<String> { ids.into_iter().map(|q| h.name(q).to_owned()).collect() };
    let kits = || -> Vec<String> {
        g.kits
            .display_kits()
            .iter()
            .map(|k| k.id.to_lowercase())
            .collect()
    };
    let owned = |list: &[&str]| -> Vec<String> { list.iter().map(|s| (*s).to_owned()).collect() };
    let staff = admin::allowed(&h, p);
    let unblocked = |q: Uuid| !h.friends.blocked_either_way(p, q);
    let mut found = match (cmd, words.as_slice()) {
        ("friend" | "party" | "ignore" | "channel" | "team", [_]) => {
            let kind = if cmd == "team" { "battle" } else { cmd };
            subcommands_for(kind).map_or_else(Vec::new, |s| s.completion(&prefix))
        }
        ("friend" | "party" | "ignore", [sub, _]) => {
            let sub = subcommands_for(cmd).map(|s| s.resolve(sub)).unwrap_or_default();
            let party = h.parties.party_of(p);
            match (cmd, sub.as_str()) {
                ("friend", "accept" | "deny") => of(h.friends.pending_requests(p)),
                ("friend", "cancel") => of(h.friends.outgoing_requests(p)),
                ("friend", "remove") => of(h.friends.friend_ids(p)),
                ("friend", "unblock") | ("ignore", "remove") => of(h.friends.blocked_ids(p)),
                ("friend" | "ignore", "add" | "block") => names(&|_| true),
                ("party", "join") => of(h.parties.public_parties().map(|g| g.leader).collect()),
                ("party", "kick" | "transfer") => party.map_or_else(Vec::new, |g| {
                    of(g.members.iter().copied().filter(|m| *m != p).collect())
                }),
                ("party", "invite") => names(&unblocked),
                ("party", "battle") => crate::battle_subcommands().completion(&prefix),
                _ => Vec::new(),
            }
        }
        ("team", [sub, _]) => match crate::battle_subcommands().resolve(sub).as_str() {
            "random" => kits(),
            "league" => owned(&["1", "2", "3", "4"]),
            "invite" => names(&|q| h.parties.party_of(q).is_some_and(|g| g.leader == q)),
            _ => Vec::new(),
        },
        ("team", [sub, _, _]) => match crate::battle_subcommands().resolve(sub).as_str() {
            "league" | "invite" => kits(),
            _ => Vec::new(),
        },
        ("duel", [_]) => {
            let mut all = owned(&["수락", "거절", "accept", "deny"]);
            all.extend(names(&unblocked));
            all
        }
        ("duel", ["accept" | "수락" | "deny" | "거절" | "decline", _]) => of(g.challengers(p)),
        ("duel", [_, _]) | ("kit" | "kits", [_]) => kits(),
        ("stats" | "spec", [_]) => names(&|_| true),
        ("ranked", [_]) => {
            let mut all = owned(&["큐", "전적", "랭킹", "티어표"]);
            if staff {
                all.extend(owned(&["setrating", "reset", "보정", "정보"]));
            }
            all
        }
        ("ranked", ["queue" | "큐" | "매칭", _]) => owned(&RANKED),
        (
            "ranked",
            [
                "top" | "순위" | "랭킹" | "leaderboard" | "tiers" | "티어표" | "분포",
                _,
            ],
        ) => {
            let mut all = owned(&["종합"]);
            all.extend(owned(&RANKED));
            all
        }
        ("ranked", ["stats" | "전적" | "내정보", _]) => names(&|_| true),
        (
            "ranked",
            [
                "setrating" | "setelo" | "레이팅설정" | "reset" | "초기화" | "info" | "정보",
                rest @ ..,
            ],
        ) if staff => match rest.len() {
            1 => names(&|_| true),
            2 => owned(&RANKED),
            3 => owned(&["1500", "1700", "1900", "2100"]),
            _ => Vec::new(),
        },
        ("uhc", [_]) if staff => owned(&["reset"]),
        ("kitadmin", words) if staff => admin::suggest(&g, words),
        _ => Vec::new(),
    };
    found.retain(|s| s.to_lowercase().starts_with(&prefix));
    (start, found)
}

pub(super) fn install(r: &mut Registry) {
    r.hooks.command.add(Priority::High, true, intercept);
    macro_rules! bind {
        ($cmd:literal $(, $alias:literal)*) => {
            for name in [$cmd,$($alias),*]{
                let root=r.commands.literal(ROOT,name);
                let handler=CommandFn(|inst,p,args|run(inst,p,$cmd,args.str("args")));
                r.commands.executes(root,handler);
                let arg=r.commands.argument(root,"args",Parser::Greedy);
                r.commands.executes(arg,handler);
                r.commands.ask_server(arg);
                r.suggest.insert(arg,|inst,p,typed|suggest(inst,p,$cmd,typed));
            }
        };
    }
    // The network's own commands, which `intercept` answers here: names and completion.
    macro_rules! complete {
        ($cmd:literal $(, $alias:literal)*) => {
            for name in [$cmd,$($alias),*]{
                let root=r.commands.literal(ROOT,name);
                let handler=CommandFn(|inst,p,args|{social_command(inst,p,$cmd,args.str("args"));});
                r.commands.executes(root,handler);
                let arg=r.commands.argument(root,"args",Parser::Greedy);
                r.commands.executes(arg,handler);
                r.commands.ask_server(arg);
                r.suggest.insert(arg,|inst,p,typed|suggest(inst,p,$cmd,typed));
            }
        };
    }
    bind!("menu", "메뉴");
    bind!("games", "game", "모드");
    bind!("kit", "킷", "커스텀", "customize", "kitedit", "킷편집");
    bind!("kits", "kitmenu", "킷메뉴", "킷목록");
    bind!("spec", "spectate", "관전");
    bind!(
        "team",
        "battle",
        "pb",
        "partybattle",
        "팀전",
        "파티전",
        "파티배틀"
    );
    bind!("duel", "대결", "결투", "듀얼", "1v1");
    bind!("ranked", "랭크", "랭크전", "rank");
    bind!("stats", "전적", "history", "기록");
    bind!("requestsettings", "요청설정");
    bind!("cosmetics", "치장", "cosmetic");
    bind!("uhc", "난투", "난투장");
    bind!("pot", "포션");
    bind!("underwater", "수중전");
    bind!("ffa", "연습장", "연습");
    bind!("pvplobby", "spawn", "leave", "l");
    bind!("kitadmin");
    let root = r.commands.literal(ROOT, "kitadmin");
    r.commands.requires(root, meteus_sim::perms::STAFF);
    complete!("friend", "f", "친구");
    complete!("party", "p", "파티");
    complete!("ignore", "차단", "무시");
    complete!("channel", "ch", "채널", "채팅", "챗");
}
