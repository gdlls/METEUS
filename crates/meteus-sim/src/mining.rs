//! Mining: tool rules (`minecraft:tool` component), correct-tool checks and the destroy
//! progress of `BlockBehaviour.getDestroyProgress` / `Player.getDestroySpeed`.
//!
//! Efficiency and Aqua Affinity are applied from their enchantment data; Haste and Mining
//! Fatigue arrive with mob effects (P4).

use crate::item::{Comp, CompKind, ItemStack};
use mc_data::VersionData;
use mc_data::blocks::{BlockState, BlockTable};
use mc_data::items::{ItemId, ItemTable};
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;

/// A set of blocks (by block index).
#[derive(Clone, Debug)]
struct BlockSet(Vec<u64>);

impl BlockSet {
    fn contains(&self, block: u16) -> bool {
        self.0
            .get(block as usize / 64)
            .is_some_and(|w| w & (1 << (block % 64)) != 0)
    }
}

#[derive(Clone, Debug)]
struct Rule {
    blocks: BlockSet,
    speed: Option<f32>,
    correct_for_drops: Option<bool>,
}

#[derive(Clone, Debug)]
pub struct Tool {
    rules: Vec<Rule>,
    default_speed: f32,
    pub damage_per_block: i32,
    pub can_destroy_blocks_in_creative: bool,
}

pub struct MiningData {
    tools: HashMap<ItemId, Tool>,
}

/// The miner's situation for `Player.getDestroySpeed`.
#[derive(Clone, Copy, Debug)]
pub struct Miner<'a> {
    pub held: &'a ItemStack,
    pub helmet: &'a ItemStack,
    pub on_ground: bool,
    pub eye_in_water: bool,
    pub haste_amp: Option<i32>,
    pub fatigue_amp: Option<i32>,
}

pub fn enchantment_level(s: &ItemStack, key: &str) -> i32 {
    match s.get(CompKind::Enchantments) {
        Some(Comp::Enchantments(list)) => list.iter().find(|(k, _)| k == key).map_or(0, |(_, l)| *l),
        _ => 0,
    }
}

impl MiningData {
    pub fn load(data_dir: &Path, items: &ItemTable, blocks: &BlockTable) -> Result<Self, String> {
        let text = std::fs::read_to_string(mc_data::reference_report(data_dir, "items.json"))
            .map_err(|e| e.to_string())?;
        let report: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        let v = VersionData::load(data_dir, mc_data::REFERENCE_PROTOCOL).map_err(|e| e.to_string())?;
        // Block registry id -> block index, by name.
        let mut by_name: HashMap<&str, u16> = HashMap::new();
        for (i, b) in blocks.blocks.iter().enumerate() {
            by_name.insert(b.name.as_str(), i as u16);
        }
        let reg_to_index: HashMap<i32, u16> = v
            .static_ids
            .get("minecraft:block")
            .map(|m| {
                m.iter()
                    .filter_map(|(n, id)| by_name.get(n.as_str()).map(|&i| (*id, i)))
                    .collect()
            })
            .unwrap_or_default();
        let tags: HashMap<&str, &Vec<i32>> = v
            .tags
            .iter()
            .filter(|(r, _)| r == "minecraft:block")
            .flat_map(|(_, list)| list.iter().map(|(t, ids)| (t.as_str(), ids)))
            .collect();
        let words = blocks.blocks.len().div_ceil(64);
        let set_of = |spec: &Value| -> Result<BlockSet, String> {
            let mut set = vec![0u64; words];
            let mut add = |i: u16| set[i as usize / 64] |= 1 << (i % 64);
            let names: Vec<&str> = match spec {
                Value::String(s) => vec![s.as_str()],
                Value::Array(a) => a.iter().filter_map(Value::as_str).collect(),
                _ => return Err(format!("tool rule blocks: {spec}")),
            };
            for n in names {
                if let Some(tag) = n.strip_prefix('#') {
                    let ids = tags.get(tag).ok_or_else(|| format!("unknown block tag {tag}"))?;
                    for id in ids.iter() {
                        if let Some(&i) = reg_to_index.get(id) {
                            add(i);
                        }
                    }
                } else {
                    add(*by_name.get(n).ok_or_else(|| format!("unknown block {n}"))?);
                }
            }
            Ok(BlockSet(set))
        };
        let mut tools = HashMap::new();
        for (name, item) in report.as_object().into_iter().flatten() {
            let Some(t) = item["components"].get("minecraft:tool") else {
                continue;
            };
            let Some(id) = items.get(name) else { continue };
            let mut rules = Vec::new();
            for r in t["rules"].as_array().into_iter().flatten() {
                rules.push(Rule {
                    blocks: set_of(&r["blocks"])?,
                    speed: r["speed"].as_f64().map(|s| s as f32),
                    correct_for_drops: r["correct_for_drops"].as_bool(),
                });
            }
            tools.insert(
                id,
                Tool {
                    rules,
                    default_speed: t["default_mining_speed"].as_f64().unwrap_or(1.0) as f32,
                    damage_per_block: t["damage_per_block"].as_i64().unwrap_or(1) as i32,
                    can_destroy_blocks_in_creative: t["can_destroy_blocks_in_creative"]
                        .as_bool()
                        .unwrap_or(true),
                },
            );
        }
        Ok(Self { tools })
    }

    pub fn tool(&self, s: &ItemStack) -> Option<&Tool> {
        if s.is_empty() {
            None
        } else {
            self.tools.get(&s.item)
        }
    }

    /// `ItemStack.getDestroySpeed` (`Tool.getMiningSpeed`): the first matching rule that
    /// has a speed decides; rules without one (`incorrect_for_*_tool`) are passed over.
    pub fn tool_speed(&self, held: &ItemStack, state: BlockState, t: &BlockTable) -> f32 {
        let Some(tool) = self.tool(held) else { return 1.0 };
        let b = t.info(state).block;
        tool.rules
            .iter()
            .find(|r| r.speed.is_some() && r.blocks.contains(b))
            .and_then(|r| r.speed)
            .unwrap_or(tool.default_speed)
    }

    /// `ItemStack.isCorrectToolForDrops` (`Tool.isCorrectForDrops`): the first matching
    /// rule that states `correct_for_drops` decides.
    pub fn correct_for_drops(&self, held: &ItemStack, state: BlockState, t: &BlockTable) -> bool {
        let Some(tool) = self.tool(held) else { return false };
        let b = t.info(state).block;
        tool.rules
            .iter()
            .find(|r| r.correct_for_drops.is_some() && r.blocks.contains(b))
            .and_then(|r| r.correct_for_drops)
            .unwrap_or(false)
    }

    /// `Player.hasCorrectToolForDrops`.
    pub fn has_correct_tool(&self, held: &ItemStack, state: BlockState, t: &BlockTable) -> bool {
        !t.info(state).requires_correct_tool || self.correct_for_drops(held, state, t)
    }

    /// `Player.getDestroySpeed`.
    pub fn destroy_speed(&self, m: Miner<'_>, state: BlockState, t: &BlockTable) -> f32 {
        let mut speed = self.tool_speed(m.held, state, t);
        if speed > 1.0 {
            let eff = enchantment_level(m.held, "minecraft:efficiency");
            if eff > 0 {
                speed += (eff * eff + 1) as f32; // mining_efficiency: levels_squared + 1
            }
        }
        if let Some(amp) = m.haste_amp {
            speed *= 1.0 + (amp + 1).max(0) as f32 * 0.2;
        }
        if let Some(amp) = m.fatigue_amp {
            speed *= match amp {
                i32::MIN..=0 => 0.3,
                1 => 0.09,
                2 => 0.0027,
                _ => 8.1E-4,
            };
        }
        if m.eye_in_water {
            // submerged_mining_speed: base 0.2, Aqua Affinity adds 4 per level (multiplied total).
            let aqua = enchantment_level(m.helmet, "minecraft:aqua_affinity");
            let attr = 0.2 * (1.0 + 4.0 * aqua as f64);
            speed *= attr as f32;
        }
        if !m.on_ground {
            speed /= 5.0;
        }
        speed
    }

    /// `BlockBehaviour.getDestroyProgress`: fraction of the block broken per tick.
    pub fn destroy_progress(&self, m: Miner<'_>, state: BlockState, t: &BlockTable) -> f32 {
        let hardness = t.info(state).destroy_speed;
        if hardness == -1.0 {
            return 0.0;
        }
        let div = if self.has_correct_tool(m.held, state, t) {
            30.0
        } else {
            100.0
        };
        self.destroy_speed(m, state, t) / hardness / div
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vanilla_breaking_speeds() {
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let items = ItemTable::load(&data).unwrap();
        let blocks = BlockTable::load(&data).unwrap();
        let m = MiningData::load(&data, &items, &blocks).unwrap();
        let stone = blocks.state("minecraft:stone", &[]).unwrap();
        let hand = ItemStack::EMPTY;
        let pick = ItemStack::new(items.get("diamond_pickaxe").unwrap(), 1);
        let air = ItemStack::EMPTY;
        let miner = |held| Miner {
            held,
            helmet: &air,
            on_ground: true,
            eye_in_water: false,
            haste_amp: None,
            fatigue_amp: None,
        };
        // Stone (hardness 1.5) by hand: no correct tool -> 1 / 1.5 / 100.
        assert!((m.destroy_progress(miner(&hand), stone, &blocks) - 1.0 / 1.5 / 100.0).abs() < 1e-7);
        // Diamond pickaxe: 8 / 1.5 / 30.
        assert!((m.destroy_progress(miner(&pick), stone, &blocks) - 8.0 / 1.5 / 30.0).abs() < 1e-7);
        // Efficiency V adds 26 to the speed.
        let eff = pick
            .clone()
            .with(Comp::Enchantments(vec![("minecraft:efficiency".into(), 5)]));
        assert!((m.destroy_speed(miner(&eff), stone, &blocks) - 34.0).abs() < 1e-6);
        // Bedrock never breaks.
        let bedrock = blocks.state("minecraft:bedrock", &[]).unwrap();
        assert_eq!(m.destroy_progress(miner(&pick), bedrock, &blocks), 0.0);
        // Shears on wool, sword can't break in creative.
        let wool = blocks.state("minecraft:white_wool", &[]).unwrap();
        let shears = ItemStack::new(items.get("shears").unwrap(), 1);
        assert_eq!(m.tool_speed(&shears, wool, &blocks), 5.0);
        let sword = ItemStack::new(items.get("diamond_sword").unwrap(), 1);
        assert!(!m.tool(&sword).unwrap().can_destroy_blocks_in_creative);
        // Iron on obsidian: `incorrect_for_iron_tool` denies the drops but has no speed, so
        // the speed comes from `mineable/pickaxe` (41.65 s in vanilla, not the hand's 250 s).
        let obsidian = blocks.state("minecraft:obsidian", &[]).unwrap();
        let iron_pick = ItemStack::new(items.get("iron_pickaxe").unwrap(), 1);
        assert_eq!(m.tool_speed(&iron_pick, obsidian, &blocks), 6.0);
        assert_eq!(
            (1.0 / m.destroy_progress(miner(&iron_pick), obsidian, &blocks)).ceil(),
            834.0
        );
        // Mining Fatigue: 0.3, 0.09, 0.0027, then 0.00081.
        for (amp, factor) in [(0, 0.3f32), (1, 0.09), (2, 0.0027), (3, 8.1E-4), (9, 8.1E-4)] {
            let tired = Miner {
                fatigue_amp: Some(amp),
                ..miner(&pick)
            };
            assert!((m.destroy_speed(tired, stone, &blocks) - 8.0 * factor).abs() < 1e-6);
        }
        assert!(!m.correct_for_drops(&iron_pick, obsidian, &blocks));
        assert_eq!(m.tool_speed(&iron_pick, stone, &blocks), 6.0);
        assert!(m.correct_for_drops(&iron_pick, stone, &blocks));
        assert_eq!(m.tool_speed(&pick, obsidian, &blocks), 8.0);
        assert!(m.correct_for_drops(&pick, obsidian, &blocks));
    }
}
