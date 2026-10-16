"""BedWars content (P4) from the original 1.8 pack, with a golden comparison.

Values come from the original pack (plugins/BedWars1058 in "Lobby And Minigames.zip"): config
numbers, generators, shop, upgrades, sounds, levels, rewards and the 33 arenas. Only legacy material
names change (explicit table below, colour from the old data value). Korean text comes from the
translated language file and shop names of the 1.21 install (minigame/plugins/BedWars1058).

Golden test: after conversion every config is compared with the 1.21 install; a difference that is
not a material name or a translated text is listed. The install's own changes (other generator
numbers in upgrades2.yml, an added trap ...) are reported, not taken: the original is the reference.

Arenas: an arena missing required setup in the original (teams, generators) takes that section from
the install only when it passes the structure check; otherwise it is written disabled and reported.

Writes content/bedwars/data/ (copied into the server's plugins/MeteusBedWars on every start).

Usage: python tools/content-import/convert_bedwars.py [--zip PATH] [--installed DIR]
"""
from __future__ import annotations

import argparse
import copy
import json
import io
import sys
import zipfile
from pathlib import Path

import yaml

REPO = Path(__file__).resolve().parents[2]
OUT = REPO / "content" / "bedwars" / "data"
CONFIGS = ["generators.yml", "shop.yml", "upgrades2.yml", "sounds.yml", "levels.yml", "rewards.yml"]

COLORS = ["WHITE", "ORANGE", "MAGENTA", "LIGHT_BLUE", "YELLOW", "LIME", "PINK", "GRAY", "LIGHT_GRAY", "CYAN", "PURPLE",
          "BLUE", "BROWN", "GREEN", "RED", "BLACK"]
# Legacy name -> modern name. Coloured blocks take the colour from the item's old data value.
COLOURED = {"STAINED_GLASS_PANE": "{}_STAINED_GLASS_PANE", "STAINED_GLASS": "{}_STAINED_GLASS",
            "STAINED_CLAY": "{}_TERRACOTTA", "WOOL": "{}_WOOL", "CARPET": "{}_CARPET"}
RENAMED = {
    "SNOW_BALL": "SNOWBALL", "ENDER_STONE": "END_STONE", "WOOD": "OAK_PLANKS", "LOG": "OAK_LOG",
    "GOLD_SWORD": "GOLDEN_SWORD", "WOOD_SWORD": "WOODEN_SWORD", "WOOD_PICKAXE": "WOODEN_PICKAXE",
    "GOLD_PICKAXE": "GOLDEN_PICKAXE", "WOOD_AXE": "WOODEN_AXE", "GOLD_AXE": "GOLDEN_AXE",
    "BREWING_STAND_ITEM": "BREWING_STAND", "REDSTONE_TORCH_ON": "REDSTONE_TORCH", "WATCH": "CLOCK",
    "EYE_OF_ENDER": "ENDER_EYE", "FIREBALL": "FIRE_CHARGE", "EXP_BOTTLE": "EXPERIENCE_BOTTLE",
    "GOLDEN_APPLE": "GOLDEN_APPLE", "IRON_FENCE": "IRON_BARS", "THIN_GLASS": "GLASS_PANE",
    "BED": "RED_BED", "SKULL_ITEM": "SKELETON_SKULL", "STAINED_GLASS_PANE": "WHITE_STAINED_GLASS_PANE",
    "BOOK_AND_QUILL": "WRITABLE_BOOK", "WEB": "COBWEB", "IRON_DOOR_BLOCK": "IRON_DOOR",
    "WOOD_BUTTON": "OAK_BUTTON", "SULPHUR": "GUNPOWDER", "INK_SACK": "INK_SAC", "RAW_FISH": "COD",
    # BedWars' default for 1.13+ is HORSE_SPAWN_EGG; the Dream Defender is an iron golem.
    "MONSTER_EGG": "IRON_GOLEM_SPAWN_EGG",
}
SOUNDS = {
    "ORB_PICKUP": "ENTITY_EXPERIENCE_ORB_PICKUP", "LEVEL_UP": "ENTITY_PLAYER_LEVELUP", "VILLAGER_NO": "ENTITY_VILLAGER_NO",
    "VILLAGER_YES": "ENTITY_VILLAGER_YES", "ENDERMAN_TELEPORT": "ENTITY_ENDERMAN_TELEPORT",
    "ENDERDRAGON_GROWL": "ENTITY_ENDER_DRAGON_GROWL", "ENDERDRAGON_WINGS": "ENTITY_ENDER_DRAGON_FLAP",
    "AMBIENCE_THUNDER": "ENTITY_LIGHTNING_BOLT_THUNDER", "CHICKEN_EGG_POP": "ENTITY_CHICKEN_EGG", "GHAST_MOAN": "ENTITY_GHAST_AMBIENT",
    "HORSE_ARMOR": "ENTITY_HORSE_ARMOR", "SLIME_ATTACK": "ENTITY_SLIME_ATTACK", "SLIME_WALK": "ENTITY_SLIME_SQUISH",
    "NOTE_PLING": "BLOCK_NOTE_BLOCK_PLING", "NOTE_STICKS": "BLOCK_NOTE_BLOCK_HAT", "CLICK": "UI_BUTTON_CLICK",
    "ITEM_PICKUP": "ENTITY_ITEM_PICKUP", "FIZZ": "BLOCK_FIRE_EXTINGUISH", "EXPLODE": "ENTITY_GENERIC_EXPLODE",
}
ENCHANTS = {"DAMAGE_ALL": "SHARPNESS", "ARROW_DAMAGE": "POWER", "ARROW_KNOCKBACK": "PUNCH", "ARROW_INFINITE": "INFINITY",
            "ARROW_FIRE": "FLAME", "DIG_SPEED": "EFFICIENCY", "DURABILITY": "UNBREAKING", "PROTECTION_ENVIRONMENTAL": "PROTECTION",
            "PROTECTION_FALL": "FEATHER_FALLING", "KNOCKBACK": "KNOCKBACK"}
EFFECTS = {"FAST_DIGGING": "HASTE", "SLOW": "SLOWNESS", "SLOW_DIGGING": "MINING_FATIGUE", "INCREASE_DAMAGE": "STRENGTH",
           "DAMAGE_RESISTANCE": "RESISTANCE", "JUMP": "JUMP_BOOST", "HEAL": "INSTANT_HEALTH", "HARM": "INSTANT_DAMAGE",
           "CONFUSION": "NAUSEA"}
renames: dict[tuple[str, str], int] = {}
FIXES: list[str] = []


def rename_words(text: str, table: dict) -> str:
    """Renames the legacy words of an action string ("enchant-item: DAMAGE_ALL,1,sword", "DIG_SPEED 2,DAMAGE_ALL 1")."""
    import re

    def swap(m):
        word = m.group(0)
        new = table.get(word, word)
        if new != word:
            renames[(word, new)] = renames.get((word, new), 0) + 1
        return new
    return re.sub(r"[A-Z][A-Z_]+", swap, text)


def modern(name: str, data) -> str:
    if name in COLOURED:
        try:
            colour = COLORS[int(data or 0)]
        except (ValueError, IndexError):
            colour = "WHITE"
        new = COLOURED[name].format(colour)
    else:
        new = RENAMED.get(name, name)
    if new != name:
        renames[(name, new)] = renames.get((name, new), 0) + 1
    return new


def convert(node):
    """Rewrites every `material:` (and its sibling `data:`) and `display-item` style dicts in place."""
    if isinstance(node, dict):
        if isinstance(node.get("material"), str):
            node["material"] = modern(node["material"], node.get("data"))
            if node["material"] != "PLAYER_HEAD" and "data" in node and node["material"] not in ("POTION", "SPLASH_POTION"):
                node["data"] = 0
        if isinstance(node.get("sound"), str):
            node["sound"] = rename_words(node["sound"], SOUNDS)
        if isinstance(node.get("potion"), str):
            node["potion"] = rename_words(node["potion"], EFFECTS)
        if isinstance(node.get("enchants"), str):
            node["enchants"] = rename_words(node["enchants"], ENCHANTS)
        if isinstance(node.get("receive"), list):
            # Original-pack bug: BedWars reads the delay as a whole number of seconds, so "iron,0.25,..."
            # was rejected and the iron forge tiers never changed anything. The smallest valid delay is 1.
            import re as _re
            fixed = []
            for v in node["receive"]:
                if isinstance(v, str):
                    m = _re.match(r"(generator-edit:\s*\w+),(\d*\.\d+),(.*)", v)
                    if m:
                        new_v = f"{m.group(1)},{max(1, round(float(m.group(2))))},{m.group(3)}"
                        FIXES.append(f"{v!r} -> {new_v!r} (fraction delay was rejected; forge tier did nothing)")
                        v = new_v
                fixed.append(v)
            node["receive"] = fixed
        for key in ("receive", "potion-effects", "effects"):
            if isinstance(node.get(key), list):
                node[key] = [rename_words(rename_words(v, ENCHANTS), EFFECTS) if isinstance(v, str) else v for v in node[key]]
        for key, value in list(node.items()):
            if key == "potion" and isinstance(value, dict):
                pass
            if isinstance(value, str) and key in ("effect", "type") and value in EFFECTS:
                node[key] = rename_words(value, EFFECTS)
        for value in node.values():
            convert(value)
    elif isinstance(node, list):
        for value in node:
            convert(value)
    return node


def overlay_text(base, translated, path=""):
    """Takes `name`/`lore`/`display-name` strings from the translated install where the path matches."""
    if isinstance(base, dict) and isinstance(translated, dict):
        for key, value in base.items():
            if key not in translated:
                continue
            if key in ("name", "lore", "display-name") and type(value) is type(translated[key]):
                base[key] = translated[key]
            else:
                overlay_text(value, translated[key], f"{path}.{key}")


def differences(a, b, path=""):
    out = []
    if isinstance(a, dict) and isinstance(b, dict):
        for k in sorted(set(a) | set(b), key=str):
            if k not in a:
                out.append(f"{path}.{k}: only in the install")
            elif k not in b:
                out.append(f"{path}.{k}: only in the original")
            else:
                out += differences(a[k], b[k], f"{path}.{k}")
    elif isinstance(a, list) and isinstance(b, list) and len(a) == len(b):
        for i, (x, y) in enumerate(zip(a, b)):
            out += differences(x, y, f"{path}[{i}]")
    elif a != b:
        out.append(f"{path}: original {a!r} / install {b!r}")
    return out


def arena_ok(arena: dict) -> list[str]:
    problems = []
    teams = arena.get("Team") or {}
    if len(teams) < 2:
        problems.append("fewer than two teams")
    for name, team in teams.items():
        for key in ("Spawn", "Bed", "Shop", "Upgrade", "Iron", "Gold"):
            if not team.get(key):
                problems.append(f"team {name} has no {key}")
    gen = arena.get("generator") or {}
    if not gen.get("Diamond") or not gen.get("Emerald"):
        problems.append("no diamond/emerald generators")
    spots = [str(gen.get("Diamond")), str(gen.get("Emerald"))] + [str(t.get("Spawn")) for t in teams.values()]
    if gen.get("Diamond") and len(set(spots)) < len(spots):
        problems.append("generators and spawns share coordinates (placeholder setup)")
    if gen.get("Diamond") and str(arena.get("waiting", {}).get("Loc")) in [str(x) for x in gen.get("Diamond", [])]:
        problems.append("a diamond generator sits on the waiting spot (placeholder setup)")
    if not arena.get("waiting", {}).get("Loc"):
        problems.append("no waiting location")
    return problems


# bwlobby NPCs (Citizens ids in the old tree) -> what they do here. 187-191 opened a DeluxeMenus map
# menu per arena group ("bwmenu <group>"), 87 the Quests addon, 231 went back to the main lobby.
LOBBY_NPCS = {
    "189": ({"type": "group", "group": "Solo"}, "<yellow><bold>솔로</bold></yellow>"),
    "187": ({"type": "group", "group": "Doubles"}, "<yellow><bold>듀오</bold></yellow>"),
    "191": ({"type": "group", "group": "3v3v3v3"}, "<yellow><bold>3v3v3v3</bold></yellow>"),
    "190": ({"type": "group", "group": "4v4v4v4"}, "<yellow><bold>4v4v4v4</bold></yellow>"),
    "188": ({"type": "group", "group": "1v1"}, "<yellow><bold>1v1</bold></yellow>"),
    "87": ({"type": "quests"}, "<gold><bold>퀘스트 & 도전</bold></gold>"),
    "231": ({"type": "lobby"}, "<aqua><bold>메인 로비</bold></aqua>"),
}
# bwlobby DecentHolograms showing ajLeaderboards tops -> the network's boards ("1" was a stray line).
LOBBY_BOARDS = {"bww": "bedwars:wins", "bwf": "bedwars:final_kills", "bwb": "bedwars:beds_destroyed"}


def write_lobby(plugins: Path) -> None:
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    from inventory import read_yaml
    from legacy import to_minimessage
    citizens = read_yaml(plugins / "Citizens" / "saves.yml").get("npc") or {}
    npcs = []
    for npc_id, npc in sorted(citizens.items(), key=lambda e: int(e[0])):
        traits = npc.get("traits") or {}
        loc = traits.get("location") or {}
        if loc.get("world") != "bwlobby":
            continue
        if str(npc_id) not in LOBBY_NPCS:
            raise SystemExit(f"bwlobby NPC {npc_id} has no mapping in LOBBY_NPCS")
        action, title = LOBBY_NPCS[str(npc_id)]
        skin = traits.get("skintrait") or {}
        entry = {"id": str(npc_id), "x": float(loc["x"]), "y": float(loc["y"]), "z": float(loc["z"]), "yaw": float(loc.get("yaw", 0)),
                 "title": title, "subtitle": to_minimessage(npc.get("name", "")), "action": action}
        if skin.get("textureRaw") and skin.get("signature"):
            entry["skin"] = {"value": skin["textureRaw"], "signature": skin["signature"]}
        npcs.append(entry)
    boards = []
    for holo, board in LOBBY_BOARDS.items():
        data = read_yaml(plugins / "DecentHolograms" / "holograms" / f"{holo}.yml")
        world, x, y, z = data["location"].split(":")
        first = [line.get("content", "") for page in data.get("pages") or [] for line in page.get("lines") or []][0]
        boards.append({"id": holo, "board": board, "x": float(x), "y": float(y), "z": float(z), "title": to_minimessage(first)})
    (OUT.parent / "lobby.json").write_text(json.dumps({"world": "bwlobby", "npcs": npcs, "boards": boards}, ensure_ascii=False, indent=2) + "\n",
                                          encoding="utf-8", newline="\n")
    print(f"wrote content/bedwars/lobby.json: {len(npcs)} NPCs, {len(boards)} leaderboard holograms")


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--zip", default=str(REPO.parent / "Lobby And Minigames.zip"))
    parser.add_argument("--installed", default=str(REPO.parent / "minigame" / "plugins" / "BedWars1058"))
    args = parser.parse_args()
    installed = Path(args.installed)
    OUT.mkdir(parents=True, exist_ok=True)
    import shutil
    shutil.rmtree(OUT / "Arenas", ignore_errors=True)
    (OUT / "Arenas").mkdir(exist_ok=True)
    (OUT / "Languages").mkdir(exist_ok=True)
    report: list[str] = []
    with zipfile.ZipFile(args.zip) as z:
        def original(name: str):
            return yaml.safe_load(io.TextIOWrapper(z.open(f"plugins/BedWars1058/{name}"), encoding="utf-8"))

        for name in CONFIGS:
            data = convert(original(name))
            installed_data = yaml.safe_load((installed / name).read_text(encoding="utf-8"))
            overlay_text(data, installed_data)
            # The install kept 1.8 names (Bukkit renamed them at runtime): compare names in the same form.
            counted = dict(renames)
            installed_data = convert(installed_data)
            renames.clear()
            renames.update(counted)
            diff = differences(data, installed_data)
            report += [f"{name}{d}" for d in diff]
            (OUT / name).write_text(yaml.safe_dump(data, allow_unicode=True, sort_keys=False, width=200), encoding="utf-8")

        # config.yml: the original numbers with this network's server settings.
        config = convert(original("config.yml"))
        config.update({
            "serverType": "MULTIARENA", "language": "en", "lobbyServer": "lobby", "storeLink": "", "server-ip": "meteus.xgs.kr",
            "database": {"enable": False},
        })
        config.setdefault("party-settings", {})["enable-party-cmd"] = False
        # The original ran BedWars on the lobby server; here the BedWars server's lobby is the pack's bwlobby
        # world (what NPC 171 sent players to), entered at that world's spawn.
        config["lobbyLoc"] = "0.5,100.0,0.5,0.0,0.0,bwlobby"
        config["meteus-lobby-at-world-spawn"] = True
        (OUT / "config.yml").write_text(yaml.safe_dump(config, allow_unicode=True, sort_keys=False, width=200), encoding="utf-8")

        arenas = sorted(n for n in z.namelist() if n.startswith("plugins/BedWars1058/Arenas/") and n.endswith(".yml"))
        enabled = 0
        for entry in arenas:
            name = Path(entry).name
            arena = convert(yaml.safe_load(io.TextIOWrapper(z.open(entry), encoding="utf-8")) or {})
            problems = arena_ok(arena)
            inst_file = installed / "Arenas" / name
            if problems and inst_file.exists():
                inst = yaml.safe_load(inst_file.read_text(encoding="utf-8")) or {}
                patched = copy.deepcopy(arena)
                for key in ("Team", "generator", "waiting", "group", "display-name"):
                    if not arena.get(key) and inst.get(key):
                        patched[key] = inst[key]
                if not arena_ok(patched):
                    report.append(f"arena {name}: completed from the install ({'; '.join(problems)})")
                    arena, problems = patched, []
            if not arena.get("display-name"):
                arena["display-name"] = Path(name).stem
            if problems:
                # Not set up: kept for the build server, not loaded by game servers.
                report.append(f"arena {name}: NOT LOADED ({'; '.join(problems)})")
                (OUT.parent / "unfinished-arenas").mkdir(exist_ok=True)
                (OUT.parent / "unfinished-arenas" / name).write_text(yaml.safe_dump(arena, allow_unicode=True, sort_keys=False, width=200), encoding="utf-8")
                continue
            enabled += 1
            (OUT / "Arenas" / name).write_text(yaml.safe_dump(arena, allow_unicode=True, sort_keys=False, width=200), encoding="utf-8")

    write_lobby(installed.parent)

    # Korean text: the install's translated BedWars language file (served as BedWars' "en" file).
    (OUT / "Languages" / "messages_en.yml").write_text((installed / "Languages" / "messages_en.yml").read_text(encoding="utf-8"), encoding="utf-8")

    print(f"wrote {OUT.relative_to(REPO)}: {len(CONFIGS) + 1} configs, {len(arenas)} arenas ({enabled} enabled), Korean language file")
    print("material renames:")
    for (a, b), n in sorted(renames.items()):
        print(f"  {a} -> {b} ({n})")
    print(f"fixes of original-pack bugs: {len(FIXES)}")
    for line in sorted(set(FIXES)):
        print("  " + line)
    print(f"golden differences that are not renames or translations: {len(report)}")
    for line in report:
        print("  " + line)


if __name__ == "__main__":
    sys.exit(main())
