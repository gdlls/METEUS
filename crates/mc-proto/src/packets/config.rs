use super::{CustomPayload, Packet, empty_packet, value_packet};
use crate::ProtocolVersion;
use crate::buf::{ProtoError, Reader, Result, Writer, put_nbt};
use crate::ids::PacketKind;
use mc_nbt::Tag;

/// Settings the client reports (`ClientInformation`), sent in configuration and play.
#[derive(Clone, Debug, PartialEq)]
pub struct ClientInformation {
    pub language: String,
    pub view_distance: i8,
    /// 0 full, 1 system only, 2 hidden.
    pub chat_visibility: i32,
    pub chat_colors: bool,
    pub model_customisation: u8,
    /// 0 left, 1 right.
    pub main_hand: i32,
    pub text_filtering: bool,
    pub allows_listing: bool,
    /// 1.21.2+: 0 all, 1 decreased, 2 minimal.
    pub particle_status: i32,
}

impl Default for ClientInformation {
    fn default() -> Self {
        Self {
            language: "en_us".into(),
            view_distance: 2,
            chat_visibility: 0,
            chat_colors: true,
            model_customisation: 0,
            main_hand: 1,
            text_filtering: false,
            allows_listing: false,
            particle_status: 0,
        }
    }
}

impl ClientInformation {
    pub fn write_body(&self, out: &mut Vec<u8>, v: ProtocolVersion) {
        out.put_string(&self.language);
        out.put_i8(self.view_distance);
        out.put_varint(self.chat_visibility);
        out.put_bool(self.chat_colors);
        out.put_u8(self.model_customisation);
        out.put_varint(self.main_hand);
        out.put_bool(self.text_filtering);
        out.put_bool(self.allows_listing);
        if v >= ProtocolVersion::V768 {
            out.put_varint(self.particle_status);
        }
    }
    pub fn read_body(r: &mut Reader<'_>, v: ProtocolVersion) -> Result<Self> {
        Ok(Self {
            language: r.string(16)?,
            view_distance: r.i8()?,
            chat_visibility: r.varint()?,
            chat_colors: r.bool()?,
            model_customisation: r.u8()?,
            main_hand: r.varint()?,
            text_filtering: r.bool()?,
            allows_listing: r.bool()?,
            particle_status: if v >= ProtocolVersion::V768 {
                r.varint()?
            } else {
                0
            },
        })
    }
}

/// `minecraft:client_information` (configuration)
#[derive(Clone, Debug, PartialEq)]
pub struct ConfigClientInformation(pub ClientInformation);

impl Packet for ConfigClientInformation {
    const KIND: PacketKind = PacketKind::ConfigurationServerboundClientInformation;
    fn write(&self, out: &mut Vec<u8>, v: ProtocolVersion) -> Result<()> {
        self.0.write_body(out, v);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, v: ProtocolVersion) -> Result<Self> {
        Ok(Self(ClientInformation::read_body(r, v)?))
    }
}

/// `minecraft:custom_payload` (configuration, either direction).
#[derive(Clone, Debug, PartialEq)]
pub struct ConfigCustomPayloadIn(pub CustomPayload);

impl Packet for ConfigCustomPayloadIn {
    const KIND: PacketKind = PacketKind::ConfigurationServerboundCustomPayload;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        self.0.write_body(out);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Ok(Self(CustomPayload::read_body(r, CustomPayload::MAX_SERVERBOUND)?))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ConfigCustomPayloadOut(pub CustomPayload);

impl Packet for ConfigCustomPayloadOut {
    const KIND: PacketKind = PacketKind::ConfigurationClientboundCustomPayload;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        self.0.write_body(out);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Ok(Self(CustomPayload::read_body(r, CustomPayload::MAX_CLIENTBOUND)?))
    }
}

/// A data pack the client may already have (`KnownPack`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KnownPack {
    pub namespace: String,
    pub id: String,
    pub version: String,
}

fn write_packs(out: &mut Vec<u8>, packs: &[KnownPack]) {
    out.put_varint(packs.len() as i32);
    for p in packs {
        out.put_string(&p.namespace);
        out.put_string(&p.id);
        out.put_string(&p.version);
    }
}

fn read_packs(r: &mut Reader<'_>) -> Result<Vec<KnownPack>> {
    r.list(64, |r| {
        Ok(KnownPack {
            namespace: r.string(32767)?,
            id: r.string(32767)?,
            version: r.string(32767)?,
        })
    })
}

/// `minecraft:select_known_packs` (clientbound, 1.20.5+)
#[derive(Clone, Debug, PartialEq)]
pub struct SelectKnownPacksOut(pub Vec<KnownPack>);

impl Packet for SelectKnownPacksOut {
    const KIND: PacketKind = PacketKind::ConfigurationClientboundSelectKnownPacks;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        write_packs(out, &self.0);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Ok(Self(read_packs(r)?))
    }
}

/// `minecraft:select_known_packs` (serverbound, 1.20.5+)
#[derive(Clone, Debug, PartialEq)]
pub struct SelectKnownPacksIn(pub Vec<KnownPack>);

impl Packet for SelectKnownPacksIn {
    const KIND: PacketKind = PacketKind::ConfigurationServerboundSelectKnownPacks;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        write_packs(out, &self.0);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Ok(Self(read_packs(r)?))
    }
}

/// `minecraft:registry_data` (1.20.5+): one registry, entries with optional data (omitted
/// when the client has the entry from a known pack).
#[derive(Clone, Debug, PartialEq)]
pub struct RegistryData {
    pub registry: String,
    pub entries: Vec<(String, Option<Tag>)>,
}

impl Packet for RegistryData {
    const KIND: PacketKind = PacketKind::ConfigurationClientboundRegistryData;
    fn write(&self, out: &mut Vec<u8>, v: ProtocolVersion) -> Result<()> {
        if v < ProtocolVersion::V766 {
            // 1.20.3/4 send all registries as one NBT compound; built by the caller.
            return Err(ProtoError::NotInVersion("per-registry registry_data"));
        }
        out.put_string(&self.registry);
        out.put_varint(self.entries.len() as i32);
        for (id, data) in &self.entries {
            out.put_string(id);
            out.put_bool(data.is_some());
            if let Some(t) = data {
                put_nbt(out, Some(t));
            }
        }
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        let registry = r.identifier()?;
        let entries = r.list(1 << 16, |r| {
            let id = r.identifier()?;
            let data = r.option(|r| r.nbt())?.flatten();
            Ok((id, data))
        })?;
        Ok(Self { registry, entries })
    }
}

/// `minecraft:registry_data` in 1.20.3/1.20.4: every synchronized registry in one NBT
/// compound (`{"minecraft:dimension_type": {type, value: [{name, id, element}]}, ...}`).
#[derive(Clone, Debug, PartialEq)]
pub struct RegistryCodec(pub Tag);

impl Packet for RegistryCodec {
    const KIND: PacketKind = PacketKind::ConfigurationClientboundRegistryData;
    fn write(&self, out: &mut Vec<u8>, v: ProtocolVersion) -> Result<()> {
        if v != ProtocolVersion::V765 {
            return Err(ProtoError::NotInVersion("single-compound registry_data"));
        }
        put_nbt(out, Some(&self.0));
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Ok(Self(r.nbt_trusted()?.ok_or_else(|| {
            ProtoError::Invalid("empty registry codec".into())
        })?))
    }
}

/// Tags of all synchronized registries: registry -> [(tag, [registry ids])].
pub type TagPayload = Vec<(String, Vec<(String, Vec<i32>)>)>;

pub(crate) fn write_tags(out: &mut Vec<u8>, tags: &TagPayload) {
    out.put_varint(tags.len() as i32);
    for (reg, list) in tags {
        out.put_string(reg);
        out.put_varint(list.len() as i32);
        for (tag, ids) in list {
            out.put_string(tag);
            out.put_varint(ids.len() as i32);
            for id in ids {
                out.put_varint(*id);
            }
        }
    }
}

pub(crate) fn read_tags(r: &mut Reader<'_>) -> Result<TagPayload> {
    r.list(256, |r| {
        let reg = r.identifier()?;
        let list = r.list(1 << 16, |r| {
            Ok((r.identifier()?, r.list(1 << 16, |r| r.varint())?))
        })?;
        Ok((reg, list))
    })
}

/// `minecraft:update_tags` (configuration)
#[derive(Clone, Debug, PartialEq)]
pub struct ConfigUpdateTags(pub TagPayload);

impl Packet for ConfigUpdateTags {
    const KIND: PacketKind = PacketKind::ConfigurationClientboundUpdateTags;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        write_tags(out, &self.0);
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Ok(Self(read_tags(r)?))
    }
}

/// `minecraft:update_enabled_features`
#[derive(Clone, Debug, PartialEq)]
pub struct UpdateEnabledFeatures(pub Vec<String>);

impl Packet for UpdateEnabledFeatures {
    const KIND: PacketKind = PacketKind::ConfigurationClientboundUpdateEnabledFeatures;
    fn write(&self, out: &mut Vec<u8>, _: ProtocolVersion) -> Result<()> {
        out.put_varint(self.0.len() as i32);
        for f in &self.0 {
            out.put_string(f);
        }
        Ok(())
    }
    fn read(r: &mut Reader<'_>, _: ProtocolVersion) -> Result<Self> {
        Ok(Self(r.list(64, |r| r.identifier())?))
    }
}

/// `minecraft:disconnect` (configuration): reason as NBT text (1.20.3+).
#[derive(Clone, Debug, PartialEq)]
pub struct ConfigDisconnect(pub Tag);

impl Packet for ConfigDisconnect {
    const KIND: PacketKind = PacketKind::ConfigurationClientboundDisconnect;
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

empty_packet!(
    /// `minecraft:finish_configuration` (clientbound)
    FinishConfigurationOut,
    ConfigurationClientboundFinishConfiguration
);
empty_packet!(
    /// `minecraft:finish_configuration` (serverbound acknowledgement)
    FinishConfigurationIn,
    ConfigurationServerboundFinishConfiguration
);
value_packet!(
    /// `minecraft:keep_alive` (configuration, clientbound)
    ConfigKeepAliveOut,
    ConfigurationClientboundKeepAlive,
    i64,
    put_i64,
    i64
);
value_packet!(
    /// `minecraft:keep_alive` (configuration, serverbound)
    ConfigKeepAliveIn,
    ConfigurationServerboundKeepAlive,
    i64,
    put_i64,
    i64
);
