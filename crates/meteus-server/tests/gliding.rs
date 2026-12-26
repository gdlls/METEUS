//! Fall-flying handshake, Paper cancellation, attachment metadata and boost state.
mod common;

use mc_proto::packets::{inventory::UseItem, play::*, split};
use mc_proto::{Direction, ProtocolVersion, State, ids::PacketKind as K};
use mc_text::Component;
use meteus_server::ServerConfig;
use meteus_sim::{
    commands::ROOT,
    hooks::{CommandFn, Registry, Setup},
    item::{Comp, ItemStack},
    menu::OFFHAND,
};
use meteus_testkit::Client;
use std::{
    net::{SocketAddr, TcpListener},
    path::PathBuf,
    time::Duration,
};

const T: Duration = Duration::from_secs(5);
struct FlightTest {
    cancel_glide: bool,
    cancel_boost: bool,
    free_boost: bool,
}

fn install(registry: &mut Registry) {
    registry.hooks.join.on(|instance, event| {
        if instance.player_name(event.player) != Some("TkGlider") {
            return;
        }
        let wing = ItemStack::new(instance.item_table().get("elytra").unwrap(), 1);
        let rockets = ItemStack::new(instance.item_table().get("firework_rocket").unwrap(), 2);
        let inventory = instance.inventory_mut(event.player).unwrap();
        inventory.items.fill(ItemStack::EMPTY);
        inventory.items[38] = wing;
        inventory.items[OFFHAND] = rockets;
    });
    registry.hooks.toggle_glide.on(|instance, event| {
        if event.gliding && instance.resource::<FlightTest>().unwrap().cancel_glide {
            event.cancelled = true;
            instance.send_message(event.player, &Component::text("glide-cancel"));
        }
    });
    registry.hooks.elytra_boost.on(|instance, event| {
        assert_eq!(event.hand, 1);
        assert_eq!(event.item.count, 2);
        let state = instance.resource::<FlightTest>().unwrap();
        event.cancelled = state.cancel_boost;
        event.consume = !state.free_boost;
        if event.cancelled {
            instance.send_message(event.player, &Component::text("boost-cancel"));
        }
    });
    for (name, handler) in [
        (
            "allowglide",
            CommandFn(|instance, player, _| {
                instance.resource_mut::<FlightTest>().unwrap().cancel_glide = false;
                instance.send_message(player, &Component::text("ready"));
            }),
        ),
        (
            "freeboost",
            CommandFn(|instance, player, _| {
                let state = instance.resource_mut::<FlightTest>().unwrap();
                state.cancel_boost = false;
                state.free_boost = true;
                instance.send_message(player, &Component::text("ready"));
            }),
        ),
        (
            "useboost",
            CommandFn(|instance, player, _| {
                instance.resource_mut::<FlightTest>().unwrap().free_boost = false;
                instance.send_message(player, &Component::text("ready"));
            }),
        ),
        (
            "checkboost",
            CommandFn(|instance, player, _| {
                assert!(instance.is_gliding(player));
                assert!(instance.velocity(player).unwrap()[2] > 0.5);
                assert_eq!(instance.inventory(player).unwrap().items[OFFHAND].count, 2);
                instance.send_message(player, &Component::text("ready"));
            }),
        ),
        (
            "checkused",
            CommandFn(|instance, player, _| {
                assert_eq!(instance.inventory(player).unwrap().items[OFFHAND].count, 1);
                instance.send_message(player, &Component::text("ready"));
            }),
        ),
        (
            "wearwing",
            CommandFn(|instance, player, _| {
                instance.inventory_mut(player).unwrap().items[38].set(Comp::Damage(430));
                instance.send_message(player, &Component::text("ready"));
            }),
        ),
        (
            "checkstopped",
            CommandFn(|instance, player, _| {
                assert!(!instance.is_gliding(player));
                assert!(matches!(
                    instance.inventory(player).unwrap().items[38].get(meteus_sim::item::CompKind::Damage),
                    Some(Comp::Damage(431))
                ));
                instance.send_message(player, &Component::text("ready"));
            }),
        ),
    ] {
        let node = registry.commands.literal(ROOT, name);
        registry.commands.executes(node, handler);
    }
}

async fn command(client: &mut Client, command: &str) {
    client.command(command).await.unwrap();
    let message = client.expect::<SystemChat>(T).await.unwrap();
    assert!(message.content.to_string().contains("ready"), "{message:?}");
}

async fn start(client: &mut Client) {
    client
        .send(&PlayerCommand {
            entity_id: client.entity_id,
            action: PlayerAction::StartFallFlying,
            data: 0,
        })
        .await
        .unwrap();
}

async fn boost(client: &mut Client, sequence: i32) {
    client
        .send(&UseItem {
            hand: 1,
            sequence,
            yaw: 0.0,
            pitch: 0.0,
        })
        .await
        .unwrap();
}

fn has_glide_flag(packets: &[(K, Vec<u8>)], version: ProtocolVersion, entity: i32, gliding: bool) -> bool {
    packets.iter().any(|(kind, body)| {
        if *kind != K::PlayClientboundSetEntityData {
            return false;
        }
        let (_, mut reader) = split(body, version, State::Play, Direction::Clientbound).unwrap();
        if reader.varint().unwrap() != entity {
            return false;
        }
        reader.u8().unwrap() == 0
            && reader.varint().unwrap() == 0
            && (reader.u8().unwrap() & 0x80 != 0) == gliding
    })
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn glider_cancel_boost_attach_consume_and_last_durability() {
    let addr: SocketAddr = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let mut config = ServerConfig::dev(addr, data, false);
    let mut setup = Setup::dev();
    setup.profile.default_game_mode = 0;
    setup.install = install;
    setup.init = |instance| {
        instance.insert_resource(FlightTest {
            cancel_glide: true,
            cancel_boost: true,
            free_boost: false,
        })
    };
    config.instances = vec![("flight".into(), setup)];
    common::start(config).await;
    let mut a = Client::join(addr, "TkGlider", ProtocolVersion::LATEST)
        .await
        .unwrap();
    let mut b = Client::join(addr, "TkFlightWatch", ProtocolVersion::V765)
        .await
        .unwrap();
    a.collect(Duration::from_millis(400)).await.unwrap();
    b.collect(Duration::from_millis(400)).await.unwrap();
    let origin = a.position;
    a.send(&MovePlayerPosRot(MovePlayer {
        pos: Some([origin[0], origin[1] + 5.0, origin[2]]),
        rot: Some((0.0, 0.0)),
        on_ground: false,
        horizontal_collision: false,
    }))
    .await
    .unwrap();
    start(&mut a).await;
    assert!(
        a.expect::<SystemChat>(T)
            .await
            .unwrap()
            .content
            .to_string()
            .contains("glide-cancel")
    );
    let packets = a.collect(Duration::from_millis(100)).await.unwrap();
    assert!(has_glide_flag(&packets, a.version, a.entity_id, false));
    command(&mut a, "allowglide").await;
    start(&mut a).await;
    let packets = a.collect(Duration::from_millis(100)).await.unwrap();
    assert!(has_glide_flag(&packets, a.version, a.entity_id, true));
    let legacy = b.collect(Duration::from_millis(100)).await.unwrap();
    assert!(has_glide_flag(&legacy, b.version, a.entity_id, true));

    boost(&mut a, 1).await;
    assert!(
        a.expect::<SystemChat>(T)
            .await
            .unwrap()
            .content
            .to_string()
            .contains("boost-cancel")
    );
    let cancelled = a.collect(Duration::from_millis(100)).await.unwrap();
    assert!(
        !cancelled
            .iter()
            .any(|(kind, _)| *kind == K::PlayClientboundAddEntity)
    );
    command(&mut a, "freeboost").await;
    boost(&mut a, 2).await;
    let rocket = a.expect::<AddEntity>(T).await.unwrap();
    let packets = a.collect(Duration::from_millis(200)).await.unwrap();
    // Item is followed by attachment index 9, OptionalInt serializer 19, player id+1.
    let mut attachment = vec![9, 19];
    mc_proto::buf::Writer::put_varint(&mut attachment, a.entity_id + 1);
    assert!(
        packets
            .iter()
            .any(|(kind, body)| *kind == K::PlayClientboundSetEntityData && {
                let (_, mut reader) = split(body, a.version, State::Play, Direction::Clientbound).unwrap();
                reader.varint().unwrap() == rocket.id
                    && reader
                        .rest()
                        .windows(attachment.len())
                        .any(|part| part == attachment)
            })
    );
    command(&mut a, "checkboost").await;
    command(&mut a, "useboost").await;
    boost(&mut a, 3).await;
    a.expect::<AddEntity>(T).await.unwrap();
    command(&mut a, "checkused").await;
    command(&mut a, "wearwing").await;
    let packets = a.collect(Duration::from_millis(1200)).await.unwrap();
    assert!(has_glide_flag(&packets, a.version, a.entity_id, false));
    command(&mut a, "checkstopped").await;
}
