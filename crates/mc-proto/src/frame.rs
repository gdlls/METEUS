//! Packet framing: `VarInt length | body`, and with compression enabled
//! `VarInt length | VarInt uncompressed length (0 = not compressed) | body or zlib(body)`.
//! `body` is `VarInt packet id | payload`.

use crate::buf::{ProtoError, Reader, Result, Writer, varint_len};
use libdeflater::{CompressionLvl, Compressor, Decompressor};
use std::cell::RefCell;

/// Vanilla maximum frame length (3-byte VarInt).
pub const MAX_FRAME: usize = (1 << 21) - 1;
/// Vanilla maximum uncompressed packet size (8 MiB).
pub const MAX_UNCOMPRESSED: usize = 1 << 23;

/// Compression settings for one connection.
pub struct Compression {
    pub threshold: usize,
    level: CompressionLvl,
}

/// zlib state is large (a compressor's match tables are hundreds of KiB) but only used within
/// one call, so each thread has one instead of each connection.
#[derive(Default)]
struct Zlib {
    /// By level; a server uses one or two.
    compressors: Vec<(CompressionLvl, Compressor)>,
    decompressor: Option<Decompressor>,
    /// Reused output buffer (avoids one allocation per compressed packet).
    scratch: Vec<u8>,
}

thread_local! {
    static ZLIB: RefCell<Zlib> = RefCell::default();
}

/// Scratch space a thread keeps after a larger packet.
const KEEP_SCRATCH: usize = 256 * 1024;

impl Compression {
    pub fn new(threshold: usize, level: i32) -> Self {
        Self {
            threshold,
            level: CompressionLvl::new(level).unwrap_or_default(),
        }
    }

    /// Decoder side only.
    pub fn decoder(threshold: usize) -> Self {
        Self {
            threshold,
            level: CompressionLvl::default(),
        }
    }

    /// Compresses `body` (id + payload) into a complete frame appended to `out`.
    pub fn encode(&mut self, body: &[u8], out: &mut Vec<u8>) {
        if body.len() < self.threshold {
            out.put_varint(body.len() as i32 + 1);
            out.put_u8(0);
            out.extend_from_slice(body);
            return;
        }
        ZLIB.with_borrow_mut(|z| {
            let i = z
                .compressors
                .iter()
                .position(|(l, _)| *l == self.level)
                .unwrap_or_else(|| {
                    z.compressors.push((self.level, Compressor::new(self.level)));
                    z.compressors.len() - 1
                });
            let compressor = &mut z.compressors[i].1;
            let bound = compressor.zlib_compress_bound(body.len());
            if z.scratch.len() < bound {
                z.scratch.resize(bound, 0);
            }
            let n = compressor
                .zlib_compress(body, &mut z.scratch[..bound])
                .expect("zlib bound is sufficient");
            out.put_varint((varint_len(body.len() as i32) + n) as i32);
            out.put_varint(body.len() as i32);
            out.extend_from_slice(&z.scratch[..n]);
            if z.scratch.len() > KEEP_SCRATCH {
                z.scratch = Vec::new();
            }
        });
    }

    /// Decodes the inside of a frame (after its length) into the packet body.
    pub fn decode(&mut self, frame: &[u8]) -> Result<Vec<u8>> {
        let mut r = Reader::new(frame);
        let size = r.varint()?;
        let rest = r.rest();
        if size == 0 {
            return Ok(rest.to_vec());
        }
        let size = size as usize;
        if size < self.threshold {
            return Err(ProtoError::BadCompression(format!(
                "size {size} below threshold {}",
                self.threshold
            )));
        }
        if size > MAX_UNCOMPRESSED {
            return Err(ProtoError::BadCompression(format!("size {size} too large")));
        }
        let mut out = vec![0u8; size];
        let n = ZLIB
            .with_borrow_mut(|z| {
                z.decompressor
                    .get_or_insert_with(Decompressor::new)
                    .zlib_decompress(rest, &mut out)
            })
            .map_err(|e| ProtoError::BadCompression(format!("{e:?}")))?;
        if n != size {
            return Err(ProtoError::BadCompression(format!(
                "got {n} bytes, header said {size}"
            )));
        }
        Ok(out)
    }
}

/// Appends an uncompressed frame (`VarInt length | body`).
pub fn encode_plain(body: &[u8], out: &mut Vec<u8>) {
    out.put_varint(body.len() as i32);
    out.extend_from_slice(body);
}

/// Splits frames out of a byte stream. Feed decrypted bytes with [`FrameDecoder::extend`],
/// then call [`FrameDecoder::next_frame`] until it returns `None`.
#[derive(Default)]
pub struct FrameDecoder {
    buf: Vec<u8>,
    start: usize,
}

impl FrameDecoder {
    pub fn extend(&mut self, bytes: &[u8]) {
        if self.start > 0 && self.start == self.buf.len() {
            self.buf.clear();
            self.start = 0;
        }
        self.buf.extend_from_slice(bytes);
    }

    /// Mutable access to bytes already buffered but not yet consumed by [`FrameDecoder::next_frame`].
    pub fn unread_mut(&mut self) -> &mut [u8] {
        &mut self.buf[self.start..]
    }

    /// The next complete frame's contents (without its length prefix).
    pub fn next_frame(&mut self) -> Result<Option<&[u8]>> {
        let avail = &self.buf[self.start..];
        // Read the length VarInt (at most 3 bytes for valid frames).
        let mut len: usize = 0;
        let mut header = 0;
        loop {
            if header == avail.len() {
                return Ok(None);
            }
            let b = avail[header];
            len |= ((b & 0x7F) as usize) << (7 * header);
            header += 1;
            if b & 0x80 == 0 {
                break;
            }
            if header == 3 {
                return Err(ProtoError::FrameTooBig(len));
            }
        }
        if len > MAX_FRAME {
            return Err(ProtoError::FrameTooBig(len));
        }
        if avail.len() < header + len {
            if self.start > 0 && self.buf.len() > 64 * 1024 {
                // Compact so the buffer does not grow without bound.
                self.buf.drain(..self.start);
                self.start = 0;
            }
            return Ok(None);
        }
        let from = self.start + header;
        self.start = from + len;
        Ok(Some(&self.buf[from..from + len]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_frames_split_across_reads() {
        let mut stream = Vec::new();
        encode_plain(&[0x00, 1, 2, 3], &mut stream);
        encode_plain(&vec![7u8; 300], &mut stream);
        let mut d = FrameDecoder::default();
        let mut frames = Vec::new();
        for chunk in stream.chunks(5) {
            d.extend(chunk);
            while let Some(f) = d.next_frame().unwrap() {
                frames.push(f.to_vec());
            }
        }
        assert_eq!(frames, vec![vec![0, 1, 2, 3], vec![7u8; 300]]);
    }

    #[test]
    fn compression_round_trip() {
        let mut c = Compression::new(256, 2);
        let small: Vec<u8> = (0..100).map(|i| i as u8).collect();
        let big: Vec<u8> = (0..5000).map(|i| (i % 17) as u8).collect();
        let mut stream = Vec::new();
        c.encode(&small, &mut stream);
        c.encode(&big, &mut stream);
        let mut d = FrameDecoder::default();
        d.extend(&stream);
        let f1 = d.next_frame().unwrap().unwrap().to_vec();
        let f2 = d.next_frame().unwrap().unwrap().to_vec();
        assert!(f2.len() < big.len());
        assert_eq!(c.decode(&f1).unwrap(), small);
        assert_eq!(c.decode(&f2).unwrap(), big);
    }

    #[test]
    fn rejects_compressed_below_threshold_and_oversize() {
        let mut c = Compression::new(256, 2);
        // Claims 10 uncompressed bytes: below threshold.
        assert!(c.decode(&[10, 0x78, 0x9c]).is_err());
        let mut d = FrameDecoder::default();
        d.extend(&[0xff, 0xff, 0xff, 0x01]);
        assert!(d.next_frame().is_err());
    }

    #[test]
    fn hostile_streams_never_panic_or_exceed_the_limits() {
        let mut seed = 0xD1B5_4A32_D192_ED03u64;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let mut c = Compression::new(64, 2);
        let mut valid = Vec::new();
        c.encode(&[5; 40], &mut valid);
        c.encode(&[6; 900], &mut valid);
        for _ in 0..5000 {
            let mut stream = valid.clone();
            for _ in 0..next() % 4 {
                let at = next() as usize % stream.len();
                stream[at] = next() as u8;
            }
            let mut d = FrameDecoder::default();
            'stream: for part in stream.chunks(1 + next() as usize % 64) {
                d.extend(part);
                loop {
                    match d.next_frame() {
                        Ok(Some(f)) => {
                            assert!(f.len() <= MAX_FRAME);
                            if let Ok(body) = c.decode(f) {
                                assert!(body.len() <= MAX_UNCOMPRESSED);
                            }
                        }
                        Ok(None) => break,
                        Err(_) => break 'stream,
                    }
                }
            }
        }
        // Uncompressed lengths outside 0 and threshold..=8 MiB are refused before allocating.
        for claimed in [-1, 1, 63, MAX_UNCOMPRESSED as i32 + 1, i32::MAX] {
            let mut f = Vec::new();
            f.put_varint(claimed);
            f.extend_from_slice(&[0x78, 0x9C, 3, 0]);
            assert!(c.decode(&f).is_err(), "{claimed}");
        }
    }
}
