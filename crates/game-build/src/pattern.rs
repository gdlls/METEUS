//! WorldEdit block patterns, masks, and directional state transforms (rotate / flip).

use mc_data::blocks::{BlockState, BlockTable};
use mc_world::raw::BlockStateName;

fn split_top_level_commas(spec: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    for (idx, ch) in spec.char_indices() {
        match ch {
            '[' => depth = depth.saturating_add(1),
            ']' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                out.push(&spec[start..idx]);
                start = idx + 1;
            }
            _ => {}
        }
    }
    out.push(&spec[start..]);
    out
}

/// Weighted list of target block states (`50%stone,30%cobblestone,20%andesite`).
#[derive(Clone, Debug, PartialEq)]
pub struct BlockPattern {
    entries: Vec<(f64, BlockState)>,
    total_weight: f64,
}

impl BlockPattern {
    pub fn parse(spec: &str, blocks: &BlockTable) -> Result<Self, String> {
        let mut entries = Vec::new();
        let mut total = 0.0;
        for raw in split_top_level_commas(spec)
            .into_iter()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let (weight, state_str) = if let Some((pct, rest)) = raw.split_once('%') {
                let w: f64 = pct
                    .trim()
                    .parse()
                    .map_err(|_| format!("invalid weight `{pct}` in pattern `{spec}`"))?;
                if !w.is_finite() || w <= 0.0 {
                    return Err(format!("weight must be > 0 in pattern `{spec}`"));
                }
                (w, rest.trim())
            } else {
                (1.0, raw)
            };
            let st = parse_block_state(state_str, blocks)?;
            total += weight;
            entries.push((total, st));
        }
        if entries.is_empty() {
            return Err("empty block pattern".into());
        }
        Ok(Self {
            entries,
            total_weight: total,
        })
    }

    pub fn single(state: BlockState) -> Self {
        Self {
            entries: vec![(1.0, state)],
            total_weight: 1.0,
        }
    }

    pub fn sample(&self, rng: &mut u64) -> BlockState {
        if self.entries.len() == 1 {
            return self.entries[0].1;
        }
        // Simple xorshift64* for deterministic pattern distribution.
        *rng ^= *rng >> 12;
        *rng ^= *rng << 25;
        *rng ^= *rng >> 27;
        let u = ((*rng).wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 / ((1u64 << 53) as f64);
        let pick = u * self.total_weight;
        for &(cum, st) in &self.entries {
            if pick <= cum {
                return st;
            }
        }
        self.entries.last().map(|e| e.1).unwrap_or(BlockState::AIR)
    }
}

/// Evaluates whether an existing world block matches a WorldEdit mask expression.
#[derive(Clone, Debug, PartialEq)]
pub enum BlockMask {
    All,
    Not(Box<BlockMask>),
    Any(Vec<BlockMask>),
    AllOf(Vec<BlockMask>),
    ExactState(BlockState),
    BlockName(String),
    Solid,
    Existing,
}

impl BlockMask {
    pub fn parse(spec: &str, blocks: &BlockTable) -> Result<Self, String> {
        let trimmed = spec.trim();
        if trimmed.is_empty() {
            return Err("empty block mask".into());
        }
        let mut positives = Vec::new();
        let mut negatives = Vec::new();
        for tok in split_top_level_commas(trimmed)
            .into_iter()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let (neg, body) = match tok.strip_prefix('!') {
                Some(rest) => (true, rest.trim()),
                None => (false, tok),
            };
            if body.is_empty() {
                return Err("empty negated mask token".into());
            }
            let inner = match body.to_ascii_lowercase().as_str() {
                "#air" => BlockMask::BlockName("minecraft:air".into()),
                "#solid" => BlockMask::Solid,
                "#existing" | "#exist" => BlockMask::Existing,
                _ if body.contains('[') => {
                    let st = parse_block_state(body, blocks)?;
                    BlockMask::ExactState(st)
                }
                _ => {
                    let norm = normalize_block_id(body);
                    // Verify the block exists in BlockTable.
                    let _ = blocks
                        .state(&norm, &[])
                        .ok_or_else(|| format!("unknown block `{body}`"))?;
                    BlockMask::BlockName(norm)
                }
            };
            if neg {
                negatives.push(BlockMask::Not(Box::new(inner)));
            } else {
                positives.push(inner);
            }
        }
        let mut terms = Vec::new();
        if positives.len() == 1 {
            terms.push(positives.pop().unwrap());
        } else if positives.len() > 1 {
            terms.push(BlockMask::Any(positives));
        }
        terms.extend(negatives);
        if terms.is_empty() {
            return Err("empty block mask".into());
        }
        Ok(if terms.len() == 1 {
            terms.pop().unwrap()
        } else {
            BlockMask::AllOf(terms)
        })
    }

    pub fn matches(&self, state: BlockState, blocks: &BlockTable) -> bool {
        match self {
            BlockMask::All => true,
            BlockMask::Not(m) => !m.matches(state, blocks),
            BlockMask::Any(list) => list.iter().any(|m| m.matches(state, blocks)),
            BlockMask::AllOf(list) => list.iter().all(|m| m.matches(state, blocks)),
            BlockMask::ExactState(target) => state == *target,
            BlockMask::BlockName(name) => {
                if name == "minecraft:air" {
                    blocks.info(state).is_air
                } else {
                    blocks.block_of(state).name == *name
                }
            }
            BlockMask::Solid => blocks.info(state).solid,
            BlockMask::Existing => {
                !blocks.info(state).is_air
                    && !matches!(
                        blocks.block_of(state).name.as_str(),
                        "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
                    )
            }
        }
    }
}

pub fn normalize_block_id(name: &str) -> String {
    let trimmed = name.trim().to_ascii_lowercase();
    if trimmed.contains(':') {
        trimmed
    } else {
        format!("minecraft:{trimmed}")
    }
}

pub fn parse_block_state(spec: &str, blocks: &BlockTable) -> Result<BlockState, String> {
    let bsn = BlockStateName::parse(spec).map_err(|e| e.to_string())?;
    blocks
        .state(&bsn.name, &bsn.properties)
        .ok_or_else(|| format!("unknown block state `{spec}`"))
}

/// Rotates directional block properties (`facing`, `axis`, `rotation`) clockwise in XZ by multiples of 90°.
pub fn rotate_state(blocks: &BlockTable, state: BlockState, degrees_cw: i32) -> BlockState {
    let steps = degrees_cw.div_euclid(90).rem_euclid(4);
    if steps == 0 || state == BlockState::AIR {
        return state;
    }
    let Ok(mut bsn) = BlockStateName::parse(blocks.state_name(state)) else {
        return state;
    };
    let mut changed = false;
    for (k, v) in &mut bsn.properties {
        match k.as_str() {
            "facing" => {
                let next = rotate_facing(v, steps);
                if next != v.as_str() {
                    *v = next.to_owned();
                    changed = true;
                }
            }
            "axis" if steps % 2 == 1 => {
                if v == "x" {
                    *v = "z".to_owned();
                    changed = true;
                } else if v == "z" {
                    *v = "x".to_owned();
                    changed = true;
                }
            }
            "rotation" => {
                if let Ok(r) = v.parse::<i32>() {
                    *v = ((r + steps * 4).rem_euclid(16)).to_string();
                    changed = true;
                }
            }
            _ => {}
        }
    }
    if !changed {
        return state;
    }
    bsn.properties.sort();
    blocks.state(&bsn.name, &bsn.properties).unwrap_or(state)
}

/// Flips directional block properties along an axis (`x`, `y`, or `z`).
pub fn flip_state(blocks: &BlockTable, state: BlockState, axis: char) -> BlockState {
    if state == BlockState::AIR {
        return state;
    }
    let Ok(mut bsn) = BlockStateName::parse(blocks.state_name(state)) else {
        return state;
    };
    let mut changed = false;
    for (k, v) in &mut bsn.properties {
        match k.as_str() {
            "facing" => {
                let next = match (axis, v.as_str()) {
                    ('x', "east") => "west",
                    ('x', "west") => "east",
                    ('z', "north") => "south",
                    ('z', "south") => "north",
                    ('y', "up") => "down",
                    ('y', "down") => "up",
                    (_, cur) => cur,
                };
                if next != v.as_str() {
                    *v = next.to_owned();
                    changed = true;
                }
            }
            "half" if axis == 'y' => {
                let next = match v.as_str() {
                    "top" => "bottom",
                    "bottom" => "top",
                    cur => cur,
                };
                if next != v.as_str() {
                    *v = next.to_owned();
                    changed = true;
                }
            }
            "type" if axis == 'y' => {
                let next = match v.as_str() {
                    "top" => "bottom",
                    "bottom" => "top",
                    cur => cur,
                };
                if next != v.as_str() {
                    *v = next.to_owned();
                    changed = true;
                }
            }
            _ => {}
        }
    }
    if !changed {
        return state;
    }
    bsn.properties.sort();
    blocks.state(&bsn.name, &bsn.properties).unwrap_or(state)
}

fn rotate_facing(facing: &str, steps_cw: i32) -> &str {
    const RING: [&str; 4] = ["north", "east", "south", "west"];
    let Some(idx) = RING.iter().position(|&f| f == facing) else {
        return facing;
    };
    RING[(idx + steps_cw as usize) % 4]
}
