"""BuildBattle 4.5.2-dev29 (original pack) -> content/buildbattle.

Writes buildbattle.json (config.yml: timers per mode, default floor, particle and mob limits, build
time notices, guessing points, blacklists, allowed commands), themes.json (classic, teams, Guess The
Build by difficulty, holiday themes; each theme in Korean with the original English accepted as a
guess), arenas/<id>.json (arenas.yml: type, map, players, waiting point, plots), options.json (the
plot options lists: biomes.yml, particles.yml with 1.21 particle names, heads menus, voteItems.yml)
and lobby.json (the "nice" lobby NPCs and the wins hologram; floor NPCs of the buildbattle map).

Usage: python tools/content-import/convert_buildbattle.py [--zip PATH]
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
OUT = REPO / "content" / "buildbattle"
SRC = "plugins/BuildBattle/"

THEMES_KO = {
    "Almirah": "옷장", "Apartment": "아파트", "Apple": "사과", "Arcade Machine": "오락기", "Ash": "재", "Attic": "다락방", "Basket": "바구니",
    "Bed": "침대", "Bedroom": "침실", "Bicycle": "자전거", "Birthday Cake": "생일 케이크", "Blanket": "담요", "Blender": "믹서기", "Bolster": "베개 쿠션",
    "Bolt": "볼트", "Book": "책", "Bottle Opener": "병따개", "Box": "상자", "Bread": "빵", "Broom": "빗자루", "Bucket": "양동이", "Bulb": "전구",
    "Button": "단추", "Camera": "카메라", "Can Opener": "캔 따개", "Candies": "사탕", "Candle": "양초", "Car": "자동차", "Carpet": "카펫",
    "Casket": "보석함", "Castle": "성", "Cauldron": "가마솥", "Chair": "의자", "Charger": "충전기", "Chocolate Box": "초콜릿 상자", "Clock": "시계",
    "Cloth": "옷감", "Coffee maker": "커피 메이커", "Container": "컨테이너", "Cup": "컵", "Cupboard": "찬장", "Cupid": "큐피드", "Cutlery": "식기",
    "Desk": "책상", "Dish": "접시", "Dollar": "달러", "Drill": "드릴", "Dryer": "건조기", "Emoji": "이모지", "Fan": "선풍기", "First-aid Kit": "구급상자",
    "Flower": "꽃", "Fork": "포크", "Fountain": "분수", "Fridge": "냉장고", "Garbage": "쓰레기", "Gate": "대문", "Glass": "유리잔", "Grater": "강판",
    "Gym": "체육관", "Hammer": "망치", "Hanger": "옷걸이", "Headphones": "헤드폰", "Heart": "하트", "Hearth": "벽난로", "Hook": "갈고리", "Horse": "말",
    "Hose": "호스", "House": "집", "Hypercube": "하이퍼큐브", "Ice Cream": "아이스크림", "Iron Box": "다리미", "Jack'o'Lantern": "잭오랜턴", "Jar": "항아리",
    "Juicer": "착즙기", "Kettle": "주전자", "Key": "열쇠", "Knife": "칼", "Lamp": "램프", "Lock": "자물쇠", "Love": "사랑", "Magnets": "자석",
    "Makeup Brush": "화장 붓", "Microwave Oven": "전자레인지", "Minecraft": "마인크래프트", "Mojang": "모장", "Mop": "대걸레", "Mug": "머그잔", "Nothing": "아무것도 없음",
    "Nursery": "아기방", "Paint Brush": "페인트 붓", "Pen": "펜", "Pencil": "연필", "Pestle": "절굿공이", "Pillow": "베개", "Pillows": "베개들", "Plate": "접시",
    "Pot": "냄비", "Presents": "선물", "Printer": "프린터", "Pumpkin": "호박", "Radio": "라디오", "Rainbow": "무지개", "Raincoat": "우비", "Rug": "러그",
    "Santa": "산타", "School Bus": "스쿨버스", "Scissors": "가위", "Scraper": "주걱", "Sink": "싱크대", "Skeleton": "해골", "Snowman": "눈사람", "Soccer": "축구",
    "Sofa": "소파", "Solar System": "태양계", "Spoon": "숟가락", "Stamp": "도장", "Stapler": "스테이플러", "Stocking": "양말", "Stool": "등받이 없는 의자", "Stove": "가스레인지",
    "Sumo": "스모", "Sun": "태양", "Table": "식탁", "Table Fan": "탁상 선풍기", "Teapot": "찻주전자", "Thermometer": "온도계", "Toolbox": "공구함", "Torch": "횃불",
    "Towel": "수건", "Typewriter": "타자기", "Umbrella": "우산", "Vacuum": "청소기", "Vase": "꽃병", "Void": "공허", "Washer": "세탁기",
    "Washing machine": "세탁기", "Watch": "손목시계", "Water": "물", "Well": "우물", "Whip": "채찍", "Yarn": "털실", "Zipper": "지퍼",
}
BIOMES_KO = {"SUNFLOWER_PLAINS": "해바라기 평원", "FLOWER_FOREST": "꽃 숲", "ICE_SPIKES": "역고드름", "THE_VOID": "공허", "SWAMP": "늪", "BEACH": "해변",
             "BADLANDS": "악지", "DARK_FOREST": "어두운 숲", "OCEAN": "바다", "PLAINS": "평원", "DESERT": "사막", "FOREST": "숲", "TAIGA": "타이가",
             "FROZEN_OCEAN": "얼어붙은 바다", "JUNGLE": "정글", "BIRCH_FOREST": "자작나무 숲", "SAVANNA": "사바나"}
ICONS = {"GRASS": "SHORT_GRASS"}
# particles.yml names (1.8-1.16 Bukkit) -> 1.21 Particle, Korean name. Disabled ones and duplicates are left out.
PARTICLES = {
    "ASH": ("ASH", "재"), "BARRIER": ("BLOCK_MARKER", "방벽"), "BLOCK_CRACK": ("BLOCK", "블록 조각"), "BUBBLE_COLUMN_UP": ("BUBBLE_COLUMN_UP", "거품 기둥"),
    "BUBBLE_POP": ("BUBBLE_POP", "거품 터짐"), "CAMPFIRE_COSY_SMOKE": ("CAMPFIRE_COSY_SMOKE", "모닥불 연기"), "CAMPFIRE_SIGNAL_SMOKE": ("CAMPFIRE_SIGNAL_SMOKE", "신호 연기"),
    "CLOUD": ("CLOUD", "구름"), "COMPOSTER": ("COMPOSTER", "퇴비"), "CRIMSON_SPORE": ("CRIMSON_SPORE", "진홍빛 포자"), "CRIT": ("CRIT", "치명타"),
    "CRIT_MAGIC": ("ENCHANTED_HIT", "마법 치명타"), "CURRENT_DOWN": ("CURRENT_DOWN", "물살"), "DAMAGE_INDICATOR": ("DAMAGE_INDICATOR", "피해 표시"),
    "DOLPHIN": ("DOLPHIN", "돌고래"), "DRAGON_BREATH": ("DRAGON_BREATH", "드래곤의 숨결"), "DRIP_LAVA": ("DRIPPING_LAVA", "떨어지는 용암"),
    "DRIP_WATER": ("DRIPPING_WATER", "떨어지는 물"), "DRIPPING_HONEY": ("DRIPPING_HONEY", "떨어지는 꿀"), "DRIPPING_OBSIDIAN_TEAR": ("DRIPPING_OBSIDIAN_TEAR", "흑요석 눈물"),
    "ENCHANTMENT_TABLE": ("ENCHANT", "마법 부여"), "END_ROD": ("END_ROD", "엔드 막대기"), "EXPLOSION_NORMAL": ("POOF", "연기 펑"),
    "EXPLOSION_LARGE": ("EXPLOSION", "폭발"), "EXPLOSION_HUGE": ("EXPLOSION_EMITTER", "큰 폭발"), "FALLING_DUST": ("FALLING_DUST", "떨어지는 먼지"),
    "FALLING_HONEY": ("FALLING_HONEY", "꿀 방울"), "FALLING_LAVA": ("FALLING_LAVA", "용암 방울"), "FALLING_NECTAR": ("FALLING_NECTAR", "꽃가루"),
    "FALLING_OBSIDIAN_TEAR": ("FALLING_OBSIDIAN_TEAR", "흑요석 눈물 방울"), "FALLING_WATER": ("FALLING_WATER", "물방울"), "FIREWORKS_SPARK": ("FIREWORK", "불꽃놀이"),
    "FLAME": ("FLAME", "불꽃"), "FLASH": ("FLASH", "섬광"), "HEART": ("HEART", "하트"), "ITEM_CRACK": ("ITEM", "아이템 조각"),
    "LANDING_HONEY": ("LANDING_HONEY", "꿀 자국"), "LANDING_LAVA": ("LANDING_LAVA", "용암 자국"), "LANDING_OBSIDIAN_TEAR": ("LANDING_OBSIDIAN_TEAR", "흑요석 눈물 자국"),
    "LAVA": ("LAVA", "용암 튐"), "MOB_APPEARANCE": ("ELDER_GUARDIAN", "엘더 가디언"), "NAUTILUS": ("NAUTILUS", "앵무조개"), "NOTE": ("NOTE", "음표"),
    "PORTAL": ("PORTAL", "포탈"), "REDSTONE": ("DUST", "레드스톤 가루"), "REVERSE_PORTAL": ("REVERSE_PORTAL", "역포탈"), "SLIME": ("ITEM_SLIME", "슬라임"),
    "SMOKE_NORMAL": ("SMOKE", "연기"), "SMOKE_LARGE": ("LARGE_SMOKE", "큰 연기"), "SNEEZE": ("SNEEZE", "재채기"), "SNOWBALL": ("ITEM_SNOWBALL", "눈덩이"),
    "SNOW_SHOVEL": ("SNOWFLAKE", "눈송이"), "SOUL": ("SOUL", "영혼"), "SOUL_FIRE_FLAME": ("SOUL_FIRE_FLAME", "영혼 불꽃"), "SPELL": ("EFFECT", "물약 효과"),
    "SPELL_INSTANT": ("INSTANT_EFFECT", "즉시 효과"), "SPELL_MOB": ("ENTITY_EFFECT", "몹 효과"), "SPELL_WITCH": ("WITCH", "마녀"), "SPIT": ("SPIT", "침"),
    "SQUID_INK": ("SQUID_INK", "오징어 먹물"), "SUSPENDED": ("UNDERWATER", "수중 입자"), "SWEEP_ATTACK": ("SWEEP_ATTACK", "휩쓸기"),
    "TOTEM": ("TOTEM_OF_UNDYING", "불사의 토템"), "TOWN_AURA": ("MYCELIUM", "균사체"), "VILLAGER_ANGRY": ("ANGRY_VILLAGER", "화난 주민"),
    "VILLAGER_HAPPY": ("HAPPY_VILLAGER", "행복한 주민"), "WARPED_SPORE": ("WARPED_SPORE", "뒤틀린 포자"), "WATER_BUBBLE": ("BUBBLE", "물거품"),
    "WATER_SPLASH": ("SPLASH", "물 튐"), "WATER_WAKE": ("FISHING", "물결"), "WHITE_ASH": ("WHITE_ASH", "흰 재"), "WATER_DROP": ("RAIN", "빗방울"),
}
HEADS_KO = {"Pig": "돼지", "Cow": "소", "Chicken": "닭", "Wolf": "늑대", "Ocelot": "오실롯", "Sheep": "양", "Squid": "오징어", "Villager": "주민",
            "Creeper": "크리퍼", "Zombie": "좀비", "Skeleton": "스켈레톤", "Wither Skeleton": "위더 스켈레톤", "Wither": "위더", "Enderman": "엔더맨",
            "Golem": "골렘", "Blaze": "블레이즈", "Zombie Pigman": "좀비 피글린", "Witch": "마녀", "Question": "물음표", "Arrow up": "위 화살표",
            "Arrow Down": "아래 화살표", "Arrow Left": "왼쪽 화살표", "Arrow Right": "오른쪽 화살표", "Dirt": "흙", "Mycelium": "균사체", "Wood Log": "원목",
            "Leaves": "나뭇잎", "Cactus": "선인장", "Melon": "수박", "Stone": "돌", "Cobble": "조약돌", "Stone brick": "석재 벽돌", "Diamond block": "다이아몬드 블록",
            "Gold": "금", "Iron": "철", "TNT": "TNT", "Hay Bale": "건초 더미", "Redstone lamp": "레드스톤 램프", "Obsidian": "흑요석"}
HEAD_MENUS = {"animals": ("animalheads", "동물 머리"), "miniblocks": ("miniblocks", "미니 블록"), "info": ("info", "안내 머리")}
VOTE_KO = {"1": "최악", "2": "별로", "3": "괜찮음", "4": "좋음", "5": "멋짐", "6": "전설"}
MODE_NAMES = {"SOLO": "솔로", "TEAM": "듀오", "GUESS_THE_BUILD": "Guess The Build"}

# "nice" lobby NPCs (Citizens): 300/301/302 joined solo / Guess The Build / teams, 236 went back. The old
# tree saved the names in cp949 (garbled): written here.
JOIN = r"<gold>\<\< </gold><yellow><bold>클릭하여 입장</bold></yellow><gold> >></gold>"
BACK = r"<gold>\<\< </gold><yellow><bold>뒤로 가기</bold></yellow><gold> >></gold>"
LOBBY_NPCS = {
    "300": ({"type": "mode", "mode": "solo"}, "<yellow><bold>솔로</bold></yellow>", JOIN),
    "301": ({"type": "mode", "mode": "gtb"}, "<yellow><bold>Guess The Build</bold></yellow>", JOIN),
    "302": ({"type": "mode", "mode": "team"}, "<yellow><bold>듀오</bold></yellow>", JOIN),
    "236": ({"type": "lobby"}, "<aqua><bold>메인 로비</bold></aqua>", BACK),
}
LOBBY_BOARDS = {"bb": ("buildbattle:wins", "<aqua><bold>최다 승리</bold></aqua>")}


def loc(text: str) -> dict:
    world, x, y, z, yaw, pitch = text.split(",")
    return {"world": world, "x": round(float(x), 3), "y": round(float(y), 3), "z": round(float(z), 3), "yaw": round(float(yaw), 1),
            "pitch": round(float(pitch), 1)}


def theme(name: str) -> dict:
    name = name.strip()
    return {"ko": THEMES_KO[name], "en": name}


def write_lobby(plugins: Path, floor_npcs: list) -> None:
    from inventory import read_yaml
    citizens = read_yaml(plugins / "Citizens" / "saves.yml").get("npc") or {}
    npcs = []
    for npc_id, npc in sorted(citizens.items(), key=lambda e: int(e[0])):
        traits = npc.get("traits") or {}
        location = traits.get("location") or {}
        world = location.get("world")
        if world == "buildbattle":
            floor_npcs.append({"x": float(location["x"]), "y": float(location["y"]), "z": float(location["z"]), "yaw": float(location.get("yaw", 0))})
            continue
        if world != "nice":
            continue
        if str(npc_id) not in LOBBY_NPCS:
            raise SystemExit(f"nice NPC {npc_id} has no mapping in LOBBY_NPCS")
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
    (OUT / "lobby.json").write_text(json.dumps({"world": "nice", "npcs": npcs, "boards": boards}, ensure_ascii=False, indent=2) + "\n",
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
        arenas = load("arenas.yml")["instances"]
        biomes = load("biomes.yml")
        particles = load("particles.yml")
        votes = load("voteItems.yml")
        heads = {key: load(f"heads/menus/{file}.yml") for key, (file, _) in HEAD_MENUS.items()}

    # Themes. The pack's Hard list has "Coffee " and "maker " on two lines (one theme cut in two).
    t = cfg["Themes"]
    hard = [x.strip() for x in t["Guess-The-Build"]["Hard"]]
    if "Coffee" in hard and "maker" in hard:
        hard[hard.index("Coffee")] = "Coffee maker"
        hard.remove("maker")
    themes = {"_source": "BuildBattle config.yml Themes, Holiday-Themes", "classic": [theme(x) for x in t["Classic"]],
              "teams": [theme(x) for x in t["Teams"]],
              "gtb": {"easy": [theme(x) for x in t["Guess-The-Build"]["Easy"]], "medium": [theme(x) for x in t["Guess-The-Build"]["Medium"]],
                      "hard": [theme(x) for x in hard]},
              "holidays": {k: [theme(x) for x in v] for k, v in cfg["Holiday-Themes"].items()} if cfg.get("Holidays-Enabled") else {},
              "blacklist": [x.lower() for x in cfg.get("Blacklisted-Themes", [])]}
    (OUT / "themes.json").write_text(json.dumps(themes, ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="\n")

    tm = cfg["Time-Manager"]
    settings = {
        "_source": "BuildBattle 4.5.2-dev29 config.yml (original pack)",
        "lobbyWorld": "nice",
        "timers": {
            "classic": {"lobby": tm["Classic"]["Lobby-Starting-Time"], "themeVote": tm["Classic"]["Theme-Voting-Time-In-Seconds"],
                        "build": tm["Classic"]["Build-Time"], "plotVote": tm["Classic"]["Voting-Time-In-Seconds"]},
            "team": {"lobby": tm["Teams"]["Lobby-Starting-Time"], "themeVote": tm["Teams"]["Theme-Voting-Time-In-Seconds"],
                     "build": tm["Teams"]["Build-Time"], "plotVote": tm["Teams"]["Voting-Time-In-Seconds"]},
            "gtb": {"lobby": tm["Guess-The-Build"]["Lobby-Starting-Time"], "themeSelect": tm["Guess-The-Build"]["Theme-Selection-Time-In-Seconds"],
                    "build": tm["Guess-The-Build"]["Build-Time"], "delay": tm["Guess-The-Build"]["Delay-Between-Rounds-In-Seconds"],
                    "shortener": tm["Guess-The-Build"]["Time-Shortener-In-Seconds"], "allGuessed": tm["Guess-The-Build"]["All-Guessed-In-Seconds"]},
        },
        "endTime": 10, "gtbEndTime": 15, "fireworks": cfg["Firework-When-Game-Ends"],
        "defaultFloor": {"log": "OAK_LOG"}.get(cfg["Default-Floor-Material-Name"].lower(), cfg["Default-Floor-Material-Name"].upper()),
        "particleAmount": cfg["Amount-One-Particle-Effect-Contains"], "maxParticles": cfg["Max-Amount-Particles"],
        "particleRefreshTicks": cfg["Particle-Refresh-Per-Tick"], "mobsPerPlot": cfg["Mobs-Max-Amount-Per-Plot"],
        "buildTimeNotices": sorted(cfg["Build-Left-Time-Message-Intervals"], reverse=True),
        "guessingPoints": [cfg["Guessing-Points"]["first"], cfg["Guessing-Points"]["second"], cfg["Guessing-Points"]["third"]],
        "blacklistedItems": [x.lower() for x in cfg["Blacklisted-Item-Names"]],
        "blacklistedFloors": [{"MOB_SPAWNER": "SPAWNER"}.get(x, x) for x in cfg["Blacklisted-Floor-Materials"]],
        "commandsAllowedInGame": cfg["Whitelisted-Commands"] if cfg["Block-Commands-In-Game"] else [],
    }
    (OUT / "buildbattle.json").write_text(json.dumps(settings, ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="\n")

    floor_npcs: list = []
    write_lobby(REPO.parent / "minigame" / "plugins", floor_npcs)
    end = None
    count = 0
    for arena_id, a in arenas.items():
        if str(a.get("isdone")).lower() != "true":
            continue
        waiting = loc(a["lobbylocation"])
        end = loc(a["Endlocation"])
        plots = []
        for _, p in sorted(a["plots"].items(), key=lambda e: int(e[0])):
            lo, hi = loc(p["minpoint"]), loc(p["maxpoint"])
            plots.append([[int(lo["x"]), int(lo["y"]), int(lo["z"])], [int(hi["x"]), int(hi["y"]), int(hi["z"])]])
        kind = {"SOLO": "solo", "TEAM": "team", "GUESS_THE_BUILD": "gtb"}[a["gametype"]]
        number = arena_id.split("#")[-1]
        out = {"_source": f"BuildBattle arenas.yml instances.{arena_id}", "id": arena_id.replace("#", "").replace("dou", "duo"),
               "name": f"빌드 배틀 {MODE_NAMES[a['gametype']]} #{number}", "type": kind, "world": waiting["world"],
               "minPlayers": int(a["minimumplayers"]), "maxPlayers": int(a["maximumplayers"]), "waiting": waiting, "plots": plots}
        if waiting["world"] == "buildbattle":
            out["floorNpcs"] = floor_npcs
        (OUT / "arenas" / f"{out['id']}.json").write_text(json.dumps(out, ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="\n")
        count += 1
    settings["lobbySpawn"] = {k: end[k] for k in ("x", "y", "z", "yaw", "pitch")}
    (OUT / "buildbattle.json").write_text(json.dumps(settings, ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="\n")

    options = {
        "_source": "BuildBattle biomes.yml, particles.yml, heads/menus/*.yml, voteItems.yml",
        "biomes": [{"biome": k, "name": BIOMES_KO[k], "icon": ICONS.get(v["material-name"], v["material-name"]), "vip": "VIP" in str(v.get("permission", ""))}
                   for k, v in biomes.items()],
        "particles": [{"particle": PARTICLES[k][0], "name": PARTICLES[k][1], "icon": {"GRASS": "SHORT_GRASS"}.get(v["material-name"], v["material-name"]),
                       "vip": "VIP" in str(v.get("permission", ""))}
                      for k, v in particles.items() if not v.get("disabled") and k in PARTICLES],
        "heads": [{"id": key, "name": label, "heads": [{"name": HEADS_KO.get(v["displayname"].replace("&6", ""), v["displayname"].replace("&6", "")),
                                                        "texture": v["texture"]} for v in heads[key].values() if v.get("enabled", True)]}
                  for key, (_, label) in HEAD_MENUS.items()],
        "votes": [{"points": int(k), "icon": v["material-name"], "name": VOTE_KO[k]} for k, v in votes.items() if not v.get("report-item-function")],
    }
    (OUT / "options.json").write_text(json.dumps(options, ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="\n")
    print(f"wrote content/buildbattle: settings, themes, {count} arenas, options ({len(options['particles'])} particles), lobby, "
          f"{len(floor_npcs)} floor NPCs")


if __name__ == "__main__":
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    main()
