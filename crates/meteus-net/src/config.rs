//! Pre-encoded configuration-phase packets per protocol (built once, sent to every player).

use mc_data::VersionData;
use mc_proto::ProtocolVersion;
use mc_proto::packets::config::{
    ConfigUpdateTags, KnownPack, RegistryCodec, RegistryData, UpdateEnabledFeatures,
};
use mc_proto::packets::encode_to_vec;
use std::path::Path;

pub struct ConfigBundle {
    /// The vanilla core pack the client must already have (`minecraft:core`, version).
    pub core_pack: KnownPack,
    /// Sent before known-pack negotiation (enabled features).
    pub before_packs: Vec<Vec<u8>>,
    /// Registry data (entries without bodies, taken from the known pack) and tags.
    pub registries: Vec<Vec<u8>>,
    /// The same with full entry data, for clients that lack the vanilla pack.
    pub registries_full: Vec<Vec<u8>>,
}

/// Converts extracted registry JSON to NBT. Vanilla codecs read numbers leniently, so
/// integers become Int (Long if needed), decimals Double, booleans Byte.
pub fn json_to_nbt(v: &serde_json::Value) -> Option<mc_nbt::Tag> {
    use mc_nbt::{Compound, List, Tag};
    use serde_json::Value;
    Some(match v {
        Value::Null => return None,
        Value::Bool(b) => Tag::Byte(*b as i8),
        Value::Number(n) => match (n.as_i64(), n.as_f64()) {
            (Some(i), _) if i32::try_from(i).is_ok() => Tag::Int(i as i32),
            (Some(i), _) => Tag::Long(i),
            (None, Some(f)) => Tag::Double(f),
            _ => return None,
        },
        Value::String(s) => Tag::String(s.clone()),
        Value::Array(a) => {
            let items: Vec<Tag> = a.iter().filter_map(json_to_nbt).collect();
            let first = items.first().map(Tag::tag_type);
            if items.iter().all(|t| Some(t.tag_type()) == first) {
                Tag::List(items.into_iter().collect::<List>())
            } else {
                // Mixed lists: wrap each element like vanilla 1.21.5+ does (key "").
                let mut l = List::new();
                for t in items {
                    let mut c = Compound::new();
                    c.insert("", t);
                    l.push(Tag::Compound(c));
                }
                Tag::List(l)
            }
        }
        Value::Object(o) => {
            let mut c = Compound::with_capacity(o.len());
            for (k, v) in o {
                if let Some(t) = json_to_nbt(v) {
                    c.insert(k.clone(), t);
                }
            }
            Tag::Compound(c)
        }
    })
}

/// The 1.20.3/1.20.4 registry codec: one compound holding every synchronized registry.
fn registry_codec_765(data: &VersionData) -> mc_nbt::Tag {
    use mc_nbt::{Compound, List, Tag};
    let mut root = Compound::new();
    for reg in &data.synced {
        let mut value = List::empty_of(mc_nbt::TagType::Compound);
        for (i, (name, element)) in reg.entries.iter().enumerate() {
            let mut e = Compound::new();
            e.insert("name", name.as_str());
            e.insert("id", i as i32);
            e.insert(
                "element",
                json_to_nbt(element).unwrap_or(Tag::Compound(Compound::new())),
            );
            value.push(Tag::Compound(e));
        }
        let mut r = Compound::new();
        r.insert("type", reg.id.as_str());
        r.insert("value", value);
        root.insert(reg.id.clone(), r);
    }
    Tag::Compound(root)
}

impl ConfigBundle {
    pub fn build(data_dir: &Path, v: ProtocolVersion) -> Result<Self, String> {
        let data = VersionData::load(data_dir, v.number()).map_err(|e| e.to_string())?;
        let enc = |r: mc_proto::buf::Result<Vec<u8>>| r.map_err(|e| e.to_string());
        let before_packs = vec![enc(encode_to_vec(
            &UpdateEnabledFeatures(vec!["minecraft:vanilla".into()]),
            v,
        ))?];
        let mut registries = Vec::new();
        let mut registries_full = Vec::new();
        if v == ProtocolVersion::V765 {
            registries.push(enc(encode_to_vec(&RegistryCodec(registry_codec_765(&data)), v))?);
        }
        for reg in data.synced.iter().filter(|_| v != ProtocolVersion::V765) {
            let p = RegistryData {
                registry: reg.id.clone(),
                entries: reg.entries.iter().map(|(name, _)| (name.clone(), None)).collect(),
            };
            registries.push(enc(encode_to_vec(&p, v))?);
            let full = RegistryData {
                registry: reg.id.clone(),
                entries: reg
                    .entries
                    .iter()
                    .map(|(name, data)| (name.clone(), json_to_nbt(data)))
                    .collect(),
            };
            registries_full.push(enc(encode_to_vec(&full, v))?);
        }
        let tags = enc(encode_to_vec(&ConfigUpdateTags(data.tags.clone()), v))?;
        if v == ProtocolVersion::V765 {
            registries_full = registries.clone();
        }
        registries.push(tags.clone());
        registries_full.push(tags);
        Ok(Self {
            core_pack: KnownPack {
                namespace: "minecraft".into(),
                id: "core".into(),
                version: data.minecraft_version.clone(),
            },
            before_packs,
            registries,
            registries_full,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_bundle_builds_for_every_protocol_version() {
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        for v in ProtocolVersion::ALL {
            let b = ConfigBundle::build(&data, v).unwrap_or_else(|e| panic!("{v:?}: {e}"));
            assert!(!b.registries.is_empty(), "{v:?}");
            assert_eq!(b.registries.len(), b.registries_full.len(), "{v:?}");
            assert_eq!(b.core_pack.namespace, "minecraft", "{v:?}");
        }
    }
}
