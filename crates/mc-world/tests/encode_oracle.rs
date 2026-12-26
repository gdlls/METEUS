//! Palettes, chunk encoding, height maps and lighting against slow, obviously correct
//! versions of the same rules.

use mc_data::blocks::{BlockState, BlockTable};
use mc_types::ChunkPos;
use mc_world::chunk::{Chunk, Dimension, Section, Template, World};
use mc_world::encode::{ProtocolTables, encode_sections, heightmaps};
use mc_world::light::{LightTable, light_template};
use mc_world::palette::Container;
use std::path::PathBuf;
use std::sync::Arc;

struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 11) % n as u64) as usize
    }
}

fn blocks() -> BlockTable {
    BlockTable::load(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data")).unwrap()
}

#[test]
fn container_matches_a_plain_array_through_every_palette_width() {
    for (count, min_bits) in [(4096usize, 4u32), (64, 1)] {
        let mut rng = Rng(count as u64);
        let mut c = Container::Single(7);
        let mut model = vec![7u16; count];
        // More and more distinct values, then back down to a few.
        for kinds in [1usize, 2, 3, 16, 17, 33, 256, 257, 700, 5000, 3] {
            for _ in 0..count * 2 {
                let (i, v) = (rng.below(count), (rng.below(kinds) * 5 + 7) as u16);
                c.set(i, v, count, min_bits);
                model[i] = v;
                assert_eq!(c.get(i), v);
            }
            assert_eq!(c.values(count), model, "{count} entries, {kinds} kinds");
            assert_eq!(Container::from_values(&model, min_bits).values(count), model);
        }
    }
}

/// Reads one wire container the way a client does.
fn read_container(b: &mut &[u8], count: usize, blocks: bool, t: &ProtocolTables) -> (u8, Vec<u16>) {
    fn varint(b: &mut &[u8]) -> usize {
        let (mut v, mut shift) = (0usize, 0);
        loop {
            let x = b[0];
            *b = &b[1..];
            v |= ((x & 0x7F) as usize) << shift;
            if x & 0x80 == 0 {
                return v;
            }
            shift += 7;
        }
    }
    let bits = b[0];
    *b = &b[1..];
    let global = if blocks {
        t.block_global_bits
    } else {
        t.biome_global_bits
    } as u8;
    let palette = if bits == 0 {
        vec![varint(b) as u16]
    } else if bits == global && (blocks || !t.block_biomes) {
        Vec::new()
    } else {
        assert!(
            if blocks {
                (4..=8).contains(&bits)
            } else {
                bits <= if t.block_biomes { 8 } else { 3 }
            },
            "{bits}"
        );
        (0..varint(b)).map(|_| varint(b) as u16).collect()
    };
    let need = if bits == 0 {
        0
    } else {
        count.div_ceil(64 / bits as usize)
    };
    if !t.no_data_length {
        assert_eq!(varint(b), need);
    }
    let longs: Vec<u64> = b[..need * 8]
        .chunks(8)
        .map(|c| u64::from_be_bytes(c.try_into().unwrap()))
        .collect();
    *b = &b[need * 8..];
    let values = (0..count).map(|i| {
        if bits == 0 {
            return palette[0];
        }
        let per = 64 / bits as usize;
        let raw = (longs[i / per] >> ((i % per) * bits as usize)) & ((1 << bits) - 1);
        if palette.is_empty() {
            raw as u16
        } else {
            palette[raw as usize]
        }
    });
    (bits, values.collect())
}

#[test]
fn encoded_sections_decode_to_the_same_blocks_at_every_width() {
    let mut rng = Rng(3);
    for (no_data_length, v26) in [(false, false), (true, false), (true, true)] {
        for remapped in [false, true] {
            let t = ProtocolTables {
                block_remap: remapped.then(|| (0..30_000).map(|v| v / 3).collect()),
                block_global_bits: 15,
                biome_remap: (0..64).rev().collect(),
                biome_global_bits: 6,
                no_data_length,
                fluids: v26.then(|| Arc::new((0..30_000).map(|v| v % 14 == 7).collect())),
                block_biomes: v26,
            };
            for (kinds, bits) in [
                (1, 0),
                (2, 4),
                (16, 4),
                (17, 5),
                (32, 5),
                (33, 6),
                (129, 8),
                (256, 8),
                (257, 15),
                (4096, 15),
            ] {
                for biomes in [1usize, 2, 3, 8, 9, 64] {
                    // Every kind appears, in shuffled places.
                    let mut values: Vec<u16> = (0..4096).map(|i| (i % kinds) as u16 * 7).collect();
                    let mut biome: Vec<u16> = (0..64).map(|i| (i % biomes) as u16).collect();
                    for i in 0..4096 {
                        values.swap(i, rng.below(4096));
                        biome.swap(i % 64, rng.below(64));
                    }
                    let mut s = Section::empty(0);
                    s.blocks = Container::from_values(&values, 4);
                    s.biomes = Container::from_values(&biome, 1);
                    s.non_air = 1234;
                    let chunk = Chunk {
                        pos: ChunkPos::new(0, 0),
                        sections: vec![Arc::new(s)],
                        sky_light: vec![None; 3],
                        block_light: vec![None; 3],
                        block_entities: Vec::new(),
                        entities: Vec::new(),
                        version: 0,
                    };
                    let out = encode_sections(&chunk, &t);
                    let mut b = &out[..];
                    assert_eq!(&b[..2], 1234i16.to_be_bytes());
                    b = &b[2..];
                    if v26 {
                        let wet = values.iter().filter(|v| **v % 14 == 7).count() as i16;
                        assert_eq!(&b[..2], wet.to_be_bytes());
                        b = &b[2..];
                    }
                    let (wire_bits, got) = read_container(&mut b, 4096, true, &t);
                    assert_eq!(wire_bits, bits, "{kinds} kinds");
                    let want: Vec<u16> = values
                        .iter()
                        .map(|v| t.block_remap.as_ref().map_or(*v, |r| r[*v as usize]))
                        .collect();
                    assert_eq!(got, want, "{kinds} kinds");
                    let n = if v26 { 4096 } else { 64 };
                    let (_, got) = read_container(&mut b, n, false, &t);
                    let want: Vec<u16> = (0..n)
                        .map(|i| {
                            // Blocks count x, z, y; cells of 4x4x4 blocks do the same.
                            let cell = if v26 {
                                (i / 1024) * 16 + (i / 64 % 4) * 4 + i / 4 % 4
                            } else {
                                i
                            };
                            t.biome_remap[biome[cell] as usize]
                        })
                        .collect();
                    assert_eq!(got, want, "{biomes} biomes");
                    assert!(b.is_empty());
                }
            }
        }
    }
}

/// States that matter for light and height maps: air kinds, cubes, slabs, stairs, leaves,
/// fluids, glass, light sources and things without collision.
fn palette(t: &BlockTable) -> Vec<BlockState> {
    let p = |name: &str, props: &[(&str, &str)]| {
        let props: Vec<_> = props
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        t.state(&format!("minecraft:{name}"), &props).unwrap()
    };
    vec![
        p("cave_air", &[]),
        p("stone", &[]),
        p("glass", &[]),
        p("oak_leaves", &[]),
        p("water", &[]),
        p("cobweb", &[]),
        p("glowstone", &[]),
        p("torch", &[]),
        p("lava", &[]),
        p("short_grass", &[]),
        p("oak_slab", &[("type", "bottom")]),
        p("oak_slab", &[("type", "top")]),
        p("oak_slab", &[("type", "double")]),
        p("oak_stairs", &[("facing", "north"), ("half", "bottom")]),
        p("oak_stairs", &[("facing", "west"), ("half", "top")]),
        p("snow", &[("layers", "4")]),
        p("farmland", &[]),
    ]
}

const DIM: Dimension = Dimension {
    min_section: -1,
    sections: 2,
};

/// Two chunks at negative coordinates with floors, overhangs and random clutter.
fn random_world(t: &BlockTable, rng: &mut Rng) -> World {
    let states = palette(t);
    let mut w = World::new(DIM, 0);
    for _ in 0..12 {
        let s = states[rng.below(states.len())];
        let (x0, z0) = (rng.below(28) as i32 - 32, rng.below(12) as i32 - 16);
        let y = rng.below(30) as i32 - 16;
        for x in x0..(x0 + 2 + rng.below(14) as i32).min(0) {
            for z in z0..(z0 + 2 + rng.below(10) as i32).min(0) {
                w.set_block(x, y, z, s, t);
            }
        }
    }
    for _ in 0..500 {
        let s = states[rng.below(states.len())];
        let (x, z) = (rng.below(32) as i32 - 32, rng.below(16) as i32 - 16);
        w.set_block(x, rng.below(32) as i32 - 16, z, s, t);
    }
    w
}

#[test]
fn height_maps_match_a_full_column_scan() {
    let t = blocks();
    let leaves = t.state("minecraft:oak_leaves", &[]).unwrap();
    let mut rng = Rng(11);
    for _ in 0..20 {
        let w = random_world(&t, &mut rng);
        for (pos, chunk) in &w.chunks {
            let got = heightmaps(chunk, DIM, &t, &|s| s == leaves);
            for (ty, longs) in got {
                for xz in 0..256usize {
                    let (x, z) = (pos.x * 16 + (xz & 15) as i32, pos.z * 16 + (xz >> 4) as i32);
                    let want = (0..32)
                        .rev()
                        .find(|&y| {
                            let s = w.block(x, y - 16, z);
                            let i = t.info(s);
                            let blocking = i.blocks_motion || i.fluid.is_some();
                            match ty {
                                1 => !i.is_air,
                                4 => blocking,
                                _ => blocking && s != leaves,
                            }
                        })
                        .map_or(0, |y| y + 1);
                    // 6 bits for heights 0..=32, ten per long.
                    let h = (longs[xz / 10] as u64 >> (xz % 10 * 6)) & 63;
                    assert_eq!(h as i32, want, "map {ty} at {x} {z}");
                }
            }
        }
    }
}

/// Lighting as a plain fixed point: repeat "a block gets the best neighbour's level minus its
/// own opacity" over the map and the void chunks around it until nothing changes.
#[test]
fn template_light_matches_the_fixed_point_of_the_rules() {
    const DIRS: [(i32, i32, i32); 6] = [
        (0, -1, 0),
        (0, 1, 0),
        (0, 0, -1),
        (0, 0, 1),
        (-1, 0, 0),
        (1, 0, 0),
    ];
    // Chunks -3..=0 by -2..=0, y from one section below the world to one above.
    const MIN: (i32, i32, i32) = (-48, -32, -32);
    const SIZE: (i32, i32, i32) = (64, 64, 48);
    let at = |x: i32, y: i32, z: i32| -> Option<usize> {
        let (x, y, z) = (x - MIN.0, y - MIN.1, z - MIN.2);
        ((0..SIZE.0).contains(&x) && (0..SIZE.1).contains(&y) && (0..SIZE.2).contains(&z))
            .then(|| ((y * SIZE.2 + z) * SIZE.0 + x) as usize)
    };
    let t = blocks();
    let lt = LightTable::new(&t);
    let mut rng = Rng(21);
    for round in 0..3 {
        let w = random_world(&t, &mut rng);
        let mut tpl = Template {
            name: "x".into(),
            dim: DIM,
            chunks: Arc::new(w.chunks.iter().map(|(p, c)| (*p, c.clone())).collect()),
            void_biome: 0,
            unknown_blocks: 0,
        };
        light_template(&mut tpl, &lt);
        let lit = tpl.instantiate();
        for sky in [true, false] {
            let mut level = vec![0u8; (SIZE.0 * SIZE.1 * SIZE.2) as usize];
            let cells = || {
                (0..SIZE.1).rev().flat_map(|y| {
                    (0..SIZE.2).flat_map(move |z| (0..SIZE.0).map(move |x| (x + MIN.0, y + MIN.1, z + MIN.2)))
                })
            };
            for (x, y, z) in cells() {
                let in_map = w.chunks.contains_key(&ChunkPos::new(x >> 4, z >> 4));
                level[at(x, y, z).unwrap()] = if sky {
                    // Void chunks and everything above the world are fully lit.
                    if !in_map || y >= 16 { 15 } else { 0 }
                } else {
                    t.info(w.block(x, y, z)).light_emission
                };
            }
            loop {
                let mut changed = false;
                for (x, y, z) in cells() {
                    let i = at(x, y, z).unwrap();
                    for (d, (dx, dy, dz)) in DIRS.iter().enumerate() {
                        // Light arriving from the neighbour opposite to `d`.
                        let (fx, fy, fz) = (x - dx, y - dy, z - dz);
                        let Some(from) = at(fx, fy, fz) else { continue };
                        let block = lt.light_block_into(w.block(fx, fy, fz), w.block(x, y, z), d);
                        let got = if sky && d == 0 && block == 0 && level[from] == 15 {
                            15 // straight down without loss
                        } else {
                            level[from].saturating_sub(block.max(1))
                        };
                        if got > level[i] {
                            level[i] = got;
                            changed = true;
                        }
                    }
                }
                if !changed {
                    break;
                }
            }
            for (x, y, z) in cells() {
                if !(-16..16).contains(&y) || !w.chunks.contains_key(&ChunkPos::new(x >> 4, z >> 4)) {
                    continue;
                }
                let got = if sky {
                    lit.sky_light(x, y, z)
                } else {
                    lit.block_light(x, y, z)
                };
                assert_eq!(
                    got,
                    level[at(x, y, z).unwrap()],
                    "round {round}, sky {sky}, {x} {y} {z}"
                );
            }
        }
    }
}
