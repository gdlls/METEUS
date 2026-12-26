//! Friends, parties and picking a player (`FriendMenu`, `FriendAddMenu`, `PartyMenu`,
//! `PlayerRequestInput`, `ConfirmMenu`, `RequestSettingsMenu`). The friends and parties are the
//! network's own; these are the plugin's screens and words for them.
use super::*;
use meteus_hub::runtime::now_ms;
use meteus_hub::social::{Channel, allowed};
use meteus_sim::hooks::AnvilRename;

type Cue3 = (&'static str, f32, f32);
const NO: Cue3 = ("minecraft:entity.villager.no", 0.7, 1.2);
const YES: Cue3 = ("minecraft:entity.item.pickup", 0.7, 1.2);

const TABS: [(&str, &str, &str); 4] = [
    ("name_tag", "친구 목록", "friends"),
    ("writable_book", "받은 요청", "incoming"),
    ("paper", "보낸 요청", "outgoing"),
    ("barrier", "차단 목록", "blocks"),
];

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
        Request::Invite => h.parties.party_of(q).is_none() && allowed(target.settings.party_invites, friends),
        Request::Duel => g.can_duel(h, p, q),
        Request::Versus { .. } => g.can_versus(h, p, q),
    }
}

fn request_title(req: &Request) -> &'static str {
    match req {
        Request::Friend => "친구 요청",
        Request::Invite => "파티 초대",
        Request::Duel => "듀얼 신청",
        Request::Versus { .. } => "대항전 상대 파티장",
    }
}

/// The nickname is being typed: the result shows who a click asks for.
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
    if !matches!(view.page, Page::Anvil(..)) {
        return;
    }
    let ctx = context(inst);
    let name = ev.name.trim().to_owned();
    let valid = valid_nickname(&name);
    let item = {
        let h = ctx.hub.lock();
        let known = h.online_id(&name).filter(|_| valid);
        let (icon, key) = if valid {
            ("player_head", "input.chosen")
        } else {
            ("barrier", "input.invalid")
        };
        let mut item = named(
            plain_icon(inst, icon),
            lines(&ctx.messages, key, &[("name", txt(&name))]),
        );
        if let Some(q) = known {
            skin(&mut item, &h, q, &name);
        }
        item
    };
    if inst.update_display_item(p, ev.container, 2, item)
        && let Some(view) = inst.resource_mut::<MenuState>().and_then(|s| s.views.get_mut(&p))
    {
        for press in [Press::Left, Press::Right] {
            view.buttons.remove(&(2, press));
            if valid {
                view.buttons.insert((2, press), Action::SubmitName(name.clone()));
            }
        }
    }
}

/// `● name`, green when online, over the lines of `key`.
fn person(
    panel: &mut Panel<'_>,
    h: &HubService,
    slot: usize,
    q: Uuid,
    name: &str,
    online: bool,
    key: &str,
    args: Args<'_>,
) {
    let title = if online {
        "<green>● <white><name></white>"
    } else {
        "<dark_gray>● <gray><name></gray>"
    };
    let mut all = vec![("title", mini(title)), ("name", txt(name))];
    all.extend_from_slice(args);
    panel.face(slot, h, q, name, key, &all);
}

pub(super) fn render(panel: &mut Panel<'_>, h: &HubService, g: &PvpNetwork, p: Uuid, page: &Page) {
    match page {
        Page::Settings(back) => {
            panel.title("input.settings-title", &[]);
            let heads = h
                .profile(p)
                .is_some_and(|prof| prof.settings.request_head_selection);
            for (slot, item, key, select) in [
                (11, "anvil", "input.by-anvil", false),
                (15, "player_head", "input.by-heads", true),
            ] {
                let state = match (select == heads, select) {
                    (true, false) => "<aqua>현재 선택됨 · 기본값</aqua>",
                    (true, true) => "<aqua>현재 선택됨</aqua>",
                    _ => "<gray>클릭하여 선택</gray>",
                };
                panel.show(slot, item, key, &[("state", mini(state))]);
                panel.act(slot, Action::InputMode(select));
            }
            panel.turn(22, "input.back", *back.clone());
        }
        Page::Anvil(req, _) => {
            panel.title("input.anvil-title", &[("title", txt(request_title(req)))]);
            panel.show(0, "player_head", "input.placeholder", &[]);
            panel.act(0, Action::InputMode(true));
            panel.show(2, "barrier", "input.invalid", &[]);
        }
        Page::Heads(req, back, index) => heads(panel, h, g, p, req, back, *index),
        Page::Friends(tab, index) => friends(panel, h, p, *tab, *index),
        Page::Party(sub, index) => party(panel, h, g, p, *sub, *index),
        Page::Confirm(confirm, back) => {
            let name = |id: &Option<Uuid>| id.map_or("", |id| h.name(id));
            let question = match confirm {
                Confirm::Withdraw(_) => "팀전에서 나갈까요?".to_owned(),
                Confirm::Party { action, member, .. } => match *action {
                    "party.transfer" => format!("{}님에게 파티장을 넘길까요?", name(member)),
                    "party.kick" => format!("{}님을 추방할까요?", name(member)),
                    "party.leave" => "파티에서 나갈까요?".to_owned(),
                    _ => "파티를 해산할까요?".to_owned(),
                },
            };
            panel.title("confirm.title", &[]);
            panel.show(4, "paper", "confirm.question", &[("question", txt(question))]);
            panel.show(11, "gray_dye", "confirm.no", &[]);
            panel.go(11, *back.clone());
            panel.show(15, "red_concrete", "confirm.yes", &[]);
            panel.act(15, Action::Confirm);
        }
        _ => {}
    }
}

fn heads(
    panel: &mut Panel<'_>,
    h: &HubService,
    g: &PvpNetwork,
    p: Uuid,
    req: &Request,
    back: &Page,
    index: usize,
) {
    panel.title("input.heads-title", &[("title", txt(request_title(req)))]);
    let filler = pane(panel.inst, "black");
    panel.items[45..].fill(filler);
    let mut ids: Vec<_> = {
        let snap = h.snapshot.read();
        snap.players.keys().copied().collect()
    };
    ids.retain(|&q| eligible(h, g, p, q, req));
    ids.sort_by_cached_key(|&q| h.name(q).to_ascii_lowercase());
    let pages = ids.len().div_ceil(45).max(1);
    let index = index.min(pages - 1);
    for (slot, &q) in ids.iter().skip(index * 45).take(45).enumerate() {
        person(panel, h, slot, q, h.name(q), true, "input.head", &[]);
        panel.act(slot, Action::Submit(q));
    }
    if ids.is_empty() {
        panel.show(22, "paper", "input.nobody", &[]);
    }
    panel.turn(45, "input.back", back.clone());
    let turn = |i| Page::Heads(req.clone(), Box::new(back.clone()), i);
    if index > 0 {
        panel.turn(47, "input.previous", turn(index - 1));
    }
    if index + 1 < pages {
        panel.turn(51, "input.next", turn(index + 1));
    }
    panel.show(49, "anvil", "input.to-anvil", &[]);
    panel.act(49, Action::InputMode(false));
    panel.close(53, "common.close");
}

fn friends(panel: &mut Panel<'_>, h: &HubService, p: Uuid, tab: usize, index: usize) {
    panel.title("friends.title", &[]);
    panel.fill("black");
    let current = Page::Friends(tab, index);
    let lists = [
        h.friends.friend_ids(p),
        h.friends.pending_requests(p),
        h.friends.outgoing_requests(p),
        h.friends.blocked_ids(p),
    ];
    let tab = tab.min(TABS.len() - 1);
    for (i, (icon, label, _)) in TABS.into_iter().enumerate() {
        let (title, state) = if i == tab {
            ("<aqua><label></aqua>", "<aqua>지금 보고 있는 탭</aqua>")
        } else {
            ("<gray><label></gray>", "<gray>클릭하여 이 탭으로 이동</gray>")
        };
        panel.show(
            i,
            icon,
            "friends.tab",
            &[
                ("title", mini(title)),
                ("label", txt(label)),
                ("state", mini(state)),
                ("count", txt(lists[i].len())),
            ],
        );
        panel.go(i, Page::Friends(i, 0));
        if i == tab {
            panel.glint(i);
        }
    }
    panel.show(4, "player_head", "friends.add", &[]);
    panel.go(4, Page::Input(Request::Friend, Box::new(current.clone())));
    panel.show(6, "comparator", "main.settings", &[]);
    panel.go(6, Page::Settings(Box::new(current)));
    panel.close(8, "friends.close");
    panel.turn(47, "party.to-main", Page::Main);
    let online: std::collections::HashSet<Uuid> = h.snapshot.read().players.keys().copied().collect();
    let mut ids = lists.into_iter().nth(tab).unwrap_or_default();
    ids.sort_by_cached_key(|q| (!online.contains(q), h.name(*q).to_ascii_lowercase()));
    let pages = ids.len().div_ceil(GRID.len()).max(1);
    let index = index.min(pages - 1);
    let from = index * GRID.len();
    let name = TABS[tab].2;
    for (slot, &q) in GRID.into_iter().zip(ids.iter().skip(from)) {
        let here = online.contains(&q);
        let state = if here {
            "<green>접속 중</green>"
        } else {
            "<dark_gray>오프라인</dark_gray>"
        };
        let args = [("state", mini(state))];
        person(
            panel,
            h,
            slot,
            q,
            h.name(q),
            here,
            &format!("friends.entry-{name}"),
            &args,
        );
        let (left, right) = match tab {
            1 => (
                Action::Social("friend.accept", Some(q)),
                Action::Social("friend.deny", Some(q)),
            ),
            2 => {
                let cancel = Action::Social("friend.cancel", Some(q));
                (cancel.clone(), cancel)
            }
            3 => {
                let unblock = Action::Social("unblock", Some(q));
                (unblock.clone(), unblock)
            }
            _ => (Action::InviteFriend(q), Action::Social("friend.remove", Some(q))),
        };
        panel.click(slot, left);
        panel.right(slot, right);
    }
    if ids.is_empty() {
        panel.show(22, "paper", &format!("friends.empty-{name}"), &[]);
    }
    let gray = pane(panel.inst, "gray");
    if index > 0 {
        panel.turn(45, "friends.previous", Page::Friends(tab, index - 1));
    } else {
        panel.set(45, gray.clone());
    }
    if index + 1 < pages {
        panel.turn(53, "friends.next", Page::Friends(tab, index + 1));
    } else {
        panel.set(53, gray);
    }
    let shown = if ids.is_empty() {
        "없음".to_owned()
    } else {
        format!(
            "{} ~ {} / {}",
            from + 1,
            ids.len().min(from + GRID.len()),
            ids.len()
        )
    };
    panel.show(
        49,
        "paper",
        &format!("friends.page-{name}"),
        &[
            ("page", txt(index + 1)),
            ("pages", txt(pages)),
            ("shown", txt(shown)),
        ],
    );
}

fn party(panel: &mut Panel<'_>, h: &HubService, g: &PvpNetwork, p: Uuid, sub: PartyPage, index: usize) {
    panel.title("party.title", &[]);
    panel.border("black");
    let home = Page::Party(PartyPage::Home, 0);
    let group = h.parties.party_of(p);
    let sub = match (sub, group) {
        (PartyPage::Public, None) => PartyPage::Public,
        (_, None) | (PartyPage::Public, _) => PartyPage::Home,
        (PartyPage::Member(q), Some(group)) if !group.members.contains(&q) => PartyPage::Members,
        (sub, _) => sub,
    };
    let current = Page::Party(sub, index);
    match sub {
        PartyPage::Home => panel.turn(45, "party.to-friends", Page::Friends(0, 0)),
        PartyPage::Member(_) => {
            panel.turn(45, "party.to-home", Page::Party(PartyPage::Members, 0));
        }
        _ => panel.turn(45, "party.to-home", home.clone()),
    }
    panel.show(49, "compass", "party.refresh", &[]);
    panel.go(49, current.clone());
    panel.close(53, "common.close");
    let online: std::collections::HashSet<Uuid> = h.snapshot.read().players.keys().copied().collect();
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
    let present = |members: &[Uuid]| members.iter().filter(|m| online.contains(m)).count();
    let turns = |panel: &mut Panel<'_>, index: usize, pages: usize| {
        if index > 0 {
            panel.turn(47, "input.previous", Page::Party(sub, index - 1));
        }
        if index + 1 < pages {
            panel.turn(51, "input.next", Page::Party(sub, index + 1));
        }
    };
    let Some(group) = group else {
        if sub.is_public() {
            panel.show(4, "paper", "party.public-head", &[]);
            let mut groups: Vec<_> = h
                .parties
                .public_parties()
                .filter(|g| !h.friends.blocked_either_way(p, g.leader))
                .collect();
            groups.sort_by_cached_key(|g| h.name(g.leader).to_ascii_lowercase());
            let pages = groups.len().div_ceil(GRID.len()).max(1);
            let index = index.min(pages - 1);
            for (slot, group) in GRID.into_iter().zip(groups.iter().skip(index * GRID.len())) {
                let args = [
                    ("online", txt(present(&group.members))),
                    ("count", txt(group.members.len())),
                ];
                let leader = group.leader;
                person(
                    panel,
                    h,
                    slot,
                    leader,
                    h.name(leader),
                    true,
                    "party.public-entry",
                    &args,
                );
                panel.act(slot, Action::Social("party.join", Some(leader)));
            }
            if groups.is_empty() {
                panel.show(22, "paper", "party.public-none", &[]);
            }
            turns(panel, index, pages);
            return;
        }
        panel.show(4, "paper", "party.alone", &[]);
        panel.show(20, "emerald", "party.create", &[]);
        panel.act(20, Action::Social("party.create", None));
        panel.show(22, "compass", "party.public", &[]);
        panel.go(22, Page::Party(PartyPage::Public, 0));
        let seconds = platform_social::party::INVITE_TTL_MS / 1000;
        let args = [("seconds", txt(seconds))];
        if h.parties.has_invite(p, now_ms()) {
            panel.show(24, "writable_book", "party.accept", &args);
            panel.act(24, Action::Social("party.accept", None));
            panel.show(33, "gray_dye", "party.deny", &[]);
            panel.act(33, Action::Social("party.deny", None));
        } else {
            panel.show(24, "book", "party.no-invite", &args);
        }
        return;
    };
    let leader = group.leader == p;
    match sub {
        PartyPage::Members => {
            panel.show(4, "paper", "party.members-head", &[]);
            let mut members = group.members.clone();
            members.sort_by_cached_key(|id| {
                (
                    !online.contains(id),
                    *id != group.leader,
                    h.name(*id).to_lowercase(),
                )
            });
            let pages = members.len().div_ceil(GRID.len()).max(1);
            let index = index.min(pages - 1);
            for (slot, &q) in GRID.into_iter().zip(members.iter().skip(index * GRID.len())) {
                let role = if group.leader == q {
                    "파티장"
                } else {
                    "파티원"
                };
                let args = [("role", txt(role))];
                person(
                    panel,
                    h,
                    slot,
                    q,
                    h.name(q),
                    online.contains(&q),
                    "party.member",
                    &args,
                );
                panel.go(slot, Page::Party(PartyPage::Member(q), 0));
            }
            turns(panel, index, pages);
        }
        PartyPage::Member(q) => {
            let name = h.name(q);
            panel.show(4, "paper", "party.person-head", &[("name", txt(name))]);
            person(panel, h, 22, q, name, online.contains(&q), "party.person", &[]);
            if leader && p != q {
                panel.show(20, "golden_helmet", "party.transfer", &[]);
                panel.go(20, confirm(group.id, "party.transfer", Some(q)));
                panel.show(24, "red_dye", "party.kick", &[]);
                panel.go(24, confirm(group.id, "party.kick", Some(q)));
            }
        }
        PartyPage::Settings => {
            panel.show(4, "paper", "party.settings-head", &[]);
            let (icon, title) = if group.open {
                ("lime_dye", "공개 파티")
            } else {
                ("gray_dye", "비공개 파티")
            };
            let hint = if leader {
                "클릭하여 공개 여부 변경"
            } else {
                "파티장만 변경할 수 있습니다."
            };
            panel.show(
                20,
                icon,
                "party.open",
                &[("title", txt(title)), ("hint", txt(hint))],
            );
            if leader {
                panel.act(20, Action::Social("party.toggle", None));
                panel.show(33, "tnt", "party.disband", &[]);
                panel.go(33, confirm(group.id, "party.disband", None));
            }
            let key = if leader {
                "party.leave-leader"
            } else {
                "party.leave"
            };
            panel.show(24, "red_bed", key, &[]);
            panel.go(24, confirm(group.id, "party.leave", None));
        }
        _ => {
            let args = [
                ("leader", txt(h.name(group.leader))),
                ("online", txt(present(&group.members))),
                ("count", txt(group.members.len())),
                ("open", txt(if group.open { "공개" } else { "비공개" })),
                ("ready", txt(g.eligible(h, group.leader).len())),
                (
                    "chat",
                    mini(if h.channels.get(&p) == Some(&Channel::Party) {
                        "<aqua>켜짐</aqua>"
                    } else {
                        "꺼짐"
                    }),
                ),
            ];
            panel.show(4, "paper", "party.head", &args);
            for (slot, icon, key, to) in [
                (
                    24,
                    "player_head",
                    "party.members",
                    Page::Party(PartyPage::Members, 0),
                ),
                (22, "iron_sword", "party.battle", Page::Team(TeamPage::Mode)),
                (
                    51,
                    "comparator",
                    "party.settings",
                    Page::Party(PartyPage::Settings, 0),
                ),
            ] {
                panel.show(slot, icon, key, &args);
                panel.go(slot, to);
            }
            panel.show(20, "player_head", "party.invite", &[]);
            if leader {
                panel.go(20, Page::Input(Request::Invite, Box::new(home)));
            } else {
                // Says why it does not go on.
                panel.act(20, Action::Social("party.invite", Some(p)));
            }
            panel.show(47, "paper", "party.chat", &args);
            panel.act(47, Action::Social("party.chat", None));
        }
    }
}

impl PartyPage {
    fn is_public(self) -> bool {
        matches!(self, Self::Public)
    }
}

/// Carries out something of the network's friends and parties, and says it in the plugin's words.
/// Returns the sound that goes with it.
pub(super) fn carry_out(
    h: &mut HubService,
    p: Uuid,
    op: &str,
    target: Option<Uuid>,
    password: Option<&str>,
) -> Cue3 {
    let name = target.map_or_else(String::new, |q| h.name(q).to_owned());
    let leader = h.parties.party_of(p).is_some_and(|g| g.leader == p);
    let outcome = match op {
        "party.invite" if h.parties.party_of(p).is_some() && !leader => Err("파티장만 초대할 수 있습니다."),
        _ => h.social_action_with_password(p, op, target, password),
    };
    let kind = match op {
        "block" | "unblock" => "block",
        op if op.starts_with("friend.") => "friend",
        _ => "party",
    };
    let friends = target.is_some_and(|q| h.friends.are_friends(p, q));
    let key = match (op, outcome) {
        (_, Err(_)) => None,
        ("friend.add" | "friend.accept", _) if friends => Some("say.friend-made"),
        ("friend.add", _) => Some("say.friend-asked"),
        ("friend.deny", _) => Some("say.friend-denied"),
        ("friend.cancel", _) => Some("say.friend-cancelled"),
        ("friend.remove", _) => Some("say.friend-removed"),
        ("block", _) => Some("say.blocked"),
        ("unblock", _) => Some("say.unblocked"),
        ("party.invite", _) => Some("say.party-invited"),
        ("party.join", _) => Some("say.party-joined"),
        ("party.transfer", _) => Some("say.party-transferred"),
        ("party.kick", _) => Some("say.party-kicked"),
        _ => None,
    };
    if let Some(key) = key.filter(|_| !name.is_empty()) {
        let line = h
            .messages
            .get_in(TEXTS, key, &[("name", Placeholder::Text(name))]);
        h.notify(p, line);
    } else {
        reply(h, p, kind, outcome);
    }
    if outcome.is_err() {
        return NO;
    }
    match op {
        "friend.accept" | "party.accept" | "party.join" => ("minecraft:entity.player.levelup", 0.7, 1.2),
        "friend.deny" => NO,
        "friend.remove" => ("minecraft:entity.item.break", 0.6, 1.0),
        "friend.cancel" => ("minecraft:ui.button.click", 0.7, 1.0),
        "unblock" => ("minecraft:block.anvil.use", 0.5, 1.4),
        "block" => ("minecraft:block.anvil.land", 0.7, 1.1),
        _ => YES,
    }
}

/// Invites somebody, to a new party when there is none yet.
pub(super) fn invite(h: &mut HubService, p: Uuid, q: Uuid) -> Cue3 {
    if p != q && h.parties.party_of(p).is_none() {
        let outcome = h.social_action(p, "party.create", None);
        if outcome.is_err() {
            reply(h, p, "party", outcome);
            return NO;
        }
        let name = Placeholder::Text(h.name(q).to_owned());
        let line = h
            .messages
            .get_in(TEXTS, "say.party-created-for", &[("name", name)]);
        h.notify(p, line);
    }
    carry_out(h, p, "party.invite", Some(q), None)
}

/// Asks the chosen player, and answers where to go next.
fn submit(inst: &mut Instance, p: Uuid, req: Request, back: Page, target: Result<Uuid, String>) -> Page {
    let trying = "요청을 보낼";
    if let Some(reason) = restriction(inst, p, trying, false) {
        refuse(inst, p, &reason);
        return back;
    }
    let q = match target {
        Ok(q) => q,
        Err(name) => {
            say(inst, p, "common.no-player", &[("name", txt(name))]);
            inst.sound_to(p, NO.0, NO.1, NO.2);
            return back;
        }
    };
    let ctx = context(inst);
    let mut h = ctx.hub.lock();
    let sound = match req {
        Request::Friend => carry_out(&mut h, p, "friend.add", Some(q), None),
        Request::Invite => invite(&mut h, p, q),
        Request::Duel => {
            let g = ctx.game.lock();
            if let Some(reason) = g.duel_refusal(&h, p, q) {
                reply(&mut h, p, "duel", Err(reason));
                NO
            } else {
                return matches::duel_page(&g, p, q, None);
            }
        }
        Request::Versus { kit } => {
            let ok = ctx.game.lock().can_versus(&h, p, q);
            if ok {
                return matches::confirmation(&h, p, BattleMode::Versus, 1, kit, Some(q));
            }
            reply(&mut h, p, "battle", Err("도전할 상대 파티장을 찾을 수 없습니다."));
            NO
        }
    };
    drop(h);
    inst.sound_to(p, sound.0, sound.1, sound.2);
    back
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
                _ => page,
            }
        }
        Action::Submit(_) | Action::SubmitName(_) => {
            let (Page::Heads(req, back, _) | Page::Anvil(req, back)) = page else {
                return;
            };
            let target = match action {
                Action::Submit(q) => Ok(q),
                Action::SubmitName(name) => ctx.hub.lock().online_id(&name).ok_or(name),
                _ => return,
            };
            submit(inst, p, req, *back, target)
        }
        Action::InviteFriend(q) => {
            let sound = invite(&mut ctx.hub.lock(), p, q);
            inst.sound_to(p, sound.0, sound.1, sound.2);
            page
        }
        Action::Social(op, target) => {
            let sound = carry_out(&mut ctx.hub.lock(), p, op, target, None);
            inst.sound_to(p, sound.0, sound.1, sound.2);
            match page {
                Page::Friends(..) | Page::Party(PartyPage::Settings, _) => page,
                _ => Page::Party(PartyPage::Home, 0),
            }
        }
        Action::Confirm => {
            let Page::Confirm(confirmation, _) = page else {
                return;
            };
            match confirmation {
                Confirm::Withdraw(id) => {
                    withdraw(inst, p, Some(id));
                    close(inst, p);
                    return;
                }
                Confirm::Party {
                    group,
                    action,
                    member,
                } => {
                    let mut h = ctx.hub.lock();
                    if h.parties.party_of(p).is_some_and(|g| g.id == group) {
                        carry_out(&mut h, p, action, member, None);
                    } else {
                        reply(&mut h, p, "party", Err("파티 상태가 변경되었습니다."));
                    }
                    if member.is_some() {
                        Page::Party(PartyPage::Members, 0)
                    } else {
                        Page::Party(PartyPage::Home, 0)
                    }
                }
            }
        }
        _ => return,
    };
    open(inst, p, next);
}

/// Leaves a party battle: this one, or whichever the player is in.
pub(super) fn withdraw(inst: &mut Instance, p: Uuid, id: Option<u64>) {
    let gone = inst
        .resource_scope(|inst, st: &mut PvpArenaState| {
            let own = st.by_party_player.get(&p).copied();
            own.is_some() && (id.is_none() || own == id) && st.withdraw(inst, p, true)
        })
        .unwrap_or(false);
    let outcome = if gone {
        Ok("팀전에서 나갔습니다.")
    } else {
        Err("참가 중인 팀전이 없습니다.")
    };
    reply(&mut context(inst).hub.lock(), p, "battle", outcome);
}
