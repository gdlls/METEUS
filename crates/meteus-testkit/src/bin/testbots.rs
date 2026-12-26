//! `testbots [--addr ADDR] [--count N] [COMMAND ...]`
//! Joins N idle players to an offline-mode server so one person can start matches, and runs each
//! line typed into the console as a command of every bot. For feature tests only.

use mc_proto::ProtocolVersion;
use mc_proto::ids::PacketKind;
use mc_proto::packets::combat::ClientCommand;
use meteus_testkit::Client;
use std::io::BufRead;
use std::net::SocketAddr;
use std::time::Duration;
use tokio::sync::broadcast;

/// Bots move apart in time: joining and typing at once would trip the server's command limits.
const STAGGER: Duration = Duration::from_millis(250);

async fn bot(addr: SocketAddr, name: String, first: Vec<String>, mut lines: broadcast::Receiver<String>) {
    let mut client = match Client::join(addr, &name, ProtocolVersion::LATEST).await {
        Ok(client) => client,
        Err(e) => return println!("{name}: could not join: {e}"),
    };
    println!("{name}: joined");
    let mut first = first.into_iter();
    let mut next = tokio::time::interval(Duration::from_secs(1));
    next.tick().await;
    loop {
        // `recv` is not cancel safe, so commands wait until the next packet has been read.
        match client.recv().await {
            Ok((PacketKind::PlayClientboundPlayerCombatKill, _)) => {
                let _ = client.send(&ClientCommand(0)).await;
            }
            Ok(_) => {}
            Err(e) => return println!("{name}: left: {e}"),
        }
        let due = std::future::poll_fn(|cx| std::task::Poll::Ready(next.poll_tick(cx).is_ready())).await;
        let command = lines
            .try_recv()
            .ok()
            .or_else(|| due.then(|| first.next()).flatten());
        if let Some(command) = command
            && let Err(e) = client.command(&command).await
        {
            return println!("{name}: left: {e}");
        }
    }
}

fn usage() -> ! {
    eprintln!("usage: testbots [--addr 127.0.0.1:25565] [--count 1..50] [\"command\" ...]");
    std::process::exit(1);
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let mut addr: SocketAddr = "127.0.0.1:25565".parse().expect("address");
    let mut count = 3;
    let mut first = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--addr" => {
                addr = args
                    .next()
                    .and_then(|a| a.parse().ok())
                    .unwrap_or_else(|| usage())
            }
            "--count" => {
                count = args
                    .next()
                    .and_then(|n| n.parse().ok())
                    .filter(|n| (1..=50).contains(n))
                    .unwrap_or_else(|| usage());
            }
            flag if flag.starts_with("--") => usage(),
            command => first.push(command.trim_start_matches('/').to_owned()),
        }
    }
    let (lines, _) = broadcast::channel(64);
    let typed = lines.clone();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            let line = line.trim().trim_start_matches('/');
            if line == "quit" {
                std::process::exit(0);
            }
            if !line.is_empty() {
                let _ = typed.send(line.to_owned());
            }
        }
    });
    let mut bots = Vec::new();
    for n in 1..=count {
        bots.push(tokio::spawn(bot(
            addr,
            format!("TestBot{n}"),
            first.clone(),
            lines.subscribe(),
        )));
        tokio::time::sleep(STAGGER).await;
    }
    for bot in bots {
        let _ = bot.await;
    }
}
