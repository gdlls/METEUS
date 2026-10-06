"""Convert the vanilla (Anvil) worlds we keep into slime templates in content/maps.

Each world is copied to a scratch server under %USERPROFILE%\\meteus-runtime\\convert, upgraded to the
server's data version with a plain boot of our server jar (--forceUpgrade, no modules), checked for
chunks the boot generated on its own, and then written as <target>.slime with the ASP importer.
The result is listed in content/maps/converted.json.

Usage: python tools/content-import/convert_worlds.py [--only lobby2,...] [--old-root PATH]
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import shutil
import struct
import subprocess
import sys
import time
import zipfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import nbt  # noqa: E402

REPO = Path(__file__).resolve().parents[2]
WORK = Path(os.environ["USERPROFILE"]) / "meteus-runtime" / "convert"
SERVER_JAR = REPO / "server" / "aspaper-server" / "build" / "libs" / "aspaper-paperclip-1.21.11-R0.1-SNAPSHOT-mojmap.jar"
IMPORTER_JAR = REPO / "server" / "importer" / "build" / "libs" / "importer-4.2.0-SNAPSHOT.jar"
EXPECTED_WORLD_VERSION = 4671  # 1.21.11

# target name -> (source relative to the old tree, what it is). "<zip>!<folder>" reads a folder inside a zip.
# The original sources are used, not the old servers' world folders: those were partly regenerated
# (lobby2 has proto chunks, the PvP server folders were filled by the default noise generator).
# A spawn (x, y, z) marks a world whose level.dat is broken (Minestom writes a truncated one); it gets
# tools/content-import/level-template.dat (1.21.11, void flat generator) with that spawn instead.
WORLDS = {
    "lobby2": ("Lobby And Minigames.zip!lobby2", "메인 로비(원본 1.8 팩 lobby2)", None),
    "pvp_lobby": ("pvp/folia-plugin/src/main/resources/maps/lobby", "PvP 허브(MeteusFolia 원본 맵)", (584, 89, -40)),
    "pvp_kit_arena": ("pvp/folia-plugin/src/main/resources/maps/kit_arena", "PvP 킷 아레나(MeteusFolia 원본 맵)", (311, 65, 497)),
}
LEVEL_TEMPLATE = Path(__file__).resolve().parent / "level-template.dat"
# Player and statistics data never belong in a template.
SKIP = {"playerdata", "stats", "advancements", "session.lock", "uid.dat", "paper-world.yml"}


def copy_source(old_root: Path, source_rel: str, world: Path):
    if "!" not in source_rel:
        shutil.copytree(old_root / source_rel, world, ignore=lambda d, names: [n for n in names if n in SKIP])
        return
    archive, folder = source_rel.split("!", 1)
    with zipfile.ZipFile(old_root / archive) as zf:  # read only
        prefix = folder.rstrip("/") + "/"
        for entry in zf.infolist():
            if entry.is_dir() or not entry.filename.startswith(prefix):
                continue
            relative = entry.filename[len(prefix):]
            if relative.split("/", 1)[0] in SKIP:
                continue
            target = world / relative
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(zf.read(entry))


def write_level_dat(world: Path, name: str, spawn: tuple[int, int, int]):
    root_name, root = nbt.read_gzip(LEVEL_TEMPLATE)
    data = root["Data"][1]
    data["LevelName"] = (nbt.STRING, name)
    data["spawn"][1]["pos"] = (nbt.INT_ARRAY, list(spawn))
    nbt.write_gzip(world / "level.dat", root, root_name)


def chunk_positions(world: Path) -> set[tuple[str, int]]:
    """(region file name, header index) of every stored chunk."""
    found = set()
    for region in (world / "region").glob("*.mca"):
        header = region.read_bytes()[:4096]
        found.update((region.name, i // 4) for i in range(0, len(header), 4) if header[i:i + 4] != b"\0\0\0\0")
    return found


def remove_chunks_except(world: Path, keep: set[tuple[str, int]]) -> int:
    """Clears the header entries of chunks that were not in the source world. The void generator makes
    them empty, but they must not end up in the template."""
    removed = 0
    for region in (world / "region").glob("*.mca"):
        data = bytearray(region.read_bytes())
        changed = False
        for index in range(1024):
            if data[index * 4:index * 4 + 4] != b"\0\0\0\0" and (region.name, index) not in keep:
                data[index * 4:index * 4 + 4] = b"\0\0\0\0"
                data[4096 + index * 4:4096 + index * 4 + 4] = b"\0\0\0\0"  # timestamp
                removed += 1
                changed = True
        if changed:
            region.write_bytes(bytes(data))
    return removed


def upgrade(name: str, world: Path, folder: Path):
    (folder / "eula.txt").write_text("eula=true\n", encoding="utf-8")
    (folder / "server.properties").write_text("\n".join([
        f"level-name={name}", "server-ip=127.0.0.1", "server-port=25699", "online-mode=false",
        "allow-nether=false", "generate-structures=false", "spawn-protection=0", "max-players=1",
        "view-distance=2", "simulation-distance=2", ""]), encoding="utf-8")
    (folder / "bukkit.yml").write_text("settings:\n  allow-end: false\n", encoding="utf-8")
    log = folder / "convert.log"
    with open(log, "w", encoding="utf-8") as out:
        proc = subprocess.Popen(["java", "-Xmx2G", "-Dfile.encoding=UTF-8", "-jar", str(SERVER_JAR), "--forceUpgrade", "--nogui"],
                                cwd=folder, stdin=subprocess.PIPE, stdout=out, stderr=subprocess.STDOUT)
        deadline = time.time() + 600
        while time.time() < deadline:
            text = log.read_text(encoding="utf-8", errors="replace")
            if "Done (" in text:
                break
            if proc.poll() is not None:
                raise SystemExit(f"{name}: server exited during upgrade (see {log})")
            time.sleep(1)
        else:
            proc.kill()
            raise SystemExit(f"{name}: upgrade timed out (see {log})")
        proc.stdin.write(b"stop\n")
        proc.stdin.flush()
        proc.wait(timeout=120)
    text = log.read_text(encoding="utf-8", errors="replace")
    errors = [l for l in text.splitlines() if "ERROR" in l or "Exception" in l]
    if errors:
        raise SystemExit(f"{name}: upgrade logged errors:\n" + "\n".join(errors[:10]))


def run_importer(world: Path, folder: Path):
    # Copy the tool next to the world (ASCII path) and add an SLF4J backend so skipped chunks are logged.
    jar = WORK / "importer.jar"
    shutil.copy2(IMPORTER_JAR, jar)
    classpath = [str(jar)]
    gradle_cache = Path(os.environ["USERPROFILE"]) / ".gradle" / "caches" / "modules-2" / "files-2.1" / "org.slf4j" / "slf4j-simple"
    backend = sorted(gradle_cache.glob("2.*/*/slf4j-simple-2.*.jar"))
    if backend:
        classpath.append(str(backend[-1]))
    log = folder / "import.log"
    with open(log, "w", encoding="utf-8") as out:
        subprocess.run(["java", "-Dasp.import.acceptProtoChunks=true", "-cp", os.pathsep.join(classpath),
                        "com.infernalsuite.asp.importer.SWMImporter", str(world), "--accept", "--print-error"],
                       check=True, stdout=out, stderr=subprocess.STDOUT)
    skipped = [l for l in log.read_text(encoding="utf-8", errors="replace").splitlines() if "ERROR" in l or "Exception" in l]
    if skipped:
        print(f"{world.name}: importer skipped {len(skipped)} chunks/entries, first: {skipped[0]}")


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    parser = argparse.ArgumentParser()
    parser.add_argument("--only")
    parser.add_argument("--old-root", type=Path, default=REPO.parent)
    args = parser.parse_args()
    for jar in (SERVER_JAR, IMPORTER_JAR):
        if not jar.exists():
            raise SystemExit(f"missing {jar}; build the server (createMojmapPaperclipJar) and :importer:shadowJar first")

    manifest_path = REPO / "content" / "maps" / "converted.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8")) if manifest_path.exists() else {}
    wanted = args.only.split(",") if args.only else list(WORLDS)
    for name in wanted:
        source_rel, what, spawn = WORLDS[name]
        folder = WORK / name
        if folder.exists():
            shutil.rmtree(folder)
        folder.mkdir(parents=True)
        world = folder / name
        copy_source(args.old_root, source_rel, world)
        if spawn:
            write_level_dat(world, name, spawn)
        (world / "data").mkdir(exist_ok=True)  # the legacy structure upgrade writes its index files here
        original = chunk_positions(world)
        upgrade(name, world, folder)
        removed = remove_chunks_except(world, original)
        if removed:
            print(f"{name}: removed {removed} chunks the upgrade boot generated around spawn")
        before = len(original)

        run_importer(world, folder)
        produced = folder / f"{name}.slime"
        data = produced.read_bytes()
        magic, fmt, version = struct.unpack(">HBi", data[:7])
        if magic != 0xB10B or version != EXPECTED_WORLD_VERSION:
            raise SystemExit(f"{name}: unexpected slime header magic={magic:#x} format={fmt} version={version}")
        target = REPO / "content" / "maps" / f"{name}.slime"
        shutil.copy2(produced, target)
        manifest[name] = {"source": source_rel, "what": what, "chunks": before, "slimeVersion": fmt,
                          "worldVersion": version, "size": len(data), "sha256": hashlib.sha256(data).hexdigest()}
        print(f"{name}: {before} chunks -> {target.name} ({len(data) / 1e6:.2f} MB, world version {version})")
    manifest_path.write_text(json.dumps(dict(sorted(manifest.items())), ensure_ascii=False, indent=2) + "\n",
                             encoding="utf-8", newline="\n")


if __name__ == "__main__":
    main()
