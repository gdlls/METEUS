"""Builds data/vanilla-26.4.1 (called by generate.py).

`extracted/` extends the 1.21.11 Java extractor output: unchanged content is carried over by
name and state properties, new content is derived from the sibling in SIBLINGS with the
values in FACTS. Everything in FACTS that is not from Mojang data names its source.
"""

import json
import os
import re
import shutil

from generate import NS, fail, read, sort_keys, tree, write

COLORS = "white orange magenta light_blue yellow lime pink gray light_gray cyan purple blue brown green red black".split()

# Data pack folders the server reads.
PACK_DIRS = ["enchantment", "loot_table", "predicate", "context_int_provider", "context_float_provider", "recipe"]
PACK_TAGS = ["block", "item", "entity_type", "damage_type", "enchantment", "worldgen/biome"]
EXTRACTED_SAME = ["daylight_vectors.json", "hash_vectors.json", "mth_sin.bin", "mth_vectors.json"]

# Material columns/fields: the shape source gives all others.
MATERIAL_COLS = ["requires_correct_tool", "ignited_by_lava", "destroy_speed", "map_color", "instrument", "sound"]
MATERIAL_FIELDS = ["destroy_time", "explosion_resistance", "friction", "speed_factor", "jump_factor", "default_map_color"]

# Full blocks (and one-off shapes): name -> (shape source, material source, overrides).
# hardness = destroy time; resistance defaults to it. map_color = MapColor id (inferred
# from the texture colour). sound = 26.4 block_sound_set entry.
W = "wikily.gg/minecraft/blocks (values read from a 26.4 server)"
M = "metabot.gg, minecraftsearch.com"
FACTS = {
    # 26.1: PrismarineJS blocks.json agrees with the dandelion.
    "golden_dandelion": ("dandelion", "dandelion", {}),
    "potted_golden_dandelion": ("potted_dandelion", "potted_dandelion", {}),
    # 26.2, M: sulfur 1.5/6 pickaxe; potent sulfur the same; spike 1.5/3 (pointed dripstone).
    "sulfur": ("stone", "stone", {"sound": "sulfur", "map_color": 18}),
    "cinnabar": ("stone", "stone", {"sound": "cinnabar", "map_color": 28}),
    "potent_sulfur": ("stone", "stone", {"sound": "potent_sulfur", "map_color": 18, "block_entity": "potent_sulfur"}),
    "sulfur_spike": ("pointed_dripstone", "pointed_dripstone", {"sound": "sulfur_spike", "map_color": 18}),
    # 26.3. M: straw bed 0.2/0.2; its box is the model base (4 px). The shelf mushroom has the
    # model's boxes; hardness and "no collision" follow the other mushrooms (inferred).
    "straw_bed": ("white_bed", "white_wool", {"sound": "straw_bed", "map_color": 18, "hardness": 0.2, "ignited_by_lava": True, "box": "straw_bed", "block_entity": None}),
    "shelf_mushroom": ("brown_mushroom", "brown_mushroom", {"sound": "shelf_mushroom", "map_color": 15, "light": 0, "box": "shelf_mushroom", "random_ticks": False, "classes": ["ShelfMushroomBlock", "+ItemLike", "+FeatureElement"]}),
    "red_shrub": ("bush", "bush", {"sound": "red_shrub", "map_color": 28}),
    # 26.4, W.
    "brittle_ice": ("frosted_ice", "frosted_ice", {"sound": "brittle_ice"}),
    "icicle": ("pointed_dripstone", "pointed_dripstone", {"sound": "icicle", "map_color": 5, "hardness": 0.5}),
    # Not in #blocks_motion, so without collision (inferred).
    "ice_crystal": ("amethyst_cluster", "amethyst_cluster", {"sound": "ice_crystal", "map_color": 5, "light": 4, "no_collision": True}),
    "chiseled_soulshale": ("stone", "stone", {"sound": "chiseled_soulshale", "map_color": 29, "hardness": 2.0, "resistance": 6.0, "requires_correct_tool": False}),
    "snow_bricks": ("snow_block", "snow_block", {"hardness": 0.6}),
    "packed_ice_bricks": ("packed_ice", "packed_ice", {"sound": "packed_ice", "friction": 0.6, "requires_correct_tool": True}),
    "calcite_pillar": ("quartz_pillar", "calcite", {}),
    "polished_calcite": ("calcite", "calcite", {}),
}
for _n, _base in (("chiseled_packed_ice", "packed_ice_bricks"), ("polished_calcite_bricks", "polished_calcite")):
    FACTS[_n] = FACTS[_base]
for _s in ("sulfur", "cinnabar"):
    for _n in (f"polished_{_s}", f"{_s}_bricks", f"chiseled_{_s}"):
        FACTS[_n] = FACTS[_s]
for _c, _color in (("red", 28), ("orange", 15), ("yellow", 18)):
    FACTS[f"{_c}_poplar_leaves"] = ("birch_leaves", "birch_leaves", {"sound": "poplar_leaves", "map_color": _color})

# Old blocks whose own 26.4 sounds fall back to their old ones (glass) on every older client.
NEW_SOUNDS = ["ice", "packed_ice", "blue_ice"]


def sibling(name):
    """(shape source, material source, overrides) of a new block."""
    if name in FACTS:
        return FACTS[name]
    if "poplar" in name:
        old = name.replace("poplar", "birch")
        return old, old, {}
    for color in COLORS:
        for mat in ("wool", "concrete"):
            m = re.fullmatch(rf"{color}_{mat}_(slab|stairs)", name)
            if m:
                return f"stone_{m[1]}", f"{color}_{mat}", {}
    m = re.fullmatch(r"(.+)_(slab|stairs|wall)", name)
    if m:
        shape = "cobblestone_wall" if m[2] == "wall" else f"stone_{m[2]}"
        for base in (m[1], m[1] + "s"):
            if base == "calcite":
                return shape, "calcite", {}
            if base in FACTS:
                _, mat, over = FACTS[base]
                return shape, mat, {k: v for k, v in over.items() if k != "block_entity"}
    fail(f"no sibling for block {name}")


def rotate(box, facing):
    x0, y0, z0, x1, y1, z1 = box
    return {
        "north": [x0, y0, z0, x1, y1, z1],
        "south": [1 - x1, y0, 1 - z1, 1 - x0, y1, 1 - z0],
        "east": [1 - z1, y0, x0, 1 - z0, y1, x1],
        "west": [z0, y0, 1 - x1, z1, y1, 1 - x0],
    }[facing]


def custom_boxes(kind, props):
    """(collision, outline) boxes of blocks no older block resembles, from the block models."""
    px = lambda *b: [v / 16 for v in b]
    if kind == "straw_bed":
        box = [px(0, 0, 0, 16, 4, 16)]
        return box, box
    small = [px(3, 9, 9, 13, 11, 16), px(5, 8, 12, 11, 9, 16)]
    large = [px(1, 8, 6, 15, 11, 16), px(4, 6, 10, 12, 8, 16)]
    boxes = small if props["age"] == "0" else large
    # Living entities bounce on it like on a bed (26.3 release notes), so it has a collision.
    boxes = [rotate(b, props["facing"]) for b in boxes]
    return boxes, boxes


def build_blocks(old, report, order, item_of, sound_sets):
    """extracted/blocks.json for the new block list."""
    fields = old["state_prop_fields"]
    col = {f: i for i, f in enumerate(fields)}
    rows, row_index = [], {}
    shapes = list(old["shapes"])
    shape_index = {json.dumps(s): i for i, s in reversed(list(enumerate(shapes)))}
    sounds = list(old["sound_types"])
    sound_index = {}

    def intern(row):
        key = json.dumps(row)
        if key not in row_index:
            row_index[key] = len(rows)
            rows.append(row)
        return row_index[key]

    def shape_id(boxes):
        key = json.dumps(boxes)
        if key not in shape_index:
            shape_index[key] = len(shapes)
            shapes.append(boxes)
        return shape_index[key]

    def sound_id(name):
        if name not in sound_index:
            s = sound_sets[name]
            t = {"volume": s.get("volume", 1.0), "pitch": s.get("pitch", 1.0)}
            t.update({k: s.get(k + "_sound", NS + "intentionally_empty") for k in ("break", "step", "place", "hit", "fall")})
            sound_index[name] = next((i for i, x in enumerate(sounds) if x == t), len(sounds))
            if sound_index[name] == len(sounds):
                sounds.append(t)
        return sound_index[name]

    # block -> {state key: old row}
    old_rows = {}
    old_defs = {}
    for name, b in old["blocks"].items():
        old_rows[name] = [old["state_props"][i] for i in b["states"]]
        old_defs[name] = b["default_state"] - b["first_state"]

    def find(name, props, old_report):
        """Row of `name`'s state with `props`; properties the old block lacks are ignored,
        values it lacks fall back to its default."""
        b = old_report[NS + name]
        states = b["states"]
        have = b.get("properties", {})
        default = next(s for s in states if s.get("default")).get("properties", {})
        want = {k: props[k] if props.get(k) in vals else default[k] for k, vals in have.items()}
        i = next(i for i, s in enumerate(states) if s.get("properties", {}) == want)
        return old_rows[NS + name][i]

    out = {}
    old_report = old["report"]
    derived = {}
    for bid, short in enumerate(order):
        name = NS + short
        states = report[name]["states"]
        first = states[0]["id"]
        default = next(s["id"] for s in states if s.get("default"))
        if name in old["blocks"]:
            shape, mat, over = short, short, {"sound": short} if short in NEW_SOUNDS else {}
            # Beds keep `minecraft:bed` (gone in 26.2): older clients still draw them from it.
            info = dict(old["blocks"][name])
        else:
            shape, mat, over = sibling(short)
            derived[name] = [shape, mat, over]
            info = dict(old["blocks"][NS + shape])
            for f in MATERIAL_FIELDS:
                info[f] = old["blocks"][NS + mat][f]
        hardness = over.get("hardness")
        if hardness is not None:
            info["destroy_time"] = hardness
            info["explosion_resistance"] = over.get("resistance", hardness)
        if "map_color" in over:
            info["default_map_color"] = over["map_color"]
        if "friction" in over:
            info["friction"] = over["friction"]
        if "block_entity" in over:
            info["block_entity"] = over["block_entity"] and NS + over["block_entity"]
        ids = []
        for s in states:
            props = s.get("properties", {})
            row = list(find(shape, props, old_report))
            if mat != shape:
                m = find(mat, props, old_report)
                for c in MATERIAL_COLS:
                    row[col[c]] = m[col[c]]
            if hardness is not None:
                row[col["destroy_speed"]] = hardness
            for c in ("map_color", "requires_correct_tool", "ignited_by_lava", "random_ticks"):
                if c in over:
                    row[col[c]] = over[c]
            if "light" in over:
                row[col["light_emission"]] = over["light"]
            if "sound" in over:
                row[col["sound"]] = sound_id(over["sound"])
            if "no_collision" in over:
                for c in ("collision", "support", "visual"):
                    row[col[c]] = shape_id([])
                for c in ("solid", "blocks_motion"):
                    row[col[c]] = False
            if "box" in over:
                collision, outline = custom_boxes(over["box"], props)
                for c in ("collision", "support", "visual"):
                    row[col[c]] = shape_id(collision)
                row[col["outline"]] = shape_id(outline)
            ids.append(intern(row))
        info.update(id=bid, item=item_of.get(name, info["item"] if name in old["blocks"] else None))
        info.update(default_state=default, first_state=first, states=ids)
        out[name] = info
    return {
        "_comment": old["_comment"] + " 26.4.1: extended by tools/data26 (see data/README.md).",
        "shapes": shapes,
        "sound_types": sounds,
        "state_prop_fields": fields,
        "state_props": rows,
        "map_colors": old["map_colors"],
        "blocks": out,
    }, derived


def build_items(old, comps, order, blocks):
    out = {}
    for i, short in enumerate(order):
        name = NS + short
        c = comps[name]["components"]
        size = {"max_stack_size": c.get(NS + "max_stack_size", 64), "max_damage": c.get(NS + "max_damage", 0)}
        if name in old:
            v = {**old[name], **size, "id": i}
        else:
            block = name if name in blocks else None
            wall = None
            if block:
                w = short.replace("_hanging_sign", "_wall_hanging_sign") if "hanging_sign" in short else short.replace("_sign", "_wall_sign")
                wall = NS + w if w != short and NS + w in blocks else None
            v = {"id": i, **size, "block": block, "placed_blocks": [b for b in (block, wall) if b], "craft_remainder": None}
        out[name] = v
    return out


# New entity types: (type the values come from, changes). Frostbite 0.6x1.95 and 24 health:
# wikily.gg. The sulfur cube is a CubeMob like the slime; cushion and ice ball are inferred.
ENTITIES = {
    "poplar_boat": ("birch_boat", {}),
    "poplar_chest_boat": ("birch_chest_boat", {}),
    "sulfur_cube": ("slime", {"category": "creature", "allowed_in_peaceful": True}),
    "frostbite": ("zombie", {"attributes": {"max_health": 24.0}}),
    "ice_ball": ("snowball", {}),
    "cushion": ("item_frame", {"width": 0.875, "height": 0.25, "eye_height": 0.125}),
}
# minecraft.net 26.2 release notes: default, min, max.
ATTRIBUTES = {
    "air_drag_modifier": (1.0, 0.0, 2048.0),
    "below_name_distance": (10.0, 0.0, 512.0),
    "bounciness": (0.0, 0.0, 1.0),
    "friction_modifier": (1.0, 0.0, 2048.0),
    "name_tag_distance": (64.0, 0.0, 512.0),
}


def build_entities(old, order):
    types = old["entity_types"]
    out = {}
    for i, short in enumerate(order):
        name = NS + short
        if name in types:
            v = dict(types[name])
        else:
            base, over = ENTITIES[short]
            v = dict(types[NS + base])
            attrs = over.get("attributes", {})
            v.update({k: x for k, x in over.items() if k != "attributes"})
            if attrs:
                v["attributes"] = {**v["attributes"], **{NS + k: x for k, x in attrs.items()}}
        if short == "rabbit":  # 26.1 (PrismarineJS): 0.4x0.5 -> 0.49x0.6
            v.update(width=0.49, height=0.6)
        if "attributes" in v:
            v["attributes"] = dict(sorted({**v["attributes"], **{NS + k: x[0] for k, x in ATTRIBUTES.items()}}.items()))
        v["id"] = i
        out[name] = v
    return {**{k: v for k, v in old.items() if k != "entity_types"}, "entity_types": out}


def build(args, versions, base, out):
    """Writes the reference directory from the last version and the 1.21.11 extraction."""
    v = versions[779]
    static, report, items = v["static"], v["blocks"], v["items"]
    pack = os.path.join(args.mcmeta, "26.4.1/data-json/data/minecraft")
    ex = lambda f: read(os.path.join(base, "extracted", f))
    if os.path.isdir(out):
        shutil.rmtree(out)

    for d in PACK_DIRS + ["tags/" + t for t in PACK_TAGS]:
        for k, j in tree(os.path.join(pack, d)).items():
            if k.startswith("brewing/"):
                continue  # recipe/brewing: the brewing stand has its own table
            write(os.path.join(out, "data/minecraft", d, k + ".json"), sort_keys(j) if d != "loot_table" else j)
    write(os.path.join(out, "data/minecraft/timeline/day.json"), read(os.path.join(pack, "timeline/day.json")))

    old_blocks = ex("blocks.json")
    old_blocks["report"] = read(os.path.join(base, "reports/blocks.json"))
    ext_items = build_items(ex("items.json")["items"], items, static["item"], report)
    item_of = {b: n for n, i in ext_items.items() for b in i["placed_blocks"]}
    sound_sets = tree(os.path.join(pack, "block_sound_set"))
    blocks, derived = build_blocks(old_blocks, report, static["block"], item_of, sound_sets)
    check_blocks(blocks, derived, os.path.join(pack, "tags/block"))
    e = os.path.join(out, "extracted")
    write(os.path.join(e, "blocks.json"), blocks)
    write(os.path.join(e, "items.json"), {"_comment": ex("items.json")["_comment"], "items": ext_items})
    write(os.path.join(e, "entities.json"), build_entities(ex("entities.json"), static["entity_type"]))

    old_attrs, attrs = ex("attributes.json"), {}
    for i, n in enumerate(static["attribute"]):
        if NS + n in old_attrs:
            attrs[NS + n] = {**old_attrs[NS + n], "id": i}
        else:
            d, lo, hi = ATTRIBUTES[n]
            attrs[NS + n] = {"id": i, "default": d, "min": lo, "max": hi, "client_syncable": True, "description_id": "attribute.name." + n}
    attrs[NS + "knockback_resistance"]["min"] = -2.0  # 26.2 release notes
    write(os.path.join(e, "attributes.json"), attrs)

    effects = ex("mob_effects.json")
    for i, n in enumerate(static["mob_effect"]):
        if NS + n not in effects:
            # Colour inferred (powder snow blue); the slowdown grows with frozen ticks, so it
            # is no fixed attribute modifier.
            effects[NS + n] = {"category": "harmful", "color": 0xA5C7F0, "instant": False, "blend_in_ticks": 0, "blend_out_ticks": 0, "blend_out_advance_ticks": 0, "attribute_modifiers": []}
        effects[NS + n]["id"] = i
    write(os.path.join(e, "mob_effects.json"), effects)

    potions = ex("potions.json")
    for n, ticks in (("freezing", 900), ("long_freezing", 1800)):  # craftmc.net: 0:45, 1:30
        potions["potions"][NS + n] = [{"id": NS + "freezing", "duration": ticks, "amplifier": 0, "ambient": False, "visible": True, "show_icon": True}]
    if set(potions["potions"]) != {NS + n for n in static["potion"]}:
        fail("potions")
    write(os.path.join(e, "potions.json"), potions)

    loot = ex("block_loot.json")
    tables = tree(os.path.join(pack, "loot_table/blocks"))
    for name, (shape, mat, over) in derived.items():
        short = name.removeprefix(NS)
        own = short if short in tables else short.replace("_wall_hanging_sign", "_hanging_sign").replace("_wall_sign", "_sign")
        if own not in tables:
            fail(f"no loot table for {name}")
        loot["loot_tables"][name] = f"{NS}blocks/{own}"
        odds = loot["flammable"].get(NS + mat)
        if odds and "potted" not in name:
            loot["flammable"][name] = odds
        loot["classes"][name] = over.get("classes") or loot["classes"][NS + shape]
    for name, id in loot["loot_tables"].items():
        if id and id.removeprefix(NS + "blocks/") not in tables:
            fail(f"{name}: loot table {id} is gone")
    write(os.path.join(e, "block_loot.json"), loot)

    for f in EXTRACTED_SAME:
        shutil.copyfile(os.path.join(base, "extracted", f), os.path.join(e, f))
    print(f"{os.path.basename(out)}: {len(blocks['blocks'])} blocks ({len(derived)} derived), {len(ext_items)} items, {len(blocks['state_props'])} rows")


def check_blocks(blocks, derived, tag_dir):
    """The 26.4 tags state some block properties: derived blocks must agree with them."""
    raw = tree(tag_dir)

    def resolve(tag):
        out = set()
        for x in raw[tag]["values"]:
            x = x if isinstance(x, str) else x["id"]
            out |= resolve(x[1:].removeprefix(NS)) if x[0] == "#" else {x}
        return out

    col = {f: i for i, f in enumerate(blocks["state_prop_fields"])}
    for tag, field in (("blocks_motion", "blocks_motion"), ("replaceable", "replaceable")):
        names = resolve(tag)
        for n in derived:
            if n.endswith("_sign"):
                continue  # 26.4 moved signs out of blocks_motion; the engine keeps 1.21.11's rule
            have = {blocks["state_props"][i][col[field]] for i in blocks["blocks"][n]["states"]}
            if have != {n in names}:
                fail(f"{n}: {field} is {have}, #{tag} says {n in names}")
