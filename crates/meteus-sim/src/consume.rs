//! Item use data from the default components (`consumable`, `food`, `use_remainder`,
//! `blocks_attacks`): what using an item does.

use crate::effects::{Effect, EffectTable};
use mc_data::items::{ItemId, ItemTable};
use std::collections::HashMap;
use std::path::Path;

#[derive(Clone, Debug)]
pub enum ConsumeEffect {
    Apply { effects: Vec<Effect>, probability: f32 },
    ClearAll,
    Remove(Vec<usize>),
}

#[derive(Clone, Debug)]
pub struct Consumable {
    pub ticks: i32,
    pub sound: String,
    pub drink: bool,
    pub effects: Vec<ConsumeEffect>,
}

#[derive(Clone, Copy, Debug)]
pub struct Food {
    pub nutrition: i32,
    pub saturation: f32,
    pub can_always_eat: bool,
}

#[derive(Clone, Debug)]
pub struct BlocksAttacks {
    pub delay_ticks: i32,
    pub disable_cooldown_scale: f32,
    pub threshold: f32,
    pub base: f32,
    pub factor: f32,
    /// Damage type tag that goes through (`#minecraft:bypasses_shield`).
    pub bypassed_by: Option<String>,
    pub block_sound: Option<String>,
    pub disabled_sound: Option<String>,
}

#[derive(Clone, Copy, Debug)]
pub struct AttackRange {
    pub min_reach: f32,
    pub max_reach: f32,
    pub min_creative_reach: f32,
    pub max_creative_reach: f32,
    pub hitbox_margin: f32,
    pub mob_factor: f32,
}

#[derive(Clone, Debug)]
pub struct PiercingWeapon {
    pub deals_knockback: bool,
    pub dismounts: bool,
    pub sound: Option<String>,
    pub hit_sound: Option<String>,
}

#[derive(Clone, Copy, Debug)]
pub struct KineticCondition {
    pub max_duration_ticks: i32,
    pub min_speed: f32,
    pub min_relative_speed: f32,
}

impl KineticCondition {
    fn parse(v: &serde_json::Value) -> Option<Self> {
        Some(Self {
            max_duration_ticks: v.get("max_duration_ticks")?.as_i64()? as i32,
            min_speed: v["min_speed"].as_f64().unwrap_or(0.0) as f32,
            min_relative_speed: v["min_relative_speed"].as_f64().unwrap_or(0.0) as f32,
        })
    }

    pub fn test(&self, duration_ticks: i32, speed: f64, relative_speed: f64) -> bool {
        duration_ticks <= self.max_duration_ticks
            && speed >= self.min_speed as f64
            && relative_speed >= self.min_relative_speed as f64
    }
}

#[derive(Clone, Debug)]
pub struct KineticWeapon {
    pub contact_cooldown_ticks: i32,
    pub delay_ticks: i32,
    pub dismount_conditions: Option<KineticCondition>,
    pub knockback_conditions: Option<KineticCondition>,
    pub damage_conditions: Option<KineticCondition>,
    pub forward_movement: f32,
    pub damage_multiplier: f32,
    pub sound: Option<String>,
    pub hit_sound: Option<String>,
}

#[derive(Default)]
pub struct UseTable {
    pub consumables: HashMap<ItemId, Consumable>,
    pub food: HashMap<ItemId, Food>,
    pub remainders: HashMap<ItemId, (ItemId, i32)>,
    pub shields: HashMap<ItemId, BlocksAttacks>,
    /// Items whose entities survive explosions (`damage_resistant` with `#is_explosion`).
    pub explosion_proof: std::collections::HashSet<ItemId>,
    pub attack_ranges: HashMap<ItemId, AttackRange>,
    pub piercing_weapons: HashMap<ItemId, PiercingWeapon>,
    /// Items whose punch is a stab (`attack_animation`), with its length in ticks.
    pub stab_durations: HashMap<ItemId, i32>,
    pub kinetic_weapons: HashMap<ItemId, KineticWeapon>,
    pub min_attack_charge: HashMap<ItemId, f32>,
    /// Items a right click puts on (`equippable` with `swappable`), with their equip sound.
    pub swappable: HashMap<ItemId, String>,
}

impl UseTable {
    pub fn load(data_dir: &Path, items: &ItemTable, effects: &EffectTable) -> Result<Self, String> {
        let p = mc_data::reference_report(data_dir, "items.json");
        let v: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&p).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
        let mut t = UseTable::default();
        for (name, item) in v.as_object().into_iter().flatten() {
            let Some(id) = items.get(name) else { continue };
            let c = &item["components"];
            if let Some(cons) = c.get("minecraft:consumable") {
                let mut list = Vec::new();
                for e in cons["on_consume_effects"].as_array().into_iter().flatten() {
                    match e["type"].as_str() {
                        Some("minecraft:apply_effects") => list.push(ConsumeEffect::Apply {
                            effects: e["effects"]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .filter_map(|x| {
                                    let mut eff = Effect::new(
                                        effects.get(x["id"].as_str()?)?,
                                        x["amplifier"].as_i64().unwrap_or(0) as i32,
                                        x["duration"].as_i64().unwrap_or(1) as i32,
                                    );
                                    eff.show_icon = x["show_icon"].as_bool().unwrap_or(true);
                                    Some(eff)
                                })
                                .collect(),
                            probability: e["probability"].as_f64().unwrap_or(1.0) as f32,
                        }),
                        Some("minecraft:clear_all_effects") => list.push(ConsumeEffect::ClearAll),
                        Some("minecraft:remove_effects") => {
                            let ids: Vec<usize> = match &e["effects"] {
                                serde_json::Value::String(s) => effects.get(s).into_iter().collect(),
                                serde_json::Value::Array(a) => {
                                    a.iter().filter_map(|x| effects.get(x.as_str()?)).collect()
                                }
                                _ => Vec::new(),
                            };
                            list.push(ConsumeEffect::Remove(ids));
                        }
                        _ => {}
                    }
                }
                t.consumables.insert(
                    id,
                    Consumable {
                        ticks: (cons["consume_seconds"].as_f64().unwrap_or(1.6) * 20.0) as i32,
                        sound: cons["sound"]
                            .as_str()
                            .unwrap_or("minecraft:entity.generic.eat")
                            .to_owned(),
                        drink: cons["animation"].as_str() == Some("drink"),
                        effects: list,
                    },
                );
            }
            if let Some(f) = c.get("minecraft:food") {
                t.food.insert(
                    id,
                    Food {
                        nutrition: f["nutrition"].as_i64().unwrap_or(0) as i32,
                        saturation: f["saturation"].as_f64().unwrap_or(0.0) as f32,
                        can_always_eat: f["can_always_eat"].as_bool().unwrap_or(false),
                    },
                );
            }
            if let Some(e) = c.get("minecraft:equippable")
                && e["swappable"].as_bool().unwrap_or(true)
            {
                t.swappable.insert(
                    id,
                    e["equip_sound"]
                        .as_str()
                        .unwrap_or("minecraft:item.armor.equip_generic")
                        .to_owned(),
                );
            }
            if let Some(r) = c.get("minecraft:use_remainder")
                && let Some(rid) = r["id"].as_str().and_then(|n| items.get(n))
            {
                t.remainders
                    .insert(id, (rid, r["count"].as_i64().unwrap_or(1) as i32));
            }
            if c.get("minecraft:damage_resistant")
                .and_then(|d| d["types"].as_str())
                == Some("#minecraft:is_explosion")
            {
                t.explosion_proof.insert(id);
            }
            if let Some(b) = c.get("minecraft:blocks_attacks") {
                let dmg = &b["item_damage"];
                t.shields.insert(
                    id,
                    BlocksAttacks {
                        delay_ticks: (b["block_delay_seconds"].as_f64().unwrap_or(0.0) * 20.0).round() as i32,
                        disable_cooldown_scale: b["disable_cooldown_scale"].as_f64().unwrap_or(1.0) as f32,
                        threshold: dmg["threshold"].as_f64().unwrap_or(1.0) as f32,
                        base: dmg["base"].as_f64().unwrap_or(0.0) as f32,
                        factor: dmg["factor"].as_f64().unwrap_or(1.0) as f32,
                        bypassed_by: b["bypassed_by"].as_str().map(str::to_owned),
                        block_sound: b["block_sound"].as_str().map(str::to_owned),
                        disabled_sound: b["disabled_sound"].as_str().map(str::to_owned),
                    },
                );
            }
            if let Some(ar) = c.get("minecraft:attack_range") {
                t.attack_ranges.insert(
                    id,
                    AttackRange {
                        min_reach: ar["min_reach"].as_f64().unwrap_or(0.0) as f32,
                        max_reach: ar["max_reach"].as_f64().unwrap_or(3.0) as f32,
                        min_creative_reach: ar["min_creative_reach"].as_f64().unwrap_or(0.0) as f32,
                        max_creative_reach: ar["max_creative_reach"].as_f64().unwrap_or(5.0) as f32,
                        hitbox_margin: ar["hitbox_margin"].as_f64().unwrap_or(0.3) as f32,
                        mob_factor: ar["mob_factor"].as_f64().unwrap_or(1.0) as f32,
                    },
                );
            }
            if let Some(anim) = c.get("minecraft:attack_animation")
                && anim["type"] == "stab"
            {
                t.stab_durations
                    .insert(id, anim["duration"].as_i64().unwrap_or(6) as i32);
            }
            if let Some(pw) = c.get("minecraft:piercing_weapon") {
                t.piercing_weapons.insert(
                    id,
                    PiercingWeapon {
                        deals_knockback: pw["deals_knockback"].as_bool().unwrap_or(true),
                        dismounts: pw["dismounts"].as_bool().unwrap_or(false),
                        sound: pw["sound"].as_str().map(str::to_owned),
                        hit_sound: pw["hit_sound"].as_str().map(str::to_owned),
                    },
                );
            }
            if let Some(kw) = c.get("minecraft:kinetic_weapon") {
                t.kinetic_weapons.insert(
                    id,
                    KineticWeapon {
                        contact_cooldown_ticks: kw["contact_cooldown_ticks"].as_i64().unwrap_or(10) as i32,
                        delay_ticks: kw["delay_ticks"].as_i64().unwrap_or(0) as i32,
                        dismount_conditions: kw.get("dismount_conditions").and_then(KineticCondition::parse),
                        knockback_conditions: kw
                            .get("knockback_conditions")
                            .and_then(KineticCondition::parse),
                        damage_conditions: kw.get("damage_conditions").and_then(KineticCondition::parse),
                        forward_movement: kw["forward_movement"].as_f64().unwrap_or(0.0) as f32,
                        damage_multiplier: kw["damage_multiplier"].as_f64().unwrap_or(1.0) as f32,
                        sound: kw["sound"].as_str().map(str::to_owned),
                        hit_sound: kw["hit_sound"].as_str().map(str::to_owned),
                    },
                );
            }
            if let Some(m) = c.get("minecraft:minimum_attack_charge").and_then(|v| v.as_f64()) {
                t.min_attack_charge.insert(id, m as f32);
            }
        }
        Ok(t)
    }
}
