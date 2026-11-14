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
    "grim": [(
        # Floodgate's org.geysermc:common snapshot is no longer in any repository (and was never cached). Grim only
        # calls FloodgateApi.isFloodgatePlayer; Guava and jsr305 came to its compile class path through that module
        # (compile only: Paper provides Guava at run time), so they are named directly.
        "common/build.gradle.kts",
        "    compileOnly(libs.floodgate.api)\n",
        "    compileOnly(libs.floodgate.api) {\n"
        "        exclude(group = \"org.geysermc\", module = \"common\") // METEUS: that snapshot is gone\n"
        "    }\n"
        "    compileOnly(\"com.google.guava:guava:33.3.1-jre\") // METEUS: came through org.geysermc:common\n"
        "    compileOnly(\"com.google.code.findbugs:jsr305:3.0.2\") // METEUS: came through org.geysermc:common\n",
    ), (
        # the overlaid PacketEvents encoder (vendor/overlays/grim) is compiled here and needs Netty like common does
        "bukkit/build.gradle.kts",
        "    compileOnly(libs.paper.api)\n",
        "    compileOnly(libs.paper.api)\n    compileOnly(libs.netty) // METEUS: overlaid PacketEvents encoder\n",
    ), (
        "common/src/main/java/ac/grim/grimac/manager/CheckManager.java",
        "".join(line + "\n" for line in [
            "    public void onPacketSend(final PacketSendEvent packet) {",
            "        for (PacketCheck check : prePredictionChecksValues) {",
            "            check.onPacketSend(packet);",
            "        }",
            "        for (PacketCheck check : packetChecksValues) {",
            "            check.onPacketSend(packet);",
            "        }",
            "        for (PostPredictionCheck check : postPredictionChecksValues) {",
            "            check.onPacketSend(packet);",
            "        }",
            "        for (BlockPlaceCheck check : blockPlaceChecksValues) {",
            "            check.onPacketSend(packet);",
            "        }",
            "        for (BlockBreakCheck check : blockBreakChecksValues) {",
            "            check.onPacketSend(packet);",
            "        }",
            "    }",
        ]),
        "".join(line + "\n" for line in [
            "    // METEUS: outbound checks routed per packet type, same order (ac.grim.grimac.utils.meteus.MeteusSendRouting)",
            "    private ac.grim.grimac.utils.meteus.MeteusSendRouting.CheckRoutes meteusSendChecks;",
            "",
            "    public void onPacketSend(final PacketSendEvent packet) {",
            "        ac.grim.grimac.utils.meteus.MeteusSendRouting.CheckRoutes routes = this.meteusSendChecks;",
            "        if (routes == null) {",
            "            routes = this.meteusSendChecks = new ac.grim.grimac.utils.meteus.MeteusSendRouting.CheckRoutes(",
            "                prePredictionChecksValues, packetChecksValues, postPredictionChecksValues, blockPlaceChecksValues, blockBreakChecksValues);",
            "        }",
            "        routes.send(packet);",
            "    }",
        ]),
    )],
}
MANIFEST_SEP = "\n"

# Whole files laid over a vendor source tree before its build (vendor/overlays/<id>/<path in the tree>): new files,
# or replacements of library classes the vendor shades (its own classes win in its shaded jar). The files copied by the
# previous run are listed in <source>/.meteus-overlay and removed first, so dropping an overlay drops its file.
OVERLAYS = REPO / "vendor" / "overlays"


def apply_overlay(vendor_id: str, source: Path):
    manifest = source / ".meteus-overlay"
    if manifest.exists():
        for rel in manifest.read_text(encoding="utf-8").splitlines():
            (source / rel).unlink(missing_ok=True)
        manifest.unlink()
    root = OVERLAYS / vendor_id
    if not root.is_dir():
        return
    copied = []
    for path in sorted(root.rglob("*")):
        if path.is_file():
            rel = path.relative_to(root).as_posix()
            target = source / rel
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(path, target)
            copied.append(rel)
    manifest.write_text(MANIFEST_SEP.join(copied) + MANIFEST_SEP, encoding="utf-8")
    print(f"{vendor_id}: overlay {len(copied)} files")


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
    parser.add_argument("--only", help="build only these vendors (comma separated); the others are collected as built")
    args = parser.parse_args()

    prepare_sources()
    out = REPO / "vendor"
    out.mkdir(exist_ok=True)
    sums, notes = [], []
    for vendor_id, (folder, task, pattern) in VENDORS.items():
        source = WORK / folder
        apply_source_edits(vendor_id, source)
        apply_overlay(vendor_id, source)
        if not args.skip_build and (not args.only or vendor_id in args.only.split(",")):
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
