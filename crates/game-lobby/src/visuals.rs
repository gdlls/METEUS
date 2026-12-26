//! Client-visible lobby visuals for the deterministic D79 entity IDs:
//! - NPC bodies (`minecraft:mannequin` on 1.21.9+, fake `minecraft:player` before),
//! - Holograms (`minecraft:text_display` per `RenderedHologram`).
//!
//! Spawn, update and removal packets are sent per viewer; D79's ID allocation and tracking
//! (`npc_entities`, `rendered_holograms`, `HologramRegistry`) stay the source of truth.

use mc_proto::ProtocolVersion;
use mc_proto::packets::play::{AddEntity, DataEntry, DataValue, RemoveEntities, SetEntityData};
use mc_text::Component;
use meteus_sim::instance::Instance;
use platform_ui::hologram::RenderedHologram;
use platform_ui::npc::{NpcBody, NpcRegistry, NpcSpec, SkinTexture, Unlisting, npc_uuid};
use platform_ui::npc::{respawn_body, spawn_body};
use platform_ui::skins::Skins;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use uuid::Uuid;

const HOLOGRAM_TEXT_SCALE: f32 = 1.0;

#[derive(Debug, Default)]
pub(crate) struct ViewerVisuals {
    /// The NPCs on screen and the skin each was shown with.
    pub(crate) npcs: HashMap<i32, Option<Arc<SkinTexture>>>,
    /// [`Skins::version`] when they were last compared.
    skins_seen: u64,
    holograms: HashMap<i32, Component>,
}

/// Per-viewer entity state for lobby NPCs and holograms.
#[derive(Debug, Default)]
pub struct LobbyVisuals {
    pub(crate) viewers: HashMap<Uuid, ViewerVisuals>,
    /// Legacy fake-player tab-list entries awaiting `PlayerInfoRemove` after the skin loads.
    pub(crate) unlisting: Unlisting,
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

        // The skins go round the NPCs in their order; the cosmetics NPC is the viewer.
        let mut cast = 0..;
        let places: Vec<Option<usize>> = npcs
            .all()
            .iter()
            .map(|spec| if spec.is_viewer() { None } else { cast.next() })
            .collect();
        let mut desired_npcs: Vec<(i32, &NpcSpec, Option<usize>)> = npc_entities
            .iter()
            .filter_map(|(&eid, &idx)| npcs.all().get(idx).map(|spec| (eid, spec, places[idx])))
            .collect();
        desired_npcs.sort_by_key(|(eid, ..)| *eid);
        let desired_npc_ids: HashSet<i32> = desired_npcs.iter().map(|(eid, ..)| *eid).collect();

        let desired_holos: HashMap<i32, &RenderedHologram> =
            holograms.iter().map(|h| (h.entity_id, h)).collect();

        {
            let viewer_state = self.viewers.entry(viewer).or_default();
            let mut removed_npcs: Vec<i32> = viewer_state
                .npcs
                .keys()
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

            let skins = Skins::of(inst);
            let same_skins = viewer_state.skins_seen == skins.version();
            viewer_state.skins_seen = skins.version();
            for (eid, spec, cast) in desired_npcs {
                let shown = viewer_state.npcs.get(&eid);
                if shown.is_some() && same_skins {
                    continue;
                }
                let skin = match cast {
                    Some(place) => skins.cast(place),
                    None => skins.viewer(inst, viewer),
                };
                if shown == Some(&skin) {
                    continue;
                }
                let uuid = npc_uuid(&spec.id);
                let body = NpcBody {
                    entity_id: eid,
                    uuid,
                    name: &spec.id,
                    pos: [spec.x, spec.y, spec.z],
                    yaw: spec.yaw,
                    pitch: spec.pitch,
                    skin: skin.as_deref(),
                };
                let show = if shown.is_some() { respawn_body } else { spawn_body };
                if show(inst, viewer, version, &body) {
                    self.unlisting.schedule(inst, viewer, uuid);
                }
                viewer_state.npcs.insert(eid, skin);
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
        self.unlisting.finish(inst, viewer);
        let Some(state) = self.viewers.remove(&viewer) else {
            return;
        };
        let mut ids: Vec<i32> = state
            .npcs
            .into_keys()
            .chain(state.holograms.into_keys())
            .collect();
        if !ids.is_empty() {
            ids.sort_unstable();
            inst.send_packet_to(viewer, &RemoveEntities(ids));
        }
    }

    /// Removes the tab list entries of old clients' fake players once their time has come.
    pub fn tick(&mut self, inst: &Instance) {
        self.unlisting.tick(inst);
    }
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
