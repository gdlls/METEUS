//! Whole matches on real maps, driven through the same hooks the simulation fires.

use crate::content::{ArenaDef, BedWarsContent};
use crate::state::{BedWarsGame, BwMatchState, MenuKind};
use crate::tests::{attach, sim_ctx, test_hub, test_instance, test_instance_with_services, void_template};
use crate::*;
use mc_text::layout::marked;
use meteus_runtime::Runnable;
use meteus_sim::InMsg;
use meteus_sim::item::CompKind;
use platform_ui::display::{SIDEBAR_LINES, fit_sidebar, framed};
use std::sync::Arc;

fn content() -> &'static BedWarsContent {
    cached_content().expect("BedWars content")
}

fn arena(id: &str) -> &'static ArenaDef {
    content().arenas.iter().find(|a| a.id == id).expect("arena")
}

fn hub_with(players: &[(Uuid, &str)]) -> Arc<SharedHub> {
    let hub = test_hub();
    let mut h = hub.lock();
    h.progress.quests = None;
    for (u, name) in players {
        h.cache_profile(platform_db::profiles::PlayerProfile::new(*u, *name));
    }
    drop(h);
    hub
}

fn services(hub: &Arc<SharedHub>) -> meteus_sim::Services {
    let mut s = meteus_sim::Services::default();
    s.insert(hub.clone());
    s
}

/// An arena exactly as the server sets it up, map included.
pub(crate) fn real_arena(id: &str, hub: &Arc<SharedHub>) -> Instance {
    Instance::new_with_services(
        sim_ctx(),
        &format!("bw-{id}"),
        void_template(),
        (arena(id).waiting.pos(), 0.0),
        &arena_setup_default(),
        Arc::new(services(hub)),
    )
}

fn void_arena(id: &str, hub: &Arc<SharedHub>) -> Instance {
    test_instance_with_services(arena(id), content(), services(hub))
}

fn detach(inst: &mut Instance, u: Uuid) {
    inst.push_input(InMsg::Disconnected { player: u });
    inst.drain();
    inst.tick();
}

fn seconds(inst: &mut Instance, n: usize) {
    for _ in 0..n * 20 {
        inst.tick();
    }
}

pub(crate) fn game(inst: &Instance) -> &BedWarsGame {
    inst.resource::<BedWarsGame>().unwrap()
}

fn game_mut(inst: &mut Instance) -> &mut BedWarsGame {
    inst.resource_mut::<BedWarsGame>().unwrap()
}

fn stack(inst: &Instance, name: &str, n: i32) -> ItemStack {
    ItemStack::new(inst.item_table().get(name).unwrap(), n)
}

fn count(inst: &Instance, u: Uuid, name: &str) -> i32 {
    shop::count_currency(inst, u, inst.item_table().get(name).unwrap())
}

fn block_name(inst: &Instance, pos: BlockPos) -> &str {
    &inst.block_table().block_of(inst.block(pos)).name
}

fn place(inst: &mut Instance, u: Uuid, pos: BlockPos, block: &str) -> bool {
    let state = inst.block_table().state(block, &[]).unwrap();
    let mut ev = hk::BlockPlace {
        player: u,
        pos,
        state,
        against: BlockPos::new(pos.x, pos.y - 1, pos.z),
        hand: 0,
        cancelled: false,
    };
    inst.fire(&mut ev);
    if !ev.cancelled {
        inst.place(pos, state);
    }
    !ev.cancelled
}

fn dig(inst: &mut Instance, u: Uuid, pos: BlockPos) -> bool {
    let mut ev = hk::BlockBreak {
        player: u,
        pos,
        state: inst.block(pos),
        drop_items: true,
        cancelled: false,
    };
    inst.fire(&mut ev);
    if !ev.cancelled {
        inst.place(pos, BlockState::AIR);
    }
    !ev.cancelled
}

fn hit(inst: &mut Instance, attacker: Uuid, victim: Uuid) -> bool {
    let mut ev = hk::EntityDamage {
        victim,
        attacker: Some(attacker),
        damage_type: "minecraft:player_attack".into(),
        damage: 1.0,
        final_damage: 1.0,
        cancelled: false,
    };
    inst.fire(&mut ev);
    !ev.cancelled
}

fn fall_into_void(inst: &mut Instance, u: Uuid) {
    let from = inst.position(u).unwrap();
    let y = game(inst).arena.y_kill_height - 1.0;
    inst.fire(&mut hk::PlayerMove {
        player: u,
        from,
        to: [from[0], y, from[2]],
        cancelled: false,
    });
}

fn click(inst: &mut Instance, u: Uuid, container: i32, slot: i16) -> bool {
    let mut ev = hk::InventoryClick {
        player: u,
        container,
        slot,
        button: 0,
        click: ClickType::Pickup,
        cancelled: false,
    };
    inst.fire(&mut ev);
    ev.cancelled
}

fn ids<const N: usize>(from: u128) -> [Uuid; N] {
    std::array::from_fn(|i| Uuid::from_u128(from + i as u128))
}

/// Joins everyone into a void arena and starts with the given team choices.
fn start_with(inst: &mut Instance, choices: &[(Uuid, usize)]) {
    for (i, (u, _)) in choices.iter().enumerate() {
        attach(inst, *u, &format!("P{i}"));
    }
    game_mut(inst).team_choices.extend(choices.iter().copied());
    start_match(inst, &[]);
    // Past the spawn protection.
    seconds(inst, 3);
}

#[test]
fn two_full_matches_in_the_same_arena() {
    const ID: &str = "speedway_1";
    let [a, b, watcher] = ids(0x100);
    let hub = hub_with(&[(a, "A"), (b, "B"), (watcher, "W")]);
    let mut inst = real_arena(ID, &hub);
    let def = arena(ID);
    let beds: Vec<BlockPos> = def.teams.iter().map(|t| t.bed).collect();
    let template_beds: Vec<String> = beds.iter().map(|&p| block_name(&inst, p).to_owned()).collect();
    assert!(
        template_beds.iter().all(|n| n.ends_with("_bed")),
        "{template_beds:?}"
    );

    // Waiting: the countdown starts with enough players and stops when one leaves.
    attach(&mut inst, a, "A");
    assert_eq!(game(&inst).state, BwMatchState::Waiting);
    attach(&mut inst, b, "B");
    assert_eq!(game(&inst).state, BwMatchState::Starting);
    detach(&mut inst, b);
    assert_eq!(game(&inst).state, BwMatchState::Waiting);
    assert_eq!(game(&inst).timer_secs, content().config.countdown_regular);
    attach(&mut inst, b, "B");
    assert_eq!(game(&inst).timer_secs, 5, "a full arena starts soon");
    assert!(!place(&mut inst, a, def.waiting.block_pos(), "minecraft:stone"));
    seconds(&mut inst, 5);

    // Playing.
    assert_eq!(game(&inst).state, BwMatchState::Playing);
    let (ta, tb) = (game(&inst).team_of[&a], game(&inst).team_of[&b]);
    assert_ne!(ta, tb);
    assert_eq!(
        block_name(&inst, beds[ta]),
        format!("minecraft:{}_bed", def.teams[ta].color.block_prefix())
    );
    assert_eq!(game(&inst).npc_menus.len(), def.teams.len() * 2);
    inst.tick();
    let known = platform_ui::skins::Skins::default();
    let cast: Vec<_> = (0..def.teams.len() * 2).map(|i| known.cast(i)).collect();
    assert_eq!(
        game(&inst).npcs.skins(),
        cast,
        "keepers wear the six skins in turn"
    );
    attach(&mut inst, watcher, "W");
    assert_eq!(inst.game_mode(watcher), Some(3));
    assert!(!game(&inst).team_of.contains_key(&watcher));
    seconds(&mut inst, 10);
    let iron = def.teams[ta].iron[0].pos();
    let dropped = inst.count_nearby_items([iron[0], iron[1] + 0.5, iron[2]], 3.0, "minecraft:iron_ingot");
    assert!(
        dropped + count(&inst, a, "minecraft:iron_ingot") >= 10,
        "{dropped}"
    );

    let wool = "blocks-category.category-content.wool";
    let before = count(&inst, a, "minecraft:iron_ingot");
    if before < 4 {
        assert!(!shop::buy_by_path(&mut inst, a, wool));
        assert_eq!(count(&inst, a, "minecraft:iron_ingot"), before);
    }
    let pay = stack(&inst, "minecraft:iron_ingot", 64);
    inst.give(a, pay);
    assert!(shop::buy_by_path(&mut inst, a, wool));
    assert!(shop::buy_by_path(
        &mut inst,
        a,
        "armor-category.category-content.chainmail"
    ));
    let diamonds = stack(&inst, "minecraft:diamond", 10);
    inst.give(a, diamonds);
    assert!(upgrades::buy_upgrade(&mut inst, a, "upgrade-swords"));

    // Building: not on the map's own blocks, not above the limit, not at a spawn.
    let mid = def.waiting.block_pos();
    assert_eq!(
        block_name(&inst, mid),
        "minecraft:air",
        "the waiting room is gone"
    );
    assert!(place(&mut inst, a, mid, "minecraft:red_wool"));
    assert!(!place(
        &mut inst,
        a,
        BlockPos::new(mid.x, def.max_build_y, mid.z),
        "minecraft:red_wool"
    ));
    assert!(!place(
        &mut inst,
        a,
        def.teams[tb].spawn.block_pos(),
        "minecraft:red_wool"
    ));
    let bed = beds[ta];
    let map_block = (1..5)
        .map(|d| BlockPos::new(bed.x, bed.y - d, bed.z))
        .find(|&p| block_name(&inst, p) != "minecraft:air")
        .unwrap();
    assert!(!dig(&mut inst, a, map_block));

    // The own bed stays, the enemy's goes with both halves.
    dig(&mut inst, a, beds[ta]);
    assert!(!game(&inst).teams[ta].bed_destroyed);
    dig(&mut inst, a, beds[tb]);
    assert!(game(&inst).teams[tb].bed_destroyed);
    for (x, z) in [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)] {
        let p = BlockPos::new(beds[tb].x + x, beds[tb].y, beds[tb].z + z);
        assert!(!block_name(&inst, p).ends_with("_bed"));
    }

    // Knocked into the void: credited, final, and the match is over.
    let treasure = stack(&inst, "minecraft:emerald", 3);
    inst.replace_ender_chest(b, vec![treasure]);
    assert!(hit(&mut inst, a, b));
    fall_into_void(&mut inst, b);
    let g = game(&inst);
    assert_eq!(g.state, BwMatchState::Ending);
    assert_eq!((g.winner_team, g.players[&a].final_kills), (Some(ta), 1));
    assert_eq!(g.records.len(), 1);
    assert_eq!(hub.lock().rating(a, "bedwars:1v1"), 1016);
    assert_eq!(hub.lock().rating(b, "bedwars:1v1"), 984);
    let xp = [a, b].map(|u| hub.lock().bedwars_bonus_xp(u));
    assert!(xp[0] > xp[1], "{xp:?}");
    // 60 bed + 40 final kill + 90 win.
    assert_eq!(hub.lock().profile(a).unwrap().coins, 190);

    // The arena restarts clean.
    let first_match = game(&inst).match_id;
    seconds(&mut inst, content().config.countdown_restart as usize);
    let g = game(&inst);
    assert_eq!(g.state, BwMatchState::Waiting);
    assert_ne!(g.match_id, first_match);
    assert!(g.placed_blocks.is_empty() && g.everyone.is_empty() && g.players.is_empty());
    assert!(g.npc_menus.is_empty() && g.npcs.is_empty() && g.records.is_empty());
    assert!(g.teams.iter().all(|t| !t.bed_destroyed
        && !t.eliminated
        && t.members.is_empty()
        && t.roster.is_empty()
        && t.sharpness == 0));
    let restored: Vec<String> = beds.iter().map(|&p| block_name(&inst, p).to_owned()).collect();
    assert_eq!(restored, template_beds);
    assert_ne!(block_name(&inst, mid), "minecraft:red_wool");
    inst.tick();
    assert_eq!(inst.count_nearby_items(iron, 1000.0, "minecraft:iron_ingot"), 0);
    assert!(
        inst.replace_ender_chest(b, Vec::new())
            .iter()
            .all(ItemStack::is_empty)
    );
    for u in [a, b, watcher] {
        detach(&mut inst, u);
    }

    // Second match, other seats: nothing carries over and an abandoned match ends at once.
    attach(&mut inst, b, "B");
    attach(&mut inst, watcher, "W");
    seconds(&mut inst, 5);
    let g = game(&inst);
    assert_eq!(g.state, BwMatchState::Playing);
    assert!(g.elapsed_secs <= 1);
    assert_eq!(g.gen_rt.next_event_idx, 0);
    assert_eq!((g.players[&b].armor_tier, g.players[&b].final_deaths), (0, 0));
    assert_eq!(count(&inst, b, "minecraft:emerald"), 0);
    detach(&mut inst, b);
    let g = game(&inst);
    assert_eq!(g.state, BwMatchState::Ending);
    assert_eq!(g.winner_team, Some(g.team_of[&watcher]));
    assert_eq!(hub.lock().rating(b, "bedwars:1v1"), 969);
    assert_eq!(hub.lock().rating(watcher, "bedwars:1v1"), 1015);
    seconds(&mut inst, content().config.countdown_restart as usize);
    assert_eq!(game(&inst).state, BwMatchState::Waiting);
}

#[test]
fn every_arena_has_its_map_with_beds_where_configured() {
    let hub = test_hub();
    for def in &content().arenas {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../content/maps")
            .join(format!("{}.slime", def.id));
        let names: Vec<String> = std::fs::read_dir(path.parent().unwrap())
            .unwrap()
            .filter_map(|e| e.ok()?.file_name().into_string().ok())
            .collect();
        assert!(
            names.contains(&format!("{}.slime", def.id)),
            "no map for {}",
            def.id
        );
    }
    // The renamed arena really loads its map.
    let inst = real_arena("Yue_1", &hub);
    for t in &arena("Yue_1").teams {
        assert!(block_name(&inst, t.bed).ends_with("_bed"), "{} bed", t.name);
    }
    // This waiting point was a corner of the room, 15 blocks above nothing.
    let inst = real_arena("brickland", &hub);
    let at = arena("brickland").waiting.block_pos();
    let floor = BlockPos::new(at.x, at.y - 1, at.z);
    assert!(inst.block_table().info(inst.block(floor)).blocks_motion);

    // The Christmas map lacks the blue bed block; the match places it.
    let mut inst = real_arena("christmas", &hub);
    let def = arena("christmas");
    let players: [Uuid; 4] = ids(0xC00);
    for (i, u) in players.into_iter().enumerate() {
        attach(&mut inst, u, &format!("P{i}"));
    }
    start_match(&mut inst, &[]);
    for t in &def.teams {
        let around = [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)];
        let halves = around.map(|(x, z)| BlockPos::new(t.bed.x + x, t.bed.y, t.bed.z + z));
        let want = format!("minecraft:{}_bed", t.color.block_prefix());
        let n = halves.iter().filter(|&&p| block_name(&inst, p) == want).count();
        assert_eq!(n, 2, "{} bed", t.name);
    }
}

#[test]
fn final_kill_drops_go_to_the_generator_and_regular_loot_to_the_killer() {
    let [a, b] = ids(0x200);
    let hub = hub_with(&[(a, "A"), (b, "B")]);
    let mut inst = void_arena("speedway_1", &hub);
    start_with(&mut inst, &[(a, 0), (b, 1)]);
    let (ta, tb) = (game(&inst).team_of[&a], game(&inst).team_of[&b]);
    let gold = stack(&inst, "minecraft:gold_ingot", 7);
    let had = count(&inst, a, "minecraft:gold_ingot");
    inst.give(b, gold.clone());
    hit(&mut inst, a, b);
    // 14 s later the void still credits the last hit, 16 s later it would not.
    seconds(&mut inst, 14);
    fall_into_void(&mut inst, b);
    assert_eq!(game(&inst).players[&a].kills, 1);
    assert_eq!(count(&inst, a, "minecraft:gold_ingot"), had + 7);
    assert_eq!(count(&inst, b, "minecraft:gold_ingot"), 0);
    // Dying again while waiting to respawn does nothing.
    handle_player_killed(&mut inst, b, Some(a), Death::Damage);
    assert_eq!(game(&inst).players[&a].kills, 1);
    seconds(&mut inst, 6);
    assert_eq!(inst.game_mode(b), Some(0));

    hit(&mut inst, a, b);
    seconds(&mut inst, 16);
    fall_into_void(&mut inst, b);
    assert_eq!(game(&inst).players[&a].kills, 1, "too long ago");
    seconds(&mut inst, 6);

    // A hit by an own teammate or oneself never gives credit.
    handle_player_killed(&mut inst, b, Some(b), Death::Damage);
    assert_eq!(game(&inst).players[&b].kills, 0);
    seconds(&mut inst, 6);

    game_mut(&mut inst).teams[tb].bed_destroyed = true;
    inst.replace_ender_chest(b, vec![gold]);
    let at = game(&inst).kill_drops(tb);
    let before = inst.count_nearby_items(at, 2.0, "minecraft:gold_ingot");
    handle_player_killed(&mut inst, b, Some(a), Death::Damage);
    assert_eq!(
        inst.count_nearby_items(at, 2.0, "minecraft:gold_ingot"),
        before + 7
    );
    assert_eq!(game(&inst).winner_team, Some(ta));
}

#[test]
fn a_disconnected_team_can_return_until_its_bed_falls() {
    let [a, b, c] = ids(0x300);
    let hub = hub_with(&[(a, "A"), (b, "B"), (c, "C")]);
    let solo = &content()
        .arenas
        .iter()
        .find(|x| x.max_in_team == 1 && x.teams.len() > 2)
        .unwrap()
        .id;
    let mut inst = void_arena(solo, &hub);
    start_with(&mut inst, &[(a, 0), (b, 1), (c, 2)]);
    let tb = game(&inst).team_of[&b];
    let emerald = stack(&inst, "minecraft:emerald", 5);
    inst.replace_ender_chest(b, vec![emerald]);

    detach(&mut inst, b);
    assert_eq!(game(&inst).state, BwMatchState::Playing);
    let name = inst.name().to_owned();
    assert_eq!(
        hub.lock().router.rejoin_target(b),
        Some(name.as_str()),
        "/rejoin finds the match"
    );
    attach(&mut inst, b, "B");
    assert_eq!(game(&inst).team_of[&b], tb);
    assert_eq!(game(&inst).players[&b].respawn_timer_secs, Some(5));
    seconds(&mut inst, 6);
    assert_eq!(inst.game_mode(b), Some(0));
    assert_eq!(inst.replace_ender_chest(b, Vec::new())[0].count, 5);

    // Leaving in a fight is a death for the last attacker.
    hit(&mut inst, a, b);
    detach(&mut inst, b);
    assert_eq!(game(&inst).players[&a].kills, 1);
    // The bed falls while they are away: out for good, but still ranked.
    let bed = game(&inst).teams[tb].def.bed;
    destroy_bed_at(&mut inst, Some(a), tb, bed);
    assert!(game(&inst).teams[tb].eliminated);
    attach(&mut inst, b, "B");
    assert_eq!(inst.game_mode(b), Some(3));
    assert!(!is_living_participant(&inst, b));
    detach(&mut inst, c);
    let rec = &game(&inst).records[0];
    let places: Vec<(usize, &[Uuid])> = rec.team_places.iter().map(|p| (p.1, &p.2[..])).collect();
    assert_eq!(places, [(1, &[a][..]), (2, &[c][..]), (3, &[b][..])]);
    assert!(
        hub.lock().router.rejoin_target(c).is_none(),
        "nothing left to rejoin"
    );
}

#[test]
fn teams_stay_balanced_and_parties_stay_together() {
    let p: [Uuid; 4] = ids(0x400);
    let hub = hub_with(&[]);
    let duo = &content().arenas.iter().find(|x| x.max_in_team == 2).unwrap().id;

    // Everyone in one party still gets an opponent.
    let mut inst = void_arena(duo, &hub);
    attach(&mut inst, p[0], "A");
    attach(&mut inst, p[1], "B");
    start_match(&mut inst, &[vec![p[0], p[1]]]);
    check_match_winner(&mut inst);
    assert_ne!(game(&inst).team_of[&p[0]], game(&inst).team_of[&p[1]]);
    assert_eq!(game(&inst).state, BwMatchState::Playing);

    // A party of two among four plays together.
    let mut inst = void_arena(duo, &hub);
    for (i, u) in p.iter().enumerate() {
        attach(&mut inst, *u, &format!("P{i}"));
    }
    start_match(&mut inst, &[vec![p[1], p[3]]]);
    assert_eq!(game(&inst).team_of[&p[1]], game(&inst).team_of[&p[3]]);
    assert_ne!(game(&inst).team_of[&p[0]], game(&inst).team_of[&p[1]]);

    // The selector refuses a second pick of a team while others are empty.
    let mut inst = void_arena(duo, &hub);
    attach(&mut inst, p[0], "A");
    attach(&mut inst, p[1], "B");
    specials::open_team_selector(&mut inst, p[0]);
    let id = inst.menu_id(p[0]).unwrap();
    assert!(click(&mut inst, p[0], id, 10));
    assert_eq!(game(&inst).team_choices.get(&p[0]), Some(&0));
    specials::open_team_selector(&mut inst, p[1]);
    let id = inst.menu_id(p[1]).unwrap();
    click(&mut inst, p[1], id, 10);
    assert_eq!(game(&inst).team_choices.get(&p[1]), None);
    click(&mut inst, p[1], id, 11);
    assert_eq!(game(&inst).team_choices.get(&p[1]), Some(&1));
}

#[test]
fn nobody_profits_from_a_match_without_opponents() {
    let [a, b] = ids(0x500);
    let hub = hub_with(&[(a, "A"), (b, "B")]);
    let mut inst = void_arena("speedway_1", &hub);
    attach(&mut inst, a, "A");
    inst.execute_command(a, "bw start");
    assert_eq!(
        game(&inst).state,
        BwMatchState::Waiting,
        "players cannot force a start"
    );
    game_mut(&mut inst).state = BwMatchState::Starting;
    game_mut(&mut inst).forced_start = true;
    game_mut(&mut inst).timer_secs = 1;
    seconds(&mut inst, 1);
    assert_eq!(game(&inst).state, BwMatchState::Ending);
    assert_eq!(hub.lock().profile(a).unwrap().coins, 0);
    assert_eq!(hub.lock().rating(a, "bedwars:1v1"), 1000);
    let g = game(&inst);
    assert!(
        g.teams
            .iter()
            .filter(|t| t.roster.is_empty())
            .all(|t| t.bed_destroyed)
    );
}

#[test]
fn shop_clicks_full_inventories_and_duplicates() {
    let [a, b] = ids(0x600);
    let hub = hub_with(&[(a, "A"), (b, "B")]);
    let mut inst = void_arena("speedway_1", &hub);
    start_with(&mut inst, &[(a, 0), (b, 1)]);
    let g = game(&inst);
    let keeper = |g: &BedWarsGame, m: MenuKind| *g.npc_menus.iter().find(|(_, v)| **v == m).unwrap().0;
    let npc = keeper(g, MenuKind::ShopMain);
    inst.fire(&mut hk::EntityInteract {
        player: a,
        entity_id: npc,
        attack: false,
        hand: 0,
        cancelled: false,
    });
    let menu = inst.menu_id(a).expect("the keeper opens the shop");
    let iron = stack(&inst, "minecraft:iron_ingot", 64);
    inst.give(a, iron.clone());
    let had = count(&inst, a, "minecraft:iron_ingot");
    // Quick buy slot 19 is wool: 16 for 4 iron. A click in the own inventory buys nothing.
    assert!(click(&mut inst, a, menu, 19));
    assert_eq!(count(&inst, a, "minecraft:iron_ingot"), had - 4);
    assert!(click(&mut inst, a, menu, 60));
    assert_eq!(count(&inst, a, "minecraft:iron_ingot"), had - 4);
    // Worn armor cannot be taken off.
    inst.close_inventory(a);
    assert!(click(&mut inst, a, 0, 6));
    assert!(!click(&mut inst, a, 0, 20));

    // Permanent items are sold once.
    let shears = "tools-category.category-content.shears";
    assert!(shop::buy_by_path(&mut inst, a, shears));
    let left = count(&inst, a, "minecraft:iron_ingot");
    assert!(!shop::buy_by_path(&mut inst, a, shears));
    assert_eq!(count(&inst, a, "minecraft:iron_ingot"), left);

    // With a full inventory the purchase lands at the buyer's feet.
    let stone = stack(&inst, "minecraft:stone", 64);
    for slot in &mut inst.inventory_mut(a).unwrap().items[..36] {
        if slot.is_empty() {
            *slot = stone.clone();
        }
    }
    let at = inst.position(a).unwrap();
    assert!(shop::buy_by_path(
        &mut inst,
        a,
        "blocks-category.category-content.ladder"
    ));
    assert!(inst.count_nearby_items(at, 3.0, "minecraft:ladder") > 0);

    // Player-thrown currency is not generated: no share for anyone and no quest progress.
    let mut ev = hk::ItemPickup {
        player: b,
        item_entity: 77,
        stack: iron,
        cancelled: false,
    };
    inst.fire(&mut ev);
    assert!(!game(&inst).gen_rt.items.contains(&77));
}

#[test]
fn drinks_buckets_and_wind_charges_follow_the_rules() {
    let [a, b] = ids(0x700);
    let hub = hub_with(&[(a, "A"), (b, "B")]);
    let mut inst = void_arena("speedway_1", &hub);
    start_with(&mut inst, &[(a, 0), (b, 1)]);
    let emerald = stack(&inst, "minecraft:emerald", 10);
    inst.give(a, emerald);
    assert!(shop::buy_by_path(
        &mut inst,
        a,
        "potions-category.category-content.invisibility"
    ));
    let potion = inst.item_table().get("minecraft:potion").unwrap();
    let slot = {
        let inv = inst.inventory_mut(a).unwrap();
        let slot = inv.items.iter().position(|s| s.item == potion).unwrap();
        inv.items.swap(0, slot);
        inv.selected = 0;
        0
    };
    let item = inst.inventory(a).unwrap().items[slot].clone();
    let mut ev = hk::ItemConsume {
        player: a,
        item,
        hand: 0,
        cancelled: false,
    };
    inst.fire(&mut ev);
    assert!(ev.cancelled);
    assert!(inst.inventory(a).unwrap().items[0].is_empty(), "no bottle left");
    seconds(&mut inst, 1);
    assert!(inst.has_effect(a, "minecraft:invisibility") && inst.is_armor_hidden(a));
    seconds(&mut inst, 30);
    assert!(
        !inst.has_effect(a, "minecraft:invisibility"),
        "30 s, not vanilla's 3 min"
    );
    assert!(!inst.is_armor_hidden(a));

    let mut water = |pos: BlockPos| {
        let mut ev = hk::BucketUse {
            player: a,
            pos,
            fill: false,
            lava: false,
            hand: 0,
            keep_bucket: true,
            cancelled: false,
        };
        inst.fire(&mut ev);
        (ev.cancelled, ev.keep_bucket)
    };
    let def = arena("speedway_1");
    assert_eq!(water(def.teams[1].spawn.block_pos()), (true, false));
    assert_eq!(
        water(
            def.diamond_gens
                .first()
                .unwrap_or(&def.teams[0].spawn)
                .block_pos()
        ),
        (true, false)
    );
    assert_eq!(water(BlockPos::new(60, def.max_build_y - 1, 60)), (false, false));

    let pos = BlockPos::new(60, def.max_build_y - 1, 60);
    assert!(place(&mut inst, a, pos, "minecraft:white_wool"));
    let mut ev = hk::Explode {
        entity: None,
        cause: hk::ExplosionCause::WindCharge,
        owner: Some(b),
        center: [60.5, 101.0, 60.5],
        radius: 1.2,
        blocks: vec![pos],
        yield_: 1.0,
        cancelled: false,
    };
    inst.fire(&mut ev);
    assert!(ev.blocks.is_empty() && game(&inst).placed_blocks.contains(&pos));
}

#[test]
fn traps_chests_and_hands() {
    let [a, b] = ids(0xB00);
    let hub = hub_with(&[(a, "A"), (b, "B")]);
    let mut inst = void_arena("speedway_1", &hub);
    start_with(&mut inst, &[(a, 0), (b, 1)]);
    let def = arena("speedway_1");
    let home = def.teams[0].spawn;

    // An enemy in the base sets off the trap; the counter-attack speed needs the owner at home.
    let diamond = stack(&inst, "minecraft:diamond", 10);
    inst.give(a, diamond);
    assert!(upgrades::buy_trap(&mut inst, a, "base-trap-2"));
    inst.teleport(a, [home.x + 100.0, home.y, home.z], None);
    inst.teleport(b, home.pos(), None);
    upgrades::tick_upgrades_second(&mut inst);
    assert!(game(&inst).teams[0].traps.is_empty());
    assert!(!inst.has_effect(a, "minecraft:speed"));
    // Without a bed there is nothing left to protect.
    game_mut(&mut inst).teams[0].last_trap_secs = None;
    assert!(upgrades::buy_trap(&mut inst, a, "base-trap-1"));
    game_mut(&mut inst).teams[0].bed_destroyed = true;
    upgrades::tick_upgrades_second(&mut inst);
    assert_eq!(game(&inst).teams[0].traps.len(), 1);

    // Another team's chest stays shut while someone of it is left.
    let chest = home.block_pos();
    assert!(!may_open_chest(&inst, b, chest));
    assert!(may_open_chest(&inst, a, chest));
    game_mut(&mut inst).teams[0].alive.clear();
    assert!(may_open_chest(&inst, b, chest));
    game_mut(&mut inst).teams[0].alive.insert(a);

    // A fireball in the off hand is taken from the off hand.
    let fire = stack(&inst, "minecraft:fire_charge", 2);
    let gold = stack(&inst, "minecraft:gold_ingot", 5);
    let inv = inst.inventory_mut(a).unwrap();
    inv.selected = 0;
    inv.items[0] = gold;
    inv.items[meteus_sim::menu::OFFHAND] = fire;
    inst.fire(&mut hk::Interact {
        player: a,
        action: hk::InteractAction::RightClickAir,
        pos: None,
        face: 0,
        hand: 1,
        cancelled: false,
    });
    let inv = inst.inventory(a).unwrap();
    assert_eq!(
        (inv.items[0].count, inv.items[meteus_sim::menu::OFFHAND].count),
        (5, 1)
    );

    // Tools and the compass cannot be thrown away, blocks can.
    let floor = inst.block_table().state("minecraft:stone", &[]).unwrap();
    let at = inst.position(a).unwrap();
    inst.place(
        BlockPos::new(at[0].floor() as i32, at[1] as i32 - 1, at[2].floor() as i32),
        floor,
    );
    for (item, kept) in [("compass", true), ("shears", true), ("white_wool", false)] {
        let mut ev = hk::ItemDrop {
            player: a,
            stack: stack(&inst, &format!("minecraft:{item}"), 1),
            cancelled: false,
        };
        inst.fire(&mut ev);
        assert_eq!(ev.cancelled, kept, "{item}");
    }
}

#[test]
fn sudden_death_spawns_dragons_and_the_reset_removes_them() {
    let [a, b] = ids(0x800);
    let hub = hub_with(&[(a, "A"), (b, "B")]);
    let mut inst = void_arena("speedway_1", &hub);
    start_with(&mut inst, &[(a, 0), (b, 1)]);
    // Bed destruction hits everyone; nobody is rewarded for it.
    game_mut(&mut inst).gen_rt.next_event_idx = 4;
    game_mut(&mut inst).elapsed_secs = 30 * 60 - 1;
    tick_playing_second(&mut inst);
    let g = game(&inst);
    assert_eq!(g.state, BwMatchState::Playing);
    assert!(g.teams.iter().all(|t| t.bed_destroyed));
    assert_eq!(g.players[&a].beds_broken + g.players[&b].beds_broken, 0);
    game_mut(&mut inst).teams[0].dragon_buff = true;
    let dragons = spawn_sudden_death_dragons(&mut inst);
    assert_eq!(dragons.len(), 3, "the dragon upgrade adds one");
    assert!(dragons.iter().all(|&d| inst.is_entity_alive(d)));
    detach(&mut inst, b);
    assert_eq!(game(&inst).state, BwMatchState::Ending);
    seconds(&mut inst, content().config.countdown_restart as usize + 1);
    assert!(!dragons.iter().any(|&d| inst.is_entity_alive(d)));
}

#[test]
fn waiting_players_and_spectators_do_not_fall_forever() {
    let [a] = ids(0x900);
    let mut inst = test_instance(arena("speedway_1"), content());
    attach(&mut inst, a, "A");
    inst.teleport(a, [0.0, 50.0, 0.0], None);
    fall_into_void(&mut inst, a);
    assert_eq!(inst.position(a), Some(arena("speedway_1").waiting.pos()));
}

#[test]
fn every_configured_sound_exists_in_the_current_version() {
    let ids = &sim_ctx().globals.ids[&mc_proto::ProtocolVersion::LATEST].sounds;
    assert_eq!(content().sounds.len(), 34);
    for (key, def) in &content().sounds {
        assert!(ids.contains_key(&def.id), "{key}: {}", def.id);
    }
}

#[test]
fn shop_and_menu_texts_are_translated() {
    let l = lang();
    for item in content().shop.categories.iter().flat_map(|c| &c.items) {
        let category = item.path.split('.').next().unwrap();
        let name = l.shop_item(category, &item.id, "I");
        assert!(
            name != item.id && !name.contains("미설정"),
            "{}: {name}",
            item.path
        );
    }
    let compass = "addons.compass";
    for key in ["main-menu.title", "communications.title", "tracker-menu.title"] {
        assert!(l.raw(&format!("{compass}.menus.{key}")).is_some(), "{key}");
    }
}

#[test]
fn eight_teams_fit_the_sidebar_and_the_result_lines_up() {
    let [a, b] = ids(0x9100);
    let hub = hub_with(&[(a, "WWWWWWWWWWWWWWWW"), (b, "iIl")]);
    let mut inst = void_arena("lighthouse", &hub);
    for (u, n) in [(a, "WWWWWWWWWWWWWWWW"), (b, "iIl")] {
        attach(&mut inst, u, n);
    }
    start_with(&mut inst, &[(a, 0), (b, 1)]);
    let m = crate::lang::messages(&inst).unwrap();
    assert_eq!(game(&inst).teams.len(), 8);
    let full = framed(&m, "bw-solo", 0, crate::board::playing(&m, game(&inst), a));
    assert!(full.len() > SIDEBAR_LINES, "blank lines have to go");
    let shown: Vec<String> = fit_sidebar(&full).iter().map(marked).collect();
    println!("{}", shown.join("\n"));
    assert_eq!(shown.len(), SIDEBAR_LINES);
    assert_eq!(shown[0], "<white> ");
    assert_eq!(shown[13], "<gray>1970.01.01 <dark_gray>배드워즈");
    assert_eq!(shown[14], "<gray>meteus.ggm.kr");

    crate::board::update_arena(&mut inst);
    let boards = inst.resource::<mg::Boards>().unwrap().written(b);
    assert_eq!(boards[0], "배드워즈");
    assert_eq!(boards.len(), 1 + SIDEBAR_LINES);

    game_mut(&mut inst).players.get_mut(&a).unwrap().final_kills = 11;
    let color = game(&inst).teams[0].def.color;
    let result = match_result(&inst, &m, Some(color), &[a]).render(&m, b);
    let lines = mc_text::layout::split_lines(&result);
    println!(
        "{}",
        lines.iter().map(Component::plain).collect::<Vec<_>>().join("\n")
    );
    let table: Vec<_> = lines.iter().filter(|l| l.plain().contains('|')).collect();
    assert_eq!(table.len(), 2);
    assert_eq!(
        mc_text::layout::stops(table[0], '|'),
        mc_text::layout::stops(table[1], '|')
    );
    assert!(lines.iter().all(|l| mc_text::layout::width(l) <= 320));
}

/// What the hub holds for a player to read.
fn mail(hub: &SharedHub, u: Uuid) -> String {
    let lines = hub.lock().mailbox.remove(&u).unwrap_or_default();
    lines.iter().map(|l| l.plain()).collect::<Vec<_>>().join("\n")
}

/// An arena with everything the network installs, as on the server.
fn network_arena(id: &str, hub: &Arc<SharedHub>) -> Instance {
    let mut s = services(hub);
    s.install(meteus_hub::runtime::install);
    Instance::new_with_services(
        sim_ctx(),
        &format!("bw-{id}"),
        void_template(),
        (arena(id).waiting.pos(), 0.0),
        &arena_setup_default(),
        Arc::new(s),
    )
}

#[test]
fn team_chat_obeys_mutes_blocks_and_the_chosen_channel() {
    let p: [Uuid; 4] = ids(0xD00);
    let hub = hub_with(&[(p[0], "A"), (p[1], "B"), (p[2], "C"), (p[3], "D")]);
    let duo = &content().arenas.iter().find(|x| x.max_in_team == 2).unwrap().id;
    let mut inst = network_arena(duo, &hub);
    start_with(&mut inst, &[(p[0], 0), (p[1], 0), (p[2], 1), (p[3], 1)]);
    let say = |inst: &mut Instance, u: Uuid, text: &str| {
        for u in p {
            mail(&hub, u);
        }
        let mut ev = hk::Chat {
            player: u,
            message: text.into(),
            rendered: None,
            cancelled: false,
        };
        inst.fire(&mut ev);
        assert!(ev.cancelled);
        p.map(|u| mail(&hub, u))
    };
    let heard = say(&mut inst, p[0], "안녕");
    assert!(heard[1].contains("안녕") && heard[0].contains("안녕"));
    assert!(heard[2].is_empty() && heard[3].is_empty(), "{heard:?}");
    // No five seconds between the lines of a team, but no flood either.
    assert!(say(&mut inst, p[0], "가자")[1].contains("가자"));
    let through = (0..20).filter(|_| !say(&mut inst, p[1], "ㅋ")[0].is_empty());
    assert!(through.count() < 10);

    hub.lock().social_action(p[1], "block", Some(p[0])).unwrap();
    assert!(say(&mut inst, p[0], "들려?")[1].is_empty(), "a blocked teammate");
    hub.lock().social_action(p[1], "unblock", Some(p[0])).unwrap();
    let mute = platform_db::profiles::ActivePunishment {
        id: 1,
        kind: "mute".into(),
        reason: "test".into(),
        issued_by: None,
        issued_at_ms: 0,
        expires_at_ms: None,
    };
    hub.lock().profile_mut(p[0]).unwrap().active_mute = Some(mute.clone());
    let heard = say(&mut inst, p[0], "음소거");
    assert!(
        heard[1].is_empty() && heard[0].contains("금지"),
        "a muted player talked: {heard:?}"
    );
    // The dead talk to the spectators, under the same rules.
    hub.lock().profile_mut(p[2]).unwrap().active_mute = Some(mute);
    handle_player_killed(&mut inst, p[2], None, Death::Damage);
    handle_player_killed(&mut inst, p[3], None, Death::Damage);
    assert!(say(&mut inst, p[2], "유령")[3].is_empty());
}

#[test]
fn a_shop_works_only_at_its_keeper() {
    let [a, b] = ids(0xE00);
    let hub = hub_with(&[(a, "A"), (b, "B")]);
    let mut inst = void_arena("speedway_1", &hub);
    start_with(&mut inst, &[(a, 0), (b, 1)]);
    let shop_at = arena("speedway_1").teams[0].shop.pos();
    let iron = stack(&inst, "minecraft:iron_ingot", 64);
    inst.give(a, iron);
    let had = count(&inst, a, "minecraft:iron_ingot");
    let npc = |inst: &Instance, menu| {
        let g = game(inst);
        *g.npc_menus.iter().find(|(_, m)| **m == menu).unwrap().0
    };
    let use_npc = |inst: &mut Instance, entity_id| {
        inst.fire(&mut hk::EntityInteract {
            player: a,
            entity_id,
            attack: false,
            hand: 0,
            cancelled: false,
        });
    };
    // A modified client knows the ids of the keepers from anywhere on the map.
    inst.teleport(a, [shop_at[0] + 40.0, shop_at[1], shop_at[2]], None);
    let (shop_id, upgrade_id) = (npc(&inst, MenuKind::ShopMain), npc(&inst, MenuKind::UpgradesMain));
    use_npc(&mut inst, shop_id);
    seconds(&mut inst, 1);
    use_npc(&mut inst, upgrade_id);
    inst.execute_command(a, "bw shop");
    inst.execute_command(a, "bw upgrades");
    assert_eq!(inst.menu_id(a), None);

    inst.teleport(a, shop_at, None);
    seconds(&mut inst, 1);
    use_npc(&mut inst, shop_id);
    let menu = inst.menu_id(a).unwrap();
    assert!(click(&mut inst, a, menu, 19));
    assert_eq!(count(&inst, a, "minecraft:iron_ingot"), had - 4);
    // Taken away with the menu open.
    inst.teleport(a, [shop_at[0] + 40.0, shop_at[1], shop_at[2]], None);
    assert!(click(&mut inst, a, menu, 19));
    assert_eq!(count(&inst, a, "minecraft:iron_ingot"), had - 4);
    assert_eq!(inst.menu_id(a), None);
}

#[test]
fn rejoin_is_the_networks_command_everywhere() {
    let [a, b] = ids(0xF00);
    let hub = hub_with(&[(a, "A"), (b, "B")]);
    let mut inst = network_arena("speedway_1", &hub);
    attach(&mut inst, a, "A");
    let now = meteus_hub::runtime::now_ms();
    let mut held = hub.lock();
    held.router.register_instance(meteus_hub::routing::InstanceMeta {
        id: "bw-other".into(),
        role: meteus_hub::routing::InstanceRole::Bedwars,
        soft_cap: 99,
        hard_cap: 99,
        state: meteus_hub::routing::InstanceState::Open,
        online: 0,
        mspt_ms: 0.0,
        last_heartbeat_ms: now,
    });
    held.router.set_rejoin(a, "bw-other", "배드워즈", 60_000, now);
    drop(held);
    inst.execute_command(a, "rejoin");
    // The seat is taken only when the player is sent there.
    assert_eq!(hub.lock().router.rejoin_target(a), None);
}

#[test]
fn quick_buy_is_arranged_with_shift_clicks_and_kept() {
    let [a, b] = ids(0x1100);
    let hub = hub_with(&[(a, "A"), (b, "B")]);
    let mut inst = void_arena("speedway_1", &hub);
    start_with(&mut inst, &[(a, 0), (b, 1)]);
    let shop_at = arena("speedway_1").teams[0].shop.pos();
    inst.teleport(a, shop_at, None);
    let gold = stack(&inst, "minecraft:gold_ingot", 64);
    inst.give(a, gold);
    let had = count(&inst, a, "minecraft:gold_ingot");
    let shift = |inst: &mut Instance, slot: usize| {
        let mut ev = hk::InventoryClick {
            player: a,
            container: inst.menu_id(a).unwrap(),
            slot: slot as i16,
            button: 0,
            click: ClickType::QuickMove,
            cancelled: false,
        };
        inst.fire(&mut ev);
        assert!(ev.cancelled);
    };
    let layout = |inst: &Instance| game(inst).players[&a].quick_buy.clone();
    let tools = content()
        .shop
        .categories
        .iter()
        .position(|c| c.id == "tools-category")
        .unwrap();
    let axe = content().shop.categories[tools]
        .items
        .iter()
        .find(|i| i.id == "axe")
        .unwrap();
    // Out of the page, then from the category into the first slot. Neither costs anything.
    shop::open_shop_menu(&mut inst, a, None);
    shift(&mut inst, 19);
    assert_eq!(layout(&inst)[0], None);
    shop::open_shop_menu(&mut inst, a, Some(tools));
    shift(&mut inst, axe.slot);
    let menu = inst.menu_id(a).unwrap();
    click(&mut inst, a, menu, 19);
    let mine = layout(&inst);
    assert_eq!(mine[0].as_ref(), Some(&axe.path));
    assert_eq!(mine.iter().flatten().filter(|p| **p == axe.path).count(), 1);
    assert_eq!(count(&inst, a, "minecraft:gold_ingot"), had);
    assert_eq!(game(&inst).players[&a].axe_tier, 0);

    // The next match starts with it, and only for that player.
    let saved = hub.lock().profile(a).unwrap().settings.to_json();
    let settings = platform_db::profiles::PlayerSettings::from_json(&saved);
    hub.lock().profile_mut(a).unwrap().settings = settings;
    let mut next = void_arena("speedway_1", &hub);
    attach(&mut next, a, "A");
    attach(&mut next, b, "B");
    assert_eq!(layout(&next), mine);
    assert_ne!(game(&next).players[&b].quick_buy, mine);
}

#[test]
fn purchases_take_the_slot_of_what_they_replace() {
    let [a, b] = ids(0x1200);
    let hub = hub_with(&[(a, "A"), (b, "B")]);
    let mut inst = void_arena("speedway_1", &hub);
    start_with(&mut inst, &[(a, 0), (b, 1)]);
    let (iron, gold) = (
        stack(&inst, "minecraft:iron_ingot", 64),
        stack(&inst, "minecraft:gold_ingot", 64),
    );
    inst.inventory_mut(a).unwrap().items.swap(0, 5);
    inst.give(a, iron);
    inst.give(a, gold);
    assert!(shop::buy_by_path(
        &mut inst,
        a,
        "melee-category.category-content.iron-sword"
    ));
    let held = |inst: &Instance, slot: usize| {
        let item = inst.inventory(a).unwrap().items[slot].item;
        inst.item_table().info(item).name.clone()
    };
    assert_eq!(held(&inst, 5), "minecraft:iron_sword");
    let pick = "tools-category.category-content.pickaxe";
    assert!(shop::buy_by_path(&mut inst, a, pick));
    let at = (0..36).find(|&i| held(&inst, i).ends_with("_pickaxe")).unwrap();
    inst.inventory_mut(a).unwrap().items.swap(at, 7);
    assert!(shop::buy_by_path(&mut inst, a, pick));
    assert!(held(&inst, 7).ends_with("_pickaxe"));
}

#[test]
fn the_heal_pool_heals_at_the_pace_of_regeneration() {
    let [a, b] = ids(0x1300);
    let mut inst = void_arena("speedway_1", &hub_with(&[(a, "A"), (b, "B")]));
    start_with(&mut inst, &[(a, 0), (b, 1)]);
    let home = arena("speedway_1").teams[0].spawn.pos();
    game_mut(&mut inst).teams[0].heal_pool = true;
    inst.teleport(a, home, None);
    inst.set_food(a, 1, 0.0);
    inst.set_health(a, 5.0);
    for _ in 0..10 {
        inst.teleport(a, home, None);
        seconds(&mut inst, 1);
    }
    let healed = inst.health(a).unwrap() - 5.0;
    assert!((3.0..=5.0).contains(&healed), "{healed} in ten seconds");
}

#[test]
fn a_team_that_did_not_come_back_leaves_no_reward_and_no_check_mark() {
    let [a, b, c] = ids(0x1400);
    let hub = hub_with(&[(a, "A"), (b, "B"), (c, "C")]);
    let solo = &content()
        .arenas
        .iter()
        .find(|x| x.max_in_team == 1 && x.teams.len() > 2)
        .unwrap()
        .id;
    let mut inst = void_arena(solo, &hub);
    start_with(&mut inst, &[(a, 0), (b, 1), (c, 2)]);
    detach(&mut inst, b);
    game_mut(&mut inst).rejoined_wait.insert(b, (1, 0));
    seconds(&mut inst, 2);
    assert!(game(&inst).teams[1].eliminated);
    let coins = hub.lock().profile(a).unwrap().coins;
    let bed = game(&inst).teams[1].def.bed;
    destroy_bed_at(&mut inst, Some(a), 1, bed);
    assert_eq!(game(&inst).players[&a].beds_broken, 0);
    assert_eq!(hub.lock().profile(a).unwrap().coins, coins);
    let messages = hub.lock().messages.clone();
    let board = board::playing(&messages, game(&inst), a);
    let text: String = board.iter().map(|l| l.plain()).collect();
    assert_eq!(text.matches('✔').count(), 2, "{text}");
}

#[test]
fn winners_who_jump_off_land_at_home_again() {
    let [a, b] = ids(0x1500);
    let mut inst = void_arena("speedway_1", &hub_with(&[(a, "A"), (b, "B")]));
    start_with(&mut inst, &[(a, 0), (b, 1)]);
    detach(&mut inst, b);
    assert_eq!(game(&inst).state, BwMatchState::Ending);
    inst.teleport(a, [0.0, 50.0, 0.0], None);
    fall_into_void(&mut inst, a);
    assert_eq!(inst.position(a), Some(arena("speedway_1").teams[0].spawn.pos()));
}

#[test]
fn play_again_leads_to_another_arena_once_the_match_is_over() {
    let [a, b, c] = ids(0x1600);
    let hub = hub_with(&[(a, "A"), (b, "B"), (c, "C")]);
    let mut inst = void_arena("speedway_1", &hub);
    start_with(&mut inst, &[(a, 0), (b, 1)]);
    let heard = |inst: &mut Instance| {
        inst.execute_command(a, "again");
        lobby::expected(a)
    };
    let _open = real_arena("Yue_1", &hub);
    assert_eq!(heard(&mut inst), None, "still playing");
    detach(&mut inst, b);
    assert_eq!(game(&inst).state, BwMatchState::Ending);
    let tool = |slot: usize| {
        let inv = inst.inventory(a).unwrap();
        mg::item_action(&inv.items[slot]).map(str::to_owned)
    };
    assert_eq!(
        (tool(4).as_deref(), tool(8).as_deref()),
        (Some("again"), Some("leave"))
    );
    inst.inventory_mut(a).unwrap().selected = 4;
    inst.fire(&mut hk::Interact {
        player: a,
        action: hk::InteractAction::RightClickAir,
        pos: None,
        face: 0,
        hand: 0,
        cancelled: false,
    });
    let target = lobby::expected(a).expect("on the way");
    assert_ne!(target, inst.name());
}

/// Right click with the held item, as a client sends it.
fn use_item(inst: &mut Instance, u: Uuid, yaw: f32, pitch: f32) {
    let pk = mc_proto::packets::inventory::UseItem {
        hand: 0,
        sequence: 1,
        yaw,
        pitch,
    };
    let body = mc_proto::packets::encode_to_vec(&pk, mc_proto::ProtocolVersion::LATEST).unwrap();
    inst.push_input(InMsg::Packet { player: u, body });
    inst.drain();
}

#[test]
fn ice_from_the_shop_freezes_enemies_only_and_the_trap_does_too() {
    let [a, b, c] = ids(0xC20);
    let hub = hub_with(&[(a, "A"), (b, "B"), (c, "C")]);
    let mut inst = real_arena("speedway2", &hub);
    start_with(&mut inst, &[(a, 0), (b, 1), (c, 0)]);
    for (item, n) in [("minecraft:gold_ingot", 2), ("minecraft:iron_ingot", 8)] {
        let s = stack(&inst, item, n);
        inst.give(a, s);
    }
    assert!(shop::buy_by_path(
        &mut inst,
        a,
        "utility-category.category-content.ice-ball"
    ));
    assert!(shop::buy_by_path(
        &mut inst,
        a,
        "blocks-category.category-content.brittle-ice"
    ));
    assert_eq!(count(&inst, a, "minecraft:ice_ball"), 4);
    assert_eq!(count(&inst, a, "minecraft:brittle_ice"), 16);
    assert_eq!(count(&inst, a, "minecraft:gold_ingot"), 0);
    assert_eq!(count(&inst, a, "minecraft:iron_ingot"), 0);
    let rules = inst.frost_rules();
    assert!(rules.keep_cracking && !rules.leather_protects, "{rules:?}");

    let inv = inst.inventory_mut(a).unwrap();
    let k = inv.items.iter().position(|s| s.count == 4).unwrap();
    inv.items.swap(0, k);
    inv.selected = 0;
    // The bought stack says what it is on clients that show a snowball.
    assert!(inv.items[0].get(CompKind::ItemName).is_some() && inv.items[0].get(CompKind::Lore).is_some());
    let mid = arena("speedway2").waiting;
    let at = [mid.x.floor() + 0.5, 170.0, mid.z.floor() + 0.5];
    for (target, frozen) in [(c, false), (b, true)] {
        for u in [a, b, c] {
            inst.set_allow_flight(u, true);
            inst.teleport(u, [at[0] + 40.0, at[1], at[2]], None);
        }
        inst.teleport(a, at, Some((0.0, 0.0)));
        inst.teleport(target, [at[0], at[1], at[2] + 4.0], None);
        inst.set_health(target, 20.0);
        use_item(&mut inst, a, 0.0, 0.0);
        let left = count(&inst, a, "minecraft:ice_ball");
        // The cooldown keeps a second one in the hand.
        use_item(&mut inst, a, 0.0, 0.0);
        assert_eq!(count(&inst, a, "minecraft:ice_ball"), left);
        for _ in 0..12 {
            inst.tick();
        }
        assert_eq!(inst.has_effect(target, "minecraft:freezing"), frozen);
        assert_eq!(inst.health(target).unwrap() < 20.0, frozen);
    }
    assert_eq!(count(&inst, a, "minecraft:ice_ball"), 2);

    // Brittle ice counts as a placed block: anyone may break it again.
    let pos = BlockPos::new(at[0] as i32 + 20, 95, at[2] as i32);
    assert!(place(&mut inst, a, pos, "minecraft:brittle_ice"));
    assert!(dig(&mut inst, b, pos));

    // The trap freezes the intruder in the leather everyone wears.
    let diamond = stack(&inst, "minecraft:diamond", 10);
    inst.give(a, diamond);
    inst.clear_player_effects(b);
    assert!(upgrades::buy_trap(&mut inst, a, "base-trap-5"));
    let home = arena("speedway2").teams[0].spawn;
    inst.teleport(b, home.pos(), None);
    inst.set_allow_flight(b, true);
    upgrades::tick_upgrades_second(&mut inst);
    assert!(inst.has_effect(b, "minecraft:freezing"));
    assert!(!inst.has_effect(a, "minecraft:freezing"));
    for _ in 0..30 {
        inst.tick();
    }
    assert!(inst.frozen_ticks(b) > 0);
}
