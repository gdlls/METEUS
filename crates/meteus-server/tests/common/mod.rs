//! Shared readiness gate; gameplay assertion deadlines belong to each scenario.
use meteus_server::ServerConfig;
use std::{net::SocketAddr, time::Duration};

pub async fn start(config: ServerConfig) -> SocketAddr {
    let addr = config.net.bind;
    let mut server = tokio::spawn(meteus_server::run(config));
    let ready = async {
        loop {
            if tokio::net::TcpStream::connect(addr).await.is_ok() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    };
    tokio::select! {
        result = &mut server => panic!("test server {addr} exited before readiness: {result:?}"),
        result = tokio::time::timeout(Duration::from_secs(60), ready) => {
            result.unwrap_or_else(|_| panic!("test server {addr} did not become ready within 60 seconds"));
        }
    }
    addr
}
