"""ajParkour 2.12.10 (original pack) -> content/parkour-endless.json.

The infinite parkour: areas (positions.yml: box, fall point, player limit), jump distances per
difficulty and the balanced thresholds (jumps.yml), the block palette (blocks.yml, 1.8 names mapped),
rewards (rewards.yml: a message every 10 jumps, the first jump, beating the server record) and the
settings that matter (config.yml: AFK time, jumps shown ahead, jump sound, new-block particle).
Areas whose world is not in content/maps (the old "Lobby"/"pvplobby"/"tntlobby" worlds) are left out.

Usage: python tools/content-import/convert_endless.py [--zip PATH]
"""
from __future__ import annotations

import argparse
import io
import json
import zipfile
from pathlib import Path

import yaml

REPO = Path(__file__).resolve().parents[2]
SRC = "plugins/ajParkour/"
# 1.8 block names of blocks.yml; ":true" = a random colour each block.
BLOCKS = {"MOSSY_COBBLESTONE": ["MOSSY_COBBLESTONE"], "NETHER_BRICK": ["NETHER_BRICKS"], "QUARTZ_BLOCK": ["QUARTZ_BLOCK"],
          "WOOD": ["OAK_PLANKS"], "RED_SANDSTONE": ["RED_SANDSTONE"], "SMOOTH_BRICK": ["STONE_BRICKS"], "BRICK": ["BRICKS"],
          "WOOL:true": [c + "_WOOL" for c in ("WHITE", "ORANGE", "MAGENTA", "LIGHT_BLUE", "YELLOW", "LIME", "PINK", "GRAY", "LIGHT_GRAY", "CYAN",
                                                 "PURPLE", "BLUE", "BROWN", "GREEN", "RED", "BLACK")]}
NAMES = {"lobby": "로비", "tb": "더 브릿지 로비", "tnt1": "TNT 런 로비", "tnt": "TNT 런 로비", "pvp": "PvP 로비"}


def point(text: str) -> dict:
    world, x, y, z, yaw, pitch = text.split(",")
    return {"world": world, "x": int(x), "y": int(y), "z": int(z), "yaw": round(float(yaw), 1), "pitch": round(float(pitch), 1)}


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--zip", default=str(REPO.parent / "Lobby And Minigames.zip"))
    args = parser.parse_args()
    with zipfile.ZipFile(args.zip) as z:
        def load(name):
            return yaml.safe_load(io.TextIOWrapper(z.open(SRC + name), encoding="utf-8"))

        positions, jumps, blocks, rewards, config = (load(n) for n in ("positions.yml", "jumps.yml", "blocks.yml", "rewards.yml", "config.yml"))
    maps = {p.stem for p in (REPO / "content" / "maps").glob("*.slime")}
    areas = []
    for name, a in positions["areas"].items():
        p1, p2, fall = point(a["pos1"]), point(a["pos2"]), point(a["fallpos"])
        if p1["world"] not in maps:
            continue
        areas.append({"id": name, "name": NAMES.get(name, name), "world": p1["world"], "difficulty": a["difficulty"],
                      "max": min(a["max"], 1000), "from": [p1["x"], p1["y"], p1["z"]], "to": [p2["x"], p2["y"], p2["z"]],
                      "fall": {k: fall[k] for k in ("x", "y", "z", "yaw", "pitch")}})
    palette = []
    for b in blocks["blocks"]:
        if b not in BLOCKS:
            raise SystemExit(f"blocks.yml: no 1.21 mapping for {b}")
        palette.append({"id": b.split(":")[0].lower(), "blocks": BLOCKS[b]})
    out = {
        "_source": "ajParkour 2.12.10 positions.yml, jumps.yml, blocks.yml, rewards.yml, config.yml (original pack)",
        "areas": areas,
        "balancedStart": {d: jumps[f"balanced-start-{d}"] for d in ("medium", "hard", "expert")},
        "jumps": {d: [jumps[f"{d}-min"], jumps[f"{d}-max"]] for d in ("easy", "medium", "hard", "expert")},
        "palette": palette,
        "rewardEvery": int(next(iter(rewards["intervals"]))),
        "kickTime": config["kick-time"],
        "jumpsAhead": config["jumps-ahead"],
        "jumpSound": config["jump-sound"].lower().replace("entity_chicken_egg", "entity.chicken.egg"),
        "particle": config["new-block-particle"],
        "particleCount": config["particle-count"],
    }
    path = REPO / "content" / "parkour-endless.json"
    path.write_text(json.dumps(out, ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="\n")
    print(f"wrote {path.relative_to(REPO)}: {len(areas)} areas ({', '.join(a['id'] for a in areas)}), {len(palette)} block types")


if __name__ == "__main__":
    main()
