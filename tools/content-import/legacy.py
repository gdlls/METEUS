"""Legacy colour codes (&a, §l, &u) to MiniMessage."""
from __future__ import annotations

import re

COLORS = {"0": "black", "1": "dark_blue", "2": "dark_green", "3": "dark_aqua", "4": "dark_red", "5": "dark_purple",
          "6": "gold", "7": "gray", "8": "dark_gray", "9": "blue", "a": "green", "b": "aqua", "c": "red",
          "d": "light_purple", "e": "yellow", "f": "white"}
DECORATIONS = {"l": "bold", "o": "italic", "n": "underlined", "m": "strikethrough", "k": "obfuscated"}
EMPTY_PAIR = re.compile(r"<(\w+)></\1>")


def to_minimessage(text: str) -> str:
    """Converts legacy codes; a colour resets decorations (as in legacy formatting). DecentHolograms'
    &u (rainbow) becomes <rainbow>. Characters that MiniMessage treats as tags are escaped."""
    out = []
    open_tags: list[str] = []

    def close_all():
        while open_tags:
            out.append(f"</{open_tags.pop()}>")

    i = 0
    text = str(text)
    while i < len(text):
        ch = text[i]
        if ch in "&§" and i + 1 < len(text) and text[i + 1].lower() in "0123456789abcdefklmnoru":
            code = text[i + 1].lower()
            i += 2
            if code in COLORS or code == "r" or code == "u":
                close_all()
                if code in COLORS:
                    out.append(f"<{COLORS[code]}>")
                    open_tags.append(COLORS[code])
                elif code == "u":
                    out.append("<rainbow>")
                    open_tags.append("rainbow")
            elif code in DECORATIONS:
                out.append(f"<{DECORATIONS[code]}>")
                open_tags.append(DECORATIONS[code])
            continue
        out.append("\\<" if ch == "<" else ch)
        i += 1
    close_all()
    result = "".join(out)
    # "&b&l&u..." leaves tags that wrap nothing; drop them (repeatedly, for nested empty pairs).
    while True:
        cleaned = EMPTY_PAIR.sub("", result)
        if cleaned == result:
            return result
        result = cleaned


def strip(text: str) -> str:
    return re.sub(r"[&§][0-9a-fk-oruA-FK-ORU]", "", str(text)).strip()
