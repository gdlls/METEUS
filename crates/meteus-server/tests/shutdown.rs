//! D112: drain, stop, signals, console and the database flush at exit.

use mc_proto::ProtocolVersion;
use mc_proto::packets::play::{PlayDisconnect, SystemChat};
use meteus_server::ops::{ConsoleCommand, OpsConfig, StopRequest, execute, flush_writer, operate};
use meteus_server::{RunningServer, ServerConfig, start_embedded};
use meteus_sim::commands::ROOT;
use meteus_sim::hooks::{CommandFn, Registry, Setup};
use meteus_testkit::Client;
use platform_db::{Db, DbConfig, DbHandle, Value};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const T: Duration = Duration::from_secs(8);

fn data_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data")
}

fn config() -> ServerConfig {
    ServerConfig::dev("127.0.0.1:0".parse().unwrap(), data_dir(), false)
}

/// A development lobby holding a TNT Run game whose state `play` and `finish` set.
fn referee(reg: &mut Registry) {
    use game_tntrun::{TntMatchState, TntRunGame};
    meteus_sim::dev::install(reg);
    let play = reg.commands.literal(ROOT, "play");
    reg.commands.executes(
        play,
        CommandFn(|inst, _, _| inst.resource_mut::<TntRunGame>().unwrap().state = TntMatchState::Playing),
    );
    let finish = reg.commands.literal(ROOT, "finish");
    reg.commands.executes(
        finish,
        CommandFn(|inst, _, _| inst.resource_mut::<TntRunGame>().unwrap().state = TntMatchState::Waiting),
    );
}

async fn start_match() -> (RunningServer, Client) {
    let mut cfg = config();
    let setup = Setup {
        install: referee,
        init: game_tntrun::setup().init,
        ..Setup::dev()
    };
    cfg.instances = vec![("lobby-1".into(), setup)];
    let server = start_embedded(cfg).await.unwrap();
    let mut a = Client::join(server.addr, "Fighter", ProtocolVersion::LATEST)
        .await
        .unwrap();
    a.command("play").await.unwrap();
    a.collect(Duration::from_millis(700)).await.unwrap();
    (server, a)
}

fn ops(grace: Duration) -> OpsConfig {
    OpsConfig {
        drain_grace: grace,
        metrics_every: Duration::from_millis(200),
        console: false,
    }
}

async fn expect_kick(a: &mut Client) {
    let PlayDisconnect(reason) = a.expect(T).await.unwrap();
    assert!(format!("{reason:?}").contains("점검"), "{reason:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn stop_waits_for_the_match_then_kicks_and_returns() {
    let (server, mut a) = start_match().await;
    let (addr, control) = (server.addr, server.control.clone());
    let run = tokio::spawn(operate(server, ops(Duration::from_secs(60))));
    control.request_stop(StopRequest::Graceful);
    let news = a.expect::<SystemChat>(T).await.unwrap().content.to_string();
    assert!(news.contains("점검"), "{news}");
    assert!(
        Client::join(addr, "Late", ProtocolVersion::LATEST).await.is_err(),
        "new logins are refused while draining"
    );
    a.collect(Duration::from_secs(1))
        .await
        .expect("the match goes on");
    assert!(!run.is_finished());

    a.command("finish").await.unwrap();
    expect_kick(&mut a).await;
    tokio::time::timeout(T, run).await.unwrap().unwrap().unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn grace_time_and_a_second_request_end_the_wait() {
    let (server, mut a) = start_match().await;
    let control = server.control.clone();
    let run = tokio::spawn(operate(server, ops(Duration::from_secs(2))));
    let t = Instant::now();
    control.request_stop(StopRequest::Graceful);
    expect_kick(&mut a).await;
    assert!(t.elapsed() >= Duration::from_secs(2), "{:?}", t.elapsed());
    tokio::time::timeout(T, run).await.unwrap().unwrap().unwrap();

    let (server, mut a) = start_match().await;
    let control = server.control.clone();
    let run = tokio::spawn(operate(server, ops(Duration::from_secs(600))));
    assert!(control.interrupt());
    a.collect(Duration::from_secs(1)).await.expect("still waiting");
    assert!(control.interrupt());
    expect_kick(&mut a).await;
    tokio::time::timeout(T, run).await.unwrap().unwrap().unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn console_status_and_drain() {
    let (server, mut a) = start_match().await;
    let status = execute(&server, ConsoleCommand::Status);
    assert!(status.starts_with("phase=Open online=1"), "{status}");
    assert!(
        status.contains("matches=1") && status.contains("lobby-1: 1명, 경기 1개"),
        "{status}"
    );
    execute(&server, ConsoleCommand::Drain);
    assert!(
        Client::join(server.addr, "Late", ProtocolVersion::LATEST)
            .await
            .is_err()
    );
    a.collect(Duration::from_millis(500))
        .await
        .expect("nobody is kicked");
    assert!(execute(&server, ConsoleCommand::Status).starts_with("phase=Draining"));
    server.sim.shutdown();
}

fn test_db(schema: &str) -> Option<DbConfig> {
    let spec = std::env::var("METEUS_TEST_DB").ok()?;
    let parts: Vec<&str> = spec.split(':').collect();
    Some(DbConfig {
        host: parts[0].into(),
        port: parts[1].parse().unwrap(),
        user: parts[2].into(),
        password: std::env::var("METEUS_TEST_DB_PASSWORD").unwrap_or_default(),
        dbname: parts[3].into(),
        schema: format!("{schema}_{}", std::process::id()),
    })
}

/// Needs `METEUS_TEST_DB`, like the tests of `platform-db`.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_database_writer_is_flushed() {
    let Some(db_cfg) = test_db("ops_flush") else {
        return;
    };
    let spool = std::env::temp_dir().join(format!("meteus-ops-spool-{}.jsonl", std::process::id()));
    let _ = std::fs::remove_file(&spool);
    let mut check = Db::connect(&db_cfg).await.unwrap();
    platform_db::migrate(&mut check, platform_db::MIGRATIONS)
        .await
        .unwrap();
    check
        .client()
        .batch_execute("CREATE TABLE flushed (n int)")
        .await
        .unwrap();
    let handle = DbHandle::new(
        Db::connect(&db_cfg).await.unwrap(),
        platform_db::start_writer(db_cfg.clone(), spool.clone()),
    );
    for n in 0..3000 {
        handle
            .writer()
            .write("INSERT INTO flushed VALUES ($1)", vec![Value::Int(n)]);
    }
    let how = flush_writer(&handle, Duration::from_secs(20)).await;
    assert_eq!(how, Some(platform_db::Durability::Database));
    let row = check.client().query_one("SELECT count(*) FROM flushed", &[]);
    assert_eq!(row.await.unwrap().get::<_, i64>(0), 3000);

    // A writer whose database is down has flushed once everything is in the spool.
    let down = DbConfig {
        port: 1,
        ..db_cfg.clone()
    };
    let handle = DbHandle::new(
        Db::connect(&db_cfg).await.unwrap(),
        platform_db::start_writer(down, spool.clone()),
    );
    handle.writer().write("SELECT 42", Vec::new());
    let how = flush_writer(&handle, Duration::from_secs(10)).await;
    assert_eq!(how, Some(platform_db::Durability::Spooled));
    assert!(std::fs::read_to_string(&spool).unwrap().contains("SELECT 42"));
    let _ = std::fs::remove_file(&spool);

    let drop = format!("DROP SCHEMA \"{}\" CASCADE", db_cfg.schema);
    check.client().batch_execute(&drop).await.unwrap();
}

#[cfg(unix)]
mod process {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::process::{Child, Command, Stdio};
    use std::sync::{Arc, Mutex};

    struct Server {
        child: Child,
        addr: SocketAddr,
        out: Arc<Mutex<String>>,
        readers: Vec<std::thread::JoinHandle<()>>,
    }

    /// Starts the executable on a port of its own choice, which its log tells.
    fn spawn(stdin: Stdio) -> Server {
        let mut child = Command::new(env!("CARGO_BIN_EXE_meteus"))
            .env("METEUS_SKINS", "off")
            .args(["--offline", "--drain-grace", "5", "--metrics-interval", "1"])
            .args(["--bind", "127.0.0.1:0", "--data"])
            .arg(data_dir())
            .env("RUST_LOG", "info")
            .env("METEUS_CONTENT", data_dir().join("../content"))
            .stdin(stdin)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let out = Arc::new(Mutex::new(String::new()));
        let pipes: [Box<dyn Read + Send>; 2] = [
            Box::new(child.stdout.take().unwrap()),
            Box::new(child.stderr.take().unwrap()),
        ];
        let readers = pipes
            .into_iter()
            .map(|pipe| {
                let out = out.clone();
                std::thread::spawn(move || {
                    for line in BufReader::new(pipe).lines().map_while(Result::ok) {
                        let mut out = out.lock().unwrap();
                        out.push_str(&line);
                        out.push('\n');
                    }
                })
            })
            .collect();
        let deadline = Instant::now() + Duration::from_secs(60);
        let addr = loop {
            let text = out.lock().unwrap().clone();
            if let Some((_, rest)) = text.split_once("listening on ") {
                break rest.split_whitespace().next().unwrap().parse().unwrap();
            }
            let exited = child.try_wait().unwrap();
            assert!(
                exited.is_none() && Instant::now() < deadline,
                "{exited:?}: {text}"
            );
            std::thread::sleep(Duration::from_millis(20));
        };
        Server {
            child,
            addr,
            out,
            readers,
        }
    }

    impl Server {
        async fn join(&mut self) -> Client {
            match Client::join(self.addr, "Console", ProtocolVersion::LATEST).await {
                Ok(client) => client,
                Err(e) => panic!(
                    "{e}; server {:?}: {}",
                    self.child.try_wait(),
                    self.out.lock().unwrap()
                ),
            }
        }

        /// Waits for the exit; returns its code and everything printed.
        fn finish(mut self) -> (Option<i32>, String) {
            let deadline = Instant::now() + Duration::from_secs(30);
            let status = loop {
                if let Some(status) = self.child.try_wait().unwrap() {
                    break status;
                }
                if Instant::now() > deadline {
                    let _ = self.child.kill();
                    panic!("the server did not exit: {}", self.out.lock().unwrap());
                }
                std::thread::sleep(Duration::from_millis(50));
            };
            for reader in self.readers {
                reader.join().unwrap();
            }
            (status.code(), self.out.lock().unwrap().clone())
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn sigterm_with_closed_stdin_exits_cleanly() {
        for signal in ["-TERM", "-INT"] {
            let mut server = spawn(Stdio::null());
            let mut a = server.join().await;
            a.collect(Duration::from_millis(1500))
                .await
                .expect("a closed stdin does not stop the server");
            let kill = Command::new("kill")
                .args([signal, &server.child.id().to_string()])
                .status();
            assert!(kill.unwrap().success());
            expect_kick(&mut a).await;
            let (code, out) = server.finish();
            assert_eq!(code, Some(0), "{out}");
            assert!(
                out.contains("metrics online=1") && out.contains("server stopped"),
                "{out}"
            );
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn piped_console_commands_work() {
        let mut server = spawn(Stdio::piped());
        let _a = server.join().await;
        let mut stdin = server.child.stdin.take().unwrap();
        stdin.write_all(b"\nhelp\nbogus \xff\nstatus\nstop\n").unwrap();
        drop(stdin);
        let (code, out) = server.finish();
        assert_eq!(code, Some(0), "{out}");
        for part in ["도움말", "알 수 없는 명령", "phase=Open", "server stopped"] {
            assert!(out.contains(part), "{part} missing in {out}");
        }
    }
}
