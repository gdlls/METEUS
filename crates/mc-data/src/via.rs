//! ViaBackwards 5.11.0 fallback mapping loader (`data/via/viabackwards/mappings-*.nbt`).
//!
//! Chains hop mappings from 1.21.11 (774) down to any target protocol (`765..=773`) so items,
//! block states, entities, sounds, and particles added in newer releases map to their exact
//! ViaBackwards substitutes on older clients.

use crate::DataError;
use mc_nbt::{Compound, Limits, Tag, read_named};
use std::path::Path;

const HOPS: &[(i32, i32, &str)] = &[
    (774, 773, "1.21.11to1.21.9"),
    (773, 772, "1.21.9to1.21.7"),
    (772, 771, "1.21.7to1.21.6"),
    (771, 770, "1.21.6to1.21.5"),
    (770, 769, "1.21.5to1.21.4"),
    (769, 768, "1.21.4to1.21.2"),
    (768, 767, "1.21.2to1.21"),
    (767, 766, "1.21to1.20.5"),
    (766, 765, "1.20.5to1.20.3"),
];

#[derive(Clone, Debug)]
pub struct ViaBackwards {
    pub protocol: i32,
    pub blockstates: Vec<u16>,
    pub items: Vec<i32>,
    pub entities: Vec<i32>,
    pub sounds: Vec<i32>,
    pub particles: Vec<i32>,
}

impl ViaBackwards {
    /// Loads and composes ViaBackwards fallback tables from 774 down to `target_protocol` (`765..=774`).
    pub fn load(data_dir: &Path, target_protocol: i32) -> Result<Self, DataError> {
        if !(765..=774).contains(&target_protocol) {
            return Err(DataError(format!(
                "unsupported protocol {target_protocol} for ViaBackwards"
            )));
        }
        let mut cur = 774_i32;
        let mut blockstates: Option<Vec<i32>> = None;
        let mut items: Option<Vec<i32>> = None;
        let mut entities: Option<Vec<i32>> = None;
        let mut sounds: Option<Vec<i32>> = None;
        let mut particles: Option<Vec<i32>> = None;

        for &(hi, lo, name) in HOPS {
            if cur <= target_protocol {
                break;
            }
            if hi != cur {
                continue;
            }
            let path = data_dir
                .join("via/viabackwards")
                .join(format!("mappings-{name}.nbt"));
            let bytes = std::fs::read(&path).map_err(|e| DataError(format!("{}: {e}", path.display())))?;
            let (_, root_tag, _) = read_named(&bytes, Limits::DISK)
                .map_err(|e| DataError(format!("{}: {e}", path.display())))?;
            let root = root_tag
                .as_compound()
                .ok_or_else(|| DataError(format!("{}: root not compound", path.display())))?;

            compose_field(root, "blockstates", &mut blockstates)?;
            compose_field(root, "items", &mut items)?;
            compose_field(root, "entities", &mut entities)?;
            compose_field(root, "sounds", &mut sounds)?;
            compose_field(root, "particles", &mut particles)?;

            cur = lo;
        }

        let to_u16 =
            |v: Vec<i32>| -> Vec<u16> { v.into_iter().map(|x| u16::try_from(x).unwrap_or(0)).collect() };

        if items.is_none() || entities.is_none() || sounds.is_none() || particles.is_none() {
            let latest = crate::VersionData::load(data_dir, 774)?;
            let identity = |reg: &str| -> Vec<i32> {
                let count = latest
                    .static_ids
                    .get(reg)
                    .and_then(|m| m.values().copied().max())
                    .map(|m| (m + 1).max(0) as usize)
                    .unwrap_or(0);
                (0..count as i32).collect()
            };
            if items.is_none() {
                items = Some(identity("minecraft:item"));
            }
            if entities.is_none() {
                entities = Some(identity("minecraft:entity_type"));
            }
            if sounds.is_none() {
                sounds = Some(identity("minecraft:sound_event"));
            }
            if particles.is_none() {
                particles = Some(identity("minecraft:particle_type"));
            }
        }
        let blockstates = match blockstates {
            Some(v) => to_u16(v),
            None => {
                let blocks = crate::blocks::BlockTable::load(data_dir)?;
                (0..blocks.state_count() as u16).collect()
            }
        };

        Ok(Self {
            protocol: target_protocol,
            blockstates,
            items: items.unwrap_or_default(),
            entities: entities.unwrap_or_default(),
            sounds: sounds.unwrap_or_default(),
            particles: particles.unwrap_or_default(),
        })
    }
}

fn compose_field(root: &Compound, key: &str, acc: &mut Option<Vec<i32>>) -> Result<(), DataError> {
    let Some(Tag::Compound(c)) = root.get(key) else {
        return Ok(());
    };
    let hop = decode_mapping(c)?;
    match acc {
        None => *acc = Some(hop),
        Some(prev) => {
            for x in prev.iter_mut() {
                if *x >= 0 && (*x as usize) < hop.len() {
                    *x = hop[*x as usize];
                } else {
                    *x = -1;
                }
            }
        }
    }
    Ok(())
}

fn read_varint(bytes: &[u8], pos: &mut usize) -> Result<usize, DataError> {
    let mut out = 0_usize;
    let mut shift = 0_u32;
    loop {
        let &b = bytes
            .get(*pos)
            .ok_or_else(|| DataError("truncated Via mapping varint".into()))?;
        *pos += 1;
        out |= ((b & 0x7f) as usize) << shift;
        if b & 0x80 == 0 {
            return Ok(out);
        }
        shift += 7;
        if shift >= 35 {
            return Err(DataError("Via mapping varint overflow".into()));
        }
    }
}

fn read_zigzag(bytes: &[u8], pos: &mut usize) -> Result<i32, DataError> {
    let u = read_varint(bytes, pos)? as u32;
    Ok(((u >> 1) as i32) ^ -((u & 1) as i32))
}

/// Decodes one ViaVersion v2 NBT mapping entry (`id` 0=direct, 1=shifts, 2=changes, 3=identity).
fn decode_mapping(c: &Compound) -> Result<Vec<i32>, DataError> {
    let id = c
        .get("id")
        .and_then(Tag::as_i64)
        .ok_or_else(|| DataError("Via mapping missing `id`".into()))?;
    let size = c
        .get("size")
        .and_then(Tag::as_i64)
        .ok_or_else(|| DataError("Via mapping missing `size`".into()))? as usize;

    if id == 3 {
        return Ok((0..size as i32).collect());
    }

    let raw: Vec<u8> = match c.get("val") {
        Some(Tag::ByteArray(arr)) => arr.iter().map(|&b| b as u8).collect(),
        _ if size == 0 => Vec::new(),
        _ => return Err(DataError("Via mapping missing `val` bytes".into())),
    };

    let mut pos = 0_usize;
    match id {
        0 => {
            let mut out = vec![-1; size];
            let mut cur = 0_i32;
            for slot in &mut out {
                cur += read_zigzag(&raw, &mut pos)?;
                *slot = cur;
            }
            Ok(out)
        }
        1 => {
            let mut pairs = Vec::new();
            let mut at = -1_i32;
            let mut to = 0_i32;
            while pos < raw.len() {
                let a = read_varint(&raw, &mut pos)? as i32;
                let b = read_zigzag(&raw, &mut pos)?;
                at = if at < 0 { a } else { at + a + 1 };
                to += b;
                pairs.push((at as usize, to));
            }
            let mut out = vec![-1; size];
            let mut cur_at = 0_usize;
            let mut cur_to = 0_i32;
            for (p_at, p_to) in pairs {
                let end = p_at.min(size);
                for (offset, slot) in out[cur_at..end].iter_mut().enumerate() {
                    *slot = cur_to + offset as i32;
                }
                cur_at = end;
                cur_to = p_to;
            }
            for (offset, slot) in out[cur_at..size].iter_mut().enumerate() {
                *slot = cur_to + offset as i32;
            }
            Ok(out)
        }
        2 => {
            let nofill = c.get("nofill").and_then(Tag::as_i64).unwrap_or(0) != 0;
            let mut out = if nofill {
                vec![-1; size]
            } else {
                (0..size as i32).collect()
            };
            let mut at = -1_i32;
            let mut to = 0_i32;
            while pos < raw.len() {
                let a = read_varint(&raw, &mut pos)? as i32;
                let b = read_zigzag(&raw, &mut pos)?;
                at = if at < 0 { a } else { at + a + 1 };
                to += b;
                if let Some(slot) = out.get_mut(at as usize) {
                    *slot = to;
                }
            }
            Ok(out)
        }
        other => Err(DataError(format!("unknown Via mapping id {other}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::VersionData;
    use crate::blocks::BlockTable;
    use crate::items::ItemTable;

    fn data_dir() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data")
    }

    #[test]
    fn loads_all_legacy_protocols_with_exact_fallbacks() {
        let data = data_dir();
        let blocks = BlockTable::load(&data).unwrap();
        let items = ItemTable::load(&data).unwrap();
        let v774 = VersionData::load(&data, 774).unwrap();

        let item_id = |v: &VersionData, name: &str| v.static_id("minecraft:item", name).unwrap();
        let ent_id = |v: &VersionData, name: &str| v.static_id("minecraft:entity_type", name).unwrap();

        for p in 765..=773 {
            let via = ViaBackwards::load(&data, p).unwrap();
            assert_eq!(via.blockstates.len(), blocks.state_count());
            assert_eq!(via.items.len(), items.len());
            let vd = VersionData::load(&data, p).unwrap();
            let pale = blocks.state("minecraft:pale_oak_planks", &[]).unwrap();
            assert_ne!(
                via.blockstates[pale.0 as usize], 0,
                "pale_oak_planks missing fallback on {p}"
            );
            let spear = items.get("minecraft:diamond_spear").unwrap();
            assert_eq!(
                via.items[spear.0 as usize],
                item_id(&vd, "minecraft:diamond_sword"),
                "diamond_spear fallback on {p}"
            );
        }

        let v765 = VersionData::load(&data, 765).unwrap();
        let via765 = ViaBackwards::load(&data, 765).unwrap();
        assert_eq!(
            via765.items[items.get("minecraft:mace").unwrap().0 as usize],
            item_id(&v765, "minecraft:netherite_axe")
        );
        assert_eq!(
            via765.items[items.get("minecraft:wind_charge").unwrap().0 as usize],
            item_id(&v765, "minecraft:snowball")
        );
        assert_eq!(
            via765.items[items.get("minecraft:breeze_rod").unwrap().0 as usize],
            item_id(&v765, "minecraft:blaze_rod")
        );
        assert_eq!(
            via765.items[items.get("minecraft:heavy_core").unwrap().0 as usize],
            item_id(&v765, "minecraft:wither_skeleton_skull")
        );

        let ent774 = |n: &str| ent_id(&v774, n) as usize;
        assert_eq!(
            via765.entities[ent774("minecraft:mannequin")],
            ent_id(&v765, "minecraft:player")
        );
        assert_eq!(
            via765.entities[ent774("minecraft:creaking")],
            ent_id(&v765, "minecraft:warden")
        );
        assert_eq!(
            via765.entities[ent774("minecraft:nautilus")],
            ent_id(&v765, "minecraft:squid")
        );
        assert_eq!(
            via765.entities[ent774("minecraft:happy_ghast")],
            ent_id(&v765, "minecraft:ghast")
        );

        let v773 = VersionData::load(&data, 773).unwrap();
        let via773 = ViaBackwards::load(&data, 773).unwrap();
        assert_eq!(
            via773.entities[ent774("minecraft:camel_husk")],
            ent_id(&v773, "minecraft:camel")
        );
        assert_eq!(
            via773.entities[ent774("minecraft:nautilus")],
            ent_id(&v773, "minecraft:squid")
        );
        assert!(
            !via773.particles.is_empty(),
            "773 particles should be populated as identity when unchanged"
        );
        let breeze_whirl = v774
            .static_id("minecraft:sound_event", "minecraft:entity.breeze.whirl")
            .unwrap() as usize;
        assert!(
            via765.sounds[breeze_whirl] < 0,
            "unmapped sounds must remain negative instead of clamping to 0"
        );
        let via774 = ViaBackwards::load(&data, 774).unwrap();
        assert_eq!(via774.blockstates.len(), blocks.state_count());
        assert!(!via774.particles.is_empty());
    }
}
