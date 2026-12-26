//! Six SkyWars vote categories (chest, health, time, weather, modifier, kit) + map defaults.

use std::collections::HashMap;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VoteKind {
    Chest,
    Health,
    Time,
    Weather,
    Modifier,
    Kit,
}

impl VoteKind {
    pub const ALL: [VoteKind; 6] = [
        VoteKind::Chest,
        VoteKind::Health,
        VoteKind::Time,
        VoteKind::Weather,
        VoteKind::Modifier,
        VoteKind::Kit,
    ];

    pub fn options(self) -> &'static [&'static str] {
        match self {
            VoteKind::Chest => &["basic", "normal", "op"],
            VoteKind::Health => &["5", "10", "15", "20"],
            VoteKind::Time => &["dawn", "noon", "dusk", "midnight"],
            VoteKind::Weather => &["sun", "rain", "storm", "snow"],
            VoteKind::Modifier => &["speed", "jump", "strength", "wind", "glow", "none"],
            VoteKind::Kit => &[],
        }
    }
}

pub fn default_for(kind: VoteKind, map_defaults: &HashMap<String, String>) -> String {
    match kind {
        VoteKind::Chest => match map_defaults.get("chest").map(String::as_str) {
            Some("CHESTBASIC") => "basic",
            Some("CHESTOP") => "op",
            _ => "normal",
        }
        .to_owned(),
        VoteKind::Health => match map_defaults.get("health").map(String::as_str) {
            Some("HEALTHFIVE") => "5",
            Some("HEALTHFIFTEEN") => "15",
            Some("HEALTHTWENTY") => "20",
            _ => "10",
        }
        .to_owned(),
        VoteKind::Time => match map_defaults.get("time").map(String::as_str) {
            Some("TIMEDAWN") => "dawn",
            Some("TIMEDUSK") => "dusk",
            Some("TIMEMIDNIGHT") => "midnight",
            _ => "noon",
        }
        .to_owned(),
        VoteKind::Weather => match map_defaults.get("weather").map(String::as_str) {
            Some("WEATHERRAIN") => "rain",
            Some("WEATHERTHUNDER") | Some("WEATHERSTORM") => "storm",
            Some("WEATHERSNOW") => "snow",
            _ => "sun",
        }
        .to_owned(),
        VoteKind::Modifier => match map_defaults.get("modifier").map(String::as_str) {
            Some("MODIFIERSPEED") => "speed",
            Some("MODIFIERJUMP") => "jump",
            Some("MODIFIERSTRENGTH") => "strength",
            _ => "none",
        }
        .to_owned(),
        VoteKind::Kit => "random".to_owned(),
    }
}

#[derive(Debug, Default)]
pub struct VoteBox {
    votes: HashMap<Uuid, HashMap<VoteKind, String>>,
}

impl VoteBox {
    pub fn cast(&mut self, player: Uuid, kind: VoteKind, option: impl Into<String>) {
        self.votes.entry(player).or_default().insert(kind, option.into());
    }

    pub fn remove_player(&mut self, player: Uuid) {
        self.votes.remove(&player);
    }

    pub fn resolve(
        &self,
        kit_ids: &[String],
        map_defaults: &HashMap<String, String>,
        seed: u64,
    ) -> HashMap<VoteKind, String> {
        let mut resolved = HashMap::new();
        for kind in VoteKind::ALL {
            let mut candidates: Vec<String> = if kind == VoteKind::Kit {
                kit_ids.to_vec()
            } else {
                kind.options().iter().map(|s| (*s).to_owned()).collect()
            };
            if kind == VoteKind::Kit {
                candidates.push("random".into());
            }
            let mut best: Option<String> = None;
            let mut most = 0usize;
            for opt in &candidates {
                let count = self
                    .votes
                    .values()
                    .filter(|m| m.get(&kind).is_some_and(|v| v == opt))
                    .count();
                if count > most {
                    most = count;
                    best = Some(opt.clone());
                }
            }
            let mut chosen = best.unwrap_or_else(|| default_for(kind, map_defaults));
            if kind == VoteKind::Kit && chosen == "random" && !kit_ids.is_empty() {
                let idx = (seed as usize) % kit_ids.len();
                chosen = kit_ids[idx].clone();
            }
            resolved.insert(kind, chosen);
        }
        resolved
    }
}
