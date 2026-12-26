//! Online-mode authentication: RSA key exchange and the Mojang session server.

use mc_proto::packets::login::{GameProfile, Property};
use rsa::pkcs8::EncodePublicKey;
use rsa::{Pkcs1v15Encrypt, RsaPrivateKey, RsaPublicKey};
use sha1::{Digest, Sha1};
use std::io;
use std::time::Duration;
use uuid::Uuid;

/// Mojang's session server.
pub const SESSION_SERVER: &str = "https://sessionserver.mojang.com/session/minecraft/hasJoined";

/// The client all requests to Mojang are made with.
pub fn http_client() -> reqwest::Client {
    reqwest::Client::new()
}

/// The server's RSA key pair (1024 bit, like vanilla), generated at startup.
pub struct ServerKey {
    private: RsaPrivateKey,
    /// X.509 SubjectPublicKeyInfo DER, as sent in the encryption request.
    pub public_der: Vec<u8>,
}

impl ServerKey {
    pub fn generate() -> Self {
        let mut rng = rand::thread_rng();
        let private = RsaPrivateKey::new(&mut rng, 1024).expect("RSA key generation");
        let public_der = RsaPublicKey::from(&private)
            .to_public_key_der()
            .expect("public key DER")
            .as_bytes()
            .to_vec();
        Self { private, public_der }
    }

    pub fn decrypt(&self, data: &[u8]) -> io::Result<Vec<u8>> {
        self.private
            .decrypt(Pkcs1v15Encrypt, data)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("RSA: {e}")))
    }
}

/// Minecraft's "server hash": SHA-1 over (server id, shared secret, public key), printed as
/// a signed two's-complement hex number (Java `new BigInteger(digest).toString(16)`).
pub fn server_hash(server_id: &str, secret: &[u8], public_der: &[u8]) -> String {
    let mut h = Sha1::new();
    h.update(server_id.as_bytes());
    h.update(secret);
    h.update(public_der);
    java_hex_digest(&h.finalize())
}

pub fn java_hex_digest(digest: &[u8]) -> String {
    let mut bytes = digest.to_vec();
    let negative = bytes[0] & 0x80 != 0;
    if negative {
        // Two's complement negate.
        let mut carry = true;
        for b in bytes.iter_mut().rev() {
            *b = !*b;
            if carry {
                let (v, c) = b.overflowing_add(1);
                *b = v;
                carry = c;
            }
        }
    }
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    let trimmed = hex.trim_start_matches('0');
    let body = if trimmed.is_empty() { "0" } else { trimmed };
    if negative {
        format!("-{body}")
    } else {
        body.to_owned()
    }
}

/// Asks the session server whether `name` joined with `hash`. `Ok(None)` = not authenticated.
pub async fn has_joined(
    client: &reqwest::Client,
    endpoint: &str,
    name: &str,
    hash: &str,
) -> io::Result<Option<GameProfile>> {
    let url = format!(
        "{endpoint}?username={}&serverId={}",
        urlencode(name),
        urlencode(hash)
    );
    let resp = client
        .get(url)
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .map_err(|e| io::Error::other(format!("session server: {e}")))?;
    if resp.status().as_u16() == 204 {
        return Ok(None);
    }
    if !resp.status().is_success() {
        return Err(io::Error::other(format!(
            "session server status {}",
            resp.status()
        )));
    }
    let v: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| io::Error::other(format!("session json: {e}")))?;
    let id = v["id"]
        .as_str()
        .and_then(|s| Uuid::parse_str(s).ok())
        .ok_or_else(|| io::Error::other("session json without id"))?;
    let name = v["name"].as_str().unwrap_or(name).to_owned();
    let properties = v["properties"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|p| {
                    Some(Property {
                        name: p["name"].as_str()?.to_owned(),
                        value: p["value"].as_str()?.to_owned(),
                        signature: p["signature"].as_str().map(str::to_owned),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(Some(GameProfile { id, name, properties }))
}

fn urlencode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// Offline-mode UUID: `UUID.nameUUIDFromBytes("OfflinePlayer:" + name)` (MD5, version 3).
pub fn offline_uuid(name: &str) -> Uuid {
    use std::fmt::Write;
    let digest = md5(format!("OfflinePlayer:{name}").as_bytes());
    let mut b = digest;
    b[6] = (b[6] & 0x0f) | 0x30;
    b[8] = (b[8] & 0x3f) | 0x80;
    let mut s = String::new();
    for x in b {
        let _ = write!(s, "{x:02x}");
    }
    Uuid::parse_str(&s).expect("uuid")
}

/// Minimal MD5 (RFC 1321) for offline UUIDs.
fn md5(input: &[u8]) -> [u8; 16] {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20,
        5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10, 15, 21, 6, 10, 15,
        21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    let k: Vec<u32> = (0..64)
        .map(|i| ((i as f64 + 1.0).sin().abs() * 4294967296.0) as u32)
        .collect();
    let (mut a0, mut b0, mut c0, mut d0) = (0x67452301u32, 0xefcdab89u32, 0x98badcfeu32, 0x10325476u32);
    let mut msg = input.to_vec();
    let bit_len = (input.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_le_bytes());
    for chunk in msg.chunks(64) {
        let m: Vec<u32> = chunk
            .chunks(4)
            .map(|w| u32::from_le_bytes(w.try_into().unwrap()))
            .collect();
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (f, g) = match i {
                0..=15 => ((b & c) | (!b & d), i),
                16..=31 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                32..=47 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            let f2 = f.wrapping_add(a).wrapping_add(k[i]).wrapping_add(m[g]);
            a = d;
            d = c;
            c = b;
            b = b.wrapping_add(f2.rotate_left(S[i]));
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }
    let mut out = [0u8; 16];
    out[..4].copy_from_slice(&a0.to_le_bytes());
    out[4..8].copy_from_slice(&b0.to_le_bytes());
    out[8..12].copy_from_slice(&c0.to_le_bytes());
    out[12..].copy_from_slice(&d0.to_le_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sha1_hex(s: &str) -> String {
        java_hex_digest(&Sha1::digest(s.as_bytes()))
    }

    #[test]
    fn java_digests() {
        // Well-known vectors from the protocol documentation.
        assert_eq!(sha1_hex("Notch"), "4ed1f46bbe04bc756bcb17c0c7ce3e4632f06a48");
        assert_eq!(sha1_hex("jeb_"), "-7c9d5b0044c130109a5d7b5fb5c317c02b4e28c1");
        assert_eq!(sha1_hex("simon"), "88e16a1019277b15d58faf0541e11910eb756f6");
    }

    #[test]
    fn md5_and_offline_uuid() {
        let hex: String = md5(b"").iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(hex, "d41d8cd98f00b204e9800998ecf8427e");
        // Vanilla offline UUID for "Notch".
        assert_eq!(
            offline_uuid("Notch").to_string(),
            "b50ad385-829d-3141-a216-7e7d7539ba7f"
        );
    }
}
