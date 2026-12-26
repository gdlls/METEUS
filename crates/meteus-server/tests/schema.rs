//! Everything the server sends to 26.x clients, read again with an independent decoder: the
//! PrismarineJS schema of 26.1 and what changed since (`meteus-testkit/schema`). Every byte of
//! every packet has to fit the schema.

mod common;

use mc_proto::packets::combat::{InteractAction, InteractEntity};
use mc_proto::packets::inventory::{DigAction, PlayerActionIn, SetCarriedItemIn, UseItem, UseItemOn};
use mc_proto::packets::play::*;
use mc_proto::{ProtocolVersion, State};
use mc_types::BlockPos;
use meteus_server::{ServerConfig, start_embedded};
use meteus_testkit::Client;
use meteus_testkit::schema::{Schema, chunk_sections};
use serde_json::Value;
use std::collections::BTreeMap;
use std::net::{SocketAddr, TcpListener};
use std::path::PathBuf;
use std::time::Duration;

const NEW: [ProtocolVersion; 5] = [
    ProtocolVersion::V775,
    ProtocolVersion::V776,
    ProtocolVersion::V777,
    ProtocolVersion::V778,
    ProtocolVersion::V779,
];

fn free_addr() -> SocketAddr {
    TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap()
}

fn data_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data")
}

async fn wait(clients: &mut [Client], ms: u64) {
    for c in clients.iter_mut() {
        c.collect(Duration::from_millis(ms)).await.unwrap();
    }
}

/// All packets of a client by schema name, in order; fails on the first bytes that do not fit.
struct Read {
    version: ProtocolVersion,
    packets: BTreeMap<String, Vec<Value>>,
}

impl Read {
    fn new(client: &Client) -> Read {
        let version = client.version;
        let schema = Schema::load(&data_dir(), version).unwrap();
        let mut packets: BTreeMap<String, Vec<Value>> = BTreeMap::new();
        for (state, body) in &client.log {
            let state = match state {
                State::Login => "login",
                State::Configuration => "configuration",
                _ => "play",
            };
            let (name, value) = schema
                .read(state, body)
                .unwrap_or_else(|e| panic!("{version:?} {state} {e}\n{body:02x?}"));
            packets.entry(name.to_owned()).or_default().push(value);
        }
        Read { version, packets }
    }

    fn all(&self, name: &str) -> &[Value] {
        let found = self.packets.get(name);
        found.unwrap_or_else(|| {
            let seen: Vec<_> = self.packets.keys().collect();
            panic!("{:?}: no {name} in {seen:?}", self.version)
        })
    }

    /// The registries of the configuration: name -> entry names in order.
    fn registries(&self) -> BTreeMap<String, Vec<String>> {
        let mut out = BTreeMap::new();
        for registry in self.all("packet_registry_data") {
            let entries = registry["entries"].as_array().unwrap();
            out.insert(
                registry["id"].as_str().unwrap().to_owned(),
                entries
                    .iter()
                    .map(|e| e["key"].as_str().unwrap().to_owned())
                    .collect(),
            );
        }
        out
    }

    fn check_chunks(&self) {
        let states = {
            let path = data_dir()
                .join("versions")
                .join(self.version.number().to_string())
                .join("blocks.json");
            let blocks: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
            blocks
                .as_object()
                .unwrap()
                .values()
                .flat_map(|b| b["states"].as_array().unwrap())
                .map(|s| s["id"].as_i64().unwrap())
                .max()
                .unwrap() as i32
                + 1
        };
        let registries = self.registries();
        let biomes = registries["minecraft:worldgen/biome"].len() as i32;
        let bits = |n: i32| 32 - (n - 1).leading_zeros();
        let mut blocks_seen = 0;
        for chunk in self.all("packet_map_chunk") {
            let data: Vec<u8> = chunk["chunkData"]
                .as_array()
                .unwrap()
                .iter()
                .map(|b| b.as_u64().unwrap() as u8)
                .collect();
            let sections = chunk_sections(&data, self.version, bits(states), bits(biomes))
                .unwrap_or_else(|e| panic!("{:?} chunk: {e}", self.version));
            assert_eq!(sections.len(), 24, "{:?}", self.version);
            for s in &sections {
                assert!(s.blocks.iter().all(|&b| (0..states).contains(&b)));
                assert!(s.biomes.iter().all(|&b| (0..biomes).contains(&b)));
                assert!((0..=4096).contains(&s.non_air) && (0..=4096).contains(&s.fluids));
                assert!(s.blocks.iter().filter(|&&b| b != 0).count() as i16 >= s.non_air);
                blocks_seen += i32::from(s.non_air);
            }
            // The four masks and the light arrays they count.
            let bits_of = |mask: &Value| -> u32 {
                let parts = mask.as_array().unwrap().iter();
                parts
                    .map(|p| {
                        p.as_i64()
                            .map_or_else(|| p.as_u64().unwrap().count_ones(), i64::count_ones)
                    })
                    .sum()
            };
            for (mask, arrays) in [("skyLightMask", "skyLight"), ("blockLightMask", "blockLight")] {
                let arrays = chunk[arrays].as_array().unwrap();
                assert_eq!(bits_of(&chunk[mask]) as usize, arrays.len(), "{:?}", self.version);
                assert!(arrays.iter().all(|a| a.as_array().unwrap().len() == 2048));
            }
        }
        assert!(blocks_seen > 0, "{:?}: only empty chunks", self.version);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_world_with_items_fights_and_explosions_fits_the_schema() {
    let addr = free_addr();
    common::start(ServerConfig::dev(addr, data_dir(), false)).await;
    let mut all = Vec::new();
    for v in NEW {
        let name = format!("Schema{}", v.number());
        all.push(Client::join_logged(addr, &name, v).await.unwrap());
    }
    wait(&mut all, 200).await;
    for i in 0..all.len() {
        let p = all[i].position;
        let (x, y, z) = (p[0].floor() as i32, p[1].floor() as i32 - 1, p[2].floor() as i32);
        // Everybody spawns on one spot: a column of blocks for each.
        let column = x + [-2, -1, 1, 2, 3][i];
        let victim = all[(i + 1) % NEW.len()].entity_id;
        let c = &mut all[i];
        for command in [
            "devhud",
            "gamemode survival",
            "effect speed 30 1",
            "devxp 5",
            "give diamond_spear",
            "give firework_rocket 3",
            "give stone 5",
            "give chest 1",
            "give oak_sign 2",
            "devsplash strong_healing",
            "devpotion swiftness",
            "give flint_and_steel",
        ] {
            c.command(command).await.unwrap();
        }
        c.collect(Duration::from_millis(200)).await.unwrap();
        for (n, dx) in [0.2, 0.4, 0.5].into_iter().enumerate() {
            c.send(&MovePlayerPosRot(MovePlayer {
                pos: Some([p[0] + dx, p[1], p[2]]),
                rot: Some((30.0 * n as f32, 10.0)),
                on_ground: true,
                horizontal_collision: false,
            }))
            .await
            .unwrap();
            c.collect(Duration::from_millis(60)).await.unwrap();
        }
        c.send(&MovePlayerRot(MovePlayer {
            pos: None,
            rot: Some((-90.0, 60.0)),
            on_ground: true,
            horizontal_collision: false,
        }))
        .await
        .unwrap();
        for sneaking in [true, false] {
            c.send(&PlayerInput {
                flags: if sneaking { PlayerInput::SHIFT } else { 0 },
            })
            .await
            .unwrap();
            c.collect(Duration::from_millis(60)).await.unwrap();
        }
        // Every slot: a punch, an attack, a click on the floor and one in the air.
        for slot in 0..9 {
            c.send(&SetCarriedItemIn(slot)).await.unwrap();
            c.send(&Swing { hand: 0 }).await.unwrap();
            c.send(&InteractEntity {
                entity_id: victim,
                action: InteractAction::Attack,
                sneaking: false,
            })
            .await
            .unwrap();
            let side = i32::from(slot);
            for pos in [
                BlockPos::new(column, y, z - 4 + side),
                BlockPos::new(column, y + 1, z - 4 + side - 1),
            ] {
                c.send(&UseItemOn {
                    hand: 0,
                    pos,
                    face: 1,
                    cursor: [0.5, 1.0, 0.5],
                    inside: false,
                    world_border_hit: false,
                    sequence: i32::from(slot) + 1,
                })
                .await
                .unwrap();
            }
            c.send(&UseItem {
                hand: 0,
                sequence: 20 + i32::from(slot),
                yaw: 0.0,
                pitch: 80.0,
            })
            .await
            .unwrap();
            c.collect(Duration::from_millis(80)).await.unwrap();
        }
        c.send(&PlayerActionIn {
            action: DigAction::StartDestroy,
            pos: BlockPos::new(x, y, z),
            face: 1,
            sequence: 50,
        })
        .await
        .unwrap();
        c.collect(Duration::from_millis(400)).await.unwrap();
        for command in ["server lobby-2", "server lobby-1", "nothing-like-this"] {
            c.command(command).await.unwrap();
            c.collect(Duration::from_millis(250)).await.unwrap();
        }
    }
    // Last, since they break the ground and hurt everyone.
    for i in 0..all.len() {
        all[i].command("devfireball 1").await.unwrap();
        wait(&mut all, 100).await;
    }
    wait(&mut all, 300).await;

    for c in &all {
        let v = c.version;
        let read = Read::new(c);
        read.check_chunks();
        let registries = read.registries();
        for login in read.all("packet_login") {
            assert_eq!(login["entityId"], c.entity_id, "{v:?}");
            assert_eq!(login["enforcesSecureChat"], false);
            let world = &login["worldState"];
            let dimension = world["dimension"].as_u64().unwrap() as usize;
            assert!(dimension < registries["minecraft:dimension_type"].len());
            assert_eq!(world["previousGamemode"], if v.number() < 777 { 255 } else { 0 });
        }
        assert_eq!(
            read.all("packet_respawn")[0]["worldState"]["name"],
            "meteus:overworld_b"
        );
        // The world clock of 26.1: known clock, running.
        let clocks = &registries["minecraft:world_clock"];
        for time in read.all("packet_update_time") {
            for clock in time["clockUpdates"].as_array().unwrap() {
                assert!((clock["id"].as_u64().unwrap() as usize) < clocks.len());
            }
        }
        // The command tree: literals and arguments with their suggestions.
        let nodes = &read.all("packet_declare_commands")[0]["nodes"];
        let parsers: Vec<&str> = nodes
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|n| n["extraNodeData"]["parser"].as_str())
            .collect();
        let word = if v.number() < 778 {
            "brigadier:string"
        } else {
            "minecraft:word"
        };
        assert!(parsers.contains(&word), "{v:?}: {parsers:?}");
        for name in [
            "packet_teams",
            "packet_scoreboard_objective",
            "packet_scoreboard_score",
            "packet_playerlist_header",
            "packet_player_info",
            "packet_entity_metadata",
            "packet_entity_equipment",
            "packet_entity_update_attributes",
            "packet_entity_effect",
            "packet_explosion",
            "packet_world_event",
            "packet_sound_effect",
            "packet_set_slot",
            "packet_window_items",
            "packet_open_window",
            "packet_open_sign_entity",
            "packet_damage_event",
            "packet_update_health",
            "packet_rel_entity_move",
            "packet_entity_look",
            "packet_position",
            "packet_system_chat",
            "packet_tags",
        ] {
            read.all(name);
        }
        let swings = if v.number() < 777 {
            "packet_animation"
        } else {
            "packet_swing_animation"
        };
        read.all(swings);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn every_game_fits_the_schema() {
    let cfg = ServerConfig::full(free_addr(), data_dir(), false);
    let mut names: Vec<String> = Vec::new();
    // One instance of each kind: the names differ in digits and arena suffixes only.
    let mut kinds: Vec<String> = Vec::new();
    for (name, _) in &cfg.instances {
        let kind: String = name
            .split(['-', ':', '#'])
            .next()
            .unwrap()
            .trim_end_matches(char::is_numeric)
            .into();
        if !kinds.contains(&kind) {
            kinds.push(kind);
            names.push(name.clone());
        }
    }
    let srv = start_embedded(cfg).await.unwrap();
    let mut all = Vec::new();
    for v in NEW {
        let name = format!("Games{}", v.number());
        all.push(Client::join_logged(srv.addr, &name, v).await.unwrap());
    }
    wait(&mut all, 500).await;
    for command in [
        "menu",
        "settings",
        "cosmetics",
        "quests",
        "pvp",
        "동의",
        "menu",
        "결투",
    ] {
        for c in &mut all {
            c.command(command).await.unwrap();
        }
        wait(&mut all, 150).await;
    }
    for name in &names {
        for c in &mut all {
            c.command(&format!("server {name}")).await.unwrap();
        }
        wait(&mut all, 250).await;
        // Hotbar items open their menus.
        for slot in [0, 4, 8] {
            for c in &mut all {
                c.send(&SetCarriedItemIn(slot)).await.unwrap();
                c.send(&UseItem {
                    hand: 0,
                    sequence: 1,
                    yaw: 0.0,
                    pitch: 0.0,
                })
                .await
                .unwrap();
            }
            wait(&mut all, 60).await;
        }
    }
    let mut seen = 0;
    for c in &all {
        let read = Read::new(c);
        read.check_chunks();
        // The NPCs: mannequins with a whole profile.
        let profiles = read.all("packet_entity_metadata").iter().filter(|m| {
            let entries = m["metadata"].as_array().unwrap();
            entries
                .iter()
                .any(|e| e["key"] == 17 && e["type"].as_str().is_some_and(|t| t.contains("profile")))
        });
        assert!(profiles.count() > 0, "{:?}: no mannequins", c.version);
        read.all("packet_open_window");
        seen += c.log.len();
    }
    assert!(seen > 10_000, "{seen} packets");
    srv.sim.shutdown();
}

/// Packets the two scenarios do not reach.
#[test]
fn rare_packets_fit_the_schema() {
    use mc_proto::packets::display::ShowDialog;
    use mc_proto::packets::{Packet, encode_to_vec};
    for v in NEW {
        let schema = Schema::load(&data_dir(), v).unwrap();
        let read = |body: Vec<u8>| -> Value {
            schema
                .read("play", &body)
                .unwrap_or_else(|e| panic!("{v:?} {e}"))
                .1
        };
        fn body(p: &impl Packet, v: ProtocolVersion) -> Vec<u8> {
            encode_to_vec(p, v).unwrap()
        }
        let mut dialog = mc_nbt::Compound::new();
        dialog.insert("type", "minecraft:notice");
        dialog.insert("title", "제목");
        let sent = read(body(
            &ShowDialog {
                dialog: mc_nbt::Tag::Compound(dialog),
            },
            v,
        ));
        assert_eq!(sent["dialog"]["title"], "제목");

        // Sitting down on a cushion; its colour (26.3+) and the frost of a freezing player.
        let seat = SetPassengers {
            vehicle: 7,
            passengers: vec![3],
        };
        let sent = read(body(&seat, v));
        assert_eq!(
            (&sent["entityId"], &sent["passengers"][0]),
            (&7.into(), &3.into())
        );
        let mut entries = vec![DataEntry {
            index: 7,
            serializer: 1,
            value: DataValue::Int(140),
        }];
        if v.number() >= 777 {
            entries.push(DataEntry {
                index: 8,
                serializer: mc_proto::entity_data::DYE_COLOR,
                value: DataValue::Int(14),
            });
        }
        let wanted = entries.len();
        let sent = read(body(
            &SetEntityData {
                entity_id: 7,
                entries,
            },
            v,
        ));
        let shown = sent["metadata"].as_array().unwrap();
        assert_eq!(shown.len(), wanted, "{shown:?}");
        assert_eq!(shown[0]["value"], 140);
        if let Some(dye) = shown.get(1) {
            assert_eq!(dye["value"], 14);
        }

        let sync = EntityPositionSync {
            id: 7,
            pos: [1.0, 65.5, -3.0],
            delta: [0.0; 3],
            yaw: 90.0,
            pitch: -5.0,
            head_yaw: 45.0,
            on_ground: true,
        };
        let sent = read(body(&sync, v));
        assert_eq!((&sent["entityId"], &sent["yaw"]), (&7.into(), &90.0.into()));
        assert_eq!(sent["onGround"], true);
        if v.number() >= 778 {
            assert_eq!(sent["headYaw"], 45.0);
            assert_eq!(sent["path"]["steps"][0]["at"]["y"], 65.5);
        }
    }
}
