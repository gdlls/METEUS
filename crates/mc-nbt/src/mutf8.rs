//! Java "modified UTF-8" (`DataInput#readUTF` / `DataOutput#writeUTF`).
//!
//! Differences from UTF-8: U+0000 is written as `C0 80`, and characters outside the BMP are
//! written as two 3-byte surrogates. Java strings may hold lone surrogates, which Rust strings
//! cannot; those decode to U+FFFD.

/// Decodes modified UTF-8. Malformed sequences decode to U+FFFD (Java would throw; for data
/// read from disk or clients we prefer to keep going and let validation happen above).
pub fn decode(bytes: &[u8]) -> String {
    // Fast path: plain ASCII without NUL is identical in both encodings.
    if bytes.iter().all(|&b| b != 0 && b < 0x80) {
        // SAFETY-free: ASCII is valid UTF-8.
        return String::from_utf8(bytes.to_vec()).unwrap_or_default();
    }
    let mut units: Vec<u16> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b < 0x80 {
            units.push(b as u16);
            i += 1;
        } else if b & 0xE0 == 0xC0 && i + 1 < bytes.len() && bytes[i + 1] & 0xC0 == 0x80 {
            units.push((((b & 0x1F) as u16) << 6) | (bytes[i + 1] & 0x3F) as u16);
            i += 2;
        } else if b & 0xF0 == 0xE0
            && i + 2 < bytes.len()
            && bytes[i + 1] & 0xC0 == 0x80
            && bytes[i + 2] & 0xC0 == 0x80
        {
            units.push(
                (((b & 0x0F) as u16) << 12)
                    | (((bytes[i + 1] & 0x3F) as u16) << 6)
                    | (bytes[i + 2] & 0x3F) as u16,
            );
            i += 3;
        } else {
            units.push(0xFFFD);
            i += 1;
        }
    }
    char::decode_utf16(units)
        .map(|r| r.unwrap_or('\u{FFFD}'))
        .collect()
}

/// Length in bytes of `s` encoded as modified UTF-8.
pub fn encoded_len(s: &str) -> usize {
    s.chars()
        .map(|c| match c as u32 {
            0 => 2,
            1..=0x7F => 1,
            0x80..=0x7FF => 2,
            0x800..=0xFFFF => 3,
            _ => 6,
        })
        .sum()
}

/// Appends `s` encoded as modified UTF-8 (without the length prefix).
pub fn encode_into(s: &str, out: &mut Vec<u8>) {
    if s.bytes().all(|b| b != 0 && b < 0x80) {
        out.extend_from_slice(s.as_bytes());
        return;
    }
    let mut buf = [0u16; 2];
    for c in s.chars() {
        for &u in c.encode_utf16(&mut buf).iter() {
            match u {
                1..=0x7F => out.push(u as u8),
                0 | 0x80..=0x7FF => {
                    out.push(0xC0 | ((u >> 6) & 0x1F) as u8);
                    out.push(0x80 | (u & 0x3F) as u8);
                }
                _ => {
                    out.push(0xE0 | ((u >> 12) & 0x0F) as u8);
                    out.push(0x80 | ((u >> 6) & 0x3F) as u8);
                    out.push(0x80 | (u & 0x3F) as u8);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round(s: &str) -> Vec<u8> {
        let mut v = Vec::new();
        encode_into(s, &mut v);
        assert_eq!(v.len(), encoded_len(s));
        assert_eq!(decode(&v), s);
        v
    }

    #[test]
    fn ascii_nul_korean_emoji() {
        assert_eq!(round("stone"), b"stone");
        assert_eq!(round("a\0b"), [b'a', 0xC0, 0x80, b'b']);
        // Korean is BMP: 3 bytes each, same as UTF-8.
        assert_eq!(round("로비"), "로비".as_bytes());
        // Emoji: surrogate pair, 6 bytes (UTF-8 would be 4).
        let e = round("\u{1F600}");
        assert_eq!(e, [0xED, 0xA0, 0xBD, 0xED, 0xB8, 0x80]);
    }

    #[test]
    fn malformed_becomes_replacement() {
        assert_eq!(decode(&[b'a', 0xFF, b'b']), "a\u{FFFD}b");
        // Lone high surrogate.
        assert_eq!(decode(&[0xED, 0xA0, 0xBD]), "\u{FFFD}");
    }
}
