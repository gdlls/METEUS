//! Play-state packets across all supported protocols (1.20.3/1.20.4–26.4.1).

use super::{CustomPayload, Packet, empty_packet, value_packet};
use crate::ProtocolVersion::{self, *};
use crate::buf::{ProtoError, Reader, Result, Writer, put_nbt};
use crate::ids::PacketKind;
use crate::packets::config::ClientInformation;
use mc_nbt::{Compound, Tag};
use mc_types::BlockPos;

/// Common spawn info (`CommonPlayerSpawnInfo`), shared by `login` and `respawn`.
#[derive(Clone, Debug, PartialEq)]
pub struct SpawnInfo {
    /// Registry id of the dimension type (1.20.5+); name for 1.20.3/4.
    pub dimension_type_id: i32,
    pub dimension_type_name: String,
    /// Dimension key (world name), e.g. `minecraft:overworld`.
    pub dimension: String,
    pub hashed_seed: i64,
    pub game_type: u8,
    /// -1 = none.
    pub previous_game_type: i8,
    pub is_debug: bool,
    pub is_flat: bool,
    pub last_death: Option<(String, BlockPos)>,
    pub portal_cooldown: i32,
    pub sea_level: i32,
}

/// A VarInt that must fit a byte (game types since 26.3).
fn small(r: &mut Reader<'_>) -> Result<u8> {
    let n = r.varint()?;
    u8::try_from(n)
        .ok()
        .filter(|n| *n < 128)
        .ok_or_else(|| ProtoError::Invalid(format!("game type {n}")))
}

impl SpawnInfo {
    fn write(&self, out: &mut Vec<u8>, v: ProtocolVersion) {
        if v >= V766 {
            out.put_varint(self.dimension_type_id);
        } else {
            out.put_string(&self.dimension_type_name);
        }
        out.put_string(&self.dimension);
        // 26.4 sends finished biomes, so neither the biome seed nor the debug flag is left.
        if v < V778 {
            out.put_i64(self.hashed_seed);
        }
        if v >= V777 {
            out.put_varint(self.game_type as i32);
            out.put_varint(self.previous_game_type as i32 + 1);
        } else {
            out.put_u8(self.game_type);
            out.put_i8(self.previous_game_type);
        }
        if v < V778 {
            out.put_bool(self.is_debug);
        }
        out.put_bool(self.is_flat);
        out.put_bool(self.last_death.is_some());
        if let Some((dim, pos)) = &self.last_death {
            out.put_string(dim);
            out.put_block_pos(*pos);
        }
        out.put_varint(self.portal_cooldown);
        if v >= V768 {
            out.put_varint(self.sea_level);
        }
    }

    fn read(r: &mut Reader<'_>, v: ProtocolVersion) -> Result<Self> {
        let (dimension_type_id, dimension_type_name) = if v >= V766 {
            (r.varint()?, String::new())
        } else {
            (0, r.identifier()?)
        };
        Ok(Self {
            dimension_type_id,
            dimension_type_name,
            dimension: r.identifier()?,
            hashed_seed: if v < V778 { r.i64()? } else { 0 },
            game_type: if v >= V777 { small(r)? } else { r.u8()? },
            previous_game_type: if v >= V777 { small(r)? as i8 - 1 } else { r.i8()? },
            is_debug: if v < V778 { r.bool()? } else { false },
            is_flat: r.bool()?,
            last_death: r.option(|r| Ok((r.identifier()?, r.block_pos()?)))?,
            portal_cooldown: r.varint()?,
            sea_level: if v >= V768 { r.varint()? } else { 63 },
        })
    }
}

/// `minecraft:login` (join game).
#[derive(Clone, Debug, PartialEq)]
pub struct Login {
    pub entity_id: i32,
    pub hardcore: bool,
    pub dimensions: Vec<String>,
    pub max_players: i32,
    pub view_distance: i32,
    pub simulation_distance: i32,
    pub reduced_debug_info: bool,
    pub show_death_screen: bool,
    pub do_limited_crafting: bool,
    pub spawn: SpawnInfo,
    /// 26.2+: the server authenticates players (the client hides skins otherwise).
    pub online_mode: bool,
    /// 1.20.5+.
    pub enforces_secure_chat: bool,
}

impl Packet for Login {
    const KIND: PacketKind = PacketKind::PlayClientboundLogin;
    fn write(&self, out: &mut Vec<u8>, v: ProtocolVersion) -> Result<()> {
        out.put_i32(self.entity_id);
        out.put_bool(self.hardcore);
        out.put_varint(self.dimensions.len() as i32);
        for d in &self.dimensions {
            out.put_string(d);
        }
        out.put_varint(self.max_players);
        out.put_varint(self.view_distance);
        out.put_varint(self.simulation_distance);
        out.put_bool(self.reduced_debug_info);
        out.put_bool(self.show_death_screen);
        out.put_bool(self.do_limited_crafting);
        self.spawn.write(out, v);
        if v >= V776 {
            out.put_bool(self.online_mode);
        }
        if v >= V766 {
            out.put_bool(self.enforces_secure_chat);
        }
        Ok(())
    }
    fn read(r: &mut Reader<'_>, v: ProtocolVersion) -> Result<Self> {
        Ok(Self {
            entity_id: r.i32()?,
            hardcore: r.bool()?,
            dimensions: r.list(256, |r| r.identifier())?,
            max_players: r.varint()?,
            view_distance: r.varint()?,
            simulation_distance: r.varint()?,
            reduced_debug_info: r.bool()?,
            show_death_screen: r.bool()?,
            do_limited_crafting: r.bool()?,
            spawn: SpawnInfo::read(r, v)?,
            online_mode: if v >= V776 { r.bool()? } else { false },
            enforces_secure_chat: if v >= V766 { r.bool()? } else { false },
        })
    }
}

/// `minecraft:player_position`: server-driven teleport / position sync.
#[derive(Clone, Debug, PartialEq)]
pub struct PlayerPosition {
    pub teleport_id: i32,
    pub pos: [f64; 3],
    /// 1.21.2+ velocity part of the teleport.
    pub delta: [f64; 3],
    pub yaw: f32,
    pub pitch: f32,
    /// `Relative` bit set (x, y, z, yaw, pitch, delta x/y/z, rotate delta).
    pub relatives: i32,
}

impl Packet for PlayerPosition {
    const KIND: PacketKind = PacketKind::PlayClientboundPlayerPosition;
    fn write(&self, out: &mut Vec<u8>, v: ProtocolVersion) -> Result<()> {
        if v >= V768 {
            out.put_varint(self.teleport_id);
            for c in self.pos.iter().chain(self.delta.iter()) {
                out.put_f64(*c);
            }
            out.put_f32(self.yaw);
            out.put_f32(self.pitch);
            out.put_i32(self.relatives);
        } else {
            for c in self.pos {
                out.put_f64(c);
            }
            out.put_f32(self.yaw);
            out.put_f32(self.pitch);
            out.put_u8((self.relatives & 0x1F) as u8);
            out.put_varint(self.teleport_id);
        }
        Ok(())
    }
    fn read(r: &mut Reader<'_>, v: ProtocolVersion) -> Result<Self> {
        if v >= V768 {
            Ok(Self {
                teleport_id: r.varint()?,
                pos: [r.f64()?, r.f64()?, r.f64()?],
                delta: [r.f64()?, r.f64()?, r.f64()?],
                yaw: r.f32()?,
                pitch: r.f32()?,
                relatives: r.i32()?,
            })
        } else {
            let pos = [r.f64()?, r.f64()?, r.f64()?];
            let (yaw, pitch) = (r.f32()?, r.f32()?);
            let relatives = r.u8()? as i32;
            Ok(Self {
                teleport_id: r.varint()?,
                pos,
                delta: [0.0; 3],
                yaw,
                pitch,
                relatives,
            })
        }
    }
}

/// `minecraft:game_event` (`ClientboundGameEventPacket.Type` id + float).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GameEvent {
    pub event: u8,
    pub param: f32,
}

impl GameEvent {
    pub const CHANGE_GAME_MODE: u8 = 3;
    /// "Start waiting for level chunks": closes the loading screen once chunks arrive.
    pub const LEVEL_CHUNKS_LOAD_START: u8 = 13;
}

impl Packet for GameEvent {
    const KIND: PacketKind = PacketKind::PlayClientboundGameEvent;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        out.put_u8(self.event);
        out.put_f32(self.param);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Ok(Self {
            event: r.u8()?,
            param: r.f32()?,
        })
    }
}

/// `minecraft:set_chunk_cache_center`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SetChunkCacheCenter {
    pub x: i32,
    pub z: i32,
}

/// `minecraft:open_sign_editor`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpenSignEditor {
    pub pos: BlockPos,
    pub front: bool,
}

impl Packet for OpenSignEditor {
    const KIND: PacketKind = PacketKind::PlayClientboundOpenSignEditor;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        out.put_block_pos(self.pos);
        // 26.3 made this a text slot (VarInt 0 back, 1 front): the same byte as the boolean.
        out.put_bool(self.front);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Ok(Self {
            pos: r.block_pos()?,
            front: r.bool()?,
        })
    }
}

/// `minecraft:block_entity_data`.
#[derive(Clone, Debug, PartialEq)]
pub struct BlockEntityData {
    pub pos: BlockPos,
    pub kind: i32,
    pub data: Compound,
}

impl Packet for BlockEntityData {
    const KIND: PacketKind = PacketKind::PlayClientboundBlockEntityData;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        out.put_block_pos(self.pos);
        out.put_varint(self.kind);
        put_nbt(out, Some(&Tag::Compound(self.data.clone())));
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        let pos = r.block_pos()?;
        let kind = r.varint()?;
        let data = r
            .nbt()?
            .and_then(|tag| tag.as_compound().cloned())
            .ok_or_else(|| ProtoError::Invalid("block entity data without a compound".into()))?;
        Ok(Self { pos, kind, data })
    }
}

/// `minecraft:sign_update`. Each client-entered line is bounded like vanilla's packet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignUpdate {
    pub pos: BlockPos,
    pub front: bool,
    pub lines: [String; 4],
}

impl Packet for SignUpdate {
    const KIND: PacketKind = PacketKind::PlayServerboundSignUpdate;
    fn write(&self, out: &mut Vec<u8>, v: ProtocolVersion) -> Result<()> {
        out.put_block_pos(self.pos);
        if v < V777 {
            out.put_bool(self.front);
        }
        for line in &self.lines {
            out.put_string(line);
        }
        if v >= V777 {
            out.put_varint(self.front as i32);
        }
        Ok(())
    }
    fn read(r: &mut Reader<'_>, v: ProtocolVersion) -> Result<Self> {
        let pos = r.block_pos()?;
        let mut front = v < V777 && r.bool()?;
        let lines = [r.string(384)?, r.string(384)?, r.string(384)?, r.string(384)?];
        if v >= V777 {
            // The text slot moved behind the lines: 0 back, 1 front.
            front = r.varint()? != 0;
        }
        Ok(Self { pos, front, lines })
    }
}

impl Packet for SetChunkCacheCenter {
    const KIND: PacketKind = PacketKind::PlayClientboundSetChunkCacheCenter;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        out.put_varint(self.x);
        out.put_varint(self.z);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Ok(Self {
            x: r.varint()?,
            z: r.varint()?,
        })
    }
}

/// Light data of a chunk packet (`ClientboundLightUpdatePacketData`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LightData {
    pub sky_mask: Vec<i64>,
    pub block_mask: Vec<i64>,
    pub empty_sky_mask: Vec<i64>,
    pub empty_block_mask: Vec<i64>,
    pub sky: Vec<Box<[u8]>>,
    pub block: Vec<Box<[u8]>>,
}

impl LightData {
    pub fn write(&self, out: &mut Vec<u8>, v: ProtocolVersion) {
        for mask in [
            &self.sky_mask,
            &self.block_mask,
            &self.empty_sky_mask,
            &self.empty_block_mask,
        ] {
            if v >= V777 {
                out.put_byte_bitset(mask);
            } else {
                out.put_bitset(mask);
            }
        }
        for layers in [&self.sky, &self.block] {
            out.put_varint(layers.len() as i32);
            for l in layers.iter() {
                out.put_byte_array(l);
            }
        }
    }
    pub fn read(r: &mut Reader<'_>, v: ProtocolVersion) -> Result<Self> {
        let mask = |r: &mut Reader<'_>| if v >= V777 { r.byte_bitset() } else { r.bitset() };
        let layer = |r: &mut Reader<'_>| -> Result<Box<[u8]>> {
            let b = r.byte_array(2048)?;
            if b.len() != 2048 {
                return Err(ProtoError::Invalid(format!("light layer of {} bytes", b.len())));
            }
            Ok(b.into())
        };
        Ok(Self {
            sky_mask: mask(r)?,
            block_mask: mask(r)?,
            empty_sky_mask: mask(r)?,
            empty_block_mask: mask(r)?,
            sky: r.list(64, layer)?,
            block: r.list(64, layer)?,
        })
    }
}

/// `minecraft:level_chunk_with_light`. Section bytes and heightmaps are produced by the
/// world layer already in the target protocol's format.
#[derive(Clone, Debug, PartialEq)]
pub struct LevelChunkWithLight {
    pub x: i32,
    pub z: i32,
    /// 1.21.5+: (heightmap type id, packed longs). Older: carried in `heightmaps_nbt`.
    pub heightmaps: Vec<(i32, Vec<i64>)>,
    pub heightmaps_nbt: Compound,
    pub sections: Vec<u8>,
    /// (packed xz, y, block entity type id, data).
    pub block_entities: Vec<(u8, i16, i32, Option<Tag>)>,
    pub light: LightData,
}

impl Packet for LevelChunkWithLight {
    const KIND: PacketKind = PacketKind::PlayClientboundLevelChunkWithLight;
    fn write(&self, out: &mut Vec<u8>, v: ProtocolVersion) -> Result<()> {
        out.put_i32(self.x);
        out.put_i32(self.z);
        if v >= V770 {
            out.put_varint(self.heightmaps.len() as i32);
            for (ty, longs) in &self.heightmaps {
                out.put_varint(*ty);
                out.put_varint(longs.len() as i32);
                for l in longs {
                    out.put_i64(*l);
                }
            }
        } else {
            put_nbt(out, Some(&Tag::Compound(self.heightmaps_nbt.clone())));
        }
        out.put_byte_array(&self.sections);
        out.put_varint(self.block_entities.len() as i32);
        for (xz, y, ty, data) in &self.block_entities {
            out.put_u8(*xz);
            out.put_i16(*y);
            out.put_varint(*ty);
            put_nbt(out, data.as_ref());
        }
        self.light.write(out, v);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, v: ProtocolVersion) -> Result<Self> {
        let x = r.i32()?;
        let z = r.i32()?;
        let (heightmaps, heightmaps_nbt) = if v >= V770 {
            (
                r.list(16, |r| Ok((r.varint()?, r.list(1024, |r| r.i64())?)))?,
                Compound::new(),
            )
        } else {
            let t = r.nbt()?;
            (
                Vec::new(),
                t.and_then(|t| t.as_compound().cloned()).unwrap_or_default(),
            )
        };
        let sections = r.byte_array(1 << 21)?.to_vec();
        let block_entities = r.list(1 << 16, |r| Ok((r.u8()?, r.i16()?, r.varint()?, r.nbt()?)))?;
        let light = LightData::read(r, v)?;
        Ok(Self {
            x,
            z,
            heightmaps,
            heightmaps_nbt,
            sections,
            block_entities,
            light,
        })
    }
}

empty_packet!(
    /// `minecraft:chunk_batch_start`
    ChunkBatchStart,
    PlayClientboundChunkBatchStart
);

/// `minecraft:chunk_batch_finished`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChunkBatchFinished {
    pub batch_size: i32,
}

impl Packet for ChunkBatchFinished {
    const KIND: PacketKind = PacketKind::PlayClientboundChunkBatchFinished;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        out.put_varint(self.batch_size);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Ok(Self {
            batch_size: r.varint()?,
        })
    }
}

/// `minecraft:chunk_batch_received`: client's desired chunks per tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChunkBatchReceived {
    pub desired_chunks_per_tick: f32,
}

impl Packet for ChunkBatchReceived {
    const KIND: PacketKind = PacketKind::PlayServerboundChunkBatchReceived;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        out.put_f32(self.desired_chunks_per_tick);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Ok(Self {
            desired_chunks_per_tick: r.f32()?,
        })
    }
}

/// `minecraft:set_default_spawn_position`
#[derive(Clone, Debug, PartialEq)]
pub struct SetDefaultSpawnPosition {
    /// 1.21.9+: the dimension of the spawn point.
    pub dimension: String,
    pub pos: BlockPos,
    pub yaw: f32,
    /// 1.21.9+.
    pub pitch: f32,
}

impl Packet for SetDefaultSpawnPosition {
    const KIND: PacketKind = PacketKind::PlayClientboundSetDefaultSpawnPosition;
    fn write(&self, out: &mut Vec<u8>, v: ProtocolVersion) -> Result<()> {
        if v >= V773 {
            out.put_string(&self.dimension);
            out.put_block_pos(self.pos);
            out.put_f32(self.yaw);
            out.put_f32(self.pitch);
        } else {
            out.put_block_pos(self.pos);
            out.put_f32(self.yaw);
        }
        Ok(())
    }
    fn read(r: &mut Reader<'_>, v: ProtocolVersion) -> Result<Self> {
        if v >= V773 {
            Ok(Self {
                dimension: r.identifier()?,
                pos: r.block_pos()?,
                yaw: r.f32()?,
                pitch: r.f32()?,
            })
        } else {
            Ok(Self {
                dimension: String::new(),
                pos: r.block_pos()?,
                yaw: r.f32()?,
                pitch: 0.0,
            })
        }
    }
}

/// `minecraft:set_health` (vanilla sends it on the first tick after join).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SetHealth {
    pub health: f32,
    pub food: i32,
    pub saturation: f32,
}

impl Packet for SetHealth {
    const KIND: PacketKind = PacketKind::PlayClientboundSetHealth;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        out.put_f32(self.health);
        out.put_varint(self.food);
        out.put_f32(self.saturation);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Ok(Self {
            health: r.f32()?,
            food: r.varint()?,
            saturation: r.f32()?,
        })
    }
}

value_packet!(
    /// `minecraft:keep_alive` (play, clientbound)
    KeepAliveOut,
    PlayClientboundKeepAlive,
    i64,
    put_i64,
    i64
);
value_packet!(
    /// `minecraft:keep_alive` (play, serverbound)
    KeepAliveIn,
    PlayServerboundKeepAlive,
    i64,
    put_i64,
    i64
);

/// `minecraft:system_chat`: text component (NBT) shown in chat or the action bar.
#[derive(Clone, Debug, PartialEq)]
pub struct SystemChat {
    pub content: Tag,
    pub overlay: bool,
}

impl Packet for SystemChat {
    const KIND: PacketKind = PacketKind::PlayClientboundSystemChat;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        put_nbt(out, Some(&self.content));
        out.put_bool(self.overlay);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Ok(Self {
            content: r.nbt()?.ok_or_else(|| ProtoError::Invalid("empty text".into()))?,
            overlay: r.bool()?,
        })
    }
}

/// `minecraft:disconnect` (play): reason as NBT text.
#[derive(Clone, Debug, PartialEq)]
pub struct PlayDisconnect(pub Tag);

impl Packet for PlayDisconnect {
    const KIND: PacketKind = PacketKind::PlayClientboundDisconnect;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        put_nbt(out, Some(&self.0));
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Ok(Self(
            r.nbt()?
                .ok_or_else(|| ProtoError::Invalid("empty reason".into()))?,
        ))
    }
}

/// `minecraft:accept_teleportation`
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AcceptTeleportation {
    pub id: i32,
    /// 26.3+: where the client stands after the teleport (x, y, z) and its (yaw, pitch).
    /// Older clients send a separate `move_player_pos_rot` right after this packet.
    pub at: Option<([f64; 3], (f32, f32))>,
}

impl Packet for AcceptTeleportation {
    const KIND: PacketKind = PacketKind::PlayServerboundAcceptTeleportation;
    fn write(&self, out: &mut Vec<u8>, v: ProtocolVersion) -> Result<()> {
        out.put_varint(self.id);
        if v >= V777 {
            let (pos, (yaw, pitch)) = self
                .at
                .ok_or_else(|| ProtoError::Invalid("teleport answer without a position".into()))?;
            pos.iter().for_each(|c| out.put_f64(*c));
            out.put_f32(yaw);
            out.put_f32(pitch);
        }
        Ok(())
    }
    fn read(r: &mut Reader<'_>, v: ProtocolVersion) -> Result<Self> {
        Ok(Self {
            id: r.varint()?,
            at: if v >= V777 {
                Some(([r.f64()?, r.f64()?, r.f64()?], (r.f32()?, r.f32()?)))
            } else {
                None
            },
        })
    }
}

/// The four `move_player_*` packets in one shape.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MovePlayer {
    pub pos: Option<[f64; 3]>,
    pub rot: Option<(f32, f32)>,
    pub on_ground: bool,
    /// 1.21.2+.
    pub horizontal_collision: bool,
}

fn put_move_flags(m: &MovePlayer, out: &mut Vec<u8>, v: ProtocolVersion) {
    if v >= V768 {
        out.put_u8(m.on_ground as u8 | (m.horizontal_collision as u8) << 1);
    } else {
        out.put_bool(m.on_ground);
    }
}

fn read_move_flags(r: &mut Reader<'_>, v: ProtocolVersion) -> Result<(bool, bool)> {
    let b = r.u8()?;
    Ok(if v >= V768 {
        (b & 1 != 0, b & 2 != 0)
    } else {
        (b != 0, false)
    })
}

macro_rules! move_packet {
    ($name:ident, $kind:ident, $pos:expr, $rot:expr) => {
        #[derive(Clone, Copy, Debug, PartialEq)]
        pub struct $name(pub MovePlayer);

        impl Packet for $name {
            const KIND: PacketKind = PacketKind::$kind;
            fn write(&self, out: &mut Vec<u8>, v: ProtocolVersion) -> Result<()> {
                if let Some(p) = self.0.pos {
                    p.iter().for_each(|c| out.put_f64(*c));
                }
                if let Some((y, x)) = self.0.rot {
                    out.put_f32(y);
                    out.put_f32(x);
                }
                put_move_flags(&self.0, out, v);
                Ok(())
            }
            fn read(r: &mut Reader<'_>, v: ProtocolVersion) -> Result<Self> {
                let pos = if $pos {
                    Some([r.f64()?, r.f64()?, r.f64()?])
                } else {
                    None
                };
                let rot = if $rot {
                    Some((r.f32()?, r.f32()?))
                } else {
                    None
                };
                let (on_ground, horizontal_collision) = read_move_flags(r, v)?;
                Ok(Self(MovePlayer {
                    pos,
                    rot,
                    on_ground,
                    horizontal_collision,
                }))
            }
        }
    };
}

move_packet!(MovePlayerPos, PlayServerboundMovePlayerPos, true, false);
move_packet!(MovePlayerPosRot, PlayServerboundMovePlayerPosRot, true, true);
move_packet!(MovePlayerRot, PlayServerboundMovePlayerRot, false, true);
move_packet!(
    MovePlayerStatusOnly,
    PlayServerboundMovePlayerStatusOnly,
    false,
    false
);

/// `minecraft:chat` (serverbound). Signature data is kept raw; METEUS re-renders chat.
#[derive(Clone, Debug, PartialEq)]
pub struct Chat {
    pub message: String,
    pub timestamp: i64,
    pub salt: i64,
    pub signature: Option<Vec<u8>>,
    pub last_seen_offset: i32,
    pub last_seen_acknowledged: [u8; 3],
    /// 1.21.5+.
    pub checksum: u8,
}

impl Packet for Chat {
    const KIND: PacketKind = PacketKind::PlayServerboundChat;
    fn write(&self, out: &mut Vec<u8>, v: ProtocolVersion) -> Result<()> {
        out.put_string(&self.message);
        out.put_i64(self.timestamp);
        out.put_i64(self.salt);
        out.put_bool(self.signature.is_some());
        if let Some(s) = &self.signature {
            out.put_slice(s);
        }
        out.put_varint(self.last_seen_offset);
        out.put_slice(&self.last_seen_acknowledged);
        if v >= V770 {
            out.put_u8(self.checksum);
        }
        Ok(())
    }
    fn read(r: &mut Reader<'_>, v: ProtocolVersion) -> Result<Self> {
        Ok(Self {
            message: r.string(256)?,
            timestamp: r.i64()?,
            salt: r.i64()?,
            signature: r.option(|r| Ok(r.bytes(256)?.to_vec()))?,
            last_seen_offset: r.varint()?,
            last_seen_acknowledged: r.bytes(3)?.try_into().unwrap(),
            checksum: if v >= V770 { r.u8()? } else { 0 },
        })
    }
}

/// `minecraft:chat_command`: the command without the leading slash. In 1.20.3/1.20.4 the
/// packet also carried argument signatures (split off as `chat_command_signed` in 1.20.5);
/// those fields are kept raw so the packet re-encodes exactly.
#[derive(Clone, Debug, PartialEq)]
pub struct ChatCommand {
    pub command: String,
    /// 1.20.3/1.20.4 only: timestamp, salt, signatures and last-seen update, unparsed.
    pub legacy_signed_tail: Vec<u8>,
}

impl Packet for ChatCommand {
    const KIND: PacketKind = PacketKind::PlayServerboundChatCommand;
    fn write(&self, out: &mut Vec<u8>, v: ProtocolVersion) -> Result<()> {
        out.put_string(&self.command);
        if v == V765 {
            out.put_slice(&self.legacy_signed_tail);
        }
        Ok(())
    }
    fn read(r: &mut Reader<'_>, v: ProtocolVersion) -> Result<Self> {
        let command = r.string(32767)?;
        let legacy_signed_tail = if v == V765 {
            let start = r.position();
            let mut probe = r.clone();
            probe.i64()?; // timestamp
            probe.i64()?; // salt
            probe.list(8, |p| {
                p.string(16)?;
                p.bytes(256)?;
                Ok(())
            })?;
            probe.varint()?; // last seen offset
            probe.bytes(3)?; // acknowledged bit set
            let n = probe.position() - start;
            r.bytes(n)?.to_vec()
        } else {
            Vec::new()
        };
        Ok(Self {
            command,
            legacy_signed_tail,
        })
    }
}

empty_packet!(
    /// `minecraft:client_tick_end` (1.21.2+)
    ClientTickEnd,
    PlayServerboundClientTickEnd
);
empty_packet!(
    /// `minecraft:player_loaded` (1.21.4+): the client finished loading the level.
    PlayerLoaded,
    PlayServerboundPlayerLoaded
);

/// `minecraft:client_information` (play)
#[derive(Clone, Debug, PartialEq)]
pub struct PlayClientInformation(pub ClientInformation);

impl Packet for PlayClientInformation {
    const KIND: PacketKind = PacketKind::PlayServerboundClientInformation;
    fn write(&self, out: &mut Vec<u8>, v: ProtocolVersion) -> Result<()> {
        self.0.write_body(out, v);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, v: ProtocolVersion) -> Result<Self> {
        Ok(Self(ClientInformation::read_body(r, v)?))
    }
}

/// `minecraft:custom_payload` (play, serverbound)
#[derive(Clone, Debug, PartialEq)]
pub struct PlayCustomPayloadIn(pub CustomPayload);

impl Packet for PlayCustomPayloadIn {
    const KIND: PacketKind = PacketKind::PlayServerboundCustomPayload;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        self.0.write_body(out);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Ok(Self(CustomPayload::read_body(r, CustomPayload::MAX_SERVERBOUND)?))
    }
}

/// One row of `player_info_update`.
#[derive(Clone, Debug, PartialEq)]
pub struct PlayerInfoEntry {
    pub uuid: uuid::Uuid,
    /// ADD_PLAYER: name and properties (skin).
    pub profile: Option<crate::packets::login::GameProfile>,
    pub game_mode: i32,
    pub listed: bool,
    pub latency: i32,
    pub display_name: Option<Tag>,
    pub list_order: i32,
    pub show_hat: bool,
}

/// Player list actions (`ClientboundPlayerInfoUpdatePacket.Action`), bit = enum ordinal.
pub mod info_action {
    pub const ADD_PLAYER: u8 = 1 << 0;
    pub const INITIALIZE_CHAT: u8 = 1 << 1;
    pub const UPDATE_GAME_MODE: u8 = 1 << 2;
    pub const UPDATE_LISTED: u8 = 1 << 3;
    pub const UPDATE_LATENCY: u8 = 1 << 4;
    pub const UPDATE_DISPLAY_NAME: u8 = 1 << 5;
    /// 1.21.2+
    pub const UPDATE_LIST_ORDER: u8 = 1 << 6;
    /// 1.21.4+
    pub const UPDATE_HAT: u8 = 1 << 7;
}

/// `minecraft:player_info_update`. Chat sessions (INITIALIZE_CHAT) are not used by METEUS
/// and are written as absent.
#[derive(Clone, Debug, PartialEq)]
pub struct PlayerInfoUpdate {
    pub actions: u8,
    pub entries: Vec<PlayerInfoEntry>,
}

impl PlayerInfoUpdate {
    fn supported(v: ProtocolVersion) -> u8 {
        use info_action::*;
        let mut m = ADD_PLAYER
            | INITIALIZE_CHAT
            | UPDATE_GAME_MODE
            | UPDATE_LISTED
            | UPDATE_LATENCY
            | UPDATE_DISPLAY_NAME;
        if v >= V768 {
            m |= UPDATE_LIST_ORDER;
        }
        if v >= V769 {
            m |= UPDATE_HAT;
        }
        m
    }
}

impl Packet for PlayerInfoUpdate {
    const KIND: PacketKind = PacketKind::PlayClientboundPlayerInfoUpdate;
    fn write(&self, out: &mut Vec<u8>, v: ProtocolVersion) -> Result<()> {
        use info_action::*;
        let actions = self.actions & Self::supported(v);
        out.put_u8(actions);
        out.put_varint(self.entries.len() as i32);
        for e in &self.entries {
            out.put_uuid(e.uuid);
            if actions & ADD_PLAYER != 0 {
                let p = e
                    .profile
                    .as_ref()
                    .ok_or_else(|| ProtoError::Invalid("ADD_PLAYER without profile".into()))?;
                out.put_string(&p.name);
                out.put_varint(p.properties.len() as i32);
                for pr in &p.properties {
                    out.put_string(&pr.name);
                    out.put_string(&pr.value);
                    out.put_bool(pr.signature.is_some());
                    if let Some(s) = &pr.signature {
                        out.put_string(s);
                    }
                }
            }
            if actions & INITIALIZE_CHAT != 0 {
                out.put_bool(false);
            }
            if actions & UPDATE_GAME_MODE != 0 {
                out.put_varint(e.game_mode);
            }
            if actions & UPDATE_LISTED != 0 {
                out.put_bool(e.listed);
            }
            if actions & UPDATE_LATENCY != 0 {
                out.put_varint(e.latency);
            }
            if actions & UPDATE_DISPLAY_NAME != 0 {
                out.put_bool(e.display_name.is_some());
                if let Some(t) = &e.display_name {
                    put_nbt(out, Some(t));
                }
            }
            if actions & UPDATE_LIST_ORDER != 0 {
                out.put_varint(e.list_order);
            }
            if actions & UPDATE_HAT != 0 {
                out.put_bool(e.show_hat);
            }
        }
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _v: ProtocolVersion) -> Result<Self> {
        use info_action::*;
        let actions = r.u8()?;
        let entries = r.list(1 << 12, |r| {
            let uuid = r.uuid()?;
            let mut e = PlayerInfoEntry {
                uuid,
                profile: None,
                game_mode: 0,
                listed: false,
                latency: 0,
                display_name: None,
                list_order: 0,
                show_hat: false,
            };
            if actions & ADD_PLAYER != 0 {
                let name = r.string(16)?;
                let properties = r.list(16, |r| {
                    Ok(crate::packets::login::Property {
                        name: r.string(64)?,
                        value: r.string(32767)?,
                        signature: r.option(|r| r.string(1024))?,
                    })
                })?;
                e.profile = Some(crate::packets::login::GameProfile {
                    id: uuid,
                    name,
                    properties,
                });
            }
            if actions & INITIALIZE_CHAT != 0 && r.bool()? {
                return Err(ProtoError::Invalid("chat sessions are not decoded".into()));
            }
            if actions & UPDATE_GAME_MODE != 0 {
                e.game_mode = r.varint()?;
            }
            if actions & UPDATE_LISTED != 0 {
                e.listed = r.bool()?;
            }
            if actions & UPDATE_LATENCY != 0 {
                e.latency = r.varint()?;
            }
            if actions & UPDATE_DISPLAY_NAME != 0 {
                e.display_name = r.option(|r| r.nbt())?.flatten();
            }
            if actions & UPDATE_LIST_ORDER != 0 {
                e.list_order = r.varint()?;
            }
            if actions & UPDATE_HAT != 0 {
                e.show_hat = r.bool()?;
            }
            Ok(e)
        })?;
        Ok(Self { actions, entries })
    }
}

/// `minecraft:player_info_remove`
#[derive(Clone, Debug, PartialEq)]
pub struct PlayerInfoRemove(pub Vec<uuid::Uuid>);

impl Packet for PlayerInfoRemove {
    const KIND: PacketKind = PacketKind::PlayClientboundPlayerInfoRemove;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        out.put_varint(self.0.len() as i32);
        self.0.iter().for_each(|u| out.put_uuid(*u));
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Ok(Self(r.list(1 << 12, |r| r.uuid())?))
    }
}

/// `minecraft:add_entity`
#[derive(Clone, Debug, PartialEq)]
pub struct AddEntity {
    pub id: i32,
    pub uuid: uuid::Uuid,
    pub entity_type: i32,
    pub pos: [f64; 3],
    pub velocity: [f64; 3],
    pub pitch: u8,
    pub yaw: u8,
    pub head_yaw: u8,
    pub data: i32,
}

/// Pre-1.21.9 velocity: three shorts of 1/8000 block per tick, clamped to +-3.9.
fn velocity_short(v: f64) -> i16 {
    (v.clamp(-3.9, 3.9) * 8000.0).round() as i16
}

impl Packet for AddEntity {
    const KIND: PacketKind = PacketKind::PlayClientboundAddEntity;
    fn write(&self, out: &mut Vec<u8>, v: ProtocolVersion) -> Result<()> {
        out.put_varint(self.id);
        out.put_uuid(self.uuid);
        out.put_varint(self.entity_type);
        self.pos.iter().for_each(|c| out.put_f64(*c));
        if v >= V773 {
            crate::buf::lp_vec3::write(out, self.velocity);
        }
        out.put_u8(self.pitch);
        out.put_u8(self.yaw);
        out.put_u8(self.head_yaw);
        out.put_varint(self.data);
        if v < V773 {
            self.velocity.iter().for_each(|c| out.put_i16(velocity_short(*c)));
        }
        Ok(())
    }
    fn read(r: &mut Reader<'_>, v: ProtocolVersion) -> Result<Self> {
        let id = r.varint()?;
        let uuid = r.uuid()?;
        let entity_type = r.varint()?;
        let pos = [r.f64()?, r.f64()?, r.f64()?];
        let mut velocity = if v >= V773 {
            crate::buf::lp_vec3::read(r)?
        } else {
            [0.0; 3]
        };
        let (pitch, yaw, head_yaw) = (r.u8()?, r.u8()?, r.u8()?);
        let data = r.varint()?;
        if v < V773 {
            velocity = [
                r.i16()? as f64 / 8000.0,
                r.i16()? as f64 / 8000.0,
                r.i16()? as f64 / 8000.0,
            ];
        }
        Ok(Self {
            id,
            uuid,
            entity_type,
            pos,
            velocity,
            pitch,
            yaw,
            head_yaw,
            data,
        })
    }
}

/// `minecraft:remove_entities`
#[derive(Clone, Debug, PartialEq)]
pub struct RemoveEntities(pub Vec<i32>);

impl Packet for RemoveEntities {
    const KIND: PacketKind = PacketKind::PlayClientboundRemoveEntities;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        out.put_varint(self.0.len() as i32);
        self.0.iter().for_each(|i| out.put_varint(*i));
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Ok(Self(r.list(1 << 16, |r| r.varint())?))
    }
}

/// Relative entity move: deltas in 1/4096 block (`ClientboundMoveEntityPacket`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MoveEntity {
    pub id: i32,
    pub delta: Option<[i16; 3]>,
    pub rot: Option<(u8, u8)>,
    pub on_ground: bool,
}

/// Ticks a 26.3+ client spreads one relative move or position sync over: the three steps
/// older clients always used.
const INTERPOLATION_TICKS: i32 = 3;

macro_rules! move_entity_packet {
    ($name:ident, $kind:ident, $pos:expr, $rot:expr) => {
        #[derive(Clone, Copy, Debug, PartialEq)]
        pub struct $name(pub MoveEntity);

        impl Packet for $name {
            const KIND: PacketKind = PacketKind::$kind;
            fn write(&self, out: &mut Vec<u8>, v: ProtocolVersion) -> Result<()> {
                out.put_varint(self.0.id);
                if v >= V777 {
                    // 26.3 moved the ground flag up and sends moves as a list of timed steps.
                    if $pos {
                        out.put_varint(self.0.on_ground as i32 | 1 << 1);
                        if v >= V778 {
                            out.put_bool(true); // start immediately
                        }
                        out.put_varint(INTERPOLATION_TICKS);
                    } else {
                        out.put_bool(self.0.on_ground);
                    }
                }
                if let Some(d) = self.0.delta {
                    d.iter().for_each(|c| out.put_i16(*c));
                }
                if let Some((y, p)) = self.0.rot {
                    out.put_u8(y);
                    out.put_u8(p);
                }
                if v < V777 {
                    out.put_bool(self.0.on_ground);
                }
                Ok(())
            }
            fn read(r: &mut Reader<'_>, v: ProtocolVersion) -> Result<Self> {
                let id = r.varint()?;
                let mut on_ground = false;
                if v >= V777 {
                    if $pos {
                        let flags = r.varint()?;
                        on_ground = flags & 1 != 0;
                        if flags >> 1 != 1 {
                            return Err(ProtoError::Invalid(format!("{} move steps", flags >> 1)));
                        }
                        if v >= V778 {
                            r.bool()?;
                        }
                        r.varint()?;
                    } else {
                        on_ground = r.bool()?;
                    }
                }
                let delta = if $pos {
                    Some([r.i16()?, r.i16()?, r.i16()?])
                } else {
                    None
                };
                let rot = if $rot { Some((r.u8()?, r.u8()?)) } else { None };
                if v < V777 {
                    on_ground = r.bool()?;
                }
                Ok(Self(MoveEntity {
                    id,
                    delta,
                    rot,
                    on_ground,
                }))
            }
        }
    };
}

move_entity_packet!(MoveEntityPos, PlayClientboundMoveEntityPos, true, false);
move_entity_packet!(MoveEntityPosRot, PlayClientboundMoveEntityPosRot, true, true);
move_entity_packet!(MoveEntityRot, PlayClientboundMoveEntityRot, false, true);

/// `minecraft:rotate_head`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RotateHead {
    pub id: i32,
    pub head_yaw: u8,
}

impl Packet for RotateHead {
    const KIND: PacketKind = PacketKind::PlayClientboundRotateHead;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        out.put_varint(self.id);
        out.put_u8(self.head_yaw);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Ok(Self {
            id: r.varint()?,
            head_yaw: r.u8()?,
        })
    }
}

/// `minecraft:entity_position_sync` (1.21.2+): absolute position, velocity and rotation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EntityPositionSync {
    pub id: i32,
    pub pos: [f64; 3],
    /// Not sent since 26.3.
    pub delta: [f64; 3],
    pub yaw: f32,
    pub pitch: f32,
    /// 26.4+ clients turn the head with this packet too.
    pub head_yaw: f32,
    pub on_ground: bool,
}

impl Packet for EntityPositionSync {
    const KIND: PacketKind = PacketKind::PlayClientboundEntityPositionSync;
    fn write(&self, out: &mut Vec<u8>, v: ProtocolVersion) -> Result<()> {
        out.put_varint(self.id);
        if v >= V777 {
            out.put_varint(1); // a stepped path ...
            out.put_varint(1); // ... of one step
        }
        self.pos.iter().for_each(|c| out.put_f64(*c));
        if v >= V777 {
            out.put_varint(INTERPOLATION_TICKS);
            if v >= V778 {
                out.put_bool(true); // start immediately
            }
        } else {
            self.delta.iter().for_each(|c| out.put_f64(*c));
        }
        out.put_f32(self.yaw);
        out.put_f32(self.pitch);
        if v >= V778 {
            out.put_f32(self.head_yaw);
        }
        out.put_bool(self.on_ground);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, v: ProtocolVersion) -> Result<Self> {
        let id = r.varint()?;
        if v >= V777 && (r.varint()?, r.varint()?) != (1, 1) {
            return Err(ProtoError::Invalid("position sync path".into()));
        }
        let pos = [r.f64()?, r.f64()?, r.f64()?];
        let mut delta = [0.0; 3];
        if v >= V777 {
            r.varint()?;
            if v >= V778 {
                r.bool()?;
            }
        } else {
            delta = [r.f64()?, r.f64()?, r.f64()?];
        }
        let yaw = r.f32()?;
        Ok(Self {
            id,
            pos,
            delta,
            yaw,
            pitch: r.f32()?,
            head_yaw: if v >= V778 { r.f32()? } else { yaw },
            on_ground: r.bool()?,
        })
    }
}

/// `minecraft:teleport_entity` as used before 1.21.2 (absolute position, byte angles).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TeleportEntityLegacy {
    pub id: i32,
    pub pos: [f64; 3],
    pub yaw: u8,
    pub pitch: u8,
    pub on_ground: bool,
}

impl Packet for TeleportEntityLegacy {
    const KIND: PacketKind = PacketKind::PlayClientboundTeleportEntity;
    fn write(&self, out: &mut Vec<u8>, v: ProtocolVersion) -> Result<()> {
        if v >= V768 {
            return Err(ProtoError::NotInVersion("legacy teleport_entity"));
        }
        out.put_varint(self.id);
        self.pos.iter().for_each(|c| out.put_f64(*c));
        out.put_u8(self.yaw);
        out.put_u8(self.pitch);
        out.put_bool(self.on_ground);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Ok(Self {
            id: r.varint()?,
            pos: [r.f64()?, r.f64()?, r.f64()?],
            yaw: r.u8()?,
            pitch: r.u8()?,
            on_ground: r.bool()?,
        })
    }
}

/// `minecraft:respawn`: switches the client to another world (used for instance moves).
#[derive(Clone, Debug, PartialEq)]
pub struct Respawn {
    pub spawn: SpawnInfo,
    /// Bit 1 keep attributes, bit 2 keep entity data.
    pub data_to_keep: u8,
}

impl Packet for Respawn {
    const KIND: PacketKind = PacketKind::PlayClientboundRespawn;
    fn write(&self, out: &mut Vec<u8>, v: ProtocolVersion) -> Result<()> {
        self.spawn.write(out, v);
        out.put_u8(self.data_to_keep);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, v: ProtocolVersion) -> Result<Self> {
        Ok(Self {
            spawn: SpawnInfo::read(r, v)?,
            data_to_keep: r.u8()?,
        })
    }
}

/// `minecraft:forget_level_chunk`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ForgetLevelChunk {
    pub x: i32,
    pub z: i32,
}

impl Packet for ForgetLevelChunk {
    const KIND: PacketKind = PacketKind::PlayClientboundForgetLevelChunk;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        // ChunkPos.toLong: x in the low 32 bits.
        out.put_i64((self.x as u32 as i64) | ((self.z as u32 as i64) << 32));
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        let l = r.i64()?;
        Ok(Self {
            x: l as i32,
            z: (l >> 32) as i32,
        })
    }
}

/// Player actions sent with `player_command` (canonical names; ids differ per protocol).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerAction {
    /// 1.20.3-1.21.1 only (later through `player_input`).
    PressShift,
    ReleaseShift,
    StopSleeping,
    StartSprinting,
    StopSprinting,
    StartRidingJump,
    StopRidingJump,
    OpenInventory,
    StartFallFlying,
}

const ACTIONS_OLD: [PlayerAction; 9] = [
    PlayerAction::PressShift,
    PlayerAction::ReleaseShift,
    PlayerAction::StopSleeping,
    PlayerAction::StartSprinting,
    PlayerAction::StopSprinting,
    PlayerAction::StartRidingJump,
    PlayerAction::StopRidingJump,
    PlayerAction::OpenInventory,
    PlayerAction::StartFallFlying,
];

/// `minecraft:player_command`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlayerCommand {
    pub entity_id: i32,
    pub action: PlayerAction,
    pub data: i32,
}

impl Packet for PlayerCommand {
    const KIND: PacketKind = PacketKind::PlayServerboundPlayerCommand;
    fn write(&self, out: &mut Vec<u8>, v: ProtocolVersion) -> Result<()> {
        let table: &[PlayerAction] = if v >= V771 {
            &ACTIONS_OLD[2..]
        } else {
            &ACTIONS_OLD
        };
        let id = table
            .iter()
            .position(|a| *a == self.action)
            .ok_or(ProtoError::NotInVersion("player action"))?;
        out.put_varint(self.entity_id);
        out.put_varint(id as i32);
        out.put_varint(self.data);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, v: ProtocolVersion) -> Result<Self> {
        let table: &[PlayerAction] = if v >= V771 {
            &ACTIONS_OLD[2..]
        } else {
            &ACTIONS_OLD
        };
        let entity_id = r.varint()?;
        let id = r.varint()?;
        let action = *table
            .get(id as usize)
            .ok_or_else(|| ProtoError::Invalid(format!("player action {id}")))?;
        Ok(Self {
            entity_id,
            action,
            data: r.varint()?,
        })
    }
}

/// `minecraft:player_input` (1.21.2+): movement key state bits
/// (forward 1, backward 2, left 4, right 8, jump 16, shift 32, sprint 64).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlayerInput {
    pub flags: u8,
}

impl PlayerInput {
    pub const SHIFT: u8 = 32;
    pub const SPRINT: u8 = 64;
}

impl Packet for PlayerInput {
    const KIND: PacketKind = PacketKind::PlayServerboundPlayerInput;
    fn write(&self, out: &mut Vec<u8>, v: ProtocolVersion) -> Result<()> {
        if v < V768 {
            out.put_f32(0.0);
            out.put_f32(0.0);
            out.put_u8(self.flags >> 4 & 1 | self.flags >> 4 & 2);
            return Ok(());
        }
        out.put_u8(self.flags);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, v: ProtocolVersion) -> Result<Self> {
        if v < V768 {
            // Sent by passengers only: sideways, forward, then jump 1 and leave 2.
            let (_, _) = (r.f32()?, r.f32()?);
            let old = r.u8()?;
            return Ok(Self {
                flags: (old & 1) << 4 | (old & 2) << 4,
            });
        }
        Ok(Self { flags: r.u8()? })
    }
}

/// `minecraft:swing`: 0 main hand, 1 off hand. Since 26.3 clients send `minecraft:punch`
/// (no fields, main hand only) for swings that hit nothing or a block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Swing {
    pub hand: i32,
}

impl Packet for Swing {
    const KIND: PacketKind = PacketKind::PlayServerboundSwing;
    fn kind_for(v: ProtocolVersion) -> PacketKind {
        if v >= V777 {
            PacketKind::PlayServerboundPunch
        } else {
            PacketKind::PlayServerboundSwing
        }
    }
    fn write(&self, out: &mut Vec<u8>, v: ProtocolVersion) -> Result<()> {
        if v < V777 {
            out.put_varint(self.hand);
        } else if self.hand != 0 {
            return Err(ProtoError::NotInVersion("off hand swing"));
        }
        Ok(())
    }
    fn read(r: &mut Reader<'_>, v: ProtocolVersion) -> Result<Self> {
        Ok(Self {
            hand: if v < V777 { r.varint()? } else { 0 },
        })
    }
}

/// `minecraft:animate`: 0 swing main hand, 2 wake up, 3 swing off hand, 4 critical, 5 magic
/// critical. Since 26.3 arm swings are [`SwingAnimation`] packets, and this type is sent as one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Animate {
    pub entity_id: i32,
    pub action: u8,
}

impl Animate {
    /// The arm (0 main, 1 off) this animation swings.
    fn swung_hand(&self) -> Option<i32> {
        match self.action {
            0 => Some(0),
            3 => Some(1),
            _ => None,
        }
    }
}

impl Packet for Animate {
    const KIND: PacketKind = PacketKind::PlayClientboundAnimate;
    fn wire_kind(&self, v: ProtocolVersion) -> PacketKind {
        if v >= V777 && self.swung_hand().is_some() {
            PacketKind::PlayClientboundSwingAnimation
        } else {
            Self::KIND
        }
    }
    fn write(&self, out: &mut Vec<u8>, v: ProtocolVersion) -> Result<()> {
        if v >= V777 {
            if let Some(hand) = self.swung_hand() {
                return SwingAnimation {
                    entity_id: self.entity_id,
                    hand,
                    kind: SwingAnimation::WHACK,
                    duration: 6,
                }
                .write(out, v);
            }
            out.put_varint(self.entity_id);
            out.put_u8(match self.action {
                2 => 0,
                4 => 1,
                5 => 2,
                a => return Err(ProtoError::Invalid(format!("animation {a}"))),
            });
            return Ok(());
        }
        out.put_varint(self.entity_id);
        out.put_u8(self.action);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, v: ProtocolVersion) -> Result<Self> {
        Ok(Self {
            entity_id: r.varint()?,
            action: match r.u8()? {
                a if v < V777 => a,
                0 => 2,
                1 => 4,
                2 => 5,
                a => return Err(ProtoError::Invalid(format!("animation {a}"))),
            },
        })
    }
}

/// `minecraft:swing_animation` (26.3+): an arm swing with its style and length.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SwingAnimation {
    pub entity_id: i32,
    /// 0 main hand, 1 off hand.
    pub hand: i32,
    /// `SwingAnimationType`: 0 none, 1 whack, 2 stab.
    pub kind: i32,
    pub duration: i32,
}

impl SwingAnimation {
    pub const WHACK: i32 = 1;
    pub const STAB: i32 = 2;
}

impl Packet for SwingAnimation {
    const KIND: PacketKind = PacketKind::PlayClientboundSwingAnimation;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        out.put_varint(self.entity_id);
        out.put_varint(self.hand);
        out.put_varint(self.kind);
        out.put_varint(self.duration);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Ok(Self {
            entity_id: r.varint()?,
            hand: r.varint()?,
            kind: r.varint()?,
            duration: r.varint()?,
        })
    }
}

/// A synced entity data value. Serializer ids come from the protocol's
/// `EntityDataSerializers` table (passed in by the caller per protocol).
#[derive(Clone, Debug, PartialEq)]
pub enum DataValue {
    Byte(i8),
    Int(i32),
    Float(f32),
    Bool(bool),
    /// `Pose` ordinal.
    Pose(i32),
    OptComponent(Option<Tag>),
    /// `OptionalInt` as VarInt (0 = empty, n+1 = value).
    OptUnsignedInt(Option<i32>),
    /// `HumanoidArm` ordinal (1.21.9+ serializer; before, a byte).
    Arm(i32),
    /// 3D float vector (`Vector3f`, e.g. Display scale / translation).
    Vector3([f32; 3]),
    /// A value already encoded for the target protocol (item stacks).
    Raw(Vec<u8>),
}

/// `minecraft:set_time`; 1.21.2 split the frozen-time sign into a boolean, 26.1 replaced the
/// day time by a list of `minecraft:world_clock` states (0 overworld, 1 the end).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SetTime {
    pub game_time: i64,
    pub day_time: i64,
    pub tick_day_time: bool,
}

impl Packet for SetTime {
    const KIND: PacketKind = PacketKind::PlayClientboundSetTime;
    fn write(&self, out: &mut Vec<u8>, v: ProtocolVersion) -> Result<()> {
        out.put_i64(self.game_time);
        if v >= V775 {
            out.put_varint(2);
            for clock in 0..2 {
                out.put_varint(clock);
                out.put_varlong(self.day_time);
                out.put_f32(0.0); // partial tick
                out.put_f32(self.tick_day_time as u8 as f32); // tick rate
            }
        } else if v >= V768 {
            out.put_i64(self.day_time);
            out.put_bool(self.tick_day_time);
        } else {
            out.put_i64(if self.tick_day_time {
                self.day_time
            } else {
                -self.day_time.max(1)
            });
        }
        Ok(())
    }
    fn read(r: &mut Reader<'_>, v: ProtocolVersion) -> Result<Self> {
        let game_time = r.i64()?;
        if v >= V775 {
            let clocks = r.list(64, |r| Ok((r.varint()?, r.varlong()?, r.f32()?, r.f32()?)))?;
            let (_, day_time, _, rate) = *clocks
                .iter()
                .find(|c| c.0 == 0)
                .ok_or_else(|| ProtoError::Invalid("no overworld clock".into()))?;
            return Ok(Self {
                game_time,
                day_time,
                tick_day_time: rate != 0.0,
            });
        }
        let day_time = r.i64()?;
        let tick_day_time = if v >= V768 { r.bool()? } else { day_time >= 0 };
        Ok(Self {
            game_time,
            day_time: if v < V768 {
                day_time.saturating_abs()
            } else {
                day_time
            },
            tick_day_time,
        })
    }
}

/// One entry of `set_entity_data`: (index, serializer id in the target protocol, value).
#[derive(Clone, Debug, PartialEq)]
pub struct DataEntry {
    pub index: u8,
    pub serializer: i32,
    pub value: DataValue,
}

/// `minecraft:set_entity_data` (write-only: values are produced by the server).
#[derive(Clone, Debug, PartialEq)]
pub struct SetEntityData {
    pub entity_id: i32,
    pub entries: Vec<DataEntry>,
}

impl Packet for SetEntityData {
    const KIND: PacketKind = PacketKind::PlayClientboundSetEntityData;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        out.put_varint(self.entity_id);
        for e in &self.entries {
            out.put_u8(e.index);
            out.put_varint(e.serializer);
            match &e.value {
                DataValue::Byte(b) => out.put_i8(*b),
                DataValue::Int(i) | DataValue::Pose(i) | DataValue::Arm(i) => out.put_varint(*i),
                DataValue::Float(f) => out.put_f32(*f),
                DataValue::Bool(b) => out.put_bool(*b),
                DataValue::OptComponent(c) => {
                    out.put_bool(c.is_some());
                    if let Some(t) = c {
                        put_nbt(out, Some(t));
                    }
                }
                DataValue::OptUnsignedInt(o) => out.put_varint(o.map_or(0, |v| v + 1)),
                DataValue::Vector3(v) => {
                    out.put_f32(v[0]);
                    out.put_f32(v[1]);
                    out.put_f32(v[2]);
                }
                DataValue::Raw(b) => out.put_slice(b),
            }
        }
        out.put_u8(255);
        Ok(())
    }
    fn read(_: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Err(ProtoError::Invalid(
            "set_entity_data is decoded per serializer table (not needed server-side)".into(),
        ))
    }
}

/// `minecraft:player_abilities`; the same fields apply to all supported versions.
#[derive(Clone, Debug, PartialEq)]
pub struct PlayerAbilities {
    pub flags: u8,
    pub flying_speed: f32,
    pub walking_speed: f32,
}

impl Packet for PlayerAbilities {
    const KIND: PacketKind = PacketKind::PlayClientboundPlayerAbilities;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        out.put_u8(self.flags);
        out.put_f32(self.flying_speed);
        out.put_f32(self.walking_speed);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Ok(Self {
            flags: r.u8()?,
            flying_speed: r.f32()?,
            walking_speed: r.f32()?,
        })
    }
}

/// Clients can request only their flying state; the server owns the other abilities.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlayerAbilitiesIn {
    pub flying: bool,
}

impl Packet for PlayerAbilitiesIn {
    const KIND: PacketKind = PacketKind::PlayServerboundPlayerAbilities;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        out.put_u8(if self.flying { 2 } else { 0 });
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Ok(Self {
            flying: r.u8()? & 2 != 0,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::packets::{decode, encode_to_vec, split};
    use crate::{Direction, State};

    fn round<P: Packet + PartialEq + std::fmt::Debug>(p: &P, dir: Direction) {
        for v in ProtocolVersion::ALL {
            if P::KIND.id(v).is_none() {
                continue;
            }
            let body = encode_to_vec(p, v).unwrap();
            let (kind, r) = split(&body, v, State::Play, dir).unwrap();
            assert_eq!(kind, P::KIND);
            let back: P = decode(r, v).unwrap();
            // Fields absent in old versions decode to defaults; compare on the latest only.
            if v == ProtocolVersion::LATEST {
                assert_eq!(&back, p);
            }
        }
    }

    #[test]
    fn abilities_have_identical_payloads_across_supported_versions() {
        for v in ProtocolVersion::ALL {
            for flags in [0, 2, 5, 7, 13, 15] {
                let abilities = PlayerAbilities {
                    flags,
                    flying_speed: 0.05,
                    walking_speed: 0.1,
                };
                let mut bytes = Vec::new();
                abilities.write(&mut bytes, v).unwrap();
                assert_eq!(bytes.len(), 9);
                assert_eq!(bytes[0], flags);
                assert_eq!(&bytes[1..5], &0.05f32.to_be_bytes());
                assert_eq!(&bytes[5..9], &0.1f32.to_be_bytes());
                assert_eq!(
                    PlayerAbilities::read(&mut Reader::new(&bytes), v).unwrap(),
                    abilities
                );
            }
            for flags in 0..=u8::MAX {
                let bytes = [flags];
                assert_eq!(
                    PlayerAbilitiesIn::read(&mut Reader::new(&bytes), v)
                        .unwrap()
                        .flying,
                    flags & 2 != 0
                );
            }
        }
    }

    #[test]
    fn time_packets_keep_clock_and_freeze_semantics_in_every_version() {
        for v in ProtocolVersion::ALL {
            for tick_day_time in [false, true] {
                for day_time in [0, 1000, 6000, 24001] {
                    let packet = SetTime {
                        game_time: 12345,
                        day_time,
                        tick_day_time,
                    };
                    let bytes = encode_to_vec(&packet, v).unwrap();
                    let (_, reader) = split(&bytes, v, State::Play, Direction::Clientbound).unwrap();
                    let decoded = decode::<SetTime>(reader, v).unwrap();
                    assert_eq!(decoded.game_time, packet.game_time);
                    assert_eq!(decoded.tick_day_time, tick_day_time);
                    assert_eq!(
                        decoded.day_time,
                        if v < V768 && !tick_day_time && day_time == 0 {
                            1
                        } else {
                            day_time
                        }
                    );
                    // Payload after the VarInt packet id: two longs, plus the modern flag.
                    let mut raw = crate::buf::Reader::new(&bytes);
                    raw.varint().unwrap();
                    if v < V775 {
                        assert_eq!(raw.remaining(), if v >= V768 { 17 } else { 16 });
                    }
                }
            }
        }
    }

    #[test]
    fn play_round_trips() {
        round(
            &Login {
                entity_id: 7,
                hardcore: false,
                dimensions: vec!["minecraft:overworld".into()],
                max_players: 2760,
                view_distance: 10,
                simulation_distance: 10,
                reduced_debug_info: false,
                show_death_screen: false,
                do_limited_crafting: false,
                spawn: SpawnInfo {
                    dimension_type_id: 0,
                    dimension_type_name: String::new(),
                    dimension: "minecraft:overworld".into(),
                    hashed_seed: 0,
                    game_type: 2,
                    previous_game_type: -1,
                    is_debug: false,
                    is_flat: true,
                    last_death: None,
                    portal_cooldown: 0,
                    sea_level: 63,
                },
                online_mode: true,
                enforces_secure_chat: false,
            },
            Direction::Clientbound,
        );
        round(
            &PlayerPosition {
                teleport_id: 1,
                pos: [0.5, 100.0, -3.5],
                delta: [0.0; 3],
                yaw: 90.0,
                pitch: 0.0,
                relatives: 0,
            },
            Direction::Clientbound,
        );
        round(
            &MovePlayerPosRot(MovePlayer {
                pos: Some([1.0, 2.0, 3.0]),
                rot: Some((4.0, 5.0)),
                on_ground: true,
                horizontal_collision: true,
            }),
            Direction::Serverbound,
        );
    }

    #[test]
    fn player_command_uses_v771_cutoff() {
        for v in [V765, V768, V769, V770] {
            let p = PlayerCommand {
                entity_id: 7,
                action: PlayerAction::PressShift,
                data: 0,
            };
            let mut buf = Vec::new();
            p.write(&mut buf, v).unwrap();
            let decoded = PlayerCommand::read(&mut Reader::new(&buf), v).unwrap();
            assert_eq!(decoded, p, "PressShift on {v:?}");

            let elytra = PlayerCommand {
                entity_id: 7,
                action: PlayerAction::StartFallFlying,
                data: 0,
            };
            buf.clear();
            elytra.write(&mut buf, v).unwrap();
            assert_eq!(buf[1], 8, "StartFallFlying ordinal on {v:?}");
            assert_eq!(PlayerCommand::read(&mut Reader::new(&buf), v).unwrap(), elytra);
        }

        for v in [V771, V774] {
            let mut buf = Vec::new();
            let shift = PlayerCommand {
                entity_id: 7,
                action: PlayerAction::PressShift,
                data: 0,
            };
            assert!(shift.write(&mut buf, v).is_err());

            let elytra = PlayerCommand {
                entity_id: 7,
                action: PlayerAction::StartFallFlying,
                data: 0,
            };
            buf.clear();
            elytra.write(&mut buf, v).unwrap();
            assert_eq!(buf[1], 6, "StartFallFlying ordinal on {v:?}");
            assert_eq!(PlayerCommand::read(&mut Reader::new(&buf), v).unwrap(), elytra);
        }
    }

    #[test]
    fn explode_reads_inline_sound_on_v768_plus() {
        for v in [V768, V774] {
            let mut buf = Vec::new();
            for c in [1.0_f64, 2.0, 3.0] {
                buf.put_f64(c);
            }
            if v >= V773 {
                buf.put_f32(4.0);
                buf.put_i32(2);
            }
            buf.put_bool(false);
            buf.put_varint(12); // particle
            buf.put_varint(0); // inline sound (varint 0 => sound = -1)
            buf.put_string("minecraft:custom.boom");
            buf.put_bool(true);
            buf.put_f32(16.0);
            if v >= V773 {
                buf.put_varint(0); // block_particles
            }
            let mut r = Reader::new(&buf);
            let decoded = Explode::read(&mut r, v).unwrap();
            assert_eq!(decoded.sound, -1);
            assert_eq!(decoded.sound_name, "minecraft:custom.boom");
            assert!(r.rest().is_empty(), "trailing bytes on {v:?}");
        }
    }

    #[test]
    fn explode_sound_is_a_name_on_v765_and_a_holder_after() {
        let p = Explode {
            center: [1.0, 2.0, 3.0],
            radius: 4.0,
            blocks: vec![[1, -1, 0]],
            block_count: 1,
            knockback: Some([0.5, 0.25, -0.5]),
            interaction: 2,
            small_particle: 5,
            large_particle: 6,
            particle: 6,
            sound: 546,
            sound_name: "minecraft:entity.generic.explode".into(),
            block_particles: Vec::new(),
        };
        for v in ProtocolVersion::ALL {
            let mut out = Vec::new();
            p.write(&mut out, v).unwrap();
            let mut sound = Vec::new();
            if v == V765 {
                // ViaVersion v1_20_3to1_20_5 EXPLODE: `read(STRING)`, `read(OPTIONAL_FLOAT)`.
                sound.put_string("minecraft:entity.generic.explode");
                sound.put_bool(false);
            } else {
                sound.put_varint(547);
            }
            if v >= V773 {
                sound.put_varint(0); // block particles
            }
            if v == V777 {
                sound.put_bool(true); // play the sound
            }
            assert!(out.ends_with(&sound), "{v:?}");
            let mut r = Reader::new(&out);
            let back = Explode::read(&mut r, v).unwrap();
            assert_eq!(r.remaining(), 0, "{v:?}");
            let mut again = Vec::new();
            back.write(&mut again, v).unwrap();
            assert_eq!(again, out, "{v:?}");
        }
    }

    #[test]
    fn level_particles_and_vector3_round_trip() {
        let lp = LevelParticles {
            override_limiter: true,
            always_show: true,
            pos: [10.5, 90.0, -39.5],
            offset: [0.3, 0.2, 0.3],
            max_speed: 0.15,
            count: 250,
            particle_id: 42,
            extra: vec![1, 2, 3],
        };
        for v in ProtocolVersion::ALL {
            let mut expected = lp.clone();
            if v < V769 {
                expected.always_show = false;
            }
            let body = encode_to_vec(&lp, v).unwrap();
            let (kind, r) = split(&body, v, State::Play, Direction::Clientbound).unwrap();
            assert_eq!(kind, LevelParticles::KIND);
            let back: LevelParticles = decode(r, v).unwrap();
            assert_eq!(back, expected);
        }

        let sed = SetEntityData {
            entity_id: 99,
            entries: vec![DataEntry {
                index: 12,
                serializer: 35,
                value: DataValue::Vector3([2.4, 2.4, 2.4]),
            }],
        };
        let mut buf = Vec::new();
        sed.write(&mut buf, V774).unwrap();
        let mut r = Reader::new(&buf);
        assert_eq!(r.varint().unwrap(), 99);
        assert_eq!(r.u8().unwrap(), 12);
        assert_eq!(r.varint().unwrap(), 35);
        assert_eq!(r.f32().unwrap(), 2.4);
        assert_eq!(r.f32().unwrap(), 2.4);
        assert_eq!(r.f32().unwrap(), 2.4);
        assert_eq!(r.u8().unwrap(), 0xFF);
        assert!(r.rest().is_empty());
    }

    #[test]
    fn pre_1_21_9_velocity_shorts_survive_decode_encode() {
        // Decoding a 1/8000 short to f64 and re-encoding it must reproduce the wire value
        // for every in-range short (truncation lost one unit for 374 of 62,401 values).
        for raw in -31200i16..=31200 {
            assert_eq!(velocity_short(raw as f64 / 8000.0), raw, "raw {raw}");
        }
        for v in ProtocolVersion::ALL.into_iter().filter(|v| *v < V773) {
            for raw in [
                16380i16, -16380, 16377, -16377, 16342, -16342, 16319, -16319, 1, -1, 31200, -31200,
            ] {
                let mut motion = Vec::new();
                motion.put_varint(7);
                for _ in 0..3 {
                    motion.put_i16(raw);
                }
                let decoded = SetEntityMotion::read(&mut Reader::new(&motion), v).unwrap();
                let mut out = Vec::new();
                decoded.write(&mut out, v).unwrap();
                assert_eq!(out, motion, "set_entity_motion {v:?} raw {raw}");

                let mut add = Vec::new();
                add.put_varint(7);
                add.put_uuid(uuid::Uuid::from_u128(1));
                add.put_varint(2);
                for c in [1.0, 2.0, 3.0] {
                    add.put_f64(c);
                }
                add.put_u8(4);
                add.put_u8(5);
                add.put_u8(6);
                add.put_varint(0);
                for _ in 0..3 {
                    add.put_i16(raw);
                }
                let entity = AddEntity::read(&mut Reader::new(&add), v).unwrap();
                let mut back = Vec::new();
                entity.write(&mut back, v).unwrap();
                assert_eq!(back, add, "add_entity {v:?} raw {raw}");
            }
        }
    }
}

/// One node of `minecraft:commands`. The argument parser is already resolved to the
/// target protocol's `command_argument_type` id plus its encoded properties.
#[derive(Clone, Debug, PartialEq)]
pub struct CommandNode {
    /// Type (0 root, 1 literal, 2 argument) | 0x04 executable | 0x08 redirect |
    /// 0x10 custom suggestions | 0x20 restricted (1.21.6+, dropped for older protocols).
    pub flags: u8,
    pub children: Vec<i32>,
    pub redirect: Option<i32>,
    pub name: Option<String>,
    pub parser: Option<(i32, Vec<u8>)>,
    pub suggestions: Option<String>,
}

/// `minecraft:commands` (write-only: parser properties need the argument type table).
#[derive(Clone, Debug, PartialEq)]
pub struct Commands {
    pub nodes: Vec<CommandNode>,
    pub root: i32,
}

impl Packet for Commands {
    const KIND: PacketKind = PacketKind::PlayClientboundCommands;
    fn write(&self, out: &mut Vec<u8>, v: ProtocolVersion) -> Result<()> {
        out.put_varint(self.nodes.len() as i32);
        for n in &self.nodes {
            let mut flags = n.flags & 0x1F;
            if n.redirect.is_some() {
                flags |= 0x08;
            }
            if n.suggestions.is_some() {
                flags |= 0x10;
            }
            if v >= V771 {
                flags |= n.flags & 0x20;
            }
            out.put_u8(flags);
            out.put_varint(n.children.len() as i32);
            for c in &n.children {
                out.put_varint(*c);
            }
            if let Some(r) = n.redirect {
                out.put_varint(r);
            }
            if flags & 3 != 0 {
                out.put_string(n.name.as_deref().unwrap_or(""));
            }
            if flags & 3 == 2 {
                let (id, props) = n
                    .parser
                    .as_ref()
                    .ok_or(ProtoError::Invalid("argument node without parser".into()))?;
                out.put_varint(*id);
                out.put_slice(props);
            }
            if let Some(s) = &n.suggestions {
                if v >= V778 {
                    // Suggestion providers became registry entries.
                    out.put_varint(match s.as_str() {
                        "minecraft:available_sounds" => 1,
                        "minecraft:summonable_entities" => 2,
                        _ => 0, // ask the server
                    });
                } else {
                    out.put_string(s);
                }
            }
        }
        out.put_varint(self.root);
        Ok(())
    }
    fn read(_: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Err(ProtoError::Invalid(
            "commands is write-only (parser properties are per type)".into(),
        ))
    }
}

/// `minecraft:command_suggestion` (serverbound tab completion request).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandSuggestion {
    pub id: i32,
    /// Command text including the leading `/`.
    pub command: String,
}

impl Packet for CommandSuggestion {
    const KIND: PacketKind = PacketKind::PlayServerboundCommandSuggestion;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        out.put_varint(self.id);
        out.put_string(&self.command);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Ok(Self {
            id: r.varint()?,
            command: r.string(32500)?,
        })
    }
}

/// `minecraft:command_suggestions` (completion answer; `start`/`length` index the request text).
#[derive(Clone, Debug, PartialEq)]
pub struct CommandSuggestions {
    pub id: i32,
    pub start: i32,
    pub length: i32,
    pub matches: Vec<(String, Option<Tag>)>,
}

impl Packet for CommandSuggestions {
    const KIND: PacketKind = PacketKind::PlayClientboundCommandSuggestions;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        out.put_varint(self.id);
        out.put_varint(self.start);
        out.put_varint(self.length);
        out.put_varint(self.matches.len() as i32);
        for (m, tip) in &self.matches {
            out.put_string(m);
            out.put_bool(tip.is_some());
            if let Some(t) = tip {
                put_nbt(out, Some(t));
            }
        }
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        let (id, start, length) = (r.varint()?, r.varint()?, r.varint()?);
        let n = r.len(4096)?;
        let mut matches = Vec::with_capacity(n);
        for _ in 0..n {
            let m = r.string(32767)?;
            let tip = if r.bool()? { r.nbt()? } else { None };
            matches.push((m, tip));
        }
        Ok(Self {
            id,
            start,
            length,
            matches,
        })
    }
}

/// `minecraft:set_entity_motion` (LpVec3 since 1.21.9, 1/8000 shorts before).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SetEntityMotion {
    pub id: i32,
    pub velocity: [f64; 3],
}

impl Packet for SetEntityMotion {
    const KIND: PacketKind = PacketKind::PlayClientboundSetEntityMotion;
    fn write(&self, out: &mut Vec<u8>, v: ProtocolVersion) -> Result<()> {
        out.put_varint(self.id);
        if v >= V773 {
            crate::buf::lp_vec3::write(out, self.velocity);
        } else {
            self.velocity.iter().for_each(|c| out.put_i16(velocity_short(*c)));
        }
        Ok(())
    }
    fn read(r: &mut Reader<'_>, v: ProtocolVersion) -> Result<Self> {
        let id = r.varint()?;
        let velocity = if v >= V773 {
            crate::buf::lp_vec3::read(r)?
        } else {
            [
                r.i16()? as f64 / 8000.0,
                r.i16()? as f64 / 8000.0,
                r.i16()? as f64 / 8000.0,
            ]
        };
        Ok(Self { id, velocity })
    }
}

/// `minecraft:add_entity_motion` (26.4+): velocity added to an entity's own. Carries the
/// explosion knockback that older `explode` packets included.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AddEntityMotion {
    pub id: i32,
    pub velocity: [f64; 3],
}

impl Packet for AddEntityMotion {
    const KIND: PacketKind = PacketKind::PlayClientboundAddEntityMotion;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        out.put_varint(self.id);
        crate::buf::lp_vec3::write(out, self.velocity);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Ok(Self {
            id: r.varint()?,
            velocity: crate::buf::lp_vec3::read(r)?,
        })
    }
}

/// `minecraft:set_passengers`: who rides an entity (none = everyone got off).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SetPassengers {
    pub vehicle: i32,
    pub passengers: Vec<i32>,
}

impl Packet for SetPassengers {
    const KIND: PacketKind = PacketKind::PlayClientboundSetPassengers;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        out.put_varint(self.vehicle);
        out.put_varint(self.passengers.len() as i32);
        self.passengers.iter().for_each(|p| out.put_varint(*p));
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Ok(Self {
            vehicle: r.varint()?,
            passengers: r.list(1 << 10, |r| r.varint())?,
        })
    }
}

/// `minecraft:take_item_entity`: pickup animation of an item towards a collector.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TakeItemEntity {
    pub item: i32,
    pub collector: i32,
    pub amount: i32,
}

impl Packet for TakeItemEntity {
    const KIND: PacketKind = PacketKind::PlayClientboundTakeItemEntity;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        out.put_varint(self.item);
        out.put_varint(self.collector);
        out.put_varint(self.amount);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Ok(Self {
            item: r.varint()?,
            collector: r.varint()?,
            amount: r.varint()?,
        })
    }
}

/// `minecraft:ping` (play): a transaction the client answers with `pong` after applying
/// everything sent before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlayPing(pub i32);

impl Packet for PlayPing {
    const KIND: PacketKind = PacketKind::PlayClientboundPing;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        out.put_i32(self.0);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Ok(Self(r.i32()?))
    }
}

/// `minecraft:pong` (play).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlayPong(pub i32);

impl Packet for PlayPong {
    const KIND: PacketKind = PacketKind::PlayServerboundPong;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        out.put_i32(self.0);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Ok(Self(r.i32()?))
    }
}

empty_packet!(
    /// `minecraft:start_configuration`: back to the configuration phase (full client reset).
    StartConfiguration,
    PlayClientboundStartConfiguration
);
empty_packet!(
    /// `minecraft:configuration_acknowledged`
    ConfigurationAcknowledged,
    PlayServerboundConfigurationAcknowledged
);

/// `minecraft:sound` (a registered sound at a position).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sound {
    /// `minecraft:sound_event` registry id.
    pub id: i32,
    /// `SoundSource`: 0 master, 4 blocks, 5 hostile, 6 neutral, 7 players, 8 ambient.
    pub category: i32,
    pub pos: [f64; 3],
    pub volume: f32,
    pub pitch: f32,
    pub seed: i64,
}

impl Packet for Sound {
    const KIND: PacketKind = PacketKind::PlayClientboundSound;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        out.put_varint(self.id + 1);
        out.put_varint(self.category);
        for c in self.pos {
            out.put_i32((c * 8.0) as i32);
        }
        out.put_f32(self.volume);
        out.put_f32(self.pitch);
        out.put_i64(self.seed);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        let id = r.varint()? - 1;
        if id < 0 {
            return Err(ProtoError::Invalid("inline sound events are not read".into()));
        }
        Ok(Self {
            id,
            category: r.varint()?,
            pos: [
                r.i32()? as f64 / 8.0,
                r.i32()? as f64 / 8.0,
                r.i32()? as f64 / 8.0,
            ],
            volume: r.f32()?,
            pitch: r.f32()?,
            seed: r.i64()?,
        })
    }
}

/// `minecraft:level_event` (particles and sounds by event id, e.g. 2002 splash potion).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LevelEvent {
    pub event: i32,
    pub pos: BlockPos,
    pub data: i32,
    pub global: bool,
}

impl Packet for LevelEvent {
    const KIND: PacketKind = PacketKind::PlayClientboundLevelEvent;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        out.put_i32(self.event);
        out.put_block_pos(self.pos);
        out.put_i32(self.data);
        out.put_bool(self.global);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Ok(Self {
            event: r.i32()?,
            pos: r.block_pos()?,
            data: r.i32()?,
            global: r.bool()?,
        })
    }
}

/// One weighted block particle of an explosion (`ExplosionParticleInfo`, 1.21.9+).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlockParticle {
    /// `minecraft:particle_type` id (particles without options only).
    pub particle: i32,
    pub scaling: f32,
    pub speed: f32,
    pub weight: i32,
}

/// `minecraft:explode`. The layouts:
/// - 1.20.3–1.21.1: center, radius, destroyed block offsets, knockback (floats), block
///   interaction, small and large particle, sound;
/// - 1.21.2–1.21.8: center, optional knockback, the chosen particle, sound id;
/// - 1.21.9+: center, radius, block count, optional knockback, particle, sound id, block
///   particles;
/// - 26.3: the same and whether the sound is played;
/// - 26.4+: no knockback (sent as [`AddEntityMotion`]), optional particle and sound.
#[derive(Clone, Debug, PartialEq)]
pub struct Explode {
    pub center: [f64; 3],
    pub radius: f32,
    /// Destroyed block offsets from the floored center (only 1.20.3–1.21.1 send them).
    pub blocks: Vec<[i8; 3]>,
    /// Count of affected blocks (1.21.9+).
    pub block_count: i32,
    pub knockback: Option<[f64; 3]>,
    /// `Explosion.BlockInteraction`: 0 keep, 1 destroy, 2 destroy with decay, 3 trigger.
    pub interaction: i32,
    pub small_particle: i32,
    pub large_particle: i32,
    /// The particle 1.21.2+ clients get (small or large, chosen by the server).
    pub particle: i32,
    /// `minecraft:sound_event` id in this protocol (`Holder`: id + 1 on the wire; -1 = an
    /// inline sound event was read).
    pub sound: i32,
    /// Sound event name. 1.20.3/1.20.4 have no holder here: the client gets the name itself
    /// (`SoundEvent.writeToNetwork`). Newer protocols use it only for inline events.
    pub sound_name: String,
    pub block_particles: Vec<BlockParticle>,
}

impl Explode {
    fn write_sound(&self, out: &mut Vec<u8>, v: ProtocolVersion) {
        if v >= V766 {
            out.put_varint(self.sound + 1);
        }
        if v < V766 || self.sound < 0 {
            out.put_string(&self.sound_name);
            out.put_bool(false); // no fixed range
        }
    }

    fn read_sound(&mut self, r: &mut Reader<'_>, v: ProtocolVersion) -> Result<()> {
        self.sound = if v >= V766 { r.varint()? - 1 } else { -1 };
        if self.sound < 0 {
            self.sound_name = r.identifier()?;
            if r.bool()? {
                r.f32()?;
            }
        }
        Ok(())
    }
}

impl Packet for Explode {
    const KIND: PacketKind = PacketKind::PlayClientboundExplode;
    fn write(&self, out: &mut Vec<u8>, v: ProtocolVersion) -> Result<()> {
        for c in self.center {
            out.put_f64(c);
        }
        if v <= V767 {
            out.put_f32(self.radius);
            out.put_varint(self.blocks.len() as i32);
            for b in &self.blocks {
                for c in b {
                    out.put_i8(*c);
                }
            }
            let k = self.knockback.unwrap_or([0.0; 3]);
            for c in k {
                out.put_f32(c as f32);
            }
            out.put_varint(self.interaction);
            out.put_varint(self.small_particle);
            out.put_varint(self.large_particle);
            self.write_sound(out, v);
            return Ok(());
        }
        if v >= V773 {
            out.put_f32(self.radius);
            out.put_i32(self.block_count);
        }
        if v >= V778 {
            out.put_bool(true); // has a particle
        } else {
            out.put_bool(self.knockback.is_some());
            if let Some(k) = self.knockback {
                for c in k {
                    out.put_f64(c);
                }
            }
        }
        out.put_varint(self.particle);
        if v >= V778 {
            out.put_bool(true); // has a sound
        }
        self.write_sound(out, v);
        if v >= V773 {
            out.put_varint(self.block_particles.len() as i32);
            for b in &self.block_particles {
                out.put_varint(b.particle);
                out.put_f32(b.scaling);
                out.put_f32(b.speed);
                out.put_varint(b.weight);
            }
        }
        if v == V777 {
            out.put_bool(true); // play the sound
        }
        Ok(())
    }
    fn read(r: &mut Reader<'_>, v: ProtocolVersion) -> Result<Self> {
        let center = [r.f64()?, r.f64()?, r.f64()?];
        let mut p = Explode {
            center,
            radius: 0.0,
            blocks: Vec::new(),
            block_count: 0,
            knockback: None,
            interaction: 0,
            small_particle: 0,
            large_particle: 0,
            particle: 0,
            sound: 0,
            sound_name: String::new(),
            block_particles: Vec::new(),
        };
        if v <= V767 {
            p.radius = r.f32()?;
            let n = r.varint()?;
            if !(0..=1 << 16).contains(&n) {
                return Err(ProtoError::Invalid(format!("{n} explosion records")));
            }
            for _ in 0..n {
                p.blocks.push([r.i8()?, r.i8()?, r.i8()?]);
            }
            let k = [r.f32()? as f64, r.f32()? as f64, r.f32()? as f64];
            p.knockback = (k != [0.0; 3]).then_some(k);
            p.interaction = r.varint()?;
            p.small_particle = r.varint()?;
            p.large_particle = r.varint()?;
            p.read_sound(r, v)?;
            p.block_count = p.blocks.len() as i32;
            return Ok(p);
        }
        if v >= V773 {
            p.radius = r.f32()?;
            p.block_count = r.i32()?;
        }
        if v >= V778 {
            if !r.bool()? {
                return Err(ProtoError::Invalid("explosion without a particle".into()));
            }
        } else if r.bool()? {
            p.knockback = Some([r.f64()?, r.f64()?, r.f64()?]);
        }
        p.particle = r.varint()?;
        if v >= V778 && !r.bool()? {
            return Err(ProtoError::Invalid("explosion without a sound".into()));
        }
        p.read_sound(r, v)?;
        if v >= V773 {
            let n = r.varint()?;
            if !(0..=256).contains(&n) {
                return Err(ProtoError::Invalid(format!("{n} block particles")));
            }
            for _ in 0..n {
                p.block_particles.push(BlockParticle {
                    particle: r.varint()?,
                    scaling: r.f32()?,
                    speed: r.f32()?,
                    weight: r.varint()?,
                });
            }
        }
        if v == V777 {
            r.bool()?;
        }
        Ok(p)
    }
}

/// `minecraft:block_event` (chest lids, note blocks, pistons).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockEvent {
    pub pos: BlockPos,
    pub action: u8,
    pub param: u8,
    /// `minecraft:block` registry id in this protocol.
    pub block: i32,
}

impl Packet for BlockEvent {
    const KIND: PacketKind = PacketKind::PlayClientboundBlockEvent;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        out.put_block_pos(self.pos);
        out.put_u8(self.action);
        out.put_u8(self.param);
        out.put_varint(self.block);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Ok(Self {
            pos: r.block_pos()?,
            action: r.u8()?,
            param: r.u8()?,
            block: r.varint()?,
        })
    }
}

/// `minecraft:set_experience`
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SetExperience {
    pub progress: f32,
    pub level: i32,
    pub total: i32,
}

impl Packet for SetExperience {
    const KIND: PacketKind = PacketKind::PlayClientboundSetExperience;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        out.put_f32(self.progress);
        out.put_varint(self.level);
        out.put_varint(self.total);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Ok(Self {
            progress: r.f32()?,
            level: r.varint()?,
            total: r.varint()?,
        })
    }
}

/// `minecraft:add_experience_orb` (until 1.21.4; later orbs use `add_entity`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AddExperienceOrb {
    pub id: i32,
    pub pos: [f64; 3],
    pub value: i16,
}

impl Packet for AddExperienceOrb {
    const KIND: PacketKind = PacketKind::PlayClientboundAddExperienceOrb;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        out.put_varint(self.id);
        for c in self.pos {
            out.put_f64(c);
        }
        out.put_i16(self.value);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Ok(Self {
            id: r.varint()?,
            pos: [r.f64()?, r.f64()?, r.f64()?],
            value: r.i16()?,
        })
    }
}

/// `minecraft:container_button_click` (enchanting table offers).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContainerButtonClick {
    pub container_id: i32,
    pub button: i32,
}

impl Packet for ContainerButtonClick {
    const KIND: PacketKind = PacketKind::PlayServerboundContainerButtonClick;
    fn write(&self, out: &mut Vec<u8>, v: ProtocolVersion) -> Result<()> {
        if v >= V768 {
            out.put_varint(self.container_id);
            out.put_varint(self.button);
        } else {
            out.put_i8(self.container_id as i8);
            out.put_i8(self.button as i8);
        }
        Ok(())
    }
    fn read(r: &mut Reader<'_>, v: ProtocolVersion) -> Result<Self> {
        Ok(if v >= V768 {
            Self {
                container_id: r.varint()?,
                button: r.varint()?,
            }
        } else {
            Self {
                container_id: r.i8()? as i32,
                button: r.i8()? as i32,
            }
        })
    }
}

/// `minecraft:rename_item` (anvil name field).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RenameItem(pub String);

impl Packet for RenameItem {
    const KIND: PacketKind = PacketKind::PlayServerboundRenameItem;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        out.put_string(&self.0);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Ok(Self(r.string(32767)?))
    }
}

/// `minecraft:level_particles` (particles without extra option payloads).
#[derive(Clone, Debug, PartialEq)]
pub struct LevelParticles {
    pub override_limiter: bool,
    pub always_show: bool,
    pub pos: [f64; 3],
    pub offset: [f32; 3],
    pub max_speed: f32,
    pub count: i32,
    pub particle_id: i32,
    pub extra: Vec<u8>,
}

impl Packet for LevelParticles {
    const KIND: PacketKind = PacketKind::PlayClientboundLevelParticles;
    fn write(&self, out: &mut Vec<u8>, v: ProtocolVersion) -> Result<()> {
        // The particle comes first before 1.20.5 and again since 26.3.
        let first = !(V766..V777).contains(&v);
        if first {
            out.put_varint(self.particle_id);
        }
        if v >= V777 {
            out.put_slice(&self.extra);
        }
        out.put_bool(self.override_limiter);
        if v >= V769 {
            out.put_bool(self.always_show);
        }
        for c in self.pos {
            out.put_f64(c);
        }
        for o in self.offset {
            out.put_f32(o);
        }
        if v >= V777 {
            for _ in 0..3 {
                out.put_f32(self.max_speed); // per axis
            }
            out.put_varint(self.count);
            out.put_varint(0); // default randomization
            return Ok(());
        }
        out.put_f32(self.max_speed);
        out.put_i32(self.count);
        if !first {
            out.put_varint(self.particle_id);
        }
        out.put_slice(&self.extra);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, v: ProtocolVersion) -> Result<Self> {
        let first = !(V766..V777).contains(&v);
        let mut particle_id = if first { r.varint()? } else { 0 };
        let mut extra = Vec::new();
        if v >= V777 {
            // The options' length depends on the particle. Everything after them has a fixed
            // length except the count, found by the three equal speeds in front of it.
            let rest = r.clone().rest();
            let tail = |count: usize| 2 + 3 * 8 + 6 * 4 + count + 1;
            let count_len = (1..=5)
                .filter(|n| rest.len() >= tail(*n))
                .find(|n| {
                    let speeds = &rest[rest.len() - 1 - n - 12..][..12];
                    speeds[..4] == speeds[4..8] && speeds[..4] == speeds[8..]
                })
                .ok_or_else(|| ProtoError::Invalid("level_particles".into()))?;
            extra = r.bytes(rest.len() - tail(count_len))?.to_vec();
        }
        let override_limiter = r.bool()?;
        let always_show = if v >= V769 { r.bool()? } else { false };
        let pos = [r.f64()?, r.f64()?, r.f64()?];
        let offset = [r.f32()?, r.f32()?, r.f32()?];
        let max_speed = r.f32()?;
        let count;
        if v >= V777 {
            r.f32()?;
            r.f32()?;
            count = r.varint()?;
            r.varint()?;
        } else {
            count = r.i32()?;
            if !first {
                particle_id = r.varint()?;
            }
            extra = r.rest().to_vec();
        }
        Ok(Self {
            override_limiter,
            always_show,
            pos,
            offset,
            max_speed,
            count,
            particle_id,
            extra,
        })
    }
}
