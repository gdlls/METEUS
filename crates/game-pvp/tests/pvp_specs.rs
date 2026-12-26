use game_pvp::duel::{
    BOXING_HIT_LIMIT, BattleMode, DuelSettings, FightState, MatchSpawns, PvpArenaState, SpawnLoc,
};
use game_pvp::kits::{
    DISPLAY_ORDER, KitRegistry, LayoutCodec, VANILLA_CATALOG_ALLOWED, VanillaCustomItem, VanillaCustomPreset,
};
use game_pvp::lobby::{HUB_SPAWN, PvpLobbyState, compute_launch_velocity};
use game_pvp::pot::{PotState, VOID_Y};
use game_pvp::ranked::{
    CalibrationSource, DAY_MS, DEFAULT_THRESHOLDS, DEFAULT_TOP_SHARE, Glicko2, GlickoParams, GlickoRating,
    GlickoResult, KitRating, OverallRating, QueueTicket, RankedConfig, RankedService, SeatCandidate,
    SeatTable, Tier, TierCalibrator, TierPolicy, TierStatus, normalize_kit,
};
use game_pvp::uhc::{CENTER_Z, MAX_Y, RESET_INTERVAL_TICKS, UhcState, is_within_bounds};
use game_pvp::{REGISTERED_COMMANDS, setup_ffa, setup_lobby, setup_pot, setup_uhc, subcommands_for};
use mc_types::BlockPos;
use meteus_net::SessionTx;
use meteus_runtime::Runnable;
use meteus_sim::globals::Globals;
use meteus_sim::hooks::{
    BlockPlace, EntityDamage, Interact, InteractAction, PlayerAttack, PlayerMove, Setup,
};
use meteus_sim::instance::Instance;
use meteus_sim::item::{Comp, CompKind, ItemStack};
use meteus_sim::maps::MapStore;
use meteus_sim::{CarryCore, InMsg, PlayerCarry, SimContext};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::OnceLock;
use uuid::Uuid;

/// The countdown of a duel and the moment both still wait after it.
const DUEL_START: usize = 60 + 10;

fn sim_ctx() -> &'static SimContext {
    static CTX: OnceLock<SimContext> = OnceLock::new();
    CTX.get_or_init(|| {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let sched = meteus_runtime::Scheduler::start(1, |_| {});
        sched.shutdown();
        let data = root.join("data");
        let content = root.join("content");
        SimContext {
            sched,
            globals: Globals::shared(&data).unwrap(),
            maps: MapStore::shared(&data, &content).unwrap(),
            hub: crossbeam_channel::unbounded().0,
        }
    })
}

fn spawn_test_instance(name: &str, setup: Setup, spawn: ([f64; 3], f32)) -> Instance {
    let ctx = sim_ctx();
    let tpl = ctx.maps.template("lobby2").unwrap();
    Instance::new(ctx, name, tpl, spawn, &setup)
}

fn attach(inst: &mut Instance, name: &str) -> Uuid {
    let uuid = Uuid::new_v4();
    let (tx, _rx) = SessionTx::channel(mc_proto::ProtocolVersion::LATEST);
    let core = CarryCore {
        profile: mc_proto::packets::login::GameProfile {
            id: uuid,
            name: name.into(),
            properties: Vec::new(),
        },
        version: mc_proto::ProtocolVersion::LATEST,
        client_info: meteus_net::ClientInformation::default(),
        tx,
        entity_id: sim_ctx().globals.allocate_entity_ids(1),
        perms: 0,
    };
    let mut carry = PlayerCarry::fresh(&core);
    carry.joined = true;
    inst.push_input(InMsg::Attach(Box::new(carry)));
    inst.drain();
    inst.tick();
    uuid
}

// ========================================================================= 1. Kits & Vanilla Editor

#[test]
fn kits_and_vanilla_editor_specs() {
    let reg = KitRegistry::new();
    let display = reg.display_kits();
    assert_eq!(display.len(), 15);
    let ids: Vec<&str> = display.iter().map(|k| k.id.as_str()).collect();
    assert_eq!(ids, DISPLAY_ORDER);

    // CRYSTAL migrates cleanly to VANILLA.
    assert_eq!(reg.get("CRYSTAL").unwrap().id, "VANILLA");
    assert_eq!(reg.find("바닐라").unwrap().id, "VANILLA");
    assert_eq!(reg.find("수중전").unwrap().id, "UNDERWATER");

    let uw = reg.get("UNDERWATER").unwrap();
    assert!(uw.underwater);
    assert!(uw.requires_isolation);
    assert_eq!(uw.isolation_radius, 25);

    // MACE is fought in the hall, where nothing can be built.
    let mace = reg.get("MACE").unwrap();
    assert!(!mace.requires_isolation && !mace.map_damaging);
    let items_tbl = &sim_ctx().globals.items;
    let mace_shulker = mace.items[17].as_ref().unwrap().to_item_stack(items_tbl).unwrap();
    assert_eq!(
        items_tbl.info(mace_shulker.item).name,
        "minecraft:yellow_shulker_box"
    );
    match mace_shulker.get(CompKind::Container) {
        Some(Comp::Container(c)) => assert_eq!(c.len(), 27),
        other => panic!("expected potion shulker container, got {other:?}"),
    }

    // Shulker boxes of the VANILLA kit can be placed in its cell and are gone at round end.
    let mut inst = spawn_test_instance("pvp_ffa", setup_ffa(), ([0.5, 2.0, 0.5], 0.0));
    let p1 = attach(&mut inst, "BoxOne");
    let p2 = attach(&mut inst, "BoxTwo");
    let settings = DuelSettings::from_kit(reg.get("VANILLA").unwrap(), 1);
    let fid = inst
        .resource_scope(|inst, st: &mut PvpArenaState| st.start_fight(inst, p1, p2, settings, false).unwrap())
        .unwrap();
    ticks(&mut inst, DUEL_START);
    let cell_idx = inst
        .resource::<PvpArenaState>()
        .unwrap()
        .fights
        .get(&fid)
        .unwrap()
        .cell_index
        .unwrap();
    let cell_spawn = inst.resource::<PvpArenaState>().unwrap().cells[cell_idx].spawn1;
    let place_pos = BlockPos::new(
        cell_spawn.x.floor() as i32 + 1,
        cell_spawn.y.floor() as i32,
        cell_spawn.z.floor() as i32,
    );
    let shulker_blk = inst
        .block_table()
        .state("minecraft:yellow_shulker_box", &[])
        .unwrap();

    // Outside the cell nothing may be placed.
    let mut outside_place = BlockPlace {
        player: p1,
        pos: BlockPos::new(place_pos.x + 200, place_pos.y, place_pos.z),
        state: shulker_blk,
        against: place_pos,
        hand: 0,
        cancelled: false,
    };
    inst.fire(&mut outside_place);
    assert!(outside_place.cancelled);

    let air_before = inst.block(place_pos);
    let mut shulker_place = BlockPlace {
        player: p1,
        pos: place_pos,
        state: shulker_blk,
        against: place_pos,
        hand: 0,
        cancelled: false,
    };
    inst.fire(&mut shulker_place);
    assert!(!shulker_place.cancelled);
    inst.place(place_pos, shulker_blk);

    inst.resource_scope(|inst, st: &mut PvpArenaState| {
        let winner = st.end_round_or_match(inst, p2);
        assert_eq!(winner, Some(p1));
    });
    assert_eq!(inst.block(place_pos), air_before);

    // VANILLA custom kit editor + LayoutCodec tests.
    let mut sword = VanillaCustomItem::simple("minecraft:netherite_sword", 1);
    assert!(sword.set_enchant("sharpness", 5, 5));
    assert!(!sword.set_enchant("protection", 4, 4));
    sword.set_trim(Some("vex"), Some("amethyst"));
    sword.change_material("minecraft:diamond_sword", 1);
    assert_eq!(sword.enchants, vec![("sharpness".into(), 5)]);

    let mut preset = VanillaCustomPreset::empty("main");
    preset.slots[0] = Some(sword);
    assert!(preset.validate().is_ok());
    assert!(VANILLA_CATALOG_ALLOWED.contains(&"minecraft:end_crystal"));

    preset.slots[1] = Some(VanillaCustomItem::simple("minecraft:command_block", 1));
    assert!(preset.validate().is_err());

    let mut layouts = HashMap::new();
    let mut m = BTreeMap::new();
    m.insert(0, 8);
    m.insert(8, 0);
    layouts.insert("CRYSTAL".into(), m);
    let enc = LayoutCodec::serialize(&layouts);
    assert!(enc.starts_with("VANILLA:"));
    let dec = LayoutCodec::deserialize(&enc);
    assert_eq!(dec["VANILLA"][&0], 8);
    assert_eq!(dec["VANILLA"][&8], 0);
}

// ========================================================================= 2. Ranked System Specs

#[test]
fn glicko2_tiers_seats_calibration_and_anti_abuse_specs() {
    let p = GlickoParams {
        tau: 0.5,
        min_rd: 30.0,
        max_rd: 500.0,
        periods_per_day: 1.0,
    };
    let next = Glicko2::update_period(
        GlickoRating {
            rating: 1500.0,
            rd: 200.0,
            volatility: 0.06,
        },
        1.0,
        &[
            GlickoResult {
                opponent_rating: 1400.0,
                opponent_rd: 30.0,
                score: 1.0,
            },
            GlickoResult {
                opponent_rating: 1550.0,
                opponent_rd: 100.0,
                score: 0.0,
            },
            GlickoResult {
                opponent_rating: 1700.0,
                opponent_rd: 300.0,
                score: 0.0,
            },
        ],
        1.0,
        &p,
    );
    assert!((next.rating - 1464.06).abs() < 0.05);
    assert!((next.rd - 151.52).abs() < 0.05);
    assert!((next.volatility - 0.05999).abs() < 0.0005);

    // Unified official ranked kits: SWORD, AXE, UHC, POT.
    let cfg = RankedConfig::default();
    assert_eq!(cfg.official_kits, vec!["SWORD", "AXE", "UHC", "POT"]);
    assert!(cfg.is_official("DPOT"));
    assert!(!cfg.is_official("NPOT"));
    assert_eq!(normalize_kit("DPOT"), "POT");
    assert_eq!(normalize_kit("CRYSTAL"), "VANILLA");
    assert_eq!(normalize_kit("NPOT"), "NPOT");

    // Placement / Verify cap LT3 / Hysteresis / Retired.
    let mut kr = KitRating::initial(&cfg);
    kr.rating = 1900.0;
    kr.rd = 80.0;
    kr.wins = 4;
    kr.last_played_ms = 100 * DAY_MS;
    let v_unplaced = TierPolicy::view(
        &TierPolicy::kit_input(&kr, &cfg),
        &DEFAULT_THRESHOLDS,
        cfg.demotion_buffer,
        cfg.retired_after_days,
        None,
        100 * DAY_MS,
    );
    assert_eq!(v_unplaced.status, TierStatus::Unplaced);
    assert_eq!(v_unplaced.tier, Tier::Unranked);

    kr.wins = 5;
    let v_verifying = TierPolicy::view(
        &TierPolicy::kit_input(&kr, &cfg),
        &DEFAULT_THRESHOLDS,
        cfg.demotion_buffer,
        cfg.retired_after_days,
        None,
        100 * DAY_MS,
    );
    assert_eq!(v_verifying.status, TierStatus::Verifying);
    assert_eq!(v_verifying.tier, Tier::Lt3);

    kr.wins = 15;
    let candidates: Vec<SeatCandidate> = (0..25)
        .map(|i| SeatCandidate {
            uuid: Uuid::from_u128((i + 1) as u128),
            rating: 1850.0 + i as f64,
        })
        .collect();
    let seats = SeatTable::compute(&candidates, 25, &cfg.seats, None);
    let top_id = candidates[24].uuid;
    assert_eq!(seats.holder_of(Tier::Ht1), Some(top_id));
    let v_seat = TierPolicy::view(
        &TierPolicy::kit_input(&kr, &cfg),
        &DEFAULT_THRESHOLDS,
        cfg.demotion_buffer,
        cfg.retired_after_days,
        seats.seat_of(top_id),
        100 * DAY_MS,
    );
    assert_eq!(v_seat.status, TierStatus::Seat);
    assert_eq!(v_seat.tier, Tier::Ht1);

    let v_retired = TierPolicy::view(
        &TierPolicy::kit_input(&kr, &cfg),
        &DEFAULT_THRESHOLDS,
        cfg.demotion_buffer,
        cfg.retired_after_days,
        seats.seat_of(top_id),
        200 * DAY_MS,
    );
    assert_eq!(v_retired.status, TierStatus::Retired);

    // Calibration hits targets with fallback KIT -> POOLED -> KEPT.
    let sample: Vec<f64> = (0..100).map(|i| 1300.0 + i as f64 * 6.0).collect();
    let res = TierCalibrator::calibrate(
        &DEFAULT_THRESHOLDS,
        &sample,
        &sample,
        &cfg.calibration,
        &DEFAULT_TOP_SHARE,
    );
    assert_eq!(res.source, CalibrationSource::Kit);
    for i in 1..6 {
        assert!(res.thresholds[i] >= res.thresholds[i - 1] + cfg.calibration.min_band_width - 1e-9);
    }

    // OverallRating weighted average cap=50.
    let mut map = HashMap::new();
    let mut k1 = KitRating::initial(&cfg);
    k1.rating = 1800.0;
    k1.wins = 50;
    k1.last_played_ms = 100 * DAY_MS;
    let mut k2 = KitRating::initial(&cfg);
    k2.rating = 1400.0;
    k2.wins = 5;
    k2.last_played_ms = 100 * DAY_MS;
    map.insert("SWORD".into(), k1);
    map.insert("AXE".into(), k2);
    let overall = OverallRating::compute(&map, &cfg, 100 * DAY_MS);
    assert!((overall.rating - (50.0 * 1800.0 + 5.0 * 1400.0) / 55.0).abs() < 1e-6);

    // RankedService record_match + AntiAbuse + Queue.
    let mut svc = RankedService::default();
    let a = Uuid::new_v4();
    let b = Uuid::new_v4();
    assert!(!game_pvp::ranked::AntiAbuseTracker::is_abnormal_match(
        "SUMO",
        2.0,
        1,
        0,
        &cfg.anti_abuse
    ));
    assert!(game_pvp::ranked::AntiAbuseTracker::is_abnormal_match(
        "SWORD",
        3.0,
        1,
        10,
        &cfg.anti_abuse
    ));
    assert_eq!(svc.anti_abuse.record_dodge(a, 1_000, &cfg.anti_abuse), 60);
    assert_eq!(svc.anti_abuse.record_dodge(a, 2_000, &cfg.anti_abuse), 300);

    assert!(svc.queue.enqueue(QueueTicket {
        player: a,
        kit: "DPOT".into(),
        rating: 1500.0,
        rd: 350.0,
        joined_at_ms: 0,
    }));
    assert!(svc.queue.enqueue(QueueTicket {
        player: b,
        kit: "POT".into(),
        rating: 1520.0,
        rd: 350.0,
        joined_at_ms: 0,
    }));
    let (m1, m2) = svc.queue.pop_match(1000, &cfg).expect("DPOT matched with POT");
    assert_eq!(m1.kit, "POT");
    assert_eq!(m2.kit, "POT");
    let (w, l) = svc.record_match(a, b, "POT", 2, 0, 10_000);
    assert!(w.rating > 1500.0);
    assert!(l.rating < 1500.0);
}

#[test]
fn ranked_abnormal_match_freezes_only_the_winner_specs() {
    // `RankedService.recordMatch`: a loss without a single hit inside the no-damage window is
    // abnormal, a long match without damage is not, and an abnormal match freezes the winner
    // only ("레이팅이 얼면 승패도 기록하지 않는다. 비정상 경기는 승자만").
    let mut svc = RankedService::default();
    let a = Uuid::new_v4();
    let b = Uuid::new_v4();
    let aa = &svc.config.anti_abuse;
    assert!(game_pvp::ranked::AntiAbuseTracker::is_abnormal_match(
        "SWORD", 20.0, 1, 0, aa
    ));
    assert!(!game_pvp::ranked::AntiAbuseTracker::is_abnormal_match(
        "SWORD", 20.0, 1, 3, aa
    ));
    assert!(!game_pvp::ranked::AntiAbuseTracker::is_abnormal_match(
        "SWORD", 20.0, 1, -1, aa
    ));
    assert!(!game_pvp::ranked::AntiAbuseTracker::is_abnormal_match(
        "SWORD", 60.0, 1, 0, aa
    ));

    let w_before = svc.kit_rating(a, "SWORD");
    let l_before = svc.kit_rating(b, "SWORD");
    let (w, l) = svc.record_match_with(a, b, "SWORD", 2, 0, 10_000, true);
    assert!((w.rating - w_before.rating).abs() < 1e-9);
    assert_eq!(w.wins, w_before.wins);
    assert_eq!(w.streak, w_before.streak);
    assert_eq!(w.last_played_ms, w_before.last_played_ms);
    assert!(l.rating < l_before.rating);
    assert_eq!(l.losses, l_before.losses + 1);
}

// ========================================================================= 3. Practice, Duels, Creeper, Party Battles & Aliases

#[test]
fn practice_duels_creeper_and_party_battle_specs() {
    // MatchSpawns checks.
    for slot in 0..16 {
        let pair = MatchSpawns::facing_pair(0.5, 70.0, 0.5, slot, 18.0);
        assert!(MatchSpawns::looks_toward(pair[0], pair[1]));
        assert!(MatchSpawns::looks_toward(pair[1], pair[0]));
    }
    let c = MatchSpawns::ffa_cluster(
        SpawnLoc {
            x: 0.5,
            y: 66.0,
            z: -116.5,
            yaw: 0.0,
        },
        7,
    );
    assert!((c.x - 0.5).hypot(c.z + 116.5) <= 2.41);

    // Practice Hub hit-to-challenge (same kit, 15s, 3-2-1) & pairwise visibility isolation.
    let mut inst = spawn_test_instance("pvp_ffa", setup_ffa(), ([0.5, 2.0, 0.5], 0.0));
    let p1 = attach(&mut inst, "DuelOne");
    let p2 = attach(&mut inst, "DuelTwo");
    let observer = attach(&mut inst, "Observer");

    // Different kits cannot start practice duel on hit.
    inst.resource_scope(|inst, st: &mut PvpArenaState| {
        assert!(st.select_kit(inst, p1, "SWORD"));
        assert!(st.select_kit(inst, p2, "AXE"));
    });
    let mut hit = PlayerAttack {
        attacker: p1,
        victim: p2,
        cancelled: false,
    };
    inst.fire(&mut hit);
    assert!(hit.cancelled);
    assert!(inst.resource::<PvpArenaState>().unwrap().fights.is_empty());

    // Same kit hit 1 -> pending challenge; hit 2 within 15s -> starts 3-2-1 duel + visibility isolation!
    inst.resource_scope(|inst, st: &mut PvpArenaState| {
        assert!(st.select_kit(inst, p2, "SWORD"));
    });
    inst.fire(&mut PlayerAttack {
        attacker: p1,
        victim: p2,
        cancelled: false,
    });
    inst.fire(&mut PlayerAttack {
        attacker: p2,
        victim: p1,
        cancelled: false,
    });
    assert_eq!(inst.resource::<PvpArenaState>().unwrap().fights.len(), 1);
    assert!(inst.can_see(p1, p2));
    assert!(inst.can_see(p2, p1));
    assert!(inst.can_see(observer, p1), "the hall watches the fight");
    assert!(!inst.can_see(p1, observer), "a fighter sees nobody else");

    ticks(&mut inst, 60);
    let fid = *inst
        .resource::<PvpArenaState>()
        .unwrap()
        .by_player
        .get(&p1)
        .unwrap();
    assert_eq!(
        inst.resource::<PvpArenaState>()
            .unwrap()
            .fights
            .get(&fid)
            .unwrap()
            .state,
        FightState::Fighting
    );

    // End practice fight -> visibility restored.
    inst.resource_scope(|inst, st: &mut PvpArenaState| {
        assert_eq!(st.end_round_or_match(inst, p2), Some(p1));
    });
    assert!(inst.can_see(observer, p1));

    // Boxing 100-hit win + DuelSettings toggle preservation.
    let reg = KitRegistry::new();
    let boxing = reg.get("BOXING").unwrap();
    let creeper = reg.get("CREEPER").unwrap();
    let ds = DuelSettings::from_kit(boxing, 3)
        .with_target_wins(15)
        .with_kit(creeper);
    assert_eq!(ds.target_wins, 10);
    assert_eq!(ds.kit_id, "CREEPER");
    assert_eq!(ds.hunger_locked, boxing.hunger_locked);

    // Creeper active TNT auto-prime + spawn egg ignite in cell.
    inst.resource_scope(|inst, st: &mut PvpArenaState| {
        st.start_fight(inst, p1, p2, DuelSettings::from_kit(creeper, 1), false)
            .unwrap();
    });
    ticks(&mut inst, DUEL_START);
    let cid = *inst
        .resource::<PvpArenaState>()
        .unwrap()
        .by_player
        .get(&p1)
        .unwrap();
    let cell_i = inst.resource::<PvpArenaState>().unwrap().fights[&cid]
        .cell_index
        .unwrap();
    let sp = inst.resource::<PvpArenaState>().unwrap().cells[cell_i].spawn1;
    let tnt_pos = BlockPos::new(sp.x.floor() as i32 + 2, sp.y.floor() as i32, sp.z.floor() as i32);
    let tnt_blk = inst.block_table().state("minecraft:tnt", &[]).unwrap();
    let mut place_tnt = BlockPlace {
        player: p1,
        pos: tnt_pos,
        state: tnt_blk,
        against: tnt_pos,
        hand: 0,
        cancelled: false,
    };
    inst.fire(&mut place_tnt);
    assert!(place_tnt.cancelled, "CREEPER auto-primes placed TNT directly");
    inst.resource_scope(|inst, st: &mut PvpArenaState| {
        st.end_round_or_match(inst, p2);
    });

    // Boxing 100-hit victory.
    let b1 = attach(&mut inst, "Box1");
    let b2 = attach(&mut inst, "Box2");
    inst.resource_scope(|inst, st: &mut PvpArenaState| {
        st.start_fight(inst, b1, b2, DuelSettings::from_kit(boxing, 1), false)
            .unwrap();
    });
    ticks(&mut inst, DUEL_START);
    for _ in 0..BOXING_HIT_LIMIT {
        inst.fire(&mut EntityDamage {
            victim: b2,
            attacker: Some(b1),
            damage_type: "minecraft:player_attack".into(),
            damage: 2.0,
            final_damage: 2.0,
            cancelled: false,
        });
    }
    assert!(
        !inst
            .resource::<PvpArenaState>()
            .unwrap()
            .by_player
            .contains_key(&b1)
    );

    // Party Battle start (RANDOM, VERSUS, LEAGUE).
    let pb1 = attach(&mut inst, "PB1");
    let pb2 = attach(&mut inst, "PB2");
    let pb_id = inst
        .resource_scope(|inst, st: &mut PvpArenaState| {
            st.start_party_battle(inst, BattleMode::Random, "SWORD", vec![vec![pb1], vec![pb2]])
        })
        .flatten();
    assert!(pb_id.is_some());

    // Korean/English SubCommands + typo suggestions + Decision 7 no duplicate `/discord`.
    for label in ["friend", "party", "battle", "channel", "ignore"] {
        let subs = subcommands_for(label).unwrap();
        for e in subs.entries() {
            if !e.korean.is_empty() {
                assert_eq!(subs.resolve(&e.korean), e.canonical);
            }
            assert_eq!(subs.resolve(&e.canonical), e.canonical);
        }
    }
    let party = subcommands_for("party").unwrap();
    assert_eq!(party.resolve("초대"), "invite");
    assert_eq!(party.resolve("강퇴"), "kick");
    assert!(!party.is_known(None));
    assert!(!party.is_known(Some("unknown")));
    assert_eq!(party.nearest("invte").as_deref(), Some("invite"));
    assert!(!REGISTERED_COMMANDS.contains(&"discord"));
}

// ========================================================================= 4. UHC (Decision 9), POT & Lobby LaunchPad

#[test]
fn uhc_decision9_pot_and_lobby_launchpad_specs() {
    let mut inst = spawn_test_instance("pvp_uhc", setup_uhc(), ([0.5, 66.0, CENTER_Z as f64 + 0.5], 0.0));
    assert_eq!(inst.world_border(), Some((0.0, -116.0, 500.0)));
    assert!(is_within_bounds(0.0, 66.0, -116.0));
    assert!(!is_within_bounds(251.0, 66.0, -116.0));
    assert!(!is_within_bounds(0.0, (MAX_Y + 1) as f64, -116.0));

    let p = attach(&mut inst, "UhcPlayer");
    let mut oob_move = PlayerMove {
        player: p,
        from: [0.5, 66.0, -116.5],
        to: [255.0, 66.0, -116.5],
        cancelled: false,
    };
    inst.fire(&mut oob_move);
    assert!(oob_move.cancelled);

    // Decision 9: block pistons, repeaters, hoppers, boats, smithing table, bone meal on saplings;
    // keep TNT + adjacent redstone_block ignition!
    let (piston, tnt, redstone_block, smithing_tbl, stone, air) = {
        let blocks = inst.block_table();
        (
            blocks.state("minecraft:piston", &[]).unwrap(),
            blocks.state("minecraft:tnt", &[]).unwrap(),
            blocks.state("minecraft:redstone_block", &[]).unwrap(),
            blocks.state("minecraft:smithing_table", &[]).unwrap(),
            blocks.state("minecraft:stone", &[]).unwrap(),
            blocks.state("minecraft:air", &[]).unwrap(),
        )
    };
    let mut place_piston = BlockPlace {
        player: p,
        pos: BlockPos::new(1, 66, -116),
        state: piston,
        against: BlockPos::new(1, 65, -116),
        hand: 0,
        cancelled: false,
    };
    inst.fire(&mut place_piston);
    assert!(place_piston.cancelled);

    inst.place(BlockPos::new(3, 66, -116), redstone_block);
    let mut place_tnt = BlockPlace {
        player: p,
        pos: BlockPos::new(4, 66, -116),
        state: tnt,
        against: BlockPos::new(4, 65, -116),
        hand: 0,
        cancelled: false,
    };
    inst.fire(&mut place_tnt);
    assert!(
        place_tnt.cancelled,
        "TNT adjacent to redstone_block primes into TNT entity"
    );

    let smithing_pos = BlockPos::new(6, 66, -116);
    inst.place(smithing_pos, smithing_tbl);
    let mut interact_smithing = Interact {
        player: p,
        action: InteractAction::RightClickBlock,
        pos: Some(smithing_pos),
        face: 1,
        hand: 0,
        cancelled: false,
    };
    inst.fire(&mut interact_smithing);
    assert!(interact_smithing.cancelled);

    let boat_id = inst.item_table().get("oak_boat").unwrap();
    inst.inventory_mut(p).unwrap().items[0] = ItemStack::new(boat_id, 1);
    inst.inventory_mut(p).unwrap().selected = 0;
    let mut use_boat = Interact {
        player: p,
        action: InteractAction::RightClickAir,
        pos: None,
        face: 1,
        hand: 0,
        cancelled: false,
    };
    inst.fire(&mut use_boat);
    assert!(use_boat.cancelled);

    // 10-minute reset restores edited chunks back to template.
    let reset_pos = BlockPos::new(10, 66, -116);
    let original = inst.block(reset_pos);
    inst.place(reset_pos, if original == stone { air } else { stone });
    let reset_count = inst
        .resource_scope(|inst, st: &mut UhcState| {
            assert_eq!(st.ticks_until_reset, RESET_INTERVAL_TICKS - 1);
            st.trigger_reset(inst)
        })
        .unwrap();
    assert!(reset_count >= 1);
    assert_eq!(inst.block(reset_pos), original);

    // POT Arena: falling out leads back to a spawn point.
    let mut pot_inst = spawn_test_instance("pvp_pot", setup_pot(), ([19.5, 68.0, -6.5], 0.0));
    let pot_p = attach(&mut pot_inst, "PotPlayer");
    pot_inst.teleport(pot_p, [0.0, VOID_Y - 1.0, 0.0], None);
    pot_inst.tick();
    let new_pos = pot_inst.position(pot_p).unwrap();
    assert!(new_pos[1] > 60.0);
    assert!(pot_inst.resource::<PotState>().unwrap().deaths.is_empty());

    // PvP Lobby LaunchPad velocity + RuleState gate.
    let south = compute_launch_velocity(0.0, 2.6, 1.02);
    assert!(south[0].abs() < 1e-6 && (south[1] - 1.02).abs() < 1e-6 && (south[2] - 2.6).abs() < 1e-6);
    let west = compute_launch_velocity(90.0, 2.6, 1.02);
    assert!((west[0] + 2.6).abs() < 1e-6 && west[2].abs() < 1e-6);
    let nan = compute_launch_velocity(f32::NAN, -5.0, f64::NAN);
    assert!(nan.iter().all(|v| v.is_finite() && *v == 0.0));

    let mut lobby_inst = spawn_test_instance("pvp_lobby", setup_lobby(), (HUB_SPAWN, 0.0));
    let lp = attach(&mut lobby_inst, "LobbyPlayer");
    let slime = lobby_inst
        .block_table()
        .state("minecraft:slime_block", &[])
        .unwrap();
    let pad_pos = BlockPos::new(10, 100, -90);
    lobby_inst.place(pad_pos, slime);
    let launched_before = lobby_inst
        .resource_scope(|inst, st: &mut PvpLobbyState| {
            st.rules.enabled = true;
            st.try_launch(inst, lp, HUB_SPAWN, 0.0)
        })
        .unwrap();
    assert!(!launched_before, "blocked before accepting rules");
    let launched_after = lobby_inst
        .resource_scope(|inst, st: &mut PvpLobbyState| {
            st.rules.accept(lp);
            st.try_launch(inst, lp, HUB_SPAWN, 0.0)
        })
        .unwrap();
    assert!(launched_after);
}

fn ticks(inst: &mut Instance, count: usize) {
    for _ in 0..count {
        inst.tick();
    }
}

fn damage(inst: &mut Instance, victim: Uuid, attacker: Option<Uuid>) -> EntityDamage {
    let mut hit = EntityDamage {
        victim,
        attacker,
        damage_type: "minecraft:player_attack".into(),
        damage: 4.0,
        final_damage: 4.0,
        cancelled: false,
    };
    inst.fire(&mut hit);
    hit
}

fn death(inst: &mut Instance, p: Uuid, killer: Uuid) -> bool {
    let mut ev = meteus_sim::hooks::PlayerDeath {
        player: p,
        killer: Some(killer),
        message: None,
        drops: Vec::new(),
        keep_inventory: false,
        dropped_exp: 2,
        cancelled: false,
    };
    inst.fire(&mut ev);
    assert!(ev.keep_inventory);
    ev.cancelled
}

fn move_frozen(inst: &mut Instance, p: Uuid) -> bool {
    let from = inst.position(p).unwrap();
    let mut movement = PlayerMove {
        player: p,
        from,
        to: [from[0] + 0.1, from[1], from[2]],
        cancelled: false,
    };
    inst.fire(&mut movement);
    movement.cancelled
}

#[test]
fn combat_and_duel_rounds_scope_and_spawn_uniqueness() {
    for ring in 0..2 {
        let mut positions = std::collections::HashSet::new();
        for i in 0..16 {
            for pos in MatchSpawns::facing_pair(0.5, 65.0, 0.5, ring * 16 + i, 14.0) {
                assert!(positions.insert(((pos.x * 100.0).round() as i32, (pos.z * 100.0).round() as i32)));
            }
        }
    }
    let mut inst = spawn_test_instance("pvp_ffa", setup_ffa(), ([0.0; 3], 0.0));
    let a = attach(&mut inst, "DuelA");
    let b = attach(&mut inst, "DuelB");
    let c = attach(&mut inst, "DuelC");
    let d = attach(&mut inst, "DuelD");
    let start = |inst: &mut Instance, p, q, practice| {
        inst.resource_scope(|inst, st: &mut PvpArenaState| {
            st.start_fight(
                inst,
                p,
                q,
                DuelSettings::from_kit(st.registry.get("UHC").unwrap(), 2),
                practice,
            )
            .unwrap()
        })
        .unwrap()
    };
    let fid = start(&mut inst, a, b, false);
    start(&mut inst, c, d, true);
    assert!(move_frozen(&mut inst, a));
    assert!(!move_frozen(&mut inst, c));
    assert!(damage(&mut inst, c, None).cancelled);
    ticks(&mut inst, 60);
    assert!(move_frozen(&mut inst, a), "the grace after the countdown");
    ticks(&mut inst, 10);
    let origin = inst.combat_scope(a);
    assert!(origin.is_some() && inst.can_affect(Some(a), origin, b, false));
    assert!(!inst.can_affect(Some(a), origin, d, false));
    assert!(damage(&mut inst, d, Some(a)).cancelled);
    assert!(!damage(&mut inst, b, Some(a)).cancelled);
    assert!(death(&mut inst, b, a));
    assert!(!move_frozen(&mut inst, b));
    assert!(damage(&mut inst, a, None).cancelled);
    let f = &inst.resource::<PvpArenaState>().unwrap().fights[&fid];
    assert_eq!((f.state, f.p1_wins, f.p1_total_hits), (FightState::Result, 1, 1));
    let ci = f.cell_index.unwrap();
    ticks(&mut inst, 20);
    assert!(move_frozen(&mut inst, b));
    ticks(&mut inst, DUEL_START);
    assert!(
        !inst.can_affect(Some(a), origin, b, false),
        "a stale lingering cloud must expire"
    );
    assert!(inst.can_affect(Some(a), inst.combat_scope(a), b, true));
    death(&mut inst, b, a);
    assert!(inst.resource::<PvpArenaState>().unwrap().cells[ci].occupied);
    ticks(&mut inst, 59);
    assert!(inst.resource::<PvpArenaState>().unwrap().cells[ci].occupied);
    let newer = start(&mut inst, a, b, true);
    ticks(&mut inst, 1);
    let st = inst.resource::<PvpArenaState>().unwrap();
    assert!(!st.cells[ci].occupied);
    assert_eq!(st.by_player[&a], newer);
    assert_eq!(st.by_player[&b], newer);
}

#[test]
fn battle_flow_teams_league_withdraw_and_old_cleanup() {
    use game_pvp::duel::{league_schedule, league_teams};
    let mut inst = spawn_test_instance("pvp_ffa", setup_ffa(), ([0.0; 3], 0.0));
    let [a, b, c, d, e, f] =
        ["Lead", "Ally", "Enemy", "Enemy2", "Wait", "Wait2"].map(|n| attach(&mut inst, n));
    assert_eq!(league_schedule(8).len(), 28);
    assert_eq!(
        league_teams(&[a, b, c, d, e], 2).unwrap(),
        [vec![a, b], vec![c, d], vec![e]]
    );
    let id = inst
        .resource_scope(|inst, st: &mut PvpArenaState| {
            assert!(
                st.start_party_battle(inst, BattleMode::Versus, "SWORD", vec![vec![a], vec![a]])
                    .is_none()
            );
            st.start_party_battle(
                inst,
                BattleMode::League,
                "SWORD",
                vec![vec![a, b], vec![c, d], vec![e, f]],
            )
            .unwrap()
        })
        .unwrap();
    assert!(
        !move_frozen(&mut inst, a),
        "teams take their places during the countdown"
    );
    assert!(damage(&mut inst, a, Some(c)).cancelled);
    ticks(&mut inst, 60);
    assert!(damage(&mut inst, b, Some(a)).cancelled);
    assert!(!damage(&mut inst, a, Some(a)).cancelled);
    assert!(damage(&mut inst, a, Some(e)).cancelled);
    assert!(damage(&mut inst, e, None).cancelled);
    assert!(!damage(&mut inst, c, Some(a)).cancelled);
    assert!(inst.can_affect(Some(a), inst.combat_scope(a), b, false));
    assert!(!inst.can_affect(Some(a), inst.combat_scope(a), b, true));
    inst.resource_scope(|inst, st: &mut PvpArenaState| {
        assert!(st.handle_practice_hit(inst, a, c).is_none());
        assert!(st.handle_practice_hit(inst, c, a).is_none());
    });
    assert!(death(&mut inst, c, a));
    assert!(damage(&mut inst, a, Some(c)).cancelled);
    assert_eq!(inst.game_mode(c), Some(3));
    death(&mut inst, d, b);
    death(&mut inst, d, b);
    assert_eq!(
        inst.resource::<PvpArenaState>().unwrap().party_battles[&id].team_scores,
        [1, 0, 0]
    );
    assert!(damage(&mut inst, b, None).cancelled);
    ticks(&mut inst, 140);
    let battle = &inst.resource::<PvpArenaState>().unwrap().party_battles[&id];
    assert_eq!(battle.current(), [0, 2]);
    assert_eq!(battle.status(c), "대기");
    assert_eq!(inst.game_mode(c), Some(0));
    inst.resource_scope(|inst, st: &mut PvpArenaState| {
        assert!(st.withdraw(inst, b, false));
        assert!(!st.withdraw(inst, b, false));
    });
    ticks(&mut inst, 60);
    death(&mut inst, a, e);
    ticks(&mut inst, 200);
    assert!(inst.combat_scope(c).is_some());
    death(&mut inst, e, d);
    death(&mut inst, f, c);
    let battle = &inst.resource::<PvpArenaState>().unwrap().party_battles[&id];
    assert_eq!(battle.champions(), [0, 1, 2]);
    assert_eq!(battle.team_scores, [1, 1, 1]);
    ticks(&mut inst, 140);
    let st = inst.resource::<PvpArenaState>().unwrap();
    assert!(st.by_party_player.is_empty() && st.party_battles.is_empty());
    assert!(st.cells.iter().all(|c| !c.occupied));
}

/// A side whose players are all gone loses its next match without a fight.
#[test]
fn a_league_match_without_opponents_is_a_walkover() {
    let mut inst = spawn_test_instance("pvp_ffa", setup_ffa(), ([0.0; 3], 0.0));
    let [a, b, c] = ["WalkA", "WalkB", "WalkC"].map(|n| attach(&mut inst, n));
    let id = inst
        .resource_scope(|inst, st: &mut PvpArenaState| {
            let teams = vec![vec![a], vec![b], vec![c]];
            st.start_party_battle(inst, BattleMode::League, "SWORD", teams)
                .unwrap()
        })
        .unwrap();
    ticks(&mut inst, 60);
    death(&mut inst, b, a);
    inst.resource_scope(|inst, st: &mut PvpArenaState| assert!(st.withdraw(inst, c, false)));
    ticks(&mut inst, 140);
    let battle = &inst.resource::<PvpArenaState>().unwrap().party_battles[&id];
    assert_eq!((battle.match_index, battle.state), (1, FightState::Result));
    assert_eq!((battle.winner_team, battle.team_scores[0]), (Some(0), 2));
}

/// Nobody can hide for ever: after five minutes the larger rest wins, an equal rest draws.
#[test]
fn a_battle_ends_when_its_time_is_up() {
    for (losses, winner) in [(1, Some(0)), (0, None)] {
        let mut inst = spawn_test_instance("pvp_ffa", setup_ffa(), ([0.0; 3], 0.0));
        let [a, b, c, d] = ["TimeA", "TimeB", "TimeC", "TimeD"].map(|n| attach(&mut inst, n));
        let id = inst
            .resource_scope(|inst, st: &mut PvpArenaState| {
                let teams = vec![vec![a, b], vec![c, d]];
                st.start_party_battle(inst, BattleMode::Random, "SWORD", teams)
                    .unwrap()
            })
            .unwrap();
        ticks(&mut inst, 60);
        if losses == 1 {
            death(&mut inst, c, a);
        }
        ticks(&mut inst, 300 * 20 - 1);
        let battle = |inst: &Instance| inst.resource::<PvpArenaState>().unwrap().party_battles[&id].clone();
        assert_eq!(battle(&inst).state, FightState::Fighting);
        ticks(&mut inst, 1);
        assert_eq!(battle(&inst).state, FightState::Result);
        assert_eq!(battle(&inst).winner_team, winner);
        ticks(&mut inst, 100);
        assert!(inst.resource::<PvpArenaState>().unwrap().party_battles.is_empty());
    }
}

#[test]
fn shared_underwater_geometry_refill_totem_and_only_empty_bottles() {
    use game_pvp::underwater::{UnderwaterState, outside};
    use meteus_sim::hooks::{ItemPickup, PlayerResurrect};
    let mut inst = spawn_test_instance(
        "pvp_underwater",
        game_pvp::setup_underwater(),
        ([0.5, 35.0, 0.5], 0.0),
    );
    let barrier = inst.block_table().state("minecraft:barrier", &[]).unwrap();
    let water = inst.block_table().state("minecraft:water", &[]).unwrap();
    let (mut inner, mut shell) = (0, 0);
    for x in -26..=27 {
        for z in -26..=27 {
            for y in 8..=61 {
                let state = inst.block(BlockPos::new(x, y, z));
                if state == water {
                    inner += 1;
                } else if state == barrier {
                    shell += 1;
                } else {
                    assert!(outside([x as f64, y as f64, z as f64]));
                }
            }
        }
    }
    assert_eq!((inner, shell), (125_000, 15_608));
    assert!(!outside([26.99, 60.99, -25.0]) && !outside([0.0, 59.999, 0.0]));
    assert!(outside([27.0, 35.0, 0.0]) && outside([0.0, 8.99, 0.0]));
    let p = attach(&mut inst, "Swimmer");
    let q = attach(&mut inst, "Diver");
    let pos = inst.position(p).unwrap();
    assert_eq!(pos[1], 35.0);
    assert!(((pos[0] - 0.5).hypot(pos[2] - 0.5) - 16.0).abs() < 1e-6);
    assert!(inst.has_effect(p, "minecraft:conduit_power"));
    let mut movement = PlayerMove {
        player: p,
        from: pos,
        to: [0.0, 59.9, 0.0],
        cancelled: false,
    };
    inst.fire(&mut movement);
    assert_eq!(movement.to[1], 59.9);
    movement.to[1] = 61.0;
    inst.fire(&mut movement);
    assert_eq!(movement.to[1], 35.0);
    let item = |name| ItemStack::new(inst.item_table().get(name).unwrap(), 1);
    let bottle = item("minecraft:glass_bottle");
    let potion = item("minecraft:potion");
    let trident = item("minecraft:trident");
    inst.inventory_mut(p).unwrap().items[0] = bottle.clone();
    inst.inventory_mut(p).unwrap().items[1] = potion.clone();
    inst.spawn_item(pos, [0.0; 3], bottle.clone(), 100);
    for (stack, denied) in [(trident, false), (bottle.clone(), true), (potion.clone(), true)] {
        let mut ev = ItemPickup {
            player: p,
            item_entity: 55,
            stack,
            cancelled: false,
        };
        inst.fire(&mut ev);
        assert_eq!(ev.cancelled, denied);
    }
    inst.fire(&mut PlayerResurrect {
        player: p,
        hand: Some(1),
        cancelled: false,
    });
    inst.clear_player_effects(p);
    ticks(&mut inst, 17);
    assert!(inst.has_effect(p, "minecraft:night_vision"));
    assert_eq!(inst.inventory(p).unwrap().items[0], bottle);
    ticks(&mut inst, 1);
    assert!(inst.inventory(p).unwrap().items[0].is_empty());
    assert_eq!(inst.inventory(p).unwrap().items[1], potion);
    assert_eq!(inst.count_nearby_items(pos, 20.0, "minecraft:glass_bottle"), 0);
    damage(&mut inst, q, Some(p));
    inst.set_health(p, 3.0);
    assert!(!death(&mut inst, q, p));
    assert_eq!(inst.health(p), Some(20.0));
    let st = inst.resource::<UnderwaterState>().unwrap();
    assert_eq!(st.kills[&p], 1);
    assert_eq!(st.deaths[&q], 1);
    let now = inst.ticks();
    assert!(
        st.combat_tag.remaining(p, now) > 0,
        "a kill does not end the own tag"
    );
    assert_eq!(st.combat_tag.opponent(p, now), None);
    assert_eq!(st.combat_tag.remaining(q, now), 0);
}

#[test]
fn layout_storage_rejects_partial_damage_and_preserves_unmapped_items() {
    for raw in [
        "SWORD:0>1,broken",
        "SWORD:0>2,1>2",
        "SWORD:0>1,0>2",
        "SWORD:41>0",
        "AXE:0>1;SWORD:bad",
        "sword:0>2;SWORD:1>0",
    ] {
        assert!(LayoutCodec::deserialize_for_storage(raw).is_err(), "{raw}");
    }
    let kit = KitRegistry::new();
    let kit = kit.get("SWORD").unwrap();
    let items = &sim_ctx().globals.items;
    let before = kit.loadout(items, None);
    let after = kit.loadout(items, Some(&BTreeMap::from([(0, 1), (1, 2)])));
    assert_eq!(before[0], after[1]);
    assert_eq!(before[1], after[2]);
    assert_eq!(before[2], after[0]);
}

// ========================================================================= 5. Request Input, Menus, Presentation, Lobby NPCs, Leaderboards & Compatibility

fn attach_with_rx(
    inst: &mut Instance,
    name: &str,
) -> (Uuid, tokio::sync::mpsc::UnboundedReceiver<meteus_net::OutMsg>) {
    let uuid = Uuid::new_v4();
    let (tx, rx) = SessionTx::channel(mc_proto::ProtocolVersion::LATEST);
    let core = CarryCore {
        profile: mc_proto::packets::login::GameProfile {
            id: uuid,
            name: name.into(),
            properties: Vec::new(),
        },
        version: mc_proto::ProtocolVersion::LATEST,
        client_info: meteus_net::ClientInformation::default(),
        tx,
        entity_id: sim_ctx().globals.allocate_entity_ids(1),
        perms: 0,
    };
    let mut carry = PlayerCarry::fresh(&core);
    carry.joined = true;
    inst.push_input(InMsg::Attach(Box::new(carry)));
    inst.drain();
    inst.tick();
    (uuid, rx)
}

fn drain_packets(
    rx: &mut tokio::sync::mpsc::UnboundedReceiver<meteus_net::OutMsg>,
) -> Vec<(mc_proto::ids::PacketKind, Vec<u8>)> {
    let mut out = Vec::new();
    while let Ok(msg) = rx.try_recv() {
        if let meteus_net::OutMsg::Body(body) = msg
            && let Ok((kind, mut reader)) = mc_proto::packets::split(
                &body,
                mc_proto::ProtocolVersion::LATEST,
                mc_proto::State::Play,
                mc_proto::Direction::Clientbound,
            )
        {
            out.push((kind, reader.rest().to_vec()));
        }
    }
    out
}

fn click_slot(inst: &mut Instance, player: Uuid, slot: usize, button: i8) -> bool {
    let container = inst.menu_id(player).unwrap();
    let mut ev = meteus_sim::hooks::InventoryClick {
        player,
        container,
        slot: slot as i16,
        button,
        click: mc_proto::packets::inventory::ClickType::Pickup,
        cancelled: false,
    };
    inst.fire(&mut ev);
    ev.cancelled
}

fn item_name_at(inst: &Instance, player: Uuid, slot: usize) -> Option<String> {
    let items = inst.menu_items(player)?;
    let stack = items.get(slot)?;
    if stack.is_empty() {
        return None;
    }
    Some(inst.item_table().info(stack.item).name.clone())
}

#[test]
fn request_and_presentation_specs() {
    use game_pvp::hud::{BattleParticipant, build_battle_lines, tier_line, with_tier_line};
    use game_pvp::menus::{MenuState, Page, Request, open};
    use game_pvp::network::context;
    use game_pvp::ranked::{Tier, TierStatus, TierView};
    use mc_proto::ids::PacketKind as K;

    let mut inst = spawn_test_instance("pvp_ffa", setup_ffa(), ([0.5, 2.0, 0.5], 0.0));
    let (a, mut rx_a) = attach_with_rx(&mut inst, "ReqAlpha");
    let (b, mut rx_b) = attach_with_rx(&mut inst, "ReqBeta");
    let (blocked, _) = attach_with_rx(&mut inst, "BlockedUser");

    // 1. Per-player request_head_selection preference.
    assert!(
        !context(&inst)
            .hub
            .lock()
            .profile(a)
            .unwrap()
            .settings
            .request_head_selection
    );
    open(&mut inst, a, Page::Settings(Box::new(Page::Main)));
    assert!(click_slot(&mut inst, a, 15, 0));
    inst.tick();
    assert!(
        context(&inst)
            .hub
            .lock()
            .profile(a)
            .unwrap()
            .settings
            .request_head_selection
    );
    assert!(
        !context(&inst)
            .hub
            .lock()
            .profile(b)
            .unwrap()
            .settings
            .request_head_selection
    );

    open(&mut inst, a, Page::Input(Request::Friend, Box::new(Page::Main)));
    assert!(matches!(
        inst.resource::<MenuState>().unwrap().page(a),
        Some(Page::Heads(..))
    ));
    open(&mut inst, b, Page::Input(Request::Friend, Box::new(Page::Main)));
    assert!(matches!(
        inst.resource::<MenuState>().unwrap().page(b),
        Some(Page::Anvil(..))
    ));

    // 2. Heads filter excludes self & blocked, and double-click in one tick submits only once after tick.
    assert!(
        context(&inst)
            .hub
            .lock()
            .social_action(a, "block", Some(blocked))
            .is_ok()
    );
    open(&mut inst, a, Page::Input(Request::Friend, Box::new(Page::Main)));
    assert_eq!(
        item_name_at(&inst, a, 0).as_deref(),
        Some("minecraft:player_head")
    );
    assert!(
        item_name_at(&inst, a, 1).is_none(),
        "self and blocked users are filtered out"
    );
    click_slot(&mut inst, a, 0, 0);
    click_slot(&mut inst, a, 0, 0);
    assert!(context(&inst).hub.lock().friends.pending_requests(b).is_empty());
    inst.tick();
    assert_eq!(context(&inst).hub.lock().friends.pending_requests(b), vec![a]);

    // 3. Anvil validation, slot 2 ContainerSetSlot sync, bottom-click isolation, and single submit.
    open(&mut inst, a, Page::Settings(Box::new(Page::Main)));
    click_slot(&mut inst, a, 11, 0);
    inst.tick();
    assert!(
        !context(&inst)
            .hub
            .lock()
            .profile(a)
            .unwrap()
            .settings
            .request_head_selection
    );

    open(&mut inst, b, Page::Input(Request::Duel, Box::new(Page::Main)));
    let anvil_id = inst.menu_id(b).unwrap();
    for bad in ["", "a b", "abcdefghijklmnopq", "<red>", "닉네임"] {
        inst.fire(&mut meteus_sim::hooks::AnvilRename {
            player: b,
            container: anvil_id,
            name: bad.into(),
        });
        assert_eq!(item_name_at(&inst, b, 2).as_deref(), Some("minecraft:barrier"));
        click_slot(&mut inst, b, 2, 0);
        inst.tick();
        assert!(matches!(
            inst.resource::<MenuState>().unwrap().page(b),
            Some(Page::Anvil(..))
        ));
    }
    let _ = drain_packets(&mut rx_a);
    let (target, mut rx_t) = attach_with_rx(&mut inst, "Valid_Name12");
    let _ = drain_packets(&mut rx_t);
    let _ = drain_packets(&mut rx_b);
    inst.fire(&mut meteus_sim::hooks::AnvilRename {
        player: b,
        container: anvil_id,
        name: "Valid_Name12".into(),
    });
    assert_eq!(
        item_name_at(&inst, b, 2).as_deref(),
        Some("minecraft:player_head")
    );
    let pkts = drain_packets(&mut rx_b);
    assert!(pkts.iter().any(|(k, _)| *k == K::PlayClientboundContainerSetSlot));

    // Bottom inventory click is cancelled and never modifies player inventory.
    let before_inv = inst.inventory(b).unwrap().items.clone();
    let mut non_pickup = meteus_sim::hooks::InventoryClick {
        player: b,
        container: anvil_id,
        slot: 12,
        button: 0,
        click: mc_proto::packets::inventory::ClickType::QuickMove,
        cancelled: false,
    };
    inst.fire(&mut non_pickup);
    assert!(non_pickup.cancelled);
    assert_eq!(inst.inventory(b).unwrap().items, before_inv);

    // Double-click slot 2 submits once after tick -> opens Duel settings for target.
    click_slot(&mut inst, b, 2, 0);
    click_slot(&mut inst, b, 2, 0);
    assert!(matches!(
        inst.resource::<MenuState>().unwrap().page(b),
        Some(Page::Anvil(..))
    ));
    inst.tick();
    assert!(matches!(
        inst.resource::<MenuState>().unwrap().page(b),
        Some(Page::Duel { target: t, .. }) if *t == target
    ));

    // 4. Anvil close vs mode switch vs disconnect.
    open(&mut inst, a, Page::Anvil(Request::Duel, Box::new(Page::Main)));
    let cid_a = inst.menu_id(a).unwrap();
    inst.push_input(InMsg::Packet {
        player: a,
        body: mc_proto::packets::encode_to_vec(
            &mc_proto::packets::inventory::ContainerCloseIn(cid_a),
            mc_proto::ProtocolVersion::LATEST,
        )
        .unwrap(),
    });
    inst.drain();
    inst.tick();
    assert!(matches!(
        inst.resource::<MenuState>().unwrap().page(a),
        Some(Page::Main)
    ));

    open(&mut inst, a, Page::Anvil(Request::Duel, Box::new(Page::Main)));
    click_slot(&mut inst, a, 0, 0);
    inst.tick();
    assert!(
        context(&inst)
            .hub
            .lock()
            .profile(a)
            .unwrap()
            .settings
            .request_head_selection
    );
    assert!(matches!(
        inst.resource::<MenuState>().unwrap().page(a),
        Some(Page::Heads(..))
    ));

    // 5. Stale deferred click never replaces a newer menu opened before tick.
    open(&mut inst, a, Page::Main);
    click_slot(&mut inst, a, 28, 0); // queues Open(Input)
    open(&mut inst, a, Page::Ranked); // newer menu increments menu_generation
    inst.tick();
    assert!(matches!(
        inst.resource::<MenuState>().unwrap().page(a),
        Some(Page::Ranked)
    ));

    // 6. Green "시작!" title & zero start actionbar packets.
    let _ = drain_packets(&mut rx_a);
    game_pvp::duel::show_start(&mut inst, a, true);
    let start_pkts = drain_packets(&mut rx_a);
    assert!(
        start_pkts.iter().any(|(k, body)| {
            *k == K::PlayClientboundSetTitleText
                && String::from_utf8_lossy(body).contains("시작!")
                && String::from_utf8_lossy(body).contains("green")
        }),
        "expected green 시작! title packet"
    );
    assert!(
        !start_pkts
            .iter()
            .any(|(k, _)| *k == K::PlayClientboundSetActionBarText),
        "fight start must never send an actionbar"
    );

    // 7. Team battle scoreboard <= 15 lines with shared rank line, literal names, and footer spacing.
    let tv = TierView {
        tier: Tier::Ht3,
        status: TierStatus::Placed,
        rating: 1700.0,
        state: 4,
        placement_played: 5,
        placement_total: 5,
        verify_played: 15,
        verify_total: 15,
        seat_rank: 0,
        next_threshold: 1800.0,
        demotion_line: 1620.0,
    };
    let tl = tier_line(&tv);
    assert!(!tl.plain().contains("썩은물") && tl.plain().contains("랭크:"));

    let small = vec![
        BattleParticipant {
            name: "A<red>".into(),
            ping: 30,
            alive: true,
        },
        BattleParticipant {
            name: "B".into(),
            ping: 40,
            alive: false,
        },
    ];
    let large = vec![small[0].clone(); 8];
    for roster in [&small, &large] {
        let lines = build_battle_lines(
            "내전",
            "소드",
            "전투 중",
            "1팀 (내 팀)",
            "2팀",
            roster,
            roster,
            2,
            6,
            "meteus.kr",
        );
        let full = with_tier_line(lines, Some(tl.clone()));
        assert!(full.len() <= 15, "got {} lines", full.len());
        let joined: Vec<String> = full.iter().map(|c| c.plain()).collect();
        let text = joined.join("\n");
        assert!(text.contains("킷 : 소드"));
        assert!(text.contains("방식 : 내전"));
        assert!(text.contains("상태 : 전투 중"));
        assert!(text.contains("경기 : 2/6"));
        assert!(!text.contains("</"));
        assert_eq!(joined.last().map(String::as_str), Some("   "));
        if roster.len() == 2 {
            assert!(text.contains("A<red> : 30ms"));
            assert!(text.contains("탈락"));
        }
    }
}

#[test]
fn social_menu_flow_specs() {
    use game_pvp::menus::{DuelPage, MenuState, Page, PartyPage, TeamPage, open};
    use game_pvp::network::context;

    let mut inst = spawn_test_instance("pvp_ffa", setup_ffa(), ([0.5, 2.0, 0.5], 0.0));
    let me = attach(&mut inst, "FlowLead");
    let member = attach(&mut inst, "FlowMember");

    // 1. Duel pages preserve kit / rules / target_wins independently + reset button.
    open(
        &mut inst,
        me,
        Page::Duel {
            target: member,
            settings: DuelSettings::from_kit(KitRegistry::new().get("SWORD").unwrap(), 1),
            tab: DuelPage::Overview,
        },
    );
    let initial_hp = match inst.resource::<MenuState>().unwrap().page(me) {
        Some(Page::Duel { settings, .. }) => settings.show_hp,
        other => panic!("unexpected page: {other:?}"),
    };
    click_slot(&mut inst, me, 22, 0);
    inst.tick(); // Rules
    click_slot(&mut inst, me, 20, 0);
    inst.tick(); // toggle show_hp
    click_slot(&mut inst, me, 53, 0);
    inst.tick(); // back overview
    click_slot(&mut inst, me, 24, 0);
    inst.tick(); // Rounds
    click_slot(&mut inst, me, 22, 0);
    inst.tick(); // 3선승
    click_slot(&mut inst, me, 53, 0);
    inst.tick(); // back overview
    click_slot(&mut inst, me, 20, 0);
    inst.tick(); // Kits
    click_slot(&mut inst, me, 11, 0);
    inst.tick(); // AXE
    click_slot(&mut inst, me, 53, 0);
    inst.tick(); // back overview

    match inst.resource::<MenuState>().unwrap().page(me) {
        Some(Page::Duel {
            settings,
            tab: DuelPage::Overview,
            ..
        }) => {
            assert_eq!(settings.show_hp, !initial_hp);
            assert_eq!(settings.target_wins, 3);
            assert_eq!(settings.kit_id, "AXE");
        }
        other => panic!("expected Duel Overview, got {other:?}"),
    }
    assert_eq!(
        item_name_at(&inst, me, 53).as_deref(),
        Some("minecraft:lime_concrete")
    );

    // Reset rules to kit defaults (AXE) via slot 40.
    let axe_default = DuelSettings::from_kit(KitRegistry::new().get("AXE").unwrap(), 3);
    click_slot(&mut inst, me, 22, 0);
    inst.tick();
    click_slot(&mut inst, me, 40, 0);
    inst.tick();
    match inst.resource::<MenuState>().unwrap().page(me) {
        Some(Page::Duel { settings, .. }) => {
            assert_eq!(settings.show_hp, axe_default.show_hp);
            assert_eq!(settings.target_wins, 3);
        }
        other => panic!("expected Duel Rules, got {other:?}"),
    }

    // 2. Party member actions require confirmation (cancel keeps leader; confirm transfers).
    {
        let ctx = context(&inst);
        let mut h = ctx.hub.lock();
        assert!(h.social_action(me, "party.create", None).is_ok());
        assert!(h.social_action(me, "party.invite", Some(member)).is_ok());
        assert!(h.social_action(member, "party.accept", Some(me)).is_ok());
    }
    open(&mut inst, me, Page::Party(PartyPage::Home, 0));
    click_slot(&mut inst, me, 24, 0);
    inst.tick(); // Members
    click_slot(&mut inst, me, 11, 0);
    inst.tick(); // second member (not leader)
    assert_eq!(context(&inst).hub.lock().parties.party_of(me).unwrap().leader, me);
    click_slot(&mut inst, me, 20, 0);
    inst.tick(); // Transfer -> Confirm
    assert!(matches!(
        inst.resource::<MenuState>().unwrap().page(me),
        Some(Page::Confirm(..))
    ));
    click_slot(&mut inst, me, 11, 0);
    inst.tick(); // Cancel
    assert_eq!(context(&inst).hub.lock().parties.party_of(me).unwrap().leader, me);

    open(&mut inst, me, Page::Party(PartyPage::Member(member), 0));
    click_slot(&mut inst, me, 20, 0);
    inst.tick(); // Transfer -> Confirm
    click_slot(&mut inst, me, 15, 0);
    inst.tick(); // Confirm
    assert_eq!(
        context(&inst).hub.lock().parties.party_of(me).unwrap().leader,
        member
    );

    // Give leadership back for party battle test.
    assert!(
        context(&inst)
            .hub
            .lock()
            .social_action(member, "party.transfer", Some(me))
            .is_ok()
    );

    // 3. Party battle waits for final confirmation & double-click does not create 2 battles.
    open(&mut inst, me, Page::Team(TeamPage::Mode));
    click_slot(&mut inst, me, 20, 0);
    inst.tick(); // Random
    click_slot(&mut inst, me, 10, 0);
    inst.tick(); // SWORD -> Confirm
    assert!(matches!(
        inst.resource::<MenuState>().unwrap().page(me),
        Some(Page::Team(TeamPage::Confirm { .. }))
    ));
    assert!(inst.resource::<PvpArenaState>().unwrap().party_battles.is_empty());
    assert_eq!(
        item_name_at(&inst, me, 40).as_deref(),
        Some("minecraft:lime_concrete")
    );

    click_slot(&mut inst, me, 40, 0);
    click_slot(&mut inst, me, 40, 0);
    inst.tick();
    assert_eq!(inst.resource::<PvpArenaState>().unwrap().party_battles.len(), 1);
    assert!(inst.resource::<PvpArenaState>().unwrap().battle(member).is_some());
}

#[test]
fn lobby_npc_leaderboard_and_locator_specs() {
    use game_pvp::lobby::{HUB_YAW, PvpNpcKind, visible_gradient};
    use game_pvp::menus::{MenuState, Page};
    use game_pvp::pot::pot_profile;
    use game_pvp::uhc::uhc_profile;
    use mc_proto::ids::PacketKind as K;

    // 1. Locator bar only enabled on UHC & POT.
    assert!(uhc_profile().rules.locator_bar);
    assert!(pot_profile().rules.locator_bar);
    assert!(!lobby_profile_check().rules.locator_bar);
    assert!(!game_pvp::setup_underwater().profile.rules.locator_bar);

    // 2. NPC aliases and space-excluding gradient title.
    assert_eq!(PvpNpcKind::from_alias("수중전"), Some(PvpNpcKind::Underwater));
    assert_eq!(PvpNpcKind::from_alias("WATER"), Some(PvpNpcKind::Underwater));
    assert_eq!(PvpNpcKind::from_alias("내 전적"), Some(PvpNpcKind::Stats));

    let grad = visible_gradient("내 전적", 0xFFF4C2, 0xFFA21A);
    assert_eq!(grad.plain(), "내 전적");
    let grad_nbt = grad.to_nbt(774).to_string();
    assert!(grad_nbt.contains("#FFF4C2") && grad_nbt.contains("#FFA21A"));
    assert_eq!(grad.extra.len(), 4);
    assert!(
        grad.extra[1].style.color.is_none(),
        "space must not receive gradient color"
    );

    // 3. Spin up pvp_lobby with local hub channel to observe NPC transfer + leaderboard cycling.
    let (hub_tx, hub_rx) = crossbeam_channel::unbounded();
    let local_ctx = SimContext {
        sched: sim_ctx().sched.clone(),
        globals: sim_ctx().globals.clone(),
        maps: sim_ctx().maps.clone(),
        hub: hub_tx,
    };
    let setup = setup_lobby();
    let tpl = local_ctx.maps.template("lobby2").unwrap();
    let mut inst = Instance::new(&local_ctx, "pvp_lobby", tpl, (HUB_SPAWN, HUB_YAW), &setup);

    let (p, mut rx_p) = attach_with_rx(&mut inst, "LobbyVisitor");
    // The rules gate is on: before agreeing neither boards nor NPCs react.
    let stats_npc = inst
        .resource::<PvpLobbyState>()
        .unwrap()
        .npc_entity_id(PvpNpcKind::Stats)
        .unwrap();
    let mut early = meteus_sim::hooks::EntityInteract {
        player: p,
        entity_id: stats_npc,
        attack: false,
        hand: 0,
        cancelled: false,
    };
    inst.fire(&mut early);
    assert!(matches!(
        inst.resource::<MenuState>().unwrap().page(p),
        Some(Page::Rules)
    ));
    game_pvp::lobby::accept_rules(&mut inst, p);
    inst.tick();
    let lobby = inst.resource::<PvpLobbyState>().unwrap();
    assert_eq!(lobby.npcs.all().len(), 6);
    let uw_eid = lobby.npc_entity_id(PvpNpcKind::Underwater).unwrap();
    let stats_eid = lobby.npc_entity_id(PvpNpcKind::Stats).unwrap();
    let lb_eid = lobby.leaderboard_entity_id("kills").unwrap();
    assert_eq!(lobby.leaderboard("kills").unwrap().current_filter(), "1일");

    // Leaderboard left-click (attack=true) -> prev filter ("전체"), right-click (attack=false) -> next ("1일"), sound only (no actionbar).
    inst.teleport(p, [55.5, 94.0, -51.5], None);
    let _ = drain_packets(&mut rx_p);
    let mut left = meteus_sim::hooks::EntityInteract {
        player: p,
        entity_id: lb_eid,
        attack: true,
        hand: 0,
        cancelled: false,
    };
    inst.fire(&mut left);
    assert!(left.cancelled);
    assert_eq!(
        inst.resource::<PvpLobbyState>()
            .unwrap()
            .leaderboard("kills")
            .unwrap()
            .current_filter(),
        "전체"
    );

    let mut right = meteus_sim::hooks::EntityInteract {
        player: p,
        entity_id: lb_eid,
        attack: false,
        hand: 0,
        cancelled: false,
    };
    inst.fire(&mut right);
    assert!(right.cancelled);
    assert_eq!(
        inst.resource::<PvpLobbyState>()
            .unwrap()
            .leaderboard("kills")
            .unwrap()
            .current_filter(),
        "1일"
    );

    let lb_pkts = drain_packets(&mut rx_p);
    assert!(lb_pkts.iter().any(|(k, _)| *k == K::PlayClientboundSound));
    assert!(
        !lb_pkts
            .iter()
            .any(|(k, _)| *k == K::PlayClientboundSetActionBarText)
    );

    // Clicking Underwater NPC transfers to `pvp_underwater`; clicking Stats NPC opens `Page::Stats`.
    let mut uw_click = meteus_sim::hooks::EntityInteract {
        player: p,
        entity_id: uw_eid,
        attack: false,
        hand: 0,
        cancelled: false,
    };
    inst.fire(&mut uw_click);
    assert!(uw_click.cancelled);
    let moved = |m: &meteus_sim::hub::HubMsg| matches!(m, meteus_sim::hub::HubMsg::Transfer { .. });
    assert!(!hub_rx.try_iter().any(|m| moved(&m)), "out of reach");
    let beside = |kind: PvpNpcKind| {
        let ([x, y, z], _) = kind.default_pos();
        [x, y, z - 2.0]
    };
    inst.teleport(p, beside(PvpNpcKind::Underwater), None);
    ticks(&mut inst, 5); // clicks closer together count once
    uw_click.cancelled = false;
    inst.fire(&mut uw_click);
    let transfers: Vec<_> = hub_rx.try_iter().collect();
    assert!(transfers.iter().any(|m| matches!(m, meteus_sim::hub::HubMsg::Transfer { player, target } if *player == p && target == "pvp_underwater")));

    let mut stats_click = meteus_sim::hooks::EntityInteract {
        player: p,
        entity_id: stats_eid,
        attack: false,
        hand: 0,
        cancelled: false,
    };
    inst.teleport(p, beside(PvpNpcKind::Stats), None);
    ticks(&mut inst, 5);
    inst.fire(&mut stats_click);
    assert!(matches!(inst.resource::<MenuState>().unwrap().page(p), Some(Page::Stats(u)) if *u == p));
}

fn lobby_profile_check() -> meteus_sim::profile::SimProfile {
    game_pvp::lobby::lobby_profile()
}

#[test]
fn kit_editor_and_combat_compatibility_specs() {
    use game_pvp::menus::{MenuState, Page, open};
    use game_pvp::network::{action_restriction, context};

    let mut inst = spawn_test_instance("pvp_ffa", setup_ffa(), ([0.5, 2.0, 0.5], 0.0));
    let p = attach(&mut inst, "EditPlayer");

    // 1. Spectator can edit kits in pvp_ffa; UHC/POT/Underwater reject kit editing.
    inst.resource_scope(|inst, st: &mut PvpArenaState| {
        assert!(st.set_spectator(inst, p, true));
    });
    assert!(action_restriction(&inst, p, true).is_none());
    assert!(action_restriction(&inst, p, false).is_some());

    let uw_inst = spawn_test_instance(
        "pvp_underwater",
        game_pvp::setup_underwater(),
        ([0.5, 35.0, 0.5], 0.0),
    );
    assert!(action_restriction(&uw_inst, p, true).is_some());

    // 2. Kit selector icons have no enchants/attributes; editor shows real kit enchantments; save returns to kit list.
    open(&mut inst, p, Page::Kits(false));
    let sel_sword = &inst.menu_items(p).unwrap()[10];
    assert!(sel_sword.get(CompKind::Enchantments).is_none());

    open(&mut inst, p, Page::Kits(true));
    click_slot(&mut inst, p, 10, 0);
    inst.tick(); // Open SWORD editor
    assert!(matches!(
        inst.resource::<MenuState>().unwrap().page(p),
        Some(Page::Editor(_))
    ));
    let edit_sword = &inst.menu_items(p).unwrap()[0];
    assert!(
        edit_sword.get(CompKind::Enchantments).is_some(),
        "editor displays actual kit enchantments"
    );

    // Corrupt layout flag refuses overwriting saved data; clearing allows save & returns to Kits(true).
    context(&inst).game.lock().invalid_layouts.insert(p);
    click_slot(&mut inst, p, 0, 0);
    inst.tick();
    click_slot(&mut inst, p, 1, 0);
    inst.tick();
    click_slot(&mut inst, p, 49, 0);
    inst.tick(); // Save
    assert!(matches!(
        inst.resource::<MenuState>().unwrap().page(p),
        Some(Page::Editor(_))
    ));
    assert!(!context(&inst).game.lock().layouts.contains_key(&p));

    context(&inst).game.lock().invalid_layouts.remove(&p);
    click_slot(&mut inst, p, 49, 0);
    inst.tick();
    assert!(matches!(
        inst.resource::<MenuState>().unwrap().page(p),
        Some(Page::Kits(true))
    ));
    assert!(
        context(&inst)
            .game
            .lock()
            .layouts
            .get(&p)
            .is_some_and(|m| m.contains_key("SWORD"))
    );

    // 3. Korean subcommand help lines avoid duplicate English labels and include battle aliases.
    let battle = subcommands_for("팀전").unwrap();
    let help = battle.help_lines("/팀전").join("\n");
    assert!(help.contains("/팀전 내전") && help.contains("/팀전 리그"));
    assert_eq!(battle.resolve("도전장"), "invite");

    // 4. Preserve attack cooldown across weapon swap when combat rule is enabled (`NmsUtil.getAttackStrengthTicker`).
    let mut living = meteus_sim::living::Living::new(&sim_ctx().globals.combat);
    let sword = ItemStack::new(inst.item_table().get("minecraft:diamond_sword").unwrap(), 1);
    let axe = ItemStack::new(inst.item_table().get("minecraft:diamond_axe").unwrap(), 1);
    living.tick_attack_with_swap(&sword, true);
    for _ in 0..5 {
        living.tick_attack_with_swap(&sword, true);
    }
    assert_eq!(living.attack_ticker, 6);
    living.tick_attack_with_swap(&axe, true);
    assert_eq!(
        living.attack_ticker, 7,
        "attribute_swap preserves elapsed attack ticker across weapon swap"
    );
    living.tick_attack_with_swap(&sword, false);
    assert_eq!(
        living.attack_ticker, 0,
        "disabling attribute_swap resets ticker on swap"
    );
}

// ========================================================================= 5. Ranked Calibration & Seat Filter Regression

#[test]
fn ranked_pair_limit_freeze_calibration_and_seat_filters_specs() {
    // 1. Repeated pairing limit (pair multiplier 0.0) freezes both players completely.
    let cfg = RankedConfig::default();
    assert_eq!(cfg.anti_abuse.pair_multiplier(5), 0.0);
    let mut svc = RankedService::default();
    let a = Uuid::from_u128(101);
    let b = Uuid::from_u128(102);
    let t0 = 1_000_000_i64;
    for i in 0..5 {
        svc.record_match(a, b, "SWORD", 2, 0, t0 + i);
    }
    let before_a = svc.kit_rating(a, "SWORD");
    let before_b = svc.kit_rating(b, "SWORD");
    assert_eq!(before_a.wins, 5);
    assert_eq!(before_b.losses, 5);
    let (w, l) = svc.record_match(a, b, "SWORD", 2, 0, t0 + 5);
    assert_eq!(w, before_a);
    assert_eq!(l, before_b);
    assert_eq!(svc.kit_rating(a, "SWORD"), before_a);
    assert_eq!(svc.kit_rating(b, "SWORD"), before_b);

    // 2. Disabled calibration leaves stored thresholds untouched.
    let mut disabled = RankedConfig::default();
    disabled.calibration.enabled = false;
    disabled.calibration.min_sample = 1;
    let now = 100 * DAY_MS;
    let mut svc = RankedService::new(disabled);
    let p = Uuid::from_u128(201);
    let mut kr = KitRating::initial(&svc.config);
    kr.rating = 2500.0;
    kr.rd = 80.0;
    kr.wins = 10;
    kr.last_played_ms = now;
    svc.profiles.entry(p).or_default().insert("SWORD".into(), kr);
    let before = svc.thresholds_for("SWORD");
    assert!(svc.run_daily_calibration(now).is_empty());
    assert_eq!(svc.thresholds_for("SWORD"), before);

    // 3. Calibration samples placement-complete players and reapplies tier states.
    let mut enabled = RankedConfig::default();
    enabled.calibration.min_sample = 1;
    let mut svc = RankedService::new(enabled);
    let p = Uuid::from_u128(202);
    let mut kr = KitRating::initial(&svc.config);
    kr.rating = 2500.0;
    kr.rd = 80.0;
    kr.wins = 5;
    kr.tier_state = 0;
    kr.last_played_ms = now;
    svc.profiles.entry(p).or_default().insert("SWORD".into(), kr);
    let res = svc.run_daily_calibration(now);
    let sword = res.get("SWORD").expect("official kit calibrated");
    assert_eq!(sword.source, CalibrationSource::Kit);
    assert_eq!(sword.sample_size, 1);
    assert!(svc.thresholds_for("SWORD")[0] > DEFAULT_THRESHOLDS[0]);
    assert_eq!(svc.kit_rating(p, "SWORD").tier_state, Tier::MAX_ABSOLUTE_INDEX);

    // 4. Seat refresh uses active/seat windows, seat min matches/rd, and resolved state.
    let defaults = RankedConfig::default();
    let seat_cfg = RankedConfig {
        active_days: 30,
        seats: game_pvp::ranked::SeatsConfig {
            min_population: 1,
            active_days: 14,
            min_matches: 25,
            max_rd: 80.0,
            ..defaults.seats
        },
        ..defaults
    };
    let mut svc = RankedService::new(seat_cfg);
    let rows: [(u128, f64, f64, i32, i64, i32); 6] = [
        (301, 1900.0, 70.0, 30, 1, 0),
        (302, 1900.0, 90.0, 30, 1, 6),
        (303, 1900.0, 70.0, 20, 1, 6),
        (304, 1900.0, 70.0, 30, 20, 6),
        (305, 1900.0, 70.0, 30, 40, 6),
        (306, 1500.0, 70.0, 30, 1, 6),
    ];
    for (id, rating, rd, wins, idle_days, state) in rows {
        let mut kr = KitRating::initial(&svc.config);
        kr.rating = rating;
        kr.rd = rd;
        kr.wins = wins;
        kr.tier_state = state;
        kr.last_played_ms = now - idle_days * DAY_MS;
        svc.profiles
            .entry(Uuid::from_u128(id))
            .or_default()
            .insert("SWORD".into(), kr);
    }
    svc.recompute_seats("SWORD", now);
    let table = svc.seats.get("SWORD").expect("seat table computed");
    assert_eq!(table.population(), 5);
    assert_eq!(table.ordered().len(), 1);
    assert_eq!(table.holder_of(Tier::Ht1), Some(Uuid::from_u128(301)));
    assert_eq!(SeatTable::seat_count(0.001, 25, 0), 1);
}

#[test]
fn vanilla_preset_recursive_shulker_validation_specs() {
    let mut preset = VanillaCustomPreset::empty("nested");
    let mut shulker = VanillaCustomItem::simple("minecraft:purple_shulker_box", 1);
    shulker
        .shulker_contents
        .push((0, VanillaCustomItem::simple("minecraft:command_block", 1)));
    preset.slots[0] = Some(shulker);
    assert!(preset.validate().is_err());

    let mut preset = VanillaCustomPreset::empty("count");
    let mut shulker = VanillaCustomItem::simple("minecraft:purple_shulker_box", 1);
    let mut bad = VanillaCustomItem::simple("minecraft:diamond_sword", 1);
    bad.count = 65;
    shulker.shulker_contents.push((0, bad));
    preset.slots[0] = Some(shulker);
    assert!(preset.validate().is_err());

    let mut preset = VanillaCustomPreset::empty("nested-box");
    let mut shulker = VanillaCustomItem::simple("minecraft:purple_shulker_box", 1);
    shulker
        .shulker_contents
        .push((0, VanillaCustomItem::simple("minecraft:purple_shulker_box", 1)));
    preset.slots[0] = Some(shulker);
    assert!(preset.validate().is_err());

    let mut preset = VanillaCustomPreset::empty("valid");
    let mut shulker = VanillaCustomItem::simple("minecraft:purple_shulker_box", 1);
    shulker
        .shulker_contents
        .push((0, VanillaCustomItem::simple("minecraft:golden_apple", 16)));
    preset.armor[0] = Some(VanillaCustomItem::simple("minecraft:netherite_helmet", 1));
    preset.slots[0] = Some(shulker);
    preset.offhand = Some(VanillaCustomItem::simple("minecraft:totem_of_undying", 1));
    assert!(preset.validate().is_ok());
}
