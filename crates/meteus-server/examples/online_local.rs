//! The full server in online mode against a session server of one's own, for clients that are not
//! ours (`tools/e2e`): `online_local <bind> <session server url>`.
use meteus_server::{ServerConfig, start_embedded};

fn main() -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [bind, sessions] = args.as_slice() else {
        eprintln!("usage: online_local <bind> <http://…/session/minecraft/hasJoined>");
        std::process::exit(1);
    };
    let bind = bind.parse().map_err(std::io::Error::other)?;
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut cfg = ServerConfig::full(bind, root.join("data"), true);
    cfg.net.session_server = sessions.clone();
    cfg.db = meteus_server::db_config_from_env();
    let runtime = tokio::runtime::Runtime::new()?;
    runtime.block_on(async {
        let _server = start_embedded(cfg).await?;
        tokio::signal::ctrl_c().await
    })
}
