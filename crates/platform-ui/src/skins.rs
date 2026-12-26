//! The skins of every human-shaped NPC on the network: the same six players in the same order
//! everywhere, and the viewer's own skin where an NPC stands for them (cosmetics).
//!
//! The textures are looked up at run time (`meteus-server`); this is the store they arrive in.
//! Those known when this was built are included, so most NPCs have their skin without a network.

use crate::npc::SkinTexture;
use base64::Engine;
use meteus_sim::instance::Instance;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, PoisonError, RwLock};
use uuid::Uuid;

/// Who the NPCs look like; each place starts at the first and goes round.
pub const CAST: [&str; 6] = ["terry_taner", "des_346", "noname_kr", "uteus", "venhit", "W4PL"];

/// Player names waiting for a lookup at most (offline mode only).
const MAX_WANTED: usize = 256;

static BUILTIN: LazyLock<HashMap<String, Arc<SkinTexture>>> = LazyLock::new(|| {
    serde_json::from_str::<HashMap<String, SkinTexture>>(include_str!("../assets/skins.json"))
        .unwrap_or_default()
        .into_iter()
        .map(|(name, skin)| (name, Arc::new(skin)))
        .collect()
});

/// Known textures by player name (any case).
#[derive(Debug)]
pub struct Skins {
    known: RwLock<HashMap<String, Arc<SkinTexture>>>,
    wanted: Mutex<Vec<String>>,
    version: AtomicU64,
}

impl Default for Skins {
    fn default() -> Self {
        Self {
            known: RwLock::new(BUILTIN.clone()),
            wanted: Mutex::default(),
            version: AtomicU64::new(1),
        }
    }
}

impl Skins {
    /// The store of this server; without one, what was known at build time.
    pub fn of(inst: &Instance) -> Arc<Self> {
        static LOCAL: LazyLock<Arc<Skins>> = LazyLock::new(Arc::default);
        inst.service::<Self>().unwrap_or_else(|| LOCAL.clone())
    }

    pub fn get(&self, name: &str) -> Option<Arc<SkinTexture>> {
        self.known
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&name.to_ascii_lowercase())
            .cloned()
    }

    /// The skin of the `index`-th NPC of a place.
    pub fn cast(&self, index: usize) -> Option<Arc<SkinTexture>> {
        self.get(CAST[index % CAST.len()])
    }

    /// Changes whenever a skin looks different than before.
    pub fn version(&self) -> u64 {
        self.version.load(Ordering::Acquire)
    }

    /// Stores freshly fetched textures; `false` when they are no skin at all. The same picture
    /// signed again replaces nothing, so NPCs do not blink once a day.
    pub fn put(&self, name: &str, skin: SkinTexture) -> bool {
        let Some(look) = look(&skin.value) else {
            return false;
        };
        let mut known = self.known.write().unwrap_or_else(PoisonError::into_inner);
        let key = name.to_ascii_lowercase();
        if known.get(&key).and_then(|old| self::look(&old.value)) != Some(look) {
            known.insert(key, Arc::new(skin));
            self.version.fetch_add(1, Ordering::AcqRel);
        }
        true
    }

    /// What `viewer` looks like: their own textures in online mode, otherwise the skin of the
    /// account with their name, which is asked for when it is not known yet.
    pub fn viewer(&self, inst: &Instance, viewer: Uuid) -> Option<Arc<SkinTexture>> {
        let profile = inst.game_profile(viewer)?;
        if let Some(own) = profile.properties.iter().find(|p| p.name == "textures") {
            return Some(Arc::new(SkinTexture {
                value: own.value.clone(),
                signature: own.signature.clone(),
            }));
        }
        let known = self.get(&profile.name);
        if known.is_none() {
            self.want(&profile.name);
        }
        known
    }

    /// Asks for the skin of a player who came without textures.
    pub fn want(&self, name: &str) {
        let valid =
            (3..=16).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
        let mut wanted = self.wanted.lock().unwrap_or_else(PoisonError::into_inner);
        if valid && wanted.len() < MAX_WANTED && !wanted.iter().any(|w| w.eq_ignore_ascii_case(name)) {
            wanted.push(name.to_owned());
        }
    }

    /// Takes the names players came with whose skins are not known.
    pub fn take_wanted(&self) -> Vec<String> {
        std::mem::take(&mut *self.wanted.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

/// The pictures and the arm width a `textures` value stands for.
fn look(value: &str) -> Option<[String; 3]> {
    let json = base64::engine::general_purpose::STANDARD.decode(value).ok()?;
    let json: serde_json::Value = serde_json::from_slice(&json).ok()?;
    let textures = &json["textures"];
    let text = |v: &serde_json::Value| v.as_str().unwrap_or_default().to_owned();
    let skin = text(&textures["SKIN"]["url"]);
    // Clients load textures from this host only.
    skin.split_once("://")
        .is_some_and(|(_, rest)| rest.starts_with("textures.minecraft.net/"))
        .then(|| {
            [
                skin,
                text(&textures["CAPE"]["url"]),
                text(&textures["SKIN"]["metadata"]["model"]),
            ]
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn textures(url: &str, timestamp: u64) -> SkinTexture {
        let json = format!(r#"{{"timestamp":{timestamp},"textures":{{"SKIN":{{"url":"{url}"}}}}}}"#);
        SkinTexture {
            value: base64::engine::general_purpose::STANDARD.encode(json),
            signature: Some("signed".into()),
        }
    }

    #[test]
    fn the_cast_goes_round_and_built_in_skins_are_signed() {
        let skins = Skins::default();
        for name in ["terry_taner", "DES_346", "NoName_kr", "venhit"] {
            let skin = skins.get(name).unwrap_or_else(|| panic!("{name}"));
            assert!(look(&skin.value).is_some() && skin.signature.is_some(), "{name}");
        }
        assert_eq!(skins.cast(0), skins.get("terry_taner"));
        assert_eq!(skins.cast(7), skins.get("des_346"));
        assert_eq!(skins.cast(3), None, "uteus is not known without a lookup");
    }

    #[test]
    fn only_a_new_look_counts_as_a_change() {
        let skins = Skins::default();
        let start = skins.version();
        assert!(!skins.put("uteus", textures("http://example.com/x", 1)));
        for garbage in ["", "!!", "e30="] {
            let value = garbage.to_owned();
            assert!(!skins.put(
                "uteus",
                SkinTexture {
                    value,
                    signature: None
                }
            ));
        }
        assert_eq!((skins.version(), skins.get("uteus")), (start, None));

        let first = textures("http://textures.minecraft.net/texture/a", 1);
        assert!(skins.put("Uteus", first.clone()));
        assert_eq!(skins.version(), start + 1);
        assert!(skins.put("uteus", textures("http://textures.minecraft.net/texture/a", 2)));
        assert_eq!(skins.version(), start + 1, "the same picture signed again");
        assert_eq!(skins.get("UTEUS").as_deref(), Some(&first));
        assert!(skins.put("uteus", textures("http://textures.minecraft.net/texture/b", 3)));
        assert_eq!(skins.version(), start + 2);
    }

    #[test]
    fn wanted_names_are_valid_and_asked_for_once() {
        let skins = Skins::default();
        for name in ["Alice", "alice", "no", "bad name", "../../x"] {
            skins.want(name);
        }
        assert_eq!(skins.take_wanted(), ["Alice"]);
        assert!(skins.take_wanted().is_empty());
    }
}
