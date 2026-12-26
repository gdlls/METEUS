//! Data-driven enchantment effects (1.21+ `Enchantment` definitions): level-based values,
//! value effects and the loot conditions combat uses. Unknown conditions never match.

use crate::attributes::{Attr, AttributeTable, Op};
use crate::{CombatData, CombatError, Slot, SlotGroup};
use serde_json::Value;

/// `LevelBasedValue`.
#[derive(Clone, Debug, PartialEq)]
pub enum LevelValue {
    Const(f32),
    Linear {
        base: f32,
        per_level: f32,
    },
    LevelsSquared {
        added: f32,
    },
    Clamped {
        value: Box<LevelValue>,
        min: f32,
        max: f32,
    },
    Fraction {
        num: Box<LevelValue>,
        den: Box<LevelValue>,
    },
    Lookup {
        values: Vec<f32>,
        fallback: Box<LevelValue>,
    },
}

impl LevelValue {
    pub fn parse(v: &Value) -> Option<LevelValue> {
        if let Some(n) = v.as_f64() {
            return Some(LevelValue::Const(n as f32));
        }
        let f = |k: &str| v[k].as_f64().map(|x| x as f32);
        Some(match v["type"].as_str()? {
            "minecraft:linear" => LevelValue::Linear {
                base: f("base")?,
                per_level: f("per_level_above_first")?,
            },
            "minecraft:levels_squared" => LevelValue::LevelsSquared { added: f("added")? },
            "minecraft:clamped" => LevelValue::Clamped {
                value: Box::new(LevelValue::parse(&v["value"])?),
                min: f("min")?,
                max: f("max")?,
            },
            "minecraft:fraction" => LevelValue::Fraction {
                num: Box::new(LevelValue::parse(&v["numerator"])?),
                den: Box::new(LevelValue::parse(&v["denominator"])?),
            },
            "minecraft:lookup" => LevelValue::Lookup {
                values: v["values"]
                    .as_array()?
                    .iter()
                    .filter_map(|x| x.as_f64().map(|x| x as f32))
                    .collect(),
                fallback: Box::new(LevelValue::parse(&v["fallback"])?),
            },
            // `EnchantmentLevelProvider`, the number provider Thorns' chance uses.
            "minecraft:enchantment_level" => LevelValue::parse(&v["amount"])?,
            _ => return None,
        })
    }

    pub fn calculate(&self, level: i32) -> f32 {
        match self {
            LevelValue::Const(c) => *c,
            LevelValue::Linear { base, per_level } => base + per_level * (level - 1) as f32,
            LevelValue::LevelsSquared { added } => (level * level) as f32 + added,
            LevelValue::Clamped { value, min, max } => value.calculate(level).clamp(*min, *max),
            LevelValue::Fraction { num, den } => {
                let d = den.calculate(level);
                if d == 0.0 { 0.0 } else { num.calculate(level) / d }
            }
            LevelValue::Lookup { values, fallback } => {
                if level >= 1 && (level as usize) <= values.len() {
                    values[level as usize - 1]
                } else {
                    fallback.calculate(level)
                }
            }
        }
    }
}

/// `EnchantmentValueEffect`.
#[derive(Clone, Debug, PartialEq)]
pub enum ValueEffect {
    Add(LevelValue),
    Multiply(LevelValue),
    Set(LevelValue),
    RemoveBinomial(LevelValue),
    AllOf(Vec<ValueEffect>),
}

impl ValueEffect {
    fn parse(v: &Value) -> Option<ValueEffect> {
        Some(match v["type"].as_str()? {
            "minecraft:add" => ValueEffect::Add(LevelValue::parse(&v["value"])?),
            "minecraft:multiply" => ValueEffect::Multiply(LevelValue::parse(&v["factor"])?),
            "minecraft:set" => ValueEffect::Set(LevelValue::parse(&v["value"])?),
            "minecraft:remove_binomial" => ValueEffect::RemoveBinomial(LevelValue::parse(&v["chance"])?),
            "minecraft:all_of" => ValueEffect::AllOf(
                v["effects"]
                    .as_array()?
                    .iter()
                    .filter_map(ValueEffect::parse)
                    .collect(),
            ),
            _ => return None,
        })
    }

    /// `process(level, random, value)`; `random` gives uniform floats in [0, 1).
    pub fn process(&self, level: i32, value: f32, random: &mut dyn FnMut() -> f32) -> f32 {
        match self {
            ValueEffect::Add(v) => value + v.calculate(level),
            ValueEffect::Multiply(v) => value * v.calculate(level),
            ValueEffect::Set(v) => v.calculate(level),
            ValueEffect::RemoveBinomial(c) => {
                let chance = c.calculate(level);
                let mut removed = 0;
                for _ in 0..value as i32 {
                    if random() < chance {
                        removed += 1;
                    }
                }
                value - removed as f32
            }
            ValueEffect::AllOf(list) => list.iter().fold(value, |acc, e| e.process(level, acc, random)),
        }
    }
}

/// Which entity of the loot context an `entity_properties` condition looks at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    This,
    Attacker,
    DirectAttacker,
}

/// The loot conditions enchantments use in combat.
#[derive(Clone, Debug, PartialEq)]
pub enum Cond {
    AllOf(Vec<Cond>),
    AnyOf(Vec<Cond>),
    Inverted(Box<Cond>),
    /// Entity type id or `#tag`.
    EntityType(Target, String),
    /// Damage type tags (id, expected) and `is_direct`.
    DamageSource {
        tags: Vec<(String, bool)>,
        is_direct: Option<bool>,
    },
    /// Item id or `#tag`.
    MatchTool(String),
    RandomChance(LevelValue),
    Unknown(String),
}

impl Cond {
    fn parse(v: &Value) -> Cond {
        let kind = v["condition"].as_str().unwrap_or("");
        let list = |k: &str| {
            v[k].as_array()
                .map(|a| a.iter().map(Cond::parse).collect())
                .unwrap_or_default()
        };
        match kind {
            "minecraft:all_of" => Cond::AllOf(list("terms")),
            "minecraft:any_of" => Cond::AnyOf(list("terms")),
            "minecraft:inverted" => Cond::Inverted(Box::new(Cond::parse(&v["term"]))),
            "minecraft:entity_properties" => {
                let target = match v["entity"].as_str() {
                    Some("attacker") => Target::Attacker,
                    Some("direct_attacker") => Target::DirectAttacker,
                    _ => Target::This,
                };
                match v["predicate"]["type"].as_str() {
                    Some(t) if v["predicate"].as_object().is_some_and(|o| o.len() == 1) => {
                        Cond::EntityType(target, t.to_owned())
                    }
                    _ => Cond::Unknown(format!("entity_properties {}", v["predicate"])),
                }
            }
            "minecraft:damage_source_properties" => {
                let p = &v["predicate"];
                let tags = p["tags"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|t| {
                                Some((
                                    t["id"].as_str()?.to_owned(),
                                    t["expected"].as_bool().unwrap_or(true),
                                ))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let known = p
                    .as_object()
                    .is_some_and(|o| o.keys().all(|k| k == "tags" || k == "is_direct"));
                if known {
                    Cond::DamageSource {
                        tags,
                        is_direct: p["is_direct"].as_bool(),
                    }
                } else {
                    Cond::Unknown(format!("damage_source_properties {p}"))
                }
            }
            "minecraft:match_tool" => match v["predicate"]["items"].as_str() {
                Some(i) => Cond::MatchTool(i.to_owned()),
                None => Cond::Unknown(format!("match_tool {}", v["predicate"])),
            },
            "minecraft:random_chance" => match LevelValue::parse(&v["chance"]) {
                Some(c) => Cond::RandomChance(c),
                None => Cond::Unknown("random_chance".into()),
            },
            other => Cond::Unknown(other.to_owned()),
        }
    }
}

/// What a condition can look at.
pub struct Ctx<'a> {
    pub level: i32,
    /// Entity type of the entity the effect applies to (`this`).
    pub this: &'a str,
    pub attacker: Option<&'a str>,
    pub direct: Option<&'a str>,
    /// Damage type index and whether the attacker hit directly (melee).
    pub damage: Option<(usize, bool)>,
    pub tool: Option<&'a str>,
}

impl Cond {
    pub fn matches(&self, c: &CombatData, cx: &Ctx<'_>, random: &mut dyn FnMut() -> f32) -> bool {
        match self {
            Cond::AllOf(l) => l.iter().all(|x| x.matches(c, cx, random)),
            Cond::AnyOf(l) => l.iter().any(|x| x.matches(c, cx, random)),
            Cond::Inverted(x) => !x.matches(c, cx, random),
            Cond::EntityType(t, ty) => {
                let e = match t {
                    Target::This => Some(cx.this),
                    Target::Attacker => cx.attacker,
                    Target::DirectAttacker => cx.direct,
                };
                e.is_some_and(|e| match ty.strip_prefix('#') {
                    Some(tag) => c.entity_in_tag(e, tag),
                    None => e == ty,
                })
            }
            Cond::DamageSource { tags, is_direct } => {
                let Some((dt, direct)) = cx.damage else {
                    return false;
                };
                is_direct.is_none_or(|d| d == direct)
                    && tags
                        .iter()
                        .all(|(t, expected)| c.damage.has_tag(dt, t) == *expected)
            }
            Cond::MatchTool(i) => cx.tool.is_some_and(|tool| match i.strip_prefix('#') {
                Some(tag) => c.item_in_tag(tool, tag),
                None => tool == i,
            }),
            Cond::RandomChance(p) => random() < p.calculate(cx.level),
            Cond::Unknown(_) => false,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CondEffect {
    pub effect: ValueEffect,
    pub requirements: Option<Cond>,
}

#[derive(Clone, Debug)]
pub struct AttrEffect {
    pub attr: Attr,
    pub id: String,
    pub amount: LevelValue,
    pub op: Op,
}

/// Optional start/middle/end sounds selected by an enchantment level.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CrossbowSounds {
    pub start: Option<String>,
    pub mid: Option<String>,
    pub end: Option<String>,
}

impl CrossbowSounds {
    fn parse(value: &Value) -> Self {
        let sound = |key: &str| {
            value[key]
                .as_str()
                .or_else(|| value[key]["sound_id"].as_str())
                .map(str::to_owned)
        };
        Self {
            start: sound("start"),
            mid: sound("mid"),
            end: sound("end"),
        }
    }
}

impl Default for CrossbowSounds {
    fn default() -> Self {
        Self {
            start: Some("minecraft:item.crossbow.loading_start".into()),
            mid: Some("minecraft:item.crossbow.loading_middle".into()),
            end: Some("minecraft:item.crossbow.loading_end".into()),
        }
    }
}

/// `EnchantmentTarget`: whose item carries the enchantment, or who the effect is applied to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PostAttackTarget {
    Attacker,
    DamagingEntity,
    Victim,
}

impl PostAttackTarget {
    fn parse(v: &Value) -> Option<Self> {
        Some(match v.as_str()? {
            "attacker" => Self::Attacker,
            "damaging_entity" => Self::DamagingEntity,
            "victim" => Self::Victim,
            _ => return None,
        })
    }
}

/// The `EnchantmentEntityEffect`s of `minecraft:post_attack` that change combat state. The
/// explosion of Wind Burst and the lightning of Channeling are done by the simulation.
#[derive(Clone, Debug, PartialEq)]
enum EntityEffect {
    AllOf(Vec<EntityEffect>),
    Ignite(LevelValue),
    DamageEntity {
        damage_type: String,
        min: LevelValue,
        max: LevelValue,
    },
    ChangeItemDamage(LevelValue),
}

impl EntityEffect {
    fn parse(v: &Value) -> Option<Self> {
        Some(match v["type"].as_str()? {
            "minecraft:all_of" => Self::AllOf(
                v["effects"]
                    .as_array()?
                    .iter()
                    .filter_map(EntityEffect::parse)
                    .collect(),
            ),
            "minecraft:ignite" => Self::Ignite(LevelValue::parse(&v["duration"])?),
            "minecraft:damage_entity" => Self::DamageEntity {
                damage_type: v["damage_type"].as_str()?.to_owned(),
                min: LevelValue::parse(&v["min_damage"])?,
                max: LevelValue::parse(&v["max_damage"])?,
            },
            "minecraft:change_item_damage" => Self::ChangeItemDamage(LevelValue::parse(&v["amount"])?),
            _ => return None,
        })
    }

    fn resolve(&self, level: i32, random: &mut dyn FnMut() -> f32, out: &mut Vec<PostAttackEffect>) {
        match self {
            Self::AllOf(list) => list.iter().for_each(|e| e.resolve(level, random, out)),
            Self::Ignite(seconds) => out.push(PostAttackEffect::Ignite {
                seconds: seconds.calculate(level),
            }),
            Self::DamageEntity {
                damage_type,
                min,
                max,
            } => {
                // `Mth.randomBetween`.
                let (min, max) = (min.calculate(level), max.calculate(level));
                out.push(PostAttackEffect::Damage {
                    damage_type: damage_type.clone(),
                    amount: random() * (max - min) + min,
                });
            }
            Self::ChangeItemDamage(amount) => out.push(PostAttackEffect::ItemDamage {
                amount: amount.calculate(level) as i32,
            }),
        }
    }
}

/// One resolved `minecraft:post_attack` effect.
#[derive(Clone, Debug, PartialEq)]
pub enum PostAttackEffect {
    Ignite { seconds: f32 },
    Damage { damage_type: String, amount: f32 },
    ItemDamage { amount: i32 },
}

#[derive(Clone, Debug, PartialEq)]
pub struct PostAttack {
    enchanted: PostAttackTarget,
    affected: PostAttackTarget,
    effect: EntityEffect,
    requirements: Option<Cond>,
}

/// The parts of an enchantment definition the server applies.
#[derive(Clone, Debug, Default)]
pub struct EnchantDef {
    pub slots: Vec<SlotGroup>,
    pub damage: Vec<CondEffect>,
    pub damage_protection: Vec<CondEffect>,
    pub knockback: Vec<CondEffect>,
    pub armor_effectiveness: Vec<CondEffect>,
    pub smash_damage_per_fallen_block: Vec<CondEffect>,
    pub item_damage: Vec<CondEffect>,
    pub crossbow_charge_time: Vec<CondEffect>,
    pub crossbow_charging_sounds: Vec<CrossbowSounds>,
    pub projectile_count: Vec<CondEffect>,
    pub projectile_spread: Vec<CondEffect>,
    pub projectile_piercing: Vec<CondEffect>,
    pub post_attack: Vec<PostAttack>,
    pub attributes: Vec<AttrEffect>,
    pub prevent_armor_change: bool,
}

impl EnchantDef {
    pub(crate) fn parse(v: &Value, attrs: &AttributeTable) -> Result<EnchantDef, CombatError> {
        let effects = &v["effects"];
        let cond_effects = |k: &str| -> Vec<CondEffect> {
            effects[k]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|e| {
                            Some(CondEffect {
                                effect: ValueEffect::parse(&e["effect"])?,
                                requirements: e.get("requirements").map(Cond::parse),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default()
        };
        let attributes = effects["minecraft:attributes"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|e| {
                        Some(AttrEffect {
                            attr: attrs.get(e["attribute"].as_str()?)?,
                            id: e["id"].as_str()?.to_owned(),
                            amount: LevelValue::parse(&e["amount"])?,
                            op: Op::parse(e["operation"].as_str()?)?,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        Ok(EnchantDef {
            slots: v["slots"]
                .as_array()
                .map(|a| a.iter().filter_map(|s| SlotGroup::parse(s.as_str()?)).collect())
                .unwrap_or_default(),
            damage: cond_effects("minecraft:damage"),
            damage_protection: cond_effects("minecraft:damage_protection"),
            knockback: cond_effects("minecraft:knockback"),
            armor_effectiveness: cond_effects("minecraft:armor_effectiveness"),
            smash_damage_per_fallen_block: cond_effects("minecraft:smash_damage_per_fallen_block"),
            item_damage: cond_effects("minecraft:item_damage"),
            crossbow_charge_time: ValueEffect::parse(&effects["minecraft:crossbow_charge_time"])
                .map(|effect| {
                    vec![CondEffect {
                        effect,
                        requirements: None,
                    }]
                })
                .unwrap_or_default(),
            projectile_count: cond_effects("minecraft:projectile_count"),
            crossbow_charging_sounds: effects["minecraft:crossbow_charging_sounds"]
                .as_array()
                .map(|values| values.iter().map(CrossbowSounds::parse).collect())
                .unwrap_or_default(),
            projectile_spread: cond_effects("minecraft:projectile_spread"),
            projectile_piercing: cond_effects("minecraft:projectile_piercing"),
            post_attack: effects["minecraft:post_attack"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|e| {
                    Some(PostAttack {
                        enchanted: PostAttackTarget::parse(&e["enchanted"])?,
                        affected: PostAttackTarget::parse(&e["affected"])?,
                        effect: EntityEffect::parse(&e["effect"])?,
                        requirements: e.get("requirements").map(Cond::parse),
                    })
                })
                .collect(),
            attributes,
            prevent_armor_change: effects.get("minecraft:prevent_armor_change").is_some(),
        })
    }

    /// `Enchantment.matchingSlot`.
    pub fn in_slot(&self, slot: Slot) -> bool {
        self.slots.iter().any(|g| g.test(slot))
    }
}

/// Which effect list of an enchantment to apply.
#[derive(Clone, Copy, Debug)]
pub enum Component {
    Damage,
    DamageProtection,
    Knockback,
    ArmorEffectiveness,
    SmashDamagePerFallenBlock,
    ItemDamage,
    CrossbowChargeTime,
    ProjectileCount,
    ProjectileSpread,
    ProjectilePiercing,
}

impl EnchantDef {
    fn list(&self, c: Component) -> &[CondEffect] {
        match c {
            Component::Damage => &self.damage,
            Component::DamageProtection => &self.damage_protection,
            Component::Knockback => &self.knockback,
            Component::ArmorEffectiveness => &self.armor_effectiveness,
            Component::SmashDamagePerFallenBlock => &self.smash_damage_per_fallen_block,
            Component::ItemDamage => &self.item_damage,
            Component::CrossbowChargeTime => &self.crossbow_charge_time,
            Component::ProjectileCount => &self.projectile_count,
            Component::ProjectileSpread => &self.projectile_spread,
            Component::ProjectilePiercing => &self.projectile_piercing,
        }
    }
}

impl CombatData {
    /// `EnchantmentHelper.pickHighestLevel`: first component on ties, capped list index.
    pub fn crossbow_charging_sounds(&self, enchantments: &[(String, i32)]) -> &CrossbowSounds {
        static DEFAULT: std::sync::LazyLock<CrossbowSounds> =
            std::sync::LazyLock::new(CrossbowSounds::default);
        let mut selected: Option<(&CrossbowSounds, i32)> = None;
        for (key, level) in enchantments {
            if *level <= 0 || selected.is_some_and(|(_, previous)| previous >= *level) {
                continue;
            }
            let Some(definition) = self.enchantments.get(key) else {
                continue;
            };
            let sounds = &definition.crossbow_charging_sounds;
            if sounds.is_empty() {
                continue;
            }
            selected = Some((&sounds[(*level as usize).min(sounds.len()) - 1], *level));
        }
        selected.map_or(&DEFAULT, |(sounds, _)| sounds)
    }

    /// Runs one effect component of every enchantment on an item (`runIterationOnItem`).
    /// Melee form: the attacker is also the direct attacker.
    #[allow(clippy::too_many_arguments)]
    pub fn modify(
        &self,
        component: Component,
        enchantments: &[(String, i32)],
        value: f32,
        this: &str,
        attacker: Option<&str>,
        damage: Option<(usize, bool)>,
        tool: Option<&str>,
        random: &mut dyn FnMut() -> f32,
    ) -> f32 {
        self.modify_with_direct(
            component,
            enchantments,
            value,
            this,
            attacker,
            attacker,
            damage,
            tool,
            random,
        )
    }

    /// `modify` with the direct entity (`direct_attacker`) spelled out. For a projectile that is
    /// the projectile's own type, not its shooter: Power and Punch require the direct attacker to
    /// be in `#minecraft:arrows`, so passing the shooter here makes them never apply.
    #[allow(clippy::too_many_arguments)]
    pub fn modify_with_direct(
        &self,
        component: Component,
        enchantments: &[(String, i32)],
        value: f32,
        this: &str,
        attacker: Option<&str>,
        direct: Option<&str>,
        damage: Option<(usize, bool)>,
        tool: Option<&str>,
        random: &mut dyn FnMut() -> f32,
    ) -> f32 {
        let mut v = value;
        for (key, level) in enchantments {
            let Some(def) = self.enchantments.get(key) else {
                continue;
            };
            let cx = Ctx {
                level: *level,
                this,
                attacker,
                direct,
                damage,
                tool,
            };
            for e in def.list(component) {
                if e.requirements
                    .as_ref()
                    .is_none_or(|r| r.matches(self, &cx, random))
                {
                    v = e.effect.process(*level, v, random);
                }
            }
        }
        v
    }

    /// `Enchantment.doPostAttack` for every enchantment of one item worn or held in `slot` by
    /// the `enchanted` side of a landed hit: who is affected, and how.
    #[allow(clippy::too_many_arguments)]
    pub fn post_attack(
        &self,
        enchanted: PostAttackTarget,
        slot: Slot,
        enchantments: &[(String, i32)],
        victim: &str,
        attacker: Option<&str>,
        direct: Option<&str>,
        damage: (usize, bool),
        random: &mut dyn FnMut() -> f32,
    ) -> Vec<(PostAttackTarget, PostAttackEffect)> {
        let mut out = Vec::new();
        for (key, level) in enchantments {
            let Some(def) = self.enchantments.get(key) else {
                continue;
            };
            if def.post_attack.is_empty() || !def.in_slot(slot) {
                continue;
            }
            let cx = Ctx {
                level: *level,
                this: victim,
                attacker,
                direct,
                damage: Some(damage),
                tool: None,
            };
            for e in def.post_attack.iter().filter(|e| e.enchanted == enchanted) {
                if e.requirements
                    .as_ref()
                    .is_none_or(|r| r.matches(self, &cx, random))
                {
                    let mut effects = Vec::new();
                    e.effect.resolve(*level, random, &mut effects);
                    out.extend(effects.into_iter().map(|effect| (e.affected, effect)));
                }
            }
        }
        out
    }

    /// `EnchantmentHelper.getDamageProtection`: protection points from every worn item,
    /// counting only enchantments that apply in the slot the item is in.
    pub fn damage_protection(
        &self,
        equipment: &[(Slot, &[(String, i32)])],
        this: &str,
        attacker: Option<&str>,
        damage: (usize, bool),
        random: &mut dyn FnMut() -> f32,
    ) -> f32 {
        let mut v = 0.0;
        for (slot, enchantments) in equipment {
            for (key, level) in enchantments.iter() {
                let Some(def) = self.enchantments.get(key) else {
                    continue;
                };
                if !def.in_slot(*slot) {
                    continue;
                }
                let cx = Ctx {
                    level: *level,
                    this,
                    attacker,
                    direct: attacker,
                    damage: Some(damage),
                    tool: None,
                };
                for e in &def.damage_protection {
                    if e.requirements
                        .as_ref()
                        .is_none_or(|r| r.matches(self, &cx, random))
                    {
                        v = e.effect.process(*level, v, random);
                    }
                }
            }
        }
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level_values_and_effects() {
        let lin = LevelValue::Linear {
            base: 1.0,
            per_level: 0.5,
        };
        assert_eq!(lin.calculate(5), 3.0);
        assert_eq!(LevelValue::LevelsSquared { added: 1.0 }.calculate(5), 26.0);
        let frac = LevelValue::Fraction {
            num: Box::new(LevelValue::Linear {
                base: 1.0,
                per_level: 1.0,
            }),
            den: Box::new(LevelValue::Linear {
                base: 2.0,
                per_level: 1.0,
            }),
        };
        assert_eq!(frac.calculate(3), 0.75);
    }

    #[test]
    fn combat_enchantments_from_data() {
        let (c, _) = crate::tests::data();
        let mut rnd = || 0.5f32;
        let player_hit = c.damage.index("minecraft:player_attack").unwrap();
        // Sharpness V adds 3 against players; Smite does nothing to players.
        let sharp = [("minecraft:sharpness".to_owned(), 5)];
        let v = c.modify(
            Component::Damage,
            &sharp,
            7.0,
            "minecraft:player",
            Some("minecraft:player"),
            Some((player_hit, true)),
            None,
            &mut rnd,
        );
        assert_eq!(v, 10.0);
        let smite = [("minecraft:smite".to_owned(), 5)];
        assert_eq!(
            c.modify(
                Component::Damage,
                &smite,
                7.0,
                "minecraft:player",
                None,
                Some((player_hit, true)),
                None,
                &mut rnd
            ),
            7.0
        );
        assert_eq!(
            c.modify(
                Component::Damage,
                &smite,
                7.0,
                "minecraft:zombie",
                None,
                Some((player_hit, true)),
                None,
                &mut rnd
            ),
            19.5
        );
        // Knockback II: +2 to the attack knockback attribute value.
        let kb = [("minecraft:knockback".to_owned(), 2)];
        assert_eq!(
            c.modify(
                Component::Knockback,
                &kb,
                0.0,
                "minecraft:player",
                None,
                Some((player_hit, true)),
                None,
                &mut rnd
            ),
            2.0
        );
        // Protection IV on four armor pieces = 16 points; Fire Protection does not apply to melee.
        let prot = [("minecraft:protection".to_owned(), 4)];
        let fire = [("minecraft:fire_protection".to_owned(), 4)];
        let eq: Vec<(Slot, &[(String, i32)])> = vec![
            (Slot::Head, &prot),
            (Slot::Chest, &prot),
            (Slot::Legs, &prot),
            (Slot::Feet, &prot),
            (Slot::Mainhand, &prot),
        ];
        assert_eq!(
            c.damage_protection(&eq, "minecraft:player", None, (player_hit, true), &mut rnd),
            16.0,
            "a protection book in hand does not count"
        );
        let eq2: Vec<(Slot, &[(String, i32)])> = vec![(Slot::Chest, &fire)];
        assert_eq!(
            c.damage_protection(&eq2, "minecraft:player", None, (player_hit, true), &mut rnd),
            0.0
        );
        let in_fire = c.damage.index("minecraft:in_fire").unwrap();
        assert_eq!(
            c.damage_protection(&eq2, "minecraft:player", None, (in_fire, false), &mut rnd),
            8.0
        );
    }

    #[test]
    fn post_attack_effects_of_fire_aspect_and_thorns() {
        use PostAttackTarget::{Attacker, Victim};
        let (c, _) = crate::tests::data();
        let melee = c.damage.index("minecraft:player_attack").unwrap();
        let run = |side, slot, ench: &str, level, direct, roll: f32| {
            c.post_attack(
                side,
                slot,
                &[(ench.to_owned(), level)],
                "minecraft:player",
                Some("minecraft:player"),
                Some("minecraft:player"),
                (melee, direct),
                &mut || roll,
            )
        };
        assert_eq!(
            run(Attacker, Slot::Mainhand, "minecraft:fire_aspect", 2, true, 0.9),
            vec![(Victim, PostAttackEffect::Ignite { seconds: 8.0 })]
        );
        // Only direct hits, only from the main hand, only on the attacker's side.
        assert!(run(Attacker, Slot::Mainhand, "minecraft:fire_aspect", 2, false, 0.9).is_empty());
        assert!(run(Attacker, Slot::Offhand, "minecraft:fire_aspect", 2, true, 0.9).is_empty());
        assert!(run(Victim, Slot::Mainhand, "minecraft:fire_aspect", 2, true, 0.9).is_empty());
        // Thorns III: 45% chance, 1..5 damage, 2 durability.
        assert_eq!(
            run(Victim, Slot::Chest, "minecraft:thorns", 3, true, 0.25),
            vec![
                (
                    Attacker,
                    PostAttackEffect::Damage {
                        damage_type: "minecraft:thorns".into(),
                        amount: 2.0
                    }
                ),
                (Attacker, PostAttackEffect::ItemDamage { amount: 2 }),
            ]
        );
        assert!(run(Victim, Slot::Chest, "minecraft:thorns", 3, true, 0.46).is_empty());
        assert!(run(Victim, Slot::Chest, "minecraft:thorns", 1, true, 0.2).is_empty());
    }

    #[test]
    fn bow_enchantments_need_the_direct_attacker() {
        let (c, _) = crate::tests::data();
        let mut rnd = || 0.5f32;
        let arrow = c.damage.index("minecraft:arrow").unwrap();
        let power = [("minecraft:power".to_owned(), 5)];
        let punch = [("minecraft:punch".to_owned(), 2)];
        // Power V adds 3 when the direct attacker is an arrow (the shooter stays the attacker).
        assert_eq!(
            c.modify_with_direct(
                Component::Damage,
                &power,
                2.0,
                "minecraft:player",
                Some("minecraft:player"),
                Some("minecraft:arrow"),
                Some((arrow, false)),
                None,
                &mut rnd,
            ),
            5.0
        );
        // Punch II adds 2 knockback under the same condition.
        assert_eq!(
            c.modify_with_direct(
                Component::Knockback,
                &punch,
                0.0,
                "minecraft:player",
                Some("minecraft:player"),
                Some("minecraft:arrow"),
                Some((arrow, false)),
                None,
                &mut rnd,
            ),
            2.0
        );
        // The melee form (attacker is also the direct attacker) leaves both untouched.
        assert_eq!(
            c.modify(
                Component::Damage,
                &power,
                2.0,
                "minecraft:player",
                Some("minecraft:player"),
                Some((arrow, false)),
                None,
                &mut rnd,
            ),
            2.0
        );
    }
}
