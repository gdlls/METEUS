//! The shared sound set from `Sounds.java`, used by parkour, quests and leaderboards. Players who
//! turned sound effects off hear none.

use crate::runtime::SharedHub;
use meteus_sim::instance::Instance;
use uuid::Uuid;

const CLICK: &str = "minecraft:ui.button.click";
const DENY: &str = "minecraft:entity.villager.no";
const SUCCESS: &str = "minecraft:entity.player.levelup";
const WIN: &str = "minecraft:ui.toast.challenge_complete";
const ROUND_SCORE: &str = "minecraft:entity.experience_orb.pickup";

/// `Sounds.play`. Locks the hub: callers must not hold it.
fn play(inst: &Instance, player: Uuid, name: &str, volume: f32, pitch: f32) {
    let wanted = inst.service::<SharedHub>().is_none_or(|hub| {
        hub.lock()
            .profile(player)
            .is_none_or(|p| p.settings.sound_effects)
    });
    if wanted {
        inst.sound_to(player, name, volume, pitch);
    }
}

/// `Sounds.click`.
pub fn click(inst: &Instance, player: Uuid) {
    play(inst, player, CLICK, 0.7, 1.0);
}

/// `Sounds.deny`.
pub fn deny(inst: &Instance, player: Uuid) {
    play(inst, player, DENY, 0.8, 1.0);
}

/// `Sounds.success`.
pub fn success(inst: &Instance, player: Uuid) {
    play(inst, player, SUCCESS, 0.9, 1.5);
}

/// `Sounds.win`.
pub fn win(inst: &Instance, player: Uuid) {
    play(inst, player, WIN, 0.9, 1.0);
}

/// `Sounds.roundScore`.
pub fn round_score(inst: &Instance, player: Uuid) {
    play(inst, player, ROUND_SCORE, 0.9, 1.5);
}
