//! Lobby/hub NPC definitions (`npcs[]` in JSON configs) and version-aware spawn representation:
//! Mannequin entities on `1.21.9+` (`>= V773`), fake player entities on older versions.

use crate::lang::Messages;
use mc_proto::ProtocolVersion;
use mc_proto::buf::Writer;
use mc_proto::packets::display::{SetPlayerTeam, TeamAction, TeamParams, TeamRule};
use mc_proto::packets::login::{GameProfile, Property};
use mc_proto::packets::play::{
    AddEntity, DataEntry, DataValue, PlayerInfoEntry, PlayerInfoRemove, PlayerInfoUpdate, RemoveEntities,
    RotateHead, SetEntityData, info_action,
};
use mc_text::minimessage::Placeholder;
use mc_text::{Color, Component};
use meteus_sim::instance::Instance;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Old clients keep a fake player's entry this long, so that they have met the entity (and
/// taken its skin) even when the area around it was still loading.
pub const UNLIST_DELAY_TICKS: u64 = 100;
/// Every skin layer: cape, jacket, sleeves, trousers and hat.
const ALL_SKIN_LAYERS: i8 = 0x7F;
/// The scoreboard team that keeps the profile names of fake players from showing.
const NAMELESS_TEAM: &str = "meteus_npc";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkinTexture {
    pub value: String,
    pub signature: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum NpcAction {
    Game {
        game: String,
        #[serde(default)]
        mode: Option<String>,
    },
    Menu {
        menu: String,
    },
    Command {
        command: String,
    },
    Lobby,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NpcSpec {
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    #[serde(default)]
    pub yaw: f32,
    #[serde(default)]
    pub pitch: f32,
    pub title: String,
    pub action: NpcAction,
}

impl NpcSpec {
    /// Whether the NPC stands for whoever looks at it: the cosmetics.
    pub fn is_viewer(&self) -> bool {
        matches!(&self.action, NpcAction::Menu { menu } if menu.trim().eq_ignore_ascii_case("cosmetics"))
    }

    /// Turns body and head towards a point of the map.
    pub fn look_at(&mut self, x: f64, z: f64) {
        self.yaw = yaw_towards([self.x, self.z], [x, z]);
        self.pitch = 0.0;
    }
}

/// Above an NPC's feet: the large title and the line between it and the head.
pub const TITLE_HEIGHT: f64 = 2.5;
pub const TITLE_SCALE: f32 = 2.4;
pub const LINE_HEIGHT: f64 = 2.12;

/// The two texts over an NPC: its title, and under it the players of the game it leads to or what
/// a click does. Their look is `npc.*` in `content/lang/theme.toml`, for every lobby.
pub fn label(
    messages: &Messages,
    title: &str,
    action: &NpcAction,
    count: Option<usize>,
) -> (Component, Component) {
    let title = messages.parse(title, &[]);
    let line = match (count, action) {
        (Some(n), _) => {
            let mut count = Component::text(n.to_string());
            count.style.color = first_color(&title);
            messages.get("npc.count", &[("count", Placeholder::Component(count))])
        }
        (None, NpcAction::Game { .. } | NpcAction::Command { .. }) => messages.get("npc.join", &[]),
        (None, NpcAction::Menu { .. }) => messages.get("npc.open", &[]),
        (None, NpcAction::Lobby) => messages.get("npc.back", &[]),
    };
    let title = messages.get("npc.title", &[("name", Placeholder::Component(title))]);
    (title, line)
}

/// The colour a text starts with.
fn first_color(c: &Component) -> Option<Color> {
    c.style.color.or_else(|| c.extra.iter().find_map(first_color))
}

/// The yaw at which someone at `from` (x, z) looks at `to`.
pub fn yaw_towards(from: [f64; 2], to: [f64; 2]) -> f32 {
    (from[0] - to[0]).atan2(to[1] - from[1]).to_degrees() as f32
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NpcEntityKind {
    /// Native `minecraft:mannequin` entity (`1.21.9+`, no tab-list fake player cleanup needed).
    Mannequin,
    /// Legacy fake `minecraft:player` (`PlayerInfoUpdate` + `AddEntity(player)` + `PlayerInfoRemove`).
    FakePlayer,
}

pub fn npc_entity_kind(version: ProtocolVersion) -> NpcEntityKind {
    if version >= ProtocolVersion::V773 {
        NpcEntityKind::Mannequin
    } else {
        NpcEntityKind::FakePlayer
    }
}

/// Deterministic UUID derived from an NPC config id so clients cache entities consistently.
pub fn npc_uuid(id: &str) -> Uuid {
    let mut hi: u64 = 0xcbf2_9ce4_8422_2325;
    let mut lo: u64 = 0x9e37_79b9_7f4a_7c15;
    for b in b"meteus:npc:".iter().chain(id.as_bytes()) {
        hi ^= u64::from(*b);
        hi = hi.wrapping_mul(0x0100_0000_01b3);
        lo = lo.wrapping_add(u64::from(*b)).wrapping_mul(0xff51_afd7_ed55_8ccd);
    }
    let raw = ((hi as u128) << 64) | (lo as u128);
    // Set UUID v3/offline version bits (0x3000) and RFC 4122 variant bits.
    let v = (raw & !(0xf000 << 64) & !(0xc000 << 48)) | (0x3000 << 64) | (0x8000 << 48);
    Uuid::from_u128(v)
}

/// A human-shaped NPC as one viewer sees it.
#[derive(Clone, Copy, Debug)]
pub struct NpcBody<'a> {
    pub entity_id: i32,
    pub uuid: Uuid,
    /// Its profile name (never shown).
    pub name: &'a str,
    pub pos: [f64; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub skin: Option<&'a SkinTexture>,
}

fn pack_degrees(deg: f32) -> u8 {
    ((deg.rem_euclid(360.0) * 256.0 / 360.0).round() as u32 & 0xFF) as u8
}

fn entry(index: u8, serializer: i32, value: DataValue) -> DataEntry {
    DataEntry {
        index,
        serializer,
        value,
    }
}

/// `ResolvableProfile`: a complete profile without a texture, cape, elytra or model override.
fn mannequin_profile(v: ProtocolVersion, profile: &GameProfile) -> DataEntry {
    let mut raw = Vec::with_capacity(128);
    raw.put_bool(true);
    profile.write(&mut raw);
    raw.extend([0; 4]);
    entry(
        17,
        mc_proto::entity_data::resolvable_profile(v),
        DataValue::Raw(raw),
    )
}

/// Shows the NPC to one viewer. `true` for a fake player (old clients), whose tab list entry has
/// to be removed after [`UNLIST_DELAY_TICKS`].
pub fn spawn_body(inst: &Instance, viewer: Uuid, v: ProtocolVersion, body: &NpcBody<'_>) -> bool {
    let kind = npc_entity_kind(v);
    let type_name = match kind {
        NpcEntityKind::Mannequin => "minecraft:mannequin",
        NpcEntityKind::FakePlayer => "minecraft:player",
    };
    let Some(entity_type) = inst.entity_type_id_for(viewer, type_name) else {
        return false;
    };
    let name: String = if body.name.is_empty() {
        "NPC".to_owned()
    } else {
        body.name.chars().take(16).collect()
    };
    let profile = GameProfile {
        id: body.uuid,
        name: name.clone(),
        properties: body
            .skin
            .map(|skin| Property {
                name: "textures".to_owned(),
                value: skin.value.clone(),
                signature: skin.signature.clone(),
            })
            .into_iter()
            .collect(),
    };
    let entries = match kind {
        NpcEntityKind::Mannequin => vec![
            entry(16, 0, DataValue::Byte(ALL_SKIN_LAYERS)),
            mannequin_profile(v, &profile),
            // Immovable, and no line under a name.
            entry(18, 8, DataValue::Bool(true)),
            entry(19, 6, DataValue::OptComponent(None)),
        ],
        NpcEntityKind::FakePlayer => {
            let none = Component::empty().to_nbt(v.number());
            inst.send_packet_to(
                viewer,
                &SetPlayerTeam {
                    name: NAMELESS_TEAM.to_owned(),
                    action: TeamAction::Add(
                        TeamParams {
                            display: none.clone(),
                            options: 0,
                            nametag: TeamRule::Never,
                            collision: TeamRule::Never,
                            color: 15,
                            prefix: none.clone(),
                            suffix: none,
                        },
                        vec![name],
                    ),
                },
            );
            inst.send_packet_to(
                viewer,
                &PlayerInfoUpdate {
                    actions: info_action::ADD_PLAYER | info_action::UPDATE_LISTED,
                    entries: vec![PlayerInfoEntry {
                        uuid: body.uuid,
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
            vec![entry(17, 0, DataValue::Byte(ALL_SKIN_LAYERS))]
        }
    };
    let yaw = pack_degrees(body.yaw);
    inst.send_packet_to(
        viewer,
        &AddEntity {
            id: body.entity_id,
            uuid: body.uuid,
            entity_type,
            pos: body.pos,
            velocity: [0.0; 3],
            pitch: pack_degrees(body.pitch),
            yaw,
            head_yaw: yaw,
            data: 0,
        },
    );
    inst.send_packet_to(
        viewer,
        &SetEntityData {
            entity_id: body.entity_id,
            entries,
        },
    );
    inst.send_packet_to(
        viewer,
        &RotateHead {
            id: body.entity_id,
            head_yaw: yaw,
        },
    );
    kind == NpcEntityKind::FakePlayer
}

/// Shows the NPC again with another skin, which clients only read when it appears.
pub fn respawn_body(inst: &Instance, viewer: Uuid, v: ProtocolVersion, body: &NpcBody<'_>) -> bool {
    inst.send_packet_to(viewer, &RemoveEntities(vec![body.entity_id]));
    if npc_entity_kind(v) == NpcEntityKind::FakePlayer {
        inst.send_packet_to(viewer, &PlayerInfoRemove(vec![body.uuid]));
    }
    spawn_body(inst, viewer, v, body)
}

/// Tab list entries of fake players that are still to be removed.
#[derive(Clone, Debug, Default)]
pub struct Unlisting(Vec<(Uuid, Uuid, u64)>);

impl Unlisting {
    /// The entry of `npc` at `viewer` goes some time from now.
    pub fn schedule(&mut self, inst: &Instance, viewer: Uuid, npc: Uuid) {
        self.0.retain(|(at, id, _)| (*at, *id) != (viewer, npc));
        self.0.push((viewer, npc, inst.ticks() + UNLIST_DELAY_TICKS));
    }

    pub fn tick(&mut self, inst: &Instance) {
        let now = inst.ticks();
        if self.0.iter().any(|(_, _, due)| *due <= now) {
            self.flush(inst, |_, due| due <= now);
        }
    }

    /// Removes the entries of one viewer right away.
    pub fn finish(&mut self, inst: &Instance, viewer: Uuid) {
        self.flush(inst, |at, _| at == viewer);
    }

    fn flush(&mut self, inst: &Instance, over: impl Fn(Uuid, u64) -> bool) {
        let mut gone: std::collections::HashMap<Uuid, Vec<Uuid>> = Default::default();
        self.0.retain(|&(viewer, npc, due)| {
            let over = over(viewer, due);
            if over {
                gone.entry(viewer).or_default().push(npc);
            }
            !over
        });
        for (viewer, npcs) in gone {
            inst.send_packet_to(viewer, &PlayerInfoRemove(npcs));
        }
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }
}

#[derive(Clone, Debug)]
pub struct NpcRegistry {
    npcs: Vec<NpcSpec>,
}

impl NpcRegistry {
    pub fn from_specs(npcs: Vec<NpcSpec>) -> Self {
        Self { npcs }
    }

    pub fn all(&self) -> &[NpcSpec] {
        &self.npcs
    }

    pub fn find_by_id(&self, id: &str) -> Option<&NpcSpec> {
        self.npcs.iter().find(|n| n.id == id)
    }

    pub fn find_near(&self, pos: [f64; 3], max_dist: f64) -> Option<&NpcSpec> {
        let max_sq = max_dist * max_dist;
        self.npcs.iter().find(|n| {
            let dx = n.x - pos[0];
            let dy = n.y - pos[1];
            let dz = n.z - pos[2];
            dx * dx + dy * dy + dz * dz <= max_sq
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yaw_follows_the_game_s_compass() {
        // South is 0, west 90, north 180, east -90.
        for (to, yaw) in [
            ([0.0, 5.0], 0.0),
            ([-5.0, 0.0], 90.0),
            ([5.0, 0.0], -90.0),
            ([-5.0, 5.0], 45.0),
        ] {
            assert!((yaw_towards([0.0, 0.0], to) - yaw).abs() < 1e-4, "{to:?}");
        }
        assert!((yaw_towards([0.0, 0.0], [0.0, -5.0]).abs() - 180.0).abs() < 1e-4);
        let look = mc_types::mth::view_vector(yaw_towards([12.5, -33.5], [0.0, 0.0]), 0.0);
        let len = 12.5f64.hypot(33.5);
        assert!((look[0] + 12.5 / len).abs() < 1e-3 && (look[2] - 33.5 / len).abs() < 1e-3);
    }
}
