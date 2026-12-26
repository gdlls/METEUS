//! The 26.4+ login key exchange: X25519, HKDF-SHA256 and one AES/CFB8 stream per direction.
//! Layout and constants follow ViaVersion's `SessionKeys26_4`; the tests hold its output.

use mc_proto::crypto::Cfb8;
use ring::agreement::{EphemeralPrivateKey, UnparsedPublicKey, X25519, agree_ephemeral};
use ring::hmac;
use ring::rand::SystemRandom;
use std::io;

/// The name the server signs the exchange with, sent in the encryption request.
pub const SERVER_NAME: &str = "server";

/// `SubjectPublicKeyInfo` header of an X25519 key (RFC 8410); the 32 key bytes follow.
const DER_HEADER: [u8; 12] = [
    0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x6e, 0x03, 0x21, 0x00,
];

/// Fixed part of the HKDF salt, behind the exchange's own.
const HKDF_SALT: [i64; 3] = [3195254534265565831, 8302438179253405948, 6794457759077931664];

fn bad(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg)
}

/// The server's half of one exchange.
pub struct KeyPair {
    private: EphemeralPrivateKey,
    /// Sent in the encryption request.
    pub public_der: Vec<u8>,
}

impl KeyPair {
    pub fn generate() -> io::Result<Self> {
        let failed = |_| io::Error::other("X25519 key generation");
        let private = EphemeralPrivateKey::generate(&X25519, &SystemRandom::new()).map_err(failed)?;
        let public = private.compute_public_key().map_err(failed)?;
        Ok(Self {
            private,
            public_der: [&DER_HEADER[..], public.as_ref()].concat(),
        })
    }

    /// Derives the keys shared with the peer that sent `peer_der`. The side called `server`
    /// is the one whose name is [`SERVER_NAME`].
    pub fn agree(self, server: bool, peer_der: &[u8], exchange: &Exchange<'_>) -> io::Result<SessionKeys> {
        let raw = peer_der
            .strip_prefix(&DER_HEADER)
            .filter(|raw| raw.len() == 32)
            .ok_or_else(|| bad("not an X25519 key"))?;
        let (server_der, client_der) = if server {
            (&self.public_der[..], peer_der)
        } else {
            (peer_der, &self.public_der[..])
        };
        agree_ephemeral(self.private, &UnparsedPublicKey::new(&X25519, raw), |secret| {
            SessionKeys::derive(secret, server_der, client_der, exchange)
        })
        .map_err(|_| bad("key agreement"))
    }
}

/// What both sides know besides the keys.
#[derive(Clone, Copy, Debug)]
pub struct Exchange<'a> {
    pub player: &'a str,
    /// Protocol number the client connected with.
    pub protocol: i32,
    pub salt: i64,
    /// The server asked the client to join the session server.
    pub authenticate: bool,
}

pub struct SessionKeys {
    to_client: ([u8; 16], [u8; 16]),
    to_server: ([u8; 16], [u8; 16]),
    /// Proof of the exchange, sent by the client.
    pub digest: [u8; 32],
    /// The hash the client joins the session server with.
    pub server_hash: String,
}

impl SessionKeys {
    fn derive(secret: &[u8], server_der: &[u8], client_der: &[u8], x: &Exchange<'_>) -> Self {
        let mut salt = x.salt.to_be_bytes().to_vec();
        salt.extend(HKDF_SALT.iter().flat_map(|l| l.to_be_bytes()));
        let prk = hmac(&salt, &[secret]);
        let names = format!("a={SERVER_NAME};b={}", x.player);
        let expand = |info: String| hmac(&prk, &[info.as_bytes(), &[1]]);
        let stream_key = |way: &str| -> [u8; 16] {
            let block = expand(format!("{way};{names};protocol={}", x.protocol));
            std::array::from_fn(|i| block[i])
        };
        let digest = hmac(
            &expand(format!("verify;{names}")),
            &[
                &x.protocol.to_be_bytes(),
                b"+",
                &x.salt.to_be_bytes(),
                b"+",
                &[if x.authenticate { 1 } else { 2 }],
                b"+",
                SERVER_NAME.as_bytes(),
                b"+",
                server_der,
                b"+",
                x.player.as_bytes(),
                b"+",
                client_der,
            ],
        );
        let login = hmac(
            &expand(format!("authenticate;{names}")),
            &[server_der, b"+", client_der],
        );
        // The initial vectors come from a `java.util.Random` seeded with the digest's hash code.
        let seed = digest
            .iter()
            .fold(1i32, |h, b| h.wrapping_mul(31).wrapping_add(*b as i8 as i32));
        let mut random = JavaRandom::new(seed as i64);
        let to_client_iv = random.next_16();
        let to_server_iv = random.next_16();
        Self {
            to_client: (stream_key("a_to_b"), to_client_iv),
            to_server: (stream_key("b_to_a"), to_server_iv),
            digest,
            server_hash: base32_hex(&login[..25]),
        }
    }

    /// The stream for what the server sends.
    pub fn clientbound(&self) -> Cfb8 {
        Cfb8::with_iv(&self.to_client.0, &self.to_client.1)
    }

    /// The stream for what the client sends.
    pub fn serverbound(&self) -> Cfb8 {
        Cfb8::with_iv(&self.to_server.0, &self.to_server.1)
    }

    /// Compares the client's proof without leaking where it differs.
    pub fn verify(&self, digest: &[u8; 32]) -> bool {
        let diff = self.digest.iter().zip(digest).fold(0, |d, (a, b)| d | (a ^ b));
        std::hint::black_box(diff) == 0
    }
}

fn hmac(key: &[u8], parts: &[&[u8]]) -> [u8; 32] {
    let mut ctx = hmac::Context::with_key(&hmac::Key::new(hmac::HMAC_SHA256, key));
    parts.iter().for_each(|p| ctx.update(p));
    let tag = ctx.sign();
    std::array::from_fn(|i| tag.as_ref()[i])
}

/// RFC 4648 base32hex without padding; the length must be a multiple of five.
fn base32_hex(data: &[u8]) -> String {
    data.chunks_exact(5)
        .flat_map(|c| {
            let bits = c.iter().fold(0u64, |b, x| b << 8 | *x as u64);
            (0..8).map(move |i| {
                b"0123456789ABCDEFGHIJKLMNOPQRSTUV"[(bits >> (35 - 5 * i)) as usize & 31] as char
            })
        })
        .collect()
}

/// The part of `java.util.Random` that `nextBytes` needs.
struct JavaRandom(i64);

impl JavaRandom {
    const MASK: i64 = (1 << 48) - 1;

    fn new(seed: i64) -> Self {
        Self((seed ^ 0x5DEE_CE66D) & Self::MASK)
    }

    fn next_16(&mut self) -> [u8; 16] {
        let mut out = [0; 16];
        for word in out.chunks_exact_mut(4) {
            self.0 = self.0.wrapping_mul(0x5DEE_CE66D).wrapping_add(0xB) & Self::MASK;
            word.copy_from_slice(&((self.0 >> 16) as i32).to_le_bytes());
        }
        out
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

    // Printed by ViaVersion's `SessionKeys26_4` on the JDK for one pair of keys: the shared
    // secret, both public keys, and with and without authentication the digest and
    // `cipher(i * 7 + 3)` for 40 bytes in both directions.
    const SECRET: &str = "ff862b24b533d5fc9f56810759e96ef9f5abf6acf3029a96fdb528af78025b47";
    const SERVER: &str =
        "302a300506032b656e0321000bd86f89bbebaef105c1e984bd2d5f924575fedb80481bd3cfd73642f77fca26";
    const CLIENT: &str =
        "302a300506032b656e0321005229d49f115a8b36b0026b3f09ca4395c026137a33b07f2027c6e61a8b3d9e6c";
    const JDK: [(bool, &str, &str, &str); 2] = [
        (
            true,
            "967297fb0a942d89d49461c5a2c85b8e3f7d08f40d0c41f2c3668eea34fbd766",
            "98dd5cf46f35000a5fbf2c057ea53efceb433b3125bdfd311ae209736eb986297146b71c94d734ad",
            "7fb33963fbcbe985ab5a678acacb2c0203b07dd9ff7f14d715ff14139449713a9ac06455c82240a4",
        ),
        (
            false,
            "24aa34c52fc68d818102f6fafd8ff0b3ca78791daa49ace7dd3bc3d2dbda22fa",
            "6a11df74a2d9a1ea40c5cb492257f455989ffc046e28e8837c84a016cf2a941590cdd20719813f9f",
            "4d44e9d381ca122f9181ba8044362d67224db93f9570d26a5d6eb63af63042e3720358d1d4165fca",
        ),
    ];

    #[test]
    fn derived_keys_match_viaversion_on_the_jdk() {
        for (authenticate, digest, to_client, to_server) in JDK {
            let keys = SessionKeys::derive(
                &hex(SECRET),
                &hex(SERVER),
                &hex(CLIENT),
                &Exchange {
                    player: "Notch",
                    protocol: 779,
                    salt: 0x8123_4567_89ab_cdefu64 as i64,
                    authenticate,
                },
            );
            assert_eq!(keys.digest.to_vec(), hex(digest));
            assert_eq!(keys.server_hash, "C06989QCFJ0PPFNU3ADO53OE28G2SN7DLHADBJA9");
            let plain: Vec<u8> = (0..40).map(|i| (i * 7 + 3) as u8).collect();
            for (mut stream, expect) in [(keys.clientbound(), to_client), (keys.serverbound(), to_server)] {
                let mut data = plain.clone();
                stream.encrypt(&mut data);
                assert_eq!(data, hex(expect));
            }
        }
    }

    #[test]
    fn both_sides_agree_and_foreign_keys_are_refused() {
        let x = Exchange {
            player: "Bob",
            protocol: 778,
            salt: 5,
            authenticate: true,
        };
        let (server, client) = (KeyPair::generate().unwrap(), KeyPair::generate().unwrap());
        let (server_der, client_der) = (server.public_der.clone(), client.public_der.clone());
        let theirs = client.agree(false, &server_der, &x).unwrap();
        let ours = server.agree(true, &client_der, &x).unwrap();
        assert!(ours.verify(&theirs.digest));
        assert_eq!(ours.server_hash, theirs.server_hash);
        let mut wrong = theirs.digest;
        wrong[31] ^= 1;
        assert!(!ours.verify(&wrong));
        let other = SessionKeys::derive(
            &hex(SECRET),
            &server_der,
            &client_der,
            &Exchange { protocol: 779, ..x },
        );
        assert!(!ours.verify(&other.digest));

        for der in [&[][..], &client_der[..43], &[0; 44]] {
            assert!(KeyPair::generate().unwrap().agree(true, der, &x).is_err());
        }
        // The all-zero point would make the shared secret known to everyone.
        let zero = [&DER_HEADER[..], &[0; 32]].concat();
        assert!(KeyPair::generate().unwrap().agree(true, &zero, &x).is_err());
    }
}
