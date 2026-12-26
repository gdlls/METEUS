//! Hub behaviour inside running instances: sounds, disconnects and expired ranks.

use crate::runtime::{SharedHub, build, install, now_ms};
use crate::social::{ModerationCommand, moderate};
use mc_proto::packets::play::{PlayDisconnect, Sound};
use meteus_net::{OutMsg, SessionTx};
use meteus_runtime::Runnable;
use meteus_sim::hooks::Setup;
use meteus_sim::instance::Instance;
use meteus_sim::{CarryCore, InMsg, PlayerCarry, Services, SimContext};
use platform_db::profiles::PlayerProfile;
use platform_db::ranks::{Rank, RankGrant};
use platform_ui::lang::Messages;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::mpsc::UnboundedReceiver;
use uuid::Uuid;

struct World {
    ctx: SimContext,
    hub: Arc<SharedHub>,
}

impl World {
    fn new(names: &[&str]) -> World {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let (data, content) = (root.join("data"), root.join("content"));
        let messages = Arc::new(Messages::load_dir(&content.join("lang")).unwrap());
        let hub = build(messages, names.iter().copied());
        let sched = meteus_runtime::Scheduler::start(1, |_| {});
        sched.shutdown();
        let ctx = SimContext {
            sched,
            globals: meteus_sim::globals::Globals::shared(&data).unwrap(),
            maps: meteus_sim::maps::MapStore::shared(&data, &content).unwrap(),
            hub: crossbeam_channel::unbounded().0,
        };
        World { ctx, hub }
    }

    fn instance(&self, name: &str) -> Instance {
        let mut services = Services::default();
        services.insert(self.hub.clone());
        services.install(install);
        let template = self.ctx.maps.template("lobby2").unwrap();
        Instance::new_with_services(
            &self.ctx,
            name,
            template,
            ([0.0; 3], 0.0),
            &Setup::dev(),
            Arc::new(services),
        )
    }

    fn join(&self, inst: &mut Instance, uuid: Uuid, name: &str) -> UnboundedReceiver<OutMsg> {
        let version = mc_proto::ProtocolVersion::LATEST;
        let (tx, rx) = SessionTx::channel(version);
        let core = CarryCore {
            profile: mc_proto::packets::login::GameProfile {
                id: uuid,
                name: name.into(),
                properties: Vec::new(),
            },
            version,
            client_info: meteus_net::ClientInformation::default(),
            tx,
            entity_id: self.ctx.globals.allocate_entity_ids(1),
            perms: 0,
        };
        let mut carry = PlayerCarry::fresh(&core);
        carry.joined = true;
        inst.push_input(InMsg::Attach(Box::new(carry)));
        inst.drain();
        inst.tick();
        rx
    }
}

/// How many packets of a kind were sent, and whether the connection was closed with one.
fn received<P: mc_proto::packets::Packet>(rx: &mut UnboundedReceiver<OutMsg>) -> (usize, bool) {
    let (mut count, mut closed) = (0, false);
    while let Ok(msg) = rx.try_recv() {
        let (body, close) = match msg {
            OutMsg::Body(body) => (body, false),
            OutMsg::Close(body) => (body.into(), true),
            OutMsg::Flush => continue,
        };
        let parsed = mc_proto::packets::split(
            &body,
            mc_proto::ProtocolVersion::LATEST,
            mc_proto::State::Play,
            mc_proto::Direction::Clientbound,
        );
        if parsed.is_ok_and(|(kind, _)| kind == P::KIND) {
            count += 1;
            closed |= close;
        }
    }
    (count, closed)
}

#[test]
fn sounds_respect_the_sound_effects_setting() {
    let world = World::new(&["lobby-1"]);
    let mut inst = world.instance("lobby-1");
    let u = Uuid::from_u128(1);
    let mut rx = world.join(&mut inst, u, "Quiet");
    received::<Sound>(&mut rx);
    let all: [fn(&Instance, Uuid); 5] = [
        crate::sound::click,
        crate::sound::deny,
        crate::sound::success,
        crate::sound::win,
        crate::sound::round_score,
    ];
    all.iter().for_each(|play| play(&inst, u));
    assert_eq!(received::<Sound>(&mut rx).0, 5);
    world.hub.lock().profile_mut(u).unwrap().settings.sound_effects = false;
    all.iter().for_each(|play| play(&inst, u));
    assert_eq!(received::<Sound>(&mut rx).0, 0);
}

/// Staff in the lobby ban and kick players who are in a game on another instance.
/// Whether a packet with this text was sent.
fn reads(rx: &mut UnboundedReceiver<OutMsg>, text: &str) -> bool {
    let mut found = false;
    while let Ok(msg) = rx.try_recv() {
        if let OutMsg::Body(body) = msg {
            found |= body.windows(text.len()).any(|w| w == text.as_bytes());
        }
    }
    found
}

#[test]
fn who_dropped_out_of_a_match_is_offered_the_way_back() {
    let world = World::new(&["lobby-1", "bw-ship"]);
    let mut lobby = world.instance("lobby-1");
    let (a, b) = (Uuid::from_u128(1), Uuid::from_u128(2));
    let seat = |player, ttl| {
        let mut h = world.hub.lock();
        h.router.set_rejoin(player, "bw-ship", "배드워즈", ttl, now_ms());
    };
    seat(a, 60_000);
    let mut dropped = world.join(&mut lobby, a, "Dropped");
    lobby.tick();
    assert!(reads(&mut dropped, "[돌아가기]"));
    seat(b, 0);
    let mut late = world.join(&mut lobby, b, "Late");
    lobby.tick();
    assert!(!reads(&mut late, "[돌아가기]"), "that match no longer waits");
}

#[test]
fn a_games_own_chat_has_no_wait_between_lines() {
    let world = World::new(&["game-1"]);
    let mut inst = world.instance("game-1");
    let (a, b) = (Uuid::from_u128(1), Uuid::from_u128(2));
    let _a = world.join(&mut inst, a, "Alpha");
    let mut heard = world.join(&mut inst, b, "Beta");
    inst.tick();
    received::<PlayDisconnect>(&mut heard);
    for line in ["무지개", "모닥불", "대걸레"] {
        assert!(crate::minigame::scoped_chat(
            &inst,
            a,
            line,
            &mc_text::Component::text(""),
            &[a, b]
        ));
    }
    inst.tick();
    assert_eq!(received::<mc_proto::packets::play::SystemChat>(&mut heard).0, 3);
    let team = mc_text::Component::text("[팀]");
    assert!(crate::minigame::scoped_chat(&inst, a, "안녕", &team, &[b]));
    let said = world.hub.lock().mailbox[&b][0].plain();
    assert_eq!(said, "[팀] Alpha: 안녕");
}

#[test]
fn bans_and_kicks_reach_other_instances() {
    let world = World::new(&["lobby-1", "bw-1"]);
    let mut lobby = world.instance("lobby-1");
    let mut game = world.instance("bw-1");
    let ids: Vec<Uuid> = (1..=3).map(Uuid::from_u128).collect();
    let mut staff = PlayerProfile::new(ids[0], "Mod");
    staff.ranks.push(RankGrant {
        rank: Rank::Moderator,
        source: "console".into(),
        granted_by: None,
        expires_at_ms: None,
    });
    world.hub.lock().cache_profile(staff);
    let _staff_rx = world.join(&mut lobby, ids[0], "Mod");
    let mut banned = world.join(&mut game, ids[1], "Cheater");
    let mut kicked = world.join(&mut game, ids[2], "Rude");
    {
        let mut h = world.hub.lock();
        moderate(None, &mut h, ids[0], ModerationCommand::Ban, "Cheater perm 핵");
        moderate(None, &mut h, ids[0], ModerationCommand::Kick, "Rude 욕설");
        // A shorter ban on top does not shorten it.
        moderate(None, &mut h, ids[0], ModerationCommand::Ban, "Cheater 1m 핵");
        let ban = h.profile(ids[1]).unwrap().active_ban.clone().unwrap();
        assert_eq!(ban.expires_at_ms, None);
        // Both read why, on a screen in the server's own style.
        let (ban, kick) = (h.kicks[&ids[1]].plain(), h.kicks[&ids[2]].plain());
        assert!(ban.contains("METEUS") && ban.contains("사유: 핵"), "{ban}");
        assert!(kick.contains("METEUS") && kick.contains("사유: 욕설"), "{kick}");
    }
    lobby.tick();
    assert_eq!(received::<PlayDisconnect>(&mut banned).0, 0, "not their instance");
    game.tick();
    // The connection is closed by the server, not left to the client.
    assert_eq!(received::<PlayDisconnect>(&mut banned), (1, true));
    assert_eq!(received::<PlayDisconnect>(&mut kicked), (1, true));
    assert!(world.hub.lock().kicks.is_empty());
}

#[test]
fn an_expired_rank_ends_flight_in_the_lobby() {
    let world = World::new(&["lobby-1"]);
    let mut inst = world.instance("lobby-1");
    let u = Uuid::from_u128(1);
    let mut profile = PlayerProfile::new(u, "Timed");
    profile.ranks.push(RankGrant {
        rank: Rank::Youtuber,
        source: "staff".into(),
        granted_by: None,
        expires_at_ms: Some(now_ms() + 60_000),
    });
    world.hub.lock().cache_profile(profile);
    let _rx = world.join(&mut inst, u, "Timed");
    inst.set_game_mode_of(u, 2);
    inst.set_allow_flight(u, true);
    inst.set_flying(u, true);
    for _ in 0..40 {
        inst.tick();
    }
    assert!(inst.is_flying(u), "still active");
    {
        let mut h = world.hub.lock();
        h.profile_mut(u).unwrap().ranks[0].expires_at_ms = Some(now_ms() - 1);
        h.last_rank_sweep_ms = 0;
    }
    for _ in 0..40 {
        inst.tick();
    }
    assert!(!inst.is_flying(u));
    assert_eq!(world.hub.lock().snapshot.read().players[&u].rank, Rank::Default);
}

/// The staff tools follow the live rank: nobody has them just by being online.
#[test]
fn staff_tools_need_the_rank_and_leave_with_it() {
    use meteus_sim::hub::HubMsg;
    use meteus_sim::perms::{ADMIN, DEV, OFFLINE, OWNER, STAFF};
    let mut world = World::new(&["lobby-1", "skywars"]);
    let (tx, moves) = crossbeam_channel::unbounded();
    world.ctx.hub = tx;
    let mut inst = world.instance("lobby-1");
    let mut join = |rank: Rank, n: u128| {
        let mut profile = PlayerProfile::new(Uuid::from_u128(n), "Someone");
        profile.ranks.push(RankGrant {
            rank,
            source: "console".into(),
            granted_by: None,
            expires_at_ms: None,
        });
        world.hub.lock().cache_profile(profile);
        let _rx = world.join(&mut inst, Uuid::from_u128(n), &format!("Someone{n}"));
        Uuid::from_u128(n)
    };
    let everyone = [
        (join(Rank::Default, 1), 0, 0),
        (join(Rank::Youtuber, 2), 0, 0),
        (join(Rank::Moderator, 3), STAFF, 1),
        (join(Rank::Admin, 4), STAFF | ADMIN, 2),
        (join(Rank::Owner, 5), STAFF | ADMIN | OWNER, 2),
    ];
    let transferred = || {
        let sent = moves.try_iter().filter(|m| matches!(m, HubMsg::Transfer { .. }));
        sent.count()
    };
    transferred();
    for (p, bits, tools) in everyone {
        assert_eq!(inst.perms(p), bits);
        inst.set_game_mode_of(p, 2);
        for line in [
            "give diamond",
            "effect speed",
            "devcrash",
            "devxp 5",
            "server nowhere",
            "server lobby-1",
        ] {
            inst.execute_command(p, line);
        }
        assert_eq!(transferred(), 0);
        assert!(inst.inventory(p).unwrap().items.iter().all(|i| i.is_empty()));
        inst.execute_command(p, "server skywars");
        assert_eq!(transferred(), usize::from(tools >= 1), "/server with {bits:b}");
        inst.execute_command(p, "gamemode creative");
        assert_eq!(inst.game_mode(p), Some(if tools >= 2 { 1 } else { 2 }));
    }

    // A title that runs out in the middle of a stay: neither shown nor obeyed any more.
    let admin = everyone[3].0;
    {
        let mut h = world.hub.lock();
        h.profile_mut(admin).unwrap().ranks[0].expires_at_ms = Some(now_ms() - 1);
    }
    inst.execute_command(admin, "gamemode survival");
    assert_eq!(
        inst.game_mode(admin),
        Some(1),
        "the rank decides, not the old permission"
    );
    world.hub.lock().last_rank_sweep_ms = 0;
    for _ in 0..40 {
        inst.tick();
    }
    assert_eq!(inst.perms(admin), 0);

    // Offline mode keeps its development commands whatever the rank.
    let dev = everyone[0].0;
    inst.set_perms(dev, OFFLINE);
    crate::staff::show_commands(&mut inst, dev, Rank::Default);
    assert_eq!(inst.perms(dev), DEV | ADMIN | STAFF);
    inst.execute_command(dev, "gamemode spectator");
    assert_eq!(inst.game_mode(dev), Some(3));
}

#[test]
fn an_absent_player_gives_the_seat_back_after_a_warning() {
    use crate::matchflow;
    use mc_proto::packets::play::SystemChat;
    use meteus_sim::hub::HubMsg;
    let mut world = World::new(&["skywars", "skywars-lobby"]);
    let (tx, moves) = crossbeam_channel::unbounded();
    world.ctx.hub = tx;
    let mut inst = world.instance("skywars");
    let (away, here) = (Uuid::from_u128(1), Uuid::from_u128(2));
    let mut rx = world.join(&mut inst, away, "Away");
    let _here = world.join(&mut inst, here, "Here");
    let messages = world.hub.lock().messages.clone();
    received::<SystemChat>(&mut rx);
    let gone = || -> Vec<Uuid> {
        moves
            .try_iter()
            .filter_map(|m| match m {
                HubMsg::Transfer { player, target } if target == "skywars-lobby" => Some(player),
                _ => None,
            })
            .collect()
    };
    for second in 0..80 {
        // One of the two only looks around.
        let at = inst.position(here).unwrap();
        inst.teleport(here, at, Some((second as f32, 0.0)));
        matchflow::idle_second(&mut inst, &messages, &[away, here], 60);
        if second < 39 {
            assert_eq!(received::<SystemChat>(&mut rx).0, 0, "second {second}");
        }
        if second < 59 {
            assert!(gone().is_empty(), "second {second}");
        }
    }
    assert_eq!(gone(), vec![away]);
    assert_eq!(received::<SystemChat>(&mut rx).0, 2, "a warning and the reason");
}

fn mail(hub: &SharedHub, u: Uuid) -> String {
    let lines = hub.lock().mailbox.remove(&u).unwrap_or_default();
    lines.iter().map(|l| l.plain()).collect::<Vec<_>>().join("\n")
}

#[test]
fn a_leader_takes_the_party_along_but_nobody_out_of_a_game() {
    use meteus_sim::hub::HubMsg;
    let mut world = World::new(&["lobby-1", "skywars-lobby", "bw-1"]);
    let (tx, moves) = crossbeam_channel::unbounded();
    world.ctx.hub = tx;
    let mut lobby = world.instance("lobby-1");
    let mut other = world.instance("skywars-lobby");
    let mut game = world.instance("bw-1");
    let [lead, near, far, busy] = [1, 2, 3, 4].map(Uuid::from_u128);
    let _a = world.join(&mut lobby, lead, "Lead");
    let _b = world.join(&mut lobby, near, "Near");
    let _c = world.join(&mut other, far, "Far");
    let _d = world.join(&mut game, busy, "Busy");
    {
        let mut h = world.hub.lock();
        for m in [near, far, busy] {
            h.social_action(lead, "party.invite", Some(m)).unwrap();
            h.social_action(m, "party.accept", None).unwrap();
        }
        assert_eq!(
            h.social_action(near, "party.warp", None),
            Err("파티장만 할 수 있습니다.")
        );
        let mut followers = h.party_followers(lead);
        followers.sort();
        assert_eq!(followers, [near, far]);
        assert!(h.party_followers(near).is_empty(), "a member leads nobody");
    }
    lobby.execute_command(lead, "party warp");
    for inst in [&mut lobby, &mut other, &mut game] {
        inst.tick();
    }
    let sent: Vec<(Uuid, String)> = moves
        .try_iter()
        .filter_map(|m| match m {
            HubMsg::Transfer { player, target } => Some((player, target)),
            _ => None,
        })
        .collect();
    assert_eq!(
        sent,
        [(far, "lobby-1".to_owned())],
        "the others are there or play"
    );
}

#[test]
fn requests_have_buttons_and_cannot_be_used_to_spam() {
    let world = World::new(&["lobby-1"]);
    let mut inst = world.instance("lobby-1");
    let [a, b] = [1, 2].map(Uuid::from_u128);
    let _a = world.join(&mut inst, a, "Asker");
    let _b = world.join(&mut inst, b, "Asked");
    mail(&world.hub, b);
    let mut h = world.hub.lock();
    h.social_action(a, "party.invite", Some(b)).unwrap();
    let line = h.mailbox.remove(&b).unwrap().remove(0);
    let json = line.to_json(mc_proto::ProtocolVersion::LATEST.number());
    assert!(
        json.contains("/파티 수락 Asker") && json.contains("/파티 거절 Asker"),
        "{json}"
    );
    assert!(!line.plain().contains('<'), "{}", line.plain());
    for _ in 0..50 {
        h.social_action(a, "party.disband", None).unwrap();
        h.social_action(a, "party.invite", Some(b)).unwrap();
        h.social_action(a, "friend.add", Some(b)).unwrap();
        h.social_action(a, "friend.cancel", Some(b)).unwrap();
    }
    // The party again is no news, the first request for friendship is.
    assert_eq!(h.mailbox.get(&b).map_or(0, Vec::len), 1);
    h.social_action(b, "party.deny", None).unwrap();
    assert!(h.mailbox[&a].last().unwrap().plain().contains("거절"));
}

#[test]
fn whispers_name_both_sides_and_stop_a_flood() {
    let world = World::new(&["lobby-1"]);
    let mut inst = world.instance("lobby-1");
    let [a, b] = [1, 2].map(Uuid::from_u128);
    let _a = world.join(&mut inst, a, "Alpha");
    let _b = world.join(&mut inst, b, "Beta");
    let hub = &world.hub;
    // The commands' answers stay in the mailbox until the next tick.
    let mut run = |u: Uuid, line: &str| {
        mail(hub, a);
        mail(hub, b);
        inst.execute_command(u, line);
        (mail(hub, a), mail(hub, b))
    };
    let (sent, got) = run(a, "msg Beta 안녕 <red>");
    assert!(
        sent.contains("[나 -> Beta]") && got.contains("[Alpha -> 나]"),
        "{sent} {got}"
    );
    assert!(got.contains("안녕 <red>"), "no markup from players: {got}");
    assert!(run(b, "r 응").0.contains("응"));
    assert!(run(a, "msg Nobody 안녕").0.contains("찾을 수 없습니다"));
    assert!(run(a, "msg Beta").0.contains("/귓속말"));
    let long = "가".repeat(200);
    assert!(run(a, &format!("msg Beta {long}")).1.is_empty());
    hub.lock().profile_mut(b).unwrap().settings.private_messages = platform_db::profiles::Audience::None;
    let refused = run(a, "msg Beta 저기").0;
    assert!(refused.contains("Beta") && !refused.contains('<'), "{refused}");
    hub.lock().profile_mut(b).unwrap().settings.private_messages = platform_db::profiles::Audience::All;
    let arrived = (0..100).filter(|i| !run(a, &format!("msg Beta {i}")).1.is_empty());
    assert!(arrived.count() < 8);
}

#[test]
fn a_flood_of_commands_is_dropped_and_ends() {
    let world = World::new(&["lobby-1"]);
    let mut inst = world.instance("lobby-1");
    let u = Uuid::from_u128(1);
    let _rx = world.join(&mut inst, u, "Typist");
    let answered = |inst: &mut Instance| {
        mail(&world.hub, u);
        inst.execute_command(u, "party");
        !mail(&world.hub, u).is_empty()
    };
    let through = (0..500).filter(|_| answered(&mut inst)).count();
    assert!((20..60).contains(&through), "{through}");
    for _ in 0..40 {
        inst.tick();
    }
    assert!(answered(&mut inst), "back to normal after two seconds");
}

#[test]
fn a_name_belongs_to_whoever_has_it_now() {
    let world = World::new(&["lobby-1"]);
    let mut inst = world.instance("lobby-1");
    let [staff, old, new] = [1, 2, 3].map(Uuid::from_u128);
    let mut moderator = PlayerProfile::new(staff, "Mod");
    moderator.ranks.push(RankGrant {
        rank: Rank::Moderator,
        source: "console".into(),
        granted_by: None,
        expires_at_ms: None,
    });
    world.hub.lock().cache_profile(moderator);
    let _s = world.join(&mut inst, staff, "Mod");
    // "Famous" plays, renames the account, and somebody else takes the name.
    let leave = |inst: &mut Instance, u: Uuid| {
        inst.push_input(InMsg::Disconnected { player: u });
        inst.drain();
        inst.tick();
    };
    let _o = world.join(&mut inst, old, "Famous");
    leave(&mut inst, old);
    let _n = world.join(&mut inst, new, "Famous");
    leave(&mut inst, new);
    let mut h = world.hub.lock();
    // A nickname does not make anybody its target either.
    h.set_nick(old, Some("Famous".into()));
    moderate(None, &mut h, staff, ModerationCommand::Ban, "Famous perm 핵");
    assert!(h.profile(new).unwrap().active_ban.is_some());
    assert!(h.profile(old).unwrap().active_ban.is_none());
    assert_eq!(h.friends.id_by_name("famous"), Some(new));
}

#[test]
fn a_level_cosmetic_stays_when_a_title_runs_out() {
    let world = World::new(&["lobby-1"]);
    let mut inst = world.instance("lobby-1");
    let u = Uuid::from_u128(1);
    let catalog = world.hub.lock().cosmetics.clone().unwrap();
    let item = platform_ui::cosmetics::CosmeticCategory::ALL
        .iter()
        .flat_map(|c| catalog.of(*c))
        .find(|c| c.unlock.is_some() && c.is_free())
        .expect("a level cosmetic")
        .clone();
    let unlock = item.unlock.clone().unwrap();
    let mut profile = PlayerProfile::new(u, "Timed");
    profile.ranks.push(RankGrant {
        rank: Rank::Youtuber,
        source: "staff".into(),
        granted_by: None,
        expires_at_ms: Some(now_ms() + 60_000),
    });
    profile
        .equipped_cosmetics
        .insert(item.category.key().into(), item.id.clone());
    world.hub.lock().cache_profile(profile);
    let _rx = world.join(&mut inst, u, "Timed");
    let mut h = world.hub.lock();
    let op = platform_db::economy::CounterOp::Set;
    h.add_stat(u, &unlock.game, "xp", op, 100_000_000);
    h.profile_mut(u).unwrap().ranks[0].expires_at_ms = Some(now_ms() - 1);
    h.last_rank_sweep_ms = 0;
    h.sweep_ranks_if_due(now_ms());
    assert_eq!(h.last_known_rank[&u], Rank::Default);
    let equipped = &h.profile(u).unwrap().equipped_cosmetics;
    assert_eq!(equipped.get(item.category.key()), Some(&item.id));
}

#[test]
fn staff_mutes_like_the_pvp_plugin() {
    let world = World::new(&["lobby-1"]);
    let mut inst = world.instance("lobby-1");
    let [staff, rude, boss] = [1, 2, 3].map(Uuid::from_u128);
    let _s = world.join(&mut inst, staff, "Mod");
    let _r = world.join(&mut inst, rude, "Rude");
    let _b = world.join(&mut inst, boss, "Boss");
    for (who, rank) in [(staff, Rank::Moderator), (boss, Rank::Owner)] {
        let grant = RankGrant {
            rank,
            source: "console".into(),
            granted_by: None,
            expires_at_ms: None,
        };
        world.hub.lock().grant_rank(who, grant, now_ms());
    }
    for u in [staff, rude, boss] {
        inst.set_perms(u, meteus_sim::perms::STAFF);
    }
    let hub = &world.hub;
    let mut run = |u: Uuid, line: &str| {
        mail(hub, staff);
        mail(hub, rude);
        inst.execute_command(u, line);
        (mail(hub, staff), mail(hub, rude))
    };
    // Without a duration a mute lasts an hour, and what follows the name is the reason.
    let (told, got) = run(staff, "staff mute Rude 욕설 반복");
    assert!(
        told.contains("Rude") && told.contains("사유: 욕설 반복"),
        "{told}"
    );
    assert!(
        got.contains("채팅 금지") && (got.contains("1시간 0분") || got.contains("59분")),
        "{got}"
    );
    let info = run(staff, "운영 정보 Rude").0;
    assert!(info.contains("적용 중") && info.contains("욕설 반복"), "{info}");
    assert!(run(staff, "staff muted").0.contains("총 1명"));
    assert!(run(staff, "staff unmute Rude").1.contains("해제되었습니다"));
    assert!(
        run(staff, "staff unmute Rude")
            .0
            .contains("채팅 금지 상태가 아닙니다")
    );
    assert!(run(staff, "staff muted").0.contains("없습니다"));
    assert!(run(staff, "staff mute Rude 30분 도배").0.contains("30분"));
    assert!(run(staff, "staff unmute Rude").1.contains("해제되었습니다"));
    // Neither a typo in the duration, nor the wrong rank, nor a higher target mutes anybody.
    assert!(run(staff, "staff mute Rude 30x 도배").0.contains("기간"));
    assert!(run(staff, "staff mute Boss 1h x").0.contains("권한이 없습니다"));
    assert!(run(rude, "staff mute Mod 1h x").1.contains("권한이 없습니다"));
    let help = run(staff, "staff").0;
    assert!(help.contains("/staff mute <플레이어> [기간] [사유]"), "{help}");
    let h = hub.lock();
    assert!(
        [staff, rude, boss]
            .iter()
            .all(|&u| h.profile(u).unwrap().active_mute.is_none())
    );
}
