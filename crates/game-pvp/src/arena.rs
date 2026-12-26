//! Common lifecycle for the three open arenas (`pvp_uhc`, `pvp_pot`, `pvp_underwater`).
use crate::uhc::CombatTagMap;
use mc_text::Component;
use mc_text::minimessage::parse as mini;
use mc_types::BlockPos;
use meteus_hub::cosmetics;
use meteus_sim::hooks::{LeaveReason, Priority, Registry};
use meteus_sim::instance::Instance;
use meteus_sim::profile::SimProfile;
use platform_db::economy::CounterOp;
use std::collections::HashSet;
use uuid::Uuid;

/// Lifts a player whose body ended up inside blocks (the map was reset around them, or someone
/// built over the spawn) to the first free space above, so they do not suffocate.
pub(crate) fn unstick(inst: &mut Instance, p: Uuid) {
    let Some(pos) = inst.position(p) else { return };
    let [x, y, z] = pos.map(|v| v.floor() as i32);
    let open = |y: i32| {
        let state = inst.block(BlockPos::new(x, y, z));
        !inst.block_table().info(state).blocks_motion
    };
    if open(y) && open(y + 1) {
        return;
    }
    let top = crate::uhc::MAX_Y;
    if let Some(free) = (y + 1..top).find(|&y| open(y) && open(y + 1)) {
        inst.teleport(p, [f64::from(x) + 0.5, f64::from(free), f64::from(z) + 0.5], None);
    }
}

#[derive(Default)]
pub struct Respawns(pub HashSet<Uuid>);

#[derive(Default)]
pub struct CombatTagHudState {
    pub active: HashSet<Uuid>,
}

fn escape_mm(s: &str) -> String {
    s.replace('\\', "\\\\").replace('<', "\\<")
}

fn combat_ended_bar() -> Component {
    mini("<green>⚔ 전투가 종료되었습니다.</green>")
}

fn combat_remaining_bar(remaining_ticks: u64) -> Component {
    let tenths = (remaining_ticks.div_ceil(2)) as i64;
    let sec = tenths / 10;
    let tenth = tenths % 10;
    mini(&format!(
        "<red>⚔ 전투 중! {sec}.{tenth}초 남음 (이탈 시 사망)</red>"
    ))
}

pub fn profile(mut p: SimProfile) -> SimProfile {
    p.rules.keep_inventory = true;
    p.rules.immediate_respawn = true;
    p
}

pub trait Arena: Send + 'static {
    fn tags(&mut self) -> &mut CombatTagMap;
    /// Where somebody arrives now.
    fn spawn(&mut self, inst: &Instance) -> ([f64; 3], f32);
    fn equip(&self, inst: &mut Instance, p: Uuid);
    fn record(&mut self, p: Uuid, killer: Option<Uuid>);
    fn depart(&mut self, _p: Uuid) {}

    fn defeat(&mut self, inst: &mut Instance, victim: Uuid, killer: Option<Uuid>) {
        let now = inst.ticks();
        let killer = killer
            .filter(|&k| k != victim)
            .or_else(|| self.tags().opponent(victim, now))
            .filter(|&k| inst.is_alive(k));
        self.tags().finish(victim, killer);
        if let Some(hud) = inst.resource_mut::<CombatTagHudState>() {
            hud.active.remove(&victim);
            if let Some(k) = killer
                && self.tags().remaining(k, now) == 0
            {
                hud.active.remove(&k);
            }
        }
        self.record(victim, killer);
        let ctx = crate::network::context(inst);
        let streak = {
            let mut game = ctx.game.lock();
            game.record(victim, killer);
            killer.and_then(|k| game.stats.get(&k)).map(|s| s.streak as i64)
        };
        if let (Some(k), Some(streak)) = (killer, streak) {
            let mut hub = ctx.hub.lock();
            hub.add_stat(k, "pvp", "kills", CounterOp::Add, 1);
            hub.add_stat(k, "pvp", "best_streak", CounterOp::Max, streak);
        }
        let name = inst.player_name(victim).unwrap_or("플레이어").to_owned();
        let line = if let Some(k) = killer {
            self.equip(inst, k);
            inst.sound_to(k, "minecraft:entity.player.levelup", 1.0, 1.8);
            if self.tags().remaining(k, now) == 0
                && let Some(mut h) = inst.hud(k)
            {
                h.action_bar(&combat_ended_bar());
            }
            let k_name = inst.player_name(k).unwrap_or("상대").to_owned();
            mini(&format!(
                "<red>☠ {}</red><gray>님이 </gray><green>⚔ {}</green><gray>님에게 살해당했습니다</gray>",
                escape_mm(&name),
                escape_mm(&k_name)
            ))
        } else {
            mini(&format!(
                "<red>☠ {}</red><gray>님이 사망했습니다</gray>",
                escape_mm(&name)
            ))
        };
        let line = killer
            .and_then(|k| cosmetics::equipped_kill_message(inst, k, victim))
            .unwrap_or(line);
        inst.broadcast_message(&line);
        cosmetics::on_kill(inst, killer, victim, cosmetics::KillLine::Silent);
    }

    fn enter(&mut self, inst: &mut Instance, p: Uuid) {
        let (pos, yaw) = self.spawn(inst);
        inst.set_game_mode_of(p, 0);
        inst.set_allow_flight(p, false);
        inst.set_player_invisible(p, false);
        inst.set_attack_speed_base(p, 4.0);
        inst.teleport(p, pos, Some((yaw, 0.0)));
        unstick(inst, p);
        self.equip(inst, p);
    }
}

pub fn install<T: Arena>(r: &mut Registry) {
    r.hooks.join.on(|inst, ev| {
        if inst.resource::<CombatTagHudState>().is_none() {
            inst.insert_resource(CombatTagHudState::default());
        }
        inst.resource_scope(|inst, st: &mut T| st.enter(inst, ev.player));
    });
    // Members of a party do not hurt each other here.
    r.hooks.damage.add(Priority::Low, true, |inst, ev| {
        let Some(attacker) = ev.attacker.filter(|&a| a != ev.victim) else {
            return;
        };
        if crate::network::same_party(inst, attacker, ev.victim) {
            ev.cancelled = true;
            let line = mini("<red>파티원은 공격할 수 없습니다.</red>");
            if let Some(mut hud) = inst.hud(attacker) {
                hud.action_bar(&line);
            }
        }
    });
    r.hooks.damage.add(Priority::Monitor, true, |inst, ev| {
        if let Some(attacker) = ev.attacker
            && attacker != ev.victim
        {
            let tick = inst.ticks();
            let tag_ticks = crate::content::get().combat_tag_seconds * 20;
            if let Some(st) = inst.resource_mut::<T>() {
                st.tags().tag(ev.victim, attacker, tick, tag_ticks);
            }
            if let Some(hud) = inst.resource_mut::<CombatTagHudState>() {
                hud.active.insert(ev.victim);
                hud.active.insert(attacker);
            }
        }
    });
    r.hooks.death.add(Priority::High, true, |inst, ev| {
        ev.keep_inventory = true;
        ev.dropped_exp = 0;
        ev.drops.clear();
        ev.message = None;
        inst.resource_scope(|inst, st: &mut T| st.defeat(inst, ev.player, ev.killer));
    });
    r.hooks.respawn.on(|inst, ev| {
        if let Some(spot) = inst.resource_scope(|inst, st: &mut T| st.spawn(inst)) {
            (ev.pos, ev.yaw) = spot;
            ev.pitch = 0.0;
            if inst.resource::<Respawns>().is_none() {
                inst.insert_resource(Respawns::default());
            }
            if let Some(pending) = inst.resource_mut::<Respawns>() {
                pending.0.insert(ev.player);
            }
        }
    });
    r.hooks.tick.on(|inst, _| {
        if let Some(pending) = inst.resource_mut::<Respawns>()
            && !pending.0.is_empty()
        {
            let players = std::mem::take(&mut pending.0);
            inst.resource_scope(|inst, st: &mut T| {
                for p in players {
                    if inst.is_alive(p) {
                        inst.set_game_mode_of(p, 0);
                        inst.set_allow_flight(p, false);
                        unstick(inst, p);
                        st.equip(inst, p);
                    }
                }
            });
        }
        let now = inst.ticks();
        if now.is_multiple_of(10) {
            let players = inst.players();
            let mut updates: Vec<(Uuid, Option<Component>)> = Vec::new();
            inst.resource_scope(|inst, st: &mut T| {
                if inst.resource::<CombatTagHudState>().is_none() {
                    inst.insert_resource(CombatTagHudState::default());
                }
                for p in players {
                    let rem = st.tags().remaining(p, now);
                    if rem > 0 {
                        if let Some(hud) = inst.resource_mut::<CombatTagHudState>() {
                            hud.active.insert(p);
                        }
                        updates.push((p, Some(combat_remaining_bar(rem))));
                    } else {
                        st.tags().expire(p, now);
                        let was_active = inst
                            .resource_mut::<CombatTagHudState>()
                            .is_some_and(|hud| hud.active.remove(&p));
                        if was_active {
                            updates.push((p, Some(combat_ended_bar())));
                        }
                    }
                }
            });
            for (p, bar) in updates {
                if let Some(msg) = bar
                    && let Some(mut hud) = inst.hud(p)
                {
                    hud.action_bar(&msg);
                }
            }
        }
    });
    r.hooks.leave.on(|inst, ev| {
        if let Some(pending) = inst.resource_mut::<Respawns>() {
            pending.0.remove(&ev.player);
        }
        if let Some(hud) = inst.resource_mut::<CombatTagHudState>() {
            hud.active.remove(&ev.player);
        }
        inst.resource_scope(|inst, st: &mut T| {
            let p = ev.player;
            let now = inst.ticks();
            if ev.reason == LeaveReason::Disconnect && st.tags().remaining(p, now) > 0 {
                let killer = st
                    .tags()
                    .opponent(p, now)
                    .filter(|&k| inst.is_alive(k) && st.tags().remaining(k, now) > 0);
                if let Some(k) = killer {
                    let v_name = inst.player_name(p).unwrap_or("상대").to_owned();
                    inst.send_message(
                        k,
                        &mini(&format!(
                            "<green>⚔ {}님이 전투 중 접속을 종료하여 킬이 인정되었습니다!</green>",
                            escape_mm(&v_name)
                        )),
                    );
                    inst.sound_to(k, "minecraft:entity.player.levelup", 1.0, 1.5);
                }
                st.defeat(inst, p, killer);
            }
            st.tags().clear(p);
            st.depart(p);
        });
    });
}

pub fn protect(r: &mut Registry) {
    r.hooks.block_damage.on(|_, ev| ev.cancelled = true);
    r.hooks.block_break.on(|_, ev| ev.cancelled = true);
    r.hooks.block_place.on(|_, ev| ev.cancelled = true);
    r.hooks.entity_break_block.on(|_, ev| ev.cancelled = true);
    r.hooks.explode.on(|_, ev| ev.blocks.clear());
    r.hooks.interact.on(|inst, ev| {
        if let Some(inv) = inst.inventory(ev.player) {
            let stack = &inv.items[if ev.hand == 1 {
                meteus_sim::menu::OFFHAND
            } else {
                inv.selected
            }];
            if !stack.is_empty() && inst.item_table().info(stack.item).name.ends_with("bucket") {
                ev.cancelled = true;
            }
        }
    });
    r.hooks.item_drop.on(|inst, ev| {
        if !matches!(
            inst.item_table().info(ev.stack.item).name.as_str(),
            "minecraft:glass_bottle" | "minecraft:bowl"
        ) {
            ev.cancelled = true;
        }
    });
    r.hooks.item_pickup.on(|inst, ev| {
        if inst.resource::<crate::underwater::UnderwaterState>().is_none()
            || inst.item_table().info(ev.stack.item).name != "minecraft:trident"
        {
            ev.cancelled = true;
        }
    });
}

pub fn tag_time(inst: &Instance, p: Uuid) -> u64 {
    let tag = inst
        .resource::<crate::uhc::UhcState>()
        .map(|s| &s.combat_tag)
        .or_else(|| inst.resource::<crate::pot::PotState>().map(|s| &s.combat_tag))
        .or_else(|| {
            inst.resource::<crate::underwater::UnderwaterState>()
                .map(|s| &s.combat_tag)
        });
    tag.map_or(0, |t| t.remaining(p, inst.ticks()))
}
