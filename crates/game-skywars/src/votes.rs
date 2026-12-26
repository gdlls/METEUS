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
    /// Its key in the language bundle (`vote.<key>`) and in menu actions.
    pub fn key(self) -> &'static str {
        match self {
            VoteKind::Chest => "chest",
            VoteKind::Health => "health",
            VoteKind::Time => "time",
            VoteKind::Weather => "weather",
            VoteKind::Modifier => "modifier",
            VoteKind::Kit => "kit",
        }
    }

    pub fn from_key(key: &str) -> Option<VoteKind> {
        Self::ALL.into_iter().find(|k| k.key() == key)
    }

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

    /// What a player voted for in one category.
    pub fn choice(&self, player: Uuid, kind: VoteKind) -> Option<&str> {
        self.votes.get(&player)?.get(&kind).map(String::as_str)
    }

    pub fn count(&self, kind: VoteKind, option: &str) -> usize {
        self.votes
            .values()
            .filter(|m| m.get(&kind).is_some_and(|v| v == option))
            .count()
    }

    /// Most votes wins, a tie goes to the option listed first, "random" picks one of the others
    /// and no votes means the map's default.
    pub fn resolve(
        &self,
        kit_ids: &[String],
        map_defaults: &HashMap<String, String>,
        seed: u64,
    ) -> HashMap<VoteKind, String> {
        let mut resolved = HashMap::new();
        for (n, kind) in VoteKind::ALL.into_iter().enumerate() {
            let options: Vec<String> = if kind == VoteKind::Kit {
                kit_ids.to_vec()
            } else {
                kind.options().iter().map(|s| (*s).to_owned()).collect()
            };
            let mut best: Option<&str> = None;
            let mut most = 0usize;
            for opt in options.iter().map(String::as_str).chain(["random"]) {
                let count = self.count(kind, opt);
                if count > most {
                    most = count;
                    best = Some(opt);
                }
            }
            let mut chosen = best.map_or_else(|| default_for(kind, map_defaults), str::to_owned);
            if chosen == "random" && !options.is_empty() {
                // One seed, but not the same bits for every category.
                let roll = seed.rotate_right(n as u32 * 11) >> 1;
                chosen = options[(roll % options.len() as u64) as usize].clone();
            }
            resolved.insert(kind, chosen);
        }
        resolved
    }
}
