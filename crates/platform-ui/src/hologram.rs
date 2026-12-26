//! Text-display holograms with strict ID deduplication and per-instance resynchronization.
//!
//! Fixes both Section 9 bugs:
//! 1. Parkour holograms being spawned 3x on world/reload: inserting with an existing `HologramId`
//!    updates in place rather than spawning duplicate entities.
//! 2. Personal holograms missing after instance transfers: `resync_player` re-emits every global
//!    and personal hologram belonging to the player's current world/instance.

use crate::lang::Messages;
use mc_text::Component;
use mc_text::layout::join_lines;
use mc_text::minimessage::Placeholder;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use uuid::Uuid;

const LINE_HEIGHT: f64 = 0.3;
/// Blocks between the lines of a text display of scale 1.
const TEXT_LINE: f64 = 0.25;
/// Leaderboards are a little smaller than other holograms.
pub const BOARD_SCALE: f32 = 0.9;
/// From the place in a lobby's configuration down to the first line of a leaderboard.
const BOARD_DROP: f64 = 0.6;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct HologramId(pub String);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HologramSpec {
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub lines: Vec<String>,
    #[serde(default, rename = "perPlayer")]
    pub per_player: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HologramEntry {
    pub id: HologramId,
    pub world: String,
    pub pos: [f64; 3],
    pub raw_lines: Vec<String>,
    /// Lines that are not a template, in place of `raw_lines`.
    pub lines: Vec<Component>,
    pub per_player: bool,
    pub scale: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RenderedHologram {
    pub id: HologramId,
    pub entity_id: i32,
    pub pos: [f64; 3],
    pub scale: f32,
    pub text: Component,
}

/// Manages global and per-player holograms without duplicate entities.
#[derive(Debug)]
pub struct HologramRegistry {
    next_entity_id: i32,
    entries: HashMap<HologramId, HologramEntry>,
    order: Vec<HologramId>,
    global_ids: HashMap<HologramId, i32>,
    personal_ids: HashMap<(HologramId, Uuid), i32>,
}

/// The lower edge of a leaderboard of this many lines whose place in the configuration is `top`.
pub fn board_pos(top: [f64; 3], lines: usize) -> [f64; 3] {
    let height = lines as f64 * TEXT_LINE * f64::from(BOARD_SCALE);
    [top[0], top[1] - BOARD_DROP - height, top[2]]
}

impl Default for HologramRegistry {
    fn default() -> Self {
        Self::new(100_000)
    }
}

impl HologramRegistry {
    pub fn new(first_entity_id: i32) -> Self {
        Self {
            next_entity_id: first_entity_id,
            entries: HashMap::new(),
            order: Vec::new(),
            global_ids: HashMap::new(),
            personal_ids: HashMap::new(),
        }
    }

    fn alloc_id(&mut self) -> i32 {
        let id = self.next_entity_id;
        self.next_entity_id += 1;
        id
    }

    pub fn count(&self) -> usize {
        self.entries.len()
    }

    /// Inserts or replaces in-place by `id` (never duplicates parkour or lobby holograms).
    pub fn upsert(
        &mut self,
        id: impl Into<String>,
        world: impl Into<String>,
        top_pos: [f64; 3],
        raw_lines: Vec<String>,
        per_player: bool,
    ) {
        let hid = HologramId(id.into());
        let base_pos = [
            top_pos[0],
            top_pos[1] - (raw_lines.len() as f64) * LINE_HEIGHT,
            top_pos[2],
        ];
        if let Some(existing) = self.entries.get_mut(&hid) {
            let was_personal = existing.per_player;
            existing.world = world.into();
            existing.pos = base_pos;
            existing.raw_lines = raw_lines;
            existing.lines.clear();
            existing.per_player = per_player;
            existing.scale = 1.0;
            if was_personal != per_player {
                self.global_ids.remove(&hid);
                self.personal_ids.retain(|(k, _), _| k != &hid);
            }
        } else {
            self.order.push(hid.clone());
            self.entries.insert(
                hid.clone(),
                HologramEntry {
                    id: hid.clone(),
                    world: world.into(),
                    pos: base_pos,
                    raw_lines,
                    lines: Vec::new(),
                    per_player,
                    scale: 1.0,
                },
            );
        }
        if !per_player && !self.global_ids.contains_key(&hid) {
            let eid = self.alloc_id();
            self.global_ids.insert(hid, eid);
        }
    }

    /// One finished text for everyone whose lower edge is at `pos`, `scale` times the usual size
    /// (the texts over NPCs).
    pub fn upsert_text(
        &mut self,
        id: impl Into<String>,
        world: impl Into<String>,
        pos: [f64; 3],
        text: Component,
        scale: f32,
    ) {
        let id = id.into();
        self.upsert(id.clone(), world, pos, Vec::new(), false);
        if let Some(e) = self.entries.get_mut(&HologramId(id)) {
            e.pos = pos;
            e.lines = vec![text];
            e.scale = scale;
        }
    }

    /// A leaderboard for everyone, with finished lines.
    pub fn upsert_lines(
        &mut self,
        id: impl Into<String>,
        world: impl Into<String>,
        top_pos: [f64; 3],
        lines: Vec<Component>,
    ) {
        let id = id.into();
        self.upsert(
            id.clone(),
            world,
            top_pos,
            vec![String::new(); lines.len()],
            false,
        );
        if let Some(e) = self.entries.get_mut(&HologramId(id)) {
            e.pos = board_pos(top_pos, lines.len());
            e.lines = lines;
            e.scale = BOARD_SCALE;
        }
    }

    pub fn upsert_spec(&mut self, world: &str, spec: &HologramSpec) {
        self.upsert(
            spec.id.clone(),
            world.to_owned(),
            [spec.x, spec.y, spec.z],
            spec.lines.clone(),
            spec.per_player,
        );
    }

    pub fn remove(&mut self, id: &str) -> Vec<i32> {
        let hid = HologramId(id.to_owned());
        self.entries.remove(&hid);
        self.order.retain(|k| k != &hid);
        let mut removed = Vec::new();
        if let Some(eid) = self.global_ids.remove(&hid) {
            removed.push(eid);
        }
        self.personal_ids.retain(|(k, _), eid| {
            if k == &hid {
                removed.push(*eid);
                false
            } else {
                true
            }
        });
        removed
    }

    pub fn remove_player(&mut self, player: Uuid) -> Vec<i32> {
        let mut removed = Vec::new();
        self.personal_ids.retain(|(_, u), eid| {
            if *u == player {
                removed.push(*eid);
                false
            } else {
                true
            }
        });
        removed
    }

    /// Computes every global and per-player hologram visible to `player` in `world` on join or
    /// instance transfer, ensuring personal holograms are never lost across moves.
    pub fn resync_player(
        &mut self,
        player: Uuid,
        player_name: &str,
        world: &str,
        messages: &Messages,
    ) -> Vec<RenderedHologram> {
        let ids = self.order.clone();
        let mut out = Vec::new();
        for hid in ids {
            let Some(entry) = self.entries.get(&hid).cloned() else {
                continue;
            };
            if entry.world != world {
                continue;
            }
            let entity_id = if entry.per_player {
                if let Some(&eid) = self.personal_ids.get(&(hid.clone(), player)) {
                    eid
                } else {
                    let eid = self.alloc_id();
                    self.personal_ids.insert((hid.clone(), player), eid);
                    eid
                }
            } else if let Some(&eid) = self.global_ids.get(&hid) {
                eid
            } else {
                let eid = self.alloc_id();
                self.global_ids.insert(hid.clone(), eid);
                eid
            };

            let combined = if entry.lines.is_empty() {
                let args = [("player", Placeholder::Text(player_name.to_owned()))];
                join_lines(entry.raw_lines.iter().map(|line| messages.parse(line, &args)))
            } else {
                join_lines(entry.lines)
            };
            out.push(RenderedHologram {
                id: hid,
                entity_id,
                pos: entry.pos,
                scale: entry.scale,
                text: combined,
            });
        }
        out
    }
}
