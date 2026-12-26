//! `content/bedwars/data/sounds.yml` (`Sounds.java`): configured sounds by event path, played at
//! the listener's own position.

use anyhow::{Context, Result};
use meteus_hub::runtime::SharedHub;
use meteus_sim::instance::Instance;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq)]
pub struct SoundDef {
    /// Modern sound event id.
    pub id: String,
    pub volume: f32,
    pub pitch: f32,
}

/// Event path (`kill`, `next-event.diamond-II`, ...) to sound.
pub type Sounds = BTreeMap<String, SoundDef>;

pub fn load(path: &Path) -> Result<Sounds> {
    let raw = std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    let mut out = Sounds::new();
    collect("", &crate::yaml::parse_yaml(&raw)?, &mut out)?;
    Ok(out)
}

fn collect(path: &str, v: &Value, out: &mut Sounds) -> Result<()> {
    let Some(map) = v.as_object() else {
        return Ok(());
    };
    if let Some(name) = map.get("sound").and_then(Value::as_str) {
        let id = modern_id(name).with_context(|| format!("sounds.yml {path}: unknown sound {name}"))?;
        let num = |k: &str| map.get(k).and_then(Value::as_f64).unwrap_or(1.0) as f32;
        out.insert(
            path.to_owned(),
            SoundDef {
                id,
                volume: num("volume"),
                pitch: num("pitch"),
            },
        );
        return Ok(());
    }
    for (k, child) in map {
        let sub = if path.is_empty() {
            k.clone()
        } else {
            format!("{path}.{k}")
        };
        collect(&sub, child, out)?;
    }
    Ok(())
}

/// Bukkit `Sound` constant to sound event id. The constant replaces both `.` and `_` with `_`, so
/// the names cannot be converted mechanically. Ids (`minecraft:...`) pass through.
fn modern_id(name: &str) -> Option<String> {
    if name.contains(':') {
        return Some(name.to_owned());
    }
    let id = match name.to_ascii_uppercase().as_str() {
        "ENTITY_LIGHTNING_BOLT_THUNDER" | "ENTITY_LIGHTNING_THUNDER" | "AMBIENCE_THUNDER" => {
            "entity.lightning_bolt.thunder"
        }
        "ENTITY_VILLAGER_NO" | "VILLAGER_NO" => "entity.villager.no",
        "ENTITY_VILLAGER_YES" | "VILLAGER_YES" => "entity.villager.yes",
        "ENTITY_SLIME_SQUISH" | "SLIME_WALK" => "entity.slime.squish",
        "ENTITY_SLIME_ATTACK" | "SLIME_ATTACK" => "entity.slime.attack",
        "ENTITY_CHICKEN_EGG" | "CHICKEN_EGG_POP" => "entity.chicken.egg",
        "ENTITY_EXPERIENCE_ORB_PICKUP" | "ORB_PICKUP" => "entity.experience_orb.pickup",
        "ENTITY_ENDER_DRAGON_GROWL" | "ENTITY_ENDERDRAGON_GROWL" | "ENDERDRAGON_GROWL" => {
            "entity.ender_dragon.growl"
        }
        "ENTITY_ENDER_DRAGON_FLAP" | "ENTITY_ENDERDRAGON_FLAP" | "ENDERDRAGON_WINGS" => {
            "entity.ender_dragon.flap"
        }
        "ENTITY_WITHER_DEATH" | "WITHER_DEATH" => "entity.wither.death",
        "ENTITY_PLAYER_LEVELUP" | "LEVEL_UP" => "entity.player.levelup",
        "ENTITY_GHAST_AMBIENT" | "GHAST_MOAN" => "entity.ghast.ambient",
        "ENTITY_ENDERMAN_TELEPORT" | "ENTITY_ENDERMEN_TELEPORT" | "ENDERMAN_TELEPORT" => {
            "entity.enderman.teleport"
        }
        "ENTITY_HORSE_ARMOR" | "HORSE_ARMOR" => "entity.horse.armor",
        _ => return None,
    };
    Some(format!("minecraft:{id}"))
}

/// `Sounds.playSound(path, player)`, skipped for players who switched sound effects off.
pub fn play(inst: &Instance, player: Uuid, key: &str) {
    play_all(inst, &[player], key);
}

pub fn play_all(inst: &Instance, players: &[Uuid], key: &str) {
    let Some(def) = crate::cached_content().and_then(|c| c.sounds.get(key)) else {
        return;
    };
    let hub = inst.service::<SharedHub>();
    let muted: Vec<Uuid> = hub.map_or_else(Vec::new, |hub| {
        let hub = hub.lock();
        players
            .iter()
            .copied()
            .filter(|&p| hub.profile(p).is_some_and(|x| !x.settings.sound_effects))
            .collect()
    });
    for &p in players {
        if !muted.contains(&p) {
            inst.sound_to(p, &def.id, def.volume, def.pitch);
        }
    }
}

pub fn play_everyone(inst: &Instance, key: &str) {
    play_all(inst, &inst.players(), key);
}

/// Plays a configured sound in the world for everyone near `pos`.
pub fn play_at(inst: &Instance, pos: [f64; 3], key: &str) {
    let near: Vec<Uuid> = inst
        .players()
        .into_iter()
        .filter(|&u| {
            inst.position(u)
                .is_some_and(|p| (0..3).map(|a| (p[a] - pos[a]).powi(2)).sum::<f64>() <= 256.0)
        })
        .collect();
    play_all(inst, &near, key);
}
