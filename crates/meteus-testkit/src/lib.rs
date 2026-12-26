//! Headless test client. Speaks any supported protocol, logs in offline, answers keep-alives
//! and teleports automatically, and exposes received play packets for assertions. Replaces
//! the mineflayer bots for Rust-side scenario tests.

use mc_proto::ids::PacketKind;
use mc_proto::packets::config::{FinishConfigurationIn, SelectKnownPacksIn, SelectKnownPacksOut};
use mc_proto::packets::handshake::{Intent, Intention};
use mc_proto::packets::login::{
    ApplyOptions, Hello, LoginAcknowledged, LoginCompression, OptionsApplied, connection_option,
};
use mc_proto::packets::play::{AcceptTeleportation, KeepAliveIn, KeepAliveOut, Login, PlayerPosition};
use mc_proto::packets::{Packet, decode, split};
use mc_proto::{Direction, ProtocolVersion, State};
use meteus_net::{Inbound, Outbound};
use std::io;
use std::net::SocketAddr;
use std::time::Duration;
use tokio::net::TcpStream;
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};

pub mod schema;

pub struct Client {
    pub name: String,
    pub version: ProtocolVersion,
    pub entity_id: i32,
    /// Last position the server set.
    pub position: [f64; 3],
    inbound: Inbound<OwnedReadHalf>,
    /// A spawn is pending its `player_loaded` report.
    awaiting_load: bool,
    outbound: Outbound<OwnedWriteHalf>,
    state: State,
    /// Every packet body so far with the state it came in, for [`schema::Schema`].
    pub log: Vec<(State, Vec<u8>)>,
    keep_log: bool,
}

fn bad(m: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, m.into())
}

impl Client {
    /// Connects and logs in; returns once the `login` (join game) packet arrived.
    pub async fn join(addr: SocketAddr, name: &str, version: ProtocolVersion) -> io::Result<Client> {
        Self::connect(addr, name, version, false).await
    }

    /// [`Client::join`], keeping every received packet in [`Client::log`].
    pub async fn join_logged(addr: SocketAddr, name: &str, version: ProtocolVersion) -> io::Result<Client> {
        Self::connect(addr, name, version, true).await
    }

    async fn connect(
        addr: SocketAddr,
        name: &str,
        version: ProtocolVersion,
        keep_log: bool,
    ) -> io::Result<Client> {
        // Ephemeral-port startup has a small race between the readiness probe and this
        // connection. Keep readiness retries out of gameplay assertion deadlines.
        let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
        let stream = loop {
            match TcpStream::connect(addr).await {
                Ok(stream) => break stream,
                Err(error)
                    if error.kind() == io::ErrorKind::ConnectionRefused
                        && tokio::time::Instant::now() < deadline =>
                {
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
                Err(error) => return Err(error),
            }
        };
        stream.set_nodelay(true)?;
        let (r, w) = stream.into_split();
        let mut c = Client {
            name: name.into(),
            version,
            entity_id: 0,
            position: [0.0; 3],
            inbound: Inbound::new(r),
            awaiting_load: true,
            outbound: Outbound::new(w),
            state: State::Handshake,
            log: Vec::new(),
            keep_log,
        };
        let v = version;
        c.outbound.queue(
            &Intention {
                protocol: v.number(),
                host: "127.0.0.1".into(),
                port: addr.port(),
                intent: Intent::Login,
            },
            v,
        )?;
        c.outbound.queue(
            &Hello {
                name: name.into(),
                uuid: uuid::Uuid::nil(),
            },
            v,
        )?;
        c.outbound.flush().await?;
        c.state = State::Login;
        let mut threshold = 0;
        loop {
            let body = c
                .inbound
                .read_body()
                .await?
                .ok_or_else(|| bad("closed during join"))?;
            if c.keep_log {
                c.log.push((c.state, body.to_vec()));
            }
            let (kind, r) =
                split(&body, v, c.state, Direction::Clientbound).map_err(|e| bad(e.to_string()))?;
            use PacketKind as K;
            match kind {
                K::LoginClientboundLoginCompression => {
                    threshold = decode::<LoginCompression>(r, v)
                        .map_err(|e| bad(e.to_string()))?
                        .threshold as usize;
                    // 26.4+ clients wait for `apply_options`.
                    if v < ProtocolVersion::V778 {
                        c.inbound.enable_compression(threshold);
                        c.outbound.enable_compression(threshold, 2);
                    }
                }
                K::LoginClientboundApplyOptions => {
                    let options = decode::<ApplyOptions>(r, v).map_err(|e| bad(e.to_string()))?.0;
                    if options != connection_option::COMPRESSION {
                        return Err(bad(format!("options {options}")));
                    }
                    c.inbound.enable_compression(threshold);
                    c.send(&OptionsApplied).await?;
                    c.outbound.enable_compression(threshold, 2);
                }
                K::LoginClientboundLoginFinished | K::LoginClientboundGameProfile => {
                    c.send(&LoginAcknowledged).await?;
                    c.state = State::Configuration;
                }
                K::LoginClientboundLoginDisconnect => return Err(bad("login refused")),
                K::ConfigurationClientboundSelectKnownPacks => {
                    let packs = decode::<SelectKnownPacksOut>(r, v)
                        .map_err(|e| bad(e.to_string()))?
                        .0;
                    // Behave like the vanilla client: we have the core pack.
                    c.send(&SelectKnownPacksIn(packs)).await?;
                }
                K::ConfigurationClientboundFinishConfiguration => {
                    c.send(&FinishConfigurationIn).await?;
                    c.state = State::Play;
                }
                K::ConfigurationClientboundDisconnect => return Err(bad("configuration refused")),
                K::PlayClientboundLogin => {
                    c.entity_id = decode::<Login>(r, v).map_err(|e| bad(e.to_string()))?.entity_id;
                    return Ok(c);
                }
                _ => {}
            }
        }
    }

    pub async fn send<P: Packet>(&mut self, p: &P) -> io::Result<()> {
        self.outbound.queue(p, self.version)?;
        self.outbound.flush().await
    }

    /// Sends a packet body (id + payload) as it is, valid or not.
    pub async fn send_raw(&mut self, body: &[u8]) -> io::Result<()> {
        self.outbound.queue_body(body);
        self.outbound.flush().await
    }

    /// Next play packet (kind + body). Keep-alives and teleports are answered on the way, and
    /// a server-initiated reconfiguration (`start_configuration`) is followed like the vanilla
    /// client does; the `login` packet that ends it is returned as a normal play packet.
    pub async fn recv(&mut self) -> io::Result<(PacketKind, Vec<u8>)> {
        loop {
            let body = self
                .inbound
                .read_body()
                .await?
                .ok_or_else(|| bad("connection closed"))?;
            if self.keep_log {
                self.log.push((self.state, body.to_vec()));
            }
            let v = self.version;
            let (kind, r) =
                split(&body, v, self.state, Direction::Clientbound).map_err(|e| bad(e.to_string()))?;
            use PacketKind as K;
            match kind {
                K::ConfigurationClientboundSelectKnownPacks => {
                    let packs = decode::<SelectKnownPacksOut>(r, v)
                        .map_err(|e| bad(e.to_string()))?
                        .0;
                    self.send(&SelectKnownPacksIn(packs)).await?;
                    continue;
                }
                K::ConfigurationClientboundFinishConfiguration => {
                    self.send(&FinishConfigurationIn).await?;
                    self.state = State::Play;
                    continue;
                }
                K::ConfigurationClientboundKeepAlive => {
                    let k = decode::<mc_proto::packets::config::ConfigKeepAliveOut>(r, v)
                        .map_err(|e| bad(e.to_string()))?;
                    self.send(&mc_proto::packets::config::ConfigKeepAliveIn(k.0))
                        .await?;
                    continue;
                }
                _ if self.state == State::Configuration => continue,
                K::PlayClientboundStartConfiguration => {
                    self.send(&mc_proto::packets::play::ConfigurationAcknowledged)
                        .await?;
                    self.state = State::Configuration;
                    continue;
                }
                K::PlayClientboundLogin => {
                    self.entity_id = decode::<Login>(r, v).map_err(|e| bad(e.to_string()))?.entity_id;
                    self.awaiting_load = true;
                }
                K::PlayClientboundKeepAlive => {
                    let k = decode::<KeepAliveOut>(r, v).map_err(|e| bad(e.to_string()))?;
                    self.send(&KeepAliveIn(k.0)).await?;
                }
                K::PlayClientboundPlayerPosition => {
                    let p = decode::<PlayerPosition>(r, v).map_err(|e| bad(e.to_string()))?;
                    self.position = p.pos;
                    self.send(&AcceptTeleportation {
                        id: p.teleport_id,
                        at: (v >= ProtocolVersion::V777).then_some((p.pos, (p.yaw, p.pitch))),
                    })
                    .await?;
                    // Like the vanilla client (1.21.4+), report the world loaded after spawning.
                    if std::mem::take(&mut self.awaiting_load) && v >= ProtocolVersion::V769 {
                        self.send(&mc_proto::packets::play::PlayerLoaded).await?;
                    }
                }
                K::PlayClientboundRespawn => self.awaiting_load = true,
                _ => {}
            }
            return Ok((kind, body));
        }
    }

    /// Waits for a packet of `kind` and decodes it as `P`.
    pub async fn expect<P: Packet>(&mut self, within: Duration) -> io::Result<P> {
        tokio::time::timeout(within, async {
            loop {
                let (kind, body) = self.recv().await?;
                if kind == P::kind_for(self.version) {
                    let (_, r) = split(&body, self.version, State::Play, Direction::Clientbound)
                        .map_err(|e| bad(e.to_string()))?;
                    return decode::<P>(r, self.version).map_err(|e| bad(e.to_string()));
                }
            }
        })
        .await
        .map_err(|_| {
            io::Error::new(
                io::ErrorKind::TimedOut,
                format!("{} waiting for {}", self.name, P::kind_for(self.version).name()),
            )
        })?
    }

    /// Collects packets for `window`, returning their kinds and bodies.
    pub async fn collect(&mut self, window: Duration) -> io::Result<Vec<(PacketKind, Vec<u8>)>> {
        let mut out = Vec::new();
        let deadline = tokio::time::Instant::now() + window;
        while let Ok(r) = tokio::time::timeout_at(deadline, self.recv()).await {
            out.push(r?);
        }
        Ok(out)
    }

    pub async fn command(&mut self, cmd: &str) -> io::Result<()> {
        self.send(&mc_proto::packets::play::ChatCommand {
            command: cmd.into(),
            legacy_signed_tail: legacy_tail(self.version),
        })
        .await
    }
}

/// The first answer to a client of any protocol number, supported or not: the status JSON for
/// [`Intent::Status`], the reason of a refused login for [`Intent::Login`].
pub async fn first_answer(addr: SocketAddr, protocol: i32, intent: Intent) -> io::Result<String> {
    let any = ProtocolVersion::LATEST;
    let (r, w) = TcpStream::connect(addr).await?.into_split();
    let (mut inbound, mut outbound) = (Inbound::new(r), Outbound::new(w));
    let hello = Intention {
        protocol,
        host: "127.0.0.1".into(),
        port: addr.port(),
        intent,
    };
    outbound.queue(&hello, any)?;
    if intent == Intent::Status {
        outbound.queue(&mc_proto::packets::status::StatusRequest, any)?;
    }
    outbound.flush().await?;
    let body = inbound.read_body().await?.ok_or_else(|| bad("closed"))?;
    // Both answers are packet 0 with one string, in every version.
    let mut r = mc_proto::buf::Reader::new(&body);
    let read =
        |r: &mut mc_proto::buf::Reader<'_>| Ok::<_, mc_proto::ProtoError>((r.varint()?, r.string(1 << 18)?));
    match read(&mut r) {
        Ok((0, text)) => Ok(text),
        other => Err(bad(format!("{other:?}"))),
    }
}

/// An empty signed tail for 1.20.3/4 `chat_command` (timestamp, salt, no signatures, no
/// last-seen messages).
fn legacy_tail(v: ProtocolVersion) -> Vec<u8> {
    if v == ProtocolVersion::V765 {
        vec![0; 8 + 8 + 1 + 1 + 3]
    } else {
        Vec::new()
    }
}
