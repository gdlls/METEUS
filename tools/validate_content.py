"""Content validator (S16): every button, NPC and board points at something that exists.

Checks content/*.json against the maps, the network roles, the code that handles each action, the
message bundles and the 1.21.11 registries (items and particles, from the bot runtime's
minecraft-data when it is installed). Errors fail (exit 1); warnings are printed only.

Usage: python tools/validate_content.py
"""
from __future__ import annotations

import base64
import json
import os
import re
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]
CONTENT = REPO / "content"
PLATFORM = REPO / "platform"
errors: list[str] = []
warnings: list[str] = []


def err(msg: str) -> None:
    errors.append(msg)


def warn(msg: str) -> None:
    warnings.append(msg)


def load(rel: str):
    path = CONTENT / rel
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except Exception as e:  # noqa: BLE001
        err(f"{rel}: cannot read ({e})")
        return None


def source(rel: str) -> str:
    return (PLATFORM / rel).read_text(encoding="utf-8")


def cases(java: str, method: str) -> set[str]:
    """String labels of `case "x" ->` inside a method body."""
    start = java.index(method)
    depth, i, body = 0, java.index("{", start), ""
    for i in range(java.index("{", start), len(java)):
        c = java[i]
        depth += c == "{"
        depth -= c == "}"
        if depth == 0:
            body = java[start:i]
            break
    return set(re.findall(r'case "([^"]+)"', body))


def registry(kind: str) -> set[str] | None:
    root = Path(os.environ.get("METEUS_BOT_RUNTIME", Path.home() / "meteus-runtime" / "bot-runtime"))
    path = root / "node_modules" / "minecraft-data" / "minecraft-data" / "data" / "pc" / "1.21.11" / f"{kind}.json"
    if not path.exists():
        return None
    return {e["name"].upper() for e in json.loads(path.read_text(encoding="utf-8"))}


MAPS = {p.stem for p in (CONTENT / "maps").glob("*.slime")}
NETWORK = json.loads((REPO / "deploy" / "network.json").read_text(encoding="utf-8"))
ROLES = {i["role"] for i in NETWORK.get("instances", [])}
RANKS = set(re.findall(r"^\s{4}([A-Z_]+)\(", source("common/src/main/java/kr/meteus/common/rank/Rank.java"), re.M))
# The PvP plugin's kits (its menu order); the network boards pvp:<kit> show their ranked ratings.
_order = re.search(r"DISPLAY_ORDER = List\.of\(([^)]*)\)", source("pvp/src/main/java/com/meteus/kit/KitRegistry.java"), re.S)
KITS = {k.lower() for k in re.findall(r'"([A-Z_]+)"', _order.group(1))} if _order else set()
ITEMS = registry("items")
PARTICLES = registry("particles")
if ITEMS is None:
    warn("minecraft-data not found: item and particle names not checked")
referenced_maps: set[str] = set()


def check_world(where: str, world: str) -> None:
    referenced_maps.add(world)
    if world not in MAPS:
        err(f"{where}: world '{world}' is not in content/maps")


# ---- lobby -------------------------------------------------------------------------------------------
lobby = load("lobby/lobby.json")
if lobby:
    check_world("lobby", lobby["world"])
    game_ids = {m.lower() for m in re.findall(r"^\s{4}([A-Z]+)\(\"", source("lobby/src/main/java/kr/meteus/lobby/Game.java"), re.M)}
    menus = cases(source("lobby/src/main/java/kr/meteus/lobby/MeteusLobby.java"), "case \"menu\"") if "case \"menu\"" in source("lobby/src/main/java/kr/meteus/lobby/MeteusLobby.java") else set()
    menus = menus or set(re.findall(r'case "([a-z]+)" -> menus\.', source("lobby/src/main/java/kr/meteus/lobby/MeteusLobby.java")))
    # Lobby NPC modes the PvP plugin's network bridge maps to its own commands (arrival hints pvp:<mode>).
    pvp_modes = set(re.findall(r'case "pvp:([a-z]+)"', source("pvp/src/main/java/com/meteus/platform/NetworkBridge.java")))
    seen_ids = set()
    for npc in lobby["npcs"]:
        where = f"lobby npc {npc['id']}"
        if npc["id"] in seen_ids:
            err(f"{where}: duplicate id")
        seen_ids.add(npc["id"])
        action = npc.get("action") or {}
        if action.get("type") == "game":
            game = action.get("game")
            if game not in game_ids:
                err(f"{where}: unknown game '{game}'")
            role = {"bridge": "arcade", "buildbattle": "arcade", "tntrun": "arcade"}.get(game, game)
            if role not in ROLES:
                err(f"{where}: no '{role}' server in deploy/network.json")
            mode = action.get("mode")
            if game == "pvp" and mode and mode not in pvp_modes:
                err(f"{where}: PvP does not handle arrival mode '{mode}' (NetworkBridge.onJoin handles {sorted(pvp_modes)})")
        elif action.get("type") == "menu":
            if action.get("menu") not in menus:
                err(f"{where}: lobby has no menu '{action.get('menu')}' (has {sorted(menus)})")
        else:
            err(f"{where}: action without a known type: {action}")
        skin = npc.get("skin")
        if skin:
            try:
                textures = json.loads(base64.b64decode(skin["value"]))
                if "SKIN" not in textures.get("textures", {}):
                    err(f"{where}: skin has no SKIN texture")
            except Exception as e:  # noqa: BLE001
                err(f"{where}: skin value is not base64 JSON ({e})")
    if ITEMS:
        for key in ("top", "bottom"):
            if lobby["launchpad"][key].upper() not in ITEMS:
                err(f"lobby launchpad {key}: unknown block {lobby['launchpad'][key]}")

# ---- pvp ---------------------------------------------------------------------------------------------
pvp = load("pvp/pvp.json")
if pvp:
    check_world("pvp hub", pvp["hubWorld"])
    check_world("pvp ffa", pvp["ffaWorld"])

# ---- bedwars ---------------------------------------------------------------------------------------
BW = CONTENT / "bedwars" / "data"
if BW.is_dir():
    lower = {m.lower(): m for m in MAPS}
    for arena in sorted((BW / "Arenas").glob("*.yml")):
        name = arena.stem
        if name.lower() not in lower:
            err(f"bedwars arena {name}: no map in content/maps")
        else:
            referenced_maps.add(lower[name.lower()])
    import yaml as _yaml
    cfg = _yaml.safe_load((BW / "config.yml").read_text(encoding="utf-8"))
    check_world("bedwars lobby", str(cfg.get("lobbyLoc", "")).split(",")[-1])
    groups = set()
    for arena in (BW / "Arenas").glob("*.yml"):
        groups.add(str((_yaml.safe_load(arena.read_text(encoding="utf-8")) or {}).get("group", "")).lower())
    bw_lobby = load("bedwars/lobby.json")
    if bw_lobby:
        check_world("bedwars lobby.json", bw_lobby["world"])
        for npc in bw_lobby["npcs"]:
            action = npc.get("action") or {}
            if action.get("type") == "group" and action.get("group", "").lower() not in groups:
                err(f"bedwars lobby NPC {npc['id']}: no arena in group {action.get('group')}")
            elif action.get("type") not in ("group", "quests", "lobby"):
                err(f"bedwars lobby NPC {npc['id']}: unknown action {action}")
        board_ids = {b["id"] for b in (load("leaderboards.json") or {}).get("boards", [])}
        for board in bw_lobby["boards"]:
            if board["board"] not in board_ids:
                err(f"bedwars lobby hologram {board['id']}: no leaderboard {board['board']}")
    quests = load("quests.json")
    if quests:
        known_rewards = {"coins", "bedwars_exp"}
        for q in quests["quests"]:
            for r in (q.get("rewards") or {}):
                if r not in known_rewards:
                    err(f"quest {q['id']}: unknown reward {r}")
            if q.get("period") not in ("daily", "weekly", "once", "game"):
                err(f"quest {q['id']}: unknown period {q.get('period')}")
    lang = _yaml.safe_load((BW / "Languages" / "messages_en.yml").read_text(encoding="utf-8"))
    if not isinstance(lang, dict) or len(lang) < 10:
        err("bedwars: language file is empty")

# ---- skywars --------------------------------------------------------------------------------------
SW = CONTENT / "skywars"
if SW.is_dir():
    def check_item(where, it):
        if it and ITEMS and it["type"] not in ITEMS:
            err(f"{where}: unknown item {it['type']}")
    for mp in sorted((SW / "maps").glob("*.json")):
        m = json.loads(mp.read_text(encoding="utf-8"))
        check_world(f"skywars map {m['id']}", m["id"])
        if len(m["teams"]) < 2:
            err(f"skywars map {m['id']}: fewer than two spawns/teams")
        for team in m["teams"]:
            if len(team) != m["teamSize"]:
                err(f"skywars map {m['id']}: a team has {len(team)} spawns for team size {m['teamSize']}")
        if not m["chests"]:
            err(f"skywars map {m['id']}: no chests")
    for lp in sorted((SW / "loot").glob("*.json")):
        for roll in json.loads(lp.read_text(encoding="utf-8"))["rolls"]:
            for it in roll["items"]:
                check_item(f"skywars loot {lp.stem}", it)
    for kp in sorted((SW / "kits").glob("*.json")):
        k = json.loads(kp.read_text(encoding="utf-8"))
        for it in k["armor"] + k["items"]:
            check_item(f"skywars kit {k['id']}", it)
        check_item(f"skywars kit {k['id']} icon", {"type": k["icon"]})
    sw = json.loads((SW / "skywars.json").read_text(encoding="utf-8"))
    check_world("skywars lobby", sw["lobbyWorld"])

# ---- bridge ---------------------------------------------------------------------------------------
BR = CONTENT / "bridge"
if BR.is_dir():
    br_cfg = load("bridge/bridge.json")
    if br_cfg:
        check_world("bridge lobby", br_cfg["lobbyWorld"])
    br_lobby = load("bridge/lobby.json")
    if br_lobby:
        check_world("bridge lobby.json", br_lobby["world"])
    for ap in sorted((BR / "arenas").glob("*.json")):
        a = json.loads(ap.read_text(encoding="utf-8"))
        check_world(f"bridge arena {a['id']}", a["world"])

# ---- tntrun ---------------------------------------------------------------------------------------
TR = CONTENT / "tntrun"
if TR.is_dir():
    tr_cfg = load("tntrun/tntrun.json")
    if tr_cfg:
        check_world("tntrun lobby", tr_cfg["lobbyWorld"])
    tr_lobby = load("tntrun/lobby.json")
    if tr_lobby:
        check_world("tntrun lobby.json", tr_lobby["world"])
    for ap in sorted((TR / "arenas").glob("*.json")):
        a = json.loads(ap.read_text(encoding="utf-8"))
        check_world(f"tntrun arena {a['id']}", a["world"])

# ---- buildbattle ----------------------------------------------------------------------------------
BB = CONTENT / "buildbattle"
if BB.is_dir():
    bb_cfg = load("buildbattle/buildbattle.json")
    if bb_cfg:
        check_world("buildbattle lobby", bb_cfg["lobbyWorld"])
    bb_lobby = load("buildbattle/lobby.json")
    if bb_lobby:
        check_world("buildbattle lobby.json", bb_lobby["world"])
    for ap in sorted((BB / "arenas").glob("*.json")):
        a = json.loads(ap.read_text(encoding="utf-8"))
        check_world(f"buildbattle arena {a['id']}", a["world"])
        if len(a["plots"]) < 2:
            err(f"buildbattle arena {a['id']}: fewer than two plots")
    bb_opts = load("buildbattle/options.json")
    if bb_opts and ITEMS:
        for v in bb_opts.get("votes", []):
            if v["icon"] not in ITEMS:
                err(f"buildbattle vote {v['points']}: unknown item {v['icon']}")
        for b in bb_opts.get("biomes", []):
            if b["icon"] not in ITEMS:
                err(f"buildbattle biome {b['biome']}: unknown icon {b['icon']}")

# ---- parkour -----------------------------------------------------------------------------------------
parkour = load("parkour.json")
course_ids = set()
if parkour:
    for c in parkour["courses"]:
        where = f"parkour {c['id']}"
        if c["id"] in course_ids:
            err(f"{where}: duplicate id")
        course_ids.add(c["id"])
        check_world(where, c["world"])
        if not c["checkpoints"]:
            warn(f"{where}: no checkpoints")
        points = [(c["start"]["x"], c["start"]["y"], c["start"]["z"]), (c["end"]["x"], c["end"]["y"], c["end"]["z"])]
        points += [(p["x"], p["y"], p["z"]) for p in c["checkpoints"]]
        if len(set(points)) != len(points):
            err(f"{where}: two plates share a block")
endless = load("parkour-endless.json")
if endless:
    for area in endless.get("areas", []):
        check_world(f"endless parkour {area['id']}", area["world"])

# ---- cosmetics ---------------------------------------------------------------------------------------
cosmetics = load("cosmetics.json")
if cosmetics:
    types = {t.lower() for t in re.findall(r"^\s{8}([A-Z_]+)\(\"", source("core/src/main/java/kr/meteus/core/cosmetic/Cosmetics.java"), re.M)}
    ids = set()
    for c in cosmetics["cosmetics"]:
        where = f"cosmetic {c['id']}"
        if c["id"] in ids:
            err(f"{where}: duplicate id")
        ids.add(c["id"])
        if c["type"] not in types:
            err(f"{where}: unknown type '{c['type']}'")
        if c["rank"] not in RANKS:
            err(f"{where}: unknown rank '{c['rank']}'")
        if ITEMS and c["icon"] not in ITEMS:
            err(f"{where}: unknown item '{c['icon']}'")
        if PARTICLES and c.get("particle") and c["particle"] not in PARTICLES:
            err(f"{where}: unknown particle '{c['particle']}'")
        if c["type"] == "kill_message" and not all(t in c.get("format", "") for t in ("<killer>", "<victim>")):
            err(f"{where}: kill message format lacks <killer>/<victim>")
        if c["type"] in ("trail", "kill_effect", "death_effect") and not c.get("particle"):
            err(f"{where}: {c['type']} without a particle")
    if "kill_message_default" not in ids:
        err("cosmetics: kill_message_default is missing (the fallback style)")

# ---- leaderboards ------------------------------------------------------------------------------------
boards = load("leaderboards.json")
if boards:
    recorded = set(re.findall(r'"([a-z_]+)"', "".join(p.read_text(encoding="utf-8") for p in PLATFORM.glob("*/src/main/java/**/*.java"))))
    ids = set()
    for b in boards["boards"]:
        where = f"leaderboard {b['id']}"
        if b["id"] in ids:
            err(f"{where}: duplicate id")
        ids.add(b["id"])
        if b["mode"].startswith("pvp:") and b["mode"][4:] not in KITS:
            err(f"{where}: no PvP kit '{b['mode'][4:]}'")
        if b.get("stat") and b["stat"] not in recorded:
            err(f"{where}: no code records the stat '{b['stat']}'")
    for kit in KITS:
        if f"pvp:{kit}" not in ids:
            warn(f"leaderboards: PvP kit '{kit}' has no board")

# ---- message keys ------------------------------------------------------------------------------------
KEY_CALL = re.compile(r'(?:msg|\.get|once|fail)\(\s*"([a-z][a-z0-9_.\-]*)"\s*[,)]')


def bundle(path: Path) -> set[str]:
    keys = set()
    for line in path.read_text(encoding="utf-8").splitlines():
        if "=" in line and not line.lstrip().startswith("#"):
            keys.add(line.split("=", 1)[0].strip())
    return keys


shared = bundle(PLATFORM / "common/src/main/resources/meteus/lang/ko.properties")
core_keys = bundle(PLATFORM / "core/src/main/resources/meteus/lang/core.properties")
for module, own in (("core", core_keys), ("lobby", None), ("pvp", None), ("proxy", None), ("bedwars", None), ("skywars", None), ("bridge", None), ("tntrun", None), ("buildbattle", None)):
    props = list((PLATFORM / module / "src/main/resources/meteus/lang").glob("*.properties"))
    keys = set(shared) | core_keys | set().union(*(bundle(p) for p in props))
    sources = (PLATFORM / module / "src/main/java").rglob("*.java")
    if module == "bedwars":  # upstream code reads YAML with .get("path"); only our packages use the bundle
        root = PLATFORM / module / "src/main/java"
        sources = [f for f in sources if any(part in ("meteus", "sidebar") for part in f.relative_to(root).parts)]
    for java in sources:
        for key in KEY_CALL.findall(java.read_text(encoding="utf-8")):
            if "." in key and key not in keys:
                err(f"{module}: {java.name} uses message '{key}' that no bundle defines")

# ---- maps --------------------------------------------------------------------------------------------
unreferenced = sorted(MAPS - referenced_maps)
if unreferenced:
    warn(f"maps: {len(unreferenced)} of {len(MAPS)} are not used by any content yet (game modules P4/P5 will add their arenas)")

for w in warnings:
    print("WARN ", w)
for e in errors:
    print("ERROR", e)
print(f"content check: {len(errors)} errors, {len(warnings)} warnings")
sys.exit(1 if errors else 0)
