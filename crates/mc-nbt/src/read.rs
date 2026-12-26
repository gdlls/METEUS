use crate::mutf8;
use crate::tag::{Compound, List, Tag, TagType};
use std::fmt;

/// Bounds applied while reading, like vanilla `NbtAccounter`.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// Maximum size of the tag as vanilla `NbtAccounter` counts it: roughly the Java heap it
    /// would take, which is never less than the bytes it occupies on the wire. Small tags cost
    /// far more than their encoding (an empty compound is 1 byte in a list but counts 52).
    pub max_bytes: usize,
    /// Maximum nesting depth of lists/compounds (vanilla: 512).
    pub max_depth: usize,
}

impl Limits {
    /// Limits for data from clients (vanilla network default: 2 MiB, depth 512).
    pub const NETWORK: Limits = Limits {
        max_bytes: 2 * 1024 * 1024,
        max_depth: 512,
    };
    /// Limits for trusted files on disk (maps, schematics): size bounded by the input itself.
    pub const DISK: Limits = Limits {
        max_bytes: usize::MAX,
        max_depth: 512,
    };
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NbtError {
    /// Input ended in the middle of a tag.
    UnexpectedEnd,
    /// Unknown tag type id.
    BadTagType(u8),
    /// The root was not the expected type (for example `End` where a compound was required).
    BadRoot(u8),
    /// Nesting deeper than [`Limits::max_depth`].
    TooDeep,
    /// Tag larger than [`Limits::max_bytes`].
    TooBig,
    /// Negative array/list length.
    NegativeLength(i32),
}

impl fmt::Display for NbtError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NbtError::UnexpectedEnd => write!(f, "NBT input ended unexpectedly"),
            NbtError::BadTagType(t) => write!(f, "unknown NBT tag type {t}"),
            NbtError::BadRoot(t) => write!(f, "unexpected NBT root tag type {t}"),
            NbtError::TooDeep => write!(f, "NBT nesting too deep"),
            NbtError::TooBig => write!(f, "NBT tag too big"),
            NbtError::NegativeLength(n) => write!(f, "negative NBT length {n}"),
        }
    }
}

impl std::error::Error for NbtError {}

/// Reads a disk-form root tag: type id, root name, payload. Returns the root name, the tag
/// and the number of bytes consumed. A root of type `End` yields an empty compound (vanilla
/// writes a lone `00` for "no data").
pub fn read_named(bytes: &[u8], limits: Limits) -> Result<(String, Tag, usize), NbtError> {
    let mut r = Reader::new(bytes, limits);
    let ty = r.u8()?;
    if ty == 0 {
        return Ok((String::new(), Tag::Compound(Compound::new()), r.pos));
    }
    let ty = TagType::from_id(ty).ok_or(NbtError::BadTagType(ty))?;
    let name = r.string()?;
    let tag = r.payload(ty, 0)?;
    Ok((name, tag, r.pos))
}

/// Reads a network-form root tag (1.20.2+): type id and payload, no name. Returns `None` for
/// a lone `End` (vanilla "empty" optional NBT) and the number of bytes consumed.
pub fn read_unnamed(bytes: &[u8], limits: Limits) -> Result<(Option<Tag>, usize), NbtError> {
    let mut r = Reader::new(bytes, limits);
    let ty = r.u8()?;
    if ty == 0 {
        return Ok((None, r.pos));
    }
    let ty = TagType::from_id(ty).ok_or(NbtError::BadTagType(ty))?;
    let tag = r.payload(ty, 0)?;
    Ok((Some(tag), r.pos))
}

struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
    limits: Limits,
    /// `NbtAccounter.usage`.
    used: usize,
}

impl<'a> Reader<'a> {
    fn new(buf: &'a [u8], limits: Limits) -> Self {
        let end = buf.len().min(limits.max_bytes);
        Self {
            buf: &buf[..end],
            pos: 0,
            limits,
            used: 0,
        }
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], NbtError> {
        let end = self.pos.checked_add(n).ok_or(NbtError::TooBig)?;
        if end > self.buf.len() {
            return Err(if self.buf.len() == self.limits.max_bytes {
                NbtError::TooBig
            } else {
                NbtError::UnexpectedEnd
            });
        }
        let s = &self.buf[self.pos..end];
        self.pos = end;
        Ok(s)
    }

    /// `NbtAccounter.accountBytes`.
    fn account(&mut self, n: usize) -> Result<(), NbtError> {
        self.used = self.used.saturating_add(n);
        if self.used > self.limits.max_bytes {
            return Err(NbtError::TooBig);
        }
        Ok(())
    }

    fn remaining(&self) -> usize {
        self.buf.len() - self.pos
    }

    fn u8(&mut self) -> Result<u8, NbtError> {
        Ok(self.take(1)?[0])
    }

    fn i16(&mut self) -> Result<i16, NbtError> {
        Ok(i16::from_be_bytes(self.take(2)?.try_into().unwrap()))
    }

    fn u16(&mut self) -> Result<u16, NbtError> {
        Ok(u16::from_be_bytes(self.take(2)?.try_into().unwrap()))
    }

    fn i32(&mut self) -> Result<i32, NbtError> {
        Ok(i32::from_be_bytes(self.take(4)?.try_into().unwrap()))
    }

    fn i64(&mut self) -> Result<i64, NbtError> {
        Ok(i64::from_be_bytes(self.take(8)?.try_into().unwrap()))
    }

    fn string(&mut self) -> Result<String, NbtError> {
        Ok(self.sized_string()?.0)
    }

    /// A string and its length in UTF-16 units (what `String.length()` accounts for).
    fn sized_string(&mut self) -> Result<(String, usize), NbtError> {
        let len = self.u16()? as usize;
        let s = mutf8::decode(self.take(len)?);
        let units = if s.len() == len && s.is_ascii() {
            len
        } else {
            s.encode_utf16().count()
        };
        Ok((s, units))
    }

    /// Reads an array length and checks it fits in the remaining input.
    fn len(&mut self, elem_size: usize) -> Result<usize, NbtError> {
        let n = self.i32()?;
        if n < 0 {
            return Err(NbtError::NegativeLength(n));
        }
        let n = n as usize;
        if n.saturating_mul(elem_size) > self.remaining() {
            return Err(NbtError::UnexpectedEnd);
        }
        Ok(n)
    }

    fn payload(&mut self, ty: TagType, depth: usize) -> Result<Tag, NbtError> {
        // Fixed cost of each tag (`SELF_SIZE_IN_BYTES` of the vanilla classes).
        self.account(match ty {
            TagType::End => 0,
            TagType::Byte => 9,
            TagType::Short => 10,
            TagType::Int | TagType::Float => 12,
            TagType::Long | TagType::Double => 16,
            TagType::ByteArray | TagType::IntArray | TagType::LongArray => 24,
            TagType::String | TagType::List => 36,
            TagType::Compound => 48,
        })?;
        Ok(match ty {
            TagType::End => return Err(NbtError::BadTagType(0)),
            TagType::Byte => Tag::Byte(self.u8()? as i8),
            TagType::Short => Tag::Short(self.i16()?),
            TagType::Int => Tag::Int(self.i32()?),
            TagType::Long => Tag::Long(self.i64()?),
            TagType::Float => Tag::Float(f32::from_bits(self.i32()? as u32)),
            TagType::Double => Tag::Double(f64::from_bits(self.i64()? as u64)),
            TagType::ByteArray => {
                let n = self.len(1)?;
                self.account(n)?;
                Tag::ByteArray(self.take(n)?.iter().map(|&b| b as i8).collect())
            }
            TagType::String => {
                let (s, units) = self.sized_string()?;
                self.account(2 * units)?;
                Tag::String(s)
            }
            TagType::IntArray => {
                let n = self.len(4)?;
                self.account(n * 4)?;
                let raw = self.take(n * 4)?;
                Tag::IntArray(
                    raw.chunks_exact(4)
                        .map(|c| i32::from_be_bytes(c.try_into().unwrap()))
                        .collect(),
                )
            }
            TagType::LongArray => {
                let n = self.len(8)?;
                self.account(n * 8)?;
                let raw = self.take(n * 8)?;
                Tag::LongArray(
                    raw.chunks_exact(8)
                        .map(|c| i64::from_be_bytes(c.try_into().unwrap()))
                        .collect(),
                )
            }
            TagType::List => {
                if depth >= self.limits.max_depth {
                    return Err(NbtError::TooDeep);
                }
                let elem_id = self.u8()?;
                let elem = TagType::from_id(elem_id).ok_or(NbtError::BadTagType(elem_id))?;
                // Every element takes at least one byte except End, which has no payload.
                let n = self.len(if elem == TagType::End { 0 } else { 1 })?;
                if elem == TagType::End {
                    // Vanilla accepts a list of End only when empty.
                    if n > 0 {
                        return Err(NbtError::BadTagType(0));
                    }
                    return Ok(Tag::List(List::new()));
                }
                self.account(n * 4)?;
                // A nested list may claim everything that is left at every depth, so the
                // reservation stays small; longer lists grow as elements really arrive.
                let mut items = Vec::with_capacity(n.min(64));
                for _ in 0..n {
                    items.push(self.payload(elem, depth + 1)?);
                }
                Tag::List(List::from_parts(elem, items))
            }
            TagType::Compound => {
                if depth >= self.limits.max_depth {
                    return Err(NbtError::TooDeep);
                }
                let mut c = Compound::new();
                let mut index: Option<std::collections::HashMap<String, usize>> = None;
                loop {
                    let id = self.u8()?;
                    if id == 0 {
                        break;
                    }
                    let t = TagType::from_id(id).ok_or(NbtError::BadTagType(id))?;
                    let (key, units) = self.sized_string()?;
                    self.account(28 + 2 * units)?;
                    let v = self.payload(t, depth + 1)?;
                    let before = c.len();
                    if let Some(idx) = &mut index {
                        if let Some(&pos) = idx.get(&key) {
                            c.set_at(pos, v);
                        } else {
                            let pos = c.len();
                            idx.insert(key.clone(), pos);
                            c.push_raw(key, v);
                        }
                    } else {
                        c.push_read(key, v);
                        if c.len() == 32 {
                            let mut map = std::collections::HashMap::with_capacity(64);
                            for (pos, (k, _)) in c.iter().enumerate() {
                                map.insert(k.to_owned(), pos);
                            }
                            index = Some(map);
                        }
                    }
                    if c.len() > before {
                        self.account(36)?;
                    }
                }
                Tag::Compound(c)
            }
        })
    }
}
