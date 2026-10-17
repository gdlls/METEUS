"""SkyWars content (P5) from the original pack's SkyWarsReloaded 5.6.29 (plugins/Skywars).

Writes content/skywars/: skywars.json (settings as configured), maps/<map>.json (spawns, chests,
center chests, spectator spawn, team size, minimum players, defaults, enabled events), loot/<type>.json
(chance -> items, as SkyWarsReloaded rolls them), kits/<kit>.json; and appends the SkyWars cosmetics
(glass colours, kill and win sounds, particle and projectile trails, taunts) to content/cosmetics.json,
each unlocked at the SkyWars level the original asked for (the original had its economy off).

Usage: python tools/content-import/convert_skywars.py [--zip PATH]
"""
from __future__ import annotations

import argparse
import io
import json
import sys
import zipfile
from pathlib import Path

import yaml

sys.path.insert(0, str(Path(__file__).resolve().parent))

REPO = Path(__file__).resolve().parents[2]
OUT = REPO / "content" / "skywars"
SRC = "plugins/Skywars/"
COLORS = ["WHITE", "ORANGE", "MAGENTA", "LIGHT_BLUE", "YELLOW", "LIME", "PINK", "GRAY", "LIGHT_GRAY", "CYAN", "PURPLE",
          "BLUE", "BROWN", "GREEN", "RED", "BLACK"]
MATERIALS = {
    "WOOD": "OAK_PLANKS", "SNOW_BALL": "SNOWBALL", "EXP_BOTTLE": "EXPERIENCE_BOTTLE", "WOOD_SWORD": "WOODEN_SWORD",
    "WOOD_PICKAXE": "WOODEN_PICKAXE", "WOOD_AXE": "WOODEN_AXE", "WOOD_SPADE": "WOODEN_SHOVEL", "STONE_SPADE": "STONE_SHOVEL",
    "IRON_SPADE": "IRON_SHOVEL", "DIAMOND_SPADE": "DIAMOND_SHOVEL", "GOLD_BOOTS": "GOLDEN_BOOTS", "GOLD_CHESTPLATE": "GOLDEN_CHESTPLATE",
    "GOLD_HELMET": "GOLDEN_HELMET", "GOLD_LEGGINGS": "GOLDEN_LEGGINGS", "GOLD_SWORD": "GOLDEN_SWORD", "INK_SACK": "INK_SAC",
    "WATCH": "CLOCK", "EYE_OF_ENDER": "ENDER_EYE", "REDSTONE_TORCH_ON": "REDSTONE_TORCH", "FLINT_AND_STEEL": "FLINT_AND_STEEL",
    "WOOD_HOE": "WOODEN_HOE", "IRON_FENCE": "IRON_BARS", "SKULL_ITEM": "SKELETON_SKULL", "ENCHANTMENT_TABLE": "ENCHANTING_TABLE", "PORK": "PORKCHOP", "FIREWORK": "FIREWORK_ROCKET", "WEB": "COBWEB",
}
ENCHANTS = {"DAMAGE_ALL": "sharpness", "ARROW_DAMAGE": "power", "ARROW_KNOCKBACK": "punch", "ARROW_FIRE": "flame",
            "ARROW_INFINITE": "infinity", "DIG_SPEED": "efficiency", "DURABILITY": "unbreaking", "PROTECTION_ENVIRONMENTAL": "protection",
            "PROTECTION_FALL": "feather_falling", "PROTECTION_PROJECTILE": "projectile_protection", "KNOCKBACK": "knockback",
            "FIRE_ASPECT": "fire_aspect", "THORNS": "thorns", "LOOT_BONUS_MOBS": "looting"}
PARTICLES = {"WATER_SPLASH": "SPLASH", "SMOKE_LARGE": "LARGE_SMOKE", "SMOKE_NORMAL": "SMOKE", "SLIME": "ITEM_SLIME",
             "SNOWBALL": "ITEM_SNOWBALL", "SPELL_WITCH": "WITCH", "VILLAGER_HAPPY": "HAPPY_VILLAGER", "VILLAGER_ANGRY": "ANGRY_VILLAGER",
             "SPELL": "EFFECT", "SPELL_INSTANT": "INSTANT_EFFECT", "ENCHANTMENT_TABLE": "ENCHANT", "DRIP_LAVA": "DRIPPING_LAVA",
             "REDSTONE": "DUST", "FIREWORKS_SPARK": "FIREWORK"}
SOUNDS = {
    "PIG_DEATH": "entity.pig.death", "CAT_HISS": "entity.cat.hiss", "DONKEY_DEATH": "entity.donkey.death",
    "AMBIENCE_THUNDER": "entity.lightning_bolt.thunder", "FIREWORK_BLAST": "entity.firework_rocket.blast", "EXPLODE": "entity.generic.explode",
    "GHAST_SCREAM": "entity.ghast.scream", "WOLF_GROWL": "entity.wolf.growl", "SKELETON_DEATH": "entity.skeleton.death",
    "HORSE_DEATH": "entity.horse.death", "ZOMBIE_REMEDY": "entity.zombie_villager.cure", "ZOMBIE_DEATH": "entity.zombie.death",
    "BLAZE_DEATH": "entity.blaze.death", "VILLAGER_DEATH": "entity.villager.death", "ENDERMAN_DEATH": "entity.enderman.death",
    "GHAST_MOAN": "entity.ghast.ambient", "IRONGOLEM_DEATH": "entity.iron_golem.death", "ENDERMAN_SCREAM": "entity.enderman.scream",
    "WITHER_DEATH": "entity.wither.death", "ENDERDRAGON_GROWL": "entity.ender_dragon.growl", "ANVIL_BREAK": "block.anvil.break",
    "WOLF_HOWL": "entity.wolf.howl", "PORTAL_TRAVEL": "block.portal.travel", "PORTAL_TRIGGER": "block.portal.trigger",
    "ENDERDRAGON_DEATH": "entity.ender_dragon.death", "AMBIENCE_RAIN": "weather.rain", "GHAST_DEATH": "entity.ghast.death",
    "GHAST_SCREAM2": "entity.ghast.hurt", "WITHER_SPAWN": "entity.wither.spawn", "FIRE": "block.fire.ambient",
    "CHICKEN_HURT": "entity.chicken.hurt",
}
# Korean names of the original cosmetics (the original names were English).
KO = {
    "white": "흰색", "orange": "주황색", "magenta": "자홍색", "lightblue": "하늘색", "yellow": "노란색", "lime": "연두색", "pink": "분홍색",
    "gray": "회색", "lightgray": "연회색", "cyan": "청록색", "purple": "보라색", "blue": "파란색", "brown": "갈색", "green": "초록색",
    "red": "빨간색", "black": "검은색", "lapis": "청금석", "redstone": "레드스톤", "emerald": "에메랄드", "diamond": "다이아몬드",
    "pigdeath": "돼지 비명", "cathiss": "고양이 하악질", "donekydeath": "당나귀 비명", "lightning": "번개", "fireworkblast": "폭죽",
    "explosion": "폭발", "ghastwarn": "가스트 경고", "wolfgrowl": "늑대 으르렁", "skeletondeath": "스켈레톤 비명", "horsedeath": "말 비명",
    "zombieconverted": "좀비 치료", "zombiedeath": "좀비 비명", "blazedeath": "블레이즈 비명", "villagerdeath": "주민 비명",
    "endermandeath": "엔더맨 비명", "ghastmoan": "가스트 신음", "golemdeath": "골렘 비명", "endermanscream": "엔더맨 절규",
    "witherdeath": "위더 비명", "dragongrowl": "드래곤 포효", "thunder": "천둥 번개", "anvilbreak": "레코드 13", "wolfhowl": "늑대 울음",
    "portaltravel": "차원 이동", "portaltrigger": "차원문 작동", "enderdragondeath": "드래곤 최후", "zombiecure": "좀비 치료",
    "rain": "빗소리", "ghastdeath": "가스트 최후", "ghastscream": "가스트 비명", "ghastscream2": "가스트 비명 2", "witherspawn": "위더 소환",
    "enderdragongrowl": "드래곤 포효", "strad": "스트라드", "water": "물", "flame": "불꽃", "smoke": "연기", "critical": "치명타",
    "slime": "슬라임", "snow": "눈", "magic": "마법", "music": "음악", "happy": "행복", "angry": "분노", "potion": "물약", "poison": "독",
    "alphabet": "알파벳", "lava": "용암", "lava_drip": "용암 방울", "heart": "하트", "sparks": "불꽃놀이", "portal": "차원문",
    "colourful": "알록달록", "clouds": "구름", "playwithfire": "불장난", "chicken": "겁쟁이", "pig": "꿀꿀이", "dragon": "드래곤",
}
TAUNT_KO = {"playwithfire": "불장난하면 화상 입는다!", "chicken": "누가 겁쟁이래요~!", "pig": "꿀꿀꿀, 이리 와 돼지야!",
            "dragon": "킁... 킁... 두려움의 냄새가 난다!!"}


def item(stack) -> dict | None:
    if not stack:
        return None
    t = stack.get("type")
    if t is None:
        return None
    data = stack.get("damage", 0)
    mat = MATERIALS.get(t, t)
    if t == "INK_SACK" and data == 1:
        mat = "RED_DYE"
    out = {"type": mat}
    if stack.get("amount", 1) != 1:
        out["amount"] = stack["amount"]
    meta = stack.get("meta") or {}
    enchants = meta.get("enchants") or {}
    if enchants:
        out["enchants"] = {ENCHANTS.get(k, k.lower()): v for k, v in enchants.items()}
    return out


def particle(spec: str) -> str:
    name = spec.split(":")[0]
    return PARTICLES.get(name, name)


# swlobby7 NPCs (Citizens ids in the old tree): 225/226 opened the DeluxeMenus solo/team join menus
# ("dm open sw", "dm open swd"), 228 SkyWarsReloaded's options (cosmetics), 229 went back to the lobby.
LOBBY_NPCS = {
    "225": ({"type": "mode", "mode": "solo"}, "<aqua><bold>솔로</bold></aqua>"),
    "226": ({"type": "mode", "mode": "team"}, "<aqua><bold>팀 (2인)</bold></aqua>"),
    "228": ({"type": "cosmetics"}, "<light_purple><bold>치장품</bold></light_purple>"),
    "229": ({"type": "lobby"}, "<aqua><bold>메인 로비</bold></aqua>"),
}
LOBBY_BOARDS = {"Swk": "skywars:kills", "Swl": "skywars:xp", "Sww": "skywars:wins"}


def write_lobby(plugins: Path) -> None:
    from inventory import read_yaml
    from legacy import to_minimessage
    citizens = read_yaml(plugins / "Citizens" / "saves.yml").get("npc") or {}
    npcs = []
    for npc_id, npc in sorted(citizens.items(), key=lambda e: int(e[0])):
        traits = npc.get("traits") or {}
        loc = traits.get("location") or {}
        if loc.get("world") != "swlobby7":
            continue
        if str(npc_id) not in LOBBY_NPCS:
            raise SystemExit(f"swlobby7 NPC {npc_id} has no mapping in LOBBY_NPCS")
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
    (OUT / "lobby.json").write_text(json.dumps({"world": "swlobby7", "npcs": npcs, "boards": boards}, ensure_ascii=False, indent=2) + "\n",
                                    encoding="utf-8", newline="\n")


def lobby_spawn(spawn: str) -> list:
    """SkyWarsReloaded's "world:x:y:z:yaw:pitch"; the pitch is left level (the saved one looks at the floor)."""
    parts = spawn.split(":")
    return [round(float(parts[1]), 3), round(float(parts[2]), 3), round(float(parts[3]), 3), round(float(parts[4]), 1), 0.0]


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--zip", default=str(REPO.parent / "Lobby And Minigames.zip"))
    args = parser.parse_args()
    for sub in ("maps", "loot", "kits"):
        (OUT / sub).mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(args.zip) as z:
        def load(name):
            return yaml.safe_load(io.TextIOWrapper(z.open(SRC + name), encoding="utf-8"))

        cfg = load("config.yml")
        game = cfg["game"]
        settings = {
            "_source": "SkyWarsReloaded 5.6.29 config.yml (original pack)",
            "lobbyWorld": cfg["spawn"].split(":")[0], "lobbySpawn": lobby_spawn(cfg["spawn"]), "waitTimer": game["waitTimer"], "pvpTimer": game["PVPTimerTime"] if game["enablePVPTimer"] else 0,
            "quickDeathY": game["quickDeathY"] if game["enableQuickDeath"] else -64, "snowballDamage": game["snowballDamage"],
            "eggDamage": game["eggDamage"], "timeAfterMatch": game["timeAfterMatch"], "showHealth": game["showHealth"],
            "coinsForWin": game["ecoForWin"], "coinsForKill": game["ecoForKill"], "xpForWin": game["xpForWin"], "xpForKill": game["xpForKill"],
            "modifiers": game["modifierLevel"], "tauntCooldown": cfg["tauntCooldown"], "maxChestItems": cfg["chests"]["maxItemsChest"],
            "maxDoubleChestItems": cfg["chests"]["maxItemsDoubleChest"], "fireworks": cfg["fireworks"]["enabled"],
            "kitVoting": game["kitVotingEnabled"], "spectate": game["spectateEnabled"], "teamCageMaterial": "WOOL",
            "commandsAllowedInGame": cfg["disable-commands"]["exceptions"],
        }
        (OUT / "skywars.json").write_text(json.dumps(settings, ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="\n")

        maps = 0
        for name in sorted(n for n in z.namelist() if n.startswith(SRC + "mapsData/") and n.endswith(".yml")):
            m = yaml.safe_load(io.TextIOWrapper(z.open(name), encoding="utf-8"))
            if not m.get("registered"):
                continue
            key = Path(name).stem
            xyz = lambda s: [int(v) for v in s.split(":")]
            # Solo maps list spawns; team maps list spawns per team ("team-0": [...]). Always: teams of spawns.
            raw = m["spawns"]
            if isinstance(raw, dict):
                teams = [[xyz(s) for s in raw[k]] for k in sorted(raw, key=lambda k: int(k.split("-")[1]))]
            else:
                teams = [[xyz(s)] for s in raw]
            events = {}
            for ev, e in (m.get("events") or {}).items():
                if not e.get("enabled"):
                    continue
                events[ev] = {k: e[k] for k in ("minStart", "maxStart", "length", "chance", "repeatable") if k in e}
                for extra in ("startingBorderSize", "shrinkRepeatDelay"):
                    if extra in e:
                        events[ev][extra] = e[extra]
                events[ev]["title"] = e.get("title", "")
            out = {
                "id": key, "displayName": m["displayname"], "creator": m.get("creator", ""), "teamSize": m["teamSize"],
                "minPlayers": m["minplayers"], "teams": teams, "spectate": xyz(m["spectateSpawn"]),
                "chests": [xyz(s) for s in m.get("chests") or []], "centerChests": [xyz(s) for s in m.get("centerChests") or []],
                "defaults": {"chest": m["defaultChestType"], "health": m["defaultHealth"], "time": m["defaultTime"],
                             "weather": m["defaultWeather"], "modifier": m["defaultModifier"]},
                "events": events, "friendlyFire": m.get("allowFriendlyFire", False),
            }
            (OUT / "maps" / f"{key}.json").write_text(json.dumps(out, ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="\n")
            maps += 1

        tables = {"basic": "basicchest.yml", "basic_center": "basiccenterchest.yml", "normal": "chest.yml",
                  "normal_center": "centerchest.yml", "op": "opchest.yml", "op_center": "opcenterchest.yml"}
        for key, file in tables.items():
            raw = load(file)["chestItems"]
            loot = [{"chance": int(chance), "items": [i for i in (item(s) for s in (raw[chance].get("items") or [])) if i]}
                    for chance in sorted(raw, key=int)]
            (OUT / "loot" / f"{key}.json").write_text(json.dumps({"_source": file, "rolls": loot}, ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="\n")

        kit_names = {"Armorer": "갑옷 장인", "Enchanter": "마법부여사", "Troll": "트롤"}
        for kit in sorted(n for n in z.namelist() if n.startswith(SRC + "kits/") and n.endswith(".yml")):
            k = yaml.safe_load(io.TextIOWrapper(z.open(kit), encoding="utf-8"))
            if not k.get("enabled"):
                continue
            out = {"id": k["filename"].lower(), "name": kit_names.get(k["filename"], k["filename"]),
                   "icon": item(k["icon"])["type"], "armor": [item(a) for a in k.get("armor") or []],
                   "items": [item(i) for i in k.get("inventory") or []]}
            (OUT / "kits" / f"{out['id']}.json").write_text(json.dumps(out, ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="\n")

        cosmetics = []
        def add(ctype, cid, name, level, extra):
            entry = {"id": f"sw_{ctype}_{cid}", "type": ctype, "name": name, "price": 0, "rank": "DEFAULT"}
            entry.update(extra)
            if level:
                entry["unlock"] = {"game": "skywars", "level": level}
            cosmetics.append(entry)

        for cid, c in load("glasscolors.yml")["colors"].items():
            if cid == "none":
                continue
            mat = f"{COLORS[c['datavalue']]}_STAINED_GLASS" if c["material"] == "STAINED_GLASS" else c["material"]
            add("glass_color", cid, KO.get(cid, cid), c["level"], {"icon": mat, "block": mat})
        for kind, file in (("kill_sound", "killsounds.yml"), ("win_sound", "winsounds.yml")):
            for cid, c in load(file)["sounds"].items():
                if cid == "none":
                    continue
                add(kind, cid, KO.get(cid, cid), c["level"], {"icon": "NOTE_BLOCK" if kind == "kill_sound" else "JUKEBOX",
                                                              "sound": SOUNDS[c["sound"]], "volume": c["volume"], "pitch": c["pitch"]})
        for kind, file in (("trail", "particleeffects.yml"), ("projectile_trail", "projectileeffects.yml")):
            for cid, c in load(file)["effects"].items():
                if cid == "none" or not c.get("particles"):
                    continue
                parts = [particle(p) for p in c["particles"]]
                extra = {"icon": "BLAZE_POWDER" if kind == "trail" else "ARROW", "particle": parts[0]}
                if len(parts) > 1:
                    extra["particles"] = parts
                if parts[0] == "DUST":
                    extra["color"] = "#FF3333"
                add(kind, cid, ("스카이워즈 " if kind == "trail" else "") + KO.get(cid, cid), c["level"], extra)
        for cid, c in load("taunts.yml")["taunts"].items():
            if cid == "none":
                continue
            add("taunt", cid, KO.get(cid, cid), c["level"], {"icon": MATERIALS.get(c["icon"], c["icon"]), "sound": SOUNDS[c["sound"]],
                                                             "volume": c["volume"], "pitch": c["pitch"], "particles": [particle(p) for p in c["particles"]],
                                                             "particle": particle(c["particles"][0]), "message": TAUNT_KO.get(cid, "")})
    write_lobby(REPO.parent / "minigame" / "plugins")
    cos_file = REPO / "content" / "cosmetics.json"
    data = json.loads(cos_file.read_text(encoding="utf-8"))
    data["cosmetics"] = [c for c in data["cosmetics"] if not c["id"].startswith("sw_")] + cosmetics
    cos_file.write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="\n")
    print(f"wrote content/skywars: settings, {maps} maps, {len(tables)} loot tables, kits; {len(cosmetics)} SkyWars cosmetics")


if __name__ == "__main__":
    sys.exit(main())
