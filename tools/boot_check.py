"""Boot a server jar in a scratch instance, wait for "Done", stop it cleanly, and report problems.

Functional check only (no timing judgement). Usage:
  python tools/boot_check.py --jar <paperclip.jar> [--instance NAME] [--port 25801]
        [--jvm-arg -Dmeteus.role=lobby ...] [--modules-dir DIR] [--timeout 240]
Exit code 0 when the server reached "Done", stopped cleanly and logged no ERROR lines
(other than the ones listed with --allow-error).
"""
from __future__ import annotations

import argparse
import os
import re
import shutil
import subprocess
import sys
import threading
import time
from pathlib import Path

RUNTIME = Path(os.environ["USERPROFILE"]) / "meteus-runtime" / "instances"

FLAT_LAYERS = ('{"layers"\\:[{"block"\\:"minecraft\\:bedrock","height"\\:1},'
               '{"block"\\:"minecraft\\:grass_block","height"\\:1}],"biome"\\:"minecraft\\:plains"}')

SERVER_PROPERTIES = """online-mode=false
server-port={port}
server-ip=127.0.0.1
level-type=minecraft\\:flat
generator-settings=""" + FLAT_LAYERS.replace("{", "{{").replace("}", "}}") + """
generate-structures=false
spawn-protection=0
view-distance=10
simulation-distance=10
max-players=50
motd=meteus boot check
enable-command-block=false
sync-chunk-writes=false
"""


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    parser = argparse.ArgumentParser()
    parser.add_argument("--jar", required=True, type=Path)
    parser.add_argument("--instance", default="boot-check")
    parser.add_argument("--port", type=int, default=25801)
    parser.add_argument("--jvm-arg", action="append", default=[])
    parser.add_argument("--modules-dir", type=Path)
    parser.add_argument("--timeout", type=int, default=240)
    parser.add_argument("--keep", action="store_true", help="keep the instance directory")
    parser.add_argument("--allow-error", action="append", default=[], help="regex of ERROR lines to ignore")
    parser.add_argument("--command", action="append", default=[], help="console command to run after Done")
    parser.add_argument("--put-plugin", type=Path, help="copy this file into plugins/ (negative tests)")
    parser.add_argument("--expect-fail", help="regex that must appear in the log; the server must not reach Done")
    args = parser.parse_args()

    instance = RUNTIME / args.instance
    if instance.exists():
        shutil.rmtree(instance)
    instance.mkdir(parents=True)
    if args.put_plugin:
        (instance / "plugins").mkdir()
        shutil.copy2(args.put_plugin, instance / "plugins" / args.put_plugin.name)
    (instance / "eula.txt").write_text("eula=true\n", encoding="utf-8")
    (instance / "server.properties").write_text(SERVER_PROPERTIES.format(port=args.port), encoding="utf-8")

    cmd = ["java", "-Xms1G", "-Xmx2G", "-Dfile.encoding=UTF-8", "-Dpaper.disableChannelLimit=true"]
    if args.modules_dir:
        cmd.append(f"-Dmeteus.modules.dir={args.modules_dir.resolve()}")
    cmd += args.jvm_arg
    cmd += ["-jar", str(args.jar.resolve()), "--nogui"]
    print("starting:", " ".join(cmd))
    started = time.monotonic()
    proc = subprocess.Popen(cmd, cwd=instance, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                            stderr=subprocess.STDOUT, text=True, encoding="utf-8", errors="replace")
    lines: list[str] = []
    done = threading.Event()

    def reader():
        for line in proc.stdout:
            lines.append(line.rstrip("\n"))
            if re.search(r"Done \([\d.,]+s\)!", line):
                done.set()
    thread = threading.Thread(target=reader, daemon=True)
    thread.start()

    reached = done.wait(args.timeout)
    boot_seconds = time.monotonic() - started
    if reached:
        for command in args.command:
            proc.stdin.write(command + "\n")
            proc.stdin.flush()
            time.sleep(2)
        proc.stdin.write("stop\n")
        proc.stdin.flush()
    try:
        code = proc.wait(timeout=120)
    except subprocess.TimeoutExpired:
        proc.kill()
        code = -9
    thread.join(timeout=5)

    if args.expect_fail:
        matched = any(re.search(args.expect_fail, l) for l in lines)
        (instance / "boot-check.log").write_text("\n".join(lines) + "\n", encoding="utf-8")
        print(f"expected failure: reached Done {reached}, pattern found {matched}, exit code {code}")
        sys.exit(0 if matched and not reached else 1)

    allow = [re.compile(p) for p in args.allow_error]
    errors = [l for l in lines if re.search(r"(\bERROR\]|/ERROR\]|Exception|Error occurred while enabling)", l)
              and not any(a.search(l) for a in allow)]
    warns = [l for l in lines if "WARN]" in l]
    # MEPER deployment checks (server/MEPER-IMPORT.md): the JDK 25 C2 crash workaround must be active.
    if reached and not any("JIT workaround:" in l for l in lines):
        errors.append("JIT workaround line missing (MeperJitWorkarounds did not install its C2 exclusion)")
    (instance / "boot-check.log").write_text("\n".join(lines) + "\n", encoding="utf-8")
    print(f"reached Done: {reached} ({boot_seconds:.1f}s), exit code {code}, errors {len(errors)}, warnings {len(warns)}")
    for line in errors[:40]:
        print("  ERR ", line[:300])
    for line in warns[:25]:
        print("  WARN", line[:300])
    print("log:", instance / "boot-check.log")
    if not args.keep and reached and code == 0 and not errors:
        shutil.rmtree(instance, ignore_errors=True)
    sys.exit(0 if reached and code == 0 and not errors else 1)


if __name__ == "__main__":
    main()
