//! Deterministic actor tests: real packet handlers/ticks, protocol writer queues, no TCP.
use super::*;
use crate::item::{Comp, CompKind};
use crate::{CarryCore, SimContext};
use mc_proto::packets::{Packet, encode_to_vec};
use meteus_net::{OutMsg, SessionTx};
use tokio::sync::mpsc::UnboundedReceiver;

#[derive(Default)]
struct Rules {
    cancel_glide: bool,
    cancel_item: bool,
    cancel_launch: bool,
    cancel_boost: bool,
    cancel_riptide: bool,
    cancel_spin: bool,
    cancel_explosion_prime: bool,
    smash_override: Option<bool>,
    free: bool,
    calls: Vec<&'static str>,
    explosions: Vec<(crate::hooks::ExplosionCause, f32)>,
}

fn install(registry: &mut Registry) {
    registry.hooks.toggle_glide.on(|instance, event| {
        let rules = instance.resource_mut::<Rules>().unwrap();
        rules.calls.push("glide");
        event.cancelled = rules.cancel_glide;
    });
    registry.hooks.player_launch_projectile.on(|instance, event| {
        let rules = instance.resource_mut::<Rules>().unwrap();
        rules.calls.push("item");
        event.cancelled = rules.cancel_item;
        event.consume = !rules.free;
    });
    registry.hooks.projectile_launch.on(|instance, event| {
        let rules = instance.resource_mut::<Rules>().unwrap();
        rules.calls.push("launch");
        event.cancelled = rules.cancel_launch;
    });
    registry.hooks.elytra_boost.on(|instance, event| {
        let rules = instance.resource_mut::<Rules>().unwrap();
        rules.calls.push("boost");
        event.cancelled = rules.cancel_boost;
        event.consume = !rules.free;
    });
    registry.hooks.riptide.on(|instance, event| {
        let rules = instance.resource_mut::<Rules>().unwrap();
        rules.calls.push("riptide");
        event.cancelled = rules.cancel_riptide;
    });
    registry.hooks.spin_attack.on(|instance, event| {
        let rules = instance.resource_mut::<Rules>().unwrap();
        rules.calls.push("spin");
        event.cancelled = rules.cancel_spin;
    });
    registry.hooks.explosion_prime.on(|instance, event| {
        let rules = instance.resource_mut::<Rules>().unwrap();
        rules.explosions.push((event.cause, event.radius));
        event.cancelled = rules.cancel_explosion_prime;
    });
    registry.hooks.attempt_smash.on(|instance, event| {
        let rules = instance.resource_mut::<Rules>().unwrap();
        rules.calls.push("smash");
        if let Some(ov) = rules.smash_override {
            event.result = Some(ov);
        }
    });
}

pub(super) fn context() -> &'static SimContext {
    static CONTEXT: std::sync::OnceLock<SimContext> = std::sync::OnceLock::new();
    CONTEXT.get_or_init(|| {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let data = root.join("data");
        let sched = meteus_runtime::Scheduler::start(1, |_| {});
        // These instances are driven by this test thread; no background actor is spawned.
        sched.shutdown();
        SimContext {
            sched,
            globals: Arc::new(Globals::load(&data).unwrap()),
            maps: Arc::new(MapStore::load(&data, &root.join("content")).unwrap()),
            hub: crossbeam_channel::unbounded().0,
        }
    })
}

struct Driver {
    instance: Instance,
    player: Uuid,
    version: ProtocolVersion,
    output: UnboundedReceiver<OutMsg>,
}

impl Driver {
    fn new(version: ProtocolVersion) -> Self {
        let ctx = context();
        let mut setup = Setup::dev();
        setup.profile.default_game_mode = 0;
        setup.install = install;
        setup.init = |instance| instance.insert_resource(Rules::default());
        let template = Arc::new(Template {
            name: "unit-void".into(),
            dim: mc_world::chunk::Dimension::OVERWORLD,
            chunks: Arc::new(
                (-1..=1)
                    .flat_map(|x| {
                        (-1..=1).map(move |z| {
                            let pos = ChunkPos::new(x, z);
                            (
                                pos,
                                Arc::new(ctx.maps.void_chunk(pos, mc_world::chunk::Dimension::OVERWORLD)),
                            )
                        })
                    })
                    .collect(),
            ),
            void_biome: 0,
            unknown_blocks: 0,
        });
        let mut instance = Instance::new(ctx, "unit", template, ([0.5, 70.0, 0.5], 0.0), &setup);
        let (tx, output) = SessionTx::channel(version);
        let player = Uuid::from_u128(version.number() as u128 + 1);
        let core = CarryCore {
            profile: GameProfile {
                id: player,
                name: "UnitPlayer".into(),
                properties: vec![],
            },
            version,
            client_info: Default::default(),
            tx,
            entity_id: ctx.globals.allocate_entity_ids(1),
            perms: 0,
        };
        instance.attach(Box::new(PlayerCarry::fresh(&core)));
        let p = &mut instance.players[0];
        p.pending_teleport = None;
        p.load_timer = 0;
        p.view.pending.clear();
        p.view.sent.insert(ChunkPos::new(0, 0));
        let mut driver = Self {
            instance,
            player,
            version,
            output,
        };
        driver.take();
        driver
    }

    fn send(&mut self, packet: &impl Packet) {
        let body = encode_to_vec(packet, self.version).unwrap();
        self.instance.handle_packet(self.player, &body);
    }

    fn take(&mut self) -> Vec<(K, Vec<u8>)> {
        let mut packets = Vec::new();
        while let Ok(message) = self.output.try_recv() {
            match message {
                OutMsg::Body(body) => {
                    let (kind, _) = split(&body, self.version, State::Play, Direction::Clientbound).unwrap();
                    packets.push((kind, body.as_ref().clone()));
                }
                OutMsg::Flush => {}
                OutMsg::Close(_) => panic!("unit player disconnected"),
            }
        }
        packets
    }

    fn rules(&mut self) -> &mut Rules {
        self.instance.resource_mut::<Rules>().unwrap()
    }
    fn rocket(&self, count: i32) -> ItemStack {
        ItemStack::new(self.instance.globals.items.get("firework_rocket").unwrap(), count)
    }
    fn start(&mut self) {
        self.send(&PlayerCommand {
            entity_id: self.instance.players[0].carry.entity_id,
            action: PlayerAction::StartFallFlying,
            data: 0,
        });
    }
    fn boost(&mut self, sequence: i32) {
        self.send(&UseItem {
            hand: 1,
            sequence,
            yaw: 0.0,
            pitch: 0.0,
        });
    }

    fn attach_player(&mut self, name: &str, pos: [f64; 3]) -> (Uuid, UnboundedReceiver<OutMsg>) {
        let uuid = Uuid::from_u128(name.bytes().map(u128::from).sum::<u128>() + 10_000);
        let (tx, output) = SessionTx::channel(self.version);
        let core = CarryCore {
            profile: GameProfile {
                id: uuid,
                name: name.into(),
                properties: vec![],
            },
            version: self.version,
            client_info: Default::default(),
            tx,
            entity_id: context().globals.allocate_entity_ids(1),
            perms: 0,
        };
        self.instance.attach(Box::new(PlayerCarry::fresh(&core)));
        let player = self.instance.players.last_mut().unwrap();
        player.pos = pos;
        player.load_timer = 0;
        player.pending_teleport = None;
        player.view.pending.clear();
        player.view.sent.insert(ChunkPos::new(0, 0));
        (uuid, output)
    }
}

#[test]
fn gliding_boost_and_worn_wings_run_through_actor_in_all_protocols() {
    for version in ProtocolVersion::ALL {
        let mut d = Driver::new(version);
        let wing = ItemStack::new(d.instance.globals.items.get("elytra").unwrap(), 1);
        d.instance.players[0].inventory.items[38] = wing.clone();
        d.start();
        assert!(
            !d.instance.is_gliding(d.player),
            "grounded start must be rejected"
        );
        d.send(&MovePlayerStatusOnly(MovePlayer {
            pos: None,
            rot: None,
            on_ground: false,
            horizontal_collision: false,
        }));
        d.instance.players[0].inventory.items[38] = wing.clone().with(Comp::Damage(431));
        d.start();
        assert!(!d.instance.is_gliding(d.player));
        d.instance.players[0].inventory.items[38] = wing;
        d.rules().cancel_glide = true;
        d.start();
        assert!(!d.instance.is_gliding(d.player));
        d.rules().cancel_glide = false;
        d.start();
        assert!(
            d.instance.is_gliding(d.player),
            "airborne start failed for {version:?}"
        );
        assert_eq!(d.instance.players[0].pose, 1);
        assert_eq!(d.instance.players[0].height(), 0.6);
        assert_eq!(d.instance.players[0].eye_height(), 0.4);
        d.instance.players[0].inventory.items[OFFHAND] = d.rocket(2);
        d.take();
        d.rules().calls.clear();
        d.rules().cancel_boost = true;
        d.boost(1);
        assert_eq!(d.rules().calls, ["boost"]);
        assert_eq!(d.instance.players[0].inventory.items[OFFHAND].count, 2);
        assert!(
            !d.take()
                .iter()
                .any(|(kind, _)| *kind == K::PlayClientboundAddEntity)
        );
        d.rules().cancel_boost = false;
        d.rules().free = true;
        d.rules().calls.clear();
        d.boost(2);
        assert_eq!(d.rules().calls, ["boost", "launch"]);
        assert_eq!(d.instance.players[0].inventory.items[OFFHAND].count, 2);
        let projectile = d.instance.projectiles.last().unwrap();
        assert!(
            matches!(projectile.kind, projectiles::Kind::Firework { attached: Some(player), .. } if player == d.player)
        );
        let mut item = Vec::new();
        put_slot(
            &mut item,
            d.instance.globals.ids[&version]
                .items
                .encode(&d.rocket(2))
                .as_ref(),
            version,
        );
        let metadata = SetEntityData {
            entity_id: projectile.id,
            entries: vec![
                DataEntry {
                    index: 8,
                    serializer: 7,
                    value: DataValue::Raw(item),
                },
                DataEntry {
                    index: 9,
                    serializer: if version == ProtocolVersion::V765 || version >= ProtocolVersion::V773 {
                        19
                    } else {
                        20
                    },
                    value: DataValue::OptUnsignedInt(Some(d.instance.players[0].carry.entity_id)),
                },
                DataEntry {
                    index: 10,
                    serializer: 8,
                    value: DataValue::Bool(false),
                },
            ],
        };
        let bytes = encode_to_vec(&metadata, version).unwrap();
        let packets = d.take();
        let spawn = packets
            .iter()
            .position(|(kind, _)| *kind == K::PlayClientboundAddEntity)
            .unwrap();
        let data = packets
            .iter()
            .position(|(kind, body)| *kind == K::PlayClientboundSetEntityData && body == &bytes)
            .unwrap();
        assert!(spawn < data);
        assert!(
            packets
                .iter()
                .any(|(kind, _)| *kind == K::PlayClientboundContainerSetContent)
        );
        d.instance.tick();
        assert!(d.instance.velocity(d.player).unwrap()[2] > 0.8);
        d.rules().free = false;
        d.boost(3);
        assert_eq!(d.instance.players[0].inventory.items[OFFHAND].count, 1);
        d.instance.players[0].inventory.items[38].set(Comp::Damage(430));
        for _ in 0..22 {
            d.instance.tick();
        }
        assert!(!d.instance.is_gliding(d.player));
        assert!(matches!(
            d.instance.players[0].inventory.items[38].get(CompKind::Damage),
            Some(Comp::Damage(431))
        ));
    }
}

#[test]
fn block_rocket_events_and_consumption_run_through_actor_in_all_protocols() {
    for version in ProtocolVersion::ALL {
        let mut d = Driver::new(version);
        d.instance.players[0].inventory.items[OFFHAND] = d.rocket(3);
        let stone = d.instance.maps.blocks.state("minecraft:stone", &[]).unwrap();
        d.instance.place(BlockPos::new(1, 70, 1), stone);
        let click = UseItemOn {
            hand: 1,
            pos: BlockPos::new(1, 70, 1),
            face: 5,
            cursor: [1.0, 0.5, 0.5],
            inside: false,
            world_border_hit: false,
            sequence: 1,
        };
        d.rules().cancel_item = true;
        d.send(&click);
        assert_eq!(d.rules().calls, ["item"]);
        assert!(
            !d.take()
                .iter()
                .any(|(kind, _)| *kind == K::PlayClientboundAddEntity)
        );
        d.rules().cancel_item = false;
        d.rules().cancel_launch = true;
        d.rules().calls.clear();
        d.send(&UseItemOn { sequence: 2, ..click });
        assert_eq!(d.rules().calls, ["item", "launch"]);
        assert!(
            !d.take()
                .iter()
                .any(|(kind, _)| *kind == K::PlayClientboundAddEntity)
        );
        assert_eq!(d.instance.players[0].inventory.items[OFFHAND].count, 3);
        d.rules().cancel_launch = false;
        d.rules().free = true;
        d.send(&UseItemOn { sequence: 3, ..click });
        let rocket = d.instance.projectiles.last().unwrap();
        assert_eq!(rocket.pos, [2.15, 70.5, 1.5]);
        assert_eq!(rocket.vel[1], 0.05);
        assert_eq!(d.instance.players[0].inventory.items[OFFHAND].count, 3);
        assert!(
            d.take()
                .iter()
                .any(|(kind, _)| *kind == K::PlayClientboundContainerSetContent)
        );
        d.rules().free = false;
        d.send(&UseItemOn { sequence: 4, ..click });
        assert_eq!(d.instance.players[0].inventory.items[OFFHAND].count, 2);
    }
}

#[test]
fn flight_eligibility_and_server_velocity_follow_live_state() {
    for version in ProtocolVersion::ALL {
        let mut d = Driver::new(version);
        let wing = ItemStack::new(d.instance.globals.items.get("elytra").unwrap(), 1);
        d.instance.players[0].inventory.items[38] = wing;
        d.send(&MovePlayerStatusOnly(MovePlayer {
            pos: None,
            rot: None,
            on_ground: false,
            horizontal_collision: false,
        }));
        // A survival client cannot grant itself creative flight.
        d.send(&PlayerAbilitiesIn { flying: true });
        assert!(!d.instance.players[0].flying);
        let pos = BlockPos::new(0, 70, 0);
        let water = d
            .instance
            .maps
            .blocks
            .state("minecraft:water", &[("level".into(), "0".into())])
            .unwrap();
        d.instance.place(pos, water);
        d.start();
        assert!(!d.instance.is_gliding(d.player), "water start, {version:?}");
        d.instance.place(pos, BlockState::AIR);
        d.instance.add_effect(d.player, "minecraft:levitation", 0, 100);
        d.start();
        assert!(!d.instance.is_gliding(d.player), "levitation start, {version:?}");
        d.instance.remove_effect(d.player, "minecraft:levitation");
        d.instance.set_game_mode_of(d.player, 1);
        d.send(&PlayerAbilitiesIn { flying: true });
        assert!(d.instance.players[0].flying);
        d.start();
        assert!(
            !d.instance.is_gliding(d.player),
            "creative flying start, {version:?}"
        );
        d.send(&PlayerAbilitiesIn { flying: false });
        d.start();
        assert!(
            d.instance.is_gliding(d.player),
            "creative airborne glide, {version:?}"
        );
        d.instance.set_velocity(d.player, [0.3, 0.4, 0.5]);
        assert_eq!(d.instance.velocity(d.player), Some([0.3, 0.4, 0.5]));
        d.send(&MovePlayerStatusOnly(MovePlayer {
            pos: None,
            rot: None,
            on_ground: true,
            horizontal_collision: false,
        }));
        d.instance.tick();
        assert!(
            !d.instance.is_gliding(d.player),
            "ground contact must end flight, {version:?}"
        );
    }
}

#[test]
fn attached_star_rocket_damages_owner_and_respects_hidden_pairs() {
    for version in [ProtocolVersion::V765, ProtocolVersion::LATEST] {
        let mut d = Driver::new(version);
        let target = Uuid::from_u128(9999);
        let (tx, _target_output) = SessionTx::channel(version);
        let core = CarryCore {
            profile: GameProfile {
                id: target,
                name: "HiddenTarget".into(),
                properties: vec![],
            },
            version,
            client_info: Default::default(),
            tx,
            entity_id: context().globals.allocate_entity_ids(1),
            perms: 0,
        };
        d.instance.attach(Box::new(PlayerCarry::fresh(&core)));
        let other = &mut d.instance.players[1];
        other.pos = [2.5, 70.0, 0.5];
        other.load_timer = 0;
        other.pending_teleport = None;
        other.view.pending.clear();
        d.instance.set_visible(d.player, target, false);
        d.instance.players[0].inventory.items[38] =
            ItemStack::new(d.instance.globals.items.get("elytra").unwrap(), 1);
        d.instance.players[0].inventory.items[OFFHAND] = d.rocket(1).with(Comp::Fireworks(
            crate::item::Fireworks::new(1, vec![crate::item::FireworkExplosion::default()]).unwrap(),
        ));
        d.send(&MovePlayerStatusOnly(MovePlayer {
            pos: None,
            rot: None,
            on_ground: false,
            horizontal_collision: false,
        }));
        d.start();
        d.boost(1);
        let projectile = d.instance.projectiles.last_mut().unwrap();
        let id = projectile.id;
        if let projectiles::Kind::Firework { lifetime, .. } = &mut projectile.kind {
            *lifetime = 0;
        }
        d.instance.tick();
        assert_eq!(
            d.instance.health(d.player),
            Some(13.0),
            "one star deals full 7 damage to the attached player"
        );
        assert_eq!(
            d.instance.health(target),
            Some(20.0),
            "hidden player is excluded from radial damage"
        );
        let packets = d.take();
        let event = encode_to_vec(
            &mc_proto::packets::combat::EntityEvent {
                entity_id: id,
                event: 17,
            },
            version,
        )
        .unwrap();
        let spawn = packets
            .iter()
            .position(|(kind, _)| *kind == K::PlayClientboundAddEntity)
            .unwrap();
        let explosion = packets
            .iter()
            .position(|(kind, body)| *kind == K::PlayClientboundEntityEvent && *body == event)
            .unwrap();
        assert!(
            spawn < explosion,
            "a first-tick explosion is preceded by its spawn"
        );
    }
}

#[test]
fn water_arrow_moves_its_snapshot_segment_but_damage_uses_damped_velocity() {
    for version in ProtocolVersion::ALL {
        let mut d = Driver::new(version);
        let water = d
            .instance
            .maps
            .blocks
            .state("minecraft:water", &[("level".into(), "0".into())])
            .unwrap();
        for x in 0..=4 {
            d.instance.place(BlockPos::new(x, 70, 0), water);
        }
        let arrow = projectiles::Kind::Arrow {
            base_damage: 2.0,
            crit: false,
            weapon: ItemStack::new(d.instance.globals.items.get("bow").unwrap(), 1),
            ammo: ItemStack::new(d.instance.globals.items.get("arrow").unwrap(), 1),
            spectral: false,
            pickup: true,
            in_ground: false,
            ground_ticks: 0,
        };
        let k = d
            .instance
            .spawn_projectile(0, arrow.clone(), [0.5, 70.5, 0.5], [3.0, 0.0, 0.0]);
        d.instance.tick_projectiles();
        let projectile = &d.instance.projectiles[k];
        assert_eq!(
            projectile.pos,
            [3.5, 70.5, 0.5],
            "the segment was captured before water inertia"
        );
        let first = [3.0 * 0.99f32 as f64, -0.05, 0.0];
        assert_eq!(
            projectile.vel, first,
            "a newly spawned arrow has not sampled contact until this tick ends"
        );
        d.instance.tick_projectiles();
        let second = [first[0] * 0.6f32 as f64, first[1] * 0.6f32 as f64 - 0.05, 0.0];
        assert_eq!(d.instance.projectiles[k].vel, second);
        assert_eq!(
            d.instance.projectiles[k].pos,
            [3.5 + first[0], 70.5 + first[1], 0.5]
        );
        d.instance.tick_projectiles();
        assert_eq!(
            d.instance.projectiles[k].vel[0],
            second[0] * 0.99f32 as f64,
            "after leaving water, air inertia resumes on the following tick"
        );
        let target = Uuid::from_u128(9999);
        let (tx, _target_output) = SessionTx::channel(version);
        d.instance.attach(Box::new(PlayerCarry::fresh(&CarryCore {
            profile: GameProfile {
                id: target,
                name: "WaterArrowTarget".into(),
                properties: vec![],
            },
            version,
            client_info: Default::default(),
            tx,
            entity_id: context().globals.allocate_entity_ids(1),
            perms: 0,
        })));
        d.instance.players[1].pos = [5.0, 70.0, 0.5];
        d.instance.players[1].load_timer = 0;
        d.instance.players[1].pending_teleport = None;
        d.instance
            .spawn_projectile(0, arrow, [0.5, 70.5, 0.5], [3.0, 0.0, 0.0]);
        d.instance.tick_projectiles();
        assert_eq!(d.instance.health(target), Some(20.0));
        d.instance.tick_projectiles();
        assert_eq!(
            d.instance.health(target),
            Some(16.0),
            "an established water contact damps velocity before the next hit: damage 4, {version:?}"
        );
    }
}

#[test]
fn creeper_ignition_consumes_the_igniter_and_sends_vanilla_metadata() {
    use mc_proto::packets::combat::{InteractAction, InteractEntity};

    for version in ProtocolVersion::ALL {
        let mut d = Driver::new(version);
        let flint = ItemStack::new(d.instance.globals.items.get("flint_and_steel").unwrap(), 1);
        d.instance.players[0].inventory.items[0] = flint;
        let id = d.instance.spawn_creeper([0.5, 70.0, 1.5]);
        d.take();
        d.send(&InteractEntity {
            entity_id: id,
            action: InteractAction::Interact { hand: 0 },
            sneaking: false,
        });
        assert!(d.instance.mobs[0].is_ignited(), "ignition failed for {version:?}");
        assert!(matches!(
            d.instance.players[0].inventory.items[0].get(CompKind::Damage),
            Some(Comp::Damage(1))
        ));
        d.instance.tick();
        assert_eq!(d.instance.mobs[0].swell_dir(), 1);
        let expected = SetEntityData {
            entity_id: id,
            entries: vec![
                DataEntry {
                    index: 16,
                    serializer: 1,
                    value: DataValue::Int(1),
                },
                DataEntry {
                    index: 17,
                    serializer: 8,
                    value: DataValue::Bool(false),
                },
                DataEntry {
                    index: 18,
                    serializer: 8,
                    value: DataValue::Bool(true),
                },
            ],
        };
        let expected = encode_to_vec(&expected, version).unwrap();
        assert!(
            d.take()
                .iter()
                .any(|(kind, body)| *kind == K::PlayClientboundSetEntityData && *body == expected),
            "creeper metadata missing for {version:?}"
        );
    }
}

#[test]
fn creeper_swells_in_ai_order_then_explodes_with_its_causing_entity() {
    for version in [ProtocolVersion::V765, ProtocolVersion::LATEST] {
        let mut d = Driver::new(version);
        d.instance.profile = Arc::new(crate::profile::SimProfile::uhc());
        let floor = d.instance.maps.blocks.state("minecraft:stone", &[]).unwrap();
        for x in -2..=2 {
            for z in -2..=3 {
                d.instance.place(BlockPos::new(x, 69, z), floor);
            }
        }
        let id = d.instance.spawn_creeper([0.5, 70.0, 2.0]);
        d.instance.mobs[0].target = Some(d.player);
        d.take();
        d.instance.tick();
        assert_eq!(d.instance.mobs[0].swell(), 0, "AI sets the next tick's direction");
        assert_eq!(d.instance.mobs[0].swell_dir(), 1);
        for _ in 0..29 {
            d.instance.tick();
        }
        assert_eq!(d.instance.mobs[0].swell(), 29);
        assert!(d.instance.health(d.player) == Some(20.0));
        d.instance.tick();
        assert!(d.instance.mobs.is_empty(), "exploded creeper was not discarded");
        assert!(
            d.instance.health(d.player).is_some_and(|health| health < 20.0),
            "creeper explosion did not hurt the target for {version:?}"
        );
        assert!(
            d.take()
                .iter()
                .any(|(kind, _)| *kind == K::PlayClientboundExplode)
        );
        assert!(!d.instance.mobs.iter().any(|mob| mob.id == id));
    }
}

#[test]
fn creeper_swell_goal_requires_line_of_sight_and_deflates_out_of_range() {
    let mut d = Driver::new(ProtocolVersion::LATEST);
    d.instance.spawn_creeper([0.5, 70.0, 2.5]);
    d.instance.mobs[0].target = Some(d.player);
    let wall = d.instance.maps.blocks.state("minecraft:stone", &[]).unwrap();
    d.instance.place(BlockPos::new(0, 71, 1), wall);
    d.instance.tick();
    assert_eq!(d.instance.mobs[0].swell_dir(), -1);
    d.instance.place(BlockPos::new(0, 71, 1), BlockState::AIR);
    d.instance.mobs[0].target = Some(d.player);
    d.instance.tick();
    assert_eq!(d.instance.mobs[0].swell_dir(), 1);
    d.instance.players[0].pos = [20.5, 70.0, 2.5];
    d.instance.tick();
    assert_eq!(d.instance.mobs[0].swell_dir(), -1);
    assert!(d.instance.mobs[0].swell_target().is_none());
}

#[test]
fn charged_creeper_doubles_the_explosion_radius() {
    let mut d = Driver::new(ProtocolVersion::LATEST);
    d.instance.profile = Arc::new(crate::profile::SimProfile::uhc());
    let floor = d.instance.maps.blocks.state("minecraft:stone", &[]).unwrap();
    for x in -1..=1 {
        for z in -1..=2 {
            d.instance.place(BlockPos::new(x, 69, z), floor);
        }
    }
    let id = d.instance.spawn_creeper([0.5, 70.0, 1.5]);
    assert!(d.instance.set_creeper_powered(id, true));
    assert!(d.instance.ignite_creeper(id));
    for _ in 0..30 {
        d.instance.tick();
    }
    assert!(d.instance.mobs.is_empty());
    assert_eq!(d.rules().explosions, [(crate::hooks::ExplosionCause::Mob, 6.0)]);
}

fn release_item(d: &mut Driver) {
    d.send(&PlayerActionIn {
        action: DigAction::ReleaseUseItem,
        pos: BlockPos::new(0, 0, 0),
        face: 0,
        sequence: 1,
    });
}

#[test]
fn ordinary_trident_release_consumption_and_metadata_work_in_every_protocol() {
    for version in ProtocolVersion::ALL {
        let mut d = Driver::new(version);
        let trident = ItemStack::new(d.instance.globals.items.get("trident").unwrap(), 1);
        d.instance.players[0].inventory.items[0] = trident.clone();
        d.send(&UseItem {
            hand: 0,
            sequence: 1,
            yaw: 0.0,
            pitch: 0.0,
        });
        assert!(d.instance.players[0].using.is_some());
        d.instance.players[0].using.as_mut().unwrap().remaining = 72000 - 9;
        release_item(&mut d);
        assert!(d.instance.projectiles.is_empty());
        assert_eq!(d.instance.players[0].inventory.items[0], trident);

        d.send(&UseItem {
            hand: 0,
            sequence: 2,
            yaw: 0.0,
            pitch: 0.0,
        });
        d.instance.players[0].using.as_mut().unwrap().remaining = 72000 - 10;
        release_item(&mut d);
        assert!(d.instance.players[0].inventory.items[0].is_empty());
        assert_eq!(d.instance.projectiles.len(), 1);
        let projectile = &d.instance.projectiles[0];
        let id = projectile.id;
        assert!(matches!(
            &projectile.kind,
            projectiles::Kind::Trident { weapon, pickup: true, .. }
                if matches!(weapon.get(CompKind::Damage), Some(Comp::Damage(1)))
        ));
        let speed = projectile
            .vel
            .iter()
            .map(|value| value * value)
            .sum::<f64>()
            .sqrt();
        assert!((2.45..=2.55).contains(&speed));
        let mut entries = vec![
            DataEntry {
                index: 8,
                serializer: 0,
                value: DataValue::Byte(0),
            },
            DataEntry {
                index: 9,
                serializer: 0,
                value: DataValue::Byte(0),
            },
        ];
        if version >= ProtocolVersion::V768 {
            entries.push(DataEntry {
                index: 10,
                serializer: 8,
                value: DataValue::Bool(false),
            });
        }
        entries.push(DataEntry {
            index: if version >= ProtocolVersion::V768 { 11 } else { 10 },
            serializer: 0,
            value: DataValue::Byte(0),
        });
        entries.push(DataEntry {
            index: if version >= ProtocolVersion::V768 { 12 } else { 11 },
            serializer: 8,
            value: DataValue::Bool(false),
        });
        let expected = encode_to_vec(
            &SetEntityData {
                entity_id: id,
                entries,
            },
            version,
        )
        .unwrap();
        let packets = d.take();
        assert!(packets.iter().any(|(kind, body)| {
            *kind == K::PlayClientboundAddEntity && {
                let (_, reader) = split(body, version, State::Play, Direction::Clientbound).unwrap();
                decode::<AddEntity>(reader, version).is_ok_and(|packet| {
                    packet.id == id
                        && packet.entity_type == d.instance.entity_type_id(version, "minecraft:trident")
                })
            }
        }));
        assert!(
            packets
                .iter()
                .any(|(kind, body)| *kind == K::PlayClientboundSetEntityData && *body == expected),
            "trident metadata mismatch for {version:?}"
        );
    }
}

#[test]
fn trident_rejects_breakage_enchanted_stubs_and_honours_launch_hooks() {
    let mut d = Driver::new(ProtocolVersion::LATEST);
    let item = d.instance.globals.items.get("trident").unwrap();
    d.instance.players[0].inventory.items[0] = ItemStack::new(item, 1).with(Comp::Damage(249));
    d.send(&UseItem {
        hand: 0,
        sequence: 1,
        yaw: 0.0,
        pitch: 0.0,
    });
    assert!(d.instance.players[0].using.is_none());
    d.instance.players[0].inventory.items[0] =
        ItemStack::new(item, 1).with(Comp::Enchantments(vec![("minecraft:riptide".into(), 1)]));
    d.send(&UseItem {
        hand: 0,
        sequence: 2,
        yaw: 0.0,
        pitch: 0.0,
    });
    assert!(d.instance.players[0].using.is_none());

    let trident = ItemStack::new(item, 1);
    for cancel in [true, false] {
        d.instance.players[0].inventory.items[0] = trident.clone();
        d.rules().cancel_item = cancel;
        d.rules().cancel_launch = !cancel;
        d.send(&UseItem {
            hand: 0,
            sequence: 3,
            yaw: 0.0,
            pitch: 0.0,
        });
        d.instance.players[0].using.as_mut().unwrap().remaining = 72000 - 10;
        release_item(&mut d);
        assert!(d.instance.projectiles.iter().all(|projectile| projectile.removed));
        assert_eq!(d.instance.players[0].inventory.items[0], trident);
        d.instance.projectiles.clear();
    }
    d.rules().cancel_launch = false;
    d.rules().free = true;
    d.instance.players[0].inventory.items[0] = trident.clone();
    d.send(&UseItem {
        hand: 0,
        sequence: 4,
        yaw: 0.0,
        pitch: 0.0,
    });
    d.instance.players[0].using.as_mut().unwrap().remaining = 72000 - 10;
    release_item(&mut d);
    assert_eq!(d.instance.projectiles.len(), 1);
    assert_eq!(d.instance.players[0].inventory.items[0], trident);
}

#[test]
fn trident_hits_once_for_eight_damage_and_deflects() {
    let mut d = Driver::new(ProtocolVersion::LATEST);
    let (first, _first_output) = d.attach_player("TridentFirst", [0.5, 70.0, 3.0]);
    let (second, _second_output) = d.attach_player("TridentSecond", [0.5, 70.0, 6.0]);
    let weapon = ItemStack::new(d.instance.globals.items.get("trident").unwrap(), 1);
    d.instance.spawn_projectile(
        0,
        projectiles::Kind::Trident {
            weapon,
            pickup: true,
            in_ground: false,
            ground_ticks: 0,
            dealt_damage: false,
            foil: false,
            loyalty: 0,
        },
        [0.5, 71.0, 0.5],
        [0.0, 0.0, 3.0],
    );
    d.instance.tick_projectiles();
    assert_eq!(d.instance.health(first), Some(12.0));
    assert_eq!(d.instance.health(second), Some(20.0));
    let projectile = &d.instance.projectiles[0];
    assert!(matches!(
        projectile.kind,
        projectiles::Kind::Trident {
            dealt_damage: true,
            ..
        }
    ));
    // `ProjectileDeflection.REVERSE` (x -0.5), then ThrownTrident's x 0.02: the -0.01 vanilla has
    // always used, not the -0.002 of an extra x 0.2 that belongs to arrows.
    assert!(
        (projectile.vel[2] + 0.03 * 0.99f32 as f64).abs() < 1.0E-12,
        "unexpected deflected velocity: {:.17}",
        projectile.vel[2]
    );
    d.instance.tick_projectiles();
    assert_eq!(d.instance.health(second), Some(20.0));
}

#[test]
fn grounded_trident_only_returns_to_its_owner_after_shaking() {
    let mut d = Driver::new(ProtocolVersion::LATEST);
    let (other, _other_output) = d.attach_player("NotTridentOwner", [5.5, 70.0, 2.5]);
    let stone = d.instance.maps.blocks.state("minecraft:stone", &[]).unwrap();
    d.instance.place(BlockPos::new(0, 71, 3), stone);
    d.instance.place(BlockPos::new(0, 72, 3), stone);
    let weapon = ItemStack::new(d.instance.globals.items.get("trident").unwrap(), 1).with(Comp::Damage(1));
    d.instance.spawn_projectile(
        0,
        projectiles::Kind::Trident {
            weapon: weapon.clone(),
            pickup: true,
            in_ground: false,
            ground_ticks: 0,
            dealt_damage: false,
            foil: false,
            loyalty: 0,
        },
        [0.5, 71.0, 0.5],
        [0.0, 0.0, 3.0],
    );
    d.instance.tick_projectiles();
    assert!(matches!(
        d.instance.projectiles[0].kind,
        projectiles::Kind::Trident { in_ground: true, .. }
    ));
    let other_index = d.instance.index(other).unwrap();
    d.instance.players[other_index].pos = [0.5, 70.0, 2.5];
    for _ in 0..7 {
        d.instance.tick_projectiles();
        d.instance.pickup_arrows();
    }
    assert_eq!(
        d.instance.projectiles.len(),
        1,
        "a non-owner collected the trident"
    );
    assert_eq!(d.instance.health(other), Some(20.0));
    let other_index = d.instance.index(other).unwrap();
    d.instance.players[other_index].pos = [20.5, 70.0, 20.5];
    d.instance.players[0].pos = [0.5, 70.0, 2.5];
    d.instance.pickup_arrows();
    d.instance.track_projectiles();
    assert!(d.instance.projectiles.is_empty());
    assert!(d.instance.players[0].inventory.items.contains(&weapon));
}

#[test]
fn trident_keeps_vanillas_point_99_water_inertia() {
    let mut d = Driver::new(ProtocolVersion::LATEST);
    let water = d
        .instance
        .maps
        .blocks
        .state("minecraft:water", &[("level".into(), "0".into())])
        .unwrap();
    for z in 0..=6 {
        d.instance.place(BlockPos::new(0, 71, z), water);
    }
    let weapon = ItemStack::new(d.instance.globals.items.get("trident").unwrap(), 1);
    d.instance.spawn_projectile(
        0,
        projectiles::Kind::Trident {
            weapon,
            pickup: true,
            in_ground: false,
            ground_ticks: 0,
            dealt_damage: false,
            foil: false,
            loyalty: 0,
        },
        [0.5, 71.0, 0.5],
        [0.0, 0.0, 3.0],
    );
    d.instance.tick_projectiles();
    d.instance.tick_projectiles();
    let expected = 3.0 * (0.99f32 as f64) * (0.99f32 as f64);
    assert!((d.instance.projectiles[0].vel[2] - expected).abs() < 1.0E-12);
}

#[test]
fn loyalty_returns_without_block_collision_and_recovers_on_owner_contact() {
    let mut d = Driver::new(ProtocolVersion::LATEST);
    let weapon = ItemStack::new(d.instance.globals.items.get("trident").unwrap(), 1)
        .with(Comp::Enchantments(vec![("minecraft:loyalty".into(), 1)]));
    d.instance.spawn_projectile(
        0,
        projectiles::Kind::Trident {
            weapon: weapon.clone(),
            pickup: true,
            in_ground: false,
            ground_ticks: 0,
            dealt_damage: true,
            foil: true,
            loyalty: 1,
        },
        [0.5, 70.0, 5.0],
        [0.0; 3],
    );
    d.instance.tick_projectiles();
    let projectile = &d.instance.projectiles[0];
    assert!(projectile.no_physics);
    assert_eq!(projectile.return_ticks, 1);
    assert!(projectile.pos[2] < 5.0);
    assert!(projectile.pos[1] > 70.0);
    assert!(projectile.vel[1] > 0.0, "return flight must not apply gravity");
    d.instance.projectiles[0].pos = [0.5, 70.0, 0.5];
    d.instance.pickup_arrows();
    d.instance.track_projectiles();
    assert!(d.instance.projectiles.is_empty());
    assert!(d.instance.players[0].inventory.items.contains(&weapon));
}

#[test]
fn loyalty_starts_returning_after_four_ground_ticks() {
    let mut d = Driver::new(ProtocolVersion::LATEST);
    // A trident only stays stuck while there is a block at its tip (`shouldFall`).
    let stone = d.instance.maps.blocks.state("minecraft:stone", &[]).unwrap();
    d.instance.place(BlockPos::new(0, 69, 2), stone);
    let weapon = ItemStack::new(d.instance.globals.items.get("trident").unwrap(), 1);
    d.instance.spawn_projectile(
        0,
        projectiles::Kind::Trident {
            weapon,
            pickup: true,
            in_ground: true,
            ground_ticks: 4,
            dealt_damage: false,
            foil: false,
            loyalty: 2,
        },
        [0.5, 70.0, 2.0],
        [0.0; 3],
    );
    d.instance.tick_projectiles();
    assert!(!d.instance.projectiles[0].no_physics);
    assert!(matches!(
        d.instance.projectiles[0].kind,
        projectiles::Kind::Trident {
            dealt_damage: true,
            ..
        }
    ));
    d.instance.tick_projectiles();
    assert!(d.instance.projectiles[0].no_physics);
}

#[test]
fn riptide_pushes_spins_and_attacks_without_throwing_the_trident() {
    for version in [ProtocolVersion::V765, ProtocolVersion::LATEST] {
        let mut d = Driver::new(version);
        let (target, _target_output) = d.attach_player("RiptideTarget", [0.5, 70.0, 1.0]);
        let water = d
            .instance
            .maps
            .blocks
            .state("minecraft:water", &[("level".into(), "0".into())])
            .unwrap();
        d.instance.place(BlockPos::new(0, 70, 0), water);
        let trident = ItemStack::new(d.instance.globals.items.get("trident").unwrap(), 1)
            .with(Comp::Enchantments(vec![("minecraft:riptide".into(), 2)]));
        d.instance.players[0].inventory.items[0] = trident;
        d.send(&UseItem {
            hand: 0,
            sequence: 1,
            yaw: 0.0,
            pitch: 0.0,
        });
        d.instance.players[0].using.as_mut().unwrap().remaining = 72000 - 10;
        release_item(&mut d);
        assert!(d.instance.projectiles.is_empty());
        assert_eq!(d.instance.players[0].spin_ticks, 20);
        assert_eq!(d.instance.players[0].inventory.items[0].count, 1);
        assert!(matches!(
            d.instance.players[0].inventory.items[0].get(CompKind::Damage),
            Some(Comp::Damage(1))
        ));
        assert!((d.instance.players[0].living.velocity[2] - 2.25).abs() < 1.0E-6);
        let data = Instance::player_data(&d.instance.players[0], version).unwrap();
        assert!(
            data.entries
                .iter()
                .any(|entry| { entry.index == 8 && entry.value == DataValue::Byte(4) })
        );
        d.instance.tick_living();
        assert!(d.instance.health(target).is_some_and(|health| health < 20.0));
        assert_eq!(d.instance.players[0].spin_ticks, 0);
        assert!(d.instance.players[0].living.velocity[2] < 0.0);
        assert_eq!(d.rules().calls, ["riptide", "spin"]);
    }
}

#[test]
fn cancelled_riptide_still_spends_durability_but_does_not_start_spinning() {
    let mut d = Driver::new(ProtocolVersion::LATEST);
    let water = d
        .instance
        .maps
        .blocks
        .state("minecraft:water", &[("level".into(), "0".into())])
        .unwrap();
    d.instance.place(BlockPos::new(0, 70, 0), water);
    d.instance.players[0].inventory.items[0] =
        ItemStack::new(d.instance.globals.items.get("trident").unwrap(), 1)
            .with(Comp::Enchantments(vec![("minecraft:riptide".into(), 1)]));
    d.rules().cancel_riptide = true;
    d.send(&UseItem {
        hand: 0,
        sequence: 1,
        yaw: 0.0,
        pitch: 0.0,
    });
    d.instance.players[0].using.as_mut().unwrap().remaining = 72000 - 10;
    release_item(&mut d);
    assert_eq!(d.instance.players[0].spin_ticks, 0);
    assert_eq!(d.instance.players[0].living.velocity, [0.0; 3]);
    assert!(matches!(
        d.instance.players[0].inventory.items[0].get(CompKind::Damage),
        Some(Comp::Damage(1))
    ));
    assert_eq!(d.rules().calls, ["riptide"]);
}

#[test]
fn channeling_strikes_visible_sky_targets_only_during_thunder() {
    let mut d = Driver::new(ProtocolVersion::LATEST);
    let (target, _target_output) = d.attach_player("ChannelingTarget", [0.5, 70.0, 3.0]);
    d.instance.set_weather(true, true);
    assert_eq!(d.instance.weather(), (true, true));
    let weapon = ItemStack::new(d.instance.globals.items.get("trident").unwrap(), 1)
        .with(Comp::Enchantments(vec![("minecraft:channeling".into(), 1)]));
    d.instance.spawn_projectile(
        0,
        projectiles::Kind::Trident {
            weapon,
            pickup: true,
            in_ground: false,
            ground_ticks: 0,
            dealt_damage: false,
            foil: true,
            loyalty: 0,
        },
        [0.5, 71.0, 0.5],
        [0.0, 0.0, 3.0],
    );
    d.instance.tick_projectiles();
    assert_eq!(d.instance.health(target), Some(12.0));
    assert_eq!(d.instance.lightning.len(), 1);
    d.instance.tick_lightning();
    assert!(d.instance.players[1].living.fire_ticks > 0);
    assert_eq!(
        d.instance.health(target),
        Some(12.0),
        "invulnerability frames still apply"
    );
    d.instance.lightning[0].flashes = 0;
    d.instance.tick_lightning();
    d.instance.tick_lightning();
    d.instance.track_lightning();
    assert!(d.instance.lightning.is_empty());
}

#[test]
fn channeling_requires_thunder_and_a_visible_sky_lightning_rod() {
    let mut d = Driver::new(ProtocolVersion::LATEST);
    d.instance.set_weather(true, false);
    let rod = d
        .instance
        .maps
        .blocks
        .state("minecraft:lightning_rod", &[])
        .unwrap();
    d.instance.place(BlockPos::new(0, 71, 3), rod);
    let weapon = ItemStack::new(d.instance.globals.items.get("trident").unwrap(), 1)
        .with(Comp::Enchantments(vec![("minecraft:channeling".into(), 1)]));
    let kind = projectiles::Kind::Trident {
        weapon,
        pickup: true,
        in_ground: false,
        ground_ticks: 0,
        dealt_damage: false,
        foil: true,
        loyalty: 0,
    };
    d.instance
        .spawn_projectile(0, kind.clone(), [0.5, 71.0, 0.5], [0.0, 0.0, 3.0]);
    d.instance.tick_projectiles();
    assert!(d.instance.lightning.is_empty(), "no lightning without thunder");
    d.instance.set_weather(true, true);
    d.instance
        .spawn_projectile(0, kind, [0.5, 71.0, 0.5], [0.0, 0.0, 3.0]);
    d.instance.tick_projectiles();
    assert_eq!(d.instance.lightning.len(), 1);
}

#[test]
fn lightning_charges_creepers_and_does_not_hit_them_twice_per_strike() {
    let mut d = Driver::new(ProtocolVersion::LATEST);
    let id = d.instance.spawn_creeper([0.5, 70.0, 1.0]);
    d.instance.strike_lightning([0.5, 70.0, 1.0]);
    d.instance.tick_lightning();
    assert!(d.instance.mobs[0].is_powered());
    assert_eq!(d.instance.creeper_health(id), Some(15.0));
    d.instance.tick_lightning();
    assert_eq!(d.instance.creeper_health(id), Some(15.0));
}

#[test]
fn wind_charge_bursts_triggers_doors_grants_fall_immunity_and_deflects() {
    for version in [ProtocolVersion::V765, ProtocolVersion::LATEST] {
        let mut d = Driver::new(version);
        // Throw wind charge, verify cooldown 10 and zero gravity.
        d.instance.players[0].inventory.items[0] =
            ItemStack::new(d.instance.globals.items.get("wind_charge").unwrap(), 4);
        d.send(&UseItem {
            hand: 0,
            sequence: 1,
            yaw: 0.0,
            pitch: 0.0,
        });
        assert_eq!(d.instance.players[0].inventory.items[0].count, 3);
        assert!(
            d.instance
                .on_cooldown(0, &d.instance.players[0].inventory.items[0])
        );
        assert_eq!(d.instance.projectiles.len(), 1);
        let y0 = d.instance.projectiles[0].pos[1];
        let vy0 = d.instance.projectiles[0].vel[1];
        d.instance.tick_projectiles();
        assert!(
            (d.instance.projectiles[0].vel[1] - vy0).abs() < 1.0E-9,
            "wind charge has zero gravity"
        );
        let _ = y0;

        // Deflection is blocked before 5 ticks, allowed at tick >= 5.
        let wc_id = d.instance.projectiles[0].id;
        let (other, _) = d.attach_player("Deflector", [0.5, 70.0, 3.0]);
        d.instance.players[1].yaw = 180.0;
        d.instance.attack_entity(1, wc_id);
        assert_eq!(d.instance.projectiles[0].owner, Some(d.player));
        d.instance.projectiles[0].tick_count = 5;
        d.instance.projectiles[0].pos = [0.5, 70.5, 2.5];
        d.instance.attack_entity(1, wc_id);
        assert_eq!(d.instance.projectiles[0].owner, Some(other));

        // Hitting a block triggers wooden door without breaking blocks and grants fall immunity.
        let door_lo = d
            .instance
            .maps
            .blocks
            .state(
                "minecraft:oak_door",
                &[
                    ("facing".into(), "north".into()),
                    ("half".into(), "lower".into()),
                    ("hinge".into(), "left".into()),
                    ("open".into(), "false".into()),
                    ("powered".into(), "false".into()),
                ],
            )
            .unwrap();
        let door_hi = d
            .instance
            .maps
            .blocks
            .state(
                "minecraft:oak_door",
                &[
                    ("facing".into(), "north".into()),
                    ("half".into(), "upper".into()),
                    ("hinge".into(), "left".into()),
                    ("open".into(), "false".into()),
                    ("powered".into(), "false".into()),
                ],
            )
            .unwrap();
        let stone = d.instance.maps.blocks.state("minecraft:stone", &[]).unwrap();
        d.instance.place(BlockPos::new(0, 69, 0), stone);
        d.instance.place(BlockPos::new(0, 70, 0), door_lo);
        d.instance.place(BlockPos::new(0, 71, 0), door_hi);
        d.instance.players[0].pos = [0.5, 70.5, 0.5];
        d.take();
        d.instance.projectiles[0].pos = [0.5, 70.5, 0.5];
        d.instance.wind_charge_burst(0);
        let door_after = d.instance.block(BlockPos::new(0, 70, 0));
        assert!(
            d.instance
                .maps
                .blocks
                .state_name(door_after)
                .contains("open=true"),
            "door must toggle open on wind charge burst"
        );
        assert_eq!(
            d.instance.block(BlockPos::new(0, 69, 0)),
            stone,
            "blocks must not break"
        );
        assert_eq!(
            d.instance.health(d.player),
            Some(20.0),
            "burst deals no explosion damage"
        );
        assert!(
            d.instance.players[0]
                .living
                .ignore_fall_damage_from_current_impulse
        );
        let packets = d.take();
        assert!(packets.iter().any(|(k, _)| *k == K::PlayClientboundExplode));

        // Falling back to impulse height takes no fall damage.
        d.instance.fall_damage(0, 8.0);
        assert_eq!(d.instance.health(d.player), Some(20.0));

        // Direct player hit deals 1.0 wind_charge damage and bursts.
        d.instance.spawn_projectile(
            0,
            projectiles::Kind::WindCharge,
            [0.5, 70.5, 2.5],
            [0.0, 0.0, 0.8],
        );
        d.instance.players[1].pos = [0.5, 70.0, 3.0];
        d.instance.tick_projectiles();
        assert_eq!(d.instance.health(other), Some(19.0));

        // ExplosionPrime cancel prevents burst.
        d.rules().cancel_explosion_prime = true;
        let k = d.instance.spawn_projectile(
            0,
            projectiles::Kind::WindCharge,
            [0.5, 70.5, 0.5],
            [0.0, 0.0, 0.0],
        );
        d.take();
        d.instance.wind_charge_burst(k);
        assert!(
            !d.take().iter().any(|(k, _)| *k == K::PlayClientboundExplode),
            "cancelled ExplosionPrime must not explode"
        );
    }
}

#[test]
fn mace_smash_density_breach_radial_kb_hidden_and_wind_burst() {
    for version in [ProtocolVersion::V765, ProtocolVersion::LATEST] {
        let mut d = Driver::new(version);
        let (target, _) = d.attach_player("MaceVictim", [0.5, 70.0, 2.0]);
        let (bystander, _) = d.attach_player("Bystander", [2.0, 70.0, 2.0]);
        let (hidden, _) = d.attach_player("HiddenBystander", [0.5, 70.0, 3.0]);
        d.instance.players[3].hidden_from.insert(d.player);
        let mace =
            ItemStack::new(d.instance.globals.items.get("mace").unwrap(), 1).with(Comp::Enchantments(vec![
                ("minecraft:density".into(), 2),
                ("minecraft:breach".into(), 2),
                ("minecraft:wind_burst".into(), 1),
            ]));
        d.instance.players[0].inventory.items[0] = mace;
        d.instance.players[0].pos = [0.5, 72.0, 1.5];
        d.instance.players[0].on_ground = false;
        d.instance.players[0].living.fall_distance = 6.0;
        d.instance.players[0].living.attack_ticker = 40;
        let p = &mut d.instance.players[0];
        p.living
            .refresh_equipment(&p.inventory, &d.instance.globals.combat);
        d.instance.attack(0, 1);

        // Victim took heavy smash damage (base 6 + 12 + 2*3 + density 1.0*6 = 30 -> lethal on unarmored).
        assert!(d.instance.players[1].living.dead || d.instance.health(target).unwrap() < 5.0);
        // Attacker fall_distance reset and Wind Burst launched upward.
        assert_eq!(d.instance.players[0].living.fall_distance, 0.0);
        assert!(d.instance.players[0].living.velocity[1] > 0.01);
        assert!(
            d.instance.players[0]
                .living
                .ignore_fall_damage_from_current_impulse
        );
        // Bystander within 3.5 blocks received radial smash knockback, hidden bystander did not.
        assert!(d.instance.players[2].living.velocity[0] > 0.0);
        assert_eq!(d.instance.players[3].living.velocity, [0.0; 3]);
        let _ = bystander;
        let _ = hidden;
        assert!(d.rules().calls.contains(&"smash"));

        // AttemptSmashAttack deny skips smash impulse/radial KB.
        let mut d2 = Driver::new(version);
        let (_v2, _) = d2.attach_player("Victim2", [0.5, 70.0, 2.0]);
        let (_b2, _) = d2.attach_player("Bystander2", [2.0, 70.0, 2.0]);
        d2.rules().smash_override = Some(false);
        d2.instance.players[0].inventory.items[0] =
            ItemStack::new(d2.instance.globals.items.get("mace").unwrap(), 1);
        d2.instance.players[0].pos = [0.5, 72.0, 1.5];
        d2.instance.players[0].on_ground = false;
        d2.instance.players[0].living.fall_distance = 4.0;
        d2.instance.players[0].living.attack_ticker = 40;
        let p = &mut d2.instance.players[0];
        p.living
            .refresh_equipment(&p.inventory, &d2.instance.globals.combat);
        d2.instance.attack(0, 1);
        assert_ne!(d2.instance.players[0].living.velocity[1], 0.01);
        assert_eq!(d2.instance.players[2].living.velocity, [0.0; 3]);
    }
}

#[test]
fn spear_piercing_jab_lunge_and_kinetic_charge() {
    let mut d = Driver::new(ProtocolVersion::LATEST);
    let (target, _) = d.attach_player("SpearTarget", [0.5, 70.0, 4.0]);
    let spear = ItemStack::new(d.instance.globals.items.get("diamond_spear").unwrap(), 1)
        .with(Comp::Enchantments(vec![("minecraft:lunge".into(), 2)]));
    d.instance.players[0].inventory.items[0] = spear;
    d.instance.players[0].pos = [0.5, 70.0, 0.5];
    d.instance.players[0].yaw = 0.0; // +Z
    d.instance.players[0].pitch = 0.0;
    d.instance.players[0].living.attack_ticker = 40;
    let p = &mut d.instance.players[0];
    p.living
        .refresh_equipment(&p.inventory, &d.instance.globals.combat);

    // Jab via DigAction::Stab hits at 3.5 blocks (within diamond_spear max_reach 4.5) and Lunges forward.
    d.send(&PlayerActionIn {
        action: DigAction::Stab,
        pos: BlockPos::new(0, 0, 0),
        face: 0,
        sequence: 1,
    });
    assert!(
        d.instance.health(target).unwrap() < 20.0,
        "spear jab must hit target at 3.5 blocks"
    );
    assert!(
        d.instance.players[0].living.velocity[2] > 0.8,
        "lunge II pushes forward"
    );
    assert!(d.instance.players[0].living.exhaustion >= 8.0);

    // Kinetic charge: holding right click past delay_ticks (10 for diamond_spear) while moving fast deals damage.
    d.instance.players[1].living.health = 20.0;
    d.instance.players[1].living.invulnerable_time = 0;
    d.instance.players[0].last_move = [0.0, 0.0, 0.6]; // 12 blocks/s along +Z
    d.send(&UseItem {
        hand: 0,
        sequence: 2,
        yaw: 0.0,
        pitch: 0.0,
    });
    for _ in 0..10 {
        d.instance.tick_using();
    }
    let hp_after_first = d.instance.health(target).unwrap();
    assert!(hp_after_first < 20.0, "kinetic charge must hit after delay_ticks");
    // Contact cooldown prevents hitting the same target on the immediate next tick.
    d.instance.players[1].living.invulnerable_time = 0;
    d.instance.tick_using();
    assert_eq!(d.instance.health(target).unwrap(), hp_after_first);

    // Breach armor penetration test: Breach IV reduces armor effectiveness by 60% vs unenchanted mace.
    let mut d_plain = Driver::new(ProtocolVersion::LATEST);
    let (v_plain, _) = d_plain.attach_player("PlainTarget", [0.5, 70.0, 2.0]);
    d_plain.instance.players[1].inventory.items[38] = ItemStack::new(
        d_plain.instance.globals.items.get("diamond_chestplate").unwrap(),
        1,
    );
    let p1 = &mut d_plain.instance.players[1];
    p1.living
        .refresh_equipment(&p1.inventory, &d_plain.instance.globals.combat);
    d_plain.instance.players[0].inventory.items[0] =
        ItemStack::new(d_plain.instance.globals.items.get("mace").unwrap(), 1);
    d_plain.instance.players[0].pos = [0.5, 71.0, 1.5];
    d_plain.instance.players[0].living.attack_ticker = 40;
    let p0 = &mut d_plain.instance.players[0];
    p0.living
        .refresh_equipment(&p0.inventory, &d_plain.instance.globals.combat);
    d_plain.instance.attack(0, 1);
    let hp_plain = d_plain.instance.health(v_plain).unwrap();

    let mut d_breach = Driver::new(ProtocolVersion::LATEST);
    let (v_breach, _) = d_breach.attach_player("BreachTarget", [0.5, 70.0, 2.0]);
    d_breach.instance.players[1].inventory.items[38] = ItemStack::new(
        d_breach.instance.globals.items.get("diamond_chestplate").unwrap(),
        1,
    );
    let p1 = &mut d_breach.instance.players[1];
    p1.living
        .refresh_equipment(&p1.inventory, &d_breach.instance.globals.combat);
    d_breach.instance.players[0].inventory.items[0] =
        ItemStack::new(d_breach.instance.globals.items.get("mace").unwrap(), 1)
            .with(Comp::Enchantments(vec![("minecraft:breach".into(), 4)]));
    d_breach.instance.players[0].pos = [0.5, 71.0, 1.5];
    d_breach.instance.players[0].living.attack_ticker = 40;
    let p0 = &mut d_breach.instance.players[0];
    p0.living
        .refresh_equipment(&p0.inventory, &d_breach.instance.globals.combat);
    d_breach.instance.attack(0, 1);
    let hp_breach = d_breach.instance.health(v_breach).unwrap();
    assert!(
        hp_breach < hp_plain,
        "Breach IV ({hp_breach}) must deal more damage through armor than plain ({hp_plain})"
    );
}

#[test]
fn fishing_rod_casts_hooks_metadata_pulls_and_despawns_on_slot_switch() {
    for version in [ProtocolVersion::V765, ProtocolVersion::LATEST] {
        let mut d = Driver::new(version);
        let (target, _) = d.attach_player("FishTarget", [0.5, 70.0, 2.0]);
        let rod = ItemStack::new(d.instance.globals.items.get("fishing_rod").unwrap(), 1);
        d.instance.players[0].inventory.items[0] = rod;
        d.instance.players[0].pos = [0.5, 70.0, 0.5];
        d.instance.players[0].yaw = 0.0;
        d.instance.players[0].pitch = 0.0;
        d.take();

        // Cast fishing bobber.
        d.send(&UseItem {
            hand: 0,
            sequence: 1,
            yaw: 0.0,
            pitch: 0.0,
        });
        assert_eq!(d.instance.fishing_bobbers.len(), 1);
        assert_eq!(d.instance.fishing_bobbers[0].owner, d.player);
        let packets = d.take();
        let add = packets
            .iter()
            .find_map(|(k, body)| {
                (*k == K::PlayClientboundAddEntity).then(|| {
                    let (_, r) = split(body, version, State::Play, Direction::Clientbound).unwrap();
                    decode::<AddEntity>(r, version).unwrap()
                })
            })
            .expect("AddEntity for fishing bobber");
        assert_eq!(add.data, d.instance.players[0].carry.entity_id);

        // Move bobber across target to hook it and verify DATA_HOOKED_ENTITY = target_id + 1.
        d.instance.fishing_bobbers[0].pos = [0.5, 70.5, 1.5];
        d.instance.fishing_bobbers[0].vel = [0.0, 0.0, 1.0];
        d.instance.tick_fishing_bobbers();
        assert_eq!(d.instance.fishing_bobbers[0].hooked, Some(target));
        let meta = d.instance.fishing_bobbers[0].metadata();
        assert_eq!(meta.entries[0].index, 8);
        assert_eq!(
            meta.entries[0].value,
            DataValue::Int(d.instance.players[1].carry.entity_id + 1)
        );

        // Retract pulls target toward caster and costs 5 durability.
        d.send(&UseItem {
            hand: 0,
            sequence: 2,
            yaw: 0.0,
            pitch: 0.0,
        });
        assert!(d.instance.fishing_bobbers[0].removed);
        assert!(d.instance.players[1].living.velocity[2] < 0.0);
        assert!(matches!(
            d.instance.players[0].inventory.items[0].get(CompKind::Damage),
            Some(Comp::Damage(5))
        ));

        // Recast and switch hotbar slot -> bobber despawns on next tick.
        d.instance.track_fishing_bobbers();
        d.send(&UseItem {
            hand: 0,
            sequence: 3,
            yaw: 0.0,
            pitch: 0.0,
        });
        assert_eq!(d.instance.fishing_bobbers.len(), 1);
        d.instance.players[0].inventory.selected = 1;
        d.instance.tick_fishing_bobbers();
        d.instance.track_fishing_bobbers();
        assert!(d.instance.fishing_bobbers.is_empty());
    }
}

#[test]
fn pathfinding_routes_around_wall_and_steps_up() {
    let mut d = Driver::new(ProtocolVersion::LATEST);
    let stone = d.instance.maps.blocks.state("minecraft:stone", &[]).unwrap();
    for x in -4..=6 {
        for z in -4..=6 {
            d.instance.place(BlockPos::new(x, 69, z), stone);
        }
    }
    // Wall at x = 2 blocking z = 0..=2; path must route around z = -1 or z = 3.
    for z in 0..=2 {
        d.instance.place(BlockPos::new(2, 70, z), stone);
        d.instance.place(BlockPos::new(2, 71, z), stone);
    }
    // 1-block step up at goal (4, 70, 1).
    d.instance.place(BlockPos::new(4, 70, 1), stone);
    let p = super::pathfinding::find_path(
        &d.instance.world,
        &d.instance.maps.blocks,
        BlockPos::new(0, 70, 1),
        BlockPos::new(4, 71, 1),
        2,
        256,
    );
    assert!(!p.is_empty(), "expected bounded A* path around wall and up step");
    assert!(p[0].x.abs() <= 1 && (p[0].z - 1).abs() <= 1);
    assert_eq!(*p.last().unwrap(), BlockPos::new(4, 71, 1));
    for node in &p {
        assert!(!(node.x == 2 && (0..=2).contains(&node.z) && node.y == 70));
    }
    // Unreachable goal stops within the bounded expansion budget (`max_nodes`).
    let blocked = super::pathfinding::find_path(
        &d.instance.world,
        &d.instance.maps.blocks,
        BlockPos::new(0, 70, 1),
        BlockPos::new(40, 70, 1),
        2,
        16,
    );
    assert!(blocked.len() <= 16);
    assert!(blocked.last().is_none_or(|b| *b != BlockPos::new(40, 70, 1)));
}

#[test]
fn creeper_combat_drops_loot_xp_and_lingering_cloud() {
    use mc_proto::packets::combat::{InteractAction, InteractEntity};
    let mut d = Driver::new(ProtocolVersion::LATEST);
    // The default seed depends on the process id, and about 1 roll in 60 drops nothing.
    d.instance.rng = Rng(1);
    let stone = d.instance.maps.blocks.state("minecraft:stone", &[]).unwrap();
    for x in -3..=3 {
        for z in -3..=3 {
            d.instance.place(BlockPos::new(x, 69, z), stone);
        }
    }
    // Sword with Sharpness X + Looting III kills creeper -> gunpowder + XP + despawns in 20t.
    let sword = d.instance.globals.items.get("minecraft:diamond_sword").unwrap();
    let blade = crate::item::ItemStack::new(sword, 1).with(Comp::Enchantments(vec![
        ("minecraft:sharpness".into(), 10),
        ("minecraft:looting".into(), 10),
    ]));
    d.instance.players[0].inventory.items[0] = blade;
    d.instance.players[0].inventory.selected = 0;
    let p = &mut d.instance.players[0];
    p.living
        .refresh_equipment(&p.inventory, &d.instance.globals.combat);

    let cid = d.instance.spawn_creeper([0.5, 70.0, 2.0]);
    for _ in 0..3 {
        d.instance.players[0].living.attack_ticker = 40;
        d.send(&InteractEntity {
            entity_id: cid,
            action: InteractAction::Attack,
            sneaking: false,
        });
        if d.instance.creeper_health(cid).is_some_and(|h| h <= 0.0) {
            break;
        }
        for _ in 0..11 {
            d.instance.tick();
        }
    }
    assert_eq!(d.instance.creeper_health(cid), Some(0.0));
    let gunpowder = d.instance.globals.items.get("minecraft:gunpowder").unwrap();
    let has_drop = d
        .instance
        .items
        .iter()
        .any(|it| !it.removed && it.stack.item == gunpowder);
    let has_xp = !d.instance.orbs.is_empty();
    assert!(has_drop && has_xp, "expected loot and XP orb on creeper death");
    for _ in 0..22 {
        d.instance.tick();
    }
    assert!(d.instance.creeper_health(cid).is_none());

    // Creeper carrying poison effect spawns AreaEffectCloud on explosion that poisons victim.
    let cid2 = d.instance.spawn_creeper([0.5, 70.0, 1.5]);
    let poison_def = d.instance.globals.effects.get("minecraft:poison").unwrap();
    assert!(
        d.instance
            .add_creeper_effect(cid2, crate::effects::Effect::new(poison_def, 0, 200),)
    );
    assert!(d.instance.ignite_creeper(cid2));
    for _ in 0..45 {
        d.instance.tick();
    }
    assert_eq!(d.instance.clouds.len(), 1);
    assert!(
        d.instance.players[0]
            .living
            .effects
            .iter()
            .any(|e| e.def == poison_def),
        "expected lingering cloud from creeper to apply poison"
    );
}

#[test]
fn iron_golem_and_silverfish_bedwars_combat() {
    use mc_proto::packets::combat::EntityEvent;
    let mut d = Driver::new(ProtocolVersion::LATEST);
    let (enemy, mut enemy_out) = d.attach_player("Enemy", [0.5, 70.0, 2.0]);
    let stone = d.instance.maps.blocks.state("minecraft:stone", &[]).unwrap();
    for x in -3..=3 {
        for z in -3..=4 {
            d.instance.place(BlockPos::new(x, 69, z), stone);
        }
    }
    let ally = d.player;
    d.instance.set_player_team(ally, Some("red"));
    d.instance.set_player_team(enemy, Some("blue"));
    d.instance.players[0].pos = [0.5, 70.0, 0.5];
    d.instance.players[1].pos = [0.5, 70.0, 2.0];
    d.take();
    while enemy_out.try_recv().is_ok() {}

    // Red Iron Golem targets Blue enemy (7.5..=21.5 damage, +0.4 Y toss, EntityEvent 4), ignoring Red ally.
    let golem = d
        .instance
        .spawn_iron_golem([0.5, 70.0, 1.2], Some(ally), Some("red"));
    for _ in 0..120 {
        d.instance.tick();
        if d.instance.health(enemy).is_some_and(|h| h < 20.0) {
            break;
        }
    }
    assert_eq!(d.instance.health(ally), Some(20.0));
    let enemy_hp = d.instance.health(enemy).unwrap();
    assert!(
        (-1.5..20.0).contains(&enemy_hp),
        "iron golem damage out of vanilla range: {enemy_hp}"
    );
    let mut tossed = false;
    while let Ok(OutMsg::Body(b)) = enemy_out.try_recv() {
        if let Ok((K::PlayClientboundSetEntityMotion, r)) =
            split(&b, ProtocolVersion::LATEST, State::Play, Direction::Clientbound)
            && mc_proto::packets::decode::<SetEntityMotion>(r, ProtocolVersion::LATEST)
                .is_ok_and(|m| m.velocity[1] >= 0.35)
        {
            tossed = true;
        }
    }
    assert!(
        tossed || d.instance.players[1].living.velocity[1] >= 0.35,
        "expected iron golem +0.4 Y toss"
    );
    assert!(d.take().iter().any(|(k, b)| {
        *k == K::PlayClientboundEntityEvent
            && split(b, ProtocolVersion::LATEST, State::Play, Direction::Clientbound).is_ok_and(|(_, r)| {
                mc_proto::packets::decode::<EntityEvent>(r, ProtocolVersion::LATEST)
                    .is_ok_and(|e| e.entity_id == golem && e.event == 4)
            })
    }));

    // Red Silverfish ignores hidden enemies and hurts visible enemies by 1.0 damage.
    d.instance.remove_mob(golem);
    d.instance.players[1].pos = [0.5, 70.0, 2.0];
    d.instance.players[1].on_ground = true;
    d.instance.players[1].living.velocity = [0.0; 3];
    d.instance.players[1].living.health = 20.0;
    d.instance.players[1].living.dead = false;
    d.instance.players[1].living.death_ticks = 0;
    d.instance.players[1].living.hurt_time = 0;
    d.instance.players[1].living.invulnerable_time = 0;
    let sf = d
        .instance
        .spawn_silverfish([0.5, 70.0, 1.5], Some(ally), Some("red"));
    d.instance.players[1].hidden_from.insert(ally);
    for _ in 0..15 {
        d.instance.tick();
    }
    assert_eq!(d.instance.health(enemy), Some(20.0));
    d.instance.players[1].hidden_from.clear();
    for _ in 0..120 {
        d.instance.tick();
        if d.instance.health(enemy).is_some_and(|h| h <= 19.0) {
            break;
        }
    }
    assert!(d.instance.health(enemy).unwrap() <= 19.0);
    // Mob health and melee kill check against silverfish.
    assert_eq!(d.instance.mob_health(sf), Some(8.0));
}

#[test]
fn ender_dragon_parts_wall_destruction_and_breath() {
    use vanilla_combat::DamageSource;
    let mut d = Driver::new(ProtocolVersion::LATEST);
    let stone = d.instance.maps.blocks.state("minecraft:stone", &[]).unwrap();
    let obsidian = d.instance.maps.blocks.state("minecraft:obsidian", &[]).unwrap();
    for x in -4..=4 {
        for z in -4..=4 {
            d.instance.place(BlockPos::new(x, 69, z), stone);
        }
    }
    let did = d
        .instance
        .spawn_dragon([0.5, 80.0, 0.5], BlockPos::new(0, 75, 0), Some("red"));
    assert_eq!(d.instance.dragons[0].parts[0].id, did + 1);
    assert_eq!(d.instance.dragons[0].parts[7].id, did + 8);
    assert_eq!(d.instance.dragon_health(did), Some(200.0));

    // Head hit deals 1x damage, body hit deals ~0.25x + min(1.0, amt).
    let src = DamageSource {
        ty: d
            .instance
            .globals
            .combat
            .damage
            .index("minecraft:player_attack")
            .unwrap_or(0),
        causing: Some((d.instance.players[0].carry.entity_id, "minecraft:player".into())),
        direct: Some((d.instance.players[0].carry.entity_id, "minecraft:player".into())),
        position: Some(d.instance.players[0].pos),
    };
    assert!(d.instance.hurt_dragon_part(0, 0, src.clone(), 8.0));
    assert_eq!(d.instance.dragon_health(did), Some(192.0));
    d.instance.dragons[0].invuln_time = 0;
    assert!(d.instance.hurt_dragon_part(0, 2, src, 8.0));
    assert_eq!(d.instance.dragon_health(did), Some(189.0)); // 8/4 + 1 = 3.0

    // checkWalls breaks stone while leaving dragon_immune obsidian intact.
    d.instance.profile = Arc::new(crate::profile::SimProfile::uhc());
    d.instance.place(BlockPos::new(0, 80, 0), stone);
    d.instance.place(BlockPos::new(1, 80, 0), obsidian);
    let in_wall = d
        .instance
        .check_dragon_walls(0, d.instance.dragons[0].parts[2].bounding_box());
    assert!(in_wall);
    assert!(
        d.instance
            .maps
            .blocks
            .info(d.instance.block_at(BlockPos::new(0, 80, 0)))
            .is_air
    );
    assert_eq!(d.instance.block_at(BlockPos::new(1, 80, 0)), obsidian);

    // DragonFireball hits block/ground -> spawns dragon_breath cloud that hurts non-immune players.
    d.instance.players[0].pos = [0.5, 70.0, 0.5];
    d.instance
        .launch_dragon_fireball(did, [0.5, 70.6, 0.5], [0.0, -1.0, 0.0]);
    for _ in 0..30 {
        d.instance.tick();
    }
    assert!(!d.instance.clouds.is_empty(), "expected dragon breath cloud");
    assert!(
        d.instance.health(d.player).is_some_and(|h| h < 20.0),
        "expected dragon breath cloud to damage player"
    );
}

#[test]
fn weather_cycle_advances_timers_ramps_levels_and_respects_gamerule() {
    let mut d = Driver::new(ProtocolVersion::LATEST);
    // Non-UHC default lobby keeps do_weather_cycle = false.
    d.instance.weather.rain_time = 1;
    d.instance.tick();
    assert_eq!(d.instance.weather(), (false, false));

    // UHC enables do_weather_cycle -> rain_time=1 transitions to raining and ramps rain_level by 0.01/tick.
    d.instance.profile = Arc::new(crate::profile::SimProfile::uhc());
    d.instance.weather.rain_time = 2;
    d.instance.weather.thunder_time = 2;
    d.take();
    d.instance.tick();
    assert_eq!(d.instance.weather(), (false, false));
    d.instance.tick();
    assert_eq!(d.instance.weather(), (true, true));
    assert!((d.instance.weather.rain_level - 0.01).abs() < 1.0E-5);
    assert!((d.instance.weather.thunder_level - 0.01).abs() < 1.0E-5);
    d.instance.tick();
    assert!((d.instance.weather.rain_level - 0.02).abs() < 1.0E-5);
    let pkts = d.take();
    assert!(pkts.iter().any(|(k, _)| *k == K::PlayClientboundGameEvent));

    // clear_weather_time clears weather immediately on decrement.
    d.instance.weather.clear_weather_time = 5;
    d.instance.tick();
    assert_eq!(d.instance.weather(), (false, false));
    assert_eq!(d.instance.weather.clear_weather_time, 4);
}

#[test]
fn teleport_clears_fall_distance_and_impulse_context() {
    let mut d = Driver::new(ProtocolVersion::LATEST);
    let p = &mut d.instance.players[0];
    p.living.fall_distance = 12.5;
    p.living.current_impulse_impact_pos = Some([0.5, 80.0, 0.5]);
    p.living.ignore_fall_damage_from_current_impulse = true;
    p.living.impulse_reset_grace = 25;
    d.instance.teleport(d.player, [0.5, 70.0, 0.5], None);
    let l = &d.instance.players[0].living;
    assert_eq!(l.fall_distance, 0.0);
    assert_eq!(l.current_impulse_impact_pos, None);
    assert!(!l.ignore_fall_damage_from_current_impulse);
    assert_eq!(l.impulse_reset_grace, 0);
}

#[test]
fn resetting_sections_clears_scheduled_ticks_and_sign_editors() {
    let mut d = Driver::new(ProtocolVersion::LATEST);
    let stone = d.instance.maps.blocks.state("minecraft:stone", &[]).unwrap();
    d.instance.place(BlockPos::new(0, 70, 0), stone);
    d.instance
        .schedule(BlockPos::new(1, 70, 0), super::ticks::Scheduled::Fire, 5);
    d.instance
        .sign_editors
        .insert(BlockPos::new(0, 70, 1), (d.player, true));
    assert!(!d.instance.world_ticks.is_empty());
    assert!(!d.instance.sign_editors.is_empty());
    let reset = d.instance.reset_sections_to_template();
    assert!(reset > 0);
    assert!(d.instance.world_ticks.is_empty());
    assert!(d.instance.sign_editors.is_empty());
}

#[test]
fn removing_player_clears_their_mining_crack_for_others() {
    let mut d = Driver::new(ProtocolVersion::LATEST);
    let (_, mut watcher_out) = d.attach_player("CrackWatcher", [0.5, 70.0, 2.5]);
    let stone = d.instance.maps.blocks.state("minecraft:stone", &[]).unwrap();
    let target = BlockPos::new(0, 70, 1);
    d.instance.place(target, stone);
    d.send(&PlayerActionIn {
        action: DigAction::StartDestroy,
        pos: target,
        face: 1,
        sequence: 1,
    });
    assert!(d.instance.players[0].dig.destroying);
    while watcher_out.try_recv().is_ok() {}
    assert!(
        d.instance
            .remove(d.player, crate::hooks::LeaveReason::Disconnect)
            .is_some()
    );
    let mut cleared = false;
    while let Ok(msg) = watcher_out.try_recv() {
        if let OutMsg::Body(body) = msg
            && let Ok((kind, r)) = split(
                &body,
                ProtocolVersion::LATEST,
                State::Play,
                Direction::Clientbound,
            )
            && kind == K::PlayClientboundBlockDestruction
            && let Ok(pkt) = decode::<BlockDestruction>(r, ProtocolVersion::LATEST)
            && pkt.pos == target
            && pkt.progress == -1
        {
            cleared = true;
        }
    }
    assert!(cleared, "other players must receive crack removal progress -1");
}

#[test]
fn disallowed_flight_request_resends_server_abilities() {
    use mc_proto::packets::play::PlayerAbilities;
    let mut d = Driver::new(ProtocolVersion::LATEST);
    assert!(!d.instance.players[0].may_fly);
    d.take();
    d.send(&PlayerAbilitiesIn { flying: true });
    assert!(!d.instance.players[0].flying);
    let abilities: Vec<PlayerAbilities> = d
        .take()
        .into_iter()
        .filter_map(|(kind, body)| {
            if kind != K::PlayClientboundPlayerAbilities {
                return None;
            }
            let (_, r) = split(
                &body,
                ProtocolVersion::LATEST,
                State::Play,
                Direction::Clientbound,
            )
            .ok()?;
            decode::<PlayerAbilities>(r, ProtocolVersion::LATEST).ok()
        })
        .collect();
    assert_eq!(abilities.len(), 1);
    assert_eq!(abilities[0].flags, 0, "survival has no flight abilities");
}

#[test]
fn player_info_lists_each_players_actual_game_mode() {
    let mut d = Driver::new(ProtocolVersion::LATEST);
    assert_eq!(
        Instance::info_entry_for(&d.instance.players[0], false, ProtocolVersion::LATEST).game_mode,
        0
    );
    d.instance.set_game_mode_of(d.player, 1);
    assert_eq!(
        Instance::info_entry_for(&d.instance.players[0], true, ProtocolVersion::LATEST).game_mode,
        1
    );
    d.instance.set_game_mode_of(d.player, 3);
    assert_eq!(
        Instance::info_entry_for(&d.instance.players[0], false, ProtocolVersion::LATEST).game_mode,
        3
    );
}

#[test]
fn creative_slot_rejects_invalid_stack_counts() {
    use mc_proto::packets::inventory::{ClientPatch, ClientStack, Decoded};
    let mut d = Driver::new(ProtocolVersion::LATEST);
    d.instance.set_game_mode_of(d.player, 1);
    let stone = d.instance.globals.items.get("stone").unwrap();
    let stone_id = d.instance.globals.ids[&ProtocolVersion::LATEST]
        .items
        .item_id(stone);
    let packet = |slot: i16, id: i32, count: i32| SetCreativeModeSlot {
        slot,
        item: Decoded::Known(ClientStack::Item {
            id,
            count,
            patch: ClientPatch::None,
        }),
    };
    d.instance.creative_slot(0, &packet(36, stone_id, 65));
    assert!(
        d.instance.players[0].inventory.items[0].is_empty(),
        "count above max stack size must be rejected"
    );
    d.instance.creative_slot(0, &packet(36, stone_id, 0));
    assert!(
        d.instance.players[0].inventory.items[0].is_empty(),
        "non-positive count must be rejected"
    );
    d.instance.creative_slot(0, &packet(36, stone_id, 32));
    let got = &d.instance.players[0].inventory.items[0];
    assert_eq!((got.item, got.count), (stone, 32));

    let sword = d.instance.globals.items.get("diamond_sword").unwrap();
    let sword_id = d.instance.globals.ids[&ProtocolVersion::LATEST]
        .items
        .item_id(sword);
    d.instance.creative_slot(0, &packet(37, sword_id, 2));
    assert!(d.instance.players[0].inventory.items[1].is_empty());
    d.instance.creative_slot(0, &packet(37, sword_id, 1));
    let sword_slot = &d.instance.players[0].inventory.items[1];
    assert_eq!((sword_slot.item, sword_slot.count), (sword, 1));
}

#[test]
fn experience_orbs_bounce_and_use_ground_friction_like_vanilla() {
    let mut d = Driver::new(ProtocolVersion::LATEST);
    let stone = d.instance.maps.blocks.state("minecraft:stone", &[]).unwrap();
    let friction = d.instance.maps.blocks.block_of(stone).friction as f64 * 0.98;
    d.instance.place(BlockPos::new(0, 69, 0), stone);
    // Keep the only player out of the orb's 8 block follow range.
    d.instance.players[0].pos = [100.0, 70.0, 100.0];
    d.instance.award_experience([0.5, 70.0, 0.5], 1);
    assert_eq!(d.instance.orbs.len(), 1);
    {
        let o = &mut d.instance.orbs[0];
        o.pos = [0.5, 70.0, 0.5];
        o.vel = [0.3, -0.5, 0.0];
    }
    d.instance.tick_orbs();
    let o = &d.instance.orbs[0];
    let fall_speed = -0.5 - 0.03; // gravity is applied before the move and `fallSpeed` is kept
    assert!(
        (o.pos[1] - 70.0).abs() < 1.0E-9,
        "the orb stays on the stone surface: {}",
        o.pos[1]
    );
    assert!(
        (o.vel[1] - (-fall_speed * 0.4)).abs() < 1.0E-9,
        "a vertical collision bounces to -fallSpeed * 0.4, got {}",
        o.vel[1]
    );
    assert!(
        (o.vel[0] - 0.3 * friction).abs() < 1.0E-9,
        "the ground friction scales x too, got {} (friction {})",
        o.vel[0],
        friction
    );
    assert!(
        (o.pos[0] - 0.8).abs() < 1.0E-9,
        "the move itself uses the unfrictioned velocity: {}",
        o.pos[0]
    );
}

#[test]
fn experience_orbs_merge_on_scan_for_merges() {
    let mut d = Driver::new(ProtocolVersion::LATEST);
    d.instance.players[0].pos = [100.0, 70.0, 100.0];
    // Three separate orbs of value 1: spawn them apart so the spawn merge does not run.
    d.instance.award_experience([0.5, 70.0, 0.5], 1);
    d.instance.award_experience([5.5, 70.0, 0.5], 1);
    d.instance.award_experience([9.5, 70.0, 0.5], 1);
    assert_eq!(d.instance.orbs.len(), 3);
    // Make the second orb share the first's id % 40 group and the third differ by 1.
    let first = d.instance.orbs[0].id;
    d.instance.orbs[1].id = first + 40;
    d.instance.orbs[2].id = first + 1;
    for k in 0..3 {
        d.instance.orbs[k].pos = [0.5, 70.0, 0.5];
    }
    d.instance.tick_orbs();
    assert!(!d.instance.orbs[0].removed);
    assert!(
        d.instance.orbs[1].removed,
        "same value and same id % 40 group merges at tickCount 1"
    );
    assert!(!d.instance.orbs[2].removed, "a different group must not merge");
    assert_eq!(d.instance.orbs[0].count, 2, "merged orb counts add up");
}

#[test]
fn experience_orb_inside_a_block_is_pushed_towards_the_open_face() {
    let mut d = Driver::new(ProtocolVersion::LATEST);
    let stone = d.instance.maps.blocks.state("minecraft:stone", &[]).unwrap();
    d.instance.players[0].pos = [100.0, 70.0, 100.0];
    d.instance.place(BlockPos::new(0, 70, 0), stone);
    d.instance.place(BlockPos::new(0, 69, 0), stone);
    d.instance.place(BlockPos::new(-1, 70, 0), stone);
    d.instance.place(BlockPos::new(1, 70, 0), stone);
    d.instance.place(BlockPos::new(0, 70, -1), stone);
    d.instance.place(BlockPos::new(0, 70, 1), stone);
    d.instance.award_experience([0.5, 70.0, 0.5], 1);
    {
        let o = &mut d.instance.orbs[0];
        o.pos = [0.5, 70.0, 0.5];
        o.vel = [0.0, 0.0, 0.0];
    }
    d.instance.tick_orbs();
    let o = &d.instance.orbs[0];
    assert!(
        o.pos[1] > 70.1 && o.pos[1] < 70.31,
        "stuck orb is pushed UP with speed 0.1..0.3: {}",
        o.pos[1]
    );
    assert!(
        (o.vel[1] - (o.pos[1] - 70.0) * 0.98).abs() < 1.0E-9,
        "pushed velocity is random 0.1..0.3 then frictioned: {}",
        o.vel[1]
    );
    assert!(o.vel[0] == 0.0 && o.vel[2] == 0.0);
}

#[test]
fn experience_level_up_sound_plays_at_each_five_level_boundary() {
    use mc_proto::packets::play::Sound;
    let mut d = Driver::new(ProtocolVersion::LATEST);
    d.instance.ticks = 200;
    {
        let x = &mut d.instance.players[0].carry.xp;
        x.level = 4;
        x.progress = 0.0;
        x.total = 0;
        x.last_level_up = 0;
    }
    d.take();
    d.instance.give_experience_points(d.player, 32);
    assert_eq!(d.instance.players[0].carry.xp.level, 6, "4 -> 5 -> 6");
    let sounds: Vec<Sound> = d
        .take()
        .into_iter()
        .filter_map(|(kind, body)| {
            if kind != K::PlayClientboundSound {
                return None;
            }
            let (_, r) = split(
                &body,
                ProtocolVersion::LATEST,
                State::Play,
                Direction::Clientbound,
            )
            .ok()?;
            decode::<Sound>(r, ProtocolVersion::LATEST).ok()
        })
        .collect();
    assert_eq!(
        sounds.len(),
        1,
        "the intermediate level 5 must trigger the level-up sound"
    );
    assert_eq!(sounds[0].category, 7);
    assert_eq!(sounds[0].pitch, 1.0);
    assert!(
        (sounds[0].volume - (5.0 / 30.0 * 0.75)).abs() < 1.0E-6,
        "volume is level/30 * 0.75 for level 5: {}",
        sounds[0].volume
    );
}

#[test]
fn experience_points_below_zero_reset_total() {
    let mut d = Driver::new(ProtocolVersion::LATEST);
    {
        let x = &mut d.instance.players[0].carry.xp;
        x.level = 0;
        x.progress = 0.1;
        x.total = 100;
    }
    d.instance.give_experience_points(d.player, -1);
    let x = &d.instance.players[0].carry.xp;
    assert_eq!(x.level, 0);
    assert_eq!(x.progress, 0.0);
    assert_eq!(
        x.total, 0,
        "giveExperienceLevels(-1) at level 0 resets totalExperience"
    );
}

#[test]
fn fishing_bobber_damps_velocity_on_water_entry_and_skips_the_tick() {
    let mut d = Driver::new(ProtocolVersion::LATEST);
    let water = d
        .instance
        .maps
        .blocks
        .state("minecraft:water", &[("level".into(), "0".into())])
        .unwrap();
    d.instance.place(BlockPos::new(0, 70, 2), water);
    let rod = ItemStack::new(d.instance.globals.items.get("fishing_rod").unwrap(), 1);
    d.instance.players[0].inventory.items[0] = rod;
    d.instance.players[0].pos = [0.5, 70.0, 0.5];
    assert!(d.instance.use_fishing_rod(0, 0));
    assert_eq!(d.instance.fishing_bobbers.len(), 1);
    {
        let b = &mut d.instance.fishing_bobbers[0];
        b.pos = [0.5, 70.5, 2.5];
        b.vel = [1.0, -1.0, 2.0];
    }
    d.instance.tick_fishing_bobbers();
    let b = &d.instance.fishing_bobbers[0];
    assert_eq!(b.pos, [0.5, 70.5, 2.5], "water entry returns before moving");
    assert_eq!(
        b.vel,
        [0.3, -0.2, 0.6],
        "FLYING -> BOBBING multiplies by (0.3, 0.2, 0.3)"
    );
    // The next tick uses the BOBBING formula (0.9 horizontal) and then the 0.92 inertia.
    d.instance.tick_fishing_bobbers();
    let b = &d.instance.fishing_bobbers[0];
    assert!(
        (b.vel[0] - 0.3 * 0.9 * 0.92).abs() < 1.0E-9,
        "bobbing horizontal inertia: {}",
        b.vel[0]
    );
    assert!(
        (b.vel[2] - 0.6 * 0.9 * 0.92).abs() < 1.0E-9,
        "bobbing horizontal inertia: {}",
        b.vel[2]
    );
}

#[test]
fn fishing_bobber_rotation_lerps_toward_movement() {
    let mut d = Driver::new(ProtocolVersion::LATEST);
    let rod = ItemStack::new(d.instance.globals.items.get("fishing_rod").unwrap(), 1);
    d.instance.players[0].inventory.items[0] = rod;
    d.instance.players[0].pos = [0.5, 70.0, 0.5];
    assert!(d.instance.use_fishing_rod(0, 0));
    {
        let b = &mut d.instance.fishing_bobbers[0];
        b.pos = [0.5, 80.0, 0.5];
        b.vel = [0.0, 0.0, 0.0];
        b.yaw = 90.0;
        b.pitch = 30.0;
    }
    d.instance.tick_fishing_bobbers();
    let b = &d.instance.fishing_bobbers[0];
    // Gravity gives (0, -0.03, 0): the target is yaw 0, pitch -90 and the rotation moves 20%.
    assert!(
        (b.yaw - 72.0).abs() < 1.0E-3,
        "yaw lerps 20% towards atan2(0, 0): {}",
        b.yaw
    );
    assert!(
        (b.pitch - 6.0).abs() < 1.0E-3,
        "pitch lerps 20% towards -90: {}",
        b.pitch
    );
}

#[test]
fn fishing_hook_keeps_flight_tick_then_snaps_to_target() {
    let mut d = Driver::new(ProtocolVersion::LATEST);
    let (target, _) = d.attach_player("HookTarget", [0.5, 70.0, 2.0]);
    let rod = ItemStack::new(d.instance.globals.items.get("fishing_rod").unwrap(), 1);
    d.instance.players[0].inventory.items[0] = rod;
    d.instance.players[0].pos = [0.5, 70.0, 0.5];
    assert!(d.instance.use_fishing_rod(0, 0));
    {
        let b = &mut d.instance.fishing_bobbers[0];
        b.pos = [0.5, 70.5, 1.5];
        b.vel = [0.0, 0.0, 1.0];
    }
    d.instance.tick_fishing_bobbers();
    let b = &d.instance.fishing_bobbers[0];
    assert_eq!(b.hooked, Some(target));
    assert!(
        (b.pos[2] - 2.5).abs() < 1.0E-9,
        "the hook tick still moves in FLYING: {}",
        b.pos[2]
    );
    assert!(
        (b.vel[2] - 0.92).abs() < 1.0E-9,
        "the hook tick still scales inertia: {}",
        b.vel[2]
    );
    // Next tick: FLYING + hookedIn -> zero velocity, state HOOKED, no movement.
    d.instance.tick_fishing_bobbers();
    let b = &d.instance.fishing_bobbers[0];
    assert_eq!(b.vel, [0.0; 3]);
    assert!(
        (b.pos[2] - 2.5).abs() < 1.0E-9,
        "the state transition tick returns before moving: {}",
        b.pos[2]
    );
    // Following tick: the bobber snaps to the hooked target.
    d.instance.tick_fishing_bobbers();
    let b = &d.instance.fishing_bobbers[0];
    let tp = &d.instance.players[1];
    assert!((b.pos[0] - tp.pos[0]).abs() < 1.0E-9);
    assert!((b.pos[1] - (tp.pos[1] + tp.height() * 0.8)).abs() < 1.0E-9);
    assert!((b.pos[2] - tp.pos[2]).abs() < 1.0E-9);
}

#[test]
fn fishing_retrieve_on_ground_costs_two_even_when_hooked() {
    let mut d = Driver::new(ProtocolVersion::LATEST);
    let stone = d.instance.maps.blocks.state("minecraft:stone", &[]).unwrap();
    d.instance.place(BlockPos::new(0, 69, 1), stone);
    let (target, _) = d.attach_player("GroundHook", [30.0, 70.0, 30.0]);
    let rod = ItemStack::new(d.instance.globals.items.get("fishing_rod").unwrap(), 1);
    d.instance.players[0].inventory.items[0] = rod;
    d.instance.players[0].pos = [0.5, 70.0, 0.5];
    assert!(d.instance.use_fishing_rod(0, 0));
    {
        let b = &mut d.instance.fishing_bobbers[0];
        b.pos = [0.5, 70.0, 1.5];
        b.vel = [0.0, -0.5, 0.0];
    }
    d.instance.tick_fishing_bobbers();
    d.instance.fishing_bobbers[0].hooked = Some(target);
    d.take();
    d.send(&UseItem {
        hand: 0,
        sequence: 2,
        yaw: 0.0,
        pitch: 0.0,
    });
    assert!(d.instance.fishing_bobbers[0].removed);
    assert!(
        d.instance.players[1].living.velocity[2] < 0.0,
        "the hooked target is still pulled"
    );
    assert!(
        matches!(
            d.instance.players[0].inventory.items[0].get(CompKind::Damage),
            Some(Comp::Damage(2))
        ),
        "an on-ground retrieve overrides the hook's 5 with 2"
    );
}

#[test]
fn wind_charge_deflection_uses_the_look_vector_velocity() {
    let mut d = Driver::new(ProtocolVersion::LATEST);
    let (other, _) = d.attach_player("Deflector", [0.5, 70.0, 3.0]);
    d.instance.players[1].yaw = 90.0;
    d.instance.players[1].pitch = 0.0;
    let k = d.instance.spawn_projectile(
        0,
        projectiles::Kind::WindCharge,
        [0.5, 70.5, 2.5],
        [0.0, 0.0, 3.0],
    );
    let wc_id = d.instance.projectiles[k].id;
    d.instance.projectiles[k].tick_count = 5;
    d.instance.projectiles[k].pos = [0.5, 70.5, 2.5];
    d.instance.attack_entity(1, wc_id);
    assert_eq!(d.instance.projectiles[k].owner, Some(other));
    let expected = mc_types::mth::view_vector(90.0, 0.0);
    let vel = d.instance.projectiles[k].vel;
    for axis in 0..3 {
        assert!(
            (vel[axis] - expected[axis]).abs() < 1.0E-12,
            "AIM_DEFLECT sets the unit look vector, axis {axis}: {} vs {}",
            vel[axis],
            expected[axis]
        );
    }
}

#[test]
fn riptide_first_tick_uses_post_lift_previous_box() {
    let mut d = Driver::new(ProtocolVersion::LATEST);
    let stone = d.instance.maps.blocks.state("minecraft:stone", &[]).unwrap();
    d.instance.place(BlockPos::new(0, 69, 0), stone);
    // Target overlaps the pre-lift box [70, 71.8] but not the post-lift box [71.2, 73].
    let (target, _) = d.attach_player("SpinTarget", [0.5, 69.2, 0.5]);
    let trident = ItemStack::new(d.instance.globals.items.get("trident").unwrap(), 1);
    d.instance.players[0].inventory.items[0] = trident.clone();
    d.instance.players[0].pos = [0.5, 70.0, 0.5];
    d.instance.players[0].on_ground = true;
    d.instance.players[0].yaw = 0.0;
    d.instance.players[0].pitch = 0.0;
    d.instance.release_riptide(0, 0, trident, 1);
    assert_eq!(d.instance.players[0].spin_ticks, 20);
    assert!(d.instance.players[0].pos[1] > 71.1, "launch lift applied");
    d.instance.tick_riptide(0);
    assert_eq!(
        d.instance.players[0].spin_ticks, 19,
        "the first spin tick must not sweep the pre-lift box"
    );
    assert_eq!(d.instance.health(target), Some(20.0));
}

// ------------------------------------------------------------ manual perf benches
// Run with: cargo test --release -p meteus-sim --lib bench_ -- --ignored --nocapture

fn bench_drain_all(rx: &mut [UnboundedReceiver<OutMsg>]) -> usize {
    let mut n = 0;
    for r in rx {
        while r.try_recv().is_ok() {
            n += 1;
        }
    }
    n
}

/// Steady-state `Instance::tick()` with 230 players at one spawn (same shape as the minigame
/// instances of the 2000-bot load test), mixed protocols, one rotation update every 5 ticks.
#[test]
#[ignore]
fn bench_collective_tick_230() {
    bench_collective(false, 0);
}

/// The same with the queue a socket writer reads from (what real players have).
#[test]
#[ignore]
fn bench_collective_tick_230_queue() {
    bench_collective(true, 0);
}

/// With 200 items on the ground (generators, a dropped inventory).
#[test]
#[ignore]
fn bench_items_tick_230_queue() {
    bench_collective(true, 200);
}

enum BenchRx {
    Channel(UnboundedReceiver<OutMsg>),
    Queue(meteus_net::OutQueue, Vec<meteus_net::OutItem>),
}

/// Empties every client's output; returns the messages (channel) or queued pieces (queue).
fn bench_drain(rx: &mut [BenchRx]) -> usize {
    let mut n = 0;
    for r in rx {
        match r {
            BenchRx::Channel(r) => {
                while r.try_recv().is_ok() {
                    n += 1;
                }
            }
            BenchRx::Queue(q, items) => {
                if q.try_take(items).is_some() {
                    n += items.len();
                    q.written(items.iter().map(|i| i.queued_bytes()).sum());
                    items.clear();
                }
            }
        }
    }
    n
}

fn bench_collective(queue: bool, items: usize) {
    use crate::profile::SimProfile;
    use mc_proto::packets::play::{MovePlayer, MovePlayerPosRot};
    let ctx = context();
    let mut setup = Setup::dev();
    setup.profile = SimProfile::lobby();
    setup.install = |_| {};
    setup.init = |_| {};
    let template = Arc::new(Template {
        name: "bench-void".into(),
        dim: mc_world::chunk::Dimension::OVERWORLD,
        chunks: Arc::new(
            (-3..=3)
                .flat_map(|x| {
                    (-3..=3).map(move |z| {
                        let pos = ChunkPos::new(x, z);
                        (
                            pos,
                            Arc::new(ctx.maps.void_chunk(pos, mc_world::chunk::Dimension::OVERWORLD)),
                        )
                    })
                })
                .collect(),
        ),
        void_biome: 0,
        unknown_blocks: 0,
    });
    let mut inst = Instance::new(ctx, "bench", template, ([0.5, 70.0, 0.5], 0.0), &setup);
    let versions = [
        ProtocolVersion::V774,
        ProtocolVersion::V773,
        ProtocolVersion::V770,
        ProtocolVersion::V767,
        ProtocolVersion::V765,
    ];
    const N: usize = 230;
    let mut rx = Vec::with_capacity(N);
    let mut uuids = Vec::with_capacity(N);
    for k in 0..N {
        let v = versions[k % versions.len()];
        let uuid = Uuid::from_u128(0xBEEF_0000 + k as u128 + 1);
        let (tx, r) = if queue {
            let format = meteus_net::FrameFormat {
                compression: Some((256, 2)),
            };
            let (tx, q) = SessionTx::queue(v, format);
            (tx, BenchRx::Queue(q, Vec::new()))
        } else {
            let (tx, r) = SessionTx::channel(v);
            (tx, BenchRx::Channel(r))
        };
        let core = CarryCore {
            profile: GameProfile {
                id: uuid,
                name: format!("Bench{k}"),
                properties: vec![],
            },
            version: v,
            client_info: Default::default(),
            tx,
            entity_id: ctx.globals.allocate_entity_ids(1),
            perms: 0,
        };
        inst.attach(Box::new(PlayerCarry::fresh(&core)));
        let p = inst.players.last_mut().unwrap();
        p.pos = [0.5, 70.0, 0.5];
        p.load_timer = 0;
        p.pending_teleport = None;
        p.view.pending.clear();
        p.view.sent.clear();
        p.view.sent.insert(ChunkPos::new(0, 0));
        rx.push(r);
        uuids.push(uuid);
    }
    let stack = ItemStack::new(ctx.globals.items.get("diamond").unwrap(), 1);
    for i in 0..items {
        let at = [0.5 + (i % 20) as f64, 71.0, 0.5 + (i / 20) as f64];
        inst.spawn_non_merging_item(at, [0.0; 3], stack.clone(), 30_000);
    }
    let _ = bench_drain(&mut rx);
    let mut iters = vec![0u64; N];
    let mut step = |inst: &mut Instance, tick: u64| {
        for k in 0..N {
            if (tick + k as u64).is_multiple_of(5) {
                iters[k] += 1;
                let yaw = ((k as f32 * 13.0 + iters[k] as f32 * 5.0) % 360.0) - 180.0;
                let pkt = MovePlayerPosRot(MovePlayer {
                    pos: Some([0.5, 70.0, 0.5]),
                    rot: Some((yaw, 0.0)),
                    on_ground: true,
                    horizontal_collision: false,
                });
                let body = encode_to_vec(&pkt, versions[k % versions.len()]).unwrap();
                inst.handle_packet(uuids[k], &body);
            }
        }
    };
    let mut tick = 0u64;
    for _ in 0..30 {
        step(&mut inst, tick);
        inst.tick();
        let _ = bench_drain(&mut rx);
        tick += 1;
    }
    let mut rounds = Vec::new();
    for _ in 0..5 {
        let mut total = std::time::Duration::ZERO;
        let mut packets = 0usize;
        const TICKS: u64 = 40;
        for _ in 0..TICKS {
            step(&mut inst, tick);
            let start = Instant::now();
            inst.tick();
            total += start.elapsed();
            packets += bench_drain(&mut rx);
            tick += 1;
        }
        let avg = total.as_secs_f64() * 1000.0 / TICKS as f64;
        println!(
            "bench_tick_230 round avg_mspt={avg:.3} packets_per_tick={}",
            packets / TICKS as usize
        );
        rounds.push(avg);
    }
    rounds.sort_by(|a, b| a.partial_cmp(b).unwrap());
    println!("bench_tick_230 MEDIAN avg_mspt={:.3}", rounds[2]);
}

/// Sends one movement + head packet to 229 viewers: per-viewer encode vs one encode per
/// protocol version shared through `SessionTx::send_body_shared`.
#[test]
#[ignore]
fn bench_packet_sharing() {
    use mc_proto::packets::play::{MoveEntity, MoveEntityRot, RotateHead};
    let versions = [
        ProtocolVersion::V774,
        ProtocolVersion::V773,
        ProtocolVersion::V770,
        ProtocolVersion::V767,
        ProtocolVersion::V765,
    ];
    let mut txs = Vec::new();
    let mut rx = Vec::new();
    for k in 0..229usize {
        let (tx, r) = SessionTx::channel(versions[k % versions.len()]);
        txs.push(tx);
        rx.push(r);
    }
    let mut per_viewer = Vec::new();
    let mut shared = Vec::new();
    for round in 0..5 {
        let mut t = std::time::Duration::ZERO;
        for target in 0..46usize {
            let id = 1000 + target as i32;
            let pkt = MoveEntityRot(MoveEntity {
                id,
                delta: None,
                rot: Some((target as u8, 0)),
                on_ground: true,
            });
            let head = RotateHead {
                id,
                head_yaw: target as u8,
            };
            let start = Instant::now();
            for tx in &txs {
                tx.send(&pkt);
                tx.send(&head);
            }
            t += start.elapsed();
        }
        let _ = bench_drain_all(&mut rx);
        per_viewer.push(t.as_secs_f64() * 1e6);
        let mut t = std::time::Duration::ZERO;
        for target in 0..46usize {
            let id = 1000 + target as i32;
            let pkt = MoveEntityRot(MoveEntity {
                id,
                delta: None,
                rot: Some((target as u8, 0)),
                on_ground: true,
            });
            let head = RotateHead {
                id,
                head_yaw: target as u8,
            };
            let mut move_cache: [Option<Arc<Vec<u8>>>; 10] = Default::default();
            let mut head_cache: [Option<Arc<Vec<u8>>>; 10] = Default::default();
            let start = Instant::now();
            for (k, tx) in txs.iter().enumerate() {
                let v = versions[k % versions.len()];
                let i = v.index();
                let m = move_cache[i].get_or_insert_with(|| {
                    let mut body = Vec::with_capacity(64);
                    mc_proto::packets::encode(&pkt, v, &mut body).unwrap();
                    Arc::new(body)
                });
                tx.send_body_shared(m.clone());
                let h = head_cache[i].get_or_insert_with(|| {
                    let mut body = Vec::with_capacity(64);
                    mc_proto::packets::encode(&head, v, &mut body).unwrap();
                    Arc::new(body)
                });
                tx.send_body_shared(h.clone());
            }
            t += start.elapsed();
        }
        let _ = bench_drain_all(&mut rx);
        shared.push(t.as_secs_f64() * 1e6);
        println!(
            "bench_packet_sharing round {round}: per_viewer={:.1}us shared={:.1}us",
            per_viewer[round], shared[round]
        );
    }
    per_viewer.sort_by(|a, b| a.partial_cmp(b).unwrap());
    shared.sort_by(|a, b| a.partial_cmp(b).unwrap());
    println!(
        "bench_packet_sharing MEDIAN per_viewer={:.1}us shared={:.1}us ratio={:.2}x",
        per_viewer[2],
        shared[2],
        per_viewer[2] / shared[2]
    );
}

/// `physics::collide` / `colliding` on a small platform (the per-tick player travel path).
#[test]
#[ignore]
fn bench_physics_collide() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let blocks = mc_data::blocks::BlockTable::load(&root.join("data")).unwrap();
    let mut world = mc_world::chunk::World::new(mc_world::chunk::Dimension::OVERWORLD, 0);
    let stone = blocks.state("minecraft:stone", &[]).unwrap();
    for x in 0..16 {
        for z in 0..16 {
            world.set_block(x, 63, z, stone, &blocks);
        }
    }
    for x in 0..16 {
        world.set_block(x, 64, 0, stone, &blocks);
        world.set_block(x, 65, 0, stone, &blocks);
    }
    let bb = crate::physics::entity_box([8.5, 64.0, 8.5], 0.6, 1.8);
    let mv = [0.2, -0.08, 0.1];
    let mut collide = Vec::new();
    let mut colliding = Vec::new();
    for _ in 0..5 {
        let start = Instant::now();
        let mut acc = 0.0;
        for _ in 0..100_000 {
            acc += std::hint::black_box(crate::physics::collide(
                std::hint::black_box(&world),
                &blocks,
                bb,
                mv,
            ))[0];
        }
        std::hint::black_box(acc);
        collide.push(start.elapsed().as_secs_f64() * 1e9 / 100_000.0);
        let start = Instant::now();
        let mut hits = 0usize;
        for _ in 0..100_000 {
            hits += usize::from(crate::physics::colliding(
                std::hint::black_box(&world),
                &blocks,
                bb,
            ));
        }
        std::hint::black_box(hits);
        colliding.push(start.elapsed().as_secs_f64() * 1e9 / 100_000.0);
    }
    collide.sort_by(|a, b| a.partial_cmp(b).unwrap());
    colliding.sort_by(|a, b| a.partial_cmp(b).unwrap());
    println!(
        "bench_physics MEDIAN collide={:.1}ns colliding={:.1}ns",
        collide[2], colliding[2]
    );
}

/// A `player_move` hook that teleports (void recovery, arena move) must win over the
/// position and rotation the client sent in the same packet.
#[test]
fn a_move_hook_teleport_survives_the_client_packet() {
    fn install(registry: &mut Registry) {
        registry.hooks.player_move.on(|instance, event| {
            if event.to[1] < 65.0 {
                instance.teleport(event.player, [0.5, 70.0, 0.5], Some((90.0, -10.0)));
            }
        });
    }

    let ctx = context();
    let mut setup = Setup::dev();
    setup.profile.default_game_mode = 0;
    setup.install = install;
    setup.init = |_| {};
    let template = Arc::new(Template {
        name: "unit-void".into(),
        dim: mc_world::chunk::Dimension::OVERWORLD,
        chunks: Arc::new(
            (-1..=1)
                .flat_map(|x| {
                    (-1..=1).map(move |z| {
                        let pos = ChunkPos::new(x, z);
                        (
                            pos,
                            Arc::new(ctx.maps.void_chunk(pos, mc_world::chunk::Dimension::OVERWORLD)),
                        )
                    })
                })
                .collect(),
        ),
        void_biome: 0,
        unknown_blocks: 0,
    });
    let mut inst = Instance::new(ctx, "unit", template, ([0.5, 70.0, 0.5], 0.0), &setup);
    let version = ProtocolVersion::V774;
    let uuid = Uuid::from_u128(0xD95_0009);
    let (tx, _output) = SessionTx::channel(version);
    let core = CarryCore {
        profile: GameProfile {
            id: uuid,
            name: "VoidFaller".into(),
            properties: vec![],
        },
        version,
        client_info: Default::default(),
        tx,
        entity_id: ctx.globals.allocate_entity_ids(1),
        perms: 0,
    };
    inst.attach(Box::new(PlayerCarry::fresh(&core)));
    let p = inst.players.last_mut().unwrap();
    p.pos = [0.5, 65.0, 0.5];
    p.yaw = 0.0;
    p.pitch = 0.0;
    p.load_timer = 0;
    p.pending_teleport = None;
    p.view.pending.clear();
    p.view.sent.insert(ChunkPos::new(0, 0));

    let pkt = MovePlayerPosRot(MovePlayer {
        pos: Some([0.6, 64.9, 0.5]),
        rot: Some((180.0, 45.0)),
        on_ground: false,
        horizontal_collision: false,
    });
    let body = encode_to_vec(&pkt, version).unwrap();
    inst.handle_packet(uuid, &body);

    let p = &inst.players[0];
    assert_eq!(
        p.pos,
        [0.5, 70.0, 0.5],
        "the hook's teleport must not be overwritten"
    );
    assert_eq!(
        (p.yaw, p.pitch),
        (90.0, -10.0),
        "the hook's rotation must not be overwritten"
    );
    assert!(
        p.pending_teleport.is_some(),
        "the client still has to confirm the teleport"
    );
}

#[test]
fn particles_carry_the_options_their_type_needs_in_every_protocol() {
    use mc_proto::packets::decode;
    for version in ProtocolVersion::ALL {
        let mut d = Driver::new(version);
        let pos = d.instance.players[0].pos;
        let mut extra = |name: &str| {
            d.take();
            d.instance.spawn_particle(pos, name, [0.5; 3], 0.0, 20, false);
            let body = d
                .take()
                .into_iter()
                .find(|(kind, _)| *kind == K::PlayClientboundLevelParticles)
                .unwrap()
                .1;
            let (_, reader) = split(&body, version, State::Play, Direction::Clientbound).unwrap();
            decode::<LevelParticles>(reader, version).unwrap().extra.len()
        };
        let n = version.number();
        assert_eq!(extra("minecraft:heart"), 0);
        // Red, green, blue and scale as floats, or a packed colour and the scale.
        assert_eq!(
            extra("minecraft:dust"),
            if n < 768 { 16 } else { 8 },
            "{version:?}"
        );
        assert_eq!(extra("minecraft:entity_effect"), if n < 766 { 0 } else { 4 });
        assert_eq!(extra("minecraft:flash"), if n < 773 { 0 } else { 4 });
        assert_eq!(extra("minecraft:effect"), if n < 773 { 0 } else { 8 });
        assert_eq!(extra("minecraft:dragon_breath"), if n < 773 { 0 } else { 4 });
        assert!(extra("minecraft:falling_dust") >= 1, "a block state");
    }
}

#[test]
fn a_new_map_forgets_the_old_ones_containers_and_biomes_can_be_painted() {
    let ctx = context();
    let lobby = ctx.maps.template("lobby2").unwrap();
    let mut inst = Instance::new(ctx, "maps", lobby, ([0.5, 70.0, 0.5], 0.0), &Setup::dev());
    let pos = BlockPos::new(3, 70, 3);
    let chest = inst.block_table().state("minecraft:chest", &[]).unwrap();
    inst.place(pos, chest);
    inst.use_map("mushroom").unwrap();
    assert!(inst.block_entities.is_empty(), "containers of the old map");
    assert_ne!(inst.block(pos), chest);

    let (min, max) = (BlockPos::new(0, 64, 0), BlockPos::new(20, 80, 7));
    let snowy = inst.maps.biome_id("minecraft:snowy_plains").unwrap();
    let biome = |inst: &Instance, x: i32, y: i32, z: i32| {
        let section = ((y >> 4) - inst.world.dim.min_section) as usize;
        let cell = ((y & 15) >> 2) << 4 | ((z & 15) >> 2) << 2 | (x & 15) >> 2;
        inst.world.chunks[&ChunkPos::new(x >> 4, z >> 4)].sections[section]
            .biomes
            .get(cell as usize)
    };
    for cp in [ChunkPos::new(0, 0), ChunkPos::new(1, 0)] {
        let void = Arc::new(ctx.maps.void_chunk(cp, mc_world::chunk::Dimension::OVERWORLD));
        inst.world.chunks.insert(cp, void);
    }
    assert!(inst.fill_biome(min, max, "minecraft:snowy_plains"));
    assert_eq!(biome(&inst, 0, 64, 0), snowy);
    assert_eq!(biome(&inst, 20, 80, 7), snowy);
    assert_ne!(biome(&inst, 20, 64, 8), snowy);
    assert_ne!(biome(&inst, 0, 60, 0), snowy);
    assert!(!inst.fill_biome(min, max, "minecraft:no_such_biome"));
}

/// A speed potion must not take the client's sprint boost away: it replaces every modifier of
/// the attribute with the ones in the packet.
#[test]
fn a_speed_change_keeps_the_sprint_boost_of_the_client() {
    let mut d = Driver::new(ProtocolVersion::LATEST);
    let me = d.instance.players[0].carry.entity_id;
    for _ in 0..30 {
        d.instance.tick();
    }
    // Whether each movement speed update carried the boost.
    let speed = d.instance.globals.attrs.movement_speed;
    let id = d.instance.globals.ids[&d.version].attributes[speed.0]
        .clone()
        .unwrap()
        .0;
    let boosts = |d: &mut Driver| -> Vec<bool> {
        let v = d.version;
        d.take()
            .into_iter()
            .filter(|(k, _)| *k == K::PlayClientboundUpdateAttributes)
            .filter_map(|(_, body)| {
                let (_, mut r) = split(&body, v, State::Play, Direction::Clientbound).unwrap();
                let packet = mc_proto::packets::combat::UpdateAttributes::read(&mut r, v).unwrap();
                let mine = packet.entity_id == me;
                let a = packet.attributes.into_iter().find(|a| mine && a.id == id)?;
                Some(a.modifiers.iter().any(|m| m.0 == "minecraft:sprinting"))
            })
            .collect()
    };
    boosts(&mut d);
    let player = d.player;
    d.instance.players[0].client_sprinting = true;
    d.instance.add_effect(player, "minecraft:speed", 1, 200);
    d.instance.tick();
    assert_eq!(boosts(&mut d), [true]);
    // The client stopped before it saw that update: it is repeated, once.
    d.send(&PlayerCommand {
        entity_id: me,
        action: PlayerAction::StopSprinting,
        data: 0,
    });
    d.instance.tick();
    d.instance.tick();
    assert_eq!(boosts(&mut d), [false]);
    for _ in 0..25 {
        d.instance.tick();
    }
    d.send(&PlayerCommand {
        entity_id: me,
        action: PlayerAction::StartSprinting,
        data: 0,
    });
    d.instance.tick();
    assert!(
        boosts(&mut d).is_empty(),
        "an ordinary sprint change sends nothing"
    );
}

/// What 26.3 and 26.4 leave to the server and older clients do themselves.
#[test]
fn swings_mining_effects_splashes_and_pushes_go_to_the_clients_that_wait_for_them() {
    use mc_proto::packets::decode;
    for version in ProtocolVersion::ALL {
        let mut d = Driver::new(version);
        let (watcher, mut seen) = d.attach_player("Watcher", [0.5, 70.0, 2.5]);
        for _ in 0..3 {
            d.instance.tick();
        }
        let new = version >= ProtocolVersion::V777;
        let own = d.instance.players[0].carry.entity_id;
        let mut watch = |only: K| -> Vec<Vec<u8>> {
            let mut out = Vec::new();
            while let Ok(message) = seen.try_recv() {
                if let OutMsg::Body(body) = message
                    && let Ok((kind, _)) = split(&body, version, State::Play, Direction::Clientbound)
                    && kind == only
                {
                    out.push(body.as_ref().clone());
                }
            }
            out
        };
        let swing_kind = if new {
            K::PlayClientboundSwingAnimation
        } else {
            K::PlayClientboundAnimate
        };
        let encoded = |hand: i32, kind: i32, duration: i32| {
            if new {
                let swing = SwingAnimation {
                    entity_id: own,
                    hand,
                    kind,
                    duration,
                };
                encode_to_vec(&swing, version).unwrap()
            } else {
                let action = if hand == 1 { 3 } else { 0 };
                let animate = Animate {
                    entity_id: own,
                    action,
                };
                encode_to_vec(&animate, version).unwrap()
            }
        };

        // A punch, and a punch with a spear.
        watch(swing_kind);
        d.send(&Swing { hand: 0 });
        assert_eq!(watch(swing_kind), [encoded(0, 1, 6)], "{version:?}");
        let spear = d.instance.globals.items.get("diamond_spear").unwrap();
        d.instance.players[0].inventory.items[0] = ItemStack::new(spear, 1);
        d.instance.players[0].inventory.selected = 0;
        d.send(&Swing { hand: 0 });
        assert_eq!(watch(swing_kind), [encoded(0, 2, 21)], "{version:?}");

        // Placing a block: older clients report that swing themselves.
        let stone_item = d.instance.globals.items.get("stone").unwrap();
        d.instance.players[0].inventory.items[0] = ItemStack::new(stone_item, 4);
        let stone = d.instance.maps.blocks.state("minecraft:stone", &[]).unwrap();
        let base = BlockPos::new(2, 70, 0);
        d.instance.place(base, stone);
        let click = UseItemOn {
            hand: 0,
            pos: base,
            face: 1,
            cursor: [0.5, 1.0, 0.5],
            inside: false,
            world_border_hit: false,
            sequence: 1,
        };
        d.send(&click);
        assert_eq!(d.instance.block(BlockPos::new(2, 71, 0)), stone);
        assert_eq!(watch(swing_kind).len(), usize::from(new), "{version:?}");
        // Nothing happened: the arm stays still.
        d.instance.players[0].inventory.items[0] = ItemStack::EMPTY;
        d.send(&UseItemOn { sequence: 2, ..click });
        assert!(watch(swing_kind).is_empty(), "{version:?}");

        // Mining: particles every tick, the sound every fourth.
        d.take();
        d.send(&PlayerActionIn {
            action: DigAction::StartDestroy,
            pos: base,
            face: 4,
            sequence: 3,
        });
        for _ in 0..8 {
            d.instance.tick();
        }
        let events: Vec<LevelEvent> = d
            .take()
            .into_iter()
            .filter(|(kind, _)| *kind == K::PlayClientboundLevelEvent)
            .map(|(_, body)| {
                let (_, r) = split(&body, version, State::Play, Direction::Clientbound).unwrap();
                decode::<LevelEvent>(r, version).unwrap()
            })
            .filter(|e| matches!(e.event, 2019 | 2020))
            .collect();
        if new {
            assert_eq!(events.len(), 8, "{version:?}");
            assert_eq!(events.iter().filter(|e| e.event == 2020).count(), 2);
            assert!(events.iter().all(|e| e.data == 4 && e.pos == base));
        } else {
            assert!(events.is_empty(), "{version:?}");
        }

        // An explosion pushes: in its own packet since 26.4.
        d.take();
        let at = d.instance.players[0].pos;
        d.instance
            .explode(explosion::Explosion::new([at[0] + 1.5, at[1], at[2]], 2.0));
        let sent = d.take();
        let motion = sent
            .iter()
            .position(|(k, _)| *k == K::PlayClientboundAddEntityMotion);
        let explode = sent
            .iter()
            .position(|(k, _)| *k == K::PlayClientboundExplode)
            .unwrap();
        if version >= ProtocolVersion::V778 {
            assert!(motion.unwrap() < explode, "{version:?}");
        } else {
            assert_eq!(motion, None);
        }
        let (_, r) = split(&sent[explode].1, version, State::Play, Direction::Clientbound).unwrap();
        let pushed = decode::<Explode>(r, version).unwrap().knockback.is_some();
        assert_eq!(pushed, version < ProtocolVersion::V778, "{version:?}");
        assert!(d.instance.index(watcher).is_some());
    }
}

#[test]
fn players_who_stay_get_the_next_map() {
    let mut d = Driver::new(ProtocolVersion::LATEST);
    for _ in 0..40 {
        d.instance.tick();
    }
    let sent = d.instance.players[0].view.sent.len();
    assert!(sent > 0);
    d.instance.use_map("mushroom").unwrap();
    let view = &d.instance.players[0].view;
    assert!(
        view.sent.is_empty() && view.pending.len() >= sent,
        "all chunks again"
    );
}

/// `InventoryMenu.transferState`: a shop closes and the inventory is emptied in one tick (a match
/// ends). The client was shown the item in the shop's window only.
#[test]
fn an_item_gained_in_a_menu_and_lost_as_it_closes_leaves_the_client() {
    for version in [ProtocolVersion::V765, ProtocolVersion::LATEST] {
        let mut d = Driver::new(version);
        let u = d.player;
        d.instance.tick();
        let stone = d.instance.globals.items.get("stone").unwrap();
        let title = mc_text::Component::text("상점");
        let id = d.instance.open_display_menu(u, 1, title, Vec::new()).unwrap();
        d.instance.inventory_mut(u).unwrap().items[0] = ItemStack::new(stone, 1);
        d.instance.tick();
        let slots = |d: &mut Driver| -> usize {
            let packets = d.take();
            let set = |k: &K| *k == K::PlayClientboundContainerSetSlot;
            packets.iter().filter(|(k, _)| set(k)).count()
        };
        assert_eq!(slots(&mut d), 1, "the item appears");
        d.instance.close_display(u, id);
        d.instance.inventory_mut(u).unwrap().items[0] = ItemStack::EMPTY;
        d.instance.tick();
        assert_eq!(slots(&mut d), 1, "and goes away again ({version:?})");
    }
}
