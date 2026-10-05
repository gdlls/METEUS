"""Inventory of the content we carry over from the old tree.

Reads (never writes) the old METEUS tree and the original 1.8 pack, then writes
docs/CONTENT.md (for people) and content/inventory.json (for the importers).

Usage: python tools/content-import/inventory.py [--old-root PATH]
"""
from __future__ import annotations

import argparse
import json
import re
import sys
import zipfile
from collections import Counter, defaultdict
from pathlib import Path

import yaml

REPO = Path(__file__).resolve().parents[2]
DEFAULT_OLD_ROOT = REPO.parent


class Loader(yaml.SafeLoader):
    """SafeLoader that tolerates Bukkit's '==' serialization keys and odd tags."""


Loader.add_multi_constructor("", lambda loader, suffix, node: loader.construct_mapping(node)
                             if isinstance(node, yaml.MappingNode) else loader.construct_scalar(node))


def load_yaml(text: str):
    try:
        return yaml.load(text, Loader=Loader) or {}
    except yaml.YAMLError as exc:
        print(f"  yaml error: {exc}", file=sys.stderr)
        return {}


def read_yaml(path: Path):
    if not path.exists():
        return {}
    return load_yaml(path.read_text(encoding="utf-8", errors="replace"))


def world_of(location: str | None) -> str | None:
    if not location or not isinstance(location, str):
        return None
    return location.split(",")[0].split(":")[0].strip() or None


def strip_codes(text: str) -> str:
    return re.sub(r"[&§][0-9a-fk-orA-FK-OR]", "", str(text)).strip()


def maps_section(old: Path):
    slime_dir = old / "minigame" / "slime_worlds"
    slime = sorted(p.stem for p in slime_dir.glob("*.slime"))
    return {"slime": slime, "slimeBytes": sum(p.stat().st_size for p in slime_dir.glob("*.slime")),
            "vanilla": {"lobby": ["minigame/lobby2"],
                        "pvp": ["pvp/server/lobby", "pvp/server/kit_arena", "pvp/server/duel_arena"]}}


def bedwars_section(old: Path):
    arenas = []
    for path in sorted((old / "minigame" / "plugins" / "BedWars1058" / "Arenas").glob("*.yml")):
        data = read_yaml(path)
        teams = data.get("Team") or {}
        team_gens = sorted({kind for team in teams.values() if isinstance(team, dict)
                            for kind in ("Iron", "Gold", "Emerald", "Diamond") if team.get(kind)})
        arenas.append({"world": path.stem, "group": data.get("group"), "displayName": data.get("display-name"),
                       "maxInTeam": data.get("maxInTeam"), "teams": len(teams), "minPlayers": data.get("minPlayers"),
                       "teamGenerators": team_gens})
    return arenas


def bedwars_menu_maps(old: Path):
    menus = old / "minigame" / "plugins" / "DeluxeMenus" / "gui_menus"
    names = set()
    for menu in ("solomap", "doublesmap", "triplesmap", "squadsmap", "1v1map"):
        text = (menus / f"{menu}.yml").read_text(encoding="utf-8", errors="replace") if (menus / f"{menu}.yml").exists() else ""
        names.update(m.lower() for m in re.findall(r"bw join ([A-Za-z0-9_]+)", text))
    return sorted(names)


def bridge_section(old: Path, zf: zipfile.ZipFile | None):
    data = read_yaml(old / "minigame" / "plugins" / "TheBridge" / "arenas.yml")
    arenas = []
    for key, arena in (data.get("instances") or {}).items():
        if not isinstance(arena, dict):
            continue
        arenas.append({"id": key, "world": world_of(arena.get("lobbylocation")), "mapName": arena.get("mapname"),
                       "teamSize": arena.get("maximumsize"), "teams": len(arena.get("bases") or {}),
                       "mode": arena.get("mode"), "modeValue": arena.get("modevalue")})
    kits = load_yaml(zf.read("plugins/TheBridge/kits.yml").decode("utf-8", "replace")) if zf else {}
    return {"arenas": arenas, "kitLevels": kits.get("Required-Level", {}),
            "enabledKits": sorted(k for k, v in (kits.get("Enabled-Game-Kits") or {}).items() if v)}


def buildbattle_section(old: Path):
    data = read_yaml(old / "minigame" / "plugins" / "BuildBattle" / "arenas.yml")
    arenas = []
    for key, arena in (data.get("instances") or {}).items():
        if not isinstance(arena, dict):
            continue
        arenas.append({"id": key, "world": world_of(arena.get("lobbylocation")), "mapName": arena.get("mapname"),
                       "type": arena.get("gametype"), "min": arena.get("minimumplayers"),
                       "max": arena.get("maximumplayers"), "plots": len(arena.get("plots") or {})})
    return arenas


def tntrun_section(old: Path):
    data = read_yaml(old / "minigame" / "plugins" / "ajTNTRun" / "arenas.yml")
    arenas = []
    for key, arena in (data.get("Arenas") or {}).items():
        if isinstance(arena, dict):
            start = arena.get("startloc") or {}
            arenas.append({"id": key, "world": start.get("world") if isinstance(start, dict) else None})
    lobby = data.get("mainlobby") or {}
    return {"arenas": arenas, "lobbyWorld": lobby.get("world") if isinstance(lobby, dict) else None}


def skywars_section(zf: zipfile.ZipFile | None):
    if not zf:
        return {}
    maps, kits, chests = [], [], []
    for name in zf.namelist():
        if name.startswith("plugins/Skywars/mapsData/") and name.endswith(".yml"):
            data = load_yaml(zf.read(name).decode("utf-8", "replace"))
            events = data.get("events") or {}
            enabled = sorted(k for k, v in events.items() if isinstance(v, dict) and v.get("enabled"))
            maps.append({"name": Path(name).stem, "displayName": data.get("displayname"),
                         "minPlayers": data.get("minplayers"), "events": enabled})
        elif name.startswith("plugins/Skywars/kits/") and name.endswith(".yml"):
            kits.append(Path(name).stem)
        elif re.match(r"plugins/Skywars/[a-z]*chest\.yml$", name):
            chests.append(Path(name).stem)
    return {"maps": maps, "kits": sorted(kits), "chestTables": sorted(chests)}


def menus_section(old: Path):
    menus = []
    for path in sorted((old / "minigame" / "plugins" / "DeluxeMenus" / "gui_menus").glob("*.yml")):
        data = read_yaml(path)
        items = data.get("items") or {}
        actions = Counter()
        for item in items.values():
            if not isinstance(item, dict):
                continue
            for key in ("left_click_commands", "right_click_commands", "click_commands"):
                for cmd in item.get(key) or []:
                    m = re.match(r"\[(\w+)\]\s*(\S*)", str(cmd))
                    if m and m.group(1) not in ("message", "sound", "close", "refresh"):
                        actions[f"{m.group(1)} {m.group(2)}".strip()] += 1
        menus.append({"file": path.name, "title": strip_codes(data.get("menu_title", "")),
                      "openCommand": data.get("open_command"), "items": len(items),
                      "actions": dict(actions.most_common(8))})
    return menus


def npcs_section(old: Path):
    data = read_yaml(old / "minigame" / "plugins" / "Citizens" / "saves.yml")
    npcs = []
    for npc_id, npc in (data.get("npc") or {}).items():
        if not isinstance(npc, dict):
            continue
        traits = npc.get("traits") or {}
        loc = traits.get("location") or {}
        cmds = [c.get("command") for c in ((traits.get("commandtrait") or {}).get("commands") or [])
                if isinstance(c, dict)]
        skin = traits.get("skintrait") or {}
        npcs.append({"id": str(npc_id), "name": strip_codes(npc.get("name", "")), "world": loc.get("world"),
                     "x": loc.get("x"), "y": loc.get("y"), "z": loc.get("z"), "yaw": loc.get("yaw"),
                     "type": traits.get("type"), "commands": cmds, "skinName": skin.get("skinName"),
                     "hasSignedSkin": bool(skin.get("signature") and skin.get("textureRaw"))})
    return npcs


def holograms_section(old: Path):
    holos = []
    for path in sorted((old / "minigame" / "plugins" / "DecentHolograms" / "holograms").glob("*.yml")):
        data = read_yaml(path)
        lines = [strip_codes(line.get("content", "")) for page in data.get("pages") or [] if isinstance(page, dict)
                 for line in page.get("lines") or [] if isinstance(line, dict)]
        holos.append({"name": path.stem, "world": world_of(data.get("location")), "location": data.get("location"),
                      "lines": lines})
    return holos


def pvp_section(old: Path):
    kit_src = (old / "pvp" / "folia-plugin" / "src" / "main" / "java" / "org" / "qoneq" / "folia" / "kit" / "PVPKit.java")
    kits = re.findall(r"^\s{4}([A-Z_]+)\(\"([^\"]+)\", Material\.([A-Z_]+)\)", kit_src.read_text(encoding="utf-8"), re.M)
    cos_src = (old / "pvp" / "shared-game" / "src" / "main" / "java" / "org" / "qoneq" / "folia" / "cosmetic" / "Cosmetic.java")
    cos = Counter(re.findall(r"CosmeticType\.([A-Z_]+)", cos_src.read_text(encoding="utf-8")))
    rank_src = (old / "pvp" / "shared-game" / "src" / "main" / "java" / "org" / "qoneq" / "folia" / "rank" / "Rank.java")
    ranks = re.findall(r"^\s{4}([A-Z]+)\(\"[^\"]*\", (-?\d+),", rank_src.read_text(encoding="utf-8"), re.M)
    return {"kits": [{"id": k, "display": d, "icon": m} for k, d, m in kits],
            "cosmeticsByType": dict(cos), "ranks": [{"id": r, "price": int(p)} for r, p in ranks]}


def gadgets_section(old: Path):
    base = old / "minigame" / "plugins" / "GadgetsMenu" / "Cosmetics"
    out = {}
    for path in sorted(base.glob("*.yml")):
        data = read_yaml(path)
        if isinstance(data, dict):
            out[path.stem] = sum(len(v) for v in data.values() if isinstance(v, dict))
    return out


def classify_maps(slime, bedwars, bridge, bb, tnt, sw, menu_maps):
    groups = defaultdict(list)
    bw_worlds = {a["world"].lower() for a in bedwars}
    bridge_worlds = {(a["world"] or "").lower() for a in bridge["arenas"]}
    bb_worlds = {(a["world"] or "").lower() for a in bb}
    tnt_worlds = {(a["world"] or "").lower() for a in tnt["arenas"]}
    sw_worlds = {m["name"].lower() for m in sw.get("maps", [])}
    lobbies = re.compile(r"^(bwlobby|swlobby\d*|tblobby\d*|tntlobby\d*|nice|pvplobby|kitpvplobby|lobby\d*)$", re.I)
    for name in slime:
        low = name.lower()
        if lobbies.match(low):
            groups["게임 로비"].append(name)
        elif low in bw_worlds:
            groups["BedWars (아레나 설정 있음)"].append(name)
        elif low in sw_worlds:
            groups["SkyWars (원본 맵)"].append(name)
        elif low in bridge_worlds:
            groups["Bridge (아레나 설정 있음)"].append(name)
        elif low in bb_worlds:
            groups["BuildBattle"].append(name)
        elif low in tnt_worlds:
            groups["TNT런"].append(name)
        elif low in menu_maps:
            groups["BedWars 메뉴에만 있음 (아레나 없음)"].append(name)
        elif re.search(r"(\dv\d|[34]v[34]v[34]v[34]|ranked|solo)$", low):
            groups["BedWars 형식 이름 (아레나·메뉴 없음)"].append(name)
        else:
            groups["기타"].append(name)
    return {k: sorted(v) for k, v in groups.items()}


def write_markdown(inv: dict, path: Path):
    L = []
    w = L.append
    w("# 콘텐츠 목록 (자동 생성)\n")
    w("`tools/content-import/inventory.py`가 옛 트리(`minigame/`, `pvp/`)와 원본 팩(`Lobby And Minigames.zip`)에서 읽어 만든다. 손으로 고치지 말고 다시 생성한다.\n")
    m = inv["maps"]
    w(f"## 맵\n\nslime 월드 {len(m['slime'])}개(압축 {m['slimeBytes'] / 1e6:.1f}MB) + 바닐라 월드: 로비 `lobby2`, PvP `lobby`·`kit_arena`·`duel_arena`.\n")
    w("| 분류 | 개수 | 맵 |\n|---|---:|---|")
    for group, names in sorted(inv["mapGroups"].items(), key=lambda kv: -len(kv[1])):
        w(f"| {group} | {len(names)} | {', '.join(names)} |")
    w("")
    bw = inv["bedwars"]
    w(f"## BedWars 아레나 ({len(bw)}개)\n")
    w("| 월드 | 그룹 | 표시 이름 | 팀 | 팀당 | 최소 | 팀 생성기 |\n|---|---|---|---:|---:|---:|---|")
    for a in bw:
        w(f"| {a['world']} | {a['group']} | {a['displayName']} | {a['teams']} | {a['maxInTeam']} | {a['minPlayers']} | {', '.join(a['teamGenerators'])} |")
    w("\n팀 섬의 Emerald 위치는 BedWars1058의 '에메랄드 포지' 업그레이드용 정상 항목이다.\n")
    odd = [a["world"] for a in bw if "Diamond" in a["teamGenerators"]]
    if odd:
        w(f"> 확인 필요: 팀 섬에 다이아몬드 생성기가 있는 아레나 {len(odd)}개 — {', '.join(odd)} (P4 골든 테스트에서 원본과 대조)\n")
    w(f"\nBedWars 맵 메뉴(solo/doubles/triples/squads/1v1)에 나오는 맵 이름: {len(inv['bedwarsMenuMaps'])}개.\n")
    sw = inv["skywars"]
    w(f"## SkyWars (원본 SkyWarsReloaded)\n\n맵 {len(sw.get('maps', []))}개, 킷 {', '.join(sw.get('kits', []))}, 상자 표 {', '.join(sw.get('chestTables', []))}.\n")
    w("| 맵 | 표시 이름 | 최소 인원 | 켜진 이벤트 |\n|---|---|---:|---|")
    for mp in sw.get("maps", []):
        w(f"| {mp['name']} | {mp['displayName']} | {mp['minPlayers']} | {', '.join(mp['events'])} |")
    br = inv["bridge"]
    w(f"\n## Bridge 아레나 ({len(br['arenas'])}개)\n")
    w("| ID | 월드 | 이름 | 팀당 | 팀 | 모드 | 목표 |\n|---|---|---|---:|---:|---|---:|")
    for a in br["arenas"]:
        w(f"| {a['id']} | {a['world']} | {a['mapName']} | {a['teamSize']} | {a['teams']} | {a['mode']} | {a['modeValue']} |")
    w(f"\n킷 레벨 조건: {br['kitLevels']}, 켜진 킷: {', '.join(br['enabledKits'])} (+ 기본 Bridge)\n")
    bb = inv["buildbattle"]
    w(f"## BuildBattle 아레나 ({len(bb)}개)\n")
    w("| ID | 월드 | 이름 | 종류 | 인원 | 플롯 |\n|---|---|---|---|---|---:|")
    for a in bb:
        w(f"| {a['id']} | {a['world']} | {a['mapName']} | {a['type']} | {a['min']}~{a['max']} | {a['plots']} |")
    tnt = inv["tntrun"]
    w(f"\n## TNT런\n\n아레나 {len(tnt['arenas'])}개({', '.join(str(a['id']) + '@' + str(a['world']) for a in tnt['arenas'])}), 로비 월드 `{tnt['lobbyWorld']}`.\n")
    menus = inv["menus"]
    w(f"## 메뉴 (DeluxeMenus {len(menus)}개 → Dialog로 변환)\n")
    w("| 파일 | 제목 | 여는 명령 | 항목 | 주요 동작 |\n|---|---|---|---:|---|")
    for mn in menus:
        acts = "; ".join(f"{k}×{v}" for k, v in mn["actions"].items())
        w(f"| {mn['file']} | {mn['title']} | {mn['openCommand'] or ''} | {mn['items']} | {acts} |")
    npcs = inv["npcs"]
    by_world = Counter(n["world"] for n in npcs)
    w(f"\n## NPC ({len(npcs)}기 → Mannequin)\n\n월드별: {', '.join(f'{k} {v}' for k, v in by_world.most_common())}. 서명된 스킨 보유 {sum(n['hasSignedSkin'] for n in npcs)}기.\n")
    w("| ID | 월드 | 이름 | 명령 |\n|---|---|---|---|")
    for n in sorted(npcs, key=lambda n: (str(n["world"]), int(n["id"]) if n["id"].isdigit() else 0)):
        w(f"| {n['id']} | {n['world']} | {n['name']} | {'; '.join(c for c in n['commands'] if c)} |")
    holos = inv["holograms"]
    w(f"\n## 홀로그램 ({len(holos)}개 → TextDisplay)\n")
    w("| 이름 | 월드 | 첫 줄들 |\n|---|---|---|")
    for h in holos:
        w(f"| {h['name']} | {h['world']} | {' / '.join(x for x in h['lines'][:3] if x)} |")
    pvp = inv["pvp"]
    w("\n## PvP\n")
    w(f"킷 {len(pvp['kits'])}종: {', '.join(k['display'] for k in pvp['kits'])}\n")
    w(f"랭크: {', '.join(r['id'] + (' ' + str(r['price']) + '코인' if r['price'] > 0 else '') for r in pvp['ranks'])}\n")
    w(f"치장(타입별 개수): {pvp['cosmeticsByType']}\n")
    w(f"\n## GadgetsMenu 꾸미기 (PvP 치장으로 흡수 대상)\n\n{inv['gadgets']}\n")
    w("\n## 운영진\n\n원본 팩 `ops.json`의 DarkCure·Oak20·Oak12·oak20stop은 팩 제작자 계정이다. 실제 운영진 정품 닉네임은 사용자에게 받는다.\n")
    path.write_text("\n".join(L) + "\n", encoding="utf-8", newline="\n")


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    parser = argparse.ArgumentParser()
    parser.add_argument("--old-root", type=Path, default=DEFAULT_OLD_ROOT)
    args = parser.parse_args()
    old = args.old_root
    pack = old / "Lobby And Minigames.zip"
    zf = zipfile.ZipFile(pack) if pack.exists() else None

    inv = {"maps": maps_section(old), "bedwars": bedwars_section(old), "bedwarsMenuMaps": bedwars_menu_maps(old),
           "bridge": bridge_section(old, zf), "buildbattle": buildbattle_section(old), "tntrun": tntrun_section(old),
           "skywars": skywars_section(zf), "menus": menus_section(old), "npcs": npcs_section(old),
           "holograms": holograms_section(old), "pvp": pvp_section(old), "gadgets": gadgets_section(old)}
    inv["mapGroups"] = classify_maps(inv["maps"]["slime"], inv["bedwars"], inv["bridge"], inv["buildbattle"],
                                     inv["tntrun"], inv["skywars"], set(inv["bedwarsMenuMaps"]))

    (REPO / "content").mkdir(exist_ok=True)
    (REPO / "content" / "inventory.json").write_text(json.dumps(inv, ensure_ascii=False, indent=2) + "\n",
                                                     encoding="utf-8", newline="\n")
    write_markdown(inv, REPO / "docs" / "CONTENT.md")
    print(f"maps {len(inv['maps']['slime'])}, bedwars arenas {len(inv['bedwars'])}, bridge {len(inv['bridge']['arenas'])}, "
          f"buildbattle {len(inv['buildbattle'])}, tntrun {len(inv['tntrun']['arenas'])}, skywars maps {len(inv['skywars'].get('maps', []))}, "
          f"menus {len(inv['menus'])}, npcs {len(inv['npcs'])}, holograms {len(inv['holograms'])}, pvp kits {len(inv['pvp']['kits'])}")
    for group, names in inv["mapGroups"].items():
        print(f"  {group}: {len(names)}")


if __name__ == "__main__":
    main()
