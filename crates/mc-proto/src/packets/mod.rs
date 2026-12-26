//! Packet structs. Each implements [`Packet`]: its kind (state, direction, vanilla name) and
//! its encoding for every supported protocol. Field layouts follow the 1.21.11 source
//! (`net.minecraft.network.protocol.*`) and, for 26.1 to 26.4.1, ViaVersion's rewriters
//! (docs/PROTOCOL-26.md); other layouts are added per packet as version branches.

pub mod combat;
pub mod config;
pub mod display;
pub mod handshake;
pub mod inventory;
pub mod login;
pub mod play;
pub mod status;

use crate::buf::{ProtoError, Reader, Result, Writer};
use crate::ids::{PacketKind, kind_of};
use crate::{Direction, ProtocolVersion, State};

/// A packet that knows its kind and how to (de)serialize its payload.
pub trait Packet: Sized {
    const KIND: PacketKind;

    /// The packet's kind in `v` (differs only for packets renamed between versions).
    fn kind_for(_v: ProtocolVersion) -> PacketKind {
        Self::KIND
    }

    /// The kind this value is sent as in `v` (differs only for packets that some protocols
    /// split by content).
    fn wire_kind(&self, v: ProtocolVersion) -> PacketKind {
        Self::kind_for(v)
    }

    fn write(&self, out: &mut Vec<u8>, v: ProtocolVersion) -> Result<()>;

    fn read(r: &mut Reader<'_>, v: ProtocolVersion) -> Result<Self>;
}

/// Encodes `p` as a packet body (VarInt id + payload) appended to `out`.
pub fn encode<P: Packet>(p: &P, v: ProtocolVersion, out: &mut Vec<u8>) -> Result<()> {
    let kind = p.wire_kind(v);
    let id = kind.id(v).ok_or(ProtoError::NotInVersion(kind.name()))?;
    out.put_varint(id);
    p.write(out, v)
}

/// Encodes `p` into a fresh body buffer.
pub fn encode_to_vec<P: Packet>(p: &P, v: ProtocolVersion) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(64);
    encode(p, v, &mut out)?;
    Ok(out)
}

/// Splits a body into its packet kind and payload reader.
pub fn split(
    body: &[u8],
    v: ProtocolVersion,
    state: State,
    dir: Direction,
) -> Result<(PacketKind, Reader<'_>)> {
    let mut r = Reader::new(body);
    let id = r.varint()?;
    let kind = kind_of(v, state, dir, id).ok_or(ProtoError::UnknownPacket { id })?;
    Ok((kind, r))
}

/// Decodes a payload as `P` and checks nothing is left over.
pub fn decode<P: Packet>(mut r: Reader<'_>, v: ProtocolVersion) -> Result<P> {
    let p = P::read(&mut r, v)?;
    r.finish()?;
    Ok(p)
}

/// Declares a packet with no fields.
macro_rules! empty_packet {
    ($(#[$m:meta])* $name:ident, $kind:ident) => {
        $(#[$m])*
        #[derive(Clone, Debug, Default, PartialEq)]
        pub struct $name;

        impl $crate::packets::Packet for $name {
            const KIND: $crate::ids::PacketKind = $crate::ids::PacketKind::$kind;
            fn write(&self, _: &mut Vec<u8>, _: $crate::ProtocolVersion) -> $crate::buf::Result<()> {
                Ok(())
            }
            fn read(_: &mut $crate::buf::Reader<'_>, _: $crate::ProtocolVersion) -> $crate::buf::Result<Self> {
                Ok(Self)
            }
        }
    };
}
pub(crate) use empty_packet;

/// Declares a packet holding one `i64` (keep-alive) or `i32` (ping) value.
macro_rules! value_packet {
    ($(#[$m:meta])* $name:ident, $kind:ident, $t:ty, $put:ident, $get:ident) => {
        $(#[$m])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
        pub struct $name(pub $t);

        impl $crate::packets::Packet for $name {
            const KIND: $crate::ids::PacketKind = $crate::ids::PacketKind::$kind;
            fn write(&self, out: &mut Vec<u8>, _: $crate::ProtocolVersion) -> $crate::buf::Result<()> {
                use $crate::buf::Writer;
                out.$put(self.0);
                Ok(())
            }
            fn read(r: &mut $crate::buf::Reader<'_>, _: $crate::ProtocolVersion) -> $crate::buf::Result<Self> {
                Ok(Self(r.$get()?))
            }
        }
    };
}
pub(crate) use value_packet;

/// Custom payload (plugin message): channel + raw bytes (vanilla `DiscardedPayload` limits).
#[derive(Clone, Debug, PartialEq)]
pub struct CustomPayload {
    pub channel: String,
    pub data: Vec<u8>,
}

impl CustomPayload {
    pub const MAX_SERVERBOUND: usize = 32767;
    pub const MAX_CLIENTBOUND: usize = 1 << 20;

    pub(crate) fn write_body(&self, out: &mut Vec<u8>) {
        out.put_string(&self.channel);
        out.extend_from_slice(&self.data);
    }
    pub(crate) fn read_body(r: &mut Reader<'_>, max: usize) -> Result<Self> {
        let channel = r.identifier()?;
        let data = r.rest();
        if data.len() > max {
            return Err(ProtoError::Invalid(format!(
                "custom payload of {} bytes",
                data.len()
            )));
        }
        Ok(Self {
            channel,
            data: data.to_vec(),
        })
    }
}

/// Decodes `payload` as the packet type registered for `kind` and re-encodes it. Returns
/// `None` when no struct implements `kind` yet, otherwise whether the bytes match exactly.
/// Used by `cargo xtask corpus` against recordings of the Java network.
pub fn round_trip(kind: PacketKind, v: ProtocolVersion, payload: &[u8]) -> Option<Result<bool>> {
    fn run<P: Packet>(v: ProtocolVersion, payload: &[u8]) -> Result<bool> {
        let p: P = decode(Reader::new(payload), v)?;
        let mut out = Vec::with_capacity(payload.len());
        p.write(&mut out, v)?;
        Ok(out == payload)
    }
    macro_rules! table {
        ($($t:ty),* $(,)?) => {
            $(if kind == <$t as Packet>::kind_for(v) { return Some(run::<$t>(v, payload)); })*
        };
    }
    use self::{combat::*, config::*, display::*, handshake::*, inventory::*, login::*, play::*, status::*};
    table!(
        Intention,
        StatusRequest,
        StatusResponse,
        PingRequest,
        PongResponse,
        Hello,
        EncryptionRequest,
        Key,
        LoginGameProfile,
        LoginFinished,
        LoginCompression,
        LoginDisconnect,
        LoginAcknowledged,
        ApplyOptions,
        OptionsApplied,
        CustomQueryAnswer,
        ConfigClientInformation,
        ConfigCustomPayloadIn,
        ConfigCustomPayloadOut,
        SelectKnownPacksOut,
        SelectKnownPacksIn,
        ConfigUpdateTags,
        UpdateEnabledFeatures,
        ConfigDisconnect,
        FinishConfigurationOut,
        FinishConfigurationIn,
        ConfigKeepAliveOut,
        ConfigKeepAliveIn,
        Login,
        PlayerPosition,
        GameEvent,
        SetChunkCacheCenter,
        OpenSignEditor,
        BlockEntityData,
        SignUpdate,
        LevelChunkWithLight,
        ChunkBatchStart,
        ChunkBatchFinished,
        ChunkBatchReceived,
        SetDefaultSpawnPosition,
        SetHealth,
        KeepAliveOut,
        KeepAliveIn,
        SystemChat,
        PlayDisconnect,
        AcceptTeleportation,
        MovePlayerPos,
        MovePlayerPosRot,
        MovePlayerRot,
        MovePlayerStatusOnly,
        Chat,
        ChatCommand,
        ClientTickEnd,
        PlayerLoaded,
        PlayClientInformation,
        PlayCustomPayloadIn,
        PlayerAbilitiesIn,
        PlayerInfoUpdate,
        PlayerInfoRemove,
        AddEntity,
        RemoveEntities,
        MoveEntityPos,
        MoveEntityPosRot,
        MoveEntityRot,
        RotateHead,
        EntityPositionSync,
        TeleportEntityLegacy,
        Respawn,
        ForgetLevelChunk,
        PlayerCommand,
        PlayerInput,
        Swing,
        Animate,
        SwingAnimation,
        CommandSuggestion,
        CommandSuggestions,
        SetHeldSlot,
        LevelEvent,
        Explode,
        BlockEvent,
        SetExperience,
        AddExperienceOrb,
        ContainerButtonClick,
        RenameItem,
        InteractEntity,
        AttackEntity,
        SpectateEntity,
        DamageEvent,
        EntityEvent,
        PlayerCombatKill,
        ClientCommand,
        UpdateMobEffect,
        RemoveMobEffect,
        StartConfiguration,
        ConfigurationAcknowledged,
        PlayPing,
        PlayPong,
        SetObjective,
        SetDisplayObjective,
        SetScore,
        ResetScore,
        SetPlayerTeam,
        TabList,
        BossEvent,
        SetTitleText,
        SetSubtitleText,
        SetActionBarText,
        SetTitlesAnimation,
        ClearTitles,
        InitializeBorder,
        ShowDialog,
        ClearDialog,
        SetEntityMotion,
        AddEntityMotion,
        TakeItemEntity,
        OpenScreen,
        ContainerCloseOut,
        ContainerCloseIn,
        ContainerSetData,
        BlockChangedAck,
        BlockUpdate,
        BlockDestruction,
        SectionBlocksUpdate,
        ContainerClick,
        SetCarriedItemIn,
        SetCreativeModeSlot,
        PlayerActionIn,
        UseItemOn,
        UseItem,
    );
    if kind == PacketKind::ConfigurationClientboundRegistryData {
        return Some(if v == ProtocolVersion::V765 {
            run::<RegistryCodec>(v, payload)
        } else {
            run::<RegistryData>(v, payload)
        });
    }
    None
}
