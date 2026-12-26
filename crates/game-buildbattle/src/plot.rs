//! Plot boundaries, floor changes (D12 fix), per-plot weather/time/biome/particles, and resetting.

use mc_data::blocks::BlockState;
use mc_types::BlockPos;
use meteus_sim::instance::Instance;
use uuid::Uuid;

const DEFAULT_BIOME: &str = "PLAINS";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlotTime {
    World,
    Day,
    Sunset,
    Night,
    Sunrise,
}

impl PlotTime {
    /// With their names in the lang file.
    pub const ALL: [(&'static str, PlotTime); 5] = [
        ("world", PlotTime::World),
        ("day", PlotTime::Day),
        ("sunset", PlotTime::Sunset),
        ("night", PlotTime::Night),
        ("sunrise", PlotTime::Sunrise),
    ];

    pub fn ticks(self) -> i64 {
        match self {
            PlotTime::World => -1,
            PlotTime::Day => 1_000,
            PlotTime::Sunset => 12_000,
            PlotTime::Night => 13_000,
            PlotTime::Sunrise => 23_000,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlotWeather {
    Clear,
    Rain,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlacedParticle {
    pub particle: String,
    pub pos: [f64; 3],
}

#[derive(Clone, Debug)]
pub struct Plot {
    pub index: usize,
    pub min_x: i32,
    pub min_y: i32,
    pub min_z: i32,
    pub max_x: i32,
    pub max_y: i32,
    pub max_z: i32,
    pub members: Vec<Uuid>,
    pub particles: Vec<PlacedParticle>,
    pub points: i32,
    pub time: PlotTime,
    pub weather: PlotWeather,
    pub biome: String,
    pub floor_block: String,
    /// Entity ids of the mobs put here with spawn eggs.
    pub mobs: Vec<i32>,
    /// Whether anybody built here: a plot nobody touched is not worth a visit.
    pub touched: bool,
}

impl Plot {
    pub fn from_corners(index: usize, corners: &[[i32; 3]; 2], default_floor: &str) -> Self {
        Self {
            index,
            min_x: corners[0][0].min(corners[1][0]),
            min_y: corners[0][1].min(corners[1][1]),
            min_z: corners[0][2].min(corners[1][2]),
            max_x: corners[0][0].max(corners[1][0]),
            max_y: corners[0][1].max(corners[1][1]),
            max_z: corners[0][2].max(corners[1][2]),
            members: Vec::new(),
            particles: Vec::new(),
            points: 0,
            time: PlotTime::World,
            weather: PlotWeather::Clear,
            biome: DEFAULT_BIOME.into(),
            floor_block: default_floor.to_owned(),
            mobs: Vec::new(),
            touched: false,
        }
    }

    pub fn contains_block(&self, pos: BlockPos) -> bool {
        pos.x >= self.min_x
            && pos.x <= self.max_x
            && pos.y >= self.min_y
            && pos.y <= self.max_y
            && pos.z >= self.min_z
            && pos.z <= self.max_z
    }

    pub fn contains_with_margin(&self, pos: [f64; 3], margin: f64) -> bool {
        pos[0] >= self.min_x as f64 - margin
            && pos[0] <= self.max_x as f64 + 1.0 + margin
            && pos[1] >= self.min_y as f64 - margin
            && pos[1] <= self.max_y as f64 + 1.0 + margin
            && pos[2] >= self.min_z as f64 - margin
            && pos[2] <= self.max_z as f64 + 1.0 + margin
    }

    pub fn is_member(&self, player: Uuid) -> bool {
        self.members.contains(&player)
    }

    /// The middle of the plot, above whatever is built there.
    pub fn arrival(&self, inst: &Instance) -> [f64; 3] {
        let cx = (self.min_x + self.max_x) / 2;
        let cz = (self.min_z + self.max_z) / 2;
        let top = (self.min_y + 1..=self.max_y)
            .rev()
            .find(|&y| {
                let state = inst.block(BlockPos::new(cx, y, cz));
                let info = inst.block_table().info(state);
                !info.is_air && inst.block_table().block_of(state).name != "minecraft:barrier"
            })
            .unwrap_or(self.min_y);
        [cx as f64 + 0.5, f64::from(top) + 1.0, cz as f64 + 0.5]
    }

    /// Changes what the plot looks like from now on; false for an unknown biome.
    pub fn set_biome(&mut self, inst: &mut Instance, name: &str) -> bool {
        let done = inst.fill_biome(
            BlockPos::new(self.min_x, self.min_y, self.min_z),
            BlockPos::new(self.max_x, self.max_y, self.max_z),
            &format!("minecraft:{}", name.to_ascii_lowercase()),
        );
        if done {
            self.biome = name.to_owned();
        }
        done
    }

    pub fn set_floor(&mut self, inst: &mut Instance, block_name: &str) -> bool {
        let clean = block_name
            .strip_prefix("minecraft:")
            .unwrap_or(block_name)
            .to_ascii_lowercase();
        let Some(state) = inst.block_table().state(&format!("minecraft:{clean}"), &[]) else {
            return false;
        };
        for x in self.min_x..=self.max_x {
            for z in self.min_z..=self.max_z {
                inst.place(BlockPos::new(x, self.min_y, z), state);
            }
        }
        self.floor_block = clean.to_ascii_uppercase();
        true
    }

    pub fn reset(&mut self, inst: &mut Instance, default_floor: &str) {
        for x in self.min_x..=self.max_x {
            for z in self.min_z..=self.max_z {
                for y in (self.min_y + 1)..=self.max_y {
                    let pos = BlockPos::new(x, y, z);
                    if inst.block(pos) != BlockState::AIR {
                        inst.place(pos, BlockState::AIR);
                    }
                }
            }
        }
        self.set_floor(inst, default_floor);
        inst.clear_entities_in_aabb(
            [
                self.min_x as f64 - 1.0,
                self.min_y as f64,
                self.min_z as f64 - 1.0,
            ],
            [
                self.max_x as f64 + 2.0,
                self.max_y as f64 + 1.0,
                self.max_z as f64 + 2.0,
            ],
        );
        if self.biome != DEFAULT_BIOME {
            self.set_biome(inst, DEFAULT_BIOME);
        }
        self.particles.clear();
        self.points = 0;
        self.time = PlotTime::World;
        self.weather = PlotWeather::Clear;
        self.mobs.clear();
        self.touched = false;
    }
}
