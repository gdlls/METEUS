//! The shared sound set from `Sounds.java`, used by parkour, quests and leaderboards.

use meteus_sim::instance::Instance;
use uuid::Uuid;

const CLICK: &str = "minecraft:ui.button.click";
const DENY: &str = "minecraft:entity.villager.no";
const SUCCESS: &str = "minecraft:entity.player.levelup";
const WIN: &str = "minecraft:ui.toast.challenge_complete";
const ROUND_SCORE: &str = "minecraft:entity.experience_orb.pickup";

/// `Sounds.click`.
pub fn click(inst: &Instance, player: Uuid) {
    inst.sound_to(player, CLICK, 0.7, 1.0);
}

/// `Sounds.deny`.
pub fn deny(inst: &Instance, player: Uuid) {
    inst.sound_to(player, DENY, 0.8, 1.0);
}

/// `Sounds.success`.
pub fn success(inst: &Instance, player: Uuid) {
    inst.sound_to(player, SUCCESS, 0.9, 1.5);
}

/// `Sounds.win`.
pub fn win(inst: &Instance, player: Uuid) {
    inst.sound_to(player, WIN, 0.9, 1.0);
}

/// `Sounds.roundScore`.
pub fn round_score(inst: &Instance, player: Uuid) {
    inst.sound_to(player, ROUND_SCORE, 0.9, 1.5);
}
