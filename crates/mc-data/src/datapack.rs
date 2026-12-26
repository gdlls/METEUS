//! Reads the 26.x data pack format of loot tables and enchantments.
//!
//! 26.2 turned entity predicates into maps of namespaced sub predicates, 26.3 renamed the
//! `condition`/`function` discriminators to `type`, replaced the `conditions`/`functions`
//! lists by a single `condition`/`modifier`, and moved shared predicates into the `predicate`
//! registry. The loot and combat crates keep one parser, written for the older spelling, so
//! the new files are rewritten to it when they are loaded.

use crate::{DataError, read_json};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::path::Path;

/// Entries of the `predicate` registry, by id.
pub struct Predicates(HashMap<String, Value>);

impl Predicates {
    /// Reads `data/minecraft/predicate` below the reference folder.
    pub fn load(data_dir: &Path) -> Result<Self, DataError> {
        let root = crate::reference_dir(data_dir).join("data/minecraft/predicate");
        let mut out = HashMap::new();
        let mut stack = vec![root.clone()];
        while let Some(dir) = stack.pop() {
            let list = std::fs::read_dir(&dir).map_err(|e| DataError(format!("{}: {e}", dir.display())))?;
            for p in list.flatten().map(|e| e.path()) {
                if p.is_dir() {
                    stack.push(p);
                } else if let Ok(rel) = p.strip_prefix(&root) {
                    let id = rel.with_extension("").to_string_lossy().replace('\\', "/");
                    out.insert(format!("minecraft:{id}"), read_json(&p)?);
                }
            }
        }
        Ok(Self(out))
    }

    /// Rewrites a loot table.
    pub fn loot_table(&self, v: &mut Value) {
        self.modifiers(v);
        for pool in list(v, "pools") {
            self.conditions(pool);
            self.modifiers(pool);
            for e in list(pool, "entries") {
                self.entry(e);
            }
        }
    }

    /// Rewrites every `requirements` condition of an enchantment.
    pub fn enchantment(&self, v: &mut Value) {
        match v {
            Value::Object(o) => {
                for (k, x) in o.iter_mut() {
                    if k == "requirements" {
                        *x = self.condition(x.take());
                    } else {
                        self.enchantment(x);
                    }
                }
            }
            Value::Array(a) => a.iter_mut().for_each(|x| self.enchantment(x)),
            _ => {}
        }
    }

    fn entry(&self, e: &mut Value) {
        self.conditions(e);
        self.modifiers(e);
        // `items` replaced the tag entry's `name`.
        if let Some(tag) = e["items"].as_str().and_then(|s| s.strip_prefix('#')) {
            e["name"] = json!(tag);
        }
        for c in list(e, "children") {
            self.entry(c);
        }
    }

    /// `condition` -> `conditions` (the terms of a top-level `all_of`, in order).
    fn conditions(&self, v: &mut Value) {
        let Some(o) = v.as_object_mut() else { return };
        let Some(c) = o.remove("condition") else { return };
        let mut c = self.condition(c);
        let list = if c["condition"] == "minecraft:all_of" {
            c["terms"].take()
        } else {
            json!([c])
        };
        o.insert("conditions".into(), list);
    }

    /// `modifier` (one or a list) -> `functions`.
    fn modifiers(&self, v: &mut Value) {
        let Some(o) = v.as_object_mut() else { return };
        let mut list = match o.remove("modifier") {
            Some(Value::Array(a)) => a,
            Some(one) => vec![one],
            None => return,
        };
        for f in &mut list {
            self.conditions(f);
            rename(f, "type", "function");
        }
        o.insert("functions".into(), Value::Array(list));
    }

    fn condition(&self, v: Value) -> Value {
        let mut v = match v {
            Value::String(id) => match self.0.get(&id) {
                Some(p) => return self.condition(p.clone()),
                // An unknown id stays an unknown condition, which never matches.
                None => return json!({ "condition": id }),
            },
            Value::Array(terms) => json!({ "type": "minecraft:all_of", "terms": terms }),
            v => v,
        };
        rename(&mut v, "type", "condition");
        for key in ["terms", "term"] {
            match v.get_mut(key) {
                Some(Value::Array(a)) => a.iter_mut().for_each(|x| *x = self.condition(x.take())),
                Some(x) => *x = self.condition(x.take()),
                None => {}
            }
        }
        match v["condition"].as_str().unwrap_or("") {
            "minecraft:match_block" => match_block(&v),
            "minecraft:entity_properties" => {
                if let Some(p) = v.get_mut("predicate") {
                    entity_predicate(p);
                }
                v
            }
            "minecraft:damage_source_properties" => {
                let Some(p) = v.get_mut("predicate") else {
                    return v;
                };
                for key in ["source_entity", "direct_entity"] {
                    if let Some(e) = p.get_mut(key) {
                        entity_predicate(e);
                    }
                }
                for t in list(p, "tags") {
                    if let Some(id) = t["id"].as_str().and_then(|s| s.strip_prefix('#')) {
                        t["id"] = json!(id);
                    }
                }
                v
            }
            _ => v,
        }
    }
}

/// The elements of an array field (none when it is missing; indexing would insert a null).
fn list<'a>(v: &'a mut Value, key: &str) -> impl Iterator<Item = &'a mut Value> {
    v.get_mut(key).and_then(Value::as_array_mut).into_iter().flatten()
}

fn rename(v: &mut Value, from: &str, to: &str) {
    if let Some(o) = v.as_object_mut()
        && let Some(x) = o.remove(from)
    {
        o.insert(to.into(), x);
    }
}

/// `match_block` -> `block_state_property`, one per listed block.
fn match_block(v: &Value) -> Value {
    let one = |block: &Value| {
        let mut o = Map::new();
        o.insert("condition".into(), json!("minecraft:block_state_property"));
        o.insert("block".into(), block.clone());
        if let Some(s) = v.get("state") {
            o.insert("properties".into(), s.clone());
        }
        Value::Object(o)
    };
    match &v["blocks"] {
        Value::Array(a) => json!({
            "condition": "minecraft:any_of",
            "terms": a.iter().map(one).collect::<Vec<_>>(),
        }),
        b => one(b),
    }
}

/// `{"minecraft:entity_type": .., "minecraft:type_specific/x": ..}` -> `{"type": .., "type_specific": ..}`.
fn entity_predicate(v: &mut Value) {
    let Some(o) = v.as_object_mut() else { return };
    for (k, mut x) in std::mem::take(o) {
        let name = k.strip_prefix("minecraft:").unwrap_or(&k);
        if let Some(kind) = name.strip_prefix("type_specific/") {
            let kind = if kind == "cube_mob" { "slime" } else { kind };
            x["type"] = json!(format!("minecraft:{kind}"));
            o.insert("type_specific".into(), x);
            continue;
        }
        if matches!(name, "vehicle" | "passenger" | "targeted_entity") {
            entity_predicate(&mut x);
        }
        let name = if name == "entity_type" { "type" } else { name };
        o.insert(name.into(), x);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn predicates() -> Predicates {
        Predicates::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data")).unwrap()
    }

    #[test]
    fn rewrites_loot_tables() {
        let mut v = json!({
            "pools": [{
                "rolls": 1,
                "condition": { "type": "minecraft:inverted", "term": "minecraft:tool/can_silk_touch" },
                "entries": [{
                    "type": "minecraft:tag",
                    "items": "#minecraft:creeper_drop_music_discs",
                    "condition": { "type": "minecraft:all_of", "terms": [
                        { "type": "minecraft:survives_explosion" },
                        { "type": "minecraft:entity_properties", "entity": "this", "predicate": {
                            "minecraft:entity_type": "#minecraft:skeletons",
                            "minecraft:type_specific/cube_mob": { "size": 1 }
                        } }
                    ] },
                    "modifier": { "type": "minecraft:set_count", "count": 2, "condition": {
                        "type": "minecraft:match_block", "blocks": "minecraft:oak_slab", "state": { "type": "double" }
                    } }
                }]
            }]
        });
        predicates().loot_table(&mut v);
        let pool = &v["pools"][0];
        assert_eq!(pool["conditions"][0]["condition"], "minecraft:inverted");
        assert_eq!(pool["conditions"][0]["term"]["condition"], "minecraft:match_tool");
        let e = &pool["entries"][0];
        assert_eq!(e["name"], "minecraft:creeper_drop_music_discs");
        assert_eq!(e["conditions"][0]["condition"], "minecraft:survives_explosion");
        let p = &e["conditions"][1]["predicate"];
        assert_eq!(p["type"], "#minecraft:skeletons");
        assert_eq!(
            p["type_specific"],
            json!({ "type": "minecraft:slime", "size": 1 })
        );
        assert_eq!(e["functions"][0]["function"], "minecraft:set_count");
        assert_eq!(
            e["functions"][0]["conditions"][0],
            json!({
                "condition": "minecraft:block_state_property",
                "block": "minecraft:oak_slab",
                "properties": { "type": "double" }
            })
        );
    }

    #[test]
    fn rewrites_enchantment_requirements() {
        let mut v = json!({ "effects": { "minecraft:damage_protection": [{ "requirements": {
            "type": "minecraft:damage_source_properties",
            "predicate": { "tags": [{ "expected": true, "id": "#minecraft:is_fire" }] }
        } }] } });
        predicates().enchantment(&mut v);
        let r = &v["effects"]["minecraft:damage_protection"][0]["requirements"];
        assert_eq!(r["condition"], "minecraft:damage_source_properties");
        assert_eq!(
            r["predicate"],
            json!({ "tags": [{ "expected": true, "id": "minecraft:is_fire" }] })
        );
        let mut v = json!({ "requirements": {
            "type": "minecraft:damage_source_properties", "predicate": { "is_direct": true }
        } });
        predicates().enchantment(&mut v);
        assert_eq!(
            v["requirements"]["predicate"],
            json!({ "is_direct": true }),
            "no added null"
        );
    }
}
