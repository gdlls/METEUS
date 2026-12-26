//! Vanilla combat rules as data and pure functions: attributes and their modifiers, item
//! default attribute modifiers, data-driven enchantment effects, damage types and tags, and
//! the damage pipeline (`CombatRules`, the CraftBukkit damage modifier order).
//!
//! The simulation (`meteus-sim`) owns entity state and calls these functions; nothing here
//! knows about instances or players.

pub mod attributes;
pub mod damage;
pub mod enchant;

use mc_data::VersionData;
use mc_data::items::ItemTable;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::Path;

pub use attributes::{Attr, AttributeMap, Modifier, Op};
pub use damage::{DamageBreakdown, DamageSource, DamageTypeDef};
pub use enchant::{Cond, Ctx, EnchantDef, LevelValue, ValueEffect};

#[derive(Debug)]
pub struct CombatError(pub String);

impl std::fmt::Display for CombatError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "combat data: {}", self.0)
    }
}

impl std::error::Error for CombatError {}

fn read(path: &Path) -> Result<Value, CombatError> {
    let text = std::fs::read_to_string(path).map_err(|e| CombatError(format!("{}: {e}", path.display())))?;
    serde_json::from_str(&text).map_err(|e| CombatError(format!("{}: {e}", path.display())))
}

/// `EquipmentSlot` (in `EquipmentSlot.VALUES` order).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Slot {
    Mainhand,
    Offhand,
    Feet,
    Legs,
    Chest,
    Head,
    Body,
    Saddle,
}

impl Slot {
    pub const VALUES: [Slot; 8] = [
        Slot::Mainhand,
        Slot::Offhand,
        Slot::Feet,
        Slot::Legs,
        Slot::Chest,
        Slot::Head,
        Slot::Body,
        Slot::Saddle,
    ];
    /// The slots a player has.
    pub const PLAYER: [Slot; 6] = [
        Slot::Mainhand,
        Slot::Offhand,
        Slot::Feet,
        Slot::Legs,
        Slot::Chest,
        Slot::Head,
    ];
}

/// `EquipmentSlotGroup`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlotGroup {
    Any,
    Mainhand,
    Offhand,
    Hand,
    Feet,
    Legs,
    Chest,
    Head,
    Armor,
    Body,
    Saddle,
}

impl SlotGroup {
    pub fn parse(s: &str) -> Option<SlotGroup> {
        Some(match s {
            "any" => SlotGroup::Any,
            "mainhand" => SlotGroup::Mainhand,
            "offhand" => SlotGroup::Offhand,
            "hand" => SlotGroup::Hand,
            "feet" => SlotGroup::Feet,
            "legs" => SlotGroup::Legs,
            "chest" => SlotGroup::Chest,
            "head" => SlotGroup::Head,
            "armor" => SlotGroup::Armor,
            "body" => SlotGroup::Body,
            "saddle" => SlotGroup::Saddle,
            _ => return None,
        })
    }

    pub fn test(self, s: Slot) -> bool {
        match self {
            SlotGroup::Any => true,
            SlotGroup::Mainhand => s == Slot::Mainhand,
            SlotGroup::Offhand => s == Slot::Offhand,
            SlotGroup::Hand => matches!(s, Slot::Mainhand | Slot::Offhand),
            SlotGroup::Feet => s == Slot::Feet,
            SlotGroup::Legs => s == Slot::Legs,
            SlotGroup::Chest => s == Slot::Chest,
            SlotGroup::Head => s == Slot::Head,
            SlotGroup::Armor => matches!(s, Slot::Feet | Slot::Legs | Slot::Chest | Slot::Head),
            SlotGroup::Body => s == Slot::Body,
            SlotGroup::Saddle => s == Slot::Saddle,
        }
    }
}

/// An attribute modifier an item gives while worn in `slots`.
#[derive(Clone, Debug)]
pub struct ItemModifier {
    pub attr: Attr,
    pub id: String,
    pub amount: f64,
    pub op: Op,
    pub slots: SlotGroup,
}

/// All vanilla combat data of the reference version.
pub struct CombatData {
    pub attrs: attributes::AttributeTable,
    pub player_base: Vec<f64>,
    item_modifiers: HashMap<u16, Vec<ItemModifier>>,
    /// `minecraft:weapon`: (durability per attack, seconds it disables a shield).
    weapons: HashMap<u16, (i32, f32)>,
    pub enchantments: HashMap<String, EnchantDef>,
    pub damage: damage::DamageTable,
    entity_tags: HashMap<String, HashSet<String>>,
    item_tags: HashMap<String, HashSet<String>>,
    /// Entity types that are `LivingEntity`s (they have default attributes).
    pub living_types: HashSet<String>,
}

impl CombatData {
    pub fn load(data_dir: &Path, items: &ItemTable) -> Result<Self, CombatError> {
        let base = mc_data::reference_dir(data_dir);
        let attrs = attributes::AttributeTable::load(&read(&base.join("extracted/attributes.json"))?)?;
        let entities = read(&base.join("extracted/entities.json"))?;
        let mut player_base: Vec<f64> = attrs.defs.iter().map(|d| d.default).collect();
        if let Some(m) = entities["entity_types"]["minecraft:player"]["attributes"].as_object() {
            for (name, v) in m {
                if let (Some(a), Some(x)) = (attrs.get(name), v.as_f64()) {
                    player_base[a.0] = x;
                }
            }
        }
        let living_types: HashSet<String> = entities["entity_types"]
            .as_object()
            .into_iter()
            .flatten()
            .filter(|(_, e)| e.get("attributes").is_some())
            .map(|(n, _)| n.clone())
            .collect();
        let report = read(&mc_data::reference_report(data_dir, "items.json"))?;
        let mut item_modifiers = HashMap::new();
        let mut weapons = HashMap::new();
        for (name, item) in report.as_object().into_iter().flatten() {
            let Some(id) = items.get(name) else { continue };
            if let Some(w) = item["components"].get("minecraft:weapon") {
                weapons.insert(
                    id.0,
                    (
                        w["item_damage_per_attack"].as_i64().unwrap_or(1) as i32,
                        w["disable_blocking_for_seconds"].as_f64().unwrap_or(0.0) as f32,
                    ),
                );
            }
            let Some(list) = item["components"]["minecraft:attribute_modifiers"].as_array() else {
                continue;
            };
            let mods: Vec<ItemModifier> = list
                .iter()
                .filter_map(|m| {
                    Some(ItemModifier {
                        attr: attrs.get(m["type"].as_str()?)?,
                        id: m["id"].as_str()?.to_owned(),
                        amount: m["amount"].as_f64()?,
                        op: Op::parse(m["operation"].as_str()?)?,
                        slots: SlotGroup::parse(m["slot"].as_str().unwrap_or("any"))?,
                    })
                })
                .collect();
            if !mods.is_empty() {
                item_modifiers.insert(id.0, mods);
            }
        }
        let v = VersionData::load(data_dir, mc_data::REFERENCE_PROTOCOL)
            .map_err(|e| CombatError(e.to_string()))?;
        let damage = damage::DamageTable::load(&v)?;
        let names = |reg: &str| -> HashMap<i32, String> {
            v.static_ids
                .get(reg)
                .map(|m| m.iter().map(|(n, id)| (*id, n.clone())).collect())
                .unwrap_or_default()
        };
        let tags_of = |reg: &str, names: &HashMap<i32, String>| -> HashMap<String, HashSet<String>> {
            v.tags
                .iter()
                .filter(|(r, _)| r == reg)
                .flat_map(|(_, list)| list.iter())
                .map(|(t, ids)| {
                    (
                        t.clone(),
                        ids.iter().filter_map(|i| names.get(i).cloned()).collect(),
                    )
                })
                .collect()
        };
        let entity_tags = tags_of("minecraft:entity_type", &names("minecraft:entity_type"));
        let item_tags = tags_of("minecraft:item", &names("minecraft:item"));
        let mut enchantments = HashMap::new();
        let predicates =
            mc_data::datapack::Predicates::load(data_dir).map_err(|e| CombatError(e.to_string()))?;
        let dir = base.join("data/minecraft/enchantment");
        for e in std::fs::read_dir(&dir).map_err(|e| CombatError(format!("{}: {e}", dir.display())))? {
            let path = e.map_err(|e| CombatError(e.to_string()))?.path();
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            let mut def = read(&path)?;
            predicates.enchantment(&mut def);
            let def = EnchantDef::parse(&def, &attrs)?;
            enchantments.insert(format!("minecraft:{stem}"), def);
        }
        Ok(Self {
            attrs,
            player_base,
            item_modifiers,
            weapons,
            enchantments,
            damage,
            entity_tags,
            item_tags,
            living_types,
        })
    }

    /// Default attribute modifiers of an item (from its `attribute_modifiers` component).
    pub fn item_modifiers(&self, item: u16) -> &[ItemModifier] {
        self.item_modifiers.get(&item).map_or(&[], Vec::as_slice)
    }

    /// `minecraft:weapon` of an item: (durability lost per hit, shield disable seconds).
    pub fn weapon(&self, item: u16) -> Option<(i32, f32)> {
        self.weapons.get(&item).copied()
    }

    pub fn entity_in_tag(&self, entity: &str, tag: &str) -> bool {
        self.entity_tags.get(tag).is_some_and(|s| s.contains(entity))
    }

    pub fn item_in_tag(&self, item: &str, tag: &str) -> bool {
        self.item_tags.get(tag).is_some_and(|s| s.contains(item))
    }

    /// `CombatRules.getDamageAfterAbsorb`: armor and toughness, with the weapon's armor
    /// effectiveness (Breach) applied to the absorbed fraction.
    pub fn damage_after_armor(
        &self,
        damage: f32,
        armor: f32,
        toughness: f32,
        armor_effectiveness: Option<&dyn Fn(f32) -> f32>,
    ) -> f32 {
        if !damage.is_finite() || !armor.is_finite() || !toughness.is_finite() {
            return damage;
        }
        let f = 2.0 + toughness / 4.0;
        let min_armor = (armor * 0.2).min(20.0);
        let f1 = (armor - damage / f).clamp(min_armor, 20.0);
        let f2 = f1 / 25.0;
        let f3 = match armor_effectiveness {
            Some(m) => m(f2).clamp(0.0, 1.0),
            None => f2,
        };
        damage * (1.0 - f3)
    }
}

/// `CombatRules.getDamageAfterMagicAbsorb`.
pub fn damage_after_magic(damage: f32, protection: f32) -> f32 {
    let f = protection.clamp(0.0, 20.0);
    damage * (1.0 - f / 25.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn data() -> &'static (CombatData, ItemTable) {
        static D: std::sync::OnceLock<(CombatData, ItemTable)> = std::sync::OnceLock::new();
        D.get_or_init(|| {
            let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
            let items = ItemTable::load(&dir).unwrap();
            (CombatData::load(&dir, &items).unwrap(), items)
        })
    }

    #[test]
    fn armor_and_protection_formulas() {
        let (c, _) = data();
        // Full diamond: 20 armor, 8 toughness; a 10-damage hit.
        let f = 2.0 + 8.0 / 4.0;
        let expect = 10.0 * (1.0 - ((20.0f32 - 10.0 / f).clamp(4.0, 20.0) / 25.0));
        assert_eq!(c.damage_after_armor(10.0, 20.0, 8.0, None), expect);
        assert_eq!(damage_after_magic(10.0, 16.0), 10.0 * (1.0 - 16.0 / 25.0));
        assert_eq!(damage_after_magic(10.0, 30.0), 10.0 * (1.0 - 20.0 / 25.0));
    }

    #[test]
    fn player_base_and_item_modifiers() {
        let (c, items) = data();
        let speed = c.attrs.get("minecraft:attack_speed").unwrap();
        assert_eq!(c.player_base[speed.0], 4.0);
        let sword = items.get("diamond_sword").unwrap();
        let mods = c.item_modifiers(sword.0);
        assert!(
            mods.iter()
                .any(|m| m.attr == speed && (m.amount + 2.4).abs() < 1e-6 && m.slots == SlotGroup::Mainhand)
        );
    }

    #[test]
    fn crossbow_effects_follow_vanilla_enchantment_data() {
        use crate::enchant::Component;
        let (data, _) = data();
        for (kind, enchantment, level, base, expected) in [
            (Component::CrossbowChargeTime, "quick_charge", 3, 1.25, 0.5),
            (Component::ProjectileCount, "multishot", 1, 1.0, 3.0),
            (Component::ProjectileSpread, "multishot", 1, 0.0, 10.0),
            (Component::ProjectilePiercing, "piercing", 4, 0.0, 4.0),
        ] {
            assert_eq!(
                data.modify(
                    kind,
                    &[(format!("minecraft:{enchantment}"), level)],
                    base,
                    "minecraft:player",
                    None,
                    None,
                    None,
                    &mut || 0.5
                ),
                expected
            );
        }
    }

    #[test]
    fn charging_sounds_use_the_highest_component_level_and_keep_first_on_ties() {
        use crate::enchant::{CrossbowSounds, EnchantDef};
        let (_, items) = data();
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let mut data = CombatData::load(&path, items).unwrap();
        assert_eq!(data.crossbow_charging_sounds(&[]), &CrossbowSounds::default());
        for level in 1..=5 {
            let enchantments = [("minecraft:quick_charge".into(), level)];
            let sounds = data.crossbow_charging_sounds(&enchantments);
            assert_eq!(
                sounds.start.as_deref(),
                Some(format!("minecraft:item.crossbow.quick_charge_{}", level.min(3)).as_str())
            );
            assert_eq!(sounds.mid, None);
            assert_eq!(sounds.end.as_deref(), Some("minecraft:item.crossbow.loading_end"));
        }
        let alternate = CrossbowSounds {
            start: Some("test:start".into()),
            mid: Some("test:mid".into()),
            end: None,
        };
        data.enchantments.insert(
            "test:charging".into(),
            EnchantDef {
                crossbow_charging_sounds: vec![alternate.clone()],
                ..EnchantDef::default()
            },
        );
        let quick = ("minecraft:quick_charge".into(), 3);
        let custom = ("test:charging".into(), 3);
        assert_eq!(
            data.crossbow_charging_sounds(&[quick.clone(), custom.clone()])
                .mid,
            None
        );
        assert_eq!(
            data.crossbow_charging_sounds(&[custom.clone(), quick.clone()]),
            &alternate
        );
        assert_eq!(
            data.crossbow_charging_sounds(&[quick, (custom.0, 4), ("unknown".into(), 255)]),
            &alternate
        );
    }
}
