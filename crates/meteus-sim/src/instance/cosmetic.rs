//! Visual-only cosmetics: particles and sounds that belong to a player (and therefore follow
//! per-pair visibility), and worn items that exist only in what viewers are told.

use super::{Instance, VersionBodies};
use crate::item::ItemStack;
use mc_proto::ProtocolVersion;
use mc_proto::packets::inventory::SetEquipment;
use mc_proto::packets::play::{LevelParticles, Sound};
use uuid::Uuid;

/// Items shown in empty armor slots: feet, legs, chest, head.
pub type CosmeticArmor = [ItemStack; 4];

/// Vanilla sends ordinary particles to players within 32 blocks.
const PARTICLE_RANGE: f64 = 32.0;

/// One `level_particles` burst attributed to a player.
#[derive(Clone, Copy, Debug)]
pub struct ParticleBurst<'a> {
    pub name: &'a str,
    /// RGB of colourable particles (`dust`, `effect`, ...).
    pub color: u32,
    pub pos: [f64; 3],
    pub offset: [f32; 3],
    pub speed: f32,
    pub count: i32,
}

/// The option payload that follows a particle id. `None` = the particle needs data we do not
/// have; sending it without would disconnect the client.
pub(super) fn particle_options(name: &str, color: u32, v: ProtocolVersion) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    match name {
        "minecraft:dust" => {
            if v >= ProtocolVersion::V768 {
                out.extend_from_slice(&(color as i32).to_be_bytes());
            } else {
                for shift in [16, 8, 0] {
                    let channel = ((color >> shift) & 0xff) as f32 / 255.0;
                    out.extend_from_slice(&channel.to_be_bytes());
                }
            }
            out.extend_from_slice(&1.2f32.to_be_bytes());
        }
        // `PowerParticleOption` and `SpellParticleOption` since 1.21.9.
        "minecraft:dragon_breath" if v >= ProtocolVersion::V773 => {
            out.extend_from_slice(&1.0f32.to_be_bytes());
        }
        "minecraft:effect" | "minecraft:instant_effect" if v >= ProtocolVersion::V773 => {
            out.extend_from_slice(&((0xff00_0000 | color) as i32).to_be_bytes());
            out.extend_from_slice(&1.0f32.to_be_bytes());
        }
        "minecraft:block"
        | "minecraft:block_marker"
        | "minecraft:block_crumble"
        | "minecraft:dust_pillar"
        | "minecraft:falling_dust"
        | "minecraft:item"
        | "minecraft:dust_color_transition"
        | "minecraft:entity_effect"
        | "minecraft:tinted_leaves"
        | "minecraft:sculk_charge"
        | "minecraft:shriek"
        | "minecraft:vibration"
        | "minecraft:trail" => return None,
        "minecraft:flash" if v >= ProtocolVersion::V773 => return None,
        "minecraft:current_down" | "minecraft:bubble_column_up" if v >= ProtocolVersion::V778 => return None,
        "minecraft:geyser" | "minecraft:geyser_base" | "minecraft:geyser_poof" | "minecraft:geyser_plume" => {
            return None;
        }
        _ => {}
    }
    Some(out)
}

impl Instance {
    pub fn is_invisible(&self, u: Uuid) -> bool {
        self.index(u).is_some_and(|i| self.players[i].invisible)
    }

    /// Sends `burst` to nearby players who may see `source` and whom `accept` (index in
    /// [`Instance::players`], id) lets through.
    pub fn cosmetic_particles(
        &self,
        source: Uuid,
        burst: &ParticleBurst<'_>,
        accept: &mut dyn FnMut(usize, Uuid) -> bool,
    ) {
        let Some(s) = self.index(source) else { return };
        let hidden = &self.players[s].hidden_from;
        let mut cache = VersionBodies::default();
        for (vi, o) in self.players.iter().enumerate() {
            let d2: f64 = (0..3).map(|k| (o.pos[k] - burst.pos[k]).powi(2)).sum();
            if d2 > PARTICLE_RANGE * PARTICLE_RANGE
                || (!hidden.is_empty() && hidden.contains(&o.uuid()))
                || !accept(vi, o.uuid())
            {
                continue;
            }
            let v = o.carry.version;
            let Some(&particle_id) = self.globals.ids[&v].particles.get(burst.name) else {
                continue;
            };
            let extra = if v >= ProtocolVersion::V778 && burst.name == "minecraft:item_snowball" {
                self.globals.ids[&v].snowball_particle.clone()
            } else if let Some(extra) = particle_options(burst.name, burst.color, v) {
                extra
            } else {
                continue;
            };
            if let Some(body) = cache.get_with(v, || LevelParticles {
                override_limiter: false,
                always_show: false,
                pos: burst.pos,
                offset: burst.offset,
                max_speed: burst.speed,
                count: burst.count,
                particle_id,
                extra,
            }) {
                o.carry.tx.send_body_shared(body);
            }
        }
    }

    /// One burst that only `viewer` sees.
    pub fn particles_for(&self, viewer: Uuid, burst: &ParticleBurst<'_>) {
        let Some(i) = self.index(viewer) else { return };
        let o = &self.players[i];
        let v = o.carry.version;
        if let Some(&particle_id) = self.globals.ids[&v].particles.get(burst.name)
            && let Some(extra) = particle_options(burst.name, burst.color, v)
        {
            o.send(&LevelParticles {
                override_limiter: false,
                always_show: false,
                pos: burst.pos,
                offset: burst.offset,
                max_speed: burst.speed,
                count: burst.count,
                particle_id,
                extra,
            });
        }
    }

    /// `World.playSound` in the players category, heard only by those who may see `source`.
    pub fn cosmetic_sound(
        &self,
        source: Uuid,
        pos: [f64; 3],
        name: &str,
        volume: f32,
        pitch: f32,
        accept: &mut dyn FnMut(Uuid) -> bool,
    ) {
        let range = 16.0 * f64::from(volume.max(1.0));
        for o in &self.players {
            let d2: f64 = (0..3).map(|k| (o.pos[k] - pos[k]).powi(2)).sum();
            if d2 > range * range || !self.can_see(o.uuid(), source) || !accept(o.uuid()) {
                continue;
            }
            if let Some(&id) = self.globals.ids[&o.carry.version].sounds.get(name) {
                o.send(&Sound {
                    id,
                    category: 7,
                    pos,
                    volume,
                    pitch,
                    seed: self.ticks as i64,
                });
            }
        }
    }

    /// Shows items in the player's empty armor slots. They never enter the inventory: no armor
    /// points, nothing to drop, and a real armor piece always takes precedence.
    pub fn set_cosmetic_armor(&mut self, u: Uuid, armor: Option<CosmeticArmor>) {
        let Some(i) = self.index(u) else { return };
        let armor = armor.filter(|a| a.iter().any(|s| !s.is_empty()));
        let p = &mut self.players[i];
        if p.cosmetic_armor.as_deref() == armor.as_ref() {
            return;
        }
        p.cosmetic_armor = armor.map(Box::new);
        p.equipment_dirty = true;
        // The wearer's own model. Not in creative, where the client could copy the item into a
        // real slot; a pumpkin would cover the wearer's screen.
        let p = &self.players[i];
        if p.game_mode == 1 {
            return;
        }
        let v = p.carry.version;
        let pumpkin = self.globals.items.get("minecraft:carved_pumpkin");
        let mut slots = self.player_equipment_slots(p, v);
        slots.retain(|(slot, _)| *slot >= 2);
        if p.inventory.items[39].is_empty()
            && let Some(armor) = &p.cosmetic_armor
            && Some(armor[3].item) == pumpkin
        {
            slots.retain(|(slot, _)| *slot != 5);
            slots.push((5, None));
        }
        p.send(&SetEquipment {
            entity_id: p.carry.entity_id,
            slots,
        });
    }

    /// The items [`Instance::set_cosmetic_armor`] currently shows.
    pub fn cosmetic_armor(&self, u: Uuid) -> Option<&CosmeticArmor> {
        self.index(u)
            .and_then(|i| self.players[i].cosmetic_armor.as_deref())
    }
}
