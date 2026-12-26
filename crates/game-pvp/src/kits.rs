//! Kit registry, 15 default kits + legacy `SWORD_PVP`, `CRYSTAL -> VANILLA` migration,
//! `FoodPolicy`, `LayoutCodec`,
//! `VanillaCustomKit` catalog/item editor, and `KitAdmin` overrides.

use mc_data::items::ItemTable;
use mc_nbt::{Compound, Tag};
use mc_proto::packets::login::{GameProfile, Property};
use mc_text::Component;
use mc_text::minimessage::{MiniContext, Placeholder, parse as mini, parse_with};
use meteus_sim::instance::Instance;
use meteus_sim::item::{Comp, CompKind, ItemStack};
use meteus_sim::menu::{INV_SIZE, OFFHAND};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use uuid::Uuid;

/// Fixed display order matching `KitRegistry.DISPLAY_ORDER` (15 kits).
pub const DISPLAY_ORDER: [&str; 15] = [
    "SWORD",
    "AXE",
    "DPOT",
    "NPOT",
    "UHC",
    "SMP",
    "MACE",
    "VANILLA",
    "SUMO",
    "CLASSIC",
    "BOXING",
    "BOW",
    "CREEPER",
    "COMBO",
    "UNDERWATER",
];

pub const LEGACY_VANILLA_ID: &str = "CRYSTAL";

pub fn canonical_kit_id(id: &str) -> String {
    let trimmed = id.trim();
    if trimmed.eq_ignore_ascii_case(LEGACY_VANILLA_ID) {
        "VANILLA".to_owned()
    } else if trimmed.eq_ignore_ascii_case("L-SWORD") || trimmed.eq_ignore_ascii_case("LSWORD") {
        "SWORD_PVP".to_owned()
    } else {
        trimmed.to_ascii_uppercase()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KitItemSpec {
    pub item: String,
    pub count: i32,
    pub enchants: Vec<(String, i32)>,
    pub potion: Option<String>,
    pub charged_projectiles: Vec<String>,
    pub display_name: Option<String>,
    pub golden_head: bool,
    pub container: Vec<(u8, KitItemSpec)>,
    /// MiniMessage name and lore of the kit's own special items.
    #[serde(default)]
    pub styled_name: Option<String>,
    #[serde(default)]
    pub lore: Vec<String>,
    /// Potion of the tipped arrows in `charged_projectiles`.
    #[serde(default)]
    pub charged_potion: Option<String>,
}

impl KitItemSpec {
    pub fn simple(item: &str, count: i32) -> Self {
        Self {
            item: item.to_owned(),
            count,
            enchants: Vec::new(),
            potion: None,
            charged_projectiles: Vec::new(),
            display_name: None,
            golden_head: false,
            container: Vec::new(),
            styled_name: None,
            lore: Vec::new(),
            charged_potion: None,
        }
    }

    fn styled(mut self, name: &str, lore: &[&str]) -> Self {
        self.styled_name = Some(name.to_owned());
        self.lore = lore.iter().map(|l| (*l).to_owned()).collect();
        self
    }

    pub fn with_enchants(mut self, enchants: &[(&str, i32)]) -> Self {
        self.enchants = enchants.iter().map(|(k, v)| ((*k).to_owned(), *v)).collect();
        self
    }

    pub fn splash(potion: &str) -> Self {
        Self {
            potion: Some(potion.to_owned()),
            ..Self::simple("minecraft:splash_potion", 1)
        }
    }

    pub fn drink_potion(potion: &str) -> Self {
        Self {
            potion: Some(potion.to_owned()),
            ..Self::simple("minecraft:potion", 1)
        }
    }

    pub fn tipped_arrow(potion: &str, count: i32) -> Self {
        Self {
            potion: Some(potion.to_owned()),
            ..Self::simple("minecraft:tipped_arrow", count)
        }
    }

    pub fn to_item_stack(&self, items: &ItemTable) -> Option<ItemStack> {
        let id = items.get(&self.item)?;
        let mut stack = ItemStack::new(id, self.count);
        if !self.enchants.is_empty() {
            stack.set(Comp::Enchantments(self.enchants.clone()));
        }
        if let Some(p) = &self.potion {
            stack.set(Comp::Potion(p.clone()));
        }
        if !self.charged_projectiles.is_empty() {
            let mut projs = Vec::new();
            for p in &self.charged_projectiles {
                if let Some(pid) = items.get(p) {
                    let mut arrow = ItemStack::new(pid, 1);
                    if let Some(potion) = &self.charged_potion {
                        arrow.set(Comp::Potion(potion.clone()));
                    }
                    projs.push(arrow);
                }
            }
            if !projs.is_empty() {
                stack.set(Comp::ChargedProjectiles(projs));
            }
        }
        if let Some(name) = &self.display_name {
            stack.set(Comp::ItemName(Component::text(name)));
        }
        if let Some(name) = &self.styled_name {
            stack.set(Comp::CustomName(mini(&format!("<!italic>{name}"))));
        }
        if !self.lore.is_empty() {
            let line = |l: &String| mini(&format!("<!italic><gray>{l}"));
            stack.set(Comp::Lore(self.lore.iter().map(line).collect()));
        }
        if self.golden_head {
            stack.set(Comp::Profile(Box::new(golden_head_profile())));
            let mut c = Compound::new();
            c.insert("meteus:golden_head", Tag::Byte(1));
            stack.set(Comp::CustomData(c));
        }
        if !self.container.is_empty() {
            let mut nested = Vec::new();
            for (slot, sub) in &self.container {
                if let Some(s) = sub.to_item_stack(items) {
                    nested.push((*slot, s));
                }
            }
            if !nested.is_empty() {
                stack.set(Comp::Container(nested));
            }
        }
        Some(stack)
    }
}

/// The head texture of the golden head. The id is fixed so that heads stack.
fn golden_head_profile() -> GameProfile {
    const TEXTURE: &str = "eyJ0ZXh0dXJlcyI6eyJTS0lOIjp7InVybCI6Imh0dHA6Ly90ZXh0dXJlcy5taW5lY3JhZnQubmV0L3RleHR1cmUvYmM4ZWY0MzM5ODFkNzE1MWQ3YTAxNWQ4MmE1YWRlYTYxM2VlMmVmZjkyYzQxOTg2YTBmYTQzMzg3NDU5NTI3In19fQ==";
    GameProfile {
        id: Uuid::from_u128(0x676f_6c64_656e_4f68_a561_6400_0000_0001),
        name: String::new(),
        properties: vec![Property {
            name: "textures".into(),
            value: TEXTURE.into(),
            signature: None,
        }],
    }
}

pub fn is_golden_head(stack: &ItemStack) -> bool {
    matches!(
        stack.get(CompKind::CustomData),
        Some(Comp::CustomData(c)) if c.get("meteus:golden_head").is_some()
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ArenaShape {
    Square,
    Circle,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KitDef {
    pub id: String,
    pub display_name: String,
    pub icon: String,
    /// Potion of the icon, for potion icons.
    #[serde(default)]
    pub icon_potion: Option<String>,
    /// MiniMessage colour of the kit's name.
    #[serde(default)]
    pub color: String,
    /// `[head, chest, legs, boots]`.
    pub armor: [Option<KitItemSpec>; 4],
    /// Slots `0..36`.
    pub items: Vec<Option<KitItemSpec>>,
    pub offhand: Option<KitItemSpec>,
    pub layout: BTreeMap<usize, usize>,
    pub map_damaging: bool,
    pub requires_isolation: bool,
    /// Shulker boxes may be placed and opened in this kit's cell.
    pub allow_shulker_in_cell: bool,
    pub isolation_radius: i32,
    pub barrier_enabled: bool,
    pub arena_shape: ArenaShape,
    pub floor_y: i32,
    pub floor_thickness: i32,
    pub underwater: bool,
    pub show_hp: bool,
    pub natural_regen: bool,
    pub hunger_locked: bool,
    pub exp_absorption: bool,
    pub attribute_swap: bool,
    pub shield_stun: bool,
    pub undying: bool,
    pub void_elimination_enabled: bool,
    pub void_y: f64,
}

fn kit_color(id: &str) -> &'static str {
    match id {
        "SWORD" | "SWORD_PVP" | "UNDERWATER" => "aqua",
        "AXE" => "red",
        "DPOT" => "light_purple",
        "NPOT" | "COMBO" => "dark_purple",
        "UHC" | "SUMO" => "gold",
        "SMP" | "BOW" | "CREEPER" => "green",
        "MACE" | "BOXING" => "yellow",
        "VANILLA" => "dark_aqua",
        _ => "white",
    }
}

impl KitDef {
    /// An empty kit, made by an administrator.
    pub fn new(id: &str) -> Self {
        Self::base(id, id, "minecraft:stone")
    }

    fn base(id: &str, display_name: &str, icon: &str) -> Self {
        Self {
            id: id.to_owned(),
            display_name: display_name.to_owned(),
            icon: icon.to_owned(),
            icon_potion: None,
            color: kit_color(id).to_owned(),
            armor: [None, None, None, None],
            items: vec![None; 36],
            offhand: None,
            layout: BTreeMap::new(),
            map_damaging: false,
            requires_isolation: false,
            allow_shulker_in_cell: false,
            isolation_radius: 100,
            barrier_enabled: true,
            arena_shape: ArenaShape::Square,
            floor_y: 1,
            floor_thickness: 3,
            underwater: false,
            show_hp: true,
            natural_regen: true,
            hunger_locked: false,
            exp_absorption: true,
            attribute_swap: true,
            shield_stun: true,
            undying: false,
            void_elimination_enabled: false,
            void_y: 0.0,
        }
    }

    /// The kit's name in its own colour.
    pub fn title(&self) -> Component {
        self.colored(Component::text(&self.display_name))
    }

    /// `text` in the colour of the kit where it has none of its own.
    pub fn colored(&self, text: Component) -> Component {
        let args = [("text", Placeholder::Component(text))];
        parse_with(&format!("<{}><text>", self.color), &MiniContext::default(), &args)
    }

    pub fn is_mace(&self) -> bool {
        self.id.eq_ignore_ascii_case("MACE")
    }

    pub fn is_boxing(&self) -> bool {
        self.id.eq_ignore_ascii_case("BOXING")
    }

    pub fn is_combo(&self) -> bool {
        self.id.eq_ignore_ascii_case("COMBO")
    }

    pub fn is_creeper(&self) -> bool {
        self.id.eq_ignore_ascii_case("CREEPER")
    }

    pub fn is_sumo(&self) -> bool {
        self.id.eq_ignore_ascii_case("SUMO")
    }

    /// Applies this kit (and optional player layout mapping) onto `inst` inventory and health/food.
    pub fn apply(&self, inst: &mut Instance, player: Uuid, custom_layout: Option<&BTreeMap<usize, usize>>) {
        let saved = if custom_layout.is_none() {
            inst.resource::<crate::network::Context>()
                .and_then(|ctx| ctx.game.lock().layouts.get(&player)?.get(&self.id).cloned())
        } else {
            None
        };
        let layout = custom_layout.or(saved.as_ref());
        let mut flat = self.loadout(inst.item_table(), layout);
        if self.id == "VANILLA"
            && let Some(ctx) = inst.resource::<crate::network::Context>()
            && let Some((_, preset)) = ctx.game.lock().active_preset(player)
        {
            flat = preset.stacks(inst.item_table());
        }
        if let Some(inv) = inst.inventory_mut(player) {
            inv.items = flat;
        }
        inst.clear_hazards(player);
        inst.clear_player_effects(player);
        inst.clear_cooldowns(player);
        inst.set_max_health(player, 20.0);
        inst.set_health(player, 20.0);
        inst.set_no_damage_ticks(player, 0);
        self.apply_rules(inst, player, &crate::duel::DuelSettings::from_kit(self, 1));
        if self.underwater {
            apply_underwater_effects(inst, player);
        }
    }

    pub(crate) fn apply_rules(
        &self,
        inst: &mut Instance,
        player: Uuid,
        settings: &crate::duel::DuelSettings,
    ) {
        FoodPolicy::apply(inst, player, settings.hunger_locked);
        inst.set_combat_rules(
            player,
            meteus_sim::hooks::CombatRules {
                hunger_locked: settings.hunger_locked,
                natural_regen: settings.natural_regen,
                preserve_attack_charge: settings.attribute_swap,
                shield_stun: settings.shield_stun,
                fast_experience: settings.exp_absorption,
                knockback_only: self.undying || self.is_boxing(),
                combo: self.is_combo(),
            },
        );
    }

    /// The editor and combat use exactly the same cloned stacks, including armor and contents.
    pub fn loadout(
        &self,
        items_table: &ItemTable,
        custom_layout: Option<&BTreeMap<usize, usize>>,
    ) -> Vec<ItemStack> {
        let mut flat = vec![ItemStack::EMPTY; INV_SIZE];
        for (slot, spec_opt) in self.items.iter().enumerate().take(36) {
            if let Some(spec) = spec_opt
                && let Some(st) = spec.to_item_stack(items_table)
            {
                flat[slot] = st;
            }
        }
        // Kit armor order: 0=helmet(39), 1=chest(38), 2=legs(37), 3=boots(36).
        let armor_map = [39usize, 38, 37, 36];
        for (i, &inv_slot) in armor_map.iter().enumerate() {
            if let Some(spec) = &self.armor[i]
                && let Some(st) = spec.to_item_stack(items_table)
            {
                flat[inv_slot] = st;
            }
        }
        if let Some(off) = &self.offhand
            && let Some(st) = off.to_item_stack(items_table)
        {
            flat[OFFHAND] = st;
        }

        // Apply layout permutation (0..=40 -> 0..=40) safely (one-to-one without losing items).
        let active_layout = custom_layout.unwrap_or(&self.layout);
        if !active_layout.is_empty() && validate_layout(active_layout) {
            let destinations = completed_layout(active_layout);
            let mut result = vec![ItemStack::EMPTY; INV_SIZE];
            for (item, dst) in flat.into_iter().zip(destinations) {
                result[dst] = item;
            }
            return result;
        }
        flat
    }
}

/// A golden head is eaten at once: Regeneration II for 5 seconds and Absorption for 2 minutes,
/// then nothing for 10 seconds.
pub(crate) fn eat_golden_head(inst: &mut Instance, player: Uuid, slot: usize) {
    use crate::duel::hall::text;
    let Some(item) = inst.inventory(player).map(|inv| inv.items[slot].item) else {
        return;
    };
    if inst.has_cooldown(player, item) {
        let seconds = f64::from(inst.cooldown_remaining(player, item)) / 20.0;
        let wait = Placeholder::Text(format!("{seconds:.1}"));
        let line = text(inst, "head.wait", &[("seconds", wait)]);
        if let Some(mut hud) = inst.hud(player) {
            hud.action_bar(&line);
        }
        inst.sound_to(player, "minecraft:block.note_block.bass", 0.8, 1.0);
        return;
    }
    if inst.game_mode(player) != Some(1)
        && let Some(inv) = inst.inventory_mut(player)
    {
        inv.items[slot].shrink(1);
        if inv.items[slot].count <= 0 {
            inv.items[slot] = ItemStack::EMPTY;
        }
    }
    inst.add_effect(player, "minecraft:regeneration", 1, 100);
    inst.add_effect(player, "minecraft:absorption", 0, 2400);
    inst.set_cooldown(player, item, crate::uhc::GOLDEN_HEAD_COOLDOWN_TICKS);
    inst.sound_to(player, "minecraft:entity.player.burp", 1.0, 1.2);
    inst.sound_to(player, "minecraft:item.totem.use", 0.35, 1.8);
    let line = text(inst, "head.used", &[]);
    if let Some(mut hud) = inst.hud(player) {
        hud.action_bar(&line);
    }
}

pub fn apply_underwater_effects(inst: &mut Instance, player: Uuid) {
    for effect in ["minecraft:conduit_power", "minecraft:night_vision"] {
        inst.add_effect(player, effect, 0, -1);
    }
}

pub type KitLayouts = HashMap<String, BTreeMap<usize, usize>>;

/// Hunger lock & saturation rules (`FoodPolicy.java`).
pub struct FoodPolicy;

impl FoodPolicy {
    pub const FULL: i32 = 20;

    pub fn apply(inst: &mut Instance, player: Uuid, hunger_locked: bool) {
        if hunger_locked {
            inst.set_food(player, Self::FULL, 0.0);
        } else {
            inst.set_food(player, Self::FULL, Self::FULL as f32);
        }
    }
}

pub fn completed_layout(active_layout: &BTreeMap<usize, usize>) -> Vec<usize> {
    if !validate_layout(active_layout) {
        return (0..INV_SIZE).collect();
    }
    // Complete each open path (e.g. 0→1→3) with 3→0 so a partial layout
    // cannot erase the item that used to occupy the last destination.
    let mut destinations: Vec<_> = (0..INV_SIZE).collect();
    let targets: HashSet<_> = active_layout.values().copied().collect();
    for (&src, &dst) in active_layout {
        destinations[src] = dst;
        if !targets.contains(&src) {
            let mut end = dst;
            while let Some(&next) = active_layout.get(&end) {
                end = next;
            }
            destinations[end] = src;
        }
    }
    destinations
}

/// Validates a layout mapping (`src -> dst` all within `0..=40`, unique `dst` targets).
pub fn validate_layout(map: &BTreeMap<usize, usize>) -> bool {
    let mut dsts = HashSet::new();
    for (&src, &dst) in map {
        if src >= INV_SIZE || dst >= INV_SIZE || !dsts.insert(dst) {
            return false;
        }
    }
    true
}

/// Encodes/decodes per-kit inventory layouts (`LayoutCodec.java`: `"KIT:0>1,1>0;..."`).
pub struct LayoutCodec;

impl LayoutCodec {
    pub fn serialize(layouts: &HashMap<String, BTreeMap<usize, usize>>) -> String {
        let mut keys: Vec<_> = layouts.keys().collect();
        keys.sort();
        let mut parts = Vec::new();
        for raw_key in keys {
            let Some(map) = layouts.get(raw_key) else {
                continue;
            };
            if raw_key.trim().is_empty() || map.is_empty() {
                continue;
            }
            let key: String = canonical_kit_id(raw_key)
                .chars()
                .filter(|c| !matches!(c, ';' | ':' | ',' | '>'))
                .collect();
            if key.is_empty() {
                continue;
            }
            let pairs: Vec<String> = map.iter().map(|(s, d)| format!("{s}>{d}")).collect();
            parts.push(format!("{key}:{}", pairs.join(",")));
        }
        parts.join(";")
    }

    /// Storage must reject the entire field on corruption. A tolerant display decode
    /// followed by a save would otherwise destroy every undecodable entry.
    pub fn deserialize_for_storage(raw: &str) -> Result<KitLayouts, &'static str> {
        let mut layouts = KitLayouts::new();
        if raw.trim().is_empty() {
            return Ok(layouts);
        }
        for group in raw.split(';') {
            let (key, body) = group.split_once(':').ok_or("missing kit id")?;
            let id = canonical_kit_id(key);
            if id.is_empty() || id.contains([',', '>']) || layouts.contains_key(&id) {
                return Err("invalid or duplicate kit id");
            }
            let mut map = BTreeMap::new();
            for entry in body.split(',') {
                let (from, to) = entry.split_once('>').ok_or("invalid slot mapping")?;
                let src = from.trim().parse().map_err(|_| "invalid source")?;
                let dst = to.trim().parse().map_err(|_| "invalid destination")?;
                if map.insert(src, dst).is_some() {
                    return Err("duplicate source");
                }
            }
            if !validate_layout(&map) {
                return Err("invalid permutation");
            }
            layouts.insert(id, map);
        }
        Ok(layouts)
    }

    pub fn deserialize(raw: &str) -> HashMap<String, BTreeMap<usize, usize>> {
        let mut out: HashMap<String, BTreeMap<usize, usize>> = HashMap::new();
        for kit_part in raw.split(';') {
            let Some((k, rest)) = kit_part.split_once(':') else {
                continue;
            };
            if k.is_empty() {
                continue;
            }
            let kit_id = canonical_kit_id(k);
            let mut map = BTreeMap::new();
            for pair in rest.split(',') {
                let Some((s, d)) = pair.split_once('>') else {
                    continue;
                };
                if let (Ok(src), Ok(dst)) = (s.trim().parse::<usize>(), d.trim().parse::<usize>())
                    && src < INV_SIZE
                    && dst < INV_SIZE
                {
                    map.insert(src, dst);
                }
            }
            if !map.is_empty() && validate_layout(&map) {
                out.insert(kit_id, map);
            }
        }
        out
    }
}

/// Custom item properties & armor trim for the `VANILLA` custom kit editor.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VanillaCustomItem {
    pub item: String,
    pub count: i32,
    pub enchants: Vec<(String, i32)>,
    pub custom_name: Option<String>,
    pub trim_pattern: Option<String>,
    pub trim_material: Option<String>,
    pub shulker_contents: Vec<(u8, VanillaCustomItem)>,
}

impl VanillaCustomItem {
    pub fn simple(item: &str, count: i32) -> Self {
        Self {
            item: item.to_owned(),
            count: count.clamp(1, 64),
            enchants: Vec::new(),
            custom_name: None,
            trim_pattern: None,
            trim_material: None,
            shulker_contents: Vec::new(),
        }
    }

    /// Swaps item type while clamping stack size and dropping illegal enchants.
    pub fn change_material(&mut self, new_item: &str, max_stack: i32) {
        self.item = new_item.to_owned();
        self.count = self.count.clamp(1, max_stack.max(1));
        self.enchants
            .retain(|(e, lvl)| *lvl > 0 && is_enchant_compatible(new_item, e));
    }

    pub fn set_enchant(&mut self, ench: &str, level: i32, max_level: i32) -> bool {
        if level <= 0 {
            self.enchants.retain(|(e, _)| e != ench);
            return true;
        }
        if !is_enchant_compatible(&self.item, ench) || level > max_level {
            return false;
        }
        if let Some((_, l)) = self.enchants.iter_mut().find(|(e, _)| e == ench) {
            *l = level;
        } else {
            self.enchants.push((ench.to_owned(), level));
        }
        true
    }

    pub fn set_trim(&mut self, pattern: Option<&str>, material: Option<&str>) {
        self.trim_pattern = pattern.map(str::to_owned);
        self.trim_material = material.map(str::to_owned);
    }

    pub fn to_kit_item(&self) -> KitItemSpec {
        KitItemSpec {
            item: self.item.clone(),
            count: self.count,
            enchants: self.enchants.clone(),
            potion: None,
            charged_projectiles: Vec::new(),
            display_name: self.custom_name.clone(),
            golden_head: false,
            container: self
                .shulker_contents
                .iter()
                .map(|(s, sub)| (*s, sub.to_kit_item()))
                .collect(),
            ..KitItemSpec::simple(&self.item, self.count)
        }
    }
}

fn is_enchant_compatible(item: &str, ench: &str) -> bool {
    let bare_item = item.strip_prefix("minecraft:").unwrap_or(item);
    let bare_ench = ench.strip_prefix("minecraft:").unwrap_or(ench);
    match bare_ench {
        "unbreaking" | "mending" => {
            !bare_item.ends_with("potion")
                && !matches!(
                    bare_item,
                    "golden_apple" | "ender_pearl" | "end_crystal" | "obsidian"
                )
        }
        "protection" | "blast_protection" | "projectile_protection" | "fire_protection" => {
            bare_item.ends_with("_helmet")
                || bare_item.ends_with("_chestplate")
                || bare_item.ends_with("_leggings")
                || bare_item.ends_with("_boots")
        }
        "sharpness" | "knockback" | "fire_aspect" | "sweeping_edge" => {
            bare_item.ends_with("_sword") || (bare_ench == "sharpness" && bare_item.ends_with("_axe"))
        }
        "density" | "breach" | "wind_burst" => bare_item == "mace",
        "power" | "punch" | "flame" | "infinity" => bare_item == "bow",
        "quick_charge" | "multishot" | "piercing" => bare_item == "crossbow",
        "riptide" | "loyalty" | "impaling" | "channeling" => bare_item == "trident",
        "efficiency" | "fortune" | "silk_touch" => {
            bare_item.ends_with("_pickaxe") || bare_item.ends_with("_axe") || bare_item.ends_with("_shovel")
        }
        "feather_falling" | "depth_strider" | "soul_speed" => bare_item.ends_with("_boots"),
        "respiration" | "aqua_affinity" => bare_item.ends_with("_helmet"),
        "swift_sneak" => bare_item.ends_with("_leggings"),
        _ => false,
    }
}

pub const VANILLA_CATALOG_ALLOWED: &[&str] = &[
    "minecraft:netherite_sword",
    "minecraft:netherite_axe",
    "minecraft:netherite_pickaxe",
    "minecraft:netherite_shovel",
    "minecraft:netherite_helmet",
    "minecraft:netherite_chestplate",
    "minecraft:netherite_leggings",
    "minecraft:netherite_boots",
    "minecraft:diamond_sword",
    "minecraft:elytra",
    "minecraft:mace",
    "minecraft:trident",
    "minecraft:bow",
    "minecraft:crossbow",
    "minecraft:shield",
    "minecraft:totem_of_undying",
    "minecraft:end_crystal",
    "minecraft:obsidian",
    "minecraft:respawn_anchor",
    "minecraft:glowstone",
    "minecraft:ender_pearl",
    "minecraft:golden_apple",
    "minecraft:experience_bottle",
    "minecraft:wind_charge",
    "minecraft:firework_rocket",
    "minecraft:arrow",
    "minecraft:tipped_arrow",
    "minecraft:purple_shulker_box",
];

/// Player's editable custom `VANILLA` preset (`VanillaKitsMenu` / `ItemEditorMenu`).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct VanillaCustomPreset {
    pub name: String,
    pub armor: [Option<VanillaCustomItem>; 4],
    pub slots: Vec<Option<VanillaCustomItem>>,
    pub offhand: Option<VanillaCustomItem>,
}

impl VanillaCustomPreset {
    pub fn empty(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            armor: [None, None, None, None],
            slots: vec![None; 36],
            offhand: None,
        }
    }

    pub fn validate(&self) -> Result<(), &'static str> {
        if self.slots.len() != 36 {
            return Err("vanilla custom kit must have 36 storage slots");
        }
        for item in self
            .armor
            .iter()
            .flatten()
            .chain(self.slots.iter().flatten())
            .chain(self.offhand.iter())
        {
            Self::validate_item(item)?;
        }
        Ok(())
    }

    fn validate_item(item: &VanillaCustomItem) -> Result<(), &'static str> {
        if !VANILLA_CATALOG_ALLOWED.contains(&item.item.as_str()) {
            return Err("disallowed item in vanilla custom kit");
        }
        if item.count <= 0 || item.count > 64 {
            return Err("invalid stack count in vanilla custom kit");
        }
        for (_, sub) in &item.shulker_contents {
            if sub.item.ends_with("shulker_box") {
                return Err("nested shulker boxes are forbidden");
            }
            Self::validate_item(sub)?;
        }
        Ok(())
    }
}

/// A kit of the plugin's own list, not one made with `/kitadmin`.
pub fn is_built_in(id: &str) -> bool {
    DISPLAY_ORDER.contains(&id) || id == "SWORD_PVP"
}

/// Complete kit registry initialized from the exact `KitRegistry.java` defaults.
#[derive(Clone)]
pub struct KitRegistry {
    kits: Vec<KitDef>,
    index: HashMap<String, usize>,
}

impl Default for KitRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl KitRegistry {
    pub fn new() -> Self {
        let defs = vec![
            create_sword_kit(),
            create_axe_kit(),
            create_dpot_kit(),
            create_npot_kit(),
            create_uhc_kit(),
            create_smp_kit(),
            create_mace_kit(),
            create_vanilla_kit(),
            create_sumo_kit(),
            create_classic_kit(),
            create_boxing_kit(),
            create_bow_kit(),
            create_creeper_kit(),
            create_combo_kit(),
            create_underwater_kit(),
            create_sword_pvp_kit(),
        ];
        let mut reg = Self {
            kits: Vec::new(),
            index: HashMap::new(),
        };
        for k in defs {
            reg.register(k);
        }
        reg
    }

    pub fn register(&mut self, kit: KitDef) {
        let key = kit.id.to_ascii_uppercase();
        if let Some(&i) = self.index.get(&key) {
            self.kits[i] = kit;
        } else {
            let i = self.kits.len();
            self.index.insert(key, i);
            self.kits.push(kit);
        }
    }

    pub fn get(&self, id: &str) -> Option<&KitDef> {
        let canon = canonical_kit_id(id);
        self.index.get(&canon).map(|&i| &self.kits[i])
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut KitDef> {
        let canon = canonical_kit_id(id);
        self.index.get(&canon).copied().map(|i| &mut self.kits[i])
    }

    pub fn find(&self, query: &str) -> Option<&KitDef> {
        let trimmed = query.trim();
        if let Some(k) = self.get(trimmed) {
            return Some(k);
        }
        self.kits
            .iter()
            .find(|k| k.display_name.eq_ignore_ascii_case(trimmed))
    }

    pub fn display_kits(&self) -> Vec<&KitDef> {
        let made = self
            .kits
            .iter()
            .filter(|k| !DISPLAY_ORDER.contains(&k.id.as_str()) && k.id != "SWORD_PVP");
        DISPLAY_ORDER
            .iter()
            .filter_map(|id| self.get(id))
            .chain(made)
            .collect()
    }

    /// Every kit, as administrators see them.
    pub fn all(&self) -> &[KitDef] {
        &self.kits
    }

    /// Takes a kit made by an administrator away. The built-in ones stay: queues, arenas and
    /// NPCs lead to them.
    pub fn remove(&mut self, id: &str) -> bool {
        let Some(kit) = self.get(id).filter(|k| !is_built_in(&k.id)) else {
            return false;
        };
        let id = kit.id.clone();
        self.kits.retain(|k| k.id != id);
        self.index = (0..)
            .zip(&self.kits)
            .map(|(i, k)| (k.id.to_ascii_uppercase(), i))
            .collect();
        true
    }

    /// Applies a `KitAdmin` modification cleanly.
    pub fn admin_update(&mut self, id: &str, f: impl FnOnce(&mut KitDef)) -> bool {
        if let Some(k) = self.get_mut(id) {
            f(k);
            true
        } else {
            false
        }
    }
}

fn s(item: &str, count: i32) -> Option<KitItemSpec> {
    Some(KitItemSpec::simple(item, count))
}

fn se(item: &str, enchants: &[(&str, i32)]) -> Option<KitItemSpec> {
    Some(KitItemSpec::simple(item, 1).with_enchants(enchants))
}

fn splash_opt(potion: &str) -> Option<KitItemSpec> {
    Some(KitItemSpec::splash(potion))
}

fn drink_opt(potion: &str) -> Option<KitItemSpec> {
    Some(KitItemSpec::drink_potion(potion))
}

fn golden_head_spec(count: i32) -> KitItemSpec {
    KitItemSpec {
        golden_head: true,
        ..KitItemSpec::simple("minecraft:player_head", count).styled(
            "<gold><bold>골든 헤드",
            &[
                "우클릭 시 즉시 섭취합니다.",
                "<dark_gray>›</dark_gray> <red>재생 II</red> (5초)",
                "<dark_gray>›</dark_gray> <yellow>흡수 I</yellow> (2분)",
                "<dark_gray>›</dark_gray> 재사용 대기시간: <yellow>10초</yellow>",
            ],
        )
    }
}

fn potion_shulker_box() -> KitItemSpec {
    let mut contents = Vec::with_capacity(27);
    for slot in 0..14u8 {
        contents.push((slot, KitItemSpec::splash("minecraft:strong_swiftness")));
    }
    for slot in 14..27u8 {
        contents.push((slot, KitItemSpec::splash("minecraft:strong_strength")));
    }
    KitItemSpec {
        container: contents,
        ..KitItemSpec::simple("minecraft:yellow_shulker_box", 1)
            .styled("<yellow><bold>포션 셜커 상자", &["신속 II x14", "힘 II x13"])
    }
}

pub fn vanilla_shulker_box() -> KitItemSpec {
    let contents = vec![
        (
            0,
            KitItemSpec::simple("minecraft:netherite_helmet", 1).with_enchants(&[
                ("minecraft:protection", 4),
                ("minecraft:unbreaking", 3),
                ("minecraft:mending", 1),
                ("minecraft:respiration", 3),
                ("minecraft:aqua_affinity", 1),
            ]),
        ),
        (
            1,
            KitItemSpec::simple("minecraft:netherite_chestplate", 1).with_enchants(&[
                ("minecraft:protection", 4),
                ("minecraft:unbreaking", 3),
                ("minecraft:mending", 1),
            ]),
        ),
        (
            2,
            KitItemSpec::simple("minecraft:netherite_leggings", 1).with_enchants(&[
                ("minecraft:blast_protection", 4),
                ("minecraft:unbreaking", 3),
                ("minecraft:mending", 1),
            ]),
        ),
        (
            3,
            KitItemSpec::simple("minecraft:netherite_boots", 1).with_enchants(&[
                ("minecraft:protection", 4),
                ("minecraft:unbreaking", 3),
                ("minecraft:mending", 1),
                ("minecraft:feather_falling", 4),
                ("minecraft:depth_strider", 3),
                ("minecraft:soul_speed", 3),
            ]),
        ),
        (
            4,
            KitItemSpec::simple("minecraft:elytra", 1)
                .with_enchants(&[("minecraft:unbreaking", 3), ("minecraft:mending", 1)]),
        ),
        (
            5,
            KitItemSpec::simple("minecraft:shield", 1)
                .with_enchants(&[("minecraft:unbreaking", 3), ("minecraft:mending", 1)]),
        ),
        (
            6,
            KitItemSpec::simple("minecraft:trident", 1).with_enchants(&[
                ("minecraft:riptide", 3),
                ("minecraft:impaling", 5),
                ("minecraft:unbreaking", 3),
            ]),
        ),
        (
            7,
            KitItemSpec::simple("minecraft:bow", 1).with_enchants(&[
                ("minecraft:power", 5),
                ("minecraft:flame", 1),
                ("minecraft:punch", 2),
                ("minecraft:infinity", 1),
                ("minecraft:unbreaking", 3),
            ]),
        ),
        (8, KitItemSpec::simple("minecraft:firework_rocket", 64)),
        (
            9,
            KitItemSpec::simple("minecraft:netherite_sword", 1).with_enchants(&[
                ("minecraft:sharpness", 5),
                ("minecraft:unbreaking", 3),
                ("minecraft:sweeping_edge", 3),
                ("minecraft:knockback", 1),
            ]),
        ),
        (
            10,
            KitItemSpec::simple("minecraft:netherite_axe", 1).with_enchants(&[
                ("minecraft:sharpness", 5),
                ("minecraft:efficiency", 5),
                ("minecraft:unbreaking", 3),
            ]),
        ),
        (
            11,
            KitItemSpec::simple("minecraft:netherite_pickaxe", 1).with_enchants(&[
                ("minecraft:efficiency", 5),
                ("minecraft:unbreaking", 3),
                ("minecraft:fortune", 3),
            ]),
        ),
        (
            12,
            KitItemSpec::simple("minecraft:netherite_shovel", 1)
                .with_enchants(&[("minecraft:efficiency", 5), ("minecraft:unbreaking", 3)]),
        ),
        (
            13,
            KitItemSpec::simple("minecraft:mace", 1)
                .with_enchants(&[("minecraft:density", 5), ("minecraft:unbreaking", 3)]),
        ),
        (14, KitItemSpec::splash("minecraft:strong_swiftness")),
        (15, KitItemSpec::splash("minecraft:strong_strength")),
        (16, KitItemSpec::simple("minecraft:totem_of_undying", 1)),
        (17, KitItemSpec::simple("minecraft:totem_of_undying", 1)),
        (18, KitItemSpec::simple("minecraft:totem_of_undying", 1)),
        (19, KitItemSpec::simple("minecraft:totem_of_undying", 1)),
        (20, KitItemSpec::simple("minecraft:totem_of_undying", 1)),
        (21, KitItemSpec::simple("minecraft:totem_of_undying", 1)),
        (22, KitItemSpec::simple("minecraft:ender_pearl", 16)),
        (23, KitItemSpec::simple("minecraft:ender_pearl", 16)),
        (24, KitItemSpec::simple("minecraft:golden_apple", 64)),
        (25, KitItemSpec::simple("minecraft:experience_bottle", 64)),
        (26, KitItemSpec::simple("minecraft:arrow", 64)),
    ];
    KitItemSpec {
        container: contents,
        ..KitItemSpec::simple("minecraft:purple_shulker_box", 1)
            .styled("<light_purple><bold>백업 셜커 상자", &[])
    }
}

fn charged_crossbow(enchants: &[(&str, i32)], proj: &str, count: usize) -> Option<KitItemSpec> {
    Some(KitItemSpec {
        charged_projectiles: vec![proj.to_owned(); count],
        ..KitItemSpec::simple("minecraft:crossbow", 1).with_enchants(enchants)
    })
}

fn create_sword_kit() -> KitDef {
    let mut k = KitDef::base("SWORD", "소드", "minecraft:diamond_sword");
    k.natural_regen = false;
    k.hunger_locked = true;
    k.armor = [
        se(
            "minecraft:diamond_helmet",
            &[("minecraft:protection", 4), ("minecraft:unbreaking", 3)],
        ),
        se(
            "minecraft:diamond_chestplate",
            &[("minecraft:protection", 4), ("minecraft:unbreaking", 3)],
        ),
        se(
            "minecraft:diamond_leggings",
            &[("minecraft:protection", 4), ("minecraft:unbreaking", 3)],
        ),
        se(
            "minecraft:diamond_boots",
            &[("minecraft:protection", 4), ("minecraft:unbreaking", 3)],
        ),
    ];
    k.items[0] = se("minecraft:diamond_sword", &[("minecraft:unbreaking", 3)]);
    k
}

fn create_axe_kit() -> KitDef {
    let mut k = KitDef::base("AXE", "도끼", "minecraft:diamond_axe");
    k.show_hp = false;
    k.natural_regen = false;
    k.hunger_locked = true;
    k.armor = [
        s("minecraft:diamond_helmet", 1),
        s("minecraft:diamond_chestplate", 1),
        s("minecraft:diamond_leggings", 1),
        s("minecraft:diamond_boots", 1),
    ];
    k.items[0] = s("minecraft:diamond_sword", 1);
    k.items[1] = s("minecraft:diamond_axe", 1);
    k.items[2] = s("minecraft:bow", 1);
    k.items[3] = s("minecraft:crossbow", 1);
    k.items[8] = s("minecraft:arrow", 6);
    k.offhand = s("minecraft:shield", 1);
    k
}

fn create_dpot_kit() -> KitDef {
    let mut k = KitDef::base("DPOT", "DPOT", "minecraft:splash_potion");
    k.icon_potion = Some("minecraft:strong_healing".into());
    k.show_hp = false;
    k.armor = [
        se(
            "minecraft:diamond_helmet",
            &[("minecraft:protection", 4), ("minecraft:unbreaking", 3)],
        ),
        se(
            "minecraft:diamond_chestplate",
            &[("minecraft:protection", 4), ("minecraft:unbreaking", 3)],
        ),
        se(
            "minecraft:diamond_leggings",
            &[("minecraft:protection", 4), ("minecraft:unbreaking", 3)],
        ),
        se(
            "minecraft:diamond_boots",
            &[("minecraft:protection", 4), ("minecraft:unbreaking", 3)],
        ),
    ];
    k.items[0] = se(
        "minecraft:diamond_sword",
        &[
            ("minecraft:sharpness", 5),
            ("minecraft:sweeping_edge", 3),
            ("minecraft:unbreaking", 3),
        ],
    );
    for i in 1..=8 {
        k.items[i] = splash_opt("minecraft:strong_healing");
    }
    for row_start in [9usize, 18, 27] {
        for i in row_start..=row_start + 5 {
            k.items[i] = splash_opt("minecraft:strong_healing");
        }
        k.items[row_start + 6] = splash_opt("minecraft:strong_swiftness");
        k.items[row_start + 7] = splash_opt("minecraft:strong_strength");
        k.items[row_start + 8] = splash_opt("minecraft:regeneration");
    }
    k.offhand = s("minecraft:cooked_beef", 5);
    k
}

fn create_npot_kit() -> KitDef {
    let mut k = KitDef::base("NPOT", "NPOT", "minecraft:netherite_chestplate");
    k.show_hp = false;
    k.armor = [
        se(
            "minecraft:netherite_helmet",
            &[
                ("minecraft:protection", 4),
                ("minecraft:unbreaking", 3),
                ("minecraft:mending", 1),
            ],
        ),
        se(
            "minecraft:netherite_chestplate",
            &[
                ("minecraft:protection", 4),
                ("minecraft:unbreaking", 3),
                ("minecraft:mending", 1),
            ],
        ),
        se(
            "minecraft:netherite_leggings",
            &[
                ("minecraft:protection", 4),
                ("minecraft:unbreaking", 3),
                ("minecraft:mending", 1),
            ],
        ),
        se(
            "minecraft:netherite_boots",
            &[
                ("minecraft:protection", 4),
                ("minecraft:unbreaking", 3),
                ("minecraft:mending", 1),
            ],
        ),
    ];
    k.items[0] = se(
        "minecraft:netherite_sword",
        &[
            ("minecraft:sharpness", 5),
            ("minecraft:sweeping_edge", 3),
            ("minecraft:unbreaking", 3),
        ],
    );
    for i in 1..=5 {
        k.items[i] = splash_opt("minecraft:strong_healing");
    }
    k.items[6] = splash_opt("minecraft:strong_strength");
    k.items[7] = splash_opt("minecraft:strong_swiftness");
    k.items[8] = s("minecraft:totem_of_undying", 1);
    for i in 9..=13 {
        k.items[i] = splash_opt("minecraft:strong_healing");
    }
    for i in 14..=17 {
        k.items[i] = splash_opt("minecraft:strong_strength");
    }
    for i in 18..=22 {
        k.items[i] = splash_opt("minecraft:strong_healing");
    }
    for i in 23..=26 {
        k.items[i] = splash_opt("minecraft:strong_swiftness");
    }
    for i in 27..=33 {
        k.items[i] = splash_opt("minecraft:strong_healing");
    }
    k.items[34] = s("minecraft:experience_bottle", 64);
    k.items[35] = s("minecraft:totem_of_undying", 1);
    k.offhand = s("minecraft:golden_apple", 64);
    k
}

fn create_uhc_kit() -> KitDef {
    let mut k = KitDef::base("UHC", "UHC", "minecraft:golden_apple");
    k.show_hp = false;
    k.map_damaging = true;
    k.requires_isolation = true;
    k.armor = [
        se("minecraft:diamond_helmet", &[("minecraft:protection", 3)]),
        se("minecraft:diamond_chestplate", &[("minecraft:protection", 2)]),
        se("minecraft:diamond_leggings", &[("minecraft:protection", 2)]),
        se("minecraft:diamond_boots", &[("minecraft:protection", 3)]),
    ];
    k.items[0] = se("minecraft:diamond_sword", &[("minecraft:sharpness", 3)]);
    k.items[1] = se("minecraft:diamond_axe", &[("minecraft:efficiency", 3)]);
    k.items[2] = s("minecraft:golden_apple", 8);
    k.items[3] = Some(golden_head_spec(2));
    k.items[4] = s("minecraft:oak_planks", 64);
    k.items[5] = s("minecraft:water_bucket", 1);
    k.items[6] = s("minecraft:lava_bucket", 1);
    k.items[7] = charged_crossbow(&[("minecraft:piercing", 1)], "minecraft:arrow", 1);
    k.items[8] = s("minecraft:cobweb", 8);
    k.items[12] = s("minecraft:water_bucket", 1);
    k.items[13] = s("minecraft:water_bucket", 1);
    k.items[14] = s("minecraft:water_bucket", 1);
    k.items[17] = s("minecraft:arrow", 10);
    k.items[22] = s("minecraft:lava_bucket", 1);
    k.items[26] = se("minecraft:bow", &[("minecraft:power", 1)]);
    k.items[31] = se("minecraft:diamond_pickaxe", &[("minecraft:efficiency", 3)]);
    k.items[35] = s("minecraft:oak_planks", 64);
    k.offhand = s("minecraft:shield", 1);
    k
}

fn create_smp_kit() -> KitDef {
    let mut k = KitDef::base("SMP", "SMP", "minecraft:shield");
    k.armor = [
        se(
            "minecraft:netherite_helmet",
            &[
                ("minecraft:protection", 4),
                ("minecraft:unbreaking", 3),
                ("minecraft:mending", 1),
                ("minecraft:respiration", 3),
                ("minecraft:aqua_affinity", 1),
            ],
        ),
        se(
            "minecraft:netherite_chestplate",
            &[
                ("minecraft:protection", 4),
                ("minecraft:unbreaking", 3),
                ("minecraft:mending", 1),
            ],
        ),
        se(
            "minecraft:netherite_leggings",
            &[
                ("minecraft:protection", 4),
                ("minecraft:unbreaking", 3),
                ("minecraft:mending", 1),
                ("minecraft:swift_sneak", 3),
            ],
        ),
        se(
            "minecraft:netherite_boots",
            &[
                ("minecraft:protection", 4),
                ("minecraft:unbreaking", 3),
                ("minecraft:mending", 1),
                ("minecraft:feather_falling", 4),
                ("minecraft:soul_speed", 3),
                ("minecraft:depth_strider", 3),
            ],
        ),
    ];
    k.items[0] = se(
        "minecraft:netherite_sword",
        &[
            ("minecraft:sharpness", 5),
            ("minecraft:sweeping_edge", 3),
            ("minecraft:fire_aspect", 2),
            ("minecraft:knockback", 1),
            ("minecraft:unbreaking", 3),
        ],
    );
    k.items[1] = s("minecraft:ender_pearl", 16);
    k.items[2] = s("minecraft:golden_apple", 64);
    k.items[3] = se(
        "minecraft:netherite_axe",
        &[
            ("minecraft:sharpness", 5),
            ("minecraft:efficiency", 5),
            ("minecraft:unbreaking", 3),
        ],
    );
    k.items[4] = s("minecraft:experience_bottle", 64);
    k.items[5] = splash_opt("minecraft:strong_strength");
    k.items[6] = splash_opt("minecraft:strong_swiftness");
    k.items[7] = splash_opt("minecraft:long_fire_resistance");
    k.items[8] = s("minecraft:totem_of_undying", 1);
    for i in 9..=17 {
        k.items[i] = splash_opt("minecraft:strong_strength");
    }
    for i in 18..=26 {
        k.items[i] = splash_opt("minecraft:strong_swiftness");
    }
    k.items[27] = se(
        "minecraft:netherite_sword",
        &[
            ("minecraft:sharpness", 5),
            ("minecraft:sweeping_edge", 3),
            ("minecraft:fire_aspect", 2),
            ("minecraft:unbreaking", 3),
        ],
    );
    k.items[28] = s("minecraft:ender_pearl", 16);
    k.items[29] = s("minecraft:golden_apple", 64);
    k.items[30] = splash_opt("minecraft:strong_strength");
    k.items[31] = splash_opt("minecraft:strong_strength");
    k.items[32] = splash_opt("minecraft:strong_swiftness");
    k.items[33] = splash_opt("minecraft:strong_swiftness");
    k.items[34] = splash_opt("minecraft:long_fire_resistance");
    k.items[35] = splash_opt("minecraft:long_fire_resistance");
    k.offhand = se(
        "minecraft:shield",
        &[("minecraft:unbreaking", 3), ("minecraft:mending", 1)],
    );
    k
}

fn create_mace_kit() -> KitDef {
    let mut k = KitDef::base("MACE", "MACE", "minecraft:mace");
    k.armor = [
        se("minecraft:netherite_helmet", &[("minecraft:protection", 4)]),
        se("minecraft:netherite_chestplate", &[("minecraft:protection", 4)]),
        se("minecraft:netherite_leggings", &[("minecraft:protection", 4)]),
        se(
            "minecraft:netherite_boots",
            &[("minecraft:protection", 4), ("minecraft:feather_falling", 4)],
        ),
    ];
    k.items[0] = se(
        "minecraft:netherite_sword",
        &[("minecraft:sharpness", 5), ("minecraft:unbreaking", 3)],
    );
    k.items[1] = se(
        "minecraft:netherite_axe",
        &[("minecraft:sharpness", 5), ("minecraft:unbreaking", 3)],
    );
    k.items[2] = s("minecraft:ender_pearl", 16);
    k.items[3] = s("minecraft:golden_apple", 64);
    k.items[4] = s("minecraft:wind_charge", 64);
    k.items[5] = s("minecraft:elytra", 1);
    k.items[6] = se(
        "minecraft:mace",
        &[("minecraft:breach", 4), ("minecraft:unbreaking", 3)],
    );
    k.items[7] = se(
        "minecraft:mace",
        &[
            ("minecraft:wind_burst", 1),
            ("minecraft:density", 5),
            ("minecraft:unbreaking", 3),
        ],
    );
    k.items[8] = se(
        "minecraft:shield",
        &[("minecraft:unbreaking", 3), ("minecraft:mending", 1)],
    );
    k.items[9] = s("minecraft:wind_charge", 64);
    for i in 10..=16 {
        k.items[i] = splash_opt("minecraft:strong_strength");
    }
    k.items[17] = Some(potion_shulker_box());
    k.items[18] = s("minecraft:ender_pearl", 16);
    for i in 19..=25 {
        k.items[i] = splash_opt("minecraft:strong_swiftness");
    }
    k.items[26] = s("minecraft:golden_apple", 64);
    k.items[27] = s("minecraft:ender_pearl", 16);
    for i in 28..=31 {
        k.items[i] = splash_opt("minecraft:strong_strength");
    }
    for i in 32..=34 {
        k.items[i] = splash_opt("minecraft:strong_swiftness");
    }
    k.items[35] = s("minecraft:totem_of_undying", 1);
    k.offhand = s("minecraft:totem_of_undying", 1);
    k
}

fn create_vanilla_kit() -> KitDef {
    let mut k = KitDef::base("VANILLA", "바닐라", "minecraft:end_crystal");
    k.map_damaging = true;
    k.requires_isolation = true;
    k.allow_shulker_in_cell = true;
    k.armor = [
        se(
            "minecraft:netherite_helmet",
            &[
                ("minecraft:protection", 4),
                ("minecraft:unbreaking", 3),
                ("minecraft:mending", 1),
                ("minecraft:respiration", 3),
                ("minecraft:aqua_affinity", 1),
            ],
        ),
        se(
            "minecraft:netherite_chestplate",
            &[
                ("minecraft:protection", 4),
                ("minecraft:unbreaking", 3),
                ("minecraft:mending", 1),
            ],
        ),
        se(
            "minecraft:netherite_leggings",
            &[
                ("minecraft:protection", 4),
                ("minecraft:unbreaking", 3),
                ("minecraft:mending", 1),
                ("minecraft:swift_sneak", 3),
            ],
        ),
        se(
            "minecraft:netherite_boots",
            &[
                ("minecraft:protection", 4),
                ("minecraft:unbreaking", 3),
                ("minecraft:mending", 1),
                ("minecraft:feather_falling", 4),
                ("minecraft:soul_speed", 3),
                ("minecraft:depth_strider", 3),
            ],
        ),
    ];
    k.items[0] = se(
        "minecraft:netherite_sword",
        &[
            ("minecraft:sharpness", 5),
            ("minecraft:sweeping_edge", 3),
            ("minecraft:knockback", 1),
            ("minecraft:unbreaking", 3),
        ],
    );
    k.items[1] = s("minecraft:ender_pearl", 16);
    k.items[2] = s("minecraft:golden_apple", 64);
    k.items[3] = s("minecraft:obsidian", 64);
    k.items[4] = s("minecraft:end_crystal", 64);
    k.items[5] = s("minecraft:respawn_anchor", 64);
    k.items[6] = s("minecraft:glowstone", 64);
    k.items[7] = charged_crossbow(
        &[
            ("minecraft:multishot", 1),
            ("minecraft:quick_charge", 3),
            ("minecraft:unbreaking", 3),
            ("minecraft:mending", 1),
        ],
        "minecraft:tipped_arrow",
        3,
    )
    .map(|bow| KitItemSpec {
        charged_potion: Some("minecraft:slow_falling".into()),
        ..bow
    });
    k.items[8] = s("minecraft:totem_of_undying", 1);
    k.items[9] = s("minecraft:ender_pearl", 16);
    k.items[10] = s("minecraft:ender_pearl", 16);
    for i in 11..=16 {
        k.items[i] = s("minecraft:totem_of_undying", 1);
    }
    k.items[17] = se(
        "minecraft:netherite_axe",
        &[
            ("minecraft:sharpness", 5),
            ("minecraft:efficiency", 5),
            ("minecraft:unbreaking", 3),
        ],
    );
    k.items[18] = s("minecraft:ender_pearl", 16);
    k.items[19] = s("minecraft:ender_pearl", 16);
    for i in 20..=25 {
        k.items[i] = s("minecraft:totem_of_undying", 1);
    }
    k.items[26] = se(
        "minecraft:netherite_pickaxe",
        &[("minecraft:efficiency", 5), ("minecraft:unbreaking", 3)],
    );
    k.items[27] = s("minecraft:ender_pearl", 16);
    k.items[28] = s("minecraft:ender_pearl", 16);
    k.items[29] = s("minecraft:golden_apple", 64);
    k.items[30] = s("minecraft:obsidian", 64);
    k.items[31] = s("minecraft:end_crystal", 64);
    k.items[32] = s("minecraft:experience_bottle", 64);
    k.items[33] = s("minecraft:experience_bottle", 64);
    k.items[34] = Some(KitItemSpec::tipped_arrow("minecraft:slow_falling", 64));
    k.items[35] = se(
        "minecraft:shield",
        &[("minecraft:unbreaking", 3), ("minecraft:mending", 1)],
    );
    k.offhand = s("minecraft:totem_of_undying", 1);
    k
}

fn create_sumo_kit() -> KitDef {
    let mut k = KitDef::base("SUMO", "스모", "minecraft:lead");
    k.natural_regen = false;
    k.hunger_locked = true;
    k.undying = true;
    k.arena_shape = ArenaShape::Circle;
    k.isolation_radius = 13;
    k.barrier_enabled = false;
    k.floor_y = 1;
    k.floor_thickness = 3;
    k.void_elimination_enabled = true;
    k.void_y = -3.0;
    k
}

fn create_classic_kit() -> KitDef {
    let mut k = KitDef::base("CLASSIC", "클래식", "minecraft:fishing_rod");
    k.armor = [
        se("minecraft:iron_helmet", &[("minecraft:protection", 2)]),
        se("minecraft:iron_chestplate", &[("minecraft:protection", 2)]),
        se("minecraft:iron_leggings", &[("minecraft:protection", 2)]),
        se("minecraft:iron_boots", &[("minecraft:protection", 2)]),
    ];
    k.items[0] = s("minecraft:iron_sword", 1);
    k.items[1] = s("minecraft:fishing_rod", 1);
    k.items[2] = s("minecraft:bow", 1);
    k.items[9] = s("minecraft:arrow", 5);
    k
}

fn create_boxing_kit() -> KitDef {
    let mut k = KitDef::base("BOXING", "복싱", "minecraft:diamond_chestplate");
    k.natural_regen = false;
    k.hunger_locked = true;
    k.undying = true;
    k.items[0] = s("minecraft:diamond_sword", 1);
    k
}

fn create_bow_kit() -> KitDef {
    let mut k = KitDef::base("BOW", "BOW", "minecraft:bow");
    k.natural_regen = false;
    k.hunger_locked = true;
    k.armor = [
        s("minecraft:chainmail_helmet", 1),
        s("minecraft:chainmail_chestplate", 1),
        s("minecraft:chainmail_leggings", 1),
        s("minecraft:chainmail_boots", 1),
    ];
    k.items[0] = se(
        "minecraft:bow",
        &[("minecraft:infinity", 1), ("minecraft:punch", 1)],
    );
    k.items[1] = s("minecraft:ender_pearl", 1);
    k.items[8] = s("minecraft:arrow", 1);
    k
}

fn create_creeper_kit() -> KitDef {
    let mut k = KitDef::base("CREEPER", "크리퍼", "minecraft:creeper_spawn_egg");
    k.map_damaging = true;
    k.requires_isolation = true;
    k.armor = [
        se("minecraft:chainmail_helmet", &[("minecraft:protection", 3)]),
        se("minecraft:chainmail_chestplate", &[("minecraft:protection", 3)]),
        se("minecraft:chainmail_leggings", &[("minecraft:protection", 3)]),
        se(
            "minecraft:chainmail_boots",
            &[("minecraft:protection", 3), ("minecraft:feather_falling", 4)],
        ),
    ];
    k.items[0] = se(
        "minecraft:stone_sword",
        &[
            ("minecraft:sharpness", 5),
            ("minecraft:fire_aspect", 2),
            ("minecraft:knockback", 2),
        ],
    );
    k.items[1] = s("minecraft:creeper_spawn_egg", 64);
    k.items[2] = s("minecraft:totem_of_undying", 1);
    k.items[3] = charged_crossbow(&[("minecraft:quick_charge", 1)], "minecraft:arrow", 1);
    k.items[4] = s("minecraft:tnt", 32);
    k.items[5] = s("minecraft:ender_pearl", 16);
    k.items[6] = s("minecraft:golden_apple", 64);
    k.items[7] = s("minecraft:shield", 1);
    k.items[8] = s("minecraft:cobblestone", 64);
    k.items[9] = Some(KitItemSpec::tipped_arrow("minecraft:slowness", 10));
    k.items[10] = s("minecraft:creeper_spawn_egg", 64);
    for i in 11..=17 {
        k.items[i] = splash_opt("minecraft:strong_healing");
    }
    k.items[18] = Some(KitItemSpec::tipped_arrow("minecraft:strong_harming", 10));
    k.items[19] = s("minecraft:creeper_spawn_egg", 64);
    k.items[20] = splash_opt("minecraft:strong_healing");
    k.items[21] = splash_opt("minecraft:strong_healing");
    k.items[22] = se(
        "minecraft:golden_pickaxe",
        &[("minecraft:efficiency", 5), ("minecraft:unbreaking", 3)],
    );
    for i in 23..=26 {
        k.items[i] = splash_opt("minecraft:strong_healing");
    }
    k.items[27] = s("minecraft:water_bucket", 1);
    k.items[28] = s("minecraft:creeper_spawn_egg", 64);
    k.items[29] = splash_opt("minecraft:strong_healing");
    k.items[30] = se("minecraft:bow", &[("minecraft:power", 1), ("minecraft:punch", 2)]);
    k.items[31] = s("minecraft:cobweb", 32);
    k.items[32] = s("minecraft:ender_pearl", 16);
    k.items[33] = se(
        "minecraft:stone_axe",
        &[
            ("minecraft:sharpness", 5),
            ("minecraft:efficiency", 5),
            ("minecraft:unbreaking", 3),
        ],
    );
    k.items[34] = splash_opt("minecraft:strong_healing");
    k.items[35] = s("minecraft:cobblestone", 64);
    k.offhand = s("minecraft:totem_of_undying", 1);
    k
}

fn create_combo_kit() -> KitDef {
    let mut k = KitDef::base("COMBO", "COMBO", "minecraft:pufferfish");
    k.armor = [
        se(
            "minecraft:diamond_helmet",
            &[("minecraft:protection", 5), ("minecraft:unbreaking", 3)],
        ),
        se(
            "minecraft:diamond_chestplate",
            &[("minecraft:protection", 5), ("minecraft:unbreaking", 3)],
        ),
        se(
            "minecraft:diamond_leggings",
            &[("minecraft:protection", 5), ("minecraft:unbreaking", 3)],
        ),
        se(
            "minecraft:diamond_boots",
            &[
                ("minecraft:protection", 5),
                ("minecraft:unbreaking", 3),
                ("minecraft:feather_falling", 4),
            ],
        ),
    ];
    k.items[0] = se("minecraft:diamond_sword", &[("minecraft:sharpness", 2)]);
    k.items[1] = s("minecraft:enchanted_golden_apple", 32);
    k.items[2] = Some(KitItemSpec::drink_potion("meteus:combo").styled("<light_purple>나약함의 물약", &[]));
    k.items[3] = k.items[2].clone();
    k.items[4] = s("minecraft:ender_pearl", 5);
    k.items[5] = k.armor[0].clone();
    k.items[6] = k.armor[1].clone();
    k.items[7] = k.armor[2].clone();
    k.items[8] = k.armor[3].clone();
    k
}

fn create_underwater_kit() -> KitDef {
    let mut k = KitDef::base("UNDERWATER", "수중전", "minecraft:water_bucket");
    k.requires_isolation = true;
    k.underwater = true;
    k.arena_shape = ArenaShape::Square;
    k.isolation_radius = 25;
    k.barrier_enabled = true;
    k.floor_y = 10;
    k.floor_thickness = 1;
    k.armor = [
        se(
            "minecraft:turtle_helmet",
            &[
                ("minecraft:protection", 4),
                ("minecraft:unbreaking", 3),
                ("minecraft:respiration", 3),
                ("minecraft:aqua_affinity", 1),
            ],
        ),
        se(
            "minecraft:diamond_chestplate",
            &[("minecraft:protection", 4), ("minecraft:unbreaking", 3)],
        ),
        se(
            "minecraft:diamond_leggings",
            &[("minecraft:protection", 4), ("minecraft:unbreaking", 3)],
        ),
        se(
            "minecraft:diamond_boots",
            &[
                ("minecraft:protection", 4),
                ("minecraft:unbreaking", 3),
                ("minecraft:depth_strider", 3),
            ],
        ),
    ];
    k.items[0] = se(
        "minecraft:diamond_sword",
        &[
            ("minecraft:sharpness", 4),
            ("minecraft:sweeping_edge", 3),
            ("minecraft:unbreaking", 3),
        ],
    );
    k.items[1] = se(
        "minecraft:trident",
        &[
            ("minecraft:riptide", 3),
            ("minecraft:impaling", 5),
            ("minecraft:unbreaking", 3),
        ],
    );
    k.items[2] = se(
        "minecraft:trident",
        &[
            ("minecraft:loyalty", 3),
            ("minecraft:impaling", 5),
            ("minecraft:unbreaking", 3),
        ],
    );
    k.items[3] = se(
        "minecraft:diamond_axe",
        &[("minecraft:sharpness", 3), ("minecraft:unbreaking", 3)],
    );
    k.items[4] = s("minecraft:golden_apple", 16);
    k.items[5] = s("minecraft:ender_pearl", 8);
    k.items[6] = drink_opt("minecraft:strong_strength");
    k.items[7] = drink_opt("minecraft:strong_healing");
    k.items[8] = s("minecraft:cooked_salmon", 32);
    k.items[9] = drink_opt("minecraft:strong_strength");
    k.items[10] = drink_opt("minecraft:strong_regeneration");
    k.items[11] = drink_opt("minecraft:strong_healing");
    k.items[12] = drink_opt("minecraft:strong_healing");
    k.items[13] = drink_opt("minecraft:strong_healing");
    k.offhand = se("minecraft:shield", &[("minecraft:unbreaking", 3)]);
    k
}

fn create_sword_pvp_kit() -> KitDef {
    let mut k = KitDef::base("SWORD_PVP", "L-SWORD", "minecraft:copper_sword");
    k.armor = [
        se(
            "minecraft:diamond_helmet",
            &[("minecraft:protection", 4), ("minecraft:unbreaking", 3)],
        ),
        se(
            "minecraft:diamond_chestplate",
            &[("minecraft:protection", 4), ("minecraft:unbreaking", 3)],
        ),
        se(
            "minecraft:diamond_leggings",
            &[("minecraft:protection", 4), ("minecraft:unbreaking", 3)],
        ),
        se(
            "minecraft:diamond_boots",
            &[("minecraft:protection", 4), ("minecraft:unbreaking", 3)],
        ),
    ];
    k.items[0] = se("minecraft:diamond_sword", &[("minecraft:unbreaking", 3)]);
    k.offhand = s("minecraft:golden_apple", 2);
    k
}
