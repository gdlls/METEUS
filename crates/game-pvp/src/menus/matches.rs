use super::*;

pub(super) fn duel_page(g: &PvpNetwork, p: Uuid, target: Uuid) -> Page {
    let kit = g
        .selected
        .get(&p)
        .and_then(|id| g.kits.get(id))
        .unwrap_or_else(|| g.kits.get("SWORD").unwrap());
    Page::Duel {
        target,
        settings: DuelSettings::from_kit(kit, 1),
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
    panel.title = "menu.duel";
    let goto = |tab, settings: DuelSettings| Page::Duel {
        target,
        settings,
        tab,
    };
    let overview = goto(DuelPage::Overview, settings.clone());
    let Some(kit) = g.kits.get(&settings.kit_id) else {
        return;
    };
    panel.set(
        4,
        head(
            panel.inst,
            h,
            target,
            &[kit.display_name.clone(), format!("{}선승", settings.target_wins)],
        ),
    );
    panel.close(45);
    panel.link(53, "lime_concrete", "control.back-overview", overview);
    match tab {
        DuelPage::Overview => {
            panel.link(20, &kit.icon, "duel.kit", goto(DuelPage::Kits, settings.clone()));
            panel.link(
                22,
                "comparator",
                "duel.rules",
                goto(DuelPage::Rules, settings.clone()),
            );
            panel.link(
                24,
                "clock",
                "duel.rounds",
                goto(DuelPage::Rounds, settings.clone()),
            );
            let lore = rules(settings)
                .iter()
                .map(|(k, v)| format!("{} · {}", k, if *v { "켜짐" } else { "꺼짐" }))
                .collect::<Vec<_>>();
            panel.display(
                31,
                "paper",
                &format!("{} · {}선승", kit.display_name, settings.target_wins),
                &lore,
            );
            panel.button(53, "lime_concrete", "duel.send", Action::DuelSend);
        }
        DuelPage::Kits => {
            for (slot, k) in GRID.into_iter().zip(g.kits.display_kits()) {
                panel.link(slot, &k.icon, &k.display_name, goto(tab, settings.with_kit(k)));
                if k.id == kit.id {
                    panel.items[slot].set(Comp::GlintOverride(true));
                }
            }
        }
        DuelPage::Rules => {
            for (slot, (title, on)) in [20, 22, 24, 29, 31, 33].into_iter().zip(rules(settings)) {
                let mut changed = settings.clone();
                let flag = match slot {
                    20 => &mut changed.show_hp,
                    22 => &mut changed.hunger_locked,
                    24 => &mut changed.natural_regen,
                    29 => &mut changed.exp_absorption,
                    31 => &mut changed.attribute_swap,
                    _ => &mut changed.shield_stun,
                };
                *flag = !on;
                panel.link(
                    slot,
                    if on { "lime_dye" } else { "gray_dye" },
                    &format!("{title} · {}", if on { "켜짐" } else { "꺼짐" }),
                    goto(tab, changed),
                );
            }
            panel.link(
                40,
                "redstone",
                "duel.default",
                goto(tab, DuelSettings::from_kit(kit, settings.target_wins)),
            );
        }
        DuelPage::Rounds => {
            for (slot, n) in (20..=24).zip([1, 2, 3, 5, 10]) {
                panel.link(
                    slot,
                    "lime_concrete",
                    &format!("{n}선승"),
                    goto(tab, settings.with_target_wins(n)),
                );
                panel.items[slot].count = n;
                if settings.target_wins == n {
                    panel.items[slot].set(Comp::GlintOverride(true));
                }
            }
            panel.link(
                31,
                "name_tag",
                "duel.custom",
                goto(DuelPage::Custom, settings.clone()),
            );
        }
        DuelPage::Custom => {
            for (slot, n) in GRID.into_iter().zip(1..=10) {
                panel.link(
                    slot,
                    "paper",
                    &format!("{n}선승"),
                    goto(DuelPage::Rounds, settings.with_target_wins(n)),
                );
                panel.items[slot].count = n;
            }
        }
    }
}

fn rules(s: &DuelSettings) -> [(&'static str, bool); 6] {
    [
        ("체력 표시", s.show_hp),
        ("허기 고정", s.hunger_locked),
        ("자연 회복", s.natural_regen),
        ("경험치 흡수", s.exp_absorption),
        ("교체 시 공격 충전 유지", s.attribute_swap),
        ("방패 스턴", s.shield_stun),
    ]
}

fn team(panel: &mut Panel<'_>, h: &HubService, g: &PvpNetwork, p: Uuid, stage: &TeamPage) {
    panel.title = "menu.battle";
    panel.close(8);
    if let Some(b) = panel.inst.resource::<PvpArenaState>().and_then(|st| st.battle(p)) {
        panel.display(
            22,
            "clock",
            "팀전 진행 중",
            &[
                format!(
                    "{} · {} / {}경기",
                    b.mode.label(),
                    b.match_index + 1,
                    b.schedule.len()
                ),
                b.status(p).to_owned(),
            ],
        );
        panel.link(
            40,
            "red_bed",
            "social.withdraw",
            Page::Confirm(Confirm::Withdraw(b.id), Box::new(Page::Team(TeamPage::Mode))),
        );
        return;
    }
    let count = g.eligible(h, p).len();
    panel.display(4, "diamond_sword", &format!("출전 가능 · {count}명"), &[]);
    let home = Page::Team(TeamPage::Mode);
    panel.back(0, home.clone());
    if h.parties.party_of(p).is_none_or(|g| g.leader != p) {
        panel.display(22, "barrier", "파티장이 팀전을 시작할 수 있습니다.", &[]);
        panel.back(0, Page::Party(PartyPage::Home, 0));
        return;
    }
    match stage {
        TeamPage::Mode => {
            panel.back(0, Page::Party(PartyPage::Home, 0));
            panel.link(
                20,
                "diamond_sword",
                "battle.random",
                Page::Team(TeamPage::Kits(BattleMode::Random, 1)),
            );
            panel.link(
                22,
                "crossbow",
                "battle.versus",
                Page::Team(TeamPage::Kits(BattleMode::Versus, 1)),
            );
            panel.link(24, "golden_helmet", "battle.league", Page::Team(TeamPage::Size));
            if g.pending_versus(p) {
                panel.button(38, "lime_concrete", "battle.accept", Action::VersusReply(true));
                panel.button(42, "gray_dye", "battle.deny", Action::VersusReply(false));
            }
        }
        TeamPage::Size => {
            for (slot, n) in [19, 21, 23, 25, 28, 30, 32, 34].into_iter().zip(1..=8) {
                let teams = count.div_ceil(n);
                panel.link(
                    slot,
                    "iron_helmet",
                    &format!("{n}명씩 · {teams}팀"),
                    Page::Team(TeamPage::Kits(BattleMode::League, n)),
                );
                panel.items[slot].count = n as i32;
            }
        }
        TeamPage::Kits(mode, size) => {
            if *mode == BattleMode::League {
                panel.back(0, Page::Team(TeamPage::Size));
            }
            for (slot, k) in GRID.into_iter().zip(g.kits.display_kits()) {
                let to = if *mode == BattleMode::Versus {
                    Page::Input(
                        Request::Versus { kit: k.id.clone() },
                        Box::new(Page::Team(stage.clone())),
                    )
                } else {
                    confirmation(h, p, *mode, *size, k.id.clone(), None)
                };
                panel.link(slot, &k.icon, &k.display_name, to);
            }
        }
        TeamPage::Confirm {
            mode,
            size,
            kit,
            opponent,
            ..
        } => {
            let teams = if *mode == BattleMode::League {
                count.div_ceil((*size).max(1))
            } else {
                2
            };
            let matches = teams * teams.saturating_sub(1) / 2;
            let mut lore = vec![
                format!("킷 · {kit}"),
                format!("출전 가능 · {count}명"),
                format!("{teams}팀 · {matches}경기"),
            ];
            if let Some(q) = opponent {
                lore.push(format!("상대 · {} ({}명)", h.name(*q), g.eligible(h, *q).len()));
            }
            panel.display(22, "book", mode.label(), &lore);
            panel.back(0, Page::Team(TeamPage::Kits(*mode, *size)));
            panel.button(
                40,
                "lime_concrete",
                if opponent.is_some() {
                    "battle.send"
                } else {
                    "battle.start"
                },
                Action::BattleSend,
            );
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
        Page::Ranked => {
            panel.title = "menu.ranked";
            for (slot, kit) in [10, 12, 14, 16].into_iter().zip(["SWORD", "AXE", "UHC", "POT"]) {
                let k = g.kits.get(crate::network::kit_for_ranked(kit)).unwrap();
                let rating = g.ranked.kit_rating(p, kit);
                panel.display(
                    slot,
                    &k.icon,
                    kit,
                    &[
                        format!("{} · {:.0}점", g.tier(p, kit).short_name(), rating.rating),
                        format!("{}승 {}패", rating.wins, rating.losses),
                    ],
                );
                panel.click(slot, Action::Rank(kit.into()));
            }
            panel.back(22, Page::Main);
            if g.ranked.queue.contains(p) {
                panel.button(26, "barrier", "play.queue-cancel", Action::Rank(String::new()));
            }
        }
        Page::Stats(id) => {
            panel.title = "menu.stats";
            let name = g.name(h, *id);
            panel.set(
                13,
                named_head(panel.inst, h, *id, &name, &["최근 경기 보기".into()]),
            );
            panel.click(13, Action::Open(Page::History(*id, 0)));
            panel.link(11, "nether_star", "랭크 전적", Page::RankStats(*id));
            panel.link(15, "book", "종합 전적", Page::Total(*id));
            panel.back(22, Page::Main);
        }
        Page::RankStats(id) => {
            panel.title = "menu.stats";
            for (slot, kit) in [10, 12, 14, 16].into_iter().zip(["SWORD", "AXE", "UHC", "POT"]) {
                let r = g.ranked.kit_rating(*id, kit);
                let k = g.kits.get(crate::network::kit_for_ranked(kit)).unwrap();
                panel.display(
                    slot,
                    &k.icon,
                    kit,
                    &[
                        format!("{} · {:.0}점", g.tier(*id, kit).short_name(), r.rating),
                        format!("{}승 {}패", r.wins, r.losses),
                        format!("최고 {}연승", r.best_streak),
                    ],
                );
            }
            panel.back(22, Page::Stats(*id));
        }
        Page::Total(id) => {
            panel.title = "menu.stats";
            let mut s = g.stats.get(id).cloned().unwrap_or_default();
            let now = meteus_hub::runtime::now_ms();
            s.rollover(now);
            for (i, (slot, title, totals)) in [
                (11, "오늘", s.today),
                (13, "이번 달", s.monthly),
                (15, "전체", [s.kills, s.deaths]),
            ]
            .into_iter()
            .enumerate()
            {
                let rank = 1 + g
                    .stats
                    .values()
                    .filter(|o| match i {
                        0 => o.day == s.day && o.today[0] > totals[0],
                        1 => o.month == s.month && o.monthly[0] > totals[0],
                        _ => o.kills > s.kills,
                    })
                    .count();
                panel.display(
                    slot,
                    "paper",
                    title,
                    &[
                        format!("{}킬 {}데스", totals[0], totals[1]),
                        format!("처치 순위 · {rank}위"),
                    ],
                );
            }
            panel.back(22, Page::Stats(*id));
        }
        Page::History(id, index) => {
            panel.title = "menu.history";
            let records = g
                .history
                .iter()
                .rev()
                .filter(|m| m.winner == *id || m.loser == *id)
                .collect::<Vec<_>>();
            let pages = records.len().div_ceil(28).max(1);
            let index = (*index).min(pages - 1);
            for (slot, m) in GRID.into_iter().zip(records.iter().skip(index * 28)) {
                let won = m.winner == *id;
                let other = if won { m.loser } else { m.winner };
                panel.display(
                    slot,
                    if won { "lime_dye" } else { "red_dye" },
                    &g.name(h, other),
                    &[
                        format!("{} · {} : {}", m.kit, m.score[0], m.score[1]),
                        platform_ui::display::seoul_date_string(m.at),
                    ],
                );
            }
            panel.pages(45, 53, index, pages, |i| Page::History(*id, i));
            panel.back(49, Page::Stats(*id));
        }
        _ => {}
    }
}

pub(super) fn act(inst: &mut Instance, p: Uuid, page: Page, action: Action) {
    if let Some(reason) = action_restriction(inst, p, false) {
        inst.send_message(p, &Component::text(reason));
        return;
    }
    let ctx = context(inst);
    let ok = {
        let mut h = ctx.hub.lock();
        let mut g = ctx.game.lock();
        let outcome = match (action, page) {
            (Action::DuelSend, Page::Duel { target, settings, .. }) => {
                g.duel_request(&mut h, p, target, settings)
            }
            (
                Action::BattleSend,
                Page::Team(TeamPage::Confirm {
                    mode,
                    size,
                    kit,
                    opponent,
                    party,
                    opponent_party,
                }),
            ) => {
                if h.parties.party_of(p).map(|g| g.id) != Some(party)
                    || opponent.and_then(|q| h.parties.party_of(q).map(|g| g.id)) != opponent_party
                {
                    Err("파티가 변경되었습니다.")
                } else if let Some(q) = opponent {
                    g.challenge(&mut h, p, q, &kit)
                } else {
                    g.start_team(&h, p, mode, &kit, size)
                }
            }
            (Action::VersusReply(accept), _) => g.challenge_reply(&mut h, p, accept),
            (Action::Rank(kit), _) if kit.is_empty() => {
                g.ranked.queue.remove(p);
                Ok("대기를 취소했습니다.")
            }
            (Action::Rank(kit), _) => {
                g.queue_toggle(&mut h, p, &kit);
                return;
            }
            _ => return,
        };
        h.report(p, outcome)
    };
    if ok {
        close(inst, p);
    }
}
