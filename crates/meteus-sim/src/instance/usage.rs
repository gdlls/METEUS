//! Using items (`LivingEntity.startUsingItem` / `updatingUsingItem` / `completeUsingItem`):
//! eating, drinking (potions, milk, honey), raising shields; mob effects
//! (`addEffect`, `tickEffects`, attribute modifiers, absorption, health boost); item
//! cooldowns.

use super::{Instance, Player};
use crate::consume::ConsumeEffect;
use crate::effects::{Effect, TickAction, tick_action};
use crate::item::{Comp, CompKind, ItemStack};
use crate::menu::OFFHAND;
use mc_proto::packets::combat::*;
use uuid::Uuid;
use vanilla_combat::{DamageSource, Modifier};

/// The item a player is using.
#[derive(Clone, Debug)]
pub struct Using {
    /// 0 main hand, 1 off hand.
    pub hand: i32,
    /// `useItemRemaining`.
    pub remaining: i32,
    pub duration: i32,
    pub item: ItemStack,
    /// Crossbow start/middle sounds already played during this use.
    pub crossbow_sounds: u8,
}

fn hand_slot(p: &Player, hand: i32) -> usize {
    if hand == 1 { OFFHAND } else { p.inventory.selected }
}

impl Instance {
    // ------------------------------------------------------------ cooldowns

    fn cooldown_group(&self, s: &ItemStack) -> String {
        self.globals.items.info(s.item).name.clone()
    }

    pub(super) fn on_cooldown(&self, i: usize, s: &ItemStack) -> bool {
        let g = self.cooldown_group(s);
        self.players[i]
            .cooldowns
            .get(&g)
            .is_some_and(|until| *until > self.ticks)
    }

    /// Remaining cooldown ticks for `item` (0 if ready).
    pub fn cooldown_remaining(&self, u: Uuid, item: mc_data::items::ItemId) -> i32 {
        let Some(i) = self.index(u) else { return 0 };
        let group = &self.globals.items.info(item).name;
        self.players[i]
            .cooldowns
            .get(group)
            .map_or(0, |&until| until.saturating_sub(self.ticks) as i32)
    }

    pub fn has_cooldown(&self, u: Uuid, item: mc_data::items::ItemId) -> bool {
        self.cooldown_remaining(u, item) > 0
    }

    /// `ItemCooldowns.addCooldown`.
    pub fn set_cooldown(&mut self, u: Uuid, item: mc_data::items::ItemId, ticks: i32) {
        let Some(i) = self.index(u) else { return };
        let group = self.globals.items.info(item).name.clone();
        let until = self.ticks + ticks.max(0) as u64;
        let p = &mut self.players[i];
        p.cooldowns.insert(group.clone(), until);
        let pid = self.globals.ids[&p.carry.version].items.item_id(item);
        p.send(&Cooldown {
            item: pid,
            group,
            ticks,
        });
    }

    /// Ends every item cooldown of a player.
    pub fn clear_cooldowns(&mut self, u: Uuid) {
        let Some(i) = self.index(u) else { return };
        let g = self.globals.clone();
        let now = self.ticks;
        let p = &mut self.players[i];
        for (group, until) in std::mem::take(&mut p.cooldowns) {
            if until > now
                && let Some(item) = g.items.get(&group)
            {
                p.send(&Cooldown {
                    item: g.ids[&p.carry.version].items.item_id(item),
                    group,
                    ticks: 0,
                });
            }
        }
    }

    // ------------------------------------------------------------ using items

    /// `Item.use` for the items the server simulates; returns true if use started.
    pub(super) fn start_using(&mut self, i: usize, hand: i32) -> bool {
        let g = self.globals.clone();
        let p = &self.players[i];
        if p.living.dead || p.game_mode == 3 {
            return false;
        }
        let stack = p.inventory.items[hand_slot(p, hand)].clone();
        if stack.is_empty() || self.on_cooldown(i, &stack) {
            return false;
        }
        if self.is_crossbow(&stack) && self.fire_crossbow(i, hand) {
            return true;
        }
        let p = &self.players[i];
        let duration = if g.items.info(stack.item).name == "minecraft:trident" {
            if stack.next_damage_will_break(&g.items)
                || (crate::mining::enchantment_level(&stack, "minecraft:riptide") > 0
                    && !(self.in_water_at(p.pos) || (self.weather.raining && self.can_see_sky(p.pos))))
            {
                // Riptide requires water or rain.
                return false;
            }
            72000
        } else if g.uses.shields.contains_key(&stack.item) {
            72000
        } else if let Some(kw) = g.uses.kinetic_weapons.get(&stack.item).cloned() {
            let pos = p.pos;
            if let Some(sound) = &kw.sound {
                self.play_sound(pos, sound, 7, 1.0, 1.0);
            }
            self.players[i].stabbed_entities.clear();
            72000
        } else if self.is_bow(&stack) || self.is_crossbow(&stack) {
            let ammo = if self.is_crossbow(&stack) {
                self.find_crossbow_ammo(i)
            } else {
                self.find_arrow(i)
            };
            if ammo.is_none() && p.game_mode != 1 {
                return false;
            }
            72000
        } else if let Some(c) = g.uses.consumables.get(&stack.item) {
            if let Some(f) = g.uses.food.get(&stack.item)
                && !f.can_always_eat
                && p.living.food >= 20
                && p.game_mode != 1
            {
                return false;
            }
            c.ticks
        } else {
            return false;
        };
        let p = &mut self.players[i];
        p.using = Some(Using {
            hand,
            remaining: duration,
            duration,
            item: stack,
            crossbow_sounds: 0,
        });
        p.data_dirty = true;
        true
    }

    /// `Equippable.swapWithEquipmentSlot`: a right click puts armor on, or trades it with the
    /// piece worn. Returns true if the held item is one that is worn this way.
    pub(super) fn equip_from_hand(&mut self, i: usize, hand: i32) -> bool {
        let g = self.globals.clone();
        let p = &self.players[i];
        let slot = hand_slot(p, hand);
        let held = p.inventory.items[slot].clone();
        if held.is_empty() || p.living.dead || p.game_mode == 3 {
            return false;
        }
        let Some(sound) = g.uses.swappable.get(&held.item) else {
            return false;
        };
        let Some(armor) = g.items.info(held.item).equip.and_then(|e| e.armor_index()) else {
            return false;
        };
        let creative = p.game_mode == 1;
        let worn = p.inventory.items[36 + armor].clone();
        let bound = crate::mining::enchantment_level(&worn, "minecraft:binding_curse") > 0;
        if (bound && !creative) || held.same_item_same_components(&worn) {
            self.force_held_slot(i);
            return true;
        }
        let pos = p.pos;
        let inv = &mut self.players[i].inventory;
        inv.items[36 + armor] = if creative {
            held.copy_with_count(1)
        } else {
            inv.items[slot].split(1)
        };
        let mut left = ItemStack::EMPTY;
        if held.count <= 1 {
            if !worn.is_empty() {
                inv.items[slot] = worn;
            }
        } else if !worn.is_empty() {
            left = worn;
            inv.add(&mut left, &g.items);
        }
        self.play_sound(pos, sound, 7, 1.0, 1.0);
        self.drop_items(i, vec![left]);
        true
    }

    /// `releaseUsingItem`: a drawn bow shoots.
    pub(super) fn release_using(&mut self, i: usize) {
        if let Some(u) = self.players[i].using.clone()
            && self.is_bow(&u.item)
        {
            let bow = self.players[i].inventory.items[hand_slot(&self.players[i], u.hand)].clone();
            self.stop_using(i);
            self.release_bow(i, u.hand, u.duration - u.remaining, bow);
            return;
        }
        if let Some(u) = self.players[i].using.clone()
            && self.globals.items.info(u.item.item).name == "minecraft:trident"
        {
            let trident = self.players[i].inventory.items[hand_slot(&self.players[i], u.hand)].clone();
            self.stop_using(i);
            self.release_trident(i, u.hand, u.duration - u.remaining, trident);
            return;
        }
        self.stop_using(i);
    }

    pub(super) fn stop_using(&mut self, i: usize) {
        let p = &mut self.players[i];
        p.stabbed_entities.clear();
        if p.using.take().is_some() {
            p.data_dirty = true;
        }
    }

    /// Ticks the shield is up (`getTicksUsingItem`), if the player blocks with one.
    pub(super) fn blocking_with(&self, i: usize) -> Option<&crate::consume::BlocksAttacks> {
        let p = &self.players[i];
        let u = p.using.as_ref()?;
        let b = self.globals.uses.shields.get(&u.item.item)?;
        (u.duration - u.remaining >= b.delay_ticks).then_some(b)
    }

    /// `updatingUsingItem` for every player.
    pub(super) fn tick_using(&mut self) {
        let g = self.globals.clone();
        let mut finish = Vec::new();
        let mut sounds = Vec::new();
        let mut kinetics = Vec::new();
        for i in 0..self.players.len() {
            let p = &mut self.players[i];
            let Some(hand) = p.using.as_ref().map(|u| u.hand) else {
                continue;
            };
            let slot = hand_slot(p, hand);
            let held = p.inventory.items[slot].clone();
            let uuid = p.uuid();
            let Some(u) = &mut p.using else { continue };
            if !held.same_item_same_components(&u.item) {
                p.using = None;
                p.stabbed_entities.clear();
                p.data_dirty = true;
                continue;
            }
            u.remaining -= 1;
            if g.uses.kinetic_weapons.contains_key(&u.item.item) {
                kinetics.push((uuid, u.duration - u.remaining, hand, held));
            }
            if let Some(c) = g.uses.consumables.get(&u.item.item) {
                // Eating/drinking sounds every 4 ticks after the first 7.
                if u.remaining <= u.duration - 7 && u.remaining % 4 == 0 && u.remaining > 0 {
                    sounds.push((p.pos, c.sound.clone()));
                }
                if u.remaining <= 0 {
                    finish.push(p.uuid());
                }
            }
        }
        for (pos, s) in sounds {
            let pitch = (self.rng.next_f32() - self.rng.next_f32()) * 0.2 + 1.0;
            let volume = 0.5 + 0.5 * (self.rng.next_f32() * 2.0).floor();
            self.play_sound(pos, &s, 7, volume, pitch);
        }
        for (uuid, elapsed, hand, weapon) in kinetics {
            if let Some(i) = self.index(uuid) {
                self.tick_kinetic_weapon(i, elapsed, hand, &weapon);
            }
        }
        for u in finish {
            if let Some(i) = self.index(u) {
                self.finish_using(i);
            }
        }
    }

    /// `completeUsingItem` + `Consumable.onConsume`.
    fn finish_using(&mut self, i: usize) {
        let g = self.globals.clone();
        let Some(u) = self.players[i].using.take() else {
            return;
        };
        self.players[i].data_dirty = true;
        let uuid = self.players[i].uuid();
        let mut ev = crate::hooks::ItemConsume {
            player: uuid,
            item: u.item.clone(),
            hand: u.hand,
            cancelled: false,
        };
        self.fire(&mut ev);
        let Some(i) = self.index(uuid) else { return };
        if ev.cancelled {
            self.force_held_slot(i);
            return;
        }
        let item = u.item.item;
        let pos = self.players[i].pos;
        if let Some(f) = g.uses.food.get(&item) {
            let l = &mut self.players[i].living;
            l.food = (l.food + f.nutrition).clamp(0, 20);
            l.saturation = (l.saturation + f.saturation).clamp(0.0, l.food as f32);
            let pitch = 0.9 + self.rng.next_f32() * 0.1;
            self.play_sound(pos, "minecraft:entity.player.burp", 7, 0.5, pitch);
        }
        if let Some(c) = g.uses.consumables.get(&item) {
            for e in &c.effects {
                match e {
                    ConsumeEffect::Apply { effects, probability } => {
                        if self.rng.next_f32() < *probability {
                            for eff in effects {
                                self.add_effect_index(i, eff.clone());
                            }
                        }
                    }
                    ConsumeEffect::ClearAll => self.clear_effects(i),
                    ConsumeEffect::Remove(ids) => {
                        for id in ids {
                            self.remove_effect_index(i, *id);
                        }
                    }
                }
            }
        }
        if let Some(Comp::Potion(name)) = u.item.get(CompKind::PotionContents) {
            for eff in g.effects.potion(name).to_vec() {
                self.add_effect_index(i, eff);
            }
        }
        let Some(i) = self.index(uuid) else { return };
        let p = &mut self.players[i];
        p.send(&EntityEvent {
            entity_id: p.carry.entity_id,
            event: 9,
        });
        if p.game_mode != 1 {
            let slot = hand_slot(p, u.hand);
            p.inventory.items[slot].shrink(1);
            if let Some((rid, n)) = g.uses.remainders.get(&item) {
                let rem = ItemStack::new(*rid, *n);
                if p.inventory.items[slot].is_empty() {
                    p.inventory.items[slot] = rem;
                } else {
                    let mut rem = rem;
                    if !p.inventory.add(&mut rem, &g.items) || !rem.is_empty() {
                        self.drop_items(i, vec![rem]);
                    }
                }
            }
        }
    }

    // ------------------------------------------------------------ shields

    /// The blocked part of a hit (`resolveBlockedDamage`), 0 if not blocked.
    pub(super) fn blocked_damage(&self, t: usize, src: &DamageSource, damage: f32) -> f32 {
        if let Some((id, _)) = &src.direct
            && self
                .projectiles
                .iter()
                .any(|p| p.id == *id && p.pierce_level() > 0)
        {
            return 0.0;
        }
        let Some(b) = self.blocking_with(t) else {
            return 0.0;
        };
        let p = &self.players[t];
        if p.using.as_ref().is_some_and(|u| self.on_cooldown(t, &u.item)) {
            return 0.0;
        }
        if let Some(tag) = &b.bypassed_by
            && self.globals.combat.damage.has_tag(src.ty, tag)
        {
            return 0.0;
        }
        let Some(sp) = src.position else { return 0.0 };
        // View direction from the head yaw (pitch ignored), against the horizontal direction.
        let yaw = p.yaw.to_radians() as f64;
        let view = [-yaw.sin(), 0.0, yaw.cos()];
        let (dx, dz) = (sp[0] - p.pos[0], sp[2] - p.pos[2]);
        let len = (dx * dx + dz * dz).sqrt();
        let angle = if len < 1.0E-4 {
            std::f64::consts::PI
        } else {
            ((dx * view[0] + dz * view[2]) / len).clamp(-1.0, 1.0).acos()
        };
        // Default damage reduction: everything within 90 degrees.
        if angle <= 90f64.to_radians() {
            damage.max(0.0)
        } else {
            0.0
        }
    }

    /// `blockingItemEffects`: shield durability, the attacker pushed back, axes disable it.
    pub(super) fn shield_effects(&mut self, t: usize, src: &DamageSource, blocked: f32) {
        let g = self.globals.clone();
        let Some(u) = self.players[t].using.clone() else {
            return;
        };
        let Some(b) = g.uses.shields.get(&u.item.item).cloned() else {
            return;
        };
        let mut shield_broke = false;
        if blocked >= b.threshold && self.players[t].game_mode != 1 {
            let mut amount = (b.base + b.factor * blocked).floor() as i32;
            amount = amount.min(super::combat::MAX_DURABILITY_ROLLS);
            let slot = hand_slot(&self.players[t], u.hand);
            let s = &self.players[t].inventory.items[slot];
            let max = s.max_damage(&g.items);
            if max > 0 && s.get(CompKind::Unbreakable).is_none() {
                let mut rolled = 0;
                let ench = crate::living::enchantments(s);
                for _ in 0..amount {
                    let mut rnd = || self.rng.next_f32();
                    let keep = g.combat.modify(
                        vanilla_combat::enchant::Component::ItemDamage,
                        ench,
                        1.0,
                        "minecraft:player",
                        None,
                        None,
                        None,
                        &mut rnd,
                    );
                    if keep >= 0.5 {
                        rolled += 1;
                    }
                }
                amount = rolled;
                let s = &mut self.players[t].inventory.items[slot];
                let d = match s.get(CompKind::Damage) {
                    Some(Comp::Damage(d)) => *d,
                    _ => 0,
                } + amount;
                if d >= max {
                    s.shrink(1);
                    shield_broke = true;
                } else if amount > 0 {
                    s.set(Comp::Damage(d));
                }
            }
        }
        if shield_broke {
            self.stop_using(t);
        }
        let pos = self.players[t].pos;
        if let Some(snd) = &b.block_sound {
            let pitch = 0.8 + self.rng.next_f32() * 0.4;
            self.play_sound(pos, snd, 7, 1.0, pitch);
        }
        let victim_id = self.players[t].carry.entity_id;
        for o in &self.players {
            if self.players[t].seen_by.contains(&o.uuid()) || o.carry.entity_id == victim_id {
                o.send(&EntityEvent {
                    entity_id: victim_id,
                    event: 29,
                });
            }
        }
        let is_projectile = g.combat.damage.has_tag(src.ty, "minecraft:is_projectile");
        let Some(a) = src.direct.as_ref().and_then(|(id, _)| self.player_by_entity(*id)) else {
            return;
        };
        if blocked <= 0.0 || is_projectile {
            return;
        }
        // `blockedByItem`: the attacker is pushed back (away from defender) and told so.
        let (ax, az) = (pos[0] - self.players[a].pos[0], pos[2] - self.players[a].pos[2]);
        self.knockback(a, 0.5, ax, az);
        self.players[a].living.hurt_marked = true;
        // An axe (weapon with disable time) puts the shield on cooldown.
        let weapon = self.players[a].inventory.selected_item().clone();
        if let Some((_, secs)) = g.combat.weapon(weapon.item.0)
            && secs > 0.0
        {
            let ticks = (secs * 20.0 * b.disable_cooldown_scale) as i32;
            let victim = self.players[t].uuid();
            self.set_cooldown(victim, u.item.item, ticks);
            if let Some(t) = self.index(victim) {
                self.stop_using(t);
            }
            if let Some(snd) = &b.disabled_sound {
                let pitch = 0.8 + self.rng.next_f32() * 0.4;
                self.play_sound(pos, snd, 7, 0.8, pitch);
            }
        }
    }

    // ------------------------------------------------------------ effects

    fn effect_packet(&self, p: &Player, e: &Effect) -> Option<UpdateMobEffect> {
        let ids = &self.globals.ids[&p.carry.version].effects;
        let id = *ids.get(e.def)?;
        (id >= 0).then(|| UpdateMobEffect {
            entity_id: p.carry.entity_id,
            effect: id,
            amplifier: e.amplifier,
            duration: e.duration,
            flags: e.flags(),
        })
    }

    fn apply_effect_attributes(&mut self, i: usize, e: &Effect, add: bool) {
        let g = self.globals.clone();
        let def = &g.effects.defs[e.def];
        let l = &mut self.players[i].living;
        for (attr, id, amount, op) in &def.attrs {
            l.attrs.remove(*attr, id);
            if add {
                l.attrs.add(
                    *attr,
                    Modifier {
                        id: id.clone(),
                        amount: amount * (e.amplifier + 1) as f64,
                        op: *op,
                    },
                );
            }
        }
        // Lower max health or max absorption clamps the current values.
        let max_h = l.attrs.value(g.attrs.max_health) as f32;
        if l.health > max_h {
            l.health = max_h;
        }
        let max_a = l.attrs.value(g.attrs.max_absorption) as f32;
        if l.absorption > max_a {
            l.absorption = max_a;
            l.absorption_dirty = true;
        }
    }

    /// `LivingEntity.addEffect`.
    pub(super) fn add_effect_index(&mut self, i: usize, e: Effect) {
        let g = self.globals.clone();
        let def = g.effects.defs[e.def].clone();
        if def.instant {
            self.instant_effect(i, &def.name, e.amplifier);
            return;
        }
        let p = &mut self.players[i];
        let existing = p.living.effects.iter_mut().find(|x| x.def == e.def);
        let (changed, _started) = match existing {
            Some(x) => (x.update(&e), false),
            None => {
                p.living.effects.push(e.clone());
                (true, true)
            }
        };
        // `MobEffectInstance.onEffectStarted` runs for every application, also one that is only
        // remembered under a stronger or longer effect: a golden apple always refills to its own
        // absorption hearts.
        let absorbs = def.name == "minecraft:absorption";
        if !changed {
            if absorbs {
                self.start_absorption(i, e.amplifier);
            }
            return;
        }
        let amplifier = e.amplifier;
        let cur = self.players[i]
            .living
            .effects
            .iter()
            .find(|x| x.def == e.def)
            .cloned()
            .unwrap_or(e);
        self.apply_effect_attributes(i, &cur, true);
        if absorbs {
            self.start_absorption(i, amplifier);
        }
        let p = &self.players[i];
        if let Some(pk) = self.effect_packet(p, &cur) {
            p.send(&pk);
        }
        self.players[i].data_dirty = true;
    }

    /// `AbsorptionMobEffect.onEffectStarted`.
    fn start_absorption(&mut self, i: usize, amplifier: i32) {
        let max = self.players[i]
            .living
            .attrs
            .value(self.globals.attrs.max_absorption) as f32;
        let l = &mut self.players[i].living;
        l.absorption = l.absorption.max(4.0 * (1 + amplifier) as f32).min(max);
        l.absorption_dirty = true;
    }

    pub(super) fn remove_effect_index(&mut self, i: usize, def: usize) {
        let p = &mut self.players[i];
        let Some(pos) = p.living.effects.iter().position(|x| x.def == def) else {
            return;
        };
        let e = p.living.effects.remove(pos);
        self.apply_effect_attributes(i, &e, false);
        let p = &self.players[i];
        if let Some(&id) = self.globals.ids[&p.carry.version].effects.get(def)
            && id >= 0
        {
            p.send(&RemoveMobEffect {
                entity_id: p.carry.entity_id,
                effect: id,
            });
        }
        self.players[i].data_dirty = true;
    }

    pub(super) fn clear_effects(&mut self, i: usize) {
        let defs: Vec<usize> = self.players[i].living.effects.iter().map(|e| e.def).collect();
        for d in defs {
            self.remove_effect_index(i, d);
        }
    }

    fn instant_effect(&mut self, i: usize, name: &str, amplifier: i32) {
        match tick_action(name, amplifier, 1) {
            TickAction::InstantHeal(h) => {
                let a = self.globals.attrs;
                self.players[i].living.heal(h, &a);
            }
            TickAction::InstantHarm(d) => {
                let ty = self.globals.combat.damage.index("minecraft:magic").unwrap_or(0);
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
            _ => {}
        }
    }

    /// `LivingEntity.tickEffects`.
    pub(super) fn tick_effects(&mut self) {
        let g = self.globals.clone();
        let players: Vec<Uuid> = self.players.iter().map(|p| p.uuid()).collect();
        for uuid in players {
            let Some(i) = self.index(uuid) else { continue };
            if self.players[i].living.dead || self.players[i].living.effects.is_empty() {
                continue;
            }
            let list = self.players[i].living.effects.clone();
            for e in list {
                let Some(i) = self.index(uuid) else { break };
                let name = g.effects.defs[e.def].name.clone();
                let when = if e.infinite() {
                    self.ticks as i32
                } else {
                    e.duration
                };
                let mut keep = true;
                match tick_action(&name, e.amplifier, when) {
                    TickAction::Heal(h) => {
                        let a = g.attrs;
                        self.players[i].living.heal(h, &a);
                    }
                    TickAction::Poison(d) | TickAction::Wither(d) => {
                        let poison = matches!(tick_action(&name, e.amplifier, when), TickAction::Poison(_));
                        if !poison || self.players[i].living.health > 1.0 {
                            let ty = g
                                .combat
                                .damage
                                .index(if poison {
                                    "minecraft:magic"
                                } else {
                                    "minecraft:wither"
                                })
                                .unwrap_or(0);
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
                    TickAction::Exhaust(x) => self.players[i].living.add_exhaustion(x),
                    TickAction::Saturate(n) => {
                        let l = &mut self.players[i].living;
                        l.food = (l.food + n).clamp(0, 20);
                        l.saturation = (l.saturation + n as f32 * 2.0).clamp(0.0, l.food as f32);
                    }
                    TickAction::KeepWhileAbsorbing => keep = self.players[i].living.absorption > 0.0,
                    _ => {}
                }
                let Some(i) = self.index(uuid) else { break };
                let p = &mut self.players[i];
                let Some(cur) = p.living.effects.iter_mut().find(|x| x.def == e.def) else {
                    continue;
                };
                let (active, fell_back) = cur.tick_down();
                if !keep || !active {
                    self.remove_effect_index(i, e.def);
                } else if fell_back {
                    let cur = cur.clone();
                    self.apply_effect_attributes(i, &cur, true);
                    let p = &self.players[i];
                    if let Some(pk) = self.effect_packet(p, &cur) {
                        p.send(&pk);
                    }
                }
            }
        }
    }

    // ------------------------------------------------------------ public API

    /// Gives a player an effect by name (`minecraft:speed`), duration in ticks (-1 = infinite).
    pub fn add_effect(&mut self, u: Uuid, name: &str, amplifier: i32, duration: i32) -> bool {
        let Some(def) = self.globals.effects.get(name) else {
            return false;
        };
        let Some(i) = self.index(u) else { return false };
        self.add_effect_index(i, Effect::new(def, amplifier, duration));
        true
    }

    pub fn remove_effect(&mut self, u: Uuid, name: &str) {
        if let (Some(def), Some(i)) = (self.globals.effects.get(name), self.index(u)) {
            self.remove_effect_index(i, def);
        }
    }

    pub fn clear_player_effects(&mut self, u: Uuid) {
        if let Some(i) = self.index(u) {
            self.clear_effects(i);
        }
    }

    pub fn has_effect(&self, u: Uuid, name: &str) -> bool {
        let Some(i) = self.index(u) else {
            return false;
        };
        let effects = &self.players[i].living.effects;
        // Most players carry no effects at all: skip the effect-name hash lookup for them.
        if effects.is_empty() {
            return false;
        }
        let Some(def) = self.globals.effects.get(name) else {
            return false;
        };
        effects.iter().any(|e| e.def == def)
    }

    /// Effect amplifier, if active.
    pub(super) fn effect_amp(&self, i: usize, name: &str) -> Option<i32> {
        let effects = &self.players[i].living.effects;
        if effects.is_empty() {
            return None;
        }
        let def = self.globals.effects.get(name)?;
        effects.iter().find(|e| e.def == def).map(|e| e.amplifier)
    }

    /// Invulnerability ticks after a hit (Bukkit `setNoDamageTicks`).
    pub fn set_no_damage_ticks(&mut self, u: Uuid, ticks: i32) {
        if let Some(i) = self.index(u) {
            self.players[i].living.invulnerable_time = ticks;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::containers::test_support;
    use super::*;
    use mc_data::blocks::BlockState;
    use mc_proto::packets::Packet;
    use mc_proto::packets::inventory::*;
    use mc_types::BlockPos;

    fn item(inst: &Instance, name: &str, n: i32) -> ItemStack {
        ItemStack::new(inst.globals.items.get(name).unwrap(), n)
    }

    fn state(inst: &Instance, name: &str, props: &[(&str, &str)]) -> BlockState {
        let props: Vec<(String, String)> = props.iter().map(|(k, v)| ((*k).into(), (*v).into())).collect();
        inst.maps.blocks.state(name, &props).unwrap()
    }

    fn send(inst: &mut Instance, u: Uuid, p: &impl Packet) {
        let body = mc_proto::packets::encode_to_vec(p, mc_proto::ProtocolVersion::V774).unwrap();
        inst.handle_packet(u, &body);
    }

    fn use_on(pos: BlockPos, cursor: [f32; 3]) -> UseItemOn {
        UseItemOn {
            hand: 0,
            pos,
            face: 1,
            cursor,
            inside: false,
            world_border_hit: false,
            sequence: 1,
        }
    }

    fn action(action: DigAction, pos: BlockPos) -> PlayerActionIn {
        PlayerActionIn {
            action,
            pos,
            face: 1,
            sequence: 1,
        }
    }

    const USE: UseItem = UseItem {
        hand: 0,
        sequence: 1,
        yaw: 0.0,
        pitch: 0.0,
    };

    #[test]
    fn right_click_wears_and_swaps_armor() {
        let mut inst = test_support::instance();
        let (u, _rx) = test_support::attach(&mut inst, "A", [0.5, 70.0, 0.5], 0);
        let iron = item(&inst, "iron_chestplate", 1);
        let elytra = item(&inst, "elytra", 1);
        inst.players[0].inventory.items[0] = iron.clone();
        send(&mut inst, u, &USE);
        let inv = &inst.players[0].inventory;
        assert!(inv.items[0].is_empty());
        assert_eq!(inv.items[38], iron);
        inst.players[0].inventory.items[0] = elytra.clone();
        send(&mut inst, u, &USE);
        assert_eq!(inst.players[0].inventory.items[0], iron);
        assert_eq!(inst.players[0].inventory.items[38], elytra);
        // Curse of Binding holds; heads are not swappable.
        let bound = iron
            .clone()
            .with(Comp::Enchantments(vec![("minecraft:binding_curse".into(), 1)]));
        inst.players[0].inventory.items[38] = bound.clone();
        send(&mut inst, u, &USE);
        assert_eq!(inst.players[0].inventory.items[38], bound);
        assert_eq!(inst.players[0].inventory.items[0], iron);
        let head = item(&inst, "zombie_head", 1);
        inst.players[0].inventory.items[0] = head.clone();
        send(&mut inst, u, &USE);
        assert_eq!(inst.players[0].inventory.items[0], head);
        assert!(inst.players[0].inventory.items[39].is_empty());
    }

    #[test]
    fn old_clients_keep_their_movement_rotation_when_using_an_item() {
        let mut inst = test_support::instance();
        let (u, _rx) = test_support::attach(&mut inst, "A", [0.5, 70.0, 0.5], 0);
        for (v, want) in [
            (mc_proto::ProtocolVersion::V765, (90.0, 30.0)),
            (mc_proto::ProtocolVersion::V766, (90.0, 30.0)),
            (mc_proto::ProtocolVersion::V767, (10.0, 20.0)),
        ] {
            inst.players[0].carry.version = v;
            (inst.players[0].yaw, inst.players[0].pitch) = (90.0, 30.0);
            let body = mc_proto::packets::encode_to_vec(
                &UseItem {
                    yaw: 10.0,
                    pitch: 20.0,
                    ..USE
                },
                v,
            )
            .unwrap();
            inst.handle_packet(u, &body);
            assert_eq!(inst.rotation(u), Some(want), "{v:?}");
        }
    }

    #[test]
    fn the_dead_cannot_open_chests_drop_items_or_wear_armor() {
        let mut inst = test_support::instance();
        let (u, _rx) = test_support::attach(&mut inst, "A", [0.5, 70.0, 0.5], 0);
        let pos = BlockPos::new(2, 70, 0);
        let chest = state(&inst, "minecraft:chest", &[]);
        inst.set_block(pos, chest);
        inst.players[0].inventory.items[0] = item(&inst, "iron_chestplate", 1);
        inst.players[0].living.dead = true;
        send(&mut inst, u, &use_on(pos, [0.5; 3]));
        assert!(inst.players[0].open_menu.is_none());
        send(&mut inst, u, &USE);
        send(&mut inst, u, &action(DigAction::DropAll, pos));
        assert_eq!(inst.players[0].inventory.items[0].count, 1);
        assert!(inst.items.is_empty());
        inst.players[0].living.dead = false;
        send(&mut inst, u, &use_on(pos, [0.5; 3]));
        assert!(inst.players[0].open_menu.is_some());
    }

    #[test]
    fn spectators_and_adventure_players_do_not_use_items_on_the_world() {
        let mut inst = test_support::instance();
        let (u, _rx) = test_support::attach(&mut inst, "A", [0.5, 70.0, 0.5], 3);
        let pos = BlockPos::new(2, 70, 0);
        let tnt = state(&inst, "minecraft:tnt", &[]);
        let stone = state(&inst, "minecraft:stone", &[]);
        inst.set_block(pos, tnt);
        inst.players[0].inventory.items[0] = item(&inst, "flint_and_steel", 1);
        send(&mut inst, u, &use_on(pos, [0.5, 1.0, 0.5]));
        assert_eq!(inst.block_at(pos), tnt);
        assert!(inst.explosives.is_empty());
        inst.players[0].inventory.items[0] = item(&inst, "snowball", 4);
        send(&mut inst, u, &USE);
        assert!(inst.projectiles.is_empty());
        inst.set_block(pos, stone);
        inst.players[0].inventory.items[0] = item(&inst, "flint_and_steel", 1);
        for (mode, lit) in [(3, false), (2, false), (0, true)] {
            inst.players[0].game_mode = mode;
            send(&mut inst, u, &use_on(pos, [0.5, 1.0, 0.5]));
            assert_eq!(
                inst.block_at(BlockPos::new(2, 71, 0)).0 != 0,
                lit,
                "game mode {mode}"
            );
        }
    }

    #[test]
    fn a_bare_stop_does_not_break_a_block_put_back_where_one_was_dug() {
        let mut inst = test_support::instance();
        let (u, _rx) = test_support::attach(&mut inst, "A", [0.5, 70.0, 0.5], 0);
        inst.players[0].on_ground = true;
        let pos = BlockPos::new(2, 70, 0);
        let dirt = state(&inst, "minecraft:dirt", &[]);
        inst.set_block(pos, dirt);
        send(&mut inst, u, &action(DigAction::StartDestroy, pos));
        inst.ticks += 20;
        send(&mut inst, u, &action(DigAction::StopDestroy, pos));
        assert!(inst.block_at(pos).0 == 0);
        inst.set_block(pos, dirt);
        inst.ticks += 200;
        send(&mut inst, u, &action(DigAction::StopDestroy, pos));
        assert_eq!(inst.block_at(pos), dirt);
    }

    #[test]
    fn placing_checks_cursor_border_and_bodies() {
        let mut inst = test_support::instance();
        let (u, _rx) = test_support::attach(&mut inst, "A", [0.5, 70.0, 0.5], 0);
        let floor = BlockPos::new(3, 69, 0);
        let above = BlockPos::new(3, 70, 0);
        let stone = state(&inst, "minecraft:stone", &[]);
        inst.set_block(floor, stone);
        inst.players[0].inventory.items[0] = item(&inst, "stone", 64);
        let place = |inst: &mut Instance, cursor: [f32; 3]| {
            send(inst, u, &use_on(floor, cursor));
            let placed = inst.block_at(above) == stone;
            inst.set_block(above, BlockState::AIR);
            placed
        };
        let top = [0.5, 1.0, 0.5];
        assert!(place(&mut inst, top));
        assert!(!place(&mut inst, [f32::NAN, 1.0, 0.5]));
        inst.set_world_border(0.0, 0.0, 6.0);
        assert!(!place(&mut inst, top));
        send(&mut inst, u, &action(DigAction::StartDestroy, floor));
        assert!(!inst.players[0].dig.destroying);
        inst.set_world_border(0.0, 0.0, 8.0);
        assert!(place(&mut inst, top));
        // A visible player is in the way, a hidden one is not.
        let (other, _rx2) = test_support::attach(&mut inst, "B", [3.5, 70.0, 0.5], 0);
        assert!(!place(&mut inst, top));
        inst.set_visible(u, other, false);
        assert!(place(&mut inst, top));
        inst.remove(other, crate::hooks::LeaveReason::Disconnect);
        inst.spawn_static_mob([3.5, 70.0, 0.5], "minecraft:creeper", 0.6, 1.7, 20.0);
        assert!(!place(&mut inst, top));
        assert_eq!(inst.players[0].inventory.items[0].count, 61);
    }

    #[test]
    fn filled_shulker_boxes_drop_in_creative_and_waterlogged_blocks_leave_water() {
        let mut inst = test_support::instance();
        let (_u, _rx) = test_support::attach(&mut inst, "A", [0.5, 70.0, 0.5], 1);
        let pos = BlockPos::new(2, 70, 0);
        let shulker = state(&inst, "minecraft:shulker_box", &[("facing", "up")]);
        inst.set_block(pos, shulker);
        assert!(inst.destroy_block(0, pos));
        assert!(inst.items.is_empty(), "an empty box is gone in creative");
        inst.set_block(pos, shulker);
        let gold = item(&inst, "gold_ingot", 7);
        inst.set_container_items(pos, vec![gold.clone()]);
        assert!(inst.destroy_block(0, pos));
        assert_eq!(inst.items.len(), 1);
        assert_eq!(
            inst.items[0].stack.get(CompKind::Container),
            Some(&Comp::Container(vec![(0, gold)]))
        );

        let wall = BlockPos::new(4, 70, 0);
        let ladder_at = BlockPos::new(3, 70, 0);
        let stone = state(&inst, "minecraft:stone", &[]);
        let ladder = state(
            &inst,
            "minecraft:ladder",
            &[("facing", "west"), ("waterlogged", "true")],
        );
        inst.set_block(wall, stone);
        inst.set_block(ladder_at, ladder);
        inst.set_block(wall, BlockState::AIR);
        assert_eq!(
            inst.block_at(ladder_at),
            state(&inst, "minecraft:water", &[("level", "0")])
        );
    }

    #[test]
    fn a_sign_editor_who_walks_away_frees_the_sign() {
        let mut inst = test_support::instance();
        let (_a, _rx) = test_support::attach(&mut inst, "A", [0.5, 70.0, 0.5], 0);
        let (b, _rx2) = test_support::attach(&mut inst, "B", [0.5, 70.0, 0.5], 0);
        let pos = BlockPos::new(2, 70, 0);
        let sign = state(&inst, "minecraft:oak_sign", &[]);
        inst.set_block(pos, sign);
        assert!(inst.use_sign(0, 0, pos));
        inst.check_sign_editors();
        inst.use_sign(1, 0, pos);
        assert_ne!(inst.sign_editors[&pos].0, b);
        inst.players[0].pos[0] += 40.0;
        inst.check_sign_editors();
        inst.use_sign(1, 0, pos);
        assert_eq!(inst.sign_editors[&pos].0, b);
    }
}
