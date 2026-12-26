//! Setting up a duel (`DuelSettingsMenu`) and party battles (`PartyBattleMenu`).
use super::*;
use crate::kits::KitDef;

const LEVER: (&str, f32, f32) = ("minecraft:block.lever.click", 0.8, 1.4);
const PLING: (&str, f32, f32) = ("minecraft:block.note_block.pling", 0.8, 1.6);
const CLICK: (&str, f32, f32) = ("minecraft:ui.button.click", 0.8, 1.2);
const SIZES: [usize; 8] = [19, 21, 23, 25, 28, 30, 32, 34];

/// The settings page for a duel with `target`, with `kit` or the one the player holds.
pub(super) fn duel_page(g: &PvpNetwork, p: Uuid, target: Uuid, kit: Option<&KitDef>) -> Page {
    let own = g.selected.get(&p).and_then(|id| g.kits.get(id));
    let kit = kit
        .or(own)
        .or_else(|| g.kits.get("SWORD"))
        .expect("the sword kit exists");
    let goal = g.stats.get(&p).map_or(1, |s| s.duel_goal).clamp(1, 10);
    Page::Duel {
        target,
        settings: DuelSettings::from_kit(kit, goal),
        tab: DuelPage::Overview,
    }
}

pub(super) fn confirmation(
    h: &HubService,
    p: Uuid,
    mode: BattleMode,
    size: usize,
    kit: String,
    opponent: Option<Uuid>,
) -> Page {
    let Some(group) = h.parties.party_of(p).filter(|party| party.leader == p) else {
        return Page::Party(PartyPage::Home, 0);
    };
    Page::Team(TeamPage::Confirm {
        mode,
        size,
        kit,
        opponent,
        party: group.id,
        opponent_party: opponent.and_then(|q| h.parties.party_of(q).map(|g| g.id)),
    })
}

fn duel(
    panel: &mut Panel<'_>,
    h: &HubService,
    g: &PvpNetwork,
    target: Uuid,
    settings: &DuelSettings,
    tab: DuelPage,
) {
    let name = g.name(h, target);
    let Some(kit) = g.kits.get(&settings.kit_id) else {
        return;
    };
    let args = [
        ("name", txt(&name)),
        ("kit", txt(&kit.display_name)),
        ("wins", txt(settings.target_wins)),
        ("ping", txt(g.ping(target))),
    ];
    panel.title("duel-menu.title", &args);
    panel.border("black");
    let head = match tab {
        DuelPage::Overview => "duel-menu.head",
        DuelPage::Kits(_) => "duel-menu.head-kits",
        DuelPage::Rules => "duel-menu.head-rules",
        DuelPage::Rounds => "duel-menu.head-rounds",
    };
    panel.face(4, h, target, &name, head, &args);
    let goto = |tab| Page::Duel {
        target,
        settings: settings.clone(),
        tab,
    };
    if tab == DuelPage::Overview {
        panel.show(45, "arrow", "duel-menu.close", &[]);
        panel.act(45, Action::Close);
        panel.show(53, "lime_concrete", "duel-menu.send", &args);
        panel.act(53, Action::DuelSend);
    } else {
        panel.turn(45, "duel-menu.back", goto(DuelPage::Overview));
        panel.show(53, "lime_dye", "duel-menu.done", &[]);
        panel.go(53, goto(DuelPage::Overview));
    }
    match tab {
        DuelPage::Overview => {
            for (slot, icon, key, to) in [
                (20, kits::symbol(kit).as_str(), "duel-menu.kit", DuelPage::Kits(0)),
                (22, "comparator", "duel-menu.rules", DuelPage::Rules),
                (24, "gold_ingot", "duel-menu.rounds", DuelPage::Rounds),
            ] {
                panel.show(slot, icon, key, &args);
                panel.go(slot, goto(to));
            }
            panel.show(31, "paper", "duel-menu.summary", &args);
        }
        DuelPage::Kits(index) => {
            let kits = g.kits.display_kits();
            let pages = kits.len().div_ceil(GRID.len()).max(1);
            let index = index.min(pages - 1);
            for (slot, k) in GRID.into_iter().zip(kits.iter().skip(index * GRID.len())) {
                let on = k.id == kit.id;
                let key = if on {
                    "duel-menu.choice-on"
                } else {
                    "duel-menu.choice"
                };
                panel.show(slot, &kits::symbol(k), key, &[("name", txt(&k.display_name))]);
                if on {
                    panel.glint(slot);
                }
                panel.act(slot, Action::Duel(settings.with_kit(k), tab, CLICK));
            }
            if index > 0 {
                panel.turn(47, "duel-menu.previous", goto(DuelPage::Kits(index - 1)));
            }
            if index + 1 < pages {
                panel.turn(51, "duel-menu.next", goto(DuelPage::Kits(index + 1)));
            }
            panel.show(
                49,
                "paper",
                "common.page",
                &[("page", txt(index + 1)), ("pages", txt(pages))],
            );
        }
        DuelPage::Rules => {
            for (slot, icon, key, flag) in [
                (20, "glistering_melon_slice", "duel-menu.rule-hp", 0),
                (22, "cooked_beef", "duel-menu.rule-hunger", 1),
                (24, "golden_apple", "duel-menu.rule-regen", 2),
                (29, "experience_bottle", "duel-menu.rule-exp", 3),
                (31, "iron_sword", "duel-menu.rule-swap", 4),
                (33, "shield", "duel-menu.rule-stun", 5),
            ] {
                let mut changed = settings.clone();
                let on = [
                    &mut changed.show_hp,
                    &mut changed.hunger_locked,
                    &mut changed.natural_regen,
                    &mut changed.exp_absorption,
                    &mut changed.attribute_swap,
                    &mut changed.shield_stun,
                ]
                .into_iter()
                .nth(flag)
                .expect("six rules");
                let state = if *on {
                    "<aqua>켜짐</aqua>"
                } else {
                    "<gray>꺼짐</gray>"
                };
                *on = !*on;
                panel.show(slot, icon, key, &[("state", mini(state))]);
                panel.act(slot, Action::Duel(changed, tab, LEVER));
            }
            panel.show(40, "milk_bucket", "duel-menu.default", &[]);
            let fresh = DuelSettings::from_kit(kit, settings.target_wins);
            panel.act(40, Action::Duel(fresh, tab, LEVER));
        }
        DuelPage::Rounds => {
            for (slot, n) in (20..=24).zip([1, 2, 3, 5, 10]) {
                let on = settings.target_wins == n;
                let (icon, key) = if on {
                    ("emerald", "duel-menu.goal-on")
                } else {
                    ("lapis_lazuli", "duel-menu.goal")
                };
                panel.show(slot, icon, key, &[("wins", txt(n))]);
                if on {
                    panel.glint(slot);
                }
                panel.act(slot, Action::Duel(settings.with_target_wins(n), tab, PLING));
            }
            panel.show(31, "name_tag", "duel-menu.custom", &args);
            panel.act(31, Action::DuelGoal);
        }
    }
}

fn team(panel: &mut Panel<'_>, h: &HubService, g: &PvpNetwork, p: Uuid, stage: &TeamPage) {
    panel.title("battle-menu.title", &[]);
    panel.border("black");
    panel.close(8, "battle-menu.close");
    let home = Page::Team(TeamPage::Mode);
    let party = Page::Party(PartyPage::Home, 0);
    if let Some(b) = panel.inst.resource::<PvpArenaState>().and_then(|st| st.battle(p)) {
        let args = [
            ("mode", txt(b.mode.label())),
            ("match", txt(b.match_index + 1)),
            ("matches", txt(b.schedule.len())),
            ("status", txt(b.status(p))),
        ];
        let withdraw = Page::Confirm(Confirm::Withdraw(b.id), Box::new(home));
        panel.turn(0, "battle-menu.to-party", party);
        panel.show(22, "clock", "battle-menu.running", &args);
        panel.show(40, "red_bed", "battle-menu.withdraw", &[]);
        panel.go(40, withdraw);
        return;
    }
    let count = g.eligible(h, p).len();
    let leader = h.parties.party_of(p).is_some_and(|g| g.leader == p);
    let back = match stage {
        TeamPage::Mode => party,
        TeamPage::Size => home,
        TeamPage::Kits(BattleMode::League, ..) => Page::Team(TeamPage::Size),
        TeamPage::Kits(..) => home,
        TeamPage::Confirm { mode, size, .. } => Page::Team(TeamPage::Kits(*mode, *size, 0)),
    };
    let key = if matches!(stage, TeamPage::Mode) {
        "battle-menu.to-party"
    } else {
        "battle-menu.back"
    };
    panel.turn(0, key, back);
    match stage {
        TeamPage::Mode => {
            if g.pending_versus(p) {
                panel.show(38, "lime_concrete", "battle-menu.accept", &[]);
                panel.act(38, Action::VersusReply(true));
                panel.show(42, "gray_dye", "battle-menu.deny", &[]);
                panel.act(42, Action::VersusReply(false));
            }
            panel.show(4, "diamond_sword", "battle-menu.mode", &[("count", txt(count))]);
            for (slot, icon, key, to) in [
                (
                    20,
                    "diamond_sword",
                    "battle-menu.random",
                    TeamPage::Kits(BattleMode::Random, 2, 0),
                ),
                (
                    22,
                    "crossbow",
                    "battle-menu.versus",
                    TeamPage::Kits(BattleMode::Versus, 2, 0),
                ),
                (24, "golden_helmet", "battle-menu.league", TeamPage::Size),
            ] {
                panel.show(slot, icon, key, &[]);
                if leader {
                    panel.go(slot, Page::Team(to));
                } else {
                    // Says why it does not go on.
                    panel.act(slot, Action::BattleSend);
                }
            }
        }
        TeamPage::Size => {
            panel.show(4, "golden_helmet", "battle-menu.size-head", &[]);
            for (slot, n) in SIZES.into_iter().zip(1..=8) {
                let teams = count.div_ceil(n);
                let state = match teams {
                    2..=8 => "<aqua>클릭하여 선택</aqua>",
                    9.. => "<red>최대 8팀까지 가능합니다.</red>",
                    _ => "<red>최소 2팀이 필요합니다.</red>",
                };
                panel.show(
                    slot,
                    if n == 1 { "iron_sword" } else { "iron_helmet" },
                    "battle-menu.size",
                    &[
                        ("size", txt(n)),
                        ("teams", txt(teams.max(1))),
                        ("matches", txt(teams * teams.saturating_sub(1) / 2)),
                        ("count", txt(count)),
                        ("state", mini(state)),
                    ],
                );
                if (2..=8).contains(&teams) {
                    panel.go(slot, Page::Team(TeamPage::Kits(BattleMode::League, n, 0)));
                }
            }
        }
        TeamPage::Kits(mode, size, index) => {
            let per_team = if *mode == BattleMode::League {
                format!(" <dark_gray>·</dark_gray> 팀당 <white>{size}명</white>")
            } else {
                String::new()
            };
            let args = [("mode", txt(mode.label())), ("team", mini(per_team))];
            panel.show(4, "chest", "battle-menu.kits", &args);
            let kits = g.kits.display_kits();
            let index = (*index).min(kits.len().saturating_sub(1) / GRID.len());
            for (slot, k) in GRID.into_iter().zip(kits.iter().skip(index * GRID.len())) {
                let to = if *mode == BattleMode::Versus {
                    Page::Input(
                        Request::Versus { kit: k.id.clone() },
                        Box::new(Page::Team(stage.clone())),
                    )
                } else {
                    confirmation(h, p, *mode, *size, k.id.clone(), None)
                };
                let rule = if k.is_boxing() {
                    "<aqua>팀 합산 100타로 승부</aqua>"
                } else if k.undying {
                    "<aqua>링아웃으로 승부</aqua>"
                } else {
                    ""
                };
                let args = [("name", txt(&k.display_name)), ("rule", mini(rule))];
                panel.show(slot, &kits::symbol(k), "battle-menu.kit", &args);
                panel.go(slot, to);
            }
            let turn = |index| Page::Team(TeamPage::Kits(*mode, *size, index));
            if index > 0 {
                panel.turn(45, "common.previous-page", turn(index - 1));
            }
            if (index + 1) * GRID.len() < kits.len() {
                panel.turn(53, "common.next-page", turn(index + 1));
            }
        }
        TeamPage::Confirm {
            mode,
            size,
            kit,
            opponent,
            ..
        } => {
            let Some(kit) = g.kits.get(kit) else {
                return;
            };
            let extra = match (mode, opponent) {
                (BattleMode::League, _) => {
                    let teams = count.div_ceil((*size).max(1));
                    let matches = teams * teams.saturating_sub(1) / 2;
                    format!("<gray>팀당 {size}명 · {teams}팀 · {matches}경기</gray>")
                }
                (_, Some(q)) => format!(
                    "<gray>상대 <white>{}</white></gray>\n<gray>상대 출전 가능 <white>{}명</white></gray>\n<gray>상대 파티장이 수락하면 시작합니다.</gray>",
                    h.name(*q),
                    g.eligible(h, *q).len()
                ),
                _ => String::new(),
            };
            panel.show(4, "paper", "battle-menu.confirm", &[]);
            panel.show(
                22,
                &kits::symbol(kit),
                "battle-menu.chosen",
                &[
                    ("mode", txt(mode.label())),
                    ("kit", txt(&kit.display_name)),
                    ("count", txt(count)),
                    ("extra", mini(extra)),
                ],
            );
            let key = if opponent.is_some() {
                "battle-menu.challenge"
            } else {
                "battle-menu.start"
            };
            panel.show(40, "lime_concrete", key, &[]);
            panel.act(40, Action::BattleSend);
        }
    }
}

pub(super) fn render(panel: &mut Panel<'_>, h: &HubService, g: &PvpNetwork, p: Uuid, page: &Page) {
    match page {
        Page::Duel {
            target,
            settings,
            tab,
        } => duel(panel, h, g, *target, settings, *tab),
        Page::Team(stage) => team(panel, h, g, p, stage),
        _ => {}
    }
}

pub(super) fn act(inst: &mut Instance, p: Uuid, page: Page, action: Action) {
    let trying = match action {
        Action::Duel(..) | Action::DuelGoal | Action::DuelSend => "대결을 신청할",
        Action::Rank(_) => "랭크 큐에 등록할",
        _ => "팀전을 시작할",
    };
    if let Some(reason) = restriction(inst, p, trying, false) {
        refuse(inst, p, &reason);
        close(inst, p);
        return;
    }
    let ctx = context(inst);
    match (action, page) {
        (Action::Duel(settings, tab, sound), Page::Duel { target, .. }) => {
            inst.sound_to(p, sound.0, sound.1, sound.2);
            open(
                inst,
                p,
                Page::Duel {
                    target,
                    settings,
                    tab,
                },
            );
        }
        (Action::DuelGoal, Page::Duel { target, settings, .. }) => {
            prompt::ask(inst, p, Prompt::DuelGoal { target, settings });
        }
        (Action::DuelSend, Page::Duel { target, settings, .. }) => {
            close(inst, p);
            let mut h = ctx.hub.lock();
            let mut g = ctx.game.lock();
            g.set_duel_goal(p, settings.target_wins);
            let outcome = g.duel_request(&mut h, p, target, settings);
            reply(&mut h, p, "duel", outcome);
        }
        (Action::Rank(kit), _) => {
            close(inst, p);
            let mut h = ctx.hub.lock();
            ctx.game.lock().queue_toggle(&mut h, p, &kit);
        }
        (Action::VersusReply(accept), page) => {
            let done = {
                let mut h = ctx.hub.lock();
                let outcome = ctx.game.lock().challenge_reply(&mut h, p, accept);
                reply(&mut h, p, "battle", outcome) && accept
            };
            if done {
                close(inst, p);
            } else {
                open(inst, p, page);
            }
        }
        (Action::BattleSend, page) => {
            let ok = {
                let mut h = ctx.hub.lock();
                let mut g = ctx.game.lock();
                let outcome = match &page {
                    Page::Team(TeamPage::Confirm {
                        mode,
                        size,
                        kit,
                        opponent,
                        party,
                        opponent_party,
                    }) => {
                        let id = |h: &HubService, u: Uuid| h.parties.party_of(u).map(|g| g.id);
                        if id(&h, p) != Some(*party) || opponent.and_then(|q| id(&h, q)) != *opponent_party {
                            Err("파티가 변경되었습니다. 다시 선택해 주세요.")
                        } else if let Some(q) = opponent {
                            g.challenge(&mut h, p, *q, kit)
                        } else {
                            g.start_team(&h, p, *mode, kit, *size)
                        }
                    }
                    _ => g.start_team(&h, p, BattleMode::Random, "SWORD", 1),
                };
                reply(&mut h, p, "battle", outcome)
            };
            if ok {
                inst.sound_to(p, "minecraft:ui.button.click", 0.7, 1.2);
                close(inst, p);
            } else {
                inst.sound_to(p, "minecraft:entity.villager.no", 0.7, 1.0);
                open(inst, p, page);
            }
        }
        _ => {}
    }
}
