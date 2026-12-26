# data/ — vanilla Minecraft data for the Rust server

Everything here is **generated**. Don't edit it by hand. Two generators exist:

- `versions/765..774` and the 1.21.11 values come from the official server jars (the extractor
  of the original project, `tools/extractor/`; not part of this repository).
- `versions/775..779`, `vanilla-26.4.1/` and the 26.x files in `via/` come from
  `tools/data26/generate.py`, because the 26.x jars were not available. See *26.x data* below
  for its sources, its checks and what is inferred.

The internal reference version is **26.4.1 (protocol 779)**: every id inside the server is an id
of that version. Client versions 1.20.3/1.20.4 to 26.4.1 (protocols 765–779) get per-version
tables. The rules of combat and movement are still those of 1.21.11, and the maps in
`content/maps` store 1.21.11 names (all of them still exist).

```
data/
├── README.md                 this file
├── vanilla-26.4.1/           data that exists for the server's own version only
│   ├── data/minecraft/       data pack content needed at runtime
│   └── extracted/            values no report has (shapes, hardness, light, ...)
├── versions/<protocol>/      per-client-version tables (minified JSON), 765..779
└── via/                      ViaVersion / ViaBackwards mapping files (GPLv3)
```

The reference version's block, item and registry reports are `versions/779/`.
`crates/meteus-server/build.rs` leaves the files the server never reads (`via/viaversion`,
`packets.json`, item reports of other versions) out of the binary.

## Sources (765..774)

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

775 = 26.1, 26.1.1, 26.1.2 · 776 = 26.2 · 777 = 26.3 · 778 = 26.4 · 779 = 26.4.1. Their
`version.json` has no jar checksum but a `source` line.

## 26.x data

```
python3 -I tools/data26/generate.py --mcmeta DIR --via DIR --prismarine DIR [--check-only]
```

| Source | Used for |
|---|---|
| [misode/mcmeta](https://github.com/misode/mcmeta) `<version>-summary` and `<version>-data-json` branches, one folder per version (`DIR/26.4.1/summary`, `DIR/26.4.1/data-json`; 1.21.11 too) | block properties and defaults, registry names (alphabetical, **no ids**), item components, the data pack |
| [ViaVersion](https://github.com/ViaVersion/ViaVersion) + [ViaBackwards](https://github.com/ViaVersion/ViaBackwards) checkouts (commits in `via/manifest.json`, `commit_26`) | protocol ids: `identifiers-*.nbt` list blocks, items, entities, sounds, particles, block entities, attributes, argument types, recipe serializers, data components and slot displays in id order; the hop files give the shifts of menus, custom stats, effects and potions |
| [PrismarineJS/minecraft-data](https://github.com/PrismarineJS/minecraft-data) `data/pc/26.1` | the registries a real 26.1 server synchronizes, and cross-checks |
| `data/vanilla-1.21.11` in this repository's history (commit `BASE_COMMIT` of the script) | extractor values that are carried over |

Block state ids are the product of each block's properties (sorted by name, last one fastest) in
block id order. The script stops when one of these checks fails:

- It rebuilds **774** the same way and compares it with the vanilla reports: all 29,671 states,
  the 11 registries listed by Via and all item components are identical. Going from 773 to 774,
  every registry the script calls exact is exact.
- It compares 26.1 with PrismarineJS: block, state, item, entity and particle ids are identical.
  The synchronized entries of a recorded 26.1 login equal the data pack files (outside the script).
- For every hop the number of states equals Via's, and every state Via maps keeps its block and
  properties (only the jukebox gained one).
- Derived blocks agree with the 26.4 tags `#blocks_motion` and `#replaceable`.

**Inferred, in `versions/`:**
- `inferred_id_order` in `version.json` lists the registries whose new entries have no known
  position (they are appended). None of them is sent to clients as a number, except as members
  of `game_event` tags, which clients do not use.
- Synchronized registries after 26.1 are the 26.1 list plus what Via adds or removes at each
  hop: `sulfur_cube_archetype` (776), `decorated_pot_pattern`, `block_transformer`,
  `worldgen/block_state_provider` (777), `block_sound_set`, `dispense_behavior` (778). Clients
  look registries up by name, so the order is free.

**Inferred, in `vanilla-26.4.1/extracted/`:** 1.21.11 values are carried over by name and state
properties. A new block takes its shape from a sibling and its material from its base block
(`sibling()` and `FACTS` in `tools/data26/reference.py`).

| Value | Source |
|---|---|
| wool and concrete stairs/slabs, poplar set (birch), calcite, sulfur and cinnabar families, golden dandelion | sibling + base block |
| hardness/resistance of sulfur (1.5/6), potent sulfur (1.5/6), sulfur spike (1.5/3), straw bed (0.2/0.2) | metabot.gg, minecraftsearch.com |
| hardness/resistance of icicle (0.5), brittle ice (0.5, friction 0.98), ice crystal (1.5, light 4), chiseled soulshale (2/6), packed ice bricks (0.5), snow bricks (0.6), polished calcite (0.75); frostbite 0.6×1.95, 24 health | wikily.gg |
| the five new attributes and `knockback_resistance` ≥ -2 | release notes of 26.2 |
| freezing potions 0:45 and 1:30 | craftmc.net |
| sounds of the new blocks and of ice, packed ice, blue ice | 26.4 `block_sound_set` files |
| rabbit 0.49×0.6 | PrismarineJS 26.1 |
| straw bed and shelf mushroom boxes | block models; shelf mushroom assumed breakable at once and as solid as it looks (it bounces like a bed) |
| ice crystal without collision | it is not in `#blocks_motion` |
| map colours of all new blocks, colour of the freezing effect, cushion size, sulfur cube = slime, ice ball = snowball | **guess** |

Kept on purpose: beds still name the block entity `minecraft:bed`, which 26.2 removed, because
older clients draw beds from it; signs still block motion as in 1.21.11.

## vanilla-26.4.1/data/minecraft/

Only the folders the server reads, in vanilla layout: `enchantment`, `loot_table`, `predicate`,
`context_int_provider`, `context_float_provider`, `recipe` (without `brewing/`), `timeline/day`
and `tags/{block,item,entity_type,damage_type,enchantment,worldgen/biome}`. `PACK_DIRS` and
`PACK_TAGS` in `tools/data26/reference.py` select them. Everything synchronized to clients is in
`versions/779/synced_registries.json`.

26.2 and 26.3 changed the format of predicates, loot functions and conditions;
`mc_data::datapack` rewrites the files to the older spelling when they are loaded.
Blast furnace and smoker recipes hold the furnace time since 26.3 (`recipes.rs` halves it).

## vanilla-26.4.1/names_ko.json

Korean names of the 376 items 1.20.4 lacks, sent along with ViaBackwards substitutes. Written by
`tools/data26/names_ko.py`: 227 from the 26.4.1 language file, the 149 it has not translated yet
(26.3 and 26.4) are ours.

## vanilla-26.4.1/extracted/

Each file has a `_comment` that describes its layout. Floats are written exactly as Java holds them, so a
float widened to double prints as `1.7999999523162842`.
The vectors (`mth_*`, `hash_vectors`, `daylight_vectors`) are 1.21.11 results and unchanged.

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
  `len(states)` and `default_state` matched the 1.21.11 report; for 26.4.1
  the generator writes both from the same list (1,311 blocks, 37,840 states).

## versions/<protocol>/ (15 directories)

Every version has the same file layout. The JSON is minified.

| File | Present | Content |
|---|---|---|
| `version.json` | all | Minecraft version, protocol, server jar sha1/url (`source` for 26.x), which reports exist, the list of synced registries |
| `blocks.json` | all (2.8–3.2 MB) | vanilla blocks report (state ids for that version) |
| `registries.json` | all (~0.3 MB) | vanilla registries report (protocol ids for that version) |
| `items.json` | 766–779 | vanilla items report (default components). **Not in 765**: 1.20.4 has no items report. |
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
- 775: adds world_clock and cat/cow/pig/chicken_sound_variant; later ones: see *26.x data*

How the 765/766 `packets.json` was made: Via's enum ordinals give the ids for the configuration and play states.
The method was checked against the real 767 report and reproduced it exactly, with no renames.
Handshake, status, and login are copied from 767. 765 additionally drops `cookie_request` and
`cookie_response`, which were added in 1.20.5. Packet names follow 767 naming (for example login
`minecraft:login_finished`). Only the ids matter on the wire.

Per-version files exist only for the generator output. The extractor values in
`vanilla-26.4.1/extracted/` exist for the reference version only.

## via/

These come from ViaVersion and ViaBackwards, both GPLv3 (`LICENSE` in each folder). The
mapping data inside was produced by the ViaMappings project. Files for up to 1.21.11 are from tag
5.11.0, files with `"from": "commit_26"` in the manifest from the later commit named there
(5.11.0 had no 26.x). Via names each protocol after its
first release, so file name and protocol line up like this:

775 = 26.1, 776 = 26.2, 777 = 26.3, 778 and 779 = 26.4 (26.4.1 changed no ids).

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

`versions/775..779`, `vanilla-26.4.1/` and the 26.x part of `via/`: the command under *26.x data*.
`packets.json` of 775..779 comes from Via's packet enums (`tools/protocol/derive_packets.py`); then run
`cargo xtask gen`. The older versions do not change unless Mojang republishes a jar.
