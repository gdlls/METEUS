//! AES-128-CFB8 as used by Minecraft after the encryption handshake (before 26.4 the shared
//! secret is both key and IV). Uses AES-NI when the CPU has it (via the `aes` crate).
//!
//! CFB8 encryption is inherently serial per stream (one block cipher call per byte); the
//! net layer can interleave several connections (see `encrypt_many`).

use aes::Aes128;
use aes::cipher::{BlockEncrypt, KeyInit, generic_array::GenericArray};

/// One direction of an encrypted stream.
pub struct Cfb8 {
    cipher: Aes128,
    /// The last 16 ciphertext bytes, oldest in the most significant byte.
    iv: u128,
}

/// Blocks decrypted per cipher call (the width of the `aes` crate's AES-NI code).
const BATCH: usize = 8;

impl Cfb8 {
    pub fn new(shared_secret: &[u8; 16]) -> Self {
        Self::with_iv(shared_secret, shared_secret)
    }

    pub fn with_iv(key: &[u8; 16], iv: &[u8; 16]) -> Self {
        Self {
            cipher: Aes128::new(GenericArray::from_slice(key)),
            iv: u128::from_be_bytes(*iv),
        }
    }

    #[inline]
    fn keystream(&self) -> u8 {
        let mut block = self.iv.to_be_bytes().into();
        self.cipher.encrypt_block(&mut block);
        block[0]
    }

    #[inline]
    fn shift(&mut self, c: u8) {
        self.iv = self.iv << 8 | c as u128;
    }

    /// Encrypts in place.
    pub fn encrypt(&mut self, data: &mut [u8]) {
        for b in data {
            let c = *b ^ self.keystream();
            self.shift(c);
            *b = c;
        }
    }

    /// Decrypts in place.
    pub fn decrypt(&mut self, data: &mut [u8]) {
        // Unlike encryption every cipher input is known up front, so blocks go in batches.
        let mut batches = data.chunks_exact_mut(BATCH);
        for bytes in &mut batches {
            let mut blocks = [GenericArray::default(); BATCH];
            for (block, &c) in blocks.iter_mut().zip(bytes.iter()) {
                *block = self.iv.to_be_bytes().into();
                self.shift(c);
            }
            self.cipher.encrypt_blocks(&mut blocks);
            for (b, block) in bytes.iter_mut().zip(&blocks) {
                *b ^= block[0];
            }
        }
        for b in batches.into_remainder() {
            let c = *b;
            *b = c ^ self.keystream();
            self.shift(c);
        }
    }
}

/// Encrypts several independent streams together so the AES unit stays busy: each round
/// encrypts one byte of every still-active stream with a single multi-block call.
pub fn encrypt_many(streams: &mut [(&mut Cfb8, &mut [u8])]) {
    const LANES: usize = 8;
    for group in streams.chunks_mut(LANES) {
        let longest = group.iter().map(|(_, d)| d.len()).max().unwrap_or(0);
        let mut blocks = [GenericArray::default(); LANES];
        for i in 0..longest {
            let n = group.len();
            for (lane, (s, _)) in group.iter().enumerate() {
                blocks[lane] = s.iv.to_be_bytes().into();
            }
            // Every lane shares the same key only if streams share it; they do not, so each
            // lane uses its own cipher. The win comes from issuing the calls back to back.
            for (lane, (s, _)) in group.iter().enumerate() {
                s.cipher.encrypt_block(&mut blocks[lane]);
            }
            for (lane, (s, d)) in group.iter_mut().enumerate().take(n) {
                if i < d.len() {
                    let c = d[i] ^ blocks[lane][0];
                    d[i] = c;
                    s.shift(c);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    // Generated with the JDK: Cipher "AES/CFB8/NoPadding", key = iv = 00..0f,
    // plaintext p[i] = i*7+3 (70 bytes), encrypted twice in a row on one cipher.
    const V1: &str = "096b06fb59870ac3ca977fa00231e3423699d97baa2a1167471432d3883f2acecaaf67e9de0de52b50cf29b2f635d93edfd1df44334e4f1bc4891ac99f6d229af2e138444649";
    const V2: &str = "9ec797d9656cd3a6b9ba42e5903b632e1dc37b9f5e4ea9d2913fe0f0e6110c1372e656b3b23a0269eb1fbe2c2765a62e1e57da6166e99f43fdef67c25be95a0f27adebfb6298";

    fn key() -> [u8; 16] {
        std::array::from_fn(|i| i as u8)
    }

    fn plain() -> Vec<u8> {
        (0..70).map(|i| (i * 7 + 3) as u8).collect()
    }

    #[test]
    fn matches_jdk() {
        let mut enc = Cfb8::new(&key());
        let mut a = plain();
        enc.encrypt(&mut a);
        assert_eq!(a, hex(V1));
        let mut b = plain();
        enc.encrypt(&mut b);
        assert_eq!(b, hex(V2));

        let mut dec = Cfb8::new(&key());
        dec.decrypt(&mut a);
        dec.decrypt(&mut b);
        assert_eq!(a, plain());
        assert_eq!(b, plain());
    }

    #[test]
    fn decrypt_is_independent_of_how_the_stream_is_cut() {
        let text: Vec<u8> = (0..500u32).map(|i| ((i * i) >> 3) as u8).collect();
        let mut wire = text.clone();
        Cfb8::new(&key()).encrypt(&mut wire);
        for step in 1..40 {
            let mut dec = Cfb8::new(&key());
            let mut got = wire.clone();
            got.chunks_mut(step).for_each(|part| dec.decrypt(part));
            assert_eq!(got, text, "pieces of {step}");
        }
    }

    #[test]
    fn many_equals_single() {
        let mut solo = Cfb8::new(&key());
        let mut expect = plain();
        solo.encrypt(&mut expect);
        let mut s1 = Cfb8::new(&key());
        let mut s2 = Cfb8::new(&key());
        let mut d1 = plain();
        let mut d2 = plain()[..10].to_vec();
        encrypt_many(&mut [(&mut s1, &mut d1[..]), (&mut s2, &mut d2[..])]);
        assert_eq!(d1, expect);
        assert_eq!(d2, expect[..10]);
    }
}
