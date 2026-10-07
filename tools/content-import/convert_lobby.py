"""Main lobby content (lobby2) from the old tree: spawn, DeluxeHub settings, NPCs and holograms.

NPC names and holograms come from the old tree's translated (Korean) Citizens and DecentHolograms
files; what each NPC does follows the original 1.8 pack, mapped onto this network (see ACTIONS).
Writes content/lobby/lobby.json.

Usage: python tools/content-import/convert_lobby.py [--old-root PATH]
"""
from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from inventory import read_yaml  # noqa: E402
from legacy import to_minimessage  # noqa: E402

REPO = Path(__file__).resolve().parents[2]

# NPC id -> (action, title). Original pack: 171 bwlobby, 173 swlobby7, 177 tblobby, 183 bblobby,
# 180 tntlobby1 (its command was lost in the old tree), 181 pvplobby, 184 cosmetics, 186 commands.
# 169/205/256/257 sent players to servers this network does not have (skyblock, prison, factions);
# they become the PvP mode entrances (decision 2026-10-07 in docs/DECISIONS.md).
ACTIONS = {
    "171": ({"type": "game", "game": "bedwars"}, "<gradient:#FF5555:#FFAA00><bold>배드워즈</bold></gradient>"),
    "173": ({"type": "game", "game": "skywars"}, "<gradient:#55FFFF:#5555FF><bold>스카이워즈</bold></gradient>"),
    "177": ({"type": "game", "game": "bridge"}, "<gradient:#5555FF:#FF5555><bold>더 브릿지</bold></gradient>"),
    "183": ({"type": "game", "game": "buildbattle"}, "<gradient:#FFFF55:#55FF55><bold>빌드 배틀</bold></gradient>"),
    "180": ({"type": "game", "game": "tntrun"}, "<gradient:#FF5555:#FFFFFF><bold>TNT 런</bold></gradient>"),
    "181": ({"type": "game", "game": "pvp"}, "<gradient:#FFEB84:#FFB908><bold>PvP · 듀얼</bold></gradient>"),
    "205": ({"type": "game", "game": "pvp", "mode": "ffa"}, "<red><bold>FFA</bold></red>"),
    "257": ({"type": "game", "game": "pvp", "mode": "ranked"}, "<gold><bold>랭크 듀얼</bold></gold>"),
    "256": ({"type": "game", "game": "pvp", "mode": "unranked"}, "<yellow><bold>일반 듀얼</bold></yellow>"),
    "169": ({"type": "game", "game": "pvp", "mode": "party"}, "<aqua><bold>파티 대결</bold></aqua>"),
    "184": ({"type": "menu", "menu": "cosmetics"}, "<light_purple><bold>치장</bold></light_purple>"),
    "186": ({"type": "menu", "menu": "help"}, "<green><bold>명령어 안내</bold></green>"),
}
# Information holograms kept as they were; "kk" (a BedWars player count beside the wrong NPC) is
# dropped: every game NPC now shows its own live count.
HOLOGRAMS = ["wel", "sel", "cmd", "cos", "par", "sec"]
SUBTITLES = {"menu": "<gold><< 클릭하여 열기 >></gold>", "game": "<gold><< 클릭하여 입장 >></gold>"}


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    parser = argparse.ArgumentParser()
    parser.add_argument("--old-root", type=Path, default=REPO.parent)
    args = parser.parse_args()
    plugins = args.old_root / "minigame" / "plugins"

    citizens = read_yaml(plugins / "Citizens" / "saves.yml").get("npc") or {}
    npcs = []
    for npc_id, npc in sorted(citizens.items(), key=lambda e: int(e[0])):
        traits = npc.get("traits") or {}
        loc = traits.get("location") or {}
        if loc.get("world") != "lobby2":
            continue
        if str(npc_id) not in ACTIONS:
            raise SystemExit(f"lobby2 NPC {npc_id} has no mapping in ACTIONS")
        action, title = ACTIONS[str(npc_id)]
        skin = traits.get("skintrait") or {}
        entry = {"id": str(npc_id), "x": float(loc["x"]), "y": float(loc["y"]), "z": float(loc["z"]),
                 "yaw": float(loc.get("yaw", 0)), "pitch": 0.0, "title": title,
                 "subtitle": SUBTITLES[action["type"]], "action": action}
        if skin.get("textureRaw") and skin.get("signature"):
            entry["skin"] = {"value": skin["textureRaw"], "signature": skin["signature"]}
        npcs.append(entry)
    missing = set(ACTIONS) - {n["id"] for n in npcs}
    if missing:
        raise SystemExit(f"NPCs in ACTIONS not found in lobby2: {sorted(missing)}")

    holograms = []
    for name in HOLOGRAMS:
        data = read_yaml(plugins / "DecentHolograms" / "holograms" / f"{name}.yml")
        world, x, y, z = data["location"].split(":")
        lines = [line.get("content", "") for page in data.get("pages") or [] for line in page.get("lines") or []]
        converted = [to_minimessage(line).replace("{player}", "<player>") for line in lines]
        holograms.append({"id": name, "x": float(x), "y": float(y), "z": float(z), "lines": converted,
                          "perPlayer": any("<player>" in line for line in converted)})

    lobby = {
        "world": "lobby2",
        # Essentials spawn of the original pack.
        "spawn": {"x": 0.37, "y": 64.0, "z": 0.5, "yaw": 181.2, "pitch": 0.0},
        "voidY": 30.0,
        # DeluxeHub values of the original pack.
        "launchpad": {"power": 4.0, "powerY": 2.0, "top": "LIGHT_WEIGHTED_PRESSURE_PLATE", "bottom": "QUARTZ_BLOCK"},
        "doubleJump": {"power": 1.0, "powerY": 0.9, "cooldownSeconds": 3},
        "hiderCooldownSeconds": 3,
        "firstJoinFirework": True,
        "npcs": npcs,
        "holograms": holograms,
    }
    out = REPO / "content" / "lobby" / "lobby.json"
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps(lobby, ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="\n")
    print(f"{out.relative_to(REPO)}: {len(npcs)} NPCs, {len(holograms)} holograms")


if __name__ == "__main__":
    main()
