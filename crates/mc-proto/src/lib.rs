//! Minecraft Java Edition protocol for METEUS (layer L2).
//!
//! * [`buf`]: reading and writing protocol primitives (VarInt, strings, positions, NBT, ...).
//! * [`frame`]: length framing and zlib compression of whole packets.
//! * [`crypto`]: AES-128-CFB8 stream encryption used after login.
//! * [`version`]: the supported protocols (765 = 1.20.3/1.20.4 .. 779 = 26.4.1).
//! * [`ids`]: packet ids per protocol, generated from vanilla reports (`cargo xtask gen`).
//! * [`packets`]: packet structs in one canonical form; each packet encodes and
//!   decodes itself for any supported protocol.

pub mod buf;
pub mod crypto;
pub mod entity_data;
pub mod frame;
pub mod ids;
pub mod packets;
pub mod version;

pub use buf::{ProtoError, Reader, Writer};
pub use version::ProtocolVersion;

/// Connection state (vanilla `ConnectionProtocol`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum State {
    Handshake,
    Status,
    Login,
    Configuration,
    Play,
}

/// Packet direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Direction {
    Serverbound,
    Clientbound,
}
