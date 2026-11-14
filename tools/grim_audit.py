"""Which outbound (play, server -> client) packet types each part of Grim can react to.

  python tools/grim_audit.py [--grim <grim source dir>]

Every outbound packet listener in Grim (and PacketEvents' own) starts by comparing the packet type of the event and
does nothing for other types (read and recorded in docs/GRIM-FASTPATH.md). So a packet type that no Grim file
names cannot change anything when it goes through the listeners, and a listener or check whose class (with its
superclasses) never names a type cannot react to it. This script collects, from the Grim sources:

  - REFERENCED: every PacketType.Play.Server constant named anywhere in Grim, plus the types PacketEvents' own
    listeners handle (checked by hand in its decompiled InternalPacketListener / InternalBukkitPacketListener);
  - ROUTES: for each class that declares or inherits onPacketSend, the types named in its file and its ancestors'.

and writes vendor/overlays/grim/common/src/main/java/ac/grim/grimac/utils/meteus/MeteusSendAudit.java (read by the
overlaid PacketEvents encoder, event manager and Grim's CheckManager) and docs/GRIM-FASTPATH.md. Calls in an
onPacketSend that hand the event to something other than a PacketEvents wrapper are listed for review: such a class
would react through code in another file, and the special cases below must cover it.
"""
from __future__ import annotations

import argparse
import os
import re
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]
DEFAULT_GRIM = Path(os.environ["USERPROFILE"]) / "meteus-runtime" / "vendor-src" / "grim"
OUT_JAVA = REPO / "vendor" / "overlays" / "grim" / "common" / "src" / "main" / "java" / "ac" / "grim" / "grimac" / "utils" / "meteus" / "MeteusSendAudit.java"
OUT_DOC = REPO / "docs" / "GRIM-FASTPATH.md"

# PacketEvents' internal listeners (not Grim source): InternalPacketListener handles JOIN_GAME, RESPAWN and
# CONFIGURATION_START in play; InternalBukkitPacketListener JOIN_GAME. Their classes are not routed (always called).
PACKETEVENTS_PLAY_TYPES = {"JOIN_GAME", "RESPAWN", "CONFIGURATION_START"}
# Forwarding listeners: CheckManagerListener hands every play event to CheckManager, which calls the checks.
FORWARDERS = {"ac.grim.grimac.events.packets.CheckManagerListener"}

TYPE = re.compile(r"PacketType\.Play\.Server\.([A-Z0-9_]+)")
STATIC_IMPORT = re.compile(r"import\s+static\s+[\w.]+PacketType\.Play\.Server\.([A-Z0-9_]+)\s*;")
STATIC_IMPORT_ALL = re.compile(r"import\s+static\s+[\w.]+PacketType\.Play\.Server\.\*\s*;")
SERVER_IMPORT = re.compile(r"import\s+[\w.]+PacketType\.Play\.Server\s*;")
SERVER_DOT = re.compile(r"(?<![\w.])Server\.([A-Z0-9_]+)")
PACKAGE = re.compile(r"^\s*package\s+([\w.]+)\s*;", re.M)
CLASS = re.compile(r"\b(?:class|interface|enum|record)\s+(\w+)(?:<[^>{]*>)?(?:\s+extends\s+([\w.]+)(?:<[^>{]*>)?)?")
IMPORT = re.compile(r"^\s*import\s+([\w.]+)\s*;", re.M)
SEND = re.compile(r"void\s+onPacketSend\s*\(\s*(?:final\s+)?PacketSendEvent\s+(\w+)\s*\)")
HAND_OFF = r"(\w+(?:\.\w+)*)\s*\(([^()]*\b{name}\b[^()]*)\)"


def method_body(text: str, start: int) -> str:
    depth = 0
    i = text.index("{", start)
    for j in range(i, len(text)):
        if text[j] == "{":
            depth += 1
        elif text[j] == "}":
            depth -= 1
            if depth == 0:
                return text[i:j + 1]
    return text[i:]


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--grim", type=Path, default=DEFAULT_GRIM)
    args = parser.parse_args()
    files = sorted(p for d in ("common", "bukkit") for p in (args.grim / d / "src" / "main" / "java").rglob("*.java"))
    classes: dict[str, dict] = {}
    referenced: set[str] = set()
    handoffs: list[str] = []
    for path in files:
        text = path.read_text(encoding="utf-8", errors="replace")
        types = set(TYPE.findall(text)) | set(STATIC_IMPORT.findall(text))
        if STATIC_IMPORT_ALL.search(text):
            raise SystemExit(f"{path}: wildcard static import of PacketType.Play.Server; extend this script")
        if SERVER_IMPORT.search(text):
            types |= set(SERVER_DOT.findall(text))
        referenced |= types
        package = (PACKAGE.search(text) or [None, ""])[1] if PACKAGE.search(text) else ""
        imports = {imp.rsplit(".", 1)[-1]: imp for imp in IMPORT.findall(text)}
        match = CLASS.search(text)
        if not match:
            continue
        name = f"{package}.{match.group(1)}" if package else match.group(1)
        parent = match.group(2)
        if parent and "." not in parent:
            parent = imports.get(parent, f"{package}.{parent}")
        sends = list(SEND.finditer(text))
        classes[name] = {"file": path, "types": types, "parent": parent, "declares": bool(sends)}
        for send in sends:
            body = method_body(text, send.end())
            for call in re.finditer(HAND_OFF.format(name=re.escape(send.group(1))), body):
                callee = call.group(1)
                if callee.startswith("new ") or callee.split(".")[-1].startswith("Wrapper") or callee in ("super.onPacketSend",):
                    continue
                if re.search(r"new\s+Wrapper\w*\s*$", body[:call.start()].rsplit("\n", 1)[-1]):
                    continue
                handoffs.append(f"{name}: {callee}({call.group(2).strip()})")

    def lineage(name: str):
        seen = []
        while name in classes and name not in seen:
            seen.append(name)
            name = classes[name]["parent"]
        return seen

    routes: dict[str, set[str]] = {}
    for name in classes:
        chain = lineage(name)
        if not any(classes[c]["declares"] for c in chain):
            continue
        routes[name] = set().union(*(classes[c]["types"] for c in chain))
    referenced |= PACKETEVENTS_PLAY_TYPES
    for name in FORWARDERS:
        routes[name] = set(referenced)

    lines = [
        "package ac.grim.grimac.utils.meteus;",
        "",
        "import java.util.Map;",
        "import java.util.Set;",
        "",
        "/** Generated by METEUS tools/grim_audit.py from the Grim sources - do not edit. See docs/GRIM-FASTPATH.md. */",
        "public final class MeteusSendAudit {",
        "    private MeteusSendAudit() {",
        "    }",
        "",
        "    /** Play-state outbound packet types some listener can react to (constant names of PacketType.Play.Server). */",
        "    public static final Set<String> REFERENCED = Set.of(",
        ",\n".join(f'        "{t}"' for t in sorted(referenced)),
        "    );",
        "",
        "    /** For each listener/check class: the outbound types its class or a superclass names. */",
        "    public static final Map<String, Set<String>> ROUTES = Map.ofEntries(",
        ",\n".join(f'        Map.entry("{c}", Set.of({", ".join(chr(34) + t + chr(34) for t in sorted(ts))}))' for c, ts in sorted(routes.items())),
        "    );",
        "}",
        "",
    ]
    OUT_JAVA.parent.mkdir(parents=True, exist_ok=True)
    OUT_JAVA.write_text("\n".join(lines), encoding="utf-8", newline="\n")

    doc = [
        "# Grim 송신 경로 빠른 분배 (자동 생성: `python tools/grim_audit.py`)",
        "",
        "Grim과 PacketEvents의 송신(서버→클라이언트) 리스너는 전부 첫 줄에서 패킷 종류를 비교하고 다른 종류에는 아무것도 하지 않는다"
        " (2026-11-14 전수 확인: Grim `onPacketSend` 구현 28개, PacketEvents `InternalPacketListener`·`InternalBukkitPacketListener`)."
        " 그래서 다음 두 가지는 동작을 바꾸지 않는다.",
        "",
        "1. 아래 '참조 종류'에 없는 종류는 PacketEvents 이벤트를 만들지 않는다(누구도 그 종류를 비교 대상으로 갖지 않음).",
        "2. 리스너·검사는 자기 클래스(상위 클래스 포함)가 이름을 쓰는 종류에만 부른다. 표에 없는 클래스는 항상 부른다."
        " `CheckManagerListener`는 모든 이벤트를 검사들에 넘기므로 참조 종류 전체에 부른다.",
        "",
        "확인 장치: `-Dmeteus.grim.verify=true`로 띄우면 빠른 분배를 쓰지 않고 전체를 부르되, 생략했을 리스너가 버퍼를 읽거나"
        " 취소·래퍼·사후 작업·트랜잭션을 건드리면 ERROR를 남긴다(`tests/run_all.py --verify`). 끄기: `-Dmeteus.grim.fast=false`.",
        "",
        f"## 참조 종류 ({len(referenced)}개)",
        "",
        ", ".join(f"`{t}`" for t in sorted(referenced)),
        "",
        f"## 클래스별 종류 ({len(routes)}개 클래스)",
        "",
        "| 클래스 | 종류 |",
        "|---|---|",
    ]
    for c, ts in sorted(routes.items()):
        doc.append(f"| `{c.rsplit('.', 1)[-1]}` | {', '.join(sorted(ts)) if c not in FORWARDERS else '(참조 종류 전체)'} |")
    doc += ["", "## 이벤트를 다른 곳에 넘기는 호출 (검토 대상)", ""]
    doc += [f"- `{h}`" for h in sorted(set(handoffs))] or ["- 없음"]
    OUT_DOC.write_text("\n".join(doc) + "\n", encoding="utf-8", newline="\n")
    print(f"referenced types: {len(referenced)}, routed classes: {len(routes)}")
    print("hand-offs to review:")
    for h in sorted(set(handoffs)):
        print("  " + h)


if __name__ == "__main__":
    main()
