"""TheBridge 1.1.4-dev6 (original pack) -> content/bridge.

Writes bridge.json (config.yml timings and rules), arenas/<id>.json (the 12 finished arenas of
arenas.yml: map, team size, minimum players, goal, block reset rounds, reset seconds, waiting /
spectator / middle points, arena border, and each base's area, portal, cage floor, spawn and
respawn), kits.json (the kits TheBridge registered, with the level requirements of kits.yml; kit
contents are code in TheBridge and are written here from it) and lobby.json (tblobby NPCs and the
two top-10 holograms).

Usage: python tools/content-import/convert_bridge.py [--zip PATH]
"""
from __future__ import annotations

import argparse
import io
import json
import zipfile
from pathlib import Path

import yaml

REPO = Path(__file__).resolve().parents[2]
OUT = REPO / "content" / "bridge"
SRC = "plugins/TheBridge/"


def loc(text: str) -> dict:
    world, x, y, z, yaw, pitch = text.split(",")
    return {"world": world, "x": round(float(x), 3), "y": round(float(y), 3), "z": round(float(z), 3),
            "yaw": round(float(yaw), 1), "pitch": round(float(pitch), 1)}


def xyz(text: str) -> list:
    world, x, y, z, *_ = text.split(",")
    return [int(float(x)), int(float(y)), int(float(z))]


def item(type_: str, amount: int = 1, slot: int | None = None, enchants: dict | None = None, potion: str | None = None) -> dict:
    out = {"type": type_}
    if amount != 1:
        out["amount"] = amount
    if slot is not None:
        out["slot"] = slot
    if enchants:
        out["enchants"] = enchants
    if potion:
        out["potion"] = potion
    return out


PICKAXE = item("DIAMOND_PICKAXE", enchants={"unbreaking": 10, "efficiency": 2})
WOOD = item("WOODEN_SWORD", enchants={"unbreaking": 10})
STONE = item("STONE_SWORD", enchants={"unbreaking": 10})
BOW = item("BOW", enchants={"infinity": 10})
ARROW = item("ARROW", slot=9)
PORK = item("COOKED_PORKCHOP", 8)

# TheBridge's KitRegistry: the Bridge kit (default) + the kits enabled in kits.yml among LightTank,
# Archer, Healer, MediumTank, Terminator, Hardcore, PremiumHardcore, Naked, HeavyTank. Knight is not in
# the registry and HeavyTank is not enabled in the pack, so neither was ever available.
# Every kit also gets 64 terracotta of the team colour (slot 8); "team" armour = leather in the team colour.
KITS = [
    {"id": "bridge", "name": "브릿지", "description": "누구나 아는 기본 브릿지 키트!", "icon": "GOLDEN_APPLE", "unlock": {"type": "free"},
     "maxHealth": 20, "armor": "team", "items": [STONE, BOW, ARROW, PICKAXE, item("GOLDEN_APPLE", 5)]},
    {"id": "light_tank", "name": "라이트 탱크", "description": "견습 탱커입니다! 철 갑옷과 체력 13칸.", "icon": "LEATHER_CHESTPLATE",
     "unlock": {"type": "free"}, "maxHealth": 26, "armor": "iron", "items": [WOOD, PORK, PICKAXE]},
    {"id": "archer", "name": "궁수", "description": "무한 활과 화살, 가죽 갑옷, 나무 검으로 시작합니다. 활 재사용 대기 3초.",
     "icon": "BOW", "unlock": {"type": "level", "level": 2}, "armor": "team", "bowCooldown": 3,
     "items": [WOOD, BOW, ARROW, PICKAXE, item("COOKED_BEEF", 10)]},
    {"id": "healer", "name": "힐러", "description": "치유 물약과 재생 물약으로 팀원을 치료할 수 있습니다.", "icon": "POPPY",
     "unlock": {"type": "level", "level": 6}, "armor": "team",
     "items": [WOOD, PICKAXE, PORK, item("SPLASH_POTION", potion="healing"), item("SPLASH_POTION", potion="regeneration")]},
    {"id": "medium_tank", "name": "미디엄 탱크", "description": "체력 16칸과 철 갑옷으로 시작합니다. 잃을 하트가 넉넉해요!", "icon": "IRON_CHESTPLATE",
     "unlock": {"type": "level", "level": 12}, "maxHealth": 32, "armor": "iron", "items": [WOOD, PICKAXE, PORK]},
    {"id": "terminator", "name": "터미네이터", "description": "힘 물약과 강력한 뼈로 다른 플레이어를 쉽게 처치하세요!", "icon": "ANVIL",
     "unlock": {"type": "level", "level": 20}, "armor": "team",
     "items": [STONE, PICKAXE, item("BONE", enchants={"sharpness": 3, "knockback": 4}), PORK,
               item("SPLASH_POTION", potion="strength"), item("SPLASH_POTION", potion="regeneration")]},
    {"id": "hardcore", "name": "하드코어", "description": "체력 5칸. 왜 하드코어인지 직접 확인하세요.", "icon": "PLAYER_HEAD",
     "unlock": {"type": "level", "level": 100}, "maxHealth": 10, "armor": "team",
     "items": [WOOD, PICKAXE, item("SPLASH_POTION", potion="healing"), item("COOKIE", 10)]},
    {"id": "premium_hardcore", "name": "프리미엄 하드코어 마스터", "description": "OP 검으로 대부분을 한 방에! 체력 3칸, 고수 전용입니다.",
     "icon": "DIAMOND_SWORD", "unlock": {"type": "rank", "rank": "VIP"}, "maxHealth": 6,
     "items": [item("DIAMOND_SWORD", enchants={"sharpness": 5}), item("DIAMOND_PICKAXE", enchants={"unbreaking": 10, "efficiency": 5})]},
    {"id": "naked", "name": "와일드 네이키드", "description": "갑옷은 입을 수 없지만 더 강한 철 검으로 시작합니다.", "icon": "IRON_SWORD",
     "unlock": {"type": "rank", "rank": "VIP"}, "noArmor": True,
     "items": [item("IRON_SWORD", enchants={"sharpness": 6, "fire_aspect": 2, "unbreaking": 10}),
               item("DIAMOND_PICKAXE", enchants={"unbreaking": 10, "efficiency": 4})]},
]
KIT_CLASSES = {"light_tank": "LightTank", "archer": "Archer", "healer": "Healer", "medium_tank": "MediumTank", "terminator": "Terminator",
               "hardcore": "Hardcore", "premium_hardcore": "PremiumHardcore", "naked": "Naked"}
LEVELS = {"archer": "Archer", "healer": "Healer", "medium_tank": "MediumTank", "terminator": "Terminator", "hardcore": "Hardcore"}

# tblobby NPCs (Citizens ids): 147/239/240 opened the DeluxeMenus arena lists tba (1v1), tba2v2, tba3v3 —
# there are no 3v3 arenas (D13), the 4v4 ones take that NPC; 241 went back to the lobby; 243 started
# ajParkour's "tb" area.
LOBBY_NPCS = {
    "147": ({"type": "mode", "mode": "1v1"}, "<aqua><bold>1v1</bold></aqua>"),
    "239": ({"type": "mode", "mode": "2v2"}, "<aqua><bold>2v2</bold></aqua>"),
    "240": ({"type": "mode", "mode": "4v4"}, "<aqua><bold>4v4</bold></aqua>"),
    "241": ({"type": "lobby"}, "<aqua><bold>메인 로비</bold></aqua>"),
    "243": ({"type": "parkour", "area": "tb"}, "<gold><bold>무한 파쿠르</bold></gold>"),
}
LOBBY_BOARDS = {"tbk": ("bridge:kills", "<aqua><bold>최다 처치</bold></aqua>"), "tbw": ("bridge:wins", "<aqua><bold>최다 승리</bold></aqua>")}
# The old tree saved these NPC names and hologram titles in cp949 (they read back garbled); the original
# pack had "<< Click To Join >>" / "<< Click To Go Back >>". Written here in Korean.
JOIN = r"<gold>\<\< </gold><yellow><bold>클릭하여 입장</bold></yellow><gold> >></gold>"
BACK = r"<gold>\<\< </gold><yellow><bold>뒤로 가기</bold></yellow><gold> >></gold>"


def write_lobby(plugins: Path) -> None:
    from inventory import read_yaml
    citizens = read_yaml(plugins / "Citizens" / "saves.yml").get("npc") or {}
    npcs = []
    for npc_id, npc in sorted(citizens.items(), key=lambda e: int(e[0])):
        traits = npc.get("traits") or {}
        location = traits.get("location") or {}
        if location.get("world") != "tblobby":
            continue
        if str(npc_id) not in LOBBY_NPCS:
            raise SystemExit(f"tblobby NPC {npc_id} has no mapping in LOBBY_NPCS")
        action, title = LOBBY_NPCS[str(npc_id)]
        skin = traits.get("skintrait") or {}
        entry = {"id": str(npc_id), "x": float(location["x"]), "y": float(location["y"]), "z": float(location["z"]),
                 "yaw": float(location.get("yaw", 0)), "title": title, "subtitle": BACK if action["type"] == "lobby" else JOIN, "action": action}
        if skin.get("textureRaw") and skin.get("signature"):
            entry["skin"] = {"value": skin["textureRaw"], "signature": skin["signature"]}
        npcs.append(entry)
    boards = []
    for holo, (board, title) in LOBBY_BOARDS.items():
        data = read_yaml(plugins / "DecentHolograms" / "holograms" / f"{holo}.yml")
        world, x, y, z = data["location"].split(":")
        boards.append({"id": holo, "board": board, "x": float(x), "y": float(y), "z": float(z), "title": title})
    (OUT / "lobby.json").write_text(json.dumps({"world": "tblobby", "npcs": npcs, "boards": boards}, ensure_ascii=False, indent=2) + "\n",
                                    encoding="utf-8", newline="\n")


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--zip", default=str(REPO.parent / "Lobby And Minigames.zip"))
    args = parser.parse_args()
    (OUT / "arenas").mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(args.zip) as z:
        def load(name):
            return yaml.safe_load(io.TextIOWrapper(z.open(SRC + name), encoding="utf-8"))

        cfg = load("config.yml")
        kits_cfg = load("kits.yml")
        arenas = load("arenas.yml")["instances"]
    end = None
    count = 0
    for arena_id, a in arenas.items():
        if not a.get("isdone"):
            continue
        bases = []
        for _, b in sorted(a["bases"].items(), key=lambda e: int(e[0])):
            bases.append({"color": b["color"], "area": [xyz(b["baselocation1"]), xyz(b["baselocation2"])],
                          "portal": [xyz(b["portallocation1"]), xyz(b["portallocation2"])],
                          "cage": [xyz(b["cagelocation1"]), xyz(b["cagelocation2"])] if b.get("cagelocation1") else None,
                          "spawn": loc(b["spawnpoint"]), "respawn": loc(b["respawnpoint"])})
        waiting = loc(a["lobbylocation"])
        end = loc(a["endlocation"])
        out = {"_source": f"TheBridge arenas.yml instances.{arena_id}", "id": arena_id, "name": a["mapname"], "world": waiting["world"],
               "teamSize": a["maximumsize"], "minPlayers": a["minimumplayers"], "mode": a["mode"], "goal": a["modevalue"],
               "resetBlocks": a.get("resetblocks", 0), "resetTime": a.get("resettime", 5), "waiting": waiting,
               "spectator": loc(a["spectatorlocation"]), "middle": loc(a["midlocation"]),
               "border": [xyz(a["arenalocation1"]), xyz(a["arenalocation2"])], "bases": bases}
        (OUT / "arenas" / f"{arena_id}.json").write_text(json.dumps(out, ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="\n")
        count += 1
    timings = cfg["Time-Manager"]
    settings = {"_source": "TheBridge 1.1.4-dev6 config.yml (original pack)", "lobbyWorld": end["world"], "lobbySpawn": end,
                "startOnFull": timings["Start-On-Full-Lobby"], "waitingTime": timings["Waiting-Time-Lobby"], "gameplayTime": timings["Gameplay"],
                "endingTime": 10, "fallDamage": not cfg["Disable-Fall-Damage"], "foodLoss": not cfg["Disable-Food-Lose"],
                "fireworks": cfg["Firework-When-Game-Ends"], "blockMaterial": cfg["Colored-Block-Material"].strip("_"),
                "bossbar": cfg["Bossbar-Enabled"], "bowCooldown": 5, "commandsAllowedInGame": cfg["Whitelisted-Commands"]}
    (OUT / "bridge.json").write_text(json.dumps(settings, ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="\n")
    enabled = kits_cfg["Enabled-Game-Kits"]
    kits = []
    for kit in KITS:
        cls = KIT_CLASSES.get(kit["id"])
        if cls and not enabled.get(cls, False):
            continue
        if kit["id"] in LEVELS:
            kit["unlock"]["level"] = kits_cfg["Required-Level"][LEVELS[kit["id"]]]
        kits.append(kit)
    (OUT / "kits.json").write_text(json.dumps({"_source": "TheBridge KitRegistry + kits.yml", "kits": kits}, ensure_ascii=False, indent=2) + "\n",
                                   encoding="utf-8", newline="\n")
    write_lobby(REPO.parent / "minigame" / "plugins")
    print(f"wrote content/bridge: settings, {count} arenas, {len(kits)} kits, lobby")


if __name__ == "__main__":
    import sys
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    main()
