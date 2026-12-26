use super::*;
use meteus_sim::commands::{Parser, ROOT};
use meteus_sim::hooks::CommandFn;

fn notify(inst: &Instance, p: Uuid, msg: &str) {
    inst.send_message(p, &Component::text(msg));
}

fn kit(inst: &mut Instance, p: Uuid, raw: &str, edit: bool) {
    if let Some(reason) = action_restriction(inst, p, edit) {
        notify(inst, p, reason);
        return;
    }
    if raw.is_empty() {
        open(inst, p, Page::Kits(edit));
        return;
    }
    let ctx = context(inst);
    let page = {
        let g = ctx.game.lock();
        let Some(k) = g.kits.find(raw) else {
            notify(inst, p, "킷을 찾을 수 없습니다.");
            return;
        };
        if edit {
            Action::Open(Page::Editor(kits::Editor::load(&g, p, &k.id)))
        } else {
            Action::Kit(k.id.clone())
        }
    };
    perform(inst, p, Page::Kits(edit), page);
}

fn duel(inst: &mut Instance, p: Uuid, raw: &str) {
    if let Some(reason) = action_restriction(inst, p, false) {
        notify(inst, p, reason);
        return;
    }
    if raw.is_empty() {
        open(inst, p, Page::Input(Request::Duel, Box::new(Page::Main)));
        return;
    }
    let ctx = context(inst);
    let mut args = raw.split_whitespace();
    let first = args.next().unwrap_or_default().to_ascii_lowercase();
    let page = {
        let mut h = ctx.hub.lock();
        let mut g = ctx.game.lock();
        match first.as_str() {
            "accept" | "수락" | "deny" | "거절" | "decline" => {
                let sender = if let Some(name) = args.next() {
                    let Some(q) = h.online_id(name) else {
                        notify(inst, p, "플레이어를 찾을 수 없습니다.");
                        return;
                    };
                    Some(q)
                } else {
                    None
                };
                let outcome = g.duel_reply(&mut h, p, sender, matches!(first.as_str(), "accept" | "수락"));
                h.report(p, outcome);
                return;
            }
            "help" | "도움말" | "?" => {
                notify(
                    inst,
                    p,
                    "/결투 [닉네임] [킷] · /결투 수락 [닉네임] · /결투 거절 [닉네임]",
                );
                return;
            }
            _ => {
                let Some(q) = h.online_id(&first) else {
                    notify(inst, p, "플레이어를 찾을 수 없습니다.");
                    return;
                };
                if !g.can_duel(&h, p, q) {
                    notify(inst, p, "상대가 결투 요청을 받을 수 없습니다.");
                    return;
                }
                let mut page = matches::duel_page(&g, p, q);
                if let Some(id) = args.next()
                    && let Page::Duel { settings, .. } = &mut page
                {
                    let Some(k) = g.kits.find(id) else {
                        notify(inst, p, "킷을 찾을 수 없습니다.");
                        return;
                    };
                    *settings = DuelSettings::from_kit(k, 1);
                }
                page
            }
        }
    };
    open(inst, p, page);
}

fn battle(inst: &mut Instance, p: Uuid, raw: &str) {
    let mut args = raw.split_whitespace();
    let subs = crate::battle_subcommands();
    let key = subs.resolve(args.next().unwrap_or_default());
    if key == "help" {
        for line in subs.help_lines("/팀전") {
            notify(inst, p, &line);
        }
        return;
    }
    if let Some(b) = inst.resource::<PvpArenaState>().and_then(|s| s.battle(p)) {
        let id = b.id;
        let home = Page::Team(TeamPage::Mode);
        open(
            inst,
            p,
            if key == "leave" {
                Page::Confirm(Confirm::Withdraw(id), Box::new(home))
            } else {
                home
            },
        );
        return;
    }
    if let Some(reason) = action_restriction(inst, p, false) {
        notify(inst, p, reason);
        return;
    }
    let ctx = context(inst);
    let pick = {
        let h = ctx.hub.lock();
        let g = ctx.game.lock();
        match key.as_str() {
            "accept" | "deny" => Action::VersusReply(key == "accept"),
            "league" | "random" => {
                let mode = if key == "league" {
                    BattleMode::League
                } else {
                    BattleMode::Random
                };
                let mut kit = args.next();
                let mut size = 1;
                if mode == BattleMode::League {
                    if let Some(n) = kit.and_then(|s| s.parse::<usize>().ok()) {
                        size = n.clamp(1, 8);
                        kit = args.next();
                    } else if let Some(n) = args.next().and_then(|s| s.parse::<usize>().ok()) {
                        size = n.clamp(1, 8);
                    }
                }
                let page = if let Some(id) = kit {
                    let Some(k) = g.kits.find(id) else {
                        notify(inst, p, "킷을 찾을 수 없습니다.");
                        return;
                    };
                    matches::confirmation(&h, p, mode, size, k.id.clone(), None)
                } else if mode == BattleMode::League && raw.split_whitespace().count() == 1 {
                    Page::Team(TeamPage::Size)
                } else {
                    Page::Team(TeamPage::Kits(mode, size))
                };
                Action::Open(page)
            }
            "invite" | "versus" => {
                let page = if let Some(name) = args.next() {
                    let Some(q) = h.online_id(name).filter(|&q| g.can_versus(&h, p, q)) else {
                        notify(inst, p, "출전 가능한 파티장을 선택하세요.");
                        return;
                    };
                    let Some(kit) = g.kits.find(args.next().unwrap_or("SWORD")) else {
                        notify(inst, p, "킷을 찾을 수 없습니다.");
                        return;
                    };
                    matches::confirmation(&h, p, BattleMode::Versus, 1, kit.id.clone(), Some(q))
                } else {
                    Page::Team(TeamPage::Kits(BattleMode::Versus, 1))
                };
                Action::Open(page)
            }
            _ => Action::Open(Page::Team(TeamPage::Mode)),
        }
    };
    perform(inst, p, Page::Team(TeamPage::Mode), pick);
}

fn run(inst: &mut Instance, p: Uuid, cmd: &str, args: &str) {
    let raw = args.trim();
    match cmd {
        "menu" => open(inst, p, Page::Main),
        "cosmetics" => open(
            inst,
            p,
            Page::Cosmetics {
                category: None,
                page: 0,
            },
        ),
        "games" => open(inst, p, Page::Play),
        "kit" => kit(inst, p, raw, raw.is_empty()),
        "kits" => kit(inst, p, raw, false),
        "kitedit" => kit(inst, p, raw, true),
        "requestsettings" => open(inst, p, Page::Settings(Box::new(Page::Main))),
        "stats" | "history" => {
            let target = if raw.is_empty() {
                p
            } else {
                let ctx = context(inst);
                let online = ctx.hub.lock().online_id(raw);
                let Some(q) = online.or_else(|| ctx.game.lock().known_id(raw)) else {
                    notify(inst, p, "플레이어를 찾을 수 없습니다.");
                    return;
                };
                q
            };
            open(
                inst,
                p,
                if cmd == "stats" {
                    Page::Stats(target)
                } else {
                    Page::History(target, 0)
                },
            );
        }
        "spec" => {
            if context(inst).game.lock().reserved(p) {
                notify(
                    inst,
                    p,
                    "매칭된 경기가 곧 시작되므로 관전 모드로 전환할 수 없습니다.",
                );
                return;
            }
            if let Some(st) = inst.resource::<PvpArenaState>() {
                let watching = st.spectators.contains(&p);
                // `/관전 <닉네임>` goes to that player's match; without a name it toggles.
                let target = if raw.is_empty() {
                    None
                } else {
                    let q = context(inst).hub.lock().online_id(raw);
                    let Some(pos) = q
                        .filter(|q| *q != p && !st.spectators.contains(q))
                        .and_then(|q| inst.position(q))
                    else {
                        notify(inst, p, "연습장에서 경기 중인 플레이어를 선택하세요.");
                        return;
                    };
                    Some(pos)
                };
                if let Some(pos) = target.filter(|_| watching) {
                    inst.teleport(p, pos, None);
                    return;
                }
                let next = !watching;
                if !inst
                    .resource_scope(|inst, st: &mut PvpArenaState| st.set_spectator(inst, p, next))
                    .unwrap_or(false)
                {
                    notify(inst, p, "경기 중에는 관전 모드를 변경할 수 없습니다.");
                } else if let Some(pos) = target {
                    inst.teleport(p, pos, None);
                }
            } else {
                notify(inst, p, "연습장에서 관전할 수 있습니다.");
            }
        }
        "ranked" => {
            if raw.is_empty() {
                open(inst, p, Page::Ranked);
                return;
            }
            let kit = if matches!(raw, "cancel" | "leave" | "취소" | "나가기") {
                String::new()
            } else {
                raw.to_owned()
            };
            perform(inst, p, Page::Ranked, Action::Rank(kit));
        }
        "duel" => duel(inst, p, raw),
        "team" => battle(inst, p, raw),
        "uhc" if matches!(raw, "reset" | "초기화") => {
            if !context(inst).hub.lock().rank(p).is_staff() {
                notify(inst, p, "관리 권한이 필요합니다.");
                return;
            }
            if inst
                .resource_scope(|inst, st: &mut crate::uhc::UhcState| st.trigger_reset(inst))
                .is_none()
            {
                notify(inst, p, "난투장에서 실행해 주세요.");
            }
        }
        other => {
            let target = match other {
                "pot" => "pvp_pot",
                "underwater" => "pvp_underwater",
                "ffa" => "pvp_ffa",
                "uhc" => "pvp_uhc",
                _ => "pvp_lobby",
            };
            perform(inst, p, Page::Main, Action::Route(target));
        }
    }
}

fn intercept(inst: &mut Instance, ev: &mut meteus_sim::hooks::CommandPreprocess) {
    let p = ev.player;
    let mut args = ev.line.split_whitespace();
    let cmd = args
        .next()
        .unwrap_or_default()
        .trim_start_matches('/')
        .to_ascii_lowercase();
    let sub = args.next().unwrap_or_default();
    let rest_owned: String = args.collect::<Vec<_>>().join(" ");
    let rest = (!rest_owned.is_empty()).then_some(rest_owned.as_str());
    let is_party = matches!(cmd.as_str(), "party" | "파티" | "p");
    let social = if is_party {
        "party"
    } else if matches!(cmd.as_str(), "friend" | "친구" | "f") {
        "friend"
    } else if matches!(cmd.as_str(), "ignore" | "차단") {
        "ignore"
    } else {
        return;
    };
    let Some(subs) = crate::subcommands_for(social) else {
        return;
    };
    let op = subs.resolve(sub);
    if op == "help" {
        ev.cancelled = true;
        for line in subs.help_lines(match social {
            "friend" => "/친구",
            "party" => "/파티",
            _ => "/차단",
        }) {
            notify(inst, p, &line);
        }
        return;
    }
    let home = Page::Party(PartyPage::Home, 0);
    let page = match (social, op.as_str()) {
        ("friend", "" | "menu") => Page::Friends(0, 0),
        ("friend", "add") if rest.is_none() => Page::Input(Request::Friend, Box::new(Page::Friends(0, 0))),
        ("ignore", "" | "menu") => Page::Friends(3, 0),
        ("party", "" | "menu" | "메뉴") => home,
        ("party", "invite") if rest.is_none() => Page::Input(Request::Invite, Box::new(home)),
        ("party", "battle" | "팀전") => {
            ev.cancelled = true;
            battle(inst, p, rest.unwrap_or_default());
            return;
        }
        ("party", "kick" | "transfer" | "disband" | "leave") => {
            let ctx = context(inst);
            let h = ctx.hub.lock();
            let Some(group) = h.parties.party_of(p) else {
                return;
            };
            let action = match op.as_str() {
                "transfer" => "party.transfer",
                "kick" => "party.kick",
                "leave" => "party.leave",
                _ => "party.disband",
            };
            let member = rest.and_then(|name| h.online_id(name));
            if matches!(op.as_str(), "transfer" | "kick") && member.is_none() {
                return;
            }
            Page::Confirm(
                Confirm::Party {
                    group: group.id,
                    action,
                    member,
                },
                Box::new(home),
            )
        }
        _ => return,
    };
    ev.cancelled = true;
    open(inst, p, page);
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
            }
        };
    }
    bind!("menu", "메뉴");
    bind!("games", "game", "모드");
    bind!("kit", "킷");
    bind!("kits", "kitmenu", "킷메뉴", "킷목록");
    bind!("kitedit", "커스텀", "customize", "킷편집");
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
    bind!("stats", "전적");
    bind!("history", "기록");
    bind!("requestsettings", "요청설정");
    bind!("cosmetics", "치장", "cosmetic");
    bind!("uhc", "난투", "난투장");
    bind!("pot", "포션");
    bind!("underwater", "수중전");
    bind!("ffa", "연습장", "연습");
    bind!("pvplobby", "spawn", "leave", "l");
}
