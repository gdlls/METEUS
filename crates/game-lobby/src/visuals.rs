//! Client-visible lobby visuals for the deterministic D79 entity IDs:
//! - NPC bodies (`minecraft:mannequin` on 1.21.9+, fake `minecraft:player` before),
//! - Holograms (`minecraft:text_display` per `RenderedHologram`).
//!
//! Spawn, update and removal packets are sent per viewer; D79's ID allocation and tracking
//! (`npc_entities`, `rendered_holograms`, `HologramRegistry`) stay the source of truth.

use mc_proto::ProtocolVersion;
use mc_proto::buf::Writer;
use mc_proto::packets::login::{GameProfile, Property};
use mc_proto::packets::play::{
    AddEntity, DataEntry, DataValue, PlayerInfoEntry, PlayerInfoRemove, PlayerInfoUpdate, RemoveEntities,
    RotateHead, SetEntityData, info_action,
};
use mc_text::Component;
use meteus_sim::instance::Instance;
use platform_ui::hologram::RenderedHologram;
use platform_ui::npc::{NpcEntityKind, NpcRegistry, NpcSpec, npc_entity_kind, npc_uuid};
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

const FAKE_PLAYER_UNLIST_DELAY_TICKS: u64 = 20;
const HOLOGRAM_TEXT_SCALE: f32 = 1.0;

#[derive(Debug, Default)]
pub(crate) struct ViewerVisuals {
    npcs: HashSet<i32>,
    holograms: HashMap<i32, Component>,
}

/// Per-viewer entity state for lobby NPCs and holograms.
#[derive(Debug, Default)]
pub struct LobbyVisuals {
    pub(crate) viewers: HashMap<Uuid, ViewerVisuals>,
    /// Legacy fake-player tab-list entries awaiting `PlayerInfoRemove` after the skin loads.
    pub(crate) fake_players_unlisted_at: HashMap<Uuid, Vec<(Uuid, u64)>>,
}

impl LobbyVisuals {
    /// Spawns/updates/removes NPC and hologram entities for `viewer` to match the given D79 state.
    pub fn sync_for(
        &mut self,
        inst: &Instance,
        viewer: Uuid,
        npcs: &NpcRegistry,
        npc_entities: &HashMap<i32, usize>,
        holograms: &[RenderedHologram],
    ) {
        let Some(version) = inst.player_version(viewer) else {
            return;
        };

        let mut desired_npcs: Vec<(i32, &NpcSpec)> = npc_entities
            .iter()
            .filter_map(|(&eid, &idx)| npcs.all().get(idx).map(|spec| (eid, spec)))
            .collect();
        desired_npcs.sort_by_key(|(eid, _)| *eid);
        let desired_npc_ids: HashSet<i32> = desired_npcs.iter().map(|(eid, _)| *eid).collect();

        let desired_holos: HashMap<i32, &RenderedHologram> =
            holograms.iter().map(|h| (h.entity_id, h)).collect();

        {
            let viewer_state = self.viewers.entry(viewer).or_default();
            let pending = &mut self.fake_players_unlisted_at;

            let mut removed_npcs: Vec<i32> = viewer_state
                .npcs
                .iter()
                .copied()
                .filter(|eid| !desired_npc_ids.contains(eid))
                .collect();
            if !removed_npcs.is_empty() {
                removed_npcs.sort_unstable();
                inst.send_packet_to(viewer, &RemoveEntities(removed_npcs.clone()));
                for eid in removed_npcs {
                    viewer_state.npcs.remove(&eid);
                }
            }

            for (eid, spec) in desired_npcs {
                if viewer_state.npcs.contains(&eid) {
                    continue;
                }
                if spawn_npc_for_viewer(inst, viewer, version, eid, spec, pending) {
                    viewer_state.npcs.insert(eid);
                }
            }

            let mut removed_holos: Vec<i32> = viewer_state
                .holograms
                .keys()
                .copied()
                .filter(|id| !desired_holos.contains_key(id))
                .collect();
            if !removed_holos.is_empty() {
                removed_holos.sort_unstable();
                inst.send_packet_to(viewer, &RemoveEntities(removed_holos.clone()));
                for id in removed_holos {
                    viewer_state.holograms.remove(&id);
                }
            }

            let mut ordered_holos: Vec<&RenderedHologram> = desired_holos.values().copied().collect();
            ordered_holos.sort_by_key(|h| h.entity_id);
            for holo in ordered_holos {
                match viewer_state.holograms.get(&holo.entity_id) {
                    Some(prev) if prev == &holo.text => {}
                    Some(_) => {
                        inst.send_packet_to(
                            viewer,
                            &SetEntityData {
                                entity_id: holo.entity_id,
                                entries: vec![text_entry(version, &holo.text)],
                            },
                        );
                        viewer_state.holograms.insert(holo.entity_id, holo.text.clone());
                    }
                    None => {
                        if spawn_text_display(inst, viewer, version, holo.entity_id, holo.pos, &holo.text) {
                            viewer_state.holograms.insert(holo.entity_id, holo.text.clone());
                        }
                    }
                }
            }
        }

        let empty = self
            .viewers
            .get(&viewer)
            .is_some_and(|v| v.npcs.is_empty() && v.holograms.is_empty());
        if empty {
            self.viewers.remove(&viewer);
        }
    }

    /// Removes every spawned entity for a leaving viewer and drops all of that viewer's state.
    pub fn despawn_for(&mut self, inst: &Instance, viewer: Uuid) {
        self.fake_players_unlisted_at.remove(&viewer);
        let Some(state) = self.viewers.remove(&viewer) else {
            return;
        };
        let mut ids: Vec<i32> = state
            .npcs
            .into_iter()
            .chain(state.holograms.into_keys())
            .collect();
        if !ids.is_empty() {
            ids.sort_unstable();
            inst.send_packet_to(viewer, &RemoveEntities(ids));
        }
    }

    /// Sends delayed legacy fake-player `PlayerInfoRemove` packets and prunes empty viewer keys.
    pub fn tick(&mut self, inst: &Instance) {
        if self.fake_players_unlisted_at.is_empty() {
            return;
        }
        let now = inst.ticks();
        for (viewer, entries) in &mut self.fake_players_unlisted_at {
            let mut remove_uuids = Vec::new();
            entries.retain(|(uuid, at)| {
                if now >= *at {
                    remove_uuids.push(*uuid);
                    false
                } else {
                    true
                }
            });
            if !remove_uuids.is_empty() {
                inst.send_packet_to(*viewer, &PlayerInfoRemove(remove_uuids));
            }
        }
        self.fake_players_unlisted_at
            .retain(|_, entries| !entries.is_empty());
    }
}

fn pack_degrees(deg: f32) -> u8 {
    ((deg.rem_euclid(360.0) * 256.0 / 360.0).round() as u32 & 0xFF) as u8
}

fn vec3_serializer(v: ProtocolVersion) -> i32 {
    if v >= ProtocolVersion::V774 {
        35
    } else if v >= ProtocolVersion::V773 {
        34
    } else if v >= ProtocolVersion::V770 {
        33
    } else if v >= ProtocolVersion::V766 {
        29
    } else {
        26
    }
}

fn resolvable_profile_serializer(v: ProtocolVersion) -> i32 {
    if v >= ProtocolVersion::V774 { 37 } else { 36 }
}

fn encode_resolvable_profile(profile: &GameProfile) -> Vec<u8> {
    let mut out = Vec::with_capacity(128);
    // Complete GameProfile (ResolvableProfile.Complete).
    out.put_bool(true);
    profile.write(&mut out);
    // No texture, cape, elytra, or model overrides (4 empty optionals).
    out.extend([0; 4]);
    out
}

fn npc_profile(spec: &NpcSpec) -> (Uuid, GameProfile) {
    let uuid = npc_uuid(&spec.id);
    let name: String = if spec.id.is_empty() {
        "NPC".to_owned()
    } else {
        spec.id.chars().take(16).collect()
    };
    let properties = spec.skin.as_ref().map_or_else(Vec::new, |skin| {
        vec![Property {
            name: "textures".to_owned(),
            value: skin.value.clone(),
            signature: skin.signature.clone(),
        }]
    });
    (
        uuid,
        GameProfile {
            id: uuid,
            name,
            properties,
        },
    )
}

fn spawn_npc_for_viewer(
    inst: &Instance,
    viewer: Uuid,
    v: ProtocolVersion,
    entity_id: i32,
    spec: &NpcSpec,
    pending: &mut HashMap<Uuid, Vec<(Uuid, u64)>>,
) -> bool {
    let (uuid, profile) = npc_profile(spec);
    let pos = [spec.x, spec.y, spec.z];
    let yaw_byte = pack_degrees(spec.yaw);
    let pitch_byte = pack_degrees(spec.pitch);

    match npc_entity_kind(v) {
        NpcEntityKind::Mannequin => {
            let Some(entity_type) = inst.entity_type_id_for(viewer, "minecraft:mannequin") else {
                return false;
            };
            inst.send_packet_to(
                viewer,
                &AddEntity {
                    id: entity_id,
                    uuid,
                    entity_type,
                    pos,
                    velocity: [0.0; 3],
                    pitch: pitch_byte,
                    yaw: yaw_byte,
                    head_yaw: yaw_byte,
                    data: 0,
                },
            );
            inst.send_packet_to(
                viewer,
                &SetEntityData {
                    entity_id,
                    entries: vec![
                        DataEntry {
                            index: 16,
                            serializer: 0,
                            value: DataValue::Byte(0x7F),
                        },
                        DataEntry {
                            index: 17,
                            serializer: resolvable_profile_serializer(v),
                            value: DataValue::Raw(encode_resolvable_profile(&profile)),
                        },
                        DataEntry {
                            index: 18,
                            serializer: 8,
                            value: DataValue::Bool(true),
                        },
                        DataEntry {
                            index: 19,
                            serializer: 6,
                            value: DataValue::OptComponent(None),
                        },
                    ],
                },
            );
            inst.send_packet_to(
                viewer,
                &RotateHead {
                    id: entity_id,
                    head_yaw: yaw_byte,
                },
            );
            true
        }
        NpcEntityKind::FakePlayer => {
            let Some(entity_type) = inst.entity_type_id_for(viewer, "minecraft:player") else {
                return false;
            };
            inst.send_packet_to(
                viewer,
                &PlayerInfoUpdate {
                    actions: info_action::ADD_PLAYER | info_action::UPDATE_LISTED,
                    entries: vec![PlayerInfoEntry {
                        uuid,
                        profile: Some(profile),
                        game_mode: 2,
                        listed: false,
                        latency: 0,
                        display_name: None,
                        list_order: 0,
                        show_hat: true,
                    }],
                },
            );
            inst.send_packet_to(
                viewer,
                &AddEntity {
                    id: entity_id,
                    uuid,
                    entity_type,
                    pos,
                    velocity: [0.0; 3],
                    pitch: pitch_byte,
                    yaw: yaw_byte,
                    head_yaw: yaw_byte,
                    data: 0,
                },
            );
            inst.send_packet_to(
                viewer,
                &SetEntityData {
                    entity_id,
                    entries: vec![DataEntry {
                        index: 17,
                        serializer: 0,
                        value: DataValue::Byte(0x7F),
                    }],
                },
            );
            inst.send_packet_to(
                viewer,
                &RotateHead {
                    id: entity_id,
                    head_yaw: yaw_byte,
                },
            );
            pending
                .entry(viewer)
                .or_default()
                .push((uuid, inst.ticks() + FAKE_PLAYER_UNLIST_DELAY_TICKS));
            true
        }
    }
}

fn spawn_text_display(
    inst: &Instance,
    viewer: Uuid,
    v: ProtocolVersion,
    entity_id: i32,
    pos: [f64; 3],
    text: &Component,
) -> bool {
    let Some(entity_type) = inst.entity_type_id_for(viewer, "minecraft:text_display") else {
        return false;
    };
    let uuid = Uuid::from_u128(0x5445_5854_0000_0000_0000_0000_0000_0000u128 | (entity_id as u64 as u128));
    inst.send_packet_to(
        viewer,
        &AddEntity {
            id: entity_id,
            uuid,
            entity_type,
            pos,
            velocity: [0.0; 3],
            pitch: 0,
            yaw: 0,
            head_yaw: 0,
            data: 0,
        },
    );
    let mut entries = vec![
        DataEntry {
            index: 12,
            serializer: vec3_serializer(v),
            value: DataValue::Vector3([HOLOGRAM_TEXT_SCALE; 3]),
        },
        DataEntry {
            index: 15,
            serializer: 0,
            value: DataValue::Byte(3), // Billboard = CENTER
        },
        text_entry(v, text),
        DataEntry {
            index: 24,
            serializer: 1,
            value: DataValue::Int(200),
        },
        DataEntry {
            index: 25,
            serializer: 1,
            value: DataValue::Int(0), // Transparent background
        },
        DataEntry {
            index: 27,
            serializer: 0,
            value: DataValue::Byte(0x01), // Shadowed = true
        },
    ];
    entries.sort_by_key(|e| e.index);
    inst.send_packet_to(viewer, &SetEntityData { entity_id, entries });
    true
}

fn text_entry(v: ProtocolVersion, text: &Component) -> DataEntry {
    DataEntry {
        index: 23,
        serializer: 5,
        value: DataValue::Raw({
            let mut buf = Vec::new();
            mc_proto::buf::put_nbt(&mut buf, Some(&text.to_nbt(v.number())));
            buf
        }),
    }
}
