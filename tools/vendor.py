"""Build the third-party modules we embed (ViaVersion, ViaBackwards, Grim) from source and
put them into vendor/ as <id>.jar with vendor/SHA256SUMS.

Sources live outside the repo under %USERPROFILE%\\meteus-runtime\\vendor-src (ASCII path):
- viaversion / viabackwards 5.11.0: copied from the old tree (agc-plugins/, unmodified upstream)
- grim v2.3.73: git clone of https://github.com/GrimAnticheat/Grim (bukkit module only)

Usage: python tools/vendor.py [--skip-build]
"""
from __future__ import annotations

import argparse
import hashlib
import os
import shutil
import subprocess
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]
WORK = Path(os.environ["USERPROFILE"]) / "meteus-runtime" / "vendor-src"
OLD_PLUGINS = REPO.parent / "agc-plugins"

VENDORS = {
    # id: (source dir name, gradle task, built jar glob relative to source)
    "viaversion": ("viaversion", ["build", "-x", "test", "-x", "javadoc"], "build/libs/ViaVersion-*.jar"),
    "viabackwards": ("viabackwards", ["build", "-x", "test", "-x", "javadoc"], "build/libs/ViaBackwards-*.jar"),
    "grim": ("grim", [":bukkit:shadowJar", "-x", "test"], "bukkit/build/libs/grimac-bukkit-*.jar"),
    "worldedit": ("worldedit", [":worldedit-bukkit:shadowJar", "-x", "test", "-x", "check"], "worldedit-bukkit/build/libs/worldedit-bukkit-*-dist.jar"),
}
GRIM_TAG = "v2.3.73"

# Exact-text edits applied to the vendor sources before building (each must match once or already be applied).
SOURCE_EDITS = {
    "viaversion": [(
        "common/src/main/java/com/viaversion/viaversion/protocol/ProtocolManagerImpl.java",
        "    public void shutdownLoaderExecutor() {\n        Preconditions.checkArgument(!mappingsLoaded);\n",
        "    public synchronized void shutdownLoaderExecutor() {\n"
        "        // METEUS: checkForMappingCompletion only holds the read lock, so the server-loaded task and\n"
        "        // the last loader can both get here; the second caller has nothing left to do.\n"
        "        if (mappingsLoaded) {\n            return;\n        }\n",
    )],
}


def apply_source_edits(vendor_id: str, source: Path):
    for rel, old, new in SOURCE_EDITS.get(vendor_id, []):
        path = source / rel
        raw = path.read_bytes().decode("utf-8")
        crlf = "\r\n" in raw
        text = raw.replace("\r\n", "\n")
        if new in text:
            continue
        if text.count(old) != 1:
            raise SystemExit(f"{vendor_id}: edit target not found once in {rel}")
        text = text.replace(old, new)
        path.write_bytes((text.replace("\n", "\r\n") if crlf else text).encode("utf-8"))
        print(f"{vendor_id}: applied edit to {rel}")


def run(cmd, cwd):
    print("+", " ".join(cmd), f"(in {cwd})")
    subprocess.run(cmd, cwd=cwd, check=True, shell=(os.name == "nt"))


def prepare_sources():
    WORK.mkdir(parents=True, exist_ok=True)
    for name in ("viaversion", "viabackwards"):
        target = WORK / name
        if not target.exists():
            shutil.copytree(OLD_PLUGINS / name, target, ignore=shutil.ignore_patterns("build", ".gradle", "out", "*.iml"))
    we_target = WORK / "worldedit"
    if not we_target.exists():
        shutil.copytree(OLD_PLUGINS / "worldedit", we_target, ignore=shutil.ignore_patterns(".gradle", "out", "*.iml"))
    grim = WORK / "grim"
    if not grim.exists():
        run(["git", "clone", "-q", "--depth", "1", "--branch", GRIM_TAG, "https://github.com/GrimAnticheat/Grim.git", str(grim)], WORK)


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    parser = argparse.ArgumentParser()
    parser.add_argument("--skip-build", action="store_true", help="only collect already built jars")
    args = parser.parse_args()

    prepare_sources()
    out = REPO / "vendor"
    out.mkdir(exist_ok=True)
    sums, notes = [], []
    for vendor_id, (folder, task, pattern) in VENDORS.items():
        source = WORK / folder
        apply_source_edits(vendor_id, source)
        if not args.skip_build:
            run([str(source / ("gradlew.bat" if os.name == "nt" else "gradlew")), "--console=plain", *task], source)
        jars = sorted(p for p in source.glob(pattern) if "sources" not in p.name and "unshaded" not in p.name)
        if len(jars) != 1:
            raise SystemExit(f"{vendor_id}: expected one jar for {pattern}, found {jars}")
        target = out / f"{vendor_id}.jar"
        shutil.copy2(jars[0], target)
        digest = hashlib.sha256(target.read_bytes()).hexdigest()
        sums.append(f"{digest}  {target.name}")
        commit = ""
        if (source / ".git").exists():
            commit = subprocess.run(["git", "rev-parse", "--short", "HEAD"], cwd=source, capture_output=True, text=True).stdout.strip()
        notes.append(f"| {vendor_id} | {jars[0].name} | {commit or 'agc-plugins copy (upstream 5.11.0)'} | {digest[:16]}… |")
        print(f"{vendor_id}: {jars[0].name} -> {target.name} ({target.stat().st_size / 1e6:.1f} MB)")
    # The proxy jar is not a server module, so it lives in vendor/proxy/ (Velocity 4.1.1 from the old tree).
    proxy = out / "proxy" / "velocity.jar"
    proxy.parent.mkdir(exist_ok=True)
    if not proxy.exists():
        shutil.copy2(REPO.parent / "velocity" / "velocity.jar", proxy)
    sums.append(f"{hashlib.sha256(proxy.read_bytes()).hexdigest()}  proxy/velocity.jar")
    notes.append("| velocity (프록시) | velocity.jar 4.1.1 | 옛 트리 velocity/ | — |")
    (out / "SHA256SUMS").write_text("\n".join(sums) + "\n", encoding="utf-8", newline="\n")
    (out / "SOURCES.md").write_text(
        "# vendor\n\n`tools/vendor.py`가 소스에서 빌드해 넣는다(JAR은 git 제외, `SHA256SUMS`로 검증).\n\n"
        "| 모듈 | 빌드 산출물 | 소스 | SHA-256 |\n|---|---|---|---|\n" + "\n".join(notes) + "\n",
        encoding="utf-8", newline="\n")


if __name__ == "__main__":
    main()
