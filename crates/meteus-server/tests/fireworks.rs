//! Crossbow rockets: their item metadata, explosion visibility, radial damage and hook.
mod common;

use mc_data::{VersionData, items::ItemTable};
use mc_proto::packets::combat::EntityEvent;
use mc_proto::packets::inventory::{UseItem, UseItemOn, put_slot};
use mc_proto::packets::play::*;
use mc_proto::packets::{decode, encode_to_vec, split};
use mc_proto::{Direction, ProtocolVersion, State, ids::PacketKind as K};
use mc_text::Component;
use mc_types::BlockPos;
use meteus_server::ServerConfig;
use meteus_sim::{
    commands::ROOT,
    hooks::{CommandFn, Registry, Setup},
    item::{Comp, FireworkExplosion, FireworkShape, Fireworks, ItemProtocol, ItemStack},
    menu::OFFHAND,
};
use meteus_testkit::Client;
use std::{
    net::{SocketAddr, TcpListener},
    path::PathBuf,
    time::Duration,
};

const T: Duration = Duration::from_secs(5);
#[derive(Default)]
struct CancelRocket(bool);

fn rocket(items: &ItemTable) -> ItemStack {
    ItemStack::new(items.get("firework_rocket").unwrap(), 1).with(Comp::Fireworks(
        Fireworks::new(
            1,
            vec![FireworkExplosion {
                shape: FireworkShape::Burst,
                colors: vec![0xFF0000],
                ..FireworkExplosion::default()
            }],
        )
        .unwrap(),
    ))
}

fn crossbow(items: &ItemTable) -> ItemStack {
    ItemStack::new(items.get("crossbow").unwrap(), 1)
        .with(Comp::Enchantments(vec![("minecraft:quick_charge".into(), 3)]))
}

fn install(registry: &mut Registry) {
    registry.hooks.join.on(|instance, event| {
        if instance.player_name(event.player) == Some("TkFirework") {
            let bow = crossbow(instance.item_table());
            let ammo = rocket(instance.item_table());
            let inventory = instance.inventory_mut(event.player).unwrap();
            inventory.items[0] = bow;
            inventory.items[OFFHAND] = ammo;
        } else if instance.player_name(event.player) == Some("TkShadow") {
            let origin = instance.position(event.player).unwrap();
            let stone = instance.block_table().state("minecraft:stone", &[]).unwrap();
            for y in 0..4 {
                for z in 6..=10 {
                    instance.place(
                        BlockPos::new(
                            origin[0].floor() as i32 + 1,
                            origin[1].floor() as i32 + y,
                            origin[2].floor() as i32 + z,
                        ),
                        stone,
                    );
                }
            }
        }
    });
    registry.hooks.firework_explode.on(|instance, event| {
        if instance.resource::<CancelRocket>().unwrap().0 {
            event.cancelled = true;
            if let Some(player) = event.owner {
                instance.send_message(player, &Component::text("rocket-cancel"));
            }
        }
    });
    let cancel = registry.commands.literal(ROOT, "cancelrocket");
    registry.commands.executes(
        cancel,
        CommandFn(|instance, player, _| {
            instance.resource_mut::<CancelRocket>().unwrap().0 = true;
            let ammo = rocket(instance.item_table());
            instance.inventory_mut(player).unwrap().items[0].set(Comp::ChargedProjectiles(vec![ammo]));
        }),
    );
}

async fn use_item(client: &mut Client) {
    client
        .send(&UseItem {
            hand: 0,
            sequence: 0,
            yaw: 0.0,
            pitch: 0.0,
        })
        .await
        .unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn crossbow_rocket_sends_metadata_damages_visible_players_and_honors_cancellation() {
    let addr: SocketAddr = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let mut config = ServerConfig::dev(addr, data.clone(), false);
    let mut setup = Setup::dev();
    setup.profile.default_game_mode = 0;
    setup.install = install;
    setup.init = |instance| instance.insert_resource(CancelRocket::default());
    config.instances = vec![("rockets".into(), setup)];
    common::start(config).await;
    let mut a = Client::join(addr, "TkFirework", ProtocolVersion::LATEST)
        .await
        .unwrap();
    let mut b = Client::join(addr, "TkBlast", ProtocolVersion::V765)
        .await
        .unwrap();
    let mut c = Client::join(addr, "TkShadow", ProtocolVersion::LATEST)
        .await
        .unwrap();
    for client in [&mut a, &mut b, &mut c] {
        client.collect(Duration::from_millis(300)).await.unwrap();
    }
    let origin = a.position;
    for (client, x) in [(&mut b, 0.0), (&mut c, 3.0)] {
        client
            .send(&MovePlayerPos(MovePlayer {
                pos: Some([origin[0] + x, origin[1], origin[2] + 8.0]),
                rot: None,
                on_ground: true,
                horizontal_collision: false,
            }))
            .await
            .unwrap();
        client.collect(Duration::from_millis(200)).await.unwrap();
    }
    a.collect(Duration::from_millis(100)).await.unwrap();
    use_item(&mut a).await;
    let loaded = a.collect(Duration::from_millis(850)).await.unwrap();
    assert!(
        loaded.iter().any(|(kind, body)| {
            if *kind != K::PlayClientboundContainerSetSlot {
                return false;
            }
            let (_, mut reader) = split(body, a.version, State::Play, Direction::Clientbound).unwrap();
            if reader.varint().unwrap() != 0 {
                return false;
            }
            reader.varint().unwrap();
            reader.i16().unwrap() == 45 && reader.rest() == [0]
        }),
        "loading consumes the held rocket"
    );
    use_item(&mut a).await;
    let spawn = b.expect::<AddEntity>(T).await.unwrap();
    let legacy = VersionData::load(&data, b.version.number()).unwrap();
    assert_eq!(
        spawn.entity_type,
        legacy
            .static_id("minecraft:entity_type", "minecraft:firework_rocket")
            .unwrap()
    );
    let speed = spawn
        .velocity
        .iter()
        .map(|value| value * value)
        .sum::<f64>()
        .sqrt();
    assert!((1.55..1.65).contains(&speed), "crossbow rocket speed {speed}");
    assert!((spawn.pos[1] - origin[1] - 1.47).abs() < 1e-5);
    let explosion = b.expect::<EntityEvent>(T).await.unwrap();
    assert_eq!((explosion.entity_id, explosion.event), (spawn.id, 17));
    let health = b.expect::<SetHealth>(T).await.unwrap().health;
    assert!(
        (10.0..20.0).contains(&health),
        "visible player receives rocket radial damage: {health}"
    );
    let shadow = c.collect(Duration::from_millis(500)).await.unwrap();
    assert!(
        !shadow.iter().any(|(kind, body)| {
            if *kind != K::PlayClientboundSetHealth {
                return false;
            }
            let (_, reader) = split(body, c.version, State::Play, Direction::Clientbound).unwrap();
            decode::<SetHealth>(reader, c.version).unwrap().health < 20.0
        }),
        "both body sample rays are blocked by the stone wall"
    );
    let packets = a.collect(Duration::from_millis(100)).await.unwrap();
    let items = ItemTable::load(&data).unwrap();
    let protocol = ItemProtocol::new(
        &items,
        &VersionData::load(&data, a.version.number()).unwrap(),
        a.version,
    );
    let mut item = Vec::new();
    put_slot(&mut item, protocol.encode(&rocket(&items)).as_ref(), a.version);
    let metadata = encode_to_vec(
        &SetEntityData {
            entity_id: spawn.id,
            entries: vec![
                DataEntry {
                    index: 8,
                    serializer: 7,
                    value: DataValue::Raw(item),
                },
                DataEntry {
                    index: 10,
                    serializer: 8,
                    value: DataValue::Bool(true),
                },
            ],
        },
        a.version,
    )
    .unwrap();
    assert!(
        packets
            .iter()
            .any(|(kind, body)| *kind == K::PlayClientboundSetEntityData && *body == metadata)
    );
    let mut expected_bow = Vec::new();
    let bow = crossbow(&items)
        .with(Comp::ChargedProjectiles(vec![]))
        .with(Comp::Damage(3));
    put_slot(&mut expected_bow, protocol.encode(&bow).as_ref(), a.version);
    assert!(
        packets.iter().any(|(kind, body)| {
            if *kind != K::PlayClientboundContainerSetSlot {
                return false;
            }
            let (_, mut reader) = split(body, a.version, State::Play, Direction::Clientbound).unwrap();
            if reader.varint().unwrap() != 0 {
                return false;
            }
            reader.varint().unwrap();
            reader.i16().unwrap() == 36 && reader.rest() == expected_bow
        }),
        "a rocket shot costs three durability and empties the charge"
    );
    assert!(
        !packets.iter().any(|(kind, _)| *kind == K::PlayClientboundExplode),
        "rockets do not run a block explosion"
    );

    a.command("cancelrocket").await.unwrap();
    a.collect(Duration::from_millis(200)).await.unwrap();
    use_item(&mut a).await;
    // First cancelled hit and then the expired lifetime must both call the hook:
    // Paper keeps a cancelled rocket alive instead of discarding it.
    for _ in 0..2 {
        assert!(
            a.expect::<SystemChat>(T)
                .await
                .unwrap()
                .content
                .to_string()
                .contains("rocket-cancel")
        );
    }
    let second = b.expect::<AddEntity>(T).await.unwrap();
    let cancelled = b.collect(Duration::from_millis(100)).await.unwrap();
    assert!(
        !cancelled.iter().any(|(kind, body)| {
            let (_, reader) = split(body, b.version, State::Play, Direction::Clientbound).unwrap();
            if *kind == K::PlayClientboundEntityEvent {
                let event = decode::<EntityEvent>(reader, b.version).unwrap();
                event.entity_id == second.id && event.event == 17
            } else if *kind == K::PlayClientboundSetHealth {
                decode::<SetHealth>(reader, b.version).unwrap().health < health
            } else {
                false
            }
        }),
        "cancelled rockets send no explosion event or damage"
    );
}

#[derive(Default)]
struct ManualLaunch(u8, bool);

fn install_manual(registry: &mut Registry) {
    registry.hooks.join.on(|instance, event| {
        let item = ItemStack::new(instance.item_table().get("firework_rocket").unwrap(), 3);
        let inventory = instance.inventory_mut(event.player).unwrap();
        inventory.items.fill(ItemStack::EMPTY);
        inventory.items[OFFHAND] = item;
        let pos = instance.position(event.player).unwrap();
        let stone = instance.block_table().state("minecraft:stone", &[]).unwrap();
        instance.place(
            BlockPos::new(
                pos[0].floor() as i32 + 1,
                pos[1].floor() as i32,
                pos[2].floor() as i32 + 1,
            ),
            stone,
        );
    });
    registry.hooks.player_launch_projectile.on(|instance, event| {
        assert_eq!(event.hand, 1);
        assert_eq!(event.item.count, 3);
        assert_eq!(event.velocity[1], 0.05);
        assert!(event.velocity[0].abs() < 0.002297 && event.velocity[2].abs() < 0.002297);
        match instance.resource::<ManualLaunch>().unwrap().0 {
            0 => event.cancelled = true,
            1 => event.consume = false,
            _ => {}
        }
        instance.resource_mut::<ManualLaunch>().unwrap().1 = !event.cancelled;
        event.velocity = [0.0, 0.2, 0.0];
    });
    registry.hooks.projectile_launch.on(|instance, event| {
        assert_eq!(event.entity_type, "minecraft:firework_rocket");
        assert!(
            instance.resource::<ManualLaunch>().unwrap().1,
            "item event must run first"
        );
        instance.resource_mut::<ManualLaunch>().unwrap().1 = false;
        assert_eq!(event.velocity, [0.0, 0.2, 0.0]);
        if instance.resource::<ManualLaunch>().unwrap().0 == 3 {
            event.cancelled = true;
            instance.send_message(event.owner.unwrap(), &Component::text("launch-cancel"));
        }
        event.velocity[1] = 0.3;
    });
    for (name, mode) in [("freerocket", 1), ("consumerocket", 2), ("cancelspawn", 3)] {
        let node = registry.commands.literal(ROOT, name);
        let handler = if mode == 1 {
            CommandFn(|instance, _, _| instance.resource_mut::<ManualLaunch>().unwrap().0 = 1)
        } else if mode == 2 {
            CommandFn(|instance, _, _| instance.resource_mut::<ManualLaunch>().unwrap().0 = 2)
        } else {
            CommandFn(|instance, _, _| instance.resource_mut::<ManualLaunch>().unwrap().0 = 3)
        };
        registry.commands.executes(node, handler);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn block_rocket_uses_face_offset_offhand_and_launch_consumption_event() {
    let addr: SocketAddr = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let mut config = ServerConfig::dev(addr, data.clone(), false);
    let mut setup = Setup::dev();
    setup.profile.default_game_mode = 0;
    setup.install = install_manual;
    setup.init = |instance| instance.insert_resource(ManualLaunch::default());
    config.instances = vec![("manual".into(), setup)];
    common::start(config).await;
    let mut client = Client::join(addr, "TkManualRocket", ProtocolVersion::LATEST)
        .await
        .unwrap();
    client.collect(Duration::from_millis(400)).await.unwrap();
    let pos = BlockPos::new(
        client.position[0].floor() as i32 + 1,
        client.position[1].floor() as i32,
        client.position[2].floor() as i32 + 1,
    );
    let click = UseItemOn {
        hand: 1,
        pos,
        face: 5,
        cursor: [1.0, 0.5, 0.5],
        inside: false,
        world_border_hit: false,
        sequence: 1,
    };
    client.send(&click).await.unwrap();
    let cancelled = client.collect(Duration::from_millis(200)).await.unwrap();
    assert!(
        !cancelled
            .iter()
            .any(|(kind, _)| *kind == K::PlayClientboundAddEntity)
    );

    client.command("cancelspawn").await.unwrap();
    client.send(&UseItemOn { sequence: 2, ..click }).await.unwrap();
    assert!(
        client
            .expect::<SystemChat>(T)
            .await
            .unwrap()
            .content
            .to_string()
            .contains("launch-cancel")
    );
    let cancelled = client.collect(Duration::from_millis(100)).await.unwrap();
    assert!(
        !cancelled
            .iter()
            .any(|(kind, _)| *kind == K::PlayClientboundAddEntity)
    );

    client.command("freerocket").await.unwrap();
    client.send(&UseItemOn { sequence: 3, ..click }).await.unwrap();
    let spawn = client.expect::<AddEntity>(T).await.unwrap();
    assert_eq!(
        spawn.pos,
        [pos.x as f64 + 1.15, pos.y as f64 + 0.5, pos.z as f64 + 0.5]
    );
    assert!(spawn.velocity[0].abs() < 0.001 && spawn.velocity[2].abs() < 0.001);
    assert!((spawn.velocity[1] - 0.3).abs() < 0.001);
    let packets = client.collect(Duration::from_millis(200)).await.unwrap();
    let items = ItemTable::load(&data).unwrap();
    let version_data = VersionData::load(&data, client.version.number()).unwrap();
    let protocol = ItemProtocol::new(&items, &version_data, client.version);
    let item = ItemStack::new(items.get("firework_rocket").unwrap(), 3);
    let mut encoded_item = Vec::new();
    put_slot(&mut encoded_item, protocol.encode(&item).as_ref(), client.version);
    assert!(
        packets.iter().any(|(kind, body)| {
            if *kind != K::PlayClientboundContainerSetContent {
                return false;
            }
            let (_, mut reader) = split(body, client.version, State::Play, Direction::Clientbound).unwrap();
            if reader.varint().unwrap() != 0 {
                return false;
            }
            reader.varint().unwrap();
            assert_eq!(reader.varint().unwrap(), 46);
            let mut expected = vec![0; 45];
            expected.extend_from_slice(&encoded_item);
            expected.push(0);
            reader.rest() == expected
        }),
        "a free launch forces the active menu back to the full original stack"
    );
    let metadata = encode_to_vec(
        &SetEntityData {
            entity_id: spawn.id,
            entries: vec![
                DataEntry {
                    index: 8,
                    serializer: 7,
                    value: DataValue::Raw(encoded_item),
                },
                DataEntry {
                    index: 10,
                    serializer: 8,
                    value: DataValue::Bool(false),
                },
            ],
        },
        client.version,
    )
    .unwrap();
    assert!(
        packets
            .iter()
            .any(|(kind, body)| *kind == K::PlayClientboundSetEntityData && *body == metadata)
    );

    client.command("consumerocket").await.unwrap();
    client.send(&UseItemOn { sequence: 4, ..click }).await.unwrap();
    client.expect::<AddEntity>(T).await.unwrap();
    let packets = client.collect(Duration::from_millis(200)).await.unwrap();
    let mut remaining = Vec::new();
    put_slot(
        &mut remaining,
        protocol.encode(&item.copy_with_count(2)).as_ref(),
        client.version,
    );
    assert!(
        packets.iter().any(|(kind, body)| {
            if *kind != K::PlayClientboundContainerSetSlot {
                return false;
            }
            let (_, mut reader) = split(body, client.version, State::Play, Direction::Clientbound).unwrap();
            if reader.varint().unwrap() != 0 {
                return false;
            }
            reader.varint().unwrap();
            reader.i16().unwrap() == 45 && reader.rest() == remaining
        }),
        "only an accepted consuming launch removes one offhand rocket"
    );
}
