//! Block drops from loot tables (`Block.getDrops`, `Block.popResource`) for players breaking
//! blocks and for explosions (`ServerExplosion.addOrAppendStack`: stacks merge up to 16).

use super::Instance;
use crate::item::{BannerPatternLayer, Bee, Comp, ItemStack};
use crate::living::enchantments;
use mc_data::blocks::BlockState;
use mc_nbt::Compound;
use mc_proto::packets::login::{GameProfile, Property};
use mc_types::BlockPos;

/// `ServerExplosion.MAX_DROPS_PER_COMBINED_STACK`.
const EXPLOSION_STACK: i32 = 16;

pub(super) struct LootRng<'a>(pub(super) &'a mut super::Rng);

impl vanilla_loot::Random for LootRng<'_> {
    fn next_float(&mut self) -> f32 {
        self.0.next_f32()
    }
    fn next_int(&mut self, bound: i32) -> i32 {
        self.0.next_int(bound)
    }
}

pub(crate) fn parse_state_props(
    blocks: &mc_data::blocks::BlockTable,
    s: BlockState,
) -> Vec<(String, String)> {
    let name = blocks.state_name(s);
    let Some((_, inner)) = name.split_once('[') else {
        return Vec::new();
    };
    inner
        .trim_end_matches(']')
        .split(',')
        .filter_map(|kv| kv.split_once('=').map(|(k, v)| (k.to_owned(), v.to_owned())))
        .collect()
}

impl Instance {
    /// Properties of a block state as (key, value) pairs.
    pub(super) fn state_props(&self, s: BlockState) -> Vec<(String, String)> {
        parse_state_props(&self.maps.blocks, s)
    }

    /// The loot of `state` at `pos`. `tool` is the item that broke it (`None` = empty hand,
    /// as for explosions); `explosion_radius` only for explosions with drop decay.
    pub(super) fn block_drops(
        &mut self,
        pos: BlockPos,
        state: BlockState,
        tool: Option<&ItemStack>,
        this_entity: bool,
        explosion_radius: Option<f32>,
    ) -> Vec<ItemStack> {
        let g = self.globals.clone();
        let block = self.maps.blocks.block_of(state).name.clone();
        let Some(table) = g.loot.block_table(&block) else {
            return Vec::new();
        };
        let props = self.state_props(state);
        let tool_name = tool
            .filter(|s| !s.is_empty())
            .map(|s| g.items.info(s.item).name.clone())
            .unwrap_or_default();
        let tool_ench: Vec<(String, i32)> = tool.map(|s| enchantments(s).to_vec()).unwrap_or_default();
        let neighbours: Vec<((i32, i32, i32), vanilla_loot::BlockDesc)> = [(0, 1, 0), (0, -1, 0)]
            .iter()
            .map(|&(dx, dy, dz)| {
                let s = self.block_at(BlockPos::new(pos.x + dx, pos.y + dy, pos.z + dz));
                (
                    (dx, dy, dz),
                    (self.maps.blocks.block_of(s).name.clone(), self.state_props(s)),
                )
            })
            .collect();
        let tag = |item: &str, tag: &str| g.combat.item_in_tag(item, tag);
        let at = |dx: i32, dy: i32, dz: i32| {
            neighbours
                .iter()
                .find(|(o, _)| *o == (dx, dy, dz))
                .map(|(_, b)| b.clone())
        };
        let cx = vanilla_loot::Context {
            tool: Some(vanilla_loot::Tool {
                item: &tool_name,
                enchantments: &tool_ench,
            }),
            block: Some(vanilla_loot::BlockCtx {
                name: &block,
                props: &props,
            }),
            explosion_radius,
            // Only whether a `THIS_ENTITY` exists is known here (the breaking player, the
            // explosion's source); its type and state are not passed to `block_drops`.
            this_entity: this_entity.then_some(vanilla_loot::EntityCtx::default()),
            item_in_tag: &tag,
            block_at: &at,
            attacker: None,
            direct_attacker: None,
            killed_by_player: false,
            damage_source: None,
            biome: None,
        };
        let drops = g.loot.roll(table, &cx, &mut LootRng(&mut self.rng));
        let mut out = Vec::new();
        for d in drops {
            let Some(mut s) = self.loot_stack(&d) else {
                // `dynamic` contents (pot sherds) are not rolled.
                continue;
            };
            for component in &d.copy_components {
                match component.as_str() {
                    "minecraft:container" => {
                        if let Some(c) = self.shulker_contents(pos) {
                            s.set(c);
                        }
                    }
                    "minecraft:custom_name" => {
                        if let Some(name) = self.block_custom_name(pos) {
                            s.set(Comp::CustomName(name));
                        }
                    }
                    "minecraft:profile" => {
                        if let Some(profile) = self
                            .world
                            .block_entity(pos.x, pos.y, pos.z)
                            .and_then(|be| profile_component(&be.data))
                        {
                            s.set(profile);
                        }
                    }
                    "minecraft:bees" => {
                        if let Some(c) = self
                            .world
                            .block_entity(pos.x, pos.y, pos.z)
                            .and_then(|be| bees_component(&be.data))
                        {
                            s.set(c);
                        }
                    }
                    "minecraft:banner_patterns" => {
                        if let Some(c) = self
                            .world
                            .block_entity(pos.x, pos.y, pos.z)
                            .and_then(|be| banner_patterns_component(&be.data))
                        {
                            s.set(c);
                        }
                    }
                    "minecraft:note_block_sound" => {
                        if let Some(sound) = self
                            .world
                            .block_entity(pos.x, pos.y, pos.z)
                            .and_then(|be| be.data.get_str("note_block_sound"))
                            .map(str::to_owned)
                        {
                            s.set(Comp::NoteBlockSound(sound));
                        }
                    }
                    "minecraft:lock" => {
                        if let Some(c) = self.block_lock(pos) {
                            s.set(c);
                        }
                    }
                    "minecraft:container_loot" => {
                        if let Some(c) = self.block_container_loot(pos) {
                            s.set(c);
                        }
                    }
                    _ => {}
                }
            }
            if !d.copy_state.is_empty() {
                s.set(Comp::BlockState(d.copy_state.clone()));
            }
            // `createStackSplitter`: no stack over its max size.
            let max = s.max_stack_size(&g.items).max(1);
            let mut left = s.count;
            while left > 0 {
                let n = left.min(max);
                out.push(s.copy_with_count(n));
                left -= n;
            }
        }
        out
    }

    /// A loot drop as an item stack (count not split).
    pub(super) fn loot_stack(&self, d: &vanilla_loot::Drop) -> Option<ItemStack> {
        let g = &self.globals;
        let id = g.items.get(&d.item)?;
        let mut s = ItemStack::new(id, d.count);
        if let Some(p) = &d.potion {
            s.set(Comp::Potion(p.clone()));
        }
        if let Some(f) = d.damage {
            let max = s.max_damage(&g.items);
            if max > 0 {
                s.set(Comp::Damage(((1.0 - f) * max as f32).floor() as i32));
            }
        }
        if !d.enchantments.is_empty() {
            // `enchant_randomly` / `enchant_with_levels` / `set_enchantments`: books store
            // their enchantments in `stored_enchantments`, other items in `enchantments`.
            let e = d.enchantments.clone();
            if d.item == "minecraft:enchanted_book" {
                s.set(Comp::StoredEnchantments(e));
            } else {
                s.set(Comp::Enchantments(e));
            }
        }
        if let Some(name) = &d.custom_name {
            s.set(Comp::CustomName(text_component(name)));
        }
        if let Some(name) = &d.item_name {
            s.set(Comp::ItemName(text_component(name)));
        }
        (s.count > 0).then_some(s)
    }

    /// `CustomName` of a container block entity (live state first, then the map's data).
    fn block_custom_name(&self, pos: BlockPos) -> Option<mc_text::Component> {
        if let Some(be) = self.block_entities.get(&pos) {
            return be.custom_name.clone();
        }
        self.world
            .block_entity(pos.x, pos.y, pos.z)
            .and_then(|be| be.data.get_str("CustomName"))
            .map(|n| mc_text::Component::text(n.trim_matches('"')))
    }

    /// `lock` item predicate of a container block entity (live state first, then map data).
    fn block_lock(&self, pos: BlockPos) -> Option<Comp> {
        if let Some(be) = self.block_entities.get(&pos) {
            return be.lock.clone().map(Comp::Lock);
        }
        self.world
            .block_entity(pos.x, pos.y, pos.z)
            .and_then(|be| be.data.get_compound("lock"))
            .cloned()
            .map(Comp::Lock)
    }

    /// `LootTable` and `LootTableSeed` of a container block entity.
    fn block_container_loot(&self, pos: BlockPos) -> Option<Comp> {
        if let Some(be) = self.block_entities.get(&pos) {
            return be.loot.clone().map(|loot_table| Comp::ContainerLoot {
                loot_table,
                seed: be.loot_seed,
            });
        }
        let data = &self.world.block_entity(pos.x, pos.y, pos.z)?.data;
        let loot_table = data.get_str("LootTable")?.to_owned();
        Some(Comp::ContainerLoot {
            loot_table,
            seed: data.get_i64("LootTableSeed").unwrap_or(0),
        })
    }

    /// `Block.popResource`: an item entity near the block center with a little hop.
    pub(super) fn pop_resource(&mut self, pos: BlockPos, stack: ItemStack) {
        if stack.is_empty() {
            return;
        }
        let mut r = || self.rng.next_f64() * 0.5 - 0.25;
        let p = [
            pos.x as f64 + 0.5 + r(),
            pos.y as f64 + 0.5 + r() - 0.125,
            pos.z as f64 + 0.5 + r(),
        ];
        let vel = [
            self.rng.next_f64() * 0.2 - 0.1,
            0.2,
            self.rng.next_f64() * 0.2 - 0.1,
        ];
        self.spawn_item(p, vel, stack, 10);
    }

    /// `ServerExplosion.addOrAppendStack`: merges explosion drops (16 per stack) and
    /// remembers where each combined stack started.
    pub(super) fn collect_explosion_drop(
        &self,
        collectors: &mut Vec<(BlockPos, ItemStack)>,
        mut stack: ItemStack,
        pos: BlockPos,
    ) {
        let t = &self.globals.items;
        for (_, c) in collectors.iter_mut() {
            if crate::entity::stacks_mergeable(c, &stack, t) {
                let n = (c.max_stack_size(t).min(EXPLOSION_STACK) - c.count).min(stack.count);
                if n > 0 {
                    c.grow(n);
                    stack.shrink(n);
                }
            }
            if stack.is_empty() {
                return;
            }
        }
        collectors.push((pos, stack));
    }
}

/// `set_name` text (`LootText`) as the component it names.
fn text_component(t: &vanilla_loot::LootText) -> mc_text::Component {
    match t {
        vanilla_loot::LootText::Text(s) => mc_text::Component::text(s.clone()),
        vanilla_loot::LootText::Translate(k) => mc_text::Component::translatable(k.clone(), Vec::new()),
    }
}

/// A beehive block entity's `bees` list as the `minecraft:bees` component.
fn bees_component(tag: &Compound) -> Option<Comp> {
    let list = tag.get_list("bees")?;
    let bees: Vec<Bee> = list
        .compounds()
        .filter_map(|c| {
            Some(Bee {
                entity_data: c.get_compound("entity_data")?.clone(),
                ticks_in_hive: c.get_i32("ticks_in_hive").unwrap_or(0),
                min_ticks_in_hive: c.get_i32("min_ticks_in_hive").unwrap_or(0),
            })
        })
        .collect();
    Some(Comp::Bees(bees))
}

/// A banner block entity's `patterns` list as the `minecraft:banner_patterns` component.
fn banner_patterns_component(tag: &Compound) -> Option<Comp> {
    let list = tag.get_list("patterns")?;
    let layers: Vec<BannerPatternLayer> = list
        .compounds()
        .filter_map(|c| {
            Some(BannerPatternLayer {
                pattern: c.get("pattern")?.clone(),
                color: c.get_str("color")?.to_owned(),
            })
        })
        .collect();
    Some(Comp::BannerPatterns(layers))
}

/// A skull block entity's `profile`/`SkullOwner` NBT as the `minecraft:profile` component.
fn profile_component(tag: &mc_nbt::Compound) -> Option<Comp> {
    let p = tag
        .get_compound("profile")
        .or_else(|| tag.get_compound("SkullOwner"))?;
    let name = p
        .get_str("name")
        .or_else(|| p.get_str("Name"))
        .unwrap_or("")
        .to_owned();
    let id = p
        .get_int_array("id")
        .or_else(|| p.get_int_array("Id"))
        .map(|arr| {
            let mut bytes = [0u8; 16];
            for (k, v) in arr.iter().take(4).enumerate() {
                bytes[k * 4..k * 4 + 4].copy_from_slice(&v.to_be_bytes());
            }
            uuid::Uuid::from_bytes(bytes)
        })
        .or_else(|| {
            p.get_str("id")
                .or_else(|| p.get_str("Id"))
                .and_then(|s| uuid::Uuid::parse_str(s).ok())
        })
        .unwrap_or_else(uuid::Uuid::nil);
    let mut properties = Vec::new();
    if let Some(list) = p.get_list("properties") {
        for c in list.compounds() {
            if let (Some(prop_name), Some(value)) = (c.get_str("name"), c.get_str("value")) {
                properties.push(Property {
                    name: prop_name.to_owned(),
                    value: value.to_owned(),
                    signature: c.get_str("signature").map(str::to_owned),
                });
            }
        }
    }
    if let Some(props) = p.get_compound("Properties") {
        for (prop_name, v) in props.iter() {
            let Some(list) = v.as_list() else { continue };
            for c in list.compounds() {
                if let Some(value) = c.get_str("Value") {
                    properties.push(Property {
                        name: prop_name.to_owned(),
                        value: value.to_owned(),
                        signature: c.get_str("Signature").map(str::to_owned),
                    });
                }
            }
        }
    }
    Some(Comp::Profile(Box::new(GameProfile { id, name, properties })))
}

#[cfg(test)]
mod tests {
    use super::profile_component;
    use crate::item::Comp;
    use mc_nbt::{Compound, List, Tag};

    #[test]
    fn profile_component_reads_skull_owner_nbt() {
        let mut props = List::new();
        let mut textures = Compound::new();
        textures.insert("name", "textures");
        textures.insert("value", "abc");
        textures.insert("signature", "sig");
        props.push(Tag::Compound(textures));
        let mut profile = Compound::new();
        profile.insert("name", "Alex");
        profile.insert("id", Tag::IntArray(vec![1, 2, 3, 4]));
        profile.insert("properties", props);
        let mut tag = Compound::new();
        tag.insert("SkullOwner", profile);
        match profile_component(&tag) {
            Some(Comp::Profile(p)) => {
                assert_eq!(p.name, "Alex");
                assert_eq!(
                    p.id,
                    uuid::Uuid::from_bytes([0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0, 4])
                );
                assert_eq!(p.properties.len(), 1);
                assert_eq!(p.properties[0].name, "textures");
                assert_eq!(p.properties[0].value, "abc");
                assert_eq!(p.properties[0].signature.as_deref(), Some("sig"));
            }
            other => panic!("expected profile component, got {other:?}"),
        }
    }
}
