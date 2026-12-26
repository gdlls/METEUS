//! Attributes (`net.minecraft.world.entity.ai.attributes`): definitions from the extracted
//! data and the vanilla value formula.

use crate::CombatError;
use serde_json::Value;
use std::collections::HashMap;

/// Index of an attribute in [`AttributeTable::defs`] (sorted by name, like the registry).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Attr(pub usize);

#[derive(Clone, Debug)]
pub struct AttributeDef {
    pub name: String,
    pub default: f64,
    pub min: f64,
    pub max: f64,
    pub client_syncable: bool,
}

pub struct AttributeTable {
    pub defs: Vec<AttributeDef>,
    by_name: HashMap<String, Attr>,
}

impl AttributeTable {
    pub(crate) fn load(v: &Value) -> Result<Self, CombatError> {
        let mut defs: Vec<AttributeDef> = v
            .as_object()
            .ok_or_else(|| CombatError("attributes.json".into()))?
            .iter()
            .filter(|(k, _)| !k.starts_with('_'))
            .map(|(name, a)| AttributeDef {
                name: name.clone(),
                default: a["default"].as_f64().unwrap_or(0.0),
                min: a["min"].as_f64().unwrap_or(f64::MIN),
                max: a["max"].as_f64().unwrap_or(f64::MAX),
                client_syncable: a["client_syncable"].as_bool().unwrap_or(false),
            })
            .collect();
        defs.sort_by(|a, b| a.name.cmp(&b.name));
        let by_name = defs
            .iter()
            .enumerate()
            .map(|(i, d)| (d.name.clone(), Attr(i)))
            .collect();
        Ok(Self { defs, by_name })
    }

    pub fn get(&self, name: &str) -> Option<Attr> {
        self.by_name.get(name).copied()
    }

    pub fn len(&self) -> usize {
        self.defs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.defs.is_empty()
    }
}

/// `AttributeModifier.Operation`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    AddValue,
    AddMultipliedBase,
    AddMultipliedTotal,
}

impl Op {
    pub fn parse(s: &str) -> Option<Op> {
        Some(match s {
            "add_value" => Op::AddValue,
            "add_multiplied_base" => Op::AddMultipliedBase,
            "add_multiplied_total" => Op::AddMultipliedTotal,
            _ => return None,
        })
    }

    pub fn id(self) -> u8 {
        self as u8
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Modifier {
    pub id: String,
    pub amount: f64,
    pub op: Op,
}

/// One entity's attributes: base values plus modifiers by id (a modifier id appears once
/// per attribute, like `AttributeInstance`).
#[derive(Clone, Debug)]
pub struct AttributeMap {
    base: Vec<f64>,
    modifiers: Vec<Vec<Modifier>>,
    min_max: Vec<(f64, f64)>,
}

impl AttributeMap {
    pub fn new(table: &AttributeTable, base: &[f64]) -> Self {
        Self {
            base: base.to_vec(),
            modifiers: vec![Vec::new(); base.len()],
            min_max: table.defs.iter().map(|d| (d.min, d.max)).collect(),
        }
    }

    pub fn base(&self, a: Attr) -> f64 {
        self.base[a.0]
    }

    pub fn set_base(&mut self, a: Attr, v: f64) {
        self.base[a.0] = v;
    }

    pub fn modifiers(&self, a: Attr) -> &[Modifier] {
        &self.modifiers[a.0]
    }

    /// Adds or replaces the modifier with this id.
    pub fn add(&mut self, a: Attr, m: Modifier) {
        let list = &mut self.modifiers[a.0];
        match list.iter_mut().find(|x| x.id == m.id) {
            Some(x) => *x = m,
            None => list.push(m),
        }
    }

    pub fn remove(&mut self, a: Attr, id: &str) {
        self.modifiers[a.0].retain(|m| m.id != id);
    }

    /// `AttributeInstance.calculateValue`.
    pub fn value(&self, a: Attr) -> f64 {
        let list = &self.modifiers[a.0];
        let mut base = self.base[a.0];
        for m in list.iter().filter(|m| m.op == Op::AddValue) {
            base += m.amount;
        }
        let mut v = base;
        for m in list.iter().filter(|m| m.op == Op::AddMultipliedBase) {
            v += base * m.amount;
        }
        for m in list.iter().filter(|m| m.op == Op::AddMultipliedTotal) {
            v *= 1.0 + m.amount;
        }
        let (lo, hi) = self.min_max[a.0];
        if v.is_nan() { lo } else { v.clamp(lo, hi) }
    }

    /// Attributes whose value differs from `other` (for `update_attributes`).
    pub fn changed_since(&self, other: &AttributeMap) -> Vec<Attr> {
        // Asked for every player on every tick; nearly always nothing changed.
        if self.base == other.base && self.modifiers == other.modifiers {
            return Vec::new();
        }
        (0..self.base.len())
            .filter(|&i| self.base[i] != other.base[i] || self.modifiers[i] != other.modifiers[i])
            .map(Attr)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vanilla_value_formula() {
        let (c, _) = crate::tests::data();
        let a = c.attrs.get("minecraft:movement_speed").unwrap();
        let mut m = AttributeMap::new(&c.attrs, &c.player_base);
        m.set_base(a, 0.1);
        m.add(
            a,
            Modifier {
                id: "x".into(),
                amount: 0.05,
                op: Op::AddValue,
            },
        );
        m.add(
            a,
            Modifier {
                id: "y".into(),
                amount: 0.3,
                op: Op::AddMultipliedBase,
            },
        );
        m.add(
            a,
            Modifier {
                id: "z".into(),
                amount: 0.5,
                op: Op::AddMultipliedTotal,
            },
        );
        // (0.15 + 0.15*0.3) * 1.5
        assert!((m.value(a) - (0.15 + 0.15 * 0.3) * 1.5).abs() < 1e-12);
        m.add(
            a,
            Modifier {
                id: "x".into(),
                amount: 0.0,
                op: Op::AddValue,
            },
        );
        assert!(
            (m.value(a) - (0.1 + 0.1 * 0.3) * 1.5).abs() < 1e-12,
            "same id replaces"
        );
    }
}
