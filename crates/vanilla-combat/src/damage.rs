//! Damage types (`minecraft:damage_type` registry), their tags, and the damage pipeline in
//! the order Paper applies it (`LivingEntity.handleEntityDamage`): invulnerability reduction,
//! freezing, hard hat, blocking, armor, resistance, magic (protection), absorption.

use crate::CombatError;
use mc_data::VersionData;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug)]
pub struct DamageTypeDef {
    pub name: String,
    pub exhaustion: f32,
    /// `never`, `always`, `when_caused_by_living_non_player`.
    pub scaling: String,
    pub message_id: String,
}

pub struct DamageTable {
    pub types: Vec<DamageTypeDef>,
    by_name: HashMap<String, usize>,
    tags: HashMap<String, HashSet<usize>>,
}

impl DamageTable {
    pub(crate) fn load(v: &VersionData) -> Result<Self, CombatError> {
        let reg = v
            .synced("minecraft:damage_type")
            .ok_or_else(|| CombatError("no damage_type registry".into()))?;
        let types: Vec<DamageTypeDef> = reg
            .entries
            .iter()
            .map(|(n, d)| DamageTypeDef {
                name: n.clone(),
                exhaustion: d["exhaustion"].as_f64().unwrap_or(0.0) as f32,
                scaling: d["scaling"].as_str().unwrap_or("never").to_owned(),
                message_id: d["message_id"].as_str().unwrap_or("generic").to_owned(),
            })
            .collect();
        let by_name = types
            .iter()
            .enumerate()
            .map(|(i, t)| (t.name.clone(), i))
            .collect();
        let tags = v
            .tags
            .iter()
            .filter(|(r, _)| r == "minecraft:damage_type")
            .flat_map(|(_, l)| l.iter())
            .map(|(t, ids)| (t.clone(), ids.iter().map(|i| *i as usize).collect()))
            .collect();
        Ok(Self { types, by_name, tags })
    }

    /// Registry index (network id in the reference version) of a damage type.
    pub fn index(&self, name: &str) -> Option<usize> {
        self.by_name.get(name).copied()
    }

    pub fn has_tag(&self, ty: usize, tag: &str) -> bool {
        let tag = tag.strip_prefix('#').unwrap_or(tag);
        self.tags.get(tag).is_some_and(|s| s.contains(&ty))
    }
}

/// A damage source with what the pipeline needs.
#[derive(Clone, Debug, PartialEq)]
pub struct DamageSource {
    pub ty: usize,
    /// Entity id and type of the causing entity (the shooter for projectiles).
    pub causing: Option<(i32, String)>,
    /// Entity id and type of the direct entity (the arrow; the attacker itself in melee).
    pub direct: Option<(i32, String)>,
    pub position: Option<[f64; 3]>,
}

impl DamageSource {
    pub fn is_direct(&self) -> bool {
        match (&self.causing, &self.direct) {
            (Some(a), Some(b)) => a.0 == b.0,
            _ => false,
        }
    }
}

/// Every modifier of one hit (all `<= 0`), as Bukkit's `EntityDamageEvent` sees it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DamageBreakdown {
    pub base: f32,
    pub invulnerability: f32,
    pub freezing: f32,
    pub hard_hat: f32,
    pub blocking: f32,
    pub armor: f32,
    pub resistance: f32,
    pub magic: f32,
    pub absorption: f32,
}

impl DamageBreakdown {
    /// `EntityDamageEvent.getFinalDamage`: base plus every modifier.
    pub fn final_damage(&self) -> f32 {
        self.base
            + self.invulnerability
            + self.freezing
            + self.hard_hat
            + self.blocking
            + self.armor
            + self.resistance
            + self.magic
            + self.absorption
    }
}

/// The victim-side inputs of the pipeline.
pub struct Victim<'a> {
    /// `lastHurt` when the hit lands during invulnerability frames (else 0).
    pub invulnerability_last: f32,
    pub freeze_extra: bool,
    pub wears_helmet: bool,
    /// Damage a raised shield takes away (0 when not blocking).
    pub blocked: f32,
    /// `getDamageAfterArmorAbsorb` for this source.
    pub after_armor: &'a dyn Fn(f32) -> f32,
    /// Resistance effect amplifier.
    pub resistance: Option<i32>,
    /// `getDamageAfterMagicAbsorb` (protection) for this source.
    pub after_magic: &'a dyn Fn(f32) -> f32,
    pub absorption: f32,
}

/// `handleEntityDamage`: the modifiers for `amount` of damage of type `ty`.
pub fn breakdown(t: &DamageTable, ty: usize, amount: f32, v: &Victim<'_>) -> DamageBreakdown {
    let mut b = DamageBreakdown {
        base: amount,
        ..Default::default()
    };
    let mut a = amount;
    // Paper: invulnerability reduction (only hits stronger than lastHurt get here).
    if v.invulnerability_last != 0.0 {
        b.invulnerability = if a < v.invulnerability_last {
            0.0
        } else {
            -v.invulnerability_last
        };
    }
    a += b.invulnerability;
    if t.has_tag(ty, "minecraft:is_freezing") && v.freeze_extra {
        b.freezing = -(a - a * 5.0);
    }
    a += b.freezing;
    if t.has_tag(ty, "minecraft:damages_helmet") && v.wears_helmet {
        b.hard_hat = -(a - a * 0.75);
    }
    a += b.hard_hat;
    b.blocking = -v.blocked.min(a.max(0.0));
    a += b.blocking;
    b.armor = -(a - if t.has_tag(ty, "minecraft:bypasses_armor") {
        a
    } else {
        (v.after_armor)(a)
    });
    a += b.armor;
    if let Some(amp) = v.resistance
        && !t.has_tag(ty, "minecraft:bypasses_effects")
        && !t.has_tag(ty, "minecraft:bypasses_resistance")
    {
        let j = 25 - (amp + 1) * 5;
        b.resistance = -(a - (a * j as f32 / 25.0).max(0.0));
    }
    a += b.resistance;
    let magic = if t.has_tag(ty, "minecraft:bypasses_effects") || a <= 0.0 {
        if a <= 0.0 && !t.has_tag(ty, "minecraft:bypasses_effects") {
            0.0
        } else {
            a
        }
    } else if t.has_tag(ty, "minecraft:bypasses_enchantments") {
        a
    } else {
        (v.after_magic)(a)
    };
    b.magic = -(a - magic);
    a += b.magic;
    b.absorption = -(a - (a - v.absorption).max(0.0)).max(0.0);
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pipeline_order() {
        let (c, _) = crate::tests::data();
        let t = &c.damage;
        let hit = t.index("minecraft:player_attack").unwrap();
        let armor = |d: f32| c.damage_after_armor(d, 20.0, 8.0, None);
        let magic = |d: f32| crate::damage_after_magic(d, 16.0);
        let v = Victim {
            invulnerability_last: 0.0,
            freeze_extra: false,
            wears_helmet: true,
            blocked: 0.0,
            after_armor: &armor,
            resistance: None,
            after_magic: &magic,
            absorption: 4.0,
        };
        let b = breakdown(t, hit, 10.0, &v);
        let after_armor = armor(10.0);
        let after_magic = magic(after_armor);
        assert_eq!(b.armor, -(10.0 - after_armor));
        assert_eq!(b.magic, -(after_armor - after_magic));
        assert_eq!(b.absorption, -after_magic.min(4.0));
        assert!((b.final_damage() - (after_magic - after_magic.min(4.0)).max(0.0)).abs() < 1e-5);
        // A stronger hit during invulnerability frames only deals the difference.
        let v2 = Victim {
            invulnerability_last: 6.0,
            absorption: 0.0,
            ..v
        };
        let b2 = breakdown(t, hit, 10.0, &v2);
        assert_eq!(b2.invulnerability, -6.0);
        // Fire damage ignores helmet; falling anvils (damages_helmet) take a quarter off.
        let anvil = t.index("minecraft:falling_anvil").unwrap();
        assert!(t.has_tag(anvil, "minecraft:damages_helmet"));
        let none = |d: f32| d;
        let v3 = Victim {
            after_armor: &none,
            after_magic: &none,
            absorption: 0.0,
            ..v2
        };
        let v3 = Victim {
            invulnerability_last: 0.0,
            ..v3
        };
        assert_eq!(breakdown(t, anvil, 8.0, &v3).final_damage(), 6.0);
    }
}
