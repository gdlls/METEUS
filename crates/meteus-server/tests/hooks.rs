//! P3: a game installed through `Setup` (hooks, a command, resources) behaves as a Bukkit
//! plugin would: join message, chat format, block protection with a monitor, tick task.

mod common;

use mc_proto::ProtocolVersion;
use mc_proto::packets::inventory::*;
use mc_proto::packets::play::*;
use mc_text::Component;
use meteus_server::ServerConfig;
use meteus_sim::commands::{Parsed, ROOT};
use meteus_sim::hooks::{CommandFn, Priority, Registry, Setup};
use meteus_sim::instance::Instance;
use meteus_sim::profile::SimProfile;
use meteus_testkit::Client;
use std::net::{SocketAddr, TcpListener};
use std::path::PathBuf;
use std::time::Duration;
use uuid::Uuid;

const T: Duration = Duration::from_secs(5);

#[derive(Default)]
struct Stats {
    ticks: u64,
    break_attempts: u32,
}

fn install(reg: &mut Registry) {
    meteus_sim::dev::install(reg);
    reg.hooks
        .join
        .on(|inst, ev| inst.send_message(ev.player, &Component::text("환영합니다")));
    reg.hooks.chat.on(|inst, ev| {
        let name = inst.player_name(ev.player).unwrap_or_default().to_owned();
        ev.rendered = Some(Component::text(format!("[T] {name}: {}", ev.message)));
    });
    // Protection at normal priority, a monitor that only counts.
    reg.hooks.block_break.on(|_, ev| ev.cancelled = true);
    reg.hooks.block_break.add(Priority::Monitor, false, |inst, ev| {
        assert!(ev.cancelled, "the monitor runs after the protection");
        if let Some(s) = inst.resource_mut::<Stats>() {
            s.break_attempts += 1;
        }
    });
    reg.hooks.tick.on(|inst, _| {
        if let Some(s) = inst.resource_mut::<Stats>() {
            s.ticks += 1;
        }
    });
    let stats = reg.commands.literal(ROOT, "stats");
    reg.commands.executes(stats, CommandFn(stats_cmd));
}

fn stats_cmd(inst: &mut Instance, player: Uuid, _: &Parsed<CommandFn>) {
    let (ticks, breaks) = inst
        .resource::<Stats>()
        .map_or((0, 0), |s| (s.ticks, s.break_attempts));
    inst.send_message(
        player,
        &Component::text(format!("ticks>0={} breaks={breaks}", ticks > 0)),
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn game_hooks_resources_and_commands() {
    let addr: SocketAddr = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let mut cfg = ServerConfig::dev(addr, data, false);
    let setup = Setup {
        profile: SimProfile::lobby(),
        install,
        init: |inst| inst.insert_resource(Stats::default()),
        ..Setup::dev()
    };
    cfg.instances = vec![("test-game".into(), setup)];
    common::start(cfg).await;

    let mut a = Client::join(addr, "TkHook", ProtocolVersion::LATEST)
        .await
        .unwrap();
    let hello = a.expect::<SystemChat>(T).await.unwrap().content.to_string();
    assert!(hello.contains("환영합니다"), "{hello}");
    a.collect(Duration::from_millis(300)).await.unwrap();

    a.send(&Chat {
        message: "hi".into(),
        timestamp: 0,
        salt: 0,
        signature: None,
        last_seen_offset: 0,
        last_seen_acknowledged: [0; 3],
        checksum: 0,
    })
    .await
    .unwrap();
    let line = a.expect::<SystemChat>(T).await.unwrap().content.to_string();
    assert!(line.contains("[T] TkHook: hi"), "{line}");

    // Creative break is cancelled by the game: the block comes back.
    a.command("gamemode creative").await.unwrap();
    a.collect(Duration::from_millis(200)).await.unwrap();
    let p = a.position;
    let below = mc_types::BlockPos::new(p[0].floor() as i32, p[1].floor() as i32 - 1, p[2].floor() as i32);
    a.send(&PlayerActionIn {
        action: DigAction::StartDestroy,
        pos: below,
        face: 1,
        sequence: 9,
    })
    .await
    .unwrap();
    let fix = a.expect::<BlockUpdate>(T).await.unwrap();
    assert_eq!(fix.pos, below);
    assert_ne!(fix.state, 0, "protected block stays");

    a.command("stats").await.unwrap();
    let s = a.expect::<SystemChat>(T).await.unwrap().content.to_string();
    assert!(s.contains("ticks>0=true") && s.contains("breaks=1"), "{s}");
}

struct TestGuard;

impl meteus_sim::guard::Guard for TestGuard {
    fn movement(&mut self, _: Uuid, from: [f64; 3], to: [f64; 3], _: bool) -> meteus_sim::guard::Verdict {
        let d = (0..3).map(|k| (to[k] - from[k]).powi(2)).sum::<f64>();
        if d > 100.0 {
            meteus_sim::guard::Verdict::Setback
        } else {
            meteus_sim::guard::Verdict::Accept
        }
    }
    fn wants_transactions(&self) -> bool {
        true
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn guard_transactions_and_setback() {
    let addr: SocketAddr = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let mut cfg = ServerConfig::dev(addr, data, false);
    cfg.instances = vec![(
        "guarded".into(),
        Setup {
            guard: || Box::new(TestGuard),
            ..Setup::dev()
        },
    )];
    common::start(cfg).await;
    let mut a = Client::join(addr, "TkGuard", ProtocolVersion::LATEST)
        .await
        .unwrap();
    let got = a.collect(Duration::from_millis(500)).await.unwrap();
    let pings = got
        .iter()
        .filter(|(k, _)| *k == mc_proto::ids::PacketKind::PlayClientboundPing)
        .count();
    assert!(pings >= 5, "a transaction every tick, got {pings}");

    let p = a.position;
    a.send(&MovePlayerPos(MovePlayer {
        pos: Some([p[0] + 20.0, p[1], p[2]]),
        rot: None,
        on_ground: true,
        horizontal_collision: false,
    }))
    .await
    .unwrap();
    let back = a.expect::<PlayerPosition>(T).await.unwrap();
    assert_eq!(back.pos, p, "set back to the accepted position");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn crossbow_hooks_cancel_loading_preserve_free_ammo_and_cancel_a_volley() {
    use mc_data::items::ItemTable;
    use mc_proto::ids::PacketKind as K;
    use meteus_sim::item::{Comp, ItemProtocol, ItemStack};
    #[derive(Default)]
    struct WeaponState {
        free_load: bool,
        allow_shot: bool,
    }
    fn weapon(items: &ItemTable) -> ItemStack {
        ItemStack::new(items.get("crossbow").unwrap(), 1).with(Comp::Enchantments(vec![
            ("minecraft:quick_charge".into(), 3),
            ("minecraft:multishot".into(), 1),
        ]))
    }
    fn install(registry: &mut Registry) {
        registry.hooks.join.on(|instance, event| {
            let bow = weapon(instance.item_table());
            let arrow = ItemStack::new(instance.item_table().get("arrow").unwrap(), 1);
            let inventory = instance.inventory_mut(event.player).unwrap();
            inventory.items[0] = bow;
            inventory.items[1] = arrow;
        });
        registry.hooks.crossbow_load.on(|instance, event| {
            event.cancelled = !instance.resource::<WeaponState>().unwrap().free_load;
            event.consume_item = false;
            instance.send_message(
                event.player,
                &Component::text(if event.cancelled {
                    "load-cancel"
                } else {
                    "load-free"
                }),
            );
        });
        registry.hooks.shoot_bow.on(|instance, event| {
            assert_eq!(event.hand, 0);
            assert_eq!(event.force, 1.0);
            event.cancelled = !instance.resource::<WeaponState>().unwrap().allow_shot;
            event.velocity = [0.0, 1.0, 0.0];
            instance.send_message(event.player, &Component::text("shoot-hook"));
        });
        let allow_load = registry.commands.literal(ROOT, "allowload");
        registry.commands.executes(
            allow_load,
            CommandFn(|instance, _, _| {
                instance.resource_mut::<WeaponState>().unwrap().free_load = true;
            }),
        );
        let allow_shot = registry.commands.literal(ROOT, "allowshot");
        registry.commands.executes(
            allow_shot,
            CommandFn(|instance, _, _| {
                instance.resource_mut::<WeaponState>().unwrap().allow_shot = true;
            }),
        );
    }
    fn messages(packets: &[(K, Vec<u8>)]) -> Vec<String> {
        packets
            .iter()
            .filter_map(|(kind, body)| {
                if *kind != K::PlayClientboundSystemChat {
                    return None;
                }
                let (_, reader) = mc_proto::packets::split(
                    body,
                    ProtocolVersion::LATEST,
                    mc_proto::State::Play,
                    mc_proto::Direction::Clientbound,
                )
                .unwrap();
                Some(
                    mc_proto::packets::decode::<SystemChat>(reader, ProtocolVersion::LATEST)
                        .unwrap()
                        .content
                        .to_string(),
                )
            })
            .collect()
    }
    fn slot_matches(packets: &[(K, Vec<u8>)], slot: i16, expected: &[u8]) -> bool {
        packets.iter().any(|(kind, body)| {
            if *kind != K::PlayClientboundContainerSetSlot {
                return false;
            }
            let (_, mut reader) = mc_proto::packets::split(
                body,
                ProtocolVersion::LATEST,
                mc_proto::State::Play,
                mc_proto::Direction::Clientbound,
            )
            .unwrap();
            if reader.varint().unwrap() != 0 {
                return false;
            }
            reader.varint().unwrap();
            reader.i16().unwrap() == slot && reader.rest() == expected
        })
    }
    async fn use_item(client: &mut Client, pitch: f32) {
        client
            .send(&UseItem {
                hand: 0,
                sequence: 0,
                yaw: 0.0,
                pitch,
            })
            .await
            .unwrap();
    }
    let addr: SocketAddr = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let mut config = ServerConfig::dev(addr, data.clone(), false);
    let mut setup = Setup::dev();
    setup.profile.default_game_mode = 0;
    setup.install = install;
    setup.init = |instance| instance.insert_resource(WeaponState::default());
    config.instances = vec![("weapon-hooks".into(), setup)];
    common::start(config).await;
    let items = ItemTable::load(&data).unwrap();
    let protocol = ItemProtocol::new(
        &items,
        &mc_data::VersionData::load(&data, ProtocolVersion::LATEST.number()).unwrap(),
        ProtocolVersion::LATEST,
    );
    let mut a = Client::join(addr, "TkWeaponHooks", ProtocolVersion::LATEST)
        .await
        .unwrap();
    let mut expected_weapon = Vec::new();
    let mut expected_arrow = Vec::new();
    put_slot(
        &mut expected_weapon,
        protocol.encode(&weapon(&items)).as_ref(),
        a.version,
    );
    put_slot(
        &mut expected_arrow,
        protocol
            .encode(&ItemStack::new(items.get("arrow").unwrap(), 1))
            .as_ref(),
        a.version,
    );
    let mut baseline = Vec::new();
    for _ in 0..50 {
        baseline.extend(a.collect(Duration::from_millis(100)).await.unwrap());
        if slot_matches(&baseline, 36, &expected_weapon) && slot_matches(&baseline, 37, &expected_arrow) {
            break;
        }
    }
    assert!(
        slot_matches(&baseline, 36, &expected_weapon) && slot_matches(&baseline, 37, &expected_arrow),
        "join-hook inventory must be synchronized before testing cancellation"
    );
    use_item(&mut a, -90.0).await;
    let cancelled = a.collect(Duration::from_millis(850)).await.unwrap();
    assert!(
        messages(&cancelled)
            .iter()
            .any(|message| message.contains("load-cancel"))
    );
    assert!(
        !cancelled
            .iter()
            .any(|(kind, _)| *kind == K::PlayClientboundContainerSetSlot),
        "cancelled loading must not charge or consume ammunition"
    );
    a.send(&PlayerActionIn {
        action: DigAction::ReleaseUseItem,
        pos: mc_types::BlockPos::new(0, 0, 0),
        face: 0,
        sequence: 0,
    })
    .await
    .unwrap();
    a.command("allowload").await.unwrap();
    a.collect(Duration::from_millis(100)).await.unwrap();
    use_item(&mut a, -90.0).await;
    let loaded = a.collect(Duration::from_millis(850)).await.unwrap();
    assert!(
        messages(&loaded)
            .iter()
            .any(|message| message.contains("load-free"))
    );
    let arrow = ItemStack::new(items.get("arrow").unwrap(), 1).with(Comp::IntangibleProjectile);
    let charged = weapon(&items).with(Comp::ChargedProjectiles(vec![arrow; 3]));
    let mut expected = Vec::new();
    put_slot(&mut expected, protocol.encode(&charged).as_ref(), a.version);
    assert!(
        slot_matches(&loaded, 36, &expected),
        "free multishot must store three intangible stacks"
    );
    use_item(&mut a, -90.0).await;
    let fired = a.collect(Duration::from_millis(400)).await.unwrap();
    assert_eq!(
        messages(&fired)
            .iter()
            .filter(|message| message.contains("shoot-hook"))
            .count(),
        1,
        "cancelled first shot must stop the rest of the volley"
    );
    assert!(!fired.iter().any(|(kind, _)| *kind == K::PlayClientboundAddEntity));
    expected.clear();
    put_slot(
        &mut expected,
        protocol
            .encode(&weapon(&items).with(Comp::ChargedProjectiles(vec![])))
            .as_ref(),
        a.version,
    );
    assert!(
        slot_matches(&fired, 36, &expected),
        "cancelled shot clears charge but does not damage weapon"
    );
    a.command("allowshot").await.unwrap();
    use_item(&mut a, -90.0).await;
    a.collect(Duration::from_millis(850)).await.unwrap();
    use_item(&mut a, -90.0).await;
    let fired = a.collect(Duration::from_millis(300)).await.unwrap();
    let arrows: Vec<_> = fired
        .iter()
        .filter_map(|(kind, body)| {
            if *kind != K::PlayClientboundAddEntity {
                return None;
            }
            let (_, reader) = mc_proto::packets::split(
                body,
                a.version,
                mc_proto::State::Play,
                mc_proto::Direction::Clientbound,
            )
            .unwrap();
            Some(mc_proto::packets::decode::<AddEntity>(reader, a.version).unwrap())
        })
        .collect();
    assert_eq!(arrows.len(), 3, "allowing the shot must fire all three arrows");
    assert!(
        arrows
            .iter()
            .all(|arrow| arrow.velocity[0] == 0.0 && arrow.velocity[2] == 0.0 && arrow.velocity[1] > 0.9),
        "spawned entities must use the hook's vertical velocity"
    );
}
