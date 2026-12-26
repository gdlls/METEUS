//! Keeps the NPC skins up to date: every name of [`CAST`] is looked up at startup and once a
//! day, and so are the names of players without textures (offline mode). What was found is kept
//! in `skins.json` in the data directory, so a restart needs no network.

use meteus_net::skins::{SkinApi, SkinError, fetch};
use platform_ui::npc::SkinTexture;
use platform_ui::skins::{CAST, Skins};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// How to look skins up.
#[derive(Clone, Debug)]
pub struct SkinConfig {
    pub api: SkinApi,
    /// A skin older than this is looked up again.
    pub refresh_after: Duration,
    /// Wait after a failed lookup; doubled every time up to [`MAX_RETRY`].
    pub retry: Duration,
    /// Between two requests, so that the service is not flooded.
    pub pause: Duration,
}

impl Default for SkinConfig {
    fn default() -> Self {
        Self {
            api: SkinApi::default(),
            refresh_after: Duration::from_secs(24 * 3600),
            retry: Duration::from_secs(30),
            pause: Duration::from_secs(1),
        }
    }
}

impl SkinConfig {
    /// `METEUS_SKINS`: `off` looks nothing up, a base address stands in for all of Mojang's
    /// services, and without it those are asked.
    pub fn from_env() -> Option<Self> {
        let base = std::env::var("METEUS_SKINS").unwrap_or_default();
        let base = base.trim().trim_end_matches('/');
        if base.eq_ignore_ascii_case("off") {
            return None;
        }
        let mut cfg = Self::default();
        if !base.is_empty() {
            cfg.api = SkinApi {
                lookup: vec![format!("{base}/users/profiles/minecraft/")],
                profile: format!("{base}/session/minecraft/profile/"),
            };
        }
        Some(cfg)
    }
}

const MAX_RETRY: Duration = Duration::from_secs(3600);
/// Names in the file at most; those of the NPCs stay, of the others the newest.
const MAX_STORED: usize = 1000;
const CACHE_FILE: &str = "skins.json";

/// A player's name is given up after so many failures, until they come again.
const PLAYER_TRIES: u32 = 3;

fn is_cast(name: &str) -> bool {
    CAST.iter().any(|c| c.eq_ignore_ascii_case(name))
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[derive(Clone, Debug, Default)]
struct Entry {
    /// `None`: there is no such player.
    skin: Option<SkinTexture>,
    /// When it was looked up (Unix seconds).
    fetched: u64,
    /// Not before this time again (Unix seconds), and the failures in a row.
    next: u64,
    failures: u32,
}

/// The names known or asked for, in lower case.
struct Keeper {
    cfg: SkinConfig,
    file: PathBuf,
    entries: BTreeMap<String, Entry>,
}

impl Keeper {
    /// Reads the file and puts its skins into `skins`. Broken entries are simply looked up again.
    fn load(cfg: SkinConfig, data_dir: &Path, skins: &Skins) -> Self {
        let file = data_dir.join(CACHE_FILE);
        let stored: Value = std::fs::read(&file)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        let refresh = cfg.refresh_after.as_secs();
        let mut entries = BTreeMap::new();
        for (name, v) in stored.as_object().into_iter().flatten() {
            let Some(fetched) = v["fetched"].as_u64().filter(|at| *at <= now_secs()) else {
                continue;
            };
            let skin = v["value"].as_str().map(|value| SkinTexture {
                value: value.to_owned(),
                signature: v["signature"].as_str().map(str::to_owned),
            });
            if skin.as_ref().is_some_and(|skin| !skins.put(name, skin.clone())) {
                continue;
            }
            let next = fetched.saturating_add(refresh);
            entries.insert(
                name.to_ascii_lowercase(),
                Entry {
                    skin,
                    fetched,
                    next,
                    failures: 0,
                },
            );
        }
        for name in CAST {
            entries.entry(name.to_ascii_lowercase()).or_default();
        }
        Self { cfg, file, entries }
    }

    /// The name to look up now, the NPCs' first.
    fn due(&self) -> Option<String> {
        let now = now_secs();
        let is_due = |name: &str| self.entries.get(name).is_some_and(|e| e.next <= now);
        let cast = CAST.map(str::to_ascii_lowercase);
        cast.iter()
            .chain(self.entries.keys().filter(|name| {
                // Players' skins are only looked up again when they come back.
                !is_cast(name) && self.entries[*name].fetched == 0
            }))
            .find(|name| is_due(name))
            .cloned()
    }

    fn want(&mut self, name: &str) {
        let now = now_secs();
        let entry = self.entries.entry(name.to_ascii_lowercase()).or_default();
        if entry.fetched != 0 && entry.next <= now {
            entry.fetched = 0;
        }
    }

    /// Notes how a lookup went; `true` when the file has to be written. The second value is how
    /// long to leave the service alone.
    fn settle(
        &mut self,
        name: &str,
        found: Result<SkinTexture, SkinError>,
        skins: &Skins,
    ) -> (bool, Duration) {
        let now = now_secs();
        let entry = self.entries.entry(name.to_owned()).or_default();
        let found = match found {
            Ok(skin) if skins.put(name, skin.clone()) => Ok(Some(skin)),
            Ok(_) => Err(SkinError::Failed("textures that are no skin".into())),
            Err(SkinError::Unknown) => {
                if is_cast(name) {
                    tracing::warn!("there is no player `{name}`; that NPC keeps the skin it has");
                }
                Ok(None)
            }
            Err(e) => Err(e),
        };
        match found {
            Ok(skin) => {
                // A name that is gone keeps the last skin it had.
                *entry = Entry {
                    skin: skin.or_else(|| entry.skin.take()),
                    fetched: now,
                    next: now.saturating_add(self.cfg.refresh_after.as_secs()),
                    failures: 0,
                };
                (true, self.cfg.pause)
            }
            Err(error) => {
                let backoff = self.cfg.retry * 2u32.saturating_pow(entry.failures.min(10));
                let wait = match error {
                    SkinError::Busy(Some(asked)) => backoff.max(asked),
                    _ => backoff,
                }
                .min(MAX_RETRY);
                entry.failures += 1;
                if entry.failures >= PLAYER_TRIES && !is_cast(name) {
                    self.entries.remove(name);
                    return (false, self.cfg.pause);
                }
                entry.next = now.saturating_add(wait.as_secs());
                if entry.failures == 1 {
                    tracing::info!("skin of `{name}` not available yet ({error:?}); trying again");
                }
                let busy = matches!(error, SkinError::Busy(_));
                (false, if busy { wait } else { self.cfg.pause })
            }
        }
    }

    fn save(&mut self) {
        let mut players: Vec<(u64, String)> = self
            .entries
            .iter()
            .filter(|(name, _)| !is_cast(name))
            .map(|(name, e)| (e.fetched, name.clone()))
            .collect();
        players.sort_unstable();
        let excess = players.len().saturating_sub(MAX_STORED);
        for (_, name) in players.drain(..excess) {
            self.entries.remove(&name);
        }
        let stored: serde_json::Map<String, Value> = self
            .entries
            .iter()
            .filter(|(_, e)| e.fetched != 0)
            .map(|(name, e)| {
                let mut v = json!({ "fetched": e.fetched });
                if let Some(skin) = &e.skin {
                    v["value"] = json!(skin.value);
                    v["signature"] = json!(skin.signature);
                }
                (name.clone(), v)
            })
            .collect();
        let tmp = self.file.with_extension("json.tmp");
        let written = serde_json::to_vec_pretty(&stored)
            .map_err(std::io::Error::other)
            .and_then(|bytes| std::fs::write(&tmp, bytes))
            .and_then(|()| std::fs::rename(&tmp, &self.file));
        if let Err(e) = written {
            tracing::warn!("{} not written: {e}", self.file.display());
        }
    }
}

/// The skins of this server. With a configuration they are looked up in the background for as
/// long as somebody holds the store.
pub fn start(cfg: Option<SkinConfig>, data_dir: &Path) -> Arc<Skins> {
    let skins = Arc::new(Skins::default());
    if let Some(cfg) = cfg {
        let keeper = Keeper::load(cfg, data_dir, &skins);
        tokio::spawn(keep(keeper, Arc::downgrade(&skins)));
    }
    skins
}

async fn keep(mut keeper: Keeper, skins: Weak<Skins>) {
    let client = meteus_net::auth::http_client();
    loop {
        let Some(name) = ({
            let Some(skins) = skins.upgrade() else { return };
            for name in skins.take_wanted() {
                keeper.want(&name);
            }
            keeper.due()
        }) else {
            tokio::time::sleep(keeper.cfg.pause.max(Duration::from_millis(100))).await;
            continue;
        };
        let found = fetch(&client, &keeper.cfg.api, &name).await.map(|p| SkinTexture {
            value: p.value,
            signature: p.signature,
        });
        let Some(skins) = skins.upgrade() else { return };
        let (changed, pause) = keeper.settle(&name, found, &skins);
        drop(skins);
        if changed {
            keeper = match tokio::task::spawn_blocking(move || {
                keeper.save();
                keeper
            })
            .await
            {
                Ok(keeper) => keeper,
                Err(_) => return,
            };
        }
        tokio::time::sleep(pause).await;
    }
}
