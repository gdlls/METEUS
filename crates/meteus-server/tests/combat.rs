//! P4: melee combat end to end: damage, invulnerability frames, vanilla knockback on the
//! ground, death and respawn.

mod common;

use mc_proto::ProtocolVersion;
use mc_proto::packets::combat::*;
use mc_proto::packets::inventory::UseItem;
use mc_proto::packets::play::*;
use meteus_server::ServerConfig;
use meteus_testkit::Client;
use std::net::{SocketAddr, TcpListener};
use std::path::PathBuf;
use std::time::Duration;

const T: Duration = Duration::from_secs(5);

async fn start() -> SocketAddr {
    let addr: SocketAddr = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
    common::start(ServerConfig::dev(addr, data, false)).await;
    addr
}

async fn hit(attacker: &mut Client, victim_id: i32) {
    attacker
        .send(&InteractEntity {
            entity_id: victim_id,
            action: InteractAction::Attack,
            sneaking: false,
        })
        .await
        .unwrap();
}

/// Waits for the next health update.
async fn health(c: &mut Client) -> f32 {
    c.expect::<SetHealth>(T).await.unwrap().health
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn melee_damage_knockback_death_respawn() {
    let addr = start().await;
    let mut victim = Client::join(addr, "TkVictim", ProtocolVersion::LATEST)
        .await
        .unwrap();
    let mut attacker = Client::join(addr, "TkAttacker", ProtocolVersion::V765)
        .await
        .unwrap();
    assert_eq!(health(&mut victim).await, 20.0);
    victim.collect(Duration::from_millis(500)).await.unwrap();
    attacker.collect(Duration::from_millis(500)).await.unwrap();

    // A punch at full strength: 1 damage, the vanilla 0.3608 lift on the ground.
    hit(&mut attacker, victim.entity_id).await;
    let motion = victim.expect::<SetEntityMotion>(T).await.unwrap();
    assert_eq!(motion.id, victim.entity_id);
    assert!(
        (motion.velocity[1] - 0.3608).abs() < 0.01,
        "vertical knockback {:?}",
        motion.velocity
    );
    let horizontal = (motion.velocity[0].powi(2) + motion.velocity[2].powi(2)).sqrt();
    assert!(
        (horizontal - 0.4).abs() < 0.02,
        "horizontal knockback {horizontal}"
    );
    assert_eq!(health(&mut victim).await, 19.0);
    let dmg = attacker.expect::<DamageEvent>(T).await.unwrap();
    assert_eq!(dmg.entity_id, victim.entity_id);

    // Within the invulnerability frames an equal hit does nothing.
    hit(&mut attacker, victim.entity_id).await;
    let got = victim.collect(Duration::from_millis(250)).await.unwrap();
    assert!(
        !got.iter()
            .any(|(k, _)| *k == mc_proto::ids::PacketKind::PlayClientboundSetHealth),
        "no damage in frames"
    );

    // Diamond sword (7 damage) after the cooldown: three hits kill (19 -> 12 -> 5 -> dead).
    attacker.command("give diamond_sword").await.unwrap();
    for _ in 0..3 {
        tokio::time::sleep(Duration::from_millis(700)).await;
        hit(&mut attacker, victim.entity_id).await;
    }
    let kill = victim.expect::<PlayerCombatKill>(T).await.unwrap();
    assert_eq!(kill.player_id, victim.entity_id);
    assert!(
        kill.message.to_string().contains("death.attack.player"),
        "{}",
        kill.message
    );

    victim.send(&ClientCommand(0)).await.unwrap();
    victim.expect::<Respawn>(T).await.unwrap();
    assert_eq!(health(&mut victim).await, 20.0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn totem_prevents_death_and_applies_vanilla_effects() {
    let addr = start().await;
    let mut victim = Client::join(addr, "TkTotem", ProtocolVersion::LATEST)
        .await
        .unwrap();
    let mut attacker = Client::join(addr, "TkTotemHit", ProtocolVersion::LATEST)
        .await
        .unwrap();
    victim.collect(Duration::from_millis(400)).await.unwrap();
    attacker.collect(Duration::from_millis(400)).await.unwrap();
    victim.command("gamemode survival").await.unwrap();
    victim.command("give totem_of_undying").await.unwrap();
    attacker.command("give diamond_sword").await.unwrap();
    victim.collect(Duration::from_millis(300)).await.unwrap();
    attacker.collect(Duration::from_millis(300)).await.unwrap();

    // Three fully charged diamond-sword hits would kill a 20-health player.
    for _ in 0..3 {
        tokio::time::sleep(Duration::from_millis(700)).await;
        hit(&mut attacker, victim.entity_id).await;
    }
    let protected = victim.expect::<EntityEvent>(T).await.unwrap();
    assert_eq!(protected.entity_id, victim.entity_id);
    assert_eq!(protected.event, 35, "totem animation");
    let hp = health(&mut victim).await;
    assert!(
        hp > 0.0 && hp <= 2.0,
        "totem health after the first regeneration tick: {hp}"
    );
}

/// Using an item in the main hand: starts with `use_item`, the server finishes it.
async fn use_item(c: &mut Client) {
    use_item_rot(c, 0.0, 0.0).await;
}

async fn use_item_rot(c: &mut Client, yaw: f32, pitch: f32) {
    c.send(&UseItem {
        hand: 0,
        sequence: 1,
        yaw,
        pitch,
    })
    .await
    .unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn eating_potions_effects_and_shields() {
    use mc_proto::ids::PacketKind as K;
    let addr = start().await;
    let mut a = Client::join(addr, "TkEater", ProtocolVersion::LATEST)
        .await
        .unwrap();
    a.collect(Duration::from_millis(400)).await.unwrap();

    // Golden apple (can always be eaten): regeneration II + absorption after 32 ticks.
    a.command("give golden_apple 2").await.unwrap();
    a.collect(Duration::from_millis(200)).await.unwrap();
    use_item(&mut a).await;
    let got = a.collect(Duration::from_millis(2200)).await.unwrap();
    let effects: Vec<UpdateMobEffect> = got
        .iter()
        .filter(|(k, _)| *k == K::PlayClientboundUpdateMobEffect)
        .map(|(_, b)| {
            let (_, r) = mc_proto::packets::split(
                b,
                a.version,
                mc_proto::State::Play,
                mc_proto::Direction::Clientbound,
            )
            .unwrap();
            mc_proto::packets::decode::<UpdateMobEffect>(r, a.version).unwrap()
        })
        .collect();
    assert_eq!(
        effects.len(),
        2,
        "regeneration and absorption: {effects:?} kinds {:?}",
        got.iter().map(|(k, _)| *k).collect::<Vec<_>>()
    );
    assert!(
        effects.iter().any(|e| e.amplifier == 1 && e.duration == 100),
        "regeneration II for 5 s"
    );
    assert!(
        got.iter().any(|(k, _)| *k == K::PlayClientboundSetEntityData),
        "absorption hearts"
    );
    assert!(
        got.iter().any(|(k, _)| *k == K::PlayClientboundContainerSetSlot),
        "one apple eaten"
    );

    // A swiftness potion: speed in the movement attribute, a glass bottle left behind.
    a.command("devpotion swiftness").await.unwrap();
    a.collect(Duration::from_millis(200)).await.unwrap();
    a.send(&mc_proto::packets::inventory::SetCarriedItemIn(1))
        .await
        .unwrap();
    use_item(&mut a).await;
    let got = a.collect(Duration::from_millis(2200)).await.unwrap();
    assert!(
        got.iter().any(|(k, _)| *k == K::PlayClientboundUpdateMobEffect),
        "speed applied"
    );
    assert!(
        got.iter().any(|(k, _)| *k == K::PlayClientboundUpdateAttributes),
        "movement speed attribute"
    );

    // Shield: raised and facing the attacker, a hit does no damage; an axe disables it.
    let mut b = Client::join(addr, "TkShieldHit", ProtocolVersion::LATEST)
        .await
        .unwrap();
    b.collect(Duration::from_millis(300)).await.unwrap();
    a.command("give shield").await.unwrap();
    a.send(&mc_proto::packets::inventory::SetCarriedItemIn(2))
        .await
        .unwrap();
    a.send(&MovePlayerRot(MovePlayer {
        pos: None,
        rot: Some((0.0, 0.0)),
        on_ground: true,
        horizontal_collision: false,
    }))
    .await
    .unwrap();
    let p = b.position;
    b.send(&MovePlayerPos(MovePlayer {
        pos: Some([p[0], p[1], p[2] + 2.0]),
        rot: None,
        on_ground: true,
        horizontal_collision: false,
    }))
    .await
    .unwrap();
    a.collect(Duration::from_millis(300)).await.unwrap();
    use_item(&mut a).await;
    a.collect(Duration::from_millis(400)).await.unwrap(); // past the 5-tick block delay
    b.send(&InteractEntity {
        entity_id: a.entity_id,
        action: InteractAction::Attack,
        sneaking: false,
    })
    .await
    .unwrap();
    let got = a.collect(Duration::from_millis(400)).await.unwrap();
    assert!(
        !got.iter().any(|(k, _)| *k == K::PlayClientboundSetHealth),
        "blocked: no damage"
    );
    // The attacker is pushed back by the shield.
    let mut pushed = false;
    for _ in 0..4 {
        if b.expect::<SetEntityMotion>(T).await.unwrap().id == b.entity_id {
            pushed = true;
            break;
        }
    }
    assert!(pushed, "the attacker gets pushed back");

    b.command("give diamond_axe").await.unwrap();
    b.collect(Duration::from_millis(1200)).await.unwrap();
    b.send(&InteractEntity {
        entity_id: a.entity_id,
        action: InteractAction::Attack,
        sneaking: false,
    })
    .await
    .unwrap();
    let cd = a.expect::<Cooldown>(T).await.unwrap();
    assert_eq!((cd.group.as_str(), cd.ticks), ("minecraft:shield", 100));
}

async fn face(c: &mut Client, yaw: f32, pitch: f32) {
    c.send(&MovePlayerRot(MovePlayer {
        pos: None,
        rot: Some((yaw, pitch)),
        on_ground: true,
        horizontal_collision: false,
    }))
    .await
    .unwrap();
}

async fn select(c: &mut Client, slot: i16) {
    c.send(&mc_proto::packets::inventory::SetCarriedItemIn(slot))
        .await
        .unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn crossbow_loads_without_firing_and_retains_charge_across_slot_changes() {
    use mc_proto::ids::PacketKind as K;
    use mc_proto::packets::inventory::{DigAction, PlayerActionIn};
    let addr = start().await;
    let mut a = Client::join(addr, "TkCrossbow", ProtocolVersion::LATEST)
        .await
        .unwrap();
    let mut b = Client::join(addr, "TkCrossTarget", ProtocolVersion::V765)
        .await
        .unwrap();
    a.collect(Duration::from_millis(400)).await.unwrap();
    b.collect(Duration::from_millis(400)).await.unwrap();
    a.command("gamemode survival").await.unwrap();
    a.command("give crossbow").await.unwrap();
    a.command("give arrow 2").await.unwrap();
    a.collect(Duration::from_millis(300)).await.unwrap();
    let p = b.position;
    b.send(&MovePlayerPos(MovePlayer {
        pos: Some([p[0], p[1], p[2] + 4.0]),
        rot: None,
        on_ground: true,
        horizontal_collision: false,
    }))
    .await
    .unwrap();
    select(&mut a, 0).await;
    use_item(&mut a).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    a.send(&PlayerActionIn {
        action: DigAction::ReleaseUseItem,
        pos: mc_types::BlockPos::new(0, 0, 0),
        face: 0,
        sequence: 0,
    })
    .await
    .unwrap();
    assert!(
        !a.collect(Duration::from_millis(200))
            .await
            .unwrap()
            .iter()
            .any(|(kind, _)| *kind == K::PlayClientboundAddEntity)
    );
    use_item(&mut a).await;
    let loading = a.collect(Duration::from_millis(1600)).await.unwrap();
    assert!(
        !loading
            .iter()
            .any(|(kind, _)| *kind == K::PlayClientboundAddEntity),
        "loading must not shoot"
    );
    assert!(
        loading
            .iter()
            .any(|(kind, _)| *kind == K::PlayClientboundContainerSetSlot),
        "charged item synchronized"
    );
    select(&mut a, 1).await;
    a.collect(Duration::from_millis(150)).await.unwrap();
    select(&mut a, 0).await;
    use_item(&mut a).await;
    let mut hp = 20.0;
    for _ in 0..5 {
        hp = b.expect::<SetHealth>(T).await.unwrap().health;
        if hp < 20.0 {
            break;
        }
    }
    assert!(hp <= 13.0, "charged arrow damage: {hp}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn quick_charge_multishot_loads_one_arrow_and_shoots_three() {
    use mc_proto::ids::PacketKind as K;
    use meteus_sim::item::{Comp, ItemStack};
    let addr: SocketAddr = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let mut config = ServerConfig::dev(addr, data, false);
    let mut setup = meteus_sim::hooks::Setup::dev();
    setup.profile.default_game_mode = 0;
    setup.install = |registry| {
        registry.hooks.join.on(|instance, event| {
            let crossbow = instance.item_table().get("crossbow").unwrap();
            let arrow = instance.item_table().get("arrow").unwrap();
            let inv = instance.inventory_mut(event.player).unwrap();
            inv.items[0] = ItemStack::new(crossbow, 1).with(Comp::Enchantments(vec![
                ("minecraft:quick_charge".into(), 3),
                ("minecraft:multishot".into(), 1),
            ]));
            inv.items[1] = ItemStack::new(arrow, 2);
        });
    };
    config.instances = vec![("crossbows".into(), setup)];
    common::start(config).await;
    let mut a = Client::join(addr, "TkMulti", ProtocolVersion::LATEST)
        .await
        .unwrap();
    a.collect(Duration::from_millis(400)).await.unwrap();
    use_item_rot(&mut a, 0.0, -40.0).await;
    a.collect(Duration::from_millis(850)).await.unwrap();
    use_item_rot(&mut a, 0.0, -40.0).await;
    let packets = a.collect(Duration::from_millis(400)).await.unwrap();
    let arrows: Vec<_> = packets
        .iter()
        .filter(|(kind, _)| *kind == K::PlayClientboundAddEntity)
        .collect();
    assert_eq!(
        arrows.len(),
        3,
        "quick charge III must be loaded by 850ms, multishot must fire three"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn piercing_arrow_bypasses_shield_hits_two_and_stops_before_third() {
    use mc_proto::ids::PacketKind as K;
    use meteus_sim::item::{Comp, ItemStack};
    let addr: SocketAddr = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let mut config = ServerConfig::dev(addr, data, false);
    let mut setup = meteus_sim::hooks::Setup::dev();
    setup.profile.default_game_mode = 0;
    setup.install = |registry| {
        registry.hooks.join.on(|instance, event| {
            let name = instance.player_name(event.player).unwrap().to_owned();
            let item = if name == "TkPierce" {
                ItemStack::new(instance.item_table().get("crossbow").unwrap(), 1)
                    .with(Comp::Enchantments(vec![("minecraft:piercing".into(), 1)]))
                    .with(Comp::ChargedProjectiles(vec![ItemStack::new(
                        instance.item_table().get("arrow").unwrap(),
                        1,
                    )]))
            } else if name == "TkShield" {
                ItemStack::new(instance.item_table().get("shield").unwrap(), 1)
            } else {
                return;
            };
            instance.inventory_mut(event.player).unwrap().items[0] = item;
        });
    };
    config.instances = vec![("piercing".into(), setup)];
    common::start(config).await;
    let mut a = Client::join(addr, "TkPierce", ProtocolVersion::LATEST)
        .await
        .unwrap();
    let mut b = Client::join(addr, "TkShield", ProtocolVersion::V765)
        .await
        .unwrap();
    let mut c = Client::join(addr, "TkSecond", ProtocolVersion::LATEST)
        .await
        .unwrap();
    let mut d = Client::join(addr, "TkThird", ProtocolVersion::LATEST)
        .await
        .unwrap();
    a.collect(Duration::from_millis(250)).await.unwrap();
    b.collect(Duration::from_millis(250)).await.unwrap();
    c.collect(Duration::from_millis(250)).await.unwrap();
    d.collect(Duration::from_millis(250)).await.unwrap();
    let origin = a.position;
    // Leave several flight ticks before the first impact so the viewer can observe the
    // arrow's initial metadata even when multiple impact ticks run in one host wakeup.
    for (client, distance) in [(&mut b, 8.0), (&mut c, 9.0), (&mut d, 11.0)] {
        client
            .send(&MovePlayerPosRot(MovePlayer {
                pos: Some([origin[0], origin[1], origin[2] + distance]),
                rot: Some((180.0, 0.0)),
                on_ground: true,
                horizontal_collision: false,
            }))
            .await
            .unwrap();
        client.collect(Duration::from_millis(200)).await.unwrap();
    }
    a.collect(Duration::from_millis(200)).await.unwrap();
    use_item_rot(&mut b, 180.0, 0.0).await;
    b.collect(Duration::from_millis(350)).await.unwrap();
    use_item(&mut a).await;
    assert!(
        health(&mut b).await < 20.0,
        "piercing must bypass a raised shield"
    );
    assert!(health(&mut c).await < 20.0, "same arrow must hit a second player");
    let remaining = d.collect(Duration::from_millis(500)).await.unwrap();
    for (kind, body) in remaining {
        if kind == K::PlayClientboundSetHealth {
            let (_, reader) = mc_proto::packets::split(
                &body,
                ProtocolVersion::LATEST,
                mc_proto::State::Play,
                mc_proto::Direction::Clientbound,
            )
            .unwrap();
            assert_eq!(
                mc_proto::packets::decode::<SetHealth>(reader, ProtocolVersion::LATEST)
                    .unwrap()
                    .health,
                20.0,
                "piercing I is capped at two victims"
            );
        }
    }
    let packets = a.collect(Duration::from_millis(100)).await.unwrap();
    assert!(
        packets.iter().any(|(kind, body)| {
            *kind == K::PlayClientboundSetEntityData && body.windows(3).any(|bytes| bytes == [9, 0, 1])
        }),
        "arrow pierce metadata index 9 must carry byte 1"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn tipped_bow_consumes_ammo_with_infinity_and_crossbow_loads_spectral_arrow() {
    use mc_proto::ids::PacketKind as K;
    use mc_proto::packets::inventory::{DigAction, PlayerActionIn};
    use meteus_sim::item::{Comp, ItemStack};
    let addr: SocketAddr = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let mut config = ServerConfig::dev(addr, data, false);
    let mut setup = meteus_sim::hooks::Setup::dev();
    setup.profile.default_game_mode = 0;
    setup.install = |registry| {
        registry.hooks.join.on(|instance, event| {
            if instance.player_name(event.player) != Some("TkSpecial") {
                return;
            }
            let items = instance.item_table();
            let bow = ItemStack::new(items.get("bow").unwrap(), 1)
                .with(Comp::Enchantments(vec![("minecraft:infinity".into(), 1)]));
            let tipped = ItemStack::new(items.get("tipped_arrow").unwrap(), 1)
                .with(Comp::Potion("minecraft:weakness".into()));
            let spectral = ItemStack::new(items.get("spectral_arrow").unwrap(), 1);
            let crossbow = ItemStack::new(items.get("crossbow").unwrap(), 1)
                .with(Comp::Enchantments(vec![("minecraft:quick_charge".into(), 3)]));
            let inv = instance.inventory_mut(event.player).unwrap();
            inv.items[meteus_sim::menu::OFFHAND] = bow;
            inv.items[1] = tipped;
            inv.items[2] = spectral;
            inv.items[3] = crossbow;
        });
    };
    config.instances = vec![("special_arrows".into(), setup)];
    common::start(config).await;
    let mut a = Client::join(addr, "TkSpecial", ProtocolVersion::LATEST)
        .await
        .unwrap();
    let mut b = Client::join(addr, "TkTipped", ProtocolVersion::V765)
        .await
        .unwrap();
    let mut c = Client::join(addr, "TkSpectral", ProtocolVersion::LATEST)
        .await
        .unwrap();
    a.collect(Duration::from_millis(250)).await.unwrap();
    b.collect(Duration::from_millis(250)).await.unwrap();
    c.collect(Duration::from_millis(250)).await.unwrap();
    let origin = a.position;
    for (client, offset) in [(&mut b, [0.0, 0.0, 8.0]), (&mut c, [8.0, 0.0, 0.0])] {
        client
            .send(&MovePlayerPosRot(MovePlayer {
                pos: Some(std::array::from_fn(|axis| origin[axis] + offset[axis])),
                rot: Some((0.0, 0.0)),
                on_ground: true,
                horizontal_collision: false,
            }))
            .await
            .unwrap();
        client.collect(Duration::from_millis(200)).await.unwrap();
    }
    a.collect(Duration::from_millis(200)).await.unwrap();
    a.send(&UseItem {
        hand: 1,
        sequence: 0,
        yaw: 0.0,
        pitch: 0.0,
    })
    .await
    .unwrap();
    a.collect(Duration::from_millis(1100)).await.unwrap();
    a.send(&PlayerActionIn {
        action: DigAction::ReleaseUseItem,
        pos: mc_types::BlockPos::new(0, 0, 0),
        face: 0,
        sequence: 0,
    })
    .await
    .unwrap();
    let weakness = b.expect::<UpdateMobEffect>(T).await.unwrap();
    assert_eq!(weakness.entity_id, b.entity_id);
    assert_eq!(weakness.duration, 225, "weakness potion 1800 ticks / 8");
    assert_eq!(weakness.amplifier, 0);

    let packets = a.collect(Duration::from_millis(100)).await.unwrap();
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let items = mc_data::items::ItemTable::load(&data).unwrap();
    let protocol = meteus_sim::item::ItemProtocol::new(
        &items,
        &mc_data::VersionData::load(&data, a.version.number()).unwrap(),
        a.version,
    );
    let damaged_bow = ItemStack::new(items.get("bow").unwrap(), 1)
        .with(Comp::Enchantments(vec![("minecraft:infinity".into(), 1)]))
        .with(Comp::Damage(1));
    let mut expected = Vec::new();
    mc_proto::packets::inventory::put_slot(&mut expected, protocol.encode(&damaged_bow).as_ref(), a.version);
    assert!(
        packets.iter().any(|(kind, body)| {
            if *kind != K::PlayClientboundContainerSetSlot {
                return false;
            }
            let (_, mut reader) = mc_proto::packets::split(
                body,
                a.version,
                mc_proto::State::Play,
                mc_proto::Direction::Clientbound,
            )
            .unwrap();
            if reader.varint().unwrap() != 0 {
                return false;
            }
            reader.varint().unwrap();
            reader.i16().unwrap() == 45 && reader.rest() == expected
        }),
        "firing an offhand bow must damage that bow by one"
    );

    // The tipped arrow must have been consumed despite Infinity. The next ammunition
    // is spectral; this also checks that crossbow charging preserves that payload.
    select(&mut a, 3).await;
    use_item_rot(&mut a, -90.0, 0.0).await;
    a.collect(Duration::from_millis(850)).await.unwrap();
    use_item_rot(&mut a, -90.0, 0.0).await;
    let glowing = c.expect::<UpdateMobEffect>(T).await.unwrap();
    assert_eq!(glowing.entity_id, c.entity_id);
    assert_eq!(glowing.duration, 200);
    assert_eq!(glowing.amplifier, 0);
    let packets = a.collect(Duration::from_millis(100)).await.unwrap();
    let data =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/vanilla-1.21.11/extracted/entities.json");
    let entities: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(data).unwrap()).unwrap();
    let spectral_id = entities["entity_types"]["minecraft:spectral_arrow"]["id"]
        .as_i64()
        .unwrap() as i32;
    assert!(
        packets.iter().any(|(kind, body)| {
            if *kind != K::PlayClientboundAddEntity {
                return false;
            }
            let (_, reader) = mc_proto::packets::split(
                body,
                a.version,
                mc_proto::State::Play,
                mc_proto::Direction::Clientbound,
            )
            .unwrap();
            mc_proto::packets::decode::<AddEntity>(reader, a.version)
                .unwrap()
                .entity_type
                == spectral_id
        }),
        "spectral ammunition must spawn the spectral arrow entity type"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn grounded_special_arrows_keep_their_item_and_components_on_pickup() {
    use mc_data::{VersionData, items::ItemTable};
    use mc_proto::ids::PacketKind as K;
    use mc_proto::packets::inventory::put_slot;
    use meteus_sim::item::{Comp, ItemProtocol, ItemStack};
    fn ammunition(items: &ItemTable, name: &str) -> ItemStack {
        let stack = ItemStack::new(items.get(name).unwrap(), 1)
            .with(Comp::CustomName(mc_text::Component::text("Recovered arrow")));
        if name == "tipped_arrow" {
            stack.with(Comp::Potion("minecraft:weakness".into()))
        } else {
            stack
        }
    }
    let addr: SocketAddr = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let mut config = ServerConfig::dev(addr, data.clone(), false);
    let mut setup = meteus_sim::hooks::Setup::dev();
    setup.profile.default_game_mode = 0;
    setup.install = |registry| {
        meteus_sim::dev::install(registry);
        registry.hooks.join.on(|instance, event| {
            for (slot, name) in [(0, "tipped_arrow"), (2, "spectral_arrow")] {
                let items = instance.item_table();
                let weapon = ItemStack::new(items.get("crossbow").unwrap(), 1)
                    .with(Comp::ChargedProjectiles(vec![ammunition(items, name)]));
                instance.inventory_mut(event.player).unwrap().items[slot] = weapon;
            }
        });
    };
    config.instances = vec![("arrow_pickup".into(), setup)];
    common::start(config).await;
    let mut a = Client::join(addr, "TkArrowPickup", ProtocolVersion::LATEST)
        .await
        .unwrap();
    a.collect(Duration::from_millis(400)).await.unwrap();
    let items = ItemTable::load(&data).unwrap();
    let protocol = ItemProtocol::new(
        &items,
        &VersionData::load(&data, a.version.number()).unwrap(),
        a.version,
    );
    for (slot, pickup_slot, name) in [(0, 37, "tipped_arrow"), (2, 39, "spectral_arrow")] {
        select(&mut a, slot).await;
        use_item_rot(&mut a, 0.0, 90.0).await;
        let packets = a.collect(Duration::from_millis(1000)).await.unwrap();
        let mut expected = Vec::new();
        put_slot(
            &mut expected,
            protocol.encode(&ammunition(&items, name)).as_ref(),
            a.version,
        );
        assert!(
            packets.iter().any(|(kind, body)| {
                if *kind != K::PlayClientboundContainerSetSlot {
                    return false;
                }
                let (_, mut reader) = mc_proto::packets::split(
                    body,
                    a.version,
                    mc_proto::State::Play,
                    mc_proto::Direction::Clientbound,
                )
                .unwrap();
                if reader.varint().unwrap() != 0 {
                    return false;
                }
                reader.varint().unwrap(); // menu state
                reader.i16().unwrap() == pickup_slot && reader.rest() == expected
            }),
            "{name} pickup must preserve its id, name and potion components"
        );
        assert!(
            packets
                .iter()
                .any(|(kind, _)| *kind == K::PlayClientboundTakeItemEntity)
        );
    }

    // Creative ammunition carries intangible_projectile even on the first shot.
    // Touching it removes the entity without duplicating a stack in the inventory.
    a.command("gamemode creative").await.unwrap();
    a.collect(Duration::from_millis(200)).await.unwrap();
    select(&mut a, 0).await;
    use_item_rot(&mut a, 0.0, 90.0).await;
    a.collect(Duration::from_millis(1450)).await.unwrap();
    use_item_rot(&mut a, 0.0, 90.0).await;
    let packets = a.collect(Duration::from_millis(1000)).await.unwrap();
    assert!(
        packets
            .iter()
            .any(|(kind, _)| *kind == K::PlayClientboundTakeItemEntity),
        "creative players must remove creative-only grounded arrows"
    );
    assert!(
        !packets.iter().any(|(kind, body)| {
            if *kind != K::PlayClientboundContainerSetSlot {
                return false;
            }
            let (_, mut reader) = mc_proto::packets::split(
                body,
                a.version,
                mc_proto::State::Play,
                mc_proto::Direction::Clientbound,
            )
            .unwrap();
            if reader.varint().unwrap() != 0 {
                return false;
            }
            reader.varint().unwrap();
            [37, 39].contains(&reader.i16().unwrap())
        }),
        "creative-only pickup must not add ammunition to the inventory"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn snowballs_bows_pearls_and_splash_potions() {
    use mc_proto::ids::PacketKind as K;
    use mc_proto::packets::inventory::{DigAction, PlayerActionIn};
    let addr = start().await;
    let mut a = Client::join(addr, "TkShooter", ProtocolVersion::LATEST)
        .await
        .unwrap();
    let mut b = Client::join(addr, "TkTarget", ProtocolVersion::V765)
        .await
        .unwrap();
    a.collect(Duration::from_millis(400)).await.unwrap();
    b.collect(Duration::from_millis(400)).await.unwrap();
    a.command("gamemode survival").await.unwrap();
    // B stands 4 blocks in front of A (A looks along +z).
    let p = b.position;
    b.send(&MovePlayerPos(MovePlayer {
        pos: Some([p[0], p[1], p[2] + 4.0]),
        rot: None,
        on_ground: true,
        horizontal_collision: false,
    }))
    .await
    .unwrap();
    face(&mut a, 0.0, 0.0).await;
    a.collect(Duration::from_millis(300)).await.unwrap();

    // Snowball: the target sees it fly; it hits B (no damage on players) and disappears.
    a.command("give snowball 1").await.unwrap();
    a.collect(Duration::from_millis(200)).await.unwrap();
    use_item(&mut a).await;
    let spawn = b.expect::<AddEntity>(T).await.unwrap();
    let gone = b.expect::<RemoveEntities>(T).await.unwrap();
    assert!(gone.0.contains(&spawn.id), "snowball removed after the hit");

    // Bow at full draw: the arrow hits B for at least 6 damage.
    a.command("give bow").await.unwrap();
    a.command("give arrow 4").await.unwrap();
    a.collect(Duration::from_millis(200)).await.unwrap();
    select(&mut a, 0).await; // the thrown snowball freed slot 0: bow 0, arrows 1
    use_item(&mut a).await;
    tokio::time::sleep(Duration::from_millis(1200)).await;
    a.send(&PlayerActionIn {
        action: DigAction::ReleaseUseItem,
        pos: mc_types::BlockPos::new(0, 0, 0),
        face: 0,
        sequence: 0,
    })
    .await
    .unwrap();
    let mut hp = 20.0;
    for _ in 0..6 {
        hp = b.expect::<SetHealth>(T).await.unwrap().health;
        if hp < 20.0 {
            break;
        }
    }
    assert!(hp <= 14.0, "arrow damage: health {hp}");

    // Ender pearl thrown at the feet: A is teleported and takes 5 damage.
    a.command("give ender_pearl").await.unwrap();
    a.collect(Duration::from_millis(200)).await.unwrap();
    select(&mut a, 2).await;
    face(&mut a, 0.0, 90.0).await;
    a.collect(Duration::from_millis(200)).await.unwrap();
    use_item_rot(&mut a, 0.0, 90.0).await;
    let cd = a.expect::<Cooldown>(T).await.unwrap();
    assert_eq!(cd.ticks, 20);
    let tp = a.expect::<PlayerPosition>(T).await.unwrap();
    assert_ne!(tp.relatives & 8, 0, "rotation kept");
    let mut hp = 20.0;
    for _ in 0..6 {
        hp = a.expect::<SetHealth>(T).await.unwrap().health;
        if hp < 20.0 {
            break;
        }
    }
    assert_eq!(hp, 15.0, "ender pearl damage");

    // Splash potion of regeneration at the feet: the effect, and the splash particles.
    a.command("devsplash regeneration").await.unwrap();
    a.collect(Duration::from_millis(200)).await.unwrap();
    select(&mut a, 2).await; // the pearl's slot is free again
    use_item_rot(&mut a, 0.0, 90.0).await;
    let got = a.collect(Duration::from_millis(1500)).await.unwrap();
    assert!(
        got.iter().any(|(k, _)| *k == K::PlayClientboundUpdateMobEffect),
        "regeneration applied"
    );
    assert!(
        got.iter().any(|(k, _)| *k == K::PlayClientboundLevelEvent),
        "splash particles"
    );
}
