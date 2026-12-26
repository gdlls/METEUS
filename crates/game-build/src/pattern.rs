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
                    .map_err(|_| format!("비율이 숫자가 아닙니다: `{pct}` (`{spec}`)"))?;
                if !w.is_finite() || w <= 0.0 {
                    return Err(format!("비율은 0보다 커야 합니다: `{spec}`"));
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
            return Err("블록을 적어 주세요.".into());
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
            return Err("마스크로 쓸 블록을 적어 주세요.".into());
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
                return Err("`!` 뒤에 블록을 적어 주세요.".into());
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
                        .ok_or_else(|| format!("모르는 블록입니다: `{body}`"))?;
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
            return Err("마스크로 쓸 블록을 적어 주세요.".into());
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
        .ok_or_else(|| format!("모르는 블록입니다: `{spec}`"))
}

/// Rotates directional block properties (sides, `facing`, `axis`, `rotation`, rails) clockwise in
/// XZ by multiples of 90°.
pub fn rotate_state(blocks: &BlockTable, state: BlockState, degrees_cw: i32) -> BlockState {
    let steps = degrees_cw.div_euclid(90).rem_euclid(4);
    if steps == 0 {
        return state;
    }
    turn_state(
        blocks,
        state,
        |side| rotate_side(side, steps),
        |key, value| match key {
            "axis" if steps % 2 == 1 => match value {
                "x" => Some("z".to_owned()),
                "z" => Some("x".to_owned()),
                _ => None,
            },
            "rotation" => value
                .parse::<i32>()
                .ok()
                .map(|r| (r + steps * 4).rem_euclid(16).to_string()),
            _ => None,
        },
    )
}

/// Mirrors directional block properties along an axis (`x`, `y`, or `z`).
pub fn flip_state(blocks: &BlockTable, state: BlockState, axis: char) -> BlockState {
    turn_state(
        blocks,
        state,
        |side| mirror_side(side, axis),
        |key, value| match (axis, key) {
            ('y', "half" | "type") => match value {
                "top" => Some("bottom".to_owned()),
                "bottom" => Some("top".to_owned()),
                _ => None,
            },
            ('y', _) => None,
            // A mirror swaps left and right: large chests, stair corners, door hinges.
            (_, "type" | "shape" | "hinge") => {
                match (value.strip_suffix("left"), value.strip_suffix("right")) {
                    (Some(rest), _) => Some(format!("{rest}right")),
                    (_, Some(rest)) => Some(format!("{rest}left")),
                    _ => None,
                }
            }
            // Sixteenths from the south over the west.
            (_, "rotation") => value.parse::<i32>().ok().map(|r| {
                let turned = if axis == 'x' { 16 - r } else { 8 - r };
                turned.rem_euclid(16).to_string()
            }),
            _ => None,
        },
    )
}

/// The state with every side replaced: `facing`, the sides that fences, panes, walls, wires and
/// vines connect to, and the ends of rails. `other` gives the new value of any other property.
fn turn_state(
    blocks: &BlockTable,
    state: BlockState,
    side: impl Fn(&str) -> &str,
    other: impl Fn(&str, &str) -> Option<String>,
) -> BlockState {
    if state == BlockState::AIR {
        return state;
    }
    let Ok(mut bsn) = BlockStateName::parse(blocks.state_name(state)) else {
        return state;
    };
    let before = bsn.properties.clone();
    for (k, v) in &mut bsn.properties {
        if k == "facing" {
            *v = side(v).to_owned();
        } else if let Some(next) = other(k, v) {
            *v = next;
        } else if k == "shape"
            && let Some(next) = turn_rail(v, &side)
        {
            *v = next;
        } else {
            *k = side(k).to_owned();
        }
    }
    bsn.properties.sort();
    if bsn.properties == before {
        return state;
    }
    blocks.state(&bsn.name, &bsn.properties).unwrap_or(state)
}

/// `north_south`, `ascending_east`, `south_west`...: the names of both ends in their fixed order.
fn turn_rail(shape: &str, side: impl Fn(&str) -> &str) -> Option<String> {
    let (a, b) = shape.split_once('_')?;
    if a == "ascending" {
        return Some(format!("ascending_{}", side(b)));
    }
    if ![a, b].iter().all(|s| SIDES.contains(s)) {
        return None;
    }
    let (a, b) = (side(a), side(b));
    let along_z = |s: &str| matches!(s, "north" | "south");
    let swap = match (a, b) {
        ("south", "north") | ("west", "east") => true,
        _ => !along_z(a) && along_z(b),
    };
    Some(if swap {
        format!("{b}_{a}")
    } else {
        format!("{a}_{b}")
    })
}

const SIDES: [&str; 4] = ["north", "east", "south", "west"];

fn mirror_side(side: &str, axis: char) -> &str {
    match (axis, side) {
        ('x', "east") => "west",
        ('x', "west") => "east",
        ('z', "north") => "south",
        ('z', "south") => "north",
        ('y', "up") => "down",
        ('y', "down") => "up",
        (_, other) => other,
    }
}

fn rotate_side(side: &str, steps_cw: i32) -> &str {
    match SIDES.iter().position(|&f| f == side) {
        Some(at) => SIDES[(at + steps_cw as usize) % 4],
        None => side,
    }
}
