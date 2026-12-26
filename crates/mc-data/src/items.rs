//! Items of 26.4.1 (the server's version) and their protocol ids in each client version.

use crate::{DataError, VersionData, read_json};
use std::collections::HashMap;
use std::path::Path;

/// Item id in the server's (26.4.1) item registry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct ItemId(pub u16);

impl ItemId {
    pub const AIR: ItemId = ItemId(0);
}

/// `EquipmentSlot` of the item's `equippable` component (the ones a player can use).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EquipSlot {
    Feet,
    Legs,
    Chest,
    Head,
    Offhand,
}

impl EquipSlot {
    /// `EquipmentSlot.getIndex()` for the humanoid armor slots (feet 0 .. head 3).
    pub fn armor_index(self) -> Option<usize> {
        match self {
            EquipSlot::Feet => Some(0),
            EquipSlot::Legs => Some(1),
            EquipSlot::Chest => Some(2),
            EquipSlot::Head => Some(3),
            EquipSlot::Offhand => None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct ItemInfo {
    pub name: String,
    pub max_stack_size: i32,
    pub max_damage: i32,
    /// `BlockItem.getBlock()`: the block this item places (standing variant for torches etc.).
    pub block: Option<String>,
    /// Slot of the default `equippable` component, if a player can wear the item there.
    pub equip: Option<EquipSlot>,
    /// The default item has a `minecraft:death_protection` component.
    pub death_protection: bool,
    /// Default rocket flight duration from the item component report.
    pub fireworks_flight_duration: Option<u8>,
    /// Default `minecraft:glider` component (currently the elytra).
    pub glider: bool,
}

#[derive(Clone, Debug)]
pub struct ItemTable {
    items: Vec<ItemInfo>,
    by_name: HashMap<String, ItemId>,
}

impl ItemTable {
    pub fn load(data_dir: &Path) -> Result<Self, DataError> {
        let ex = read_json(&crate::reference_dir(data_dir).join("extracted/items.json"))?;
        let report = read_json(&crate::reference_report(data_dir, "items.json"))?;
        let map = ex["items"]
            .as_object()
            .ok_or_else(|| DataError("extracted items: no items".into()))?;
        let mut items = vec![None; map.len()];
        let mut by_name = HashMap::with_capacity(map.len());
        for (name, v) in map {
            let id = v["id"]
                .as_u64()
                .ok_or_else(|| DataError(format!("item {name}: no id")))? as usize;
            if id >= items.len() {
                return Err(DataError(format!("item {name}: id {id} out of range")));
            }
            items[id] = Some(ItemInfo {
                name: name.clone(),
                max_stack_size: v["max_stack_size"].as_i64().unwrap_or(64) as i32,
                max_damage: v["max_damage"].as_i64().unwrap_or(0) as i32,
                block: v["block"].as_str().map(str::to_owned),
                equip: match report[name.as_str()]["components"]["minecraft:equippable"]["slot"].as_str() {
                    Some("feet") => Some(EquipSlot::Feet),
                    Some("legs") => Some(EquipSlot::Legs),
                    Some("chest") => Some(EquipSlot::Chest),
                    Some("head") => Some(EquipSlot::Head),
                    Some("offhand") => Some(EquipSlot::Offhand),
                    _ => None,
                },
                death_protection: !report[name.as_str()]["components"]["minecraft:death_protection"]
                    .is_null(),
                fireworks_flight_duration:
                    report[name.as_str()]["components"]["minecraft:fireworks"]["flight_duration"]
                        .as_u64()
                        .and_then(|duration| duration.try_into().ok()),
                glider: !report[name.as_str()]["components"]["minecraft:glider"].is_null(),
            });
            by_name.insert(name.clone(), ItemId(id as u16));
        }
        let items = items
            .into_iter()
            .enumerate()
            .map(|(i, x)| x.ok_or_else(|| DataError(format!("item id {i} missing"))))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self { items, by_name })
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Every item with its id.
    pub fn iter(&self) -> impl Iterator<Item = (ItemId, &ItemInfo)> {
        self.items
            .iter()
            .enumerate()
            .map(|(i, info)| (ItemId(i as u16), info))
    }

    pub fn info(&self, id: ItemId) -> &ItemInfo {
        &self.items[id.0 as usize]
    }

    pub fn get(&self, name: &str) -> Option<ItemId> {
        if name.contains(':') {
            self.by_name.get(name).copied()
        } else {
            self.by_name.get(&format!("minecraft:{name}")).copied()
        }
    }

    /// Protocol item id of every server item in `v` (0 = air where the client lacks the item).
    pub fn remap_to(&self, v: &VersionData) -> Vec<i32> {
        let ids = v.static_ids.get("minecraft:item");
        self.items
            .iter()
            .map(|i| ids.and_then(|m| m.get(&i.name)).copied().unwrap_or(0))
            .collect()
    }

    /// Protocol item id of every server item in `v`, substituting ViaBackwards fallback items
    /// when an item does not exist in `protocol`. Returns `(ids, is_fallback)`.
    pub fn remap_to_with_fallbacks(
        &self,
        data_dir: &Path,
        v: &VersionData,
        protocol: i32,
    ) -> Result<(Vec<i32>, Vec<bool>), DataError> {
        let ids = v.static_ids.get("minecraft:item");
        if protocol >= crate::REFERENCE_PROTOCOL {
            let mapped = self
                .items
                .iter()
                .map(|i| ids.and_then(|m| m.get(&i.name)).copied().unwrap_or(0))
                .collect();
            let flags = vec![false; self.items.len()];
            return Ok((mapped, flags));
        }
        let via = crate::via::ViaBackwards::load(data_dir, protocol)?;
        let mut mapped = Vec::with_capacity(self.items.len());
        let mut is_fallback = Vec::with_capacity(self.items.len());
        for (idx, item) in self.items.iter().enumerate() {
            if let Some(&pid) = ids.and_then(|m| m.get(&item.name)) {
                mapped.push(pid);
                is_fallback.push(false);
            } else {
                let fb = via.items.get(idx).copied().unwrap_or(-1);
                if fb >= 0 {
                    mapped.push(fb);
                    is_fallback.push(true);
                } else {
                    mapped.push(0);
                    is_fallback.push(false);
                }
            }
        }
        Ok((mapped, is_fallback))
    }

    /// Server item for a protocol item id of `v` (inverse of [`remap_to`]).
    pub fn remap_from(&self, v: &VersionData) -> HashMap<i32, ItemId> {
        let mut out = HashMap::new();
        if let Some(m) = v.static_ids.get("minecraft:item") {
            for (name, &pid) in m {
                if let Some(&id) = self.by_name.get(name) {
                    out.insert(pid, id);
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_and_remaps() {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let t = ItemTable::load(&data).unwrap();
        let sword = t.get("diamond_sword").unwrap();
        assert_eq!(t.info(sword).max_stack_size, 1);
        assert_eq!(t.info(sword).max_damage, 1561);
        assert_eq!(
            t.info(t.get("minecraft:stone").unwrap()).block.as_deref(),
            Some("minecraft:stone")
        );
        assert_eq!(
            t.info(t.get("diamond_helmet").unwrap()).equip,
            Some(EquipSlot::Head)
        );
        assert_eq!(t.info(t.get("shield").unwrap()).equip, Some(EquipSlot::Offhand));
        assert!(t.info(t.get("totem_of_undying").unwrap()).death_protection);
        assert!(!t.info(t.get("diamond_sword").unwrap()).death_protection);
        let v765 = VersionData::load(&data, 765).unwrap();
        let ids = t.remap_to(&v765);
        // The mace does not exist in 1.20.4.
        assert_eq!(ids[t.get("mace").unwrap().0 as usize], 0);
        assert_ne!(ids[sword.0 as usize], 0);
    }
}
