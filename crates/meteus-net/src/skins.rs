//! Looks up a player's signed skin at Mojang: name to account id, account id to the `textures`
//! property that clients accept.

use mc_proto::packets::login::Property;
use reqwest::StatusCode;
use serde_json::Value;
use std::time::Duration;
use uuid::Uuid;

/// No answer of these services is larger.
const MAX_BODY: usize = 64 * 1024;
const TIMEOUT: Duration = Duration::from_secs(10);

/// Where to ask.
#[derive(Clone, Debug)]
pub struct SkinApi {
    /// Name lookups, each followed by the name; the next is asked when one does not work.
    pub lookup: Vec<String>,
    /// Followed by the account id.
    pub profile: String,
}

impl Default for SkinApi {
    fn default() -> Self {
        Self {
            lookup: vec![
                "https://api.mojang.com/users/profiles/minecraft/".into(),
                "https://api.minecraftservices.com/minecraft/profile/lookup/name/".into(),
            ],
            profile: "https://sessionserver.mojang.com/session/minecraft/profile/".into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SkinError {
    /// There is no such player.
    Unknown,
    /// Too many requests; how long to wait, if the service said.
    Busy(Option<Duration>),
    /// Unreachable, or an answer that makes no sense.
    Failed(String),
}

fn failed(what: impl std::fmt::Display) -> SkinError {
    SkinError::Failed(what.to_string())
}

/// The signed textures of the player called `name`.
pub async fn fetch(client: &reqwest::Client, api: &SkinApi, name: &str) -> Result<Property, SkinError> {
    if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        return Err(SkinError::Unknown);
    }
    let mut account = Err(failed("no lookup service"));
    for base in &api.lookup {
        account = get(client, format!("{base}{name}")).await.and_then(|v| {
            v["id"]
                .as_str()
                .and_then(|id| Uuid::parse_str(id).ok())
                .ok_or_else(|| failed("a name lookup without an id"))
        });
        if matches!(account, Ok(_) | Err(SkinError::Unknown)) {
            break;
        }
    }
    let url = format!("{}{}?unsigned=false", api.profile, account?.simple());
    let profile = get(client, url).await?;
    profile["properties"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|p| p["name"] == "textures")
        .and_then(|p| {
            Some(Property {
                name: "textures".to_owned(),
                value: p["value"].as_str()?.to_owned(),
                signature: Some(p["signature"].as_str()?.to_owned()),
            })
        })
        .ok_or_else(|| failed("a profile without signed textures"))
}

async fn get(client: &reqwest::Client, url: String) -> Result<Value, SkinError> {
    // The address may hold a player's name; it is not logged.
    let error = |e: reqwest::Error| failed(e.without_url());
    let mut answer = client.get(url).timeout(TIMEOUT).send().await.map_err(error)?;
    match answer.status() {
        StatusCode::OK => {}
        StatusCode::NOT_FOUND | StatusCode::NO_CONTENT => return Err(SkinError::Unknown),
        StatusCode::TOO_MANY_REQUESTS => {
            let wait = answer.headers().get(reqwest::header::RETRY_AFTER);
            let seconds = wait.and_then(|v| v.to_str().ok()?.parse().ok());
            return Err(SkinError::Busy(seconds.map(Duration::from_secs)));
        }
        status => return Err(failed(status)),
    }
    let mut body = Vec::new();
    while let Some(part) = answer.chunk().await.map_err(error)? {
        if body.len() + part.len() > MAX_BODY {
            return Err(failed("an oversized answer"));
        }
        body.extend_from_slice(&part);
    }
    serde_json::from_slice(&body).map_err(failed)
}
