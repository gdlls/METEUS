//! Packet ids per protocol version (generated tables in `gen/packet_ids.rs`).

#[path = "gen/packet_ids.rs"]
mod generated;

pub use generated::{ALL, INFO, KIND_COUNT, PacketKind};

use crate::{Direction, ProtocolVersion, State};
use std::sync::OnceLock;

impl PacketKind {
    pub fn state(self) -> State {
        INFO[self as usize].0
    }
    pub fn direction(self) -> Direction {
        INFO[self as usize].1
    }
    /// Vanilla resource name, e.g. `minecraft:add_entity`.
    pub fn name(self) -> &'static str {
        INFO[self as usize].2
    }
    /// Packet id in protocol `v`, or `None` if the packet does not exist there.
    pub fn id(self, v: ProtocolVersion) -> Option<i32> {
        let id = generated::IDS[self as usize][v.index()];
        (id >= 0).then_some(id as i32)
    }
}

fn state_index(s: State) -> usize {
    match s {
        State::Handshake => 0,
        State::Status => 1,
        State::Login => 2,
        State::Configuration => 3,
        State::Play => 4,
    }
}

type Reverse = Vec<Vec<Option<PacketKind>>>; // [version*10+state*2+dir][id] (10 = five states, two directions)

fn reverse() -> &'static Reverse {
    static R: OnceLock<Reverse> = OnceLock::new();
    R.get_or_init(|| {
        let mut r: Reverse = vec![Vec::new(); ProtocolVersion::ALL.len() * 5 * 2];
        for kind in ALL {
            for v in ProtocolVersion::ALL {
                if let Some(id) = kind.id(v) {
                    let d = matches!(kind.direction(), Direction::Clientbound) as usize;
                    let slot = &mut r[v.index() * 10 + state_index(kind.state()) * 2 + d];
                    if slot.len() <= id as usize {
                        slot.resize(id as usize + 1, None);
                    }
                    slot[id as usize] = Some(kind);
                }
            }
        }
        r
    })
}

/// The packet kind for `id` in a given protocol, state and direction.
pub fn kind_of(v: ProtocolVersion, state: State, dir: Direction, id: i32) -> Option<PacketKind> {
    let d = matches!(dir, Direction::Clientbound) as usize;
    let slot = &reverse()[v.index() * 10 + state_index(state) * 2 + d];
    usize::try_from(id)
        .ok()
        .and_then(|i| slot.get(i).copied().flatten())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_every_id() {
        for v in ProtocolVersion::ALL {
            for kind in ALL {
                if let Some(id) = kind.id(v) {
                    assert_eq!(kind_of(v, kind.state(), kind.direction(), id), Some(kind));
                }
            }
        }
    }

    #[test]
    fn known_ids() {
        // Handshake intention is id 0 everywhere.
        assert_eq!(
            PacketKind::HandshakeServerboundIntention.id(ProtocolVersion::V765),
            Some(0)
        );
        // login_finished replaced game_profile in 1.21.2.
        assert_eq!(
            PacketKind::LoginClientboundGameProfile.id(ProtocolVersion::V768),
            None
        );
        assert_eq!(
            PacketKind::LoginClientboundLoginFinished.id(ProtocolVersion::V774),
            Some(2)
        );
        assert_eq!(
            PacketKind::PlayClientboundAddEntity.id(ProtocolVersion::V774),
            Some(1)
        );
    }
}
