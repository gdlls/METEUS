"""Create deploy/templates/common from the default config files a fresh server writes,
applying the Meteus settings as explicit, line-level edits (so every change is reviewable).

Usage: python tools/make_templates.py --from <instance dir of a fresh boot with core+Via+Grim>
Each edit must match exactly once; a changed default upstream makes the script fail loudly.
"""
from __future__ import annotations

import argparse
import shutil
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]
OUT = REPO / "deploy" / "templates" / "common"

# file -> list of (old, new) exact text edits
EDITS: dict[str, list[tuple[str, str]]] = {
    "bukkit.yml": [
        ("  allow-end: true", "  allow-end: false"),
        # no natural mob spawning anywhere (arenas, lobby and PvP spawn nothing on their own)
        ("  monsters: 70\n  animals: 10\n  water-animals: 5\n  water-ambient: 20\n  water-underground-creature: 5\n  axolotls: 5\n  ambient: 15",
         "  monsters: 0\n  animals: 0\n  water-animals: 0\n  water-ambient: 0\n  water-underground-creature: 0\n  axolotls: 0\n  ambient: 0"),
        # worlds are read-only slime templates or clones: no periodic chunk saving
        ("  autosave: 6000", "  autosave: -1"),
    ],
    "spigot.yml": [
        # every advancement is unloaded, so no criteria run on inventory/movement; toasts are our packets
        ("advancements:\n  disable-saving: false\n  disabled:\n  - minecraft:story/disabled",
         "advancements:\n  disable-saving: true\n  disabled:\n  - '*'"),
        # player state lives in PostgreSQL; vanilla player files and stats are not written
        ("players:\n  disable-saving: false", "players:\n  disable-saving: true"),
        ("stats:\n  disable-saving: false", "stats:\n  disable-saving: true"),
        ("  log-villager-deaths: true", "  log-villager-deaths: false"),
    ],
    "config/paper-global.yml": [
        ("  velocity:\n    enabled: false\n    online-mode: true\n    secret: ''",
         "  velocity:\n    enabled: true\n    online-mode: true\n    secret: '${FORWARDING_SECRET}'"),
        ("update-checker:\n  enabled: true", "update-checker:\n  enabled: false"),
    ],
    "plugins/ViaVersion/config.yml": [
        ("check-for-updates: true", "check-for-updates: false"),
        # supported clients: 1.20.4 (protocol 765) to 1.21.11
        ("block-versions: []", "block-versions: ['<1.20.3']"),
        ("block-disconnect-msg: You are using an unsupported Minecraft version!",
         "block-disconnect-msg: '지원하지 않는 버전입니다. 1.20.4 이상으로 접속해 주세요.'"),
    ],
    "plugins/GrimAC/config.yml": [
        ("check-for-updates: true", "check-for-updates: false"),
    ],
    "plugins/bStats/config.yml": [
        ("enabled: true", "enabled: false"),
    ],
    "plugins/spark/config.json": [
        ('"backgroundProfiler": true', '"backgroundProfiler": false'),
    ],
}
COPY_ONLY = ["config/paper-world-defaults.yml", "plugins/ViaBackwards/config.yml", "plugins/GrimAC/messages.yml",
             "plugins/GrimAC/punishments.yml", "plugins/GrimAC/discord.yml"]


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    parser = argparse.ArgumentParser()
    parser.add_argument("--from", dest="source", required=True, type=Path)
    args = parser.parse_args()
    if OUT.exists():
        shutil.rmtree(OUT)
    for rel, edits in EDITS.items():
        text = (args.source / rel).read_text(encoding="utf-8").replace("\r\n", "\n")
        for old, new in edits:
            count = text.count(old)
            if count != 1:
                raise SystemExit(f"{rel}: expected exactly one match for {old!r}, found {count}")
            text = text.replace(old, new)
        if rel == "plugins/bStats/config.yml":
            text = "\n".join(l for l in text.split("\n") if not l.startswith("serverUuid:")) # no fixed id
        target = OUT / rel
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(text, encoding="utf-8", newline="\n")
        print(f"{rel}: {len(edits)} edits")
    for rel in COPY_ONLY:
        target = OUT / rel
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text((args.source / rel).read_text(encoding="utf-8").replace("\r\n", "\n"), encoding="utf-8", newline="\n")
        print(f"{rel}: copied")


if __name__ == "__main__":
    main()
