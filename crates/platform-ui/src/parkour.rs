//! Course parkour (`content/parkour.json`) and endless parkour (`content/parkour-endless.json`),
//! including unique hologram placement registration (preventing 3x duplicates).

use crate::hologram::HologramRegistry;
use crate::lang::Messages;
use crate::leaderboards::{LeaderboardDef, LeaderboardRegistry};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ParkourPoint {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    #[serde(default)]
    pub yaw: f32,
    #[serde(default)]
    pub pitch: f32,
}

impl ParkourPoint {
    /// `Parkours.Point.at`: `(x + 0.5, y, z + 0.5)` with the point's yaw/pitch.
    pub fn at(&self) -> ([f64; 3], (f32, f32)) {
        (
            [self.x as f64 + 0.5, self.y as f64, self.z as f64 + 0.5],
            (self.yaw, self.pitch),
        )
    }

    /// The block position this plate occupies (`Parkours.Point.is`).
    pub fn block_pos(&self) -> [i32; 3] {
        [self.x, self.y, self.z]
    }

    pub fn matches_block(&self, pos: [i32; 3]) -> bool {
        self.x == pos[0] && self.y == pos[1] && self.z == pos[2]
    }
}

/// `Parkours.seconds`: `"%d.%03d"` seconds with milliseconds.
pub fn format_seconds(millis: i64) -> String {
    let millis = millis.max(0);
    format!("{}.{:03}", millis / 1000, millis % 1000)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ParkourCourse {
    pub id: String,
    pub name: String,
    pub world: String,
    pub start: ParkourPoint,
    pub end: ParkourPoint,
    pub restart: ParkourPoint,
    pub checkpoints: Vec<ParkourPoint>,
}

#[derive(Clone, Debug, Deserialize)]
struct CourseFile {
    courses: Vec<ParkourCourse>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EndlessFallPoint {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    #[serde(default)]
    pub yaw: f32,
    #[serde(default)]
    pub pitch: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EndlessArea {
    pub id: String,
    pub name: String,
    pub world: String,
    pub difficulty: String,
    pub max: usize,
    pub from: [i32; 3],
    pub to: [i32; 3],
    pub fall: EndlessFallPoint,
}

impl EndlessArea {
    pub fn min_x(&self) -> i32 {
        self.from[0].min(self.to[0])
    }
    pub fn max_x(&self) -> i32 {
        self.from[0].max(self.to[0])
    }
    pub fn min_y(&self) -> i32 {
        self.from[1].min(self.to[1])
    }
    pub fn max_y(&self) -> i32 {
        self.from[1].max(self.to[1])
    }
    pub fn min_z(&self) -> i32 {
        self.from[2].min(self.to[2])
    }
    pub fn max_z(&self) -> i32 {
        self.from[2].max(self.to[2])
    }

    /// Distance to the closest area wall (`Endless.Area.wallDistance`).
    pub fn wall_distance(&self, x: i32, y: i32, z: i32) -> i32 {
        (x - self.min_x())
            .min(self.max_x() - x)
            .min(y - self.min_y())
            .min(self.max_y() - y)
            .min(z - self.min_z())
            .min(self.max_z() - z)
    }

    pub fn contains(&self, x: i32, y: i32, z: i32) -> bool {
        x >= self.min_x()
            && x <= self.max_x()
            && y >= self.min_y()
            && y <= self.max_y()
            && z >= self.min_z()
            && z <= self.max_z()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EndlessPalette {
    pub id: String,
    pub blocks: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EndlessConfig {
    pub areas: Vec<EndlessArea>,
    #[serde(rename = "balancedStart")]
    pub balanced_start: HashMap<String, i32>,
    pub jumps: HashMap<String, [i32; 2]>,
    pub palette: Vec<EndlessPalette>,
    #[serde(rename = "rewardEvery")]
    pub reward_every: i32,
    #[serde(rename = "kickTime")]
    pub kick_time: i32,
    #[serde(rename = "jumpsAhead")]
    pub jumps_ahead: usize,
    #[serde(rename = "jumpSound")]
    pub jump_sound: String,
    pub particle: String,
    #[serde(rename = "particleCount")]
    pub particle_count: i32,
}

impl EndlessConfig {
    pub fn palette_entry(&self, id: &str) -> Option<&EndlessPalette> {
        self.palette.iter().find(|p| p.id == id)
    }
}

#[derive(Clone, Debug)]
pub struct ActiveCourseRun {
    pub course_id: String,
    pub started_ms: i64,
    pub checkpoint: usize,
}

#[derive(Clone, Debug)]
pub struct EndlessRun {
    pub area_id: String,
    pub score: i32,
    pub palette_id: String,
    pub blocks: Vec<[i32; 3]>,
    pub last_move_ms: i64,
}

#[derive(Debug, Default)]
pub struct ParkourService {
    pub courses: Vec<ParkourCourse>,
    pub endless: Option<EndlessConfig>,
    pub course_runs: HashMap<Uuid, ActiveCourseRun>,
    pub endless_runs: HashMap<Uuid, EndlessRun>,
}

impl ParkourService {
    pub fn load(content_dir: &Path) -> Result<Self, String> {
        let course_src = std::fs::read_to_string(content_dir.join("parkour.json"))
            .map_err(|e| format!("reading parkour.json: {e}"))?;
        let cf: CourseFile =
            serde_json::from_str(&course_src).map_err(|e| format!("parsing parkour.json: {e}"))?;

        let endless_path = content_dir.join("parkour-endless.json");
        let endless = if endless_path.exists() {
            let esrc = std::fs::read_to_string(&endless_path)
                .map_err(|e| format!("reading parkour-endless.json: {e}"))?;
            let cfg: EndlessConfig =
                serde_json::from_str(&esrc).map_err(|e| format!("parsing parkour-endless.json: {e}"))?;
            Some(cfg)
        } else {
            None
        };

        Ok(Self {
            courses: cf.courses,
            endless,
            course_runs: HashMap::new(),
            endless_runs: HashMap::new(),
        })
    }

    /// Registers course plate holograms under deterministic ids so repeated calls update
    /// in place instead of spawning duplicates.
    pub fn decorate_world(&self, world: &str, holograms: &mut HologramRegistry, messages: &Messages) {
        let start_tmpl = messages
            .raw("parkour.holo.start")
            .unwrap_or("<green>시작</green>")
            .to_owned();
        let end_tmpl = messages
            .raw("parkour.holo.end")
            .unwrap_or("<gold>도착</gold>")
            .to_owned();
        for c in &self.courses {
            if c.world != world {
                continue;
            }
            let title_line = format!("<blue><bold><underlined>{}</underlined></bold></blue>", c.name);
            holograms.upsert(
                format!("parkour:{}:start", c.id),
                world,
                [
                    c.start.x as f64 + 0.5,
                    c.start.y as f64 + 2.2,
                    c.start.z as f64 + 0.5,
                ],
                vec![title_line.clone(), start_tmpl.clone()],
                false,
            );
            holograms.upsert(
                format!("parkour:{}:end", c.id),
                world,
                [c.end.x as f64 + 0.5, c.end.y as f64 + 2.2, c.end.z as f64 + 0.5],
                vec![title_line.clone(), end_tmpl.clone()],
                false,
            );
            for (idx, cp) in c.checkpoints.iter().enumerate() {
                let cp_line = messages
                    .raw("parkour.holo.checkpoint")
                    .map(|tmpl| tmpl.replace("<n>", &(idx + 1).to_string()))
                    .unwrap_or_else(|| format!("<blue><bold>체크포인트 #{}", idx + 1));
                holograms.upsert(
                    format!("parkour:{}:cp{}", c.id, idx + 1),
                    world,
                    [cp.x as f64 + 0.5, cp.y as f64 + 2.2, cp.z as f64 + 0.5],
                    vec![title_line.clone(), cp_line],
                    false,
                );
            }
        }
    }

    pub fn course(&self, id: &str) -> Option<&ParkourCourse> {
        self.courses.iter().find(|c| c.id == id)
    }

    /// The course whose plates live in `world` (only one course per lobby world in the content).
    pub fn course_for_world(&self, world: &str) -> Option<&ParkourCourse> {
        self.courses.iter().find(|c| c.world == world)
    }

    pub fn endless_area(&self, id: &str) -> Option<&EndlessArea> {
        self.endless.as_ref()?.areas.iter().find(|a| a.id == id)
    }

    /// The endless area of `world` (`Endless.start` with `areaId == null`).
    pub fn endless_area_for_world(&self, world: &str) -> Option<&EndlessArea> {
        self.endless.as_ref()?.areas.iter().find(|a| a.world == world)
    }

    /// Registers the course time boards and the endless best score board on `reg`
    /// (`Parkours` constructor registers `parkour:<id>` per course, `Endless` registers
    /// `parkour:endless`).
    pub fn register_leaderboards(&self, reg: &mut LeaderboardRegistry) {
        for c in &self.courses {
            reg.register(LeaderboardDef {
                id: format!("parkour:{}", c.id),
                game: "parkour".into(),
                title: format!("{} 기록", c.name),
                mode: format!("parkour:{}", c.id),
                stat: None,
                unit: String::new(),
            });
        }
        if self.endless.is_some() {
            reg.register(LeaderboardDef {
                id: "parkour:endless".into(),
                game: "parkour".into(),
                title: "무한 파쿠르 최고 점수".into(),
                mode: "parkour".into(),
                stat: Some("endless".into()),
                unit: "점".into(),
            });
        }
    }

    pub fn is_active(&self, player: Uuid) -> bool {
        self.course_runs.contains_key(&player) || self.endless_runs.contains_key(&player)
    }

    pub fn remove_player(&mut self, player: Uuid) {
        self.course_runs.remove(&player);
        self.endless_runs.remove(&player);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn service() -> ParkourService {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../content");
        ParkourService::load(&dir).expect("load parkour content")
    }

    #[test]
    fn course_plates_and_endless_areas_follow_the_content() {
        let svc = service();
        let ids: Vec<&str> = svc.courses.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, vec!["hub", "buildbattle", "bedwars", "skywars"]);
        let hub = svc.course_for_world("lobby2").expect("hub course");
        assert_eq!(hub.id, "hub");
        assert_eq!(
            hub.start.at(),
            ([61.5, 63.0, -58.5], (hub.start.yaw, hub.start.pitch))
        );
        assert!(hub.start.matches_block([61, 63, -59]));
        assert!(!hub.start.matches_block([62, 63, -59]));
        assert_eq!(hub.checkpoints.len(), 3);
        assert_eq!(hub.checkpoints[0].block_pos(), [39, 68, -41]);
        assert_eq!(format_seconds(61_500), "61.500");
        assert_eq!(format_seconds(-5), "0.000");

        // `Endless.start` without an area id uses the world's area.
        let area = svc.endless_area_for_world("lobby2").expect("lobby endless area");
        assert_eq!(area.id, "lobby");
        assert_eq!(area.max, 1000);
        assert!(area.contains(0, 80, 0));
        assert!(!area.contains(100, 80, 0));
        assert_eq!(area.wall_distance(0, 80, 0), 8);
        assert_eq!(svc.endless_area("tb").map(|a| a.world.as_str()), Some("tblobby"));
    }

    #[test]
    fn parkour_boards_are_registered_after_the_configured_boards() {
        let svc = service();
        let mut reg = LeaderboardRegistry::from_json_str(
            r#"{"boards":[{"id":"bedwars:solo","game":"bedwars","title":"배드워즈 솔로","mode":"bedwars:solo"}]}"#,
        )
        .unwrap();
        svc.register_leaderboards(&mut reg);
        let ids: Vec<&str> = reg.ordered().iter().map(|b| b.id.as_str()).collect();
        assert_eq!(
            ids,
            vec![
                "bedwars:solo",
                "parkour:hub",
                "parkour:buildbattle",
                "parkour:bedwars",
                "parkour:skywars",
                "parkour:endless"
            ]
        );
        let hub_board = reg.get("parkour:hub").unwrap();
        assert_eq!(hub_board.game, "parkour");
        assert_eq!(hub_board.mode, "parkour:hub");
        assert_eq!(hub_board.title, "로비 파쿠르 기록");
        assert!(hub_board.is_parkour());
        let endless = reg.get("parkour:endless").unwrap();
        assert_eq!(endless.mode, "parkour");
        assert_eq!(endless.stat.as_deref(), Some("endless"));
        assert_eq!(endless.unit, "점");
        assert_eq!(endless.game, "parkour");
        // Re-registering updates in place instead of duplicating.
        svc.register_leaderboards(&mut reg);
        assert_eq!(reg.ordered().len(), 6);
    }
}
