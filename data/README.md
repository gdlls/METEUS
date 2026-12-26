# data/ — vanilla Minecraft data for the Rust server

Everything here is **generated**. Don't edit it by hand: regenerate with the
scripts in `tools/extractor/` (exact commands in `tools/extractor/README.md`).
Total size is about 57 MB in 3,942 files. Nearly all of it is JSON, and none of it changes
unless Mojang data is regenerated.

The internal reference version is **1.21.11 (protocol 774)**. Client versions
1.20.3/1.20.4 to 1.21.11 (protocols 765–774) get per-version tables.

```
data/
├── README.md                 this file
├── vanilla-1.21.11/          full 1.21.11 data (server's own version)
│   ├── reports/              data generator reports, as generated (pretty JSON)
│   ├── data/minecraft/       data pack content needed at runtime
│   └── extracted/            values the reports lack (Java extractor)
├── versions/<protocol>/      per-client-version tables (minified JSON), 765..774
└── via/                      ViaVersion / ViaBackwards 5.11.0 mapping files (GPLv3)
```

## Sources

| What | Source | Checksum |
|---|---|---|
| Vanilla server jars | `piston-meta.mojang.com` version manifest → `piston-data.mojang.com` | sha1 verified; each listed in `versions/<p>/version.json` |
| Reports + data pack | `java -DbundlerMainClass=net.minecraft.data.Main -jar server-<ver>.jar --server --reports` | – |
| `extracted/` | `tools/extractor/src/meteus/extractor/Extract.java`, run on the **pure vanilla** 1.21.11 server remapped to Mojang names (paperweight-userdev cache `remapMinecraft_*/output.jar`) + vanilla 1.21.11 libraries | Cross-checked: the same extractor on the ASP/Paper mojmap server gives byte-identical output |
| `via/` | git tag `5.11.0` of ViaVersion (`d9a3a449…`) and ViaBackwards (`c1620746…`), copied with `git archive` (byte-exact, not from the working tree) | `via/manifest.json` (sha1 + size per file) |

| Protocol | Version | Server jar sha1 |
|---|---|---|
| 765 | 1.20.4 (also serves 1.20.3) | 8dd1a28015f51b1803213892b50b7b4fc76e594d |
| 766 | 1.20.6 (1.20.5) | 145ff0858209bcfc164859ba735d4199aafa1eea |
| 767 | 1.21.1 (1.21) | 59353fb40c36d304f2035d51e7d6e6baa98dc05c |
| 768 | 1.21.3 (1.21.2) | 45810d238246d90e811d896f87b14695b7fb6839 |
| 769 | 1.21.4 | 4707d00eb834b446575d89a61a11b5d548d8c001 |
| 770 | 1.21.5 | e6ec2f64e6080b9b5d9b471b291c33cc7f509733 |
| 771 | 1.21.6 | 6e64dcabba3c01a7271b4fa6bd898483b794c59b |
| 772 | 1.21.8 (1.21.7) | 6bce4ef400e4efaa63a13d5e6f6b500be969ef81 |
| 773 | 1.21.10 (1.21.9) | 95495a7f485eedd84ce928cef5e223b757d2f764 |
| 774 | 1.21.11 | 64bb6d763bed0a9f1d632ec347938594144943ed |

## vanilla-1.21.11/reports/ (8.3 MB)

These are the vanilla report files, unmodified.

| File | Size | Content |
|---|---|---|
| `blocks.json` | 6.2 MB | every block: properties, states, state ids, default state |
| `items.json` | 1.0 MB | every item's default data components (max stack, max damage, tool, food, …) |
| `registries.json` | 509 KB | every built-in registry with protocol ids (item, block, entity_type, sound_event, particle_type, menu, command_argument_type, data_component_type, …) |
| `commands.json` | 475 KB | vanilla command tree (Brigadier) |
| `packets.json` | 18 KB | packet name → id for every state/direction |
| `datapack.json` | 16 KB | data pack registry folders and their formats |

## vanilla-1.21.11/data/minecraft/ (2.1 MB, 3,825 files)

The vanilla data pack, in vanilla layout (one JSON per entry). It has these folders:
`banner_pattern, cat_variant, chat_type, chicken_variant, cow_variant, damage_type,
dialog, dimension_type, enchantment, enchantment_provider, frog_variant, instrument,
jukebox_song, loot_table (1,324 files), painting_variant, pig_variant, recipe (1,470),
tags (625), test_environment, test_instance, timeline, trial_spawner, trim_material,
trim_pattern, wolf_sound_variant, wolf_variant, worldgen/biome (65),
zombie_nautilus_variant`.

These parts of the generator output were left out on purpose:
- `advancement/` (5 MB). The server has no advancements.
- `datapacks/` (the experimental feature packs: minecart_improvements, redstone_experiments, trade_rebalance).
- `worldgen/*` other than `biome`. Maps are pre-built Slime worlds, so no world generation is needed.

To add any of them back, edit `SKIP_DIRS` / `KEEP_WORLDGEN` in `tools/extractor/import_data.py`.

## vanilla-1.21.11/extracted/ (3.9 MB)

Each file has a `_comment` that describes its layout. Floats are written exactly as Java holds them, so a
float widened to double prints as `1.7999999523162842`.

| File | Size | Content |
|---|---|---|
| `blocks.json` | 3.4 MB | per block: `id`, `item`, `destroy_time`, `explosion_resistance`, `friction`, `speed_factor`, `jump_factor`, `dynamic_shape`, `max_horizontal_offset`, `max_vertical_offset`, `default_map_color`, `block_entity`, `default_state`, `first_state`, `states[]`. Per state (deduplicated rows in `state_props`, columns named by `state_prop_fields`): shapes `collision/outline/occlusion/support/interaction/visual` (indices into `shapes`), `light_emission`, `light_block`, `propagates_skylight`, `use_shape_for_light_occlusion`, `can_occlude`, `solid_render`, `replaceable`, `requires_correct_tool`, `random_ticks`, `is_air`, `solid`, `blocks_motion`, `liquid`, `ignited_by_lava`, `large_collision`, `collision_full_block`, `redstone_conductor`, `suffocating`, `destroy_speed`, `sturdy_faces[_center/_rigid]` (bitmask, bit = `Direction.get3DDataValue()`: down,up,north,south,west,east), `offset` (none/xz/xyz), `push_reaction`, `map_color`, `instrument`, `render_shape`, `sound` (index into `sound_types`: volume, pitch, break/step/place/hit/fall sound ids), `fluid` (null or {fluid, amount, source, falling, height}). Also `map_colors` (id → rgb). |
| `items.json` | 258 KB | per item: `id`, `max_stack_size`, `max_damage`, `block` (`BlockItem.getBlock()`), `placed_blocks` (all blocks whose item is this one, e.g. torch + wall_torch), `craft_remainder` |
| `entities.json` | 150 KB | per entity type: `id`, `width`, `height`, `eye_height`, `fixed_size`, `attachments` (passenger/vehicle/name_tag/warden_chest points), `client_tracking_range` (chunks), `update_interval` (ticks), `track_deltas`, `fire_immune`, `category`, `can_summon`, `can_serialize`, `spawn_far_from_player`, `allowed_in_peaceful`, `base_class`, `attributes` (default base values, living entities only) |
| `attributes.json` | 7 KB | per attribute: `id`, `default`, `min`, `max`, `client_syncable`, `description_id` |
| `mob_effects.json` | 11 KB | per effect: `id`, `category`, `color`, `instant`, `blend_in/out/out_advance_ticks`, `attribute_modifiers` (attribute, id, operation, amount at amplifier 0 and 1) |

How to read the block values:
- **They are context-free.** They come from `EmptyBlockGetter`, `BlockPos.ZERO`, and
  `CollisionContext.empty()`. A few blocks depend on the world or on the entity, and for them the stored
  value is only the "no context" case:
  - `scaffolding` and `powder_snow`: collision depends on the entity.
  - `moving_piston` and the 17 shulker boxes: shape comes from the block entity.
  - `light`: outline depends on the held item.
  - `dynamic_shape: true` marks moving_piston, the shulker boxes, bamboo, scaffolding,
    powder_snow and pointed_dripstone. These need their own code in Rust.
- **Offset blocks are stored without their offset.** This covers 130 states whose `offset` is
  `xz` or `xyz` (flowers, grass, bamboo, pointed dripstone, …). Vanilla moves those shapes by
  `state.getOffset(pos)`, which is never zero. Rust must add the vanilla offset formula, clamped by
  `max_horizontal_offset` / `max_vertical_offset`. The extractor checks that the offset is a pure
  translation for each shape kind.
- **Shapes are `VoxelShape.toAabbs()` boxes.** To get the exact vanilla VoxelShape, rebuild it as
  the union (`Shapes.or`) of the boxes.
- **`push_reaction` is the raw vanilla field.** Bedrock and obsidian read `normal`: vanilla blocks
  them through `destroy_time == -1`, not through this field.
- **State ids line up with the report.** `import_data.py` checks that `first_state` +
  `len(states)` and `default_state` match `reports/blocks.json` (1,166 blocks, 29,671 states).

## versions/<protocol>/ (42 MB, 10 directories)

Every version has the same file layout. The JSON is minified.

| File | Present | Content |
|---|---|---|
| `version.json` | all | Minecraft version, protocol, server jar sha1/url, which reports exist, the ordered list of synced registries |
| `blocks.json` | all (2.8–3.2 MB) | vanilla blocks report (state ids for that version) |
| `registries.json` | all (~0.3 MB) | vanilla registries report (protocol ids for that version) |
| `items.json` | 766–774 | vanilla items report (default components). **Not in 765**: 1.20.4 has no items report. |
| `packets.json` | all | vanilla packets report (767–774). For **765/766** it is derived by `derive_packets.py` from ViaVersion's packet enums (see below). |
| `synced_registries.json` | all (~0.2 MB) | `{registry: {entry: data pack JSON}}` for exactly the registries the server sends in the configuration phase. Order is vanilla send order. Keys are sorted. |
| `tags.json` | all (~0.1 MB) | `{registry: {tag: raw tag JSON}}` for every tag folder. Pre-1.21 plural folder names are normalized (`blocks` → `minecraft:block`, …). Tags are raw: `#tag` references still have to be resolved into id lists before sending. |

The synced registries were read from each official jar's bytecode (`synced_registries.py`), not
written from memory:
- 765: biome, chat_type, trim_pattern, trim_material, dimension_type, damage_type
- 766: adds wolf_variant and banner_pattern
- 767: adds painting_variant, enchantment, jukebox_song
- 768 and 769: add instrument
- 770: adds wolf_sound_variant, pig/frog/cat/cow/chicken_variant, test_environment, test_instance
- 771–773: add dialog
- 774: adds zombie_nautilus_variant and timeline

How the 765/766 `packets.json` was made: Via's enum ordinals give the ids for the configuration and play states.
The method was checked against the real 767 report and reproduced it exactly, with no renames.
Handshake, status, and login are copied from 767. 765 additionally drops `cookie_request` and
`cookie_response`, which were added in 1.20.5. Packet names follow 767 naming (for example login
`minecraft:login_finished`). Only the ids matter on the wire.

Per-version files exist only for the generator output. The extractor values in
`vanilla-1.21.11/extracted/` are 1.21.11 only, which is enough because the server simulates 1.21.11.

## via/ (0.7 MB, 37 files)

These come from ViaVersion and ViaBackwards **5.11.0**, both GPLv3 (`LICENSE` in each folder). The
mapping data inside was produced by the ViaMappings project. Via names each protocol after its
first release, so file name and protocol line up like this:

| Via name | 1.20.3 | 1.20.5 | 1.21 | 1.21.2 | 1.21.4 | 1.21.5 | 1.21.6 | 1.21.7 | 1.21.9 | 1.21.11 |
|---|---|---|---|---|---|---|---|---|---|---|
| Protocol | 765 | 766 | 767 | 768 | 769 | 770 | 771 | 772 | 773 | 774 |

- `viaversion/mappings-<old>to<new>.nbt` (9 files): id remapping going up a version (blockstates, blocks, items, entities, sounds, particles, …).
- `viaversion/identifiers-<ver>.nbt` (10) and `identifier-table.nbt`: the identifier lists that the mapping files index into.
- `viaversion/damage-types-1.20.3.nbt`, `enchantments-1.21.nbt`, `jukebox-songs-1.21.nbt`, `timeline-registry-1.21.11.nbt`: registry snapshots Via injects when converting.
- `viabackwards/mappings-<new>to<old>.nbt` (9): **fallbacks for old clients**. Blocks, items, entities, and sounds that don't exist in the older version map to substitutes, sometimes with `custom_model_data` or item names.
- `viabackwards/translation-mappings.json`: English text for translation keys that older clients lack.
- `manifest.json`: tag, commit, size, and sha1 of every file.

File format: uncompressed, big-endian named NBT with an empty-name root compound and `version` =
Via mapping format version. Each mapping (`blockstates`, `items`, …) is a compound with
`id` (byte: 0 direct, 1 shifts, 2 changes, 3 identity), `size`, `mappedSize` and `val`
(byte array). For direct, `val` holds zigzag-varint deltas. For shifts and changes it holds pairs of
(varint delta+1 of the position, zigzag-varint delta of the value); changes may also carry `nofill`.
The reference reader is `MappingDataLoader.loadMappings` in ViaVersion
`api/src/main/java/com/viaversion/viaversion/api/data/MappingDataLoader.java`.

Tip: most block and item id conversion can be computed directly from two
`versions/*/blocks.json` / `registries.json` files by matching names and properties. Via files are
only needed for things missing in the older version.

## Regenerating

See `tools/extractor/README.md`. In short:

```
python -I tools/extractor/fetch_jars.py      # jars → %USERPROFILE%\meteus-runtime\vanilla-jars (603 MB, outside repo)
python -I tools/extractor/run_datagen.py     # → %USERPROFILE%\meteus-runtime\vanilla-gen\<ver>\generated
python -I tools/extractor/run_extractor.py   # → data/vanilla-1.21.11/extracted/
python -I tools/extractor/import_data.py     # → data/vanilla-1.21.11/{reports,data}, data/versions/*
python -I tools/extractor/import_via.py      # → data/via/
```
