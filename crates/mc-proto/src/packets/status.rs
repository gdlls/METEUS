use super::{Packet, empty_packet, value_packet};
use crate::ProtocolVersion;
use crate::buf::{Reader, Result, Writer};
use crate::ids::PacketKind;

empty_packet!(
    /// `minecraft:status_request`
    StatusRequest,
    StatusServerboundStatusRequest
);

/// `minecraft:status_response`: the server-list JSON (version, players, description, favicon).
#[derive(Clone, Debug, PartialEq)]
pub struct StatusResponse {
    pub json: String,
}

impl Packet for StatusResponse {
    const KIND: PacketKind = PacketKind::StatusClientboundStatusResponse;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        out.put_string(&self.json);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Ok(Self {
            json: r.string(32767)?,
        })
    }
}

value_packet!(
    /// `minecraft:ping_request` (status)
    PingRequest,
    StatusServerboundPingRequest,
    i64,
    put_i64,
    i64
);
value_packet!(
    /// `minecraft:pong_response` (status)
    PongResponse,
    StatusClientboundPongResponse,
    i64,
    put_i64,
    i64
);
