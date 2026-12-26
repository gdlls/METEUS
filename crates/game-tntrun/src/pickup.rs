//! The golden dandelion (26.1) that blooms on the floor now and then: whoever runs over it gets
//! one more double jump. One at a time, on a plate that still stands near a random runner.

use crate::content::TntPickup;
use crate::{TntMatchState, TntRunGame, double_jump_item};
use mc_data::items::ItemId;
use mc_text::minimessage::Placeholder;
use mc_types::BlockPos;
use meteus_hub::minigame as mg;
use meteus_sim::hooks as hk;
use meteus_sim::instance::Instance;
use meteus_sim::item::ItemStack;
use uuid::Uuid;

/// Spots looked at for one flower; when none has a floor the next second tries again.
const TRIES: u64 = 24;

/// The flower of this run.
#[derive(Default)]
pub(crate) struct Bloom {
    /// The second of the run in which the next one appears; 0 = not planned yet.
    next: i32,
    /// The entity and the second in which it withers.
    flower: Option<(i32, i32)>,
}

fn item_of(inst: &Instance, p: &TntPickup) -> Option<ItemId> {
    inst.item_table().get(&format!("minecraft:{}", p.item))
}

/// Once a second while a run is on.
pub(crate) fn second(inst: &mut Instance) {
    if inst.resource::<Bloom>().is_none() {
        inst.insert_resource(Bloom::default());
    }
    let Some((rules, now, runners)) = inst.resource::<TntRunGame>().and_then(|g| {
        let runners: Vec<Uuid> = g.alive.iter().copied().collect();
        Some((g.settings.pickup.clone()?, g.seconds, runners))
    }) else {
        return;
    };
    let _ = inst.resource_scope(|inst, bloom: &mut Bloom| {
        if let Some((id, until)) = bloom.flower {
            match inst.entity_position(id) {
                Some(pos) if now < until => {
                    let above = [pos[0], pos[1] + 0.8, pos[2]];
                    inst.spawn_particle(above, "minecraft:firefly", [0.3, 0.6, 0.3], 0.0, 6, false);
                    return;
                }
                _ => {
                    remove(inst, &rules);
                    bloom.flower = None;
                    bloom.next = now + rules.every_seconds;
                }
            }
        }
        if bloom.next == 0 {
            bloom.next = rules.first_after_seconds.max(1);
        }
        if now < bloom.next || runners.len() < 2 {
            return;
        }
        let (Some(at), Some(item)) = (floor_near(inst, &runners), item_of(inst, &rules)) else {
            return;
        };
        let pos = [
            f64::from(at.x) + 0.5,
            f64::from(at.y) + 0.2,
            f64::from(at.z) + 0.5,
        ];
        let id = inst.spawn_non_merging_item(pos, [0.0, 0.2, 0.0], ItemStack::new(item, 1), 10);
        bloom.flower = Some((id, now + rules.wither_seconds));
        inst.play_sound(pos, "minecraft:block.amethyst_block.chime", 7, 1.5, 1.2);
        if let Some(g) = inst.resource::<TntRunGame>() {
            g.broadcast(inst, &g.msg("game.flower", &[]));
        }
    });
}

/// A plate that still stands on its support and TNT, four to ten blocks from a random runner.
fn floor_near(inst: &Instance, runners: &[Uuid]) -> Option<BlockPos> {
    let g = inst.resource::<TntRunGame>()?;
    let (seed, _) = Uuid::new_v4().as_u64_pair();
    let from = inst.position(runners[seed as usize % runners.len()])?;
    let table = inst.block_table();
    (0..TRIES).find_map(|n| {
        let r = seed.rotate_left(n as u32 * 7 + 3);
        let angle = (r & 0xffff) as f64 / 65536.0 * std::f64::consts::TAU;
        let distance = 4.0 + (r >> 16 & 0xff) as f64 / 256.0 * 6.0;
        let x = (from[0] + angle.cos() * distance).floor() as i32;
        let z = (from[2] + angle.sin() * distance).floor() as i32;
        (0..=3).find_map(|down| {
            let foot = BlockPos::new(x, from[1].floor() as i32 - down, z);
            let below = |n: i32| table.block_of(inst.block(BlockPos::new(x, foot.y - n, z)));
            let stands = below(2).name == "minecraft:tnt"
                && below(1).name != "minecraft:air"
                && !g.scheduled_plates.contains(&foot)
                && g.arena.inside([f64::from(x), f64::from(foot.y), f64::from(z)]);
            stands.then_some(foot)
        })
    })
}

fn remove(inst: &mut Instance, rules: &TntPickup) {
    if let Some(item) = item_of(inst, rules) {
        inst.discard_dropped_items(item);
    }
}

/// Nothing goes into a runner's inventory; the flower turns into a feather.
pub(crate) fn on_pickup(inst: &mut Instance, ev: &mut hk::ItemPickup) {
    if inst.game_mode(ev.player) == Some(1) {
        return;
    }
    ev.cancelled = true;
    let player = ev.player;
    let bloom = inst.resource::<Bloom>().and_then(|b| b.flower);
    if bloom.is_none_or(|(id, _)| id != ev.item_entity) {
        return;
    }
    let Some((rules, now, feather)) = inst.resource::<TntRunGame>().and_then(|g| {
        (g.state == TntMatchState::Playing && g.alive.contains(&player)).then_some(())?;
        Some((
            g.settings.pickup.clone()?,
            g.seconds,
            double_jump_item(inst, g, 1),
        ))
    }) else {
        return;
    };
    let Some(inv) = inst.inventory_mut(player) else {
        return;
    };
    let slot = inv
        .items
        .iter()
        .position(|s| s.item == feather.item && !s.is_empty());
    match slot {
        Some(k) if inv.items[k].count >= rules.max_jumps => return,
        Some(k) => inv.items[k].count += 1,
        None => inv.items[0] = feather,
    }
    remove(inst, &rules);
    if let Some(b) = inst.resource_mut::<Bloom>() {
        b.flower = None;
        b.next = now + rules.every_seconds;
    }
    let name = Placeholder::Text(mg::name_of(inst, player));
    if let Some((mine, all)) = inst.resource::<TntRunGame>().map(|g| {
        (
            g.msg("game.flower-mine", &[]),
            g.msg("game.flower-taken", &[("name", name)]),
        )
    }) {
        mg::action_bar(inst, player, &mine);
        for u in inst.players().into_iter().filter(|&u| u != player) {
            mg::action_bar(inst, u, &all);
        }
    }
    if let Some(pos) = inst.position(player) {
        inst.play_sound(pos, "minecraft:entity.item.pickup", 7, 0.6, 1.6);
        let mid = [pos[0], pos[1] + 1.0, pos[2]];
        inst.spawn_particle(mid, "minecraft:firefly", [0.4, 0.6, 0.4], 0.0, 20, false);
    }
}

/// The run is over: no flower waits in the next one.
pub(crate) fn clear(inst: &mut Instance) {
    if let Some(b) = inst.resource_mut::<Bloom>() {
        *b = Bloom::default();
    }
}
