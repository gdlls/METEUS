#!/usr/bin/env python3
"""Derives data/versions/<p>/packets.json for 775..779 from ViaVersion's packet enums.

usage: python3 -I tools/protocol/derive_packets.py <ViaVersion checkout> [repo root]

A packet's id is its ordinal in Via's enum. The method is first checked on 774: the enums must
reproduce the vanilla report byte for byte, otherwise nothing is written.
Login ids come from the base enums; packets added later (26.4) are cut off by version.
"""
import json, pathlib, re, sys

RENAMES = {  # Via enum constant -> vanilla name, where they differ
    "DEBUG_BLOCK_VALUE": "debug/block_value",
    "DEBUG_CHUNK_VALUE": "debug/chunk_value",
    "DEBUG_ENTITY_VALUE": "debug/entity_value",
    "DEBUG_EVENT": "debug/event",
    "TRACKED_WAYPOINT": "waypoint",
}
LOGIN_CLIENTBOUND = ["login_disconnect", "hello", "login_finished", "login_compression", "custom_query",
                     "cookie_request", "apply_options"]
LOGIN_SERVERBOUND = ["hello", "key", "custom_query_answer", "login_acknowledged", "cookie_response",
                     "options_applied"]


def constants(via, enum):
    path = next(via.rglob(enum + ".java"))
    body = path.read_text(encoding="utf-8").split("enum " + enum, 1)[1].split("{", 1)[1].split(";", 1)[0]
    body = re.sub(r"//.*", "", body)
    return re.findall(r"[A-Z][A-Z0-9_]*", body)


def ids(names):
    return {"minecraft:" + RENAMES.get(n, n.lower()): {"protocol_id": i} for i, n in sorted(
        enumerate(names), key=lambda e: "minecraft:" + RENAMES.get(e[1], e[1].lower()))}


def report(via, base, play_out, play_in, conf_out, conf_in, new_login):
    login = lambda names, enum: dict(sorted(
        (("minecraft:" + n), {"protocol_id": i})
        for i, n in enumerate(names[:len(constants(via, enum)) - (0 if new_login else 1)])))
    return {
        "configuration": {"clientbound": ids(constants(via, conf_out)),
                          "serverbound": ids(constants(via, conf_in))},
        "handshake": base["handshake"],
        "login": {"clientbound": login(LOGIN_CLIENTBOUND, "ClientboundLoginPackets"),
                  "serverbound": login(LOGIN_SERVERBOUND, "ServerboundLoginPackets")},
        "play": {"clientbound": ids(constants(via, play_out)), "serverbound": ids(constants(via, play_in))},
        "status": base["status"],
    }


def main():
    via = pathlib.Path(sys.argv[1])
    root = pathlib.Path(sys.argv[2] if len(sys.argv) > 2 else ".")
    path = lambda p: root / f"data/versions/{p}/packets.json"
    base = json.loads(path(774).read_text(encoding="utf-8"))
    conf = "ConfigurationPackets"
    old = (f"Clientbound{conf}1_21_9", f"Serverbound{conf}1_21_9")
    check = report(via, base, "ClientboundPackets1_21_11", "ServerboundPackets1_21_6", *old, False)
    for state in base:
        for way in base[state]:
            a, b = base[state][way], check[state][way]
            if a != b:
                for n in sorted(a.keys() | b.keys()):
                    if a.get(n) != b.get(n):
                        print(f"774 {state} {way} {n}: vanilla {a.get(n)} via {b.get(n)}")
    if check != base:
        sys.exit("the method does not reproduce 774; nothing written")
    v26_1 = report(via, base, "ClientboundPackets26_1", "ServerboundPackets26_1", *old, False)
    v26_3 = report(via, base, "ClientboundPackets26_3", "ServerboundPackets26_3",
                   f"Clientbound{conf}26_3", old[1], False)
    v26_4 = report(via, base, "ClientboundPackets26_4", "ServerboundPackets26_3",
                   f"Clientbound{conf}26_4", old[1], True)
    for p, r in {775: v26_1, 776: v26_1, 777: v26_3, 778: v26_4, 779: v26_4}.items():
        path(p).parent.mkdir(parents=True, exist_ok=True)
        path(p).write_text(json.dumps(r, separators=(",", ":"), sort_keys=True), encoding="utf-8", newline="")
        print("wrote", path(p))


main()
