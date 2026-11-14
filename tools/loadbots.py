"""Raw-protocol load bots for the METEUS test network (1.21.11, offline proxy profile).

  python tools/loadbots.py --count 120 --mode wander --duration 180
  python tools/loadbots.py --count 150 --mode fight --command "/ffa sword" --procs 2

Each bot is a real TCP Minecraft client (no mineflayer): handshake, login, configuration and play,
keepalives, teleport confirmations, respawn after death and the configuration round trip of a proxy
server switch. Behaviours:

  idle    stands still, sends the per-tick "tick end" packet and a position reminder every second
  wander  walks around its spawn point inside --radius blocks at walking speed, looking around
  fight   wanders inside a small circle and hits the nearest player in reach about twice a second

The point is a cheap, repeatable crowd for measuring a server's per-player cost (tools/perf.py load),
not a game client: bots do not read chunks or simulate physics. Adapted from the Kestrel bench bot
(agc pro/bench_1000_bots.py); packet ids checked against minecraft-data pc/1.21.11.
"""
from __future__ import annotations

import argparse
import asyncio
import json
import math
import os
import random
import struct
import subprocess
import sys
import time
import uuid
import zlib

# Serverbound PLAY
SB_ACCEPT_TELEPORTATION = 0
SB_CHAT_COMMAND = 6
SB_CLIENT_COMMAND = 11
SB_CLIENT_TICK_END = 12
SB_CONFIGURATION_ACKNOWLEDGED = 15
SB_INTERACT = 25
SB_KEEP_ALIVE = 27
SB_MOVE_POS = 29
SB_MOVE_POS_ROT = 30
SB_PLAYER_LOADED = 43
SB_SWING = 60
# Serverbound / clientbound CONFIGURATION
CFG_SB_CLIENT_INFORMATION = 0
CFG_SB_FINISH = 3
CFG_SB_KEEP_ALIVE = 4
CFG_SB_PONG = 5
CFG_SB_SELECT_KNOWN_PACKS = 7
CFG_CB_DISCONNECT = 2
CFG_CB_FINISH = 3
CFG_CB_KEEP_ALIVE = 4
CFG_CB_PING = 5
CFG_CB_SELECT_KNOWN_PACKS = 14
# Clientbound PLAY (id 0 is the bundle delimiter)
CB_ADD_ENTITY = 1
CB_DISCONNECT = 32
CB_KEEP_ALIVE = 43
CB_LOGIN = 48
CB_PLAYER_POSITION = 70
CB_REMOVE_ENTITIES = 75
CB_SET_HEALTH = 102
CB_START_CONFIGURATION = 116

TICK = 0.05
WALK = 0.216          # blocks per tick, vanilla walking speed
REACH2 = 3.0 * 3.0


def varint(value: int) -> bytes:
    out = bytearray()
    value &= 0xFFFFFFFF
    while True:
        b = value & 0x7F
        value >>= 7
        if value:
            out.append(b | 0x80)
        else:
            out.append(b)
            return bytes(out)


def read_varint(data, index: int):
    value = shift = 0
    while True:
        if index >= len(data):
            return None, index
        b = data[index]
        index += 1
        value |= (b & 0x7F) << shift
        if not b & 0x80:
            if value & 0x80000000:
                value -= 1 << 32
            return value, index
        shift += 7
        if shift > 35:
            raise ValueError("varint too large")


def string(text: str) -> bytes:
    raw = text.encode("utf-8")
    return varint(len(raw)) + raw


def new_stats() -> dict:
    return {"connected": 0, "playing": 0, "max_playing": 0, "logins": 0, "server_switches": 0,
            "commands": 0, "attacks": 0, "deaths": 0, "teleports": 0, "sent_packets": 0, "recv_packets": 0,
            "recv_bytes": 0, "kicks": {}, "errors": {}}


class Bot:
    def __init__(self, index: int, args, stats: dict):
        self.index = index
        self.args = args
        self.stats = stats
        self.name = f"{args.prefix}{index:04d}"[:16]
        self.reader = self.writer = None
        self.compression = None
        self.state = "LOGIN"
        self.playing = False
        self.closed = False
        self.x = self.y = self.z = 0.0
        self.home = None
        self.yaw = random.uniform(-180, 180)
        self.pitch = 0.0
        self.target = None
        self.entities: dict[int, tuple[float, float, float]] = {}
        self.health = 20.0
        self.ticks = 0
        self.commands_sent = 0
        self.rng = random.Random(index)

    # ------------------------------------------------------------ io
    async def send(self, packet_id: int, payload: bytes = b""):
        if self.writer is None or self.closed:
            return
        raw = varint(packet_id) + payload
        if self.compression is not None:
            body = varint(len(raw)) + zlib.compress(raw) if len(raw) >= self.compression else varint(0) + raw
        else:
            body = raw
        try:
            self.writer.write(varint(len(body)) + body)
            await self.writer.drain()
            self.stats["sent_packets"] += 1
        except Exception:
            self.closed = True

    def count(self, bucket: str, key: str):
        self.stats[bucket][key] = self.stats[bucket].get(key, 0) + 1

    async def run(self):
        await asyncio.sleep((self.index - self.args.start_base) * self.args.ramp)
        try:
            self.reader, self.writer = await asyncio.open_connection(self.args.host, self.args.port)
            self.stats["connected"] += 1
            await self.send(0x00, varint(self.args.protocol) + string(self.args.virtual_host or self.args.host)
                            + struct.pack(">H", self.args.port) + varint(2))
            await self.send(0x00, string(self.name) + uuid.uuid3(uuid.NAMESPACE_OID, self.name).bytes)
            tasks = [asyncio.create_task(self.read_loop()), asyncio.create_task(self.tick_loop())]
            deadline = time.monotonic() + self.args.duration
            while not self.closed and time.monotonic() < deadline:
                await asyncio.sleep(0.5)
            for task in tasks:
                task.cancel()
        except Exception as exc:
            self.count("errors", type(exc).__name__)
        finally:
            self.closed = True
            if self.writer is not None:
                try:
                    self.writer.close()
                except Exception:
                    pass
            if self.playing:
                self.stats["playing"] -= 1
            self.stats["connected"] -= 1

    async def read_loop(self):
        buffer = bytearray()
        try:
            while not self.closed:
                chunk = await self.reader.read(65536)
                if not chunk:
                    break
                self.stats["recv_bytes"] += len(chunk)
                buffer.extend(chunk)
                offset = 0
                while True:
                    length, index = read_varint(buffer, offset)
                    if length is None or len(buffer) - index < length:
                        break
                    frame = bytes(buffer[index:index + length])
                    offset = index + length
                    await self.handle(frame)
                if offset:
                    del buffer[:offset]
        except asyncio.CancelledError:
            pass
        except Exception as exc:
            self.count("errors", type(exc).__name__)
        finally:
            self.closed = True

    # ------------------------------------------------------------ protocol
    async def handle(self, frame: bytes):
        if self.compression is not None:
            size, index = read_varint(frame, 0)
            frame = zlib.decompress(frame[index:]) if size else frame[index:]
        packet_id, index = read_varint(frame, 0)
        payload = frame[index:]
        self.stats["recv_packets"] += 1
        if self.state == "LOGIN":
            if packet_id == 0x03:
                self.compression, _ = read_varint(payload, 0)
            elif packet_id == 0x02:
                await self.send(0x03)
                self.state = "CONFIG"
                await self.send(CFG_SB_CLIENT_INFORMATION, self.client_information())
            elif packet_id == 0x00:
                self.kicked(payload)
            return
        if self.state == "CONFIG":
            if packet_id == CFG_CB_SELECT_KNOWN_PACKS:
                await self.send(CFG_SB_SELECT_KNOWN_PACKS, varint(0))
            elif packet_id == CFG_CB_KEEP_ALIVE:
                await self.send(CFG_SB_KEEP_ALIVE, payload[:8])
            elif packet_id == CFG_CB_PING:
                await self.send(CFG_SB_PONG, payload[:4])
            elif packet_id == CFG_CB_FINISH:
                await self.send(CFG_SB_FINISH)
                self.state = "PLAY"
            elif packet_id == CFG_CB_DISCONNECT:
                self.kicked(payload)
            return
        if packet_id == CB_LOGIN:
            if self.playing:
                self.stats["server_switches"] += 1
            else:
                self.playing = True
                self.stats["playing"] += 1
                self.stats["logins"] += 1
                self.stats["max_playing"] = max(self.stats["max_playing"], self.stats["playing"])
            self.entities.clear()
            self.home = None
            await self.send(SB_PLAYER_LOADED)
        elif packet_id == CB_KEEP_ALIVE:
            await self.send(SB_KEEP_ALIVE, payload[:8])
        elif packet_id == CB_PLAYER_POSITION:
            teleport, i = read_varint(payload, 0)
            await self.send(SB_ACCEPT_TELEPORTATION, varint(teleport))
            if len(payload) >= i + 24:
                # The flags field marks relative axes; the server sends absolute positions for
                # spawns, transfers and corrections, which are the only ones bots care about.
                self.x, self.y, self.z = struct.unpack_from(">ddd", payload, i)
                if self.home is None:
                    self.home = (self.x, self.y, self.z)
                self.target = None
                self.stats["teleports"] += 1
        elif packet_id == CB_ADD_ENTITY:
            entity, i = read_varint(payload, 0)
            if entity is not None and len(payload) >= i + 16:
                kind, j = read_varint(payload, i + 16)
                if len(payload) >= j + 24:
                    self.entities[entity] = struct.unpack_from(">ddd", payload, j)
        elif packet_id == CB_REMOVE_ENTITIES:
            n, i = read_varint(payload, 0)
            for _ in range(min(n or 0, 4096)):
                entity, i = read_varint(payload, i)
                if entity is None:
                    break
                self.entities.pop(entity, None)
        elif packet_id == CB_SET_HEALTH and len(payload) >= 4:
            self.health = struct.unpack_from(">f", payload, 0)[0]
            if self.health <= 0.0:
                self.stats["deaths"] += 1
                await self.send(SB_CLIENT_COMMAND, varint(0))
        elif packet_id == CB_DISCONNECT:
            self.kicked(payload)
        elif packet_id == CB_START_CONFIGURATION:
            await self.send(SB_CONFIGURATION_ACKNOWLEDGED)
            self.state = "CONFIG"

    def kicked(self, payload: bytes):
        # Reasons are NBT/JSON text components; a short printable prefix is enough to group them.
        text = "".join(ch for ch in payload[:200].decode("utf-8", "replace") if ch.isprintable())
        self.count("kicks", text[:48] or "?")
        self.closed = True

    def client_information(self) -> bytes:
        return (string("ko_kr") + struct.pack(">b", self.args.view_distance) + varint(0) + b"\x01" + b"\x7f"
                + varint(1) + b"\x00" + b"\x01" + varint(0))

    # ------------------------------------------------------------ behaviour
    async def tick_loop(self):
        try:
            next_tick = time.monotonic()
            while not self.closed:
                next_tick += TICK
                if self.state == "PLAY" and self.playing and self.home is not None:
                    await self.tick()
                delay = next_tick - time.monotonic()
                if delay > 0:
                    await asyncio.sleep(delay)
                else:
                    next_tick = time.monotonic()
        except asyncio.CancelledError:
            pass

    async def tick(self):
        self.ticks += 1
        mode = self.args.mode
        # --command "a;b": the commands one after another, 1.5 s apart (e.g. "/agree;/ffa" on the PvP server).
        commands = [c.strip() for c in self.args.command.split(";") if c.strip()] if self.args.command else []
        if self.commands_sent < len(commands) and self.ticks >= (self.args.command_delay + 1.5 * self.commands_sent) * 20:
            await self.send(SB_CHAT_COMMAND, string(commands[self.commands_sent].lstrip("/")))
            self.commands_sent += 1
            self.stats["commands"] += 1
        moved = False
        if mode in ("wander", "fight"):
            radius = self.args.radius if mode == "wander" else min(self.args.radius, 4.0)
            if self.target is None or self.rng.random() < 0.01:
                angle = self.rng.uniform(0, math.tau)
                dist = self.rng.uniform(0, radius)
                self.target = (self.home[0] + math.cos(angle) * dist, self.home[2] + math.sin(angle) * dist)
            dx, dz = self.target[0] - self.x, self.target[1] - self.z
            distance = math.hypot(dx, dz)
            if distance > 0.05:
                step = min(WALK, distance)
                self.x += dx / distance * step
                self.z += dz / distance * step
                self.yaw = math.degrees(math.atan2(-dx, dz))
                moved = True
            else:
                self.target = None
        if self.ticks % 5 == 0:
            self.yaw = (self.yaw + self.rng.uniform(-25, 25)) % 360
            self.pitch = max(-30.0, min(30.0, self.pitch + self.rng.uniform(-5, 5)))
            moved = True
        if moved:
            await self.send(SB_MOVE_POS_ROT, struct.pack(">dddffB", self.x, self.y, self.z, self.yaw, self.pitch, 1))
        elif self.ticks % 20 == 0:
            await self.send(SB_MOVE_POS, struct.pack(">dddB", self.x, self.y, self.z, 1))
        await self.send(SB_CLIENT_TICK_END)
        if mode == "fight" and self.ticks % 10 == self.index % 10 and self.health > 0 and self.entities:
            best, best_d = None, REACH2
            for entity, (ex, ey, ez) in self.entities.items():
                d = (ex - self.x) ** 2 + (ey - self.y) ** 2 + (ez - self.z) ** 2
                if d < best_d:
                    best, best_d = entity, d
            if best is not None:
                await self.send(SB_INTERACT, varint(best) + varint(1) + b"\x00")
                await self.send(SB_SWING, varint(0))
                self.stats["attacks"] += 1


async def query_protocol(host: str, port: int) -> int:
    reader, writer = await asyncio.open_connection(host, port)
    try:
        payload = b"\x00" + varint(774) + string(host) + struct.pack(">H", port) + varint(1)
        writer.write(varint(len(payload)) + payload + varint(1) + b"\x00")
        await writer.drain()
        data = await asyncio.wait_for(reader.read(65536), 5)
        _, i = read_varint(data, 0)
        _, i = read_varint(data, i)
        length, i = read_varint(data, i)
        return int(json.loads(data[i:i + length].decode("utf-8"))["version"]["protocol"])
    finally:
        writer.close()


async def write_stats(path: str, stats: dict, stop: asyncio.Event):
    while not stop.is_set():
        tmp = path + ".tmp"
        with open(tmp, "w", encoding="utf-8") as handle:
            json.dump({**stats, "time": time.time()}, handle)
        os.replace(tmp, path)
        try:
            await asyncio.wait_for(stop.wait(), 2.0)
        except asyncio.TimeoutError:
            pass


async def worker(args):
    if not args.protocol:
        args.protocol = await query_protocol(args.host, args.port)
    args.start_base = args.start if args.base < 0 else args.base
    stats = new_stats()
    stop = asyncio.Event()
    writer = asyncio.create_task(write_stats(args.stats_file, stats, stop)) if args.stats_file else None
    bots = [Bot(args.start + k * args.stride, args, stats) for k in range(args.count)]
    await asyncio.gather(*(bot.run() for bot in bots))
    stop.set()
    if writer:
        await writer
    return stats


def merge(parts: list[dict]) -> dict:
    total = new_stats()
    for part in parts:
        for key, value in part.items():
            if isinstance(value, dict) and key in total:
                for k, v in value.items():
                    total[key][k] = total[key].get(k, 0) + v
            elif isinstance(value, (int, float)) and key in total:
                total[key] += value
    return total


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--host", default="127.0.0.1")
    parser.add_argument("--port", type=int, default=25565)
    parser.add_argument("--virtual-host", default="", help="address in the handshake (a forced host, e.g. pvp.meteus.xgs.kr)")
    parser.add_argument("--count", type=int, default=50)
    parser.add_argument("--start", type=int, default=0)
    parser.add_argument("--prefix", default="Load")
    parser.add_argument("--mode", choices=["idle", "wander", "fight"], default="wander")
    parser.add_argument("--radius", type=float, default=6.0)
    parser.add_argument("--command", default="")
    parser.add_argument("--command-delay", type=float, default=5.0, help="seconds after spawn")
    parser.add_argument("--duration", type=float, default=120.0, help="seconds each bot stays connected")
    parser.add_argument("--ramp", type=float, default=0.1, help="seconds between two joins")
    parser.add_argument("--view-distance", type=int, default=10)
    parser.add_argument("--protocol", type=int, default=0)
    parser.add_argument("--procs", type=int, default=1, help="split the bots over this many processes")
    parser.add_argument("--stride", type=int, default=1, help=argparse.SUPPRESS)
    parser.add_argument("--base", type=int, default=-1, help=argparse.SUPPRESS)
    parser.add_argument("--stats-file", default="")
    args = parser.parse_args()
    sys.stdout.reconfigure(encoding="utf-8")

    if args.procs <= 1:
        stats = asyncio.run(worker(args))
        print(json.dumps(stats, ensure_ascii=False), flush=True)
        return

    procs = []
    for p in range(args.procs):
        # Process p owns bots p, p+procs, p+2*procs ...: joins stay evenly spaced over time.
        count = len(range(p, args.count, args.procs))
        if count <= 0:
            break
        cmd = [sys.executable, "-I", os.path.abspath(__file__), "--host", args.host, "--port", str(args.port),
               "--count", str(count), "--start", str(args.start + p), "--stride", str(args.procs), "--base", str(args.start),
               "--prefix", args.prefix, "--mode", args.mode, "--radius", str(args.radius),
               "--command-delay", str(args.command_delay), "--duration", str(args.duration),
               "--ramp", str(args.ramp), "--view-distance", str(args.view_distance), "--protocol", str(args.protocol)]
        if args.command:
            cmd += ["--command", args.command]
        if args.virtual_host:
            cmd += ["--virtual-host", args.virtual_host]
        if args.stats_file:
            cmd += ["--stats-file", f"{args.stats_file}.{p}"]
        procs.append(subprocess.Popen(cmd, stdout=subprocess.PIPE, text=True, encoding="utf-8"))
    parts = []
    for proc in procs:
        out, _ = proc.communicate()
        lines = [line for line in (out or "").splitlines() if line.startswith("{")]
        if lines:
            parts.append(json.loads(lines[-1]))
    print(json.dumps(merge(parts), ensure_ascii=False), flush=True)


if __name__ == "__main__":
    main()
