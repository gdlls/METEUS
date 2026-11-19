"""Start, stop and inspect the METEUS network on this host, as described by deploy/network.json.

  python tools/run.py start [--profile prod|test] [--only lobby-1,pvp-1] [--bundled]
  python tools/run.py stop [--only ...]
  python tools/run.py cmd <proxy|instance> "<console command>"
  python tools/run.py status
  python tools/run.py drain <instance> / undrain <instance>
  python tools/run.py restart [--only ...] [--rolling] [--bundled] [--profile ...]
  python tools/run.py supervise [--bundled] [--profile ...]

drain closes an instance for new players (players already on it stay); restart --rolling restarts
instances one at a time without disconnecting anyone (drain, wait for the server to empty or
--wait seconds, move whoever is left, stop, start, reopen); supervise stays in the foreground and
restarts any instance or the proxy that died (a frozen server is stopped by Paper's watchdog after
spigot.yml timeout-time and then restarted the same way).

Each start rewrites every managed config of an instance from deploy/templates (common, then the
role folder) plus a generated server.properties, so a template change always reaches the servers.
Start order: PostgreSQL (when deploy/network.json names a local one and it is not running; it is
left running on stop), the proxy, then the instances. Worlds and other runtime data in the instance
folder are kept. Backends listen on 127.0.0.1 only;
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
# Windows priority class for the production network ("above normal": the game servers win against other
# programs on the host, but not against the system itself).
ABOVE_NORMAL = getattr(subprocess, "ABOVE_NORMAL_PRIORITY_CLASS", 0)


def create_flags(cfg, profile: str) -> int:
    return CREATE_FLAGS | (ABOVE_NORMAL if profile in cfg.get("highPriorityProfiles", []) else 0)
# role -> plugin data folder filled from content/<role>/data
PLUGIN_DATA = {"bedwars": "MeteusBedWars"}
VOID_WORLD = ('{"layers"\\:[{"block"\\:"minecraft\\:air","height"\\:1}],"biome"\\:"minecraft\\:the_void"}')


# ---------------------------------------------------------------- helpers

def load_config():
    data = json.loads(CONFIG.read_text(encoding="utf-8"))
    data["runtimeRoot"] = Path(os.path.expandvars(data["runtimeRoot"]))
    # An instance only states what differs from its role's defaults (heap, caps).
    defaults = data.get("roleDefaults", {})
    for inst in data["instances"]:
        for key, value in defaults.get(inst["role"], {}).items():
            inst.setdefault(key, value)
        inst.setdefault("heapMb", 2048)
        inst.setdefault("maxPlayers", 200)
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

def write_meteus_properties(cfg, folder: Path, secret: str, pool: int, extra: dict | None = None):
    """meteus.properties: database and control link settings the modules and the proxy read."""
    db = cfg["database"]
    password = ""
    if db.get("passwordFile"):
        pw_file = REPO / db["passwordFile"]
        if pw_file.exists():
            password = pw_file.read_text(encoding="utf-8").strip()
    (folder / "forwarding.secret").write_text(secret, encoding="utf-8")
    props = {"db.url": db["url"], "db.user": db["user"], "db.password": password, "db.schema": db["schema"],
             "db.pool": pool, "link.port": cfg["control"]["port"], "link.secretFile": "forwarding.secret", **(extra or {})}
    lines = ["# written by tools/run.py on every start; do not edit"]
    lines += [f"{k}={str(v).replace(chr(92), chr(92) * 2)}" for k, v in props.items()]
    (folder / "meteus.properties").write_text("\n".join(lines) + "\n", encoding="utf-8")


def prepare_instance(cfg, inst, secret, rcon_password):
    folder = cfg["runtimeRoot"] / inst["id"]
    folder.mkdir(parents=True, exist_ok=True)
    copy_tree(TEMPLATES / "common", folder)
    copy_tree(TEMPLATES / inst["role"], folder)
    # Upstream game plugins that keep their configuration in files (BedWars) get it from content on
    # every start; files they write themselves (caches) stay. Arenas are replaced as a whole.
    for role, plugin in PLUGIN_DATA.items():
        source = REPO / "content" / role / "data"
        if inst["role"] == role and source.is_dir():
            target = folder / "plugins" / plugin
            shutil.rmtree(target / "Arenas", ignore_errors=True)
            copy_tree(source, target)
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
    write_meteus_properties(cfg, folder, secret, cfg["database"].get("serverPool", 4),
                            {"instance.softCap": inst.get("softCap", 0)})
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
           f"-Dmeteus.control=127.0.0.1:{cfg['control']['port']}", f"-Dmeteus.content={(REPO / 'content').resolve()}", *inst.get("jvmArgs", []),
           *(getattr(args, "jvm", None) or [])]
    if not args.bundled:
        cmd.append(f"-Dmeteus.modules.dir={(REPO / cfg['devModulesDir']).resolve()}")
    if args.profile == "test":
        # Loopback-only offline test network: bots are exempt from the anticheat there (never in prod).
        cmd.append("-Dmeteus.testNetwork=true")
    if cfg.get("backendCpus"):
        # 15 JVMs on one host each sized their GC and JIT thread pools for every core of it.
        cmd.insert(1, f"-XX:ActiveProcessorCount={cfg['backendCpus']}")
    cmd += launch_args(cfg, args, folder, cmd) + ["--nogui"]
    proc = subprocess.Popen(cmd, cwd=folder, stdout=stdout, stderr=subprocess.STDOUT, stdin=subprocess.DEVNULL,
                            creationflags=create_flags(cfg, args.profile))
    state["processes"][inst["id"]] = {"pid": proc.pid, "port": inst["port"], "rconPort": inst["port"] + 1000,
                                      "rconPassword": rcon_password, "folder": str(folder), "role": inst["role"]}
    print(f"started {inst['id']} (pid {proc.pid}, port {inst['port']})")


def paperclip_classpath(cfg) -> tuple[str, str] | None:
    """The server jar unpacked once (Paperclip's patch-only run) into runtimeRoot/_server: the class path
    and main class to start it without Paperclip's own class loader, which a class archive cannot cover."""
    import zipfile
    jar = (REPO / cfg["serverJar"]).resolve()
    root = cfg["runtimeRoot"] / "_server"
    root.mkdir(parents=True, exist_ok=True)
    stamp = root / "jar.stamp"
    mark = f"{jar.stat().st_size}:{jar.stat().st_mtime_ns}"
    if not stamp.exists() or stamp.read_text(encoding="utf-8") != mark:
        shutil.rmtree(root / "versions", ignore_errors=True)
        r = subprocess.run([cfg["java"], "-Dpaperclip.patchonly=true", "-jar", str(jar)], cwd=root, capture_output=True)
        if r.returncode != 0:
            print(f"paperclip patch-only run failed ({r.returncode}); starting with -jar")
            return None
        stamp.write_text(mark, encoding="utf-8")
    with zipfile.ZipFile(jar) as z:
        def paths(name, folder):
            lines = z.read(name).decode("utf-8").splitlines()
            return [str(root / folder / line.split("\t")[2]) for line in lines if line.count("\t") >= 2]
        cp = paths("META-INF/versions.list", "versions") + paths("META-INF/libraries.list", "libraries")
        main = z.read("META-INF/main-class").decode("utf-8").strip()
    return os.pathsep.join(cp), main


def launch_args(cfg, args, folder: Path, cmd: list[str]) -> list[str]:
    """How the server jar is started. With "cds" on for the profile: from the unpacked class path with a
    class archive per instance (the first run after a jar, JVM or flag change records it at stop, later
    boots map it: MEPER measured 17.8 s -> 11.6 s and ~400 MB less memory per server)."""
    jar = ["-jar", str((REPO / cfg["serverJar"]).resolve())]
    if args.profile not in cfg.get("cdsProfiles", []) and not getattr(args, "cds", False):
        return jar
    unpacked = paperclip_classpath(cfg)
    if unpacked is None:
        return jar
    classpath, main = unpacked
    archive = folder / "meteus.jsa"
    ident = folder / "meteus.jsa.jvm"
    version = subprocess.run([cfg["java"], "-version"], capture_output=True, text=True).stderr.strip()
    jvm_id = version + " " + " ".join(cmd[1:]) + " " + (cfg["runtimeRoot"] / "_server" / "jar.stamp").read_text(encoding="utf-8")
    if archive.exists() and ident.exists() and ident.read_text(encoding="utf-8") == jvm_id:
        cds = [f"-XX:SharedArchiveFile={archive}"]
    else:
        archive.unlink(missing_ok=True)
        ident.write_text(jvm_id, encoding="utf-8")
        cds = [f"-XX:ArchiveClassesAtExit={archive}", "-Xlog:cds=error"]
        print(f"{folder.name}: recording the class archive during this run (written at stop)")
    return ["--enable-native-access=ALL-UNNAMED", *cds, "-cp", classpath, main]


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
show-max-players = {cfg["proxy"].get("showMaxPlayers", 2000)}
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
compression-level = {cfg["proxy"].get("compressionLevel", 2)}
login-ratelimit = {profile.get("loginRatelimit", 3000)}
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


def proxy_jar(cfg, args) -> Path:
    """The METEUS proxy build (tools/proxy_patch.py), or Velocity as shipped with --proxy-stock or when it is not built."""
    jar = (REPO / cfg["proxy"]["jar"]).resolve()
    stock = (REPO / cfg["proxy"].get("stockJar", "vendor/proxy/velocity.jar")).resolve()
    if getattr(args, "proxy_stock", False):
        return stock
    if not jar.exists():
        print(f"proxy: {jar.name} not built (python tools/proxy_patch.py); starting {stock.name}")
        return stock
    return jar


def start_proxy(cfg, args, instances, secret, state):
    profile = cfg["proxy"]["profiles"][args.profile]
    proxy_port = int(profile["bind"].rsplit(":", 1)[1])
    if port_open(proxy_port):
        raise SystemExit(f"port {proxy_port} for proxy is already in use by another process")
    if port_open(cfg["control"]["port"]):
        raise SystemExit(f"control port {cfg['control']['port']} is already in use by another process")
    folder = cfg["runtimeRoot"] / "proxy"
    write_velocity(cfg, profile, instances, secret, folder)
    plugins = folder / "plugins"
    plugins.mkdir(exist_ok=True)
    for old in plugins.glob("proxy-*.jar"):
        old.unlink()
    built = sorted((REPO / "platform" / "proxy" / "build" / "libs").glob("proxy-*.jar"))
    if not built:
        raise SystemExit("proxy plugin not built: run gradlew :proxy:shadowJar in platform/")
    shutil.copy2(built[-1], plugins / built[-1].name)
    routes = {f"route.host.{host}": role for host, role in cfg["proxy"]["forcedHosts"].items()}
    routes["route.lobby.softCap"] = cfg["proxy"].get("lobbySoftCap", 120)
    write_meteus_properties(cfg, folder, secret, cfg["database"].get("proxyPool", 8), routes)
    stdout = open(folder / "console.log", "w", encoding="utf-8")
    heap = cfg["proxy"]["heapMb"]
    cmd = [cfg["java"], f"-Xms{heap}M", f"-Xmx{heap}M", "-XX:+UseG1GC", "-Dfile.encoding=UTF-8", *cfg["proxy"].get("jvmArgs", []),
           *(getattr(args, "proxy_jvm", None) or []), "-jar", str(proxy_jar(cfg, args))]
    proc = subprocess.Popen(cmd, cwd=folder, stdout=stdout, stderr=subprocess.STDOUT, stdin=subprocess.DEVNULL,
                            creationflags=create_flags(cfg, args.profile))
    state["processes"]["proxy"] = {"pid": proc.pid, "port": int(profile["bind"].rsplit(":", 1)[1]), "folder": str(folder),
                                   "role": "proxy", "profile": args.profile}
    print(f"started proxy (pid {proc.pid}, {profile['bind']}, online-mode={profile['onlineMode']})")
    log = folder / "console.log"
    deadline = time.time() + 60
    while time.time() < deadline:
        text = log.read_text(encoding="utf-8", errors="replace") if log.exists() else ""
        if "Done (" in text:
            linked = "Control link listening" in text
            print("proxy ready" + ("" if linked else " (WARNING: MeteusProxy did not start its control link, see console.log)"))
            return
        if proc.poll() is not None:
            print(f"proxy exited (see {log})")
            return
        time.sleep(0.5)
    print(f"proxy TIMEOUT (see {log})")


# ---------------------------------------------------------------- commands

def selected(cfg, only):
    if not only:
        # dev instances and spares ("start": "onDemand") start only by name
        return [i for i in cfg["instances"] if not i.get("devOnly") and i.get("start") != "onDemand"]
    wanted = set(only.split(","))
    return [i for i in cfg["instances"] if i["id"] in wanted]


def ensure_database(cfg):
    """Starts the local PostgreSQL named in network.json when nothing listens on its port."""
    url = cfg["database"]["url"]  # jdbc:postgresql://host:port/db
    host_port = url.split("//", 1)[1].split("/", 1)[0]
    host, _, port = host_port.partition(":")
    port = int(port or 5432)
    if port_open(port, host):
        return
    local = cfg["database"].get("local")
    if not local:
        raise SystemExit(f"PostgreSQL is not reachable at {host_port} and no local server is configured")
    pg_ctl, data, log = (os.path.expandvars(local[k]) for k in ("pgCtl", "data", "log"))
    Path(log).parent.mkdir(parents=True, exist_ok=True)
    print(f"starting PostgreSQL ({data})")
    subprocess.run([pg_ctl, "start", "-D", data, "-l", log, "-w", "-t", "60"], check=True,
                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, creationflags=CREATE_FLAGS)
    for _ in range(60):
        if port_open(port, host):
            print("PostgreSQL ready")
            return
        time.sleep(1)
    raise SystemExit("PostgreSQL did not start (see " + log + ")")


def cmd_start(args):
    cfg = load_config()
    state = load_state(cfg)
    secret = forwarding_secret()
    instances = selected(cfg, args.only)
    ensure_database(cfg)
    # The proxy goes first so every backend links to it as soon as its modules are enabled.
    if not args.no_proxy:
        info = state["processes"].get("proxy")
        if not (info and pid_alive(info["pid"])):
            start_proxy(cfg, args, cfg["instances"] if not args.only else instances, secret, state)
            save_state(cfg, state)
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
    sys.exit(0 if ok else 1)


def proxy_console(cfg, command: str) -> dict | None:
    """A proxy console command over the control link, or None when the proxy does not answer."""
    try:
        return link_console(cfg["control"]["port"], forwarding_secret(), command)
    except (OSError, ConnectionError, ValueError) as exc:
        print(f"proxy console '{command}' failed: {exc}")
        return None


def stop_proxy(cfg, info):
    """Velocity's own shutdown (players are told the proxy restarts), the process killed only if it hangs."""
    if not pid_alive(info["pid"]):
        return
    proxy_console(cfg, "shutdown")
    deadline = time.time() + 20
    while pid_alive(info["pid"]) and time.time() < deadline:
        time.sleep(0.5)
    if pid_alive(info["pid"]):
        print("proxy did not stop in time, killing")
        subprocess.run(["taskkill", "/PID", str(info["pid"]), "/T", "/F"], capture_output=True)
    print("stopped proxy")


def stop_instances(cfg, state, names, drain=True):
    """RCON stop for every name (drained on the proxy first so nobody is routed to a stopping server)."""
    proxy = state["processes"].get("proxy")
    proxy_up = bool(proxy and pid_alive(proxy["pid"]))
    for name in names:
        info = state["processes"].get(name)
        if not info:
            continue
        if not pid_alive(info["pid"]):
            state["processes"].pop(name, None)
            continue
        info["stopping"] = True
        save_state(cfg, state)  # the supervisor must not restart what is being stopped
        if drain and proxy_up:
            proxy_console(cfg, f"backend drain {name}")
        try:
            rcon(info["rconPort"], info["rconPassword"], "stop")
        except OSError as exc:
            print(f"{name}: RCON failed ({exc})")
    # A server recording its class archive writes it while stopping (~15 s more).
    deadline = time.time() + 150
    for name in names:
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


def cmd_stop(args):
    cfg = load_config()
    state = load_state(cfg)
    names = [n for n in state["processes"] if not args.only or n in args.only.split(",")]
    # A whole-network stop takes the proxy down first: everyone is disconnected once, cleanly,
    # instead of being bounced between servers that are going away one by one.
    if "proxy" in names:
        stop_proxy(cfg, state["processes"]["proxy"])
        state["processes"].pop("proxy", None)
        save_state(cfg, state)
    stop_instances(cfg, state, [n for n in names if n != "proxy"], drain="proxy" not in names)


def backend_lines(cfg) -> dict:
    """{instance: {"state":..., "players": int}} from the proxy's 'backend list'."""
    reply = proxy_console(cfg, "backend list") or {}
    out = {}
    for line in reply.get("lines", []):
        parts = line.split()
        if len(parts) >= 5 and parts[3] == "인원":
            out[parts[0]] = {"role": parts[1], "state": parts[2], "players": int(parts[4].split("/")[0])}
    return out


def cmd_drain(args, on=True):
    cfg = load_config()
    reply = proxy_console(cfg, f"backend {'drain' if on else 'open'} {args.target}")
    for line in (reply or {}).get("lines", []):
        print(line)
    sys.exit(0 if reply and reply.get("ok") else 1)


def cmd_restart(args):
    cfg = load_config()
    state = load_state(cfg)
    secret = forwarding_secret()
    wanted = [i for i in selected(cfg, args.only) if i["id"] in state["processes"]] if args.rolling else selected(cfg, args.only)
    if not args.rolling:
        stop_instances(cfg, state, [i["id"] for i in wanted])
        for inst in wanted:
            start_instance(cfg, inst, args, secret, state)
        save_state(cfg, state)
        sys.exit(0 if wait_ready(cfg, [i["id"] for i in wanted], timeout=args.timeout) else 1)
    for inst in wanted:
        name = inst["id"]
        print(f"== {name}: draining")
        proxy_console(cfg, f"backend drain {name}")
        deadline = time.time() + args.wait
        while time.time() < deadline:
            players = backend_lines(cfg).get(name, {}).get("players", 0)
            if players == 0:
                break
            print(f"   {players} players still on {name}")
            time.sleep(10)
        proxy_console(cfg, f"backend evacuate {name}")
        time.sleep(5)
        state = load_state(cfg)
        stop_instances(cfg, state, [name], drain=False)
        start_instance(cfg, inst, args, secret, state)
        save_state(cfg, state)
        if not wait_ready(cfg, [name], timeout=args.timeout):
            print(f"{name} did not come back; rolling restart stops here")
            sys.exit(1)
        for _ in range(30):  # linked and reporting OPEN
            if backend_lines(cfg).get(name, {}).get("state") in ("OPEN", "DRAINED"):
                break
            time.sleep(1)
        proxy_console(cfg, f"backend open {name}")
        print(f"== {name}: back")


def cmd_supervise(args):
    """Restarts whatever died. Runs until interrupted (Ctrl+C)."""
    cfg = load_config()
    secret = forwarding_secret()
    log_path = cfg["runtimeRoot"] / "supervisor.log"
    crashes: dict[str, list[float]] = {}

    def log(text):
        line = time.strftime("%Y-%m-%d %H:%M:%S ") + text
        print(line, flush=True)
        with open(log_path, "a", encoding="utf-8") as handle:
            handle.write(line + "\n")

    log("supervisor started")
    by_id = {i["id"]: i for i in cfg["instances"]}
    while True:
        state = load_state(cfg)
        for name, info in list(state["processes"].items()):
            if info.get("stopping") or pid_alive(info["pid"]):
                continue
            recent = [t for t in crashes.get(name, []) if time.time() - t < 600] + [time.time()]
            crashes[name] = recent
            if len(recent) > 3:
                if len(recent) == 4:
                    log(f"{name} died {len(recent)} times in 10 minutes; not restarting it again (see its logs)")
                continue
            log(f"{name} (pid {info['pid']}) is gone; restarting")
            state["processes"].pop(name, None)
            try:
                if name == "proxy":
                    args.profile = info.get("profile", args.profile)
                    started = [by_id[n] for n in state["processes"] if n in by_id]
                    start_proxy(cfg, args, started or cfg["instances"], secret, state)
                elif name in by_id:
                    start_instance(cfg, by_id[name], args, secret, state)
                save_state(cfg, state)
            except (OSError, SystemExit) as exc:
                log(f"restart of {name} failed: {exc}")
        time.sleep(args.interval)


def cmd_status(_args):
    cfg = load_config()
    state = load_state(cfg)
    if not state["processes"]:
        print("nothing running")
    for name, info in state["processes"].items():
        alive = pid_alive(info["pid"])
        listening = port_open(info["port"])
        print(f"{name:12s} pid {info['pid']:6d}  {'up' if alive else 'DEAD':4s}  port {info['port']} {'listening' if listening else 'closed'}")


def link_console(port: int, secret: str, command: str) -> dict:
    """Runs a proxy console command over the control link (operator role, same HMAC handshake)."""
    import base64
    import hashlib
    import hmac

    def send(sock, obj):
        data = json.dumps(obj, ensure_ascii=False).encode("utf-8")
        sock.sendall(struct.pack(">i", len(data)) + data)

    def recv(sock):
        head = b""
        while len(head) < 4:
            chunk = sock.recv(4 - len(head))
            if not chunk:
                raise ConnectionError("proxy closed the control link")
            head += chunk
        (length,) = struct.unpack(">i", head)
        body = b""
        while len(body) < length:
            chunk = sock.recv(length - len(body))
            if not chunk:
                raise ConnectionError("proxy closed the control link")
            body += chunk
        return json.loads(body.decode("utf-8"))

    instance = "operator-" + secrets.token_hex(4)
    with socket.create_connection(("127.0.0.1", port), timeout=10) as sock:
        nonce = base64.b64decode(recv(sock)["b"]["nonce"])
        mac = hmac.new(secret.encode("utf-8"), nonce + b"|" + instance.encode("utf-8"), hashlib.sha256).digest()
        send(sock, {"t": "hello", "b": {"instance": instance, "role": "operator", "port": 0,
                                        "mac": base64.b64encode(mac).decode()}})
        if recv(sock).get("t") != "welcome":
            raise ConnectionError("proxy refused the operator connection")
        send(sock, {"t": "console", "id": 1, "b": {"command": command}})
        while True:
            message = recv(sock)
            if message.get("re") == 1:
                return message.get("b", {})


def cmd_cmd(args):
    """tools/run.py cmd <proxy|instance> "<command>": a console command on a running server."""
    cfg = load_config()
    state = load_state(cfg)
    if args.target == "proxy":
        reply = link_console(cfg["control"]["port"], forwarding_secret(), args.text)
        for line in reply.get("lines", []):
            print(line)
        if not reply.get("ok", False):
            print(reply.get("error", "unknown command"))
            sys.exit(1)
        return
    info = state["processes"].get(args.target)
    if not info or not pid_alive(info["pid"]):
        raise SystemExit(f"{args.target} is not running")
    print(rcon(info["rconPort"], info["rconPassword"], args.text))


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
    start.add_argument("--jvm", action="append", help="extra JVM argument for every started instance (repeatable)")
    start.add_argument("--proxy-jvm", action="append", help="extra JVM argument for the proxy (repeatable)")
    start.add_argument("--proxy-stock", action="store_true", help="start Velocity as shipped instead of the METEUS proxy build")
    start.add_argument("--cds", action="store_true", help="class archive launch for this run whatever the profile")
    stop = sub.add_parser("stop")
    stop.add_argument("--only")
    drain = sub.add_parser("drain", help="close an instance for new players")
    drain.add_argument("target")
    undrain = sub.add_parser("undrain", help="reopen a drained instance")
    undrain.add_argument("target")
    restart = sub.add_parser("restart")
    restart.add_argument("--only")
    restart.add_argument("--rolling", action="store_true")
    restart.add_argument("--wait", type=int, default=600, help="seconds to wait for a drained server to empty")
    restart.add_argument("--profile", default="test", choices=["prod", "test"])
    restart.add_argument("--bundled", action="store_true")
    restart.add_argument("--timeout", type=int, default=300)
    restart.add_argument("--jvm", action="append")
    restart.add_argument("--cds", action="store_true")
    supervise = sub.add_parser("supervise")
    supervise.add_argument("--profile", default="test", choices=["prod", "test"])
    supervise.add_argument("--bundled", action="store_true")
    supervise.add_argument("--interval", type=int, default=5)
    supervise.add_argument("--jvm", action="append")
    supervise.add_argument("--cds", action="store_true")
    sub.add_parser("status")
    cmd = sub.add_parser("cmd", help="run a console command on the proxy or an instance")
    cmd.add_argument("target")
    cmd.add_argument("text")
    args = parser.parse_args()
    {"start": cmd_start, "stop": cmd_stop, "status": cmd_status, "cmd": cmd_cmd, "drain": cmd_drain,
     "undrain": lambda a: cmd_drain(a, on=False), "restart": cmd_restart, "supervise": cmd_supervise}[args.command](args)


if __name__ == "__main__":
    main()
