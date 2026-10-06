"""Minimal NBT codec (big-endian Java edition) for the content tools.

Values decode to (type_id, value) pairs so a file can be edited and written back unchanged:
compound -> dict name -> (type, value), list -> (element_type, [values]), arrays -> lists of ints.
"""
from __future__ import annotations

import gzip
import struct

END, BYTE, SHORT, INT, LONG, FLOAT, DOUBLE, BYTE_ARRAY, STRING, LIST, COMPOUND, INT_ARRAY, LONG_ARRAY = range(13)


class _Reader:
    def __init__(self, data: bytes):
        self.data, self.pos = data, 0

    def take(self, fmt: str):
        size = struct.calcsize(fmt)
        value = struct.unpack_from(">" + fmt, self.data, self.pos)
        self.pos += size
        return value[0] if len(value) == 1 else value

    def string(self) -> str:
        length = self.take("H")
        raw = self.data[self.pos:self.pos + length]
        self.pos += length
        return raw.decode("utf-8", errors="surrogateescape")

    def payload(self, tag: int):
        if tag == BYTE: return self.take("b")
        if tag == SHORT: return self.take("h")
        if tag == INT: return self.take("i")
        if tag == LONG: return self.take("q")
        if tag == FLOAT: return self.take("f")
        if tag == DOUBLE: return self.take("d")
        if tag == BYTE_ARRAY: return [self.take("b") for _ in range(self.take("i"))]
        if tag == STRING: return self.string()
        if tag == LIST:
            element, count = self.take("b"), self.take("i")
            return (element, [self.payload(element) for _ in range(count)])
        if tag == COMPOUND:
            out = {}
            while True:
                child = self.take("b")
                if child == END:
                    return out
                name = self.string()
                out[name] = (child, self.payload(child))
        if tag == INT_ARRAY: return [self.take("i") for _ in range(self.take("i"))]
        if tag == LONG_ARRAY: return [self.take("q") for _ in range(self.take("i"))]
        raise ValueError(f"unknown tag {tag} at {self.pos}")


def _string(value: str) -> bytes:
    raw = value.encode("utf-8", errors="surrogateescape")
    return struct.pack(">H", len(raw)) + raw


def _payload(tag: int, value) -> bytes:
    if tag == BYTE: return struct.pack(">b", value)
    if tag == SHORT: return struct.pack(">h", value)
    if tag == INT: return struct.pack(">i", value)
    if tag == LONG: return struct.pack(">q", value)
    if tag == FLOAT: return struct.pack(">f", value)
    if tag == DOUBLE: return struct.pack(">d", value)
    if tag == BYTE_ARRAY: return struct.pack(">i", len(value)) + struct.pack(f">{len(value)}b", *value)
    if tag == STRING: return _string(value)
    if tag == LIST:
        element, items = value
        return struct.pack(">bi", element if items else END, len(items)) + b"".join(_payload(element, v) for v in items)
    if tag == COMPOUND:
        return b"".join(struct.pack(">b", t) + _string(k) + _payload(t, v) for k, (t, v) in value.items()) + b"\0"
    if tag == INT_ARRAY: return struct.pack(">i", len(value)) + struct.pack(f">{len(value)}i", *value)
    if tag == LONG_ARRAY: return struct.pack(">i", len(value)) + struct.pack(f">{len(value)}q", *value)
    raise ValueError(f"unknown tag {tag}")


def loads(data: bytes) -> tuple[str, dict]:
    """Root compound of an uncompressed named NBT blob -> (root name, compound)."""
    reader = _Reader(data)
    if reader.take("b") != COMPOUND:
        raise ValueError("root is not a compound")
    name = reader.string()
    return name, reader.payload(COMPOUND)


def dumps(root: dict, name: str = "") -> bytes:
    return struct.pack(">b", COMPOUND) + _string(name) + _payload(COMPOUND, root)


def read_gzip(path) -> tuple[str, dict]:
    with open(path, "rb") as f:
        return loads(gzip.decompress(f.read()))


def write_gzip(path, root: dict, name: str = ""):
    with open(path, "wb") as f:
        f.write(gzip.compress(dumps(root, name)))
