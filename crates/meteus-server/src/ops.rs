//! Production lifecycle control: operator console and signals, graceful drain and stop, content
//! validation, and always-on metrics.

use crate::RunningServer;
use crate::content_check::{ContentReport, validate_content};
use mc_text::{Component, Named};
use meteus_hub::rank_command::{self, RankActor};
use meteus_hub::runtime::SharedHub;
use meteus_runtime::InstanceStatsSnapshot;
use meteus_sim::hooks::{Priority, Registry};
use meteus_sim::instance::Instance;
use parking_lot::Mutex;
use platform_db::{DbHandle, Durability};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, Write};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, Instant};
use tokio::sync::{mpsc, watch};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum DrainPhase {
    Open = 0,
    Draining = 1,
    Stopped = 2,
}

/// How urgently the server was asked to stop.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum StopRequest {
    #[default]
    None,
    /// Drain first.
    Graceful,
    /// Do not wait for running matches.
    Now,
}

#[derive(Debug, Default)]
pub struct ServerControl {
    phase: AtomicU8,
    stop: watch::Sender<StopRequest>,
    last_interrupt: Mutex<Option<Instant>>,
}

/// Signals this close together are one request: `timeout`, shells and service managers signal
/// a process and its group.
const SAME_INTERRUPT: Duration = Duration::from_millis(500);

impl ServerControl {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn phase(&self) -> DrainPhase {
        match self.phase.load(Ordering::Acquire) {
            1 => DrainPhase::Draining,
            2 => DrainPhase::Stopped,
            _ => DrainPhase::Open,
        }
    }

    pub fn begin_drain(&self) {
        // Stages only move forward (`Open -> Draining -> Stopped`): draining a stopped
        // server must not move it back to `Draining`.
        let _ = self.phase.compare_exchange(
            DrainPhase::Open as u8,
            DrainPhase::Draining as u8,
            Ordering::AcqRel,
            Ordering::Acquire,
        );
    }

    /// Asks the server to stop; a weaker request never softens an earlier one.
    pub fn request_stop(&self, how: StopRequest) {
        self.stop.send_modify(|s| *s = (*s).max(how));
    }

    /// Ctrl+C or SIGTERM: the first one drains, the next one stops without waiting. Returns
    /// false once there is nothing left to escalate to.
    pub fn interrupt(&self) -> bool {
        let last = self.last_interrupt.lock().replace(Instant::now());
        if last.is_some_and(|t| t.elapsed() < SAME_INTERRUPT) {
            return true;
        }
        let next = match *self.stop.borrow() {
            StopRequest::None => StopRequest::Graceful,
            StopRequest::Graceful => StopRequest::Now,
            StopRequest::Now => return false,
        };
        self.request_stop(next);
        true
    }

    /// Resolves once a stop of at least this urgency was requested.
    pub async fn stop_requested(&self, at_least: StopRequest) {
        let mut rx = self.stop.subscribe();
        // The sender lives in `self`, so this cannot fail while we wait.
        let _ = rx.wait_for(|s| *s >= at_least).await;
    }

    pub fn mark_stopped(&self) {
        self.phase.store(DrainPhase::Stopped as u8, Ordering::Release);
    }

    pub fn is_draining(&self) -> bool {
        self.phase.load(Ordering::Acquire) != DrainPhase::Open as u8
    }
}

pub fn metrics_summary(online: usize, stats: &[InstanceStatsSnapshot]) -> String {
    let instances = stats.len();
    let total_ticks: u64 = stats.iter().map(|s| s.ticks).sum();
    let max_avg_us = stats.iter().map(|s| s.avg_us).max().unwrap_or(0);
    let max_worst_us = stats.iter().map(|s| s.worst_us).max().unwrap_or(0);
    format!(
        "online={online} instances={instances} ticks={total_ticks} max_avg_mspt={:.3} max_worst_mspt={:.3}",
        max_avg_us as f64 / 1000.0,
        max_worst_us as f64 / 1000.0,
    )
}

/// Tick rates of the time between two calls; [`metrics_summary`] only has values since start,
/// in which a recent slowdown disappears.
#[derive(Default)]
pub struct MetricsWindow {
    last: Option<(Instant, Vec<InstanceStatsSnapshot>)>,
}

impl MetricsWindow {
    /// The summary plus the slowest instance's TPS and average MSPT since the previous call.
    pub fn line(&mut self, online: usize, stats: Vec<InstanceStatsSnapshot>, now: Instant) -> String {
        let mut out = metrics_summary(online, &stats);
        if let Some((then, before)) = &self.last {
            let secs = now.saturating_duration_since(*then).as_secs_f64();
            let mut min_tps = f64::MAX;
            let mut max_mspt = 0.0f64;
            for s in &stats {
                let Some(b) = before.iter().find(|b| b.id == s.id) else {
                    continue;
                };
                let ticks = s.ticks.saturating_sub(b.ticks);
                min_tps = min_tps.min(ticks as f64 / secs.max(0.001));
                let us = s.total_us.saturating_sub(b.total_us);
                max_mspt = max_mspt.max(us as f64 / ticks.max(1) as f64 / 1000.0);
            }
            if min_tps < f64::MAX {
                out += &format!(" window={secs:.0}s min_tps={min_tps:.2} window_max_avg_mspt={max_mspt:.3}");
            }
        }
        self.last = Some((now, stats));
        out
    }
}

pub fn reload_content(content_dir: &Path) -> Result<ContentReport, String> {
    let report = validate_content(content_dir);
    if !report.errors.is_empty() {
        return Err(report.errors.join("; "));
    }
    Ok(report)
}

/// What each instance last reported about itself (service, fed by [`install`]).
#[derive(Default)]
pub struct MatchBoard {
    instances: Mutex<BTreeMap<String, Report>>,
    /// Latest announcement to every player and its number.
    announcement: Mutex<(u64, Option<Component>)>,
}

struct Report {
    matches: BTreeSet<u64>,
    /// Numbers the matches of instances that run one at a time.
    generation: u64,
    players: usize,
    announced: u64,
    at: Instant,
}

/// An instance that has not reported for this long is gone (crashed or hung).
const REPORT_STALE: Duration = Duration::from_secs(10);
/// How often instances report, in ticks.
const REPORT_TICKS: u64 = 10;

impl MatchBoard {
    pub fn announce(&self, message: Component) {
        let mut a = self.announcement.lock();
        *a = (a.0 + 1, Some(message));
    }

    /// Matches in progress by instance (instances without any are left out).
    pub fn running(&self) -> BTreeMap<String, BTreeSet<u64>> {
        self.instances
            .lock()
            .iter()
            .filter(|(_, r)| !r.matches.is_empty() && r.at.elapsed() < REPORT_STALE)
            .map(|(name, r)| (name.clone(), r.matches.clone()))
            .collect()
    }
}

fn count(matches: &BTreeMap<String, BTreeSet<u64>>) -> usize {
    matches.values().map(BTreeSet::len).sum()
}

/// The matches an instance has in progress. Waiting rooms, countdowns, open arenas and
/// practice against nobody are not worth waiting for.
fn matches_of(inst: &Instance) -> Matches {
    use game_bedwars::state::{BedWarsGame, BwMatchState};
    use game_bridge::{BridgeGame, BridgeMatchState};
    use game_buildbattle::{BbMatchState, BuildBattleGame};
    use game_pvp::duel::{FightState, PvpArenaState};
    use game_skywars::{SkyWarsGame, SwMatchState};
    use game_tntrun::{TntMatchState, TntRunGame};
    if let Some(g) = inst.resource::<BedWarsGame>() {
        Matches::One(matches!(g.state, BwMatchState::Playing | BwMatchState::Ending))
    } else if let Some(g) = inst.resource::<SkyWarsGame>() {
        Matches::One(matches!(g.state, SwMatchState::Playing | SwMatchState::Ending))
    } else if let Some(g) = inst.resource::<BridgeGame>() {
        Matches::One(matches!(
            g.state,
            BridgeMatchState::Playing | BridgeMatchState::Ending
        ))
    } else if let Some(g) = inst.resource::<BuildBattleGame>() {
        Matches::One(!matches!(g.state, BbMatchState::Waiting | BbMatchState::Starting))
    } else if let Some(g) = inst.resource::<TntRunGame>() {
        Matches::One(!matches!(
            g.state,
            TntMatchState::Waiting | TntMatchState::Starting
        ))
    } else if let Some(g) = inst.resource::<PvpArenaState>() {
        let duels = g
            .fights
            .values()
            .filter(|f| !f.practice && f.state != FightState::Ended)
            .map(|f| f.id * 2);
        let battles = g
            .party_battles
            .values()
            .filter(|b| b.state != FightState::Ended)
            .map(|b| b.id * 2 + 1);
        Matches::Many(duels.chain(battles).collect())
    } else {
        Matches::One(false)
    }
}

enum Matches {
    One(bool),
    Many(BTreeSet<u64>),
}

/// Reports every instance to the [`MatchBoard`] and delivers its announcements.
pub fn install(r: &mut Registry) {
    r.hooks.tick.add(Priority::Monitor, false, |inst, ev| {
        if !ev.tick.is_multiple_of(REPORT_TICKS) {
            return;
        }
        let Some(board) = inst.service::<MatchBoard>() else {
            return;
        };
        let matches = matches_of(inst);
        let players = inst.players();
        let (number, message) = board.announcement.lock().clone();
        let news = {
            let mut instances = board.instances.lock();
            let report = instances.entry(inst.name().to_owned()).or_insert_with(|| Report {
                matches: BTreeSet::new(),
                generation: 0,
                players: 0,
                announced: 0,
                at: Instant::now(),
            });
            report.matches = match matches {
                Matches::Many(ids) => ids,
                Matches::One(false) => BTreeSet::new(),
                Matches::One(true) => {
                    if report.matches.is_empty() {
                        report.generation += 1;
                    }
                    BTreeSet::from([report.generation])
                }
            };
            report.players = players.len();
            report.at = Instant::now();
            std::mem::replace(&mut report.announced, number) != number
        };
        if news && let Some(message) = message {
            for p in players {
                inst.send_message(p, &message);
            }
        }
    });
}

/// Operator settings.
#[derive(Clone, Copy, Debug)]
pub struct OpsConfig {
    /// How long a stop waits for running matches.
    pub drain_grace: Duration,
    /// Interval of the metrics log line; zero turns it off.
    pub metrics_every: Duration,
    /// Read commands from standard input.
    pub console: bool,
}

impl Default for OpsConfig {
    fn default() -> Self {
        Self {
            drain_grace: Duration::from_secs(600),
            metrics_every: Duration::from_secs(60),
            console: true,
        }
    }
}

const KICK: &str = "서버 점검으로 연결을 종료합니다. 잠시 후 다시 접속해 주세요.";
/// Bounds for the steps after the grace time: a peer or database that hangs must not keep
/// the process alive.
const KICK_WITHIN: Duration = Duration::from_secs(10);
const FLUSH_WITHIN: Duration = Duration::from_secs(15);

/// Serves until an operator stops the server, then drains, kicks and flushes.
pub async fn operate(mut server: RunningServer, ops: OpsConfig) -> std::io::Result<()> {
    spawn_signals(server.control.clone());
    let lines = if ops.console {
        stdin_lines()
    } else {
        mpsc::unbounded_channel().1
    };
    let listener = server.listener.take().expect("the listener runs");
    let until_stop = async {
        tokio::select! {
            // Fails only when the network front cannot start.
            r = listener => return r.map_err(std::io::Error::other)?,
            _ = server.control.stop_requested(StopRequest::Graceful) => {}
        }
        stop(&server, ops.drain_grace).await;
        Ok(())
    };
    // The console stays usable while the server drains (`status`, `stop now`).
    tokio::select! {
        r = until_stop => r,
        _ = console(&server, lines) => unreachable!("endless"),
        _ = metrics_log(&server.sim, ops.metrics_every) => unreachable!("endless"),
    }
}

/// The stop sequence. Every step is bounded, so it always returns.
pub async fn stop(server: &RunningServer, grace: Duration) {
    let control = &server.control;
    let sim = &server.sim;
    begin_drain(server, true);
    if sim.online() > 0 {
        tracing::info!("draining: waiting up to {grace:?} for running matches");
        tokio::select! {
            left = wait_for_matches(server, grace) => match left {
                0 => tracing::info!("no match is running any more"),
                n => tracing::warn!("grace time is over; ending {n} running matches"),
            },
            _ = control.stop_requested(StopRequest::Now) => tracing::warn!("stopping now"),
        }
    }
    // Leaving runs the same handling as a disconnect, whose database writes the flush covers.
    let online = sim.online();
    let reason = mc_nbt::Tag::String(KICK.into());
    if !sim.disconnect_all(reason, KICK_WITHIN).await {
        tracing::warn!("some players or instances did not finish within {KICK_WITHIN:?}");
    }
    tracing::info!("disconnected {online} players");
    control.mark_stopped();
    sim.shutdown();
    if let Some(db) = sim.services.get::<DbHandle>() {
        match flush_writer(&db, FLUSH_WITHIN).await {
            Some(how) => tracing::info!("database writes flushed ({how:?})"),
            None => tracing::error!("database writes were not confirmed within {FLUSH_WITHIN:?}"),
        }
    }
    tracing::info!("server stopped");
}

/// Refuses new logins and tells the players, once.
fn begin_drain(server: &RunningServer, stopping: bool) {
    let first = !server.control.is_draining();
    server.control.begin_drain();
    if let Some(board) = server.sim.services.get::<MatchBoard>()
        && (first || stopping)
    {
        let text = if stopping {
            "곧 서버 점검이 시작됩니다. 진행 중인 경기가 끝나면 서버가 종료됩니다."
        } else {
            "서버 점검을 준비하고 있습니다. 지금 나가면 점검이 끝날 때까지 다시 접속할 수 없습니다."
        };
        board.announce(Component::text(text).color(Named::Yellow));
    }
}

/// Waits for the matches that are running now (later ones are not waited for, or a busy
/// server would never stop). Returns how many are left after `grace`.
async fn wait_for_matches(server: &RunningServer, grace: Duration) -> usize {
    let Some(board) = server.sim.services.get::<MatchBoard>() else {
        return 0;
    };
    let deadline = tokio::time::Instant::now() + grace;
    // One report interval, so that the list is current and the announcement is out.
    tokio::time::sleep((Duration::from_millis(50) * (REPORT_TICKS as u32 + 2)).min(grace)).await;
    let mut waiting = board.running();
    loop {
        let now = board.running();
        waiting.retain(|name, ids| {
            ids.retain(|id| now.get(name).is_some_and(|n| n.contains(id)));
            !ids.is_empty()
        });
        let left = count(&waiting);
        if left == 0 || server.sim.online() == 0 {
            return 0;
        }
        if tokio::time::Instant::now() >= deadline {
            return left;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}

/// Makes every queued write durable and stops the writer: in the database, or during an outage in
/// the spool file, from which the next start replays it. `None` = not confirmed in time.
pub async fn flush_writer(db: &DbHandle, within: Duration) -> Option<Durability> {
    match tokio::time::timeout(within, db.close()).await {
        Ok(Ok(how)) => Some(how),
        Ok(Err(error)) => {
            tracing::error!("database writes were not saved: {error}");
            None
        }
        Err(_) => None,
    }
}

/// Turns Ctrl+C, SIGTERM and their Windows counterparts into stop requests.
fn spawn_signals(control: Arc<ServerControl>) {
    #[cfg(windows)]
    let closing = control.clone();
    let on_signal = move |name: &str| {
        if control.interrupt() {
            tracing::info!("{name} received; stopping (again: without waiting for matches)");
        } else {
            tracing::warn!("{name} received while stopping; exiting at once");
            std::process::exit(1);
        }
    };
    macro_rules! watch {
        ($name:literal, $signal:expr, $on_signal:expr) => {
            match $signal {
                Ok(mut s) => {
                    let on_signal = $on_signal.clone();
                    tokio::spawn(async move {
                        while s.recv().await.is_some() {
                            on_signal($name);
                        }
                    });
                }
                Err(e) => tracing::warn!("cannot handle {}: {e}", $name),
            }
        };
    }
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        watch!("SIGINT", signal(SignalKind::interrupt()), on_signal);
        watch!("SIGTERM", signal(SignalKind::terminate()), on_signal);
    }
    #[cfg(windows)]
    {
        use tokio::signal::windows;
        watch!("Ctrl+C", windows::ctrl_c(), on_signal);
        watch!("Ctrl+Break", windows::ctrl_break(), on_signal);
        // Windows ends the process a few seconds after these: no time for matches.
        let on_close = move |name: &str| {
            tracing::info!("{name}; stopping without waiting for matches");
            closing.request_stop(StopRequest::Now);
        };
        watch!("console closed", windows::ctrl_close(), on_close);
        watch!("system shutdown", windows::ctrl_shutdown(), on_close);
    }
}

async fn metrics_log(sim: &meteus_sim::Sim, every: Duration) {
    if every.is_zero() {
        return std::future::pending().await;
    }
    let mut window = MetricsWindow::default();
    window.line(0, sim.scheduler().stats_snapshot(), Instant::now());
    loop {
        tokio::time::sleep(every).await;
        let line = window.line(sim.online(), sim.scheduler().stats_snapshot(), Instant::now());
        tracing::info!("metrics {line}");
    }
}

/// One console command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConsoleCommand {
    Stop(StopRequest),
    Drain,
    Status,
    /// `/setrank` with the arguments `<name> <rank>`; the only way to name the first owner.
    SetRank(String),
    Help,
}

impl ConsoleCommand {
    /// `Ok(None)` for an empty line, `Err` with the line if it is no command.
    pub fn parse(line: &str) -> Result<Option<Self>, String> {
        let line = line.trim().trim_start_matches('/').to_ascii_lowercase();
        let words: Vec<&str> = line.split_whitespace().collect();
        Ok(Some(match words[..] {
            [] => return Ok(None),
            ["stop"] => Self::Stop(StopRequest::Graceful),
            ["stop", "now"] => Self::Stop(StopRequest::Now),
            ["drain"] => Self::Drain,
            ["status"] => Self::Status,
            ["setrank", ..] => Self::SetRank(words[1..].join(" ")),
            ["help" | "?"] => Self::Help,
            _ => return Err(line),
        }))
    }
}

const HELP: &str = "\
stop      새 접속을 막고, 진행 중인 경기가 끝나면(최대 --drain-grace초) 종료합니다
stop now  경기를 기다리지 않고 종료합니다
drain     새 접속만 막습니다. 종료하려면 stop을 입력하세요
status    상태, 접속자, 틱 지표, 진행 중인 경기를 보여 줍니다
setrank <플레이어> <랭크>  랭크를 지정합니다(오프라인 플레이어 포함)
help      이 도움말";

/// Lines of standard input. A thread of its own reads them: a blocking read cannot be
/// cancelled and must not hold up the exit. It ends quietly when the input is closed
/// (service managers, `< /dev/null`), and the server runs on.
fn stdin_lines() -> mpsc::UnboundedReceiver<String> {
    let (tx, rx) = mpsc::unbounded_channel();
    let spawned = std::thread::Builder::new().name("console".into()).spawn(move || {
        let mut input = std::io::stdin().lock();
        let mut line = Vec::new();
        loop {
            line.clear();
            match input.read_until(b'\n', &mut line) {
                Ok(0) => return,
                Ok(_) => {
                    if tx.send(String::from_utf8_lossy(&line).into_owned()).is_err() {
                        return;
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(e) => {
                    tracing::debug!("console input ended: {e}");
                    return;
                }
            }
        }
    });
    if let Err(e) = spawned {
        tracing::warn!("no console: {e}");
    }
    rx
}

/// Never returns; without console input it just waits.
async fn console(server: &RunningServer, mut lines: mpsc::UnboundedReceiver<String>) {
    while let Some(line) = lines.recv().await {
        let reply = match ConsoleCommand::parse(&line) {
            Ok(None) => continue,
            Ok(Some(command)) => execute(server, command),
            Err(line) => format!("알 수 없는 명령: {line} (help로 목록을 봅니다)"),
        };
        if reply.is_empty() {
            continue; // `setrank` answers by itself.
        }
        // Not `println!`, which panics when the output is closed.
        let mut out = std::io::stdout().lock();
        let _ = writeln!(out, "{reply}");
        let _ = out.flush();
    }
    std::future::pending().await
}

/// Runs a console command and returns its answer.
pub fn execute(server: &RunningServer, command: ConsoleCommand) -> String {
    match command {
        ConsoleCommand::Stop(how) => {
            server.control.request_stop(how);
            "종료를 시작합니다.".into()
        }
        ConsoleCommand::Drain => {
            begin_drain(server, false);
            "새 접속을 막았습니다. status로 남은 경기를 확인하고 stop으로 종료하세요.".into()
        }
        ConsoleCommand::Status => status(server),
        ConsoleCommand::SetRank(args) => {
            let Some(hub) = server.sim.services.get::<SharedHub>() else {
                return "이 구성에는 랭크 기능이 없습니다.".into();
            };
            // The answer may come later, after a database lookup.
            let reply = |line: Component| {
                let _ = writeln!(std::io::stdout(), "{}", line.plain());
            };
            rank_command::run(&hub, &RankActor::Console(Arc::new(reply)), &args);
            String::new()
        }
        ConsoleCommand::Help => HELP.into(),
    }
}

fn status(server: &RunningServer) -> String {
    let sim = &server.sim;
    let mut out = format!(
        "phase={:?} {}",
        server.control.phase(),
        metrics_summary(sim.online(), &sim.scheduler().stats_snapshot())
    );
    if let Some(board) = sim.services.get::<MatchBoard>() {
        let running = board.running();
        out += &format!(" matches={}", count(&running));
        for (name, report) in board.instances.lock().iter() {
            let matches = running.get(name).map_or(0, BTreeSet::len);
            if report.at.elapsed() >= REPORT_STALE {
                out += &format!("\n  {name}: 응답 없음");
            } else if report.players > 0 || matches > 0 {
                out += &format!("\n  {name}: {}명, 경기 {matches}개", report.players);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interrupts_escalate_and_requests_never_soften() {
        let control = ServerControl::new();
        let later = || std::thread::sleep(SAME_INTERRUPT);
        assert!(control.interrupt());
        assert!(control.interrupt(), "a doubled signal counts once");
        assert_eq!(*control.stop.borrow(), StopRequest::Graceful);
        later();
        assert!(control.interrupt());
        later();
        control.request_stop(StopRequest::Graceful);
        assert_eq!(*control.stop.borrow(), StopRequest::Now);
        assert!(!control.interrupt(), "the third one exits the process");
    }

    #[test]
    fn console_lines_parse() {
        use ConsoleCommand as C;
        assert_eq!(C::parse("  \r\n"), Ok(None));
        assert_eq!(C::parse("STOP\n"), Ok(Some(C::Stop(StopRequest::Graceful))));
        assert_eq!(C::parse("/stop  now"), Ok(Some(C::Stop(StopRequest::Now))));
        assert_eq!(C::parse("drain"), Ok(Some(C::Drain)));
        assert_eq!(C::parse("status"), Ok(Some(C::Status)));
        assert_eq!(C::parse("help"), Ok(Some(C::Help)));
        assert_eq!(
            C::parse("setrank  Alex owner"),
            Ok(Some(C::SetRank("alex owner".into())))
        );
        assert!(C::parse("stop later").is_err());
        assert!(C::parse("\u{fffd}\u{0}").is_err());
    }

    #[test]
    fn metrics_window_measures_the_interval() {
        let snap = |ticks, total_us| InstanceStatsSnapshot {
            id: meteus_runtime::InstanceId(1),
            total_us,
            ticks,
            avg_us: total_us / ticks,
            worst_us: 9_000,
            drains: 0,
        };
        let t = Instant::now();
        let mut w = MetricsWindow::default();
        assert!(!w.line(0, vec![snap(1000, 1_000_000)], t).contains("window"));
        let line = w.line(3, vec![snap(1100, 1_500_000)], t + Duration::from_secs(10));
        assert!(line.starts_with("online=3 instances=1"), "{line}");
        assert!(
            line.ends_with("window=10s min_tps=10.00 window_max_avg_mspt=5.000"),
            "{line}"
        );
    }

    #[test]
    fn drain_phase_only_moves_forward() {
        let control = ServerControl::new();
        assert_eq!(control.phase(), DrainPhase::Open);
        assert!(!control.is_draining());

        control.begin_drain();
        control.begin_drain();
        assert_eq!(control.phase(), DrainPhase::Draining);
        assert!(control.is_draining());

        control.mark_stopped();
        assert_eq!(control.phase(), DrainPhase::Stopped);

        // A second drain request must not reopen a stopped server.
        control.begin_drain();
        assert_eq!(control.phase(), DrainPhase::Stopped);
        assert!(control.is_draining());

        // Stopping directly from `Open` skips `Draining` and still ends `Stopped`.
        let direct = ServerControl::new();
        direct.mark_stopped();
        direct.begin_drain();
        assert_eq!(direct.phase(), DrainPhase::Stopped);
        assert!(direct.is_draining());
    }
}
