//! Wind charges (`AbstractWindCharge` / `WindCharge`): bursting without block destruction or
//! explosion damage, triggering toggleable blocks, granting jump fall-damage immunity, and
//! player deflection after 5 ticks (`noDeflectTicks`).

use super::Instance;
use super::explosion::{Explosion, Interaction};
use super::projectiles::Kind;
use crate::hooks as hk;

impl Instance {
    /// `WindCharge.explode(this.position())`: used when leaving the world ceiling.
    pub(super) fn wind_charge_burst(&mut self, k: usize) {
        let pos = self.projectiles[k].pos;
        self.wind_charge_burst_at(k, pos);
    }

    /// `WindCharge.explode(Vec3 pos)` with Paper's `ExplosionPrimeEvent`.
    pub(super) fn wind_charge_burst_at(&mut self, k: usize, center: [f64; 3]) {
        let p = &self.projectiles[k];
        if !matches!(p.kind, Kind::WindCharge) {
            return;
        }
        let (id, owner) = (p.id, p.owner);
        let mut ev = hk::ExplosionPrime {
            entity: id,
            cause: hk::ExplosionCause::WindCharge,
            radius: 1.2,
            fire: false,
            cancelled: false,
        };
        self.fire(&mut ev);
        if ev.cancelled {
            return;
        }
        self.explode(Explosion {
            center,
            radius: ev.radius,
            fire: ev.fire,
            interaction: Interaction::Trigger,
            cause: hk::ExplosionCause::WindCharge,
            source: Some((id, "minecraft:wind_charge")),
            owner,
            deals_damage: false,
            knockback_multiplier: 1.22,
            immune_blocks_tag: Some("minecraft:blocks_wind_charge_explosions"),
            small_particle: "minecraft:gust_emitter_small",
            large_particle: "minecraft:gust_emitter_large",
            sound: "minecraft:entity.wind_charge.wind_burst",
            emit_block_particles: false,
            ignore_fall_damage: true,
            ..Explosion::new([0.0; 3], 0.0)
        });
    }

    /// `WindCharge.deflect`: ignored for the first 5 ticks (`noDeflectTicks`).
    pub(super) fn deflect_wind_charge(&mut self, i: usize, k: usize) {
        if self.projectiles[k].tick_count < 5 {
            return;
        }
        let p = &self.players[i];
        let (dir, owner, owner_id, pos) = (
            mc_types::mth::view_vector(p.yaw, p.pitch),
            p.uuid(),
            p.carry.entity_id,
            p.pos,
        );
        let origin = self.combat_scope(owner);
        let pr = &mut self.projectiles[k];
        // `ProjectileDeflection.AIM_DEFLECT`: deltaMovement = the deflector's look vector
        // (unit length; the incoming speed is not kept).
        pr.vel = dir;
        pr.owner = Some(owner);
        pr.origin = origin;
        pr.owner_id = owner_id;
        pr.left_owner = false;
        pr.tracker.needs_sync = true;
        self.play_sound(pos, "minecraft:entity.player.attack.nodamage", 7, 1.0, 1.0);
    }
}
