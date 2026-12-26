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
        if second < 40 {
            assert_eq!(received::<SystemChat>(&mut rx).0, 0, "second {second}");
        }
        if second < 59 {
            assert!(gone().is_empty(), "second {second}");
        }
    }
    assert_eq!(gone(), vec![away]);
    assert_eq!(received::<SystemChat>(&mut rx).0, 2, "a warning and the reason");
}
