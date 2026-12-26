use game_build::BuildState;
use game_build::pattern::{BlockMask, BlockPattern, flip_state, rotate_state};
use mc_data::blocks::BlockState;
use mc_types::BlockPos;
use meteus_net::SessionTx;
use meteus_runtime::Runnable;
use meteus_sim::globals::Globals;
use meteus_sim::hooks::{Interact, InteractAction};
use meteus_sim::item::ItemStack;
use meteus_sim::maps::MapStore;
use meteus_sim::{CarryCore, InMsg, PlayerCarry, SimContext, instance::Instance};
use std::path::PathBuf;
use std::sync::OnceLock;
use uuid::Uuid;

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

fn build_instance() -> Instance {
    let ctx = sim_ctx();
    let tpl = ctx.maps.template("lobby2").unwrap();
    let mut inst = Instance::new(ctx, "build", tpl, ([0.5, 65.0, 0.5], 0.0), &game_build::setup());
    // Use scratch temp dir for tests so we never dirty content/maps or content/schematics.
    let tmp = std::env::temp_dir().join(format!("meteus_build_test_{}", Uuid::new_v4()));
    inst.resource_scope(|_, st: &mut BuildState| {
        st.schematic_dir = tmp.join("schematics");
        st.maps_dir = tmp.join("maps");
    });
    inst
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

fn run(inst: &mut Instance, player: Uuid, cmd: &str) -> String {
    inst.resource_scope(|inst, st: &mut BuildState| st.run_command(inst, player, cmd))
        .unwrap()
        .unwrap_or_else(|e| panic!("command `{cmd}` failed: {e}"))
}

#[test]
fn pattern_mask_and_selection_ops() {
    let mut inst = build_instance();
    let p = attach(&mut inst, "Builder1");

    // Weighted pattern & mask parsing.
    let pat = BlockPattern::parse("50%stone,50%cobblestone", inst.block_table()).unwrap();
    let mut rng = 42u64;
    let stone = inst.block_table().state("minecraft:stone", &[]).unwrap();
    let cobble = inst.block_table().state("minecraft:cobblestone", &[]).unwrap();
    let glass = inst.block_table().state("minecraft:glass", &[]).unwrap();
    for _ in 0..20 {
        let s = pat.sample(&mut rng);
        assert!(s == stone || s == cobble);
    }
    let m_not_air = BlockMask::parse("!air", inst.block_table()).unwrap();
    assert!(!m_not_air.matches(BlockState::AIR, inst.block_table()));
    assert!(m_not_air.matches(stone, inst.block_table()));

    // Selection via wooden axe wand + expand/contract/shift.
    let axe = inst.item_table().get("wooden_axe").unwrap();
    inst.inventory_mut(p).unwrap().items[0] = ItemStack::new(axe, 1);
    inst.inventory_mut(p).unwrap().selected = 0;

    let mut left = Interact {
        player: p,
        action: InteractAction::LeftClickBlock,
        pos: Some(BlockPos::new(10, 70, 10)),
        face: 1,
        hand: 0,
        cancelled: false,
    };
    inst.fire(&mut left);
    assert!(left.cancelled);
    let mut right = Interact {
        player: p,
        action: InteractAction::RightClickBlock,
        pos: Some(BlockPos::new(12, 72, 12)),
        face: 1,
        hand: 0,
        cancelled: false,
    };
    inst.fire(&mut right);
    assert!(right.cancelled);

    assert_eq!(inst.resource::<BuildState>().unwrap().selections[&p].volume(), 27);
    run(&mut inst, p, "//expand 1 up");
    assert_eq!(inst.resource::<BuildState>().unwrap().selections[&p].volume(), 36);
    run(&mut inst, p, "//contract 1 up");
    assert_eq!(inst.resource::<BuildState>().unwrap().selections[&p].volume(), 27);
    run(&mut inst, p, "//shift 1 east");

    // //set, //replace, //walls, //faces, //count, //distr, //undo, //redo.
    run(&mut inst, p, "//set stone");
    assert_eq!(inst.block(BlockPos::new(12, 71, 11)), stone);
    assert!(run(&mut inst, p, "//count stone").contains("27"));

    run(&mut inst, p, "//replace stone glass");
    assert_eq!(inst.block(BlockPos::new(12, 71, 11)), glass);

    run(&mut inst, p, "//undo");
    assert_eq!(inst.block(BlockPos::new(12, 71, 11)), stone);
    run(&mut inst, p, "//redo");
    assert_eq!(inst.block(BlockPos::new(12, 71, 11)), glass);

    run(&mut inst, p, "//set air");
    run(&mut inst, p, "//walls cobblestone");
    assert_eq!(inst.block(BlockPos::new(11, 71, 10)), cobble);
    assert_eq!(inst.block(BlockPos::new(12, 71, 11)), BlockState::AIR);

    run(&mut inst, p, "//faces cobblestone");
    assert_eq!(inst.block(BlockPos::new(12, 73, 11)), cobble);
    assert_eq!(inst.block(BlockPos::new(12, 72, 11)), BlockState::AIR);

    // //move & //stack
    inst.resource_scope(|_, st: &mut BuildState| {
        st.set_pos1(p, BlockPos::new(20, 70, 20));
        st.set_pos2(p, BlockPos::new(20, 70, 20));
    });
    run(&mut inst, p, "//set stone");
    run(&mut inst, p, "//stack 2 east");
    assert_eq!(inst.block(BlockPos::new(21, 70, 20)), stone);
    assert_eq!(inst.block(BlockPos::new(22, 70, 20)), stone);
    run(&mut inst, p, "//move 3 up");
    assert_eq!(inst.block(BlockPos::new(20, 70, 20)), BlockState::AIR);
    assert_eq!(inst.block(BlockPos::new(20, 73, 20)), stone);
    assert!(run(&mut inst, p, "//distr").contains("블록 분포:"));
}

#[test]
fn clipboard_rotate_flip_and_schem_roundtrip() {
    let mut inst = build_instance();
    let p = attach(&mut inst, "Builder2");

    // Verify rotate_state & flip_state directional properties directly.
    let north_stair = inst
        .block_table()
        .state("minecraft:oak_stairs", &[("facing".into(), "north".into())])
        .unwrap();
    let east_stair = inst
        .block_table()
        .state("minecraft:oak_stairs", &[("facing".into(), "east".into())])
        .unwrap();
    let west_stair = inst
        .block_table()
        .state("minecraft:oak_stairs", &[("facing".into(), "west".into())])
        .unwrap();
    assert_eq!(rotate_state(inst.block_table(), north_stair, 90), east_stair);
    assert_eq!(flip_state(inst.block_table(), east_stair, 'x'), west_stair);

    let stone = inst.block_table().state("minecraft:stone", &[]).unwrap();
    inst.place(BlockPos::new(30, 70, 30), north_stair);
    inst.place(BlockPos::new(31, 70, 30), stone);
    inst.teleport(p, [30.5, 70.0, 30.5], Some((0.0, 0.0)));
    inst.resource_scope(|_, st: &mut BuildState| {
        st.set_pos1(p, BlockPos::new(30, 70, 30));
        st.set_pos2(p, BlockPos::new(31, 70, 30));
    });

    run(&mut inst, p, "//copy");
    run(&mut inst, p, "//rotate 90");
    run(&mut inst, p, "//schem save my_stairs");
    assert!(run(&mut inst, p, "//schem list").contains("my_stairs"));

    run(&mut inst, p, "//cut");
    assert_eq!(inst.block(BlockPos::new(30, 70, 30)), BlockState::AIR);

    run(&mut inst, p, "//schem load my_stairs");
    inst.teleport(p, [40.5, 70.0, 40.5], Some((0.0, 0.0)));
    run(&mut inst, p, "//paste -a");
    // Rotated 90° clockwise from north (+x -> +z): stair at (40,70,40) faces east, stone at (40,70,41).
    assert_eq!(inst.block(BlockPos::new(40, 70, 40)), east_stair);
    assert_eq!(inst.block(BlockPos::new(40, 70, 41)), stone);

    // Flip X and paste elsewhere.
    run(&mut inst, p, "//flip east");
    inst.teleport(p, [50.5, 70.0, 50.5], Some((0.0, 0.0)));
    run(&mut inst, p, "//paste");
    assert_eq!(inst.block(BlockPos::new(50, 70, 50)), west_stair);
}

#[test]
fn connections_corners_hinges_and_rails_turn_with_the_clipboard() {
    let inst = build_instance();
    let blocks = inst.block_table();
    let state = |name: &str, props: &[(&str, &str)]| {
        let props: Vec<(String, String)> = props
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        blocks.state(&format!("minecraft:{name}"), &props).unwrap()
    };
    let fence = state("oak_fence", &[("north", "true"), ("east", "true")]);
    let turned = state("oak_fence", &[("east", "true"), ("south", "true")]);
    assert_eq!(rotate_state(blocks, fence, 90), turned);
    assert_eq!(rotate_state(blocks, fence, 360), fence);
    let mirrored = state("oak_fence", &[("north", "true"), ("west", "true")]);
    assert_eq!(flip_state(blocks, fence, 'x'), mirrored);
    let wall = state("cobblestone_wall", &[("north", "tall"), ("west", "low")]);
    let turned = state("cobblestone_wall", &[("east", "tall"), ("north", "low")]);
    assert_eq!(rotate_state(blocks, wall, 90), turned);

    let rails = [
        ("north_south", "east_west", "north_south"),
        ("ascending_east", "ascending_south", "ascending_west"),
        ("south_east", "south_west", "south_west"),
        ("north_east", "south_east", "north_west"),
    ];
    for (shape, turned, mirrored) in rails {
        let rail = |shape| state("rail", &[("shape", shape)]);
        assert_eq!(rotate_state(blocks, rail(shape), 90), rail(turned), "{shape}");
        assert_eq!(flip_state(blocks, rail(shape), 'x'), rail(mirrored), "{shape}");
    }

    let corner = state("oak_stairs", &[("facing", "north"), ("shape", "inner_left")]);
    let mirrored = state("oak_stairs", &[("facing", "north"), ("shape", "inner_right")]);
    assert_eq!(flip_state(blocks, corner, 'x'), mirrored);
    let door = state("oak_door", &[("facing", "east"), ("hinge", "left")]);
    let mirrored = state("oak_door", &[("facing", "west"), ("hinge", "right")]);
    assert_eq!(flip_state(blocks, door, 'x'), mirrored);
    let sign = state("oak_sign", &[("rotation", "4")]);
    assert_eq!(
        flip_state(blocks, sign, 'x'),
        state("oak_sign", &[("rotation", "12")])
    );
    // Turning four times or mirroring twice changes nothing, whatever the block.
    for (n, info) in blocks.blocks.iter().enumerate() {
        let Some(st) = blocks.state(&info.name, &[]) else {
            continue;
        };
        let round = (0..4).fold(st, |s, _| rotate_state(blocks, s, 90));
        assert_eq!(round, st, "{n} {}", info.name);
        for axis in ['x', 'z'] {
            let twice = flip_state(blocks, flip_state(blocks, st, axis), axis);
            assert_eq!(twice, st, "{} along {axis}", info.name);
        }
    }
}

#[test]
fn shapes_brushes_physics_toggle_and_map_save() {
    let mut inst = build_instance();
    let p = attach(&mut inst, "Builder3");
    let stone = inst.block_table().state("minecraft:stone", &[]).unwrap();
    let oak = inst.block_table().state("minecraft:oak_planks", &[]).unwrap();

    // Shapes around player anchor.
    inst.teleport(p, [60.5, 75.0, 60.5], Some((0.0, 0.0)));
    run(&mut inst, p, "//sphere stone 2");
    assert_eq!(inst.block(BlockPos::new(60, 75, 60)), stone);
    assert_eq!(inst.block(BlockPos::new(62, 75, 60)), stone);

    inst.teleport(p, [75.5, 75.0, 75.5], Some((0.0, 0.0)));
    run(&mut inst, p, "//cyl oak_planks 2 2");
    assert_eq!(inst.block(BlockPos::new(75, 76, 75)), oak);

    inst.teleport(p, [90.5, 75.0, 90.5], Some((0.0, 0.0)));
    run(&mut inst, p, "//pyramid stone 3");
    assert_eq!(inst.block(BlockPos::new(90, 77, 90)), stone);

    // Sphere brush + mask on blaze rod.
    let rod = inst.item_table().get("blaze_rod").unwrap();
    inst.inventory_mut(p).unwrap().items[0] = ItemStack::new(rod, 1);
    inst.inventory_mut(p).unwrap().selected = 0;
    run(&mut inst, p, "/brush sphere oak_planks 1");
    run(&mut inst, p, "/mask air");
    let mut brush_click = Interact {
        player: p,
        action: InteractAction::RightClickBlock,
        pos: Some(BlockPos::new(100, 75, 100)),
        face: 1,
        hand: 0,
        cancelled: false,
    };
    inst.fire(&mut brush_click);
    assert_eq!(inst.block(BlockPos::new(100, 76, 100)), oak);

    // Physics toggle on/off.
    assert!(inst.physics_enabled());
    run(&mut inst, p, "/build physics off");
    assert!(!inst.physics_enabled());
    run(&mut inst, p, "/build physics on");
    assert!(inst.physics_enabled());

    // /map save writes a readable Slime v13 file preserving placed blocks!
    let msg = run(&mut inst, p, "/map save custom_arena");
    assert!(msg.contains("custom_arena.slime"));
    let map_path = inst
        .resource::<BuildState>()
        .unwrap()
        .maps_dir
        .join("custom_arena.slime");
    let raw = std::fs::read(&map_path).expect("read saved slime");
    let decoded = mc_world::slime::read(&raw).expect("decode saved slime");
    let biome = |_: &str| Some(0);
    let tpl = mc_world::chunk::Template::from_raw(
        "custom_arena",
        &decoded.chunks,
        mc_world::chunk::Dimension::OVERWORLD,
        inst.block_table(),
        &biome,
        0,
    )
    .unwrap();
    assert_eq!(tpl.instantiate().block(60, 75, 60), stone);
    assert_eq!(tpl.instantiate().block(90, 77, 90), stone);
}

#[test]
fn build_bounds_masks_shapes_schematics_flags_and_leave_cleanup() {
    let mut inst = build_instance();
    let p = attach(&mut inst, "BuilderGuard");

    // 1. i32 overflow cannot wrap volume to 0 or bypass MAX_EDIT_BLOCKS.
    let wide_1d = game_build::region::Cuboid {
        pos1: Some(BlockPos::new(i32::MIN, 0, 0)),
        pos2: Some(BlockPos::new(i32::MAX, 0, 0)),
    };
    assert_eq!(wide_1d.checked_volume(), Some(4_294_967_296));
    let huge_3d = game_build::region::Cuboid {
        pos1: Some(BlockPos::new(i32::MIN, i32::MIN, i32::MIN)),
        pos2: Some(BlockPos::new(i32::MAX, i32::MAX, i32::MAX)),
    };
    assert_eq!(huge_3d.checked_volume(), None);
    assert_eq!(huge_3d.volume(), usize::MAX);
    inst.resource_scope(|_, st: &mut BuildState| {
        st.set_pos1(p, BlockPos::new(i32::MIN, 64, 0));
        st.set_pos2(p, BlockPos::new(i32::MAX, 64, 0));
    });
    assert!(
        inst.resource_scope(|inst, st: &mut BuildState| st.run_command(inst, p, "//set stone"))
            .unwrap()
            .is_err()
    );

    // 2. Shapes and brushes enforce MAX_EDIT_BLOCKS atomically without modifying blocks.
    inst.teleport(p, [120.5, 80.0, 120.5], Some((0.0, 0.0)));
    for cmd in [
        "//sphere stone 50",
        "//cyl stone 64 128",
        "//pyramid stone 60",
        "/brush sphere stone 50",
    ] {
        assert!(
            inst.resource_scope(|inst, st: &mut BuildState| st.run_command(inst, p, cmd))
                .unwrap()
                .is_err(),
            "{cmd} should fail max edit limit"
        );
    }
    assert_eq!(inst.block(BlockPos::new(120, 80, 120)), BlockState::AIR);

    // 3. BlockMask: negated AND, bracketed property commas, and #existing excluding cave_air/void_air.
    let stone = inst.block_table().state("minecraft:stone", &[]).unwrap();
    let dirt = inst.block_table().state("minecraft:dirt", &[]).unwrap();
    let oak = inst.block_table().state("minecraft:oak_planks", &[]).unwrap();
    let cave_air = inst.block_table().state("minecraft:cave_air", &[]).unwrap();
    let void_air = inst.block_table().state("minecraft:void_air", &[]).unwrap();
    let stair_nt = inst
        .block_table()
        .state(
            "minecraft:oak_stairs",
            &[("facing".into(), "north".into()), ("half".into(), "top".into())],
        )
        .unwrap();

    let negated = BlockMask::parse("!stone,!dirt", inst.block_table()).unwrap();
    assert!(!negated.matches(stone, inst.block_table()));
    assert!(!negated.matches(dirt, inst.block_table()));
    assert!(negated.matches(oak, inst.block_table()));

    let prop_mask = BlockMask::parse("oak_stairs[facing=north,half=top]", inst.block_table()).unwrap();
    assert!(prop_mask.matches(stair_nt, inst.block_table()));
    assert!(!prop_mask.matches(stone, inst.block_table()));

    let existing = BlockMask::parse("#existing", inst.block_table()).unwrap();
    assert!(!existing.matches(BlockState::AIR, inst.block_table()));
    assert!(!existing.matches(cave_air, inst.block_table()));
    assert!(!existing.matches(void_air, inst.block_table()));
    assert!(existing.matches(stone, inst.block_table()));

    // 4. Schematic u16 guard & length validation.
    let too_wide = game_build::region::Clipboard {
        size: [70_000, 1, 1],
        offset: [0, 0, 0],
        blocks: Vec::new(),
    };
    assert!(too_wide.to_schematic(inst.block_table()).is_err());
    let mut bad_schem = mc_world::schem::Schematic {
        version: 3,
        width: 2,
        height: 2,
        length: 2,
        offset: [0, 0, 0],
        palette: vec![mc_world::raw::BlockStateName::air()],
        blocks: vec![0; 4], // mismatch vs 2*2*2=8
        block_entities: Vec::new(),
        entities: Vec::new(),
    };
    assert!(game_build::region::Clipboard::from_schematic(&bad_schem, inst.block_table()).is_err());
    bad_schem.blocks = vec![0; 8];
    assert!(game_build::region::Clipboard::from_schematic(&bad_schem, inst.block_table()).is_ok());

    // 5. -a flag parsed anywhere in //move and //stack without resetting count to 1.
    inst.place(BlockPos::new(130, 80, 130), stone);
    inst.place(BlockPos::new(131, 80, 130), BlockState::AIR);
    inst.resource_scope(|_, st: &mut BuildState| {
        st.set_pos1(p, BlockPos::new(130, 80, 130));
        st.set_pos2(p, BlockPos::new(131, 80, 130));
    });
    run(&mut inst, p, "//stack -a 2 east");
    assert_eq!(inst.block(BlockPos::new(132, 80, 130)), stone);
    assert_eq!(inst.block(BlockPos::new(134, 80, 130)), stone);
    run(&mut inst, p, "//move -a 3 up");
    assert_eq!(inst.block(BlockPos::new(130, 80, 130)), BlockState::AIR);
    assert_eq!(inst.block(BlockPos::new(130, 83, 130)), stone);

    // 6. Detaching cleans player entries from BuildState.
    inst.push_input(InMsg::Disconnected { player: p });
    inst.drain();
    let st = inst.resource::<BuildState>().unwrap();
    assert!(!st.selections.contains_key(&p));
    assert!(!st.clipboards.contains_key(&p));
    assert!(!st.history.contains_key(&p));
    assert!(st.brushes.keys().all(|&(u, _)| u != p));
}

#[test]
fn overflowing_clipboard_and_shape_coordinates_are_rejected() {
    use game_build::ops::{ShapeOpts, apply_smooth, make_cylinder, make_pyramid, make_sphere};
    use game_build::region::Clipboard;

    let mut inst = build_instance();
    let p = attach(&mut inst, "BuilderOverflow");
    let stone = inst.block_table().state("minecraft:stone", &[]).unwrap();

    // Clipboard paste/rotate/flip must report overflow instead of panicking or wrapping.
    inst.resource_scope(|_, st: &mut BuildState| {
        st.clipboards.insert(
            p,
            Clipboard {
                size: [1, 1, 1],
                offset: [i32::MAX, 0, 0],
                blocks: vec![stone],
            },
        );
    });
    inst.teleport(p, [1.5, 80.0, 1.5], Some((0.0, 0.0)));
    assert!(
        inst.resource_scope(|inst, st: &mut BuildState| st.run_command(inst, p, "//paste"))
            .unwrap()
            .is_err()
    );

    inst.resource_scope(|_, st: &mut BuildState| {
        let cb = st.clipboards.get_mut(&p).unwrap();
        cb.size = [1, 1, 2];
        cb.offset = [0, 0, i32::MAX];
        cb.blocks = vec![BlockState::AIR; 2];
    });
    assert!(
        inst.resource_scope(|inst, st: &mut BuildState| st.run_command(inst, p, "//rotate 90"))
            .unwrap()
            .is_err()
    );

    inst.resource_scope(|_, st: &mut BuildState| {
        let cb = st.clipboards.get_mut(&p).unwrap();
        cb.size = [2, 1, 1];
        cb.offset = [i32::MAX, 0, 0];
        cb.blocks = vec![BlockState::AIR; 2];
    });
    assert!(
        inst.resource_scope(|inst, st: &mut BuildState| st.run_command(inst, p, "//flip east"))
            .unwrap()
            .is_err()
    );

    // Shape centers whose bounding boxes exceed i32 are rejected before editing blocks.
    let pat = BlockPattern::parse("stone", inst.block_table()).unwrap();
    let mut rng = 7u64;
    assert!(
        make_sphere(
            &mut inst,
            BlockPos::new(i32::MAX, 64, 0),
            &pat,
            2,
            false,
            None,
            &mut rng
        )
        .is_err()
    );
    assert!(
        make_cylinder(
            &mut inst,
            BlockPos::new(0, i32::MAX, 0),
            &pat,
            2,
            2,
            ShapeOpts::default(),
            &mut rng
        )
        .is_err()
    );
    assert!(make_pyramid(&mut inst, BlockPos::new(0, 0, i32::MIN), &pat, 2, false, &mut rng).is_err());
    inst.teleport(p, [i32::MAX as f64, 70.0, 0.5], Some((0.0, 0.0)));
    assert!(
        inst.resource_scope(|inst, st: &mut BuildState| st.run_command(inst, p, "//sphere stone 2"))
            .unwrap()
            .is_err()
    );

    // Smooth brush clamps extreme centers with saturating arithmetic (no panic).
    let delta = apply_smooth(&mut inst, BlockPos::new(i32::MAX, 70, 0), 1, None);
    assert!(delta.changes.is_empty());
}

#[test]
fn undo_history_is_bounded_in_steps_and_blocks() {
    use game_build::region::{EditDelta, MAX_EDIT_BLOCKS, MAX_UNDO_BLOCKS, MAX_UNDO_HISTORY, UndoStack};
    let air = mc_data::blocks::BlockState::AIR;
    let edit = |n: usize| EditDelta {
        changes: vec![(BlockPos::new(0, 300, 0), air, air); n],
    };
    let mut history = UndoStack::default();
    for _ in 0..MAX_UNDO_HISTORY + 5 {
        history.push(edit(1));
    }
    assert_eq!(history.len(), MAX_UNDO_HISTORY);
    for _ in 0..MAX_UNDO_HISTORY {
        history.push(edit(MAX_EDIT_BLOCKS));
    }
    assert_eq!(history.len(), MAX_UNDO_BLOCKS / MAX_EDIT_BLOCKS);
    history.push(edit(1));
    assert!(!history.is_empty(), "the last edit can always be undone");
}

#[test]
fn a_brush_strokes_once_per_click() {
    let mut inst = build_instance();
    let p = attach(&mut inst, "Painter");
    let rod = inst.item_table().get("blaze_rod").unwrap();
    inst.inventory_mut(p).unwrap().items[0] = ItemStack::new(rod, 1);
    inst.inventory_mut(p).unwrap().selected = 0;
    run(&mut inst, p, "/brush sphere stone 1");
    // The client sends the block click, the item use and both again for the other hand.
    for (action, hand) in [
        (InteractAction::RightClickBlock, 0),
        (InteractAction::RightClickAir, 0),
        (InteractAction::RightClickBlock, 1),
        (InteractAction::RightClickAir, 1),
    ] {
        inst.fire(&mut Interact {
            player: p,
            action,
            pos: Some(BlockPos::new(100, 90 + 5 * hand, 100)),
            face: 1,
            hand,
            cancelled: false,
        });
    }
    let steps = |inst: &Instance| inst.resource::<BuildState>().unwrap().history[&p].len();
    assert_eq!(steps(&inst), 1);
    inst.tick();
    inst.fire(&mut Interact {
        player: p,
        action: InteractAction::RightClickBlock,
        pos: Some(BlockPos::new(100, 110, 100)),
        face: 1,
        hand: 0,
        cancelled: false,
    });
    assert_eq!(steps(&inst), 2);
}

#[test]
fn only_admins_build_on_the_network() {
    use platform_db::ranks::Rank;
    let content = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let messages = platform_ui::lang::Messages::load_dir(&content.join("lang")).unwrap();
    let hub = meteus_hub::runtime::build(std::sync::Arc::new(messages), ["build"].into_iter());
    let mut services = meteus_sim::Services::default();
    services.insert(hub.clone());
    let ctx = sim_ctx();
    let mut inst = Instance::new_with_services(
        ctx,
        "build",
        ctx.maps.template("lobby2").unwrap(),
        ([0.5, 65.0, 0.5], 0.0),
        &game_build::setup(),
        std::sync::Arc::new(services),
    );
    let guest = attach(&mut inst, "Guest");
    assert_eq!(inst.game_mode(guest), Some(2));
    inst.execute_command(guest, "/pos1");
    assert!(inst.resource::<BuildState>().unwrap().selections.is_empty());
    let stone = inst.block_table().state("minecraft:stone", &[]).unwrap();
    let place = |inst: &mut Instance, player| {
        let mut ev = meteus_sim::hooks::BlockPlace {
            player,
            pos: BlockPos::new(0, 80, 0),
            state: stone,
            against: BlockPos::new(0, 79, 0),
            hand: 0,
            cancelled: false,
        };
        inst.fire(&mut ev);
        !ev.cancelled
    };
    assert!(!place(&mut inst, guest));

    {
        let mut hub = hub.lock();
        hub.attach(guest, "Guest", "build");
        hub.profile_mut(guest).unwrap().ranks = vec![platform_db::ranks::RankGrant {
            rank: Rank::Admin,
            source: "test".into(),
            granted_by: None,
            expires_at_ms: None,
        }];
    }
    inst.execute_command(guest, "/pos1");
    assert_eq!(inst.resource::<BuildState>().unwrap().selections.len(), 1);
    assert!(place(&mut inst, guest));
}
