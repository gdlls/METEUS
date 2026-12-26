use super::*;
use meteus_hub::social::allowed;
use meteus_sim::hooks::AnvilRename;

fn eligible(h: &HubService, g: &PvpNetwork, p: Uuid, q: Uuid, req: &Request) -> bool {
    if p == q || !h.snapshot.read().players.contains_key(&q) || h.friends.blocked_either_way(p, q) {
        return false;
    }
    let Some(target) = h.profile(q) else {
        return false;
    };
    let friends = h.friends.are_friends(p, q);
    match req {
        Request::Friend => {
            !friends
                && allowed(target.settings.friend_requests, friends)
                && !h.friends.outgoing_requests(p).contains(&q)
        }
        Request::Invite => {
            h.parties.party_of(q).is_none()
                && h.parties.party_of(p).is_none_or(|g| g.leader == p)
                && allowed(target.settings.party_invites, friends)
        }
        Request::Duel => g.can_duel(h, p, q),
        Request::Versus { .. } => g.can_versus(h, p, q),
    }
}

pub(super) fn rename(inst: &mut Instance, ev: &mut AnvilRename) {
    let p = ev.player;
    let Some(state) = inst.resource::<MenuState>() else {
        return;
    };
    let Some(view) = state.views.get(&p) else {
        return;
    };
    if view.id != ev.container || inst.menu_id(p) != Some(view.id) || state.pending.contains_key(&p) {
        return;
    }
    let Page::Anvil(req, _) = &view.page else {
        return;
    };
    let ctx = context(inst);
    let h = ctx.hub.lock();
    let g = ctx.game.lock();
    let q = if valid_nickname(&ev.name) {
        h.online_id(&ev.name).filter(|&q| eligible(&h, &g, p, q, req))
    } else {
        None
    };
    let item = if let Some(q) = q {
        head(inst, &h, q, &["클릭하여 선택".to_owned()])
    } else {
        let key = if valid_nickname(&ev.name) {
            "input.unavailable"
        } else {
            "input.invalid"
        };
        icon(inst, "barrier", label(&ctx.messages, key), &[])
    };
    drop(g);
    drop(h);
    if inst.update_display_item(p, ev.container, 2, item)
        && let Some(view) = inst.resource_mut::<MenuState>().and_then(|s| s.views.get_mut(&p))
    {
        view.buttons.remove(&(2, 0));
        if let Some(q) = q {
            view.buttons.insert((2, 0), Action::Submit(q));
        }
    }
}

pub(super) fn render(panel: &mut Panel<'_>, h: &HubService, g: &PvpNetwork, p: Uuid, page: &Page) {
    match page {
        Page::Settings(back) => {
            panel.title = "menu.settings";
            let heads = h
                .profile(p)
                .is_some_and(|prof| prof.settings.request_head_selection);
            for (slot, item, key, select) in [
                (11, "anvil", "input.anvil", false),
                (15, "player_head", "input.heads", true),
            ] {
                panel.button(slot, item, key, Action::InputMode(select));
                if select == heads {
                    panel.items[slot].set(Comp::GlintOverride(true));
                }
            }
            panel.back(22, *back.clone());
        }
        Page::Anvil(..) => {
            panel.title = "menu.anvil";
            panel.button(0, "player_head", "input.placeholder", Action::InputMode(true));
            panel.items[0].set(Comp::Lore(vec![
                Component::text(label(panel.messages, "input.switch")).italic(false),
            ]));
            panel.display(2, "barrier", "input.invalid", &[]);
        }
        Page::Heads(req, back, index) => {
            panel.title = "menu.heads";
            let snap = h.snapshot.read();
            let mut ids: Vec<_> = snap
                .players
                .keys()
                .copied()
                .filter(|&q| eligible(h, g, p, q, req))
                .collect();
            ids.sort_by_cached_key(|&q| h.name(q).to_ascii_lowercase());
            let pages = ids.len().div_ceil(45).max(1);
            let index = (*index).min(pages - 1);
            for (slot, &q) in ids.iter().skip(index * 45).take(45).enumerate() {
                panel.set(slot, head(panel.inst, h, q, &[]));
                panel.click(slot, Action::Submit(q));
            }
            if ids.is_empty() {
                panel.display(22, "paper", "선택할 플레이어가 없습니다.", &[]);
            }
            panel.back(45, *back.clone());
            panel.pages(47, 51, index, pages, |i| {
                Page::Heads(req.clone(), back.clone(), i)
            });
            panel.button(49, "anvil", "input.anvil", Action::InputMode(false));
            panel.close(53);
        }
        Page::Friends(tab, index) => friends(panel, h, p, *tab, *index),
        Page::Party(sub, index) => party(panel, h, p, *sub, *index),
        Page::Confirm(confirm, back) => {
            panel.title = "menu.confirm";
            let question = match confirm {
                Confirm::Withdraw(_) => "팀전에서 이탈할까요?".to_owned(),
                Confirm::RemoveFriend(id) => format!("{} 님을 친구에서 삭제할까요?", h.name(*id)),
                Confirm::Party { action, member, .. } => {
                    let title = match *action {
                        "party.transfer" => "social.transfer",
                        "party.kick" => "social.kick",
                        "party.leave" => "social.leave",
                        _ => "social.disband",
                    };
                    let name = member.map(|id| format!(" · {}", h.name(id))).unwrap_or_default();
                    format!("{}{name} 진행할까요?", label(panel.messages, title))
                }
            };
            panel.display(4, "paper", &question, &[]);
            panel.back(11, *back.clone());
            panel.button(15, "lime_concrete", "control.confirm", Action::Confirm);
        }
        _ => {}
    }
}

fn friends(panel: &mut Panel<'_>, h: &HubService, p: Uuid, tab: usize, index: usize) {
    panel.title = "menu.friend";
    let current = Page::Friends(tab, index);
    for (i, (item, title)) in [
        ("book", "친구"),
        ("lime_dye", "받은 요청"),
        ("feather", "보낸 요청"),
        ("red_dye", "차단 목록"),
    ]
    .into_iter()
    .enumerate()
    {
        panel.link(i, item, title, Page::Friends(i, 0));
        if tab == i {
            panel.items[i].set(Comp::GlintOverride(true));
        }
    }
    panel.link(
        4,
        "player_head",
        "social.add",
        Page::Input(Request::Friend, Box::new(current.clone())),
    );
    panel.link(
        6,
        "comparator",
        "play.settings",
        Page::Settings(Box::new(current.clone())),
    );
    panel.close(8);
    let mut ids = match tab {
        1 => h.friends.pending_requests(p),
        2 => h.friends.outgoing_requests(p),
        3 => h.friends.blocked_ids(p),
        _ => h.friends.friend_ids(p),
    };
    let snap = h.snapshot.read();
    ids.sort_by_cached_key(|&q| (!snap.players.contains_key(&q), h.name(q).to_ascii_lowercase()));
    let pages = ids.len().div_ceil(28).max(1);
    let index = index.min(pages - 1);
    for (slot, &q) in GRID.into_iter().zip(ids.iter().skip(index * 28)) {
        let hint = match tab {
            1 => "좌클릭 수락 · 우클릭 거절",
            2 => "요청 취소",
            3 => "차단 해제",
            _ => "좌클릭 전적 · 우클릭 친구 삭제",
        };
        let status = snap
            .players
            .get(&q)
            .map_or("오프라인", |who| who.instance.as_str());
        panel.set(slot, head(panel.inst, h, q, &[status.into(), hint.into()]));
        match tab {
            1 => {
                panel.click(slot, Action::Social("friend.accept", Some(q)));
                panel.right(slot, Action::Social("friend.deny", Some(q)));
            }
            2 => panel.click(slot, Action::Social("friend.cancel", Some(q))),
            3 => panel.click(slot, Action::Social("unblock", Some(q))),
            _ => {
                panel.click(slot, Action::Open(Page::Stats(q)));
                panel.right(
                    slot,
                    Action::Open(Page::Confirm(Confirm::RemoveFriend(q), Box::new(current.clone()))),
                );
            }
        }
    }
    panel.pages(45, 53, index, pages, |i| Page::Friends(tab, i));
    panel.display(
        49,
        "paper",
        &format!("{} / {pages} · {}명", index + 1, ids.len()),
        &[],
    );
}

fn party(panel: &mut Panel<'_>, h: &HubService, p: Uuid, sub: PartyPage, index: usize) {
    panel.title = "menu.party";
    let current = Page::Party(sub, index);
    let home = Page::Party(PartyPage::Home, 0);
    let group = h.parties.party_of(p);
    panel.back(
        0,
        match sub {
            PartyPage::Home => Page::Main,
            PartyPage::Member(_) => Page::Party(PartyPage::Members, index),
            _ => home.clone(),
        },
    );
    panel.close(8);
    let confirm = |group, action, member| {
        Page::Confirm(
            Confirm::Party {
                group,
                action,
                member,
            },
            Box::new(current.clone()),
        )
    };
    match (sub, group) {
        (PartyPage::Public, None) => {
            let mut groups: Vec<_> = h
                .parties
                .public_parties()
                .filter(|g| !h.friends.blocked_either_way(p, g.leader))
                .collect();
            groups.sort_by_cached_key(|g| h.name(g.leader).to_ascii_lowercase());
            let pages = groups.len().div_ceil(28).max(1);
            let index = index.min(pages - 1);
            for (slot, group) in GRID.into_iter().zip(groups.iter().skip(index * 28)) {
                panel.set(
                    slot,
                    head(
                        panel.inst,
                        h,
                        group.leader,
                        &[format!("파티원 {}명 · 클릭하여 참가", group.members.len())],
                    ),
                );
                panel.click(slot, Action::Social("party.join", Some(group.leader)));
            }
            panel.pages(47, 51, index, pages, |i| Page::Party(sub, i));
            panel.display(49, "paper", &format!("공개 파티 · {} / {pages}", index + 1), &[]);
        }
        (_, None) => {
            panel.button(
                20,
                "lime_dye",
                "social.create",
                Action::Social("party.create", None),
            );
            panel.link(22, "compass", "social.public", Page::Party(PartyPage::Public, 0));
            panel.button(
                24,
                "lime_concrete",
                "social.accept",
                Action::Social("party.accept", None),
            );
            panel.button(
                33,
                "red_concrete",
                "social.deny",
                Action::Social("party.deny", None),
            );
        }
        (PartyPage::Members, Some(group)) => {
            let mut members = group.members.clone();
            members.sort_by_cached_key(|&id| (id != group.leader, h.name(id).to_lowercase()));
            let pages = members.len().div_ceil(28).max(1);
            let index = index.min(pages - 1);
            for (slot, &q) in GRID.into_iter().zip(members.iter().skip(index * 28)) {
                panel.set(
                    slot,
                    head(
                        panel.inst,
                        h,
                        q,
                        &[if group.leader == q {
                            "파티장".into()
                        } else {
                            "파티원".into()
                        }],
                    ),
                );
                panel.click(slot, Action::Open(Page::Party(PartyPage::Member(q), index)));
            }
            panel.pages(47, 51, index, pages, |i| Page::Party(sub, i));
            panel.display(
                49,
                "paper",
                &format!("파티원 {}명 · {} / {pages}", members.len(), index + 1),
                &[],
            );
        }
        (PartyPage::Member(q), Some(group)) => {
            panel.set(22, head(panel.inst, h, q, &[]));
            if group.leader == p && p != q && group.members.contains(&q) {
                panel.link(
                    20,
                    "golden_helmet",
                    "social.transfer",
                    confirm(group.id, "party.transfer", Some(q)),
                );
                panel.link(
                    24,
                    "red_dye",
                    "social.kick",
                    confirm(group.id, "party.kick", Some(q)),
                );
            }
        }
        (PartyPage::Settings, Some(group)) => {
            if group.leader == p {
                panel.button(
                    20,
                    "lever",
                    if group.open {
                        "비공개로 전환"
                    } else {
                        "공개로 전환"
                    },
                    Action::Social("party.toggle", None),
                );
                panel.link(
                    33,
                    "tnt",
                    "social.disband",
                    confirm(group.id, "party.disband", None),
                );
            }
            panel.link(
                24,
                "red_bed",
                "social.leave",
                confirm(group.id, "party.leave", None),
            );
        }
        (_, Some(group)) => {
            panel.set(
                4,
                head(
                    panel.inst,
                    h,
                    group.leader,
                    &[format!("파티원 {}명", group.members.len())],
                ),
            );
            panel.link(
                20,
                "name_tag",
                "social.invite",
                Page::Input(Request::Invite, Box::new(home)),
            );
            panel.link(22, "diamond_sword", "play.battle", Page::Team(TeamPage::Mode));
            panel.link(
                24,
                "player_head",
                "social.members",
                Page::Party(PartyPage::Members, 0),
            );
            panel.button(47, "paper", "social.chat", Action::Social("party.chat", None));
            panel.link(
                51,
                "comparator",
                "social.settings",
                Page::Party(PartyPage::Settings, 0),
            );
        }
    }
}

pub(super) fn act(inst: &mut Instance, p: Uuid, page: Page, action: Action) {
    let ctx = context(inst);
    let next = match action {
        Action::InputMode(heads) => {
            {
                let mut h = ctx.hub.lock();
                if let Some(profile) = h.profile_mut(p) {
                    profile.settings.request_head_selection = heads;
                }
                h.persist_settings(p);
            }
            match page {
                Page::Heads(req, back, _) | Page::Anvil(req, back) => Page::Input(req, back),
                _ => {
                    inst.send_message(p, &ctx.messages.get_in("pvp", "input.saved", &[]));
                    page
                }
            }
        }
        Action::Submit(q) => {
            let (req, back) = match page {
                Page::Heads(req, back, _) | Page::Anvil(req, back) => (req, back),
                _ => return,
            };
            let mut h = ctx.hub.lock();
            let g = ctx.game.lock();
            if !eligible(&h, &g, p, q, &req) {
                inst.send_message(p, &ctx.messages.get_in("pvp", "input.unavailable", &[]));
                Page::Input(req, back)
            } else {
                match req {
                    Request::Friend | Request::Invite => {
                        let action = if matches!(req, Request::Friend) {
                            "friend.add"
                        } else {
                            "party.invite"
                        };
                        let result = h.social_action(p, action, Some(q));
                        h.report(p, result);
                        *back
                    }
                    Request::Duel => matches::duel_page(&g, p, q),
                    Request::Versus { kit } => {
                        matches::confirmation(&h, p, BattleMode::Versus, 1, kit, Some(q))
                    }
                }
            }
        }
        Action::Social(op, target) => {
            let mut h = ctx.hub.lock();
            let outcome = h.social_action(p, op, target);
            h.report(p, outcome);
            match page {
                Page::Friends(..) => page,
                Page::Party(PartyPage::Settings, _) => page,
                _ => Page::Party(PartyPage::Home, 0),
            }
        }
        Action::Confirm => {
            let Page::Confirm(confirmation, _) = page else {
                return;
            };
            match confirmation {
                Confirm::Withdraw(id) => {
                    let withdrawn = inst
                        .resource_scope(|inst, st: &mut PvpArenaState| {
                            st.by_party_player.get(&p) == Some(&id) && st.withdraw(inst, p, true)
                        })
                        .unwrap_or(false);
                    if !withdrawn {
                        inst.send_message(p, &ctx.messages.get_in("pvp", "social.stale", &[]));
                    }
                    close(inst, p);
                    return;
                }
                Confirm::RemoveFriend(q) => {
                    let mut h = ctx.hub.lock();
                    let outcome = h.social_action(p, "friend.remove", Some(q));
                    h.report(p, outcome);
                    Page::Friends(0, 0)
                }
                Confirm::Party {
                    group,
                    action,
                    member,
                } => {
                    let mut h = ctx.hub.lock();
                    if h.parties.party_of(p).is_some_and(|g| g.id == group) {
                        let outcome = h.social_action(p, action, member);
                        h.report(p, outcome);
                    } else {
                        inst.send_message(p, &ctx.messages.get_in("pvp", "social.stale", &[]));
                    }
                    Page::Party(PartyPage::Home, 0)
                }
            }
        }
        _ => return,
    };
    open(inst, p, next);
}
