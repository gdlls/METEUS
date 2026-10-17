"""Scan or fix 1.8 item ids left in the slime maps' block entities and entities (D28).

The old tree's maps were converted without the 1.13 item flattening for stacks inside chests,
hoppers, jukeboxes, item frames and armour stands; 1.21.11 drops such stacks with a
"Serialization errors" warning on every load. This runs SlimeItems.java (the ASP reader/serializer
from server/core) with legacy-items.txt.

Usage: python tools/slime/slime_items.py scan|fix [--maps DIR]
"""
from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[1]
GRADLE = Path(os.environ["USERPROFILE"]) / ".gradle" / "caches" / "modules-2" / "files-2.1"
BOT_RUNTIME = Path(os.environ.get("METEUS_BOT_RUNTIME", Path(os.environ["USERPROFILE"]) / "meteus-runtime" / "bot-runtime"))
LIBS = [("net.kyori", "adventure-nbt", "4.26.1"), ("net.kyori", "adventure-key", "4.26.1"), ("net.kyori", "adventure-api", "4.26.1"),
        ("net.kyori", "examination-api", "1.3.0"), ("net.kyori", "examination-string", "1.3.0"),
        ("com.github.luben", "zstd-jni", "1.5.7-15"), ("it.unimi.dsi", "fastutil", "8.5.18")]


def jar(group: str, name: str, version: str | None) -> Path:
    base = GRADLE / group / name
    versions = [base / version] if version else sorted(base.iterdir())
    for v in reversed(versions):
        for f in sorted(v.glob(f"*/{name}-*.jar")):
            if not f.name.endswith(("-sources.jar", "-javadoc.jar")):
                return f
    raise SystemExit(f"missing {group}:{name}:{version} in the Gradle cache (build server/ once)")


def classpath() -> str:
    server = REPO / "server"
    parts = [server / "core" / "build" / "libs" / "core-1.21.11-SNAPSHOT.jar", server / "api" / "build" / "libs" / "api-4.2.0-SNAPSHOT.jar",
             server / "aspaper-api" / "build" / "libs" / "aspaper-api-1.21.11-R0.1-SNAPSHOT.jar"]
    for p in parts:
        if not p.exists():
            raise SystemExit(f"missing {p} (build server/ first)")
    parts += [jar(*lib) for lib in LIBS] + [jar("com.google.guava", "guava", None), jar("org.slf4j", "slf4j-api", None)]
    return os.pathsep.join(str(p) for p in parts)


def valid_items() -> Path:
    data = BOT_RUNTIME / "node_modules" / "minecraft-data" / "minecraft-data" / "data" / "dataPaths.json"
    paths = json.loads(data.read_text(encoding="utf-8"))["pc"]["1.21.11"]["items"]
    items = json.loads((data.parent / paths / "items.json").read_text(encoding="utf-8"))
    out = Path(tempfile.gettempdir()) / "meteus-items-1.21.11.txt"
    out.write_text("\n".join(i["name"] for i in items) + "\n", encoding="utf-8")
    return out


def run(mode: str, maps: Path) -> int:
    args = ["java", "--enable-native-access=ALL-UNNAMED", "-cp", classpath(), str(HERE / "SlimeItems.java"), mode, str(maps), str(valid_items())]
    if mode == "fix":
        args.append(str(HERE / "legacy-items.txt"))
    proc = subprocess.run(args, capture_output=True, text=True, encoding="utf-8", errors="replace")
    sys.stdout.write("".join(l + "\n" for l in proc.stdout.splitlines()))
    if proc.returncode != 0:
        sys.stderr.write(proc.stderr)
    return proc.returncode


def main() -> None:
    sys.stdout.reconfigure(encoding="utf-8")
    parser = argparse.ArgumentParser()
    parser.add_argument("mode", choices=["scan", "fix"])
    parser.add_argument("--maps", type=Path, default=REPO / "content" / "maps")
    args = parser.parse_args()
    raise SystemExit(run(args.mode, args.maps))


if __name__ == "__main__":
    main()
