//! Lobby parkour: the course parkour (`Parkours.java`) and the endless parkour (`Endless.java`)
//! of the lobby world. Plate contact is detected from the block the player's feet occupy when they
//! enter it (the v7 simulation has no `PlayerInteractEvent(PHYSICAL)`); server teleports of a
//! running player are approximated by a position jump check on tick (no `PlayerTeleportEvent`).

use crate::LobbyState;
use mc_data::blocks::BlockState;
use mc_nbt::{Compound, Tag};
use mc_proto::packets::inventory::ClickType;
use mc_text::minimessage::Placeholder;
use mc_text::{Component, Named};
use mc_types::BlockPos;
use meteus_hub::runtime::{SharedHub, now_ms};
use meteus_sim::commands::{Parsed, Parser, ROOT};
use meteus_sim::hooks::{self as hk, CommandFn, Priority, Registry};
use meteus_sim::instance::Instance;
use meteus_sim::item::{Comp, CompKind, ItemStack};
use platform_ui::lang::Messages;
use platform_ui::parkour::{
    EndlessArea, EndlessConfig, ParkourCourse, ParkourPoint, ParkourService, format_seconds,
};
use std::collections::HashMap;
use std::sync::Arc;
use uuid::Uuid;

/// `Parkours.FALL`: falling this far below the last checkpoint sends the player back.
const FALL: f64 = 3.0;
/// `Parkours.CONFIRM_MS`: the two-click confirmation window of the parkour items.
const CONFIRM_MS: i64 = 3_000;
/// `Parkours.once`: repeated plate notices are throttled for three seconds.
const NOTICE_MS: i64 = 3_000;
/// Grace period after one of our own teleports before the jump check reacts.
const TELEPORT_GRACE_MS: i64 = 500;
/// `Parkours`: checkpoint / reset / quit item slots.
pub const SLOT_CHECKPOINT: usize = 4;
pub const SLOT_RESET: usize = 5;
pub const SLOT_QUIT: usize = 6;
/// `Endless`: block selector and quit item slots.
pub const SLOT_ENDLESS_BLOCKS: usize = 4;
pub const SLOT_ENDLESS_QUIT: usize = 8;
/// The endless block selector chest (3 rows).
pub const BLOCKS_MENU_ROWS: u8 = 3;
pub const SLOT_BLOCKS_RANDOM: usize = 0;
pub const SLOT_BLOCKS_CLOSE: usize = 18;

const COURSE_ITEM_TAG: &str = "meteus_parkour_item";
const ENDLESS_ITEM_TAG: &str = "meteus_endless_item";

#[derive(Clone, Debug)]
pub struct CourseRun {
    pub course_id: String,
    pub started_ms: i64,
    pub checkpoint: usize,
    last_pos: [f64; 3],
    grace_until_ms: i64,
}

#[derive(Clone, Debug)]
pub struct EndlessState {
    pub area_id: String,
    pub score: i32,
    pub best: i32,
    pub palette: Option<String>,
    pub jumps: Vec<[i32; 3]>,
    pub ys: Vec<i32>,
    pub last_move_ms: i64,
    teleport_until_tick: u64,
    saved_items: Vec<ItemStack>,
    saved_selected: usize,
}

/// Per-instance parkour state of the lobby world.
#[derive(Debug, Default)]
pub struct ParkourRuntime {
    pub service: ParkourService,
    pub world: String,
    pub runs: HashMap<Uuid, CourseRun>,
    pub endless: HashMap<Uuid, EndlessState>,
    pub chosen_palette: HashMap<Uuid, String>,
    confirm: HashMap<Uuid, HashMap<String, i64>>,
    notice: HashMap<Uuid, i64>,
    stepped_off: HashMap<Uuid, [i32; 3]>,
    blocks_menu: HashMap<Uuid, i32>,
    /// Gives the lobby's own hotbar back after a run (`None`: the one of this crate's lobbies).
    pub hotbar: Option<fn(&mut Instance, Uuid)>,
}

impl ParkourRuntime {
    /// Loads `parkour.json` / `parkour-endless.json` for `world`.
    pub fn load(content_dir: &std::path::Path, world: &str) -> Result<Self, String> {
        Ok(Self {
            service: ParkourService::load(content_dir)?,
            world: world.to_owned(),
            ..Self::default()
        })
    }
}

/// The parkour of a lobby that another game runs: its courses with their plates, without the
/// holograms, which [`labels`] lists.
pub fn furnish(inst: &mut Instance, world: &str, hotbar: fn(&mut Instance, Uuid)) {
    match ParkourRuntime::load(&crate::find_content_dir(), world) {
        Ok(rt) => {
            let hotbar = Some(hotbar);
            inst.insert_resource(ParkourRuntime { hotbar, ..rt });
        }
        Err(e) => tracing::warn!("failed to load parkour configs: {e}"),
    }
}

/// The texts over the plates of the courses here.
pub fn labels(inst: &Instance) -> Vec<([f64; 3], Component)> {
    let (Some(rt), Some(m)) = (inst.resource::<ParkourRuntime>(), messages(inst)) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for c in rt.service.courses.iter().filter(|c| c.world == rt.world) {
        let mut over = |p: &ParkourPoint, key: &str, args: &[(&str, Placeholder)]| {
            let name = Component::text(c.name.as_str()).color(Named::Blue).bold(true);
            let text = name.append(Component::text("\n")).append(m.get(key, args));
            let at = [f64::from(p.x) + 0.5, f64::from(p.y) + 2.2, f64::from(p.z) + 0.5];
            out.push((at, text));
        };
        over(&c.start, "parkour.holo.start", &[]);
        over(&c.end, "parkour.holo.end", &[]);
        for (i, p) in c.checkpoints.iter().enumerate() {
            let n = [("n", Placeholder::Text((i + 1).to_string()))];
            over(p, "parkour.holo.checkpoint", &n);
        }
    }
    out
}

pub fn install(reg: &mut Registry) {
    reg.hooks.player_move.on(on_move);
    reg.hooks.interact.add(Priority::Normal, false, on_interact);
    reg.hooks.inventory_click.on(on_inventory_click);
    reg.hooks.leave.on(on_leave);
    reg.hooks.toggle_flight.on(on_toggle_flight);
    reg.hooks.tick.on(on_tick);

    let t = &mut reg.commands;
    // `/parkour` (alias `파쿠르`) — course checkpoint/reset/leave, endless parkour, leaderboard.
    for name in ["parkour", "파쿠르"] {
        let root = t.literal(ROOT, name);
        t.executes(root, CommandFn(cmd_help));
        for (sub, f) in [
            (
                "checkpoint",
                CommandFn(cmd_checkpoint as fn(&mut Instance, Uuid, &Parsed<CommandFn>)),
            ),
            ("reset", CommandFn(cmd_reset)),
            ("leave", CommandFn(cmd_leave)),
            ("leaderboard", CommandFn(cmd_leaderboard)),
        ] {
            let node = t.literal(root, sub);
            t.executes(node, f);
        }
        let endless = t.literal(root, "endless");
        t.executes(endless, CommandFn(cmd_endless));
        let area = t.argument(endless, "area", Parser::Word);
        t.executes(area, CommandFn(cmd_endless_area));
    }
}

/// The texts of the lobby, else of the network.
fn messages(inst: &Instance) -> Option<Arc<Messages>> {
    match inst.resource::<LobbyState>() {
        Some(state) => Some(state.messages.clone()),
        None => inst.service::<SharedHub>().map(|h| h.lock().messages.clone()),
    }
}

pub fn in_endless(inst: &Instance, player: Uuid) -> bool {
    inst.resource::<ParkourRuntime>()
        .is_some_and(|rt| rt.endless.contains_key(&player))
}

/// On a course or in an endless run.
pub fn active(inst: &Instance, player: Uuid) -> bool {
    inst.resource::<ParkourRuntime>()
        .is_some_and(|rt| rt.runs.contains_key(&player) || rt.endless.contains_key(&player))
}

fn floor_pos(p: [f64; 3]) -> [i32; 3] {
    [p[0].floor() as i32, p[1].floor() as i32, p[2].floor() as i32]
}

fn block_name(inst: &Instance, pos: [i32; 3]) -> String {
    let state = inst.block(BlockPos::new(pos[0], pos[1], pos[2]));
    inst.block_table().block_of(state).name.clone()
}

fn say(inst: &Instance, player: Uuid, key: &str, args: &[(&str, Placeholder)]) {
    if let Some(m) = messages(inst) {
        inst.send_message(player, &m.get(key, args));
    }
}

fn hud_text(inst: &mut Instance, player: Uuid, key: &str, args: &[(&str, Placeholder)]) {
    let Some(text) = messages(inst).map(|m| m.get(key, args)) else {
        return;
    };
    if let Some(mut hud) = inst.hud(player) {
        hud.action_bar(&text);
    }
}

fn next_rand() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};
    static STATE: AtomicU64 = AtomicU64::new(0x9E37_79B9_7F4A_7C15);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let mut x = nanos.wrapping_add(STATE.fetch_add(0x9E37_79B9_7F4A_7C15, Ordering::Relaxed)) | 1;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    x
}

/// `ThreadLocalRandom.nextInt(lo, hi)` (half-open; `None` when the range is empty).
fn rand_between(lo: i32, hi: i32) -> Option<i32> {
    if hi <= lo {
        return None;
    }
    Some(lo + (next_rand() % (hi - lo) as u64) as i32)
}

fn clear_at(inst: &Instance, pos: [i32; 3]) -> bool {
    for dy in -2..=3 {
        let state = inst.block(BlockPos::new(pos[0], pos[1] + dy, pos[2]));
        if !inst.block_table().info(state).is_air {
            return false;
        }
    }
    true
}

fn tagged_item(
    inst: &Instance,
    material: &str,
    name: Component,
    lore: Option<Component>,
    tag_key: &str,
    tag_val: &str,
) -> ItemStack {
    let id = inst.item_table().get(material).unwrap_or_default();
    let mut nbt = Compound::new();
    nbt.insert(tag_key, Tag::String(tag_val.to_owned()));
    let mut stack = ItemStack::new(id, 1)
        .with(Comp::ItemName(name))
        .with(Comp::CustomData(nbt));
    if let Some(lore) = lore {
        stack = stack.with(meteus_hub::minigame::lore([lore]));
    }
    stack
}

fn item_tag(inst: &Instance, player: Uuid, tag_key: &str) -> Option<String> {
    let inv = inst.inventory(player)?;
    let stack = inv.selected_item();
    let Some(Comp::CustomData(nbt)) = stack.get(CompKind::CustomData) else {
        return None;
    };
    nbt.get_str(tag_key).map(str::to_owned)
}

// ========================================================================= Course parkour

/// `Parkours.once`: a plate message that would repeat every tick is sent once per 3 seconds.
fn once(inst: &Instance, rt: &mut ParkourRuntime, player: Uuid, key: &str) {
    let now = now_ms();
    let last = rt.notice.get(&player).copied();
    if last.is_some_and(|t| now - t < NOTICE_MS) {
        return;
    }
    rt.notice.insert(player, now);
    say(inst, player, key, &[]);
}

fn course_teleport(inst: &mut Instance, rt: &mut ParkourRuntime, player: Uuid, point: &ParkourPoint) {
    let (pos, rot) = point.at();
    inst.teleport(player, pos, Some(rot));
    if let Some(run) = rt.runs.get_mut(&player) {
        run.last_pos = pos;
        run.grace_until_ms = now_ms() + TELEPORT_GRACE_MS;
    }
}

fn last_point<'a>(course: &'a ParkourCourse, run: &CourseRun) -> &'a ParkourPoint {
    if run.checkpoint == 0 {
        &course.start
    } else {
        &course.checkpoints[run.checkpoint - 1]
    }
}

fn restart_point<'a>(course: &'a ParkourCourse, run: &CourseRun) -> &'a ParkourPoint {
    if run.checkpoint == 0 {
        &course.restart
    } else {
        &course.checkpoints[run.checkpoint - 1]
    }
}

fn start_course(inst: &mut Instance, rt: &mut ParkourRuntime, player: Uuid, course: &ParkourCourse) {
    if let Some(waiting) = rt.stepped_off.get(&player)
        && course.start.matches_block(*waiting)
    {
        return;
    }
    if let Some(run) = rt.runs.get(&player) {
        if run.course_id != course.id {
            once(inst, rt, player, "parkour.already");
            return;
        }
        if now_ms() - run.started_ms < 1_000 {
            return; // still standing on the plate
        }
        let run = rt.runs.get_mut(&player).expect("run checked above");
        run.started_ms = now_ms();
        run.checkpoint = 0;
        say(inst, player, "parkour.restarted", &[]);
        meteus_hub::sound::click(inst, player);
        return;
    }
    if rt.endless.contains_key(&player) {
        once(inst, rt, player, "parkour.already");
        return;
    }
    if !matches!(inst.game_mode(player), Some(0 | 2)) {
        return;
    }
    let start_pos = inst.position(player).unwrap_or([0.0; 3]);
    rt.runs.insert(
        player,
        CourseRun {
            course_id: course.id.clone(),
            started_ms: now_ms(),
            checkpoint: 0,
            last_pos: start_pos,
            grace_until_ms: now_ms() + TELEPORT_GRACE_MS,
        },
    );
    inst.set_flying(player, false);
    inst.set_allow_flight(player, false);
    inst.clear_player_effects(player);
    if let Some(inv) = inst.inventory_mut(player) {
        for slot in 0..8 {
            inv.items[slot] = ItemStack::EMPTY;
        }
    }
    give_course_items(inst, player);
    say(
        inst,
        player,
        "parkour.started",
        &[("name", Placeholder::Text(course.name.clone()))],
    );
    meteus_hub::sound::success(inst, player);
}

fn give_course_items(inst: &mut Instance, player: Uuid) {
    let Some(messages) = messages(inst) else {
        return;
    };
    let items = [
        (
            SLOT_CHECKPOINT,
            "minecraft:light_weighted_pressure_plate",
            "parkour.item.checkpoint",
            "checkpoint",
        ),
        (SLOT_RESET, "minecraft:oak_door", "parkour.item.reset", "reset"),
        (SLOT_QUIT, "minecraft:red_bed", "parkour.item.quit", "quit"),
    ];
    let lore = messages.get("parkour.item.lore", &[]);
    let built: Vec<(usize, ItemStack)> = items
        .into_iter()
        .map(|(slot, material, name_key, id)| {
            (
                slot,
                tagged_item(
                    inst,
                    material,
                    messages.get(name_key, &[]),
                    Some(lore.clone()),
                    COURSE_ITEM_TAG,
                    id,
                ),
            )
        })
        .collect();
    if let Some(inv) = inst.inventory_mut(player) {
        for (slot, stack) in built {
            inv.items[slot] = stack;
        }
    }
}

fn checkpoint(
    inst: &mut Instance,
    rt: &mut ParkourRuntime,
    player: Uuid,
    course: &ParkourCourse,
    number: usize,
) {
    let Some(run) = rt.runs.get(&player) else {
        once(inst, rt, player, "parkour.not-started");
        return;
    };
    if run.course_id != course.id {
        once(inst, rt, player, "parkour.not-started");
        return;
    }
    if number <= run.checkpoint {
        return;
    }
    if number != run.checkpoint + 1 {
        once(inst, rt, player, "parkour.skipped");
        return;
    }
    let millis = now_ms() - run.started_ms;
    if let Some(run) = rt.runs.get_mut(&player) {
        run.checkpoint = number;
    }
    say(
        inst,
        player,
        "parkour.checkpoint",
        &[
            ("n", Placeholder::Text(number.to_string())),
            ("time", Placeholder::Text(format_seconds(millis))),
        ],
    );
    meteus_hub::sound::round_score(inst, player);
}

fn end_course(inst: &mut Instance, rt: &mut ParkourRuntime, player: Uuid, course: &ParkourCourse) {
    let Some(run) = rt.runs.get(&player).cloned() else {
        once(inst, rt, player, "parkour.not-started");
        return;
    };
    if run.course_id != course.id {
        once(inst, rt, player, "parkour.not-started");
        return;
    }
    if run.checkpoint < course.checkpoints.len() {
        fail(inst, rt, player, "parkour.fail.checkpoints");
        return;
    }
    let millis = (now_ms() - run.started_ms).max(1);
    leave_course(inst, rt, player);
    let time = format_seconds(millis);
    let submit = inst
        .service::<SharedHub>()
        .map(|hub| hub.lock().parkour_submit(player, &course.id, millis));
    let Some(submit) = submit else {
        say(
            inst,
            player,
            "parkour.finished",
            &[
                ("name", Placeholder::Text(course.name.clone())),
                ("time", Placeholder::Text(time)),
            ],
        );
        say(inst, player, "common.storage-unavailable", &[]);
        return;
    };
    if let Some(previous) = submit.previous {
        if submit.improved {
            say(
                inst,
                player,
                "parkour.record",
                &[
                    ("name", Placeholder::Text(course.name.clone())),
                    ("time", Placeholder::Text(time.clone())),
                    ("old", Placeholder::Text(format_seconds(previous))),
                ],
            );
        } else {
            say(
                inst,
                player,
                "parkour.finished-slower",
                &[
                    ("name", Placeholder::Text(course.name.clone())),
                    ("time", Placeholder::Text(time.clone())),
                    ("best", Placeholder::Text(format_seconds(previous))),
                ],
            );
        }
    } else {
        say(
            inst,
            player,
            "parkour.first",
            &[
                ("name", Placeholder::Text(course.name.clone())),
                ("time", Placeholder::Text(time.clone())),
            ],
        );
    }
    if let Some(messages) = messages(inst) {
        let title = messages.get("parkour.title", &[]);
        let subtitle = messages.get("parkour.subtitle", &[("time", Placeholder::Text(time))]);
        if let Some(mut hud) = inst.hud(player) {
            hud.title(&title, &subtitle, (10, 70, 20));
        }
    }
    meteus_hub::sound::win(inst, player);
}

fn back(inst: &mut Instance, rt: &mut ParkourRuntime, player: Uuid, course: &ParkourCourse, run: &CourseRun) {
    let target = restart_point(course, run).clone();
    say(
        inst,
        player,
        if run.checkpoint == 0 {
            "parkour.back-start"
        } else {
            "parkour.back-checkpoint"
        },
        &[],
    );
    course_teleport(inst, rt, player, &target);
}

fn fail(inst: &mut Instance, rt: &mut ParkourRuntime, player: Uuid, key: &str) {
    if !rt.runs.contains_key(&player) {
        return;
    }
    leave_course(inst, rt, player);
    say(inst, player, key, &[]);
    meteus_hub::sound::deny(inst, player);
}

/// `Parkours.leave`: ends an endless run, removes the course run and returns the lobby hotbar.
pub fn leave_course(inst: &mut Instance, rt: &mut ParkourRuntime, player: Uuid) {
    if rt.endless.contains_key(&player) {
        end_endless(inst, rt, player, None, false);
    }
    if rt.runs.remove(&player).is_none() {
        return;
    }
    let pos = inst.position(player).unwrap_or([0.0; 3]);
    rt.stepped_off.insert(player, floor_pos(pos));
    if let Some(inv) = inst.inventory_mut(player) {
        for slot in [SLOT_CHECKPOINT, SLOT_RESET, SLOT_QUIT] {
            inv.items[slot] = ItemStack::EMPTY;
        }
    }
    if let Some(mut hud) = inst.hud(player) {
        hud.action_bar(&Component::empty());
    }
    rt.hotbar.unwrap_or(crate::give_hotbar)(inst, player);
}

fn to_checkpoint(inst: &mut Instance, rt: &mut ParkourRuntime, player: Uuid) {
    let Some(run) = rt.runs.get(&player).cloned() else {
        say(inst, player, "parkour.not-in", &[]);
        return;
    };
    let Some(course) = rt.service.course(&run.course_id).cloned() else {
        return;
    };
    let target = last_point(&course, &run).clone();
    course_teleport(inst, rt, player, &target);
    say(inst, player, "parkour.to-checkpoint", &[]);
}

fn reset_course(inst: &mut Instance, rt: &mut ParkourRuntime, player: Uuid) {
    let Some(run) = rt.runs.get(&player).cloned() else {
        say(inst, player, "parkour.not-in", &[]);
        return;
    };
    let Some(course) = rt.service.course(&run.course_id).cloned() else {
        return;
    };
    let target = course.restart.clone();
    course_teleport(inst, rt, player, &target);
    if let Some(run) = rt.runs.get_mut(&player) {
        run.started_ms = now_ms();
        run.checkpoint = 0;
    }
    say(inst, player, "parkour.reset", &[]);
}

fn quit_course(inst: &mut Instance, rt: &mut ParkourRuntime, player: Uuid) {
    if !rt.runs.contains_key(&player) {
        say(inst, player, "parkour.not-in", &[]);
        return;
    }
    leave_course(inst, rt, player);
    say(inst, player, "parkour.left", &[]);
}

fn confirm_item(rt: &mut ParkourRuntime, player: Uuid, id: &str) -> bool {
    let now = now_ms();
    let map = rt.confirm.entry(player).or_default();
    match map.get(id).copied() {
        Some(first) if now - first <= CONFIRM_MS => {
            map.remove(id);
            true
        }
        _ => {
            map.insert(id.to_owned(), now);
            false
        }
    }
}

fn handle_course_item(inst: &mut Instance, rt: &mut ParkourRuntime, player: Uuid, id: &str) {
    if !confirm_item(rt, player, id) {
        say(inst, player, "parkour.confirm", &[]);
        return;
    }
    match id {
        "checkpoint" => to_checkpoint(inst, rt, player),
        "reset" => reset_course(inst, rt, player),
        "quit" => quit_course(inst, rt, player),
        _ => {}
    }
}

// ========================================================================= Endless parkour

fn candidate_score(
    inst: &Instance,
    runs: &HashMap<Uuid, EndlessState>,
    area: &EndlessArea,
    player: Uuid,
    run: &EndlessState,
    c: [i32; 3],
    yaw: f32,
) -> f64 {
    let Some(&from) = run.jumps.last() else {
        return -40.0;
    };
    if !clear_at(inst, c) {
        return -40.0; // score 10 - 50
    }
    let mut score = 10i32;
    let dx = c[0] - from[0];
    let dz = c[2] - from[2];
    let facing = (-f64::from(dx)).atan2(f64::from(dz)).to_degrees();
    let diff = ((facing - f64::from(yaw)) % 360.0 + 540.0) % 360.0 - 180.0;
    let diff = diff.abs();
    if diff < 45.0 {
        score += rand_between(-10, 2).unwrap_or(0);
    } else if diff < 100.0 {
        score -= 3;
    } else {
        score -= 7;
    }
    let mut nearest = f64::INFINITY;
    for (other, orun) in runs {
        if *other == player || orun.area_id != run.area_id {
            continue;
        }
        for j in &orun.jumps {
            let d = (((j[0] - c[0]).pow(2) + (j[1] - c[1]).pow(2) + (j[2] - c[2]).pow(2)) as f64).sqrt();
            nearest = nearest.min(d);
        }
    }
    if nearest.is_finite() {
        score -= (7.0 - nearest.round()).max(0.0) as i32;
    }
    if !area.contains(c[0], c[1], c[2]) {
        return -20.0;
    }
    let d = area.wall_distance(c[0], c[1], c[2]);
    if d < 7 {
        score -= 7 - d;
    }
    f64::from(score)
}

/// `Endless.next`: ajParkour's `PkJump` selection among the difficulty's candidates.
fn pick_next(
    inst: &Instance,
    cfg: &EndlessConfig,
    area: &EndlessArea,
    runs: &HashMap<Uuid, EndlessState>,
    player: Uuid,
    run: &EndlessState,
    yaw: f32,
) -> Option<[i32; 3]> {
    let from = *run.jumps.last()?;
    let mut difficulty = area.difficulty.to_ascii_lowercase();
    if difficulty == "balanced" {
        difficulty = "easy".to_owned();
        for d in ["medium", "hard", "expert"] {
            let threshold = cfg.balanced_start.get(d).copied().unwrap_or(i32::MAX);
            if run.score >= threshold {
                difficulty = d.to_owned();
            }
        }
    }
    let range = cfg.jumps.get(&difficulty).copied().unwrap_or([2, 2]);
    let mut r = rand_between(range[0], range[1] + 1)?;
    let mut max_y = if r > 4 { 0 } else { 1 };
    r = r.min(5);
    let n = run.ys.len();
    if n >= 2 && run.ys[n - 1] - run.ys[n - 2] > 0 {
        max_y = 0;
    }
    let offsets = [
        [r, 0, 0],
        [-r, 0, 0],
        [r, max_y, 0],
        [-r, max_y, 0],
        [r, -max_y, 0],
        [-r, -max_y, 0],
        [0, max_y, r],
        [0, -max_y, r],
        [0, max_y, -r],
        [0, -max_y, -r],
        [0, 0, r],
        [0, 0, -r],
    ];
    let mut best: Vec<[i32; 3]> = Vec::new();
    let mut best_score = f64::NEG_INFINITY;
    for o in offsets {
        let c = [from[0] + o[0], from[1] + o[1], from[2] + o[2]];
        let s = candidate_score(inst, runs, area, player, run, c, yaw);
        if s > best_score + 1e-4 {
            best_score = s;
            best.clear();
            best.push(c);
        } else if (s - best_score).abs() < 1e-4 {
            best.push(c);
        }
    }
    if best.is_empty() {
        return None;
    }
    Some(best[(next_rand() % best.len() as u64) as usize])
}

fn material_state(inst: &Instance, cfg: &EndlessConfig, run: &EndlessState) -> BlockState {
    let entry = run
        .palette
        .as_deref()
        .and_then(|id| cfg.palette_entry(id))
        .or_else(|| {
            if cfg.palette.is_empty() {
                None
            } else {
                Some(&cfg.palette[(next_rand() % cfg.palette.len() as u64) as usize])
            }
        });
    let Some(entry) = entry else {
        return inst
            .block_table()
            .state("minecraft:stone", &[])
            .unwrap_or(BlockState::AIR);
    };
    if entry.blocks.is_empty() {
        return inst
            .block_table()
            .state("minecraft:stone", &[])
            .unwrap_or(BlockState::AIR);
    }
    let block = &entry.blocks[(next_rand() % entry.blocks.len() as u64) as usize];
    let key = format!("minecraft:{}", block.to_ascii_lowercase());
    inst.block_table().state(&key, &[]).unwrap_or_else(|| {
        inst.block_table()
            .state("minecraft:stone", &[])
            .unwrap_or(BlockState::AIR)
    })
}

fn place_jump(inst: &mut Instance, rt: &mut ParkourRuntime, player: Uuid, pos: [i32; 3]) {
    let Some(cfg) = rt.service.endless.as_ref() else {
        return;
    };
    let state = {
        let Some(run) = rt.endless.get(&player) else {
            return;
        };
        material_state(inst, cfg, run)
    };
    inst.place(BlockPos::new(pos[0], pos[1], pos[2]), state);
    if let Some(run) = rt.endless.get_mut(&player) {
        run.jumps.push(pos);
        run.ys.push(pos[1]);
    }
}

fn give_endless_items(inst: &mut Instance, player: Uuid) {
    let Some(messages) = messages(inst) else {
        return;
    };
    let blocks = tagged_item(
        inst,
        "minecraft:chest",
        messages.get("endless.item.blocks", &[]),
        None,
        ENDLESS_ITEM_TAG,
        "blocks",
    );
    let quit = tagged_item(
        inst,
        "minecraft:red_bed",
        messages.get("endless.item.quit", &[]),
        None,
        ENDLESS_ITEM_TAG,
        "quit",
    );
    if let Some(inv) = inst.inventory_mut(player) {
        inv.items[SLOT_ENDLESS_BLOCKS] = blocks;
        inv.items[SLOT_ENDLESS_QUIT] = quit;
    }
}

fn start_endless_in(inst: &mut Instance, rt: &mut ParkourRuntime, player: Uuid, area_id: Option<&str>) {
    if rt.runs.contains_key(&player) || rt.endless.contains_key(&player) {
        say(inst, player, "endless.busy", &[]);
        return;
    }
    let Some(cfg) = rt.service.endless.clone() else {
        say(inst, player, "endless.no-area", &[]);
        return;
    };
    let area = match area_id {
        // Another lobby's area is a place on another map.
        Some(id) => cfg
            .areas
            .iter()
            .find(|a| a.id == id && a.world == rt.world)
            .cloned(),
        None => cfg.areas.iter().find(|a| a.world == rt.world).cloned(),
    };
    let Some(area) = area else {
        say(inst, player, "endless.no-area", &[]);
        return;
    };
    let in_area = rt.endless.values().filter(|r| r.area_id == area.id).count();
    if in_area >= area.max {
        say(inst, player, "endless.full", &[]);
        return;
    }
    let (saved_items, saved_selected) = inst
        .inventory(player)
        .map(|inv| (inv.items.clone(), inv.selected))
        .unwrap_or_default();
    let best = inst
        .service::<SharedHub>()
        .map(|hub| hub.lock().endless_best(player))
        .unwrap_or(0);
    let palette = rt.chosen_palette.get(&player).cloned();
    if let Some(inv) = inst.inventory_mut(player) {
        inv.items.fill(ItemStack::EMPTY);
    }
    // Players who may fly would otherwise glide from block to block.
    inst.set_flying(player, false);
    inst.set_allow_flight(player, false);
    give_endless_items(inst, player);
    rt.endless.insert(
        player,
        EndlessState {
            area_id: area.id.clone(),
            score: 0,
            best,
            palette,
            jumps: Vec::new(),
            ys: Vec::new(),
            last_move_ms: now_ms(),
            teleport_until_tick: 0,
            saved_items,
            saved_selected,
        },
    );
    // ajParkour: a first block at a random place in the area, the next ones from it.
    let mut first = None;
    for _ in 0..30 {
        let Some(x) = rand_between(area.min_x() + 2, area.max_x() - 1) else {
            break;
        };
        let Some(y) = rand_between(area.min_y() + 1, (area.min_y() + 2).max(area.max_y() - 3)) else {
            break;
        };
        let Some(z) = rand_between(area.min_z() + 2, area.max_z() - 1) else {
            break;
        };
        if clear_at(inst, [x, y, z]) {
            first = Some([x, y, z]);
            break;
        }
    }
    let Some(first) = first else {
        let removed = rt.endless.remove(&player);
        if let Some(run) = removed
            && let Some(inv) = inst.inventory_mut(player)
        {
            inv.items = run.saved_items;
            inv.selected = run.saved_selected;
        }
        say(inst, player, "endless.no-room", &[]);
        return;
    };
    place_jump(inst, rt, player, first);
    let ahead = cfg.jumps_ahead;
    let yaw = inst.rotation(player).map(|r| r.0).unwrap_or(0.0);
    for _ in 0..=ahead {
        let next = {
            let Some(run) = rt.endless.get(&player) else {
                return;
            };
            pick_next(inst, &cfg, &area, &rt.endless, player, run, yaw)
        };
        let Some(next) = next else {
            break;
        };
        place_jump(inst, rt, player, next);
    }
    let teleport_until = inst.ticks() + 5;
    if let Some(run) = rt.endless.get_mut(&player) {
        run.teleport_until_tick = teleport_until;
    }
    inst.teleport(
        player,
        [
            first[0] as f64 + 0.5,
            first[1] as f64 + 1.1,
            first[2] as f64 + 0.5,
        ],
        Some((yaw, 0.0)),
    );
    for effect in [
        "minecraft:speed",
        "minecraft:jump_boost",
        "minecraft:levitation",
        "minecraft:slow_falling",
    ] {
        inst.remove_effect(player, effect);
    }
    if best > 0 {
        say(
            inst,
            player,
            "endless.start.score",
            &[("score", Placeholder::Text(best.to_string()))],
        );
    } else {
        say(inst, player, "endless.start.first", &[]);
    }
}

fn jumped(inst: &mut Instance, rt: &mut ParkourRuntime, player: Uuid) {
    let Some(score) = ({
        let Some(run) = rt.endless.get_mut(&player) else {
            return;
        };
        run.score += 1;
        let old = if run.jumps.is_empty() {
            None
        } else {
            Some(run.jumps.remove(0))
        };
        if !run.ys.is_empty() {
            run.ys.remove(0);
        }
        if let Some(old) = old {
            inst.place(BlockPos::new(old[0], old[1], old[2]), BlockState::AIR);
        }
        Some(run.score)
    }) else {
        return;
    };
    let cfg = rt.service.endless.clone();
    let Some(cfg) = cfg else {
        return;
    };
    let yaw = inst.rotation(player).map(|r| r.0).unwrap_or(0.0);
    let next_pos = {
        let Some(area) = rt
            .endless
            .get(&player)
            .and_then(|run| cfg.areas.iter().find(|a| a.id == run.area_id))
        else {
            return;
        };
        let Some(run) = rt.endless.get(&player) else {
            return;
        };
        pick_next(inst, &cfg, area, &rt.endless, player, run, yaw)
    };
    let Some(next_pos) = next_pos else {
        return;
    };
    place_jump(inst, rt, player, next_pos);
    let best = rt.endless.get(&player).map_or(0, |r| r.best);
    hud_text(
        inst,
        player,
        "endless.actionbar",
        &[
            ("score", Placeholder::Text(score.to_string())),
            ("best", Placeholder::Text(best.max(score).to_string())),
        ],
    );
    if score == best && best > 0 {
        say(
            inst,
            player,
            "endless.beat-own-ingame",
            &[("score", Placeholder::Text(best.to_string()))],
        );
    }
    if !cfg.particle.eq_ignore_ascii_case("none") {
        let particle = format!("minecraft:{}", cfg.particle.to_ascii_lowercase());
        inst.spawn_particle(
            [
                f64::from(next_pos[0]) + 0.5,
                f64::from(next_pos[1]) + 0.5,
                f64::from(next_pos[2]) + 0.5,
            ],
            &particle,
            [0.005, 0.001, 0.005],
            0.0,
            cfg.particle_count,
            false,
        );
    }
    inst.play_sound(
        [
            f64::from(next_pos[0]) + 0.5,
            f64::from(next_pos[1]) + 0.5,
            f64::from(next_pos[2]) + 0.5,
        ],
        &format!("minecraft:{}", cfg.jump_sound),
        0,
        1.0,
        1.0,
    );
    if score == 1 && best == 0 {
        say(inst, player, "endless.first-jump", &[]);
    }
    if cfg.reward_every > 0 && score % cfg.reward_every == 0 {
        say(
            inst,
            player,
            "endless.every",
            &[("score", Placeholder::Text(score.to_string()))],
        );
    }
    let server_best = inst
        .service::<SharedHub>()
        .map(|hub| hub.lock().endless_server_best())
        .unwrap_or(0);
    if score == server_best + 1 && server_best > 0 {
        say(inst, player, "endless.server-record", &[]);
    }
}

/// `Endless.end`: removes the blocks, reports the score, stores the bests, teleports to the fall
/// point and restores the inventory.
fn end_endless(
    inst: &mut Instance,
    rt: &mut ParkourRuntime,
    player: Uuid,
    reason_key: Option<&str>,
    teleport_to_fall: bool,
) {
    let Some(run) = rt.endless.remove(&player) else {
        return;
    };
    rt.blocks_menu.remove(&player);
    for b in &run.jumps {
        inst.place(BlockPos::new(b[0], b[1], b[2]), BlockState::AIR);
    }
    if let Some(key) = reason_key {
        say(inst, player, key, &[]);
    }
    say(
        inst,
        player,
        "endless.fell",
        &[("score", Placeholder::Text(run.score.to_string()))],
    );
    if run.score > run.best {
        if run.best > 0 {
            say(
                inst,
                player,
                "endless.beat-own",
                &[("score", Placeholder::Text(run.best.to_string()))],
            );
        }
        meteus_hub::sound::success(inst, player);
    }
    if let Some(hub) = inst.service::<SharedHub>() {
        hub.lock().endless_finish(player, &run.area_id, run.score);
    }
    let fall = rt
        .service
        .endless
        .as_ref()
        .and_then(|cfg| cfg.areas.iter().find(|a| a.id == run.area_id))
        .map(|a| a.fall.clone());
    if teleport_to_fall
        && inst.is_alive(player)
        && let Some(f) = fall
    {
        inst.teleport(player, [f.x + 0.5, f.y, f.z + 0.5], Some((f.yaw, f.pitch)));
    }
    if let Some(inv) = inst.inventory_mut(player) {
        inv.items = run.saved_items;
        inv.selected = run.saved_selected;
    }
}

fn choose_palette(inst: &mut Instance, rt: &mut ParkourRuntime, player: Uuid, palette: Option<String>) {
    match &palette {
        None => {
            rt.chosen_palette.remove(&player);
        }
        Some(id) => {
            rt.chosen_palette.insert(player, id.clone());
        }
    }
    if let Some(run) = rt.endless.get_mut(&player) {
        run.palette = palette;
    }
    say(inst, player, "endless.blocks.chosen", &[]);
}

fn open_blocks_menu(inst: &mut Instance, rt: &mut ParkourRuntime, player: Uuid) {
    let Some(messages) = messages(inst) else {
        return;
    };
    let Some(cfg) = rt.service.endless.clone() else {
        return;
    };
    let mut items = vec![ItemStack::EMPTY; usize::from(BLOCKS_MENU_ROWS) * 9];
    let paper = inst.item_table().get("minecraft:paper").unwrap_or_default();
    items[SLOT_BLOCKS_RANDOM] = ItemStack::new(paper, 1).with(Comp::ItemName(
        messages.get("endless.blocks.random", &[]).italic(false),
    ));
    for (i, entry) in cfg.palette.iter().enumerate() {
        let slot = 1 + i;
        if slot >= SLOT_BLOCKS_CLOSE {
            break;
        }
        let material = entry
            .blocks
            .first()
            .map(|b| format!("minecraft:{}", b.to_ascii_lowercase()))
            .unwrap_or_else(|| "minecraft:paper".into());
        let id = inst
            .item_table()
            .get(&material)
            .unwrap_or_else(|| inst.item_table().get("minecraft:paper").unwrap_or_default());
        let label = messages.get(
            "endless.blocks.entry",
            &[(
                "block",
                Placeholder::Text(messages.get(&format!("endless.block.{}", entry.id), &[]).plain()),
            )],
        );
        items[slot] = ItemStack::new(id, 1).with(Comp::ItemName(label.italic(false)));
    }
    let close = inst.item_table().get("minecraft:barrier").unwrap_or_default();
    items[SLOT_BLOCKS_CLOSE] = ItemStack::new(close, 1).with(Comp::ItemName(
        messages.get("endless.blocks.close", &[]).italic(false),
    ));
    let title = messages.get("endless.blocks.title", &[]);
    if let Some(cid) = inst.open_display_menu(player, BLOCKS_MENU_ROWS, title, items) {
        rt.blocks_menu.insert(player, cid);
    }
}

// ========================================================================= Hooks

pub fn on_move(inst: &mut Instance, ev: &mut hk::PlayerMove) {
    let player = ev.player;
    let from_block = floor_pos(ev.from);
    let to_block = floor_pos(ev.to);
    let changed = from_block != to_block;
    let _ = inst.resource_scope(|inst, rt: &mut ParkourRuntime| {
        if changed {
            rt.stepped_off.remove(&player);
        }
        if changed && let Some(course) = rt.service.course_for_world(&rt.world).cloned() {
            let pos = to_block;
            // `PlayerInteractEvent(PHYSICAL)` only fires on a pressure plate: standing in the
            // plate's block cell with a `*_pressure_plate` there is the v7 equivalent.
            let on_plate = block_name(inst, pos).ends_with("_pressure_plate");
            if on_plate && course.start.matches_block(pos) {
                start_course(inst, rt, player, &course);
            } else if on_plate && course.end.matches_block(pos) {
                end_course(inst, rt, player, &course);
            } else if on_plate && let Some(i) = course.checkpoints.iter().position(|p| p.matches_block(pos)) {
                checkpoint(inst, rt, player, &course, i + 1);
            }
            if let Some(run) = rt.runs.get(&player).cloned()
                && run.course_id == course.id
            {
                let last = last_point(&course, &run);
                let feet = block_name(inst, to_block);
                let water_or_lava = feet == "minecraft:water" || feet == "minecraft:lava";
                if ev.to[1] < f64::from(last.y) - FALL || water_or_lava {
                    back(inst, rt, player, &course, &run);
                }
            }
        }
        endless_move(inst, rt, player, ev.from, ev.to);
    });
}

fn endless_move(inst: &mut Instance, rt: &mut ParkourRuntime, player: Uuid, from: [f64; 3], to: [f64; 3]) {
    if !rt.endless.contains_key(&player) {
        return;
    }
    if from[0] != to[0] || from[2] != to[2] {
        let now = now_ms();
        if let Some(run) = rt.endless.get_mut(&player) {
            run.last_move_ms = now;
        }
    }
    enum Next {
        None,
        Jumped,
        Fell,
    }
    let next = {
        let Some(run) = rt.endless.get(&player) else {
            return;
        };
        if inst.ticks() < run.teleport_until_tick || run.jumps.len() < 2 {
            Next::None
        } else {
            let goal = run.jumps[1];
            let gx = f64::from(goal[0]) + 0.5;
            let gy = f64::from(goal[1]);
            let gz = f64::from(goal[2]) + 0.5;
            if (to[0] - gx).abs() < 0.8 && (to[2] - gz).abs() < 0.8 && to[1] >= gy + 0.9 && to[1] < gy + 1.6 {
                Next::Jumped
            } else {
                let lowest = run.jumps.iter().map(|j| j[1]).min().unwrap_or(goal[1]);
                let highest = run.jumps.iter().map(|j| j[1]).max().unwrap_or(lowest);
                let block_y = to[1].floor() as i32;
                if block_y < lowest - 1 || block_y > highest + 3 {
                    Next::Fell
                } else {
                    Next::None
                }
            }
        }
    };
    match next {
        Next::None => {}
        Next::Jumped => jumped(inst, rt, player),
        Next::Fell => end_endless(inst, rt, player, None, true),
    }
}

pub fn on_interact(inst: &mut Instance, ev: &mut hk::Interact) {
    let player = ev.player;
    if ev.hand != 0 {
        return;
    }
    let course_item = item_tag(inst, player, COURSE_ITEM_TAG);
    let endless_item = item_tag(inst, player, ENDLESS_ITEM_TAG);
    if course_item.is_none() && endless_item.is_none() {
        return;
    }
    ev.cancelled = true;
    let right_click = matches!(
        ev.action,
        hk::InteractAction::RightClickAir | hk::InteractAction::RightClickBlock
    );
    if let Some(id) = course_item {
        if !right_click {
            return;
        }
        let _ = inst.resource_scope(|inst, rt: &mut ParkourRuntime| {
            handle_course_item(inst, rt, player, &id);
        });
        return;
    }
    let Some(id) = endless_item else {
        return;
    };
    let _ = inst.resource_scope(|inst, rt: &mut ParkourRuntime| match id.as_str() {
        "quit" => end_endless(inst, rt, player, None, true),
        "blocks" => open_blocks_menu(inst, rt, player),
        _ => {}
    });
}

pub fn on_inventory_click(inst: &mut Instance, ev: &mut hk::InventoryClick) {
    let player = ev.player;
    let Some(cid) = inst
        .resource::<ParkourRuntime>()
        .and_then(|rt| rt.blocks_menu.get(&player).copied())
    else {
        return;
    };
    if ev.container != cid {
        return;
    }
    ev.cancelled = true;
    if !matches!(ev.click, ClickType::Pickup | ClickType::QuickMove) {
        return;
    }
    let slot = ev.slot as usize;
    let _ = inst.resource_scope(|inst, rt: &mut ParkourRuntime| {
        if slot == SLOT_BLOCKS_CLOSE {
            inst.close_display(player, cid);
            rt.blocks_menu.remove(&player);
            return;
        }
        if slot == SLOT_BLOCKS_RANDOM {
            choose_palette(inst, rt, player, None);
        } else if let Some(cfg) = rt.service.endless.clone() {
            let entry = slot
                .checked_sub(1)
                .and_then(|i| cfg.palette.get(i))
                .map(|p| p.id.clone());
            if entry.is_some() {
                choose_palette(inst, rt, player, entry);
            } else {
                return;
            }
        } else {
            return;
        }
        inst.close_display(player, cid);
        rt.blocks_menu.remove(&player);
    });
}

pub fn on_toggle_flight(inst: &mut Instance, ev: &mut hk::ToggleFlight) {
    let player = ev.player;
    let in_course = inst
        .resource::<ParkourRuntime>()
        .is_some_and(|rt| rt.runs.contains_key(&player));
    let in_endless = inst
        .resource::<ParkourRuntime>()
        .is_some_and(|rt| rt.endless.contains_key(&player));
    if !ev.flying || (!in_course && !in_endless) {
        return;
    }
    if in_course {
        ev.cancelled = true;
        let _ = inst.resource_scope(|inst, rt: &mut ParkourRuntime| {
            fail(inst, rt, player, "parkour.fail.fly");
        });
    } else {
        let _ = inst.resource_scope(|inst, rt: &mut ParkourRuntime| {
            end_endless(inst, rt, player, None, true);
        });
    }
}

pub fn on_leave(inst: &mut Instance, ev: &mut hk::PlayerLeave) {
    let player = ev.player;
    let _ = inst.resource_scope(|inst, rt: &mut ParkourRuntime| {
        rt.runs.remove(&player);
        rt.stepped_off.remove(&player);
        rt.notice.remove(&player);
        rt.confirm.remove(&player);
        rt.blocks_menu.remove(&player);
        if rt.endless.contains_key(&player) {
            end_endless(inst, rt, player, None, false);
        }
        rt.chosen_palette.remove(&player);
    });
}

pub fn on_tick(inst: &mut Instance, _: &mut hk::Tick) {
    let tick = inst.ticks();
    let _ = inst.resource_scope(|inst, rt: &mut ParkourRuntime| {
        // `Parkours` action bar timer runs every 2 ticks.
        if tick.is_multiple_of(2) {
            let now = now_ms();
            let entries: Vec<(Uuid, String, usize, usize, i64)> = rt
                .runs
                .iter()
                .filter_map(|(u, run)| {
                    let course = rt.service.course(&run.course_id)?;
                    Some((
                        *u,
                        course.name.clone(),
                        run.checkpoint,
                        course.checkpoints.len(),
                        run.started_ms,
                    ))
                })
                .collect();
            for (player, name, n, count, started_ms) in entries {
                hud_text(
                    inst,
                    player,
                    "parkour.actionbar",
                    &[
                        ("time", Placeholder::Text(format_seconds(now - started_ms))),
                        ("name", Placeholder::Text(name)),
                        ("n", Placeholder::Text(n.to_string())),
                        ("count", Placeholder::Text(count.to_string())),
                    ],
                );
            }
        }
        // `Endless.afkCheck` runs every 20 ticks.
        if tick.is_multiple_of(20) {
            let kick_time = rt.service.endless.as_ref().map(|c| c.kick_time).unwrap_or(0);
            if kick_time > 0 {
                let now = now_ms();
                let expired: Vec<Uuid> = rt
                    .endless
                    .iter()
                    .filter(|(_, run)| now - run.last_move_ms > i64::from(kick_time) * 1_000)
                    .map(|(u, _)| *u)
                    .collect();
                for player in expired {
                    end_endless(inst, rt, player, Some("endless.afk"), true);
                }
            }
        }
        // Teleport fail (`Parkours.onTeleport`): a jump far away from the last tick position that
        // was not one of our own teleports.
        let now = now_ms();
        let positions: Vec<(Uuid, [f64; 3])> = rt
            .runs
            .keys()
            .filter_map(|u| inst.position(*u).map(|pos| (*u, pos)))
            .collect();
        for (player, pos) in positions {
            let Some(run) = rt.runs.get_mut(&player) else {
                continue;
            };
            if now < run.grace_until_ms {
                run.last_pos = pos;
                continue;
            }
            let d2: f64 = (0..3).map(|k| (run.last_pos[k] - pos[k]).powi(2)).sum();
            if d2 > 16.0 {
                fail(inst, rt, player, "parkour.fail.teleport");
            } else {
                run.last_pos = pos;
            }
        }
    });
}

// ========================================================================= Commands

pub fn cmd_help(inst: &mut Instance, player: Uuid, _: &Parsed<CommandFn>) {
    say(inst, player, "parkour.help", &[]);
}

pub fn cmd_checkpoint(inst: &mut Instance, player: Uuid, _: &Parsed<CommandFn>) {
    let _ = inst.resource_scope(|inst, rt: &mut ParkourRuntime| {
        to_checkpoint(inst, rt, player);
    });
}

pub fn cmd_reset(inst: &mut Instance, player: Uuid, _: &Parsed<CommandFn>) {
    let _ = inst.resource_scope(|inst, rt: &mut ParkourRuntime| {
        reset_course(inst, rt, player);
    });
}

pub fn cmd_leave(inst: &mut Instance, player: Uuid, _: &Parsed<CommandFn>) {
    let _ = inst.resource_scope(|inst, rt: &mut ParkourRuntime| {
        quit_course(inst, rt, player);
    });
}

pub fn start_endless_cmd(inst: &mut Instance, player: Uuid, area: Option<&str>) {
    let _ = inst.resource_scope(|inst, rt: &mut ParkourRuntime| {
        start_endless_in(inst, rt, player, area);
    });
}

pub fn cmd_endless(inst: &mut Instance, player: Uuid, _: &Parsed<CommandFn>) {
    start_endless_cmd(inst, player, None);
}

pub fn cmd_endless_area(inst: &mut Instance, player: Uuid, args: &Parsed<CommandFn>) {
    start_endless_cmd(inst, player, Some(args.str("area")));
}

pub fn cmd_leaderboard(inst: &mut Instance, player: Uuid, _: &Parsed<CommandFn>) {
    meteus_hub::ranking::open(inst, player, Some("parkour"), 0, None);
}
