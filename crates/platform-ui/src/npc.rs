//! Lobby/hub NPC definitions (`npcs[]` in JSON configs) and version-aware spawn representation:
//! Mannequin entities on `1.21.9+` (`>= V773`), fake player entities on older versions.

use mc_proto::ProtocolVersion;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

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
    #[serde(default)]
    pub subtitle: Option<String>,
    pub action: NpcAction,
    #[serde(default)]
    pub skin: Option<SkinTexture>,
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
