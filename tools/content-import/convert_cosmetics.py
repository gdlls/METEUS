"""PvP cosmetics (MeteusFolia) as data: the Cosmetic enum and the kill message styles.

Every server reads content/cosmetics.json; later cosmetic types (hats, banners, cages ...) are added
to the same file. The unused ITEM_SKIN entry is dropped (no code ever applied it).

Usage: python tools/content-import/convert_cosmetics.py [--old-root PATH]
"""
from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from legacy import to_minimessage  # noqa: E402

REPO = Path(__file__).resolve().parents[2]
ENUM = "pvp/shared-game/src/main/java/org/qoneq/folia/cosmetic/Cosmetic.java"
KILLS = "pvp/shared-game/src/main/java/org/qoneq/folia/manager/KillMessageManager.java"

ENTRY = re.compile(r'^\s*(\w+)\("([^"]+)", CosmeticType\.(\w+), (\d+), Rank\.(\w+), Material\.(\w+), (?:Particle\.(\w+)|null)\)', re.M)
STYLE = re.compile(r'^\s*(\w+)\("([^"]+)", Rank\.(\w+), "([^"]+)"\)', re.M)
# Dust particles need a colour; the PvP server spawned them without one (Paper rejects that).
DUST = {"TRAIL_REDSTONE": "#FF3333", "KILL_BLOOD": "#AA0000"}


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--old-root", default=str(REPO.parent))
    old = Path(parser.parse_args().old_root)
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
    out = REPO / "content" / "cosmetics.json"
    out.write_text(json.dumps({"cosmetics": cosmetics}, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    by_type: dict[str, int] = {}
    for c in cosmetics:
        by_type[c["type"]] = by_type.get(c["type"], 0) + 1
    print(f"wrote {out.relative_to(REPO)}: {by_type}")


if __name__ == "__main__":
    main()
