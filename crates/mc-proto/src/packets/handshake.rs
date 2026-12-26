use super::Packet;
use crate::ProtocolVersion;
use crate::buf::{ProtoError, Reader, Result, Writer};
use crate::ids::PacketKind;

/// What the client wants after the handshake.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Intent {
    Status,
    Login,
    /// 1.20.5+ server transfer.
    Transfer,
}

/// `minecraft:intention`. Its layout never changes; the protocol field is raw because the
/// client may speak a version we do not support.
#[derive(Clone, Debug, PartialEq)]
pub struct Intention {
    pub protocol: i32,
    pub host: String,
    pub port: u16,
    pub intent: Intent,
}

impl Packet for Intention {
    const KIND: PacketKind = PacketKind::HandshakeServerboundIntention;

    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        out.put_varint(self.protocol);
        out.put_string(&self.host);
        out.put_u16(self.port);
        out.put_varint(match self.intent {
            Intent::Status => 1,
            Intent::Login => 2,
            Intent::Transfer => 3,
        });
        Ok(())
    }

    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        let protocol = r.varint()?;
        // 26.4+ clients append `?key=value` parameters, past the old limit of 255.
        let host = r.string(32767)?;
        let port = r.u16()?;
        let intent = match r.varint()? {
            1 => Intent::Status,
            2 => Intent::Login,
            3 => Intent::Transfer,
            n => return Err(ProtoError::Invalid(format!("intent {n}"))),
        };
        Ok(Self {
            protocol,
            host,
            port,
            intent,
        })
    }
}

impl Intention {
    /// Host name without the Forge/BungeeCord suffixes some clients append after a NUL and
    /// without the parameters 26.4+ clients append after a question mark.
    pub fn clean_host(&self) -> &str {
        let h = self.host.split(['\0', '?']).next().unwrap_or("");
        h.strip_suffix('.').unwrap_or(h)
    }
}
