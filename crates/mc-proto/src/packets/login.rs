use super::{Packet, empty_packet};
use crate::ProtocolVersion;
use crate::buf::{ProtoError, Reader, Result, Writer};
use crate::ids::PacketKind;
use uuid::Uuid;

/// `minecraft:hello` (serverbound): the player's name and (offline-mode) UUID.
#[derive(Clone, Debug, PartialEq)]
pub struct Hello {
    pub name: String,
    pub uuid: Uuid,
}

impl Packet for Hello {
    const KIND: PacketKind = PacketKind::LoginServerboundHello;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        out.put_string(&self.name);
        out.put_uuid(self.uuid);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Ok(Self {
            name: r.string(16)?,
            uuid: r.uuid()?,
        })
    }
}

/// `minecraft:hello` (clientbound): encryption request. An RSA key and a challenge before
/// 26.4, an X25519 key exchange since.
#[derive(Clone, Debug, PartialEq)]
pub struct EncryptionRequest {
    /// 26.4+: goes into the derived keys.
    pub salt: i64,
    pub server_id: String,
    /// `SubjectPublicKeyInfo` DER (RSA, or X25519 since 26.4).
    pub public_key: Vec<u8>,
    /// Before 26.4.
    pub challenge: Vec<u8>,
    /// 1.20.5+: whether the client must call the Mojang session server.
    pub should_authenticate: bool,
}

impl Packet for EncryptionRequest {
    const KIND: PacketKind = PacketKind::LoginClientboundHello;
    fn write(&self, out: &mut Vec<u8>, v: ProtocolVersion) -> Result<()> {
        if v >= ProtocolVersion::V778 {
            out.put_i64(self.salt);
        }
        out.put_string(&self.server_id);
        out.put_byte_array(&self.public_key);
        if v < ProtocolVersion::V778 {
            out.put_byte_array(&self.challenge);
        }
        if v >= ProtocolVersion::V766 {
            out.put_bool(self.should_authenticate);
        }
        Ok(())
    }
    fn read(r: &mut Reader<'_>, v: ProtocolVersion) -> Result<Self> {
        Ok(Self {
            salt: if v >= ProtocolVersion::V778 { r.i64()? } else { 0 },
            server_id: r.string(20)?,
            public_key: r.byte_array(1024)?.to_vec(),
            challenge: if v >= ProtocolVersion::V778 {
                Vec::new()
            } else {
                r.byte_array(1024)?.to_vec()
            },
            should_authenticate: if v >= ProtocolVersion::V766 {
                r.bool()?
            } else {
                true
            },
        })
    }
}

/// `minecraft:key`: the client's half of the key exchange.
#[derive(Clone, Debug, PartialEq)]
pub enum Key {
    /// Before 26.4: shared secret and challenge, both RSA encrypted.
    Rsa {
        shared_secret: Vec<u8>,
        challenge: Vec<u8>,
    },
    /// 26.4+: the client's X25519 key (`SubjectPublicKeyInfo` DER) and an HMAC over the exchange.
    X25519 { public_key: Vec<u8>, digest: [u8; 32] },
}

impl Packet for Key {
    const KIND: PacketKind = PacketKind::LoginServerboundKey;
    fn write(&self, out: &mut Vec<u8>, v: ProtocolVersion) -> Result<()> {
        match self {
            Key::Rsa {
                shared_secret,
                challenge,
            } if v < ProtocolVersion::V778 => {
                out.put_byte_array(shared_secret);
                out.put_byte_array(challenge);
            }
            Key::X25519 { public_key, digest } if v >= ProtocolVersion::V778 => {
                out.put_byte_array(public_key);
                out.put_slice(digest);
            }
            _ => return Err(ProtoError::NotInVersion("this key exchange")),
        }
        Ok(())
    }
    fn read(r: &mut Reader<'_>, v: ProtocolVersion) -> Result<Self> {
        if v >= ProtocolVersion::V778 {
            let public_key = r.byte_array(1024)?.to_vec();
            let mut digest = [0; 32];
            digest.copy_from_slice(r.bytes(32)?);
            return Ok(Key::X25519 { public_key, digest });
        }
        Ok(Key::Rsa {
            shared_secret: r.byte_array(1024)?.to_vec(),
            challenge: r.byte_array(1024)?.to_vec(),
        })
    }
}

/// Connection options of the 26.4+ login (bit set).
pub mod connection_option {
    pub const ENCRYPTION: u8 = 1;
    pub const COMPRESSION: u8 = 2;
}

/// `minecraft:apply_options` (26.4+): the client turns the options on (for what it receives
/// at once, for what it sends after its `options_applied`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ApplyOptions(pub u8);

impl Packet for ApplyOptions {
    const KIND: PacketKind = PacketKind::LoginClientboundApplyOptions;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        out.put_u8(self.0);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Ok(Self(r.u8()?))
    }
}

empty_packet!(
    /// `minecraft:options_applied` (26.4+), the last packet sent without the new options.
    OptionsApplied,
    LoginServerboundOptionsApplied
);

/// A signed profile property (`textures`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Property {
    pub name: String,
    pub value: String,
    pub signature: Option<String>,
}

/// A game profile as sent on the wire.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameProfile {
    pub id: Uuid,
    pub name: String,
    pub properties: Vec<Property>,
}

impl GameProfile {
    pub fn write(&self, out: &mut Vec<u8>) {
        out.put_uuid(self.id);
        out.put_string(&self.name);
        out.put_varint(self.properties.len() as i32);
        for p in &self.properties {
            out.put_string(&p.name);
            out.put_string(&p.value);
            out.put_bool(p.signature.is_some());
            if let Some(s) = &p.signature {
                out.put_string(s);
            }
        }
    }
    pub fn read(r: &mut Reader<'_>) -> Result<Self> {
        let id = r.uuid()?;
        let name = r.string(16)?;
        let properties = r.list(16, |r| {
            Ok(Property {
                name: r.string(64)?,
                value: r.string(32767)?,
                signature: r.option(|r| r.string(1024))?,
            })
        })?;
        Ok(Self { id, name, properties })
    }
}

/// `minecraft:login_finished` (1.21.2+) / `minecraft:game_profile` (older).
#[derive(Clone, Debug, PartialEq)]
pub struct LoginFinished {
    pub profile: GameProfile,
    /// 26.2+: identifies the server's session (one per server start).
    pub session: Uuid,
}

impl Packet for LoginFinished {
    const KIND: PacketKind = PacketKind::LoginClientboundLoginFinished;
    fn write(&self, out: &mut Vec<u8>, v: ProtocolVersion) -> Result<()> {
        self.profile.write(out);
        // 1.20.5–1.21.1 carried a "strict error handling" flag.
        if (ProtocolVersion::V766..=ProtocolVersion::V767).contains(&v) {
            out.put_bool(false);
        }
        if v >= ProtocolVersion::V776 {
            out.put_uuid(self.session);
        }
        if v >= ProtocolVersion::V778 {
            // Options to apply from here on: none, `apply_options` came before.
            out.put_u8(0);
        }
        Ok(())
    }
    fn read(r: &mut Reader<'_>, v: ProtocolVersion) -> Result<Self> {
        let profile = GameProfile::read(r)?;
        if (ProtocolVersion::V766..=ProtocolVersion::V767).contains(&v) {
            r.bool()?;
        }
        let session = if v >= ProtocolVersion::V776 {
            r.uuid()?
        } else {
            Uuid::nil()
        };
        if v >= ProtocolVersion::V778 {
            r.u8()?;
        }
        Ok(Self { profile, session })
    }
}

/// The pre-1.21.2 name of [`LoginFinished`]; same body.
#[derive(Clone, Debug, PartialEq)]
pub struct LoginGameProfile(pub LoginFinished);

impl Packet for LoginGameProfile {
    const KIND: PacketKind = PacketKind::LoginClientboundGameProfile;
    fn write(&self, out: &mut Vec<u8>, v: ProtocolVersion) -> Result<()> {
        self.0.write(out, v)
    }
    fn read(r: &mut Reader<'_>, v: ProtocolVersion) -> Result<Self> {
        Ok(Self(LoginFinished::read(r, v)?))
    }
}

/// `minecraft:login_compression`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoginCompression {
    pub threshold: i32,
}

impl Packet for LoginCompression {
    const KIND: PacketKind = PacketKind::LoginClientboundLoginCompression;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        out.put_varint(self.threshold);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Ok(Self {
            threshold: r.varint()?,
        })
    }
}

/// `minecraft:login_disconnect`: reason as JSON text (login still uses JSON).
#[derive(Clone, Debug, PartialEq)]
pub struct LoginDisconnect {
    pub reason_json: String,
}

impl Packet for LoginDisconnect {
    const KIND: PacketKind = PacketKind::LoginClientboundLoginDisconnect;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        out.put_string(&self.reason_json);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Ok(Self {
            reason_json: r.string(262144)?,
        })
    }
}

empty_packet!(
    /// `minecraft:login_acknowledged`: the client switches to configuration.
    LoginAcknowledged,
    LoginServerboundLoginAcknowledged
);

/// `minecraft:custom_query_answer` (we never send queries; read and ignore).
#[derive(Clone, Debug, PartialEq)]
pub struct CustomQueryAnswer {
    pub transaction: i32,
    pub data: Option<Vec<u8>>,
}

impl Packet for CustomQueryAnswer {
    const KIND: PacketKind = PacketKind::LoginServerboundCustomQueryAnswer;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        out.put_varint(self.transaction);
        out.put_bool(self.data.is_some());
        if let Some(d) = &self.data {
            out.extend_from_slice(d);
        }
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        let transaction = r.varint()?;
        let data = r.option(|r| Ok(r.rest().to_vec()))?;
        if data.as_ref().is_some_and(|d| d.len() > 1 << 20) {
            return Err(ProtoError::Invalid("query answer too large".into()));
        }
        Ok(Self { transaction, data })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::packets::{decode, encode_to_vec, split};
    use crate::{Direction, State};

    #[test]
    fn login_finished_round_trip_all_versions() {
        let p = LoginFinished {
            profile: GameProfile {
                id: Uuid::from_u128(0x069a79f444e94726a5befca90e38aaf5),
                name: "Notch".into(),
                properties: vec![Property {
                    name: "textures".into(),
                    value: "e30=".into(),
                    signature: Some("sig".into()),
                }],
            },
            session: Uuid::from_u128(7),
        };
        for v in ProtocolVersion::ALL {
            let body = if v >= ProtocolVersion::V768 {
                encode_to_vec(&p, v).unwrap()
            } else {
                encode_to_vec(&LoginGameProfile(p.clone()), v).unwrap()
            };
            let (kind, r) = split(&body, v, State::Login, Direction::Clientbound).unwrap();
            let back: LoginFinished = if v >= ProtocolVersion::V768 {
                assert_eq!(kind, PacketKind::LoginClientboundLoginFinished);
                decode(r, v).unwrap()
            } else {
                assert_eq!(kind, PacketKind::LoginClientboundGameProfile);
                decode::<LoginGameProfile>(r, v).unwrap().0
            };
            assert_eq!(back.profile, p.profile);
            if v >= ProtocolVersion::V776 {
                assert_eq!(back.session, p.session);
            }
        }
    }
}
