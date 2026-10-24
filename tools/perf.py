"""The four measurements docs/DECISIONS.md allows, in one place.

  python tools/perf.py idle  [--only lobby-1] [--seconds 60]
  python tools/perf.py bots  [--count 100] [--only pvp-1] [--seconds 60]
  python tools/perf.py move  [--only lobby-1,pvp-1]
  python tools/perf.py all

`idle` reports the tick cost of a role with nobody connected, `bots` the same with N bots standing
in a running game server, and `move` the PostgreSQL transactions one proxy server switch costs (the
plan says zero queries for a server move: the profile is pushed to the backend over the control
link instead of being read again). Every run prints one JSON line and a human summary; the numbers
belong in docs/PERF.md with the date.
"""
from __future__ import annotations

import argparse
import json
import os
import re
import subprocess
import sys
import time
from pathlib import Path

TOOLS = Path(__file__).resolve().parent
REPO = TOOLS.parent
BOTS = REPO / "tests" / "bots"
ENV = {**os.environ, "PYTHONIOENCODING": "utf-8", "MSYS_NO_PATHCONV": "1"}
MSPT = re.compile(r"mspt avg5s=([\d.]+) avg10s=([\d.]+) tps1m=([\d.]+) tps5m=([\d.]+) players=(\d+) chunks=(\d+) entities=(\d+)")


def run_py(*args: str) -> str:
    proc = subprocess.run([sys.executable, str(TOOLS / "run.py"), *args], cwd=REPO, env=ENV,
                          text=True, encoding="utf-8", errors="replace", stdout=subprocess.PIPE,
                          stderr=subprocess.STDOUT)
    if proc.returncode != 0:
        raise SystemExit(f"run.py {' '.join(args)} failed:\n{proc.stdout}")
    return proc.stdout


def console(instance: str, command: str) -> str:
    return run_py("cmd", instance, command)


def sample(instance: str) -> dict:
    out = console(instance, "meteuscore mspt")
    match = MSPT.search(out.replace("\n", " "))
    if not match:
        raise SystemExit(f"could not parse the mspt reply of {instance}:\n{out}")
    return {
        "instance": instance,
        "mspt5s": float(match.group(1)),
        "mspt10s": float(match.group(2)),
        "tps1m": float(match.group(3)),
        "tps5m": float(match.group(4)),
        "players": int(match.group(5)),
        "chunks": int(match.group(6)),
        "entities": int(match.group(7)),
    }


def average(samples: list[dict]) -> dict:
    best = min(samples, key=lambda s: s["mspt5s"])
    return {"mspt": round(sum(s["mspt5s"] for s in samples) / len(samples), 4),
            "mspt_best": best["mspt5s"], "mspt_10s": best["mspt10s"],
            "tps": round(sum(s["tps1m"] for s in samples) / len(samples), 3),
            "players": best["players"], "chunks": best["chunks"], "entities": best["entities"]}


def report(kind: str, numbers: dict):
    print(json.dumps({"measurement": kind, **numbers}, ensure_ascii=False), flush=True)


def start(ids: str, proxy: bool):
    args = ["start", "--profile", "test", "--only", ids, "--bundled"]
    if not proxy:
        args.append("--no-proxy")
    print(run_py(*args).strip(), flush=True)


def stop():
    print(run_py("stop").strip(), flush=True)


# ---------------------------------------------------------------- measurements

def measure_idle(ids: str, seconds: int, warmup: int = 20, repeat: int = 3) -> dict:
    run_py("stop")
    start(ids, proxy=False)
    try:
        time.sleep(warmup + seconds)
        first = ids.split(",")[0]
        samples = []
        for _ in range(repeat):
            samples.append(sample(first))
            time.sleep(5)
        numbers = {"ids": ids, **average(samples)}
        report("idle", numbers)
        return numbers
    finally:
        stop()


def measure_bots(ids: str, count: int, seconds: int, warmup: int = 30) -> dict:
    run_py("stop")
    start(ids, proxy=True)
    bots = []
    try:
        for i in range(count):
            bots.append(subprocess.Popen(
                ["node", str(BOTS / "hold.js"), "127.0.0.1", "25565", f"Perf{i:03d}"],
                cwd=REPO, env=ENV, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL))
            if i % 10 == 9:
                time.sleep(1.0)  # join in waves so the proxy is not asked to accept 100 at once
        time.sleep(warmup + seconds)
        target = ids.split(",")[-1]
        samples = [sample(target)]
        time.sleep(10)
        samples.append(sample(target))
        numbers = {"ids": ids, "bots": count, **average(samples)}
        report("bots", numbers)
        return numbers
    finally:
        for bot in bots:
            bot.terminate()
        time.sleep(1)
        stop()


def psql(sql: str) -> list[list[str]]:
    """Runs one query as the network's database user and returns the rows split on '|'."""
    cfg = json.loads((REPO / "deploy" / "network.json").read_text(encoding="utf-8"))
    secret_path = REPO / cfg["database"]["passwordFile"]
    password = secret_path.read_text(encoding="utf-8").strip() if secret_path.exists() else ""
    psql_exe = Path(os.path.expandvars(r"%USERPROFILE%")) / "meteus-runtime" / "postgresql-18.4" / "pgsql" / "bin" / "psql.exe"
    if not psql_exe.exists():
        raise SystemExit(f"psql not found at {psql_exe}")
    proc = subprocess.run([str(psql_exe), "-h", "127.0.0.1", "-U", cfg["database"]["user"],
                           "-d", cfg["database"]["url"].rsplit("/", 1)[-1], "-At", "-F", "|", "-c", sql],
                          env={**ENV, "PGPASSWORD": password}, text=True, encoding="utf-8",
                          errors="replace", stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    if proc.returncode != 0:
        raise SystemExit(f"psql failed: {proc.stdout}")
    return [line.split("|") for line in proc.stdout.strip().splitlines() if line]


DB_COUNTERS = ("SELECT xact_commit, tup_returned, tup_inserted, tup_updated, tup_deleted "
               "FROM pg_stat_database WHERE datname = current_database();")


def counters() -> list[int]:
    return [int(value) for value in psql(DB_COUNTERS)[0]]


def delta(after: list[int], before: list[int]) -> dict:
    return {
        "transactions": after[0] - before[0],
        "rows_returned": after[1] - before[1],
        "rows_written": (after[2] - before[2]) + (after[3] - before[3]) + (after[4] - before[4]),
    }


def measure_move(ids: str) -> dict:
    """One proxy server switch, next to a quiet baseline window of the same length.

    The test database user cannot reset pg_stat_database, so the report gives both numbers: what the
    server does while nothing happens (login, quest flush, leaderboards) and what one /server switch
    adds on top. The plan asks for zero queries per move, which means the second must not exceed the
    first.
    """
    run_py("stop")
    start(ids, proxy=True)
    bot = None
    try:
        # The bot joins the lobby, stays 12 s (baseline window), then runs /server pvp.
        quiet_before = counters()
        bot = subprocess.Popen(["node", str(BOTS / "hold.js"), "127.0.0.1", "25565", "PerfMove",
                                "0", "15000", "/server pvp"],
                               cwd=REPO, env=ENV, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                               text=True, encoding="utf-8", errors="replace")
        time.sleep(13)  # join + settle; the command fires at t=15 s
        quiet_after = counters()
        time.sleep(14)  # the switch itself and the arrival
        after = counters()
        numbers = {
            "ids": ids,
            "baseline_13s": delta(quiet_after, quiet_before),
            "move_14s": delta(after, quiet_after),
        }
        report("move", numbers)
        return numbers
    finally:
        if bot is not None:
            bot.terminate()
        time.sleep(1)
        stop()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("kind", choices=["idle", "bots", "move", "all"])
    parser.add_argument("--only", default=None)
    parser.add_argument("--seconds", type=int, default=60)
    parser.add_argument("--count", type=int, default=100)
    args = parser.parse_args()
    results = {}
    if args.kind in ("idle", "all"):
        results["idle"] = measure_idle(args.only or "lobby-1", args.seconds)
    if args.kind in ("bots", "all"):
        results["bots"] = measure_bots(args.only or "pvp-1", args.count, args.seconds)
    if args.kind in ("move", "all"):
        results["move"] = measure_move(args.only or "lobby-1,pvp-1")
    print("\n== summary ==", flush=True)
    for name, numbers in results.items():
        print(f"{name}: {json.dumps(numbers, ensure_ascii=False)}", flush=True)


if __name__ == "__main__":
    main()
