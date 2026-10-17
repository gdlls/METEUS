"""Copy the usable slime maps from the old tree into content/maps and write a manifest.

A map is usable when it starts with the slime magic (0xB10B). The original 1.8 pack already
shipped 23 maps that are all zero bytes; they are listed in the manifest as excluded. After copying,
1.8 item ids left in block entities are mapped (tools/slime, D28); the manifest hashes are the sources'.

Usage: python tools/content-import/import_maps.py [--old-root PATH]
"""
from __future__ import annotations

import argparse
import hashlib
import json
import shutil
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
SLIME_MAGIC = b"\xb1\x0b"


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    parser = argparse.ArgumentParser()
    parser.add_argument("--old-root", type=Path, default=REPO.parent)
    args = parser.parse_args()
    source = args.old_root / "minigame" / "slime_worlds"
    target = REPO / "content" / "maps"
    target.mkdir(parents=True, exist_ok=True)

    imported, excluded = [], []
    for path in sorted(source.glob("*.slime")):
        data = path.read_bytes()
        if data[:2] != SLIME_MAGIC:
            excluded.append({"name": path.stem, "size": len(data),
                             "reason": "all zero bytes" if not any(data) else f"bad header {data[:4].hex()}"})
            continue
        destination = target / path.name
        if not destination.exists() or destination.read_bytes() != data:
            shutil.copy2(path, destination)
        imported.append({"name": path.stem, "size": len(data), "slimeVersion": data[2],
                         "sha256": hashlib.sha256(data).hexdigest()})

    manifest = {"source": "minigame/slime_worlds (old tree)", "imported": imported, "excluded": excluded}
    (target / "manifest.json").write_text(json.dumps(manifest, ensure_ascii=False, indent=2) + "\n",
                                          encoding="utf-8", newline="\n")
    print(f"imported {len(imported)} maps ({sum(m['size'] for m in imported) / 1e6:.1f} MB), excluded {len(excluded)}")
    for item in excluded:
        print(f"  excluded {item['name']}: {item['reason']}")
    # The old maps keep 1.8 item ids inside chests, hoppers, jukeboxes and frames (D28): map them.
    sys.path.insert(0, str(REPO / "tools" / "slime"))
    import slime_items
    if slime_items.run("fix", target) != 0:
        raise SystemExit("fixing legacy item ids failed")


if __name__ == "__main__":
    main()
