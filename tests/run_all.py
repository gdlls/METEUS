"""Run the full METEUS verification suite (unit tests, S16 content validation, S17 command overlap,
role boot in --bundled mode, and S01..S21 bot scenarios).

Usage:
  python tests/run_all.py [--runs 1|2] [--skip-unit]
"""
from __future__ import annotations

import argparse
import os
import subprocess
import sys
import time
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]
RUNTIME = Path(os.path.expandvars(r"%USERPROFILE%\meteus-runtime\network"))
ENV = {**os.environ, "PYTHONIOENCODING": "utf-8", "MSYS_NO_PATHCONV": "1"}


def run(cmd: list[str], cwd: Path = REPO, label: str = "") -> str:
    title = label or " ".join(str(c) for c in cmd)
    print(f"\n==> {title}", flush=True)
    proc = subprocess.run(cmd, cwd=cwd, env=ENV, text=True, encoding="utf-8", errors="replace",
                          stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    if proc.stdout:
        for line in proc.stdout.splitlines():
            if line.startswith(("PASS ", "FAIL ", "proxy:", "ready ", "started ", "stopped ", "Assembled ", "BUILD ")):
                print("  " + line, flush=True)
    if proc.returncode != 0:
        print(proc.stdout, flush=True)
        raise SystemExit(f"FAILED ({proc.returncode}): {title}")
    if "FAIL " in (proc.stdout or ""):
        print(proc.stdout, flush=True)
        raise SystemExit(f"FAILED assertion in: {title}")
    return proc.stdout or ""


# --verify: every started server double-checks its fast paths (shared encodings, chunk packet cache, anticheat
# fast dispatch) against the slow path and logs an ERROR on any difference, which check_logs then fails on.
VERIFY_JVM: list[str] = []


def run_py(*args: str, label: str = "") -> str:
    extra = [f"--jvm={flag}" for flag in VERIFY_JVM] if args and args[0] == "start" else []
    return run([sys.executable, str(REPO / "tools" / "run.py"), *args, *extra], label=label)


def run_bot(script: str, *args: str) -> str:
    return run(["node", str(REPO / "tests" / "bots" / script), "127.0.0.1", "25565", *args],
               label=f"bot {script} {' '.join(args)}".strip())


def check_logs(instances: list[str], allow_db_spool: bool = False):
    for inst in ["proxy", *instances]:
        log = RUNTIME / inst / ("console.log" if inst == "proxy" else "logs/console.log")
        if not log.exists():
            continue
        bad = []
        for line in log.read_text(encoding="utf-8", errors="replace").splitlines():
            if " ERROR]:" in line or " SEVERE]:" in line:
                if allow_db_spool and ("spool" in line.lower() or "hikari" in line.lower() or "postgres" in line.lower() or "connection" in line.lower()):
                    continue
                # Mojang's session server is outside this network: a blocked/failed skin or profile
                # lookup is not a METEUS error and says nothing about the code under test.
                if "sessionserver.mojang.com" in line or "textures.minecraft.net" in line:
                    continue
                bad.append(line)
        if bad:
            raise SystemExit(f"{inst} console.log had unexpected ERROR lines:\n" + "\n".join(bad[:10]))
    print(f"  PASS log ERROR check ({', '.join(['proxy', *instances])}): 0 unexpected errors", flush=True)


def run_once(iteration: int, total: int, skip_unit: bool):
    print(f"\n============================================================", flush=True)
    print(f"  METEUS FULL VERIFICATION SUITE — RUN {iteration}/{total}", flush=True)
    print(f"============================================================", flush=True)

    run_py("stop", label="Clean stop any running servers")

    # 1. S16 Content validation
    out = run([sys.executable, str(REPO / "tools" / "validate_content.py")], label="S16 validate_content.py")
    for line in out.splitlines():
        print("  " + line, flush=True)

    # 2. Unit tests (platform + server)
    if not skip_unit:
        run_py("start", "--profile", "test", "--only", "lobby-1", "--no-proxy", "--bundled",
               label="Ensure PostgreSQL is up for DB unit tests")
        run_py("stop", label="Stop lobby-1 before unit tests")
        gradle_plat = str(REPO / "platform" / ("gradlew.bat" if os.name == "nt" else "gradlew"))
        run([gradle_plat, "check", "-Dmeteus.test.db.url=jdbc:postgresql://127.0.0.1:5432/meteus"],
            cwd=REPO / "platform", label="Platform JUnit suite (common + modules)")
        gradle_srv = str(REPO / "server" / ("gradlew.bat" if os.name == "nt" else "gradlew"))
        run([gradle_srv, ":core:check", ":module-runtime:check"],
            cwd=REPO / "server", label="Server JUnit suite (core + module-runtime)")
        run([gradle_srv, ":aspaper-server:test", "--tests", "kr.meteus.engine.net.*"],
            cwd=REPO / "server", label="Engine wire equivalence (MeteusWireTestSuite)")
        run([sys.executable, str(REPO / "tools" / "proxy_patch.py")], label="Build the METEUS proxy")
        run(["java", "--enable-native-access=ALL-UNNAMED", str(REPO / "proxy-patch" / "test" / "ProxyWireCheck.java"),
             str(REPO / "vendor" / "proxy" / "velocity.jar"), str(REPO / "vendor" / "proxy" / "velocity-meteus.jar")],
            label="Proxy wire equivalence (stock vs METEUS proxy)")

    # 3. Phase A: lobby-1 + pvp-1 (bundled)
    try:
        run_py("start", "--profile", "test", "--only", "lobby-1,pvp-1", "--bundled",
               label="Phase A start: lobby-1,pvp-1 (--bundled)")
        run([sys.executable, str(REPO / "tests" / "check_commands.py")], label="S17 check_commands (lobby-1, pvp-1)")
        run_bot("lobby.js", "LobBot")
        run_bot("parkour.js", "PkBot")
        run_bot("cosmetics.js", "CosBot")
        run_bot("party.js")
        run_bot("arrival.js", "ArrBot")
        # S08: the PvP plugin (rules, chat style, practice fight and kill log, creeper kit TNT)
        run_bot("pvp.js")
        run_bot("ranking.js", "RnkBot")
        run_bot("client_matrix.js")
        # S23: friends, parties and blocks between the PvP plugin and the network
        run_bot("pvp_social.js")
        run_bot("social.js")
        run_bot("routing.js")
        # S22: two stage /lobby (arena -> PvP hub -> METEUS lobby)
        run_bot("lobby_hub.js")
        check_logs(["lobby-1", "pvp-1"], allow_db_spool=False)

        # S19: DB outage & spool recovery
        run_bot("db_outage.js")
        check_logs(["lobby-1", "pvp-1"], allow_db_spool=True)
    finally:
        run_py("stop", label="Phase A stop")

    # 4. Phase B: lobby-1 + bedwars-1 (bundled)
    try:
        run_py("start", "--profile", "test", "--only", "lobby-1,bedwars-1", "--bundled",
               label="Phase B start: lobby-1,bedwars-1 (--bundled)")
        run([sys.executable, str(REPO / "tests" / "check_commands.py")], label="S17 check_commands (lobby-1, bedwars-1)")
        run_bot("bedwars.js")
        run_bot("bwlobby.js")
        check_logs(["lobby-1", "bedwars-1"])
    finally:
        run_py("stop", label="Phase B stop")

    # 5. Phase C: lobby-1 + skywars-1 (bundled)
    try:
        run_py("start", "--profile", "test", "--only", "lobby-1,skywars-1", "--bundled",
               label="Phase C start: lobby-1,skywars-1 (--bundled)")
        run([sys.executable, str(REPO / "tests" / "check_commands.py")], label="S17 check_commands (lobby-1, skywars-1)")
        run_bot("skywars.js")
        run_bot("swteam.js")

        # S21: 50x map lease & release through the core (no world kept alive after release). The match
        # worlds of the two games above count too: the last one is released 15 s after its end.
        time.sleep(20)
        run_py("cmd", "skywars-1", "meteuscore leasetest mushroom 50", label="S21 lease & release 50 map copies")
        time.sleep(4.5)
        worlds_out = run_py("cmd", "skywars-1", "meteuscore worlds", label="S21 check uncollected worlds").strip()
        print("  " + worlds_out, flush=True)
        if "uncollected=0" not in worlds_out:
            raise SystemExit(f"S21 FAILED: {worlds_out}")
        print("  PASS S21 50x map lease/release (uncollected=0)", flush=True)
        check_logs(["lobby-1", "skywars-1"])
    finally:
        run_py("stop", label="Phase C stop")

    # 6. Phase D: lobby-1 + arcade-1 (bundled)
    try:
        run_py("start", "--profile", "test", "--only", "lobby-1,arcade-1", "--bundled",
               label="Phase D start: lobby-1,arcade-1 (--bundled)")
        run([sys.executable, str(REPO / "tests" / "check_commands.py")], label="S17 check_commands (lobby-1, arcade-1)")
        run_bot("bridge.js")
        run_bot("tntrun.js")
        run_bot("buildbattle.js")
        check_logs(["lobby-1", "arcade-1"])
    finally:
        run_py("stop", label="Phase D stop")

    # 7. Phase E: build role (bundled, core + WorldEdit)
    try:
        run_py("start", "--profile", "test", "--only", "build", "--no-proxy", "--bundled",
               label="Phase E start: build role (--bundled)")
        we_cmds = run_py("cmd", "build", "meteuscore commands", label="Check build role WorldEdit commands")
        if "worldedit" not in we_cmds and "/wand" not in we_cmds:
            raise SystemExit(f"build role missing WorldEdit commands: {we_cmds}")
        print("  PASS build role booted with WorldEdit in --bundled mode", flush=True)
        check_logs(["build"])
    finally:
        run_py("stop", label="Phase E stop")

    print(f"\n==> RUN {iteration}/{total} PASSED COMPLETELY!", flush=True)


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    parser = argparse.ArgumentParser()
    parser.add_argument("--runs", type=int, default=1)
    parser.add_argument("--skip-unit", action="store_true")
    parser.add_argument("--verify", action="store_true", help="servers cross-check their fast paths (slower)")
    args = parser.parse_args()
    if args.verify:
        VERIFY_JVM.extend(["-Dmeteus.wire.verify=true", "-Dmeteus.chunkcache.verify=true", "-Dmeteus.grim.verify=true", "-Dmeteus.tracker.verify=true"])
    for i in range(1, args.runs + 1):
        run_once(i, args.runs, args.skip_unit)


if __name__ == "__main__":
    main()
