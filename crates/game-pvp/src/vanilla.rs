//! The player's own `VANILLA` kits: six presets of 41 freely chosen items, the catalogue they
//! come from, and what the item editor may change (`KitCatalog`, `EnchantmentsMenu`,
//! `MaterialMenu`, `ArmorTrimMenu`). Players only ever pick from these tables, and everything
//! read back from the database is checked against them.
use crate::kits::{KitDef, KitItemSpec};
use mc_data::items::ItemTable;
use mc_text::{Component, Named};
use meteus_sim::item::{Comp, ItemStack};
use meteus_sim::menu::{INV_SIZE, OFFHAND};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const PRESETS: usize = 6;
/// Contents of a shulker box.
pub const BOX_SIZE: u8 = 27;
pub const NAME_MAX: usize = 48;

/// An item of a preset.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PresetItem {
    pub item: String,
    pub count: i32,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub enchants: Vec<(String, i32)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub potion: Option<String>,
    /// As typed, with `&` colour codes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Material and pattern.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trim: Option<(String, String)>,
    /// Loaded arrows: item and potion.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub charged: Vec<(String, Option<String>)>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub contents: BTreeMap<u8, PresetItem>,
}

/// The kinds of armor and weapons the editors treat alike.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    Helmet,
    Chestplate,
    Leggings,
    Boots,
    Sword,
    Axe,
    Spear,
    /// Pickaxe, shovel, hoe.
    Tool,
    Mace,
    Trident,
    Bow,
    Crossbow,
    /// Shield and elytra.
    Worn,
}

impl Class {
    pub fn of(item: &str) -> Option<Self> {
        let name = item.strip_prefix("minecraft:").unwrap_or(item);
        Some(match name {
            "mace" => Class::Mace,
            "trident" => Class::Trident,
            "bow" => Class::Bow,
            "crossbow" => Class::Crossbow,
            "shield" | "elytra" => Class::Worn,
            _ => match name.rsplit_once('_')?.1 {
                "helmet" => Class::Helmet,
                "chestplate" => Class::Chestplate,
                "leggings" => Class::Leggings,
                "boots" => Class::Boots,
                "sword" => Class::Sword,
                "axe" => Class::Axe,
                "spear" => Class::Spear,
                "pickaxe" | "shovel" | "hoe" => Class::Tool,
                _ => return None,
            },
        })
    }

    pub fn is_armor(self) -> bool {
        matches!(
            self,
            Class::Helmet | Class::Chestplate | Class::Leggings | Class::Boots
        )
    }

    /// The enchantments of the menu, in its order.
    pub fn enchantments(self) -> &'static [&'static str] {
        match self {
            Class::Helmet => &[
                "protection",
                "vanishing_curse",
                "fire_protection",
                "binding_curse",
                "projectile_protection",
                "aqua_affinity",
                "blast_protection",
                "mending",
                "respiration",
                "thorns",
                "unbreaking",
            ],
            Class::Chestplate => &[
                "protection",
                "vanishing_curse",
                "binding_curse",
                "fire_protection",
                "projectile_protection",
                "blast_protection",
                "thorns",
                "unbreaking",
                "mending",
            ],
            Class::Leggings => &[
                "protection",
                "vanishing_curse",
                "binding_curse",
                "fire_protection",
                "projectile_protection",
                "blast_protection",
                "thorns",
                "swift_sneak",
                "unbreaking",
                "mending",
            ],
            Class::Boots => &[
                "protection",
                "vanishing_curse",
                "binding_curse",
                "feather_falling",
                "depth_strider",
                "frost_walker",
                "soul_speed",
                "fire_protection",
                "projectile_protection",
                "blast_protection",
                "thorns",
                "unbreaking",
                "mending",
            ],
            Class::Sword => &[
                "knockback",
                "vanishing_curse",
                "bane_of_arthropods",
                "looting",
                "smite",
                "mending",
                "fire_aspect",
                "sweeping_edge",
                "sharpness",
                "unbreaking",
            ],
            Class::Spear => &[
                "knockback",
                "vanishing_curse",
                "bane_of_arthropods",
                "looting",
                "smite",
                "lunge",
                "mending",
                "fire_aspect",
                "sharpness",
                "unbreaking",
            ],
            Class::Axe => &[
                "silk_touch",
                "vanishing_curse",
                "bane_of_arthropods",
                "smite",
                "mending",
                "sharpness",
                "efficiency",
                "fortune",
                "unbreaking",
            ],
            Class::Tool => &[
                "silk_touch",
                "vanishing_curse",
                "mending",
                "efficiency",
                "fortune",
                "unbreaking",
            ],
            Class::Mace => &[
                "density",
                "breach",
                "vanishing_curse",
                "bane_of_arthropods",
                "wind_burst",
                "smite",
                "mending",
                "fire_aspect",
                "unbreaking",
            ],
            Class::Trident => &[
                "impaling",
                "loyalty",
                "vanishing_curse",
                "channeling",
                "riptide",
                "mending",
                "unbreaking",
            ],
            Class::Bow => &[
                "power",
                "flame",
                "vanishing_curse",
                "infinity",
                "mending",
                "punch",
                "unbreaking",
            ],
            Class::Crossbow => &[
                "quick_charge",
                "vanishing_curse",
                "multishot",
                "piercing",
                "mending",
                "unbreaking",
            ],
            Class::Worn => &["vanishing_curse", "mending", "unbreaking"],
        }
    }
}

/// Highest level and icon of an enchantment (`EnchInfo`).
pub fn enchantment(name: &str) -> Option<(i32, &'static str)> {
    Some(match name {
        "protection" => (4, "iron_chestplate"),
        "fire_protection" => (4, "blaze_powder"),
        "projectile_protection" => (4, "arrow"),
        "blast_protection" => (4, "tnt"),
        "thorns" => (3, "cactus"),
        "respiration" => (3, "lapis_lazuli"),
        "aqua_affinity" => (1, "fire_coral"),
        "swift_sneak" => (3, "echo_shard"),
        "feather_falling" => (4, "feather"),
        "depth_strider" => (3, "pufferfish"),
        "frost_walker" => (2, "ice"),
        "soul_speed" => (3, "soul_sand"),
        "unbreaking" => (3, "obsidian"),
        "mending" => (1, "experience_bottle"),
        "vanishing_curse" => (1, "ender_eye"),
        "binding_curse" => (1, "iron_bars"),
        "sharpness" => (5, "iron_sword"),
        "smite" => (5, "rotten_flesh"),
        "bane_of_arthropods" => (5, "spider_eye"),
        "sweeping_edge" => (3, "shears"),
        "knockback" => (2, "stick"),
        "fire_aspect" => (2, "flint_and_steel"),
        "looting" => (3, "gold_ingot"),
        "lunge" => (3, "golden_spear"),
        "efficiency" => (5, "iron_pickaxe"),
        "silk_touch" => (1, "string"),
        "fortune" => (3, "diamond"),
        "density" => (5, "iron_ingot"),
        "breach" => (4, "iron_axe"),
        "wind_burst" => (3, "wind_charge"),
        "impaling" => (5, "prismarine_shard"),
        "riptide" => (3, "water_bucket"),
        "loyalty" => (3, "ender_pearl"),
        "channeling" => (1, "lightning_rod"),
        "power" => (5, "arrow"),
        "punch" => (2, "glistering_melon_slice"),
        "flame" => (1, "blaze_powder"),
        "infinity" => (1, "bow"),
        "quick_charge" => (3, "sugar"),
        "multishot" => (1, "arrow"),
        "piercing" => (4, "spectral_arrow"),
        _ => return None,
    })
}

/// Enchantments of which an item carries one at most.
pub fn conflicts(a: &str, b: &str) -> bool {
    const GROUPS: &[&[&str]] = &[
        &[
            "protection",
            "fire_protection",
            "projectile_protection",
            "blast_protection",
        ],
        &["sharpness", "smite", "bane_of_arthropods", "density", "breach"],
        &["depth_strider", "frost_walker"],
        &["silk_touch", "fortune"],
        &["riptide", "loyalty"],
        &["riptide", "channeling"],
        &["infinity", "mending"],
        &["multishot", "piercing"],
    ];
    a != b && GROUPS.iter().any(|g| g.contains(&a) && g.contains(&b))
}

pub const TRIM_PATTERNS: [&str; 18] = [
    "sentry",
    "dune",
    "coast",
    "wild",
    "ward",
    "eye",
    "vex",
    "tide",
    "snout",
    "rib",
    "spire",
    "wayfinder",
    "raiser",
    "shaper",
    "host",
    "silence",
    "flow",
    "bolt",
];
/// Trim materials with their items.
pub const TRIM_MATERIALS: [(&str, &str); 10] = [
    ("quartz", "quartz"),
    ("iron", "iron_ingot"),
    ("netherite", "netherite_ingot"),
    ("redstone", "redstone"),
    ("copper", "copper_ingot"),
    ("gold", "gold_ingot"),
    ("emerald", "emerald"),
    ("diamond", "diamond"),
    ("lapis", "lapis_lazuli"),
    ("amethyst", "amethyst_shard"),
];
pub const DEFAULT_TRIM: (&str, &str) = ("netherite", "silence");

const ARMOR_TIERS: [&str; 6] = ["leather", "chainmail", "golden", "iron", "diamond", "netherite"];
const TOOL_TIERS: [&str; 6] = ["wooden", "stone", "golden", "iron", "diamond", "netherite"];

/// What an item can be turned into by the material menu, itself included.
pub fn materials(item: &str) -> Vec<String> {
    let name = item.strip_prefix("minecraft:").unwrap_or(item);
    let (Some(class), Some((_, part))) = (Class::of(item), name.rsplit_once('_')) else {
        return Vec::new();
    };
    let tiers = if class.is_armor() { ARMOR_TIERS } else { TOOL_TIERS };
    let mut out: Vec<String> = tiers.iter().map(|t| format!("minecraft:{t}_{part}")).collect();
    if class == Class::Helmet {
        out.push("minecraft:turtle_helmet".to_owned());
    }
    out
}

pub fn is_box(item: &str) -> bool {
    item.ends_with("shulker_box")
}

impl PresetItem {
    fn new(item: &str, count: i32) -> Self {
        Self {
            item: format!("minecraft:{item}"),
            count,
            ..Self::default()
        }
    }

    fn ench(item: &str, enchants: &[(&str, i32)]) -> Self {
        Self {
            enchants: enchants
                .iter()
                .map(|(n, l)| (format!("minecraft:{n}"), *l))
                .collect(),
            ..Self::new(item, 1)
        }
    }

    fn brew(item: &str, potion: &str) -> Self {
        Self {
            potion: Some(format!("minecraft:{potion}")),
            ..Self::new(item, 1)
        }
    }

    pub fn level(&self, enchantment: &str) -> i32 {
        self.enchants
            .iter()
            .find(|(n, _)| n.strip_prefix("minecraft:") == Some(enchantment))
            .map_or(0, |(_, l)| *l)
    }

    /// The enchantment on this item that rules `enchantment` out.
    pub fn conflict(&self, enchantment: &str) -> Option<&str> {
        self.enchants
            .iter()
            .filter_map(|(n, _)| n.strip_prefix("minecraft:"))
            .find(|n| conflicts(enchantment, n))
    }

    /// One level more, or none after the highest. Refused for an enchantment the item does not
    /// take or that conflicts with another one on it.
    pub fn cycle(&mut self, name: &str) -> Option<i32> {
        let class = Class::of(&self.item)?;
        let (max, _) = enchantment(name).filter(|_| class.enchantments().contains(&name))?;
        let next = (self.level(name) + 1) % (max + 1);
        if next > 0 && self.conflict(name).is_some() {
            return None;
        }
        let key = format!("minecraft:{name}");
        match self.enchants.iter_mut().find(|(n, _)| *n == key) {
            Some(_) if next == 0 => self.enchants.retain(|(n, _)| *n != key),
            Some((_, level)) => *level = next,
            None => self.enchants.push((key, next)),
        }
        Some(next)
    }

    /// Changes the material and keeps everything else that fits.
    pub fn change_material(&mut self, to: &str) -> bool {
        if !materials(&self.item).iter().any(|m| m == to) {
            return false;
        }
        to.clone_into(&mut self.item);
        true
    }

    /// `None` when the text is no name; an empty name takes the old one off.
    pub fn rename(&mut self, text: &str) -> bool {
        match clean_name(text) {
            Some(name) => {
                self.name = Some(name);
                true
            }
            None => false,
        }
    }

    pub fn same_kind(&self, other: &Self) -> bool {
        Self {
            count: 0,
            ..self.clone()
        } == Self {
            count: 0,
            ..other.clone()
        }
    }

    fn valid(&self, allowed: &[String], nested: bool) -> bool {
        let known = |s: &str| s.strip_prefix("minecraft:").and_then(enchantment);
        let potion_ok = |p: &String| {
            p.strip_prefix("minecraft:").is_some_and(|p| {
                !p.is_empty() && p.len() < 40 && p.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
            })
        };
        (1..=64).contains(&self.count)
            && allowed.contains(&self.item)
            && self.enchants.len() <= 16
            && self
                .enchants
                .iter()
                .all(|(n, l)| known(n).is_some_and(|(max, _)| (1..=max).contains(l)))
            && self.potion.as_ref().is_none_or(potion_ok)
            && self
                .name
                .as_deref()
                .is_none_or(|n| clean_name(n).as_deref() == Some(n))
            && self.trim.as_ref().is_none_or(|(m, p)| {
                Class::of(&self.item).is_some_and(Class::is_armor)
                    && TRIM_MATERIALS.iter().any(|t| t.0 == m)
                    && TRIM_PATTERNS.contains(&p.as_str())
            })
            && self.charged.len() <= 3
            && self.charged.iter().all(|(item, potion)| {
                matches!(item.as_str(), "minecraft:arrow" | "minecraft:tipped_arrow")
                    && potion.as_ref().is_none_or(potion_ok)
            })
            && (self.contents.is_empty() || is_box(&self.item) && !nested)
            && self
                .contents
                .iter()
                .all(|(&slot, item)| slot < BOX_SIZE && !is_box(&item.item) && item.valid(allowed, true))
    }

    pub fn to_stack(&self, items: &ItemTable) -> ItemStack {
        let Some(id) = items.get(&self.item) else {
            return ItemStack::EMPTY;
        };
        let mut stack = ItemStack::new(id, self.count.clamp(1, items.info(id).max_stack_size));
        if !self.enchants.is_empty() {
            stack.set(Comp::Enchantments(self.enchants.clone()));
        }
        if let Some(potion) = &self.potion {
            stack.set(Comp::Potion(potion.clone()));
        }
        if let Some(name) = &self.name {
            stack.set(Comp::CustomName(ampersand(name).italic(false)));
        }
        if let Some((material, pattern)) = &self.trim {
            stack.set(Comp::Trim {
                material: format!("minecraft:{material}"),
                pattern: format!("minecraft:{pattern}"),
            });
        }
        let charged: Vec<_> = self
            .charged
            .iter()
            .filter_map(|(item, potion)| {
                let arrow = ItemStack::new(items.get(item)?, 1);
                Some(match potion {
                    Some(potion) => arrow.with(Comp::Potion(potion.clone())),
                    None => arrow,
                })
            })
            .collect();
        if !charged.is_empty() {
            stack.set(Comp::ChargedProjectiles(charged));
        }
        let contents: Vec<_> = self
            .contents
            .iter()
            .map(|(&slot, item)| (slot, item.to_stack(items)))
            .filter(|(_, item)| !item.is_empty())
            .collect();
        if !contents.is_empty() {
            stack.set(Comp::Container(contents));
        }
        stack
    }
}

impl From<&KitItemSpec> for PresetItem {
    fn from(spec: &KitItemSpec) -> Self {
        let arrow = |item: &String| {
            // The kit's only loaded tipped arrows.
            let potion = (item == "minecraft:tipped_arrow").then(|| "minecraft:slow_falling".to_owned());
            (item.clone(), potion)
        };
        Self {
            item: spec.item.clone(),
            count: spec.count,
            enchants: spec.enchants.clone(),
            potion: spec.potion.clone(),
            name: spec.display_name.clone(),
            trim: None,
            charged: spec.charged_projectiles.iter().map(arrow).collect(),
            contents: spec.container.iter().map(|(slot, s)| (*slot, s.into())).collect(),
        }
    }
}

/// A name typed in chat: printable, at most [`NAME_MAX`] characters, never `§`.
pub fn clean_name(text: &str) -> Option<String> {
    let name: String = text
        .chars()
        .filter(|c| !c.is_control() && *c != '§')
        .take(NAME_MAX)
        .collect();
    let name = name.trim();
    let shown = !ampersand(name).plain().trim().is_empty();
    shown.then(|| name.to_owned())
}

/// Text with `&` colour and format codes.
pub fn ampersand(text: &str) -> Component {
    const COLORS: [Named; 16] = [
        Named::Black,
        Named::DarkBlue,
        Named::DarkGreen,
        Named::DarkAqua,
        Named::DarkRed,
        Named::DarkPurple,
        Named::Gold,
        Named::Gray,
        Named::DarkGray,
        Named::Blue,
        Named::Green,
        Named::Aqua,
        Named::Red,
        Named::LightPurple,
        Named::Yellow,
        Named::White,
    ];
    let mut out = Component::empty();
    let mut run = String::new();
    let mut style = Component::empty().style;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        let code = (c == '&')
            .then(|| chars.peek().map(char::to_ascii_lowercase))
            .flatten()
            .filter(|c| matches!(c, '0'..='9' | 'a'..='f' | 'k'..='o' | 'r'));
        let Some(code) = code else {
            run.push(c);
            continue;
        };
        chars.next();
        if !run.is_empty() {
            let mut part = Component::text(std::mem::take(&mut run));
            part.style = style.clone();
            out = out.append(part);
        }
        let mut next = Component::empty();
        next.style = style;
        next = match code {
            'k' => next.obfuscated(true),
            'l' => next.bold(true),
            'm' => next.strikethrough(true),
            'n' => next.underlined(true),
            'o' => next.italic(true),
            'r' => Component::empty(),
            color => Component::empty().color(COLORS[color.to_digit(16).unwrap_or(15) as usize]),
        };
        style = next.style;
    }
    let mut part = Component::text(run);
    part.style = style;
    out.append(part)
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Preset {
    pub name: String,
    /// By inventory index: 0-35, boots to helmet 36-39, off hand 40.
    pub items: BTreeMap<u8, PresetItem>,
}

impl Preset {
    /// A new preset holds the kit's own items.
    pub fn from_kit(kit: &KitDef, index: usize) -> Self {
        let layout = crate::kits::completed_layout(&kit.layout);
        let storage = kit.items.iter().take(36).enumerate();
        // `armor` is helmet first.
        let armor = kit.armor.iter().enumerate().map(|(i, spec)| (39 - i, spec));
        let items = storage
            .chain(armor)
            .chain(std::iter::once((OFFHAND, &kit.offhand)))
            .filter_map(|(slot, spec)| Some((layout[slot] as u8, spec.as_ref()?.into())))
            .collect();
        Self {
            name: format!("이름 없는 킷 #{}", index + 1),
            items,
        }
    }

    pub fn valid(&self, kit: &KitDef) -> bool {
        let allowed = allowed(kit);
        self.name.chars().count() <= NAME_MAX
            && self
                .items
                .iter()
                .all(|(&slot, item)| fits(slot, &item.item) && item.valid(&allowed, false))
    }

    pub fn stacks(&self, items: &ItemTable) -> Vec<ItemStack> {
        (0..INV_SIZE as u8)
            .map(|slot| {
                self.items
                    .get(&slot)
                    .map_or(ItemStack::EMPTY, |i| i.to_stack(items))
            })
            .collect()
    }
}

/// Armor goes where it is worn, anything fits elsewhere.
pub fn fits(slot: u8, item: &str) -> bool {
    let class = Class::of(item);
    match slot {
        36 => class == Some(Class::Boots),
        37 => class == Some(Class::Leggings),
        38 => class == Some(Class::Chestplate) || item == "minecraft:elytra",
        39 => class == Some(Class::Helmet),
        _ => usize::from(slot) < INV_SIZE,
    }
}

/// Every item a preset may hold.
fn allowed(kit: &KitDef) -> Vec<String> {
    let mut out: Vec<String> = (0..CATEGORIES)
        .flat_map(catalog)
        .map(|i| i.item)
        .chain(Preset::from_kit(kit, 0).items.into_values().flat_map(|i| {
            i.contents
                .into_values()
                .map(|c| c.item)
                .chain([i.item])
                .collect::<Vec<_>>()
        }))
        .collect();
    let more: Vec<String> = out.iter().flat_map(|i| materials(i)).collect();
    out.extend(more);
    out.sort();
    out.dedup();
    out
}

pub const CATEGORIES: usize = 4;

/// The items of a category (`KitCatalog.items`).
pub fn catalog(category: usize) -> Vec<PresetItem> {
    let new = PresetItem::new;
    let ench = PresetItem::ench;
    let brew = PresetItem::brew;
    match category {
        0 => vec![
            ench(
                "netherite_helmet",
                &[
                    ("protection", 4),
                    ("unbreaking", 3),
                    ("mending", 1),
                    ("respiration", 3),
                    ("aqua_affinity", 1),
                ],
            ),
            ench(
                "netherite_chestplate",
                &[("protection", 4), ("unbreaking", 3), ("mending", 1)],
            ),
            ench(
                "netherite_leggings",
                &[
                    ("blast_protection", 4),
                    ("unbreaking", 3),
                    ("mending", 1),
                    ("swift_sneak", 3),
                ],
            ),
            ench(
                "netherite_boots",
                &[
                    ("protection", 4),
                    ("unbreaking", 3),
                    ("mending", 1),
                    ("feather_falling", 4),
                    ("depth_strider", 3),
                    ("soul_speed", 3),
                ],
            ),
            ench("shield", &[("unbreaking", 3), ("mending", 1)]),
            new("elytra", 1),
            ench(
                "netherite_sword",
                &[
                    ("sharpness", 5),
                    ("unbreaking", 3),
                    ("sweeping_edge", 3),
                    ("knockback", 1),
                ],
            ),
            ench(
                "netherite_axe",
                &[("sharpness", 5), ("efficiency", 5), ("unbreaking", 3)],
            ),
            ench("trident", &[("riptide", 3), ("impaling", 5), ("unbreaking", 3)]),
            ench("mace", &[("density", 5), ("unbreaking", 3)]),
            ench(
                "bow",
                &[
                    ("power", 5),
                    ("flame", 1),
                    ("punch", 2),
                    ("infinity", 1),
                    ("unbreaking", 3),
                ],
            ),
            PresetItem {
                charged: vec![
                    (
                        "minecraft:tipped_arrow".to_owned(),
                        Some("minecraft:slow_falling".to_owned()),
                    );
                    3
                ],
                ..ench(
                    "crossbow",
                    &[("multishot", 1), ("quick_charge", 3), ("unbreaking", 3)],
                )
            },
            ench("netherite_pickaxe", &[("efficiency", 5), ("unbreaking", 3)]),
            ench("netherite_shovel", &[("efficiency", 5), ("unbreaking", 3)]),
            ench(
                "netherite_spear",
                &[("lunge", 3), ("sharpness", 5), ("unbreaking", 3)],
            ),
            new("firework_rocket", 64),
            new("arrow", 64),
            new("spectral_arrow", 64),
        ],
        1 => vec![
            new("ender_pearl", 16),
            new("golden_apple", 64),
            new("enchanted_golden_apple", 64),
            new("obsidian", 64),
            new("end_crystal", 64),
            new("respawn_anchor", 64),
            new("glowstone", 64),
            new("totem_of_undying", 1),
            new("cobweb", 64),
            new("experience_bottle", 64),
            new("wind_charge", 64),
        ],
        2 => vec![
            brew("splash_potion", "strong_swiftness"),
            brew("splash_potion", "strong_strength"),
            brew("splash_potion", "strong_healing"),
            brew("splash_potion", "strong_harming"),
            brew("splash_potion", "slow_falling"),
            brew("splash_potion", "strong_turtle_master"),
            brew("splash_potion", "long_fire_resistance"),
            brew("splash_potion", "strong_regeneration"),
            brew("potion", "strong_swiftness"),
            brew("potion", "strong_strength"),
            brew("potion", "strong_turtle_master"),
        ],
        3 => vec![
            new("oak_log", 64),
            new("honey_block", 64),
            new("blue_ice", 64),
            new("sponge", 64),
            new("sand", 64),
            new("gravel", 64),
            new("crafting_table", 1),
            new("anvil", 1),
            new("ender_chest", 1),
            new("redstone_block", 64),
            new("shulker_box", 1),
            new("pointed_dripstone", 1),
            new("scaffolding", 64),
            new("end_rod", 64),
            new("armor_stand", 1),
            new("shears", 1),
        ],
        _ => Vec::new(),
    }
}

/// A preset of the first editor: changed items by the slot they replace in the kit.
pub fn from_changes(value: &serde_json::Value, kit: &KitDef) -> Option<Preset> {
    let changes: BTreeMap<usize, KitItemSpec> = serde_json::from_value(value.clone()).ok()?;
    let mut preset = Preset::from_kit(kit, 0);
    for (slot, spec) in &changes {
        let slot = u8::try_from(*slot).ok()?;
        preset.items.insert(slot, spec.into());
    }
    preset.valid(kit).then_some(preset)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kits::KitRegistry;

    fn kit() -> KitDef {
        KitRegistry::new().get("VANILLA").unwrap().clone()
    }

    fn table() -> &'static ItemTable {
        &crate::test_support::sim_ctx().globals.items
    }

    #[test]
    fn everything_offered_is_a_real_item_that_stays_valid() {
        let kit = kit();
        let mut preset = Preset::from_kit(&kit, 0);
        assert!(preset.valid(&kit), "the kit's own items");
        assert_eq!(preset.name, "이름 없는 킷 #1");
        for item in (0..CATEGORIES).flat_map(catalog) {
            let id = table().get(&item.item).unwrap_or_else(|| panic!("{}", item.item));
            if item.item != "minecraft:potion" {
                assert!(item.count <= table().info(id).max_stack_size, "{}", item.item);
            }
            for material in materials(&item.item) {
                assert!(table().get(&material).is_some(), "{material}");
            }
            if let Some(class) = Class::of(&item.item) {
                assert!(class.enchantments().len() <= 14, "two rows of seven");
                for (name, _) in &item.enchants {
                    let name = name.strip_prefix("minecraft:").unwrap();
                    assert!(class.enchantments().contains(&name), "{name} on {}", item.item);
                }
                for name in class.enchantments() {
                    let (_, icon) = enchantment(name).unwrap();
                    assert!(table().get(icon).is_some(), "{icon}");
                }
            }
            preset.items.insert(0, item.clone());
            assert!(preset.valid(&kit), "{}", item.item);
            let json = serde_json::to_value(&preset).unwrap();
            assert_eq!(serde_json::from_value::<Preset>(json).unwrap(), preset);
        }
        for (_, item) in TRIM_MATERIALS {
            assert!(table().get(item).is_some(), "{item}");
        }
    }

    #[test]
    fn foreign_items_levels_and_nesting_are_refused() {
        let kit = kit();
        let bad = |slot, item: PresetItem| {
            let mut p = Preset::from_kit(&kit, 0);
            p.items.insert(slot, item);
            !p.valid(&kit)
        };
        let sword = || PresetItem::new("netherite_sword", 1);
        assert!(!bad(0, sword()));
        assert!(bad(0, PresetItem::new("command_block", 1)));
        assert!(bad(0, PresetItem::new("elytra", 65)) && bad(0, PresetItem::new("elytra", 0)));
        assert!(bad(41, sword()) && bad(39, sword()) && bad(200, sword()));
        assert!(!bad(38, PresetItem::new("elytra", 1)));
        assert!(bad(0, PresetItem::ench("netherite_sword", &[("sharpness", 6)])));
        assert!(bad(
            0,
            PresetItem::ench("netherite_sword", &[("no_such_thing", 1)])
        ));
        let trim = Some(("netherite".to_owned(), "silence".to_owned()));
        assert!(bad(
            0,
            PresetItem {
                trim: trim.clone(),
                ..sword()
            }
        ));
        assert!(!bad(
            39,
            PresetItem {
                trim,
                ..PresetItem::new("diamond_helmet", 1)
            }
        ));
        assert!(bad(
            0,
            PresetItem {
                name: Some("§kabc".into()),
                ..sword()
            }
        ));
        let boxed = |slot, item| PresetItem {
            contents: BTreeMap::from([(slot, item)]),
            ..PresetItem::new("shulker_box", 1)
        };
        assert!(!bad(0, boxed(26, sword())));
        assert!(bad(0, boxed(27, sword())));
        assert!(
            bad(0, boxed(0, PresetItem::new("shulker_box", 1))),
            "no box in a box"
        );
        assert!(bad(
            0,
            PresetItem {
                contents: BTreeMap::from([(0, sword())]),
                ..sword()
            }
        ));
    }

    #[test]
    fn enchantments_cycle_and_never_conflict() {
        let mut helmet = PresetItem::new("netherite_helmet", 1);
        for level in [1, 2, 3, 4, 0, 1] {
            assert_eq!(helmet.cycle("protection"), Some(level));
        }
        assert_eq!(helmet.cycle("fire_protection"), None);
        assert_eq!(helmet.conflict("fire_protection"), Some("protection"));
        assert_eq!(helmet.cycle("sharpness"), None, "not for a helmet");
        assert_eq!(helmet.cycle("mending"), Some(1));
        assert_eq!(helmet.cycle("mending"), Some(0));
        assert!(conflicts("density", "breach") && conflicts("infinity", "mending"));
        assert!(!conflicts("loyalty", "channeling") && !conflicts("sharpness", "sharpness"));
        assert!(helmet.change_material("minecraft:turtle_helmet"));
        assert_eq!(helmet.level("protection"), 1);
        assert!(!helmet.change_material("minecraft:diamond_sword"));
        assert!(PresetItem::new("mace", 1).cycle("density").is_some());
        assert!(materials("minecraft:mace").is_empty() && materials("minecraft:arrow").is_empty());
    }

    #[test]
    fn names_keep_colour_codes_and_nothing_harmful() {
        assert_eq!(clean_name("  &c검 "), Some("&c검".into()));
        assert_eq!(clean_name("a§kb\n"), Some("akb".into()));
        assert_eq!(clean_name("&c&l "), None);
        assert_eq!(clean_name(&"가".repeat(80)).unwrap().chars().count(), NAME_MAX);
        let name = ampersand("&6금&l굵게&r 끝 & 끝 &z");
        assert_eq!(name.plain(), "금굵게 끝 & 끝 &z");
    }

    #[test]
    fn an_edit_of_the_old_editor_becomes_the_first_preset() {
        let kit = kit();
        let old = serde_json::json!({"3": {
            "item": "minecraft:mace", "count": 1, "enchants": [], "potion": null,
            "charged_projectiles": [], "display_name": null, "golden_head": false, "container": []
        }});
        let preset = from_changes(&old, &kit).unwrap();
        assert_eq!(preset.items[&3].item, "minecraft:mace");
        assert_eq!(
            preset.items.len(),
            Preset::from_kit(&kit, 0).items.len().max(preset.items.len())
        );
        assert!(from_changes(&serde_json::json!({"99": {}}), &kit).is_none());
    }
}
