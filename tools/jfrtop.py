"""Where a server thread spends its time, from a JFR recording.

  python tools/jfrtop.py <recording.jfr> [--thread "Server thread"] [--top 40]

Reads the jdk.ExecutionSample events with the JDK's `jfr` tool (streamed, so large recordings are
fine), keeps the samples of one thread and prints three tables: the hottest frames (self time), the
methods most often on the stack (inclusive time) and a coarse grouping by subsystem. Sample shares
are shares of the thread's running time, so they add up to its busy CPU, not to wall time.
"""
from __future__ import annotations

import argparse
import collections
import re
import shutil
import subprocess
import sys
from pathlib import Path

FRAME = re.compile(r"^\s+(.+?)(?:\s+line:\s*-?\d+)?(?:\s+bci:\s*\d+)?\s*$")
THREAD = re.compile(r'sampledThread = "(.*?)"')
THREAD_GROUP = re.compile(r"\d+")

# First match wins; patterns are checked against each frame from the top of the stack down.
GROUPS = [
    ("entity tracker", ("ChunkMap$TrackedEntity", "ServerEntity.sendChanges", "ChunkMap.tick(", "ChunkMap.newTrackerTick")),
    ("player chunk loading/sending", ("RegionizedPlayerChunkLoader", "PlayerChunkSender", "ChunkSystem", "moonrise.patches.chunk_system")),
    ("packet handling (inbound)", ("ServerGamePacketListenerImpl.handle", "PacketUtils", "ServerCommonPacketListenerImpl")),
    ("network flush/encode", ("io.netty", "PacketEncoder", "Connection.send", "Connection.flush")),
    ("plugin scheduler", ("CraftScheduler", "CraftTask")),
    ("plugin events", ("SimplePluginManager.callEvent", "PaperEventManager", "RegisteredListener")),
    ("player tick", ("ServerPlayer.tick", "ServerPlayer.doTick", "Player.tick")),
    ("entity tick", ("ServerLevel.tickNonPassenger", "Entity.tick", "LivingEntity.tick", "LivingEntity.aiStep")),
    ("collisions/physics", ("Entity.move", "CollisionUtil", "Entity.collide", "pushEntities")),
    ("chunk ticking", ("ServerChunkCache.tick", "ServerLevel.tickChunk", "NaturalSpawner")),
    ("block ticks/entities", ("LevelTicks", "tickBlockEntities", "BlockEntity")),
    ("world/level misc", ("ServerLevel.tick", "MinecraftServer.tickChildren")),
    ("tick loop/sleep", ("MinecraftServer.waitUntilNextTick", "managedBlock", "LockSupport")),
]


def parse(path: Path, thread: str):
    jfr = shutil.which("jfr")
    if not jfr:
        raise SystemExit("the JDK's jfr tool is not on PATH")
    proc = subprocess.Popen([jfr, "print", "--events", "jdk.ExecutionSample", "--stack-depth", "96", str(path)],
                            stdout=subprocess.PIPE, text=True, encoding="utf-8", errors="replace")
    current_thread = None
    frames: list[str] = []
    in_stack = False
    for line in proc.stdout:
        if line.startswith("jdk.ExecutionSample"):
            current_thread, frames, in_stack = None, [], False
            continue
        if not in_stack:
            match = THREAD.search(line)
            if match:
                current_thread = match.group(1)
            elif line.strip().startswith("stackTrace = ["):
                in_stack = True
            continue
        stripped = line.strip()
        if stripped.startswith("]"):
            in_stack = False
            if frames and (thread == "*" or current_thread == thread):
                yield current_thread, frames
            continue
        if stripped == "...":
            continue
        match = FRAME.match(line)
        if match:
            frames.append(match.group(1))
    proc.wait()


def group_of(frames: list[str]) -> str:
    for name, needles in GROUPS:
        for frame in frames:
            if any(n in frame for n in needles):
                return name
    return "other"


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("recording")
    parser.add_argument("--thread", default="Server thread", help='"*" for every thread (adds a per-thread table)')
    parser.add_argument("--top", type=int, default=40)
    args = parser.parse_args()
    sys.stdout.reconfigure(encoding="utf-8")

    total = 0
    self_time = collections.Counter()
    inclusive = collections.Counter()
    groups = collections.Counter()
    threads = collections.Counter()
    for name, frames in parse(Path(args.recording), args.thread):
        total += 1
        threads[THREAD_GROUP.sub("#", name or "?")] += 1
        self_time[frames[0]] += 1
        for method in set(frames):
            inclusive[method] += 1
        groups[group_of(frames)] += 1
    if not total:
        raise SystemExit(f"no samples of thread {args.thread!r}")

    def table(title, counter, limit):
        print(f"\n== {title} ({total} samples) ==")
        for name, count in counter.most_common(limit):
            print(f"{100.0 * count / total:6.2f}%  {count:6d}  {name}")

    if args.thread == "*":
        table("threads", threads, 25)
    table("subsystems", groups, len(GROUPS) + 1)
    table("self time", self_time, args.top)
    table("inclusive", inclusive, args.top)


if __name__ == "__main__":
    main()
