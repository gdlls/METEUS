//! Item stacks: the server model, the encoding for each client protocol and the 1.21.5+
//! component hashes (`HashOps` with CRC32C) used to compare client-predicted stacks.
//!
//! Components are the subset METEUS produces; more are added with the vanilla item crates.
//! Defaults come from the item (max stack size, max damage); a stack stores only its patch.

use crate::effects::CustomPotion;
use mc_data::VersionData;
use mc_data::items::{ItemId, ItemTable};
use mc_nbt::{Compound, List, Tag};
use mc_proto::ProtocolVersion;
use mc_proto::buf::{Writer, put_nbt};
use mc_proto::packets::inventory::{ClientPatch, ClientStack, WireStack};
use mc_proto::packets::login::GameProfile;
use mc_text::{Component, layout};
use std::collections::HashMap;

mod fireworks;
pub use fireworks::{FireworkExplosion, FireworkShape, Fireworks};

/// One bee stored in a beehive (`minecraft:bees` list entry).
#[derive(Clone, Debug, PartialEq)]
pub struct Bee {
    pub entity_data: Compound,
    pub ticks_in_hive: i32,
    pub min_ticks_in_hive: i32,
}

/// One layer of `minecraft:banner_patterns`.
#[derive(Clone, Debug, PartialEq)]
pub struct BannerPatternLayer {
    /// Pattern registry key, or a direct pattern definition compound.
    pub pattern: Tag,
    /// Dye color name (`white`, `red`, ...).
    pub color: String,
}

/// A data component in a stack's patch.
#[derive(Clone, Debug, PartialEq)]
pub enum Comp {
    CustomName(Component),
    ItemName(Component),
    Lore(Vec<Component>),
    Profile(Box<GameProfile>),
    Damage(i32),
    MaxDamage(i32),
    MaxStackSize(i32),
    RepairCost(i32),
    Unbreakable,
    /// (enchantment key, level), in insertion order.
    Enchantments(Vec<(String, i32)>),
    /// `stored_enchantments` of enchanted books.
    StoredEnchantments(Vec<(String, i32)>),
    GlintOverride(bool),
    DyedColor(i32),
    CustomData(Compound),
    /// `potion_contents` with a built-in potion (e.g. `minecraft:strong_healing`).
    Potion(String),
    /// `container` (shulker box contents): (slot, stack). Server-side only until the item
    /// codec covers nested stacks: never sent, hashed or compared with client stacks.
    Container(Vec<(u8, ItemStack)>),
    ChargedProjectiles(Vec<ItemStack>),
    IntangibleProjectile,
    Fireworks(Fireworks),
    FireworkExplosion(FireworkExplosion),
    /// `bees` (beehive contents), in list order.
    Bees(Vec<Bee>),
    /// `banner_patterns` (banner layers), in layer order.
    BannerPatterns(Vec<BannerPatternLayer>),
    /// `note_block_sound` (sound event id of a player head).
    NoteBlockSound(String),
    /// `lock`: item predicate required to open a container.
    Lock(Compound),
    /// `container_loot`: unresolved loot table and seed (`0` = random).
    ContainerLoot {
        loot_table: String,
        seed: i64,
    },
    /// `block_state`: block state properties forced when placing the block.
    BlockState(Vec<(String, String)>),
    /// `trim` (armor trim) from the registries: (material key, pattern key).
    Trim {
        material: String,
        pattern: String,
    },
    /// What the client leaves out of the tooltip (`tooltip_display`, `hide_tooltip`, `HideFlags`).
    Tooltip(TooltipHide),
}

/// Parts of a tooltip that a menu icon does not show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TooltipHide {
    /// Attributes, enchantments, effects and other lines of the item itself.
    Details,
    /// No tooltip at all (filler panes).
    All,
}

/// Components hidden by [`TooltipHide::Details`] from 1.21.5 on.
const DETAIL_COMPONENTS: [&str; 10] = [
    "minecraft:attribute_modifiers",
    "minecraft:enchantments",
    "minecraft:stored_enchantments",
    "minecraft:unbreakable",
    "minecraft:dyed_color",
    "minecraft:trim",
    "minecraft:potion_contents",
    "minecraft:fireworks",
    "minecraft:charged_projectiles",
    "minecraft:container",
];

/// Component kinds, with their registry names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum CompKind {
    CustomName,
    ItemName,
    Lore,
    Profile,
    Damage,
    MaxDamage,
    MaxStackSize,
    RepairCost,
    Unbreakable,
    Enchantments,
    StoredEnchantments,
    GlintOverride,
    DyedColor,
    CustomData,
    PotionContents,
    /// Not in [`CompKind::ALL`]: has no protocol id, so it is never encoded.
    Container,
    ChargedProjectiles,
    IntangibleProjectile,
    Fireworks,
    FireworkExplosion,
    Bees,
    BannerPatterns,
    NoteBlockSound,
    Lock,
    ContainerLoot,
    BlockState,
    Trim,
    /// Not in [`CompKind::ALL`]: each protocol has its own component for it.
    Tooltip,
}

impl CompKind {
    pub const ALL: [CompKind; 26] = [
        CompKind::CustomName,
        CompKind::ItemName,
        CompKind::Lore,
        CompKind::Profile,
        CompKind::Damage,
        CompKind::MaxDamage,
        CompKind::MaxStackSize,
        CompKind::RepairCost,
        CompKind::Unbreakable,
        CompKind::Enchantments,
        CompKind::StoredEnchantments,
        CompKind::GlintOverride,
        CompKind::DyedColor,
        CompKind::CustomData,
        CompKind::PotionContents,
        CompKind::ChargedProjectiles,
        CompKind::IntangibleProjectile,
        CompKind::Fireworks,
        CompKind::FireworkExplosion,
        CompKind::Bees,
        CompKind::BannerPatterns,
        CompKind::NoteBlockSound,
        CompKind::Lock,
        CompKind::ContainerLoot,
        CompKind::BlockState,
        CompKind::Trim,
    ];

    pub fn name(self) -> &'static str {
        match self {
            CompKind::CustomName => "minecraft:custom_name",
            CompKind::ItemName => "minecraft:item_name",
            CompKind::Profile => "minecraft:profile",
            CompKind::Lore => "minecraft:lore",
            CompKind::Damage => "minecraft:damage",
            CompKind::MaxDamage => "minecraft:max_damage",
            CompKind::MaxStackSize => "minecraft:max_stack_size",
            CompKind::RepairCost => "minecraft:repair_cost",
            CompKind::Unbreakable => "minecraft:unbreakable",
            CompKind::Enchantments => "minecraft:enchantments",
            CompKind::StoredEnchantments => "minecraft:stored_enchantments",
            CompKind::GlintOverride => "minecraft:enchantment_glint_override",
            CompKind::DyedColor => "minecraft:dyed_color",
            CompKind::CustomData => "minecraft:custom_data",
            CompKind::PotionContents => "minecraft:potion_contents",
            CompKind::Container => "minecraft:container",
            CompKind::ChargedProjectiles => "minecraft:charged_projectiles",
            CompKind::IntangibleProjectile => "minecraft:intangible_projectile",
            CompKind::Fireworks => "minecraft:fireworks",
            CompKind::FireworkExplosion => "minecraft:firework_explosion",
            CompKind::Bees => "minecraft:bees",
            CompKind::BannerPatterns => "minecraft:banner_patterns",
            CompKind::NoteBlockSound => "minecraft:note_block_sound",
            CompKind::Lock => "minecraft:lock",
            CompKind::ContainerLoot => "minecraft:container_loot",
            CompKind::BlockState => "minecraft:block_state",
            CompKind::Trim => "minecraft:trim",
            CompKind::Tooltip => "minecraft:tooltip_display",
        }
    }
}

impl Comp {
    pub fn kind(&self) -> CompKind {
        match self {
            Comp::CustomName(_) => CompKind::CustomName,
            Comp::ItemName(_) => CompKind::ItemName,
            Comp::Profile(_) => CompKind::Profile,
            Comp::Lore(_) => CompKind::Lore,
            Comp::Damage(_) => CompKind::Damage,
            Comp::MaxDamage(_) => CompKind::MaxDamage,
            Comp::MaxStackSize(_) => CompKind::MaxStackSize,
            Comp::RepairCost(_) => CompKind::RepairCost,
            Comp::Unbreakable => CompKind::Unbreakable,
            Comp::Enchantments(_) => CompKind::Enchantments,
            Comp::StoredEnchantments(_) => CompKind::StoredEnchantments,
            Comp::GlintOverride(_) => CompKind::GlintOverride,
            Comp::DyedColor(_) => CompKind::DyedColor,
            Comp::CustomData(_) => CompKind::CustomData,
            Comp::Potion(_) => CompKind::PotionContents,
            Comp::Container(_) => CompKind::Container,
            Comp::ChargedProjectiles(_) => CompKind::ChargedProjectiles,
            Comp::IntangibleProjectile => CompKind::IntangibleProjectile,
            Comp::Fireworks(_) => CompKind::Fireworks,
            Comp::FireworkExplosion(_) => CompKind::FireworkExplosion,
            Comp::Bees(_) => CompKind::Bees,
            Comp::BannerPatterns(_) => CompKind::BannerPatterns,
            Comp::NoteBlockSound(_) => CompKind::NoteBlockSound,
            Comp::Lock(_) => CompKind::Lock,
            Comp::ContainerLoot { .. } => CompKind::ContainerLoot,
            Comp::BlockState(_) => CompKind::BlockState,
            Comp::Trim { .. } => CompKind::Trim,
            Comp::Tooltip(_) => CompKind::Tooltip,
        }
    }
}

/// An item stack. `count == 0` or air is empty.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ItemStack {
    pub item: ItemId,
    pub count: i32,
    /// Patch over the item's defaults, sorted by kind, one per kind.
    comps: Vec<Comp>,
}

impl ItemStack {
    pub const EMPTY: ItemStack = ItemStack {
        item: ItemId::AIR,
        count: 0,
        comps: Vec::new(),
    };

    pub fn new(item: ItemId, count: i32) -> Self {
        Self {
            item,
            count,
            comps: Vec::new(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.item == ItemId::AIR || self.count <= 0
    }

    /// Drops patch entries equal to the item's default component, as
    /// `PatchedDataComponentMap.set` does: a repair cost or damage of 0 set by a workstation
    /// must not keep the item from stacking or make every click of it look desynchronized.
    pub fn without_defaults(mut self, t: &ItemTable) -> Self {
        if self.is_empty() {
            return self;
        }
        let info = t.info(self.item);
        self.comps.retain(|c| match c {
            Comp::RepairCost(n) => *n != 0,
            Comp::Damage(n) => *n != 0 || info.max_damage <= 0,
            Comp::MaxDamage(n) => *n != info.max_damage,
            Comp::MaxStackSize(n) => *n != info.max_stack_size,
            Comp::Enchantments(l) | Comp::StoredEnchantments(l) => !l.is_empty(),
            _ => true,
        });
        self
    }

    /// Removes a component from the patch.
    pub fn remove(&mut self, k: CompKind) {
        self.comps.retain(|c| c.kind() != k);
    }

    pub fn with(mut self, c: Comp) -> Self {
        self.set(c);
        self
    }

    pub fn set(&mut self, mut c: Comp) {
        // A tooltip shows a line break as a symbol: each line has to be its own lore entry.
        if let Comp::Lore(lines) = &mut c
            && lines.iter().any(layout::has_break)
        {
            *lines = lines.iter().flat_map(layout::split_lines).collect();
        }
        let k = c.kind();
        match self.comps.binary_search_by_key(&k, Comp::kind) {
            Ok(i) => self.comps[i] = c,
            Err(i) => self.comps.insert(i, c),
        }
    }

    pub fn get(&self, k: CompKind) -> Option<&Comp> {
        self.comps
            .binary_search_by_key(&k, Comp::kind)
            .ok()
            .map(|i| &self.comps[i])
    }

    pub fn components(&self) -> &[Comp] {
        &self.comps
    }

    /// `ItemStack.getMaxStackSize`.
    pub fn max_stack_size(&self, t: &ItemTable) -> i32 {
        match self.get(CompKind::MaxStackSize) {
            Some(Comp::MaxStackSize(n)) => *n,
            _ => {
                if self.max_damage(t) > 0 {
                    1
                } else {
                    t.info(self.item).max_stack_size
                }
            }
        }
    }

    pub fn max_damage(&self, t: &ItemTable) -> i32 {
        match self.get(CompKind::MaxDamage) {
            Some(Comp::MaxDamage(n)) => *n,
            _ => t.info(self.item).max_damage,
        }
    }

    /// `ItemStack.nextDamageWillBreak`, also used by glider eligibility.
    pub fn next_damage_will_break(&self, t: &ItemTable) -> bool {
        let max = self.max_damage(t);
        let damage = match self.get(CompKind::Damage) {
            Some(Comp::Damage(n)) => *n,
            _ => 0,
        };
        max > 0 && self.get(CompKind::Unbreakable).is_none() && damage >= max - 1
    }

    /// `ItemStack.hasFoil`: an explicit glint override wins over enchantment entries.
    pub fn has_foil(&self) -> bool {
        if let Some(Comp::GlintOverride(glint)) = self.get(CompKind::GlintOverride) {
            return *glint;
        }
        matches!(self.get(CompKind::Enchantments), Some(Comp::Enchantments(entries)) if !entries.is_empty())
            || matches!(self.get(CompKind::StoredEnchantments), Some(Comp::StoredEnchantments(entries)) if !entries.is_empty())
    }

    pub fn is_stackable(&self, t: &ItemTable) -> bool {
        self.max_stack_size(t) > 1
    }

    /// `ItemStack.isSameItem`.
    pub fn same_item(&self, o: &ItemStack) -> bool {
        self.item == o.item
    }

    /// `ItemStack.isSameItemSameComponents`.
    pub fn same_item_same_components(&self, o: &ItemStack) -> bool {
        self.item == o.item && self.comps == o.comps
    }

    pub fn copy_with_count(&self, count: i32) -> ItemStack {
        if self.is_empty() {
            return ItemStack::EMPTY;
        }
        ItemStack {
            item: self.item,
            count,
            comps: self.comps.clone(),
        }
    }

    /// `ItemStack.split`: removes up to `n` and returns them.
    pub fn split(&mut self, n: i32) -> ItemStack {
        let n = n.min(self.count);
        let out = self.copy_with_count(n);
        self.shrink(n);
        out
    }

    pub fn grow(&mut self, n: i32) {
        self.count += n;
    }

    pub fn shrink(&mut self, n: i32) {
        self.count -= n;
        if self.count <= 0 {
            *self = ItemStack::EMPTY;
        }
    }

    /// Normalizes an emptied stack.
    pub fn normalized(self) -> ItemStack {
        if self.is_empty() { ItemStack::EMPTY } else { self }
    }
}

// ---------------------------------------------------------------- protocol tables

/// Ids of the components that hide tooltip lines.
#[derive(Clone, Debug, Default)]
struct TooltipIds {
    /// `tooltip_display` (1.21.5+).
    display: Option<i32>,
    /// Tooltips wrap long lines unless told not to (26.4+).
    splits: bool,
    /// The [`DETAIL_COMPONENTS`] this protocol has.
    details: Vec<(i32, &'static str)>,
    /// `hide_tooltip`, `hide_additional_tooltip`, `attribute_modifiers` (1.20.5 to 1.21.4).
    unit: [Option<i32>; 3],
}

/// Item and component ids of one client protocol.
#[derive(Clone, Debug)]
pub struct ItemProtocol {
    pub version: ProtocolVersion,
    items: Vec<i32>,
    is_fallback: Vec<bool>,
    /// Default `ItemStack.getMaxStackSize` of each server item id.
    max_stack_sizes: Vec<i32>,
    items_back: HashMap<i32, ItemId>,
    item_names: Vec<String>,
    /// Korean names of the items 1.20.4 does not have.
    korean_names: HashMap<String, String>,
    comp_ids: HashMap<CompKind, i32>,
    comp_back: HashMap<i32, CompKind>,
    tooltip: TooltipIds,
    trim_materials: HashMap<String, i32>,
    trim_patterns: HashMap<String, i32>,
    enchantments: HashMap<String, i32>,
    potions: HashMap<String, i32>,
    mob_effects: HashMap<String, i32>,
    banner_patterns: HashMap<String, i32>,
    entity_types: HashMap<String, i32>,
}

impl ItemProtocol {
    pub fn new(table: &ItemTable, d: &VersionData, version: ProtocolVersion) -> Self {
        let items = table.remap_to(d);
        let is_fallback = vec![false; items.len()];
        Self::from_mapped(table, d, version, items, is_fallback)
    }

    pub fn new_with_via(
        table: &ItemTable,
        d: &VersionData,
        version: ProtocolVersion,
        data_dir: &std::path::Path,
    ) -> Result<Self, String> {
        let (items, is_fallback) = table
            .remap_to_with_fallbacks(data_dir, d, version.number())
            .map_err(|e| e.to_string())?;
        let path = mc_data::reference_dir(data_dir).join("names_ko.json");
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(Self {
            korean_names: serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?,
            ..Self::from_mapped(table, d, version, items, is_fallback)
        })
    }

    fn from_mapped(
        table: &ItemTable,
        d: &VersionData,
        version: ProtocolVersion,
        items: Vec<i32>,
        is_fallback: Vec<bool>,
    ) -> Self {
        let mut comp_ids = HashMap::new();
        let mut comp_back = HashMap::new();
        for k in CompKind::ALL {
            if let Some(id) = d.static_id("minecraft:data_component_type", k.name()) {
                comp_ids.insert(k, id);
                comp_back.insert(id, k);
            }
        }
        let comp = |name: &str| d.static_id("minecraft:data_component_type", name);
        let tooltip = TooltipIds {
            display: comp("minecraft:tooltip_display"),
            splits: version >= ProtocolVersion::V778,
            details: DETAIL_COMPONENTS
                .iter()
                .filter_map(|&n| comp(n).map(|id| (id, n)))
                .collect(),
            unit: [
                comp("minecraft:hide_tooltip"),
                comp("minecraft:hide_additional_tooltip"),
                comp("minecraft:attribute_modifiers"),
            ],
        };
        let synced = |registry: &str| {
            d.synced(registry).map_or_else(HashMap::new, |r| {
                r.entries
                    .iter()
                    .enumerate()
                    .map(|(i, (n, _))| (n.clone(), i as i32))
                    .collect()
            })
        };
        let (trim_materials, trim_patterns) = (
            synced("minecraft:trim_material"),
            synced("minecraft:trim_pattern"),
        );
        let enchantments = match d.synced("minecraft:enchantment") {
            Some(r) => r
                .entries
                .iter()
                .enumerate()
                .map(|(i, (n, _))| (n.clone(), i as i32))
                .collect(),
            None => d
                .static_ids
                .get("minecraft:enchantment")
                .cloned()
                .unwrap_or_default(),
        };
        Self {
            version,
            items,
            is_fallback,
            max_stack_sizes: (0..table.len())
                .map(|id| table.info(ItemId(id as u16)).max_stack_size)
                .collect(),
            items_back: table.remap_from(d),
            item_names: (0..table.len())
                .map(|id| table.info(ItemId(id as u16)).name.clone())
                .collect(),
            korean_names: HashMap::new(),
            comp_ids,
            comp_back,
            tooltip,
            trim_materials,
            trim_patterns,
            enchantments,
            potions: d.static_ids.get("minecraft:potion").cloned().unwrap_or_default(),
            mob_effects: d
                .static_ids
                .get("minecraft:mob_effect")
                .cloned()
                .unwrap_or_default(),
            banner_patterns: match d.synced("minecraft:banner_pattern") {
                Some(r) => r
                    .entries
                    .iter()
                    .enumerate()
                    .map(|(i, (n, _))| (n.clone(), i as i32))
                    .collect(),
                None => d
                    .static_ids
                    .get("minecraft:banner_pattern")
                    .cloned()
                    .unwrap_or_default(),
            },
            entity_types: d
                .static_ids
                .get("minecraft:entity_type")
                .cloned()
                .unwrap_or_default(),
        }
    }

    pub fn item_id(&self, item: ItemId) -> i32 {
        self.items.get(item.0 as usize).copied().unwrap_or(0)
    }

    pub fn item_from(&self, protocol_id: i32) -> Option<ItemId> {
        self.items_back.get(&protocol_id).copied()
    }

    /// `minecraft:enchantment` registry id of a key in this protocol.
    pub fn enchantment_id(&self, key: &str) -> Option<i32> {
        self.enchantments.get(key).copied()
    }

    pub fn comp_id(&self, k: CompKind) -> Option<i32> {
        self.comp_ids.get(&k).copied()
    }

    // ------------------------------------------------------------ encoding

    /// The Korean name of an item newer than 1.20.4.
    pub fn new_item_name(&self, item: ItemId) -> Option<&str> {
        let raw = self.item_names.get(item.0 as usize)?;
        self.korean_names.get(raw).map(String::as_str)
    }

    /// Names an item this client can only show as another one.
    fn effective_stack<'a>(&self, s: &'a ItemStack) -> std::borrow::Cow<'a, ItemStack> {
        let fallback = self.is_fallback.get(s.item.0 as usize).copied().unwrap_or(false);
        if fallback
            && s.get(CompKind::CustomName).is_none()
            && s.get(CompKind::ItemName).is_none()
            && let Some(name) = self.new_item_name(s.item)
        {
            return std::borrow::Cow::Owned(s.clone().with(Comp::ItemName(Component::text(name))));
        }
        std::borrow::Cow::Borrowed(s)
    }

    pub fn encode(&self, s: &ItemStack) -> Option<WireStack> {
        if s.is_empty() {
            return None;
        }
        let id = self.item_id(s.item);
        if id == 0 {
            return None;
        }
        let eff = self.effective_stack(s);
        let data = if self.version >= ProtocolVersion::V766 {
            self.encode_patch(&eff)
        } else {
            self.encode_nbt(&eff)
        };
        Some(WireStack {
            id,
            count: s.count,
            data,
        })
    }

    /// The tooltip rule of a stack on this protocol, and its `tooltip_display` id from 1.21.5 on.
    /// 26.4 wraps tooltip lines unless told not to, which would break the layout of our lore.
    fn tooltip_rule(&self, s: &ItemStack) -> Option<(i32, Option<TooltipHide>, bool)> {
        let id = self.tooltip.display?;
        let hide = match s.get(CompKind::Tooltip) {
            Some(Comp::Tooltip(hide)) => Some(*hide),
            _ => None,
        };
        let unsplit = self.tooltip.splits
            && s.comps
                .iter()
                .any(|c| matches!(c, Comp::Lore(_) | Comp::CustomName(_) | Comp::ItemName(_)));
        (unsplit || hide.is_some()).then_some((id, hide, unsplit))
    }

    /// Writes the components that carry the tooltip rule; returns how many.
    fn encode_tooltip(&self, s: &ItemStack, entries: &mut Vec<u8>) -> i32 {
        if let Some((id, hide, unsplit)) = self.tooltip_rule(s) {
            entries.put_varint(id);
            if self.tooltip.splits {
                entries.put_bool(!unsplit);
            }
            entries.put_bool(hide == Some(TooltipHide::All));
            let details: &[_] = match hide {
                Some(TooltipHide::Details) => &self.tooltip.details,
                _ => &[],
            };
            entries.put_varint(details.len() as i32);
            for (id, _) in details {
                entries.put_varint(*id);
            }
            return 1;
        }
        if self.tooltip.display.is_some() {
            return 0;
        }
        let [all, additional, attributes] = self.tooltip.unit;
        match s.get(CompKind::Tooltip) {
            Some(Comp::Tooltip(TooltipHide::All)) => all.map_or(0, |id| {
                entries.put_varint(id);
                1
            }),
            Some(Comp::Tooltip(TooltipHide::Details)) => {
                let mut n = 0;
                if let Some(id) = additional {
                    entries.put_varint(id);
                    n += 1;
                }
                if let Some(id) = attributes {
                    // No modifiers, not shown.
                    entries.put_varint(id);
                    entries.put_varint(0);
                    entries.put_bool(false);
                    n += 1;
                }
                n
            }
            _ => 0,
        }
    }

    fn hash_tooltip(&self, s: &ItemStack) -> Option<(i32, i32)> {
        let (id, hide, unsplit) = self.tooltip_rule(s)?;
        let mut fields = Vec::new();
        if unsplit {
            fields.push((hash::string("split_lines"), hash::boolean(false)));
        }
        match hide {
            Some(TooltipHide::All) => fields.push((hash::string("hide_tooltip"), hash::boolean(true))),
            Some(TooltipHide::Details) => {
                let names: Vec<u32> = self.tooltip.details.iter().map(|d| hash::string(d.1)).collect();
                fields.push((hash::string("hidden_components"), hash::list(&names)));
            }
            None => {}
        }
        Some((id, hash::map(fields) as i32))
    }

    /// Protocol ids of a trim, when this client knows both parts.
    fn trim_ids(&self, material: &str, pattern: &str) -> Option<(i32, i32)> {
        Some((
            *self.trim_materials.get(material)?,
            *self.trim_patterns.get(pattern)?,
        ))
    }

    /// Whether this client protocol has a stream codec for the component value.
    fn can_encode(&self, c: &Comp) -> bool {
        match c {
            // 1.21.2 (V768) changed `lock` from a legacy string key to an item predicate compound.
            Comp::Lock(_) => self.version >= ProtocolVersion::V768,
            // 1.20.5 to 1.21.1 have no `bolt` and `flow`.
            Comp::Trim { material, pattern } => self.trim_ids(material, pattern).is_some(),
            _ => true,
        }
    }

    fn encode_patch(&self, s: &ItemStack) -> Vec<u8> {
        let v = self.version;
        let p = v.number();
        let modern = v >= ProtocolVersion::V770;
        let mut entries = Vec::new();
        let mut n = 0;
        for c in &s.comps {
            let Some(type_id) = self.comp_id(c.kind()) else {
                continue;
            };
            if !self.can_encode(c) {
                continue;
            }
            entries.put_varint(type_id);
            n += 1;
            match c {
                Comp::CustomName(t) | Comp::ItemName(t) => put_nbt(&mut entries, Some(&t.to_nbt(p))),
                Comp::Profile(profile) => {
                    if v >= ProtocolVersion::V773 {
                        entries.put_bool(true);
                        profile.write(&mut entries);
                        // No texture, cape, elytra or model overrides.
                        entries.extend([0; 4]);
                    } else {
                        entries.put_bool(true);
                        entries.put_string(&profile.name);
                        entries.put_bool(true);
                        entries.put_uuid(profile.id);
                        entries.put_varint(profile.properties.len() as i32);
                        for property in &profile.properties {
                            entries.put_string(&property.name);
                            entries.put_string(&property.value);
                            entries.put_bool(property.signature.is_some());
                            if let Some(sig) = &property.signature {
                                entries.put_string(sig);
                            }
                        }
                    }
                }
                Comp::Lore(lines) => {
                    entries.put_varint(lines.len() as i32);
                    for l in lines {
                        put_nbt(&mut entries, Some(&l.to_nbt(p)));
                    }
                }
                Comp::Damage(x) | Comp::MaxDamage(x) | Comp::MaxStackSize(x) | Comp::RepairCost(x) => {
                    entries.put_varint(*x)
                }
                Comp::Unbreakable => {
                    if !modern {
                        entries.put_bool(true); // show_in_tooltip
                    }
                }
                Comp::Enchantments(list) | Comp::StoredEnchantments(list) => {
                    let known: Vec<(i32, i32)> = list
                        .iter()
                        .filter_map(|(k, l)| self.enchantments.get(k).map(|&id| (id, *l)))
                        .collect();
                    entries.put_varint(known.len() as i32);
                    for (id, l) in known {
                        entries.put_varint(id);
                        entries.put_varint(l);
                    }
                    if !modern {
                        entries.put_bool(true);
                    }
                }
                Comp::GlintOverride(b) => entries.put_bool(*b),
                Comp::DyedColor(rgb) => {
                    entries.put_i32(*rgb);
                    if !modern {
                        entries.put_bool(true);
                    }
                }
                Comp::CustomData(c) => put_nbt(&mut entries, Some(&Tag::Compound(c.clone()))),
                Comp::Potion(name) => {
                    // potion, custom color, custom effects, (1.21.2+) custom name
                    match self.potions.get(name) {
                        Some(id) => {
                            entries.put_bool(true);
                            entries.put_varint(*id);
                        }
                        None => entries.put_bool(false),
                    }
                    let mix = CustomPotion::find(name);
                    entries.put_bool(mix.is_some());
                    if let Some(mix) = mix {
                        entries.put_i32(mix.color);
                    }
                    let effects: Vec<_> = mix
                        .into_iter()
                        .flat_map(|mix| mix.effects)
                        .filter_map(|&(id, amp, ticks)| Some((*self.mob_effects.get(id)?, amp, ticks)))
                        .collect();
                    entries.put_varint(effects.len() as i32);
                    for (id, amplifier, ticks) in effects {
                        entries.put_varint(id);
                        entries.put_varint(i32::from(amplifier));
                        entries.put_varint(ticks);
                        // Not ambient, particles, icon, no hidden effect.
                        for flag in [false, true, true, false] {
                            entries.put_bool(flag);
                        }
                    }
                    if v >= ProtocolVersion::V768 {
                        entries.put_bool(false);
                    }
                }
                Comp::Container(_) | Comp::Tooltip(_) => {}
                Comp::Trim { material, pattern } => {
                    if let Some((material, pattern)) = self.trim_ids(material, pattern) {
                        entries.put_varint(material + 1);
                        entries.put_varint(pattern + 1);
                    }
                    if !modern {
                        entries.put_bool(true);
                    }
                }
                Comp::Fireworks(fireworks) => fireworks.encode(&mut entries),
                Comp::FireworkExplosion(explosion) => explosion.encode(&mut entries),
                // No explicit stream codec: vanilla falls back to Unit.CODEC as NBT.
                Comp::IntangibleProjectile => put_nbt(&mut entries, Some(&Tag::Compound(Compound::new()))),
                Comp::ChargedProjectiles(stacks) => {
                    let known: Vec<_> = stacks.iter().filter_map(|stack| self.encode(stack)).collect();
                    entries.put_varint(known.len() as i32);
                    for stack in known {
                        mc_proto::packets::inventory::put_template(&mut entries, &stack, v);
                    }
                }
                Comp::Bees(bees) => {
                    if v >= ProtocolVersion::V773 {
                        let known: Vec<(i32, Compound, i32, i32)> = bees
                            .iter()
                            .filter_map(|bee| {
                                let key = bee.entity_data.get_str("id")?;
                                let type_id = *self.entity_types.get(key)?;
                                let mut tag = bee.entity_data.clone();
                                tag.remove("id");
                                Some((type_id, tag, bee.ticks_in_hive, bee.min_ticks_in_hive))
                            })
                            .collect();
                        entries.put_varint(known.len() as i32);
                        for (type_id, tag, ticks_in_hive, min_ticks_in_hive) in known {
                            entries.put_varint(type_id);
                            put_nbt(&mut entries, Some(&Tag::Compound(tag)));
                            entries.put_varint(ticks_in_hive);
                            entries.put_varint(min_ticks_in_hive);
                        }
                    } else {
                        entries.put_varint(bees.len() as i32);
                        for bee in bees {
                            put_nbt(&mut entries, Some(&Tag::Compound(bee.entity_data.clone())));
                            entries.put_varint(bee.ticks_in_hive);
                            entries.put_varint(bee.min_ticks_in_hive);
                        }
                    }
                }
                Comp::BannerPatterns(layers) => {
                    let known: Vec<(&Tag, i32)> = layers
                        .iter()
                        .filter_map(|layer| {
                            let color = dye_id(&layer.color)?;
                            let known = match &layer.pattern {
                                Tag::String(key) => self.banner_patterns.contains_key(key),
                                Tag::Compound(c) => {
                                    c.get_str("asset_id").is_some() && c.get_str("translation_key").is_some()
                                }
                                _ => false,
                            };
                            known.then_some((&layer.pattern, color))
                        })
                        .collect();
                    entries.put_varint(known.len() as i32);
                    for (pattern, color) in known {
                        match pattern {
                            Tag::String(key) => {
                                if let Some(&id) = self.banner_patterns.get(key) {
                                    entries.put_varint(id + 1);
                                }
                            }
                            Tag::Compound(c) => {
                                entries.put_varint(0);
                                entries.put_string(c.get_str("asset_id").unwrap_or(""));
                                entries.put_string(c.get_str("translation_key").unwrap_or(""));
                            }
                            _ => {}
                        }
                        entries.put_varint(color);
                    }
                }
                Comp::NoteBlockSound(sound) => entries.put_string(sound),
                Comp::Lock(c) => put_nbt(&mut entries, Some(&Tag::Compound(c.clone()))),
                Comp::ContainerLoot { loot_table, seed } => {
                    let mut tag = Compound::new();
                    tag.insert("loot_table", loot_table.as_str());
                    if *seed != 0 {
                        tag.insert("seed", *seed);
                    }
                    put_nbt(&mut entries, Some(&Tag::Compound(tag)));
                }
                Comp::BlockState(props) => {
                    entries.put_varint(props.len() as i32);
                    for (key, value) in props {
                        entries.put_string(key);
                        entries.put_string(value);
                    }
                }
            }
        }
        n += self.encode_tooltip(s, &mut entries);
        let mut out = Vec::with_capacity(entries.len() + 2);
        out.put_varint(n);
        out.put_varint(0);
        out.extend_from_slice(&entries);
        out
    }

    /// 1.20.4 item NBT (what ViaBackwards produces for these components).
    fn encode_nbt(&self, s: &ItemStack) -> Vec<u8> {
        let tag = legacy_nbt(s, &self.item_names);
        if tag.is_empty() {
            return Vec::new();
        }
        let mut out = Vec::new();
        put_nbt(&mut out, Some(&Tag::Compound(tag)));
        out
    }

    // ------------------------------------------------------------ client stacks

    /// `HashedStack.matches` / `ItemStack.matches` for a stack the client reported.
    pub fn matches(&self, client: &ClientStack, s: &ItemStack) -> bool {
        match client {
            ClientStack::Empty => s.is_empty(),
            ClientStack::Item { id, count, patch } => {
                if s.is_empty() || *count != s.count || self.item_id(s.item) != *id {
                    return false;
                }
                let eff = self.effective_stack(s);
                self.matches_patch(patch, eff.as_ref()) || self.matches_patch(patch, s)
            }
        }
    }

    fn matches_patch(&self, patch: &ClientPatch, s: &ItemStack) -> bool {
        match patch {
            ClientPatch::None => s
                .comps
                .iter()
                .all(|c| self.comp_id(c.kind()).is_none() && !matches!(c, Comp::Tooltip(_))),
            ClientPatch::Nbt(t) => Tag::Compound(legacy_nbt(s, &self.item_names)) == *t,
            ClientPatch::Hashed { added, removed } => {
                if !removed.is_empty() {
                    return false;
                }
                let mut mine: Vec<(i32, i32)> = s
                    .comps
                    .iter()
                    .filter(|c| self.can_encode(c))
                    .filter_map(|c| {
                        self.comp_id(c.kind())
                            .map(|id| (id, hash_comp(c, &self.item_names, self.version)))
                    })
                    .collect();
                mine.extend(self.hash_tooltip(s));
                let mut theirs = added.clone();
                mine.sort_unstable();
                theirs.sort_unstable();
                mine == theirs
            }
        }
    }

    /// A server stack from a client stack, when the client stack is fully known
    /// (creative mode). Hashed or unknown components and invalid counts give `None`.
    pub fn decode_plain(&self, client: &ClientStack) -> Option<ItemStack> {
        match client {
            ClientStack::Empty => Some(ItemStack::EMPTY),
            ClientStack::Item {
                id,
                count,
                patch: ClientPatch::None,
            } => {
                let item = self.item_from(*id)?;
                let max = self.max_stack_sizes.get(item.0 as usize).copied().unwrap_or(64);
                if *count <= 0 || *count > max {
                    return None;
                }
                Some(ItemStack::new(item, *count))
            }
            _ => None,
        }
    }

    pub fn comp_from(&self, id: i32) -> Option<CompKind> {
        self.comp_back.get(&id).copied()
    }

    /// Registry key of an enchantment id in this protocol.
    pub fn enchantment_key(&self, id: i32) -> Option<&str> {
        self.enchantments
            .iter()
            .find(|(_, v)| **v == id)
            .map(|(k, _)| k.as_str())
    }
}

/// `DyeColor` enum ids (`white` = 0 .. `black` = 15).
const DYES: [&str; 16] = [
    "white",
    "orange",
    "magenta",
    "light_blue",
    "yellow",
    "lime",
    "pink",
    "gray",
    "light_gray",
    "cyan",
    "purple",
    "blue",
    "brown",
    "green",
    "red",
    "black",
];

fn dye_id(name: &str) -> Option<i32> {
    let name = name.strip_prefix("minecraft:").unwrap_or(name);
    DYES.iter().position(|dye| *dye == name).map(|i| i as i32)
}

/// One `minecraft:bees` entry as the component codec's NBT form.
fn bee_tag(bee: &Bee) -> Compound {
    let mut tag = Compound::new();
    tag.insert("entity_data", Tag::Compound(bee.entity_data.clone()));
    tag.insert("min_ticks_in_hive", bee.min_ticks_in_hive);
    tag.insert("ticks_in_hive", bee.ticks_in_hive);
    tag
}

fn profile_id(profile: &GameProfile) -> Vec<i32> {
    profile
        .id
        .as_bytes()
        .chunks_exact(4)
        .map(|b| i32::from_be_bytes([b[0], b[1], b[2], b[3]]))
        .collect()
}

fn legacy_nbt(s: &ItemStack, names: &[String]) -> Compound {
    let mut tag = Compound::new();
    let mut display = Compound::new();
    for c in &s.comps {
        match c {
            Comp::Profile(profile) => {
                let mut owner = Compound::new();
                owner.insert("Name", profile.name.as_str());
                owner.insert("Id", Tag::IntArray(profile_id(profile)));
                let mut properties = Compound::new();
                for prop in &profile.properties {
                    let mut values = List::new();
                    let mut data = Compound::new();
                    data.insert("Value", prop.value.as_str());
                    if let Some(sig) = &prop.signature {
                        data.insert("Signature", sig.as_str());
                    }
                    values.push(Tag::Compound(data));
                    properties.insert(prop.name.as_str(), values);
                }
                if !profile.properties.is_empty() {
                    owner.insert("Properties", properties);
                }
                tag.insert("SkullOwner", owner);
            }
            Comp::CustomName(t) => {
                display.insert("Name", t.to_json(765));
            }
            Comp::ItemName(t) => {
                if s.get(CompKind::CustomName).is_none() {
                    let plain = Component::empty().italic(false).append(t.clone());
                    display.insert("Name", plain.to_json(765));
                }
            }
            Comp::Lore(lines) => {
                let mut l = List::new();
                for line in lines {
                    l.push(Tag::String(line.to_json(765)));
                }
                display.insert("Lore", l);
            }
            Comp::Damage(d) => {
                tag.insert("Damage", *d);
            }
            Comp::RepairCost(r) => {
                tag.insert("RepairCost", *r);
            }
            Comp::Unbreakable => {
                tag.insert("Unbreakable", 1i8);
            }
            Comp::Enchantments(list) | Comp::StoredEnchantments(list) => {
                let mut l = List::new();
                for (k, lvl) in list {
                    let mut e = Compound::new();
                    e.insert("id", k.as_str());
                    e.insert("lvl", *lvl as i16);
                    l.push(Tag::Compound(e));
                }
                let key = if matches!(c, Comp::StoredEnchantments(_)) {
                    "StoredEnchantments"
                } else {
                    "Enchantments"
                };
                tag.insert(key, l);
            }
            Comp::DyedColor(rgb) => {
                display.insert("color", *rgb);
            }
            Comp::CustomData(c) => {
                for (k, v) in c.iter() {
                    tag.insert(k, v.clone());
                }
            }
            Comp::Potion(name) => {
                let Some(mix) = CustomPotion::find(name) else {
                    tag.insert("Potion", name.as_str());
                    continue;
                };
                tag.insert("CustomPotionColor", mix.color);
                let mut effects = List::new();
                for &(id, amplifier, ticks) in mix.effects {
                    let mut effect = Compound::new();
                    effect.insert("id", id);
                    effect.insert("amplifier", amplifier);
                    effect.insert("duration", ticks);
                    effect.insert("show_particles", 1i8);
                    effect.insert("show_icon", 1i8);
                    effects.push(Tag::Compound(effect));
                }
                tag.insert("custom_potion_effects", effects);
            }
            Comp::Fireworks(fireworks) => {
                tag.insert("Fireworks", fireworks.legacy());
            }
            Comp::FireworkExplosion(explosion) => {
                tag.insert("Explosion", explosion.legacy());
            }
            Comp::ChargedProjectiles(stacks) => {
                let projectiles: List = stacks
                    .iter()
                    .filter(|stack| !stack.is_empty())
                    .map(|stack| {
                        let mut entry = Compound::new();
                        entry.insert("id", names[stack.item.0 as usize].as_str());
                        entry.insert("Count", stack.count as i8);
                        let nested = legacy_nbt(stack, names);
                        if !nested.is_empty() {
                            entry.insert("tag", nested);
                        }
                        Tag::Compound(entry)
                    })
                    .collect();
                tag.insert("Charged", (!projectiles.is_empty()) as i8);
                tag.insert("ChargedProjectiles", projectiles);
            }
            // An entry without an id glints and adds no line.
            Comp::GlintOverride(true) if s.get(CompKind::Enchantments).is_none() => {
                let mut l = List::new();
                l.push(Tag::Compound(Compound::new()));
                tag.insert("Enchantments", l);
            }
            Comp::Trim { material, pattern } => {
                let mut trim = Compound::new();
                trim.insert("material", material.as_str());
                trim.insert("pattern", pattern.as_str());
                tag.insert("Trim", trim);
            }
            Comp::Tooltip(_) => {
                tag.insert("HideFlags", 255);
            }
            Comp::MaxDamage(_)
            | Comp::MaxStackSize(_)
            | Comp::GlintOverride(_)
            | Comp::Container(_)
            | Comp::IntangibleProjectile
            | Comp::Bees(_)
            | Comp::BannerPatterns(_)
            | Comp::NoteBlockSound(_)
            | Comp::Lock(_)
            | Comp::ContainerLoot { .. }
            | Comp::BlockState(_) => {}
        }
    }
    if !display.is_empty() {
        tag.insert("display", display);
    }
    tag
}

// ---------------------------------------------------------------- HashOps (CRC32C)

/// Port of `net.minecraft.util.HashOps` over CRC32C (Guava `Hashing.crc32c()`; Guava
/// hashers write numbers little-endian and `HashCode.asBytes()` is little-endian).
pub mod hash {
    fn crc(bytes: &[u8]) -> u32 {
        crc32c::crc32c(bytes)
    }

    pub fn byte(v: i8) -> u32 {
        crc(&[6, v as u8])
    }
    pub fn short(v: i16) -> u32 {
        let b = v.to_le_bytes();
        crc(&[7, b[0], b[1]])
    }
    pub fn int(v: i32) -> u32 {
        let mut b = [8u8; 5];
        b[1..].copy_from_slice(&v.to_le_bytes());
        crc(&b)
    }
    pub fn long(v: i64) -> u32 {
        let mut b = [9u8; 9];
        b[1..].copy_from_slice(&v.to_le_bytes());
        crc(&b)
    }
    pub fn float(v: f32) -> u32 {
        let mut b = [10u8; 5];
        b[1..].copy_from_slice(&v.to_bits().to_le_bytes());
        crc(&b)
    }
    pub fn double(v: f64) -> u32 {
        let mut b = [11u8; 9];
        b[1..].copy_from_slice(&v.to_bits().to_le_bytes());
        crc(&b)
    }
    /// `putInt(length)` then `putUnencodedChars` (UTF-16 code units, little-endian).
    pub fn string(s: &str) -> u32 {
        let units: Vec<u16> = s.encode_utf16().collect();
        let mut b = Vec::with_capacity(5 + units.len() * 2);
        b.push(12);
        b.extend_from_slice(&(units.len() as i32).to_le_bytes());
        for u in units {
            b.extend_from_slice(&u.to_le_bytes());
        }
        crc(&b)
    }
    pub fn boolean(v: bool) -> u32 {
        crc(&[13, v as u8])
    }
    pub fn empty_map() -> u32 {
        crc(&[2, 3])
    }
    pub fn list(items: &[u32]) -> u32 {
        let mut b = Vec::with_capacity(2 + items.len() * 4);
        b.push(4);
        for h in items {
            b.extend_from_slice(&h.to_le_bytes());
        }
        b.push(5);
        crc(&b)
    }
    /// Entries sorted by (key, value) as unsigned 32-bit values (`HashCode.padToLong`).
    pub fn map(mut entries: Vec<(u32, u32)>) -> u32 {
        entries.sort_unstable();
        let mut b = Vec::with_capacity(2 + entries.len() * 8);
        b.push(2);
        for (k, v) in entries {
            b.extend_from_slice(&k.to_le_bytes());
            b.extend_from_slice(&v.to_le_bytes());
        }
        b.push(3);
        crc(&b)
    }
    pub fn byte_array(v: &[i8]) -> u32 {
        let mut b = Vec::with_capacity(2 + v.len());
        b.push(14);
        b.extend(v.iter().map(|x| *x as u8));
        b.push(15);
        crc(&b)
    }
    pub fn int_array(v: &[i32]) -> u32 {
        let mut b = vec![16];
        for x in v {
            b.extend_from_slice(&x.to_le_bytes());
        }
        b.push(17);
        crc(&b)
    }
    pub fn long_array(v: &[i64]) -> u32 {
        let mut b = vec![18];
        for x in v {
            b.extend_from_slice(&x.to_le_bytes());
        }
        b.push(19);
        crc(&b)
    }
}

/// Hash of an NBT value as `NbtOps.convertTo(HashOps)` produces it.
pub fn hash_nbt(t: &Tag) -> u32 {
    match t {
        Tag::Byte(v) => hash::byte(*v),
        Tag::Short(v) => hash::short(*v),
        Tag::Int(v) => hash::int(*v),
        Tag::Long(v) => hash::long(*v),
        Tag::Float(v) => hash::float(*v),
        Tag::Double(v) => hash::double(*v),
        Tag::ByteArray(v) => hash::byte_array(v),
        Tag::String(s) => hash::string(s),
        Tag::List(l) => hash::list(&l.iter().map(hash_nbt).collect::<Vec<_>>()),
        Tag::Compound(c) => hash::map(c.iter().map(|(k, v)| (hash::string(k), hash_nbt(v))).collect()),
        Tag::IntArray(v) => hash::int_array(v),
        Tag::LongArray(v) => hash::long_array(v),
    }
}

/// Hash of a text component in its codec form (1.21.5+ field names): a plain unstyled
/// text collapses to a string; style flags are booleans.
pub fn hash_text(c: &Component) -> u32 {
    hash_text_tag(&c.to_nbt(ProtocolVersion::V774.number()))
}

/// Hash of a text component given in its 1.21.5+ network NBT form.
pub fn hash_text_tag(t: &Tag) -> u32 {
    match t {
        Tag::String(s) => hash::string(s),
        Tag::Byte(b) => hash::boolean(*b != 0),
        Tag::List(l) => hash::list(&l.iter().map(hash_text_tag).collect::<Vec<_>>()),
        Tag::Compound(c) => {
            // Child components collapse to strings when plain, like the codec does.
            hash::map(
                c.iter()
                    .map(|(k, v)| (hash::string(k), hash_text_value(v)))
                    .collect(),
            )
        }
        other => hash_nbt(other),
    }
}

fn hash_text_value(t: &Tag) -> u32 {
    match t {
        Tag::Compound(c) if c.len() == 1 => match c.get("text") {
            Some(Tag::String(s)) => hash::string(s),
            _ => hash_text_tag(t),
        },
        Tag::List(l) => hash::list(&l.iter().map(hash_text_value).collect::<Vec<_>>()),
        _ => hash_text_tag(t),
    }
}

/// `TypedDataComponent.encodeValue(HashOps)` as the int the client sends.
fn hash_comp(c: &Comp, names: &[String], v: ProtocolVersion) -> i32 {
    (match c {
        Comp::CustomName(t) | Comp::ItemName(t) => hash_text(t),
        Comp::Profile(profile) => {
            let mut entries = vec![
                (hash::string("name"), hash::string(&profile.name)),
                (hash::string("id"), hash::int_array(&profile_id(profile))),
            ];
            if !profile.properties.is_empty() {
                let props = profile
                    .properties
                    .iter()
                    .map(|p| {
                        let mut fields = vec![
                            (hash::string("name"), hash::string(&p.name)),
                            (hash::string("value"), hash::string(&p.value)),
                        ];
                        if let Some(sig) = &p.signature {
                            fields.push((hash::string("signature"), hash::string(sig)));
                        }
                        hash::map(fields)
                    })
                    .collect::<Vec<_>>();
                entries.push((hash::string("properties"), hash::list(&props)));
            }
            hash::map(entries)
        }
        Comp::Lore(lines) => hash::list(&lines.iter().map(hash_text).collect::<Vec<_>>()),
        Comp::Damage(x) | Comp::MaxDamage(x) | Comp::MaxStackSize(x) | Comp::RepairCost(x) => hash::int(*x),
        Comp::Unbreakable | Comp::IntangibleProjectile => hash::empty_map(),
        Comp::Enchantments(list) | Comp::StoredEnchantments(list) => hash::map(
            list.iter()
                .map(|(k, l)| (hash::string(k), hash::int(*l)))
                .collect(),
        ),
        Comp::GlintOverride(b) => hash::boolean(*b),
        Comp::DyedColor(rgb) => hash::int(*rgb),
        Comp::CustomData(c) => hash_nbt(&Tag::Compound(c.clone())),
        Comp::Potion(name) => match CustomPotion::find(name) {
            None => hash::map(vec![(hash::string("potion"), hash::string(name))]),
            Some(mix) => {
                let effects: Vec<u32> = mix
                    .effects
                    .iter()
                    .map(|&(id, amplifier, ticks)| {
                        let mut fields = vec![
                            (hash::string("id"), hash::string(id)),
                            (hash::string("duration"), hash::int(ticks)),
                            (hash::string("show_icon"), hash::boolean(true)),
                        ];
                        if amplifier != 0 {
                            fields.push((hash::string("amplifier"), hash::byte(amplifier)));
                        }
                        hash::map(fields)
                    })
                    .collect();
                hash::map(vec![
                    (hash::string("custom_color"), hash::int(mix.color)),
                    (hash::string("custom_effects"), hash::list(&effects)),
                ])
            }
        },
        Comp::Container(_) | Comp::Tooltip(_) => hash::empty_map(),
        Comp::Trim { material, pattern } => hash::map(vec![
            (hash::string("material"), hash::string(material)),
            (hash::string("pattern"), hash::string(pattern)),
        ]),
        Comp::Fireworks(fireworks) => fireworks.hash(),
        Comp::FireworkExplosion(explosion) => explosion.hash(),
        Comp::Bees(bees) => hash_nbt(&Tag::List(
            bees.iter().map(|bee| Tag::Compound(bee_tag(bee))).collect(),
        )),
        Comp::BannerPatterns(layers) => hash_nbt(&Tag::List(
            layers
                .iter()
                .map(|layer| {
                    let mut tag = Compound::new();
                    tag.insert("pattern", layer.pattern.clone());
                    tag.insert("color", layer.color.as_str());
                    Tag::Compound(tag)
                })
                .collect(),
        )),
        Comp::NoteBlockSound(sound) => hash::string(sound),
        Comp::Lock(c) => hash_nbt(&Tag::Compound(c.clone())),
        Comp::ContainerLoot { loot_table, seed } => {
            let mut fields = vec![(hash::string("loot_table"), hash::string(loot_table))];
            if *seed != 0 {
                fields.push((hash::string("seed"), hash::long(*seed)));
            }
            hash::map(fields)
        }
        Comp::BlockState(props) => hash::map(
            props
                .iter()
                .map(|(key, value)| (hash::string(key), hash::string(value)))
                .collect(),
        ),
        Comp::ChargedProjectiles(stacks) => hash::list(
            &stacks
                .iter()
                .map(|stack| {
                    let mut entries = vec![(hash::string("id"), hash::string(&names[stack.item.0 as usize]))];
                    // The templates of 26.1 leave out a count of one.
                    if stack.count != 1 || v < ProtocolVersion::V775 {
                        entries.push((hash::string("count"), hash::int(stack.count)));
                    }
                    if !stack.comps.is_empty() {
                        entries.push((
                            hash::string("components"),
                            hash::map(
                                stack
                                    .comps
                                    .iter()
                                    .map(|c| (hash::string(c.kind().name()), hash_comp(c, names, v) as u32))
                                    .collect(),
                            ),
                        ));
                    }
                    hash::map(entries)
                })
                .collect::<Vec<_>>(),
        ),
    }) as i32
}

#[cfg(test)]
mod tests {
    use super::*;
    use mc_text::Named;

    #[test]
    fn intangible_projectile_uses_vanillas_nbt_stream_codec() {
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let table = ItemTable::load(&data).unwrap();
        let arrow = ItemStack::new(table.get("arrow").unwrap(), 1);
        let intangible = arrow.clone().with(Comp::IntangibleProjectile);
        let golden: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(mc_data::reference_dir(&data).join("extracted/hash_vectors.json"))
                .unwrap(),
        )
        .unwrap();
        let hex = golden["vectors"]
            .as_array()
            .unwrap()
            .iter()
            .find(|vector| vector["label"] == "intangible")
            .unwrap()["wire_hex"]
            .as_str()
            .unwrap();
        let wire: Vec<u8> = (0..hex.len())
            .step_by(2)
            .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap())
            .collect();
        for version in ProtocolVersion::ALL {
            let protocol = ItemProtocol::new(
                &table,
                &VersionData::load(&data, version.number()).unwrap(),
                version,
            );
            let encoded = protocol.encode(&intangible).unwrap();
            if version == ProtocolVersion::V765 {
                assert_eq!(encoded.data, protocol.encode(&arrow).unwrap().data);
                continue;
            }
            let mut reader = mc_proto::buf::Reader::new(&encoded.data);
            assert_eq!(reader.varint().unwrap(), 1);
            assert_eq!(reader.varint().unwrap(), 0);
            assert_eq!(
                reader.varint().unwrap(),
                protocol.comp_id(CompKind::IntangibleProjectile).unwrap()
            );
            assert_eq!(reader.rest(), wire, "{version:?}");
        }
    }

    #[test]
    fn charged_arrows_encode_nested_slots_in_every_protocol() {
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let table = ItemTable::load(&data).unwrap();
        let arrow = ItemStack::new(table.get("arrow").unwrap(), 1);
        let crossbow = ItemStack::new(table.get("crossbow").unwrap(), 1)
            .with(Comp::ChargedProjectiles(vec![arrow.clone()]));
        for version in ProtocolVersion::ALL {
            let vd = VersionData::load(&data, version.number()).unwrap();
            let protocol = ItemProtocol::new(&table, &vd, version);
            let stack = protocol.encode(&crossbow).unwrap();
            let mut reader = mc_proto::buf::Reader::new(&stack.data);
            if version == ProtocolVersion::V765 {
                let tag = reader.nbt().unwrap().unwrap();
                let tag = tag.as_compound().unwrap();
                assert_eq!(tag.get_i32("Charged"), Some(1));
                assert_eq!(
                    tag.get_list("ChargedProjectiles")
                        .unwrap()
                        .compounds()
                        .next()
                        .unwrap()
                        .get_str("id"),
                    Some("minecraft:arrow")
                );
            } else {
                assert_eq!(reader.varint().unwrap(), 1);
                assert_eq!(reader.varint().unwrap(), 0);
                assert_eq!(
                    reader.varint().unwrap(),
                    protocol.comp_id(CompKind::ChargedProjectiles).unwrap()
                );
                assert_eq!(reader.varint().unwrap(), 1);
                // Stacks are count then id; the templates of 26.1 are id then count.
                let nested = (reader.varint().unwrap(), reader.varint().unwrap());
                let id = protocol.item_id(arrow.item);
                let want = if version >= ProtocolVersion::V775 {
                    (id, 1)
                } else {
                    (1, id)
                };
                assert_eq!(nested, want, "{version:?}");
                assert_eq!(reader.varint().unwrap(), 0);
                assert_eq!(reader.varint().unwrap(), 0);
                reader.finish().unwrap();
            }
        }
    }

    #[test]
    fn custom_potions_carry_their_colour_and_effects_to_every_client() {
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let table = ItemTable::load(&data).unwrap();
        let potion =
            ItemStack::new(table.get("potion").unwrap(), 1).with(Comp::Potion("meteus:combo".into()));
        let mix = CustomPotion::find("meteus:combo").unwrap();
        for version in ProtocolVersion::ALL {
            let vd = VersionData::load(&data, version.number()).unwrap();
            let stack = ItemProtocol::new(&table, &vd, version).encode(&potion).unwrap();
            let mut reader = mc_proto::buf::Reader::new(&stack.data);
            if version == ProtocolVersion::V765 {
                let tag = reader.nbt().unwrap().unwrap();
                let tag = tag.as_compound().unwrap();
                assert_eq!(tag.get_i32("CustomPotionColor"), Some(mix.color));
                let effects = tag.get_list("custom_potion_effects").unwrap();
                let ids: Vec<_> = effects.compounds().filter_map(|e| e.get_str("id")).collect();
                assert_eq!(ids, mix.effects.iter().map(|e| e.0).collect::<Vec<_>>());
                continue;
            }
            assert_eq!((reader.varint().unwrap(), reader.varint().unwrap()), (1, 0));
            reader.varint().unwrap();
            assert!(!reader.bool().unwrap(), "no built-in potion");
            assert!(reader.bool().unwrap());
            assert_eq!(reader.i32().unwrap(), mix.color);
            assert_eq!(reader.varint().unwrap(), 3);
            for &(id, amplifier, ticks) in mix.effects {
                assert_eq!(
                    Some(reader.varint().unwrap()),
                    vd.static_id("minecraft:mob_effect", id)
                );
                assert_eq!(reader.varint().unwrap(), i32::from(amplifier));
                assert_eq!(reader.varint().unwrap(), ticks);
                let flags: Vec<bool> = (0..4).map(|_| reader.bool().unwrap()).collect();
                assert_eq!(flags, [false, true, true, false]);
            }
            if version >= ProtocolVersion::V768 {
                assert!(!reader.bool().unwrap());
            }
            reader.finish().unwrap();
        }
    }

    #[test]
    fn named_items_keep_their_lines_whole_on_26_4() {
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let table = ItemTable::load(&data).unwrap();
        let plain = ItemStack::new(table.get("stone").unwrap(), 1);
        let named = plain
            .clone()
            .with(Comp::Lore(vec![Component::text("a long line")]));
        for version in ProtocolVersion::ALL {
            if version < ProtocolVersion::V770 {
                continue; // no component hashes
            }
            let vd = VersionData::load(&data, version.number()).unwrap();
            let protocol = ItemProtocol::new(&table, &vd, version);
            assert_eq!(protocol.encode(&plain).unwrap().data, [0, 0]);
            let wire = protocol.encode(&named).unwrap();
            let split = version >= ProtocolVersion::V778;
            assert_eq!(wire.data[0], 1 + u8::from(split), "{version:?}");
            let lore = Comp::Lore(vec![Component::text("a long line")]);
            let mut added = vec![(
                protocol.comp_id(CompKind::Lore).unwrap(),
                hash_comp(&lore, &protocol.item_names, version),
            )];
            if split {
                assert!(wire.data.ends_with(&[0, 0, 0]));
                let id = vd
                    .static_id("minecraft:data_component_type", "minecraft:tooltip_display")
                    .unwrap();
                // Via's hash of `{split_lines: false}`: a map of one string and one boolean.
                let mut bytes = vec![2];
                bytes.extend(hash::string("split_lines").to_le_bytes());
                bytes.extend(hash::boolean(false).to_le_bytes());
                bytes.push(3);
                added.push((id, crc32c::crc32c(&bytes) as i32));
            }
            let client = ClientStack::Item {
                id: wire.id,
                count: 1,
                patch: ClientPatch::Hashed {
                    added,
                    removed: Vec::new(),
                },
            };
            assert!(protocol.matches(&client, &named), "{version:?}");
        }
    }

    #[test]
    fn hidden_tooltips_and_trims_encode_on_every_protocol() {
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let table = ItemTable::load(&data).unwrap();
        let helmet = ItemStack::new(table.get("iron_helmet").unwrap(), 1);
        let trim = Comp::Trim {
            material: "minecraft:netherite".into(),
            pattern: "minecraft:silence".into(),
        };
        for version in ProtocolVersion::ALL {
            let vd = VersionData::load(&data, version.number()).unwrap();
            let protocol = ItemProtocol::new(&table, &vd, version);
            let id = |name: &str| {
                vd.static_id("minecraft:data_component_type", name)
                    .unwrap_or_else(|| panic!("{name} on {version:?}"))
            };
            let wire = |c: &[Comp]| {
                let stack = c.iter().fold(helmet.clone(), |s, c| s.with(c.clone()));
                let wire = protocol.encode(&stack).unwrap().data;
                if version == ProtocolVersion::V765 {
                    return Err(mc_proto::buf::Reader::new(&wire).nbt().unwrap().unwrap());
                }
                Ok(wire)
            };
            let details = wire(&[Comp::Tooltip(TooltipHide::Details), trim.clone()]);
            let all = wire(&[Comp::Tooltip(TooltipHide::All)]);
            let (details, all) = match (details, all) {
                (Ok(d), Ok(a)) => (d, a),
                (Err(d), Err(a)) => {
                    let d = d.as_compound().unwrap();
                    assert_eq!(d.get_i32("HideFlags"), Some(255));
                    let trim = d.get("Trim").unwrap().as_compound().unwrap();
                    assert_eq!(trim.get_str("pattern"), Some("minecraft:silence"));
                    assert_eq!(a.as_compound().unwrap().get_i32("HideFlags"), Some(255));
                    continue;
                }
                _ => unreachable!(),
            };
            let mut r = mc_proto::buf::Reader::new(&all);
            assert_eq!((r.varint().unwrap(), r.varint().unwrap()), (1, 0));
            if version < ProtocolVersion::V770 {
                assert_eq!(r.varint().unwrap(), id("minecraft:hide_tooltip"));
            } else {
                assert_eq!(r.varint().unwrap(), id("minecraft:tooltip_display"));
                if version >= ProtocolVersion::V778 {
                    assert!(r.bool().unwrap(), "lines still wrap");
                }
                assert!(r.bool().unwrap());
                assert_eq!(r.varint().unwrap(), 0);
            }
            r.finish().unwrap();

            let mut r = mc_proto::buf::Reader::new(&details);
            let modern = version >= ProtocolVersion::V770;
            assert_eq!(r.varint().unwrap(), if modern { 2 } else { 3 });
            assert_eq!(r.varint().unwrap(), 0);
            assert_eq!(r.varint().unwrap(), id("minecraft:trim"));
            for (registry, key) in [
                ("minecraft:trim_material", "minecraft:netherite"),
                ("minecraft:trim_pattern", "minecraft:silence"),
            ] {
                let at = vd.synced(registry).unwrap().index_of(key).unwrap();
                assert_eq!(r.varint().unwrap(), at + 1, "{version:?}");
            }
            if modern {
                assert_eq!(r.varint().unwrap(), id("minecraft:tooltip_display"));
                if version >= ProtocolVersion::V778 {
                    assert!(r.bool().unwrap());
                }
                assert!(!r.bool().unwrap());
                let hidden: Vec<i32> = (0..r.varint().unwrap()).map(|_| r.varint().unwrap()).collect();
                assert_eq!(hidden.len(), DETAIL_COMPONENTS.len());
                assert!(hidden.contains(&id("minecraft:attribute_modifiers")));
            } else {
                assert!(r.bool().unwrap());
                assert_eq!(r.varint().unwrap(), id("minecraft:hide_additional_tooltip"));
                assert_eq!(r.varint().unwrap(), id("minecraft:attribute_modifiers"));
                assert_eq!((r.varint().unwrap(), r.bool().unwrap()), (0, false));
            }
            r.finish().unwrap();
        }
    }

    #[test]
    fn hash_primitives_match_guava_crc32c() {
        // Known CRC32C test vector: "123456789" -> 0xE3069283.
        assert_eq!(crc32c::crc32c(b"123456789"), 0xE306_9283);
        assert_eq!(hash::empty_map(), crc32c::crc32c(&[2, 3]));
        assert_eq!(hash::int(1), crc32c::crc32c(&[8, 1, 0, 0, 0]));
        assert_eq!(hash::string("a"), crc32c::crc32c(&[12, 1, 0, 0, 0, b'a', 0]));
    }

    #[test]
    fn legacy_fallback_items_encode_and_match() {
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let t = ItemTable::load(&data).unwrap();
        let mace = ItemStack::new(t.get("mace").unwrap(), 1);
        let spear = ItemStack::new(t.get("diamond_spear").unwrap(), 1);
        let wind_charge = ItemStack::new(t.get("wind_charge").unwrap(), 2);

        let v765 = VersionData::load(&data, 765).unwrap();
        let ip765 = ItemProtocol::new_with_via(&t, &v765, ProtocolVersion::V765, &data).unwrap();
        let w_mace = ip765.encode(&mace).expect("mace fallback on 765");
        assert_ne!(w_mace.id, 0);
        assert_eq!(w_mace.id, ip765.item_id(t.get("netherite_axe").unwrap()));
        let w_wc = ip765.encode(&wind_charge).expect("wind_charge fallback on 765");
        assert_eq!(w_wc.id, ip765.item_id(t.get("snowball").unwrap()));
        let w_spear = ip765.encode(&spear).expect("spear fallback on 765");
        assert_eq!(w_spear.id, ip765.item_id(t.get("diamond_sword").unwrap()));

        let v773 = VersionData::load(&data, 773).unwrap();
        let ip773 = ItemProtocol::new_with_via(&t, &v773, ProtocolVersion::V773, &data).unwrap();
        let w_spear_773 = ip773.encode(&spear).expect("spear fallback on 773");
        assert_eq!(w_spear_773.id, ip773.item_id(t.get("diamond_sword").unwrap()));
        assert!(!w_spear_773.data.is_empty());

        let eff = ip773.effective_stack(&spear);
        assert_eq!(
            eff.get(CompKind::ItemName),
            Some(&Comp::ItemName(Component::text("다이아몬드 창"))),
            "a substitute carries the Korean name of the real item"
        );
        // Every substitute has one.
        for (k, name) in ip765.item_names.iter().enumerate() {
            if ip765.is_fallback[k] {
                assert!(ip765.korean_names.contains_key(name), "{name}");
            }
        }
        let added = eff
            .components()
            .iter()
            .map(|c| {
                (
                    ip773.comp_id(c.kind()).unwrap(),
                    hash_comp(c, &ip773.item_names, ip773.version),
                )
            })
            .collect();
        assert!(ip773.matches(
            &ClientStack::Item {
                id: w_spear_773.id,
                count: 1,
                patch: ClientPatch::Hashed {
                    added,
                    removed: Vec::new(),
                },
            },
            &spear
        ));
    }

    #[test]
    fn decode_plain_rejects_invalid_stack_counts() {
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let t = ItemTable::load(&data).unwrap();
        let vd = VersionData::load(&data, 774).unwrap();
        let ip = ItemProtocol::new(&t, &vd, ProtocolVersion::V774);
        let plain = |item: &str, count: i32| ClientStack::Item {
            id: ip.item_id(t.get(item).unwrap()),
            count,
            patch: ClientPatch::None,
        };
        assert!(matches!(
            ip.decode_plain(&ClientStack::Empty),
            Some(s) if s == ItemStack::EMPTY
        ));
        assert!(ip.decode_plain(&plain("stone", 0)).is_none());
        assert!(ip.decode_plain(&plain("stone", -1)).is_none());
        assert!(ip.decode_plain(&plain("stone", 65)).is_none());
        assert_eq!(ip.decode_plain(&plain("stone", 64)).map(|s| s.count), Some(64));
        assert!(ip.decode_plain(&plain("diamond_sword", 2)).is_none());
        assert!(ip.decode_plain(&plain("diamond_sword", 1)).is_some());
    }

    #[test]
    fn default_components_leave_the_patch() {
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let t = ItemTable::load(&data).unwrap();
        let book = ItemStack::new(t.get("book").unwrap(), 1);
        assert_eq!(book.clone().with(Comp::RepairCost(0)).without_defaults(&t), book);
        let pick = ItemStack::new(t.get("diamond_pickaxe").unwrap(), 1);
        let max = pick.max_damage(&t);
        let worn = pick
            .clone()
            .with(Comp::MaxDamage(max))
            .with(Comp::Damage(3))
            .with(Comp::RepairCost(1));
        assert_eq!(
            worn.without_defaults(&t),
            pick.with(Comp::Damage(3)).with(Comp::RepairCost(1))
        );
    }

    #[test]
    fn stack_rules() {
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let t = ItemTable::load(&data).unwrap();
        let sword = ItemStack::new(t.get("diamond_sword").unwrap(), 1);
        assert_eq!(sword.max_stack_size(&t), 1);
        let mut stone = ItemStack::new(t.get("stone").unwrap(), 10);
        let half = stone.split(4);
        assert_eq!((stone.count, half.count), (6, 4));
        let named = stone
            .clone()
            .with(Comp::CustomName(Component::text("x").color(Named::Red)));
        assert!(stone.same_item(&named) && !stone.same_item_same_components(&named));
        stone.shrink(6);
        assert!(stone.is_empty() && stone == ItemStack::EMPTY);
    }

    #[test]
    fn client_hashes_match_own_patch() {
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let t = ItemTable::load(&data).unwrap();
        let d = VersionData::load(&data, 774).unwrap();
        let ip = ItemProtocol::new(&t, &d, ProtocolVersion::V774);
        let s = ItemStack::new(t.get("diamond_sword").unwrap(), 1)
            .with(Comp::Enchantments(vec![("minecraft:sharpness".into(), 5)]))
            .with(Comp::Unbreakable);
        let added = s
            .components()
            .iter()
            .map(|c| {
                (
                    ip.comp_id(c.kind()).unwrap(),
                    hash_comp(c, &ip.item_names, ip.version),
                )
            })
            .collect();
        let client = ClientStack::Item {
            id: ip.item_id(s.item),
            count: 1,
            patch: ClientPatch::Hashed {
                added,
                removed: vec![],
            },
        };
        assert!(ip.matches(&client, &s));
        assert!(!ip.matches(&client, &s.copy_with_count(2)));
    }

    #[test]
    fn block_entity_components_encode_in_every_protocol() {
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let table = ItemTable::load(&data).unwrap();
        let mut lock = Compound::new();
        lock.insert("items", "minecraft:stone");
        let mut entity_data = Compound::new();
        entity_data.insert("id", "minecraft:bee");
        let comps = [
            Comp::Bees(vec![Bee {
                entity_data,
                ticks_in_hive: 10,
                min_ticks_in_hive: 60,
            }]),
            Comp::BannerPatterns(vec![BannerPatternLayer {
                pattern: Tag::String("minecraft:stripe_top".into()),
                color: "red".into(),
            }]),
            Comp::NoteBlockSound("minecraft:entity.bee.loop".into()),
            Comp::Lock(lock),
            Comp::ContainerLoot {
                loot_table: "minecraft:chests/simple_dungeon".into(),
                seed: 42,
            },
            Comp::BlockState(vec![("honey_level".into(), "3".into())]),
        ];
        let base = ItemStack::new(table.get("stone").unwrap(), 1);
        for version in ProtocolVersion::ALL {
            let vd = VersionData::load(&data, version.number()).unwrap();
            let protocol = ItemProtocol::new(&table, &vd, version);
            for c in &comps {
                let stack = base.clone().with(c.clone());
                let wire = protocol.encode(&stack).expect("encodable");
                if version == ProtocolVersion::V765 {
                    assert_eq!(
                        wire.data,
                        protocol.encode(&base).unwrap().data,
                        "{version:?} {:?}",
                        c.kind()
                    );
                    continue;
                }
                assert!(protocol.comp_id(c.kind()).is_some(), "{version:?} {:?}", c.kind());
                let mut r = mc_proto::buf::Reader::new(&wire.data);
                let added = r.varint().unwrap();
                assert_eq!(r.varint().unwrap(), 0);
                // 1.20.5-1.21.1 `lock` stream form is unverified, so it is omitted there.
                let skipped = matches!(c, Comp::Lock(_))
                    && (version == ProtocolVersion::V766 || version == ProtocolVersion::V767);
                if skipped {
                    assert_eq!(added, 0, "{version:?} {:?}", c.kind());
                    assert!(r.rest().is_empty());
                    continue;
                }
                assert_eq!(added, 1, "{version:?} {:?}", c.kind());
                assert_eq!(r.varint().unwrap(), protocol.comp_id(c.kind()).unwrap());
                match c {
                    Comp::Bees(_) => {
                        assert_eq!(r.varint().unwrap(), 1);
                        if version >= ProtocolVersion::V773 {
                            assert_eq!(
                                r.varint().unwrap(),
                                *protocol.entity_types.get("minecraft:bee").unwrap()
                            );
                            let nbt = r.nbt().unwrap().unwrap();
                            let bee = nbt.as_compound().unwrap();
                            assert_eq!(bee.get_str("id"), None, "id moved to the entity type id");
                        } else {
                            let nbt = r.nbt().unwrap().unwrap();
                            let bee = nbt.as_compound().unwrap();
                            assert_eq!(bee.get_str("id"), Some("minecraft:bee"));
                        }
                        assert_eq!(r.varint().unwrap(), 10);
                        assert_eq!(r.varint().unwrap(), 60);
                    }
                    Comp::BannerPatterns(_) => {
                        assert_eq!(r.varint().unwrap(), 1);
                        let id = *protocol
                            .banner_patterns
                            .get("minecraft:stripe_top")
                            .expect("banner pattern id");
                        assert_eq!(r.varint().unwrap(), id + 1);
                        assert_eq!(r.varint().unwrap(), 14, "red dye id");
                    }
                    Comp::NoteBlockSound(sound) => assert_eq!(r.string(32767).unwrap(), *sound),
                    Comp::Lock(_) => {
                        let nbt = r.nbt().unwrap().unwrap();
                        assert_eq!(
                            nbt.as_compound().unwrap().get_str("items"),
                            Some("minecraft:stone")
                        );
                    }
                    Comp::ContainerLoot { .. } => {
                        let nbt = r.nbt().unwrap().unwrap();
                        let loot = nbt.as_compound().unwrap();
                        assert_eq!(
                            loot.get_str("loot_table"),
                            Some("minecraft:chests/simple_dungeon")
                        );
                        assert_eq!(loot.get_i64("seed"), Some(42));
                    }
                    Comp::BlockState(_) => {
                        assert_eq!(r.varint().unwrap(), 1);
                        assert_eq!(r.string(32767).unwrap(), "honey_level");
                        assert_eq!(r.string(32767).unwrap(), "3");
                    }
                    other => panic!("unexpected component: {other:?}"),
                }
                r.finish().unwrap();
            }
        }
    }
}

#[cfg(test)]
mod golden {
    use super::*;
    use mc_text::{ClickEvent, Color, Named};

    fn value(label: &str) -> Comp {
        let t = Component::text;
        match label {
            "name_plain" => Comp::CustomName(t("abc")),
            "name_menu" => Comp::CustomName(
                t("메뉴 ")
                    .color(Named::Aqua)
                    .append(t("(우클릭)").color(Named::Gray)),
            ),
            "name_join" => Comp::CustomName(
                Component::empty()
                    .italic(false)
                    .color(Named::Green)
                    .append(t("게임 참가").bold(true))
                    .append(t(" "))
                    .append(t("(우클릭)").color(Named::Gray)),
            ),
            "name_translate" => Comp::ItemName(Component::translatable(
                "item.minecraft.diamond_sword",
                vec![t("x")],
            )),
            "name_events" => Comp::CustomName(
                t("e")
                    .color(Color::Rgb(0x12AB34))
                    .underlined(true)
                    .strikethrough(false)
                    .click(ClickEvent::SuggestCommand("/kit".into()))
                    .hover(t("hi").color(Named::Red)),
            ),
            "name_url" => Comp::CustomName(t("u").click(ClickEvent::OpenUrl("https://discord.gg/x".into()))),
            "lore" => Comp::Lore(vec![t("a"), t("b").color(Named::Red)]),
            "damage" => Comp::Damage(5),
            "max_damage" => Comp::MaxDamage(100),
            "max_stack_size" => Comp::MaxStackSize(16),
            "repair_cost" => Comp::RepairCost(3),
            "unbreakable" => Comp::Unbreakable,
            "enchantments" => Comp::Enchantments(vec![
                ("minecraft:sharpness".into(), 5),
                ("minecraft:unbreaking".into(), 3),
            ]),
            "glint" => Comp::GlintOverride(true),
            "dyed_color" => Comp::DyedColor(0xFF0000),
            "custom_data" => {
                let mut c = Compound::new();
                let mut pdc = Compound::new();
                pdc.insert("meteus:kit", "sword");
                c.insert("PublicBukkitValues", pdc);
                c.insert("n", 5i32);
                c.insert("b", 1i8);
                c.insert("s", 2i16);
                c.insert("l", 7i64);
                c.insert("f", 0.5f32);
                c.insert("d", 1.5f64);
                let mut l = List::new();
                l.push(Tag::Int(1));
                l.push(Tag::Int(2));
                c.insert("list", l);
                c.insert("ia", Tag::IntArray(vec![1, 2]));
                c.insert("la", Tag::LongArray(vec![3]));
                c.insert("ba", Tag::ByteArray(vec![4]));
                Comp::CustomData(c)
            }
            "potion" => Comp::Potion("minecraft:strong_healing".into()),
            "intangible" => Comp::IntangibleProjectile,
            "firework_explosion_empty" => Comp::FireworkExplosion(FireworkExplosion::default()),
            "firework_explosion_burst" => Comp::FireworkExplosion(burst()),
            "fireworks_empty" => Comp::Fireworks(Fireworks::default()),
            "fireworks_default" => Comp::Fireworks(Fireworks {
                flight_duration: 1,
                explosions: vec![],
            }),
            "fireworks_burst" => Comp::Fireworks(Fireworks {
                flight_duration: 3,
                explosions: vec![burst()],
            }),
            "charged_rocket" => {
                let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
                let table = ItemTable::load(&data).unwrap();
                Comp::ChargedProjectiles(vec![
                    ItemStack::new(table.get("firework_rocket").unwrap(), 1).with(Comp::Fireworks(
                        Fireworks {
                            flight_duration: 3,
                            explosions: vec![burst()],
                        },
                    )),
                ])
            }
            "charged_empty" => Comp::ChargedProjectiles(vec![]),
            "charged_arrow" | "charged_named" | "charged_intangible" => {
                let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
                let table = ItemTable::load(&data).unwrap();
                let arrow = ItemStack::new(
                    table.get("arrow").unwrap(),
                    if label == "charged_named" { 2 } else { 1 },
                );
                Comp::ChargedProjectiles(vec![if label == "charged_named" {
                    arrow.with(Comp::CustomName(t("payload")))
                } else if label == "charged_intangible" {
                    arrow.with(Comp::IntangibleProjectile)
                } else {
                    arrow
                }])
            }
            other => panic!("no Rust value for vector {other}"),
        }
    }

    fn burst() -> FireworkExplosion {
        FireworkExplosion {
            shape: FireworkShape::Burst,
            colors: vec![0xFF0000, 0x00FF00],
            fade_colors: vec![0x0000FF],
            trail: true,
            twinkle: true,
        }
    }

    #[test]
    fn firework_streams_match_vanilla_and_legacy_nbt_keeps_properties() {
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let table = ItemTable::load(&data).unwrap();
        let rocket = table.get("firework_rocket").unwrap();
        assert_eq!(table.info(rocket).fireworks_flight_duration, Some(1));
        let json: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(mc_data::reference_dir(&data).join("extracted/hash_vectors.json"))
                .unwrap(),
        )
        .unwrap();
        for vector in json["vectors"].as_array().unwrap() {
            let label = vector["label"].as_str().unwrap();
            if !label.starts_with("firework") {
                continue;
            }
            let component = value(label);
            let item = if matches!(component, Comp::FireworkExplosion(_)) {
                table.get("firework_star").unwrap()
            } else {
                rocket
            };
            let stack = ItemStack::new(item, 1).with(component.clone());
            let hex = vector["wire_hex"].as_str().unwrap();
            let expected: Vec<_> = (0..hex.len())
                .step_by(2)
                .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap())
                .collect();
            for version in ProtocolVersion::ALL
                .into_iter()
                .filter(|&version| version >= ProtocolVersion::V766)
            {
                let protocol = ItemProtocol::new(
                    &table,
                    &VersionData::load(&data, version.number()).unwrap(),
                    version,
                );
                let encoded = protocol.encode(&stack).unwrap();
                let mut reader = mc_proto::buf::Reader::new(&encoded.data);
                assert_eq!(reader.varint().unwrap(), 1);
                assert_eq!(reader.varint().unwrap(), 0);
                assert_eq!(
                    reader.varint().unwrap(),
                    protocol.comp_id(component.kind()).unwrap()
                );
                assert_eq!(reader.rest(), expected, "{label} {version:?}");
            }
        }
        let names: Vec<_> = table.iter().map(|(_, info)| info.name.clone()).collect();
        let stack = ItemStack::new(rocket, 1).with(Comp::Fireworks(Fireworks {
            flight_duration: 3,
            explosions: vec![burst()],
        }));
        let tag = legacy_nbt(&stack, &names);
        let fireworks = tag.get_compound("Fireworks").unwrap();
        assert_eq!(fireworks.get("Flight"), Some(&Tag::Byte(3)));
        assert_eq!(
            fireworks.get("Explosions"),
            Some(&Tag::List(
                vec![Tag::Compound(burst().legacy())].into_iter().collect()
            ))
        );
    }

    #[test]
    fn lore_with_line_breaks_becomes_one_entry_per_line() {
        let lore = Component::text("가\n나").append(Component::text("다\n\n라"));
        let stack = ItemStack::new(ItemId::default(), 1).with(Comp::Lore(vec![lore, Component::text("마")]));
        let Some(Comp::Lore(lines)) = stack.get(CompKind::Lore) else {
            panic!("no lore")
        };
        let plain: Vec<String> = lines.iter().map(Component::plain).collect();
        assert_eq!(plain, ["가", "나다", "", "라", "마"]);
    }

    #[test]
    fn hash_vectors_match_vanilla() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../data/vanilla-26.4.1/extracted/hash_vectors.json");
        let json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let mut bad = Vec::new();
        let vectors = json["vectors"].as_array().unwrap();
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let table = ItemTable::load(&data).unwrap();
        let names: Vec<_> = (0..table.len())
            .map(|id| table.info(ItemId(id as u16)).name.clone())
            .collect();
        assert!(vectors.len() >= 16);
        for v in vectors {
            let label = v["label"].as_str().unwrap();
            let want = v["hash"].as_i64().unwrap() as i32;
            let got = hash_comp(&value(label), &names, ProtocolVersion::V774);
            if got != want {
                bad.push(format!("{label}: vanilla {want}, ours {got}"));
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }
}
