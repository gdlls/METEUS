"""ajTNTRun 1.3.3 (original pack) -> content/tntrun.

Writes tntrun.json (config.yml: minimum players, lobby / plate / end seconds, block fall delay, air
time, sounds, allowed commands; arenas.yml mainlobby), arenas/<id>.json (arenas.yml: map, box, start
point, waiting point, player limit) and lobby.json (tntlobby1 NPCs and the wins hologram).

Usage: python tools/content-import/convert_tntrun.py [--zip PATH]
"""
from __future__ import annotations

import argparse
import io
import json
import sys
import zipfile
from pathlib import Path

import yaml

REPO = Path(__file__).resolve().parents[2]
OUT = REPO / "content" / "tntrun"
SRC = "plugins/ajTNTRun/"
NAMES = {"tnt": "TNT 런 1", "tnt2": "TNT 런 2", "tnt1": "TNT 런 3"}

# tntlobby1 NPCs (Citizens ids): 216 opened the DeluxeMenus arena list "kk", 234 went back to the lobby,
# 242 started ajParkour's "tnt1" area. The old tree saved the names in cp949 (garbled): written here.
JOIN = r"<gold>\<\< </gold><yellow><bold>클릭하여 입장</bold></yellow><gold> >></gold>"
BACK = r"<gold>\<\< </gold><yellow><bold>뒤로 가기</bold></yellow><gold> >></gold>"
LOBBY_NPCS = {
    "216": ({"type": "play"}, "<red><bold>TNT 런</bold></red>", JOIN),
    "234": ({"type": "lobby"}, "<aqua><bold>메인 로비</bold></aqua>", BACK),
    "242": ({"type": "parkour", "area": "tnt1"}, "<gold><bold>무한 파쿠르</bold></gold>", JOIN),
}
LOBBY_BOARDS = {"tr": ("tntrun:wins", "<aqua><bold>최다 승리</bold></aqua>")}


class Loader(yaml.SafeLoader):
    pass


# arenas.yml stores Bukkit locations as "==: org.bukkit.Location" maps.
Loader.add_constructor("tag:yaml.org,2002:map", Loader.construct_mapping)


def loc(d: dict) -> dict:
    return {"x": round(float(d["x"]), 3), "y": round(float(d["y"]), 3), "z": round(float(d["z"]), 3),
            "yaw": round(float(d.get("yaw", 0)), 1), "pitch": round(float(d.get("pitch", 0)), 1)}


def write_lobby(plugins: Path) -> None:
    from inventory import read_yaml
    citizens = read_yaml(plugins / "Citizens" / "saves.yml").get("npc") or {}
    npcs = []
    for npc_id, npc in sorted(citizens.items(), key=lambda e: int(e[0])):
        traits = npc.get("traits") or {}
        location = traits.get("location") or {}
        if location.get("world") != "tntlobby1":
            continue
        if str(npc_id) not in LOBBY_NPCS:
            raise SystemExit(f"tntlobby1 NPC {npc_id} has no mapping in LOBBY_NPCS")
        action, title, subtitle = LOBBY_NPCS[str(npc_id)]
        skin = traits.get("skintrait") or {}
        entry = {"id": str(npc_id), "x": float(location["x"]), "y": float(location["y"]), "z": float(location["z"]),
                 "yaw": float(location.get("yaw", 0)), "title": title, "subtitle": subtitle, "action": action}
        if skin.get("textureRaw") and skin.get("signature"):
            entry["skin"] = {"value": skin["textureRaw"], "signature": skin["signature"]}
        npcs.append(entry)
    boards = []
    for holo, (board, title) in LOBBY_BOARDS.items():
        data = read_yaml(plugins / "DecentHolograms" / "holograms" / f"{holo}.yml")
        world, x, y, z = data["location"].split(":")
        boards.append({"id": holo, "board": board, "x": float(x), "y": float(y), "z": float(z), "title": title})
    (OUT / "lobby.json").write_text(json.dumps({"world": "tntlobby1", "npcs": npcs, "boards": boards}, ensure_ascii=False, indent=2) + "\n",
                                    encoding="utf-8", newline="\n")


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--zip", default=str(REPO.parent / "Lobby And Minigames.zip"))
    args = parser.parse_args()
    (OUT / "arenas").mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(args.zip) as z:
        def load(name):
            return yaml.load(io.TextIOWrapper(z.open(SRC + name), encoding="utf-8"), Loader=Loader)

        cfg = load("config.yml")
        arenas = load("arenas.yml")
    main_lobby = arenas["mainlobby"]
    count = 0
    for arena_id, a in arenas["Arenas"].items():
        world = a["startloc"]["world"]
        p1, p2 = a["pos1"], a["pos2"]
        out = {"_source": f"ajTNTRun arenas.yml Arenas.{arena_id}", "id": arena_id, "name": NAMES.get(arena_id, arena_id), "world": world,
               "maxPlayers": a.get("maxplayers", 16), "start": loc(a["startloc"]), "waiting": loc(a.get("lobby") or a["startloc"]),
               "box": [[int(float(p1["x"])), int(float(p1["y"])), int(float(p1["z"]))], [int(float(p2["x"])), int(float(p2["y"])), int(float(p2["z"]))]]}
        (OUT / "arenas" / f"{arena_id}.json").write_text(json.dumps(out, ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="\n")
        count += 1

    def sound(spec: str) -> dict:
        name, pitch = spec.split(";")
        return {"sound": name, "pitch": float(pitch)}

    settings = {"_source": "ajTNTRun 1.3.3 config.yml (original pack)", "lobbyWorld": main_lobby["world"], "lobbySpawn": loc(main_lobby),
                "minPlayers": cfg["min-players"], "lobbyCountdown": cfg["lobby-countdown"], "plateCountdown": cfg["plate-countdown"],
                "endDuration": cfg["end-duration"], "blockFallDelay": cfg["block-fall-delay"], "airEliminateTime": cfg["air-eliminate-time"],
                "blockPvp": cfg["block-pvp"], "countdownSound": sound(cfg["pregame-countdown-sound"]), "startSound": sound(cfg["game-start-sound"]),
                "commandsAllowedInGame": cfg["allowed-commands"] if cfg["block-commands"] else []}
    (OUT / "tntrun.json").write_text(json.dumps(settings, ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="\n")
    write_lobby(REPO.parent / "minigame" / "plugins")
    print(f"wrote content/tntrun: settings, {count} arenas, lobby")


if __name__ == "__main__":
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    main()
