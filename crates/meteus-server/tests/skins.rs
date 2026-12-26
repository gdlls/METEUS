//! Looking up NPC skins against a local stand-in for Mojang's services.

use meteus_net::skins::SkinApi;
use meteus_server::skins::{SkinConfig, start};
use platform_ui::skins::Skins;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// How often each path was asked for.
type Hits = Arc<Mutex<HashMap<String, usize>>>;

/// Answers `GET path` with whatever `answer(path, times asked before)` returns: the status line,
/// extra headers and the body.
async fn service(answer: fn(&str, usize) -> (&'static str, &'static str, String)) -> (String, Hits) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let hits = Hits::default();
    let seen = hits.clone();
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let mut request = vec![0; 4096];
            let n = stream.read(&mut request).await.unwrap_or(0);
            let request = String::from_utf8_lossy(&request[..n]).into_owned();
            let path = request.split(' ').nth(1).unwrap_or("").to_owned();
            let before = {
                let mut seen = seen.lock().unwrap();
                let times = seen.entry(path.clone()).or_default();
                *times += 1;
                *times - 1
            };
            let (status, headers, body) = answer(&path, before);
            let answer = format!(
                "HTTP/1.1 {status}\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(answer.as_bytes()).await;
        }
    });
    (base, hits)
}

fn config(base: &str) -> SkinConfig {
    SkinConfig {
        api: SkinApi {
            lookup: vec![format!("{base}/first/"), format!("{base}/second/")],
            profile: format!("{base}/profile/"),
        },
        retry: Duration::from_secs(1),
        pause: Duration::from_millis(5),
        ..SkinConfig::default()
    }
}

fn data_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("meteus-skins-{label}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// `{"textures":{"SKIN":{"url":"http://textures.minecraft.net/texture/abc"}}}`
const TEXTURES: &str =
    "eyJ0ZXh0dXJlcyI6eyJTS0lOIjp7InVybCI6Imh0dHA6Ly90ZXh0dXJlcy5taW5lY3JhZnQubmV0L3RleHR1cmUvYWJjIn19fQ==";

const OK: &str = "200 OK";

fn mojang(path: &str, before: usize) -> (&'static str, &'static str, String) {
    let json = |body: String| (OK, "Content-Type: application/json\r\n", body);
    // One id per name, so that the profile requests can be told apart.
    let id = |name: &str| format!("{:032x}", name.bytes().map(u64::from).sum::<u64>());
    let profile = |value: &str| {
        json(format!(
            r#"{{"id":"x","properties":[{{"name":"textures","value":"{value}","signature":"signed"}}]}}"#
        ))
    };
    match path {
        // The first service is out of order for this one, the second knows it.
        "/first/uteus" => ("503 Service Unavailable", "", String::new()),
        "/second/uteus" | "/first/steve" => {
            json(format!(r#"{{"id":"{}"}}"#, id(path.rsplit('/').next().unwrap())))
        }
        "/first/venhit" | "/second/venhit" if before == 0 => {
            ("429 Too Many Requests", "Retry-After: 1\r\n", String::new())
        }
        "/first/venhit" | "/first/des_346" | "/first/noname_kr" => {
            json(format!(r#"{{"id":"{}"}}"#, id(&path[7..])))
        }
        "/first/terry_taner" | "/second/terry_taner" => (OK, "", "<html>not json".into()),
        p if p.starts_with("/profile/") && p.ends_with("?unsigned=false") => {
            let who = |name: &str| p[9..].starts_with(&id(name));
            if who("des_346") {
                profile("bm90IGpzb24=")
            } else if who("noname_kr") {
                json(r#"{"properties":[]}"#.into())
            } else {
                profile(TEXTURES)
            }
        }
        _ => ("404 Not Found", "", String::new()),
    }
}

async fn wait_for(what: &str, skins: &Skins, done: impl Fn(&Skins) -> bool) {
    for _ in 0..400 {
        if done(skins) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("{what} did not happen");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn skins_arrive_survive_a_restart_and_nothing_bad_is_shown() {
    let dir = data_dir("lookup");
    let (base, hits) = service(mojang).await;
    let count = |path: &str| hits.lock().unwrap().get(path).copied().unwrap_or(0);
    let built_in = Skins::default();
    let skins = start(Some(config(&base)), &dir);
    let version = skins.version();
    let has = |name: &'static str| move |s: &Skins| s.get(name).is_some_and(|skin| skin.value == TEXTURES);

    wait_for("the lookup of uteus", &skins, has("uteus")).await;
    assert_eq!(skins.get("uteus").unwrap().signature.as_deref(), Some("signed"));
    assert!(skins.version() > version, "NPCs on screen learn of it");
    // Told to wait, it waits and asks again.
    wait_for("the second try for venhit", &skins, has("venhit")).await;
    assert_eq!(count("/first/venhit"), 2);

    // A name nobody has, garbage and incomplete answers change nothing.
    wait_for("the lookup of W4PL", &skins, |_| count("/first/w4pl") == 1).await;
    wait_for("a retry of garbage", &skins, |_| count("/first/terry_taner") > 1).await;
    assert_eq!(skins.get("W4PL"), None);
    for name in ["terry_taner", "des_346", "noname_kr"] {
        assert_eq!(
            skins.get(name),
            built_in.get(name),
            "{name} keeps its built-in skin"
        );
    }

    // Offline mode: the skin of whoever has the player's name.
    skins.want("Steve");
    skins.want("Nobody");
    wait_for("the lookup of a player", &skins, has("steve")).await;
    wait_for("the lookup of nobody", &skins, |_| count("/first/nobody") == 1).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    drop(skins);

    // The next start has them without any network, and asks for nothing it knows.
    let (dead, asked) = service(|_, _| ("500 Internal Server Error", "", String::new())).await;
    let skins = start(Some(config(&dead)), &dir);
    for name in ["uteus", "venhit", "steve"] {
        assert!(has(name)(&skins), "{name} comes from the file");
    }
    wait_for("a lookup of what is missing", &skins, |_| {
        asked.lock().unwrap().contains_key("/first/terry_taner")
    })
    .await;
    let asked = asked.lock().unwrap().clone();
    assert!(!asked.contains_key("/first/uteus") && !asked.contains_key("/first/w4pl"));
    drop(skins);

    // A damaged file is no reason not to start.
    std::fs::write(dir.join("skins.json"), "{\"uteus\": 7, broken").unwrap();
    assert_eq!(start(None, &dir).get("uteus"), None);
    assert_eq!(start(Some(config(&dead)), &dir).get("uteus"), None);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_old_skin_is_looked_up_again() {
    let dir = data_dir("refresh");
    std::fs::write(
        dir.join("skins.json"),
        format!(r#"{{"uteus":{{"value":"{TEXTURES}","signature":"old","fetched":1}}}}"#),
    )
    .unwrap();
    let (base, hits) = service(mojang).await;
    let skins = start(Some(config(&base)), &dir);
    assert_eq!(skins.get("uteus").unwrap().signature.as_deref(), Some("old"));
    let version = skins.version();
    wait_for("the daily lookup", &skins, |_| {
        hits.lock().unwrap().contains_key("/second/uteus")
    })
    .await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(
        skins.version(),
        version,
        "the same picture does not make NPCs blink"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
