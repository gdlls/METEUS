//! Block states of the server's own version (26.4.1): ids by name, per-state properties
//! (light, shapes, flags), and id remapping to older protocols.

use crate::{DataError, read_json};
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;

/// A block state id in the 26.4.1 global palette.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct BlockState(pub u16);

impl BlockState {
    pub const AIR: BlockState = BlockState(0);
}

/// An axis-aligned box in block-local coordinates (0..1).
pub type Aabb = [f64; 6];

/// Fluid carried by a state (water/lava or waterlogged).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FluidInfo {
    pub lava: bool,
    pub amount: u8,
    pub source: bool,
    pub falling: bool,
    pub height: f32,
}

/// Per-state properties (vanilla `BlockBehaviour.BlockStateBase` values, context-free).
#[derive(Clone, Debug)]
pub struct StateInfo {
    pub block: u16,
    pub light_emission: u8,
    pub light_block: u8,
    pub propagates_skylight: bool,
    pub use_shape_for_light_occlusion: bool,
    pub can_occlude: bool,
    pub is_air: bool,
    pub blocks_motion: bool,
    pub liquid: bool,
    pub replaceable: bool,
    pub solid_render: bool,
    pub random_ticks: bool,
    pub destroy_speed: f32,
    /// `requiresCorrectToolForDrops`.
    pub requires_correct_tool: bool,
    /// Indices into [`BlockTable::shapes`].
    pub collision: u32,
    pub outline: u32,
    pub occlusion: u32,
    /// `getBlockSupportShape` (what other blocks rest on).
    pub support: u32,
    pub fluid: Option<FluidInfo>,
    /// Legacy `isSolid()`.
    pub solid: bool,
    pub collision_full_block: bool,
    pub ignited_by_lava: bool,
    pub redstone_conductor: bool,
    /// `isFaceSturdy(dir, FULL / CENTER / RIGID)`, bit = `Direction` 3D data value.
    pub sturdy: u8,
    pub sturdy_center: u8,
    pub sturdy_rigid: u8,
    /// Index into [`BlockTable::sound_types`].
    pub sound: u16,
    /// How far the position moves the shapes sideways at most (`max_horizontal_offset` of
    /// dripstone, icicles, bamboo, ...), 0 = never.
    pub shape_offset: f32,
}

/// A block sound group (`SoundType`).
#[derive(Clone, Debug, Default)]
pub struct SoundType {
    pub volume: f32,
    pub pitch: f32,
    pub break_sound: String,
    pub place: String,
    pub hit: String,
    pub step: String,
    pub fall: String,
}

/// Per-block properties.
#[derive(Clone, Debug)]
pub struct BlockInfo {
    pub name: String,
    pub first_state: u16,
    pub state_count: u16,
    pub default_state: u16,
    pub destroy_time: f32,
    pub explosion_resistance: f32,
    pub friction: f32,
    pub speed_factor: f32,
    pub jump_factor: f32,
    pub block_entity: Option<String>,
}

pub struct BlockTable {
    pub blocks: Vec<BlockInfo>,
    pub states: Vec<StateInfo>,
    pub shapes: Vec<Vec<Aabb>>,
    pub sound_types: Vec<SoundType>,
    /// `name[k=v,...]` (properties sorted) and bare `name` (default state) -> state id.
    lookup: HashMap<String, u16>,
    /// State id -> canonical `name[k=v,...]` (for remapping to other versions).
    state_names: Vec<String>,
}

/// Canonical key for a state: `name[a=1,b=2]` with properties sorted by key.
pub fn state_key(name: &str, props: &[(String, String)]) -> String {
    if props.is_empty() {
        return name.to_owned();
    }
    let mut p: Vec<&(String, String)> = props.iter().collect();
    p.sort();
    let inner: Vec<String> = p.iter().map(|(k, v)| format!("{k}={v}")).collect();
    format!("{name}[{}]", inner.join(","))
}

fn props_of(state: &Value) -> Vec<(String, String)> {
    state["properties"]
        .as_object()
        .map(|m| {
            m.iter()
                .map(|(k, v)| (k.clone(), v.as_str().unwrap_or("").to_owned()))
                .collect()
        })
        .unwrap_or_default()
}

/// Reads a report `blocks.json` into state id -> canonical key.
fn report_state_keys(report: &Value) -> Result<Vec<(u16, String)>, DataError> {
    let obj = report
        .as_object()
        .ok_or_else(|| DataError("blocks report is not an object".into()))?;
    let mut out = Vec::new();
    for (name, b) in obj {
        for s in b["states"].as_array().into_iter().flatten() {
            let id = s["id"]
                .as_u64()
                .ok_or_else(|| DataError(format!("{name}: state without id")))? as u16;
            out.push((id, state_key(name, &props_of(s))));
        }
    }
    Ok(out)
}

/// Every state of a version's report: (state id, canonical key).
pub(crate) fn report_states(data_dir: &Path, protocol: i32) -> Result<Vec<(u16, String)>, DataError> {
    report_state_keys(&read_json(
        &data_dir.join(format!("versions/{protocol}/blocks.json")),
    )?)
}

/// Number of block states in a version's report.
pub(crate) fn report_state_count(data_dir: &Path, protocol: i32) -> Result<usize, DataError> {
    Ok(report_states(data_dir, protocol)?.len())
}

impl BlockTable {
    pub fn load(data_dir: &Path) -> Result<Self, DataError> {
        let report = read_json(&crate::reference_report(data_dir, "blocks.json"))?;
        let ex = read_json(&crate::reference_dir(data_dir).join("extracted/blocks.json"))?;

        let keys = report_state_keys(&report)?;
        let n_states = keys.iter().map(|(id, _)| *id as usize + 1).max().unwrap_or(0);
        let mut state_names = vec![String::new(); n_states];
        let mut lookup = HashMap::with_capacity(n_states + 1200);
        for (id, key) in keys {
            lookup.insert(key.clone(), id);
            state_names[id as usize] = key;
        }

        let fields: Vec<String> = ex["state_prop_fields"]
            .as_array()
            .ok_or_else(|| DataError("extracted blocks: no state_prop_fields".into()))?
            .iter()
            .map(|f| f.as_str().unwrap_or("").to_owned())
            .collect();
        let col = |name: &str| -> Result<usize, DataError> {
            fields
                .iter()
                .position(|f| f == name)
                .ok_or_else(|| DataError(format!("no field {name}")))
        };
        let c_collision = col("collision")?;
        let c_outline = col("outline")?;
        let c_occlusion = col("occlusion")?;
        let c_emission = col("light_emission")?;
        let c_light_block = col("light_block")?;
        let c_sky = col("propagates_skylight")?;
        let c_shape_occ = col("use_shape_for_light_occlusion")?;
        let c_can_occlude = col("can_occlude")?;
        let c_air = col("is_air")?;
        let c_motion = col("blocks_motion")?;
        let c_liquid = col("liquid")?;
        let c_replaceable = col("replaceable")?;
        let c_solid_render = col("solid_render")?;
        let c_random = col("random_ticks")?;
        let c_speed = col("destroy_speed")?;
        let c_tool = col("requires_correct_tool")?;
        let c_fluid = col("fluid")?;
        let c_support = col("support")?;
        let c_solid = col("solid")?;
        let c_full = col("collision_full_block")?;
        let c_lava = col("ignited_by_lava")?;
        let c_conductor = col("redstone_conductor")?;
        let c_sturdy = col("sturdy_faces")?;
        let c_center = col("sturdy_faces_center")?;
        let c_rigid = col("sturdy_faces_rigid")?;
        let c_sound = col("sound")?;
        let c_offset = col("offset")?;
        let sound_types: Vec<SoundType> = ex["sound_types"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|t| {
                let s = |k: &str| t[k].as_str().unwrap_or("").to_owned();
                SoundType {
                    volume: t["volume"].as_f64().unwrap_or(1.0) as f32,
                    pitch: t["pitch"].as_f64().unwrap_or(1.0) as f32,
                    break_sound: s("break"),
                    place: s("place"),
                    hit: s("hit"),
                    step: s("step"),
                    fall: s("fall"),
                }
            })
            .collect();
        let rows = ex["state_props"]
            .as_array()
            .ok_or_else(|| DataError("no state_props".into()))?;

        let shapes: Vec<Vec<Aabb>> = ex["shapes"]
            .as_array()
            .ok_or_else(|| DataError("no shapes".into()))?
            .iter()
            .map(|s| {
                s.as_array()
                    .into_iter()
                    .flatten()
                    .map(|b| {
                        let a: Vec<f64> = b
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(Value::as_f64)
                            .collect();
                        [a[0], a[1], a[2], a[3], a[4], a[5]]
                    })
                    .collect()
            })
            .collect();

        let mut blocks = Vec::new();
        let mut states: Vec<Option<StateInfo>> = vec![None; n_states];
        let bobj = ex["blocks"]
            .as_object()
            .ok_or_else(|| DataError("no blocks".into()))?;
        let mut by_id: Vec<(&String, &Value)> = bobj.iter().collect();
        by_id.sort_by_key(|(_, b)| b["id"].as_u64().unwrap_or(0));
        for (bi, (name, b)) in by_id.iter().enumerate() {
            let first = b["first_state"].as_u64().unwrap_or(0) as u16;
            let list = b["states"].as_array().cloned().unwrap_or_default();
            let f32_of = |k: &str| b[k].as_f64().unwrap_or(0.0) as f32;
            blocks.push(BlockInfo {
                name: (*name).clone(),
                first_state: first,
                state_count: list.len() as u16,
                default_state: b["default_state"].as_u64().unwrap_or(first as u64) as u16,
                destroy_time: f32_of("destroy_time"),
                explosion_resistance: f32_of("explosion_resistance"),
                friction: f32_of("friction"),
                speed_factor: f32_of("speed_factor"),
                jump_factor: f32_of("jump_factor"),
                block_entity: b["block_entity"].as_str().map(str::to_owned),
            });
            // Bare name = default state.
            lookup
                .entry((*name).clone())
                .or_insert(b["default_state"].as_u64().unwrap_or(first as u64) as u16);
            for (i, row_idx) in list.iter().enumerate() {
                let row = &rows[row_idx.as_u64().unwrap_or(0) as usize];
                let g = |c: usize| &row[c];
                let fluid = g(c_fluid).as_object().map(|f| FluidInfo {
                    lava: f["fluid"].as_str().is_some_and(|s| s.contains("lava")),
                    amount: f["amount"].as_u64().unwrap_or(0) as u8,
                    source: f["source"].as_bool().unwrap_or(false),
                    falling: f["falling"].as_bool().unwrap_or(false),
                    height: f["height"].as_f64().unwrap_or(0.0) as f32,
                });
                let sid = first as usize + i;
                if sid < n_states {
                    states[sid] = Some(StateInfo {
                        block: bi as u16,
                        light_emission: g(c_emission).as_u64().unwrap_or(0) as u8,
                        light_block: g(c_light_block).as_u64().unwrap_or(0) as u8,
                        propagates_skylight: g(c_sky).as_bool().unwrap_or(false),
                        use_shape_for_light_occlusion: g(c_shape_occ).as_bool().unwrap_or(false),
                        can_occlude: g(c_can_occlude).as_bool().unwrap_or(false),
                        is_air: g(c_air).as_bool().unwrap_or(false),
                        blocks_motion: g(c_motion).as_bool().unwrap_or(false),
                        liquid: g(c_liquid).as_bool().unwrap_or(false),
                        replaceable: g(c_replaceable).as_bool().unwrap_or(false),
                        solid_render: g(c_solid_render).as_bool().unwrap_or(false),
                        random_ticks: g(c_random).as_bool().unwrap_or(false),
                        destroy_speed: g(c_speed).as_f64().unwrap_or(0.0) as f32,
                        requires_correct_tool: g(c_tool).as_bool().unwrap_or(false),
                        collision: g(c_collision).as_u64().unwrap_or(0) as u32,
                        outline: g(c_outline).as_u64().unwrap_or(0) as u32,
                        occlusion: g(c_occlusion).as_u64().unwrap_or(0) as u32,
                        support: g(c_support).as_u64().unwrap_or(0) as u32,
                        fluid,
                        solid: g(c_solid).as_bool().unwrap_or(false),
                        collision_full_block: g(c_full).as_bool().unwrap_or(false),
                        ignited_by_lava: g(c_lava).as_bool().unwrap_or(false),
                        redstone_conductor: g(c_conductor).as_bool().unwrap_or(false),
                        sturdy: g(c_sturdy).as_u64().unwrap_or(0) as u8,
                        sturdy_center: g(c_center).as_u64().unwrap_or(0) as u8,
                        sturdy_rigid: g(c_rigid).as_u64().unwrap_or(0) as u8,
                        sound: g(c_sound).as_u64().unwrap_or(0) as u16,
                        shape_offset: match g(c_offset).as_str() {
                            Some("xz" | "xyz") => f32_of("max_horizontal_offset"),
                            _ => 0.0,
                        },
                    });
                }
            }
        }
        let states: Vec<StateInfo> = states
            .into_iter()
            .enumerate()
            .map(|(i, s)| s.ok_or_else(|| DataError(format!("state {i} has no extracted properties"))))
            .collect::<Result<_, _>>()?;
        Ok(Self {
            blocks,
            states,
            shapes,
            sound_types,
            lookup,
            state_names,
        })
    }

    /// State id for `name` with `props` (missing properties take the block's default
    /// values). Unknown names or values yield `None`.
    pub fn state(&self, name: &str, props: &[(String, String)]) -> Option<BlockState> {
        if let Some(&id) = self.lookup.get(&state_key(name, props)) {
            return Some(BlockState(id));
        }
        // Partial property lists (schematics may omit some): fill from the default state.
        let def = *self.lookup.get(name)?;
        let def_name = &self.state_names[def as usize];
        let mut full: Vec<(String, String)> = parse_props(def_name);
        for (k, v) in props {
            let slot = full.iter_mut().find(|(fk, _)| fk == k)?;
            slot.1 = v.clone();
        }
        self.lookup.get(&state_key(name, &full)).map(|&id| BlockState(id))
    }

    pub fn info(&self, s: BlockState) -> &StateInfo {
        &self.states[s.0 as usize]
    }

    /// `BlockState.getOffset` (x, z): the sideways shift of the shapes of `s` at a position.
    pub fn shape_shift(&self, s: BlockState, x: i32, z: i32) -> [f64; 2] {
        let max = self.info(s).shape_offset;
        if max == 0.0 {
            return [0.0; 2];
        }
        // `Mth.getSeed(x, 0, z)`.
        let l = i64::from(x.wrapping_mul(3_129_871)) ^ i64::from(z).wrapping_mul(116_129_781);
        let seed = (l
            .wrapping_mul(l)
            .wrapping_mul(42_317_861)
            .wrapping_add(l.wrapping_mul(11)))
            >> 16;
        [seed & 15, (seed >> 8) & 15].map(|n| {
            let d = (f64::from(n as f32 / 15.0) - 0.5) * 0.5;
            d.clamp(-f64::from(max), f64::from(max))
        })
    }

    pub fn block_of(&self, s: BlockState) -> &BlockInfo {
        &self.blocks[self.states[s.0 as usize].block as usize]
    }

    pub fn state_name(&self, s: BlockState) -> &str {
        &self.state_names[s.0 as usize]
    }

    pub fn state_count(&self) -> usize {
        self.states.len()
    }

    /// Maps every 26.4.1 state id to the id of the same state in another protocol's
    /// report (`data/versions/<protocol>/blocks.json`). States that do not exist there are
    /// `None` (fallbacks come from ViaVersion mappings in P8).
    pub fn remap_to(&self, data_dir: &Path, protocol: i32) -> Result<Vec<Option<u16>>, DataError> {
        let theirs: HashMap<String, u16> = report_states(data_dir, protocol)?
            .into_iter()
            .map(|(id, k)| (k, id))
            .collect();
        Ok(self.state_names.iter().map(|k| theirs.get(k).copied()).collect())
    }

    /// Maps every 26.4.1 state id to `protocol`, filling states absent in `protocol` using
    /// ViaBackwards fallback blockstate mappings (`data/via/viabackwards`).
    pub fn remap_to_with_fallbacks(&self, data_dir: &Path, protocol: i32) -> Result<Vec<u16>, DataError> {
        let exact = self.remap_to(data_dir, protocol)?;
        let via = crate::via::ViaBackwards::load(data_dir, protocol)?;
        Ok(exact
            .into_iter()
            .enumerate()
            .map(|(i, id)| id.unwrap_or_else(|| via.blockstates.get(i).copied().unwrap_or(0)))
            .collect())
    }
}

/// Splits a canonical key into block name and properties.
#[cfg(test)]
pub(crate) fn split_key(key: &str) -> (&str, Vec<(String, String)>) {
    (key.split('[').next().unwrap_or(key), parse_props(key))
}

fn parse_props(key: &str) -> Vec<(String, String)> {
    let Some(start) = key.find('[') else {
        return Vec::new();
    };
    key[start + 1..key.len() - 1]
        .split(',')
        .filter_map(|kv| kv.split_once('=').map(|(k, v)| (k.to_owned(), v.to_owned())))
        .collect()
}
