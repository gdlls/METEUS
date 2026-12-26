//! Map and schematic readers against damaged files: every outcome is a value or an error,
//! never a panic, and whatever loads can be lit and encoded.

use mc_data::blocks::{BlockState, BlockTable};
use mc_nbt::{Compound, Tag, write_named};
use mc_world::chunk::{BlockEntity, Dimension, Template, World};
use mc_world::encode::{ProtocolTables, encode_sections, heightmaps, light};
use mc_world::light::{LightTable, light_template};
use mc_world::raw::BlockStateName;
use mc_world::{anvil, schem, slime};
use std::path::PathBuf;
use std::sync::Arc;

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
    /// A few random byte edits, sometimes a truncation.
    fn damage(&mut self, valid: &[u8]) -> Vec<u8> {
        let mut b = valid.to_vec();
        for _ in 0..1 + self.below(3) {
            let at = self.below(b.len());
            let r = self.next();
            b[at] = match r % 3 {
                0 => (r >> 8) as u8,
                1 => b[at] ^ (1 << ((r >> 8) & 7)),
                _ => [0, 1, 0x7F, 0x80, 0xFF][(r >> 8) as usize % 5],
            };
        }
        if self.below(8) == 0 {
            b.truncate(self.below(valid.len()));
        }
        b
    }
}

fn blocks() -> BlockTable {
    BlockTable::load(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data")).unwrap()
}

const DIM: Dimension = Dimension {
    min_section: 0,
    sections: 2,
};

fn tables() -> ProtocolTables {
    ProtocolTables {
        block_remap: None,
        block_global_bits: 15,
        biome_remap: vec![0],
        biome_global_bits: 7,
        no_data_length: true,
        fluids: Some(Arc::new(vec![true; 100])),
        block_biomes: true,
    }
}

fn load(raw: &[mc_world::raw::RawChunk], t: &BlockTable, lt: &LightTable) {
    let Ok(mut tpl) = Template::from_raw("x", raw, DIM, t, &|_: &str| Some(0), 0) else {
        return;
    };
    light_template(&mut tpl, lt);
    for c in tpl.chunks.values() {
        encode_sections(c, &tables());
        heightmaps(c, DIM, t, &|_| false);
        light(c);
    }
}

#[test]
fn damaged_slime_files_are_errors_not_panics() {
    let t = blocks();
    let lt = LightTable::new(&t);
    let mut world = World::new(DIM, 0);
    for i in 0..40 {
        world.set_block(i % 16, i / 8, -(i % 7), BlockState(i as u16 * 100 + 1), &t);
    }
    let mut data = Compound::new();
    data.insert("id", "minecraft:chest");
    data.insert("x", 1i32);
    data.insert("y", 2i32);
    data.insert("z", 3i32);
    world.set_block_entity(BlockEntity {
        x: 1,
        y: 2,
        z: 3,
        id: "minecraft:chest".into(),
        data,
    });
    let file = slime::write(&world.to_slime(&t, &["minecraft:plains".to_owned()], 4671)).unwrap();
    load(&slime::read(&file).unwrap().chunks, &t, &lt);

    let mut rng = Rng(77);
    for _ in 0..2000 {
        let _ = slime::read(&rng.damage(&file));
    }
    // Damage behind the compression: header (8 bytes), compressed and plain length, chunks.
    let clen = i32::from_be_bytes(file[8..12].try_into().unwrap()) as usize;
    let plain = i32::from_be_bytes(file[12..16].try_into().unwrap()) as usize;
    let blob = zstd::bulk::decompress(&file[16..16 + clen], plain).unwrap();
    let mut loaded = 0;
    for _ in 0..3000 {
        let bad = rng.damage(&blob);
        let comp = zstd::bulk::compress(&bad, 1).unwrap();
        let mut f = file[..8].to_vec();
        f.extend((comp.len() as i32).to_be_bytes());
        f.extend((bad.len() as i32).to_be_bytes());
        f.extend(&comp);
        f.extend(&file[16 + clen..]);
        if let Ok(w) = slime::read(&f) {
            loaded += 1;
            load(&w.chunks, &t, &lt);
        }
    }
    assert!(loaded > 100, "only {loaded} damaged worlds got past the reader");
}

#[test]
fn chunk_positions_outside_the_world_are_rejected() {
    let t = blocks();
    for (x, z) in [(i32::MAX, 0), (0, i32::MIN), (1_875_067, 0)] {
        let raw = mc_world::raw::RawChunk {
            x,
            z,
            ..Default::default()
        };
        assert!(Template::from_raw("x", &[raw], DIM, &t, &|_: &str| Some(0), 0).is_err());
    }
}

#[test]
fn damaged_schematics_are_errors_not_panics() {
    let t = blocks();
    let mut be = Compound::new();
    be.insert("Id", "minecraft:sign");
    be.insert("Pos", Tag::IntArray(vec![0, 1, 1]));
    let s = schem::Schematic {
        version: 3,
        width: 3,
        height: 2,
        length: 2,
        offset: [-1, 0, 5],
        palette: vec![
            BlockStateName::air(),
            BlockStateName::parse("oak_stairs[facing=north,half=bottom]").unwrap(),
        ],
        blocks: vec![0, 1, 0, 1, 1, 0, 0, 1, 1, 1, 1, 0],
        block_entities: vec![be],
        entities: Vec::new(),
    };
    let gz = schem::write(&s).unwrap();
    let mut plain = Vec::new();
    std::io::Read::read_to_end(&mut flate2::read::GzDecoder::new(&gz[..]), &mut plain).unwrap();
    let mut rng = Rng(5);
    let mut loaded = 0;
    for i in 0..6000 {
        let bad = rng.damage(if i % 4 == 0 { &gz } else { &plain });
        if let Ok(s) = schem::read(&bad) {
            loaded += 1;
            Template::from_schematic("x", &s, [i32::MAX - 1, 0, -8], DIM, &t, 0);
        }
    }
    assert!(loaded > 100, "only {loaded}");
}

#[test]
fn damaged_region_files_are_errors_not_panics() {
    let t = blocks();
    let lt = LightTable::new(&t);
    // One chunk with one two-state section, stored uncompressed (type 3) in sector 2.
    let entry = |name: &str| {
        let mut c = Compound::new();
        c.insert("Name", name);
        Tag::Compound(c)
    };
    let palette = [entry("minecraft:stone"), entry("minecraft:dirt")]
        .into_iter()
        .collect::<mc_nbt::List>();
    let mut states = Compound::new();
    states.insert("palette", palette);
    states.insert("data", Tag::LongArray(vec![0x0101_0101_0101_0101; 256]));
    let mut section = Compound::new();
    section.insert("Y", 0i8);
    section.insert("block_states", states);
    let mut root = Compound::new();
    root.insert("xPos", 0i32);
    root.insert("zPos", 0i32);
    root.insert(
        "sections",
        [Tag::Compound(section)].into_iter().collect::<mc_nbt::List>(),
    );
    let mut nbt = Vec::new();
    write_named("", &Tag::Compound(root), &mut nbt);
    let mut file = vec![0u8; 8192];
    file[..4].copy_from_slice(&((2u32 << 8) | 1).to_be_bytes());
    file.extend((nbt.len() as u32 + 1).to_be_bytes());
    file.push(3);
    file.extend(&nbt);

    let dir = std::env::temp_dir().join(format!("mc-world-region-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("r.0.0.mca");
    let mut rng = Rng(9);
    for i in 0..600 {
        let bytes = if i == 0 {
            file.clone()
        } else {
            // Leave the empty table entries alone, or most edits would land there.
            let mut b = file.clone();
            let body = rng.damage(&file[8192..]);
            b.truncate(8192);
            b.extend(body);
            if i % 10 == 0 {
                b[rng.below(8)] = rng.next() as u8;
            }
            b
        };
        std::fs::write(&path, &bytes).unwrap();
        let read = anvil::read_region_compounds(&path);
        if i == 0 {
            assert_eq!(read.as_ref().unwrap().len(), 1);
        }
        for c in read.into_iter().flatten() {
            if let Ok(raw) = anvil::chunk_from_compound(&c) {
                load(&[raw], &t, &lt);
            }
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
