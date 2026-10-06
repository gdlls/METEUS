"""Start, stop and inspect the METEUS network on this host, as described by deploy/network.json.

  python tools/run.py start [--profile prod|test] [--only lobby-1,pvp-1] [--bundled]
  python tools/run.py stop [--only ...]
  python tools/run.py status

Each start rewrites every managed config of an instance from deploy/templates (common, then the
role folder) plus a generated server.properties, so a template change always reaches the servers.
Worlds and other runtime data in the instance folder are kept. Backends listen on 127.0.0.1 only;
the proxy uses modern forwarding. Servers are stopped through RCON ("stop"), never killed first.
"""
from __future__ import annotations

import argparse
import json
import os
import secrets
import shutil
import socket
import struct
import subprocess
import sys
import time
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]
CONFIG = REPO / "deploy" / "network.json"
TEMPLATES = REPO / "deploy" / "templates"
SECRETS = REPO / "deploy" / "secrets"
CREATE_FLAGS = (getattr(subprocess, "CREATE_NEW_PROCESS_GROUP", 0) | getattr(subprocess, "DETACHED_PROCESS", 0)
                | getattr(subprocess, "CREATE_NO_WINDOW", 0))
VOID_WORLD = ('{"layers"\\:[{"block"\\:"minecraft\\:air","height"\\:1}],"biome"\\:"minecraft\\:the_void"}')


# ---------------------------------------------------------------- helpers

def load_config():
    data = json.loads(CONFIG.read_text(encoding="utf-8"))
    data["runtimeRoot"] = Path(os.path.expandvars(data["runtimeRoot"]))
    return data


def forwarding_secret() -> str:
    path = SECRETS / "forwarding.secret"
    if not path.exists():
        SECRETS.mkdir(parents=True, exist_ok=True)
        path.write_text(secrets.token_urlsafe(24), encoding="utf-8")
    return path.read_text(encoding="utf-8").strip()


def state_path(cfg) -> Path:
    return cfg["runtimeRoot"] / "state.json"


def load_state(cfg) -> dict:
    path = state_path(cfg)
    return json.loads(path.read_text(encoding="utf-8")) if path.exists() else {"processes": {}}


def save_state(cfg, state):
    cfg["runtimeRoot"].mkdir(parents=True, exist_ok=True)
    state_path(cfg).write_text(json.dumps(state, indent=2), encoding="utf-8")


def pid_alive(pid: int) -> bool:
    if os.name == "nt":
        out = subprocess.run(["tasklist", "/FI", f"PID eq {pid}", "/NH"], capture_output=True, text=True).stdout
        return str(pid) in out
    try:
        os.kill(pid, 0)
        return True
    except OSError:
        return False


def port_open(port: int, host="127.0.0.1") -> bool:
    with socket.socket() as sock:
        sock.settimeout(0.5)
        return sock.connect_ex((host, port)) == 0


def copy_tree(source: Path, target: Path):
    if not source.exists():
        return
    for path in source.rglob("*"):
        if path.is_file():
            dest = target / path.relative_to(source)
            dest.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(path, dest)


def render(path: Path, values: dict):
    text = path.read_text(encoding="utf-8")
    for key, value in values.items():
        text = text.replace("${" + key + "}", value)
    path.write_text(text, encoding="utf-8", newline="\n")


# ---------------------------------------------------------------- RCON (Source RCON protocol)

def rcon(port: int, password: str, command: str, timeout=10.0) -> str:
    def packet(req_id, kind, body):
        payload = struct.pack("<ii", req_id, kind) + body.encode("utf-8") + b"\x00\x00"
        return struct.pack("<i", len(payload)) + payload

    def read(sock):
        size = struct.unpack("<i", sock.recv(4))[0]
        data = b""
        while len(data) < size:
            data += sock.recv(size - len(data))
        req_id, _ = struct.unpack("<ii", data[:8])
        return req_id, data[8:-2].decode("utf-8", "replace")

    with socket.create_connection(("127.0.0.1", port), timeout=timeout) as sock:
        sock.sendall(packet(1, 3, password))
        req_id, _ = read(sock)
        if req_id == -1:
            raise RuntimeError("RCON authentication failed")
        sock.sendall(packet(2, 2, command))
        try:
            return read(sock)[1]
        except (socket.timeout, struct.error, OSError):
            return ""  # "stop" closes the connection


# ---------------------------------------------------------------- instances

def prepare_instance(cfg, inst, secret, rcon_password):
    folder = cfg["runtimeRoot"] / inst["id"]
    folder.mkdir(parents=True, exist_ok=True)
    copy_tree(TEMPLATES / "common", folder)
    copy_tree(TEMPLATES / inst["role"], folder)
    for name in ("config/paper-global.yml",):
        if (folder / name).exists():
            render(folder / name, {"FORWARDING_SECRET": secret})
    (folder / "eula.txt").write_text("eula=true\n", encoding="utf-8")
    props = {
        "server-ip": "127.0.0.1",
        "server-port": inst["port"],
        "online-mode": "false",  # the proxy authenticates (modern forwarding)
        "enforce-secure-profile": "false",
        "network-compression-threshold": "-1",
        "enable-rcon": "true",
        "rcon.port": inst["port"] + 1000,
        "rcon.password": rcon_password,
        "broadcast-rcon-to-ops": "false",
        "max-players": inst.get("maxPlayers", 200),
        "view-distance": 10,
        "simulation-distance": 10,
        "level-name": "world",
        "level-type": "minecraft\\:flat",
        "generator-settings": VOID_WORLD,
        "generate-structures": "false",
        "allow-nether": "false",
        "spawn-protection": "0",
        "spawn-monsters": "false",
        "spawn-animals": "false",
        "difficulty": "easy",
        "motd": f"meteus {inst['id']}",
        "sync-chunk-writes": "false",
        "enable-command-block": "false",
        "pause-when-empty-seconds": "-1",
    }
    (folder / "server.properties").write_text("".join(f"{k}={v}\n" for k, v in props.items()), encoding="utf-8")
    return folder


def start_instance(cfg, inst, args, secret, state):
    rcon_password = secrets.token_urlsafe(18)
    folder = prepare_instance(cfg, inst, secret, rcon_password)
    log_dir = folder / "logs"
    log_dir.mkdir(exist_ok=True)
    stdout = open(log_dir / "console.log", "w", encoding="utf-8")
    heap = inst["heapMb"]
    cmd = [cfg["java"], f"-Xms{heap}M", f"-Xmx{heap}M", *cfg["jvmFlags"],
           f"-Dmeteus.role={inst['role']}", f"-Dmeteus.instance={inst['id']}",
           f"-Dmeteus.control=127.0.0.1:{cfg['control']['port']}", f"-Dmeteus.content={(REPO / 'content').resolve()}", *inst.get("jvmArgs", [])]
    if not args.bundled:
        cmd.append(f"-Dmeteus.modules.dir={(REPO / cfg['devModulesDir']).resolve()}")
    cmd += ["-jar", str((REPO / cfg["serverJar"]).resolve()), "--nogui"]
    proc = subprocess.Popen(cmd, cwd=folder, stdout=stdout, stderr=subprocess.STDOUT, stdin=subprocess.DEVNULL,
                            creationflags=CREATE_FLAGS)
    state["processes"][inst["id"]] = {"pid": proc.pid, "port": inst["port"], "rconPort": inst["port"] + 1000,
                                      "rconPassword": rcon_password, "folder": str(folder), "role": inst["role"]}
    print(f"started {inst['id']} (pid {proc.pid}, port {inst['port']})")


def wait_ready(cfg, ids, timeout=300):
    deadline = time.time() + timeout
    pending = set(ids)
    while pending and time.time() < deadline:
        for inst_id in list(pending):
            log = cfg["runtimeRoot"] / inst_id / "logs" / "console.log"
            text = log.read_text(encoding="utf-8", errors="replace") if log.exists() else ""
            if "Done (" in text:
                pending.discard(inst_id)
                print(f"ready {inst_id}")
            elif "Failed to start the minecraft server" in text or "must not contain jars" in text:
                pending.discard(inst_id)
                print(f"FAILED {inst_id} (see {log})")
        time.sleep(1)
    for inst_id in pending:
        print(f"TIMEOUT {inst_id}")
    return not pending


# ---------------------------------------------------------------- proxy

def write_velocity(cfg, profile, instances, secret, folder: Path):
    lobbies = [i["id"] for i in instances if i["role"] == "lobby"]
    entry = lobbies or [i["id"] for i in instances]  # a lobby-less test run enters its first instance
    servers = "\n".join(f'"{i["id"]}" = "127.0.0.1:{i["port"]}"' for i in instances)
    first_by_role = {}
    for inst in instances:
        first_by_role.setdefault(inst["role"], inst["id"])
    # A forced host falls back to the lobbies and is left out when this run has neither (Velocity
    # refuses to start with a forced host that names no server).
    forced_targets = {host: first_by_role.get(role) or (lobbies[0] if lobbies else None)
                      for host, role in cfg["proxy"]["forcedHosts"].items()}
    forced = "\n".join(f'"{host}" = ["{target}"]' for host, target in forced_targets.items() if target)
    toml = f'''config-version = "2.8"
bind = "{profile['bind']}"
motd = "<gradient:#FFEB84:#FFB908><bold>METEUS</bold></gradient> <gray>네트워크</gray>"
show-max-players = 2000
online-mode = {str(profile['onlineMode']).lower()}
force-key-authentication = {str(profile['onlineMode']).lower()}
prevent-client-proxy-connections = false
player-info-forwarding-mode = "modern"
forwarding-secret-file = "forwarding.secret"
announce-forge = false
kick-existing-players = true
ping-passthrough = "disabled"
sample-players-in-ping = false
enable-player-address-logging = true

[servers]
{servers}
try = [{", ".join(f'"{l}"' for l in entry)}]

[forced-hosts]
{forced}

[advanced]
compression-threshold = 256
compression-level = 4
login-ratelimit = 3000
connection-timeout = 5000
read-timeout = 30000
haproxy-protocol = false
tcp-fast-open = false
bungee-plugin-message-channel = false
show-ping-requests = false
failover-on-unexpected-server-disconnect = true
announce-proxy-commands = true
log-command-executions = false
log-player-connections = true
accepts-transfers = false

[query]
enabled = false
'''
    folder.mkdir(parents=True, exist_ok=True)
    (folder / "velocity.toml").write_text(toml, encoding="utf-8", newline="\n")
    (folder / "forwarding.secret").write_text(secret, encoding="utf-8")


def start_proxy(cfg, args, instances, secret, state):
    profile = cfg["proxy"]["profiles"][args.profile]
    folder = cfg["runtimeRoot"] / "proxy"
    write_velocity(cfg, profile, instances, secret, folder)
    (folder / "plugins").mkdir(exist_ok=True)
    stdout = open(folder / "console.log", "w", encoding="utf-8")
    heap = cfg["proxy"]["heapMb"]
    cmd = [cfg["java"], f"-Xms{heap}M", f"-Xmx{heap}M", "-XX:+UseG1GC", "-Dfile.encoding=UTF-8",
           "-jar", str((REPO / cfg["proxy"]["jar"]).resolve())]
    proc = subprocess.Popen(cmd, cwd=folder, stdout=stdout, stderr=subprocess.STDOUT, stdin=subprocess.DEVNULL,
                            creationflags=CREATE_FLAGS)
    state["processes"]["proxy"] = {"pid": proc.pid, "port": int(profile["bind"].rsplit(":", 1)[1]), "folder": str(folder),
                                   "role": "proxy", "profile": args.profile}
    print(f"started proxy (pid {proc.pid}, {profile['bind']}, online-mode={profile['onlineMode']})")


# ---------------------------------------------------------------- commands

def selected(cfg, only):
    if not only:
        return [i for i in cfg["instances"] if not i.get("devOnly")]  # dev instances start only by name
    wanted = set(only.split(","))
    return [i for i in cfg["instances"] if i["id"] in wanted]


def cmd_start(args):
    cfg = load_config()
    state = load_state(cfg)
    secret = forwarding_secret()
    instances = selected(cfg, args.only)
    for inst in instances:
        info = state["processes"].get(inst["id"])
        if info and pid_alive(info["pid"]):
            print(f"{inst['id']} already running (pid {info['pid']})")
            continue
        if port_open(inst["port"]):
            raise SystemExit(f"port {inst['port']} for {inst['id']} is already in use by another process")
        start_instance(cfg, inst, args, secret, state)
    save_state(cfg, state)
    ok = wait_ready(cfg, [i["id"] for i in instances], timeout=args.timeout)
    if not args.no_proxy:
        info = state["processes"].get("proxy")
        if not (info and pid_alive(info["pid"])):
            start_proxy(cfg, args, cfg["instances"] if not args.only else instances, secret, state)
            save_state(cfg, state)
    sys.exit(0 if ok else 1)


def cmd_stop(args):
    cfg = load_config()
    state = load_state(cfg)
    names = [n for n in state["processes"] if not args.only or n in args.only.split(",") or n == "proxy"]
    if "proxy" in names and (not args.only):
        info = state["processes"]["proxy"]
        if pid_alive(info["pid"]):
            subprocess.run(["taskkill", "/PID", str(info["pid"]), "/T", "/F"], capture_output=True)
            print("stopped proxy")
        state["processes"].pop("proxy", None)
    for name in names:
        if name == "proxy":
            continue
        info = state["processes"][name]
        if not pid_alive(info["pid"]):
            state["processes"].pop(name, None)
            continue
        try:
            rcon(info["rconPort"], info["rconPassword"], "stop")
        except OSError as exc:
            print(f"{name}: RCON failed ({exc})")
    deadline = time.time() + 120
    for name in [n for n in names if n != "proxy"]:
        info = state["processes"].get(name)
        if not info:
            continue
        while pid_alive(info["pid"]) and time.time() < deadline:
            time.sleep(1)
        if pid_alive(info["pid"]):
            print(f"{name}: did not stop in time, killing")
            subprocess.run(["taskkill", "/PID", str(info["pid"]), "/T", "/F"], capture_output=True)
        else:
            print(f"stopped {name}")
        state["processes"].pop(name, None)
    save_state(cfg, state)


def cmd_status(_args):
    cfg = load_config()
    state = load_state(cfg)
    if not state["processes"]:
        print("nothing running")
    for name, info in state["processes"].items():
        alive = pid_alive(info["pid"])
        listening = port_open(info["port"])
        print(f"{name:12s} pid {info['pid']:6d}  {'up' if alive else 'DEAD':4s}  port {info['port']} {'listening' if listening else 'closed'}")


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    parser = argparse.ArgumentParser()
    sub = parser.add_subparsers(dest="command", required=True)
    start = sub.add_parser("start")
    start.add_argument("--profile", default="test", choices=["prod", "test"])
    start.add_argument("--only")
    start.add_argument("--bundled", action="store_true", help="use the modules inside the server jar")
    start.add_argument("--no-proxy", action="store_true")
    start.add_argument("--timeout", type=int, default=300)
    stop = sub.add_parser("stop")
    stop.add_argument("--only")
    sub.add_parser("status")
    args = parser.parse_args()
    {"start": cmd_start, "stop": cmd_stop, "status": cmd_status}[args.command](args)


if __name__ == "__main__":
    main()
