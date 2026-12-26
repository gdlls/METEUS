//! Admin map building role (`crates/game-build`): creative editing (`SimProfile::build`),
//! physics toggle (`/build physics on|off`), WorldEdit core (`//wand`, `//pos1`, `//pos2`,
//! `//expand`, `//contract`, `//shift`, `//set`, `//replace`, `//walls`, `//faces`, `//move`,
//! `//stack`, `//count`, `//distr`, `//copy`, `//cut`, `//paste`, `//rotate`, `//flip`,
//! `//undo`, `//redo`, `//schem save|load|list`, `//sphere`/`//hsphere`/`//cyl`/`//hcyl`/
//! `//pyramid`/`//hpyramid`, `/brush`, `/mask`), and `/map save <name>`.

pub mod ops;
pub mod pattern;
pub mod region;

use mc_data::blocks::BlockState;
use mc_data::items::ItemId;
use mc_text::Component;
use mc_types::BlockPos;
use meteus_hub::minigame::rank;
use meteus_hub::runtime::SharedHub;
use meteus_sim::hooks::{self as hk, CommandFn, Registry, Setup};
use meteus_sim::instance::Instance;
use meteus_sim::item::ItemStack;
use meteus_sim::perms;
use meteus_sim::profile::SimProfile;
use ops::{
    BrushKind, BrushTool, ShapeOpts, apply_smooth, check_cylinder_limit, check_sphere_limit, count_region,
    distr_region, make_cylinder, make_pyramid, make_sphere, move_region, raycast_block, replace_region,
    set_region, stack_region, walls_region,
};
use pattern::{BlockMask, BlockPattern};
use platform_db::ranks::Rank;
use region::{Clipboard, Cuboid, Direction, EditDelta, NO_SELECTION, UndoStack};
use std::collections::HashMap;
use std::path::PathBuf;
use uuid::Uuid;

pub struct BuildState {
    pub selections: HashMap<Uuid, Cuboid>,
    pub clipboards: HashMap<Uuid, Clipboard>,
    pub history: HashMap<Uuid, UndoStack>,
    pub brushes: HashMap<(Uuid, ItemId), BrushTool>,
    /// Tick of each player's last brush stroke: one click on a block sends two packets.
    brushed: HashMap<Uuid, u64>,
    pub schematic_dir: PathBuf,
    pub maps_dir: PathBuf,
    pub rng: u64,
}

impl Default for BuildState {
    fn default() -> Self {
        let content_dir = std::env::var("METEUS_CONTENT")
            .ok()
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("content"));
        Self {
            selections: HashMap::new(),
            clipboards: HashMap::new(),
            history: HashMap::new(),
            brushes: HashMap::new(),
            brushed: HashMap::new(),
            schematic_dir: content_dir.join("schematics"),
            maps_dir: content_dir.join("maps"),
            rng: 0x5EED_B11D_2026_0001,
        }
    }
}

impl BuildState {
    pub fn set_pos1(&mut self, player: Uuid, pos: BlockPos) -> Option<usize> {
        let sel = self.selections.entry(player).or_default();
        sel.pos1 = Some(pos);
        sel.bounds().map(|_| sel.volume())
    }

    pub fn set_pos2(&mut self, player: Uuid, pos: BlockPos) -> Option<usize> {
        let sel = self.selections.entry(player).or_default();
        sel.pos2 = Some(pos);
        sel.bounds().map(|_| sel.volume())
    }

    pub fn push_delta(&mut self, player: Uuid, delta: EditDelta) {
        self.history.entry(player).or_default().push(delta);
    }

    pub fn clear_player(&mut self, player: Uuid) {
        self.selections.remove(&player);
        self.clipboards.remove(&player);
        self.history.remove(&player);
        self.brushes.retain(|&(u, _), _| u != player);
        self.brushed.remove(&player);
    }

    /// Executes a command line (without leading `/`, e.g. `"/set stone"` or `"build physics off"`).
    pub fn run_command(
        &mut self,
        inst: &mut Instance,
        player: Uuid,
        raw_line: &str,
    ) -> Result<String, String> {
        let trimmed = raw_line.trim().trim_start_matches('/');
        let tokens: Vec<&str> = trimmed.split_whitespace().collect();
        if tokens.is_empty() {
            return Err("empty command".into());
        }
        let cmd = tokens[0].to_ascii_lowercase();
        let args = &tokens[1..];
        let pos_f = inst.position(player).unwrap_or([0.5, 64.0, 0.5]);
        let anchor = BlockPos::new(
            pos_f[0].floor() as i32,
            pos_f[1].floor() as i32,
            pos_f[2].floor() as i32,
        );
        let (yaw, pitch) = inst.rotation(player).unwrap_or((0.0, 0.0));

        match cmd.as_str() {
            "wand" => {
                if let Some(axe) = inst.item_table().get("wooden_axe") {
                    inst.give(player, ItemStack::new(axe, 1));
                }
                Ok("WorldEdit 완드(나무 도끼)를 지급했습니다. 좌클릭: pos1 / 우클릭: pos2".into())
            }
            "pos1" => {
                let vol = self.set_pos1(player, anchor);
                Ok(format_pos_msg(1, anchor, vol))
            }
            "pos2" => {
                let vol = self.set_pos2(player, anchor);
                Ok(format_pos_msg(2, anchor, vol))
            }
            "expand" => {
                let n: i32 = args
                    .first()
                    .and_then(|s| s.parse().ok())
                    .ok_or("사용법: //expand <amount> [dir]")?;
                let dir = Direction::parse(args.get(1).copied(), yaw, pitch)?;
                let sel = self.selections.entry(player).or_default();
                sel.expand(n, dir)?;
                Ok(format!(
                    "영역을 {} 방향으로 {n}칸 확장했습니다 (부피 {}블록).",
                    dir.korean(),
                    sel.volume()
                ))
            }
            "contract" => {
                let n: i32 = args
                    .first()
                    .and_then(|s| s.parse().ok())
                    .ok_or("사용법: //contract <amount> [dir]")?;
                let dir = Direction::parse(args.get(1).copied(), yaw, pitch)?;
                let sel = self.selections.entry(player).or_default();
                sel.contract(n, dir)?;
                Ok(format!(
                    "영역을 {} 방향으로 {n}칸 축소했습니다 (부피 {}블록).",
                    dir.korean(),
                    sel.volume()
                ))
            }
            "shift" => {
                let n: i32 = args
                    .first()
                    .and_then(|s| s.parse().ok())
                    .ok_or("사용법: //shift <amount> [dir]")?;
                let dir = Direction::parse(args.get(1).copied(), yaw, pitch)?;
                let sel = self.selections.entry(player).or_default();
                sel.shift(n, dir)?;
                Ok(format!("영역을 {} 방향으로 {n}칸 이동했습니다.", dir.korean()))
            }
            "set" => {
                let pat_str = args.first().copied().ok_or("사용법: //set <pattern>")?;
                let bounds = self
                    .selections
                    .get(&player)
                    .and_then(Cuboid::bounds)
                    .ok_or(NO_SELECTION)?;
                let pat = BlockPattern::parse(pat_str, inst.block_table())?;
                let delta = set_region(inst, bounds, &pat, &mut self.rng)?;
                let n = delta.changes.len();
                self.push_delta(player, delta);
                Ok(format!("{n}블록을 변경했습니다."))
            }
            "replace" => {
                let (mask, pat_str) = match args.len() {
                    1 => (BlockMask::Existing, args[0]),
                    2.. => (BlockMask::parse(args[0], inst.block_table())?, args[1]),
                    _ => return Err("사용법: //replace [mask] <pattern>".into()),
                };
                let bounds = self
                    .selections
                    .get(&player)
                    .and_then(Cuboid::bounds)
                    .ok_or(NO_SELECTION)?;
                let pat = BlockPattern::parse(pat_str, inst.block_table())?;
                let delta = replace_region(inst, bounds, &mask, &pat, &mut self.rng)?;
                let n = delta.changes.len();
                self.push_delta(player, delta);
                Ok(format!("{n}블록을 치환했습니다."))
            }
            "walls" | "faces" => {
                let pat_str = args.first().copied().ok_or("사용법: //walls <pattern>")?;
                let bounds = self
                    .selections
                    .get(&player)
                    .and_then(Cuboid::bounds)
                    .ok_or(NO_SELECTION)?;
                let pat = BlockPattern::parse(pat_str, inst.block_table())?;
                let delta = walls_region(inst, bounds, &pat, cmd == "faces", &mut self.rng)?;
                let n = delta.changes.len();
                self.push_delta(player, delta);
                Ok(format!("{n}블록을 채웠습니다."))
            }
            "move" => {
                let (skip_air, count, dir_arg) = parse_move_stack_args(args);
                let dir = Direction::parse(dir_arg, yaw, pitch)?;
                let bounds = self
                    .selections
                    .get(&player)
                    .and_then(Cuboid::bounds)
                    .ok_or(NO_SELECTION)?;
                let delta = move_region(inst, bounds, count, dir, skip_air)?;
                let n = delta.changes.len();
                self.push_delta(player, delta);
                Ok(format!("{n}블록을 이동했습니다."))
            }
            "stack" => {
                let (skip_air, count, dir_arg) = parse_move_stack_args(args);
                let dir = Direction::parse(dir_arg, yaw, pitch)?;
                let bounds = self
                    .selections
                    .get(&player)
                    .and_then(Cuboid::bounds)
                    .ok_or(NO_SELECTION)?;
                let delta = stack_region(inst, bounds, count, dir, skip_air)?;
                let n = delta.changes.len();
                self.push_delta(player, delta);
                Ok(format!("{n}블록을 복제했습니다."))
            }
            "count" => {
                let mask_str = args.first().copied().ok_or("사용법: //count <mask>")?;
                let bounds = self
                    .selections
                    .get(&player)
                    .and_then(Cuboid::bounds)
                    .ok_or(NO_SELECTION)?;
                let mask = BlockMask::parse(mask_str, inst.block_table())?;
                let n = count_region(inst, bounds, &mask)?;
                Ok(format!("일치하는 블록: {n}개"))
            }
            "distr" => {
                let bounds = self
                    .selections
                    .get(&player)
                    .and_then(Cuboid::bounds)
                    .ok_or(NO_SELECTION)?;
                let list = distr_region(inst, bounds)?;
                let top: Vec<String> = list
                    .iter()
                    .take(5)
                    .map(|(st, c, pct)| format!("{}: {c} ({pct:.1}%)", inst.block_table().state_name(*st)))
                    .collect();
                Ok(format!("블록 분포: {}", top.join(", ")))
            }
            "copy" | "cut" => {
                let bounds = self
                    .selections
                    .get(&player)
                    .and_then(Cuboid::bounds)
                    .ok_or(NO_SELECTION)?;
                let cb = Clipboard::copy_from(inst, bounds, anchor)?;
                let total = cb.blocks.len();
                self.clipboards.insert(player, cb);
                if cmd == "cut" {
                    let air = BlockPattern::single(BlockState::AIR);
                    let delta = set_region(inst, bounds, &air, &mut self.rng)?;
                    self.push_delta(player, delta);
                }
                Ok(format!("{total}블록을 클립보드에 저장했습니다."))
            }
            "paste" => {
                let skip_air = args.contains(&"-a");
                let cb = self
                    .clipboards
                    .get(&player)
                    .ok_or("클립보드가 비어 있습니다. 먼저 //copy로 복사하세요.")?;
                let delta = cb.paste(inst, anchor, skip_air)?;
                let n = delta.changes.len();
                self.push_delta(player, delta);
                Ok(format!("{n}블록을 붙여넣었습니다."))
            }
            "rotate" => {
                let deg: i32 = args
                    .first()
                    .and_then(|s| s.parse().ok())
                    .ok_or("사용법: //rotate <degrees>")?;
                let cb = self
                    .clipboards
                    .get_mut(&player)
                    .ok_or("클립보드가 비어 있습니다. 먼저 //copy로 복사하세요.")?;
                cb.rotate(inst.block_table(), deg)?;
                Ok(format!("클립보드를 {deg}° 회전했습니다."))
            }
            "flip" => {
                let dir = Direction::parse(args.first().copied(), yaw, pitch)?;
                let cb = self
                    .clipboards
                    .get_mut(&player)
                    .ok_or("클립보드가 비어 있습니다. 먼저 //copy로 복사하세요.")?;
                cb.flip(inst.block_table(), dir)?;
                Ok(format!("클립보드를 {} 축으로 반전했습니다.", dir.korean()))
            }
            "undo" => {
                let times: usize = args.first().and_then(|s| s.parse().ok()).unwrap_or(1);
                let mut undone = 0usize;
                for _ in 0..times {
                    if let Some(n) = self.history.entry(player).or_default().undo(inst) {
                        undone += n;
                    } else {
                        break;
                    }
                }
                Ok(format!("{undone}블록 되돌림 완료."))
            }
            "redo" => {
                let times: usize = args.first().and_then(|s| s.parse().ok()).unwrap_or(1);
                let mut redone = 0usize;
                for _ in 0..times {
                    if let Some(n) = self.history.entry(player).or_default().redo(inst) {
                        redone += n;
                    } else {
                        break;
                    }
                }
                Ok(format!("{redone}블록 다시 실행 완료."))
            }
            "schem" | "schematic" => {
                let sub = args
                    .first()
                    .copied()
                    .ok_or("사용법: //schem <save|load|list> [name]")?;
                match sub.to_ascii_lowercase().as_str() {
                    "save" => {
                        let name = args.get(1).copied().ok_or("사용법: //schem save <name>")?;
                        let cb = self
                            .clipboards
                            .get(&player)
                            .ok_or("클립보드가 비어 있습니다. 먼저 //copy로 복사하세요.")?;
                        let schem = cb.to_schematic(inst.block_table())?;
                        let bytes = mc_world::schem::write(&schem).map_err(|e| e.to_string())?;
                        let safe = sanitize_name(name)?;
                        std::fs::create_dir_all(&self.schematic_dir).map_err(|e| e.to_string())?;
                        let path = self.schematic_dir.join(format!("{safe}.schem"));
                        std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
                        Ok(format!(
                            "스키매틱 `{safe}.schem` 저장 완료 ({}블록).",
                            cb.blocks.len()
                        ))
                    }
                    "load" => {
                        let name = args.get(1).copied().ok_or("사용법: //schem load <name>")?;
                        let safe = sanitize_name(name)?;
                        let path = self.schematic_dir.join(format!("{safe}.schem"));
                        let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
                        let schem = mc_world::schem::read(&bytes).map_err(|e| e.to_string())?;
                        let cb = Clipboard::from_schematic(&schem, inst.block_table())?;
                        let n = cb.blocks.len();
                        self.clipboards.insert(player, cb);
                        Ok(format!("스키매틱 `{safe}.schem` 로드 완료 ({n}블록)."))
                    }
                    "list" => {
                        let mut names = Vec::new();
                        if let Ok(rd) = std::fs::read_dir(&self.schematic_dir) {
                            for entry in rd.flatten() {
                                let p = entry.path();
                                if p.extension().is_some_and(|e| e == "schem")
                                    && let Some(stem) = p.file_stem().and_then(|s| s.to_str())
                                {
                                    names.push(stem.to_owned());
                                }
                            }
                        }
                        names.sort();
                        Ok(format!("스키매틱 목록 ({}): {}", names.len(), names.join(", ")))
                    }
                    other => Err(format!("모르는 하위 명령입니다: `{other}`")),
                }
            }
            "sphere" | "hsphere" => {
                let pat = BlockPattern::parse(
                    args.first()
                        .copied()
                        .ok_or("사용법: //sphere <pattern> <radius>")?,
                    inst.block_table(),
                )?;
                let r: i32 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(5);
                let delta = make_sphere(inst, anchor, &pat, r, cmd == "hsphere", None, &mut self.rng)?;
                let n = delta.changes.len();
                self.push_delta(player, delta);
                Ok(format!("구 생성 완료 ({n}블록)."))
            }
            "cyl" | "hcyl" => {
                let pat = BlockPattern::parse(
                    args.first()
                        .copied()
                        .ok_or("사용법: //cyl <pattern> <radius> [height]")?,
                    inst.block_table(),
                )?;
                let r: i32 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(5);
                let h: i32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1);
                let delta = make_cylinder(
                    inst,
                    anchor,
                    &pat,
                    r,
                    h,
                    ShapeOpts {
                        hollow: cmd == "hcyl",
                        mask: None,
                    },
                    &mut self.rng,
                )?;
                let n = delta.changes.len();
                self.push_delta(player, delta);
                Ok(format!("원기둥 생성 완료 ({n}블록)."))
            }
            "pyramid" | "hpyramid" => {
                let pat = BlockPattern::parse(
                    args.first()
                        .copied()
                        .ok_or("사용법: //pyramid <pattern> <size>")?,
                    inst.block_table(),
                )?;
                let size: i32 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(5);
                let delta = make_pyramid(inst, anchor, &pat, size, cmd == "hpyramid", &mut self.rng)?;
                let n = delta.changes.len();
                self.push_delta(player, delta);
                Ok(format!("피라미드 생성 완료 ({n}블록)."))
            }
            "brush" | "br" => {
                let tool = held_item_id(inst, player).ok_or("브러시로 쓸 아이템을 손에 드세요.")?;
                let sub = args
                    .first()
                    .copied()
                    .ok_or("사용법: /brush <sphere|cyl|smooth|none> ...")?;
                match sub.to_ascii_lowercase().as_str() {
                    "none" | "clear" => {
                        self.brushes.remove(&(player, tool));
                        Ok("브러시를 해제했습니다.".into())
                    }
                    "sphere" => {
                        let pat = BlockPattern::parse(
                            args.get(1)
                                .copied()
                                .ok_or("사용법: /brush sphere <pattern> [radius]")?,
                            inst.block_table(),
                        )?;
                        let radius: i32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(3);
                        check_sphere_limit(radius, false)?;
                        self.brushes.insert(
                            (player, tool),
                            BrushTool {
                                kind: BrushKind::Sphere { pattern: pat, radius },
                                mask: None,
                            },
                        );
                        Ok(format!("구 브러시(반지름 {radius})를 장착했습니다."))
                    }
                    "cyl" => {
                        let pat = BlockPattern::parse(
                            args.get(1)
                                .copied()
                                .ok_or("사용법: /brush cyl <pattern> [radius] [height]")?,
                            inst.block_table(),
                        )?;
                        let radius: i32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(3);
                        let height: i32 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(1);
                        check_cylinder_limit(radius, height, false)?;
                        self.brushes.insert(
                            (player, tool),
                            BrushTool {
                                kind: BrushKind::Cylinder {
                                    pattern: pat,
                                    radius,
                                    height,
                                },
                                mask: None,
                            },
                        );
                        Ok(format!(
                            "원기둥 브러시(반지름 {radius}, 높이 {height})를 장착했습니다."
                        ))
                    }
                    "smooth" => {
                        let radius: i32 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(3);
                        if radius < 1 {
                            return Err("반지름은 1 이상이어야 합니다.".into());
                        }
                        self.brushes.insert(
                            (player, tool),
                            BrushTool {
                                kind: BrushKind::Smooth { radius },
                                mask: None,
                            },
                        );
                        Ok(format!("스무스 브러시(반지름 {radius})를 장착했습니다."))
                    }
                    other => Err(format!("모르는 브러시입니다: `{other}`")),
                }
            }
            "mask" => {
                let tool = held_item_id(inst, player).ok_or("브러시 아이템을 손에 드세요.")?;
                let b = self
                    .brushes
                    .get_mut(&(player, tool))
                    .ok_or("손에 든 아이템에 브러시가 없습니다.")?;
                if args.is_empty() {
                    b.mask = None;
                    Ok("브러시 마스크를 해제했습니다.".into())
                } else {
                    b.mask = Some(BlockMask::parse(args[0], inst.block_table())?);
                    Ok(mc_text::korean::settle(&format!(
                        "브러시 마스크를 `{}`(으)로 설정했습니다.",
                        args[0]
                    )))
                }
            }
            "build" => {
                let sub = args.first().copied().ok_or("사용법: /build physics <on|off>")?;
                if sub.eq_ignore_ascii_case("physics") {
                    let next = match args.get(1).map(|s| s.to_ascii_lowercase()).as_deref() {
                        Some("on" | "true") => true,
                        Some("off" | "false") => false,
                        None => !inst.physics_enabled(),
                        _ => return Err("사용법: /build physics <on|off>".into()),
                    };
                    inst.set_physics_enabled(next);
                    Ok(format!(
                        "[빌드] 블록 물리 연산을 {}.",
                        if next { "켰습니다" } else { "껐습니다" }
                    ))
                } else {
                    Err("사용법: /build physics <on|off>".into())
                }
            }
            "map" => {
                let sub = args.first().copied().ok_or("사용법: /map save <name>")?;
                if !sub.eq_ignore_ascii_case("save") {
                    return Err("사용법: /map save <name>".into());
                }
                let raw_name = args.get(1).copied().ok_or("사용법: /map save <name>")?;
                let safe = sanitize_name(raw_name)?;
                let path = self.maps_dir.join(format!("{safe}.slime"));
                let chunks = inst.save_slime(&path)?;
                Ok(format!("[맵 저장] `{safe}.slime` 저장 완료 ({chunks}청크)."))
            }
            other => Err(format!("모르는 명령입니다: `{other}`")),
        }
    }
}

fn parse_move_stack_args<'a>(args: &[&'a str]) -> (bool, i32, Option<&'a str>) {
    let skip_air = args.contains(&"-a");
    let pos: Vec<&'a str> = args.iter().copied().filter(|&s| s != "-a").collect();
    if let Some(first) = pos.first()
        && let Ok(count) = first.parse::<i32>()
    {
        (skip_air, count, pos.get(1).copied())
    } else {
        (skip_air, 1, pos.first().copied())
    }
}

fn format_pos_msg(idx: u8, pos: BlockPos, vol: Option<usize>) -> String {
    match vol {
        Some(v) => format!("pos{idx} 설정: ({}, {}, {}) (총 {v}블록)", pos.x, pos.y, pos.z),
        None => format!("pos{idx} 설정: ({}, {}, {})", pos.x, pos.y, pos.z),
    }
}

fn sanitize_name(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim().trim_end_matches(".schem").trim_end_matches(".slime");
    if trimmed.is_empty()
        || !trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
    {
        return Err(format!("쓸 수 없는 이름입니다: `{raw}` (영문, 숫자, _, -)"));
    }
    Ok(trimmed.to_owned())
}

fn held_item_id(inst: &Instance, player: Uuid) -> Option<ItemId> {
    let inv = inst.inventory(player)?;
    let st = &inv.items[inv.selected];
    if st.is_empty() { None } else { Some(st.item) }
}

pub fn profile() -> SimProfile {
    SimProfile::build()
}

pub fn init(inst: &mut Instance) {
    inst.insert_resource(BuildState::default());
}

/// Editing maps and saving them is for admins. A build server on its own, without the platform
/// hub, has no ranks: whoever is let in there builds.
fn may_build(inst: &Instance, player: Uuid) -> bool {
    inst.service::<SharedHub>().is_none()
        || rank(inst, player).is_at_least(Rank::Admin)
        || inst.perms(player) & perms::DEV != 0
}

const NOT_A_BUILDER: &str = "[빌드] 건축은 관리자만 할 수 있습니다.";

pub fn install(r: &mut Registry) {
    r.hooks.join.on(|inst, ev| {
        if !may_build(inst, ev.player) {
            inst.set_game_mode_of(ev.player, 2);
            inst.set_allow_flight(ev.player, true);
            inst.send_message(ev.player, &Component::text(NOT_A_BUILDER));
            return;
        }
        inst.set_game_mode_of(ev.player, 1);
        inst.set_allow_flight(ev.player, true);
        inst.send_message(
            ev.player,
            &Component::text(
                "[빌드] 크리에이티브 & WorldEdit 준비 완료 (//wand, /build physics, /map save).",
            ),
        );
    });

    r.hooks.leave.on(|inst, ev| {
        if let Some(st) = inst.resource_mut::<BuildState>() {
            st.clear_player(ev.player);
        }
    });

    r.hooks.block_place.on(|inst, ev| {
        if !may_build(inst, ev.player) {
            ev.cancelled = true;
        }
    });
    r.hooks.block_break.on(|inst, ev| {
        if !may_build(inst, ev.player) {
            ev.cancelled = true;
        }
    });

    r.hooks.interact.on(|inst, ev| {
        let player = ev.player;
        if !may_build(inst, player) {
            ev.cancelled = true;
            return;
        }
        if ev.hand != 0 {
            return;
        }
        let wand_id = inst.item_table().get("wooden_axe");
        let held = held_item_id(inst, player);

        // Wand left/right click sets pos1/pos2 cleanly.
        if wand_id.is_some()
            && held == wand_id
            && let Some(pos) = ev.pos
            && matches!(
                ev.action,
                hk::InteractAction::LeftClickBlock | hk::InteractAction::RightClickBlock
            )
        {
            ev.cancelled = true;
            let msg = inst
                .resource_scope(|_, st: &mut BuildState| {
                    if ev.action == hk::InteractAction::LeftClickBlock {
                        let v = st.set_pos1(player, pos);
                        format_pos_msg(1, pos, v)
                    } else {
                        let v = st.set_pos2(player, pos);
                        format_pos_msg(2, pos, v)
                    }
                })
                .unwrap_or_default();
            inst.send_message(player, &Component::text(msg));
            return;
        }

        // Brush right-click application via raycast.
        if matches!(
            ev.action,
            hk::InteractAction::RightClickAir | hk::InteractAction::RightClickBlock
        ) && let Some(item_id) = held
        {
            let bound = inst
                .resource::<BuildState>()
                .is_some_and(|st| st.brushes.contains_key(&(player, item_id)));
            if !bound {
                return;
            }
            // The brush is a tool now: a block in hand is not placed as well.
            ev.cancelled = true;
            let tick = inst.ticks();
            if inst
                .resource_mut::<BuildState>()
                .is_some_and(|st| st.brushed.insert(player, tick) == Some(tick))
            {
                return;
            }
            let pos_eye = inst.position(player).map(|p| [p[0], p[1] + 1.62, p[2]]);
            let rot = inst.rotation(player);
            if let (Some(eye), Some((yaw, pitch))) = (pos_eye, rot) {
                inst.resource_scope(|inst, st: &mut BuildState| {
                    let Some(tool) = st.brushes.get(&(player, item_id)).cloned() else {
                        return;
                    };
                    let target = ev.pos.or_else(|| raycast_block(inst, eye, yaw, pitch, 120.0));
                    let Some(center) = target else { return };
                    let mask = tool.mask.as_ref();
                    let res = match tool.kind {
                        BrushKind::Sphere { pattern, radius } => {
                            make_sphere(inst, center, &pattern, radius, false, mask, &mut st.rng)
                        }
                        BrushKind::Cylinder {
                            pattern,
                            radius,
                            height,
                        } => make_cylinder(
                            inst,
                            center,
                            &pattern,
                            radius,
                            height,
                            ShapeOpts { hollow: false, mask },
                            &mut st.rng,
                        ),
                        BrushKind::Smooth { radius } => Ok(apply_smooth(inst, center, radius, mask)),
                    };
                    match res {
                        Ok(d) => st.push_delta(player, d),
                        Err(e) => inst.send_message(player, &Component::text(format!("[오류] {e}"))),
                    }
                });
            }
        }
    });

    let we_labels = [
        "/wand",
        "/pos1",
        "/pos2",
        "/expand",
        "/contract",
        "/shift",
        "/set",
        "/replace",
        "/walls",
        "/faces",
        "/move",
        "/stack",
        "/count",
        "/distr",
        "/copy",
        "/cut",
        "/paste",
        "/rotate",
        "/flip",
        "/undo",
        "/redo",
        "/schem",
        "/schematic",
        "/sphere",
        "/hsphere",
        "/cyl",
        "/hcyl",
        "/pyramid",
        "/hpyramid",
        "brush",
        "br",
        "mask",
        "build",
        "map",
    ];
    r.commands.legacy(
        &we_labels,
        CommandFn(|inst, player, _| {
            inst.send_message(player, &Component::text("[빌드] 명령어가 접수되었습니다."));
        }),
        0,
    );

    r.hooks.command.on(|inst, ev| {
        let first = ev
            .line
            .trim()
            .trim_start_matches('/')
            .split_whitespace()
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        let handled = matches!(
            first.as_str(),
            "wand"
                | "pos1"
                | "pos2"
                | "expand"
                | "contract"
                | "shift"
                | "set"
                | "replace"
                | "walls"
                | "faces"
                | "move"
                | "stack"
                | "count"
                | "distr"
                | "copy"
                | "cut"
                | "paste"
                | "rotate"
                | "flip"
                | "undo"
                | "redo"
                | "schem"
                | "schematic"
                | "sphere"
                | "hsphere"
                | "cyl"
                | "hcyl"
                | "pyramid"
                | "hpyramid"
                | "brush"
                | "br"
                | "mask"
                | "build"
                | "map"
        );
        if !handled {
            return;
        }
        ev.cancelled = true;
        let line = ev.line.clone();
        let player = ev.player;
        if !may_build(inst, player) {
            inst.send_message(player, &Component::text(NOT_A_BUILDER));
            return;
        }
        let out = inst
            .resource_scope(|inst, st: &mut BuildState| st.run_command(inst, player, &line))
            .unwrap_or_else(|| Err("BuildState missing".into()));
        let msg = match out {
            Ok(m) => m,
            Err(e) => format!("[오류] {e}"),
        };
        inst.send_message(player, &Component::text(msg));
    });
}

pub fn setup() -> Setup {
    Setup {
        profile: profile(),
        install,
        init,
        guard: || Box::new(meteus_sim::guard::NoGuard),
    }
}
