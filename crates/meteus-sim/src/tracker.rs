//! Port of vanilla `ServerEntity.sendChanges` (position/rotation/metadata updates sent to
//! the players tracking an entity), plus tracking-range checks from `ChunkMap.TrackedEntity`.

use mc_proto::buf::pack_degrees;

/// Vanilla `VecDeltaCodec.encode`: `Math.round(v * 4096)`.
pub fn encode(v: f64) -> i64 {
    (v * 4096.0 + 0.5).floor() as i64
}

/// What to send this tick for one tracked entity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Movement {
    None,
    Pos([i16; 3]),
    Rot(u8, u8),
    PosRot([i16; 3], u8, u8),
    /// Absolute sync (`entity_position_sync` / legacy teleport).
    Sync,
}

/// Per-entity tracker state (vanilla `ServerEntity` fields).
#[derive(Clone, Debug)]
pub struct EntityTracker {
    pub update_interval: u32,
    base: [f64; 3],
    last_yrot: u8,
    last_xrot: u8,
    last_head: u8,
    tick_count: u32,
    teleport_delay: u32,
    was_on_ground: bool,
    pub force_resync: bool,
    /// `entity.needsSync` (teleports, knockback).
    pub needs_sync: bool,
    /// `EntityType.trackDeltas`: velocity changes are sent (`set_entity_motion`).
    pub track_delta: bool,
    last_motion: [f64; 3],
}

/// The decisions of one `sendChanges` call.
pub struct Changes {
    pub movement: Movement,
    pub head: Option<u8>,
    /// Metadata must be sent now (dirty and this is an update tick or forced).
    pub send_data: bool,
    /// Velocity to send before the movement packet (vanilla order).
    pub motion: Option<[f64; 3]>,
}

impl Changes {
    pub const NONE: Changes = Changes {
        movement: Movement::None,
        head: None,
        send_data: false,
        motion: None,
    };

    /// Nothing to tell anyone.
    pub fn is_none(&self) -> bool {
        self.movement == Movement::None && self.head.is_none() && !self.send_data && self.motion.is_none()
    }
}

impl EntityTracker {
    pub fn new(
        update_interval: u32,
        pos: [f64; 3],
        yaw: f32,
        pitch: f32,
        head: f32,
        on_ground: bool,
    ) -> Self {
        Self {
            update_interval: update_interval.max(1),
            base: pos,
            last_yrot: pack_degrees(yaw),
            last_xrot: pack_degrees(pitch),
            last_head: pack_degrees(head),
            tick_count: 0,
            teleport_delay: 0,
            was_on_ground: on_ground,
            force_resync: false,
            needs_sync: false,
            track_delta: false,
            last_motion: [0.0; 3],
        }
    }

    /// Velocity tracking for entities whose type tracks deltas (items, projectiles).
    pub fn tracking_delta(mut self, motion: [f64; 3]) -> Self {
        self.track_delta = true;
        self.last_motion = motion;
        self
    }

    /// One tick, with players tracking the entity. `data_dirty` = entity data changed.
    pub fn send_changes(
        &mut self,
        pos: [f64; 3],
        yaw: f32,
        pitch: f32,
        head: f32,
        on_ground: bool,
        data_dirty: bool,
    ) -> Changes {
        self.send_changes_moving(pos, yaw, pitch, head, on_ground, data_dirty, [0.0; 3])
    }

    /// `sendChanges` with the entity's current velocity.
    #[allow(clippy::too_many_arguments)]
    pub fn send_changes_moving(
        &mut self,
        pos: [f64; 3],
        yaw: f32,
        pitch: f32,
        head: f32,
        on_ground: bool,
        data_dirty: bool,
        motion: [f64; 3],
    ) -> Changes {
        let mut ch = Changes::NONE;
        if self.force_resync
            || self.tick_count.is_multiple_of(self.update_interval)
            || self.needs_sync
            || data_dirty
        {
            let b = pack_degrees(yaw);
            let b1 = pack_degrees(pitch);
            // Vanilla compares the signed bytes: any change counts.
            let rotated = b != self.last_yrot || b1 != self.last_xrot;
            self.teleport_delay += 1;
            let d = [
                pos[0] - self.base[0],
                pos[1] - self.base[1],
                pos[2] - self.base[2],
            ];
            let moved = d[0] * d[0] + d[1] * d[1] + d[2] * d[2] >= 7.62939453125E-6;
            let pos_update = moved || self.tick_count.is_multiple_of(60);
            let l = [
                encode(pos[0]) - encode(self.base[0]),
                encode(pos[1]) - encode(self.base[1]),
                encode(pos[2]) - encode(self.base[2]),
            ];
            let out_of_range = l.iter().any(|v| *v < -32768 || *v > 32767);
            let (mut set_base, mut set_rot) = (false, false);
            if self.force_resync
                || out_of_range
                || self.teleport_delay > 400
                || self.was_on_ground != on_ground
            {
                self.was_on_ground = on_ground;
                self.teleport_delay = 0;
                ch.movement = Movement::Sync;
                set_base = true;
                set_rot = true;
            } else if pos_update || rotated {
                let short = [l[0] as i16, l[1] as i16, l[2] as i16];
                if pos_update && rotated {
                    ch.movement = Movement::PosRot(short, b, b1);
                    set_base = true;
                    set_rot = true;
                } else if pos_update {
                    ch.movement = Movement::Pos(short);
                    set_base = true;
                } else {
                    ch.movement = Movement::Rot(b, b1);
                    set_rot = true;
                }
            }
            if self.needs_sync || self.track_delta {
                let m = self.last_motion;
                let d = (motion[0] - m[0]).powi(2) + (motion[1] - m[1]).powi(2) + (motion[2] - m[2]).powi(2);
                let len = motion[0] * motion[0] + motion[1] * motion[1] + motion[2] * motion[2];
                if d > 1.0E-7 || (d > 0.0 && len == 0.0) {
                    self.last_motion = motion;
                    ch.motion = Some(motion);
                }
            }
            ch.send_data = data_dirty;
            if set_base {
                self.base = pos;
            }
            if set_rot {
                self.last_yrot = b;
                self.last_xrot = b1;
            }
            let b2 = pack_degrees(head);
            if b2 != self.last_head {
                ch.head = Some(b2);
                self.last_head = b2;
            }
            self.needs_sync = false;
            self.force_resync = false;
        }
        self.tick_count += 1;
        ch
    }

    /// No players track the entity: keep the baseline current (Paper fast path).
    pub fn idle(&mut self, pos: [f64; 3], yaw: f32, pitch: f32, head: f32) {
        self.idle_moving(pos, yaw, pitch, head, [0.0; 3]);
    }

    pub fn idle_moving(&mut self, pos: [f64; 3], yaw: f32, pitch: f32, head: f32, motion: [f64; 3]) {
        self.last_motion = motion;
        self.base = pos;
        self.last_yrot = pack_degrees(yaw);
        self.last_xrot = pack_degrees(pitch);
        self.last_head = pack_degrees(head);
        self.needs_sync = false;
        self.force_resync = false;
        self.tick_count += 1;
    }
}

/// Vanilla tracking check: horizontal distance within `min(range, view * 16)`.
pub fn in_range(viewer: [f64; 3], target: [f64; 3], range: i32, view_distance: i32) -> bool {
    let r = range.min(view_distance * 16) as f64;
    let (dx, dz) = (viewer[0] - target[0], viewer[2] - target[2]);
    dx * dx + dz * dz <= r * r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cadence_matches_vanilla() {
        let mut t = EntityTracker::new(2, [0.0, 64.0, 0.0], 0.0, 0.0, 0.0, true);
        // Tick 0 is an update tick and a multiple of 60: position update even without moving.
        assert_eq!(
            t.send_changes([0.0, 64.0, 0.0], 0.0, 0.0, 0.0, true, false)
                .movement,
            Movement::Pos([0, 0, 0])
        );
        // Tick 1: not an update tick.
        assert_eq!(
            t.send_changes([1.0, 64.0, 0.0], 0.0, 0.0, 0.0, true, false)
                .movement,
            Movement::None
        );
        // Tick 2: moved one block -> delta 4096.
        assert_eq!(
            t.send_changes([1.0, 64.0, 0.0], 0.0, 0.0, 0.0, true, false)
                .movement,
            Movement::Pos([4096, 0, 0])
        );
        // Landing state change forces an absolute sync.
        t.send_changes([1.0, 64.0, 0.0], 0.0, 0.0, 0.0, true, false);
        assert_eq!(
            t.send_changes([1.0, 65.0, 0.0], 0.0, 0.0, 0.0, false, false)
                .movement,
            Movement::Sync
        );
        // Rotation only.
        t.send_changes([1.0, 65.0, 0.0], 0.0, 0.0, 0.0, false, false);
        assert_eq!(
            t.send_changes([1.0, 65.0, 0.0], 90.0, 0.0, 90.0, false, false)
                .movement,
            Movement::Rot(64, 0)
        );
    }
}
