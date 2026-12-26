//! A framed, optionally compressed and encrypted connection, used sequentially during
//! handshake/status/login/configuration and split into reader/writer halves for play.

use crate::outbox::FrameFormat;
use mc_proto::ProtocolVersion;
use mc_proto::crypto::Cfb8;
use mc_proto::frame::{Compression, FrameDecoder, encode_plain};
use mc_proto::packets::{Packet, encode};
use std::io;
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};

fn proto_err(e: mc_proto::ProtoError) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, e)
}

/// How much one connection may send: a token bucket over packets and decompressed bytes.
/// Vanilla clients stay far below; without it a client could make the server queue packets
/// (each up to 8 MiB decompressed from a few KiB) faster than an instance handles them.
#[derive(Clone, Copy, Debug)]
pub struct InboundLimits {
    /// Sustained packets per second (Paper's default packet limiter: 500 over 7 s).
    pub packets_per_sec: u32,
    pub packet_burst: u32,
    /// Sustained decompressed bytes per second.
    pub bytes_per_sec: u32,
    pub byte_burst: u32,
}

impl Default for InboundLimits {
    fn default() -> Self {
        Self {
            packets_per_sec: 500,
            packet_burst: 3500,
            bytes_per_sec: 1 << 20,
            byte_burst: 16 << 20,
        }
    }
}

struct Budget {
    limits: InboundLimits,
    packets: f64,
    bytes: f64,
    refilled: Instant,
}

impl Budget {
    fn new(limits: InboundLimits) -> Self {
        Self {
            limits,
            packets: limits.packet_burst as f64,
            bytes: limits.byte_burst as f64,
            refilled: Instant::now(),
        }
    }

    /// Charges one packet of `len` bytes; false once the connection is over its limits.
    fn charge(&mut self, len: usize, now: Instant) -> bool {
        let l = &self.limits;
        let secs = now.saturating_duration_since(self.refilled).as_secs_f64();
        self.refilled = now;
        self.packets = (self.packets + secs * l.packets_per_sec as f64).min(l.packet_burst as f64) - 1.0;
        self.bytes = (self.bytes + secs * l.bytes_per_sec as f64).min(l.byte_burst as f64) - len as f64;
        self.packets >= 0.0 && self.bytes >= 0.0
    }
}

/// Inbound side: decrypt, split frames, decompress.
pub struct Inbound<R> {
    io: R,
    frames: FrameDecoder,
    cipher: Option<Cfb8>,
    compression: Option<Compression>,
    buf: Vec<u8>,
    budget: Option<Budget>,
    /// Largest incomplete frame that is buffered (smaller before the player is known).
    max_pending: usize,
}

/// Outbound side: compress, frame, encrypt.
pub struct Outbound<W> {
    io: W,
    cipher: Option<Cfb8>,
    compression: Option<Compression>,
    pending: Vec<u8>,
    format: FrameFormat,
}

/// Capacity the write buffer keeps between flushes.
const KEEP_PENDING: usize = 16 * 1024;

impl<R: AsyncReadExt + Unpin> Inbound<R> {
    pub fn new(io: R) -> Self {
        Self {
            io,
            frames: FrameDecoder::default(),
            cipher: None,
            compression: None,
            buf: vec![0; 16 * 1024],
            budget: None,
            max_pending: usize::MAX,
        }
    }

    /// Enforces `limits` from now on; exceeding them is an [`io::ErrorKind::QuotaExceeded`] error.
    pub fn limit(&mut self, limits: InboundLimits) {
        self.budget = Some(Budget::new(limits));
    }

    /// Caps how much of an incomplete frame is buffered.
    pub fn limit_pending(&mut self, bytes: usize) {
        self.max_pending = bytes;
    }

    /// Reads and drops bytes until the peer closes. Closing a socket with unread input resets
    /// the connection, which can destroy a disconnect message the peer has not read yet.
    pub async fn discard(&mut self) {
        while self.io.read(&mut self.buf).await.is_ok_and(|n| n > 0) {}
    }

    pub fn enable_encryption(&mut self, secret: &[u8; 16]) {
        let mut cipher = Cfb8::new(secret);
        let buffered = self.frames.unread_mut();
        if !buffered.is_empty() {
            cipher.decrypt(buffered);
        }
        self.cipher = Some(cipher);
    }

    pub fn enable_compression(&mut self, threshold: usize) {
        self.compression = Some(Compression::decoder(threshold));
    }

    /// The next packet body (id + payload). `Ok(None)` on clean EOF.
    pub async fn read_body(&mut self) -> io::Result<Option<Vec<u8>>> {
        loop {
            if let Some(frame) = self.frames.next_frame().map_err(proto_err)? {
                let body = match &mut self.compression {
                    Some(c) => c.decode(frame).map_err(proto_err)?,
                    None => frame.to_vec(),
                };
                if let Some(b) = &mut self.budget
                    && !b.charge(body.len(), Instant::now())
                {
                    return Err(io::Error::new(
                        io::ErrorKind::QuotaExceeded,
                        "client sends too much",
                    ));
                }
                return Ok(Some(body));
            }
            if self.frames.unread_mut().len() > self.max_pending {
                return Err(io::Error::new(io::ErrorKind::InvalidData, "frame too big"));
            }
            let n = self.io.read(&mut self.buf).await?;
            if n == 0 {
                return Ok(None);
            }
            let chunk = &mut self.buf[..n];
            if let Some(c) = &mut self.cipher {
                c.decrypt(chunk);
            }
            self.frames.extend(chunk);
        }
    }
}

impl<W: AsyncWriteExt + Unpin> Outbound<W> {
    pub fn new(io: W) -> Self {
        Self {
            io,
            cipher: None,
            compression: None,
            pending: Vec::with_capacity(KEEP_PENDING),
            format: FrameFormat::default(),
        }
    }

    pub fn enable_encryption(&mut self, secret: &[u8; 16]) {
        self.cipher = Some(Cfb8::new(secret));
    }

    pub fn enable_compression(&mut self, threshold: usize, level: i32) {
        self.compression = Some(Compression::new(threshold, level));
        self.format = FrameFormat {
            compression: Some((threshold, level)),
        };
    }

    /// How packets are framed from now on.
    pub fn format(&self) -> FrameFormat {
        self.format
    }

    /// Bytes queued for the next [`Outbound::flush`].
    pub fn pending(&self) -> usize {
        self.pending.len()
    }

    /// Queues frames already built in this connection's [`Outbound::format`].
    pub fn queue_frames(&mut self, frames: &[u8]) {
        self.pending.extend_from_slice(frames);
    }

    /// Queues a packet body; nothing is written until [`Outbound::flush`].
    pub fn queue_body(&mut self, body: &[u8]) {
        match &mut self.compression {
            Some(c) => c.encode(body, &mut self.pending),
            None => encode_plain(body, &mut self.pending),
        }
    }

    pub fn queue<P: Packet>(&mut self, p: &P, v: ProtocolVersion) -> io::Result<()> {
        let mut body = Vec::with_capacity(64);
        encode(p, v, &mut body).map_err(proto_err)?;
        self.queue_body(&body);
        Ok(())
    }

    /// Encrypts and writes everything queued in one socket write.
    pub async fn flush(&mut self) -> io::Result<()> {
        self.flush_within(Duration::MAX).await
    }

    /// Like [`Outbound::flush`], but fails once the peer has accepted no byte for `stall`.
    pub async fn flush_within(&mut self, stall: Duration) -> io::Result<()> {
        if self.pending.is_empty() {
            return Ok(());
        }
        if let Some(c) = &mut self.cipher {
            c.encrypt(&mut self.pending);
        }
        let mut sent = 0;
        while sent < self.pending.len() {
            let n = tokio::time::timeout(stall, self.io.write(&self.pending[sent..]))
                .await
                .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "peer stopped reading"))??;
            if n == 0 {
                return Err(io::ErrorKind::WriteZero.into());
            }
            sent += n;
        }
        self.pending.clear();
        // One large burst (joining, a backlog) must not pin its buffer for the whole session.
        if self.pending.capacity() > KEEP_PENDING {
            self.pending = Vec::with_capacity(KEEP_PENDING);
        }
        Ok(())
    }

    pub async fn shutdown(&mut self) {
        let _ = self.flush().await;
        let _ = self.io.shutdown().await;
    }
}

/// How long a closed connection is read (and ignored) so the peer gets the last message.
pub const LINGER: Duration = Duration::from_secs(2);

/// Both halves of a TCP connection.
pub struct Conn {
    pub inbound: Inbound<OwnedReadHalf>,
    pub outbound: Outbound<OwnedWriteHalf>,
}

impl Conn {
    pub fn new(stream: TcpStream) -> Self {
        let _ = stream.set_nodelay(true);
        let (r, w) = stream.into_split();
        Self {
            inbound: Inbound::new(r),
            outbound: Outbound::new(w),
        }
    }

    pub async fn send<P: Packet>(&mut self, p: &P, v: ProtocolVersion) -> io::Result<()> {
        self.outbound.queue(p, v)?;
        self.outbound.flush().await
    }

    /// Closes after a final message, giving the peer a moment to read it.
    pub async fn finish(mut self) {
        self.outbound.shutdown().await;
        let _ = tokio::time::timeout(LINGER, self.inbound.discard()).await;
    }
}
