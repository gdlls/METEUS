//! Enchantment table and anvil data (`Enchantment` definitions: weight, levels, costs,
//! anvil cost, supported and primary items, exclusive sets, curses) and the enchanting
//! algorithm (`EnchantmentHelper.getEnchantmentCost`, `selectEnchantment`) with the vanilla
//! `java.util.Random` sequence, so offers come out as on a vanilla server for the same seed.

use mc_data::items::{ItemId, ItemTable};
use mc_types::JavaRandom;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::Path;

#[derive(Clone, Debug)]
pub struct EnchDef {
    pub key: String,
    pub weight: i32,
    pub max_level: i32,
    min_cost: (i32, i32),
    max_cost: (i32, i32),
    pub anvil_cost: i32,
    supported: HashSet<ItemId>,
    primary: Option<HashSet<ItemId>>,
    exclusive: HashSet<String>,
    pub curse: bool,
}

impl EnchDef {
    pub fn min_cost(&self, level: i32) -> i32 {
        self.min_cost.0 + self.min_cost.1 * (level - 1)
    }
    pub fn max_cost(&self, level: i32) -> i32 {
        self.max_cost.0 + self.max_cost.1 * (level - 1)
    }
    /// `Enchantment.canEnchant` (supported items).
    pub fn can_enchant(&self, item: ItemId) -> bool {
        self.supported.contains(&item)
    }
    fn primary_item(&self, item: ItemId) -> bool {
        self.primary.as_ref().unwrap_or(&self.supported).contains(&item)
    }
}

#[derive(Default)]
pub struct Enchanting {
    defs: Vec<EnchDef>,
    by_key: HashMap<String, usize>,
    /// `#minecraft:in_enchanting_table`, in tag order.
    table: Vec<usize>,
    /// `minecraft:enchantable` value of items.
    enchantable: HashMap<ItemId, i32>,
    /// `minecraft:repairable`: item -> repair materials.
    repairable: HashMap<ItemId, HashSet<ItemId>>,
    pub book: ItemId,
    pub enchanted_book: ItemId,
}

/// Resolves an enchantment tag file (nested `#` references in place, order kept).
fn enchantment_tag(dir: &Path, tag: &str, out: &mut Vec<String>, depth: u32) {
    if depth > 8 {
        return;
    }
    let rel = tag.trim_start_matches('#').trim_start_matches("minecraft:");
    let Ok(text) = std::fs::read_to_string(dir.join(format!("{rel}.json"))) else {
        return;
    };
    let Ok(v) = serde_json::from_str::<Value>(&text) else {
        return;
    };
    for e in v["values"].as_array().into_iter().flatten() {
        let id = e.as_str().or_else(|| e["id"].as_str()).unwrap_or("");
        if id.starts_with('#') {
            enchantment_tag(dir, id, out, depth + 1);
        } else if !id.is_empty() && !out.iter().any(|x| x == id) {
            out.push(id.to_owned());
        }
    }
}

impl Enchanting {
    pub fn load(data_dir: &Path, items: &ItemTable) -> Result<Self, String> {
        let tags = crate::recipes::item_tags(data_dir, items)?;
        let ids = |v: &Value| -> HashSet<ItemId> {
            let one = |s: &str| -> Vec<ItemId> {
                match s.strip_prefix('#') {
                    Some(t) => tags.get(t).cloned().unwrap_or_default(),
                    None => items.get(s).into_iter().collect(),
                }
            };
            match v {
                Value::String(s) => one(s).into_iter().collect(),
                Value::Array(a) => a.iter().filter_map(Value::as_str).flat_map(one).collect(),
                _ => HashSet::new(),
            }
        };
        let base = mc_data::reference_dir(data_dir).join("data/minecraft");
        let tag_dir = base.join("tags/enchantment");
        let mut curses = Vec::new();
        enchantment_tag(&tag_dir, "#minecraft:curse", &mut curses, 0);
        let mut e = Enchanting::default();
        let dir = base.join("enchantment");
        let mut files: Vec<_> = std::fs::read_dir(&dir)
            .map_err(|err| format!("{}: {err}", dir.display()))?
            .flatten()
            .map(|f| f.path())
            .collect();
        files.sort();
        for f in files {
            let v: Value = serde_json::from_str(&std::fs::read_to_string(&f).map_err(|x| x.to_string())?)
                .map_err(|x| x.to_string())?;
            let key = format!(
                "minecraft:{}",
                f.file_stem().and_then(|s| s.to_str()).unwrap_or("")
            );
            let cost = |k: &str| {
                (
                    v[k]["base"].as_i64().unwrap_or(0) as i32,
                    v[k]["per_level_above_first"].as_i64().unwrap_or(0) as i32,
                )
            };
            let mut exclusive = Vec::new();
            match &v["exclusive_set"] {
                Value::String(s) if s.starts_with('#') => enchantment_tag(&tag_dir, s, &mut exclusive, 0),
                Value::String(s) => exclusive.push(s.clone()),
                Value::Array(a) => exclusive.extend(a.iter().filter_map(|x| x.as_str().map(str::to_owned))),
                _ => {}
            }
            let def = EnchDef {
                curse: curses.contains(&key),
                key: key.clone(),
                weight: v["weight"].as_i64().unwrap_or(1) as i32,
                max_level: v["max_level"].as_i64().unwrap_or(1) as i32,
                min_cost: cost("min_cost"),
                max_cost: cost("max_cost"),
                anvil_cost: v["anvil_cost"].as_i64().unwrap_or(1) as i32,
                supported: ids(&v["supported_items"]),
                primary: v.get("primary_items").map(&ids),
                exclusive: exclusive.into_iter().collect(),
            };
            e.by_key.insert(key, e.defs.len());
            e.defs.push(def);
        }
        let mut table = Vec::new();
        enchantment_tag(&tag_dir, "#minecraft:in_enchanting_table", &mut table, 0);
        e.table = table.iter().filter_map(|k| e.by_key.get(k).copied()).collect();
        let report: Value = serde_json::from_str(
            &std::fs::read_to_string(mc_data::reference_report(data_dir, "items.json"))
                .map_err(|x| x.to_string())?,
        )
        .map_err(|x| x.to_string())?;
        for (name, item) in report.as_object().into_iter().flatten() {
            let Some(id) = items.get(name) else { continue };
            let c = &item["components"];
            if let Some(n) = c["minecraft:enchantable"]["value"].as_i64() {
                e.enchantable.insert(id, n as i32);
            }
            if let Some(r) = c.get("minecraft:repairable") {
                e.repairable.insert(id, ids(&r["items"]));
            }
        }
        e.book = items.get("minecraft:book").unwrap_or_default();
        e.enchanted_book = items.get("minecraft:enchanted_book").unwrap_or_default();
        Ok(e)
    }

    pub fn def(&self, key: &str) -> Option<&EnchDef> {
        self.by_key.get(key).map(|&i| &self.defs[i])
    }

    /// `Enchantment.areCompatible`.
    pub fn compatible(&self, a: &str, b: &str) -> bool {
        if a == b {
            return false;
        }
        let (Some(da), Some(db)) = (self.def(a), self.def(b)) else {
            return true;
        };
        !da.exclusive.contains(b) && !db.exclusive.contains(a)
    }

    pub fn enchantable(&self, item: ItemId) -> i32 {
        self.enchantable.get(&item).copied().unwrap_or(0)
    }

    /// `ItemStack.isValidRepairItem`.
    pub fn valid_repair(&self, item: ItemId, material: ItemId) -> bool {
        self.repairable.get(&item).is_some_and(|s| s.contains(&material))
    }

    /// `EnchantmentHelper.getEnchantmentCost`.
    pub fn enchant_cost(&self, r: &mut JavaRandom, slot: i32, power: i32, item: ItemId) -> i32 {
        if self.enchantable(item) <= 0 {
            return 0;
        }
        let power = power.min(15);
        let i = r.next_int_bounded(8) + 1 + (power >> 1) + r.next_int_bounded(power + 1);
        match slot {
            0 => (i / 3).max(1),
            1 => i * 2 / 3 + 1,
            _ => i.max(power * 2),
        }
    }

    /// `EnchantmentHelper.selectEnchantment` over the enchanting table's list.
    pub fn select(&self, r: &mut JavaRandom, item: ItemId, level: i32) -> Vec<(String, i32)> {
        let value = self.enchantable(item);
        if value <= 0 {
            return Vec::new();
        }
        let mut level = level + 1 + r.next_int_bounded(value / 4 + 1) + r.next_int_bounded(value / 4 + 1);
        let f = (r.next_float() + r.next_float() - 1.0) * 0.15;
        level = ((level as f32 + level as f32 * f).round() as i32).max(1);
        let book = item == self.book;
        let mut available: Vec<(usize, i32)> = Vec::new();
        for &k in &self.table {
            let d = &self.defs[k];
            if !(book || d.primary_item(item)) {
                continue;
            }
            for lvl in (1..=d.max_level).rev() {
                if level >= d.min_cost(lvl) && level <= d.max_cost(lvl) {
                    available.push((k, lvl));
                    break;
                }
            }
        }
        let mut out: Vec<(usize, i32)> = Vec::new();
        let pick = |r: &mut JavaRandom, list: &[(usize, i32)]| -> Option<(usize, i32)> {
            let total: i32 = list.iter().map(|(k, _)| self.defs[*k].weight).sum();
            if total <= 0 {
                return None;
            }
            let mut n = r.next_int_bounded(total);
            for e in list {
                n -= self.defs[e.0].weight;
                if n < 0 {
                    return Some(*e);
                }
            }
            None
        };
        if available.is_empty() {
            return Vec::new();
        }
        if let Some(e) = pick(r, &available) {
            out.push(e);
        }
        while r.next_int_bounded(50) <= level {
            if let Some(&(last, _)) = out.last() {
                let lk = self.defs[last].key.clone();
                available.retain(|(k, _)| self.compatible(&self.defs[*k].key, &lk));
            }
            if available.is_empty() {
                break;
            }
            if let Some(e) = pick(r, &available) {
                out.push(e);
            }
            level /= 2;
        }
        out.into_iter()
            .map(|(k, l)| (self.defs[k].key.clone(), l))
            .collect()
    }

    /// `EnchantmentMenu.getEnchantmentList`: seeded by `seed + slot`; a book drops one.
    pub fn offer(
        &self,
        r: &mut JavaRandom,
        seed: i32,
        item: ItemId,
        slot: i32,
        cost: i32,
    ) -> Vec<(String, i32)> {
        r.set_seed(seed.wrapping_add(slot) as i64);
        let mut list = self.select(r, item, cost);
        if item == self.book && list.len() > 1 {
            let k = r.next_int_bounded(list.len() as i32) as usize;
            list.remove(k);
        }
        list
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exclusive_sets_costs_and_offers() {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let items = ItemTable::load(&data).unwrap();
        let e = Enchanting::load(&data, &items).unwrap();
        assert!(!e.compatible("minecraft:sharpness", "minecraft:smite"));
        assert!(!e.compatible("minecraft:protection", "minecraft:blast_protection"));
        assert!(e.compatible("minecraft:sharpness", "minecraft:unbreaking"));
        assert!(e.def("minecraft:binding_curse").unwrap().curse);
        let sharp = e.def("minecraft:sharpness").unwrap();
        assert_eq!(
            (sharp.min_cost(1), sharp.max_cost(5), sharp.anvil_cost),
            (1, 65, 1)
        );
        let sword = items.get("minecraft:diamond_sword").unwrap();
        assert!(e.enchantable(sword) > 0);
        // Every offer for a sword fits a sword; offers repeat for the same seed.
        let mut r = JavaRandom::new(0);
        for seed in 0..200 {
            let a = e.offer(&mut r, seed, sword, 2, 30);
            let b = e.offer(&mut r, seed, sword, 2, 30);
            assert_eq!(a, b);
            for (k, l) in &a {
                let d = e.def(k).unwrap();
                assert!(d.can_enchant(sword), "{k} on a sword");
                assert!(*l >= 1 && *l <= d.max_level);
            }
            for (i, (x, _)) in a.iter().enumerate() {
                for (y, _) in &a[i + 1..] {
                    assert!(e.compatible(x, y), "{x} with {y}");
                }
            }
        }
        // A book offer never has more than... at least loses one when several were picked.
        let book = e.book;
        let mut r = JavaRandom::new(1);
        assert!(!e.offer(&mut r, 42, book, 2, 30).is_empty());
        let iron = items.get("minecraft:iron_ingot").unwrap();
        let sword_iron = items.get("minecraft:iron_sword").unwrap();
        assert!(e.valid_repair(sword_iron, iron));
    }
}
