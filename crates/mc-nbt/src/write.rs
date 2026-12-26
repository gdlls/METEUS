use crate::mutf8;
use crate::tag::{Tag, TagType};

/// Writes a disk-form root: type id, `name`, payload.
pub fn write_named(name: &str, tag: &Tag, out: &mut Vec<u8>) {
    out.push(tag.tag_type() as u8);
    write_string(name, out);
    write_tag_payload(tag, out);
}

/// Writes a network-form root (1.20.2+): type id and payload. `None` writes a lone `End`.
pub fn write_unnamed(tag: Option<&Tag>, out: &mut Vec<u8>) {
    match tag {
        None => out.push(TagType::End as u8),
        Some(t) => {
            out.push(t.tag_type() as u8);
            write_tag_payload(t, out);
        }
    }
}

/// Writes a string with its u16 length prefix. Strings longer than 65535 encoded bytes are
/// truncated at a character boundary (vanilla throws; callers must keep text short).
fn write_string(s: &str, out: &mut Vec<u8>) {
    let len = mutf8::encoded_len(s);
    if len <= u16::MAX as usize {
        out.extend_from_slice(&(len as u16).to_be_bytes());
        mutf8::encode_into(s, out);
        return;
    }
    let mut cut = String::new();
    let mut n = 0;
    for c in s.chars() {
        let w = mutf8::encoded_len(c.encode_utf8(&mut [0; 4]));
        if n + w > u16::MAX as usize {
            break;
        }
        n += w;
        cut.push(c);
    }
    out.extend_from_slice(&(n as u16).to_be_bytes());
    mutf8::encode_into(&cut, out);
}

/// Writes only the payload of `tag` (no type id, no name).
pub fn write_tag_payload(tag: &Tag, out: &mut Vec<u8>) {
    match tag {
        Tag::Byte(v) => out.push(*v as u8),
        Tag::Short(v) => out.extend_from_slice(&v.to_be_bytes()),
        Tag::Int(v) => out.extend_from_slice(&v.to_be_bytes()),
        Tag::Long(v) => out.extend_from_slice(&v.to_be_bytes()),
        Tag::Float(v) => out.extend_from_slice(&v.to_bits().to_be_bytes()),
        Tag::Double(v) => out.extend_from_slice(&v.to_bits().to_be_bytes()),
        Tag::ByteArray(v) => {
            out.extend_from_slice(&(v.len() as i32).to_be_bytes());
            out.extend(v.iter().map(|&b| b as u8));
        }
        Tag::String(s) => write_string(s, out),
        Tag::List(l) => {
            out.push(if l.is_empty() {
                l.elem_type() as u8
            } else {
                l.get(0).unwrap().tag_type() as u8
            });
            out.extend_from_slice(&(l.len() as i32).to_be_bytes());
            for t in l.iter() {
                write_tag_payload(t, out);
            }
        }
        Tag::Compound(c) => {
            for (k, v) in c.iter() {
                out.push(v.tag_type() as u8);
                write_string(k, out);
                write_tag_payload(v, out);
            }
            out.push(TagType::End as u8);
        }
        Tag::IntArray(v) => {
            out.extend_from_slice(&(v.len() as i32).to_be_bytes());
            out.reserve(v.len() * 4);
            for x in v {
                out.extend_from_slice(&x.to_be_bytes());
            }
        }
        Tag::LongArray(v) => {
            out.extend_from_slice(&(v.len() as i32).to_be_bytes());
            out.reserve(v.len() * 8);
            for x in v {
                out.extend_from_slice(&x.to_be_bytes());
            }
        }
    }
}
