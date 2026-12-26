//! Combat regressions that need two players or cross several of the combat modules.

use super::containers::test_support::{attach, instance};
use super::projectiles::Kind;
use super::usage::Using;
use super::*;
use crate::effects::Effect;
use crate::item::{Comp, CompKind, ItemStack};
use mc_proto::packets::{decode, split};
use mc_proto::{Direction, State};
use meteus_net::OutMsg;
use std::sync::Mutex;
use tokio::sync::mpsc::UnboundedReceiver;
use vanilla_combat::DamageSource;

const ATTACKER: usize = 0;
const VICTIM: usize = 1;

fn item(inst: &Instance, name: &str) -> ItemStack {
    ItemStack::new(inst.globals.items.get(name).unwrap(), 1)
}

fn enchanted(inst: &Instance, name: &str, list: &[(&str, i32)]) -> ItemStack {
    let list = list.iter().map(|(n, l)| (format!("minecraft:{n}"), *l)).collect();
    item(inst, name).with(Comp::Enchantments(list))
}

/// The attacker at z 0.5 facing the victim at z 2.5, both standing and ready to hit.
fn duel() -> (Instance, [Uuid; 2], [UnboundedReceiver<OutMsg>; 2]) {
    let mut inst = instance();
    let (a, a_out) = attach(&mut inst, "Attacker", [0.5, 70.0, 0.5], 0);
    let (v, v_out) = attach(&mut inst, "Victim", [0.5, 70.0, 2.5], 0);
    inst.players[VICTIM].yaw = 180.0;
    for p in &mut inst.players {
        p.on_ground = true;
        p.living.attack_ticker = 100;
    }
    (inst, [a, v], [a_out, v_out])
}

/// Puts the item in the main hand (or an armor slot) and applies its attributes.
fn equip(inst: &mut Instance, i: usize, slot: usize, stack: ItemStack) {
    let g = inst.globals.clone();
    let p = &mut inst.players[i];
    p.inventory.items[slot] = stack;
    p.living.refresh_equipment(&p.inventory, &g.combat);
}

fn velocities(out: &mut UnboundedReceiver<OutMsg>, entity: i32) -> Vec<[f64; 3]> {
    let mut list = Vec::new();
    while let Ok(message) = out.try_recv() {
        let OutMsg::Body(body) = message else { continue };
        let (kind, r) = split(&body, ProtocolVersion::V774, State::Play, Direction::Clientbound).unwrap();
        if kind == K::PlayClientboundSetEntityMotion {
            let motion = decode::<SetEntityMotion>(r, ProtocolVersion::V774).unwrap();
            if motion.id == entity {
                list.push(motion.velocity);
            }
        }
    }
    list
}

fn source(inst: &Instance, ty: &str) -> DamageSource {
    DamageSource {
        ty: inst.globals.combat.damage.index(ty).unwrap(),
        causing: None,
        direct: None,
        position: None,
    }
}

fn raise_shield(inst: &mut Instance, i: usize) -> mc_data::items::ItemId {
    let shield = item(inst, "shield");
    let id = shield.item;
    inst.players[i].inventory.items[OFFHAND] = shield.clone();
    inst.players[i].using = Some(Using {
        hand: 1,
        remaining: 72000 - 20,
        duration: 72000,
        item: shield,
        crossbow_sounds: 0,
    });
    id
}

#[test]
fn fire_aspect_ignites_and_fire_protection_shortens_it() {
    let (mut inst, _, _out) = duel();
    let sword = enchanted(&inst, "diamond_sword", &[("fire_aspect", 2)]);
    equip(&mut inst, ATTACKER, 0, sword);
    inst.attack(ATTACKER, VICTIM);
    assert_eq!(inst.players[VICTIM].living.fire_ticks, 160);

    let (mut inst, _, _out) = duel();
    let sword = enchanted(&inst, "diamond_sword", &[("fire_aspect", 2)]);
    let legs = enchanted(&inst, "diamond_leggings", &[("fire_protection", 4)]);
    equip(&mut inst, ATTACKER, 0, sword);
    equip(&mut inst, VICTIM, 37, legs);
    inst.attack(ATTACKER, VICTIM);
    // `burning_time` is 1 - 4 * 0.15 = 0.4.
    let burning = inst.players[VICTIM].living.fire_ticks;
    assert!((64..=65).contains(&burning), "{burning}");

    // A mob burns too.
    let mob = inst.spawn_creeper([0.5, 70.0, 1.5]);
    inst.players[ATTACKER].living.attack_ticker = 100;
    inst.attack_entity(ATTACKER, mob);
    assert_eq!(inst.mobs[0].fire_ticks, 160);
}

#[test]
fn thorns_hurts_melee_and_ranged_attackers_and_wears_the_armor() {
    for ranged in [false, true] {
        let (mut inst, [attacker, _], _out) = duel();
        for (slot, name) in [
            (36, "diamond_boots"),
            (37, "diamond_leggings"),
            (38, "diamond_chestplate"),
            (39, "diamond_helmet"),
        ] {
            let piece = enchanted(&inst, name, &[("thorns", 3)]);
            equip(&mut inst, VICTIM, slot, piece);
        }
        let src = if ranged {
            let me = (
                inst.players[ATTACKER].carry.entity_id,
                "minecraft:player".to_owned(),
            );
            DamageSource {
                causing: Some(me),
                direct: Some((-5, "minecraft:arrow".into())),
                ..source(&inst, "minecraft:arrow")
            }
        } else {
            let me = Some((
                inst.players[ATTACKER].carry.entity_id,
                "minecraft:player".to_owned(),
            ));
            DamageSource {
                causing: me.clone(),
                direct: me,
                ..source(&inst, "minecraft:player_attack")
            }
        };
        let victim = inst.players[VICTIM].uuid();
        // Four pieces at 45% each: a hundred hits without a single return cannot happen.
        for _ in 0..100 {
            inst.post_attack_player(victim, &src, None);
        }
        assert!(inst.health(attacker).unwrap() < 20.0, "ranged {ranged}");
        assert!(matches!(
            inst.players[VICTIM].inventory.items[38].get(CompKind::Damage),
            Some(Comp::Damage(2..))
        ));
        assert_eq!(
            inst.players[VICTIM].living.attack_ticker, 100,
            "the wearer's own attack cooldown is not touched"
        );
    }
}

#[test]
fn a_mace_smash_is_multiplied_by_the_critical_hit() {
    let (mut inst, _, _out) = duel();
    let mace = item(&inst, "mace");
    equip(&mut inst, ATTACKER, 0, mace);
    let p = &mut inst.players[ATTACKER];
    p.on_ground = false;
    p.living.fall_distance = 6.0;
    let atk = inst.melee_attack_params(ATTACKER, "minecraft:pig").unwrap();
    assert!(atk.crit && atk.can_smash);
    // Mace 6, smash 12 + 2 * 3 = 18, all of it x 1.5.
    assert_eq!(atk.damage, 36.0);
}

#[test]
fn no_critical_hits_on_ladders_in_shallow_contact_water_or_blind() {
    let falling = |inst: &mut Instance| {
        let p = &mut inst.players[ATTACKER];
        p.on_ground = false;
        p.living.fall_distance = 1.0;
    };
    let crit = |inst: &mut Instance| inst.melee_attack_params(ATTACKER, "minecraft:pig").unwrap().crit;
    let at = BlockPos::new(0, 70, 0);

    let (mut inst, [attacker, _], _out) = duel();
    falling(&mut inst);
    assert!(crit(&mut inst));
    inst.add_effect(attacker, "minecraft:blindness", 0, 200);
    assert!(!crit(&mut inst), "blind");

    let (mut inst, _, _out) = duel();
    falling(&mut inst);
    let ladder = inst.maps.blocks.state("minecraft:ladder", &[]).unwrap();
    inst.place(at, ladder);
    assert!(!crit(&mut inst), "on a ladder");

    let (mut inst, _, _out) = duel();
    falling(&mut inst);
    let water = inst.maps.blocks.state("minecraft:water", &[]).unwrap();
    inst.place(at, water);
    // Above the surface of the water in the feet block: not in water.
    inst.players[ATTACKER].pos[1] = 70.95;
    assert!(crit(&mut inst), "over the water");
    // The feet block is dry, the box still reaches into the neighbouring water.
    inst.players[ATTACKER].pos = [1.2, 70.0, 0.5];
    assert!(!crit(&mut inst), "touching water sideways");
}

#[test]
fn a_stronger_hit_inside_the_invulnerability_frames_does_not_push_the_player_again() {
    let (mut inst, [_, victim], [_, mut out]) = duel();
    let id = inst.players[VICTIM].carry.entity_id;
    inst.players[ATTACKER].living.attack_ticker = 0;
    inst.attack(ATTACKER, VICTIM);
    assert_eq!(velocities(&mut out, id).len(), 1, "the first hit pushes");
    let health = inst.health(victim).unwrap();
    assert!(health < 20.0);

    let sword = item(&inst, "diamond_sword");
    equip(&mut inst, ATTACKER, 0, sword);
    inst.players[ATTACKER].living.attack_ticker = 100;
    inst.players[ATTACKER].sprinting = true;
    inst.attack(ATTACKER, VICTIM);
    assert!(
        inst.health(victim).unwrap() < health,
        "the difference still hurts"
    );
    inst.track();
    assert!(
        velocities(&mut out, id).is_empty(),
        "`knockback` does not mark the player hurt"
    );

    // After the frames a sprint hit pushes as usual.
    inst.players[VICTIM].living.invulnerable_time = 0;
    inst.players[ATTACKER].living.attack_ticker = 100;
    inst.players[ATTACKER].sprinting = true;
    inst.attack(ATTACKER, VICTIM);
    assert_eq!(velocities(&mut out, id).len(), 1);
}

#[test]
fn an_axe_disables_a_shield_that_just_blocked_another_hit() {
    let (mut inst, [_, victim], _out) = duel();
    let sword = item(&inst, "diamond_sword");
    let axe = item(&inst, "wooden_axe");
    let shield = raise_shield(&mut inst, VICTIM);
    equip(&mut inst, ATTACKER, 0, sword);
    inst.attack(ATTACKER, VICTIM);
    assert_eq!(inst.health(victim), Some(20.0));
    assert!(!inst.has_cooldown(victim, shield));
    // Ten ticks have not passed, and the axe swings weaker than the blocked sword hit.
    equip(&mut inst, ATTACKER, 0, axe);
    inst.players[ATTACKER].living.attack_ticker = 5;
    inst.attack(ATTACKER, VICTIM);
    assert_eq!(inst.health(victim), Some(20.0));
    assert!(inst.has_cooldown(victim, shield), "the axe reached the shield");
    assert!(inst.players[VICTIM].using.is_none());
    // With the shield down the next hit lands, frames or not: nothing was dealt so far.
    inst.players[ATTACKER].living.attack_ticker = 5;
    inst.attack(ATTACKER, VICTIM);
    assert!(inst.health(victim).unwrap() < 20.0);
}

#[test]
fn an_elytra_is_not_worn_down_by_hits() {
    let (mut inst, _, _out) = duel();
    let (elytra, boots) = (item(&inst, "elytra"), item(&inst, "diamond_boots"));
    equip(&mut inst, VICTIM, 38, elytra);
    equip(&mut inst, VICTIM, 36, boots);
    inst.attack(ATTACKER, VICTIM);
    let items = &inst.players[VICTIM].inventory.items;
    assert_eq!(items[38].get(CompKind::Damage), None);
    assert!(matches!(items[36].get(CompKind::Damage), Some(Comp::Damage(1))));
}

#[test]
fn whole_block_falls_deal_vanilla_damage() {
    for (blocks, damage) in [(3.0, 0.0), (3.5, 0.0), (4.0, 1.0), (10.0, 7.0), (23.0, 20.0)] {
        let (mut inst, [player, _], _out) = duel();
        Arc::make_mut(&mut inst.profile).rules.fall_damage = true;
        inst.fall_damage(ATTACKER, blocks);
        assert_eq!(inst.health(player), Some(20.0 - damage), "{blocks} blocks");
    }
    let (mut inst, [player, _], _out) = duel();
    Arc::make_mut(&mut inst.profile).rules.fall_damage = true;
    inst.players[ATTACKER].may_fly = true;
    inst.fall_damage(ATTACKER, 20.0);
    assert_eq!(inst.health(player), Some(20.0));
}

#[test]
fn the_dead_do_not_shoot() {
    let (mut inst, [player, _], _out) = duel();
    let bow = item(&inst, "bow");
    equip(&mut inst, ATTACKER, 0, bow.clone());
    inst.players[ATTACKER].inventory.items[1] = item(&inst, "arrow");
    inst.players[ATTACKER].using = Some(Using {
        hand: 0,
        remaining: 72000 - 20,
        duration: 72000,
        item: bow,
        crossbow_sounds: 0,
    });
    Arc::make_mut(&mut inst.profile).rules.keep_inventory = true;
    inst.set_health(player, 0.0);
    assert!(inst.players[ATTACKER].living.dead);
    inst.release_using(ATTACKER);
    assert!(inst.projectiles.is_empty());

    let snowball = item(&inst, "snowball");
    equip(&mut inst, ATTACKER, 0, snowball);
    inst.throw_item(ATTACKER, 0);
    inst.players[VICTIM].game_mode = 3;
    let snowball = item(&inst, "snowball");
    equip(&mut inst, VICTIM, 0, snowball);
    inst.throw_item(VICTIM, 0);
    assert!(inst.projectiles.is_empty(), "nor do spectators throw");
}

#[test]
fn only_thrown_items_that_hurt_fire_the_damage_event() {
    static SEEN: Mutex<Vec<f32>> = Mutex::new(Vec::new());
    let (mut inst, _, _out) = duel();
    let mut registry = Registry::default();
    registry
        .hooks
        .damage
        .on(|_, ev| SEEN.lock().unwrap().push(ev.damage));
    inst.registry = Arc::new(registry);
    let mut potion = item(&inst, "splash_potion");
    potion.set(Comp::Potion("minecraft:healing".into()));
    for kind in [Kind::Potion(potion), Kind::XpBottle] {
        inst.spawn_projectile(ATTACKER, kind, [0.5, 71.0, 1.0], [0.0, 0.0, 2.0]);
    }
    inst.tick_projectiles();
    assert!(inst.projectiles.iter().all(|p| p.removed));
    assert!(SEEN.lock().unwrap().is_empty(), "a heal is not an attack");
    // Paper fires the event for a snowball's 0 damage and then ignores the hit.
    inst.spawn_projectile(ATTACKER, Kind::Snowball, [0.5, 71.0, 1.0], [0.0, 0.0, 2.0]);
    inst.tick_projectiles();
    assert_eq!(*SEEN.lock().unwrap(), vec![0.0]);
    assert_eq!(inst.players[VICTIM].living.invulnerable_time, 0);
}

fn arrow(inst: &Instance) -> Kind {
    Kind::Arrow {
        base_damage: 2.0,
        crit: false,
        weapon: item(inst, "bow"),
        ammo: item(inst, "arrow"),
        spectral: false,
        pickup: true,
        in_ground: false,
        ground_ticks: 0,
    }
}

#[test]
fn a_stuck_arrow_falls_when_its_block_is_gone() {
    let (mut inst, _, _out) = duel();
    let stone = inst.maps.blocks.state("minecraft:stone", &[]).unwrap();
    let wall = BlockPos::new(5, 72, 5);
    inst.place(wall, stone);
    let kind = arrow(&inst);
    inst.spawn_projectile(ATTACKER, kind, [5.5, 72.5, 4.0], [0.0, 0.0, 2.0]);
    let stuck = |inst: &Instance| matches!(inst.projectiles[0].kind, Kind::Arrow { in_ground: true, .. });
    for _ in 0..5 {
        inst.tick_projectiles();
    }
    assert!(stuck(&inst));
    let resting = inst.projectiles[0].pos;
    inst.place(wall, BlockState::AIR);
    inst.tick_projectiles();
    assert!(!stuck(&inst));
    for _ in 0..3 {
        inst.tick_projectiles();
    }
    assert!(inst.projectiles[0].pos[1] < resting[1] - 0.1);
}

#[test]
fn arrows_turn_a_fifth_of_the_way_each_tick_and_keep_their_angle_when_stuck() {
    let (mut inst, _, _out) = duel();
    let kind = arrow(&inst);
    let k = inst.spawn_projectile(ATTACKER, kind, [5.5, 72.5, 4.0], [0.0, 0.0, 1.0]);
    // Flying straight up after having pointed straight ahead.
    inst.projectiles[k].vel = [0.0, 1.0, 0.0];
    inst.tick_projectiles();
    assert!((inst.projectiles[k].pitch - 18.0).abs() < 1.0E-3);
    inst.projectiles[k].vel = [0.0, 1.0, 0.0];
    inst.tick_projectiles();
    assert!((inst.projectiles[k].pitch - 32.4).abs() < 1.0E-3);
    // The short way round across +-180 degrees.
    assert!((super::projectiles::lerp_rotation(170.0, -170.0) + 186.0).abs() < 1.0E-3);

    let stone = inst.maps.blocks.state("minecraft:stone", &[]).unwrap();
    inst.place(BlockPos::new(8, 72, 5), stone);
    let kind = arrow(&inst);
    let k = inst.spawn_projectile(ATTACKER, kind, [8.5, 72.5, 4.0], [0.0, 0.0, 1.0]);
    inst.projectiles[k].vel = [0.0, -0.2, 2.0];
    inst.tick_projectiles();
    let target = (-0.1f32).atan().to_degrees();
    assert!((inst.projectiles[k].pitch - target * 0.2).abs() < 1.0E-3);
}

#[test]
fn a_fireball_that_left_every_player_behind_is_dropped() {
    let (mut inst, [owner, _], _out) = duel();
    let far = (inst.view_distance + 3) as f64 * 16.0;
    inst.spawn_fireball(owner, [far, 90.0, 0.5], [1.0, 0.0, 0.0], 1.0);
    inst.spawn_fireball(owner, [30.0, 90.0, 0.5], [1.0, 0.0, 0.0], 1.0);
    inst.tick_projectiles();
    assert!(inst.projectiles[0].removed);
    assert!(!inst.projectiles[1].removed);
}

#[test]
fn an_exploded_fireball_keeps_flying_for_its_new_owner_in_a_shared_arena() {
    let (mut inst, [first, second], _out) = duel();
    let registry = Registry {
        // Two rounds side by side, told apart by the player.
        combat_scope: Some(|inst, u| {
            Some(hk::CombatScope {
                session: inst.index(u)? as u64,
                round: 0,
                team: 0,
            })
        }),
        ..Default::default()
    };
    inst.registry = Arc::new(registry);
    inst.spawn_fireball(first, [10.0, 90.0, 0.5], [1.0, 0.0, 0.0], 1.0);
    inst.explode(Explosion {
        owner: Some(second),
        interaction: Interaction::Keep,
        ..Explosion::new([9.0, 90.0, 0.5], 2.0)
    });
    assert_eq!(inst.projectiles[0].owner, Some(second));
    inst.tick_projectiles();
    assert!(!inst.projectiles[0].removed);
}

#[test]
fn fire_needs_a_second_of_contact_and_rain_puts_it_out() {
    let (mut inst, _, _out) = duel();
    // Settle on -20 like a player who was never in fire.
    inst.fire_and_lava_contact(VICTIM);
    let burning = |inst: &Instance| inst.players[VICTIM].living.fire_ticks > 0;
    let at = BlockPos::new(0, 70, 2);
    let stone = inst.maps.blocks.state("minecraft:stone", &[]).unwrap();
    inst.place(BlockPos::new(0, 69, 2), stone);
    let fire = inst.maps.blocks.state("minecraft:fire", &[]).unwrap();
    inst.set_block_quiet(at, fire);
    for _ in 0..19 {
        inst.fire_and_lava_contact(VICTIM);
    }
    assert!(!burning(&inst), "running through a flame does not set you alight");
    assert!(inst.players[VICTIM].living.health < 20.0, "but it does hurt");
    inst.fire_and_lava_contact(VICTIM);
    assert!(burning(&inst));
    inst.set_block_quiet(at, BlockState::AIR);
    inst.fire_and_lava_contact(VICTIM);
    assert!(burning(&inst), "it keeps burning outside");
    inst.set_weather(true, false);
    inst.tick_fire();
    assert!(!burning(&inst));

    // Creative players never show more than a tick of flames.
    inst.set_weather(false, false);
    inst.players[VICTIM].game_mode = 1;
    inst.ignite(VICTIM, 300);
    assert_eq!(inst.players[VICTIM].living.fire_ticks, 1);
}

#[test]
fn a_hit_mob_flies_back_and_comes_to_rest() {
    let mut inst = instance();
    let (_, _out) = attach(&mut inst, "Hitter", [0.5, 70.0, 0.5], 0);
    let stone = inst.maps.blocks.state("minecraft:stone", &[]).unwrap();
    for x in -2..=2 {
        for z in -2..=14 {
            inst.place(BlockPos::new(x, 69, z), stone);
        }
    }
    let hunter = inst.spawn_silverfish([0.5, 70.0, 2.5], None, None);
    let idle = inst.spawn_static_mob([1.5, 70.0, 2.5], "minecraft:pig", 0.9, 0.9, 20.0);
    for _ in 0..3 {
        inst.tick_mobs();
    }
    let target = inst.players[0].uuid();
    let mut start = [0.0; 2];
    for (n, id) in [hunter, idle].into_iter().enumerate() {
        let k = inst.mobs.iter().position(|m| m.id == id).unwrap();
        inst.mobs[k].target = Some(target);
        start[n] = inst.mobs[k].pos[2];
        inst.knockback_mob_by_uuid(inst.mobs[k].uuid, 0.4, [0.0, 0.0, -1.0]);
    }
    let z = |inst: &Instance, id: i32| inst.mobs.iter().find(|m| m.id == id).unwrap().pos[2];
    for _ in 0..8 {
        inst.tick_mobs();
    }
    assert!(
        z(&inst, hunter) > start[0] + 1.0,
        "steering overrode the knockback"
    );
    for _ in 0..60 {
        inst.tick_mobs();
    }
    let rest = z(&inst, idle);
    assert!(rest > start[1] + 1.0 && rest < start[1] + 4.0, "{rest}");
    inst.tick_mobs();
    assert_eq!(z(&inst, idle), rest, "a mob without AI slid on forever");
    assert!(z(&inst, hunter) < start[0] + 1.0, "the hunter came back");
}

#[test]
fn the_dragon_takes_default_knockback_and_swallows_arrows_in_its_frames() {
    let (mut inst, _, _out) = duel();
    let id = inst.spawn_dragon([0.5, 80.0, 20.5], BlockPos::new(0, 80, 0), None);
    inst.dragons[0].vel = [0.2, 0.3, 0.0];
    let me = Some((
        inst.players[ATTACKER].carry.entity_id,
        "minecraft:player".to_owned(),
    ));
    let hit = DamageSource {
        causing: me.clone(),
        direct: me,
        position: Some([0.5, 80.0, 0.5]),
        ..source(&inst, "minecraft:player_attack")
    };
    assert!(inst.hurt_dragon_part(0, 0, hit.clone(), 10.0));
    let v = inst.dragons[0].vel;
    assert!(
        (v[0] - 0.1).abs() < 1.0E-9 && (v[2] - 0.4).abs() < 1.0E-9,
        "{v:?}"
    );
    assert_eq!(v[1], 0.3, "it flies, so its height is left alone");
    // Weaker hits inside the frames count as hits, without damage or another push.
    assert!(inst.hurt_dragon_part(0, 0, hit.clone(), 5.0));
    assert_eq!(inst.dragon_health(id), Some(190.0));
    assert_eq!(inst.dragons[0].vel, v);
    // Only players and explosions really hurt it.
    inst.dragons[0].invuln_time = 0;
    assert!(inst.hurt_dragon_part(0, 0, source(&inst, "minecraft:mob_attack"), 10.0));
    assert_eq!(inst.dragon_health(id), Some(190.0));
    assert!(inst.hurt_dragon_part(0, 0, source(&inst, "minecraft:explosion"), 10.0));
    assert_eq!(inst.dragon_health(id), Some(180.0));
    assert_eq!(inst.dragons[0].vel, v, "explosions are `no_knockback`");
}

#[test]
fn a_golden_apple_refills_absorption_under_a_stronger_effect() {
    let (mut inst, _, _out) = duel();
    let def = inst.globals.effects.get("minecraft:absorption").unwrap();
    inst.add_effect_index(ATTACKER, Effect::new(def, 3, 2400));
    assert_eq!(inst.players[ATTACKER].living.absorption, 16.0);
    inst.players[ATTACKER].living.absorption = 1.0;
    inst.add_effect_index(ATTACKER, Effect::new(def, 0, 2400));
    assert_eq!(inst.players[ATTACKER].living.absorption, 4.0);
    // The same apple again changes nothing about the effect and still refills.
    inst.players[ATTACKER].living.absorption = 1.0;
    inst.add_effect_index(ATTACKER, Effect::new(def, 0, 2400));
    assert_eq!(inst.players[ATTACKER].living.absorption, 4.0);
}

#[test]
fn a_harming_potion_pushes_away_from_where_it_burst() {
    let (mut inst, _, _out) = duel();
    let mut potion = item(&inst, "splash_potion");
    potion.set(Comp::Potion("minecraft:harming".into()));
    // Flying towards -z, bursting on the -z side of the victim.
    let k = inst.spawn_projectile(ATTACKER, Kind::Potion(potion), [0.5, 70.0, 1.5], [0.0, 0.0, -1.0]);
    let src = inst.projectile_source(k, "minecraft:indirect_magic");
    assert!(inst.hurt(VICTIM, src, 6.0));
    let v = inst.players[VICTIM].living.velocity;
    assert!((v[2] - 0.4).abs() < 1.0E-9, "{v:?}");
}

#[test]
fn endless_damage_does_not_roll_unbreaking_forever() {
    let (mut inst, [_, victim], _out) = duel();
    let chest = enchanted(&inst, "diamond_chestplate", &[("unbreaking", 3)]);
    equip(&mut inst, VICTIM, 38, chest);
    let src = source(&inst, "minecraft:mob_attack");
    let started = std::time::Instant::now();
    assert!(inst.hurt(VICTIM, src, f32::NAN));
    assert!(started.elapsed().as_secs() < 2);
    assert!(!inst.is_alive(victim));
}

#[test]
fn an_unbreakable_trident_keeps_its_components() {
    let mut inst = instance();
    let trident = item(&inst, "trident").with(Comp::Unbreakable);
    let mut spent = trident.clone();
    inst.hurt_without_breaking(&mut spent, false);
    assert!(spent == trident);
}
