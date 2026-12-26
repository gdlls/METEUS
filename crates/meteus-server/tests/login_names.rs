//! Login username validation follows vanilla `StringUtil.isValidPlayerName`.

mod common;

use mc_proto::ProtocolVersion;
use meteus_server::ServerConfig;
use meteus_testkit::Client;
use std::net::{SocketAddr, TcpListener};
use std::path::PathBuf;
use std::time::Duration;

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn login_accepts_vanilla_printable_names_and_rejects_invalid_ones() {
    let addr: SocketAddr = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
    common::start(ServerConfig::dev(addr, data, false)).await;

    // Printable ASCII outside `[A-Za-z0-9_]` and up to 16 characters are valid in vanilla.
    for (name, version) in [
        ("Player.1", ProtocolVersion::LATEST),
        ("A-B", ProtocolVersion::V765),
        ("Sixteen_Chars_16", ProtocolVersion::LATEST),
    ] {
        let mut client = Client::join(addr, name, version)
            .await
            .unwrap_or_else(|e| panic!("vanilla-valid name {name:?} was refused: {e}"));
        client.collect(Duration::from_millis(200)).await.unwrap();
    }

    // Spaces, control characters, and non-ASCII characters are rejected.
    for name in ["Bad Name", "Bad\tName", "플레이어"] {
        assert!(
            Client::join(addr, name, ProtocolVersion::LATEST).await.is_err(),
            "invalid name {name:?} was accepted"
        );
    }
}
