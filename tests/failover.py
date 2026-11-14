"""Failure drills for the multi-server layer (P1): what happens to players when a server dies,
freezes, is restarted, and when the proxy restarts. Focused, small (a handful of raw bots).

  python tests/failover.py            (starts its own test network: proxy + lobby-1 + lobby-2)

Checks, in order:
  1. fill-first routing: the first bots all land on lobby-1
  2. a killed backend: its players are moved to lobby-2, nobody is disconnected
  3. the supervisor restarts the killed backend
  4. a frozen backend: the proxy stops routing to it within seconds, new players go elsewhere
  5. rolling restart of a backend with players on it: they are moved, nobody is disconnected
  6. proxy restart: every backend links again and reports OPEN
"""
from __future__ import annotations

import ctypes
import json
import os
import subprocess
import sys
import time
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]
TOOLS = REPO / "tools"
ENV = {**os.environ, "PYTHONIOENCODING": "utf-8", "MSYS_NO_PATHCONV": "1"}
sys.path.insert(0, str(TOOLS))
import run as runner  # noqa: E402  (tools/run.py: config, state, proxy console)

RESULTS: list[tuple[str, bool, str]] = []


def check(name: str, ok: bool, detail: str = ""):
    RESULTS.append((name, ok, detail))
    print(f"{'PASS' if ok else 'FAIL'}  {name}  {detail}", flush=True)


def run_py(*args, check_rc=True) -> str:
    proc = subprocess.run([sys.executable, "-I", str(TOOLS / "run.py"), *args], cwd=REPO, env=ENV, text=True,
                          encoding="utf-8", errors="replace", stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    if check_rc and proc.returncode != 0:
        raise SystemExit(f"run.py {' '.join(args)} failed:\n{proc.stdout}")
    return proc.stdout


def backends() -> dict:
    return runner.backend_lines(runner.load_config())


def wait_for(predicate, timeout: float, step: float = 1.0):
    deadline = time.time() + timeout
    while time.time() < deadline:
        value = predicate()
        if value:
            return value
        time.sleep(step)
    return None


class Bots:
    def __init__(self, count: int, prefix: str, start: int = 0):
        self.stats_file = runner.load_config()["runtimeRoot"] / f"failover-{prefix}.json"
        # A file left by an earlier run would be read until these bots write their first numbers.
        self.stats_file.unlink(missing_ok=True)
        self.proc = subprocess.Popen([sys.executable, "-I", str(TOOLS / "loadbots.py"), "--count", str(count),
                                      "--start", str(start), "--prefix", prefix, "--mode", "idle", "--ramp", "0.5",
                                      "--duration", "900", "--stats-file", str(self.stats_file)],
                                     cwd=REPO, env=ENV, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

    def stats(self) -> dict:
        try:
            return json.loads(self.stats_file.read_text(encoding="utf-8"))
        except (OSError, ValueError):
            return {}

    def stop(self):
        if self.proc.poll() is None:
            self.proc.kill()


def suspend(pid: int, on: bool):
    ntdll = ctypes.WinDLL("ntdll")
    kernel32 = ctypes.WinDLL("kernel32")
    handle = kernel32.OpenProcess(0x0800, False, pid)  # PROCESS_SUSPEND_RESUME
    try:
        (ntdll.NtSuspendProcess if on else ntdll.NtResumeProcess)(handle)
    finally:
        kernel32.CloseHandle(handle)


def pid_of(name: str) -> int:
    cfg = runner.load_config()
    return runner.load_state(cfg)["processes"][name]["pid"]


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    run_py("stop", check_rc=False)
    print(run_py("start", "--profile", "test", "--only", "lobby-1,lobby-2").strip(), flush=True)
    open_both = wait_for(lambda: all(b.get("state") == "OPEN" for b in backends().values()) and len(backends()) == 2, 60)
    check("both lobbies link and report OPEN", bool(open_both), json.dumps(backends(), ensure_ascii=False))

    supervisor = None
    first = Bots(6, "Fo")
    try:
        # 1. fill-first
        placed = wait_for(lambda: (b := backends()) and b.get("lobby-1", {}).get("players", 0) == 6 and b, 60)
        check("fill-first: 6 bots on lobby-1", bool(placed), json.dumps(backends(), ensure_ascii=False))

        # 2. kill lobby-1: players move to lobby-2
        subprocess.run(["taskkill", "/PID", str(pid_of("lobby-1")), "/T", "/F"], capture_output=True)
        moved = wait_for(lambda: backends().get("lobby-2", {}).get("players", 0) == 6, 30)
        s = first.stats()
        check("killed backend: players moved to lobby-2", bool(moved),
              f"lobby-2={backends().get('lobby-2')} switches={s.get('server_switches')} kicks={s.get('kicks')}")
        check("killed backend: nobody disconnected", s.get("playing") == 6 and not s.get("kicks"), json.dumps(s.get("kicks")))

        # 3. supervisor restarts lobby-1
        supervisor = subprocess.Popen([sys.executable, "-I", str(TOOLS / "run.py"), "supervise", "--interval", "2"],
                                      cwd=REPO, env=ENV, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        back = wait_for(lambda: backends().get("lobby-1", {}).get("state") == "OPEN", 300, 3)
        check("supervisor restarted lobby-1 and it reports OPEN", bool(back), json.dumps(backends(), ensure_ascii=False))
        supervisor.kill()
        supervisor = None

        # 4. freeze lobby-1: the proxy stops routing to it
        suspend(pid_of("lobby-1"), True)
        try:
            # Stale after 5 s without a status, unlinked after the 10 s read timeout: either is "not routed".
            stale = wait_for(lambda: (st := backends().get("lobby-1")) is None or "stale" in st.get("state", ""), 20)
            check("frozen backend taken out of routing within 20 s", bool(stale), json.dumps(backends().get("lobby-1"), ensure_ascii=False))
            late = Bots(2, "Fl", 100)
            joined = wait_for(lambda: late.stats().get("playing") == 2, 40)
            check("new players avoid the frozen backend", bool(joined) and backends().get("lobby-2", {}).get("players", 0) >= 8,
                  f"late={late.stats().get('playing')} lobby-2={backends().get('lobby-2')}")
            late.stop()
        finally:
            suspend(pid_of("lobby-1"), False)
        recovered = wait_for(lambda: backends().get("lobby-1", {}).get("state") == "OPEN", 30)
        check("resumed backend reports OPEN again", bool(recovered), json.dumps(backends().get("lobby-1"), ensure_ascii=False))

        # 5. rolling restart of lobby-2 with the 6 bots on it
        before = first.stats().get("server_switches", 0)
        out = run_py("restart", "--rolling", "--only", "lobby-2", "--wait", "5", check_rc=False)
        s = first.stats()
        check("rolling restart: lobby-2 back", backends().get("lobby-2", {}).get("state") == "OPEN", out.strip().splitlines()[-1] if out.strip() else "")
        check("rolling restart: players moved, nobody disconnected",
              s.get("playing") == 6 and not s.get("kicks") and s.get("server_switches", 0) >= before + 6,
              f"playing={s.get('playing')} switches={s.get('server_switches')} kicks={s.get('kicks')}")

        # 6. proxy restart
        cfg = runner.load_config()
        state = runner.load_state(cfg)
        runner.stop_proxy(cfg, state["processes"]["proxy"])
        state["processes"].pop("proxy", None)
        runner.save_state(cfg, state)
        print(run_py("start", "--profile", "test", "--only", "lobby-1,lobby-2").strip(), flush=True)
        relinked = wait_for(lambda: (b := backends()) and len(b) == 2 and all(v.get("state") == "OPEN" for v in b.values()), 40)
        check("proxy restart: both backends linked again", bool(relinked), json.dumps(backends(), ensure_ascii=False))
    finally:
        first.stop()
        if supervisor is not None:
            supervisor.kill()
        run_py("stop", check_rc=False)

    failed = [r for r in RESULTS if not r[1]]
    print(f"\n{len(RESULTS) - len(failed)}/{len(RESULTS)} PASS", flush=True)
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
