//! The practice hall (`meteus_ffa`): a grass field inside barriers, the sumo ring beside it, and
//! what players hold and do there between fights.
use super::*;
use crate::menus::{self, DuelPage, Page};
use mc_data::blocks::BlockState;
use mc_text::Component;
use mc_text::minimessage::Placeholder;
use meteus_sim::item::{Comp, ItemStack};

pub const MAP_NAME: &str = "meteus_ffa";
/// The grass is at this height; players stand one above it.
pub const FLOOR_Y: i32 = 1;
pub const RADIUS: i32 = 75;
const WALL: i32 = 3;
const CEILING_Y: i32 = 150;
const BEDROCK_Y: i32 = -64;
/// Waiting players this far outside the field are brought back.
const STRAY_MARGIN: i32 = 30;
/// Falling this far below the floor leads back to the middle.
const FALL_DEPTH: f64 = 25.0;
/// Clicks on the hotbar do nothing this long after arriving, so that the click that led here does
/// not open a menu.
const ARRIVAL_TICKS: u64 = 20;
const MISMATCH_NOTICE_TICKS: u64 = 60;

pub const SPAWN: SpawnLoc = SpawnLoc {
    x: 0.5,
    y: 2.0,
    z: 0.5,
    yaw: 0.0,
};
/// Opponents start on a circle of this radius around the middle (`clamp(75 * 0.45, 12, 40)`).
pub const FIGHT_RADIUS: f64 = 33.75;

/// The sumo ring. Its matches share it: fighters see nobody but their opponent.
pub const SUMO_CENTER: [i32; 2] = [500, 0];
pub const SUMO_RADIUS: i32 = 13;
pub const SUMO_SPAWNS: [SpawnLoc; 2] = [
    SpawnLoc {
        x: 500.5,
        y: 2.0,
        z: -4.5,
        yaw: 0.0,
    },
    SpawnLoc {
        x: 500.5,
        y: 2.0,
        z: 4.5,
        yaw: 180.0,
    },
];

/// (slot, item, text key)
const HOTBAR: [(usize, &str, &str); 4] = [
    (0, "minecraft:iron_sword", "hotbar.kit"),
    (1, "minecraft:ender_eye", "hotbar.spectate"),
    (4, "minecraft:chest", "hotbar.edit"),
    (8, "minecraft:nether_star", "hotbar.stats"),
];

/// Generates the hall into an empty instance.
pub(crate) fn build(inst: &mut Instance) {
    let state = |name: &str| inst.block_table().state(name, &[]).unwrap_or(BlockState::AIR);
    let [bedrock, dirt, grass, barrier, smooth_stone, quartz] = [
        "minecraft:bedrock",
        "minecraft:dirt",
        "minecraft:grass_block",
        "minecraft:barrier",
        "minecraft:smooth_stone",
        "minecraft:smooth_quartz",
    ]
    .map(state);
    inst.generate_map(MAP_NAME, |set| {
        let outer = RADIUS + WALL;
        for x in -outer..=outer {
            for z in -outer..=outer {
                if x.abs() <= RADIUS && z.abs() <= RADIUS {
                    set(BlockPos::new(x, BEDROCK_Y, z), bedrock);
                    for y in BEDROCK_Y + 1..FLOOR_Y {
                        set(BlockPos::new(x, y, z), dirt);
                    }
                    set(BlockPos::new(x, FLOOR_Y, z), grass);
                } else {
                    for y in FLOOR_Y + 1..CEILING_Y {
                        set(BlockPos::new(x, y, z), barrier);
                    }
                }
                set(BlockPos::new(x, CEILING_Y, z), barrier);
            }
        }
        for dx in -SUMO_RADIUS..=SUMO_RADIUS {
            for dz in -SUMO_RADIUS..=SUMO_RADIUS {
                if !in_circle(dx, dz, SUMO_RADIUS) {
                    continue;
                }
                let at = |y| BlockPos::new(SUMO_CENTER[0] + dx, y, SUMO_CENTER[1] + dz);
                for y in FLOOR_Y - 2..FLOOR_Y {
                    set(at(y), smooth_stone);
                }
                set(at(FLOOR_Y), quartz);
            }
        }
    });
}

/// Whether a column belongs to a disc of blocks with this radius.
pub(super) fn in_circle(dx: i32, dz: i32, radius: i32) -> bool {
    let r = f64::from(radius) + 0.5;
    f64::from(dx * dx + dz * dz) <= r * r
}

/// A text of the fights (`content/lang/pvpfight.toml`).
pub(crate) fn text(inst: &Instance, key: &str, args: &[(&str, Placeholder)]) -> Component {
    crate::network::context(inst)
        .messages
        .get_in("pvpfight", key, args)
}

/// The same with the tag of the duels in front.
pub(crate) fn tagged(inst: &Instance, key: &str, args: &[(&str, Placeholder)]) -> Component {
    Component::empty()
        .append(text(inst, "tag", &[]))
        .append(text(inst, key, args))
}

pub(crate) fn name_of(inst: &Instance, p: Uuid) -> Placeholder {
    Placeholder::text(inst.player_name(p).unwrap_or("플레이어"))
}

fn hotbar(inst: &Instance) -> Vec<(usize, ItemStack)> {
    let lore = Component::empty()
        .italic(false)
        .append(text(inst, "hotbar.lore", &[]));
    HOTBAR
        .iter()
        .filter_map(|&(slot, item, key)| {
            let id = inst.item_table().get(item)?;
            let name = Component::empty().italic(false).append(text(inst, key, &[]));
            let stack = ItemStack::new(id, 1)
                .with(Comp::CustomName(name))
                .with(Comp::Lore(vec![lore.clone()]));
            Some((slot, stack))
        })
        .collect()
}

/// Full health and food, nothing left of the last fight.
fn reset(inst: &mut Instance, p: Uuid) {
    inst.clear_hazards(p);
    inst.clear_player_effects(p);
    inst.clear_cooldowns(p);
    inst.set_attack_speed_base(p, 4.0);
    inst.set_max_health(p, 20.0);
    inst.set_health(p, 20.0);
    inst.set_no_damage_ticks(p, 0);
    inst.set_velocity(p, [0.0; 3]);
}

impl PvpArenaState {
    /// The state of a player between fights: the hall's hotbar, no kit, no hunger.
    pub(super) fn enter_hall(&mut self, inst: &mut Instance, p: Uuid) {
        reset(inst, p);
        inst.set_game_mode_of(p, 0);
        inst.set_player_invisible(p, false);
        inst.set_allow_flight(p, false);
        self.give_hotbar(inst, p);
        self.hall_since.insert(p, inst.ticks());
        self.kit_bar(inst, p);
    }

    fn give_hotbar(&self, inst: &mut Instance, p: Uuid) {
        crate::kits::FoodPolicy::apply(inst, p, true);
        inst.set_combat_rules(
            p,
            hk::CombatRules {
                preserve_attack_charge: false,
                shield_stun: true,
                hunger_locked: true,
                natural_regen: true,
                fast_experience: false,
                knockback_only: false,
                combo: false,
            },
        );
        let items = hotbar(inst);
        if let Some(inv) = inst.inventory_mut(p) {
            inv.items.fill(ItemStack::EMPTY);
            for (slot, stack) in items {
                inv.items[slot] = stack;
            }
        }
    }

    /// Watching: flying and unseen, with the hotbar whose eye ends it again.
    pub fn set_spectator(&mut self, inst: &mut Instance, player: Uuid, enabled: bool) -> bool {
        if self.by_player.contains_key(&player) || self.by_party_player.contains_key(&player) {
            return false;
        }
        self.practice_hits.remove(&player);
        self.returns.remove(&player);
        if enabled {
            self.spectators.insert(player);
            reset(inst, player);
            inst.set_game_mode_of(player, 2);
            inst.set_allow_flight(player, true);
            inst.set_flying(player, true);
            inst.set_player_invisible(player, true);
            self.give_hotbar(inst, player);
            inst.send_message(player, &tagged(inst, "spectate.on", &[]));
        } else {
            self.spectators.remove(&player);
            self.enter_hall(inst, player);
            inst.send_message(player, &tagged(inst, "spectate.off", &[]));
        }
        self.sync_visibility(inst);
        true
    }

    /// Chooses the kit of the next fight; it is handed out when that fight starts.
    pub fn select_kit(&mut self, inst: &mut Instance, player: Uuid, kit_id: &str) -> bool {
        if !self.available(player) || self.returns.contains_key(&player) {
            return false;
        }
        let Some(kit) = self.registry.find(kit_id).cloned() else {
            return false;
        };
        self.practice_hits.remove(&player);
        self.selected_kits.insert(player, kit.id.clone());
        crate::network::context(inst).game.lock().select(player, &kit.id);
        let name = Placeholder::text(&kit.display_name);
        inst.send_message(player, &tagged(inst, "kit.selected", &[("kit", name)]));
        inst.sound_to(player, "minecraft:entity.player.levelup", 1.0, 2.0);
        self.kit_bar(inst, player);
        true
    }

    pub(super) fn kit_bar(&self, inst: &mut Instance, p: Uuid) {
        let kit = self.active_kit(p);
        let line = text(inst, "kit.bar", &[("kit", Placeholder::text(&kit.display_name))]);
        let line = kit.colored(line);
        if let Some(mut hud) = inst.hud(p) {
            hud.action_bar(&line);
        }
    }

    /// Players who left the field while waiting or watching come back to the middle.
    pub(super) fn tick_hall(&mut self, inst: &mut Instance) {
        let show_kit = inst.ticks().is_multiple_of(8);
        let limit = f64::from(RADIUS + STRAY_MARGIN);
        for p in inst.players() {
            let watching = self.spectators.contains(&p);
            if self.in_result(p) || !watching && !self.available(p) {
                continue;
            }
            let Some([x, y, z]) = inst.position(p) else {
                continue;
            };
            let fell = y < f64::from(FLOOR_Y) - FALL_DEPTH;
            if fell || !watching && x.abs().max(z.abs()) > limit + 1.0 {
                let left_spectating = self.spectators.remove(&p);
                self.enter_hall(inst, p);
                let home = self.hub_center;
                inst.teleport(p, home.pos(), Some((home.yaw, 0.0)));
                if left_spectating {
                    self.sync_visibility(inst);
                }
                continue;
            }
            if !show_kit {
                continue;
            }
            if !watching {
                self.kit_bar(inst, p);
            }
            // The key that swaps hands is the one way to move an item of the hotbar.
            let swapped =
                |inv: &meteus_sim::menu::Inventory| !inv.items[meteus_sim::menu::OFFHAND].is_empty();
            if inst.inventory(p).is_some_and(swapped) {
                self.give_hotbar(inst, p);
            }
        }
    }

    /// Two waiting players with the same kit who hit each other within 15 seconds fight where
    /// they stand.
    pub fn handle_practice_hit(&mut self, inst: &mut Instance, attacker: Uuid, victim: Uuid) -> Option<u64> {
        if attacker == victim
            || [attacker, victim]
                .iter()
                .any(|&p| !self.available(p) || self.in_result(p))
        {
            return None;
        }
        // Their queued or accepted match starts as soon as everyone has arrived.
        {
            let ctx = crate::network::context(inst);
            let game = ctx.game.lock();
            if game.reserved(attacker) || game.reserved(victim) {
                return None;
            }
        }
        let now = inst.ticks();
        let kit = self.active_kit(attacker).clone();
        if kit.id != self.active_kit(victim).id {
            for p in [attacker, victim] {
                self.practice_hits.remove(&p);
                self.notify_mismatch(inst, p);
            }
            return None;
        }
        let window = crate::content::get().fights.practice_hit_seconds * 20;
        let answered = self
            .practice_hits
            .get(&victim)
            .is_some_and(|&(target, at)| target == attacker && now.saturating_sub(at) <= window);
        if answered {
            self.practice_hits.remove(&attacker);
            self.practice_hits.remove(&victim);
            return self.start_fight(inst, attacker, victim, DuelSettings::from_kit(&kit, 1), true);
        }
        self.practice_hits.insert(attacker, (victim, now));
        for (p, key, other) in [
            (attacker, "practice.sent", victim),
            (victim, "practice.received", attacker),
        ] {
            let line = text(inst, key, &[("name", name_of(inst, other))]);
            if let Some(mut hud) = inst.hud(p) {
                hud.action_bar(&line);
            }
        }
        None
    }

    pub(super) fn notify_mismatch(&mut self, inst: &Instance, p: Uuid) {
        let now = inst.ticks();
        let last = self.mismatch_notice.get(&p).copied();
        if last.is_none_or(|at| now.saturating_sub(at) >= MISMATCH_NOTICE_TICKS) {
            self.mismatch_notice.insert(p, now);
            inst.send_message(p, &tagged(inst, "kit.mismatch", &[]));
        }
    }
}

/// A hit on someone who is not an opponent: it answers their duel request, opens the settings of
/// a new one (sneaking), or counts for a practice fight.
pub(super) fn challenge_hit(inst: &mut Instance, attacker: Uuid, victim: Uuid) {
    let Some(st) = inst.resource::<PvpArenaState>() else {
        return;
    };
    let idle = |p: Uuid| st.available(p) && !st.in_result(p);
    if !idle(attacker) || !idle(victim) {
        return;
    }
    let kit = st.active_kit(attacker).clone();
    let wins = st.default_goals.get(&attacker).copied().unwrap_or(1);
    let ctx = crate::network::context(inst);
    let offered = ctx.game.lock().duel_offer(victim, attacker);
    if let Some(offered) = offered {
        if offered != kit.id {
            inst.resource_scope(|inst, st: &mut PvpArenaState| st.notify_mismatch(inst, attacker));
            return;
        }
        let outcome = {
            let mut hub = ctx.hub.lock();
            ctx.game.lock().duel_reply(&mut hub, attacker, Some(victim), true)
        };
        let (Ok(line) | Err(line)) = outcome;
        inst.send_message(attacker, &Component::text(line));
        return;
    }
    if inst.is_sneaking(attacker) {
        let page = Page::Duel {
            target: victim,
            settings: DuelSettings::from_kit(&kit, wins),
            tab: DuelPage::Overview,
        };
        menus::open(inst, attacker, page);
        return;
    }
    inst.resource_scope(|inst, st: &mut PvpArenaState| {
        st.handle_practice_hit(inst, attacker, victim);
    });
}

/// Right click with an item of the hall's hotbar.
pub(super) fn use_hotbar(inst: &mut Instance, p: Uuid) {
    let Some(slot) = inst.inventory(p).map(|inv| inv.selected) else {
        return;
    };
    let now = inst.ticks();
    let ready = inst.resource_mut::<PvpArenaState>().is_some_and(|st| {
        let waiting = st.available(p) && !st.in_result(p) || st.spectators.contains(&p);
        let since = |at: Option<&u64>| at.map_or(u64::MAX, |&at| now.saturating_sub(at));
        // A click on a block arrives twice, as a use on the block and one in the air.
        let ready =
            waiting && since(st.hall_since.get(&p)) >= ARRIVAL_TICKS && since(st.hotbar_used.get(&p)) >= 4;
        if ready {
            st.hotbar_used.insert(p, now);
        }
        ready
    });
    if !ready {
        return;
    }
    match slot {
        0 => menus::open(inst, p, Page::Kits(false)),
        1 => {
            if let Some(reason) = crate::network::action_restriction(inst, p, true).or_else(|| {
                let ctx = crate::network::context(inst);
                let matched = ctx.game.lock().reserved(p);
                matched.then_some("매칭된 경기가 곧 시작됩니다.")
            }) {
                inst.send_message(p, &Component::text(reason));
                return;
            }
            inst.resource_scope(|inst, st: &mut PvpArenaState| {
                let watch = !st.spectators.contains(&p);
                st.set_spectator(inst, p, watch);
            });
        }
        4 => menus::open(inst, p, Page::Kits(true)),
        8 => menus::open(inst, p, Page::Stats(p)),
        _ => {}
    }
}
