use super::*;
use crate::menus::{self, Page};
use crate::network::context;
use crate::test_support::{attach, spawn_instance};
use mc_data::blocks::BlockState;
use meteus_runtime::Runnable;
use meteus_sim::item::ItemStack;

/// The countdown of a duel and the moment both still wait after it.
const DUEL_START: usize = 60 + 10;

pub(crate) fn arena() -> Instance {
    spawn_instance("pvp_ffa", crate::setup_ffa(), (HALL_SPAWN.pos(), 0.0))
}

fn with<R>(inst: &mut Instance, f: impl FnOnce(&mut Instance, &mut PvpArenaState) -> R) -> R {
    inst.resource_scope(f).unwrap()
}

fn state(inst: &Instance) -> &PvpArenaState {
    inst.resource::<PvpArenaState>().unwrap()
}

fn start(inst: &mut Instance, a: Uuid, b: Uuid, kit: &str, wins: i32) -> Option<usize> {
    with(inst, |inst, st| {
        let settings = DuelSettings::from_kit(st.registry.get(kit).unwrap(), wins);
        let id = st.start_fight(inst, a, b, settings, false).unwrap();
        st.fights[&id].cell_index
    })
}

fn ticks(inst: &mut Instance, n: usize) {
    for _ in 0..n {
        inst.tick();
    }
}

fn hit(inst: &mut Instance, attacker: Uuid, victim: Uuid) {
    let mut ev = hk::PlayerAttack {
        attacker,
        victim,
        cancelled: false,
    };
    inst.fire(&mut ev);
    assert!(ev.cancelled, "a hit between fights does nothing by itself");
}

fn right_click(inst: &mut Instance, p: Uuid, slot: usize) {
    inst.inventory_mut(p).unwrap().selected = slot;
    let mut ev = hk::Interact {
        player: p,
        action: hk::InteractAction::RightClickAir,
        pos: None,
        face: 1,
        hand: 0,
        cancelled: false,
    };
    inst.fire(&mut ev);
    assert!(ev.cancelled);
}

fn names(inst: &Instance, p: Uuid) -> Vec<(usize, String)> {
    let inv = inst.inventory(p).unwrap();
    inv.items
        .iter()
        .enumerate()
        .filter(|(_, s)| !s.is_empty())
        .map(|(i, s)| {
            let name = &inst.item_table().info(s.item).name;
            (i, name.trim_start_matches("minecraft:").to_owned())
        })
        .collect()
}

fn holds_hotbar(inst: &Instance, p: Uuid) -> bool {
    let want = [
        (0, "iron_sword"),
        (1, "ender_eye"),
        (4, "chest"),
        (8, "nether_star"),
    ];
    names(inst, p) == want.map(|(i, n)| (i, n.to_owned()))
}

fn flat(a: SpawnLoc, b: SpawnLoc) -> f64 {
    (a.x - b.x).hypot(a.z - b.z)
}

/// `MatchSpawnsTest.facingPairsLookAtEachOtherAndLeaveTheCenter`
#[test]
fn facing_pairs_look_at_each_other_and_leave_the_center() {
    let center = |x, z| SpawnLoc {
        x,
        y: 70.0,
        z,
        yaw: 0.0,
    };
    let [a, b] = MatchSpawns::facing_pair(0.5, 70.0, 0.5, 0, 1.0);
    assert!(flat(a, center(0.5, 0.5)) >= 6.0, "never closer than 6");
    assert!(MatchSpawns::looks_toward(a, b) && MatchSpawns::looks_toward(b, a));
    assert!(flat(a, b) > 10.0);
    let mut spots = HashSet::new();
    for slot in 0..PAIR_SLOTS {
        let [a, b] = MatchSpawns::facing_pair(10.0, 70.0, -4.0, slot, 18.0);
        assert!(MatchSpawns::looks_toward(a, b) && MatchSpawns::looks_toward(b, a));
        assert!(flat(a, center(10.0, -4.0)) >= 18.0 - 0.01);
        assert!(flat(a, b) > 30.0);
        for s in [a, b] {
            let key = ((s.x * 10.0).round() as i32, (s.z * 10.0).round() as i32);
            assert!(spots.insert(key), "slot {slot} reuses {key:?}");
        }
    }
}

/// `MatchSpawnsTest.ffaClusterStaysOnTheCenter`
#[test]
fn arrivals_gather_around_the_middle_and_look_at_it() {
    let center = SpawnLoc {
        x: 0.5,
        y: 66.0,
        z: -116.5,
        yaw: 90.0,
    };
    let first = MatchSpawns::ffa_cluster(center, 0);
    assert_eq!((first.pos(), first.yaw), (center.pos(), 0.0));
    for i in 1..=24 {
        let spot = MatchSpawns::ffa_cluster(center, i);
        let away = flat(spot, center);
        assert!(away > 0.2 && away <= FFA_CLUSTER_RADIUS + 1.0e-9, "{i}: {away}");
        assert!(MatchSpawns::looks_toward(spot, center), "{i}");
    }
}

/// `MatchSpawnsTest.cellAndTeamSpawnsFaceEachOther`
#[test]
fn cell_and_team_spawns_face_each_other_inside_the_field() {
    let registry = KitRegistry::new();
    let mut kit = registry.get("UHC").unwrap().clone();
    kit.isolation_radius = 20;
    kit.floor_y = 64;
    let cell = Cell::new(0, 100, 200, &kit);
    let faces = |a, b| MatchSpawns::looks_toward(a, b) && MatchSpawns::looks_toward(b, a);
    assert!(faces(cell.spawn1, cell.spawn2));
    let [red, blue] = [0, 1].map(|side| team_spawn(&cell, side, 0, 1, false));
    assert!(faces(red, blue));
    assert!(red.z < 200.5 && blue.z > 200.5);
    assert!(faces(
        team_spawn(&cell, 0, 3, 5, false),
        team_spawn(&cell, 1, 2, 5, false)
    ));
    for sumo in [false, true] {
        let mut taken = HashSet::new();
        for (side, slot) in (0..2).flat_map(|side| (0..16).map(move |slot| (side, slot))) {
            let s = team_spawn(&cell, side, slot, 16, sumo);
            assert!((s.x - 100.5).hypot(s.z - 200.5) <= 18.0 + 1.0e-9);
            assert!(taken.insert(((s.x * 100.0) as i64, (s.z * 100.0) as i64)));
        }
    }
}

/// `CombatAndDuelTest.testUnderwaterCellGeometryAndKitConfig`, `testCellCirclePlanHasNoDuplicateBlocks`
#[test]
fn cells_are_closed_boxes_of_water_or_grass() {
    let registry = KitRegistry::new();
    let plan = |cell: &Cell| {
        let mut blocks = HashMap::new();
        cell.plan(|pos, name| {
            assert!(blocks.insert(pos, name).is_none(), "{pos:?} twice");
        });
        blocks
    };
    let count =
        |blocks: &HashMap<BlockPos, &str>, name: &str| blocks.values().filter(|n| **n == name).count();

    let tank = Cell::new(0, 2048, 2048, registry.get("UNDERWATER").unwrap());
    let blocks = plan(&tank);
    assert_eq!(blocks.len(), 52 * 52 * 52);
    assert_eq!(count(&blocks, "minecraft:water"), 125_000);
    assert_eq!(count(&blocks, "minecraft:barrier"), 15_608);
    assert_eq!(tank.spawn1.pos(), [2048.0, 35.0, 2036.0]);
    assert_eq!(tank.spawn2.pos(), [2048.0, 35.0, 2060.0]);
    assert!(tank.contains_block(BlockPos::new(2023, 11, 2072)));
    for out in [
        [2022, 11, 2048],
        [2073, 11, 2048],
        [2048, 10, 2048],
        [2048, 61, 2048],
    ] {
        assert!(!tank.contains_block(BlockPos::new(out[0], out[1], out[2])));
    }

    let mut round = registry.get("SWORD").unwrap().clone();
    round.arena_shape = ArenaShape::Circle;
    round.isolation_radius = 13;
    let cell = Cell::new(1, 0, 0, &round);
    let blocks = plan(&cell);
    let grass = count(&blocks, "minecraft:grass_block");
    assert_eq!(count(&blocks, "minecraft:dirt"), 3 * grass);
    // Whoever walks away from the middle meets a wall before the edge.
    for degrees in 0..360 {
        let (sin, cos) = f64::from(degrees).to_radians().sin_cos();
        let mut at = 0.0;
        loop {
            let (x, z) = ((0.5 + cos * at).floor() as i32, (0.5 + sin * at).floor() as i32);
            if blocks.get(&BlockPos::new(x, 2, z)) == Some(&"minecraft:barrier") {
                break;
            }
            assert_eq!(
                blocks.get(&BlockPos::new(x, 1, z)),
                Some(&"minecraft:grass_block"),
                "a gap at {degrees} degrees"
            );
            at += 0.05;
        }
    }
}

#[test]
fn the_hall_is_a_grass_field_with_a_sumo_ring_beside_it() {
    let inst = arena();
    let block = |x, y, z| {
        let state = inst.block(BlockPos::new(x, y, z));
        inst.block_table()
            .block_of(state)
            .name
            .trim_start_matches("minecraft:")
            .to_owned()
    };
    for (pos, want) in [
        ([0, 1, 0], "grass_block"),
        ([75, 1, -75], "grass_block"),
        ([0, 0, 0], "dirt"),
        ([0, -63, 0], "dirt"),
        ([0, -64, 0], "bedrock"),
        ([0, 2, 0], "air"),
        ([76, 2, 0], "barrier"),
        ([-78, 149, 78], "barrier"),
        ([79, 2, 0], "air"),
        ([0, 150, 0], "barrier"),
        ([500, 1, 0], "smooth_quartz"),
        ([513, 1, 0], "smooth_quartz"),
        ([514, 1, 0], "air"),
        ([500, 0, 13], "smooth_stone"),
        ([500, -1, 0], "smooth_stone"),
        ([500, -2, 0], "air"),
    ] {
        assert_eq!(block(pos[0], pos[1], pos[2]), want, "{pos:?}");
    }
    let spawn = HALL_SPAWN.pos();
    assert_eq!(spawn, [0.5, 2.0, 0.5]);
}

/// Between fights players hold the hotbar; the kit comes with the fight.
#[test]
fn waiting_players_hold_a_locked_hotbar_that_opens_the_menus() {
    let mut inst = arena();
    let p = attach(&mut inst, "HallUser");
    assert!(holds_hotbar(&inst, p), "{:?}", names(&inst, p));
    assert_eq!(inst.game_mode(p), Some(0));
    assert!(!inst.allow_flight(p));

    right_click(&mut inst, p, 0);
    assert!(
        menus::current_page(&inst, p).is_none(),
        "the click that led into the hall opens nothing"
    );
    ticks(&mut inst, 20);
    right_click(&mut inst, p, 0);
    assert!(matches!(menus::current_page(&inst, p), Some(Page::Kits(0))));
    for (slot, page) in [(4, "edit"), (8, "stats")] {
        ticks(&mut inst, 5);
        right_click(&mut inst, p, slot);
        let open = menus::current_page(&inst, p);
        let ok = match page {
            "edit" => matches!(open, Some(Page::Customize(0))),
            _ => matches!(open, Some(Page::Stats(q)) if q == p),
        };
        assert!(ok, "slot {slot}: {open:?}");
    }
    menus::close(&mut inst, p);

    let sword = inst.inventory(p).unwrap().items[0].clone();
    let mut drop = hk::ItemDrop {
        player: p,
        stack: sword.clone(),
        cancelled: false,
    };
    inst.fire(&mut drop);
    assert!(drop.cancelled);
    let mut click = hk::InventoryClick {
        player: p,
        container: 0,
        slot: 36,
        button: 0,
        click: mc_proto::packets::inventory::ClickType::Pickup,
        cancelled: false,
    };
    inst.fire(&mut click);
    assert!(click.cancelled);
    // Swapping hands is put right.
    let inv = inst.inventory_mut(p).unwrap();
    inv.items[0] = ItemStack::EMPTY;
    inv.items[meteus_sim::menu::OFFHAND] = sword;
    ticks(&mut inst, 8);
    assert!(holds_hotbar(&inst, p));

    assert!(with(&mut inst, |inst, st| st.select_kit(inst, p, "AXE")));
    assert!(holds_hotbar(&inst, p), "choosing a kit does not hand it out");
    assert_eq!(state(&inst).active_kit(p).id, "AXE");
}

#[test]
fn players_who_leave_the_field_are_brought_back() {
    let mut inst = arena();
    let p = attach(&mut inst, "Strayer");
    let w = attach(&mut inst, "Watcher");
    with(&mut inst, |inst, st| assert!(st.set_spectator(inst, w, true)));
    for (pos, back) in [
        ([100.0, 5.0, 0.0], false),
        ([107.0, 5.0, 0.0], true),
        ([0.0, 5.0, -110.0], true),
        ([0.0, -23.0, 0.0], false),
        ([0.0, -24.5, 0.0], true),
    ] {
        inst.teleport(p, pos, None);
        inst.tick();
        let now = inst.position(p).unwrap();
        assert_eq!(now == HALL_SPAWN.pos(), back, "{pos:?} -> {now:?}");
    }
    inst.teleport(w, [2050.0, 5.0, 2050.0], None);
    inst.tick();
    assert!(state(&inst).spectators.contains(&w), "watchers fly to the cells");
    inst.teleport(w, [0.0, -30.0, 0.0], None);
    inst.tick();
    assert!(state(&inst).spectators.is_empty());
    assert_eq!(inst.position(w), Some(HALL_SPAWN.pos()));
}

/// `CombatAndDuelTest.testPracticeMutualHitStartsFight`
#[test]
fn two_who_hit_each_other_fight_where_they_stand() {
    let mut inst = arena();
    let [a, b, c] = ["PracA", "PracB", "PracC"].map(|n| attach(&mut inst, n));
    let (at_a, at_b) = ([20.0, 2.0, 5.0], [22.0, 2.0, 5.0]);
    inst.teleport(a, at_a, None);
    inst.teleport(b, at_b, None);
    hit(&mut inst, a, b);
    hit(&mut inst, a, b);
    assert!(state(&inst).fights.is_empty(), "one-sided hits start nothing");
    ticks(&mut inst, 15 * 20 + 1);
    hit(&mut inst, b, a);
    assert!(state(&inst).fights.is_empty(), "answered too late");
    hit(&mut inst, a, b);
    let f = state(&inst).fight(a).unwrap().clone();
    assert!(f.practice && f.has(b));
    assert_eq!((f.state, f.settings.target_wins), (FightState::Countdown, 1));
    assert_eq!((f.cell_index, f.spawn_slot), (None, None));
    assert_eq!((inst.position(a), inst.position(b)), (Some(at_a), Some(at_b)));
    assert!(!state(&inst).frozen(a) && !state(&inst).frozen(b));
    assert!(names(&inst, a).contains(&(0, "diamond_sword".into())), "the kit");
    assert!(inst.can_see(a, b) && inst.can_see(b, a));
    assert!(!inst.can_see(a, c) && inst.can_see(c, a));

    ticks(&mut inst, 59);
    assert!(inst.combat_scope(a).is_none());
    ticks(&mut inst, 1);
    assert!(inst.combat_scope(a).is_some(), "no grace in a practice fight");
    with(&mut inst, |inst, st| {
        assert_eq!(st.end_round_or_match(inst, b), Some(a));
    });
    assert!(!holds_hotbar(&inst, a), "the result shows first");
    ticks(&mut inst, RESULT_TICKS as usize);
    assert!(holds_hotbar(&inst, a));
    assert_eq!(inst.position(a), Some(at_a), "the winner stays");
    assert_eq!(
        inst.position(b),
        Some(HALL_SPAWN.pos()),
        "the loser is on the way out"
    );
}

#[test]
fn practice_hits_need_the_same_kit() {
    let mut inst = arena();
    let [a, b] = ["KitA", "KitB"].map(|n| attach(&mut inst, n));
    hit(&mut inst, a, b);
    assert!(with(&mut inst, |inst, st| st.select_kit(inst, b, "AXE")));
    hit(&mut inst, b, a);
    assert!(state(&inst).practice_hits.is_empty(), "nothing is remembered");
    assert!(with(&mut inst, |inst, st| st.select_kit(inst, b, "SWORD")));
    hit(&mut inst, b, a);
    assert!(state(&inst).fights.is_empty());
}

#[test]
fn a_hit_answers_a_duel_request() {
    let mut inst = arena();
    let [a, b] = ["AskA", "AskB"].map(|n| attach(&mut inst, n));
    let ctx = context(&inst);
    let settings = {
        let game = ctx.game.lock();
        DuelSettings::from_kit(game.kits.get("AXE").unwrap(), 3)
    };
    {
        let mut hub = ctx.hub.lock();
        let mut game = ctx.game.lock();
        game.duel_request(&mut hub, a, b, settings.clone()).unwrap();
        assert!(
            game.duel_request(&mut hub, a, Uuid::new_v4(), settings.clone())
                .is_err()
        );
    }
    hit(&mut inst, b, a);
    assert!(!ctx.game.lock().reserved(b), "another kit is chosen");
    with(&mut inst, |inst, st| assert!(st.select_kit(inst, b, "AXE")));
    hit(&mut inst, b, a);
    inst.tick();
    let f = state(&inst).fight(a).expect("the duel starts");
    assert_eq!((f.practice, f.settings.target_wins), (false, 3));
}

/// Duels of the kits without a cell: the hall's floor, held until the grace is over.
#[test]
fn duels_start_apart_on_the_hall_floor_after_a_moment_of_grace() {
    let mut inst = arena();
    let [a, b, c, d] = ["OpenA", "OpenB", "OpenC", "OpenD"].map(|n| attach(&mut inst, n));
    assert_eq!(start(&mut inst, a, b, "MACE", 1), None);
    assert_eq!(start(&mut inst, c, d, "SWORD", 1), None);
    let spots = [a, b, c, d].map(|p| inst.position(p).unwrap());
    for [x, y, z] in spots {
        assert_eq!(y, 2.0);
        assert!(((x - 0.5).hypot(z - 0.5) - 33.75).abs() < 1.0e-9);
    }
    assert!(!inst.can_see(a, c) && !inst.can_see(c, a));
    ticks(&mut inst, DUEL_START - 1);
    assert!(state(&inst).frozen(a) && inst.combat_scope(a).is_none());
    ticks(&mut inst, 1);
    assert!(!state(&inst).frozen(a) && inst.combat_scope(a).is_some());
}

#[test]
fn sumo_is_lost_by_leaving_the_ring() {
    let mut inst = arena();
    let [a, b] = ["RingA", "RingB"].map(|n| attach(&mut inst, n));
    assert_eq!(start(&mut inst, a, b, "SUMO", 3), None);
    assert_eq!(inst.position(a), Some([500.5, 2.0, -4.5]));
    assert_eq!(inst.position(b), Some([500.5, 2.0, 4.5]));
    let wins = |inst: &Instance| {
        let f = state(inst).fight(a).unwrap();
        (f.p1_wins, f.p2_wins)
    };
    for (pos, out) in [
        ([513.4, 2.0, 0.5], false),
        ([500.5, -2.5, 0.5], false),
        ([513.6, 2.0, 0.5], true),
        ([500.5, -3.5, 0.5], true),
    ] {
        ticks(&mut inst, 20 + DUEL_START);
        let before = wins(&inst);
        inst.teleport(b, pos, None);
        inst.tick();
        assert_eq!(wins(&inst).0 - before.0, i32::from(out), "{pos:?}");
    }
}

/// `CombatAndDuelTest.testFightLeavePenalty`
#[test]
fn leaving_is_a_dodge_a_defeat_or_nothing() {
    use LeavePenalty::{Abort, Dodge, Forfeit};
    for (counts, ranked, fought, want) in [
        (true, true, false, Dodge),
        (true, false, false, Abort),
        (false, false, false, Abort),
        (false, true, true, Forfeit),
        (true, false, true, Forfeit),
        (false, false, true, Abort),
    ] {
        assert_eq!(leave_penalty(counts, ranked, fought), want);
    }
}

#[test]
fn a_cancelled_duel_returns_the_other_to_their_place() {
    let mut inst = arena();
    let [a, b] = ["HomeA", "HomeB"].map(|n| attach(&mut inst, n));
    let home = [12.5, 2.0, -7.5];
    inst.teleport(a, home, None);
    start(&mut inst, a, b, "UHC", 1);
    assert!(inst.position(a).unwrap()[0] > 1000.0);
    ticks(&mut inst, 30);
    with(&mut inst, |inst, st| assert_eq!(st.resolve(inst, b, true), None));
    ticks(&mut inst, 1);
    assert_eq!(inst.position(a), Some(home));
    assert!(holds_hotbar(&inst, a));
    assert!(context(&inst).game.lock().history.is_empty());
}

/// Water spreads from a bucket in a UHC cell, and the round end takes back everything the
/// round changed, including fluid and fire no player placed.
#[test]
fn uhc_cell_fluids_flow_and_every_change_is_rolled_back() {
    let mut inst = arena();
    let a = attach(&mut inst, "FlowA");
    let b = attach(&mut inst, "FlowB");
    let ci = start(&mut inst, a, b, "UHC", 2).unwrap();
    ticks(&mut inst, DUEL_START);
    let (cx, y, cz) = {
        let c = &state(&inst).cells[ci];
        (c.center_x, c.floor_y + 1, c.center_z)
    };
    let block = |inst: &Instance, name: &str| inst.block_table().state(name, &[]).unwrap();
    let (water, planks, fire) = (
        block(&inst, "minecraft:water"),
        block(&inst, "minecraft:oak_planks"),
        block(&inst, "minecraft:fire"),
    );
    let grass = block(&inst, "minecraft:grass_block");
    let at = |x: i32, z: i32| BlockPos::new(cx + x, y, cz + z);
    inst.place(at(0, 0), water);
    inst.place(at(20, 0), planks);
    inst.place(at(21, 0), fire);
    inst.place(BlockPos::new(cx + 30, y - 1, cz), BlockState::AIR);
    ticks(&mut inst, 12);
    assert_ne!(
        inst.block(at(1, 0)),
        BlockState::AIR,
        "the water spreads to the neighbour"
    );
    with(&mut inst, |inst, st| st.end_round_or_match(inst, b));
    for pos in [at(0, 0), at(1, 0), at(20, 0), at(21, 0)] {
        assert_eq!(inst.block(pos), BlockState::AIR, "{pos:?}");
    }
    assert_eq!(inst.block(BlockPos::new(cx + 30, y - 1, cz)), grass);
    ticks(&mut inst, 30);
    assert_eq!(
        inst.block(at(1, 0)),
        BlockState::AIR,
        "no pending fluid tick brings the water back"
    );
    assert_eq!(state(&inst).fight(a).unwrap().state, FightState::Countdown);
}

/// The first match of a kit with a cell finds one that is already there.
#[test]
fn cells_are_built_before_anybody_comes_and_used_again() {
    let mut inst = arena();
    let kits = |inst: &Instance| -> Vec<String> {
        let cells = &state(inst).cells;
        cells.iter().filter_map(|c| c.owner_kit.clone()).collect()
    };
    let ready = kits(&inst);
    assert_eq!(ready, ["UHC", "VANILLA", "CREEPER", "UNDERWATER"]);
    let [a, b, c, d] = ["CellA", "CellB", "CellC", "CellD"].map(|n| attach(&mut inst, n));
    assert_eq!(start(&mut inst, a, b, "UHC", 1), Some(0));
    assert_eq!(
        start(&mut inst, c, d, "UHC", 1),
        Some(4),
        "one more when it is needed"
    );
    let c = &state(&inst).cells[1];
    assert_eq!([c.center_x, c.center_z], [4048, 2048]);
}

#[test]
fn broken_blocks_leave_no_items() {
    let mut inst = arena();
    let [a, b] = ["MineA", "MineB"].map(|n| attach(&mut inst, n));
    let ci = start(&mut inst, a, b, "UHC", 1).unwrap();
    ticks(&mut inst, DUEL_START);
    let c = &state(&inst).cells[ci];
    let pos = BlockPos::new(c.center_x, c.floor_y, c.center_z);
    let mut ev = hk::BlockBreak {
        player: a,
        pos,
        state: inst.block(pos),
        drop_items: true,
        cancelled: false,
    };
    inst.fire(&mut ev);
    assert!(!ev.cancelled && !ev.drop_items);
}

#[test]
fn leaving_the_platform_in_the_same_tick_replays_the_round() {
    let mut inst = arena();
    let a = attach(&mut inst, "SumoA");
    let b = attach(&mut inst, "SumoB");
    start(&mut inst, a, b, "SUMO", 1);
    ticks(&mut inst, DUEL_START);
    let low = [500.5, -7.0, 0.5];
    inst.teleport(a, low, None);
    inst.teleport(b, low, None);
    inst.tick();
    let f = state(&inst).fight(a).unwrap();
    assert_eq!((f.state, f.p1_wins, f.p2_wins), (FightState::Result, 0, 0));
    assert!(inst.position(a).unwrap()[1] > low[1], "both wait on the platform");
    ticks(&mut inst, 21 + DUEL_START);
    assert_eq!(state(&inst).fight(b).unwrap().state, FightState::Fighting);
    inst.teleport(b, low, None);
    inst.tick();
    assert!(state(&inst).fights.is_empty());
}

#[test]
fn a_returning_trident_can_be_caught_during_the_round_only() {
    let mut inst = arena();
    let a = attach(&mut inst, "SpearA");
    let b = attach(&mut inst, "SpearB");
    start(&mut inst, a, b, "UNDERWATER", 1);
    let caught = |inst: &mut Instance, item: &str| {
        let id = inst.item_table().get(item).unwrap();
        let mut ev = hk::ItemPickup {
            item_entity: 0,
            player: a,
            stack: ItemStack::new(id, 1),
            cancelled: false,
        };
        inst.fire(&mut ev);
        !ev.cancelled
    };
    assert!(!caught(&mut inst, "minecraft:trident"), "countdown");
    ticks(&mut inst, DUEL_START);
    assert!(caught(&mut inst, "minecraft:trident"));
    assert!(caught(&mut inst, "minecraft:arrow"));
}

#[test]
fn spectate_by_name_goes_to_the_match_and_back() {
    let mut inst = arena();
    let a = attach(&mut inst, "WatchA");
    let b = attach(&mut inst, "WatchB");
    let w = attach(&mut inst, "Watcher");
    start(&mut inst, a, b, "SWORD", 1);
    inst.execute_command(w, "관전 Nobody");
    assert_eq!(inst.game_mode(w), Some(0));
    inst.execute_command(w, "관전 WatchA");
    assert_eq!(inst.game_mode(w), Some(2));
    assert!(inst.is_flying(w) && inst.is_invisible(w) && holds_hotbar(&inst, w));
    assert_eq!(inst.position(w), inst.position(a));
    assert!(inst.can_see(w, a) && !inst.can_see(a, w));
    inst.execute_command(w, "관전 WatchB");
    assert_eq!(inst.position(w), inst.position(b), "switching keeps watching");
    inst.execute_command(a, "관전 WatchB");
    assert!(
        !state(&inst).spectators.contains(&a),
        "a player in a match cannot leave it"
    );
    // The eye of the hotbar ends it, and starts it again.
    ticks(&mut inst, 20);
    right_click(&mut inst, w, 1);
    assert!(!state(&inst).spectators.contains(&w));
    assert_eq!(inst.game_mode(w), Some(0));
    assert!(!inst.is_flying(w) && !inst.is_invisible(w));
    ticks(&mut inst, 25);
    right_click(&mut inst, w, 1);
    assert!(state(&inst).spectators.contains(&w));
}

/// A golden head is gone at once, heals, and the next one has to wait.
#[test]
fn golden_heads_are_eaten_at_once_and_have_a_cooldown() {
    let mut inst = arena();
    let [a, b] = ["HeadA", "HeadB"].map(|n| attach(&mut inst, n));
    start(&mut inst, a, b, "UHC", 1);
    ticks(&mut inst, DUEL_START);
    let heads = |inst: &Instance| inst.inventory(a).unwrap().items[3].count;
    assert_eq!(heads(&inst), 2);
    right_click(&mut inst, a, 3);
    assert_eq!(heads(&inst), 1);
    assert!(inst.has_effect(a, "minecraft:regeneration") && inst.has_effect(a, "minecraft:absorption"));
    right_click(&mut inst, a, 3);
    assert_eq!(heads(&inst), 1);
    ticks(&mut inst, 201);
    right_click(&mut inst, a, 3);
    assert_eq!(heads(&inst), 0);
}

/// `CreeperKitListener`: 20 + 4 ticks of fuse, in the name of whoever used the egg.
#[test]
fn kit_creepers_explode_after_their_short_fuse() {
    let mut inst = arena();
    let [a, b] = ["CreepA", "CreepB"].map(|n| attach(&mut inst, n));
    let ci = start(&mut inst, a, b, "CREEPER", 1).unwrap();
    ticks(&mut inst, DUEL_START);
    let c = &state(&inst).cells[ci];
    let ground = BlockPos::new(c.center_x + 60, c.floor_y, c.center_z + 60);
    inst.inventory_mut(a).unwrap().selected = 1;
    let mut ev = hk::Interact {
        player: a,
        action: hk::InteractAction::RightClickBlock,
        pos: Some(ground),
        face: 1,
        hand: 0,
        cancelled: false,
    };
    inst.fire(&mut ev);
    assert!(ev.cancelled);
    assert_eq!(inst.inventory(a).unwrap().items[1].count, 63);
    let whole = |inst: &Instance| inst.block(ground) != BlockState::AIR;
    ticks(&mut inst, 22);
    assert!(whole(&inst), "too early");
    ticks(&mut inst, 4);
    assert!(!whole(&inst), "the creeper leaves a crater");
}

/// Later kits of the fight lists: contents that differ from a plain item table.
#[test]
fn special_kit_items_carry_their_names_and_effects() {
    use meteus_sim::item::{Comp, CompKind};
    let inst = arena();
    let table = inst.item_table();
    let registry = KitRegistry::new();
    let stack = |kit: &str, slot: usize| {
        registry.get(kit).unwrap().items[slot]
            .as_ref()
            .unwrap()
            .to_item_stack(table)
            .unwrap()
    };
    let name = |s: &ItemStack| match s.get(CompKind::CustomName) {
        Some(Comp::CustomName(c)) => c.plain(),
        _ => String::new(),
    };
    let lore = |s: &ItemStack| match s.get(CompKind::Lore) {
        Some(Comp::Lore(l)) => l.iter().map(Component::plain).collect(),
        _ => Vec::new(),
    };
    let head = stack("UHC", 3);
    assert_eq!(name(&head), "골든 헤드");
    assert_eq!(lore(&head).len(), 4);
    assert!(crate::kits::is_golden_head(&head));
    assert!(matches!(head.get(CompKind::Profile), Some(Comp::Profile(p)) if p.properties.len() == 1));
    let shulker = stack("MACE", 17);
    assert_eq!(name(&shulker), "포션 셜커 상자");
    assert_eq!(lore(&shulker), ["신속 II x14", "힘 II x13"]);
    let potion = stack("COMBO", 2);
    assert_eq!(name(&potion), "나약함의 물약");
    assert!(matches!(potion.get(CompKind::PotionContents), Some(Comp::Potion(p)) if p == "meteus:combo"));
    match stack("VANILLA", 7).get(CompKind::ChargedProjectiles) {
        Some(Comp::ChargedProjectiles(arrows)) => {
            assert_eq!(arrows.len(), 3);
            assert!(arrows.iter().all(|a| {
                matches!(a.get(CompKind::PotionContents), Some(Comp::Potion(p)) if p == "minecraft:slow_falling")
            }));
        }
        other => panic!("{other:?}"),
    }
    let boots = registry.get("CREEPER").unwrap().armor[3].clone().unwrap();
    assert_eq!(boots.item, "minecraft:chainmail_boots");
    let isolated: Vec<_> = registry
        .display_kits()
        .iter()
        .filter(|k| k.requires_isolation)
        .map(|k| k.id.clone())
        .collect();
    assert_eq!(isolated, ["UHC", "VANILLA", "CREEPER", "UNDERWATER"]);
}
