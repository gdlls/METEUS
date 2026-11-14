"""Build the METEUS proxy jar: vendor/proxy/velocity.jar (Velocity 4.1.1, untouched) with the classes under
proxy-patch/src compiled against it and put in place of the original classes.

  python tools/proxy_patch.py            # -> vendor/proxy/velocity-meteus.jar (+ .json report)

Every other entry of the original jar is copied byte for byte. New classes may only live in packages whose classes
are replaced (they are package-private helpers of those classes). deploy/network.json "proxy.jar" names the jar the
launcher starts; `run.py start --proxy-stock` starts the original instead.
"""
from __future__ import annotations

import hashlib
import json
import shutil
import subprocess
import sys
import tempfile
import zipfile
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]
SOURCE_JAR = REPO / "vendor" / "proxy" / "velocity.jar"
SOURCES = REPO / "proxy-patch" / "src"
OUTPUT = REPO / "vendor" / "proxy" / "velocity-meteus.jar"
STAMP = (1980, 2, 1, 0, 0, 0)


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for block in iter(lambda: handle.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


NATIVE_SOURCE = REPO / "proxy-patch" / "native" / "meteus_cfb8.c"
NATIVE_RESOURCE = "windows_x86_64/meteus-cfb8.dll"


def build_native(temp: Path) -> bytes:
    """The AES-NI CFB8 library (no C runtime, no imports), built with the MinGW gcc on PATH."""
    gcc = shutil.which("gcc")
    if not gcc:
        raise SystemExit("gcc (MinGW-w64) not found: needed for proxy-patch/native/meteus_cfb8.c")
    dll = temp / "meteus-cfb8.dll"
    subprocess.run([gcc, "-O2", "-maes", "-msse4.1", "-shared", "-nostdlib", "-Wl,--entry,DllMainEntry", "-s",
                    "-o", str(dll), str(NATIVE_SOURCE), "-lkernel32"], check=True)
    return dll.read_bytes()


def main() -> int:
    sys.stdout.reconfigure(encoding="utf-8")
    sources = sorted(SOURCES.rglob("*.java"))
    if not sources:
        raise SystemExit(f"no sources under {SOURCES}")
    with tempfile.TemporaryDirectory() as temp:
        native = build_native(Path(temp))
        classes = Path(temp) / "classes"
        classes.mkdir()
        subprocess.run(["javac", "--release", "25", "-nowarn", "-encoding", "UTF-8", "-cp", str(SOURCE_JAR),
                        "-d", str(classes), *map(str, sources)], check=True)
        compiled = {path.relative_to(classes).as_posix(): path.read_bytes() for path in classes.rglob("*.class")}
        with zipfile.ZipFile(SOURCE_JAR) as original:
            names = set(original.namelist())
            added = sorted(name for name in compiled if name not in names)
            packages = {name.rsplit("/", 1)[0] for name in compiled if name in names}
            stray = [name for name in added if name.rsplit("/", 1)[0] not in packages]
            if stray:
                raise SystemExit(f"new classes outside the patched packages: {stray}")
            # inner classes of a replaced class that the new source no longer has must not survive
            replaced_outer = {name[:-len(".class")] for name in compiled if name in names and "$" not in name}
            dropped = sorted(name for name in names if name.endswith(".class") and "$" in name
                             and name.split("$", 1)[0] in replaced_outer and name not in compiled)
            partial = OUTPUT.with_suffix(".jar.partial")
            with zipfile.ZipFile(partial, "w", zipfile.ZIP_DEFLATED) as patched:
                for info in original.infolist():
                    if info.filename in dropped:
                        continue
                    data = compiled.get(info.filename)
                    patched.writestr(info, original.read(info.filename) if data is None else data)
                for name in added:
                    patched.writestr(zipfile.ZipInfo(name, date_time=STAMP), compiled[name])
                patched.writestr(zipfile.ZipInfo(NATIVE_RESOURCE, date_time=STAMP), native)
            shutil.move(partial, OUTPUT)
    report = {
        "jar": OUTPUT.relative_to(REPO).as_posix(), "sha256": sha256(OUTPUT),
        "source": SOURCE_JAR.relative_to(REPO).as_posix(), "sourceSha256": sha256(SOURCE_JAR),
        "replacedClasses": sorted(name for name in compiled if name not in added),
        "addedClasses": added, "droppedClasses": dropped,
        "native": {NATIVE_RESOURCE: hashlib.sha256(native).hexdigest()},
    }
    OUTPUT.with_suffix(".json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(report, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
