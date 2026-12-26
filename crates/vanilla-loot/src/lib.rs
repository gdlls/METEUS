//! Vanilla loot tables (`LootTable`, `LootPool`, entries, conditions, functions) as data and
//! an evaluator with the vanilla random call order. The simulation supplies the context
//! (tool, broken block, explosion radius, neighbours, killer and damage source) and turns
//! [`Drop`]s into item stacks.
//!
//! Covered: every entry type, the conditions and functions the vanilla 1.21.11 tables use,
//! including `killed_by_player`, `entity_properties`, `damage_source_properties`,
//! `location_check`, `furnace_smelt`, `enchant_randomly`, `enchant_with_levels`,
//! `set_enchantments` and `set_name`. Functions that need world state or components the
//! drop model does not carry (`exploration_map`, `set_stew_effect`, `set_components`,
//! `set_ominous_bottle_amplifier`, `set_instrument`) are parsed and skipped.

use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub struct LootError(pub String);

impl fmt::Display for LootError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for LootError {}

/// The random source of a loot roll (Java `RandomSource` calls, same order).
pub trait Random {
    fn next_float(&mut self) -> f32;
    /// Uniform in `0..bound`, `bound > 0`.
    fn next_int(&mut self, bound: i32) -> i32;
}

/// The item used to break the block (`LootContextParams.TOOL`).
#[derive(Clone, Copy, Debug, Default)]
pub struct Tool<'a> {
    /// Item id, e.g. `minecraft:diamond_pickaxe`; empty for "no tool" (`ItemStack.EMPTY`).
    pub item: &'a str,
    pub enchantments: &'a [(String, i32)],
}

impl Tool<'_> {
    fn level(&self, ench: &str) -> i32 {
        self.enchantments
            .iter()
            .find(|(k, _)| k == ench)
            .map(|(_, l)| *l)
            .unwrap_or(0)
    }
}

/// A block and its properties (`LootContextParams.BLOCK_STATE`).
#[derive(Clone, Copy, Debug)]
pub struct BlockCtx<'a> {
    pub name: &'a str,
    pub props: &'a [(String, String)],
}

/// A block id and its properties.
pub type BlockDesc = (String, Vec<(String, String)>);
/// Looks up the block at an offset (`location_check`).
pub type BlockAt<'a> = dyn Fn(i32, i32, i32) -> Option<BlockDesc> + 'a;

/// An entity as `EntityPredicate` sees it (`this`, `attacker`, `direct_attacker`).
#[derive(Clone, Copy, Debug, Default)]
pub struct EntityCtx<'a> {
    /// Entity type id (e.g. `minecraft:player`); empty when unknown (type tests fail).
    pub entity_type: &'a str,
    /// `EntityFlagsPredicate.is_on_fire`.
    pub on_fire: bool,
    /// `EntityFlagsPredicate.is_baby`.
    pub is_baby: bool,
    /// `EntityEquipmentPredicate.mainhand`.
    pub mainhand: Option<Tool<'a>>,
}

/// `LootContextParams.DAMAGE_SOURCE`.
#[derive(Clone, Copy, Debug)]
pub struct DamageSourceCtx<'a> {
    /// Damage type id (e.g. `minecraft:player_attack`).
    pub damage_type: &'a str,
    /// `DamageSource.getDirectEntity()` (the arrow, fireball, or the attacker in melee).
    pub direct_entity: Option<EntityCtx<'a>>,
    /// `DamageSource.getEntity()` (the shooter / attacker).
    pub source_entity: Option<EntityCtx<'a>>,
    /// `DamageSource.isDirect()`.
    pub is_direct: bool,
}

/// Text of `set_name` (`ComponentSerialization` subset: plain string, `text` or `translate`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LootText {
    Text(String),
    Translate(String),
}

impl LootText {
    fn parse(v: &Value) -> Option<LootText> {
        match v {
            Value::String(s) => Some(LootText::Text(s.clone())),
            Value::Object(o) if o.len() == 1 => {
                if let Some(s) = o.get("translate").and_then(Value::as_str) {
                    Some(LootText::Translate(s.to_owned()))
                } else {
                    o.get("text")
                        .and_then(Value::as_str)
                        .map(|s| LootText::Text(s.to_owned()))
                }
            }
            _ => None,
        }
    }
}

/// Everything a roll can look at.
pub struct Context<'a> {
    pub tool: Option<Tool<'a>>,
    pub block: Option<BlockCtx<'a>>,
    /// Set by explosions with drop decay (Paper: only when the yield is below 1).
    pub explosion_radius: Option<f32>,
    /// `THIS_ENTITY` exists (the player breaking, or the exploding entity); `Some` with an
    /// empty `entity_type` when only its presence is known.
    pub this_entity: Option<EntityCtx<'a>>,
    pub item_in_tag: &'a dyn Fn(&str, &str) -> bool,
    /// The block at an offset from the broken one (`location_check`).
    pub block_at: &'a BlockAt<'a>,
    /// `ATTACKING_ENTITY` (`DamageSource.getEntity()`).
    pub attacker: Option<EntityCtx<'a>>,
    /// `DIRECT_ATTACKING_ENTITY` (`DamageSource.getDirectEntity()`).
    pub direct_attacker: Option<EntityCtx<'a>>,
    /// `LAST_DAMAGE_PLAYER` is set (`killed_by_player`).
    pub killed_by_player: bool,
    /// `DAMAGE_SOURCE`.
    pub damage_source: Option<DamageSourceCtx<'a>>,
    /// Biome id at the loot origin (`location_check`).
    pub biome: Option<&'a str>,
}

/// One produced stack. `item` is empty for `dynamic` entries (contents the caller adds).
#[derive(Clone, Debug, PartialEq)]
pub struct Drop {
    pub item: String,
    pub count: i32,
    /// `copy_components` from the block entity.
    pub copy_components: Vec<String>,
    /// `copy_state`: block state properties stored on the item.
    pub copy_state: Vec<(String, String)>,
    /// `set_damage`: fraction of durability left.
    pub damage: Option<f32>,
    pub potion: Option<String>,
    /// `dynamic` entry name (`minecraft:contents`, `minecraft:sherds`).
    pub dynamic: Option<String>,
    /// `enchant_randomly` / `enchant_with_levels` / `set_enchantments`: enchantment id and
    /// level. Stored as `stored_enchantments` when the item is `minecraft:enchanted_book`.
    pub enchantments: Vec<(String, i32)>,
    /// `set_name` with target `custom_name`.
    pub custom_name: Option<LootText>,
    /// `set_name` with target `item_name`.
    pub item_name: Option<LootText>,
}

impl Drop {
    fn new(item: &str) -> Self {
        Self {
            item: item.to_owned(),
            count: 1,
            copy_components: Vec::new(),
            copy_state: Vec::new(),
            damage: None,
            potion: None,
            dynamic: None,
            enchantments: Vec::new(),
            custom_name: None,
            item_name: None,
        }
    }
}

// ------------------------------------------------------------ number providers

#[derive(Clone, Debug)]
enum Number {
    Constant(f32),
    Uniform(Box<Number>, Box<Number>),
    Binomial(Box<Number>, Box<Number>),
}

impl Number {
    fn parse(v: &Value) -> Number {
        if let Some(f) = v.as_f64() {
            return Number::Constant(f as f32);
        }
        let n = |k: &str| Box::new(Number::parse(&v[k]));
        match v["type"].as_str() {
            Some("minecraft:constant") => Number::Constant(v["value"].as_f64().unwrap_or(0.0) as f32),
            Some("minecraft:binomial") => Number::Binomial(n("n"), n("p")),
            _ if v.get("min").is_some() => Number::Uniform(n("min"), n("max")),
            _ => Number::Constant(0.0),
        }
    }

    fn float(&self, r: &mut dyn Random) -> f32 {
        match self {
            Number::Constant(f) => *f,
            Number::Uniform(a, b) => {
                let (a, b) = (a.float(r), b.float(r));
                r.next_float() * (b - a) + a
            }
            Number::Binomial(..) => self.int(r) as f32,
        }
    }

    fn int(&self, r: &mut dyn Random) -> i32 {
        match self {
            Number::Constant(f) => f.round() as i32,
            Number::Uniform(a, b) => {
                let (a, b) = (a.int(r), b.int(r));
                if b < a { a } else { r.next_int(b - a + 1) + a }
            }
            Number::Binomial(n, p) => {
                let (n, p) = (n.int(r), p.float(r));
                (0..n).filter(|_| r.next_float() < p).count() as i32
            }
        }
    }
}

// ------------------------------------------------------------ conditions

#[derive(Clone, Debug)]
enum Ids {
    Any,
    List(Vec<String>),
    Tag(String),
}

impl Ids {
    fn parse(v: &Value) -> Ids {
        match v {
            Value::String(s) => match s.strip_prefix('#') {
                Some(t) => Ids::Tag(t.to_owned()),
                None => Ids::List(vec![s.clone()]),
            },
            Value::Array(a) => Ids::List(a.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect()),
            _ => Ids::Any,
        }
    }

    fn matches(&self, id: &str, tag: &dyn Fn(&str, &str) -> bool) -> bool {
        match self {
            Ids::Any => true,
            Ids::List(l) => l.iter().any(|x| x == id),
            Ids::Tag(t) => tag(id, t),
        }
    }
}

#[derive(Clone, Debug)]
struct EnchantPredicate {
    enchantments: Ids,
    min: i32,
    max: i32,
}

#[derive(Clone, Debug)]
struct ItemPredicate {
    items: Ids,
    enchantments: Vec<EnchantPredicate>,
}

impl ItemPredicate {
    fn parse(v: &Value) -> Self {
        let enchantments = v["predicates"]["minecraft:enchantments"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|e| {
                let (min, max) = match &e["levels"] {
                    Value::Number(n) => (n.as_i64().unwrap_or(1) as i32, n.as_i64().unwrap_or(1) as i32),
                    l => (
                        l["min"].as_i64().unwrap_or(i32::MIN as i64) as i32,
                        l["max"].as_i64().unwrap_or(i32::MAX as i64) as i32,
                    ),
                };
                EnchantPredicate {
                    enchantments: Ids::parse(&e["enchantments"]),
                    min,
                    max,
                }
            })
            .collect();
        Self {
            items: Ids::parse(&v["items"]),
            enchantments,
        }
    }

    fn test(
        &self,
        tool: &Tool<'_>,
        item_tag: &dyn Fn(&str, &str) -> bool,
        enchant_tag: &dyn Fn(&str, &str) -> bool,
    ) -> bool {
        if tool.item.is_empty() || tool.item == "minecraft:air" {
            return false;
        }
        if !self.items.matches(tool.item, item_tag) {
            return false;
        }
        self.enchantments.iter().all(|p| {
            tool.enchantments
                .iter()
                .any(|(k, l)| p.enchantments.matches(k, enchant_tag) && *l >= p.min && *l <= p.max)
        })
    }
}

/// Data-loaded lookups used while evaluating conditions and functions.
struct Env<'a> {
    block_tag: &'a dyn Fn(&str, &str) -> bool,
    item_tag: &'a dyn Fn(&str, &str) -> bool,
    enchant_tag: &'a dyn Fn(&str, &str) -> bool,
    entity_tag: &'a dyn Fn(&str, &str) -> bool,
    damage_tag: &'a dyn Fn(&str, &str) -> bool,
    biome_tag: &'a dyn Fn(&str, &str) -> bool,
    tables: &'a LootTables,
}

/// `EntityPredicate`: the fields the vanilla tables use (`type`, `flags`, `equipment`).
/// A predicate with any other field never matches instead of matching too much.
#[derive(Clone, Debug)]
struct EntityPredicate {
    entity_type: Option<Ids>,
    on_fire: Option<bool>,
    is_baby: Option<bool>,
    mainhand: Option<ItemPredicate>,
    unsupported: bool,
}

impl EntityPredicate {
    fn parse(v: &Value) -> Self {
        let mut p = EntityPredicate {
            entity_type: None,
            on_fire: None,
            is_baby: None,
            mainhand: None,
            unsupported: false,
        };
        let Some(obj) = v.as_object() else {
            p.unsupported = !v.is_null();
            return p;
        };
        for (k, val) in obj {
            match k.as_str() {
                "type" => p.entity_type = Some(Ids::parse(val)),
                "flags" => match val.as_object() {
                    Some(f) => {
                        for (fk, fv) in f {
                            let slot = match fk.as_str() {
                                "is_on_fire" => &mut p.on_fire,
                                "is_baby" => &mut p.is_baby,
                                _ => {
                                    p.unsupported = true;
                                    continue;
                                }
                            };
                            match fv.as_bool() {
                                Some(b) => *slot = Some(b),
                                None => p.unsupported = true,
                            }
                        }
                    }
                    None => p.unsupported = true,
                },
                "equipment" => match val.as_object() {
                    Some(e) => {
                        for (ek, ev) in e {
                            match ek.as_str() {
                                "mainhand" => p.mainhand = Some(ItemPredicate::parse(ev)),
                                _ => p.unsupported = true,
                            }
                        }
                    }
                    None => p.unsupported = true,
                },
                _ => p.unsupported = true,
            }
        }
        p
    }

    fn matches(&self, entity: Option<&EntityCtx<'_>>, cx: &Context<'_>, env: &Env<'_>) -> bool {
        if self.unsupported {
            return false;
        }
        let Some(e) = entity else {
            return false;
        };
        if let Some(t) = &self.entity_type
            && (e.entity_type.is_empty() || !t.matches(e.entity_type, env.entity_tag))
        {
            return false;
        }
        if let Some(f) = self.on_fire
            && e.on_fire != f
        {
            return false;
        }
        if let Some(b) = self.is_baby
            && e.is_baby != b
        {
            return false;
        }
        if let Some(m) = &self.mainhand
            && !e
                .mainhand
                .is_some_and(|t| m.test(&t, cx.item_in_tag, env.enchant_tag))
        {
            return false;
        }
        true
    }
}

/// `DamageSourcePredicate`: `tags`, `direct_entity`, `source_entity`, `is_direct`.
#[derive(Clone, Debug)]
struct DamageSourcePredicate {
    tags: Vec<(String, bool)>,
    direct_entity: Option<EntityPredicate>,
    source_entity: Option<EntityPredicate>,
    is_direct: Option<bool>,
    unsupported: bool,
}

impl DamageSourcePredicate {
    fn parse(v: &Value) -> Self {
        let mut p = DamageSourcePredicate {
            tags: Vec::new(),
            direct_entity: None,
            source_entity: None,
            is_direct: None,
            unsupported: false,
        };
        let Some(obj) = v.as_object() else {
            p.unsupported = !v.is_null();
            return p;
        };
        for (k, val) in obj {
            match k.as_str() {
                "tags" => match val.as_array() {
                    Some(list) => {
                        for tag in list {
                            match (tag["id"].as_str(), tag["expected"].as_bool()) {
                                (Some(id), Some(expected)) => p.tags.push((id.to_owned(), expected)),
                                _ => p.unsupported = true,
                            }
                        }
                    }
                    None => p.unsupported = true,
                },
                "direct_entity" => p.direct_entity = Some(EntityPredicate::parse(val)),
                "source_entity" => p.source_entity = Some(EntityPredicate::parse(val)),
                "is_direct" => match val.as_bool() {
                    Some(b) => p.is_direct = Some(b),
                    None => p.unsupported = true,
                },
                _ => p.unsupported = true,
            }
        }
        p
    }

    fn matches(&self, ds: &DamageSourceCtx<'_>, cx: &Context<'_>, env: &Env<'_>) -> bool {
        if self.unsupported {
            return false;
        }
        if !self
            .tags
            .iter()
            .all(|(tag, expected)| (env.damage_tag)(ds.damage_type, tag) == *expected)
        {
            return false;
        }
        if let Some(d) = &self.direct_entity
            && !d.matches(ds.direct_entity.as_ref(), cx, env)
        {
            return false;
        }
        if let Some(s) = &self.source_entity
            && !s.matches(ds.source_entity.as_ref(), cx, env)
        {
            return false;
        }
        if let Some(expected) = self.is_direct
            && ds.is_direct != expected
        {
            return false;
        }
        true
    }
}

/// `LocationPredicate`: the fields the vanilla tables use (`biomes`, `block`).
#[derive(Clone, Debug)]
struct LocationPredicate {
    biomes: Option<Ids>,
    block: Option<(Ids, Vec<(String, String)>)>,
    unsupported: bool,
}

impl LocationPredicate {
    fn parse(v: &Value) -> Self {
        let mut p = LocationPredicate {
            biomes: None,
            block: None,
            unsupported: false,
        };
        let Some(obj) = v.as_object() else {
            p.unsupported = !v.is_null();
            return p;
        };
        for (k, val) in obj {
            match k.as_str() {
                "biomes" => p.biomes = Some(Ids::parse(val)),
                "block" => match val.as_object() {
                    Some(b) => {
                        let mut blocks = Ids::Any;
                        let mut state = Vec::new();
                        for (bk, bv) in b {
                            match bk.as_str() {
                                "blocks" => blocks = Ids::parse(bv),
                                "state" => state = props_of(bv),
                                // e.g. `nbt`, `components`: not modelled.
                                _ => p.unsupported = true,
                            }
                        }
                        p.block = Some((blocks, state));
                    }
                    None => p.unsupported = true,
                },
                // `position`, `structures`, `dimension`, `smokey`, `light`, `fluid`, `can_see_sky`.
                _ => p.unsupported = true,
            }
        }
        p
    }

    fn matches(&self, offset: [i32; 3], cx: &Context<'_>, env: &Env<'_>) -> bool {
        if self.unsupported {
            return false;
        }
        if let Some(biomes) = &self.biomes {
            let Some(biome) = cx.biome else {
                return false;
            };
            if !biomes.matches(biome, env.biome_tag) {
                return false;
            }
        }
        if let Some((blocks, state)) = &self.block {
            match (cx.block_at)(offset[0], offset[1], offset[2]) {
                Some((name, props)) => {
                    if !blocks.matches(&name, env.block_tag) {
                        return false;
                    }
                    if !state
                        .iter()
                        .all(|(k, v)| props.iter().any(|(pk, pv)| pk == k && pv == v))
                    {
                        return false;
                    }
                }
                None => return false,
            }
        }
        true
    }
}

/// Which entity of the loot context an `entity_properties` condition looks at.
#[derive(Clone, Copy, Debug)]
enum EntityTarget {
    This,
    Attacker,
    DirectAttacker,
}

#[derive(Clone, Debug)]
enum Condition {
    SurvivesExplosion,
    MatchTool(ItemPredicate),
    BlockState {
        block: String,
        props: Vec<(String, String)>,
    },
    Inverted(Box<Condition>),
    AnyOf(Vec<Condition>),
    AllOf(Vec<Condition>),
    RandomChance(Number),
    /// `random_chance_with_enchanted_bonus`: the killer's (`ATTACKING_ENTITY`) enchantment level
    /// picks the `enchanted_chance` `LevelBasedValue`; level 0 uses `unenchanted_chance`.
    RandomChanceWithEnchantedBonus {
        unenchanted: f32,
        enchantment: String,
        enchanted: LevelValue,
    },
    TableBonus {
        enchantment: String,
        chances: Vec<f32>,
    },
    Location {
        offset: [i32; 3],
        predicate: LocationPredicate,
    },
    /// `killed_by_player`: `LAST_DAMAGE_PLAYER` is present.
    KilledByPlayer,
    /// `entity_properties` of `this`, `attacker` or `direct_attacker`. Without a `predicate`
    /// the condition is just "the entity exists" (`LootItemEntityPropertyCondition`).
    EntityProperties {
        target: EntityTarget,
        predicate: Option<EntityPredicate>,
    },
    /// `damage_source_properties`.
    DamageSource {
        predicate: DamageSourcePredicate,
    },
    /// Unknown condition, or a predicate field this evaluator does not model.
    Never,
}

/// `LevelBasedValue` for `enchanted_chance` (linear and constant cover the shipped tables).
#[derive(Clone, Debug)]
enum LevelValue {
    Constant(f32),
    Linear { base: f32, per_level: f32 },
}

impl LevelValue {
    fn parse(v: &Value) -> Self {
        match v["type"].as_str() {
            Some("minecraft:linear") => LevelValue::Linear {
                base: v["base"].as_f64().unwrap_or(0.0) as f32,
                per_level: v["per_level_above_first"].as_f64().unwrap_or(0.0) as f32,
            },
            _ => LevelValue::Constant(v["value"].as_f64().or_else(|| v.as_f64()).unwrap_or(0.0) as f32),
        }
    }

    fn calculate(&self, level: i32) -> f32 {
        match *self {
            LevelValue::Constant(value) => value,
            LevelValue::Linear { base, per_level } => base + per_level * (level - 1) as f32,
        }
    }
}

fn props_of(v: &Value) -> Vec<(String, String)> {
    v.as_object()
        .into_iter()
        .flatten()
        .map(|(k, x)| {
            let s = match x {
                Value::String(s) => s.clone(),
                other => other.to_string(),
            };
            (k.clone(), s)
        })
        .collect()
}

impl Condition {
    fn parse(v: &Value) -> Condition {
        let list = |k: &str| {
            v[k].as_array()
                .into_iter()
                .flatten()
                .map(Condition::parse)
                .collect()
        };
        match v["condition"].as_str().unwrap_or("") {
            "minecraft:survives_explosion" => Condition::SurvivesExplosion,
            "minecraft:match_tool" => Condition::MatchTool(ItemPredicate::parse(&v["predicate"])),
            "minecraft:block_state_property" => Condition::BlockState {
                block: v["block"].as_str().unwrap_or("").to_owned(),
                props: props_of(&v["properties"]),
            },
            "minecraft:inverted" => Condition::Inverted(Box::new(Condition::parse(&v["term"]))),
            "minecraft:any_of" => Condition::AnyOf(list("terms")),
            "minecraft:all_of" => Condition::AllOf(list("terms")),
            "minecraft:random_chance" => Condition::RandomChance(Number::parse(&v["chance"])),
            "minecraft:random_chance_with_enchanted_bonus" => Condition::RandomChanceWithEnchantedBonus {
                unenchanted: v["unenchanted_chance"].as_f64().unwrap_or(0.0) as f32,
                enchantment: v["enchantment"].as_str().unwrap_or("").to_owned(),
                enchanted: LevelValue::parse(&v["enchanted_chance"]),
            },
            "minecraft:table_bonus" => Condition::TableBonus {
                enchantment: v["enchantment"].as_str().unwrap_or("").to_owned(),
                chances: v["chances"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|c| c.as_f64().map(|f| f as f32))
                    .collect(),
            },
            "minecraft:location_check" => Condition::Location {
                offset: [
                    v["offsetX"].as_i64().unwrap_or(0) as i32,
                    v["offsetY"].as_i64().unwrap_or(0) as i32,
                    v["offsetZ"].as_i64().unwrap_or(0) as i32,
                ],
                predicate: LocationPredicate::parse(&v["predicate"]),
            },
            "minecraft:killed_by_player" => Condition::KilledByPlayer,
            "minecraft:entity_properties" => {
                let target = match v["entity"].as_str() {
                    Some("this") => EntityTarget::This,
                    Some("attacker") => EntityTarget::Attacker,
                    Some("direct_attacker") => EntityTarget::DirectAttacker,
                    _ => return Condition::Never,
                };
                Condition::EntityProperties {
                    target,
                    predicate: v.get("predicate").map(EntityPredicate::parse),
                }
            }
            "minecraft:damage_source_properties" => Condition::DamageSource {
                predicate: DamageSourcePredicate::parse(&v["predicate"]),
            },
            _ => Condition::Never,
        }
    }

    fn test(&self, cx: &Context<'_>, r: &mut dyn Random, env: &Env<'_>) -> bool {
        match self {
            Condition::SurvivesExplosion => match cx.explosion_radius {
                Some(f) => r.next_float() <= 1.0 / f,
                None => true,
            },
            Condition::MatchTool(p) => cx
                .tool
                .is_some_and(|t| p.test(&t, cx.item_in_tag, env.enchant_tag)),
            Condition::BlockState { block, props } => cx.block.is_some_and(|b| {
                (block.is_empty() || b.name == block)
                    && props
                        .iter()
                        .all(|(k, v)| b.props.iter().any(|(bk, bv)| bk == k && bv == v))
            }),
            Condition::Inverted(c) => !c.test(cx, r, env),
            Condition::AnyOf(l) => l.iter().any(|c| c.test(cx, r, env)),
            Condition::AllOf(l) => l.iter().all(|c| c.test(cx, r, env)),
            Condition::RandomChance(n) => {
                let chance = n.float(r);
                r.next_float() < chance
            }
            Condition::RandomChanceWithEnchantedBonus {
                unenchanted,
                enchantment,
                enchanted,
            } => {
                let level = attacker_level(cx, enchantment);
                let chance = if level > 0 {
                    enchanted.calculate(level)
                } else {
                    *unenchanted
                };
                r.next_float() < chance
            }
            Condition::TableBonus { enchantment, chances } => {
                let level = cx.tool.map(|t| t.level(enchantment)).unwrap_or(0).max(0) as usize;
                let Some(&chance) = chances.get(level.min(chances.len().saturating_sub(1))) else {
                    return false;
                };
                r.next_float() < chance
            }
            Condition::Location { offset, predicate } => predicate.matches(*offset, cx, env),
            Condition::KilledByPlayer => cx.killed_by_player,
            Condition::EntityProperties { target, predicate } => match predicate {
                None => true,
                Some(predicate) => {
                    let entity = match target {
                        EntityTarget::This => cx.this_entity.as_ref(),
                        EntityTarget::Attacker => cx.attacker.as_ref(),
                        EntityTarget::DirectAttacker => cx.direct_attacker.as_ref(),
                    };
                    predicate.matches(entity, cx, env)
                }
            },
            Condition::DamageSource { predicate } => match &cx.damage_source {
                Some(ds) => predicate.matches(ds, cx, env),
                None => false,
            },
            Condition::Never => false,
        }
    }
}

/// `EnchantmentHelper.getEnchantmentLevel(enchantment, ATTACKING_ENTITY)`: the level on the
/// attacker's main hand. With no attacker supplied the tool stands in (callers that only
/// have a weapon/tool pass it as `tool`).
fn attacker_level(cx: &Context<'_>, enchantment: &str) -> i32 {
    match cx.attacker {
        Some(e) => e.mainhand.map_or(0, |t| t.level(enchantment)),
        None => cx.tool.map_or(0, |t| t.level(enchantment)),
    }
}

fn all(conds: &[Condition], cx: &Context<'_>, r: &mut dyn Random, env: &Env<'_>) -> bool {
    conds.iter().all(|c| c.test(cx, r, env))
}

// ------------------------------------------------------------ functions

#[derive(Clone, Debug)]
enum Formula {
    OreDrops,
    Uniform(i32),
    Binomial { extra: i32, probability: f32 },
}

#[derive(Clone, Debug)]
enum FunctionKind {
    SetCount {
        count: Number,
        add: bool,
    },
    ApplyBonus {
        enchantment: String,
        formula: Formula,
    },
    ExplosionDecay,
    LimitCount {
        min: Option<Number>,
        max: Option<Number>,
    },
    CopyComponents(Vec<String>),
    CopyState {
        props: Vec<String>,
    },
    SetDamage {
        damage: Number,
        add: bool,
    },
    SetPotion(String),
    EnchantedCountIncrease {
        enchantment: String,
        count: Number,
        limit: Option<i32>,
    },
    FurnaceSmelt,
    /// `enchant_randomly`: `options` is the enchantment holder set (absent = every enchantment).
    EnchantRandomly {
        options: Option<Ids>,
        only_compatible: bool,
    },
    /// `enchant_with_levels`.
    EnchantWithLevels {
        levels: Number,
        options: Option<Ids>,
    },
    /// `set_enchantments`: (enchantment id, level provider) in data order.
    SetEnchantments {
        enchantments: Vec<(String, Number)>,
        add: bool,
    },
    /// `set_name`: `None` when the component is outside the supported text subset.
    SetName {
        value: Option<LootText>,
        item_name: bool,
    },
    /// Parsed, not applied (needs world state or item components the drop model lacks).
    Skipped,
}

#[derive(Clone, Debug)]
struct Function {
    kind: FunctionKind,
    conditions: Vec<Condition>,
}

impl Function {
    fn parse(v: &Value) -> Function {
        let kind = match v["function"].as_str().unwrap_or("") {
            "minecraft:set_count" => FunctionKind::SetCount {
                count: Number::parse(&v["count"]),
                add: v["add"].as_bool().unwrap_or(false),
            },
            "minecraft:apply_bonus" => {
                let p = &v["parameters"];
                FunctionKind::ApplyBonus {
                    enchantment: v["enchantment"].as_str().unwrap_or("").to_owned(),
                    formula: match v["formula"].as_str().unwrap_or("") {
                        "minecraft:uniform_bonus_count" => {
                            Formula::Uniform(p["bonusMultiplier"].as_i64().unwrap_or(1) as i32)
                        }
                        "minecraft:binomial_with_bonus_count" => Formula::Binomial {
                            extra: p["extra"].as_i64().unwrap_or(0) as i32,
                            probability: p["probability"].as_f64().unwrap_or(0.0) as f32,
                        },
                        _ => Formula::OreDrops,
                    },
                }
            }
            "minecraft:explosion_decay" => FunctionKind::ExplosionDecay,
            "minecraft:limit_count" => {
                let l = &v["limit"];
                let opt = |k: &str| l.get(k).map(Number::parse);
                match l {
                    Value::Number(_) => FunctionKind::LimitCount {
                        min: Some(Number::parse(l)),
                        max: Some(Number::parse(l)),
                    },
                    _ => FunctionKind::LimitCount {
                        min: opt("min"),
                        max: opt("max"),
                    },
                }
            }
            "minecraft:copy_components" => FunctionKind::CopyComponents(
                v["include"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|x| x.as_str().map(str::to_owned))
                    .collect(),
            ),
            "minecraft:copy_state" => FunctionKind::CopyState {
                props: v["properties"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|x| x.as_str().map(str::to_owned))
                    .collect(),
            },
            "minecraft:set_damage" => FunctionKind::SetDamage {
                damage: Number::parse(&v["damage"]),
                add: v["add"].as_bool().unwrap_or(false),
            },
            "minecraft:set_potion" => FunctionKind::SetPotion(v["id"].as_str().unwrap_or("").to_owned()),
            "minecraft:enchanted_count_increase" => FunctionKind::EnchantedCountIncrease {
                enchantment: v["enchantment"].as_str().unwrap_or("").to_owned(),
                count: Number::parse(&v["count"]),
                limit: v.get("limit").and_then(|l| l.as_i64()).map(|n| n as i32),
            },
            "minecraft:furnace_smelt" => FunctionKind::FurnaceSmelt,
            "minecraft:enchant_randomly" => FunctionKind::EnchantRandomly {
                options: v.get("options").map(Ids::parse),
                only_compatible: v["only_compatible"].as_bool().unwrap_or(true),
            },
            "minecraft:enchant_with_levels" => FunctionKind::EnchantWithLevels {
                levels: Number::parse(&v["levels"]),
                options: v.get("options").map(Ids::parse),
            },
            "minecraft:set_enchantments" => FunctionKind::SetEnchantments {
                enchantments: v["enchantments"]
                    .as_object()
                    .into_iter()
                    .flatten()
                    .map(|(k, val)| (k.clone(), Number::parse(val)))
                    .collect(),
                add: v["add"].as_bool().unwrap_or(false),
            },
            "minecraft:set_name" => FunctionKind::SetName {
                value: LootText::parse(&v["name"]),
                item_name: v["target"].as_str() == Some("item_name"),
            },
            _ => FunctionKind::Skipped,
        };
        Function {
            kind,
            conditions: v["conditions"]
                .as_array()
                .into_iter()
                .flatten()
                .map(Condition::parse)
                .collect(),
        }
    }

    fn apply(&self, d: &mut Drop, cx: &Context<'_>, r: &mut dyn Random, env: &Env<'_>) {
        if !all(&self.conditions, cx, r, env) {
            return;
        }
        match &self.kind {
            FunctionKind::SetCount { count, add } => {
                let base = if *add { d.count } else { 0 };
                d.count = base + count.int(r);
            }
            FunctionKind::ApplyBonus { enchantment, formula } => {
                let level = cx.tool.map(|t| t.level(enchantment)).unwrap_or(0);
                d.count = match *formula {
                    Formula::OreDrops => {
                        if level > 0 {
                            let i = (r.next_int(level + 2) - 1).max(0);
                            d.count * (i + 1)
                        } else {
                            d.count
                        }
                    }
                    Formula::Uniform(m) => d.count + r.next_int(m * level + 1),
                    Formula::Binomial { extra, probability } => {
                        d.count
                            + (0..level + extra)
                                .filter(|_| r.next_float() < probability)
                                .count() as i32
                    }
                };
            }
            FunctionKind::ExplosionDecay => {
                if let Some(radius) = cx.explosion_radius {
                    let f = 1.0 / radius;
                    d.count = (0..d.count).filter(|_| r.next_float() <= f).count() as i32;
                }
            }
            FunctionKind::LimitCount { min, max } => {
                if let Some(m) = min {
                    d.count = d.count.max(m.int(r));
                }
                if let Some(m) = max {
                    d.count = d.count.min(m.int(r));
                }
            }
            FunctionKind::CopyComponents(c) => d.copy_components.extend(c.iter().cloned()),
            FunctionKind::CopyState { props } => {
                // `CopyBlockState.run` copies every listed property the broken state has,
                // independent of the `block` field the data uses to resolve property handles.
                if let Some(b) = cx.block {
                    for p in props {
                        if let Some((k, v)) = b.props.iter().find(|(k, _)| k == p) {
                            d.copy_state.push((k.clone(), v.clone()));
                        }
                    }
                }
            }
            FunctionKind::SetDamage { damage, add } => {
                let v = damage.float(r);
                let base = if *add { d.damage.unwrap_or(1.0) } else { 0.0 };
                d.damage = Some((base + v).clamp(0.0, 1.0));
            }
            FunctionKind::SetPotion(p) => d.potion = Some(p.clone()),
            FunctionKind::EnchantedCountIncrease {
                enchantment,
                count,
                limit,
            } => {
                let level = attacker_level(cx, enchantment);
                if level > 0 {
                    let add = (level as f32 * count.float(r)).round() as i32;
                    d.count += add;
                    if let Some(lim) = limit
                        && *lim > 0
                    {
                        d.count = d.count.min(*lim);
                    }
                }
            }
            FunctionKind::FurnaceSmelt => {
                // `SmeltItemFunction.run`: the smelting recipe result keeps the stack's
                // count; without a recipe the stack stays as it is.
                if d.item.is_empty() {
                    return;
                }
                if let Some(result) = env.tables.smelting.get(&d.item).cloned() {
                    d.item = result;
                    d.copy_components.clear();
                    d.copy_state.clear();
                    d.damage = None;
                    d.potion = None;
                    d.enchantments.clear();
                    d.custom_name = None;
                    d.item_name = None;
                }
            }
            FunctionKind::EnchantRandomly {
                options,
                only_compatible,
            } => {
                // `EnchantRandomlyFunction.run`: books skip the compatibility test; the
                // enchantment is picked from `options` (or every enchantment) with one
                // `nextInt`, then its level with `Mth.nextInt(1, max_level)`.
                if d.item.is_empty() {
                    return;
                }
                let target_is_book = d.item == "minecraft:book";
                let check_compatibility = !target_is_book && *only_compatible;
                let candidates: Vec<&EnchantmentDef> = match options {
                    Some(ids) => enchant_options(env, ids),
                    None => env.tables.enchantments.iter().collect(),
                };
                let compatible: Vec<&EnchantmentDef> = candidates
                    .into_iter()
                    .filter(|e| !check_compatibility || e.is_supported(&d.item, env.item_tag))
                    .collect();
                if compatible.is_empty() {
                    return;
                }
                let pick = compatible[r.next_int(compatible.len() as i32) as usize];
                let level = next_int_inclusive(r, 1, pick.max_level);
                if target_is_book {
                    d.item = "minecraft:enchanted_book".to_owned();
                }
                upgrade_enchantment(&mut d.enchantments, &pick.id, level);
            }
            FunctionKind::EnchantWithLevels { levels, options } => {
                // `EnchantmentHelper.enchantItem`: the levels provider is drawn first, then
                // `selectEnchantment` (no draws without the `enchantable` component).
                let base_cost = levels.int(r);
                let Some(&enchantability) = env.tables.enchantable.get(&d.item) else {
                    return;
                };
                let is_book = d.item == "minecraft:book";
                let extra = 1 + r.next_int(enchantability / 4 + 1) + r.next_int(enchantability / 4 + 1);
                let mut cost = base_cost + extra;
                let span = (r.next_float() + r.next_float() - 1.0) * 0.15;
                let scaled = cost as f32 + cost as f32 * span;
                // `Math.round(float)`: floor(x + 0.5), then clamped to 1..=MAX_VALUE.
                cost = ((scaled + 0.5).floor() as i32).clamp(1, i32::MAX);
                let source: Vec<&EnchantmentDef> = match options {
                    Some(ids) => enchant_options(env, ids),
                    None => env.tables.enchantments.iter().collect(),
                };
                let mut available: Vec<(&EnchantmentDef, i32)> = Vec::new();
                for e in source {
                    if !(is_book || e.is_primary(&d.item, env.item_tag)) {
                        continue;
                    }
                    for level in (1..=e.max_level).rev() {
                        if cost >= e.min_cost(level) && cost <= e.max_cost(level) {
                            available.push((e, level));
                            break;
                        }
                    }
                }
                let mut chosen: Vec<(&EnchantmentDef, i32)> = Vec::new();
                if !available.is_empty() {
                    if let Some(pick) = weighted_pick(r, &available) {
                        chosen.push(pick);
                    }
                    while r.next_int(50) <= cost {
                        if let Some(&(last, _)) = chosen.last() {
                            available.retain(|(e, _)| are_compatible(last, e, env.enchant_tag));
                        }
                        if available.is_empty() {
                            break;
                        }
                        if let Some(pick) = weighted_pick(r, &available) {
                            chosen.push(pick);
                        }
                        cost /= 2;
                    }
                }
                // `enchantItem` turns a book into an enchanted book even with no pick.
                if is_book {
                    d.item = "minecraft:enchanted_book".to_owned();
                }
                for (e, level) in chosen {
                    upgrade_enchantment(&mut d.enchantments, &e.id, level);
                }
            }
            FunctionKind::SetEnchantments { enchantments, add } => {
                // `SetEnchantmentsFunction.run`: clamp to 0..=255; 0 removes the enchantment.
                if d.item.is_empty() {
                    return;
                }
                if d.item == "minecraft:book" {
                    d.item = "minecraft:enchanted_book".to_owned();
                }
                for (id, provider) in enchantments {
                    let raw = provider.int(r);
                    let level = if *add {
                        let cur = d
                            .enchantments
                            .iter()
                            .find(|(k, _)| k == id)
                            .map(|(_, l)| *l)
                            .unwrap_or(0);
                        (cur + raw).clamp(0, 255)
                    } else {
                        raw.clamp(0, 255)
                    };
                    set_enchantment(&mut d.enchantments, id, level);
                }
            }
            FunctionKind::SetName { value, item_name } => {
                if d.item.is_empty() {
                    return;
                }
                if let Some(value) = value {
                    if *item_name {
                        d.item_name = Some(value.clone());
                    } else {
                        d.custom_name = Some(value.clone());
                    }
                }
            }
            FunctionKind::Skipped => {}
        }
    }
}

/// `Mth.nextInt(random, min, max)`: no random call when `min >= max`.
fn next_int_inclusive(r: &mut dyn Random, min: i32, max: i32) -> i32 {
    if min >= max {
        min
    } else {
        r.next_int(max - min + 1) + min
    }
}

/// Enchantments of an `options` holder set (list, tag or every enchantment), in order.
fn enchant_options<'t>(env: &'t Env<'_>, ids: &Ids) -> Vec<&'t EnchantmentDef> {
    match ids {
        Ids::List(l) => l.iter().filter_map(|id| env.tables.enchantment(id)).collect(),
        Ids::Tag(t) => env
            .tables
            .enchant_order
            .get(t)
            .into_iter()
            .flatten()
            .filter_map(|id| env.tables.enchantment(id))
            .collect(),
        Ids::Any => env.tables.enchantments.iter().collect(),
    }
}

/// `Enchantment.areCompatible`: different enchantments not in each other's `exclusive_set`.
fn are_compatible(a: &EnchantmentDef, b: &EnchantmentDef, enchant_tag: &dyn Fn(&str, &str) -> bool) -> bool {
    a.id != b.id
        && !a.exclusive_set.matches(&b.id, enchant_tag)
        && !b.exclusive_set.matches(&a.id, enchant_tag)
}

/// `WeightedRandom.getRandomItem`: one `nextInt(total weight)`, in list order.
fn weighted_pick<'t>(
    r: &mut dyn Random,
    list: &[(&'t EnchantmentDef, i32)],
) -> Option<(&'t EnchantmentDef, i32)> {
    let total: i32 = list.iter().map(|(e, _)| e.weight).sum();
    if total == 0 {
        return None;
    }
    let mut n = r.next_int(total);
    for &(e, level) in list {
        n -= e.weight;
        if n < 0 {
            return Some((e, level));
        }
    }
    None
}

/// `ItemEnchantments.Mutable.upgrade`: keeps the higher level (`ItemStack.enchant`).
fn upgrade_enchantment(list: &mut Vec<(String, i32)>, id: &str, level: i32) {
    if level <= 0 {
        return;
    }
    let level = level.min(255);
    match list.iter_mut().find(|(k, _)| k == id) {
        Some((_, l)) => *l = (*l).max(level),
        None => list.push((id.to_owned(), level)),
    }
}

/// `ItemEnchantments.Mutable.set`: level 0 removes the enchantment.
fn set_enchantment(list: &mut Vec<(String, i32)>, id: &str, level: i32) {
    if level <= 0 {
        list.retain(|(k, _)| k != id);
    } else if let Some((_, l)) = list.iter_mut().find(|(k, _)| k == id) {
        *l = level.min(255);
    } else {
        list.push((id.to_owned(), level.min(255)));
    }
}

fn apply_all(fs: &[Function], d: &mut Drop, cx: &Context<'_>, r: &mut dyn Random, env: &Env<'_>) {
    for f in fs {
        f.apply(d, cx, r, env);
    }
}

// ------------------------------------------------------------ entries, pools, tables

#[derive(Clone, Debug)]
enum EntryKind {
    Item(String),
    /// `minecraft:tag`: `expand` yields one weight-1 entry per tag item; otherwise the
    /// single entry produces every item in the tag.
    Tag {
        name: String,
        expand: bool,
    },
    Empty,
    Dynamic(String),
    Table(String),
    Alternatives(Vec<Entry>),
    Group(Vec<Entry>),
    Sequence(Vec<Entry>),
}

#[derive(Clone, Debug)]
struct Entry {
    kind: EntryKind,
    weight: i32,
    conditions: Vec<Condition>,
    functions: Vec<Function>,
}

impl Entry {
    fn parse(v: &Value) -> Entry {
        let children = || {
            v["children"]
                .as_array()
                .into_iter()
                .flatten()
                .map(Entry::parse)
                .collect()
        };
        let name = || v["name"].as_str().unwrap_or("").to_owned();
        let kind = match v["type"].as_str().unwrap_or("") {
            "minecraft:item" => EntryKind::Item(name()),
            "minecraft:tag" => EntryKind::Tag {
                name: name(),
                expand: v["expand"].as_bool().unwrap_or(false),
            },
            "minecraft:dynamic" => EntryKind::Dynamic(name()),
            "minecraft:loot_table" => {
                EntryKind::Table(v["value"].as_str().map(str::to_owned).unwrap_or_else(name))
            }
            "minecraft:alternatives" => EntryKind::Alternatives(children()),
            "minecraft:group" => EntryKind::Group(children()),
            "minecraft:sequence" => EntryKind::Sequence(children()),
            _ => EntryKind::Empty,
        };
        Entry {
            kind,
            weight: v["weight"].as_i64().unwrap_or(1) as i32,
            conditions: v["conditions"]
                .as_array()
                .into_iter()
                .flatten()
                .map(Condition::parse)
                .collect(),
            functions: v["functions"]
                .as_array()
                .into_iter()
                .flatten()
                .map(Function::parse)
                .collect(),
        }
    }

    /// `LootPoolEntryContainer.expand`: the singleton entries this one offers.
    fn expand<'e>(
        &'e self,
        tables: &'e LootTables,
        env: &Env<'_>,
        cx: &Context<'_>,
        r: &mut dyn Random,
        out: &mut Vec<Candidate<'e>>,
    ) -> bool {
        if !all(&self.conditions, cx, r, env) {
            return false;
        }
        match &self.kind {
            EntryKind::Alternatives(c) => c.iter().any(|e| e.expand(tables, env, cx, r, out)),
            EntryKind::Group(c) => {
                let mut any = false;
                for e in c {
                    any |= e.expand(tables, env, cx, r, out);
                }
                any
            }
            EntryKind::Sequence(c) => c.iter().all(|e| e.expand(tables, env, cx, r, out)),
            EntryKind::Tag { name, expand: true } => {
                // `TagEntry.expandTag`: each tag item becomes a weight-1 entry with no
                // functions of its own (the parent's conditions ran above).
                for item in tables.tag_items(name) {
                    out.push(Candidate::TagItem(item));
                }
                true
            }
            _ => {
                out.push(Candidate::Entry(self));
                true
            }
        }
    }
}

/// A selectable pool entry: a normal entry or one item expanded from a `tag` entry.
#[derive(Clone, Copy)]
enum Candidate<'e> {
    Entry(&'e Entry),
    TagItem(&'e str),
}

impl Candidate<'_> {
    fn weight(self) -> i32 {
        match self {
            Candidate::Entry(e) => e.weight,
            Candidate::TagItem(_) => 1,
        }
    }
}

#[derive(Clone, Debug)]
struct Pool {
    rolls: Number,
    entries: Vec<Entry>,
    conditions: Vec<Condition>,
    functions: Vec<Function>,
}

#[derive(Clone, Debug)]
pub struct LootTable {
    pools: Vec<Pool>,
    functions: Vec<Function>,
}

fn functions_of(v: &Value) -> Vec<Function> {
    v["functions"]
        .as_array()
        .into_iter()
        .flatten()
        .map(Function::parse)
        .collect()
}

impl LootTable {
    pub fn parse(v: &Value) -> LootTable {
        let pools = v["pools"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|p| Pool {
                rolls: Number::parse(&p["rolls"]),
                entries: p["entries"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(Entry::parse)
                    .collect(),
                conditions: p["conditions"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(Condition::parse)
                    .collect(),
                functions: functions_of(p),
            })
            .collect();
        LootTable {
            pools,
            functions: functions_of(v),
        }
    }
}

/// One enchantment definition (`data/minecraft/enchantment/*.json`) as `Enchantment` and
/// `EnchantmentDefinition` expose it to the loot functions.
#[derive(Clone, Debug)]
struct EnchantmentDef {
    id: String,
    max_level: i32,
    weight: i32,
    min_base: i32,
    min_per_level: i32,
    max_base: i32,
    max_per_level: i32,
    supported_items: Ids,
    /// `None` = no `primary_items` in the JSON (`Optional.empty()` of `EnchantmentDefinition`).
    primary_items: Option<Ids>,
    exclusive_set: Ids,
}

impl EnchantmentDef {
    fn parse(id: String, v: &Value) -> Self {
        let cost = |k: &str| {
            let c = &v[k];
            (
                c["base"].as_i64().unwrap_or(0) as i32,
                c["per_level_above_first"].as_i64().unwrap_or(0) as i32,
            )
        };
        let (min_base, min_per_level) = cost("min_cost");
        let (max_base, max_per_level) = cost("max_cost");
        EnchantmentDef {
            id,
            max_level: v["max_level"].as_i64().unwrap_or(1) as i32,
            weight: v["weight"].as_i64().unwrap_or(1) as i32,
            min_base,
            min_per_level,
            max_base,
            max_per_level,
            supported_items: Ids::parse(&v["supported_items"]),
            primary_items: v.get("primary_items").map(Ids::parse),
            exclusive_set: match v.get("exclusive_set") {
                Some(e) => Ids::parse(e),
                // `HolderSet.direct()`: the empty set, so nothing is exclusive.
                None => Ids::List(Vec::new()),
            },
        }
    }

    /// `Enchantment.isSupportedItem`.
    fn is_supported(&self, item: &str, item_tag: &dyn Fn(&str, &str) -> bool) -> bool {
        self.supported_items.matches(item, item_tag)
    }

    /// `Enchantment.isPrimaryItem`: supported, and in `primary_items` when one is defined.
    fn is_primary(&self, item: &str, item_tag: &dyn Fn(&str, &str) -> bool) -> bool {
        self.is_supported(item, item_tag)
            && match &self.primary_items {
                Some(p) => p.matches(item, item_tag),
                None => true,
            }
    }

    /// `Enchantment.getMinCost`.
    fn min_cost(&self, level: i32) -> i32 {
        self.min_base + self.min_per_level * (level - 1)
    }

    /// `Enchantment.getMaxCost`.
    fn max_cost(&self, level: i32) -> i32 {
        self.max_base + self.max_per_level * (level - 1)
    }
}

/// Every loot table, by id (`minecraft:blocks/stone`).
#[derive(Default)]
pub struct LootTables {
    tables: HashMap<String, LootTable>,
    /// Block id -> its table id (`Block.getLootTable`).
    blocks: HashMap<String, String>,
    block_tags: HashMap<String, HashSet<String>>,
    item_tags: HashMap<String, HashSet<String>>,
    enchant_tags: HashMap<String, HashSet<String>>,
    /// Enchantment tag contents in tag order (list order, nested tags expanded in place), for
    /// the enchantment holder sets that pick with one random call.
    enchant_order: HashMap<String, Vec<String>>,
    entity_tags: HashMap<String, HashSet<String>>,
    damage_tags: HashMap<String, HashSet<String>>,
    biome_tags: HashMap<String, HashSet<String>>,
    /// All enchantments, sorted by id (the vanilla registry order depends on file load order).
    enchantments: Vec<EnchantmentDef>,
    enchantment_index: HashMap<String, usize>,
    /// `minecraft:enchantable` component value per item (`reports/items.json`).
    enchantable: HashMap<String, i32>,
    /// Smelting ingredient item id -> result item id (`SmeltingRecipe`).
    smelting: HashMap<String, String>,
}

/// Tag contents with their order kept (nested `#tag` entries expanded in place, duplicates
/// dropped keeping the first occurrence).
fn load_tags_ordered(dir: &Path) -> Result<HashMap<String, Vec<String>>, LootError> {
    let mut raw: HashMap<String, Vec<String>> = HashMap::new();
    if dir.is_dir() {
        let mut stack = vec![dir.to_path_buf()];
        while let Some(cur) = stack.pop() {
            let rd = std::fs::read_dir(&cur).map_err(|e| LootError(format!("{}: {e}", cur.display())))?;
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                    continue;
                }
                if p.extension().and_then(|x| x.to_str()) != Some("json") {
                    continue;
                }
                let rel = p.strip_prefix(dir).map_err(|e| LootError(e.to_string()))?;
                let id = format!(
                    "minecraft:{}",
                    rel.with_extension("").to_string_lossy().replace('\\', "/")
                );
                let text =
                    std::fs::read_to_string(&p).map_err(|e| LootError(format!("{}: {e}", p.display())))?;
                let v: Value =
                    serde_json::from_str(&text).map_err(|e| LootError(format!("{}: {e}", p.display())))?;
                let mut entries = Vec::new();
                for item in v["values"].as_array().into_iter().flatten() {
                    if let Some(s) = item.as_str() {
                        entries.push(s.to_owned());
                    } else if let Some(s) = item["id"].as_str() {
                        entries.push(s.to_owned());
                    }
                }
                raw.insert(id, entries);
            }
        }
    }
    fn resolve(
        id: &str,
        raw: &HashMap<String, Vec<String>>,
        cache: &mut HashMap<String, Vec<String>>,
        visiting: &mut HashSet<String>,
    ) -> Vec<String> {
        if let Some(done) = cache.get(id) {
            return done.clone();
        }
        if !visiting.insert(id.to_owned()) {
            return Vec::new();
        }
        let mut out: Vec<String> = Vec::new();
        if let Some(vals) = raw.get(id) {
            for val in vals {
                if let Some(nested) = val.strip_prefix('#') {
                    for item in resolve(nested, raw, cache, visiting) {
                        if !out.contains(&item) {
                            out.push(item);
                        }
                    }
                } else if !out.contains(val) {
                    out.push(val.clone());
                }
            }
        }
        visiting.remove(id);
        cache.insert(id.to_owned(), out.clone());
        out
    }
    let mut cache = HashMap::new();
    let mut visiting = HashSet::new();
    for id in raw.keys() {
        resolve(id, &raw, &mut cache, &mut visiting);
    }
    Ok(cache)
}

fn load_tags(dir: &Path) -> Result<HashMap<String, HashSet<String>>, LootError> {
    Ok(load_tags_ordered(dir)?
        .into_iter()
        .map(|(k, v)| (k, v.into_iter().collect()))
        .collect())
}

fn load_enchantments(dir: &Path) -> Result<(Vec<EnchantmentDef>, HashMap<String, usize>), LootError> {
    let mut list: Vec<EnchantmentDef> = Vec::new();
    if dir.is_dir() {
        let mut stack = vec![dir.to_path_buf()];
        while let Some(cur) = stack.pop() {
            let rd = std::fs::read_dir(&cur).map_err(|e| LootError(format!("{}: {e}", cur.display())))?;
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                    continue;
                }
                if p.extension().and_then(|x| x.to_str()) != Some("json") {
                    continue;
                }
                let rel = p.strip_prefix(dir).map_err(|e| LootError(e.to_string()))?;
                let id = format!(
                    "minecraft:{}",
                    rel.with_extension("").to_string_lossy().replace('\\', "/")
                );
                let text =
                    std::fs::read_to_string(&p).map_err(|e| LootError(format!("{}: {e}", p.display())))?;
                let v: Value =
                    serde_json::from_str(&text).map_err(|e| LootError(format!("{}: {e}", p.display())))?;
                list.push(EnchantmentDef::parse(id, &v));
            }
        }
    }
    list.sort_by(|a, b| a.id.cmp(&b.id));
    let index = list.iter().enumerate().map(|(i, e)| (e.id.clone(), i)).collect();
    Ok((list, index))
}

/// Items with a `minecraft:enchantable` component and its value (`reports/items.json`).
fn load_enchantable(path: &Path) -> Result<HashMap<String, i32>, LootError> {
    let text = std::fs::read_to_string(path).map_err(|e| LootError(format!("{}: {e}", path.display())))?;
    let v: Value = serde_json::from_str(&text).map_err(|e| LootError(format!("{}: {e}", path.display())))?;
    let mut out = HashMap::new();
    for (item, def) in v.as_object().into_iter().flatten() {
        if let Some(n) = def["components"]["minecraft:enchantable"]["value"].as_i64() {
            out.insert(item.clone(), n as i32);
        }
    }
    Ok(out)
}

/// Smelting ingredient item id -> result item id (`data/minecraft/recipe/*.json`).
fn load_smelting(
    dir: &Path,
    item_tags: &HashMap<String, HashSet<String>>,
) -> Result<HashMap<String, String>, LootError> {
    let mut out: HashMap<String, String> = HashMap::new();
    if !dir.is_dir() {
        return Ok(out);
    }
    let mut files: Vec<PathBuf> = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(cur) = stack.pop() {
        let rd = std::fs::read_dir(&cur).map_err(|e| LootError(format!("{}: {e}", cur.display())))?;
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().and_then(|x| x.to_str()) == Some("json") {
                files.push(p);
            }
        }
    }
    // The recipe map is looked up by ingredient; a fixed file order keeps overlaps deterministic.
    files.sort();
    for p in files {
        let text = std::fs::read_to_string(&p).map_err(|e| LootError(format!("{}: {e}", p.display())))?;
        let v: Value = serde_json::from_str(&text).map_err(|e| LootError(format!("{}: {e}", p.display())))?;
        if v["type"].as_str() != Some("minecraft:smelting") {
            continue;
        }
        let result = v["result"]["id"]
            .as_str()
            .or_else(|| v["result"].as_str())
            .unwrap_or("");
        if result.is_empty() {
            continue;
        }
        let mut ingredients: Vec<String> = Vec::new();
        let ing = &v["ingredient"];
        match ing {
            Value::String(s) => ingredients.push(s.clone()),
            Value::Array(a) => {
                for x in a {
                    if let Some(s) = x.as_str() {
                        ingredients.push(s.to_owned());
                    } else if let Some(s) = x["item"].as_str().or_else(|| x["id"].as_str()) {
                        ingredients.push(s.to_owned());
                    } else if let Some(tag) = x["tag"].as_str() {
                        ingredients.push(format!("#{tag}"));
                    }
                }
            }
            Value::Object(_) => {
                if let Some(s) = ing["item"].as_str().or_else(|| ing["id"].as_str()) {
                    ingredients.push(s.to_owned());
                } else if let Some(tag) = ing["tag"].as_str() {
                    ingredients.push(format!("#{tag}"));
                }
            }
            _ => {}
        }
        for ingredient in ingredients {
            if let Some(tag) = ingredient.strip_prefix('#') {
                if let Some(items) = item_tags.get(tag) {
                    for item in items {
                        out.entry(item.clone()).or_insert_with(|| result.to_owned());
                    }
                }
            } else {
                out.entry(ingredient).or_insert_with(|| result.to_owned());
            }
        }
    }
    Ok(out)
}

impl LootTables {
    /// Reads the reference version's loot tables, the block table ids and the data the conditions
    /// and functions need (tags, enchantments, item components, smelting recipes).
    pub fn load(data_dir: &Path) -> Result<Self, LootError> {
        let base = mc_data::reference_dir(data_dir);
        let predicates =
            mc_data::datapack::Predicates::load(data_dir).map_err(|e| LootError(e.to_string()))?;
        let root = base.join("data/minecraft/loot_table");
        let item_tags = load_tags(&base.join("data/minecraft/tags/item"))?;
        let enchant_order = load_tags_ordered(&base.join("data/minecraft/tags/enchantment"))?;
        let (enchantments, enchantment_index) = load_enchantments(&base.join("data/minecraft/enchantment"))?;
        let mut t = LootTables {
            block_tags: load_tags(&base.join("data/minecraft/tags/block"))?,
            enchant_tags: enchant_order
                .iter()
                .map(|(k, v)| (k.clone(), v.iter().cloned().collect()))
                .collect(),
            enchant_order,
            entity_tags: load_tags(&base.join("data/minecraft/tags/entity_type"))?,
            damage_tags: load_tags(&base.join("data/minecraft/tags/damage_type"))?,
            biome_tags: load_tags(&base.join("data/minecraft/tags/worldgen/biome"))?,
            enchantments,
            enchantment_index,
            enchantable: load_enchantable(&mc_data::reference_report(data_dir, "items.json"))?,
            smelting: load_smelting(&base.join("data/minecraft/recipe"), &item_tags)?,
            item_tags,
            ..Default::default()
        };
        let mut stack = vec![root.clone()];
        while let Some(dir) = stack.pop() {
            let rd = std::fs::read_dir(&dir).map_err(|e| LootError(format!("{}: {e}", dir.display())))?;
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                    continue;
                }
                if p.extension().and_then(|x| x.to_str()) != Some("json") {
                    continue;
                }
                let rel = p.strip_prefix(&root).map_err(|e| LootError(e.to_string()))?;
                let id = format!(
                    "minecraft:{}",
                    rel.with_extension("").to_string_lossy().replace('\\', "/")
                );
                let text =
                    std::fs::read_to_string(&p).map_err(|e| LootError(format!("{}: {e}", p.display())))?;
                let mut v: Value =
                    serde_json::from_str(&text).map_err(|e| LootError(format!("{}: {e}", p.display())))?;
                predicates.loot_table(&mut v);
                t.tables.insert(id, LootTable::parse(&v));
            }
        }
        let ids = base.join("extracted/block_loot.json");
        let v: Value = serde_json::from_str(
            &std::fs::read_to_string(&ids).map_err(|e| LootError(format!("{}: {e}", ids.display())))?,
        )
        .map_err(|e| LootError(e.to_string()))?;
        for (b, id) in v["loot_tables"].as_object().into_iter().flatten() {
            if let Some(id) = id.as_str() {
                t.blocks.insert(b.clone(), id.to_owned());
            }
        }
        Ok(t)
    }

    fn enchantment(&self, id: &str) -> Option<&EnchantmentDef> {
        self.enchantment_index.get(id).map(|&i| &self.enchantments[i])
    }

    pub fn len(&self) -> usize {
        self.tables.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tables.is_empty()
    }

    pub fn get(&self, id: &str) -> Option<&LootTable> {
        self.tables.get(id)
    }

    /// The table a block drops from, if any.
    pub fn block_table(&self, block: &str) -> Option<&LootTable> {
        self.blocks.get(block).and_then(|id| self.tables.get(id))
    }

    /// Items of an item tag, sorted so expansion order is deterministic (`TagEntry`).
    fn tag_items<'a>(&'a self, tag: &str) -> Vec<&'a str> {
        let mut items: Vec<&str> = self
            .item_tags
            .get(tag)
            .into_iter()
            .flatten()
            .map(String::as_str)
            .collect();
        items.sort_unstable();
        items
    }

    /// `LootTable.getRandomItems` (stacks not yet split to their max size).
    pub fn roll(&self, table: &LootTable, cx: &Context<'_>, r: &mut dyn Random) -> Vec<Drop> {
        let mut out = Vec::new();
        self.roll_into(table, cx, r, &mut out, 0);
        out
    }

    fn roll_into<'e>(
        &'e self,
        table: &'e LootTable,
        cx: &Context<'_>,
        r: &mut dyn Random,
        out: &mut Vec<Drop>,
        depth: u32,
    ) {
        if depth > 8 {
            return;
        }
        let block_tag = |block: &str, tag: &str| self.block_tags.get(tag).is_some_and(|s| s.contains(block));
        let item_tag = |item: &str, tag: &str| self.item_tags.get(tag).is_some_and(|s| s.contains(item));
        let enchant_tag =
            |ench: &str, tag: &str| self.enchant_tags.get(tag).is_some_and(|s| s.contains(ench));
        let entity_tag =
            |entity: &str, tag: &str| self.entity_tags.get(tag).is_some_and(|s| s.contains(entity));
        let damage_tag =
            |damage: &str, tag: &str| self.damage_tags.get(tag).is_some_and(|s| s.contains(damage));
        let biome_tag = |biome: &str, tag: &str| self.biome_tags.get(tag).is_some_and(|s| s.contains(biome));
        let env = Env {
            block_tag: &block_tag,
            item_tag: &item_tag,
            enchant_tag: &enchant_tag,
            entity_tag: &entity_tag,
            damage_tag: &damage_tag,
            biome_tag: &biome_tag,
            tables: self,
        };
        for pool in &table.pools {
            if !all(&pool.conditions, cx, r, &env) {
                continue;
            }
            let rolls = pool.rolls.int(r);
            for _ in 0..rolls {
                let mut chosen: Vec<Candidate<'e>> = Vec::new();
                for e in &pool.entries {
                    e.expand(self, &env, cx, r, &mut chosen);
                }
                chosen.retain(|c| c.weight() > 0);
                let total: i32 = chosen.iter().map(|c| c.weight()).sum();
                if total == 0 || chosen.is_empty() {
                    continue;
                }
                let pick = if chosen.len() == 1 {
                    chosen[0]
                } else {
                    let mut n = r.next_int(total);
                    let mut pick = chosen[0];
                    for c in &chosen {
                        n -= c.weight();
                        if n < 0 {
                            pick = *c;
                            break;
                        }
                    }
                    pick
                };
                let mut made: Vec<Drop> = Vec::new();
                let mut entry_functions: Option<&[Function]> = None;
                match pick {
                    Candidate::TagItem(item) => made.push(Drop::new(item)),
                    Candidate::Entry(entry) => {
                        entry_functions = Some(&entry.functions);
                        match &entry.kind {
                            EntryKind::Item(name) => made.push(Drop::new(name)),
                            EntryKind::Dynamic(name) => {
                                let mut d = Drop::new("");
                                d.dynamic = Some(name.clone());
                                made.push(d);
                            }
                            EntryKind::Table(id) => {
                                if let Some(t) = self.tables.get(id) {
                                    self.roll_into(t, cx, r, &mut made, depth + 1);
                                }
                            }
                            EntryKind::Tag { name, .. } => {
                                // `expand: false`: one selection yields every tag item.
                                for item in self.tag_items(name) {
                                    made.push(Drop::new(item));
                                }
                            }
                            EntryKind::Empty => {}
                            _ => {}
                        }
                    }
                }
                for mut d in made {
                    if let Some(fs) = entry_functions {
                        apply_all(fs, &mut d, cx, r, &env);
                    }
                    apply_all(&pool.functions, &mut d, cx, r, &env);
                    apply_all(&table.functions, &mut d, cx, r, &env);
                    if d.count > 0 || d.dynamic.is_some() {
                        out.push(d);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Seq(Vec<f32>);
    impl Random for Seq {
        fn next_float(&mut self) -> f32 {
            self.0.pop().unwrap_or(0.5)
        }
        fn next_int(&mut self, bound: i32) -> i32 {
            ((self.next_float() * bound as f32) as i32).min(bound - 1)
        }
    }

    fn data() -> LootTables {
        LootTables::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data")).unwrap()
    }

    fn cx<'a>(tool: Option<Tool<'a>>, block: Option<BlockCtx<'a>>, radius: Option<f32>) -> Context<'a> {
        Context {
            tool,
            block,
            explosion_radius: radius,
            this_entity: Some(EntityCtx::default()),
            item_in_tag: &|_, _| false,
            block_at: &|_, _, _| None,
            attacker: None,
            direct_attacker: None,
            killed_by_player: false,
            damage_source: None,
            biome: None,
        }
    }

    #[test]
    fn ores_silk_touch_fortune_and_explosions() {
        let t = data();
        let ore = t.block_table("minecraft:diamond_ore").unwrap();
        let pick = Tool {
            item: "minecraft:diamond_pickaxe",
            enchantments: &[],
        };
        let d = t.roll(ore, &cx(Some(pick), None, None), &mut Seq(vec![]));
        assert_eq!((d[0].item.as_str(), d[0].count), ("minecraft:diamond", 1));
        let silk = [("minecraft:silk_touch".to_owned(), 1)];
        let d = t.roll(
            ore,
            &cx(
                Some(Tool {
                    item: "minecraft:diamond_pickaxe",
                    enchantments: &silk,
                }),
                None,
                None,
            ),
            &mut Seq(vec![]),
        );
        assert_eq!(d[0].item, "minecraft:diamond_ore");
        // Fortune III: nextInt(5) - 1 with a roll of 0.99 -> 3 extra -> 4 diamonds.
        let fortune = [("minecraft:fortune".to_owned(), 3)];
        let d = t.roll(
            ore,
            &cx(
                Some(Tool {
                    item: "minecraft:diamond_pickaxe",
                    enchantments: &fortune,
                }),
                None,
                None,
            ),
            &mut Seq(vec![0.99]),
        );
        assert_eq!(d[0].count, 4);
        // An explosion of radius 4 with decay: a roll above 1/4 loses the drop.
        let stone = t.block_table("minecraft:stone").unwrap();
        let none = Tool::default();
        assert!(
            t.roll(stone, &cx(Some(none), None, Some(4.0)), &mut Seq(vec![0.9]))
                .is_empty()
        );
        assert_eq!(
            t.roll(stone, &cx(Some(none), None, None), &mut Seq(vec![])).len(),
            1
        );
    }

    #[test]
    fn block_state_conditions_and_shared_tables() {
        let t = data();
        let props = [("type".to_owned(), "double".to_owned())];
        let slab = t.block_table("minecraft:oak_slab").unwrap();
        let d = t.roll(
            slab,
            &cx(
                None,
                Some(BlockCtx {
                    name: "minecraft:oak_slab",
                    props: &props,
                }),
                None,
            ),
            &mut Seq(vec![]),
        );
        assert_eq!(d[0].count, 2, "a double slab drops two");
        assert!(
            t.block_table("minecraft:oak_wall_sign").is_some(),
            "wall signs drop the sign"
        );
        assert!(t.block_table("minecraft:air").is_none());
        assert!(t.len() > 1000);
    }

    #[test]
    fn group_expand_returns_false_when_all_children_fail_and_tags_resolve() {
        let t = data();
        let table = LootTable::parse(&serde_json::json!({
            "pools": [{
                "rolls": 1,
                "entries": [{
                    "type": "minecraft:alternatives",
                    "children": [
                        {
                            "type": "minecraft:group",
                            "children": [{
                                "type": "minecraft:item",
                                "name": "minecraft:diamond",
                                "conditions": [{ "condition": "minecraft:random_chance", "chance": 0.0 }]
                            }]
                        },
                        {
                            "type": "minecraft:item",
                            "name": "minecraft:coal"
                        }
                    ]
                }]
            }]
        }));
        let d = t.roll(&table, &cx(None, None, None), &mut Seq(vec![0.5]));
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].item, "minecraft:coal");
        assert!(t.enchant_tags["minecraft:in_enchanting_table"].contains("minecraft:sharpness"));
        assert!(t.block_tags["minecraft:mineable/pickaxe"].contains("minecraft:stone"));
    }

    #[test]
    fn enchanted_bonus_chance_uses_enchantment_level() {
        let t = data();
        let shulker = t.get("minecraft:entities/shulker").unwrap();
        // unenchanted_chance 0.5; looting linear base 0.5625, +0.0625 per level above 1.
        assert!(
            t.roll(shulker, &cx(None, None, None), &mut Seq(vec![0.55]))
                .is_empty()
        );
        assert_eq!(
            t.roll(shulker, &cx(None, None, None), &mut Seq(vec![0.45]))[0].item,
            "minecraft:shulker_shell"
        );
        let looting1 = [("minecraft:looting".to_owned(), 1)];
        let d = t.roll(
            shulker,
            &cx(
                Some(Tool {
                    item: "minecraft:diamond_sword",
                    enchantments: &looting1,
                }),
                None,
                None,
            ),
            &mut Seq(vec![0.55]),
        );
        assert_eq!(d.len(), 1, "looting I raises the chance to 0.5625");
        let looting3 = [("minecraft:looting".to_owned(), 3)];
        let tool3 = cx(
            Some(Tool {
                item: "minecraft:diamond_sword",
                enchantments: &looting3,
            }),
            None,
            None,
        );
        // Looting III: 0.5625 + 0.0625 * 2 = 0.6875.
        assert_eq!(t.roll(shulker, &tool3, &mut Seq(vec![0.68])).len(), 1);
        assert!(t.roll(shulker, &tool3, &mut Seq(vec![0.69])).is_empty());
    }

    #[test]
    fn copy_state_copies_properties_without_matching_block_field() {
        let t = data();
        let table = LootTable::parse(&serde_json::json!({
            "pools": [{
                "rolls": 1,
                "entries": [{
                    "type": "minecraft:item",
                    "name": "minecraft:oak_stairs",
                    "functions": [{
                        "function": "minecraft:copy_state",
                        "block": "minecraft:oak_stairs",
                        "properties": ["facing", "missing"]
                    }]
                }]
            }]
        }));
        let props = [("facing".to_owned(), "east".to_owned())];
        let d = t.roll(
            &table,
            &cx(
                None,
                Some(BlockCtx {
                    name: "minecraft:oak_slab",
                    props: &props,
                }),
                None,
            ),
            &mut Seq(vec![]),
        );
        assert_eq!(d[0].copy_state, vec![("facing".to_owned(), "east".to_owned())]);
    }

    #[test]
    fn tag_entry_expands_and_non_expanded_tag_drops_every_item() {
        let t = data();
        let discs = &t.item_tags["minecraft:creeper_drop_music_discs"];
        assert_eq!(discs.len(), 12);
        let expanded = LootTable::parse(&serde_json::json!({
            "pools": [{
                "rolls": 1,
                "entries": [{
                    "type": "minecraft:tag",
                    "expand": true,
                    "name": "minecraft:creeper_drop_music_discs"
                }]
            }]
        }));
        // 12 expanded weight-1 entries; one `nextInt(12)` roll picks a single disc.
        let low = t.roll(&expanded, &cx(None, None, None), &mut Seq(vec![0.0]));
        let high = t.roll(&expanded, &cx(None, None, None), &mut Seq(vec![0.99]));
        assert_eq!(low.len(), 1);
        assert_eq!(high.len(), 1);
        assert!(discs.contains(&low[0].item) && discs.contains(&high[0].item));
        assert_ne!(low[0].item, high[0].item);

        let whole = LootTable::parse(&serde_json::json!({
            "pools": [{
                "rolls": 1,
                "entries": [{
                    "type": "minecraft:tag",
                    "expand": false,
                    "name": "minecraft:creeper_drop_music_discs"
                }]
            }]
        }));
        let all = t.roll(&whole, &cx(None, None, None), &mut Seq(vec![]));
        assert_eq!(all.len(), 12);
        assert!(all.iter().all(|d| discs.contains(&d.item)));
    }

    #[test]
    fn killed_by_player_and_attacker_type() {
        let t = data();
        // Real data: the creeper music discs need an attacker of `#minecraft:skeletons`.
        let creeper = t.get("minecraft:entities/creeper").unwrap();
        let discs = &t.item_tags["minecraft:creeper_drop_music_discs"];
        let skeleton = EntityCtx {
            entity_type: "minecraft:skeleton",
            ..EntityCtx::default()
        };
        let player = EntityCtx {
            entity_type: "minecraft:player",
            ..EntityCtx::default()
        };
        for (attacker, expected_disc) in [(Some(skeleton), true), (Some(player), false), (None, false)] {
            let mut c = cx(None, None, None);
            c.attacker = attacker;
            let d = t.roll(creeper, &c, &mut Seq(vec![]));
            assert_eq!(
                d.iter().filter(|x| x.item == "minecraft:gunpowder").count(),
                1,
                "attacker {attacker:?}"
            );
            assert_eq!(
                d.iter().any(|x| discs.contains(&x.item)),
                expected_disc,
                "attacker {attacker:?}"
            );
        }
        // `killed_by_player` needs `LAST_DAMAGE_PLAYER`.
        let table = LootTable::parse(&serde_json::json!({
            "pools": [{
                "rolls": 1,
                "entries": [{
                    "type": "minecraft:item",
                    "name": "minecraft:emerald",
                    "conditions": [{ "condition": "minecraft:killed_by_player" }]
                }]
            }]
        }));
        assert!(t.roll(&table, &cx(None, None, None), &mut Seq(vec![])).is_empty());
        let mut c = cx(None, None, None);
        c.killed_by_player = true;
        assert_eq!(t.roll(&table, &c, &mut Seq(vec![]))[0].item, "minecraft:emerald");
    }

    #[test]
    fn entity_properties_flags_equipment_and_empty_predicate() {
        let t = data();
        // Real data: burning chicken (or fire aspect on the direct attacker) smelts its meat.
        let chicken = t.get("minecraft:entities/chicken").unwrap();
        let mut c = cx(None, None, None);
        c.this_entity = Some(EntityCtx {
            entity_type: "minecraft:chicken",
            ..EntityCtx::default()
        });
        let raw = t.roll(chicken, &c, &mut Seq(vec![]));
        assert!(raw.iter().any(|d| d.item == "minecraft:chicken"));
        assert!(!raw.iter().any(|d| d.item == "minecraft:cooked_chicken"));
        let mut burning = cx(None, None, None);
        burning.this_entity = Some(EntityCtx {
            entity_type: "minecraft:chicken",
            on_fire: true,
            ..EntityCtx::default()
        });
        let cooked = t.roll(chicken, &burning, &mut Seq(vec![]));
        assert!(cooked.iter().any(|d| d.item == "minecraft:cooked_chicken"));
        let fire_aspect = [("minecraft:fire_aspect".to_owned(), 1)];
        let mut with_fire_aspect = cx(None, None, None);
        with_fire_aspect.direct_attacker = Some(EntityCtx {
            entity_type: "minecraft:player",
            mainhand: Some(Tool {
                item: "minecraft:diamond_sword",
                enchantments: &fire_aspect,
            }),
            ..EntityCtx::default()
        });
        let smelted = t.roll(chicken, &with_fire_aspect, &mut Seq(vec![]));
        assert!(smelted.iter().any(|d| d.item == "minecraft:cooked_chicken"));
        let other = [("minecraft:sharpness".to_owned(), 1)];
        let mut wrong_enchant = cx(None, None, None);
        wrong_enchant.direct_attacker = Some(EntityCtx {
            entity_type: "minecraft:player",
            mainhand: Some(Tool {
                item: "minecraft:diamond_sword",
                enchantments: &other,
            }),
            ..EntityCtx::default()
        });
        assert!(
            t.roll(chicken, &wrong_enchant, &mut Seq(vec![]))
                .iter()
                .any(|d| d.item == "minecraft:chicken")
        );
        // Unsupported predicate fields never match.
        let unsupported = LootTable::parse(&serde_json::json!({
            "pools": [{
                "rolls": 1,
                "entries": [{
                    "type": "minecraft:item",
                    "name": "minecraft:emerald",
                    "conditions": [{
                        "condition": "minecraft:entity_properties",
                        "entity": "this",
                        "predicate": { "type_specific": { "type": "minecraft:slime", "size": { "min": 2 } } }
                    }]
                }]
            }]
        }));
        assert!(
            t.roll(&unsupported, &cx(None, None, None), &mut Seq(vec![]))
                .is_empty()
        );
        // An empty predicate (`{}`) only needs the entity to exist.
        let present_only = t.get("minecraft:blocks/chorus_flower").unwrap();
        assert_eq!(
            t.roll(present_only, &cx(None, None, None), &mut Seq(vec![]))[0].item,
            "minecraft:chorus_flower"
        );
        let mut absent = cx(None, None, None);
        absent.this_entity = None;
        assert!(t.roll(present_only, &absent, &mut Seq(vec![])).is_empty());
    }

    #[test]
    fn damage_source_properties_and_location_check_biomes() {
        let t = data();
        let ghast = t.get("minecraft:entities/ghast").unwrap();
        let ds = DamageSourceCtx {
            damage_type: "minecraft:fireball",
            direct_entity: Some(EntityCtx {
                entity_type: "minecraft:fireball",
                ..EntityCtx::default()
            }),
            source_entity: None,
            is_direct: false,
        };
        let mut c = cx(None, None, None);
        c.killed_by_player = true;
        c.damage_source = Some(ds);
        assert!(
            t.roll(ghast, &c, &mut Seq(vec![]))
                .iter()
                .any(|x| x.item == "minecraft:music_disc_tears")
        );
        // Not a projectile damage type: `#minecraft:is_projectile` fails.
        let mut c = cx(None, None, None);
        c.killed_by_player = true;
        c.damage_source = Some(DamageSourceCtx {
            damage_type: "minecraft:player_attack",
            ..ds
        });
        assert!(
            !t.roll(ghast, &c, &mut Seq(vec![]))
                .iter()
                .any(|x| x.item == "minecraft:music_disc_tears")
        );
        // Killed by something that is not a player.
        let mut c = cx(None, None, None);
        c.damage_source = Some(ds);
        assert!(
            !t.roll(ghast, &c, &mut Seq(vec![]))
                .iter()
                .any(|x| x.item == "minecraft:music_disc_tears")
        );
        // `location_check` biomes: the junk table's bamboo needs a jungle biome.
        let junk = t.get("minecraft:gameplay/fishing/junk").unwrap();
        let mut c = cx(None, None, None);
        c.biome = Some("minecraft:jungle");
        let d = t.roll(junk, &c, &mut Seq(vec![0.95]));
        assert_eq!(d[0].item, "minecraft:bamboo");
        for biome in [Some("minecraft:plains"), None] {
            let mut c = cx(None, None, None);
            c.biome = biome;
            let d = t.roll(junk, &c, &mut Seq(vec![0.95]));
            assert_eq!(d.len(), 1);
            assert!(!d.iter().any(|x| x.item == "minecraft:bamboo"));
        }
    }

    #[test]
    fn enchantment_functions_apply_to_drops() {
        let t = data();
        // `enchant_randomly` on a book always yields an enchanted book.
        let table = LootTable::parse(&serde_json::json!({
            "pools": [{
                "rolls": 1,
                "entries": [{
                    "type": "minecraft:item",
                    "name": "minecraft:book",
                    "functions": [{ "function": "minecraft:enchant_randomly", "options": ["minecraft:silk_touch"] }]
                }]
            }]
        }));
        let d = t.roll(&table, &cx(None, None, None), &mut Seq(vec![]));
        assert_eq!(d[0].item, "minecraft:enchanted_book");
        assert_eq!(d[0].enchantments, vec![("minecraft:silk_touch".to_owned(), 1)]);
        // Non-book items only get compatible enchantments from the options.
        let pickaxe = LootTable::parse(&serde_json::json!({
            "pools": [{
                "rolls": 1,
                "entries": [{
                    "type": "minecraft:item",
                    "name": "minecraft:diamond_pickaxe",
                    "functions": [{
                        "function": "minecraft:enchant_randomly",
                        "options": ["minecraft:sharpness", "minecraft:efficiency"]
                    }]
                }]
            }]
        }));
        let d = t.roll(&pickaxe, &cx(None, None, None), &mut Seq(vec![0.0, 0.0]));
        assert_eq!(d[0].item, "minecraft:diamond_pickaxe");
        assert_eq!(d[0].enchantments, vec![("minecraft:efficiency".to_owned(), 1)]);
        // Tag options keep the tag order: the first entry of `#minecraft:on_random_loot`.
        let loot = t.enchant_order["minecraft:on_random_loot"].clone();
        // `#minecraft:non_treasure` (36) plus the four extra entries, deduplicated.
        assert_eq!(loot.len(), 40);
        assert_eq!(loot[0], "minecraft:protection");
        assert!(loot.contains(&"minecraft:mending".to_owned()));
        let from_tag = LootTable::parse(&serde_json::json!({
            "pools": [{
                "rolls": 1,
                "entries": [{
                    "type": "minecraft:item",
                    "name": "minecraft:book",
                    "functions": [{
                        "function": "minecraft:enchant_randomly",
                        "options": "#minecraft:on_random_loot"
                    }]
                }]
            }]
        }));
        let d = t.roll(&from_tag, &cx(None, None, None), &mut Seq(vec![0.0]));
        assert_eq!(d[0].item, "minecraft:enchanted_book");
        assert_eq!(d[0].enchantments[0].0, "minecraft:protection");
        // `enchant_with_levels` on a book: level 30 with sharpness only; cost 31 picks level 3.
        let with_levels = LootTable::parse(&serde_json::json!({
            "pools": [{
                "rolls": 1,
                "entries": [{
                    "type": "minecraft:item",
                    "name": "minecraft:book",
                    "functions": [{
                        "function": "minecraft:enchant_with_levels",
                        "levels": 30,
                        "options": ["minecraft:sharpness"]
                    }]
                }]
            }]
        }));
        let d = t.roll(&with_levels, &cx(None, None, None), &mut Seq(vec![]));
        assert_eq!(d[0].item, "minecraft:enchanted_book");
        assert_eq!(d[0].enchantments, vec![("minecraft:sharpness".to_owned(), 3)]);
        // Without options every enchantment is a candidate (books ignore primary items).
        let any = LootTable::parse(&serde_json::json!({
            "pools": [{
                "rolls": 1,
                "entries": [{
                    "type": "minecraft:item",
                    "name": "minecraft:book",
                    "functions": [{ "function": "minecraft:enchant_with_levels", "levels": 30 }]
                }]
            }]
        }));
        let d = t.roll(&any, &cx(None, None, None), &mut Seq(vec![]));
        assert_eq!(d[0].item, "minecraft:enchanted_book");
        assert!(!d[0].enchantments.is_empty());
        // A pickaxe is not a primary item of sharpness: the item stays unenchanted.
        let sword_only = LootTable::parse(&serde_json::json!({
            "pools": [{
                "rolls": 1,
                "entries": [{
                    "type": "minecraft:item",
                    "name": "minecraft:diamond_pickaxe",
                    "functions": [{
                        "function": "minecraft:enchant_with_levels",
                        "levels": 30,
                        "options": ["minecraft:sharpness"]
                    }]
                }]
            }]
        }));
        let d = t.roll(&sword_only, &cx(None, None, None), &mut Seq(vec![]));
        assert_eq!(d[0].item, "minecraft:diamond_pickaxe");
        assert!(d[0].enchantments.is_empty());
        // `set_enchantments`: book -> enchanted book; level 0 removes; add clamps.
        let set = LootTable::parse(&serde_json::json!({
            "pools": [{
                "rolls": 1,
                "entries": [{
                    "type": "minecraft:item",
                    "name": "minecraft:book",
                    "functions": [
                        {
                            "function": "minecraft:set_enchantments",
                            "enchantments": { "minecraft:sharpness": 2, "minecraft:mending": 0 }
                        },
                        {
                            "function": "minecraft:set_enchantments",
                            "enchantments": { "minecraft:sharpness": 1 },
                            "add": true
                        }
                    ]
                }]
            }]
        }));
        let d = t.roll(&set, &cx(None, None, None), &mut Seq(vec![]));
        assert_eq!(d[0].item, "minecraft:enchanted_book");
        assert_eq!(d[0].enchantments, vec![("minecraft:sharpness".to_owned(), 3)]);
        // `set_name`: `item_name` vs the default `custom_name` target.
        let named = LootTable::parse(&serde_json::json!({
            "pools": [{
                "rolls": 1,
                "entries": [{
                    "type": "minecraft:item",
                    "name": "minecraft:map",
                    "functions": [{
                        "function": "minecraft:set_name",
                        "name": { "translate": "filled_map.buried_treasure" },
                        "target": "item_name"
                    }]
                }]
            }]
        }));
        let d = t.roll(&named, &cx(None, None, None), &mut Seq(vec![]));
        assert_eq!(d[0].custom_name, None);
        assert_eq!(
            d[0].item_name,
            Some(LootText::Translate("filled_map.buried_treasure".to_owned()))
        );
        let custom = LootTable::parse(&serde_json::json!({
            "pools": [{
                "rolls": 1,
                "entries": [{
                    "type": "minecraft:item",
                    "name": "minecraft:map",
                    "functions": [{ "function": "minecraft:set_name", "name": "Treasure" }]
                }]
            }]
        }));
        let d = t.roll(&custom, &cx(None, None, None), &mut Seq(vec![]));
        assert_eq!(d[0].custom_name, Some(LootText::Text("Treasure".to_owned())));
    }

    #[test]
    fn attacker_mainhand_enchantments_drive_looting_bonuses() {
        let t = data();
        let chance = LootTable::parse(&serde_json::json!({
            "pools": [{
                "rolls": 1,
                "entries": [{
                    "type": "minecraft:item",
                    "name": "minecraft:emerald",
                    "conditions": [{
                        "condition": "minecraft:random_chance_with_enchanted_bonus",
                        "enchantment": "minecraft:looting",
                        "unenchanted_chance": 0.0,
                        "enchanted_chance": {
                            "type": "minecraft:linear",
                            "base": 0.5,
                            "per_level_above_first": 0.0
                        }
                    }]
                }]
            }]
        }));
        let looting = [("minecraft:looting".to_owned(), 1)];
        let sword = Tool {
            item: "minecraft:diamond_sword",
            enchantments: &looting,
        };
        // The attacker's main hand counts, not `tool` when the attacker is known.
        let mut c = cx(Some(sword), None, None);
        c.attacker = Some(EntityCtx {
            entity_type: "minecraft:player",
            ..EntityCtx::default()
        });
        assert!(t.roll(&chance, &c, &mut Seq(vec![0.25])).is_empty());
        let mut c = cx(None, None, None);
        c.attacker = Some(EntityCtx {
            entity_type: "minecraft:player",
            mainhand: Some(sword),
            ..EntityCtx::default()
        });
        assert_eq!(
            t.roll(&chance, &c, &mut Seq(vec![0.25]))[0].item,
            "minecraft:emerald"
        );
        assert!(t.roll(&chance, &c, &mut Seq(vec![0.75])).is_empty());

        let count = LootTable::parse(&serde_json::json!({
            "pools": [{
                "rolls": 1,
                "entries": [{
                    "type": "minecraft:item",
                    "name": "minecraft:gunpowder",
                    "functions": [{
                        "function": "minecraft:enchanted_count_increase",
                        "enchantment": "minecraft:looting",
                        "count": 1
                    }]
                }]
            }]
        }));
        let looting3 = [("minecraft:looting".to_owned(), 3)];
        let tool3 = Tool {
            item: "minecraft:diamond_sword",
            enchantments: &looting3,
        };
        let mut c = cx(None, None, None);
        c.attacker = Some(EntityCtx {
            entity_type: "minecraft:player",
            mainhand: Some(tool3),
            ..EntityCtx::default()
        });
        assert_eq!(t.roll(&count, &c, &mut Seq(vec![]))[0].count, 4);
        let mut c = cx(None, None, None);
        c.attacker = Some(EntityCtx {
            entity_type: "minecraft:player",
            ..EntityCtx::default()
        });
        assert_eq!(t.roll(&count, &c, &mut Seq(vec![]))[0].count, 1);
    }
}
