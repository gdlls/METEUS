//! METEUS server wiring: the network front (`meteus-net`) hands finished logins to the
//! simulation (`meteus-sim`).

pub mod bundle;
pub mod content_check;
pub mod ops;
pub mod skins;

use mc_text::Component;
use meteus_hub::runtime::SharedHub;
use meteus_net::{Hooks, LoginFuture, NetConfig, Session};
use ops::ServerControl;
use platform_db::DbConfig;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

fn env_nonempty(key: &str) -> Option<String> {
    std::env::var(key).ok().filter(|value| !value.is_empty())
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3])
            && let Ok(byte) = u8::from_str_radix(hex, 16)
        {
            out.push(byte);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Parses `postgres://[user[:password]@]host[:port]/dbname[?schema=...|options=...]`.
fn parse_database_url(url: &str) -> Option<DbConfig> {
    let rest = url
        .strip_prefix("postgres://")
        .or_else(|| url.strip_prefix("postgresql://"))?;
    // Strip the query first so an `@` inside a query value is not mistaken for userinfo.
    let (location, query) = rest.split_once('?').unwrap_or((rest, ""));
    let (authority, dbname) = location.split_once('/')?;
    let (auth, host_port) = match authority.rsplit_once('@') {
        Some((auth, host_port)) => (Some(auth), host_port),
        None => (None, authority),
    };
    let (user, password) = match auth {
        Some(auth) => auth.split_once(':').unwrap_or((auth, "")),
        None => ("", ""),
    };
    let (host, port) = match host_port.rsplit_once(':') {
        Some((host, port)) => (host, port.parse::<u16>().ok()?),
        None => (host_port, 5432),
    };
    if host.is_empty() || dbname.is_empty() {
        return None;
    }
    // Schema default follows the existing METEUS `net` schema convention (`DbConfig.schema`
    // becomes PostgreSQL `search_path`).
    let mut schema = "net".to_owned();
    for pair in query.split('&') {
        if let Some(value) = pair.strip_prefix("schema=") {
            let decoded = percent_decode(value);
            if !decoded.is_empty() {
                schema = decoded;
            }
        } else if let Some(value) = pair.strip_prefix("options=") {
            let decoded = percent_decode(value);
            if let Some(pos) = decoded.find("search_path=") {
                let tail = &decoded[pos + "search_path=".len()..];
                let end = tail.find([' ', ',', '&']).unwrap_or(tail.len());
                if end > 0 {
                    schema = tail[..end].to_owned();
                }
            }
        }
    }
    let user = percent_decode(user);
    Some(DbConfig {
        host: host.to_owned(),
        port,
        // Matches the `METEUS_DB_USER` fallback when the URL omits userinfo.
        user: if user.is_empty() {
            "meteus".to_owned()
        } else {
            user
        },
        password: percent_decode(password),
        dbname: percent_decode(dbname),
        schema,
    })
}

/// Reads the PostgreSQL configuration from the environment. `METEUS_DATABASE_URL` wins;
/// otherwise `METEUS_DB_HOST`/`_PORT`/`_USER`/`_PASSWORD`/`_NAME`/`_SCHEMA` are used.
/// Returns `None` when no database is configured, preserving purely in-memory operation.
pub fn db_config_from_env() -> Option<DbConfig> {
    if let Some(url) = env_nonempty("METEUS_DATABASE_URL") {
        match parse_database_url(&url) {
            Some(cfg) => return Some(cfg),
            None => tracing::warn!(
                "METEUS_DATABASE_URL is not a supported postgres:// URL; falling back to METEUS_DB_*"
            ),
        }
    }
    let host = env_nonempty("METEUS_DB_HOST")?;
    Some(DbConfig {
        host,
        port: env_nonempty("METEUS_DB_PORT")
            .and_then(|port| port.parse().ok())
            .unwrap_or(5432),
        user: env_nonempty("METEUS_DB_USER").unwrap_or_else(|| "meteus".into()),
        password: env_nonempty("METEUS_DB_PASSWORD").unwrap_or_default(),
        dbname: env_nonempty("METEUS_DB_NAME").unwrap_or_else(|| "meteus".into()),
        schema: env_nonempty("METEUS_DB_SCHEMA").unwrap_or_else(|| "net".into()),
    })
}

/// Server settings (later read from `deploy/meteus.toml`).
#[derive(Clone, Debug)]
pub struct ServerConfig {
    pub net: NetConfig,
    pub max_players: i32,
    /// MiniMessage; empty for `motd.*` of the language files.
    pub motd: String,
    /// Instances to create (name, setup); players join the first.
    pub instances: Vec<(String, meteus_sim::hooks::Setup)>,
    /// An instance whose tick runs longer than this is abandoned and its players evacuated.
    pub hang_after: std::time::Duration,
    /// PostgreSQL settings. `None` keeps the server fully in-memory (current behaviour).
    pub db: Option<platform_db::DbConfig>,
    /// Looks the skins of the NPCs up. `None`: only those known at build time.
    pub skins: Option<skins::SkinConfig>,
}

/// The BedWars lobby with the parkour course that its map holds.
fn bedwars_lobby_setup() -> meteus_sim::hooks::Setup {
    use game_lobby::parkour;
    meteus_sim::hooks::Setup {
        install: |reg| {
            (game_bedwars::lobby_setup_default().install)(reg);
            parkour::install(reg);
        },
        init: |inst| {
            (game_bedwars::lobby_setup_default().init)(inst);
            parkour::furnish(inst, "bwlobby", game_bedwars::lobby::give_tools);
            for (pos, text) in parkour::labels(inst) {
                game_bedwars::lobby::add_text(inst, pos, text);
            }
        },
        ..game_bedwars::lobby_setup_default()
    }
}

impl ServerConfig {
    pub fn dev(bind: SocketAddr, data_dir: PathBuf, online_mode: bool) -> Self {
        Self {
            net: NetConfig {
                bind,
                online_mode,
                compression_threshold: 256,
                compression_level: 2,
                data_dir,
                unsupported_message: "지원하지 않는 버전입니다. 1.20.4 ~ 26.4.1 버전으로 접속해 주세요."
                    .into(),
                brand: "METEUS".into(),
                session_server: meteus_net::auth::SESSION_SERVER.into(),
                limits: meteus_net::NetLimits::default(),
            },
            max_players: 2760,
            motd: String::new(),
            instances: meteus_sim::hooks::Setup::dev_instances(),
            hang_after: std::time::Duration::from_secs(10),
            db: None,
            skins: None,
        }
    }

    /// Production-style lobby configuration backed by `game-lobby` (`lobby-1`, `lobby-2`).
    pub fn lobby(bind: SocketAddr, data_dir: PathBuf, online_mode: bool) -> Self {
        Self {
            instances: vec![
                ("lobby-1".into(), game_lobby::setup()),
                ("lobby-2".into(), game_lobby::setup()),
            ],
            ..Self::dev(bind, data_dir, online_mode)
        }
    }

    /// Full single-process METEUS topology (4 lobbies and the game lobbies, PvP suite, BedWars
    /// suite, every mode of SkyWars, Bridge and BuildBattle, TNT Run, and Build) with enforcing `meteus-guard`.
    pub fn full(bind: SocketAddr, data_dir: PathBuf, online_mode: bool) -> Self {
        // The main lobbies first (players arrive in the first instance), then the game lobbies.
        let mut instances = game_lobby::setups(4);
        instances.extend(game_pvp::setups());
        instances.extend(Self::bedwars_setups());
        instances.extend(game_skywars::setups());
        instances.extend(game_bridge::setups());
        instances.extend(game_buildbattle::setups());
        instances.push(("tntrun".into(), game_tntrun::setup()));
        instances.push(("build".into(), game_build::setup()));
        Self {
            instances,
            ..Self::dev(bind, data_dir, online_mode)
        }
        .with_guard(meteus_guard::GuardMode::Enforce)
    }

    /// Minigame setups ready for network routing (TNT Run, SkyWars, The Bridge, Build Battle, BedWars).
    pub fn arcade_and_minigame_setups() -> Vec<(&'static str, meteus_sim::hooks::Setup)> {
        vec![
            ("tntrun", game_tntrun::setup()),
            ("skywars", game_skywars::setup()),
            ("bridge", game_bridge::setup()),
            ("buildbattle", game_buildbattle::setup()),
            ("bwlobby", bedwars_lobby_setup()),
        ]
    }

    /// BedWars setups (`bwlobby` + all 32 arenas across 5 groups).
    pub fn bedwars_setups() -> Vec<(String, meteus_sim::hooks::Setup)> {
        let mut setups = game_bedwars::setups();
        for (_, setup) in setups.iter_mut().filter(|(name, _)| name == "bwlobby") {
            *setup = bedwars_lobby_setup();
        }
        setups
    }

    /// PvP setups (`pvp_lobby`, `pvp_ffa`, `pvp_uhc`, `pvp_pot`, `pvp_underwater`).
    pub fn pvp_setups() -> Vec<(String, meteus_sim::hooks::Setup)> {
        game_pvp::setups()
    }

    /// Build role setup (creative map editor + WorldEdit + `/map save`).
    pub fn build_setup() -> meteus_sim::hooks::Setup {
        game_build::setup()
    }

    /// Attaches `meteus-guard` in `mode` to every configured instance setup.
    pub fn with_guard(mut self, mode: meteus_guard::GuardMode) -> Self {
        let factory = meteus_guard::setup_guard(mode);
        for (_, setup) in &mut self.instances {
            setup.guard = factory;
        }
        self
    }

    /// Removes `meteus-guard` from every configured instance setup.
    pub fn without_guard(mut self) -> Self {
        for (_, setup) in &mut self.instances {
            setup.guard = || Box::new(meteus_sim::guard::NoGuard);
        }
        self
    }
}

const DRAINING: &str = "서버 점검 중입니다. 잠시 후 다시 접속해 주세요.";

struct App {
    cfg: ServerConfig,
    /// The two lines of the server list.
    motd: Component,
    sim: meteus_sim::Sim,
    control: Arc<ServerControl>,
}

impl App {
    fn new(cfg: ServerConfig, sim: meteus_sim::Sim, control: Arc<ServerControl>) -> Self {
        let motd = match sim.services.get::<SharedHub>() {
            Some(hub) if cfg.motd.is_empty() => {
                let messages = &hub.lock().messages;
                Component::empty()
                    .append(messages.get("motd.line1", &[]))
                    .append(Component::text("\n"))
                    .append(messages.get("motd.line2", &[]))
            }
            _ if cfg.motd.is_empty() => Component::text("METEUS"),
            _ => mc_text::minimessage::parse(&cfg.motd),
        };
        Self {
            cfg,
            motd,
            sim,
            control,
        }
    }
}

impl App {
    /// A full server still lets staff in, and a player whose lost connection still holds a place.
    fn may_exceed(&self, player: uuid::Uuid) -> bool {
        self.sim.services.get::<SharedHub>().is_some_and(|hub| {
            let hub = hub.lock();
            hub.rank(player).is_staff() || hub.snapshot.read().players.contains_key(&player)
        })
    }
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

fn ban_disconnect_reason(
    hub: Option<&SharedHub>,
    ban: &platform_db::profiles::ActivePunishment,
    now: i64,
) -> String {
    let Some(messages) = hub.map(|hub| hub.lock().messages.clone()) else {
        return serde_json::json!({ "text": "접속이 제한된 계정입니다." }).to_string();
    };
    let screen = meteus_hub::runtime::ban_screen(&messages, &ban.reason, ban.expires_at_ms, now);
    // The same JSON fits every client: the screen has colours, but nothing to click.
    screen.to_json(mc_proto::ProtocolVersion::V765.number())
}

impl Hooks for App {
    fn status_json(&self, protocol: i32) -> String {
        let shown =
            mc_proto::ProtocolVersion::from_number(protocol).unwrap_or(mc_proto::ProtocolVersion::LATEST);
        let motd: serde_json::Value =
            serde_json::from_str(&self.motd.to_json(shown.number())).unwrap_or_default();
        serde_json::json!({
            "version": { "name": "METEUS 1.20.4-26.4.1", "protocol": shown.number() },
            "players": { "max": self.cfg.max_players, "online": self.sim.online() },
            "description": motd,
            "enforcesSecureChat": false
        })
        .to_string()
    }

    fn prepare_login<'a>(
        &'a self,
        profile: &'a mc_proto::packets::login::GameProfile,
        addr: SocketAddr,
        _host: &'a str,
    ) -> LoginFuture<'a> {
        Box::pin(async move {
            let Some(db) = self.sim.services.get::<platform_db::DbHandle>() else {
                return Ok(());
            };
            let hub = self.sim.services.get::<SharedHub>();
            let textures = profile.properties.iter().find(|prop| prop.name == "textures");
            let quest_periods = hub
                .as_ref()
                .map(|hub| hub.lock().quest_periods(now_ms()))
                .unwrap_or_default();
            let login = platform_db::profiles::Login {
                uuid: profile.id,
                name: &profile.name,
                skin_value: textures.map(|prop| prop.value.as_str()),
                skin_signature: textures.and_then(|prop| prop.signature.as_deref()),
                ip: addr.ip(),
                quest_periods: &quest_periods,
            };
            let mut ban = None;
            // Read again when the player's previous session changed something meanwhile.
            for _ in 0..3 {
                let mark = hub.as_ref().map_or(0, |hub| hub.lock().login_mark(profile.id));
                let loaded = match db.load_login(&login).await {
                    Ok(loaded) => loaded,
                    Err(error) => {
                        tracing::warn!(
                            "login profile load failed for {} ({error}); using in-memory profile",
                            profile.name
                        );
                        return Ok(());
                    }
                };
                ban = loaded.profile.active_ban.clone();
                if hub
                    .as_ref()
                    .is_none_or(|hub| hub.lock().cache_login(loaded, mark))
                {
                    break;
                }
            }
            if let Some(ban) = ban.filter(|ban| ban.is_active(now_ms())) {
                return Err(ban_disconnect_reason(hub.as_deref(), &ban, now_ms()));
            }
            Ok(())
        })
    }

    fn admit(
        &self,
        profile: &mc_proto::packets::login::GameProfile,
        _addr: SocketAddr,
        _host: &str,
    ) -> Result<(), String> {
        if self.control.is_draining() {
            return Err(serde_json::json!({ "text": DRAINING }).to_string());
        }
        if self.cfg.max_players > 0
            && self.sim.online() >= self.cfg.max_players as usize
            && !self.may_exceed(profile.id)
        {
            return Err(r#"{"text":"서버 인원이 가득 찼습니다."}"#.into());
        }
        if let Some(hub) = self.sim.services.get::<SharedHub>() {
            let ban = hub
                .lock()
                .profile(profile.id)
                .and_then(|prof| prof.active_ban.clone())
                .filter(|ban| ban.is_active(now_ms()));
            if let Some(ban) = ban {
                return Err(ban_disconnect_reason(Some(&hub), &ban, now_ms()));
            }
        }
        Ok(())
    }

    fn on_play(&self, session: Session) {
        // Logged in before the drain began and configured during it.
        if self.control.is_draining() {
            session
                .tx
                .close_with(&mc_proto::packets::play::PlayDisconnect(mc_nbt::Tag::String(
                    DRAINING.into(),
                )));
            return;
        }
        // Offline mode is development only: everyone gets the development commands.
        let perms = if self.cfg.net.online_mode {
            0
        } else {
            meteus_sim::perms::OFFLINE
        };
        self.sim.join(session, perms);
    }
}

/// Handle to an embedded server (used in integration tests and the load harness).
pub struct RunningServer {
    pub addr: SocketAddr,
    pub sim: meteus_sim::Sim,
    pub control: Arc<ServerControl>,
    /// The accept loop; it ends only when the network front cannot start.
    listener: Option<tokio::task::JoinHandle<std::io::Result<()>>>,
}

/// The database writer's spool file.
fn spool_path(cfg: &ServerConfig) -> PathBuf {
    cfg.net.data_dir.join("spool").join("platform-writes.jsonl")
}

async fn connect_database(cfg: &ServerConfig) -> Option<Arc<platform_db::DbHandle>> {
    let db_cfg = cfg.db.as_ref()?;
    let mut db = match platform_db::Db::connect(db_cfg).await {
        Ok(db) => db,
        Err(error) => {
            tracing::warn!("PostgreSQL connection failed ({error}); running in-memory");
            return None;
        }
    };
    if let Err(error) = platform_db::migrate(&mut db, platform_db::MIGRATIONS).await {
        tracing::warn!("PostgreSQL migration failed ({error}); running in-memory");
        return None;
    }
    if let Err(error) = db.check(platform_db::RUNTIME_SQL).await {
        tracing::warn!("PostgreSQL statement validation failed ({error}); running in-memory");
        return None;
    }
    let writer = platform_db::start_writer(db_cfg.clone(), spool_path(cfg));
    tracing::info!("PostgreSQL persistence connected ({db_cfg:?})");
    Some(Arc::new(platform_db::DbHandle::new(db, writer)))
}

/// Whether an instance needs the platform hub (profiles, bans, chat moderation, coins and match
/// records). Mirrors the instance-name heads `meteus_hub::runtime` derives roles from, so a
/// standalone minigame process keeps the same persistence and moderation as the combined
/// `--profile full` process instead of silently running without them.
fn instance_needs_hub(name: &str) -> bool {
    if name.starts_with("lobby") || name.starts_with("pvp_") {
        return true;
    }
    let head = name.split(['-', '_']).next().unwrap_or(name);
    matches!(
        head,
        "bw" | "bwlobby" | "bedwars" | "skywars" | "bridge" | "buildbattle" | "tntrun"
    )
}

async fn boot_sim(cfg: &ServerConfig) -> std::io::Result<meteus_sim::Sim> {
    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .saturating_sub(4)
        .max(2);
    let content = std::env::var_os("METEUS_CONTENT")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            cfg.net
                .data_dir
                .parent()
                .map(|p| p.join("content"))
                .unwrap_or_else(|| PathBuf::from("content"))
        });
    let data_dir = cfg.net.data_dir.clone();
    let instances = cfg.instances.clone();
    let hang_after = cfg.hang_after;
    let skins = skins::start(cfg.skins.clone(), &data_dir);
    let db = connect_database(cfg).await;
    let mut boards = None;
    if let Some(db) = &db {
        // Results a previous run left in the spool belong on the boards too.
        if let Err(error) = db.flush().await {
            tracing::warn!("spool replay before loading the leaderboards failed: {error}");
        }
        match db.load_boards().await {
            Ok(data) => boards = Some(data),
            Err(error) => tracing::warn!("leaderboards not loaded ({error}); they start empty"),
        }
    }
    // Ratings, statistics and layouts are only written when the stored ones could be read;
    // otherwise fresh defaults would overwrite them.
    let pvp_data = match &db {
        Some(db) => async { platform_db::pvp::load(&*db.reader().await?).await }
            .await
            .inspect_err(|e| tracing::error!("PvP data could not be loaded ({e}); PvP runs in-memory"))
            .ok(),
        None => None,
    };
    tokio::task::spawn_blocking(move || {
        let mut services = meteus_sim::Services::default();
        services.insert(Arc::new(ops::MatchBoard::default()));
        services.install(ops::install);
        services.insert(skins);
        if let Some(db) = &db {
            services.insert(db.clone());
        }
        let has_pvp_instances = instances
            .iter()
            .any(|(name, _)| name.starts_with("lobby") || name.starts_with("pvp_"));
        // A configured database always needs the hub (login profiles, bans, punishment writes),
        // and so does every instance whose game crate persists coins or match records.
        if db.is_some() || instances.iter().any(|(name, _)| instance_needs_hub(name)) {
            let messages = Arc::new(platform_ui::lang::Messages::load_dir(&content.join("lang"))?);
            let shared =
                meteus_hub::runtime::build(messages, instances.iter().map(|(name, _)| name.as_str()));
            if let Some(db) = &db {
                let mut hub = shared.lock();
                hub.set_db(db.clone());
                if let Some(boards) = boards {
                    hub.restore_boards(boards);
                }
            }
            let shared_disconnect = Arc::clone(&shared);
            services.on_disconnect(move |player| {
                shared_disconnect.lock().remove_online_player(player);
            });
            services.insert(shared);
            services.install(meteus_hub::runtime::install);
            if has_pvp_instances {
                match (pvp_data, &db) {
                    (Some(data), Some(db)) => {
                        game_pvp::network::register_with(&mut services, data, db.writer().clone());
                    }
                    _ => game_pvp::network::register(&mut services),
                }
            }
        }
        meteus_sim::Sim::start_with_services(&data_dir, &content, threads, instances, hang_after, services)
    })
    .await
    .map_err(std::io::Error::other)?
    .map_err(std::io::Error::other)
}

/// Runs the server until the listener fails.
pub async fn run(cfg: ServerConfig) -> std::io::Result<()> {
    run_with_control(cfg, Arc::new(ServerControl::new())).await
}

/// Runs the server with external drain/lifecycle control.
pub async fn run_with_control(cfg: ServerConfig, control: Arc<ServerControl>) -> std::io::Result<()> {
    let sim = boot_sim(&cfg).await?;
    let net = cfg.net.clone();
    meteus_net::serve(net, Arc::new(App::new(cfg, sim, control))).await
}

/// Starts the simulation and network listener in the background and returns once TCP is bound.
pub async fn start_embedded(mut cfg: ServerConfig) -> std::io::Result<RunningServer> {
    let listener = tokio::net::TcpListener::bind(cfg.net.bind).await?;
    let addr = listener.local_addr()?;
    cfg.net.bind = addr;
    let sim = boot_sim(&cfg).await?;
    let control = Arc::new(ServerControl::new());
    let net = cfg.net.clone();
    let app = Arc::new(App::new(cfg, sim.clone(), control.clone()));
    let listener = tokio::spawn(async move {
        let result = meteus_net::serve_listener(listener, net, app).await;
        if let Err(e) = &result {
            tracing::error!("server listener {addr} stopped: {e}");
        }
        result
    });
    Ok(RunningServer {
        addr,
        sim,
        control,
        listener: Some(listener),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base_cfg() -> ServerConfig {
        let mut cfg = ServerConfig::dev(
            "127.0.0.1:0".parse().unwrap(),
            std::path::PathBuf::from("data"),
            false,
        );
        cfg.instances.clear();
        cfg
    }

    #[test]
    fn dev_config_without_database_stays_in_memory() {
        assert!(base_cfg().db.is_none());
    }

    #[test]
    fn database_url_parsing_honours_schema_and_hides_password() {
        let cfg = parse_database_url("postgres://meteus:s3cr%3Aet@db.local:5433/meteus?schema=game")
            .expect("url parses");
        assert_eq!(cfg.host, "db.local");
        assert_eq!(cfg.port, 5433);
        assert_eq!(cfg.user, "meteus");
        assert_eq!(cfg.password, "s3cr:et");
        assert_eq!(cfg.dbname, "meteus");
        assert_eq!(cfg.schema, "game");
        assert!(!format!("{cfg:?}").contains("s3cr:et"));

        let cfg = parse_database_url("postgresql://u@db/meteus?options=-csearch_path%3Dnet")
            .expect("options url parses");
        assert_eq!((cfg.port, cfg.schema.as_str()), (5432, "net"));
        assert_eq!(cfg.password, "");
        assert!(parse_database_url("mysql://u@h/d").is_none());
    }

    #[test]
    fn database_url_parsing_accepts_optional_userinfo_and_at_in_query() {
        let cfg = parse_database_url("postgres://db.local:5433/meteus?schema=game")
            .expect("url without userinfo parses");
        assert_eq!(cfg.host, "db.local");
        assert_eq!(cfg.port, 5433);
        assert_eq!(cfg.user, "meteus");
        assert_eq!(cfg.password, "");
        assert_eq!(cfg.dbname, "meteus");
        assert_eq!(cfg.schema, "game");

        // An `@` in the query must not be treated as the userinfo separator.
        let cfg = parse_database_url(
            "postgres://u:pw@db.local/meteus?options=-csearch_path%3Dcustom&application_name=a@b",
        )
        .expect("query with @ parses");
        assert_eq!((cfg.host.as_str(), cfg.port), ("db.local", 5432));
        assert_eq!((cfg.user.as_str(), cfg.password.as_str()), ("u", "pw"));
        assert_eq!(cfg.schema, "custom");

        assert!(parse_database_url("postgres://u@/db").is_none());
        assert!(parse_database_url("postgres://u@db/").is_none());
        assert!(parse_database_url("postgres://u@db:notaport/db").is_none());
    }

    #[test]
    fn ban_disconnect_reason_contains_reason_and_remaining_time() {
        let ban = platform_db::profiles::ActivePunishment {
            id: 1,
            kind: "ban".into(),
            reason: "핵 사용".into(),
            issued_by: None,
            issued_at_ms: 1_000,
            expires_at_ms: Some(61_000),
        };
        let lang = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../content/lang");
        let messages = Arc::new(platform_ui::lang::Messages::load_dir(&lang).unwrap());
        let hub: SharedHub = parking_lot::Mutex::new(meteus_hub::HubService::new(messages));
        let json = ban_disconnect_reason(Some(&hub), &ban, 1_000);
        for part in ["접속이 제한되었습니다", "핵 사용", "1분 0초", "문의"] {
            assert!(json.contains(part), "{part} in {json}");
        }

        let permanent = platform_db::profiles::ActivePunishment {
            expires_at_ms: None,
            ..ban
        };
        assert!(ban_disconnect_reason(Some(&hub), &permanent, 1_000).contains("영구"));
    }

    #[test]
    fn the_full_server_runs_every_lobby_and_game_mode() {
        let cfg = ServerConfig::full("127.0.0.1:0".parse().unwrap(), PathBuf::from("data"), true);
        let names: Vec<&str> = cfg.instances.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names[0], "lobby-1", "where players arrive");
        for game in game_lobby::games::GAMES {
            assert!(names.contains(&game.hub), "{} has its lobby", game.id);
            for mode in game.modes {
                assert!(names.contains(&mode.instance), "{}:{}", game.id, mode.id);
            }
        }
        let unique: std::collections::HashSet<&&str> = names.iter().collect();
        assert_eq!(unique.len(), names.len());
    }

    /// In online mode players have no permission bits: whatever is for development or staff is
    /// neither completed nor known on any instance. Staff keep theirs.
    #[test]
    fn players_of_an_online_server_see_no_development_or_staff_command() {
        use meteus_sim::perms::{ADMIN, OFFLINE, OWNER, STAFF};
        const DEVELOPMENT: [&str; 9] = [
            "give",
            "effect",
            "devhud",
            "devcrash",
            "devpotion",
            "devsplash",
            "devfireball",
            "devxp",
            "map",
        ];
        const MODERATION: [&str; 8] = [
            "server", "ban", "unban", "mute", "unmute", "kick", "warn", "reports",
        ];
        let full = ServerConfig::full("127.0.0.1:0".parse().unwrap(), PathBuf::from("data"), true);
        for (name, setup) in &full.instances {
            let mut reg = meteus_sim::hooks::Registry::default();
            ops::install(&mut reg);
            meteus_hub::runtime::install(&mut reg);
            (setup.install)(&mut reg);
            meteus_sim::dev::install_server_cmd(&mut reg);
            let sees = |perms: u64, command: &str| reg.commands.roots(perms).contains(&command);
            for command in DEVELOPMENT
                .into_iter()
                .chain(MODERATION)
                .chain(["gamemode", "setrank", "hubnpc"])
            {
                // `/map` and WorldEdit answer to the rank, on an instance only staff can get to.
                if name != "build" {
                    assert!(!sees(0, command), "{name} shows /{command} to players");
                }
                assert!(reg.commands.parse(command, 0).is_err() || name == "build");
            }
            for command in MODERATION {
                assert!(sees(STAFF, command), "{name}: moderators need /{command}");
            }
            assert!(sees(ADMIN, "gamemode") && !sees(STAFF, "gamemode"), "{name}");
            assert!(
                sees(OWNER, "setrank") && !sees(STAFF | ADMIN, "setrank"),
                "{name}"
            );
            for command in ["server", "gamemode"] {
                assert!(sees(OFFLINE, command), "{name}: offline tests use /{command}");
            }
            assert!(sees(0, "lobby") && sees(0, "msg") && sees(0, "report"), "{name}");
        }
        // The development instances do have them, for offline mode only.
        for (_, setup) in
            ServerConfig::dev("127.0.0.1:0".parse().unwrap(), PathBuf::from("data"), true).instances
        {
            let mut reg = meteus_sim::hooks::Registry::default();
            (setup.install)(&mut reg);
            assert_eq!(reg.commands.roots(0), ["where"]);
            assert_eq!(reg.commands.roots(STAFF | ADMIN | OWNER), ["server", "where"]);
            assert!(reg.commands.roots(OFFLINE).contains(&"devcrash"));
        }
    }

    #[test]
    fn standalone_minigame_instances_get_the_platform_hub() {
        for name in [
            "lobby",
            "lobby-1",
            "pvp_lobby",
            "pvp_ffa",
            "bwlobby",
            "bw-1",
            "bw-solo-3",
            "bedwars",
            "skywars",
            "bridge",
            "buildbattle",
            "tntrun",
        ] {
            assert!(instance_needs_hub(name), "{name} needs the hub");
        }
        for name in ["build", "dev", "test-game", "guarded", "crash-a"] {
            assert!(!instance_needs_hub(name), "{name} must stay hub-free");
        }
    }
}
