#!/usr/bin/env python3
"""Builds data/versions/775..779, data/vanilla-26.4.1 and data/via from local checkouts.

The Mojang jars were not available for 26.x, so everything comes from public mirrors:
misode/mcmeta (registries, block states, components, data pack), ViaVersion/ViaBackwards
(protocol ids), PrismarineJS minecraft-data (26.1 cross-check). See data/README.md.

    python3 -I tools/data26/generate.py --mcmeta DIR --via DIR --prismarine DIR [--check-only]

`--mcmeta` holds one folder per version with `summary/` and `data-json/`; `--via` holds the
`viaversion` and `viabackwards` checkouts. The 1.21.11 extractor output it extends is read
from git (`BASE_COMMIT`), because the tree itself only keeps the current reference version.
"""

import argparse
import hashlib
import io
import itertools
import json
import os
import shutil
import struct
import subprocess
import sys
import tarfile
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
DATA = os.path.join(ROOT, "data")
# Last commit whose tree holds data/vanilla-1.21.11 (made by the Java extractor).
BASE_COMMIT = "6e9a6f35"
BASE_DIR = "data/vanilla-1.21.11"
REFERENCE = "vanilla-26.4.1"
NS = "minecraft:"

# protocol, name shown, mcmeta folder, Via identifiers file, Via hop from the previous protocol
VERSIONS = [
    (775, "26.1.2", "26.1.2", "26.1", "1.21.11to26.1"),
    (776, "26.2", "26.2", "26.2", "26.1to26.2"),
    (777, "26.3", "26.3", "26.3", "26.2to26.3"),
    (778, "26.4", "26.4", "26.4", "26.3to26.4"),
    (779, "26.4.1", "26.4.1", "26.4", None),
]

# Registries sent in the configuration phase. 775 is the list a real 26.1 server sent
# (PrismarineJS loginPacket.json); the later additions are the ones ViaVersion adds or
# ViaBackwards removes at that hop. The client keys them by name, so order is free.
SYNCED_NEW = {
    776: ["sulfur_cube_archetype"],
    777: ["decorated_pot_pattern", "block_transformer", "worldgen/block_state_provider"],
    778: ["block_sound_set", "dispense_behavior"],
}

# Via identifier list -> registry.
VIA_LISTS = {
    "blocks": "block",
    "items": "item",
    "entities": "entity_type",
    "sounds": "sound_event",
    "particles": "particle_type",
    "blockentities": "block_entity_type",
    "attributes": "attribute",
    "argumenttypes": "command_argument_type",
    "recipe_serializers": "recipe_serializer",
    "data_component_type": "data_component_type",
    "slot_displays": "slot_display",
}
# Via has only the id shifts of these: old names move, new names fill the holes in order.
VIA_SHIFTS = {
    "statistics": "custom_stat",
    "menus": "menu",
    "mob_effects": "mob_effect",
    "potions": "potion",
}
# Built-in registries that did not exist (under that name) in 1.21.11.
NEW_STATIC = {
    "command_suggestion_type",
    "context_float_provider_type",
    "context_int_provider_type",
    "context_key_set",
    "dispense_behavior_type",
    "rule_test_type",
    "worldgen/carver_type",
    "worldgen/feature_type",
    "worldgen/material_condition_type",
    "worldgen/material_rule_type",
}
# Orders read from Via's Java code instead of its mapping files.
FIXED = {
    # CommandRewriter in Protocol26_3To26_4
    "command_suggestion_type": ["ask_server", "available_sounds", "summonable_entities", "post_effects", "literal"],
    "fluid": ["empty", "water", "lava"],
}


# --- Via NBT -----------------------------------------------------------------------------


def read_nbt(raw):
    """Uncompressed named NBT root as Python values."""
    pos = 0

    def num(fmt):
        nonlocal pos
        v = struct.unpack_from(fmt, raw, pos)[0]
        pos += struct.calcsize(fmt)
        return v

    def blob(n):
        nonlocal pos
        pos += n
        return raw[pos - n : pos]

    def payload(t):
        if t in (1, 2, 3, 4, 5, 6):
            return num({1: ">b", 2: ">h", 3: ">i", 4: ">q", 5: ">f", 6: ">d"}[t])
        if t == 7:
            return blob(num(">i"))
        if t == 8:
            return blob(num(">H")).decode()
        if t == 9:
            e = num(">b")
            return [payload(e) for _ in range(num(">i"))]
        if t == 10:
            out = {}
            while e := num(">b"):
                key = blob(num(">H")).decode()
                out[key] = payload(e)
            return out
        if t in (11, 12):
            return [num(">i" if t == 11 else ">q") for _ in range(num(">i"))]
        raise ValueError(f"NBT tag {t}")

    root = num(">b")
    blob(num(">H"))
    return payload(root)


def decode_mapping(c):
    """`MappingDataLoader.loadMappings`: old id -> new id (-1 = none)."""
    size, raw, pos = c["size"], c.get("val", b""), 0
    if c["id"] == 3:
        return list(range(size))

    def varint():
        nonlocal pos
        out = shift = 0
        while True:
            b = raw[pos]
            pos += 1
            out |= (b & 127) << shift
            shift += 7
            if b < 128:
                return out

    def zigzag():
        v = varint()
        return (v >> 1) ^ -(v & 1)

    if c["id"] == 0:
        return list(itertools.accumulate(zigzag() for _ in range(size)))
    pairs, at, to = [], -1, 0
    while pos < len(raw):
        at += 1 + varint()
        to += zigzag()
        pairs.append((at, to))
    out = list(range(size)) if c["id"] == 1 or "nofill" not in c else [-1] * size
    if c["id"] == 1:
        for i, (a, t) in enumerate(pairs):
            end = pairs[i + 1][0] if i + 1 < len(pairs) else size
            out[a:end] = range(t, t + end - a)
    else:
        for a, t in pairs:
            out[a] = t
    return out


class Via:
    def __init__(self, base):
        self.vv = os.path.join(base, "viaversion/common/src/main/resources/assets/viaversion/data")
        self.vb = os.path.join(base, "viabackwards/common/src/main/resources/assets/viabackwards/data")
        self.table = self.load("identifier-table.nbt")

    def load(self, name):
        with open(os.path.join(self.vv, name), "rb") as f:
            return read_nbt(f.read())

    def identifiers(self, name):
        ids = self.load(f"identifiers-{name}.nbt")
        return {reg: [self.table[k][g] for g in decode_mapping(ids[k])] for k, reg in VIA_LISTS.items()}


# --- helpers -----------------------------------------------------------------------------


def read(path):
    with open(path, encoding="utf-8") as f:
        return json.load(f)


def write(path, value, pretty=False):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        if pretty:
            json.dump(value, f, ensure_ascii=False, indent=1)
            f.write("\n")
        else:
            json.dump(value, f, ensure_ascii=False, separators=(",", ":"))


def sort_keys(v):
    if isinstance(v, dict):
        return {k: sort_keys(v[k]) for k in sorted(v)}
    if isinstance(v, list):
        return [sort_keys(x) for x in v]
    return v


def tree(folder):
    """`{path without .json: JSON}` of a data pack folder, sorted by path."""
    out = {}
    for d, _, files in os.walk(folder):
        for f in files:
            if f.endswith(".json"):
                p = os.path.join(d, f)
                out[os.path.relpath(p, folder)[:-5].replace(os.sep, "/")] = read(p)
    return {k: out[k] for k in sorted(out)}


def fail(msg):
    sys.exit(f"error: {msg}")


def order_of(report, reg):
    """Entry names (without namespace) of a registries.json registry in id order."""
    e = report[NS + reg]["entries"]
    return [n.removeprefix(NS) for n in sorted(e, key=lambda n: e[n]["protocol_id"])]


# --- versions/<protocol> -----------------------------------------------------------------


def blocks_report(names, summary):
    """The vanilla blocks report: states are the product of the properties, last fastest."""
    out, sid = {}, 0
    for name in names:
        props, default = summary[name]
        keys = sorted(props)
        states = []
        for values in itertools.product(*(props[k] for k in keys)):
            p = dict(zip(keys, values))
            s = {}
            if p == default:
                s["default"] = True
            s["id"] = sid
            if p:
                s["properties"] = p
            states.append(s)
            sid += 1
        b = {"properties": {k: props[k] for k in keys}} if keys else {}
        out[NS + name] = {**b, "states": states}
    return dict(sorted(out.items()))


def static_orders(prev, mc_names, via_ids, hop, notes):
    """Entry order of every built-in registry, from the previous version's orders."""
    out = {}
    for reg in sorted(set(prev) | (NEW_STATIC & set(mc_names))):
        if reg not in mc_names and reg not in via_ids:
            continue  # gone (block_type, rule_test, ...)
        have = set(mc_names.get(reg, via_ids.get(reg, [])))
        shift = next((k for k, r in VIA_SHIFTS.items() if r == reg), None)
        if reg in via_ids:
            order = via_ids[reg]
        elif set(prev.get(reg, [])) == have:
            order = prev[reg]
        elif reg in FIXED and set(FIXED[reg]) == have:
            order = FIXED[reg]
        elif shift and hop and shift in hop:
            ids = decode_mapping(hop[shift])
            order = [None] * hop[shift]["mappedSize"]
            for old, name in enumerate(prev[reg]):
                order[ids[old]] = name
            fresh = iter(sorted(have - set(prev[reg])))
            order = [n if n is not None else next(fresh) for n in order]
        else:
            # Not on the wire as an id (or only in tags no client reads): old order, new last.
            old = prev.get(reg, [])
            order = [n for n in old if n in have] + sorted(have - set(old))
            notes.append(reg)
        if set(order) != have or len(order) != len(have):
            fail(f"{reg}: {sorted(set(order) ^ have)}")
        out[reg] = order
    return out


def check_states(old, new, mapping, changed):
    """Every state Via maps must be the same block and properties; returns the exceptions."""

    def table(report):
        out = {}
        for n, b in report.items():
            for s in b["states"]:
                out[s["id"]] = (n, s.get("properties", {}))
        return out

    a, b, odd = table(old), table(new), []
    if len(mapping) != len(a):
        fail(f"blockstate map has {len(mapping)} entries for {len(a)} states")
    for i, m in enumerate(mapping):
        if a[i][0] != b[m][0]:
            fail(f"state {a[i]} maps to {b[m]}")
        if a[i][1] != b[m][1]:
            odd.append((a[i], b[m]))
    if {n for (n, _), _ in odd} - changed:
        fail(f"unexpected property changes: {odd[:4]}")
    return len(odd)


def build_versions(args, via, out_dir):
    prev_report = read(os.path.join(DATA, "versions/774/registries.json"))
    prev = {r.removeprefix(NS): order_of(prev_report, r.removeprefix(NS)) for r in prev_report}
    prev_blocks = read(os.path.join(DATA, "versions/774/blocks.json"))
    synced = [r.removeprefix(NS) for r in read(os.path.join(DATA, "versions/774/version.json"))["synced_registries"]]
    login = read(os.path.join(args.prismarine, "data/pc/26.1/loginPacket.json"))
    synced = [r.removeprefix(NS) for r in login["dimensionCodec"]] or synced
    result = {}
    for proto, shown, folder, ident, hop_name in VERSIONS:
        src = os.path.join(args.mcmeta, folder)
        info = read(os.path.join(src, "summary/version.json"))
        if info["protocol_version"] != proto:
            fail(f"{folder} is protocol {info['protocol_version']}, not {proto}")
        summary = read(os.path.join(src, "summary/blocks/data.json"))
        mc = read(os.path.join(src, "summary/registries/data.json"))
        pack = os.path.join(src, "data-json/data/minecraft")
        hop = via.load(f"mappings-{hop_name}.nbt") if hop_name else None
        via_ids = via.identifiers(ident)
        notes = []
        synced = synced + SYNCED_NEW.get(proto, [])
        static = static_orders({k: v for k, v in prev.items() if k not in synced}, mc, via_ids, hop, notes)

        blocks = blocks_report(static["block"], summary)
        if hop:
            n = sum(len(b["states"]) for b in blocks.values())
            if n != hop["blockstates"]["mappedSize"]:
                fail(f"{proto}: {n} states, Via has {hop['blockstates']['mappedSize']}")
            odd = check_states(
                prev_blocks, blocks, decode_mapping(hop["blockstates"]), {NS + "jukebox"}
            )
            for key, reg in (("blocks", "block"), ("items", "item"), ("entities", "entity_type"), ("sounds", "sound_event")):
                if key in hop:
                    for old, new in enumerate(decode_mapping(hop[key])):
                        if new >= 0 and prev[reg][old] != static[reg][new]:
                            print(f"  note {proto}: Via maps {reg} {prev[reg][old]} -> {static[reg][new]}")
            print(f"{proto}: {n} states match Via, {odd} gained a property")

        registries = {}
        for reg, order in static.items():
            old = prev_report.get(NS + reg, {})
            registries[NS + reg] = {
                **({"default": old["default"]} if "default" in old else {}),
                "entries": {NS + n: {"protocol_id": i} for i, n in sorted(enumerate(order), key=lambda x: x[1])},
            }
        comps = read(os.path.join(src, "summary/item_components/data.json"))
        items = {NS + n: {"components": comps[n]} for n in sorted(comps)}
        reg_data = {}
        for reg in synced:
            entries = tree(os.path.join(pack, reg))
            if not entries and reg != "test_instance":
                fail(f"{proto}: no entries for {reg}")
            reg_data[NS + reg] = {NS + k: sort_keys(v) for k, v in entries.items()}
        tags = {}
        for path, v in tree(os.path.join(pack, "tags")).items():
            reg = "/".join(path.split("/")[: 2 if path.startswith("worldgen/") else 1])
            tags.setdefault(NS + reg, {})[NS + path[len(reg) + 1 :]] = v
        version = {
            "minecraft_version": shown,
            "protocol": proto,
            "data_version": info["data_version"],
            "server_jar_sha1": None,
            "source": "misode/mcmeta + ViaVersion ids (tools/data26/generate.py)",
            "reports": ["blocks.json", "registries.json", "items.json"],
            "synced_registries": [NS + r for r in synced],
            "inferred_id_order": [NS + r for r in sorted(notes)],
        }
        d = os.path.join(out_dir, "versions", str(proto))
        write(os.path.join(d, "version.json"), version, pretty=True)
        write(os.path.join(d, "blocks.json"), blocks)
        write(os.path.join(d, "registries.json"), registries)
        write(os.path.join(d, "items.json"), items)
        write(os.path.join(d, "synced_registries.json"), reg_data)
        write(os.path.join(d, "tags.json"), tags)
        result[proto] = {"blocks": blocks, "static": static, "items": items, "synced": reg_data}
        prev, prev_blocks = static, blocks
    return result


def selftest(args, via):
    """Rebuilds 774 with the same method and compares it with the vanilla reports."""
    real = read(os.path.join(DATA, "versions/774/registries.json"))
    ids = via.identifiers("1.21.11")
    for reg, order in ids.items():
        if order != order_of(real, reg):
            fail(f"774 {reg}: Via order differs from the vanilla report")
    src = os.path.join(args.mcmeta, "1.21.11/summary")
    blocks = blocks_report(ids["block"], read(os.path.join(src, "blocks/data.json")))
    want = read(os.path.join(DATA, "versions/774/blocks.json"))
    for b in want.values():
        b.pop("definition", None)
    if sort_keys(blocks) != sort_keys(want):
        fail("774 block states differ from the vanilla report")
    prev_report = read(os.path.join(DATA, "versions/773/registries.json"))
    prev = {r.removeprefix(NS): order_of(prev_report, r.removeprefix(NS)) for r in prev_report}
    notes = []
    mc = {r.removeprefix(NS): order_of(real, r.removeprefix(NS)) for r in real}
    got = static_orders(prev, mc, ids, via.load("mappings-1.21.9to1.21.11.nbt"), notes)
    wrong = [r for r in got if got[r] != mc[r]]
    if set(wrong) - set(notes):
        fail(f"773 -> 774 orders differ: {wrong}")
    comps = read(os.path.join(src, "item_components/data.json"))
    if {NS + k: {"components": v} for k, v in comps.items()} != read(os.path.join(DATA, "versions/774/items.json")):
        fail("774 item components differ")
    print(
        f"774 rebuilt: {len(ids)} Via registries and {sum(len(b['states']) for b in want.values())} states identical; "
        f"{len(got) - len(notes)} registries exact, inferred {notes} (wrong: {wrong})"
    )
    # 26.1 against PrismarineJS (generated from the 26.1 jar).
    pc = os.path.join(args.prismarine, "data/pc/26.1")
    v = via.identifiers("26.1")
    summary = read(os.path.join(args.mcmeta, "26.1.2/summary/blocks/data.json"))
    report = blocks_report(v["block"], summary)
    for b in read(os.path.join(pc, "blocks.json")):
        r = report[NS + b["name"]]["states"]
        d = next(s["id"] for s in r if s.get("default"))
        if (r[0]["id"], r[-1]["id"], d) != (b["minStateId"], b["maxStateId"], b["defaultState"]):
            fail(f"26.1 {b['name']}: states differ from PrismarineJS")
        if v["block"].index(b["name"]) != b["id"]:
            fail(f"26.1 {b['name']}: block id")
    for file, reg in (("items", "item"), ("entities", "entity_type"), ("particles", "particle_type")):
        bad = [x["name"] for x in read(os.path.join(pc, file + ".json")) if v[reg].index(x["name"]) != x["id"]]
        if bad:
            fail(f"26.1 {reg} ids differ from PrismarineJS: {bad[:5]}")
    print("775 blocks, states, items, entities and particles match PrismarineJS 26.1")


# --- via/ --------------------------------------------------------------------------------


def copy_via(args, via, out_dir):
    """Adds the 26.x hops byte-exact and records them in the manifest."""
    manifest = read(os.path.join(DATA, "via/manifest.json"))
    vv = ["identifier-table.nbt"]
    vb = ["translation-mappings.json"]
    for _, _, _, ident, hop in VERSIONS:
        if hop:
            a, b = hop.split("to")
            vv += [f"mappings-{hop}.nbt", f"identifiers-{ident}.nbt"]
            vb.append(f"mappings-{b}to{a}.nbt")
    vv += [
        "sound-variant-registries-26.1.nbt",
        "block-transformer-registry-26.3.nbt",
        "block-sound-set-registry-26.4.nbt",
        "dispense-behavior-registry-26.4.nbt",
    ]
    for side, src, names in (("viaversion", via.vv, vv), ("viabackwards", via.vb, vb)):
        repo = os.path.join(args.via, side)
        commit = subprocess.run(["git", "-C", repo, "rev-parse", "HEAD"], capture_output=True, text=True, check=True)
        entry = manifest[side]
        entry["commit_26"] = commit.stdout.strip()
        for n in names:
            with open(os.path.join(src, n), "rb") as f:
                raw = f.read()
            dst = os.path.join(out_dir, "via", side, n)
            os.makedirs(os.path.dirname(dst), exist_ok=True)
            with open(dst, "wb") as f:
                f.write(raw)
            entry["files"][n] = {"size": len(raw), "sha1": hashlib.sha1(raw).hexdigest(), "from": "commit_26"}
        entry["files"] = dict(sorted(entry["files"].items()))
    write(os.path.join(out_dir, "via/manifest.json"), manifest, pretty=True)


# --- main --------------------------------------------------------------------------------


def base_tree():
    raw = subprocess.run(["git", "-C", ROOT, "archive", BASE_COMMIT, BASE_DIR], capture_output=True, check=True).stdout
    tmp = tempfile.mkdtemp(prefix="meteus-base-")
    with tarfile.open(fileobj=io.BytesIO(raw)) as t:
        t.extractall(tmp, filter="data")
    return tmp


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--mcmeta", required=True)
    p.add_argument("--via", required=True)
    p.add_argument("--prismarine", required=True)
    p.add_argument("--out", default=DATA)
    p.add_argument("--check-only", action="store_true", help="only run the 774/26.1 checks")
    args = p.parse_args()
    via = Via(args.via)
    selftest(args, via)
    if args.check_only:
        return
    versions = build_versions(args, via, args.out)
    copy_via(args, via, args.out)
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    try:
        import reference
    except ImportError:
        return
    tmp = base_tree()
    try:
        reference.build(args, versions, os.path.join(tmp, BASE_DIR), os.path.join(args.out, REFERENCE))
    finally:
        shutil.rmtree(tmp)


if __name__ == "__main__":
    main()
