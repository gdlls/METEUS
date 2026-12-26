//! Network front for METEUS (layer L3): accepts TCP connections, answers server-list pings,
//! runs login (Mojang authentication, encryption, compression) and the configuration
//! phase, then hands a [`Session`] to the game through [`Hooks::on_play`].

pub mod auth;
mod codec;
mod config;

pub use codec::{Inbound, InboundLimits, Outbound};
pub use config::ConfigBundle;

use auth::ServerKey;
use codec::{Conn, LINGER};
use mc_proto::packets::config::{
    ConfigClientInformation, ConfigCustomPayloadOut, FinishConfigurationIn, FinishConfigurationOut,
    SelectKnownPacksIn, SelectKnownPacksOut,
};
use mc_proto::packets::handshake::{Intent, Intention};
use mc_proto::packets::login::{
    EncryptionRequest, GameProfile, Hello, Key, LoginAcknowledged, LoginCompression, LoginDisconnect,
    LoginFinished, LoginGameProfile,
};
use mc_proto::packets::play::PlayDisconnect;
use mc_proto::packets::status::{PingRequest, PongResponse, StatusResponse};
use mc_proto::packets::{CustomPayload, Packet, decode, encode, split};
use mc_proto::{Direction, ProtocolVersion, State};
use std::collections::HashMap;
use std::io;
use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::sync::{Notify, mpsc, oneshot};

pub use mc_proto::packets::config::ClientInformation;

/// Front configuration.
#[derive(Clone, Debug)]
pub struct NetConfig {
    pub bind: SocketAddr,
    pub online_mode: bool,
    /// Packets of at least this size are compressed (Velocity default for METEUS: 256).
    pub compression_threshold: i32,
    pub compression_level: i32,
    /// Root of the extracted vanilla data (`data/`).
    pub data_dir: PathBuf,
    /// Message for clients older than 1.20.3 or newer than 1.21.11.
    pub unsupported_message: String,
    /// Server brand shown in F3.
    pub brand: String,
    /// `hasJoined` endpoint of the session server (online mode).
    pub session_server: String,
    pub limits: NetLimits,
}

/// Protection against slow, stuck and abusive peers.
#[derive(Clone, Copy, Debug)]
pub struct NetLimits {
    /// Connecting until play (login, authentication, configuration).
    pub login_timeout: Duration,
    /// Connecting until the first packet; also a whole server-list ping.
    pub handshake_timeout: Duration,
    /// A peer that accepts no byte for this long is dropped.
    pub write_stall: Duration,
    /// Connections that have not reached play yet, in total and per address (loopback, i.e. a
    /// local proxy, counts only towards the total).
    pub max_pending: usize,
    pub max_pending_per_ip: usize,
    pub inbound: InboundLimits,
}

impl Default for NetLimits {
    fn default() -> Self {
        Self {
            login_timeout: Duration::from_secs(30),
            handshake_timeout: Duration::from_secs(10),
            write_stall: Duration::from_secs(30),
            max_pending: 4096,
            max_pending_per_ip: 128,
            inbound: InboundLimits::default(),
        }
    }
}

/// Largest frame accepted before play. Login and configuration packets of a client are small;
/// the 2 MiB of the protocol would let strangers pin that much memory per connection.
const MAX_LOGIN_FRAME: usize = 256 * 1024;

/// How long a closing connection may take to accept what is still queued for it.
const CLOSE_GRACE: Duration = Duration::from_secs(5);

/// What the game provides to the front.
pub trait Hooks: Send + Sync + 'static {
    /// Server-list JSON for a client speaking `protocol` (may be unsupported).
    fn status_json(&self, protocol: i32) -> String;
    /// Optional asynchronous login preparation (e.g. loading the persistent profile and
    /// refusing banned accounts). Runs after authentication and before [`Hooks::admit`];
    /// `Err(json text)` refuses the login. Defaults to a no-op.
    fn prepare_login<'a>(
        &'a self,
        _profile: &'a GameProfile,
        _addr: SocketAddr,
        _host: &'a str,
    ) -> LoginFuture<'a> {
        Box::pin(async { Ok(()) })
    }
    /// Called after authentication; `Err(json text)` refuses the login (bans, full server).
    fn admit(&self, profile: &GameProfile, addr: SocketAddr, host: &str) -> Result<(), String>;
    /// The player finished configuration and enters play.
    fn on_play(&self, session: Session);
}

/// Future returned by [`Hooks::prepare_login`].
pub type LoginFuture<'a> =
    std::pin::Pin<Box<dyn std::future::Future<Output = Result<(), String>> + Send + 'a>>;

/// Messages to a session's writer.
pub enum OutMsg {
    /// A packet body (id + payload) in the session's protocol. Shared so cached chunk
    /// packets are forwarded by reference count instead of being copied per player.
    Body(Arc<Vec<u8>>),
    /// Write everything queued so far.
    Flush,
    /// Send this body, flush and close.
    Close(Vec<u8>),
}

/// Sends packets to one player. Cloneable; cheap.
///
/// Every handle belongs to an epoch. [`SessionTx::renew`] starts a new one: handles of older
/// epochs (held by an instance that crashed or hung) silently drop what they send, so a
/// zombie instance can never write into the player's new state.
#[derive(Clone)]
pub struct SessionTx {
    tx: mpsc::UnboundedSender<OutMsg>,
    pub version: ProtocolVersion,
    epoch: Arc<AtomicU64>,
    mine: u64,
    /// Bytes handed to the writer that it has not consumed yet.
    queued: Arc<AtomicUsize>,
    /// The peer fell too far behind; the session is being closed.
    overloaded: Arc<AtomicBool>,
    /// Signalled with [`OutMsg::Close`]: a writer stuck on a peer that stopped reading would
    /// not reach the message in its queue.
    closing: Arc<Notify>,
}

/// A peer that stops reading must not grow the server's memory without bound.
const MAX_QUEUED_BYTES: usize = 16 * 1024 * 1024;

impl SessionTx {
    /// Creates the protocol writer queue independently of its transport. The socket
    /// writer and deterministic in-memory simulation drivers use the same epoch handle.
    pub fn channel(version: ProtocolVersion) -> (Self, mpsc::UnboundedReceiver<OutMsg>) {
        let (tx, rx) = mpsc::unbounded_channel();
        (
            Self {
                tx,
                version,
                epoch: Arc::new(AtomicU64::new(0)),
                mine: 0,
                queued: Arc::new(AtomicUsize::new(0)),
                overloaded: Arc::new(AtomicBool::new(false)),
                closing: Arc::new(Notify::new()),
            },
            rx,
        )
    }

    fn live(&self) -> bool {
        self.epoch.load(Ordering::Relaxed) == self.mine && !self.overloaded.load(Ordering::Relaxed)
    }

    /// A handle of a new epoch; all existing handles go dead.
    pub fn renew(&self) -> SessionTx {
        let mine = self.epoch.fetch_add(1, Ordering::Relaxed) + 1;
        SessionTx {
            tx: self.tx.clone(),
            version: self.version,
            epoch: self.epoch.clone(),
            mine,
            queued: self.queued.clone(),
            overloaded: self.overloaded.clone(),
            closing: self.closing.clone(),
        }
    }

    fn push_close(&self, body: Vec<u8>) {
        let _ = self.tx.send(OutMsg::Close(body));
        self.closing.notify_one();
    }

    pub fn is_live(&self) -> bool {
        self.live()
    }

    /// True once more than [`MAX_QUEUED_BYTES`] are waiting for the writer.
    pub fn is_backlogged(&self) -> bool {
        self.queued.load(Ordering::Relaxed) > MAX_QUEUED_BYTES
    }

    fn push_body(&self, body: Arc<Vec<u8>>) {
        let len = body.len();
        if self.queued.load(Ordering::Relaxed).saturating_add(len) > MAX_QUEUED_BYTES {
            // A peer that stopped reading cannot make the server buffer without bound:
            // ask the writer to flush and close after what is already queued.
            if !self.overloaded.swap(true, Ordering::Relaxed) {
                self.push_close(Vec::new());
            }
            return;
        }
        self.queued.fetch_add(len, Ordering::Relaxed);
        let _ = self.tx.send(OutMsg::Body(body));
    }

    pub fn send_body(&self, body: Vec<u8>) {
        if self.live() {
            self.push_body(Arc::new(body));
        }
    }

    /// Sends an already encoded body shared with other recipients (e.g. a cached chunk).
    pub fn send_body_shared(&self, body: Arc<Vec<u8>>) {
        if self.live() {
            self.push_body(body);
        }
    }

    pub fn send<P: Packet>(&self, p: &P) {
        if !self.live() {
            return;
        }
        let mut body = Vec::with_capacity(64);
        match encode(p, self.version, &mut body) {
            Ok(()) => self.push_body(Arc::new(body)),
            Err(e) => tracing::warn!("not sent {}: {e}", P::KIND.name()),
        }
    }

    pub fn flush(&self) {
        if self.live() {
            let _ = self.tx.send(OutMsg::Flush);
        }
    }

    pub fn close_with<P: Packet>(&self, p: &P) {
        let mut body = Vec::new();
        if encode(p, self.version, &mut body).is_ok() && self.live() {
            self.push_close(body);
        }
    }

    /// The writer is gone: everything was sent, or the connection is dead.
    pub fn is_closed(&self) -> bool {
        self.tx.is_closed()
    }
}

/// A player who finished configuration.
pub struct Session {
    pub profile: GameProfile,
    pub version: ProtocolVersion,
    pub client_info: ClientInformation,
    pub addr: SocketAddr,
    pub host: String,
    /// Client brand from `minecraft:brand`, if sent.
    pub brand: Option<String>,
    /// Incoming packet bodies; closed when the connection ends.
    pub inbound: mpsc::Receiver<Vec<u8>>,
    pub tx: SessionTx,
    /// Configuration data of this protocol (for [`reconfigure`]).
    pub bundle: Arc<ConfigBundle>,
    /// The client lacks the vanilla data pack and gets full registry entries.
    pub full_registry_data: bool,
}

struct Shared {
    cfg: NetConfig,
    key: Option<ServerKey>,
    http: reqwest::Client,
    hooks: Arc<dyn Hooks>,
    bundles: Mutex<HashMap<ProtocolVersion, Arc<ConfigBundle>>>,
    pending: Mutex<HashMap<IpAddr, usize>>,
}

/// A connection counted in [`Shared::pending`] until it reaches play or ends.
struct PendingSlot {
    shared: Arc<Shared>,
    ip: IpAddr,
}

impl PendingSlot {
    fn take(shared: &Arc<Shared>, ip: IpAddr) -> Option<Self> {
        let limits = &shared.cfg.limits;
        let mut pending = shared.pending.lock().unwrap();
        let total: usize = pending.values().sum();
        let same = pending.get(&ip).copied().unwrap_or(0);
        if total >= limits.max_pending || (!ip.is_loopback() && same >= limits.max_pending_per_ip) {
            return None;
        }
        *pending.entry(ip).or_insert(0) += 1;
        Some(Self {
            shared: shared.clone(),
            ip,
        })
    }
}

impl Drop for PendingSlot {
    fn drop(&mut self) {
        let mut pending = self.shared.pending.lock().unwrap();
        if let Some(n) = pending.get_mut(&self.ip) {
            *n -= 1;
            if *n == 0 {
                pending.remove(&self.ip);
            }
        }
    }
}

impl Shared {
    fn bundle(&self, v: ProtocolVersion) -> io::Result<Arc<ConfigBundle>> {
        if let Some(b) = self.bundles.lock().unwrap().get(&v) {
            return Ok(b.clone());
        }
        let b = Arc::new(ConfigBundle::build(&self.cfg.data_dir, v).map_err(io::Error::other)?);
        self.bundles.lock().unwrap().insert(v, b.clone());
        Ok(b)
    }
}

/// Accepts connections until the listener fails.
pub async fn serve(cfg: NetConfig, hooks: Arc<dyn Hooks>) -> io::Result<()> {
    let listener = TcpListener::bind(cfg.bind).await?;
    serve_listener(listener, cfg, hooks).await
}

/// Accepts connections on an already-bound listener until it fails.
pub async fn serve_listener(listener: TcpListener, cfg: NetConfig, hooks: Arc<dyn Hooks>) -> io::Result<()> {
    let bound = listener.local_addr().unwrap_or(cfg.bind);
    tracing::info!("listening on {bound} (online mode: {})", cfg.online_mode);
    let key = cfg.online_mode.then(ServerKey::generate);
    let shared = Arc::new(Shared {
        cfg,
        key,
        http: reqwest::Client::new(),
        hooks,
        bundles: Mutex::new(HashMap::new()),
        pending: Mutex::new(HashMap::new()),
    });
    // Build the latest protocol's bundle up front so data problems show at startup.
    shared.bundle(ProtocolVersion::LATEST)?;
    loop {
        let (stream, addr) = match listener.accept().await {
            Ok(conn) => conn,
            Err(e) => {
                tracing::warn!("accept error on {bound}: {e}");
                tokio::time::sleep(Duration::from_millis(50)).await;
                continue;
            }
        };
        let Some(slot) = PendingSlot::take(&shared, addr.ip()) else {
            tracing::debug!("{addr}: refused, too many connections are logging in");
            continue;
        };
        let shared = shared.clone();
        tokio::spawn(async move {
            let _slot = slot;
            let mut conn = Conn::new(stream);
            conn.inbound.limit(shared.cfg.limits.inbound);
            conn.inbound.limit_pending(MAX_LOGIN_FRAME);
            let limit = shared.cfg.limits.login_timeout;
            match tokio::time::timeout(limit, handshake(conn, addr, &shared)).await {
                Ok(Ok(Some(session))) => shared.hooks.on_play(session),
                Ok(Ok(None)) => {}
                Ok(Err(e)) => tracing::debug!("{addr}: {e}"),
                Err(_) => tracing::debug!("{addr}: timed out before play"),
            }
        });
    }
}

fn bad(msg: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.into())
}

async fn next(conn: &mut Conn) -> io::Result<Vec<u8>> {
    conn.inbound
        .read_body()
        .await?
        .ok_or_else(|| io::Error::new(io::ErrorKind::UnexpectedEof, "closed"))
}

/// Reads the next packet of the given state, which must be `P`.
async fn expect<P: Packet>(conn: &mut Conn, v: ProtocolVersion, state: State) -> io::Result<P> {
    let body = next(conn).await?;
    let (kind, r) = split(&body, v, state, Direction::Serverbound).map_err(|e| bad(e.to_string()))?;
    if kind != P::KIND {
        return Err(bad(format!("expected {}, got {}", P::KIND.name(), kind.name())));
    }
    decode(r, v).map_err(|e| bad(e.to_string()))
}

fn text_json(s: &str) -> String {
    serde_json::json!({ "text": s }).to_string()
}

/// Refuses a login with `reason_json` and closes.
async fn refuse(mut conn: Conn, reason_json: String, v: ProtocolVersion) -> io::Result<Option<Session>> {
    conn.send(&LoginDisconnect { reason_json }, v).await?;
    conn.finish().await;
    Ok(None)
}

async fn handshake(mut conn: Conn, addr: SocketAddr, shared: &Shared) -> io::Result<Option<Session>> {
    // The handshake layout is the same for every version; decode with any.
    let any = ProtocolVersion::LATEST;
    let first = shared.cfg.limits.handshake_timeout;
    let slow = |_| io::Error::new(io::ErrorKind::TimedOut, "handshake timed out");
    let hello: Intention = tokio::time::timeout(first, expect(&mut conn, any, State::Handshake))
        .await
        .map_err(slow)??;
    let version = ProtocolVersion::from_number(hello.protocol);
    match hello.intent {
        Intent::Status => {
            tokio::time::timeout(first, status(&mut conn, hello.protocol, shared))
                .await
                .map_err(slow)??;
            Ok(None)
        }
        Intent::Login | Intent::Transfer => {
            let Some(v) = version else {
                return refuse(conn, text_json(&shared.cfg.unsupported_message), any).await;
            };
            login(conn, v, addr, hello.clean_host().to_owned(), shared).await
        }
    }
}

async fn status(conn: &mut Conn, protocol: i32, shared: &Shared) -> io::Result<()> {
    let v = ProtocolVersion::LATEST;
    let _: mc_proto::packets::status::StatusRequest = expect(conn, v, State::Status).await?;
    conn.send(
        &StatusResponse {
            json: shared.hooks.status_json(protocol),
        },
        v,
    )
    .await?;
    if let Ok(ping) = expect::<PingRequest>(conn, v, State::Status).await {
        conn.send(&PongResponse(ping.0), v).await?;
    }
    Ok(())
}

/// Mirrors vanilla `StringUtil.isValidPlayerName`: at most 16 characters, all printable
/// ASCII (`33..=126`); spaces and control characters are rejected. Like vanilla, the
/// predicate itself accepts an empty string.
fn valid_player_name(name: &str) -> bool {
    name.len() <= 16 && name.bytes().all(|b| (33..127).contains(&b))
}

async fn login(
    mut conn: Conn,
    v: ProtocolVersion,
    addr: SocketAddr,
    host: String,
    shared: &Shared,
) -> io::Result<Option<Session>> {
    let hello: Hello = expect(&mut conn, v, State::Login).await?;
    if !valid_player_name(&hello.name) {
        return refuse(conn, text_json("Invalid name"), v).await;
    }
    let profile = match &shared.key {
        Some(key) => {
            let challenge: [u8; 4] = rand::random();
            let req = EncryptionRequest {
                server_id: String::new(),
                public_key: key.public_der.clone(),
                challenge: challenge.to_vec(),
                should_authenticate: true,
            };
            conn.send(&req, v).await?;
            let k: Key = expect(&mut conn, v, State::Login).await?;
            let secret = key.decrypt(&k.shared_secret)?;
            if key.decrypt(&k.challenge)? != challenge {
                return Err(bad("challenge mismatch"));
            }
            let secret: [u8; 16] = secret.try_into().map_err(|_| bad("shared secret length"))?;
            conn.inbound.enable_encryption(&secret);
            conn.outbound.enable_encryption(&secret);
            let hash = auth::server_hash("", &secret, &key.public_der);
            match auth::has_joined(&shared.http, &shared.cfg.session_server, &hello.name, &hash).await {
                Ok(Some(p)) => p,
                Ok(None) => {
                    let reason = r#"{"translate":"multiplayer.disconnect.unverified_username"}"#;
                    return refuse(conn, reason.into(), v).await;
                }
                Err(e) => {
                    tracing::warn!("session server error for {}: {e}", hello.name);
                    let reason = r#"{"translate":"multiplayer.disconnect.authservers_down"}"#;
                    return refuse(conn, reason.into(), v).await;
                }
            }
        }
        None => GameProfile {
            id: auth::offline_uuid(&hello.name),
            name: hello.name.clone(),
            properties: Vec::new(),
        },
    };

    if let Err(reason) = shared.hooks.prepare_login(&profile, addr, &host).await {
        return refuse(conn, reason, v).await;
    }

    if let Err(reason) = shared.hooks.admit(&profile, addr, &host) {
        return refuse(conn, reason, v).await;
    }

    let threshold = shared.cfg.compression_threshold;
    if threshold >= 0 {
        conn.send(&LoginCompression { threshold }, v).await?;
        conn.outbound
            .enable_compression(threshold as usize, shared.cfg.compression_level);
        conn.inbound.enable_compression(threshold as usize);
    }
    let finished = LoginFinished {
        profile: profile.clone(),
    };
    if v >= ProtocolVersion::V768 {
        conn.send(&finished, v).await?;
    } else {
        conn.send(&LoginGameProfile(finished), v).await?;
    }
    let _: LoginAcknowledged = expect(&mut conn, v, State::Login).await?;
    configure(conn, v, addr, host, profile, shared).await
}

async fn configure(
    mut conn: Conn,
    v: ProtocolVersion,
    addr: SocketAddr,
    host: String,
    profile: GameProfile,
    shared: &Shared,
) -> io::Result<Option<Session>> {
    let bundle = shared.bundle(v)?;
    let mut brand_body = Vec::new();
    {
        use mc_proto::buf::Writer;
        brand_body.put_string(&shared.cfg.brand);
    }
    conn.outbound.queue(
        &ConfigCustomPayloadOut(CustomPayload {
            channel: "minecraft:brand".into(),
            data: brand_body,
        }),
        v,
    )?;
    for body in &bundle.before_packs {
        conn.outbound.queue_body(body);
    }
    if v >= ProtocolVersion::V766 {
        conn.outbound
            .queue(&SelectKnownPacksOut(vec![bundle.core_pack.clone()]), v)?;
    }
    conn.outbound.flush().await?;

    let mut client_info = ClientInformation::default();
    let mut brand = None;
    let mut packs_done = v < ProtocolVersion::V766;
    let mut sent_registries = false;
    let mut full_data = false;
    loop {
        if packs_done && !sent_registries {
            for body in if full_data {
                &bundle.registries_full
            } else {
                &bundle.registries
            } {
                conn.outbound.queue_body(body);
            }
            conn.outbound.queue(&FinishConfigurationOut, v)?;
            conn.outbound.flush().await?;
            sent_registries = true;
        }
        let body = next(&mut conn).await?;
        let (kind, r) =
            split(&body, v, State::Configuration, Direction::Serverbound).map_err(|e| bad(e.to_string()))?;
        use mc_proto::ids::PacketKind as K;
        match kind {
            K::ConfigurationServerboundClientInformation => {
                client_info = decode::<ConfigClientInformation>(r, v)
                    .map_err(|e| bad(e.to_string()))?
                    .0;
            }
            K::ConfigurationServerboundCustomPayload => {
                let p = decode::<mc_proto::packets::config::ConfigCustomPayloadIn>(r, v)
                    .map_err(|e| bad(e.to_string()))?
                    .0;
                if p.channel == "minecraft:brand" {
                    brand = mc_proto::Reader::new(&p.data).string(32767).ok();
                }
            }
            K::ConfigurationServerboundSelectKnownPacks => {
                let packs = decode::<SelectKnownPacksIn>(r, v)
                    .map_err(|e| bad(e.to_string()))?
                    .0;
                // Clients without the vanilla pack (mods, bot libraries) get full entry data.
                full_data = !packs.contains(&bundle.core_pack);
                packs_done = true;
            }
            K::ConfigurationServerboundFinishConfiguration if sent_registries => {
                let _ = decode::<FinishConfigurationIn>(r, v);
                break;
            }
            // Keep-alives, pongs, resource-pack answers, cookies: nothing to do here.
            _ => {}
        }
    }

    let (in_tx, in_rx) = mpsc::channel::<Vec<u8>>(1024);
    let (session_tx, out_rx) = SessionTx::channel(v);
    let Conn {
        mut inbound,
        outbound,
    } = conn;
    inbound.limit_pending(usize::MAX);
    let (writer_alive, writer_done) = oneshot::channel::<()>();
    let (reader_alive, reader_done) = oneshot::channel::<()>();
    let stall = shared.cfg.limits.write_stall;
    let closing = session_tx.closing.clone();
    let queued = session_tx.queued.clone();
    tokio::spawn(async move {
        let _alive = writer_alive;
        let give_up = async {
            tokio::select! {
                // The peer is gone.
                _ = reader_done => {}
                _ = async { closing.notified().await; tokio::time::sleep(CLOSE_GRACE).await } => {}
            }
        };
        tokio::select! {
            _ = writer(outbound, out_rx, queued, stall) => {}
            _ = give_up => {}
        }
    });
    // Not `session_tx` itself: its epoch ends when the player is evacuated.
    let raw = session_tx.clone();
    tokio::spawn(async move {
        let _alive = reader_alive;
        reader(inbound, in_tx, writer_done, raw, addr).await;
    });
    Ok(Some(Session {
        profile,
        version: v,
        client_info,
        addr,
        host,
        brand,
        inbound: in_rx,
        tx: session_tx,
        bundle,
        full_registry_data: full_data,
    }))
}

/// Sends a player in play back through the configuration phase (`start_configuration`) and
/// returns when the client is in play again, waiting for its `login` packet. The client then
/// holds no state from before: world, entities, HUD and inventory are all reset. Used to
/// evacuate players from an instance whose state can no longer be trusted.
pub async fn reconfigure(
    tx: &SessionTx,
    inbound: &mut mpsc::Receiver<Vec<u8>>,
    bundle: &ConfigBundle,
    full_registry_data: bool,
) -> io::Result<Option<ClientInformation>> {
    use mc_proto::ids::PacketKind as K;
    use mc_proto::packets::play::StartConfiguration;
    let v = tx.version;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    tx.send(&StartConfiguration);
    tx.flush();
    // Play packets still in flight are dropped until the client switches.
    loop {
        let body = recv_until(inbound, deadline).await?;
        if let Ok((K::PlayServerboundConfigurationAcknowledged, _)) =
            split(&body, v, State::Play, Direction::Serverbound)
        {
            break;
        }
    }
    for body in &bundle.before_packs {
        tx.send_body(body.clone());
    }
    let mut full = full_registry_data;
    if v >= ProtocolVersion::V766 {
        tx.send(&SelectKnownPacksOut(vec![bundle.core_pack.clone()]));
        tx.flush();
    }
    let mut packs_done = v < ProtocolVersion::V766;
    let mut sent = false;
    let mut client_info = None;
    loop {
        if packs_done && !sent {
            for body in if full {
                &bundle.registries_full
            } else {
                &bundle.registries
            } {
                tx.send_body(body.clone());
            }
            tx.send(&FinishConfigurationOut);
            tx.flush();
            sent = true;
        }
        let body = recv_until(inbound, deadline).await?;
        let Ok((kind, r)) = split(&body, v, State::Configuration, Direction::Serverbound) else {
            continue;
        };
        match kind {
            K::ConfigurationServerboundSelectKnownPacks => {
                let packs = decode::<SelectKnownPacksIn>(r, v)
                    .map_err(|e| bad(e.to_string()))?
                    .0;
                full = !packs.contains(&bundle.core_pack);
                packs_done = true;
            }
            K::ConfigurationServerboundClientInformation => {
                client_info = decode::<ConfigClientInformation>(r, v).ok().map(|c| c.0);
            }
            K::ConfigurationServerboundFinishConfiguration if sent => return Ok(client_info),
            _ => {}
        }
    }
}

async fn recv_until(
    inbound: &mut mpsc::Receiver<Vec<u8>>,
    deadline: tokio::time::Instant,
) -> io::Result<Vec<u8>> {
    tokio::time::timeout_at(deadline, inbound.recv())
        .await
        .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "reconfiguration timed out"))?
        .ok_or_else(|| io::Error::new(io::ErrorKind::ConnectionAborted, "connection closed"))
}

/// Forwards the peer's packets until either side is finished, then tears down the other one,
/// so neither task, socket nor queue outlives the connection.
async fn reader(
    mut inbound: Inbound<tokio::net::tcp::OwnedReadHalf>,
    in_tx: mpsc::Sender<Vec<u8>>,
    mut writer_done: oneshot::Receiver<()>,
    raw: SessionTx,
    addr: SocketAddr,
) {
    loop {
        let read = tokio::select! {
            read = inbound.read_body() => read,
            // Kicked, or the peer stopped reading.
            _ = &mut writer_done => break,
            // The game dropped the session.
            _ = in_tx.closed() => {
                raw.push_close(Vec::new());
                let _ = (&mut writer_done).await;
                break;
            }
        };
        match read {
            Ok(Some(body)) => {
                tokio::select! {
                    // A closed channel is noticed above.
                    _ = in_tx.send(body) => {}
                    _ = &mut writer_done => break,
                }
            }
            Ok(None) => return,
            Err(e) if e.kind() == io::ErrorKind::QuotaExceeded => {
                tracing::warn!("{addr}: {e}; disconnecting");
                drop(in_tx);
                let reason = PlayDisconnect(mc_nbt::Tag::String(
                    "너무 많은 패킷을 보내 연결을 끊었습니다.".into(),
                ));
                let mut body = Vec::new();
                let _ = encode(&reason, raw.version, &mut body);
                raw.push_close(body);
                let _ = writer_done.await;
                let _ = tokio::time::timeout(LINGER, inbound.discard()).await;
                return;
            }
            Err(e) => {
                tracing::debug!("{addr}: read error: {e}");
                return;
            }
        }
    }
    drop(in_tx);
    let _ = tokio::time::timeout(LINGER, inbound.discard()).await;
}

async fn writer(
    mut out: Outbound<tokio::net::tcp::OwnedWriteHalf>,
    mut rx: mpsc::UnboundedReceiver<OutMsg>,
    queued: Arc<AtomicUsize>,
    stall: Duration,
) {
    while let Some(first) = rx.recv().await {
        let mut msg = Some(first);
        // Drain whatever is already queued, then write once.
        while let Some(m) = msg.take() {
            match m {
                OutMsg::Body(b) => {
                    queued.fetch_sub(b.len(), Ordering::Relaxed);
                    out.queue_body(&b);
                }
                OutMsg::Flush => {}
                OutMsg::Close(b) => {
                    if !b.is_empty() {
                        out.queue_body(&b);
                    }
                    out.shutdown().await;
                    return;
                }
            }
            msg = rx.try_recv().ok();
        }
        if out.flush_within(stall).await.is_err() {
            return;
        }
    }
    out.shutdown().await;
}

#[cfg(test)]
mod login_tests {
    use super::*;

    #[test]
    fn player_name_validation_matches_vanilla() {
        assert!(valid_player_name("Player_123"));
        assert!(valid_player_name("abcdefghijklmnop")); // 16 characters
        assert!(!valid_player_name("abcdefghijklmnopq")); // 17 characters
        // Vanilla allows any printable ASCII, not only `[A-Za-z0-9_]`.
        assert!(valid_player_name("Player.123"));
        assert!(valid_player_name("a-b"));
        assert!(valid_player_name("+++"));
        assert!(!valid_player_name("Player 123"));
        assert!(!valid_player_name("Player\t123"));
        assert!(!valid_player_name("Player\u{7f}"));
        assert!(!valid_player_name("플레이어"));
        // Vanilla's helper itself accepts an empty string.
        assert!(valid_player_name(""));
    }
}

#[cfg(test)]
mod session_tests {
    use super::*;

    #[test]
    fn session_epochs_reject_stale_writes_on_the_transport_queue() {
        let (first, mut writer) = SessionTx::channel(ProtocolVersion::LATEST);
        let old_clone = first.clone();
        let second = first.renew();
        first.send_body(vec![1]);
        old_clone.flush();
        assert!(writer.try_recv().is_err());
        second.send_body(vec![2]);
        assert!(matches!(writer.try_recv(), Ok(OutMsg::Body(body)) if body.as_slice() == [2]));
        let third = second.renew();
        second.send_body(vec![3]);
        assert!(!old_clone.is_live() && !second.is_live() && third.is_live());
        assert!(writer.try_recv().is_err());
        third.flush();
        assert!(matches!(writer.try_recv(), Ok(OutMsg::Flush)));
        drop(writer);
        assert!(third.is_closed());
    }
}
