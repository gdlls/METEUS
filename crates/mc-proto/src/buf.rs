//! Protocol primitives (vanilla `FriendlyByteBuf` / `ByteBufCodecs`).

use mc_nbt::{Limits, Tag};
use mc_types::BlockPos;
use std::fmt;
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProtoError {
    /// Packet ended before a field was complete.
    Eof,
    /// VarInt/VarLong longer than allowed.
    VarIntTooLong,
    /// String longer than its declared maximum (in UTF-16 units, like vanilla).
    StringTooLong {
        len: usize,
        max: usize,
    },
    /// Bytes are not valid UTF-8.
    BadUtf8,
    /// A length, enum or id outside its valid range.
    Invalid(String),
    /// Bytes left over after decoding a packet.
    TrailingBytes(usize),
    /// Packet id unknown in this state/protocol.
    UnknownPacket {
        id: i32,
    },
    /// Packet not available in this protocol version.
    NotInVersion(&'static str),
    Nbt(mc_nbt::NbtError),
    /// Frame exceeds the protocol limit.
    FrameTooBig(usize),
    /// Compressed packet smaller than the threshold, or bad zlib data.
    BadCompression(String),
}

impl fmt::Display for ProtoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ProtoError::Eof => write!(f, "packet ended early"),
            ProtoError::VarIntTooLong => write!(f, "VarInt too long"),
            ProtoError::StringTooLong { len, max } => write!(f, "string of {len} exceeds {max}"),
            ProtoError::BadUtf8 => write!(f, "invalid UTF-8"),
            ProtoError::Invalid(m) => write!(f, "invalid value: {m}"),
            ProtoError::TrailingBytes(n) => write!(f, "{n} trailing bytes"),
            ProtoError::UnknownPacket { id } => write!(f, "unknown packet id {id:#04x}"),
            ProtoError::NotInVersion(p) => write!(f, "packet {p} does not exist in this protocol"),
            ProtoError::Nbt(e) => write!(f, "NBT: {e}"),
            ProtoError::FrameTooBig(n) => write!(f, "frame of {n} bytes too big"),
            ProtoError::BadCompression(m) => write!(f, "bad compression: {m}"),
        }
    }
}

impl std::error::Error for ProtoError {}

impl From<mc_nbt::NbtError> for ProtoError {
    fn from(e: mc_nbt::NbtError) -> Self {
        ProtoError::Nbt(e)
    }
}

pub type Result<T> = std::result::Result<T, ProtoError>;

/// Number of bytes `v` takes as a VarInt.
pub const fn varint_len(v: i32) -> usize {
    let v = v as u32;
    if v < 1 << 7 {
        1
    } else if v < 1 << 14 {
        2
    } else if v < 1 << 21 {
        3
    } else if v < 1 << 28 {
        4
    } else {
        5
    }
}

/// A cursor over one packet's bytes.
#[derive(Clone)]
pub struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    pub fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    pub fn remaining(&self) -> usize {
        self.buf.len() - self.pos
    }

    pub fn position(&self) -> usize {
        self.pos
    }

    /// Errors if bytes are left (vanilla rejects packets with trailing data).
    pub fn finish(&self) -> Result<()> {
        match self.remaining() {
            0 => Ok(()),
            n => Err(ProtoError::TrailingBytes(n)),
        }
    }

    pub fn bytes(&mut self, n: usize) -> Result<&'a [u8]> {
        if n > self.remaining() {
            return Err(ProtoError::Eof);
        }
        let s = &self.buf[self.pos..self.pos + n];
        self.pos += n;
        Ok(s)
    }

    /// Everything left.
    pub fn rest(&mut self) -> &'a [u8] {
        let s = &self.buf[self.pos..];
        self.pos = self.buf.len();
        s
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N]> {
        Ok(self.bytes(N)?.try_into().unwrap())
    }

    pub fn u8(&mut self) -> Result<u8> {
        Ok(self.array::<1>()?[0])
    }
    pub fn i8(&mut self) -> Result<i8> {
        Ok(self.u8()? as i8)
    }
    pub fn bool(&mut self) -> Result<bool> {
        Ok(self.u8()? != 0)
    }
    pub fn u16(&mut self) -> Result<u16> {
        Ok(u16::from_be_bytes(self.array()?))
    }
    pub fn i16(&mut self) -> Result<i16> {
        Ok(i16::from_be_bytes(self.array()?))
    }
    pub fn i32(&mut self) -> Result<i32> {
        Ok(i32::from_be_bytes(self.array()?))
    }
    pub fn i64(&mut self) -> Result<i64> {
        Ok(i64::from_be_bytes(self.array()?))
    }
    pub fn f32(&mut self) -> Result<f32> {
        Ok(f32::from_bits(self.i32()? as u32))
    }
    pub fn f64(&mut self) -> Result<f64> {
        Ok(f64::from_bits(self.i64()? as u64))
    }

    pub fn varint(&mut self) -> Result<i32> {
        let mut v: u32 = 0;
        for i in 0..5 {
            let b = self.u8()?;
            v |= ((b & 0x7F) as u32) << (7 * i);
            if b & 0x80 == 0 {
                return Ok(v as i32);
            }
        }
        Err(ProtoError::VarIntTooLong)
    }

    pub fn varlong(&mut self) -> Result<i64> {
        let mut v: u64 = 0;
        for i in 0..10 {
            let b = self.u8()?;
            v |= ((b & 0x7F) as u64) << (7 * i);
            if b & 0x80 == 0 {
                return Ok(v as i64);
            }
        }
        Err(ProtoError::VarIntTooLong)
    }

    /// A length prefix (VarInt) checked against `max` and the bytes left.
    pub fn len(&mut self, max: usize) -> Result<usize> {
        let n = self.varint()?;
        if n < 0 || n as usize > max {
            return Err(ProtoError::Invalid(format!("length {n} (max {max})")));
        }
        Ok(n as usize)
    }

    /// A string of at most `max` UTF-16 units (vanilla `readUtf(max)`).
    pub fn string(&mut self, max: usize) -> Result<String> {
        let n = self.varint()?;
        if n < 0 || n as usize > max * 3 {
            return Err(ProtoError::StringTooLong {
                len: n.max(0) as usize,
                max,
            });
        }
        let s = std::str::from_utf8(self.bytes(n as usize)?).map_err(|_| ProtoError::BadUtf8)?;
        let units = s.encode_utf16().count();
        if units > max {
            return Err(ProtoError::StringTooLong { len: units, max });
        }
        Ok(s.to_owned())
    }

    pub fn identifier(&mut self) -> Result<String> {
        self.string(32767)
    }

    pub fn uuid(&mut self) -> Result<Uuid> {
        Ok(Uuid::from_u64_pair(self.i64()? as u64, self.i64()? as u64))
    }

    pub fn block_pos(&mut self) -> Result<BlockPos> {
        Ok(BlockPos::unpack(self.i64()?))
    }

    /// VarInt-length byte array (vanilla `readByteArray`).
    pub fn byte_array(&mut self, max: usize) -> Result<&'a [u8]> {
        let n = self.len(max)?;
        self.bytes(n)
    }

    /// Network NBT (1.20.2+: unnamed root). `None` for an empty tag.
    pub fn nbt(&mut self) -> Result<Option<Tag>> {
        self.nbt_limited(Limits::NETWORK)
    }

    /// Network NBT only the server sends (vanilla "trusted" codecs): no heap quota, the size
    /// is bounded by the packet.
    pub fn nbt_trusted(&mut self) -> Result<Option<Tag>> {
        self.nbt_limited(Limits::DISK)
    }

    fn nbt_limited(&mut self, limits: Limits) -> Result<Option<Tag>> {
        let (tag, used) = mc_nbt::read_unnamed(&self.buf[self.pos..], limits)?;
        self.pos += used;
        Ok(tag)
    }

    /// Optional value prefixed by a boolean.
    pub fn option<T>(&mut self, f: impl FnOnce(&mut Self) -> Result<T>) -> Result<Option<T>> {
        if self.bool()? {
            Ok(Some(f(self)?))
        } else {
            Ok(None)
        }
    }

    /// VarInt-counted list.
    pub fn list<T>(&mut self, max: usize, mut f: impl FnMut(&mut Self) -> Result<T>) -> Result<Vec<T>> {
        let n = self.len(max)?;
        let mut v = Vec::with_capacity(n.min(1024));
        for _ in 0..n {
            v.push(f(self)?);
        }
        Ok(v)
    }

    /// `BitSet` as a VarInt-counted long array.
    pub fn bitset(&mut self) -> Result<Vec<i64>> {
        self.list(1 << 16, |r| r.i64())
    }

    /// `BitSet` as a byte array, lowest bits first (26.3+).
    pub fn byte_bitset(&mut self) -> Result<Vec<i64>> {
        Ok(self
            .byte_array(1 << 16)?
            .chunks(8)
            .map(|c| {
                let mut long = [0; 8];
                long[..c.len()].copy_from_slice(c);
                i64::from_le_bytes(long)
            })
            .collect())
    }
}

/// Writing helpers on `Vec<u8>`.
pub trait Writer {
    fn put_u8(&mut self, v: u8);
    fn put_slice(&mut self, s: &[u8]);

    fn put_i8(&mut self, v: i8) {
        self.put_u8(v as u8)
    }
    fn put_bool(&mut self, v: bool) {
        self.put_u8(v as u8)
    }
    fn put_u16(&mut self, v: u16) {
        self.put_slice(&v.to_be_bytes())
    }
    fn put_i16(&mut self, v: i16) {
        self.put_slice(&v.to_be_bytes())
    }
    fn put_i32(&mut self, v: i32) {
        self.put_slice(&v.to_be_bytes())
    }
    fn put_i64(&mut self, v: i64) {
        self.put_slice(&v.to_be_bytes())
    }
    fn put_f32(&mut self, v: f32) {
        self.put_slice(&v.to_bits().to_be_bytes())
    }
    fn put_f64(&mut self, v: f64) {
        self.put_slice(&v.to_bits().to_be_bytes())
    }
    fn put_varint(&mut self, v: i32) {
        let mut v = v as u32;
        loop {
            if v & !0x7F == 0 {
                self.put_u8(v as u8);
                return;
            }
            self.put_u8((v & 0x7F) as u8 | 0x80);
            v >>= 7;
        }
    }
    fn put_varlong(&mut self, v: i64) {
        let mut v = v as u64;
        loop {
            if v & !0x7F == 0 {
                self.put_u8(v as u8);
                return;
            }
            self.put_u8((v & 0x7F) as u8 | 0x80);
            v >>= 7;
        }
    }
    fn put_string(&mut self, s: &str) {
        self.put_varint(s.len() as i32);
        self.put_slice(s.as_bytes());
    }
    fn put_uuid(&mut self, u: Uuid) {
        let (a, b) = u.as_u64_pair();
        self.put_i64(a as i64);
        self.put_i64(b as i64);
    }
    fn put_block_pos(&mut self, p: BlockPos) {
        self.put_i64(p.pack());
    }
    fn put_byte_array(&mut self, b: &[u8]) {
        self.put_varint(b.len() as i32);
        self.put_slice(b);
    }
    fn put_bitset(&mut self, longs: &[i64]) {
        self.put_varint(longs.len() as i32);
        for l in longs {
            self.put_i64(*l);
        }
    }
    /// `BitSet.toByteArray` with its length (26.3+): lowest bits first, no trailing zeros.
    fn put_byte_bitset(&mut self, longs: &[i64]) {
        let mut bytes: Vec<u8> = longs.iter().flat_map(|l| l.to_le_bytes()).collect();
        while bytes.last() == Some(&0) {
            bytes.pop();
        }
        self.put_byte_array(&bytes);
    }
}

impl Writer for Vec<u8> {
    fn put_u8(&mut self, v: u8) {
        self.push(v);
    }
    fn put_slice(&mut self, s: &[u8]) {
        self.extend_from_slice(s);
    }
}

/// Writes network NBT (1.20.2+), `None` as an empty tag.
pub fn put_nbt(out: &mut Vec<u8>, tag: Option<&Tag>) {
    mc_nbt::write_unnamed(tag, out);
}

/// Vanilla `LpVec3` (1.21.9+): a velocity packed into 6 bytes (15 bits per axis plus a
/// shared scale), or a single zero byte. Algorithm copied from `net.minecraft.network.LpVec3`.
pub mod lp_vec3 {
    use super::{Reader, Result, Writer};

    fn pack(v: f64) -> i64 {
        // Java Math.round(double) = floor(x + 0.5).
        ((v * 0.5 + 0.5) * 32766.0 + 0.5).floor() as i64
    }

    fn unpack(p: i64) -> f64 {
        ((p & 32767) as f64).min(32766.0) * 2.0 / 32766.0 - 1.0
    }

    fn sanitize(v: f64) -> f64 {
        if v.is_nan() {
            0.0
        } else {
            v.clamp(-1.7179869183E10, 1.7179869183E10)
        }
    }

    pub fn write(out: &mut Vec<u8>, v: [f64; 3]) {
        let [x, y, z] = v.map(sanitize);
        let max = x.abs().max(y.abs()).max(z.abs());
        if max < 3.051944088384301E-5 {
            out.put_u8(0);
            return;
        }
        let l = max.ceil() as i64;
        let big = (l & 3) != l;
        let l1 = if big { (l & 3) | 4 } else { l };
        let packed = l1 | (pack(x / l as f64) << 3) | (pack(y / l as f64) << 18) | (pack(z / l as f64) << 33);
        out.put_u8(packed as u8);
        out.put_u8((packed >> 8) as u8);
        out.put_i32((packed >> 16) as i32);
        if big {
            out.put_varint((l >> 2) as i32);
        }
    }

    pub fn read(r: &mut Reader<'_>) -> Result<[f64; 3]> {
        let b0 = r.u8()? as i64;
        if b0 == 0 {
            return Ok([0.0; 3]);
        }
        let b1 = r.u8()? as i64;
        let rest = r.i32()? as u32 as i64;
        let l = (rest << 16) | (b1 << 8) | b0;
        let mut scale = b0 & 3;
        if b0 & 4 != 0 {
            scale |= (r.varint()? as u32 as i64) << 2;
        }
        let s = scale as f64;
        Ok([unpack(l >> 3) * s, unpack(l >> 18) * s, unpack(l >> 33) * s])
    }
}

/// Vanilla `Mth.packDegrees`: an angle as a byte (256 steps per turn).
pub fn pack_degrees(deg: f32) -> u8 {
    (deg * 256.0 / 360.0).floor() as i32 as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn varint_vectors() {
        // From wiki.vg / vanilla VarInt behaviour.
        let cases: &[(i32, &[u8])] = &[
            (0, &[0x00]),
            (1, &[0x01]),
            (127, &[0x7f]),
            (128, &[0x80, 0x01]),
            (255, &[0xff, 0x01]),
            (25565, &[0xdd, 0xc7, 0x01]),
            (2097151, &[0xff, 0xff, 0x7f]),
            (i32::MAX, &[0xff, 0xff, 0xff, 0xff, 0x07]),
            (-1, &[0xff, 0xff, 0xff, 0xff, 0x0f]),
            (i32::MIN, &[0x80, 0x80, 0x80, 0x80, 0x08]),
        ];
        for &(v, bytes) in cases {
            let mut out = Vec::new();
            out.put_varint(v);
            assert_eq!(out, bytes, "{v}");
            assert_eq!(varint_len(v), bytes.len());
            assert_eq!(Reader::new(bytes).varint().unwrap(), v);
        }
        assert_eq!(Reader::new(&[0xff; 6]).varint(), Err(ProtoError::VarIntTooLong));
    }

    #[test]
    fn varlong_vectors() {
        let cases: &[(i64, &[u8])] = &[
            (0, &[0]),
            (2147483648, &[0x80, 0x80, 0x80, 0x80, 0x08]),
            (i64::MAX, &[0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x7f]),
            (-1, &[0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01]),
        ];
        for &(v, bytes) in cases {
            let mut out = Vec::new();
            out.put_varlong(v);
            assert_eq!(out, bytes);
            assert_eq!(Reader::new(bytes).varlong().unwrap(), v);
        }
    }

    #[test]
    fn strings_and_limits() {
        let mut out = Vec::new();
        out.put_string("로비");
        assert_eq!(Reader::new(&out).string(2).unwrap(), "로비");
        assert!(matches!(
            Reader::new(&out).string(1),
            Err(ProtoError::StringTooLong { .. })
        ));
        let mut r = Reader::new(&[0x02, 0xff, 0xfe]);
        assert_eq!(r.string(16), Err(ProtoError::BadUtf8));
    }

    #[test]
    fn uuid_round_trip() {
        let u = Uuid::parse_str("069a79f4-44e9-4726-a5be-fca90e38aaf5").unwrap();
        let mut out = Vec::new();
        out.put_uuid(u);
        assert_eq!(out.len(), 16);
        assert_eq!(Reader::new(&out).uuid().unwrap(), u);
    }
}
