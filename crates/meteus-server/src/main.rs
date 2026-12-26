//! `meteus [--bind ADDR] [--offline] [--data DIR] [--profile dev|lobby|full] [--guard enforce|log|off]
//!  [--drain-grace SECS] [--metrics-interval SECS] [--no-console]`
//! `meteus content check [--content DIR]`

use meteus_guard::GuardMode;
use meteus_server::bundle;
use meteus_server::content_check::validate_content;
use meteus_server::ops::{OpsConfig, operate};
use meteus_server::{ServerConfig, start_embedded};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::time::Duration;

static EMBEDDED_ASSETS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/meteus_assets.mpak.zst"));

fn exe_dir() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
}

fn cli_error(message: impl std::fmt::Display) -> ! {
    eprintln!("ERROR: {message}");
    std::process::exit(1);
}

fn main() -> std::io::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();

    let cwd = std::env::current_dir()?;
    let exe_dir = exe_dir();

    let mut raw: Vec<String> = std::env::args().skip(1).collect();
    if raw.first().map(String::as_str) == Some("content") && raw.get(1).map(String::as_str) == Some("check") {
        let mut explicit_content: Option<PathBuf> = None;
        let mut idx = 2;
        while idx < raw.len() {
            match raw[idx].as_str() {
                "--content" => {
                    let Some(dir) = raw.get(idx + 1) else {
                        cli_error("--content DIR");
                    };
                    explicit_content = Some(PathBuf::from(dir));
                    idx += 2;
                }
                other => cli_error(format!("unknown content check argument {other}")),
            }
        }
        let content = if let Some(dir) = explicit_content {
            dir
        } else if Path::new("content").is_dir() {
            PathBuf::from("content")
        } else {
            let (_, content_dir) = bundle::ensure_runtime_assets(EMBEDDED_ASSETS, &cwd, exe_dir.as_deref())?;
            content_dir
        };
        let report = validate_content(&content);
        if report.errors.is_empty() {
            println!(
                "content check OK: {} files checked ({} Slime maps)",
                report.checked_files, report.maps_checked
            );
            return Ok(());
        }
        for e in &report.errors {
            eprintln!("ERROR: {e}");
        }
        std::process::exit(1);
    }

    let mut bind: SocketAddr = "0.0.0.0:25565".parse().unwrap();
    let mut online = true;
    let mut explicit_data: Option<PathBuf> = None;
    let mut profile = "dev".to_owned();
    let mut guard_mode = Some(GuardMode::Enforce);
    let mut ops = OpsConfig::default();
    let mut args = raw.drain(..);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--bind" => {
                let Some(value) = args.next() else {
                    cli_error("--bind ADDR");
                };
                let Ok(addr) = value.parse() else {
                    cli_error(format!("invalid --bind address: {value}"));
                };
                bind = addr;
            }
            "--offline" => online = false,
            "--data" => {
                let Some(dir) = args.next() else {
                    cli_error("--data DIR");
                };
                explicit_data = Some(PathBuf::from(dir));
            }
            "--profile" => {
                let Some(value) = args.next() else {
                    cli_error("--profile dev|lobby|full");
                };
                match value.as_str() {
                    "dev" | "lobby" | "full" => profile = value,
                    other => cli_error(format!("unknown --profile {other}")),
                }
            }
            "--guard" => {
                let Some(value) = args.next() else {
                    cli_error("--guard enforce|log|off");
                };
                match value.as_str() {
                    "enforce" => guard_mode = Some(GuardMode::Enforce),
                    "log" => guard_mode = Some(GuardMode::LogOnly),
                    "off" => guard_mode = None,
                    other => cli_error(format!("unknown --guard mode {other}")),
                }
            }
            "--drain-grace" | "--metrics-interval" => {
                let Some(value) = args.next() else {
                    cli_error(format!("{a} SECS"));
                };
                // A year is as good as forever and cannot overflow a deadline.
                let Some(secs) = value.parse().ok().filter(|s: &u64| *s <= 31_536_000) else {
                    cli_error(format!("invalid {a} seconds: {value}"));
                };
                let time = Duration::from_secs(secs);
                if a == "--drain-grace" {
                    ops.drain_grace = time;
                } else {
                    ops.metrics_every = time;
                }
            }
            "--no-console" => ops.console = false,
            "--help" | "-h" => {
                println!(
                    "usage: meteus [--bind ADDR] [--offline] [--data DIR] [--profile dev|lobby|full]\n\
                     \x20             [--guard enforce|log|off] [--drain-grace SECS] [--metrics-interval SECS]\n\
                     \x20             [--no-console]\n       meteus content check [--content DIR]"
                );
                return Ok(());
            }
            other => cli_error(format!("unknown argument {other}")),
        }
    }

    let data = if let Some(d) = explicit_data {
        d
    } else {
        let (data_dir, content_dir) =
            bundle::ensure_runtime_assets(EMBEDDED_ASSETS, &cwd, exe_dir.as_deref())?;
        if std::env::var_os("METEUS_CONTENT").is_none() {
            // SAFETY: called at startup before creating the Tokio runtime or spawning any threads.
            unsafe { std::env::set_var("METEUS_CONTENT", &content_dir) };
        }
        data_dir
    };

    let mut cfg = match profile.as_str() {
        "dev" => ServerConfig::dev(bind, data, online),
        "lobby" => ServerConfig::lobby(bind, data, online),
        "full" => ServerConfig::full(bind, data, online),
        other => cli_error(format!("unknown --profile {other}")),
    };
    match guard_mode {
        Some(mode) => cfg = cfg.with_guard(mode),
        None => cfg = cfg.without_guard(),
    }
    cfg.db = meteus_server::db_config_from_env();
    cfg.skins = Some(meteus_server::skins::SkinConfig::default());

    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    let result = rt.block_on(async { operate(start_embedded(cfg).await?, ops).await });
    // Peers that are still connecting must not hold up the exit.
    rt.shutdown_timeout(Duration::from_secs(1));
    result
}
