"""PvP cosmetics (MeteusFolia) + GadgetsMenu lobby cosmetics -> content/cosmetics.json.

Every server reads content/cosmetics.json; SkyWars cosmetics (sw_*) written by convert_skywars.py
are preserved when re-running this script.
Absorbed GadgetsMenu categories (§2.4 / §3): hats, animated hats, banners, suits, cloaks, particles.

Usage: python tools/content-import/convert_cosmetics.py [--old-root PATH]
"""
from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path

import yaml

sys.path.insert(0, str(Path(__file__).resolve().parent))
from legacy import to_minimessage  # noqa: E402

REPO = Path(__file__).resolve().parents[2]
ENUM = "pvp/shared-game/src/main/java/org/qoneq/folia/cosmetic/Cosmetic.java"
KILLS = "pvp/shared-game/src/main/java/org/qoneq/folia/manager/KillMessageManager.java"
GM_DIR = "minigame/plugins/GadgetsMenu/categories"

ENTRY = re.compile(r'^\s*(\w+)\("([^"]+)", CosmeticType\.(\w+), (\d+), Rank\.(\w+), Material\.(\w+), (?:Particle\.(\w+)|null)\)', re.M)
STYLE = re.compile(r'^\s*(\w+)\("([^"]+)", Rank\.(\w+), "([^"]+)"\)', re.M)
# Dust particles need a colour; the PvP server spawned them without one (Paper rejects that).
DUST = {"TRAIL_REDSTONE": "#FF3333", "KILL_BLOOD": "#AA0000"}
RARITY_RANK = {"Common": "DEFAULT", "Rare": "VIP", "Epic": "MVP", "Legendary": "DIAMOND"}
STRIP_COLOR = re.compile(r"&[0-9a-fk-orA-FK-OR]")

HAT_ICONS = [
    "CARVED_PUMPKIN", "COOKIE", "BREAD", "COCOA_BEANS", "SUGAR", "BLAZE_ROD", "REDSTONE_LAMP",
    "GOLDEN_HELMET", "DIAMOND_HELMET", "EMERALD", "SKELETON_SKULL", "FEATHER", "TNT",
    "JACK_O_LANTERN", "SLIME_BLOCK", "GOLD_BLOCK", "DIAMOND_BLOCK", "EMERALD_BLOCK",
    "RED_MUSHROOM_BLOCK", "BROWN_MUSHROOM_BLOCK", "HAY_BLOCK", "MELON", "CACTUS", "BEACON",
    "SEA_LANTERN", "GLOWSTONE", "BOOKSHELF", "CHEST",
]
BANNER_ICONS = [
    "WHITE_BANNER", "BROWN_BANNER", "GREEN_BANNER", "RED_BANNER", "LIME_BANNER", "PINK_BANNER",
    "ORANGE_BANNER", "YELLOW_BANNER", "BLACK_BANNER", "LIGHT_BLUE_BANNER", "LIGHT_GRAY_BANNER", "PURPLE_BANNER",
]
SUIT_SPEC = {
    "Frog": ("LEATHER_CHESTPLATE", "#33AA33"),
    "Ninja": ("LEATHER_CHESTPLATE", "#222222"),
    "Speedster": ("LEATHER_CHESTPLATE", "#CC2222"),
    "Ghost": ("LEATHER_CHESTPLATE", "#EEEEEE"),
    "Rave": ("LEATHER_CHESTPLATE", "#FF00FF"),
    "Mermaid": ("LEATHER_CHESTPLATE", "#00AAAA"),
    "Baker": ("LEATHER_CHESTPLATE", "#DDAA55"),
    "Bumblebee": ("LEATHER_CHESTPLATE", "#FFCC00"),
    "Plumber": ("LEATHER_CHESTPLATE", "#DD2222"),
    "Warrior": ("LEATHER_CHESTPLATE", "#777788"),
    "Necromancer": ("LEATHER_CHESTPLATE", "#551177"),
    "Disco": ("LEATHER_CHESTPLATE", "#33CCFF"),
    "Sun": ("LEATHER_CHESTPLATE", "#FFAA00"),
    "Thor": ("LEATHER_CHESTPLATE", "#4466AA"),
}
CLOAK_PARTICLES = {
    "Superhero": ("RED_DYE", "DUST", "#DD2222"),
    "Mystical": ("BOOK", "ENCHANT", None),
    "Firewings": ("BLAZE_POWDER", "FLAME", None),
    "Vampire Wings": ("REDSTONE", "DUST", "#880000"),
    "Frosty": ("SNOWBALL", "SNOWFLAKE", None),
    "Icewings": ("ICE", "SNOWFLAKE", None),
    "Shaman": ("BONE", "CLOUD", None),
    "Firerings": ("BLAZE_ROD", "FLAME", None),
    "Scanner": ("BEACON", "END_ROD", None),
}
GM_PARTICLE_MAP = {
    "Water Splash": ("NETHER_STAR", "SPLASH"),
    "Drip Water": ("WATER_BUCKET", "DRIPPING_WATER"),
    "Drip Lava": ("LAVA_BUCKET", "DRIPPING_LAVA"),
    "Crit": ("STONE_SWORD", "CRIT"),
    "Magic Crit": ("POTION", "ENCHANTED_HIT"),
    "Spell": ("ENDER_CHEST", "EFFECT"),
    "Instant Spell": ("GHAST_TEAR", "INSTANT_EFFECT"),
    "Witch Spell": ("DRAGON_BREATH", "WITCH"),
    "Angry Villager": ("FIRE_CHARGE", "ANGRY_VILLAGER"),
    "Happy Villager": ("EMERALD", "HAPPY_VILLAGER"),
    "Town Aura": ("MYCELIUM", "MYCELIUM"),
    "Note": ("NOTE_BLOCK", "NOTE"),
    "Portal": ("OBSIDIAN", "PORTAL"),
    "Enchantment Table": ("ENCHANTING_TABLE", "ENCHANT"),
    "Flame": ("BLAZE_POWDER", "FLAME"),
    "Redstone": ("REDSTONE", "DUST"),
    "Heart": ("RED_DYE", "HEART"),
    "Fireworks Spark": ("FIREWORK_ROCKET", "FIREWORK"),
    "Smoke": ("COAL", "SMOKE"),
    "Slime": ("SLIME_BALL", "ITEM_SLIME"),
    "Snow Shovel": ("SNOWBALL", "SNOWFLAKE"),
    "End Rod": ("END_ROD", "END_ROD"),
    "Damage Indicator": ("IRON_SWORD", "DAMAGE_INDICATOR"),
    "Totem": ("TOTEM_OF_UNDYING", "TOTEM_OF_UNDYING"),
}


def slug(text: str) -> str:
    return re.sub(r"[^a-z0-9]+", "_", text.lower()).strip("_")


def clean_name(raw: str) -> str:
    return STRIP_COLOR.sub("", raw).strip()


def convert_gadgetsmenu(old: Path) -> list[dict]:
    gm = old / GM_DIR
    out: list[dict] = []
    if not gm.is_dir():
        return out

    # 1. Hats (first 24 static + all 4 animated = 28 hats)
    hats_raw = yaml.safe_load((gm / "hats.yml").read_text(encoding="utf-8")).get("Hats", {})
    anim_raw = yaml.safe_load((gm / "animated hats.yml").read_text(encoding="utf-8")).get("Animated-Hats", {})
    hat_items = [(k, v) for k, v in list(hats_raw.items())[:24] if v.get("Enabled", True)]
    hat_items += [(k, v) for k, v in anim_raw.items() if v.get("Enabled", True)]
    for idx, (key, val) in enumerate(hat_items):
        dust = int(val.get("Mystery Dust", 15))
        rarity = val.get("Rarity", "Common")
        out.append({
            "id": "gm_hat_" + slug(key),
            "type": "hat",
            "name": clean_name(val.get("Name", key)),
            "price": max(100, dust * 20),
            "rank": RARITY_RANK.get(rarity, "DEFAULT"),
            "icon": HAT_ICONS[idx % len(HAT_ICONS)],
        })

    # 2. Banners (all 12 banners)
    banners_raw = yaml.safe_load((gm / "banners.yml").read_text(encoding="utf-8")).get("Banners", {})
    for idx, (key, val) in enumerate(banners_raw.items()):
        if not val.get("Enabled", True):
            continue
        dust = int(val.get("Mystery Dust", 20))
        rarity = val.get("Rarity", "Epic")
        out.append({
            "id": "gm_banner_" + slug(key),
            "type": "banner",
            "name": clean_name(val.get("Name", key)),
            "price": max(200, dust * 20),
            "rank": RARITY_RANK.get(rarity, "MVP"),
            "icon": BANNER_ICONS[idx % len(BANNER_ICONS)],
        })

    # 3. Suits
    suits_raw = yaml.safe_load((gm / "suits.yml").read_text(encoding="utf-8")).get("Suits", {})
    for key, val in suits_raw.items():
        if not val.get("Enabled", True):
            continue
        icon, color = SUIT_SPEC.get(key, ("LEATHER_CHESTPLATE", "#FF8800"))
        eq = val.get("Equipments") or {}
        dust = sum(int(part.get("Mystery Dust", 25)) for part in eq.values()) or 100
        out.append({
            "id": "gm_suit_" + slug(key),
            "type": "suit",
            "name": clean_name(val.get("Name", key)),
            "price": dust * 10,
            "rank": "VIP",
            "icon": icon,
            "color": color,
        })

    # 4. Cloaks + GadgetsMenu Particles -> cloak category
    cloaks_raw = yaml.safe_load((gm / "cloaks.yml").read_text(encoding="utf-8")).get("Cloaks", {})
    for key, val in cloaks_raw.items():
        if not val.get("Enabled", True) or key not in CLOAK_PARTICLES:
            continue
        icon, part, color = CLOAK_PARTICLES[key]
        dust = int(val.get("Mystery Dust", 65))
        entry = {
            "id": "gm_cloak_" + slug(key),
            "type": "cloak",
            "name": clean_name(val.get("Name", key)),
            "price": dust * 20,
            "rank": RARITY_RANK.get(val.get("Rarity", "Legendary"), "DIAMOND"),
            "icon": icon,
            "particle": part,
        }
        if color:
            entry["color"] = color
        out.append(entry)

    parts_raw = yaml.safe_load((gm / "particles.yml").read_text(encoding="utf-8")).get("Particles", {})
    for key, val in parts_raw.items():
        if not val.get("Enabled", True) or key not in GM_PARTICLE_MAP:
            continue
        if len([x for x in out if x["type"] == "cloak"]) >= 28:
            break
        icon, part = GM_PARTICLE_MAP[key]
        dust = int(val.get("Mystery Dust", 25))
        entry = {
            "id": "gm_aura_" + slug(key),
            "type": "cloak",
            "name": clean_name(val.get("Name", key)),
            "price": dust * 20,
            "rank": RARITY_RANK.get(val.get("Rarity", "Rare"), "VIP"),
            "icon": icon,
            "particle": part,
        }
        if part == "DUST":
            entry["color"] = "#FF3333"
        out.append(entry)

    return out


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--old-root", default=str(REPO.parent))
    old = Path(parser.parse_args().old_root)
    out_file = REPO / "content" / "cosmetics.json"
    existing_sw = []
    if out_file.exists():
        existing_sw = [c for c in json.loads(out_file.read_text(encoding="utf-8")).get("cosmetics", []) if c["id"].startswith("sw_")]

    cosmetics = []
    for m in ENTRY.finditer((old / ENUM).read_text(encoding="utf-8")):
        cid, name, ctype, price, rank, icon, particle = m.groups()
        if ctype == "ITEM_SKIN":
            continue
        entry = {"id": cid.lower(), "type": ctype.lower(), "name": name, "price": int(price), "rank": rank, "icon": icon}
        if particle:
            entry["particle"] = particle
        if cid in DUST:
            entry["color"] = DUST[cid]
        cosmetics.append(entry)
    for m in STYLE.finditer((old / KILLS).read_text(encoding="utf-8")):
        sid, name, rank, fmt = m.groups()
        fmt = to_minimessage(fmt).replace("%killer%", "<killer>").replace("%victim%", "<victim>").replace("%weapon%", "<weapon>")
        cosmetics.append({"id": "kill_message_" + sid.lower(), "type": "kill_message", "name": name,
                          "price": 0, "rank": rank, "icon": "NAME_TAG", "format": fmt})

    cosmetics.extend(existing_sw)
    cosmetics.extend(convert_gadgetsmenu(old))

    out_file.write_text(json.dumps({"cosmetics": cosmetics}, ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="\n")
    by_type: dict[str, int] = {}
    for c in cosmetics:
        by_type[c["type"]] = by_type.get(c["type"], 0) + 1
    print(f"wrote {out_file.relative_to(REPO)}: {by_type}")


if __name__ == "__main__":
    main()
