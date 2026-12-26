//! Player combat: ports of `Player.attack`, `LivingEntity.hurtServer` / `actuallyHurt`
//! (with Paper's damage modifier order and visibility rules), `LivingEntity.knockback`
//! (Paper's on-ground check), sweep attacks, fall damage, death and respawn.

use super::{Instance, Player};
use crate::effects::Effect;
use crate::hooks as hk;
use crate::item::ItemStack;
use crate::living::{EQUIPMENT, enchantments, equipped};
use crate::menu::OFFHAND;
use mc_proto::ProtocolVersion;
use mc_proto::packets::combat::*;
use mc_proto::packets::play::*;
use mc_text::Component;
use uuid::Uuid;
use vanilla_combat::damage::{Victim, breakdown};
use vanilla_combat::enchant::{Component as Ench, PostAttackEffect, PostAttackTarget};
use vanilla_combat::{DamageSource, Slot};

const PLAYER: &str = "minecraft:player";
/// `LivingEntity.invulnerableDuration`.
const INVULNERABLE_DURATION: i32 = 20;
/// `TridentItem.releaseUsing` → `startAutoSpinAttack(20, 8.0F, stack)`: while the auto-spin
/// attack is active, `Player.attack` uses `autoSpinAttackDmg` instead of the attack-damage
/// attribute.
const AUTO_SPIN_ATTACK_DAMAGE: f32 = 8.0;
/// Durability points of one hit that Unbreaking is rolled for (the most durable item has 2031).
pub(super) const MAX_DURABILITY_ROLLS: i32 = 100_000;

fn eye(p: &Player) -> [f64; 3] {
    [p.pos[0], p.pos[1] + p.eye_height(), p.pos[2]]
}

fn player_box(p: &Player) -> crate::physics::Aabb {
    crate::physics::entity_box(p.pos, 0.6, p.height())
}

/// Squared distance from a point to a box.
fn dist2_to_box(pt: [f64; 3], b: &crate::physics::Aabb) -> f64 {
    (0..3)
        .map(|k| (b[k] - pt[k]).max(0.0).max(pt[k] - b[k + 3]).powi(2))
        .sum()
}

fn mth_sin(deg: f32) -> f32 {
    (deg * std::f32::consts::PI / 180.0).sin()
}

fn mth_cos(deg: f32) -> f32 {
    (deg * std::f32::consts::PI / 180.0).cos()
}

/// One entity hit by a `PiercingWeapon` sweep or `KineticWeapon` contact check.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SpearTarget {
    Player(usize),
    Mob(usize),
    DragonPart { dragon: usize, part: usize },
}

/// The victim type for mace smash effects (`AttemptSmashAttack` and radial knockback).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SmashVictim {
    Player(Uuid),
    Mob(Uuid),
    Dragon(Uuid),
}

/// Everything `Player.attack` computes before applying damage to a non-player target.
pub(super) struct MeleeAttack {
    pub weapon: ItemStack,
    pub src: DamageSource,
    pub damage: f32,
    pub crit: bool,
    pub kb: f32,
    pub sprint_kb: bool,
    pub strong: bool,
    /// `magicBoost > 0`: the hit gets the magic-critical `EntityEvent` 5.
    pub magic_boost: bool,
    pub is_mace: bool,
    pub can_smash: bool,
    pub fall_before: f64,
}

impl Instance {
    pub(super) fn player_by_entity(&self, id: i32) -> Option<usize> {
        self.players.iter().position(|p| p.carry.entity_id == id)
    }

    /// Whether a player is close enough to click a body standing at `pos` that only games know
    /// (NPCs), with the 3 blocks of slack `canInteractWithEntity` gives.
    pub fn reaches(&self, player: Uuid, pos: [f64; 3]) -> bool {
        let Some(p) = self.index(player).map(|i| &self.players[i]) else {
            return false;
        };
        let range = p.living.attrs.value(self.globals.attrs.entity_interaction_range) + 3.0;
        dist2_to_box(eye(p), &crate::physics::entity_box(pos, 0.6, 1.8)) < range * range
    }

    // ------------------------------------------------------------ packets

    /// `ServerGamePacketListenerImpl.handleInteract` for players and non-player mobs.
    pub(super) fn interact_entity(&mut self, i: usize, pk: InteractEntity) {
        let (attack, hand) = match pk.action {
            InteractAction::Attack => (true, 0),
            InteractAction::Interact { hand } | InteractAction::InteractAt { hand, .. } => (false, hand),
        };
        let mut ev = hk::EntityInteract {
            player: self.players[i].uuid(),
            entity_id: pk.entity_id,
            attack,
            hand,
            cancelled: false,
        };
        self.fire(&mut ev);
        if ev.cancelled {
            return;
        }
        let Some(i) = self.index(ev.player) else {
            return;
        };
        if self.click_cushion(i, pk.entity_id, attack) {
            return;
        }
        if pk.action != InteractAction::Attack {
            let hand = match pk.action {
                InteractAction::Interact { hand } | InteractAction::InteractAt { hand, .. } => hand,
                InteractAction::Attack => unreachable!(),
            };
            self.use_mob(i, pk.entity_id, hand);
            return;
        }
        let Some(t) = self.player_by_entity(pk.entity_id) else {
            if let Some(a_idx) = self.index(self.players[i].uuid())
                && self
                    .globals
                    .uses
                    .piercing_weapons
                    .contains_key(&self.players[a_idx].inventory.selected_item().item)
            {
                self.piercing_jab(a_idx);
                return;
            }
            self.attack_entity(i, pk.entity_id);
            return;
        };
        let (a, b) = (&self.players[i], &self.players[t]);
        if t == i || a.game_mode == 3 || a.living.dead || b.living.dead {
            return;
        }
        if self
            .globals
            .uses
            .piercing_weapons
            .contains_key(&a.inventory.selected_item().item)
        {
            self.piercing_jab(i);
            return;
        }
        // `canInteractWithEntity(box, 3.0)`: interaction range plus a 3-block buffer.
        let range = a.living.attrs.value(self.globals.attrs.entity_interaction_range) + 3.0;
        if dist2_to_box(eye(a), &player_box(b)) >= range * range {
            return;
        }
        let mut ev = hk::PlayerAttack {
            attacker: a.uuid(),
            victim: b.uuid(),
            cancelled: false,
        };
        self.fire(&mut ev);
        if ev.cancelled {
            return;
        }
        let (Some(i), Some(t)) = (self.index(ev.attacker), self.index(ev.victim)) else {
            return;
        };
        self.attack(i, t);
    }

    /// `ServerGamePacketListenerImpl.handleClientCommand`: respawn after death.
    pub(super) fn client_command(&mut self, i: usize, c: ClientCommand) {
        if c.0 == 0 && self.players[i].living.dead {
            self.respawn(i);
        }
    }

    // ------------------------------------------------------------ attack

    fn attack_source(&self, a: usize, ty_name: &str) -> DamageSource {
        let p = &self.players[a];
        let ty = self.globals.combat.damage.index(ty_name).unwrap_or(0);
        let me = (p.carry.entity_id, PLAYER.to_owned());
        DamageSource {
            ty,
            causing: Some(me.clone()),
            direct: Some(me),
            position: Some(p.pos),
        }
    }

    /// `Player.getWeaponItem`: Riptide uses the snapshot that started the spin.
    fn attack_weapon(&self, a: usize) -> ItemStack {
        if self.players[a].spin_ticks > 0
            && let Some(item) = &self.players[a].spin_item
        {
            return item.clone();
        }
        self.players[a].inventory.selected_item().clone()
    }

    /// `ServerPlayer.getEnchantedDamage`: the weapon's damage enchantments for this target.
    fn enchanted_damage(&mut self, a: usize, damage: f32, src: &DamageSource) -> f32 {
        self.enchanted_damage_for(a, damage, src, PLAYER)
    }

    fn enchanted_damage_for(&mut self, a: usize, damage: f32, src: &DamageSource, target_type: &str) -> f32 {
        let weapon = self.attack_weapon(a);
        let tool = self.globals.items.info(weapon.item).name.clone();
        let g = self.globals.clone();
        let mut rnd = || self.rng.next_f32();
        g.combat.modify(
            Ench::Damage,
            enchantments(&weapon),
            damage,
            target_type,
            Some(PLAYER),
            Some((src.ty, true)),
            Some(&tool),
            &mut rnd,
        )
    }

    /// Computes player melee attack parameters against a non-player entity (`Mob` or
    /// `EnderDragonPart`), including mace smash bonuses and the attack visual flags.
    pub(super) fn melee_attack_params(&mut self, a: usize, target_type: &str) -> Option<MeleeAttack> {
        let g = self.globals.clone();
        let at = &g.attrs;
        let weapon = self.attack_weapon(a);
        let is_mace = g.items.info(weapon.item).name == "minecraft:mace";
        let ap = &self.players[a];
        let can_smash = is_mace && ap.living.fall_distance > 1.5 && !ap.gliding();
        let src = self.attack_source(
            a,
            if can_smash {
                "minecraft:mace_smash"
            } else {
                "minecraft:player_attack"
            },
        );
        let mut f = if self.players[a].spin_ticks > 0 {
            AUTO_SPIN_ATTACK_DAMAGE
        } else {
            self.players[a].living.attrs.value(at.attack_damage) as f32
        };
        let strength = self.players[a].living.attack_strength(at, 0.5);
        let f1 = strength * (self.enchanted_damage_for(a, f, &src, target_type) - f);
        f *= 0.2 + strength * strength * 0.8;
        if f <= 0.0 && f1 <= 0.0 {
            return None;
        }
        let strong = strength > 0.9;
        let sprint_kb = self.players[a].sprinting && strong;
        let fall_before = self.players[a].living.fall_distance;
        // `Player.attack` adds `Item.getAttackDamageBonus` before the critical multiplier.
        if can_smash {
            f += self.mace_smash_bonus(&weapon, &src, target_type, fall_before);
        }
        // Only `LivingEntity` targets can be critical hits (`EnderDragonPart` resolves to the
        // parent dragon for the smash, but is not one).
        let crit = strong && target_type != "minecraft:ender_dragon" && self.can_critical_attack(a);
        if crit {
            f *= 1.5;
        }
        let base_kb = self.players[a].living.attrs.value(at.attack_knockback) as f32;
        let tool = g.items.info(weapon.item).name.clone();
        let mut rnd = || self.rng.next_f32();
        let kb = g.combat.modify(
            Ench::Knockback,
            enchantments(&weapon),
            base_kb,
            target_type,
            Some(PLAYER),
            Some((src.ty, true)),
            Some(&tool),
            &mut rnd,
        ) / 2.0
            + if sprint_kb { 0.5 } else { 0.0 };
        Some(MeleeAttack {
            weapon,
            src,
            damage: f + f1,
            crit,
            kb,
            sprint_kb,
            strong,
            magic_boost: f1 > 0.0,
            is_mace,
            can_smash,
            fall_before,
        })
    }

    /// `Player.canCriticalAttack` without the target check.
    fn can_critical_attack(&self, a: usize) -> bool {
        let p = &self.players[a];
        p.living.fall_distance > 0.0
            && !p.on_ground
            && !p.sprinting
            && !self.on_climbable(a)
            && !self.in_water(a)
            && self.effect_amp(a, "minecraft:blindness").is_none()
    }

    /// `MaceItem.getAttackDamageBonus`: the smash bonus by fall distance plus `Density`.
    fn mace_smash_bonus(
        &mut self,
        weapon: &ItemStack,
        src: &DamageSource,
        target_type: &str,
        fall: f64,
    ) -> f32 {
        let g = self.globals.clone();
        let base = if fall <= 3.0 {
            4.0 * fall
        } else if fall <= 8.0 {
            12.0 + 2.0 * (fall - 3.0)
        } else {
            22.0 + fall - 8.0
        } as f32;
        let mut rnd = || self.rng.next_f32();
        let density = g.combat.modify(
            Ench::SmashDamagePerFallenBlock,
            enchantments(weapon),
            0.0,
            target_type,
            Some(PLAYER),
            Some((src.ty, true)),
            Some(&g.items.info(weapon.item).name),
            &mut rnd,
        );
        base + density * fall as f32
    }

    pub(super) fn finish_melee_attack(&mut self, a: usize, entity_id: i32, atk: &MeleeAttack) {
        let g = self.globals.clone();
        self.players[a].living.attack_ticker = if self.players[a].combat_rules.is_some_and(|r| r.combo) {
            100
        } else {
            0
        };
        // `Player.causeExtraKnockback` scales the attacker's motion and clears sprint whenever
        // the knockback amount is positive (sprinting or Knockback/attack-knockback).
        if atk.kb > 0.0 {
            let ap = &mut self.players[a];
            ap.living.velocity = [
                ap.living.velocity[0] * 0.6,
                ap.living.velocity[1],
                ap.living.velocity[2] * 0.6,
            ];
            ap.sprinting = false;
        }
        let pos = self.players[a].pos;
        if atk.crit {
            self.play_sound(pos, "minecraft:entity.player.attack.crit", 7, 1.0, 1.0);
            self.animate_for_trackers(a, entity_id, 4);
        } else {
            let sound = if atk.strong {
                "minecraft:entity.player.attack.strong"
            } else {
                "minecraft:entity.player.attack.weak"
            };
            self.play_sound(pos, sound, 7, 1.0, 1.0);
        }
        if atk.magic_boost {
            self.animate_for_trackers(a, entity_id, 5);
        }
        let attacker = self.players[a].uuid();
        self.post_attack_mob(entity_id, &atk.src, Some(&atk.weapon));
        let Some(a) = self.index(attacker) else { return };
        if let Some((per_hit, _)) = g.combat.weapon(atk.weapon.item.0)
            && self.players[a].game_mode != 1
            && self.players[a].spin_ticks == 0
        {
            self.damage_held(a, per_hit);
        }
        self.players[a].living.add_exhaustion(0.1);
    }

    /// `ProjectileUtil.getHitEntitiesAlong` for `PiercingWeapon` and `KineticWeapon`.
    /// Returns matching targets within `[min_reach, max_reach]` along the attacker's
    /// eye-to-look ray, clipped by block collision shapes and filtered by visibility.
    /// `mob_factor` only applies when a mob uses the item, never for a player attacker.
    fn spear_sweep_targets(&self, a: usize, range: &crate::consume::AttackRange) -> Vec<SpearTarget> {
        let p = &self.players[a];
        let attacker = p.uuid();
        let eye = eye(p);
        let look = mc_types::mth::view_vector(p.yaw, p.pitch);
        let (min_r, max_r) = if p.game_mode == 1 {
            (range.min_creative_reach as f64, range.max_creative_reach as f64)
        } else {
            (range.min_reach as f64, range.max_reach as f64)
        };
        let forward =
            (look[0] * p.last_move[0] + look[1] * p.last_move[1] + look[2] * p.last_move[2]).max(0.0);
        let min_vec = [
            eye[0] + look[0] * min_r,
            eye[1] + look[1] * min_r,
            eye[2] + look[2] * min_r,
        ];
        let mut max_vec = [
            eye[0] + look[0] * (max_r + forward),
            eye[1] + look[1] * (max_r + forward),
            eye[2] + look[2] * (max_r + forward),
        ];
        if let Some((hit_pt, _, _)) =
            crate::physics::clip_blocks(&self.world, &self.maps.blocks, eye, max_vec)
        {
            let d_hit2: f64 = (0..3).map(|k| (hit_pt[k] - eye[k]).powi(2)).sum();
            let d_min2: f64 = (0..3).map(|k| (min_vec[k] - eye[k]).powi(2)).sum();
            if d_hit2 < d_min2 {
                return Vec::new();
            }
            max_vec = hit_pt;
        }
        let margin = range.hitbox_margin as f64;
        let hits_box = |bb: &crate::physics::Aabb| {
            let inside = (0..3).all(|k| min_vec[k] >= bb[k] && min_vec[k] <= bb[k + 3]);
            if inside || crate::physics::segment_box(min_vec, max_vec, bb).is_some() {
                return true;
            }
            margin > 0.0
                && crate::physics::segment_box(
                    min_vec,
                    max_vec,
                    &crate::physics::inflate(*bb, margin, margin, margin),
                )
                .is_some()
        };
        let mut out = Vec::new();
        for (idx, o) in self.players.iter().enumerate() {
            if idx == a || o.living.dead || o.game_mode == 3 || o.hidden_from.contains(&attacker) {
                continue;
            }
            if hits_box(&player_box(o)) {
                out.push(SpearTarget::Player(idx));
            }
        }
        for (idx, m) in self.mobs.iter().enumerate() {
            if m.removed || m.dead {
                continue;
            }
            if hits_box(&m.bounding_box()) {
                out.push(SpearTarget::Mob(idx));
            }
        }
        for (di, d) in self.dragons.iter().enumerate() {
            if d.removed || d.phase == super::dragon::DragonPhase::Dying {
                continue;
            }
            for (pi, part) in d.parts.iter().enumerate() {
                if hits_box(&part.bounding_box()) {
                    out.push(SpearTarget::DragonPart { dragon: di, part: pi });
                }
            }
        }
        out
    }

    fn stab_attack_target(
        &mut self,
        a: usize,
        target: SpearTarget,
        damage_amount: f32,
        do_damage: bool,
        do_knockback: bool,
        dismount: bool,
    ) -> bool {
        match target {
            SpearTarget::Player(t) => {
                self.stab_attack(a, t, damage_amount, do_damage, do_knockback, dismount)
            }
            SpearTarget::Mob(k) => self.stab_attack_mob(a, k, damage_amount, do_damage, do_knockback),
            SpearTarget::DragonPart { dragon, part } => {
                self.stab_attack_dragon(a, dragon, part, damage_amount, do_damage, do_knockback)
            }
        }
    }

    /// `LivingEntity.stabAttack`: applies spear damage (with enchantments), optional knockback,
    /// and durability cost.
    fn stab_attack(
        &mut self,
        a: usize,
        t: usize,
        damage_amount: f32,
        do_damage: bool,
        do_knockback: bool,
        _dismount: bool,
    ) -> bool {
        let g = self.globals.clone();
        let weapon = self.players[a].inventory.selected_item().clone();
        let src = self.attack_source(a, "minecraft:spear");
        let tool = g.items.info(weapon.item).name.clone();
        let mut rnd = || self.rng.next_f32();
        let dmg = g.combat.modify(
            Ench::Damage,
            enchantments(&weapon),
            damage_amount,
            PLAYER,
            Some(PLAYER),
            Some((src.ty, true)),
            Some(&tool),
            &mut rnd,
        );
        let victim = self.players[t].uuid();
        let attacker = self.players[a].uuid();
        let before = self.players[t].living.velocity;
        let landed = do_damage && self.hurt(t, src.clone(), dmg);
        if do_knockback
            && let Some(a) = self.index(attacker)
            && let Some(t) = self.index(victim)
        {
            let base_kb = self.players[a].living.attrs.value(g.attrs.attack_knockback) as f32;
            let mut rnd = || self.rng.next_f32();
            let extra = g.combat.modify(
                Ench::Knockback,
                enchantments(&weapon),
                base_kb,
                PLAYER,
                Some(PLAYER),
                Some((src.ty, true)),
                Some(&tool),
                &mut rnd,
            ) / 2.0;
            let yaw = self.players[a].yaw;
            self.knockback(t, 0.4 + extra as f64, mth_sin(yaw) as f64, -mth_cos(yaw) as f64);
            // A stab's own knockback is sent even when no damage landed with it.
            if self.players[t].living.velocity != before {
                let vel = self.players[t].living.velocity;
                let vp = &mut self.players[t];
                vp.send(&SetEntityMotion {
                    id: vp.carry.entity_id,
                    velocity: vel,
                });
                vp.living.hurt_marked = false;
                self.notify_guard_velocity(t, vel);
                self.players[t].living.velocity = before;
            }
        }
        if landed {
            self.post_attack_player(victim, &src, Some(&weapon));
        }
        if landed
            && let Some(a) = self.index(attacker)
            && self.players[a].game_mode != 1
        {
            self.damage_held(a, 1);
        }
        landed || do_knockback
    }

    /// `stabAttack` for a mob target: damage (and `Damage`/`Knockback` enchantments), standalone
    /// knockback when `deals_knockback`, and durability.
    fn stab_attack_mob(
        &mut self,
        a: usize,
        k: usize,
        damage_amount: f32,
        do_damage: bool,
        do_knockback: bool,
    ) -> bool {
        let g = self.globals.clone();
        let Some((target_type, target_uuid, target_id)) = self
            .mobs
            .get(k)
            .filter(|m| !m.removed && !m.dead)
            .map(|m| (m.kind.entity_type(), m.uuid, m.id))
        else {
            return false;
        };
        let weapon = self.players[a].inventory.selected_item().clone();
        let src = self.attack_source(a, "minecraft:spear");
        let tool = g.items.info(weapon.item).name.clone();
        let mut rnd = || self.rng.next_f32();
        let dmg = g.combat.modify(
            Ench::Damage,
            enchantments(&weapon),
            damage_amount,
            target_type,
            Some(PLAYER),
            Some((src.ty, true)),
            Some(&tool),
            &mut rnd,
        );
        let attacker = self.players[a].uuid();
        let landed =
            do_damage && self.hurt_mob(k, src.clone(), dmg, None, Some(attacker), Some(weapon.clone()));
        if do_knockback {
            let base_kb = self.players[a].living.attrs.value(g.attrs.attack_knockback) as f32;
            let mut rnd = || self.rng.next_f32();
            let extra = g.combat.modify(
                Ench::Knockback,
                enchantments(&weapon),
                base_kb,
                target_type,
                Some(PLAYER),
                Some((src.ty, true)),
                Some(&tool),
                &mut rnd,
            ) / 2.0;
            let yaw = self.players[a].yaw;
            self.knockback_mob_by_uuid(
                target_uuid,
                0.4 + extra as f64,
                [mth_sin(yaw) as f64, 0.0, -mth_cos(yaw) as f64],
            );
        }
        if landed {
            self.post_attack_mob(target_id, &src, Some(&weapon));
        }
        if landed
            && let Some(a) = self.index(attacker)
            && self.players[a].game_mode != 1
        {
            self.damage_held(a, 1);
        }
        landed || do_knockback
    }

    /// `stabAttack` for an `EnderDragonPart` target: the part's damage scaling is applied by
    /// `hurt_dragon_part` (`EnderDragonPart` is not a `LivingEntity`).
    fn stab_attack_dragon(
        &mut self,
        a: usize,
        dragon: usize,
        part: usize,
        damage_amount: f32,
        do_damage: bool,
        do_knockback: bool,
    ) -> bool {
        let g = self.globals.clone();
        if self.dragons.get(dragon).is_none_or(|d| d.removed) {
            return false;
        }
        let weapon = self.players[a].inventory.selected_item().clone();
        let src = self.attack_source(a, "minecraft:spear");
        let tool = g.items.info(weapon.item).name.clone();
        let mut rnd = || self.rng.next_f32();
        let dmg = g.combat.modify(
            Ench::Damage,
            enchantments(&weapon),
            damage_amount,
            "minecraft:ender_dragon",
            Some(PLAYER),
            Some((src.ty, true)),
            Some(&tool),
            &mut rnd,
        );
        let attacker = self.players[a].uuid();
        let landed = do_damage && self.hurt_dragon_part(dragon, part, src, dmg);
        if landed
            && let Some(a) = self.index(attacker)
            && self.players[a].game_mode != 1
        {
            self.damage_held(a, 1);
        }
        landed || do_knockback
    }

    /// Applies mob knockback by UUID (used when knockback is requested without damage).
    pub(super) fn knockback_mob_by_uuid(&mut self, uuid: Uuid, strength: f64, dir: [f64; 3]) {
        let Some(k) = self
            .mobs
            .iter()
            .position(|m| m.uuid == uuid && !m.removed && !m.dead)
        else {
            return;
        };
        let kb_res = self.mobs[k].kind.knockback_resistance();
        if kb_res >= 1.0 || strength <= 0.0 {
            return;
        }
        let s = strength * (1.0 - kb_res);
        let mut x = dir[0];
        let mut z = dir[2];
        while x * x + z * z < 1.0E-5 {
            x = (self.rng.next_f32() as f64 - self.rng.next_f32() as f64) * 0.01;
            z = (self.rng.next_f32() as f64 - self.rng.next_f32() as f64) * 0.01;
        }
        let norm = (x * x + z * z).sqrt();
        let mob = &mut self.mobs[k];
        mob.vel[0] = mob.vel[0] / 2.0 - x / norm * s;
        mob.vel[2] = mob.vel[2] / 2.0 - z / norm * s;
        if mob.on_ground {
            mob.vel[1] = (mob.vel[1] / 2.0 + s).min(0.4);
        }
        mob.knocked = true;
        mob.tracker.needs_sync = true;
        let vel = mob.vel;
        let id = mob.id;
        for o in &self.players {
            if self.mobs[k].seen_by.contains(&o.uuid()) {
                o.send(&SetEntityMotion { id, velocity: vel });
            }
        }
    }

    /// `PiercingWeapon.attack` + `Player.lungeForwardMaybe` on jab (`DigAction::Stab` or attack).
    pub(super) fn piercing_jab(&mut self, a: usize) {
        let g = self.globals.clone();
        let p = &self.players[a];
        if p.game_mode == 3 || p.living.dead {
            return;
        }
        let weapon = p.inventory.selected_item().clone();
        let Some(pw) = g.uses.piercing_weapons.get(&weapon.item).cloned() else {
            return;
        };
        if let Some(&min_charge) = g.uses.min_attack_charge.get(&weapon.item)
            && p.living.attack_strength(&g.attrs, 5.0) < min_charge
        {
            return;
        }
        let range = g
            .uses
            .attack_ranges
            .get(&weapon.item)
            .copied()
            .unwrap_or(crate::consume::AttackRange {
                min_reach: 0.0,
                max_reach: p.living.attrs.value(g.attrs.entity_interaction_range) as f32,
                min_creative_reach: 0.0,
                max_creative_reach: p.living.attrs.value(g.attrs.entity_interaction_range) as f32,
                hitbox_margin: 0.0,
                mob_factor: 1.0,
            });
        let attacker = p.uuid();
        let dmg = p.living.attrs.value(g.attrs.attack_damage) as f32;
        let targets = self.spear_sweep_targets(a, &range);
        let mut hit = false;
        for target in targets {
            let Some(a) = self.index(attacker) else { return };
            hit |= self.stab_attack_target(a, target, dmg, true, pw.deals_knockback, pw.dismounts);
        }
        let Some(a) = self.index(attacker) else { return };
        self.players[a].living.attack_ticker = if self.players[a].combat_rules.is_some_and(|r| r.combo) {
            100
        } else {
            0
        };
        // `Lunge` enchantment (`minecraft:post_piercing_attack`).
        let lunge_lvl = crate::mining::enchantment_level(&weapon, "minecraft:lunge");
        if lunge_lvl > 0 {
            let in_water = self.in_water(a);
            let can_lunge = {
                let p = &self.players[a];
                !in_water && !p.gliding() && (p.living.food > 6 || p.game_mode == 1)
            };
            if can_lunge {
                let look = mc_types::mth::view_vector(self.players[a].yaw, self.players[a].pitch);
                let h = (look[0] * look[0] + look[2] * look[2]).sqrt();
                if h > 1.0E-7 {
                    let mag = 0.458 * lunge_lvl as f64;
                    let p = &mut self.players[a];
                    p.living.velocity[0] += look[0] / h * mag;
                    p.living.velocity[2] += look[2] / h * mag;
                    p.send(&SetEntityMotion {
                        id: p.carry.entity_id,
                        velocity: p.living.velocity,
                    });
                    let vel = p.living.velocity;
                    if !p.living.hurt_marked {
                        self.notify_guard_velocity(a, vel);
                    }
                }
                if self.players[a].game_mode != 1 {
                    self.players[a].living.add_exhaustion(4.0 * lunge_lvl as f32);
                    self.damage_held(a, 1);
                }
                let sound = match lunge_lvl {
                    1 => "minecraft:item.spear.lunge_1",
                    2 => "minecraft:item.spear.lunge_2",
                    _ => "minecraft:item.spear.lunge_3",
                };
                self.play_sound(self.players[a].pos, sound, 7, 1.0, 1.0);
            }
        }
        let Some(a) = self.index(attacker) else { return };
        let apos = self.players[a].pos;
        if hit && let Some(s) = &pw.hit_sound {
            self.play_sound(apos, s, 7, 1.0, 1.0);
        }
        if let Some(s) = &pw.sound {
            self.play_sound(apos, s, 7, 1.0, 1.0);
        }
        let entity_id = self.players[a].carry.entity_id;
        self.animate_for_trackers(a, entity_id, 0);
    }

    /// `KineticWeapon.damageEntities`: charge attack while holding right-click.
    pub(super) fn tick_kinetic_weapon(&mut self, a: usize, elapsed: i32, _hand: i32, weapon: &ItemStack) {
        let g = self.globals.clone();
        let Some(kw) = g.uses.kinetic_weapons.get(&weapon.item).cloned() else {
            return;
        };
        if elapsed < kw.delay_ticks {
            return;
        }
        let t = elapsed - kw.delay_ticks;
        let p = &self.players[a];
        let attacker = p.uuid();
        let attacker_id = p.carry.entity_id;
        let look = mc_types::mth::view_vector(p.yaw, p.pitch);
        let attacker_speed: f64 = (0..3).map(|k| look[k] * p.last_move[k] * 20.0).sum();
        let range = g
            .uses
            .attack_ranges
            .get(&weapon.item)
            .copied()
            .unwrap_or(crate::consume::AttackRange {
                min_reach: 0.0,
                max_reach: p.living.attrs.value(g.attrs.entity_interaction_range) as f32,
                min_creative_reach: 0.0,
                max_creative_reach: p.living.attrs.value(g.attrs.entity_interaction_range) as f32,
                hitbox_margin: 0.0,
                mob_factor: 1.0,
            });
        // `Player.attack_damage` base attribute (without weapon modifier or read `getAttributeBaseValue`).
        let base_attr = self.players[a].living.attrs.base(g.attrs.attack_damage) as f32;
        let candidates: Vec<(SpearTarget, i32, [f64; 3])> = self
            .spear_sweep_targets(a, &range)
            .into_iter()
            .filter_map(|target| match target {
                SpearTarget::Player(idx) => {
                    let o = self.players.get(idx)?;
                    Some((target, o.carry.entity_id, o.last_move))
                }
                SpearTarget::Mob(idx) => {
                    let m = self.mobs.get(idx)?;
                    Some((target, m.id, m.vel))
                }
                // `KineticWeapon.damageEntities` resolves an `EnderDragonPart` to its parent
                // dragon before checking the cooldown and reading the target's motion.
                SpearTarget::DragonPart { dragon, .. } => {
                    let d = self.dragons.get(dragon)?;
                    Some((target, d.id, d.vel))
                }
            })
            .collect();
        let mut any_hit = false;
        for (target, target_id, target_move) in candidates {
            let Some(a) = self.index(attacker) else { return };
            if self.players[a]
                .stabbed_entities
                .get(&target_id)
                .is_some_and(|&at| self.ticks.saturating_sub(at) < kw.contact_cooldown_ticks as u64)
            {
                continue;
            }
            let target_speed: f64 = (0..3).map(|k| look[k] * target_move[k] * 20.0).sum();
            let rel = (attacker_speed - target_speed).max(0.0);
            let do_dismount = kw
                .dismount_conditions
                .is_some_and(|c| c.test(t, attacker_speed, rel));
            let do_kb = kw
                .knockback_conditions
                .is_some_and(|c| c.test(t, attacker_speed, rel));
            let do_dmg = kw
                .damage_conditions
                .is_some_and(|c| c.test(t, attacker_speed, rel));
            if !(do_dismount || do_kb || do_dmg) {
                continue;
            }
            self.players[a].stabbed_entities.insert(target_id, self.ticks);
            let dmg = base_attr + (rel * kw.damage_multiplier as f64).floor() as f32;
            any_hit |= self.stab_attack_target(a, target, dmg, do_dmg, do_kb, do_dismount);
        }
        if any_hit && let Some(a) = self.index(attacker) {
            let ev = EntityEvent {
                entity_id: attacker_id,
                event: 2, // EntityEvent.KINETIC_HIT
            };
            self.players[a].send(&ev);
            for o in &self.players {
                if self.players[a].seen_by.contains(&o.uuid()) {
                    o.send(&ev);
                }
            }
            if let Some(s) = &kw.hit_sound {
                self.play_sound(self.players[a].pos, s, 7, 1.0, 1.0);
            }
        }
    }

    /// `Player.attack`.
    pub(super) fn attack(&mut self, a: usize, t: usize) {
        let g = self.globals.clone();
        let at = &g.attrs;
        // Paper: hidden players cannot be hit.
        if self.players[t].hidden_from.contains(&self.players[a].uuid()) {
            return;
        }
        {
            let ap = &self.players[a];
            let tp = &self.players[t];
            let attack_ctx = crate::guard::AttackContext {
                attacker: ap.uuid(),
                target: tp.uuid(),
                attacker_eye: eye(ap),
                target_box: player_box(tp),
                creative: ap.game_mode == 1,
                reach_attribute: ap.living.attrs.value(at.entity_interaction_range),
                world: &self.world,
                blocks: &self.maps.blocks,
            };
            if !self.guard.attack(&attack_ctx) {
                return;
            }
        }
        let weapon = self.attack_weapon(a);
        let is_mace = g.items.info(weapon.item).name == "minecraft:mace";
        let ap = &self.players[a];
        let can_smash = is_mace && ap.living.fall_distance > 1.5 && !ap.gliding();
        let src = self.attack_source(
            a,
            if can_smash {
                "minecraft:mace_smash"
            } else {
                "minecraft:player_attack"
            },
        );
        let mut f = if self.players[a].spin_ticks > 0 {
            AUTO_SPIN_ATTACK_DAMAGE
        } else {
            self.players[a].living.attrs.value(at.attack_damage) as f32
        };
        let strength = self.players[a].living.attack_strength(at, 0.5);
        let f1 = strength * (self.enchanted_damage(a, f, &src) - f);
        f *= 0.2 + strength * strength * 0.8;
        let attacker = self.players[a].uuid();
        let attacker_pos = self.players[a].pos;
        if f <= 0.0 && f1 <= 0.0 {
            return;
        }
        let strong = strength > 0.9;
        let sprint_kb = self.players[a].sprinting && strong;
        if sprint_kb {
            self.play_sound(
                attacker_pos,
                "minecraft:entity.player.attack.knockback",
                7,
                1.0,
                1.0,
            );
        }
        let fall_before = self.players[a].living.fall_distance;
        // `Player.attack` adds `Item.getAttackDamageBonus` before the critical multiplier.
        if can_smash {
            f += self.mace_smash_bonus(&weapon, &src, PLAYER, fall_before);
        }
        let crit = strong && self.can_critical_attack(a);
        if crit {
            f *= 1.5;
        }
        let f2 = f + f1;
        let ap = &self.players[a];
        let horizontal = ap.last_move[0] * ap.last_move[0] + ap.last_move[2] * ap.last_move[2];
        let speed = ap.living.attrs.value(at.movement_speed) * 2.5;
        let sweep = strong
            && !crit
            && !sprint_kb
            && ap.on_ground
            && horizontal < speed * speed
            && g.combat
                .item_in_tag(&g.items.info(weapon.item).name, "minecraft:swords");
        let victim = self.players[t].uuid();
        let before = self.players[t].living.velocity;
        if !self.hurt(t, src.clone(), f2) {
            self.play_sound(
                attacker_pos,
                "minecraft:entity.player.attack.nodamage",
                7,
                1.0,
                1.0,
            );
            return;
        }
        let (Some(a), Some(t)) = (self.index(attacker), self.index(victim)) else {
            return;
        };
        // causeExtraKnockback: attack knockback attribute + Knockback enchantment, +0.5 sprinting.
        let base_kb = self.players[a].living.attrs.value(at.attack_knockback) as f32;
        let tool = g.items.info(weapon.item).name.clone();
        let mut rnd = || self.rng.next_f32();
        let kb = g.combat.modify(
            Ench::Knockback,
            enchantments(&weapon),
            base_kb,
            PLAYER,
            Some(PLAYER),
            Some((src.ty, true)),
            Some(&tool),
            &mut rnd,
        ) / 2.0
            + if sprint_kb { 0.5 } else { 0.0 };
        let yaw = self.players[a].yaw;
        if kb > 0.0 {
            self.knockback(t, kb as f64, mth_sin(yaw) as f64, -mth_cos(yaw) as f64);
            let ap = &mut self.players[a];
            ap.living.velocity = [
                ap.living.velocity[0] * 0.6,
                ap.living.velocity[1],
                ap.living.velocity[2] * 0.6,
            ];
            ap.sprinting = false;
        }
        // A knocked-back player hears about it now; the server keeps its own velocity.
        if self.players[t].living.hurt_marked {
            let vel = self.players[t].living.velocity;
            let vp = &mut self.players[t];
            vp.send(&SetEntityMotion {
                id: vp.carry.entity_id,
                velocity: vel,
            });
            vp.living.hurt_marked = false;
            self.notify_guard_velocity(t, vel);
            self.players[t].living.velocity = before;
        }
        if sweep {
            self.sweep(a, t, f, &src, strength);
        }
        if is_mace {
            self.mace_smash_effects(a, SmashVictim::Player(victim), &weapon, can_smash, fall_before);
        }
        let Some(a) = self.index(attacker) else { return };
        let Some(t) = self.index(victim) else { return };
        // attackVisualEffects
        let target_id = self.players[t].carry.entity_id;
        if crit {
            self.play_sound(attacker_pos, "minecraft:entity.player.attack.crit", 7, 1.0, 1.0);
            self.animate_for_trackers(a, target_id, 4);
        }
        if !crit && !sweep {
            let s = if strong {
                "minecraft:entity.player.attack.strong"
            } else {
                "minecraft:entity.player.attack.weak"
            };
            self.play_sound(attacker_pos, s, 7, 1.0, 1.0);
        }
        if f1 > 0.0 {
            self.animate_for_trackers(a, target_id, 5);
        }
        // itemAttackInteraction: post-attack enchantments (Fire Aspect, Thorns), then the weapon
        // wears; combat exhaustion 0.1 (Spigot).
        self.post_attack_player(victim, &src, Some(&weapon));
        let Some(a) = self.index(attacker) else { return };
        if let Some((per_hit, _)) = g.combat.weapon(weapon.item.0)
            && self.players[a].game_mode != 1
            && self.players[a].spin_ticks == 0
        {
            self.damage_held(a, per_hit);
        }
        self.players[a].living.add_exhaustion(0.1);
    }

    /// `Player.doSweepAttack`.
    fn sweep(&mut self, a: usize, t: usize, damage: f32, src: &DamageSource, strength: f32) {
        let g = self.globals.clone();
        self.play_sound(
            self.players[a].pos,
            "minecraft:entity.player.attack.sweep",
            7,
            1.0,
            1.0,
        );
        let ratio = self.players[a].living.attrs.value(g.attrs.sweeping_damage_ratio) as f32;
        let base = 1.0 + ratio * damage;
        let area = crate::physics::inflate(player_box(&self.players[t]), 1.0, 0.25, 1.0);
        let (me, target) = (self.players[a].uuid(), self.players[t].uuid());
        let apos = self.players[a].pos;
        let candidates: Vec<Uuid> = self
            .players
            .iter()
            .filter(|o| {
                let u = o.uuid();
                u != me
                    && u != target
                    && !o.living.dead
                    && !o.hidden_from.contains(&me)
                    && crate::physics::intersects(&area, &player_box(o))
                    && (0..3).map(|k| (o.pos[k] - apos[k]).powi(2)).sum::<f64>() < 9.0
            })
            .map(Player::uuid)
            .collect();
        let yaw = self.players[a].yaw;
        let weapon = self.attack_weapon(a);
        for u in candidates {
            let Some(a) = self.index(me) else { return };
            let dmg = self.enchanted_damage(a, base, src) * strength;
            let Some(o) = self.index(u) else { continue };
            if self.hurt(o, src.clone(), dmg) {
                if let Some(o) = self.index(u) {
                    self.knockback(o, 0.4, mth_sin(yaw) as f64, -mth_cos(yaw) as f64);
                }
                self.post_attack_player(u, src, Some(&weapon));
            }
        }
        // Sweep particles go with the sound; the particle packet arrives with P4 effects.
    }

    fn animate_for_trackers(&self, from: usize, entity_id: i32, action: u8) {
        let p = &self.players[from];
        let pk = Animate { entity_id, action };
        p.send(&pk);
        for o in &self.players {
            if p.seen_by.contains(&o.uuid()) {
                o.send(&pk);
            }
        }
    }

    // ------------------------------------------------------------ damage

    /// `LivingEntity.knockback` with Paper's on-ground check.
    pub(super) fn knockback(&mut self, t: usize, strength: f64, mut x: f64, mut z: f64) {
        let g = self.globals.clone();
        let p = &self.players[t];
        let strength = strength * (1.0 - p.living.attrs.value(g.attrs.knockback_resistance));
        if strength <= 0.0 {
            return;
        }
        while x * x + z * z < 1.0E-5 {
            x = (self.rng.next_f32() as f64 - self.rng.next_f32() as f64) * 0.01;
            z = (self.rng.next_f32() as f64 - self.rng.next_f32() as f64) * 0.01;
        }
        let len = (x * x + z * z).sqrt();
        let (kx, kz) = (x / len * strength, z / len * strength);
        let p = &mut self.players[t];
        let v = p.living.velocity;
        let on_ground = p.on_ground || p.living.collided_below;
        p.living.velocity = [
            v[0] / 2.0 - kx,
            if on_ground {
                (v[1] / 2.0 + strength).min(0.4)
            } else {
                v[1]
            },
            v[2] / 2.0 - kz,
        ];
        // `LivingEntity.knockback` only sets `needsSync`: the player hears about its velocity
        // when `hurt` marks it, so extra knockback on a hit that only added damage inside the
        // invulnerability frames stays on the server.
        p.tracker.needs_sync = true;
    }

    /// `LivingEntity.hurtServer` for a player victim. Returns whether the hit landed.
    pub fn hurt(&mut self, t: usize, src: DamageSource, amount: f32) -> bool {
        self.damage_cancelled = false;
        let g = self.globals.clone();
        let c = &g.combat;
        let attacker = src
            .causing
            .as_ref()
            .and_then(|(id, _)| self.player_by_entity(*id));
        // Paper: no damage between players who cannot see each other.
        if let Some(a) = attacker
            && self.players[t].hidden_from.contains(&self.players[a].uuid())
        {
            return false;
        }
        let p = &self.players[t];
        // `isInvulnerableTo`: creative and spectator players (unless the damage bypasses it).
        if (p.game_mode == 1 || p.game_mode == 3)
            && !c.damage.has_tag(src.ty, "minecraft:bypasses_invulnerability")
        {
            return false;
        }
        // `!hasClientLoaded()`: invulnerable until the client loaded the world (or 60 ticks).
        if p.living.dead || p.living.health <= 0.0 || p.load_timer > 0 {
            return false;
        }
        if c.damage.has_tag(src.ty, "minecraft:is_fire")
            && self.effect_amp(t, "minecraft:fire_resistance").is_some()
        {
            return false;
        }
        let p = &self.players[t];
        let mut amount = if amount.is_finite() {
            amount.max(0.0)
        } else {
            f32::MAX
        };
        // `Player.hurtServer`: difficulty scaling (`DamageSource.scalesWithDifficulty`).
        let scales = match c.damage.types[src.ty].scaling.as_str() {
            "always" => true,
            "when_caused_by_living_non_player" => src
                .causing
                .as_ref()
                .is_some_and(|(_, ty)| ty != PLAYER && c.living_types.contains(ty)),
            _ => false,
        };
        if scales {
            match self.profile.difficulty {
                0 => amount = 0.0,
                1 => amount = (amount / 2.0 + 1.0).min(amount),
                3 => amount = amount * 3.0 / 2.0,
                _ => {}
            }
            if amount == 0.0 {
                return false;
            }
        }
        let frames = !p.combat_rules.is_some_and(|r| r.combo)
            && p.living.invulnerable_time as f32 > INVULNERABLE_DURATION as f32 / 2.0
            && !c.damage.has_tag(src.ty, "minecraft:bypasses_cooldown");
        if frames && amount <= p.living.last_hurt {
            return false;
        }
        let victim = p.uuid();
        let last = if frames { p.living.last_hurt } else { 0.0 };
        let mut base = amount;
        let mut b = self.damage_breakdown(t, &src, base, last);
        let ty_name = c.damage.types[src.ty].name.clone();
        let mut ev = hk::EntityDamage {
            victim,
            attacker: attacker.map(|a| self.players[a].uuid()),
            damage_type: ty_name,
            damage: base,
            final_damage: b.final_damage(),
            cancelled: false,
        };
        self.fire(&mut ev);
        let Some(t) = self.index(victim) else { return false };
        if ev.cancelled {
            self.damage_cancelled = true;
            return false;
        }
        if ev.damage != base {
            base = if ev.damage.is_finite() {
                ev.damage.max(0.0)
            } else {
                f32::MAX
            };
            b = self.damage_breakdown(t, &src, base, last);
        }
        // actuallyHurt: the attacker's cooldown resets after the event (Paper order). Thorns
        // is not an attack of its wearer.
        if src.is_direct()
            && c.damage.types[src.ty].name != "minecraft:thorns"
            && let Some(a) = src
                .causing
                .as_ref()
                .and_then(|(id, _)| self.player_by_entity(*id))
        {
            self.players[a].living.attack_ticker = if self.players[a].combat_rules.is_some_and(|r| r.combo) {
                100
            } else {
                0
            };
        }
        let final_damage = b.final_damage();
        let was_blocked = b.blocking < 0.0;
        if was_blocked {
            self.shield_effects(t, &src, -b.blocking);
        }
        let Some(t) = self.index(victim) else { return false };
        if !c.damage.has_tag(src.ty, "minecraft:bypasses_armor") {
            let armor_damage = b.base + b.invulnerability + b.blocking + b.freezing + b.hard_hat;
            self.hurt_armor(t, armor_damage, src.ty);
        }
        let p = &mut self.players[t];
        p.living.absorption = (p.living.absorption + b.absorption).max(0.0);
        if b.absorption != 0.0 {
            p.living.absorption_dirty = true;
        }
        if final_damage > 0.0 {
            p.living.add_exhaustion(c.damage.types[src.ty].exhaustion);
            p.living.health -= final_damage;
        } else if base == 0.0 && !p.combat_rules.is_some_and(|r| r.knockback_only) {
            // Paper: players are not affected by zero damage (the event above still fires, so
            // that game code can give a snowball or egg damage).
            return false;
        }
        // `lastHurt` is what was left after blocking: a full block leaves 0, so the next hit
        // inside the invulnerability frames still reaches the shield (or the player).
        let last_hurt = if was_blocked {
            let left = b.base + b.invulnerability + b.freezing + b.hard_hat + b.blocking;
            if left > 0.0 { left - b.invulnerability } else { 0.0 }
        } else if p.combat_rules.is_some_and(|r| r.knockback_only) {
            amount
        } else {
            base
        };
        if !frames || last_hurt > p.living.last_hurt {
            p.living.last_hurt = last_hurt;
        }
        if !frames {
            p.living.invulnerable_time = INVULNERABLE_DURATION;
            p.living.hurt_time = 10;
            if !was_blocked {
                self.broadcast_damage_event(t, &src);
                // `markHurt`: the victim gets its velocity sent.
                if !c.damage.has_tag(src.ty, "minecraft:no_impact") {
                    self.players[t].living.hurt_marked = true;
                }
            }
            if !was_blocked && !c.damage.has_tag(src.ty, "minecraft:no_knockback") {
                let (mut dx, mut dz) = (0.0, 0.0);
                // `LivingEntity.hurtServer`: a projectile direct source uses
                // `Projectile.calculateHorizontalHurtKnockbackDirection` (the projectile's
                // horizontal delta movement, negated), not the impact position. Splash
                // potions and fireworks push away from where they burst instead.
                let projectile_vel = src.direct.as_ref().and_then(|(id, _)| {
                    self.projectiles
                        .iter()
                        .find(|p| p.id == *id)
                        .and_then(super::projectiles::Projectile::hurt_direction)
                });
                if let Some((vx, vz)) = projectile_vel {
                    dx = -vx;
                    dz = -vz;
                } else if let Some(sp) = src.position {
                    dx = sp[0] - self.players[t].pos[0];
                    dz = sp[2] - self.players[t].pos[2];
                }
                if dx.abs() > 200.0 {
                    dx = self.rng.next_f32() as f64 - self.rng.next_f32() as f64;
                }
                if dz.abs() > 200.0 {
                    dz = self.rng.next_f32() as f64 - self.rng.next_f32() as f64;
                }
                self.knockback(t, 0.4, dx, dz);
            }
        }
        if was_blocked && self.players[t].combat_rules.is_some_and(|r| r.shield_stun) {
            self.players[t].living.invulnerable_time = 0;
        }
        if self.players[t].living.health <= 0.0 && !self.check_death_protection(t, &src) {
            self.die(t, &src);
        }
        // A blocked hit does not count as landed (Paper: `flag2 = !blocked`).
        !was_blocked
    }

    /// `LivingEntity.checkTotemDeathProtection`. The default death-protection component is
    /// data-driven; in vanilla 1.21.11 it belongs to the totem of undying and applies the
    /// three effects below after clearing the old effects.
    pub(super) fn check_death_protection(&mut self, t: usize, src: &DamageSource) -> bool {
        if self
            .globals
            .combat
            .damage
            .has_tag(src.ty, "minecraft:bypasses_invulnerability")
        {
            return false;
        }
        let selected = self.players[t].inventory.selected;
        let slot = [selected, OFFHAND].into_iter().find(|&slot| {
            let stack = &self.players[t].inventory.items[slot];
            !stack.is_empty() && self.globals.items.info(stack.item).death_protection
        });
        let player = self.players[t].uuid();
        let mut ev = hk::PlayerResurrect {
            player,
            hand: slot.map(|s| if s == OFFHAND { 1 } else { 0 }),
            cancelled: slot.is_none(),
        };
        self.fire(&mut ev);
        let Some(t) = self.index(player) else { return false };
        if ev.cancelled {
            return false;
        }
        if let Some(slot) = slot {
            self.players[t].inventory.items[slot].shrink(1);
        }
        self.players[t].living.health = 1.0;
        self.clear_effects(t);
        for (name, amplifier, duration) in [
            ("minecraft:regeneration", 1, 900),
            ("minecraft:absorption", 1, 100),
            ("minecraft:fire_resistance", 0, 800),
        ] {
            if let Some(def) = self.globals.effects.get(name) {
                self.add_effect_index(t, Effect::new(def, amplifier, duration));
            }
        }
        let event = EntityEvent {
            entity_id: self.players[t].carry.entity_id,
            event: 35,
        };
        self.players[t].send(&event);
        for o in &self.players {
            if self.players[t].seen_by.contains(&o.uuid()) {
                o.send(&event);
            }
        }
        true
    }

    /// The Bukkit damage modifiers of a hit on player `t`.
    fn damage_breakdown(
        &mut self,
        t: usize,
        src: &DamageSource,
        amount: f32,
        last: f32,
    ) -> vanilla_combat::DamageBreakdown {
        let g = self.globals.clone();
        let c = &g.combat;
        let p = &self.players[t];
        let armor = p.living.attrs.value(g.attrs.armor) as f32;
        let toughness = p.living.attrs.value(g.attrs.armor_toughness) as f32;
        let attacker = src.causing.as_ref().map(|(_, ty)| ty.as_str());
        let direct = src.is_direct();
        let weapon: Option<ItemStack> = if direct {
            src.causing
                .as_ref()
                .and_then(|(id, _)| self.player_by_entity(*id))
                .map(|a| self.players[a].inventory.selected_item().clone())
        } else {
            None
        };
        let equipment: Vec<(Slot, Vec<(String, i32)>)> = EQUIPMENT
            .iter()
            .map(|(s, i)| (*s, enchantments(equipped(&p.inventory, *i)).to_vec()))
            .collect();
        let wears_helmet = !p.inventory.items[39].is_empty();
        let resistance = self.effect_amp(t, "minecraft:resistance");
        let blocked = self.blocked_damage(t, src, amount);
        let p = &self.players[t];
        let absorption = p.living.absorption;
        let mut rolls: Vec<f32> = (0..16).map(|_| self.rng.next_f32()).collect();
        let mut rnd = move || rolls.pop().unwrap_or(0.5);
        let eq_refs: Vec<(Slot, &[(String, i32)])> =
            equipment.iter().map(|(s, e)| (*s, e.as_slice())).collect();
        let protection = c.damage_protection(&eq_refs, PLAYER, attacker, (src.ty, direct), &mut rnd);
        let ty = src.ty;
        let breach = |f2: f32| -> f32 {
            match &weapon {
                Some(w) => {
                    let mut r = || 0.5f32;
                    c.modify(
                        Ench::ArmorEffectiveness,
                        enchantments(w),
                        f2,
                        PLAYER,
                        attacker,
                        Some((ty, direct)),
                        None,
                        &mut r,
                    )
                }
                None => f2,
            }
        };
        let after_armor = |d: f32| c.damage_after_armor(d, armor, toughness, Some(&breach));
        let after_magic = |d: f32| {
            if protection > 0.0 {
                vanilla_combat::damage_after_magic(d, protection)
            } else {
                d
            }
        };
        let v = Victim {
            invulnerability_last: last,
            freeze_extra: false,
            wears_helmet,
            blocked,
            after_armor: &after_armor,
            resistance,
            after_magic: &after_magic,
            absorption,
        };
        breakdown(&c.damage, src.ty, amount, &v)
    }

    /// `LivingEntity.hurtArmor`: each armor piece loses max(1, damage / 4) durability.
    fn hurt_armor(&mut self, t: usize, damage: f32, ty: usize) {
        if damage <= 0.0 {
            return;
        }
        let g = self.globals.clone();
        let is_fire = g.combat.damage.has_tag(ty, "minecraft:is_fire");
        let amount = (damage / 4.0).max(1.0) as i32;
        for slot in 36..40 {
            let item = self.players[t].inventory.items[slot].item;
            // The elytra is the one wearable with durability whose `equippable` component says
            // `damage_on_hurt: false`.
            if g.items.info(item).glider || (is_fire && fire_resistant_item(&g, item)) {
                continue;
            }
            self.damage_worn(t, slot, amount);
        }
    }

    /// `ItemStack.hurtAndBreak` for a worn item: Unbreaking spares armor less often than tools.
    fn damage_worn(&mut self, t: usize, slot: usize, amount: i32) {
        let g = self.globals.clone();
        let s = self.players[t].inventory.items[slot].clone();
        let max = s.max_damage(&g.items);
        if s.is_empty() || max <= 0 || s.get(crate::item::CompKind::Unbreakable).is_some() {
            return;
        }
        // Unbreaking rolls once per point: do not roll for damage no item could survive.
        let amount = amount.min(MAX_DURABILITY_ROLLS);
        let mut rnd = || self.rng.next_f32();
        let taken = g.combat.modify(
            Ench::ItemDamage,
            enchantments(&s),
            amount as f32,
            PLAYER,
            None,
            None,
            Some(&g.items.info(s.item).name),
            &mut rnd,
        ) as i32;
        if taken <= 0 {
            return;
        }
        let old = match s.get(crate::item::CompKind::Damage) {
            Some(crate::item::Comp::Damage(d)) => *d,
            _ => 0,
        };
        let item = &mut self.players[t].inventory.items[slot];
        if old.saturating_add(taken) >= max {
            item.shrink(1);
        } else {
            item.set(crate::item::Comp::Damage(old + taken));
        }
    }

    // ------------------------------------------------------------ post-attack enchantments

    /// `EnchantmentHelper.doPostAttackEffectsWithItemSource` for a landed hit on a player:
    /// the victim's worn items first (Thorns), then the attacker's weapon (Fire Aspect).
    pub(super) fn post_attack_player(
        &mut self,
        victim: Uuid,
        src: &DamageSource,
        weapon: Option<&ItemStack>,
    ) {
        let g = self.globals.clone();
        let attacker = src.causing.as_ref().map(|(_, ty)| ty.as_str());
        let direct = src.direct.as_ref().map(|(_, ty)| ty.as_str());
        let damage = (src.ty, src.is_direct());
        for (slot, index) in EQUIPMENT {
            let Some(t) = self.index(victim) else { return };
            let inventory = &self.players[t].inventory;
            let item = equipped(inventory, index);
            if item.is_empty() || enchantments(item).is_empty() {
                continue;
            }
            let index = index.unwrap_or(inventory.selected);
            let list = enchantments(item).to_vec();
            let effects = g.combat.post_attack(
                PostAttackTarget::Victim,
                slot,
                &list,
                PLAYER,
                attacker,
                direct,
                damage,
                &mut || self.rng.next_f32(),
            );
            for (affected, effect) in effects {
                match (affected, effect) {
                    (PostAttackTarget::Attacker, PostAttackEffect::Damage { damage_type, amount }) => {
                        self.retaliate(victim, src, &damage_type, amount);
                    }
                    (_, PostAttackEffect::ItemDamage { amount }) => {
                        if let Some(t) = self.index(victim) {
                            self.damage_worn(t, index, amount);
                        }
                    }
                    _ => {}
                }
            }
        }
        let Some(weapon) = weapon else { return };
        let effects = g.combat.post_attack(
            PostAttackTarget::Attacker,
            Slot::Mainhand,
            enchantments(weapon),
            PLAYER,
            attacker,
            direct,
            damage,
            &mut || self.rng.next_f32(),
        );
        for (affected, effect) in effects {
            if affected == PostAttackTarget::Victim
                && let PostAttackEffect::Ignite { seconds } = effect
                && let Some(t) = self.index(victim)
            {
                self.ignite(t, (seconds * 20.0).floor() as i32);
            }
        }
    }

    /// The weapon side of [`Self::post_attack_player`] for a mob victim.
    pub(super) fn post_attack_mob(&mut self, entity_id: i32, src: &DamageSource, weapon: Option<&ItemStack>) {
        let g = self.globals.clone();
        let (Some(k), Some(weapon)) = (self.mobs.iter().position(|m| m.id == entity_id), weapon) else {
            return;
        };
        let effects = g.combat.post_attack(
            PostAttackTarget::Attacker,
            Slot::Mainhand,
            enchantments(weapon),
            self.mobs[k].kind.entity_type(),
            src.causing.as_ref().map(|(_, ty)| ty.as_str()),
            src.direct.as_ref().map(|(_, ty)| ty.as_str()),
            (src.ty, src.is_direct()),
            &mut || self.rng.next_f32(),
        );
        for (affected, effect) in effects {
            if affected == PostAttackTarget::Victim
                && let PostAttackEffect::Ignite { seconds } = effect
            {
                let mob = &mut self.mobs[k];
                let was_burning = mob.fire_ticks > 0;
                mob.fire_ticks = mob.fire_ticks.max((seconds * 20.0).floor() as i32);
                mob.fire_dirty |= !was_burning && mob.fire_ticks > 0;
            }
        }
    }

    /// Thorns: `victim` hurts whoever caused `src` (also the shooter of an arrow).
    fn retaliate(&mut self, victim: Uuid, src: &DamageSource, damage_type: &str, amount: f32) {
        let (Some(t), Some((id, _))) = (self.index(victim), &src.causing) else {
            return;
        };
        let back = self.attack_source(t, damage_type);
        if let Some(a) = self.player_by_entity(*id) {
            self.hurt(a, back, amount);
        } else if let Some(k) = self.mobs.iter().position(|m| m.id == *id) {
            self.hurt_mob(k, back, amount, None, Some(victim), None);
        } else if let Some(d) = self.dragons.iter().position(|d| d.id == *id) {
            // `EnderDragon.hurtServer` counts as a hit on the body part.
            self.hurt_dragon_part(d, 2, back, amount);
        }
    }

    /// Resolves a 1.21.11 damage type name to its client protocol id, with fallbacks
    /// for older protocols (`V765`).
    pub(super) fn damage_type_id(&self, v: ProtocolVersion, name: &str) -> i32 {
        let map = &self.globals.ids[&v].damage_types;
        map.get(name)
            .or_else(|| match name {
                "minecraft:wind_charge" => map.get("minecraft:mob_projectile"),
                "minecraft:mace_smash" | "minecraft:spear" => map.get("minecraft:player_attack"),
                "minecraft:dragon_breath" => map
                    .get("minecraft:indirect_magic")
                    .or_else(|| map.get("minecraft:magic")),
                _ => None,
            })
            .or_else(|| map.get("minecraft:generic"))
            .copied()
            .unwrap_or(0)
    }

    /// `ServerLevel.broadcastDamageEvent`: the victim and everyone tracking it.
    fn broadcast_damage_event(&self, t: usize, src: &DamageSource) {
        let p = &self.players[t];
        let name = &self.globals.combat.damage.types[src.ty].name;
        let send = |o: &Player| {
            let ty = self.damage_type_id(o.carry.version, name);
            o.send(&DamageEvent {
                entity_id: p.carry.entity_id,
                source_type: ty,
                cause: src.causing.as_ref().map(|c| c.0),
                direct: src.direct.as_ref().map(|c| c.0),
                position: if src.direct.is_none() { src.position } else { None },
            });
        };
        send(p);
        for o in &self.players {
            if p.seen_by.contains(&o.uuid()) {
                send(o);
            }
        }
    }

    /// `MaceItem.hurtEnemy`, `postHurtEnemy`, radial knockback, and `WindBurst` enchantment.
    pub(super) fn mace_smash_effects(
        &mut self,
        a: usize,
        victim: SmashVictim,
        weapon: &ItemStack,
        can_smash: bool,
        fall_before: f64,
    ) {
        let attacker = self.players[a].uuid();
        let victim_uuid = match victim {
            SmashVictim::Player(u) | SmashVictim::Mob(u) | SmashVictim::Dragon(u) => u,
        };
        let mut ev = hk::AttemptSmashAttack {
            attacker,
            victim: victim_uuid,
            weapon: weapon.clone(),
            can_smash,
            result: None,
        };
        self.fire(&mut ev);
        let do_smash = ev.result.unwrap_or(can_smash);
        let Some(a) = self.index(attacker) else {
            return;
        };
        // `itemAttackInteraction`: an `EnderDragonPart` maps to its parent dragon.
        let victim_pose = match victim {
            SmashVictim::Player(u) => self
                .index(u)
                .map(|t| (self.players[t].pos, self.players[t].on_ground)),
            SmashVictim::Mob(u) => self
                .mobs
                .iter()
                .find(|m| m.uuid == u && !m.removed)
                .map(|m| (m.pos, m.on_ground)),
            SmashVictim::Dragon(u) => self
                .dragons
                .iter()
                .find(|d| d.uuid == u && !d.removed)
                .map(|d| (d.pos, false)),
        };
        let Some((vpos, victim_grounded)) = victim_pose else {
            return;
        };
        if do_smash {
            let (vel, apos) = {
                let ap = &mut self.players[a];
                ap.living.velocity[1] = 0.01f32 as f64;
                let impact = match ap.living.current_impulse_impact_pos {
                    Some(prev)
                        if ap.living.ignore_fall_damage_from_current_impulse && prev[1] <= ap.pos[1] =>
                    {
                        prev
                    }
                    _ => ap.pos,
                };
                ap.living.current_impulse_impact_pos = Some(impact);
                ap.living.set_ignore_fall_damage_from_current_impulse(true);
                ap.send(&SetEntityMotion {
                    id: ap.carry.entity_id,
                    velocity: ap.living.velocity,
                });
                (ap.living.velocity, ap.pos)
            };
            if !self.players[a].living.hurt_marked {
                self.notify_guard_velocity(a, vel);
            }
            let sound = if victim_grounded {
                if fall_before > 5.0 {
                    "minecraft:item.mace.smash_ground_heavy"
                } else {
                    "minecraft:item.mace.smash_ground"
                }
            } else {
                "minecraft:item.mace.smash_air"
            };
            self.play_sound(apos, sound, 7, 1.0, 1.0);
            let on_pos = mc_types::BlockPos::new(
                vpos[0].floor() as i32,
                (vpos[1] - 0.2).floor() as i32,
                vpos[2].floor() as i32,
            );
            let particles = LevelEvent {
                event: 2013,
                pos: on_pos,
                data: 750,
                global: false,
            };
            for o in &self.players {
                let d2: f64 = (0..3).map(|k| (o.pos[k] - vpos[k]).powi(2)).sum();
                if d2 < 64.0 * 64.0 {
                    o.send(&particles);
                }
            }
            let mult = if fall_before > 5.0 { 2.0 } else { 1.0 };
            let g = self.globals.clone();
            let mut knocked = Vec::new();
            for o in &mut self.players {
                let u = o.uuid();
                if u == attacker
                    || u == victim_uuid
                    || o.game_mode == 3
                    || o.living.dead
                    || (o.game_mode == 1 && o.flying)
                    || o.hidden_from.contains(&attacker)
                {
                    continue;
                }
                let off = [o.pos[0] - vpos[0], o.pos[1] - vpos[1], o.pos[2] - vpos[2]];
                let len = (off[0] * off[0] + off[1] * off[1] + off[2] * off[2]).sqrt();
                if !(1.0E-9..=3.5).contains(&len) {
                    continue;
                }
                let kb_res = o.living.attrs.value(g.attrs.knockback_resistance);
                let power = (3.5 - len) * 0.7f32 as f64 * mult * (1.0 - kb_res);
                if power > 0.0 {
                    o.living.velocity[0] += off[0] / len * power;
                    o.living.velocity[1] += 0.7f32 as f64;
                    o.living.velocity[2] += off[2] / len * power;
                    o.send(&SetEntityMotion {
                        id: o.carry.entity_id,
                        velocity: o.living.velocity,
                    });
                    if !o.living.hurt_marked {
                        knocked.push((u, o.living.velocity));
                    }
                }
            }
            for (u, vel) in knocked {
                if let Some(idx) = self.index(u) {
                    self.notify_guard_velocity(idx, vel);
                }
            }
            // The radial smash also pushes nearby mobs (`getEntitiesOfClass(LivingEntity.class)`).
            for k in 0..self.mobs.len() {
                let m = &self.mobs[k];
                if m.removed || m.dead || m.uuid == victim_uuid {
                    continue;
                }
                let off = [m.pos[0] - vpos[0], m.pos[1] - vpos[1], m.pos[2] - vpos[2]];
                let len = (off[0] * off[0] + off[1] * off[1] + off[2] * off[2]).sqrt();
                if !(1.0E-9..=3.5).contains(&len) {
                    continue;
                }
                let kb_res = m.kind.knockback_resistance();
                let power = (3.5 - len) * 0.7f32 as f64 * mult * (1.0 - kb_res);
                if power > 0.0 {
                    let mob = &mut self.mobs[k];
                    mob.vel[0] += off[0] / len * power;
                    mob.vel[1] += 0.7f32 as f64;
                    mob.knocked = true;
                    mob.vel[2] += off[2] / len * power;
                    mob.tracker.needs_sync = true;
                    let id = mob.id;
                    let vel = mob.vel;
                    for o in &self.players {
                        if self.mobs[k].seen_by.contains(&o.uuid()) {
                            o.send(&SetEntityMotion { id, velocity: vel });
                        }
                    }
                }
            }
        }
        if can_smash && let Some(a) = self.index(attacker) {
            self.players[a].living.fall_distance = 0.0;
        }
        // `wind_burst` enchantment (`post_attack`): requires `!is_flying && fall_distance >= 1.5`.
        let wb_lvl = crate::mining::enchantment_level(weapon, "minecraft:wind_burst");
        if wb_lvl > 0
            && fall_before >= 1.5
            && let Some(a) = self.index(attacker)
            && !self.players[a].flying
        {
            let knockback_multiplier = match wb_lvl {
                1 => 1.2,
                2 => 1.75,
                3 => 2.2,
                n => 1.5 + 0.35 * (n - 1) as f32,
            };
            let pos = self.players[a].pos;
            self.explode(super::explosion::Explosion {
                center: pos,
                radius: 3.5,
                interaction: super::explosion::Interaction::Trigger,
                cause: hk::ExplosionCause::WindCharge,
                owner: Some(attacker),
                deals_damage: false,
                knockback_multiplier,
                immune_blocks_tag: Some("minecraft:blocks_wind_charge_explosions"),
                small_particle: "minecraft:gust_emitter_small",
                large_particle: "minecraft:gust_emitter_large",
                sound: "minecraft:entity.wind_charge.wind_burst",
                emit_block_particles: false,
                ignore_fall_damage: true,
                ..super::explosion::Explosion::new([0.0; 3], 0.0)
            });
        }
    }

    // ------------------------------------------------------------ death and respawn

    pub(super) fn die(&mut self, t: usize, src: &DamageSource) {
        let g = self.globals.clone();
        let player = self.players[t].uuid();
        let name = self.players[t].carry.profile.name.clone();
        let killer = src
            .causing
            .as_ref()
            .and_then(|(id, _)| self.player_by_entity(*id))
            .map(|k| self.players[k].uuid());
        let msg_id = g.combat.damage.types[src.ty].message_id.clone();
        let message = match killer.and_then(|k| self.player_name(k).map(str::to_owned)) {
            Some(k) => Component::translatable(
                format!("death.attack.{msg_id}"),
                vec![name.clone().into(), k.into()],
            ),
            None => Component::translatable(format!("death.attack.{msg_id}"), vec![name.clone().into()]),
        };
        let keep = self.profile.rules.keep_inventory;
        let drops: Vec<ItemStack> = if keep {
            Vec::new()
        } else {
            let p = &self.players[t];
            let mut out: Vec<ItemStack> = p
                .inventory
                .items
                .iter()
                .filter(|s| !s.is_empty())
                .cloned()
                .collect();
            out.extend(p.inv_menu.peek_transient());
            if let Some(m) = &p.open_menu {
                out.extend(m.peek_transient());
            }
            out
        };
        let mut ev = hk::PlayerDeath {
            player,
            killer,
            message: self.profile.rules.show_death_messages.then_some(message),
            drops,
            keep_inventory: keep,
            dropped_exp: if keep || self.players[t].game_mode == 3 {
                0
            } else {
                (self.players[t].carry.xp.level * 7).min(100)
            },
            cancelled: false,
        };
        self.fire(&mut ev);
        let Some(t) = self.index(player) else { return };
        if ev.cancelled {
            self.players[t].living.health = 1.0;
            return;
        }
        let p = &mut self.players[t];
        // A corpse neither shoots its drawn bow, finishes its meal nor keeps charging.
        if p.using.take().is_some() {
            p.data_dirty = true;
        }
        p.stabbed_entities.clear();
        p.living.dead = true;
        p.living.death_ticks = 0;
        p.living.health = 0.0;
        if !ev.keep_inventory {
            for s in p.inventory.items.iter_mut() {
                *s = ItemStack::EMPTY;
            }
            p.inv_menu.clear_transient();
            if let Some(m) = &mut p.open_menu {
                m.clear_transient();
            }
        }
        if let Some(id) = self.players[t].open_menu.as_ref().map(|m| m.id) {
            self.players[t].send(&mc_proto::packets::inventory::ContainerCloseOut(id));
            self.close_menu(t, id);
        }
        // With `keepInventory` the cursor and the 2x2 grid go back into the inventory.
        if let Some(t) = self.index(player) {
            self.close_menu(t, 0);
        }
        let Some(t) = self.index(player) else { return };
        let p = &mut self.players[t];
        let (pos, eye_y) = (p.pos, p.pos[1] + 1.62 - 0.3);
        let msg = ev.message.clone().unwrap_or_else(|| Component::text(""));
        let proto = p.carry.version.number();
        p.send(&PlayerCombatKill {
            player_id: p.carry.entity_id,
            message: msg.to_nbt(proto),
        });
        if ev.dropped_exp > 0 {
            self.award_experience(pos, ev.dropped_exp);
        }
        if !ev.keep_inventory
            && let Some(p) = self.players.get_mut(t)
        {
            // The new player entity after respawn starts with no experience.
            p.carry.xp.level = 0;
            p.carry.xp.progress = 0.0;
            p.carry.xp.total = 0;
        }
        // Death items are thrown around the body (`drop(stack, true)`).
        for s in ev.drops {
            let f = self.rng.next_f32() * 0.5;
            let f1 = self.rng.next_f32() * std::f32::consts::TAU;
            let vel = [(-f1.sin() * f) as f64, 0.2, (f1.cos() * f) as f64];
            self.spawn_item([pos[0], eye_y, pos[2]], vel, s, 40);
        }
        let ev3 = EntityEvent {
            entity_id: self.players[t].carry.entity_id,
            event: 3,
        };
        for o in &self.players {
            if self.players[t].seen_by.contains(&o.uuid()) {
                o.send(&ev3);
            }
        }
        if let Some(m) = ev.message {
            self.broadcast_message(&m);
        }
    }

    /// `PlayerList.respawn` within the instance.
    pub(super) fn respawn(&mut self, i: usize) {
        let g = self.globals.clone();
        let player = self.players[i].uuid();
        let mut ev = hk::PlayerRespawn {
            player,
            pos: self.spawn,
            yaw: self.spawn_yaw,
            pitch: 0.0,
        };
        self.fire(&mut ev);
        let Some(i) = self.index(player) else { return };
        let dimension = self.players[i].dimension;
        let v = self.players[i].carry.version;
        let spawn = self.spawn_info(v, dimension);
        let p = &mut self.players[i];
        p.living.reset(&g.combat);
        p.living.force_health_resend();
        p.load_timer = 60;
        p.using = None;
        if v >= ProtocolVersion::V768 {
            // The client starts over with a new player that holds no keys and does not
            // sprint, and only reports what differs from that.
            p.sprinting = false;
            p.client_sprinting = false;
            p.sneaking = false;
        }
        p.send(&Respawn {
            spawn,
            data_to_keep: 0,
        });
        self.send_experience(i);
        self.teleport_index(i, ev.pos, Some((ev.yaw, ev.pitch)));
        let p = &mut self.players[i];
        p.send(&mc_proto::packets::inventory::SetHeldSlot(
            p.inventory.selected as i32,
        ));
        let mut out = Vec::new();
        p.inv_menu.full_state(&p.inventory, &mut out);
        Self::send_syncs(&g, p, out);
    }

    /// `LivingEntity.causeFallDamage` for a landing player.
    pub(super) fn fall_damage(&mut self, i: usize, distance: f64) {
        let g = self.globals.clone();
        // `Player.causeFallDamage`: nobody who may fly takes fall damage.
        let p = &self.players[i];
        if !self.profile.rules.fall_damage || p.may_fly || matches!(p.game_mode, 1 | 3) {
            return;
        }
        let effective = {
            let p = &mut self.players[i];
            if let Some(imp) = p.living.current_impulse_impact_pos
                && p.living.ignore_fall_damage_from_current_impulse
            {
                let min_d = distance.min(imp[1] - p.pos[1]);
                if min_d <= 0.0 {
                    p.living.reset_impulse_context();
                    return;
                }
                p.living.try_reset_impulse_context();
                min_d
            } else {
                distance
            }
        };
        let p = &self.players[i];
        let below = self.block_at(mc_types::BlockPos::new(
            p.pos[0].floor() as i32,
            (p.pos[1] - 0.2).floor() as i32,
            p.pos[2].floor() as i32,
        ));
        let block = g_block_name(&self.maps.blocks, below);
        let multiplier = match block.as_str() {
            "minecraft:slime_block" if !p.sneaking => 0.0,
            "minecraft:hay_block" | "minecraft:honey_block" => 0.2,
            b if b.ends_with("_bed") => 0.5,
            // A standing tip pierces; sulfur spikes are blunt (26.2 release notes).
            "minecraft:pointed_dripstone" | "minecraft:icicle" => 2.0,
            _ => 1.0,
        };
        // `LivingEntity.calculateFallDamage` floors the power; the epsilon keeps an exact
        // number of blocks (3 blocks: 0, 4 blocks: 1) on the right side of that.
        let power = effective + 1.0E-6 - p.living.attrs.value(g.attrs.safe_fall_distance);
        let damage =
            (power * multiplier * p.living.attrs.value(g.attrs.fall_damage_multiplier)).floor() as i32;
        if damage > 0 {
            let uuid = self.players[i].uuid();
            let ty = g.combat.damage.index("minecraft:fall").unwrap_or(0);
            if self.hurt(
                i,
                DamageSource {
                    ty,
                    causing: None,
                    direct: None,
                    position: None,
                },
                damage as f32,
            ) && let Some(i) = self.index(uuid)
            {
                self.players[i].living.reset_impulse_context();
            }
        }
    }

    // ------------------------------------------------------------ per-tick upkeep

    /// `ServerPlayer.tick` / `doTick` for living state: frames, attack ticker, equipment
    /// attributes, server velocity, hunger, health and attribute sync, the dead body.
    pub(super) fn tick_living(&mut self) {
        let g = self.globals.clone();
        let hunger = self.profile.hunger;
        let regen = self.profile.rules.natural_regeneration;
        let mut starving = Vec::new();
        let mut wall_hits = Vec::new();
        for i in 0..self.players.len() {
            let pos = self.players[i].pos;
            let feet = self.block_at(mc_types::BlockPos::new(
                pos[0].floor() as i32,
                pos[1].floor() as i32,
                pos[2].floor() as i32,
            ));
            let glide = self.players[i].gliding()
                && self.maps.blocks.info(feet).fluid.is_none()
                && !self.on_climbable(i);
            let slow_falling = self.effect_amp(i, "minecraft:slow_falling").is_some();
            let dolphins_grace = self.effect_amp(i, "minecraft:dolphins_grace").is_some();
            let levitation = self.effect_amp(i, "minecraft:levitation");
            let p = &mut self.players[i];
            if p.load_timer > 0 {
                p.load_timer -= 1;
            }
            let l = &mut p.living;
            if l.dead {
                l.death_ticks += 1;
                continue;
            }
            if l.invulnerable_time > 0 {
                l.invulnerable_time -= 1;
            }
            if l.hurt_time > 0 {
                l.hurt_time -= 1;
            }
            let main = p.inventory.selected_item().clone();
            p.living.tick_impulse_grace();
            p.living.tick_attack_with_swap(
                &main,
                p.combat_rules.is_some_and(|rules| rules.preserve_attack_charge),
            );
            if p.living.refresh_equipment(&p.inventory, &g.combat) {
                p.equipment_dirty = true;
            }
            let pos = p.pos;
            if glide {
                let gravity = p.living.attrs.value(g.attrs.gravity);
                let gravity = if slow_falling && p.living.velocity[1] <= 0.0 {
                    gravity.min(0.01)
                } else {
                    gravity
                };
                let damage =
                    p.living
                        .travel_gliding(pos, p.yaw, p.pitch, gravity, &self.world, &self.maps.blocks);
                if damage > 0.0 {
                    wall_hits.push((p.uuid(), damage));
                }
            } else {
                let input = crate::living::TravelInput {
                    sneaking: p.sneaking,
                    sprinting: p.sprinting,
                    fall_flying: p.gliding(),
                    on_ground: p.on_ground,
                    dolphins_grace,
                    slow_falling,
                    levitation,
                };
                p.living
                    .travel(pos, input, &g.attrs, &self.world, &self.maps.blocks);
            }
            let regen = p.combat_rules.map_or(regen, |r| r.natural_regen);
            let locked = p.combat_rules.is_some_and(|r| r.hunger_locked);
            if locked {
                p.living.food = 20;
                p.living.saturation = 0.0;
            }
            if hunger {
                if (p.game_mode == 0 || p.game_mode == 2)
                    && let Some(d) = p.living.tick_food(&g.attrs, regen)
                {
                    starving.push((p.uuid(), d));
                }
                if locked {
                    // `FoodLevelChangeEvent` cancelled + `setFoodLevel(20)`: exhaustion is still
                    // spent and saturation stays 0, but the food level never leaves 20 while the
                    // lock is on, so the client never sees a one-tick dip and the starvation
                    // branch of `tick_food` is unreachable.
                    p.living.food = 20;
                }
            } else {
                p.living.food = 20;
                p.living.saturation = 5.0;
            }
        }
        let riptide_players: Vec<Uuid> = self.players.iter().map(|p| p.uuid()).collect();
        for uuid in riptide_players {
            if let Some(i) = self.index(uuid) {
                self.tick_riptide(i);
            }
        }
        for (player, amount) in wall_hits {
            if let Some(i) = self.index(player) {
                let sound = if amount as i32 > 4 {
                    "minecraft:entity.player.big_fall"
                } else {
                    "minecraft:entity.player.small_fall"
                };
                self.play_sound(self.players[i].pos, sound, 7, 1.0, 1.0);
                self.hurt(
                    i,
                    DamageSource {
                        ty: g.combat.damage.index("minecraft:fly_into_wall").unwrap(),
                        causing: None,
                        direct: None,
                        position: None,
                    },
                    amount,
                );
            }
        }
        for (u, d) in starving {
            if let Some(i) = self.index(u) {
                let ty = g.combat.damage.index("minecraft:starve").unwrap_or(0);
                self.hurt(
                    i,
                    DamageSource {
                        ty,
                        causing: None,
                        direct: None,
                        position: None,
                    },
                    d,
                );
            }
        }
        // Sync health, attributes and absorption to the player (and attributes to trackers).
        for i in 0..self.players.len() {
            let p = &mut self.players[i];
            if p.living.health_changed() {
                p.send(&SetHealth {
                    health: p.living.health,
                    food: p.living.food,
                    saturation: p.living.saturation,
                });
            }
            let mut changed = p.living.attribute_changes(&g.combat);
            // The client replaces all modifiers of an attribute it receives, its own sprint boost
            // included, so the update has to carry the boost (vanilla keeps it on the attribute).
            let speed = g.attrs.movement_speed;
            p.speed_in_flight = p.speed_in_flight.saturating_sub(1);
            if changed.contains(&speed) {
                p.speed_in_flight = 20;
                p.speed_crossed = false;
            } else if std::mem::take(&mut p.speed_crossed) {
                changed.push(speed);
            }
            if !changed.is_empty() {
                let p = &self.players[i];
                let pk = |v: ProtocolVersion, sprint: bool| UpdateAttributes {
                    entity_id: p.carry.entity_id,
                    attributes: changed
                        .iter()
                        .filter_map(|a| {
                            let (id, name) = g.ids[&v].attributes[a.0].clone()?;
                            Some(AttributeSnapshot {
                                id,
                                name,
                                base: p.living.attrs.base(*a),
                                modifiers: p
                                    .living
                                    .attrs
                                    .modifiers(*a)
                                    .iter()
                                    .map(|m| (m.id.clone(), m.amount, m.op.id()))
                                    .chain((sprint && *a == speed).then(|| {
                                        let op = vanilla_combat::attributes::Op::AddMultipliedTotal;
                                        ("minecraft:sprinting".into(), f64::from(0.3_f32), op.id())
                                    }))
                                    .collect(),
                            })
                        })
                        .collect(),
                };
                p.send(&pk(p.carry.version, p.client_sprinting));
                for o in &self.players {
                    if p.seen_by.contains(&o.uuid()) {
                        o.send(&pk(o.carry.version, false));
                    }
                }
            }
            let p = &mut self.players[i];
            if std::mem::take(&mut p.living.absorption_dirty) {
                let index = if p.carry.version >= ProtocolVersion::V773 {
                    17
                } else {
                    15
                };
                let d = SetEntityData {
                    entity_id: p.carry.entity_id,
                    entries: vec![DataEntry {
                        index,
                        serializer: 3,
                        value: DataValue::Float(p.living.absorption),
                    }],
                };
                p.send(&d);
            }
        }
    }

    /// `Entity.isInWater` of a player: the box touches water, not just the feet block.
    pub(super) fn in_water(&self, i: usize) -> bool {
        crate::physics::in_water(&self.world, &self.maps.blocks, player_box(&self.players[i]))
    }

    /// Applies damage from game logic (BedWars fireball / TNT jump / void) to a player.
    pub fn damage_player(
        &mut self,
        victim: Uuid,
        attacker: Option<Uuid>,
        ty_name: &str,
        amount: f32,
    ) -> bool {
        let Some(t) = self.index(victim) else {
            return false;
        };
        let src = match attacker.and_then(|a| self.index(a)) {
            Some(a) => self.attack_source(a, ty_name),
            None => DamageSource {
                ty: self.globals.combat.damage.index(ty_name).unwrap_or(0),
                causing: None,
                direct: None,
                position: None,
            },
        };
        self.hurt(t, src, amount)
    }

    /// Private UI sounds must not bleed into adjacent matches.
    pub fn sound_to(&self, u: Uuid, name: &str, volume: f32, pitch: f32) {
        let Some(i) = self.index(u) else { return };
        let p = &self.players[i];
        if let Some(&id) = self.globals.ids[&p.carry.version].sounds.get(name) {
            p.send(&Sound {
                id,
                category: 7,
                pos: p.pos,
                volume,
                pitch,
                seed: self.ticks as i64,
            });
        }
    }

    /// Plays a sound to every player within 16 blocks (`Level.playSound`).
    pub fn play_sound(&self, pos: [f64; 3], name: &str, category: i32, volume: f32, pitch: f32) {
        let range = 16.0 * volume.max(1.0) as f64;
        let seed = self.ticks as i64 ^ (pos[0] as i64) << 20;
        for o in &self.players {
            let d2: f64 = (0..3).map(|k| (o.pos[k] - pos[k]).powi(2)).sum();
            if d2 > range * range {
                continue;
            }
            if let Some(&id) = self.globals.ids[&o.carry.version].sounds.get(name) {
                o.send(&Sound {
                    id,
                    category,
                    pos,
                    volume,
                    pitch,
                    seed,
                });
            }
        }
    }
}

fn g_block_name(t: &mc_data::blocks::BlockTable, s: mc_data::blocks::BlockState) -> String {
    t.block_of(s).name.clone()
}

/// Items with `minecraft:damage_resistant` against `#minecraft:is_fire` (netherite armor
/// in 1.21.11). Vanilla `ItemStack.canBeHurtBy` skips durability loss for those.
fn fire_resistant_item(g: &crate::globals::Globals, item: mc_data::items::ItemId) -> bool {
    matches!(
        g.items.info(item).name.as_str(),
        "minecraft:netherite_helmet"
            | "minecraft:netherite_chestplate"
            | "minecraft:netherite_leggings"
            | "minecraft:netherite_boots"
    )
}

/// Shared instance scaffolding with controllable hooks and a velocity-recording guard for the
/// combat-area unit tests (`instance/tests.rs` keeps its own driver private).
#[cfg(test)]
pub(super) mod test_support {
    use super::*;
    use crate::globals::Globals;
    use crate::hooks::{Registry, Setup};
    use crate::maps::MapStore;
    use crate::{CarryCore, PlayerCarry, SimContext};
    use mc_proto::Direction;
    use mc_proto::State;
    use mc_proto::ids::PacketKind as K;
    use mc_proto::packets::login::GameProfile;
    use mc_proto::packets::split;
    use mc_types::ChunkPos;
    use mc_world::chunk::{Dimension, Template};
    use meteus_net::{OutMsg, SessionTx};
    use std::sync::{Arc, OnceLock};
    use tokio::sync::mpsc::UnboundedReceiver;

    #[derive(Default)]
    pub struct Rules {
        pub cancel_glide: bool,
        pub cancel_crossbow_load: bool,
        pub crossbow_loads: usize,
        pub smash_calls: usize,
        pub smash_victims: Vec<Uuid>,
        pub smash_override: Option<bool>,
    }

    thread_local! {
        static VELOCITIES: std::cell::RefCell<Vec<(Uuid, [f64; 3])>> =
            const { std::cell::RefCell::new(Vec::new()) };
    }

    /// Records each `Guard::velocity` call from the server.
    pub struct RecordingGuard;

    impl crate::guard::Guard for RecordingGuard {
        fn velocity(&mut self, player: Uuid, velocity: [f64; 3], _transaction: Option<i32>) {
            VELOCITIES.with(|v| v.borrow_mut().push((player, velocity)));
        }
    }

    pub fn take_velocities() -> Vec<(Uuid, [f64; 3])> {
        VELOCITIES.with(|v| std::mem::take(&mut *v.borrow_mut()))
    }

    fn install(registry: &mut Registry) {
        registry.hooks.toggle_glide.on(|instance, event| {
            let rules = instance.resource_mut::<Rules>().unwrap();
            event.cancelled = rules.cancel_glide;
        });
        registry.hooks.crossbow_load.on(|instance, event| {
            let rules = instance.resource_mut::<Rules>().unwrap();
            rules.crossbow_loads += 1;
            event.cancelled = rules.cancel_crossbow_load;
        });
        registry.hooks.attempt_smash.on(|instance, event| {
            let rules = instance.resource_mut::<Rules>().unwrap();
            rules.smash_calls += 1;
            rules.smash_victims.push(event.victim);
            if let Some(result) = rules.smash_override {
                event.result = Some(result);
            }
        });
    }

    pub fn context() -> &'static SimContext {
        static CONTEXT: OnceLock<SimContext> = OnceLock::new();
        CONTEXT.get_or_init(|| {
            let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
            let data = root.join("data");
            let sched = meteus_runtime::Scheduler::start(1, |_| {});
            sched.shutdown();
            SimContext {
                sched,
                globals: Arc::new(Globals::load(&data).unwrap()),
                maps: Arc::new(MapStore::load(&data, &root.join("content")).unwrap()),
                hub: crossbeam_channel::unbounded().0,
            }
        })
    }

    pub struct Driver {
        pub instance: Instance,
        pub player: Uuid,
        pub version: ProtocolVersion,
        pub output: UnboundedReceiver<OutMsg>,
    }

    impl Driver {
        pub fn new() -> Self {
            let ctx = context();
            let mut setup = Setup::dev();
            setup.profile.default_game_mode = 0;
            setup.install = install;
            setup.init = |instance| instance.insert_resource(Rules::default());
            setup.guard = || Box::new(RecordingGuard);
            let template = Arc::new(Template {
                name: "unit-void".into(),
                dim: Dimension::OVERWORLD,
                chunks: Arc::new(
                    (-1..=1)
                        .flat_map(|x| {
                            (-1..=1).map(move |z| {
                                let pos = ChunkPos::new(x, z);
                                (pos, Arc::new(ctx.maps.void_chunk(pos, Dimension::OVERWORLD)))
                            })
                        })
                        .collect(),
                ),
                void_biome: 0,
                unknown_blocks: 0,
            });
            let mut instance = Instance::new(ctx, "unit", template, ([0.5, 70.0, 0.5], 0.0), &setup);
            let version = ProtocolVersion::V774;
            let (tx, output) = SessionTx::channel(version);
            let player = Uuid::from_u128(version.number() as u128 + 1);
            let core = CarryCore {
                profile: GameProfile {
                    id: player,
                    name: "UnitPlayer".into(),
                    properties: vec![],
                },
                version,
                client_info: Default::default(),
                tx,
                entity_id: ctx.globals.allocate_entity_ids(1),
                perms: 0,
            };
            instance.attach(Box::new(PlayerCarry::fresh(&core)));
            let p = &mut instance.players[0];
            p.pending_teleport = None;
            p.load_timer = 0;
            p.view.pending.clear();
            p.view.sent.insert(ChunkPos::new(0, 0));
            let mut driver = Self {
                instance,
                player,
                version,
                output,
            };
            driver.take();
            driver
        }

        pub fn rules(&mut self) -> &mut Rules {
            self.instance.resource_mut::<Rules>().unwrap()
        }

        pub fn take(&mut self) -> Vec<(K, Vec<u8>)> {
            let mut packets = Vec::new();
            while let Ok(message) = self.output.try_recv() {
                match message {
                    OutMsg::Body(body) => {
                        let (kind, _) =
                            split(&body, self.version, State::Play, Direction::Clientbound).unwrap();
                        packets.push((kind, body.as_ref().clone()));
                    }
                    OutMsg::Flush => {}
                    OutMsg::Close(_) => panic!("unit player disconnected"),
                }
            }
            packets
        }
    }
}

#[cfg(test)]
mod tests {
    use super::test_support;
    use super::*;
    use mc_proto::Direction;
    use mc_proto::State;
    use mc_proto::ids::PacketKind as K;
    use mc_proto::packets::{decode, split};

    fn spear_setup(inst: &mut Instance, weapon: ItemStack, yaw: f32, pitch: f32) {
        let p = &mut inst.players[0];
        p.inventory.items[p.inventory.selected] = weapon;
        p.pos = [0.5, 70.0, 0.5];
        p.yaw = yaw;
        p.pitch = pitch;
        p.living.attack_ticker = 100;
    }

    #[test]
    fn piercing_jab_hits_mobs_and_dragon_parts() {
        let mut d = test_support::Driver::new();
        let spear = d.instance.globals.items.get("diamond_spear").unwrap();
        spear_setup(&mut d.instance, ItemStack::new(spear, 1), 0.0, 30.0);
        let mob_id = d
            .instance
            .spawn_static_mob([0.5, 70.0, 2.5], "minecraft:pig", 0.9, 0.9, 100.0);
        let mob_idx = d.instance.mobs.iter().position(|m| m.id == mob_id).unwrap();
        let dragon_id = d
            .instance
            .spawn_dragon([0.5, 70.0, 3.2], mc_types::BlockPos::new(0, 70, 0), None);
        let di = d
            .instance
            .dragons
            .iter()
            .position(|dr| dr.id == dragon_id)
            .unwrap();
        d.instance.dragons[di].parts[0].pos = [0.5, 70.0, 3.2];
        for part in &mut d.instance.dragons[di].parts[1..] {
            part.pos = [0.5, 100.0, 0.5];
        }
        let dragon_before = d.instance.dragons[di].health;

        d.instance.piercing_jab(0);

        assert!(d.instance.mobs[mob_idx].health < 100.0, "jab must damage a mob");
        assert!(
            d.instance.mobs[mob_idx].vel[2] > 0.0,
            "jab knockback pushes the mob away from the attacker: {:?}",
            d.instance.mobs[mob_idx].vel
        );
        assert!(
            d.instance.dragons[di].health < dragon_before,
            "jab must damage a dragon part"
        );
    }

    #[test]
    fn kinetic_weapon_hits_mobs_and_dragon_parts_with_cooldown() {
        let mut d = test_support::Driver::new();
        let spear = d.instance.globals.items.get("diamond_spear").unwrap();
        let weapon = ItemStack::new(spear, 1);
        let look = mc_types::mth::view_vector(0.0, 30.0);
        spear_setup(&mut d.instance, weapon.clone(), 0.0, 30.0);
        // 0.25 blocks/tick along the look ray = 5.0 blocks/s, above the 4.6 relative
        // speed required by the kinetic damage condition while no target is moving.
        d.instance.players[0].last_move = look.map(|v| v * 0.25);

        let mob_id = d
            .instance
            .spawn_static_mob([0.5, 70.0, 2.5], "minecraft:pig", 0.9, 0.9, 100.0);
        let mob_idx = d.instance.mobs.iter().position(|m| m.id == mob_id).unwrap();
        let dragon_id = d
            .instance
            .spawn_dragon([0.5, 70.0, 3.2], mc_types::BlockPos::new(0, 70, 0), None);
        let di = d
            .instance
            .dragons
            .iter()
            .position(|dr| dr.id == dragon_id)
            .unwrap();
        d.instance.dragons[di].parts[0].pos = [0.5, 70.0, 3.2];
        for part in &mut d.instance.dragons[di].parts[1..] {
            part.pos = [0.5, 100.0, 0.5];
        }
        let dragon_before = d.instance.dragons[di].health;

        d.instance.tick_kinetic_weapon(0, 10, 0, &weapon);

        let mob_after = d.instance.mobs[mob_idx].health;
        let dragon_after = d.instance.dragons[di].health;
        assert!(mob_after < 100.0, "kinetic charge must damage a mob");
        assert!(
            dragon_after < dragon_before,
            "kinetic charge must damage a dragon part"
        );
        // `KineticWeapon.damageEntities` remembers the parent dragon, not the part id.
        assert!(d.instance.players[0].stabbed_entities.contains_key(&mob_id));
        assert!(d.instance.players[0].stabbed_entities.contains_key(&dragon_id));

        d.instance.tick_kinetic_weapon(0, 10, 0, &weapon);
        assert_eq!(
            d.instance.mobs[mob_idx].health, mob_after,
            "contact cooldown suppresses a repeated hit in the same tick"
        );
        assert_eq!(d.instance.dragons[di].health, dragon_after);
    }

    #[test]
    fn attack_entity_mob_applies_visual_effects_and_knockback_before_hit() {
        let mut d = test_support::Driver::new();
        let sword = d.instance.globals.items.get("diamond_sword").unwrap();
        {
            let p = &mut d.instance.players[0];
            p.inventory.items[p.inventory.selected] = ItemStack::new(sword, 1).with(
                crate::item::Comp::Enchantments(vec![("minecraft:sharpness".into(), 5)]),
            );
            p.pos = [0.5, 70.0, 0.5];
            p.yaw = 0.0;
            p.pitch = 0.0;
            p.on_ground = true;
            p.sprinting = true;
            p.living.attack_ticker = 100;
            p.living.fall_distance = 0.0;
            p.living.velocity = [1.0, 0.0, 1.0];
        }
        let mob_id = d
            .instance
            .spawn_static_mob([0.5, 70.0, 2.0], "minecraft:pig", 0.9, 0.9, 100.0);
        d.instance.mobs[0].seen_by.insert(d.player);
        d.take();
        d.instance.attack_entity(0, mob_id);

        let packets = d.take();
        let kb_id = d.instance.globals.ids[&d.version].sounds["minecraft:entity.player.attack.knockback"];
        let mut kb_pos = None;
        let mut damage_pos = None;
        let mut magic_crit = false;
        let mut crit = false;
        for (idx, (kind, body)) in packets.iter().enumerate() {
            let (_, r) = split(body, d.version, State::Play, Direction::Clientbound).unwrap();
            match *kind {
                K::PlayClientboundSound => {
                    let sound = decode::<Sound>(r, d.version).unwrap();
                    if sound.id == kb_id {
                        kb_pos = Some(idx);
                    }
                }
                K::PlayClientboundDamageEvent => {
                    decode::<mc_proto::packets::combat::DamageEvent>(r, d.version).unwrap();
                    if damage_pos.is_none() {
                        damage_pos = Some(idx);
                    }
                }
                K::PlayClientboundAnimate => {
                    let animate = decode::<Animate>(r, d.version).unwrap();
                    if animate.action == 5 {
                        magic_crit = true;
                    }
                    if animate.action == 4 {
                        crit = true;
                    }
                }
                _ => {}
            }
        }
        let kb_pos = kb_pos.expect("sprinting full-strength hit plays the knockback sound");
        let damage_pos = damage_pos.expect("a tracked mob receives the DamageEvent");
        assert!(
            kb_pos < damage_pos,
            "`Player.attack` plays the sprint knockback sound before the hit ({kb_pos} < {damage_pos})"
        );
        assert!(
            magic_crit,
            "sharpness magic boost sends the magic-critical animation 5"
        );
        assert!(!crit, "a grounded, non-falling hit is not critical");
        assert!(
            !d.instance.players[0].sprinting,
            "the sprint flag is cleared by the hit"
        );
        let vel = d.instance.players[0].living.velocity;
        assert!(
            (vel[0] - 0.6).abs() < 1e-9 && (vel[2] - 0.6).abs() < 1e-9,
            "sprint knockback scales the attacker's motion: {vel:?}"
        );
        assert!(d.instance.mobs[0].health < 100.0);
    }

    #[test]
    fn attack_entity_mob_mace_smash_and_radial_mob_knockback() {
        let mut d = test_support::Driver::new();
        let mace = d.instance.globals.items.get("mace").unwrap();
        {
            let p = &mut d.instance.players[0];
            p.inventory.items[p.inventory.selected] =
                ItemStack::new(mace, 1).with(crate::item::Comp::Enchantments(vec![
                    ("minecraft:density".into(), 2),
                    ("minecraft:wind_burst".into(), 1),
                ]));
            p.pos = [0.5, 70.0, 0.5];
            p.yaw = 0.0;
            p.pitch = 0.0;
            p.on_ground = false;
            p.sprinting = false;
            p.living.attack_ticker = 100;
            p.living.fall_distance = 6.0;
        }
        let mob_id = d
            .instance
            .spawn_static_mob([0.5, 70.0, 2.0], "minecraft:pig", 0.9, 0.9, 100.0);
        let near_id = d
            .instance
            .spawn_static_mob([1.5, 70.0, 2.0], "minecraft:pig", 0.9, 0.9, 100.0);
        let mob_idx = d.instance.mobs.iter().position(|m| m.id == mob_id).unwrap();
        let near_idx = d.instance.mobs.iter().position(|m| m.id == near_id).unwrap();
        let mob_uuid = d.instance.mobs[mob_idx].uuid;
        d.instance.mobs[mob_idx].on_ground = true;

        d.instance.attack_entity(0, mob_id);

        // Fall 6 => 18 base + Density II (1.0 per block * 6) + 1.5x critical base attack.
        let damaged = 100.0 - d.instance.mobs[mob_idx].health;
        assert!(damaged > 20.0, "mace smash bonus damage: {damaged}");
        assert_eq!(
            d.instance.players[0].living.fall_distance, 0.0,
            "postHurtEnemy resets fall distance after a smash"
        );
        assert_eq!(d.rules().smash_calls, 1);
        assert_eq!(d.rules().smash_victims, vec![mob_uuid]);
        let near = &d.instance.mobs[near_idx];
        assert!(
            near.vel[1] >= 0.69,
            "radial smash knockback tosses nearby mobs upward: {:?}",
            near.vel
        );
        assert!(
            near.vel[0] > 0.5,
            "radial smash knockback pushes nearby mobs away: {:?}",
            near.vel
        );
    }

    #[test]
    fn attack_entity_dragon_part_uses_smash_without_critical() {
        let mut d = test_support::Driver::new();
        let mace = d.instance.globals.items.get("mace").unwrap();
        {
            let p = &mut d.instance.players[0];
            p.inventory.items[p.inventory.selected] = ItemStack::new(mace, 1).with(
                crate::item::Comp::Enchantments(vec![("minecraft:density".into(), 2)]),
            );
            p.pos = [0.5, 70.0, 0.5];
            p.yaw = 0.0;
            p.pitch = 0.0;
            p.on_ground = false;
            p.sprinting = false;
            p.living.attack_ticker = 100;
            p.living.fall_distance = 6.0;
        }
        let dragon_id = d
            .instance
            .spawn_dragon([0.5, 70.0, 2.0], mc_types::BlockPos::new(0, 70, 0), None);
        let di = d
            .instance
            .dragons
            .iter()
            .position(|dr| dr.id == dragon_id)
            .unwrap();
        let dragon_uuid = d.instance.dragons[di].uuid;
        for part in &mut d.instance.dragons[di].parts[1..] {
            part.pos = [0.5, 120.0, 0.5];
        }
        let head_id = d.instance.dragons[di].parts[0].id;
        let before = d.instance.dragons[di].health;
        d.take();

        d.instance.attack_entity(0, head_id);

        let damaged = before - d.instance.dragons[di].health;
        assert!(
            damaged > 20.0,
            "mace smash bonus against a dragon part: {damaged}"
        );
        assert_eq!(
            d.instance.players[0].living.fall_distance, 0.0,
            "postHurtEnemy resets fall distance for the parent dragon smash"
        );
        assert_eq!(d.rules().smash_calls, 1);
        assert_eq!(d.rules().smash_victims, vec![dragon_uuid]);

        let packets = d.take();
        let ids = &d.instance.globals.ids[&d.version];
        let crit_sound = ids.sounds["minecraft:entity.player.attack.crit"];
        let strong_sound = ids.sounds["minecraft:entity.player.attack.strong"];
        let mut has_crit_animate = false;
        let mut has_crit_sound = false;
        let mut has_strong_sound = false;
        for (kind, body) in &packets {
            let (_, r) = split(body, d.version, State::Play, Direction::Clientbound).unwrap();
            match *kind {
                K::PlayClientboundAnimate => {
                    let animate = decode::<Animate>(r, d.version).unwrap();
                    if animate.action == 4 {
                        has_crit_animate = true;
                    }
                }
                K::PlayClientboundSound => {
                    let sound = decode::<Sound>(r, d.version).unwrap();
                    if sound.id == crit_sound {
                        has_crit_sound = true;
                    }
                    if sound.id == strong_sound {
                        has_strong_sound = true;
                    }
                }
                _ => {}
            }
        }
        assert!(
            !has_crit_animate && !has_crit_sound,
            "an EnderDragonPart target cannot be a critical hit"
        );
        assert!(
            has_strong_sound,
            "a full-strength non-critical hit plays the strong attack sound"
        );
    }

    #[test]
    fn hurt_armor_fire_resistant_items_skip_fire_durability() {
        let mut d = test_support::Driver::new();
        let g = d.instance.globals.clone();
        let fire = g.combat.damage.index("minecraft:in_fire").unwrap();
        assert!(g.combat.damage.has_tag(fire, "minecraft:is_fire"));
        for (offset, name) in [
            "netherite_boots",
            "netherite_leggings",
            "netherite_chestplate",
            "netherite_helmet",
        ]
        .iter()
        .enumerate()
        {
            d.instance.players[0].inventory.items[36 + offset] =
                ItemStack::new(g.items.get(name).unwrap(), 1);
        }
        d.instance.hurt_armor(0, 8.0, fire);
        for slot in 36..40 {
            assert!(
                d.instance.players[0].inventory.items[slot]
                    .get(crate::item::CompKind::Damage)
                    .is_none(),
                "netherite armor resists fire durability loss at slot {slot}"
            );
        }
        // A non-fire damage type still wears the same armor by max(1, damage / 4) = 2.
        let physical = g.combat.damage.index("minecraft:player_attack").unwrap();
        assert!(!g.combat.damage.has_tag(physical, "minecraft:is_fire"));
        d.instance.hurt_armor(0, 8.0, physical);
        for slot in 36..40 {
            assert!(
                matches!(
                    d.instance.players[0].inventory.items[slot].get(crate::item::CompKind::Damage),
                    Some(crate::item::Comp::Damage(2))
                ),
                "non-fire damage wears netherite at slot {slot}"
            );
        }
        // Diamond armor is not damage-resistant and loses durability to fire.
        for (offset, name) in [
            "diamond_boots",
            "diamond_leggings",
            "diamond_chestplate",
            "diamond_helmet",
        ]
        .iter()
        .enumerate()
        {
            d.instance.players[0].inventory.items[36 + offset] =
                ItemStack::new(g.items.get(name).unwrap(), 1);
        }
        d.instance.hurt_armor(0, 8.0, fire);
        for slot in 36..40 {
            assert!(
                matches!(
                    d.instance.players[0].inventory.items[slot].get(crate::item::CompKind::Damage),
                    Some(crate::item::Comp::Damage(2))
                ),
                "fire wears diamond armor at slot {slot}"
            );
        }
    }

    fn locked_rules() -> crate::hooks::CombatRules {
        crate::hooks::CombatRules {
            preserve_attack_charge: false,
            shield_stun: false,
            hunger_locked: true,
            natural_regen: true,
            fast_experience: false,
            knockback_only: false,
            combo: false,
        }
    }

    #[test]
    fn hunger_lock_keeps_the_food_level_pinned_and_never_starves() {
        let mut d = test_support::Driver::new();
        std::sync::Arc::make_mut(&mut d.instance.profile).hunger = true;
        let player = d.player;
        d.instance.set_combat_rules(player, locked_rules());
        {
            let p = &mut d.instance.players[0];
            p.living.food = 20;
            p.living.saturation = 0.0;
            p.living.exhaustion = 39.0;
            p.living.health = 10.0;
        }
        for _ in 0..200 {
            {
                let p = &mut d.instance.players[0];
                p.pos = [0.5, 70.0, 0.5];
                p.living.velocity = [0.0; 3];
                p.living.fall_distance = 0.0;
            }
            d.instance.tick_living();
            assert_eq!(
                d.instance.players[0].living.food, 20,
                "a locked hunger bar must stay at 20 on every tick"
            );
        }
        assert_eq!(d.instance.players[0].living.saturation, 0.0);
        assert!(
            d.instance.players[0].living.health >= 10.0,
            "no starvation damage while the hunger lock is on"
        );
    }

    #[test]
    fn locked_combat_rules_clear_exhaustion_and_unlocked_rules_do_not() {
        let mut d = test_support::Driver::new();
        let player = d.player;
        d.instance.players[0].living.exhaustion = 12.0;
        d.instance.set_combat_rules(player, locked_rules());
        assert_eq!(d.instance.players[0].living.exhaustion, 0.0);

        let mut unlocked = locked_rules();
        unlocked.hunger_locked = false;
        d.instance.players[0].living.exhaustion = 12.0;
        d.instance.set_combat_rules(player, unlocked);
        assert_eq!(d.instance.players[0].living.exhaustion, 12.0);
    }

    #[test]
    fn auto_spin_attack_uses_the_fixed_base_damage() {
        let mut d = test_support::Driver::new();
        let trident = ItemStack::new(d.instance.globals.items.get("trident").unwrap(), 1);
        {
            let p = &mut d.instance.players[0];
            p.living.attack_ticker = 100;
            p.spin_ticks = 5;
            p.spin_item = Some(trident);
            p.living.fall_distance = 0.0;
            p.on_ground = true;
            p.sprinting = false;
        }
        let spin = d
            .instance
            .melee_attack_params(0, "minecraft:pig")
            .expect("spin attack parameters");
        assert!(
            (spin.damage - 8.0).abs() < 1e-5,
            "the auto-spin attack uses `autoSpinAttackDmg` (8.0), got {}",
            spin.damage
        );

        d.instance.players[0].spin_ticks = 0;
        d.instance.players[0].spin_item = None;
        let plain = d
            .instance
            .melee_attack_params(0, "minecraft:pig")
            .expect("plain attack parameters");
        assert!(
            (plain.damage - 1.0).abs() < 1e-5,
            "without the spin the attack-damage attribute applies, got {}",
            plain.damage
        );
    }

    #[test]
    fn auto_spin_attack_hits_mobs_in_the_swept_box() {
        let mut d = test_support::Driver::new();
        let trident = ItemStack::new(d.instance.globals.items.get("trident").unwrap(), 1);
        d.instance
            .spawn_static_mob([0.5, 70.0, 1.0], "minecraft:pig", 0.9, 0.9, 100.0);
        d.instance.mobs[0].seen_by.insert(d.player);
        {
            let p = &mut d.instance.players[0];
            p.pos = [0.5, 70.0, 0.5];
            p.spin_previous_pos = p.pos;
            p.spin_ticks = 5;
            p.spin_item = Some(trident);
            p.living.attack_ticker = 100;
            p.living.fall_distance = 0.0;
            p.on_ground = true;
        }
        d.instance.tick_riptide(0);
        assert!(
            d.instance.mobs[0].health < 100.0,
            "the auto-spin attack must damage a mob inside the swept box"
        );
        assert_eq!(
            d.instance.players[0].spin_ticks, 0,
            "the first accepted hit stops the spin"
        );
    }
}
