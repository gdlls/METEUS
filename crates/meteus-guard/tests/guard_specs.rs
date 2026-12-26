use mc_data::blocks::BlockTable;
use mc_proto::ids::PacketKind as K;
use mc_proto::packets::combat::{InteractAction, InteractEntity};
use mc_proto::packets::play::{
    AcceptTeleportation, MovePlayer, MovePlayerPos, PlayPing, PlayPong, PlayerLoaded, PlayerPosition,
};
use mc_proto::packets::{Packet, decode, encode, split};
use mc_proto::{Direction, ProtocolVersion, State};
use mc_types::BlockPos;
use mc_world::chunk::{Dimension, World};
use meteus_guard::{GuardConfig, GuardMode, MeteusGuard, setup_guard};
use meteus_net::{OutMsg, SessionTx};
use meteus_runtime::Runnable;
use meteus_sim::globals::Globals;
use meteus_sim::guard::{AttackContext, Guard, MoveContext, Verdict};
use meteus_sim::hooks::Setup;
use meteus_sim::instance::Instance;
use meteus_sim::maps::MapStore;
use meteus_sim::physics;
use meteus_sim::{CarryCore, InMsg, PlayerCarry, SimContext};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use tokio::sync::mpsc::UnboundedReceiver;
use uuid::Uuid;

fn next_uuid() -> Uuid {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    Uuid::from_u128(NEXT.fetch_add(1, Ordering::Relaxed) as u128)
}

fn sim_ctx() -> &'static SimContext {
    static CTX: OnceLock<SimContext> = OnceLock::new();
    CTX.get_or_init(|| {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let sched = meteus_runtime::Scheduler::start(1, |_| {});
        sched.shutdown();
        let data = root.join("data");
        let content = root.join("content");
        SimContext {
            sched,
            globals: Globals::shared(&data).unwrap(),
            maps: MapStore::shared(&data, &content).unwrap(),
            hub: crossbeam_channel::unbounded().0,
        }
    })
}

fn flat_stone_world(blocks: &Arc<BlockTable>) -> World {
    let stone = blocks.state("minecraft:stone", &[]).unwrap();
    let mut world = World::new(Dimension::OVERWORLD, 0);
    for x in -16..=16 {
        for z in -16..=16 {
            world.set_block(x, 63, z, stone, blocks);
        }
    }
    world
}

#[allow(clippy::too_many_arguments)]
fn make_move<'a>(
    player: Uuid,
    version: ProtocolVersion,
    from: [f64; 3],
    to: [f64; 3],
    on_ground: bool,
    was_on_ground: bool,
    world: &'a World,
    blocks: &'a BlockTable,
    now_nanos: u64,
) -> MoveContext<'a> {
    MoveContext {
        player,
        version,
        from,
        to,
        yaw: 0.0,
        pitch: 0.0,
        on_ground,
        was_on_ground,
        sprinting: false,
        sneaking: false,
        flying: false,
        may_fly: false,
        gliding: false,
        game_mode: 0,
        using_item: false,
        sneaking_speed: 0.3,
        nearby_mobs: 0,
        move_speed: 0.1,
        unfrosted_speed: None,
        jump_boost_amp: None,
        speed_amp: None,
        slowness_amp: None,
        slow_falling: false,
        levitation_amp: None,
        spin_ticks: 0,
        in_water: false,
        in_lava: false,
        dolphins_grace: false,
        water_movement_efficiency: 0.0,
        has_weaving: false,
        can_walk_on_powder_snow: false,
        was_in_powder_snow: false,
        fall_distance: 0.0,
        eye_height: 1.62,
        height: 1.8,
        world,
        blocks,
        now_nanos,
    }
}

fn step_vanilla_walk(
    vel: &mut [f64; 3],
    pos: &mut [f64; 3],
    sprinting: bool,
    jump: bool,
    was_on_ground: bool,
    using_item: bool,
) -> bool {
    let base_speed = 0.1 * if sprinting { 1.3 } else { 1.0 };
    let slip = if was_on_ground { 0.6_f32 as f64 } else { 1.0 };
    let move_speed = if was_on_ground {
        base_speed * (0.21600002_f32 as f64 / (slip * slip * slip))
    } else if sprinting {
        0.025999999_f32 as f64
    } else {
        0.02
    };
    let forward = 0.98 * if using_item { 0.2_f32 as f64 } else { 1.0 };
    if jump && was_on_ground {
        vel[1] = 0.42_f32 as f64;
        if sprinting {
            vel[2] += 0.2_f32 as f64;
        }
    }
    vel[2] += forward * move_speed;
    pos[0] += vel[0];
    let next_y = pos[1] + vel[1];
    let on_ground = next_y <= 64.0;
    pos[1] = if on_ground { 64.0 } else { next_y };
    pos[2] += vel[2];

    let horiz_drag = if was_on_ground {
        0.6_f32 as f64 * 0.91_f32 as f64
    } else {
        0.91_f32 as f64
    };
    let vy = if on_ground { 0.0 } else { vel[1] } - 0.08;
    vel[0] *= horiz_drag;
    vel[1] = vy * 0.98_f32 as f64;
    vel[2] *= horiz_drag;
    on_ground
}

#[test]
fn teleport_confirmation_drops_stale_confirmed_velocity() {
    let ctx = sim_ctx();
    let world = flat_stone_world(&ctx.maps.blocks);
    for version in [ProtocolVersion::LATEST, ProtocolVersion::V765] {
        let mut guard = MeteusGuard::enforcing();
        let player = next_uuid();
        let mut now_ns = 1_000_000_000_u64;

        // A confirmed knockback/launch, then a server teleport to a new spot.
        guard.velocity(player, [0.0, 0.0, 1.5], Some(-7));
        guard.transaction(player, -7);
        let dest = [1.5, 64.0, 1.5];
        guard.on_teleport(player, dest, 11);
        guard.teleport_confirmed(player, 11);

        // The first move at the destination is a neutral idle move: it must be accepted
        // with no missed-knockback alert from the pre-teleport velocity.
        now_ns += 50_000_000;
        let mv = make_move(
            player,
            version,
            dest,
            dest,
            true,
            true,
            &world,
            &ctx.maps.blocks,
            now_ns,
        );
        assert_eq!(
            guard.movement_ctx(&mv),
            Verdict::Accept,
            "idle move after a confirmed teleport on {version:?}"
        );
        assert!(
            guard.drain_alerts().is_empty(),
            "pre-teleport velocity must not alert after teleport confirmation on {version:?}"
        );
    }
}

#[test]
fn duplicate_confirmed_velocity_is_consumed_once() {
    let ctx = sim_ctx();
    let world = flat_stone_world(&ctx.maps.blocks);
    for version in [ProtocolVersion::LATEST, ProtocolVersion::V765] {
        let mut guard = MeteusGuard::enforcing();
        let player = next_uuid();
        let mut now_ns = 1_000_000_000_u64;

        // Two identical velocity reports for the same tick (e.g. a manual notify plus the
        // automatic `hurt_marked` report) arrive with separate transactions.
        let granted = [0.0, 0.2, 0.0];
        guard.velocity(player, granted, Some(-11));
        guard.velocity(player, granted, Some(-12));
        guard.transaction(player, -11);
        guard.transaction(player, -12);

        let from = [0.5, 64.0, 0.5];
        let launched = [from[0], from[1] + granted[1], from[2]];
        now_ns += 50_000_000;
        let mv = make_move(
            player,
            version,
            from,
            launched,
            false,
            true,
            &world,
            &ctx.maps.blocks,
            now_ns,
        );
        assert_eq!(
            guard.movement_ctx(&mv),
            Verdict::Accept,
            "granted velocity move on {version:?}"
        );
        assert!(
            guard.drain_alerts().is_empty(),
            "granted velocity must not alert on {version:?}"
        );

        // The next tick continues from the post-launch velocity (0.2 - 0.08) * 0.98 = 0.1176.
        // A leftover duplicate bound to the second transaction would falsely flag this move.
        let next = [launched[0], launched[1] + (granted[1] - 0.08) * 0.98, launched[2]];
        now_ns += 50_000_000;
        let mv = make_move(
            player,
            version,
            launched,
            next,
            false,
            false,
            &world,
            &ctx.maps.blocks,
            now_ns,
        );
        assert_eq!(
            guard.movement_ctx(&mv),
            Verdict::Accept,
            "follow-up fall move on {version:?}"
        );
        assert!(
            guard.drain_alerts().is_empty(),
            "duplicate confirmed velocity must be consumed once on {version:?}"
        );
    }
}

#[test]
fn legitimate_movement_and_server_velocity_zero_flags() {
    let ctx = sim_ctx();
    let world = flat_stone_world(&ctx.maps.blocks);

    for version in [ProtocolVersion::LATEST, ProtocolVersion::V765] {
        let mut guard = MeteusGuard::enforcing();
        let player = next_uuid();
        let target = next_uuid();
        let mut now_ns = 1_000_000_000_u64;
        let mut pos = [0.5, 64.0, 0.5];
        let mut vel = [0.0, -0.0784, 0.0];
        let mut on_ground = true;

        // 1. Walking forward 10 ticks
        for _ in 0..10 {
            let from = pos;
            let was = on_ground;
            on_ground = step_vanilla_walk(&mut vel, &mut pos, false, false, was, false);
            now_ns += 50_000_000;
            let mv = make_move(
                player,
                version,
                from,
                pos,
                on_ground,
                was,
                &world,
                &ctx.maps.blocks,
                now_ns,
            );
            assert_eq!(
                guard.movement_ctx(&mv),
                Verdict::Accept,
                "walk setback on {version:?}"
            );
        }

        // 2. Sprinting forward 10 ticks
        for _ in 0..10 {
            let from = pos;
            let was = on_ground;
            on_ground = step_vanilla_walk(&mut vel, &mut pos, true, false, was, false);
            now_ns += 50_000_000;
            let mut mv = make_move(
                player,
                version,
                from,
                pos,
                on_ground,
                was,
                &world,
                &ctx.maps.blocks,
                now_ns,
            );
            mv.sprinting = true;
            assert_eq!(
                guard.movement_ctx(&mv),
                Verdict::Accept,
                "sprint setback on {version:?}"
            );
        }

        // 3. Sprint-jump arc until landing
        let mut jumped = false;
        for _ in 0..16 {
            let from = pos;
            let was = on_ground;
            let want_jump = !jumped && was;
            jumped |= want_jump;
            on_ground = step_vanilla_walk(&mut vel, &mut pos, true, want_jump, was, false);
            now_ns += 50_000_000;
            let mut mv = make_move(
                player,
                version,
                from,
                pos,
                on_ground,
                was,
                &world,
                &ctx.maps.blocks,
                now_ns,
            );
            mv.sprinting = true;
            assert_eq!(
                guard.movement_ctx(&mv),
                Verdict::Accept,
                "jump setback on {version:?}"
            );
        }

        // 4. Slow item-use walking
        for _ in 0..8 {
            let from = pos;
            let was = on_ground;
            on_ground = step_vanilla_walk(&mut vel, &mut pos, false, false, was, true);
            now_ns += 50_000_000;
            let mut mv = make_move(
                player,
                version,
                from,
                pos,
                on_ground,
                was,
                &world,
                &ctx.maps.blocks,
                now_ns,
            );
            mv.using_item = true;
            assert_eq!(
                guard.movement_ctx(&mv),
                Verdict::Accept,
                "using_item walk setback on {version:?}"
            );
        }

        // 5. Server-granted launchpad/knockback velocity confirmed via transaction
        let server_vel = [0.0, 0.9, 0.7];
        guard.velocity(player, server_vel, Some(-42));
        guard.transaction(player, -42);
        let from = pos;
        let was = on_ground;
        let launched_to = [from[0], from[1] + server_vel[1], from[2] + server_vel[2]];
        now_ns += 50_000_000;
        let mv = make_move(
            player,
            version,
            from,
            launched_to,
            false,
            was,
            &world,
            &ctx.maps.blocks,
            now_ns,
        );
        assert_eq!(
            guard.movement_ctx(&mv),
            Verdict::Accept,
            "confirmed server velocity setback on {version:?}"
        );

        // 6. Water swimming (teleport player cleanly to the water pool)
        let mut water_world = flat_stone_world(&ctx.maps.blocks);
        let water = ctx
            .maps
            .blocks
            .state("minecraft:water", &[("level".into(), "0".into())])
            .unwrap();
        for x in 0..4 {
            for z in 0..4 {
                water_world.set_block(x, 64, z, water, &ctx.maps.blocks);
            }
        }
        let w_from = [1.5, 64.0, 1.5];
        guard.on_teleport(player, w_from, 99);
        guard.teleport_confirmed(player, 99);
        let w_to = [1.5, 64.0, 1.5 + 0.98 * 0.02];
        now_ns += 50_000_000;
        let mut w_mv = make_move(
            player,
            version,
            w_from,
            w_to,
            false,
            false,
            &water_world,
            &ctx.maps.blocks,
            now_ns,
        );
        w_mv.in_water = true;
        assert_eq!(
            guard.movement_ctx(&w_mv),
            Verdict::Accept,
            "swim setback on {version:?}"
        );

        // 7. Legitimate 2.8-block melee hit
        let hit = AttackContext {
            attacker: player,
            target,
            attacker_eye: [0.5, 65.62, 0.5],
            target_box: physics::entity_box([0.5, 64.0, 3.3], 0.6, 1.8),
            creative: false,
            reach_attribute: 3.0,
            world: &world,
            blocks: &ctx.maps.blocks,
        };
        assert!(
            guard.attack(&hit),
            "legitimate 2.8-block hit cancelled on {version:?}"
        );

        assert!(
            guard.drain_alerts().is_empty(),
            "unexpected alerts for legitimate actions on {version:?}"
        );
    }
}

#[test]
fn cheats_detected_and_enforced() {
    let ctx = sim_ctx();
    let mut world = flat_stone_world(&ctx.maps.blocks);
    let stone = ctx.maps.blocks.state("minecraft:stone", &[]).unwrap();
    // Place a solid 2-block-tall wall at z = 3 for Phase and Wall-LOS checks.
    for x in -1..=2 {
        for y in 64..=66 {
            world.set_block(x, y, 3, stone, &ctx.maps.blocks);
        }
    }

    // 1. Simulation: Enforce triggers Setback; LogOnly emits alert without setback.
    let p_speed = next_uuid();
    let mut g_enforce = MeteusGuard::enforcing();
    let mut g_log = MeteusGuard::log_only();
    let speed_mv = make_move(
        p_speed,
        ProtocolVersion::LATEST,
        [0.5, 64.0, 0.5],
        [2.0, 64.0, 0.5],
        true,
        true,
        &world,
        &ctx.maps.blocks,
        1_000_000_000,
    );
    assert_eq!(g_enforce.movement_ctx(&speed_mv), Verdict::Setback);
    let e_alerts = g_enforce.drain_alerts();
    assert!(e_alerts.iter().any(|a| a.check == "Simulation" && a.setback));

    for step in 0..5 {
        let mv = make_move(
            p_speed,
            ProtocolVersion::LATEST,
            [0.5 + step as f64 * 1.5, 64.0, 0.5],
            [0.5 + (step + 1) as f64 * 1.5, 64.0, 0.5],
            true,
            true,
            &world,
            &ctx.maps.blocks,
            1_000_000_000 + step as u64 * 50_000_000,
        );
        assert_eq!(g_log.movement_ctx(&mv), Verdict::Accept);
    }
    let l_alerts = g_log.drain_alerts();
    assert!(l_alerts.iter().any(|a| a.check == "Simulation" && !a.setback));

    // 2. Phase into solid stone wall at z = 3.
    let p_phase = next_uuid();
    let mut g = MeteusGuard::enforcing();
    let phase_mv = make_move(
        p_phase,
        ProtocolVersion::LATEST,
        [0.5, 64.0, 2.2],
        [0.5, 64.0, 3.5],
        true,
        true,
        &world,
        &ctx.maps.blocks,
        1_000_000_000,
    );
    assert_eq!(g.movement_ctx(&phase_mv), Verdict::Setback);
    assert!(g.drain_alerts().iter().any(|a| a.check == "Phase"));

    // 3. NoSlow while sprinting at full speed with using_item = true.
    let p_noslow = next_uuid();
    let mut g = MeteusGuard::enforcing();
    let mut cur = [0.5, 64.0, -5.0];
    let mut now = 1_000_000_000_u64;
    let mut got_noslow_setback = false;
    for _ in 0..10 {
        let to = [cur[0], cur[1], cur[2] + 0.25];
        now += 50_000_000;
        let mut mv = make_move(
            p_noslow,
            ProtocolVersion::LATEST,
            cur,
            to,
            true,
            true,
            &world,
            &ctx.maps.blocks,
            now,
        );
        mv.using_item = true;
        if g.movement_ctx(&mv) == Verdict::Setback {
            got_noslow_setback = true;
        }
        cur = to;
    }
    assert!(got_noslow_setback);
    assert!(g.drain_alerts().iter().any(|a| a.check == "NoSlow"));

    // 4. Knockback ignored completely.
    let p_kb = next_uuid();
    let mut g = MeteusGuard::enforcing();
    g.velocity(p_kb, [0.45, 0.3608, 0.0], Some(-10));
    g.transaction(p_kb, -10);
    let kb_mv = make_move(
        p_kb,
        ProtocolVersion::LATEST,
        [0.5, 64.0, 0.5],
        [0.5, 64.0, 0.5],
        true,
        true,
        &world,
        &ctx.maps.blocks,
        1_050_000_000,
    );
    assert_eq!(g.movement_ctx(&kb_mv), Verdict::Setback);
    assert!(g.drain_alerts().iter().any(|a| a.check == "Knockback"));

    // 5. Reach (4.5-block hit) and Wall LOS cancellation.
    let p_reach = next_uuid();
    let victim = next_uuid();
    let mut g = MeteusGuard::enforcing();
    let far_hit = AttackContext {
        attacker: p_reach,
        target: victim,
        attacker_eye: [0.5, 65.62, 0.5],
        target_box: physics::entity_box([0.5, 64.0, 5.5], 0.6, 1.8),
        creative: false,
        reach_attribute: 3.0,
        world: &world,
        blocks: &ctx.maps.blocks,
    };
    assert!(!g.attack(&far_hit));
    assert!(g.drain_alerts().iter().any(|a| a.check == "Reach" && a.cancelled));

    let wall_hit = AttackContext {
        attacker: p_reach,
        target: victim,
        attacker_eye: [0.5, 65.62, 2.2],
        target_box: physics::entity_box([0.5, 64.0, 4.3], 0.6, 1.8),
        creative: false,
        reach_attribute: 3.0,
        world: &world,
        blocks: &ctx.maps.blocks,
    };
    assert!(!g.attack(&wall_hit));
    assert!(g.drain_alerts().iter().any(|a| a.check == "Reach" && a.cancelled));

    // 6. TimerA rapid packet burst (20 moves within 10ms).
    let p_timer = next_uuid();
    let mut g = MeteusGuard::enforcing();
    let mut now = 2_000_000_000_u64;
    let mut timer_setbacks = 0;
    for _ in 0..25 {
        now += 500_000; // 0.5ms per tick
        let mv = make_move(
            p_timer,
            ProtocolVersion::LATEST,
            [0.5, 64.0, 0.5],
            [0.5, 64.0, 0.5],
            true,
            true,
            &world,
            &ctx.maps.blocks,
            now,
        );
        if g.movement_ctx(&mv) == Verdict::Setback {
            timer_setbacks += 1;
        }
    }
    assert!(timer_setbacks > 0);
    assert!(g.drain_alerts().iter().any(|a| a.check == "TimerA"));

    // 7. ClientBrand: allowed clients vs suspicious client.
    let mut g = MeteusGuard::enforcing();
    for ok_brand in [
        "vanilla",
        "fabric",
        "lunarclient:v2.15.0-a1b2",
        "Feather Fabric",
        "labymod",
    ] {
        g.client_brand(next_uuid(), ok_brand);
    }
    assert!(g.drain_alerts().is_empty());

    let cheater = next_uuid();
    g.client_brand(cheater, "wurst-client");
    let b_alerts = g.drain_alerts();
    assert!(
        b_alerts
            .iter()
            .any(|a| a.check == "ClientBrand" && a.verbose.contains("wurst-client"))
    );

    // Assert config defaults match GrimAC production settings.
    let cfg = GuardConfig::enforcing();
    assert_eq!(cfg.simulation_setback_threshold, 0.001);
    assert_eq!(cfg.reach_expand, 0.0005);
    assert_eq!(cfg.timer_drift_ns, 120_000_000);
}

fn encode_pkt<P: Packet>(p: &P) -> Vec<u8> {
    let mut buf = Vec::new();
    encode(p, ProtocolVersion::LATEST, &mut buf).unwrap();
    buf
}

/// A client's answer to a teleport, from where the server put the player.
fn accept(inst: &Instance, player: Uuid, id: i32) -> Vec<u8> {
    let at = inst.position(player).map(|pos| (pos, (0.0, 0.0)));
    encode_pkt(&AcceptTeleportation { id, at })
}

fn attach_live(inst: &mut Instance, name: &str) -> (Uuid, i32, UnboundedReceiver<OutMsg>) {
    let uuid = next_uuid();
    let entity_id = sim_ctx().globals.allocate_entity_ids(1);
    let (tx, rx) = SessionTx::channel(ProtocolVersion::LATEST);
    let core = CarryCore {
        profile: mc_proto::packets::login::GameProfile {
            id: uuid,
            name: name.into(),
            properties: Vec::new(),
        },
        version: ProtocolVersion::LATEST,
        client_info: meteus_net::ClientInformation::default(),
        tx,
        entity_id,
        perms: 0,
    };
    let mut carry = PlayerCarry::fresh(&core);
    carry.joined = true;
    inst.push_input(InMsg::Attach(Box::new(carry)));
    inst.drain();
    inst.tick();
    (uuid, entity_id, rx)
}

#[test]
fn live_instance_transaction_and_combat_seam() {
    let ctx = sim_ctx();
    let tpl = ctx.maps.template("lobby2").unwrap();
    let mut setup = Setup::dev();
    setup.guard = setup_guard(GuardMode::Enforce);
    let mut inst = Instance::new(ctx, "guard-seam", tpl, ([0.5, 65.0, 0.5], 0.0), &setup);

    // Place a solid stone floor around spawn.
    let stone = ctx.maps.blocks.state("minecraft:stone", &[]).unwrap();
    for x in -8..=8 {
        for z in -8..=8 {
            inst.place(BlockPos::new(x, 64, z), stone);
        }
    }

    let (attacker, _atk_eid, mut atk_rx) = attach_live(&mut inst, "Attacker");
    let (target, tgt_eid, mut _tgt_rx) = attach_live(&mut inst, "Target");

    // Confirm initial spawn teleports & PlayerLoaded so movements and hits are accepted.
    while atk_rx.try_recv().is_ok() {}
    while _tgt_rx.try_recv().is_ok() {}
    for p in [attacker, target] {
        let body = accept(&inst, p, 1);
        inst.push_input(InMsg::Packet { player: p, body });
        inst.push_input(InMsg::Packet {
            player: p,
            body: encode_pkt(&PlayerLoaded),
        });
    }
    inst.drain();
    inst.tick();
    while atk_rx.try_recv().is_ok() {}

    // 1. Server grants velocity -> PlayPing sent -> client replies PlayPong -> client moves cleanly.
    let granted = [0.0, 0.9, 0.6];
    inst.set_velocity(attacker, granted);
    let mut ping_id = None;
    while let Ok(OutMsg::Body(b)) = atk_rx.try_recv() {
        if let Ok((K::PlayClientboundPing, r)) =
            split(&b, ProtocolVersion::LATEST, State::Play, Direction::Clientbound)
            && let Ok(ping) = decode::<PlayPing>(r, ProtocolVersion::LATEST)
        {
            ping_id = Some(ping.0);
        }
    }
    let ping = ping_id.expect("set_velocity should emit PlayPing when MeteusGuard wants transactions");
    inst.push_input(InMsg::Packet {
        player: attacker,
        body: encode_pkt(&PlayPong(ping)),
    });
    let launched_pos = [0.5 + granted[0], 65.0 + granted[1], 0.5 + granted[2]];
    inst.push_input(InMsg::Packet {
        player: attacker,
        body: encode_pkt(&MovePlayerPos(MovePlayer {
            pos: Some(launched_pos),
            rot: None,
            on_ground: false,
            horizontal_collision: false,
        })),
    });
    inst.drain();
    inst.tick();
    assert_eq!(inst.position(attacker), Some(launched_pos));
    assert!(
        inst.drain_guard_alerts().is_empty(),
        "confirmed set_velocity move should produce 0 alerts"
    );

    // 2. Illegal 5-block speed jump triggers setback PlayerPosition & Simulation alert.
    while atk_rx.try_recv().is_ok() {}
    inst.push_input(InMsg::Packet {
        player: attacker,
        body: encode_pkt(&MovePlayerPos(MovePlayer {
            pos: Some([launched_pos[0] + 5.0, launched_pos[1], launched_pos[2]]),
            rot: None,
            on_ground: false,
            horizontal_collision: false,
        })),
    });
    inst.drain();
    inst.tick();
    assert_eq!(inst.position(attacker), Some(launched_pos));
    let mut setback_tp = None;
    while let Ok(OutMsg::Body(b)) = atk_rx.try_recv() {
        if let Ok((K::PlayClientboundPlayerPosition, r)) =
            split(&b, ProtocolVersion::LATEST, State::Play, Direction::Clientbound)
            && let Ok(pp) = decode::<PlayerPosition>(r, ProtocolVersion::LATEST)
        {
            setback_tp = Some(pp.teleport_id);
        }
    }
    let tp_id = setback_tp.expect("illegal move must emit setback PlayerPosition packet");
    assert!(
        inst.drain_guard_alerts()
            .iter()
            .any(|a| a.check == "Simulation" && a.setback)
    );

    // Confirm setback teleport so next checks run cleanly.
    let body = accept(&inst, attacker, tp_id);
    inst.push_input(InMsg::Packet {
        player: attacker,
        body,
    });
    inst.drain();

    // 3. Teleport target 5.2 blocks away and send melee InteractEntity -> Reach cancels hit!
    inst.teleport(target, [0.5, 65.0, 6.2], None);
    inst.drain();
    inst.push_input(InMsg::Packet {
        player: attacker,
        body: encode_pkt(&InteractEntity {
            entity_id: tgt_eid,
            action: InteractAction::Attack,
            sneaking: false,
        }),
    });
    inst.drain();
    inst.tick();
    assert_eq!(inst.health(target), Some(20.0));
    assert!(
        inst.drain_guard_alerts()
            .iter()
            .any(|a| a.check == "Reach" && a.cancelled)
    );
}

#[test]
fn guard_climbable_v768_double_tap_sprint_and_corner_peek() {
    let ctx = sim_ctx();
    let mut world = flat_stone_world(&ctx.maps.blocks);
    let ladder = ctx.maps.blocks.state("minecraft:ladder", &[]).unwrap();
    let stone = ctx.maps.blocks.state("minecraft:stone", &[]).unwrap();
    world.set_block(0, 64, 0, ladder, &ctx.maps.blocks);
    world.set_block(0, 65, 0, ladder, &ctx.maps.blocks);
    // Wall pillar at (0, 64..65, 1) blocking center ray while leaving x > 1.0 corner open.
    world.set_block(0, 64, 1, stone, &ctx.maps.blocks);
    world.set_block(0, 65, 1, stone, &ctx.maps.blocks);

    let mut guard = MeteusGuard::enforcing();
    let player = next_uuid();
    let target = next_uuid();

    // 1. Airborne ladder climb on V774+: holding jump returns movement.y = 0.2, which becomes
    // next tick's velocity ((0.2 - 0.08) * 0.98 = 0.1176). A tick that starts from rest only
    // gains that velocity; the following tick climbs by 0.1176 blocks.
    guard.player_input(player, 16);
    let from1 = [0.5, 64.5, 0.5];
    let mv_ladder = make_move(
        player,
        ProtocolVersion::LATEST,
        from1,
        from1,
        false,
        false,
        &world,
        &ctx.maps.blocks,
        1_000_000_000,
    );
    assert_eq!(guard.movement_ctx(&mv_ladder), Verdict::Accept);
    let climb_vel = (0.2 - 0.08) * 0.98_f32 as f64;
    let to2 = [0.5, from1[1] + climb_vel, 0.5];
    let mv_ladder2 = make_move(
        player,
        ProtocolVersion::LATEST,
        from1,
        to2,
        false,
        false,
        &world,
        &ctx.maps.blocks,
        1_050_000_000,
    );
    assert_eq!(guard.movement_ctx(&mv_ladder2), Verdict::Accept);

    // 2. V768+ double-tap-W sprint (`PlayerInput` sets forward=1 only, `ctx.sprinting = true`).
    let mut guard2 = MeteusGuard::enforcing();
    let p2 = next_uuid();
    guard2.player_input(p2, 1);
    let mut mv_sprint = make_move(
        p2,
        ProtocolVersion::LATEST,
        [4.5, 64.0, 4.5],
        [
            4.5,
            64.0,
            4.5 + 0.98 * 0.1 * 1.3 * (0.21600002_f32 as f64 / (0.6_f32 as f64).powi(3)),
        ],
        true,
        true,
        &world,
        &ctx.maps.blocks,
        1_050_000_000,
    );
    mv_sprint.sprinting = true;
    assert_eq!(guard2.movement_ctx(&mv_sprint), Verdict::Accept);

    // 3. Corner-peek melee hit is allowed when center ray is occluded.
    let atk = AttackContext {
        attacker: player,
        target,
        attacker_eye: [1.05, 65.62, 0.5],
        target_box: [0.5, 64.0, 2.2, 1.1, 65.8, 2.8],
        creative: false,
        reach_attribute: 3.0,
        world: &world,
        blocks: &ctx.maps.blocks,
    };
    assert!(guard.attack(&atk), "corner-peek melee hit should not be blocked");
}

fn block_is_ladder(world: &World, blocks: &BlockTable, pos: [f64; 3]) -> bool {
    blocks
        .block_of(world.block(
            pos[0].floor() as i32,
            pos[1].floor() as i32,
            pos[2].floor() as i32,
        ))
        .name
        == "minecraft:ladder"
}

/// Minimal vanilla client replay for a straight-ahead (yaw 0) walker on flat stone next to a
/// ladder column: `LocalPlayer.modifyInput` -> `LivingEntity.aiStep` -> `travelInAir`.
struct LadderClient {
    pos: [f64; 3],
    vel: [f64; 3],
    on_ground: bool,
    no_jump_delay: i32,
}

impl LadderClient {
    /// Runs one client tick with forward input and returns `(from, to, on_ground)`.
    fn tick(
        &mut self,
        world: &World,
        blocks: &BlockTable,
        forward_input: f64,
        jumping: bool,
    ) -> ([f64; 3], [f64; 3], bool) {
        let from = self.pos;
        let was_on_ground = self.on_ground;
        // `LocalPlayer.modifyInput`: 0.98 input friction; square movement keeps a straight
        // axis at 0.98 (no diagonal here).
        let f = forward_input * 0.98_f32 as f64;
        // `LivingEntity.aiStep` jump: cooldown decremented first, then ground jump.
        if self.no_jump_delay > 0 {
            self.no_jump_delay -= 1;
        }
        if jumping {
            if was_on_ground && self.no_jump_delay == 0 {
                self.vel[1] = self.vel[1].max(0.42_f32 as f64);
                self.no_jump_delay = 10;
            }
        } else {
            self.no_jump_delay = 0;
        }
        // `travelInAir` friction/speed lookups done before moving.
        let below = (from[1] - 0.500001).floor() as i32;
        let friction = if was_on_ground {
            blocks
                .block_of(world.block(from[0].floor() as i32, below, from[2].floor() as i32))
                .friction as f64
        } else {
            1.0
        };
        let speed = if was_on_ground {
            0.1 * (0.21600002_f32 as f64 / (friction * friction * friction))
        } else {
            0.02
        };
        self.vel[2] += f * speed;
        // `handleOnClimbable` evaluated at the pre-move position.
        if block_is_ladder(world, blocks, from) {
            self.vel[0] = self.vel[0].clamp(-0.15, 0.15);
            self.vel[2] = self.vel[2].clamp(-0.15, 0.15);
            self.vel[1] = self.vel[1].max(-0.15);
        }
        let delta = self.vel;
        let bb = physics::entity_box(from, 0.6, 1.8);
        let movement = physics::collide(world, blocks, bb, delta);
        let to = [
            from[0] + movement[0],
            from[1] + movement[1],
            from[2] + movement[2],
        ];
        let eq = 1.0e-5_f32 as f64;
        let x_coll = (delta[0] - movement[0]).abs() >= eq;
        let z_coll = (delta[2] - movement[2]).abs() >= eq;
        let horizontal_collision = x_coll || z_coll;
        if x_coll {
            self.vel[0] = 0.0;
        }
        if z_coll {
            self.vel[2] = 0.0;
        }
        let vertical_collision = delta[1] != movement[1];
        if vertical_collision {
            // Flat stone only here: no slime/bed bounce.
            self.vel[1] = 0.0;
        }
        // `handleRelativeFrictionAndCalculateMovement`: the `(horizontalCollision || jumping)
        // && onClimbable()` override queries the block state at the post-move position.
        let mut movement_y = self.vel[1];
        if (horizontal_collision || jumping) && block_is_ladder(world, blocks, to) {
            movement_y = 0.2;
        }
        let friction_factor = friction * 0.91_f32 as f64;
        self.vel = [
            self.vel[0] * friction_factor,
            (movement_y - 0.08) * 0.98_f32 as f64,
            self.vel[2] * friction_factor,
        ];
        self.pos = to;
        self.on_ground = vertical_collision && delta[1] < 0.0;
        (from, to, self.on_ground)
    }
}

#[test]
fn forward_and_jump_into_ladder_are_predicted() {
    let ctx = sim_ctx();
    let blocks = ctx.maps.blocks.as_ref();
    let mut world = flat_stone_world(&ctx.maps.blocks);
    let stone = blocks.state("minecraft:stone", &[]).unwrap();
    let ladder = blocks.state("minecraft:ladder", &[]).unwrap();
    world.set_block(0, 64, 0, ladder, blocks);
    world.set_block(0, 65, 0, ladder, blocks);
    world.set_block(0, 64, 1, stone, blocks);
    world.set_block(0, 65, 1, stone, blocks);

    for (label, flags, jumping, z0) in [
        ("walk into ladder", 1_u8, false, -1.5_f64),
        ("jump into ladder", 1 | 16, true, -1.5_f64),
        ("jump on ladder", 1 | 16, true, 0.5_f64),
        ("walk on ladder", 1, false, 0.5_f64),
    ] {
        let mut guard = MeteusGuard::enforcing();
        let player = next_uuid();
        guard.player_input(player, flags);
        let mut client = LadderClient {
            pos: [0.5, 64.0, z0],
            vel: [0.0, -0.0784, 0.0],
            on_ground: true,
            no_jump_delay: 0,
        };
        let mut now_ns = 1_000_000_000_u64;
        let mut peak_y = client.pos[1];
        for tick in 0..40 {
            let was_on_ground = client.on_ground;
            let (from, to, on_ground) = client.tick(&world, blocks, 1.0, jumping);
            peak_y = peak_y.max(to[1]);
            now_ns += 50_000_000;
            let mv = make_move(
                player,
                ProtocolVersion::LATEST,
                from,
                to,
                on_ground,
                was_on_ground,
                &world,
                blocks,
                now_ns,
            );
            assert_eq!(
                guard.movement_ctx(&mv),
                Verdict::Accept,
                "{label}: tick {tick} from={from:?} to={to:?} on_ground={on_ground} vel={:?}",
                client.vel
            );
            assert!(
                guard.drain_alerts().is_empty(),
                "{label}: tick {tick} raised alerts"
            );
        }
        assert!(
            peak_y > 65.0,
            "{label}: player never climbed the ladder (peak_y {peak_y})"
        );
    }
}

/// After a sprint hit the server stops counting the attacker as sprinting, while its client
/// slows down for a moment and may sprint on without sending anything new.
#[test]
fn sprinting_on_after_a_sprint_hit_is_not_set_back() {
    use mc_proto::packets::play::{PlayerAction, PlayerCommand};
    let ctx = sim_ctx();
    let tpl = ctx.maps.template("lobby2").unwrap();
    let mut setup = Setup::dev();
    setup.guard = setup_guard(GuardMode::Enforce);
    let mut inst = Instance::new(ctx, "guard-sprint-hit", tpl, ([0.5, 65.0, 0.5], 0.0), &setup);
    let stone = ctx.maps.blocks.state("minecraft:stone", &[]).unwrap();
    for x in -8..=8 {
        for z in -8..=24 {
            inst.place(BlockPos::new(x, 63, z), stone);
            for y in 64..70 {
                inst.place(BlockPos::new(x, y, z), mc_data::blocks::BlockState::AIR);
            }
        }
    }
    let (attacker, attacker_eid, mut rx) = attach_live(&mut inst, "Sprinter");
    let (target, target_eid, mut target_rx) = attach_live(&mut inst, "Victim");
    inst.teleport(attacker, [0.5, 64.0, 0.5], None);
    inst.teleport(target, [0.5, 64.0, 4.0], None);
    let send = |inst: &mut Instance, player, body| inst.push_input(InMsg::Packet { player, body });
    for p in [attacker, target] {
        let body = accept(&inst, p, 2);
        send(&mut inst, p, body);
        send(&mut inst, p, encode_pkt(&PlayerLoaded));
    }
    inst.drain();
    for _ in 0..12 {
        inst.tick();
    }
    send(
        &mut inst,
        attacker,
        encode_pkt(&PlayerCommand {
            entity_id: attacker_eid,
            action: PlayerAction::StartSprinting,
            data: 0,
        }),
    );
    let mut pos = [0.5, 64.0, 0.5];
    let mut vel = [0.0, -0.0784, 0.0];
    let mut ground = true;
    for tick in 0..70 {
        if tick == 4 {
            send(
                &mut inst,
                attacker,
                encode_pkt(&InteractEntity {
                    entity_id: target_eid,
                    action: InteractAction::Attack,
                    sneaking: false,
                }),
            );
            vel[0] *= 0.6;
            vel[2] *= 0.6;
        }
        ground = step_vanilla_walk(&mut vel, &mut pos, true, false, ground, false);
        send(
            &mut inst,
            attacker,
            encode_pkt(&MovePlayerPos(MovePlayer {
                pos: Some(pos),
                rot: None,
                on_ground: ground,
                horizontal_collision: false,
            })),
        );
        std::thread::sleep(std::time::Duration::from_millis(50));
        inst.drain();
        inst.tick();
        while rx.try_recv().is_ok() {}
        while target_rx.try_recv().is_ok() {}
    }
    let alerts = inst.drain_guard_alerts();
    assert!(alerts.is_empty(), "{alerts:?}");
    assert_eq!(inst.position(attacker), Some(pos));
    assert!(inst.health(target).unwrap() < 20.0, "the hit landed");
}

/// Sitting on a cushion, looking around, getting up and walking on raises nothing; the seat is
/// no way to move about unseen either.
#[test]
fn a_cushion_neither_raises_alerts_nor_hides_movement() {
    use mc_proto::packets::play::PlayerInput;
    let ctx = sim_ctx();
    let tpl = ctx.maps.template("lobby2").unwrap();
    let mut setup = Setup::dev();
    setup.guard = setup_guard(GuardMode::Enforce);
    let mut inst = Instance::new(ctx, "guard-seat", tpl, ([0.5, 65.0, 0.5], 0.0), &setup);
    let stone = ctx.maps.blocks.state("minecraft:stone", &[]).unwrap();
    for x in -8..=8 {
        for z in -8..=8 {
            inst.place(BlockPos::new(x, 64, z), stone);
            for y in 65..=68 {
                inst.place(BlockPos::new(x, y, z), mc_data::blocks::BlockState::AIR);
            }
        }
    }
    let (u, _, mut rx) = attach_live(&mut inst, "Sitter");
    let send = |inst: &mut Instance, body: Vec<u8>| {
        inst.push_input(InMsg::Packet { player: u, body });
        inst.drain();
    };
    /// Answers the newest teleport like a client; whether there was one.
    fn settle(inst: &mut Instance, u: Uuid, rx: &mut UnboundedReceiver<OutMsg>) -> bool {
        let mut last = None;
        while let Ok(msg) = rx.try_recv() {
            let OutMsg::Body(b) = msg else { continue };
            match split(&b, ProtocolVersion::LATEST, State::Play, Direction::Clientbound) {
                Ok((K::PlayClientboundPlayerPosition, r)) => {
                    last = decode::<PlayerPosition>(r, ProtocolVersion::LATEST)
                        .ok()
                        .map(|p| p.teleport_id);
                }
                Ok((K::PlayClientboundPing, r)) => {
                    let id = decode::<PlayPing>(r, ProtocolVersion::LATEST).unwrap().0;
                    let body = encode_pkt(&PlayPong(id));
                    inst.push_input(InMsg::Packet { player: u, body });
                }
                _ => {}
            }
        }
        if let Some(id) = last {
            let body = accept(inst, u, id);
            inst.push_input(InMsg::Packet { player: u, body });
        }
        inst.drain();
        last.is_some()
    }
    settle(&mut inst, u, &mut rx);
    send(&mut inst, encode_pkt(&PlayerLoaded));
    let step = |pos: [f64; 3]| {
        encode_pkt(&MovePlayerPos(MovePlayer {
            pos: Some(pos),
            rot: None,
            on_ground: true,
            horizontal_collision: false,
        }))
    };

    let seat = inst.place_cushion([1.5, 65.0, 1.5], "red", true).unwrap();
    assert!(inst.sit_down(u, seat));
    for n in 0..60 {
        // A cheat that reports positions from the seat goes nowhere.
        send(&mut inst, step([0.5 + f64::from(n), 65.0, 0.5]));
        inst.tick();
        settle(&mut inst, u, &mut rx);
        assert_eq!(inst.seat_of(u), Some(seat));
    }
    let shift = PlayerInput {
        flags: PlayerInput::SHIFT,
    };
    send(&mut inst, encode_pkt(&shift));
    send(&mut inst, encode_pkt(&PlayerInput { flags: 0 }));
    assert_eq!(inst.seat_of(u), None);
    inst.tick();
    assert!(settle(&mut inst, u, &mut rx), "the server says where they stand");
    let up = inst.position(u).unwrap();
    assert!((up[0] - 1.5).hypot(up[2] - 1.5) < 2.0, "{up:?}");

    // They stand, then take a few vanilla steps, in real time: pings are answered here.
    for _ in 0..5 {
        send(&mut inst, step(up));
        inst.tick();
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    // The forward key.
    send(&mut inst, encode_pkt(&PlayerInput { flags: 1 }));
    let (mut z, mut speed) = (up[2], 0.0);
    for _ in 0..8 {
        speed = speed * 0.6 * 0.91 + 0.1 * 0.98;
        z += speed;
        send(&mut inst, step([up[0], up[1], z]));
        inst.tick();
        std::thread::sleep(std::time::Duration::from_millis(50));
        let alerts = inst.drain_guard_alerts();
        let why: Vec<_> = alerts.iter().map(|a| (&a.check, &a.verbose)).collect();
        assert!(
            !settle(&mut inst, u, &mut rx) && why.is_empty(),
            "set back at {z}: {why:?}"
        );
    }
    assert_eq!(inst.position(u), Some([up[0], up[1], z]));
}
