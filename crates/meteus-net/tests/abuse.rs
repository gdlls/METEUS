//! Slow, stuck, abusive and malformed peers, and the authentication error paths.

use mc_proto::crypto::Cfb8;
use mc_proto::packets::config::{FinishConfigurationIn, SelectKnownPacksIn, SelectKnownPacksOut};
use mc_proto::packets::handshake::{Intent, Intention};
use mc_proto::packets::login::*;
use mc_proto::packets::play::PlayDisconnect;
use mc_proto::packets::{Packet, decode, split};
use mc_proto::{Direction, ProtocolVersion, State, ids::PacketKind as K};
use meteus_net::{
    Hooks, Inbound, InboundLimits, NetConfig, NetLimits, Outbound, Session, auth, serve_listener,
    session_keys,
};
use rsa::pkcs8::DecodePublicKey;
use std::io;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;

const V: ProtocolVersion = ProtocolVersion::LATEST;
const T: Duration = Duration::from_secs(10);

struct Game(mpsc::UnboundedSender<Session>);

impl Hooks for Game {
    fn status_json(&self, _: i32) -> String {
        "{}".into()
    }
    fn admit(&self, _: &GameProfile, _: SocketAddr, _: &str) -> Result<(), String> {
        Ok(())
    }
    fn on_play(&self, session: Session) {
        let _ = self.0.send(session);
    }
}

async fn start(edit: impl FnOnce(&mut NetConfig)) -> (SocketAddr, mpsc::UnboundedReceiver<Session>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let mut cfg = NetConfig {
        bind: addr,
        online_mode: false,
        compression_threshold: 256,
        compression_level: 2,
        data_dir: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
        unsupported_message: "unsupported".into(),
        brand: "test".into(),
        session_server: "http://127.0.0.1:1/".into(),
        limits: NetLimits::default(),
    };
    edit(&mut cfg);
    let (tx, rx) = mpsc::unbounded_channel();
    tokio::spawn(serve_listener(listener, cfg, Arc::new(Game(tx))));
    (addr, rx)
}

struct Peer {
    inbound: Inbound<OwnedReadHalf>,
    outbound: Outbound<OwnedWriteHalf>,
    state: State,
    version: ProtocolVersion,
}

impl Peer {
    /// Says hello with `protocol`, then speaks that version (the latest if unsupported).
    async fn hello(addr: SocketAddr, protocol: i32) -> Peer {
        let (r, w) = TcpStream::connect(addr).await.unwrap().into_split();
        let mut p = Peer {
            inbound: Inbound::new(r),
            outbound: Outbound::new(w),
            state: State::Login,
            version: ProtocolVersion::from_number(protocol).unwrap_or(V),
        };
        let hello = Intention {
            protocol,
            host: "localhost".into(),
            port: 25565,
            intent: Intent::Login,
        };
        p.outbound.queue(&hello, V).unwrap();
        let hello = Hello {
            name: "Peer".into(),
            uuid: uuid::Uuid::nil(),
        };
        p.send(&hello).await;
        p
    }

    async fn send<P: Packet>(&mut self, p: &P) {
        self.outbound.queue(p, self.version).unwrap();
        self.outbound.flush().await.unwrap();
    }

    async fn next(&mut self) -> Option<(K, Vec<u8>)> {
        let body = tokio::time::timeout(T, self.inbound.read_body())
            .await
            .expect("server went silent")
            .ok()??;
        let (kind, _) = split(&body, self.version, self.state, Direction::Clientbound).unwrap();
        Some((kind, body))
    }

    fn parse<P: Packet>(&self, body: &[u8]) -> P {
        let (kind, r) = split(body, self.version, self.state, Direction::Clientbound).unwrap();
        assert_eq!(kind, P::KIND);
        decode(r, self.version).unwrap()
    }

    async fn expect<P: Packet>(&mut self) -> P {
        let (_, body) = self.next().await.expect("connection closed");
        self.parse(&body)
    }

    /// An offline login up to play.
    async fn join(addr: SocketAddr) -> Peer {
        let mut p = Self::hello(addr, V.number()).await;
        let mut threshold = 0;
        loop {
            let (kind, body) = p.next().await.expect("closed during login");
            match kind {
                K::LoginClientboundLoginCompression => {
                    threshold = p.parse::<LoginCompression>(&body).threshold as usize;
                }
                K::LoginClientboundApplyOptions => {
                    assert_eq!(p.parse::<ApplyOptions>(&body).0, connection_option::COMPRESSION);
                    p.inbound.enable_compression(threshold);
                    p.send(&OptionsApplied).await;
                    p.outbound.enable_compression(threshold, 2);
                }
                K::LoginClientboundLoginFinished => {
                    p.send(&LoginAcknowledged).await;
                    p.state = State::Configuration;
                }
                K::ConfigurationClientboundSelectKnownPacks => {
                    let packs = p.parse::<SelectKnownPacksOut>(&body).0;
                    p.send(&SelectKnownPacksIn(packs)).await;
                }
                K::ConfigurationClientboundFinishConfiguration => {
                    p.send(&FinishConfigurationIn).await;
                    p.state = State::Play;
                    return p;
                }
                _ => {}
            }
        }
    }
}

async fn closed(s: &mut TcpStream) {
    let mut buf = [0; 1024];
    tokio::time::timeout(T, async { while s.read(&mut buf).await.is_ok_and(|n| n > 0) {} })
        .await
        .expect("the server kept the connection open");
}

async fn session(rx: &mut mpsc::UnboundedReceiver<Session>) -> Session {
    tokio::time::timeout(T, rx.recv()).await.unwrap().unwrap()
}

/// Waits for the inbound channel to end: the game learns that the player is gone.
async fn gone(s: &mut Session) {
    tokio::time::timeout(T, async { while s.inbound.recv().await.is_some() {} })
        .await
        .expect("the session never ended");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn silent_and_slow_peers_are_dropped_before_play() {
    let (addr, _rx) = start(|c| {
        c.limits.handshake_timeout = Duration::from_millis(300);
        c.limits.login_timeout = Duration::from_millis(900);
    })
    .await;
    // Nothing at all, then one byte at a time of an endless frame.
    let mut silent = TcpStream::connect(addr).await.unwrap();
    let mut dribble = TcpStream::connect(addr).await.unwrap();
    dribble.write_all(&[0xff]).await.unwrap();
    closed(&mut silent).await;
    closed(&mut dribble).await;
    // A login that stops after the first packets.
    let mut stuck = Peer::hello(addr, V.number()).await;
    while stuck.next().await.is_some() {}
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn unfinished_connections_are_capped_and_released() {
    let (addr, _rx) = start(|c| {
        c.limits.max_pending = 2;
        c.limits.handshake_timeout = Duration::from_millis(1500);
    })
    .await;
    let mut a = TcpStream::connect(addr).await.unwrap();
    let mut b = TcpStream::connect(addr).await.unwrap();
    tokio::time::sleep(Duration::from_millis(200)).await;
    let t = Instant::now();
    let mut c = TcpStream::connect(addr).await.unwrap();
    closed(&mut c).await;
    assert!(t.elapsed() < Duration::from_secs(1), "refused at once");
    closed(&mut a).await;
    closed(&mut b).await;
    Peer::join(addr).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn oversized_login_frames_are_not_buffered() {
    let (addr, _rx) = start(|_| {}).await;
    let mut s = TcpStream::connect(addr).await.unwrap();
    // A frame of 2 MiB - 1 (allowed by the protocol), of which only a part is ever sent.
    s.write_all(&[0xff, 0xff, 0x7f]).await.unwrap();
    let t = Instant::now();
    let _ = s.write_all(&vec![0; 600 * 1024]).await;
    closed(&mut s).await;
    assert!(t.elapsed() < Duration::from_secs(5));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_refused_client_receives_the_reason() {
    let (addr, _rx) = start(|_| {}).await;
    // The client sends its login right behind the handshake; closing over it would reset the
    // connection and lose the message.
    for _ in 0..50 {
        let mut p = Peer::hello(addr, 47).await;
        let reason: LoginDisconnect = p.expect().await;
        assert!(reason.reason_json.contains("unsupported"));
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn floods_and_decompression_bombs_end_the_session() {
    let limits = InboundLimits {
        packets_per_sec: 100,
        packet_burst: 500,
        ..InboundLimits::default()
    };
    let (addr, mut rx) = start(|c| c.limits.inbound = limits).await;
    let mut p = Peer::join(addr).await;
    let mut s = session(&mut rx).await;
    for _ in 0..600 {
        p.outbound.queue_body(&[0x7f, 1, 2, 3]);
    }
    p.outbound.flush().await.unwrap();
    gone(&mut s).await;
    let PlayDisconnect(reason) = p.expect().await;
    assert!(format!("{reason:?}").contains("패킷"));

    // 8 MiB per packet from about 8 KiB on the wire.
    let mut p = Peer::join(addr).await;
    let mut s = session(&mut rx).await;
    let bomb = vec![0u8; 8 << 20];
    for _ in 0..4 {
        p.outbound.queue_body(&bomb);
    }
    let _ = p.outbound.flush().await;
    let mut received = 0;
    while let Some(b) = tokio::time::timeout(T, s.inbound.recv()).await.unwrap() {
        received += b.len();
    }
    assert!(received <= 24 << 20, "{received} bytes reached the game");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_peer_that_stops_reading_is_dropped() {
    let (addr, mut rx) = start(|c| c.limits.write_stall = Duration::from_millis(500)).await;
    let _p = Peer::join(addr).await;
    let mut s = session(&mut rx).await;
    // Incompressible, more than the socket buffers take but below the queue limit.
    let noise: Vec<u8> = (0..1 << 20).map(|_| rand::random()).collect();
    let noise = Arc::new(noise);
    for _ in 0..14 {
        s.tx.send_body_shared(noise.clone());
    }
    s.tx.flush();
    gone(&mut s).await;
    assert!(s.tx.is_closed());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_kick_ends_the_session_even_if_the_client_stays() {
    let (addr, mut rx) = start(|_| {}).await;
    let mut p = Peer::join(addr).await;
    let mut s = session(&mut rx).await;
    s.tx.close_with(&PlayDisconnect(mc_nbt::Tag::String("bye".into())));
    gone(&mut s).await;
    let PlayDisconnect(reason) = p.expect().await;
    assert_eq!(reason, mc_nbt::Tag::String("bye".into()));

    // The game dropping the session closes the socket too, although a handle survives.
    let mut p = Peer::join(addr).await;
    let s = session(&mut rx).await;
    let zombie = s.tx.clone();
    drop(s);
    assert!(p.next().await.is_none());
    assert!(zombie.is_closed());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn garbage_never_stops_the_listener() {
    let (addr, _rx) = start(|_| {}).await;
    for i in 0..300 {
        let mut s = TcpStream::connect(addr).await.unwrap();
        let mut junk: Vec<u8> = (0..i % 64 + 1).map(|_| rand::random()).collect();
        if i % 2 == 0 {
            // A well-formed length, so that the packet decoders see the rest.
            junk.insert(0, junk.len() as u8);
        }
        let _ = s.write_all(&junk).await;
        let _ = s.shutdown().await;
        closed(&mut s).await;
    }
    Peer::join(addr).await;
}

/// A session server that answers every request with `response`, and the requests it got.
async fn session_server(response: &'static str) -> (String, mpsc::UnboundedReceiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (tx, rx) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        loop {
            let (mut s, _) = listener.accept().await.unwrap();
            let mut buf = [0; 4096];
            let n = s.read(&mut buf).await.unwrap_or(0);
            let _ = tx.send(String::from_utf8_lossy(&buf[..n]).into_owned());
            let _ = s.write_all(response.as_bytes()).await;
        }
    });
    (format!("http://{addr}/hasJoined"), rx)
}

/// What a client does wrong in the key exchange.
#[derive(Clone, Copy, PartialEq)]
enum Lie {
    None,
    /// Before 26.4: another challenge. Since: a digest for another player name.
    Proof,
    /// 26.4+: a key of the wrong kind.
    Key,
}

/// Logs in to an online-mode server; returns the packet after the key exchange and the hash a
/// client reports to the session server.
async fn online_login(v: ProtocolVersion, endpoint: String, lie: Lie) -> io::Result<(K, Vec<u8>, String)> {
    let (addr, _rx) = start(|c| {
        c.online_mode = true;
        c.session_server = endpoint;
        c.compression_threshold = -1;
    })
    .await;
    let closed = || io::Error::from(io::ErrorKind::UnexpectedEof);
    let mut p = Peer::hello(addr, v.number()).await;
    let req: EncryptionRequest = p.expect().await;
    assert!(req.should_authenticate);
    if v >= ProtocolVersion::V778 {
        let keys = session_keys::KeyPair::generate().unwrap();
        let mut public_key = keys.public_der.clone();
        if lie == Lie::Key {
            public_key[8] ^= 1;
        }
        let exchange = session_keys::Exchange {
            player: if lie == Lie::Proof { "Eve" } else { "Peer" },
            protocol: v.number(),
            salt: req.salt,
            authenticate: true,
        };
        let keys = keys.agree(false, &req.public_key, &exchange).unwrap();
        p.send(&Key::X25519 {
            public_key,
            digest: keys.digest,
        })
        .await;
        let (kind, body) = p.next().await.ok_or_else(closed)?;
        assert_eq!(kind, K::LoginClientboundApplyOptions);
        assert_eq!(p.parse::<ApplyOptions>(&body).0, connection_option::ENCRYPTION);
        p.inbound.enable_encryption(keys.clientbound());
        p.send(&OptionsApplied).await;
        p.outbound.enable_encryption(keys.serverbound());
        let (kind, body) = p.next().await.ok_or_else(closed)?;
        return Ok((kind, body, keys.server_hash));
    }
    let key = rsa::RsaPublicKey::from_public_key_der(&req.public_key).unwrap();
    let secret = [7u8; 16];
    let enc = |d: &[u8]| {
        key.encrypt(&mut rand::thread_rng(), rsa::Pkcs1v15Encrypt, d)
            .unwrap()
    };
    let challenge = if lie == Lie::None {
        req.challenge.clone()
    } else {
        vec![0; 4]
    };
    let answer = Key::Rsa {
        shared_secret: enc(&secret),
        challenge: enc(&challenge),
    };
    p.send(&answer).await;
    p.inbound.enable_encryption(Cfb8::new(&secret));
    p.outbound.enable_encryption(Cfb8::new(&secret));
    let (kind, body) = p.next().await.ok_or_else(closed)?;
    Ok((kind, body, auth::server_hash("", &secret, &req.public_key)))
}

/// Both key exchanges: RSA (before 26.4) and X25519.
const EXCHANGES: [ProtocolVersion; 4] = [
    ProtocolVersion::V766,
    ProtocolVersion::V777,
    ProtocolVersion::V778,
    ProtocolVersion::V779,
];

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn authentication_results_reach_the_client() {
    const OK: &str = "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: application/json\r\n\r\n";
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();

    let profile = concat!(
        "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n",
        r#"{"id":"b50ad385829d3141a2167e7d7539ba7f","name":"Peer","properties":[]}"#
    );
    for v in EXCHANGES {
        let (endpoint, mut requests) = session_server(profile).await;
        let (kind, _, hash) = online_login(v, endpoint, Lie::None).await.unwrap();
        if v >= ProtocolVersion::V768 {
            assert_eq!(kind, K::LoginClientboundLoginFinished, "{v:?}");
        } else {
            assert_eq!(kind, K::LoginClientboundGameProfile, "{v:?}");
        }
        let request = requests.recv().await.unwrap();
        let query = format!("GET /hasJoined?username=Peer&serverId={hash} ");
        assert!(request.starts_with(&query), "{v:?}: {request}");

        let none = "HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n";
        let (kind, body, _) = online_login(v, session_server(none).await.0, Lie::None)
            .await
            .unwrap();
        assert_eq!(kind, K::LoginClientboundLoginDisconnect);
        assert!(text(&body).contains("unverified_username"));

        for lie in [Lie::Proof, Lie::Key] {
            let (endpoint, mut requests) = session_server(profile).await;
            assert!(
                online_login(v, endpoint, lie).await.is_err(),
                "{v:?}: a wrong key exchange must not log in"
            );
            assert!(requests.try_recv().is_err());
        }
    }

    let down = "HTTP/1.1 503 Service Unavailable\r\nConnection: close\r\n\r\n";
    for endpoint in [
        session_server(down).await.0,
        session_server(OK).await.0,
        "http://127.0.0.1:1/unreachable".into(),
    ] {
        let (kind, body, _) = online_login(V, endpoint, Lie::None).await.unwrap();
        assert_eq!(kind, K::LoginClientboundLoginDisconnect);
        assert!(text(&body).contains("authservers_down"));
    }
}
