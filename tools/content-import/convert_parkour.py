"""HubParkour courses from the original pack (plugins/HubParkour/hp-storage.db) -> content/parkour.json.

Point types in hp_locations: 0 start plate, 1 end plate, 2 restart point, 3 checkpoint (checkno).
Each course lives in the world of its game lobby; a server runs the courses of the worlds it loads.
Rewards: the pack gave none for the Hub course and "done" (a placeholder) for BuildBattle, so none.

Usage: python tools/content-import/convert_parkour.py [--zip PATH]
"""
from __future__ import annotations

import argparse
import json
import sqlite3
import tempfile
import zipfile
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
NAMES = {"Hub": "로비 파쿠르", "BuildBattle": "빌드 배틀 파쿠르", "Bedwars": "배드워즈 파쿠르", "Skywarss": "스카이워즈 파쿠르"}
IDS = {"Hub": "hub", "BuildBattle": "buildbattle", "Bedwars": "bedwars", "Skywarss": "skywars"}


def point(row, facing=False):
    x, y, z, pitch, yaw = row
    p = {"x": x, "y": y, "z": z}
    if facing:
        p.update({"yaw": round(yaw % 360 - 360 if yaw % 360 > 180 else yaw % 360, 1), "pitch": round(pitch, 1)})
    return p


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--zip", default=str(REPO.parent / "Lobby And Minigames.zip"))
    source = Path(parser.parse_args().zip)
    with tempfile.TemporaryDirectory() as tmp:
        with zipfile.ZipFile(source) as z:
            db = Path(tmp) / "hp.db"
            db.write_bytes(z.read("plugins/HubParkour/hp-storage.db"))
        c = sqlite3.connect(db)
        courses = []
        for pid, name in c.execute("SELECT id, name FROM hp_parkours ORDER BY id"):
            rows = c.execute("SELECT type, x, y, z, pitch, yaw, checkno, world FROM hp_locations WHERE parkour_id = ?", (pid,)).fetchall()
            if not rows:
                continue
            by_type = {}
            checkpoints = []
            for t, x, y, z, pitch, yaw, checkno, world in rows:
                if t == 3:
                    checkpoints.append((checkno, (x, y, z, pitch, yaw)))
                else:
                    by_type[t] = (x, y, z, pitch, yaw)
            checkpoints.sort()
            courses.append({
                "id": IDS.get(name, name.lower()),
                "name": NAMES.get(name, name),
                "world": rows[0][7],
                "start": point(by_type[0]),
                "end": point(by_type[1]),
                "restart": point(by_type[2], facing=True),
                "checkpoints": [point(p, facing=True) for _, p in checkpoints],
            })
        c.close()
    out = REPO / "content" / "parkour.json"
    out.write_text(json.dumps({"courses": courses}, ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="\n")
    print(f"wrote {out.relative_to(REPO)}: " + ", ".join(f"{c['id']}@{c['world']} ({len(c['checkpoints'])} checkpoints)" for c in courses))


if __name__ == "__main__":
    main()
