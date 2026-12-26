//! A framed, optionally compressed and encrypted connection, used sequentially during
//! handshake/status/login/configuration and split into reader/writer halves for play.

use crate::outbox::FrameFormat;
use mc_proto::ProtocolVersion;
use mc_proto::crypto::Cfb8;
use mc_proto::frame::{Compression, FrameDecoder, encode_plain};
use mc_proto::packets::{Packet, encode};
use std::io;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};

fn proto_err(e: mc_proto::ProtoError) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, e)
}

/// Inbound side: decrypt, split frames, decompress.
pub struct Inbound<R> {
    io: R,
    frames: FrameDecoder,
    cipher: Option<Cfb8>,
    compression: Option<Compression>,
    buf: Vec<u8>,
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
const KEEP_PENDING: usize = 64 * 1024;

impl<R: AsyncReadExt + Unpin> Inbound<R> {
    pub fn new(io: R) -> Self {
        Self {
            io,
            frames: FrameDecoder::default(),
            cipher: None,
            compression: None,
            buf: vec![0; 16 * 1024],
        }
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
                return Ok(Some(body));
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
            pending: Vec::with_capacity(16 * 1024),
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
        if self.pending.is_empty() {
            return Ok(());
        }
        if let Some(c) = &mut self.cipher {
            c.encrypt(&mut self.pending);
        }
        self.io.write_all(&self.pending).await?;
        self.pending.clear();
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
}
