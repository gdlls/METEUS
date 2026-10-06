"""S17: one command, one owner. Compares the running proxy's commands with every running server's
root commands; any name on both is a failure (the server's command would be shadowed).

Usage: python tests/check_commands.py   (servers started with tools/run.py)
"""
from __future__ import annotations

import json
import subprocess
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]


def run_cmd(target: str, text: str) -> str:
    out = subprocess.run([sys.executable, str(REPO / "tools" / "run.py"), "cmd", target, text],
                         capture_output=True, text=True, encoding="utf-8", env={**__import__("os").environ, "PYTHONIOENCODING": "utf-8"})
    if out.returncode != 0:
        raise SystemExit(f"{target}: {out.stdout}{out.stderr}")
    return out.stdout.strip()


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    state = json.loads((Path.home() / "meteus-runtime" / "network" / "state.json").read_text(encoding="utf-8"))
    # Velocity's console-only shutdown command (and its aliases) never reaches players.
    proxy = set(run_cmd("proxy", "meteus").split()) - {"shutdown", "end", "stop"}
    print(f"proxy: {len(proxy)} commands")
    failed = False
    for name, info in sorted(state["processes"].items()):
        if name == "proxy":
            continue
        listing = run_cmd(name, "meteuscore commands")
        if "Unknown" in listing or "<--[HERE]" in listing:
            raise SystemExit(f"{name}: meteuscore commands failed: {listing}")
        roots = set(listing.split())
        clash = sorted(roots & proxy)
        print(f"{name} ({info['role']}): {len(roots)} commands, shared with the proxy: {clash or 'none'}")
        failed |= bool(clash)
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
