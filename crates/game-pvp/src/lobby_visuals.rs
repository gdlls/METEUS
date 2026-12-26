//! Client-visible virtual entities for `pvp_lobby`:
//! - Full-body skinned NPCs (`platform_ui::npc`), whose skins go round the six of `platform_ui::skins`.
//! - Title (`2.4x`) & online-count (`1.0x`) `TextDisplay` holograms + `1.0 x 2.0` `Interaction` hitbox.
//! - 4 interactive 15-line Leaderboard `TextDisplay` holograms (`0.9x`) + `2.2 x 5.05` `Interaction` hitbox.

use crate::hud::tier_badge_component;
use crate::lobby::{PvpLeaderboard, PvpNpcKind};
use crate::network::context;
use crate::ranked::{KitRating, OverallRating, TierPolicy};
use mc_proto::ProtocolVersion;
use mc_proto::entity_data;
use mc_proto::packets::play::{AddEntity, DataEntry, DataValue, RemoveEntities, SetEntityData};
use mc_text::Component;
use mc_text::layout::CHAT_WIDTH;
use mc_text::minimessage::parse as mini;
use meteus_sim::instance::Instance;
use platform_ui::npc::{NpcBody, SkinTexture, Unlisting, npc_uuid, respawn_body, spawn_body};
use platform_ui::skins::Skins;
use platform_ui::table::{Row, places, ranking};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use uuid::Uuid;

const LINE_COUNT: usize = 15;
const LB_BASE_Y_OFFSET: f64 = 1.8;
const LB_LINE_SPACING: f64 = 0.25;
const LB_TEXT_SCALE: f32 = 0.9;

#[derive(Clone, Debug)]
pub struct NpcEntitySlot {
    pub kind: PvpNpcKind,
    pub body_id: i32,
    pub title_id: i32,
    pub count_id: i32,
    pub interact_id: i32,
    pub last_count: usize,
    /// The skin everyone sees it with; the NPC of the own record looks like its viewer.
    skin: Option<Arc<SkinTexture>>,
}

impl NpcEntitySlot {
    fn uuid(&self) -> Uuid {
        npc_uuid(&format!("pvp:{}", self.kind.id()))
    }

    fn is_viewer(&self) -> bool {
        self.kind == PvpNpcKind::Stats
    }

    fn body<'a>(&'a self, skin: Option<&'a SkinTexture>) -> NpcBody<'a> {
        let (pos, yaw) = self.kind.default_pos();
        NpcBody {
            entity_id: self.body_id,
            uuid: self.uuid(),
            name: self.kind.id(),
            pos,
            yaw,
            pitch: 0.0,
            skin,
        }
    }
}

#[derive(Clone, Debug)]
pub struct LeaderboardEntitySlot {
    pub id: String,
    pub interact_id: i32,
    pub line_ids: [i32; LINE_COUNT],
    pub last_lines: Vec<Component>,
}

/// Manages client-visible virtual NPCs and Leaderboard holograms for `pvp_lobby`.
#[derive(Debug, Default)]
pub struct LobbyVisuals {
    pub npcs: Vec<NpcEntitySlot>,
    pub leaderboards: Vec<LeaderboardEntitySlot>,
    pub entity_to_npc: HashMap<i32, PvpNpcKind>,
    pub entity_to_lb: HashMap<i32, String>,
    pub spawned_for: HashSet<Uuid>,
    pub unlisting: Unlisting,
    /// [`Skins::version`] when the NPCs were last given their skins.
    skins_seen: u64,
    /// The viewers' own skins on the NPC of their record.
    own: HashMap<Uuid, Option<Arc<SkinTexture>>>,
}

impl LobbyVisuals {
    pub fn init(
        &mut self,
        base_id: i32,
        npcs: &HashMap<PvpNpcKind, i32>,
        leaderboards: &HashMap<String, i32>,
    ) {
        self.npcs.clear();
        self.leaderboards.clear();
        self.entity_to_npc.clear();
        self.entity_to_lb.clear();

        let mut next = base_id;
        let mut alloc = || {
            let id = next;
            next += 1;
            id
        };

        for kind in PvpNpcKind::ALL {
            let interact_id = *npcs.get(&kind).unwrap_or(&base_id);
            let interact_id = if npcs.contains_key(&kind) {
                interact_id
            } else {
                alloc()
            };
            let body_id = alloc();
            let title_id = alloc();
            let count_id = alloc();
            for eid in [interact_id, body_id, title_id, count_id] {
                self.entity_to_npc.insert(eid, kind);
            }
            self.npcs.push(NpcEntitySlot {
                kind,
                body_id,
                title_id,
                count_id,
                interact_id,
                last_count: usize::MAX,
                skin: None,
            });
        }

        for id in ["kills", "streak", "category_rating", "overall_rating"] {
            let interact_id = *leaderboards.get(id).unwrap_or(&0);
            let interact_id = if interact_id != 0 { interact_id } else { alloc() };
            self.entity_to_lb.insert(interact_id, id.to_owned());
            let mut line_ids = [0i32; LINE_COUNT];
            for slot in &mut line_ids {
                let eid = alloc();
                *slot = eid;
                self.entity_to_lb.insert(eid, id.to_owned());
            }
            self.leaderboards.push(LeaderboardEntitySlot {
                id: id.to_owned(),
                interact_id,
                line_ids,
                last_lines: Vec::new(),
            });
        }
    }

    pub fn despawn_for(&mut self, inst: &Instance, viewer: Uuid) {
        self.spawned_for.remove(&viewer);
        self.own.remove(&viewer);
        self.unlisting.finish(inst, viewer);
        let mut ids = Vec::new();
        for n in &self.npcs {
            ids.extend([n.body_id, n.title_id, n.count_id, n.interact_id]);
        }
        for lb in &self.leaderboards {
            ids.push(lb.interact_id);
            ids.extend(lb.line_ids);
        }
        if !ids.is_empty() {
            inst.send_packet_to(viewer, &RemoveEntities(ids));
        }
    }

    pub fn spawn_all_for(
        &mut self,
        inst: &Instance,
        viewer: Uuid,
        npc_counts: &HashMap<PvpNpcKind, usize>,
        lb_lines: &HashMap<String, Vec<Component>>,
    ) {
        let Some(v) = inst.player_version(viewer) else {
            return;
        };
        if !self.spawned_for.insert(viewer) {
            self.despawn_for(inst, viewer);
            self.spawned_for.insert(viewer);
        }

        self.refresh_skins(inst);
        let own = Skins::of(inst).viewer(inst, viewer);
        self.own.insert(viewer, own.clone());
        for slot in &mut self.npcs {
            let count = *npc_counts.get(&slot.kind).unwrap_or(&0);
            slot.last_count = count;
            let skin = if slot.is_viewer() { &own } else { &slot.skin };
            let body = slot.body(skin.as_deref());
            spawn_npc_for_viewer(inst, viewer, v, slot, &body, count, &mut self.unlisting);
        }

        for lb in &mut self.leaderboards {
            let Some(pos) = leaderboard_pos(&lb.id) else {
                continue;
            };
            let lines = lb_lines.get(&lb.id).cloned().unwrap_or_default();
            spawn_lb_for_viewer(inst, viewer, v, lb, pos, &lines);
            if lb.last_lines.is_empty() {
                lb.last_lines = lines;
            }
        }
    }

    /// Gives every NPC the skin its place has now; those on screen appear anew with it.
    fn refresh_skins(&mut self, inst: &Instance) {
        let skins = Skins::of(inst);
        if std::mem::replace(&mut self.skins_seen, skins.version()) == skins.version() {
            return;
        }
        self.refresh_own(inst, &skins);
        let cast = self.npcs.iter_mut().filter(|slot| !slot.is_viewer());
        for (place, slot) in cast.enumerate() {
            let skin = skins.cast(place);
            if slot.skin == skin {
                continue;
            }
            slot.skin = skin;
            for &viewer in &self.spawned_for {
                if let Some(v) = inst.player_version(viewer)
                    && respawn_body(inst, viewer, v, &slot.body(slot.skin.as_deref()))
                {
                    self.unlisting.schedule(inst, viewer, slot.uuid());
                }
            }
        }
    }

    /// Skins of players who came without textures arrive some time after them.
    fn refresh_own(&mut self, inst: &Instance, skins: &Skins) {
        for slot in self.npcs.iter().filter(|slot| slot.is_viewer()) {
            for (&viewer, shown) in &mut self.own {
                let skin = skins.viewer(inst, viewer);
                if skin == *shown {
                    continue;
                }
                *shown = skin;
                if let Some(v) = inst.player_version(viewer)
                    && respawn_body(inst, viewer, v, &slot.body(shown.as_deref()))
                {
                    self.unlisting.schedule(inst, viewer, slot.uuid());
                }
            }
        }
    }

    /// Refreshes changed NPC online-count TextDisplays and Leaderboard lines.
    pub fn tick_sync(
        &mut self,
        inst: &Instance,
        npc_counts: &HashMap<PvpNpcKind, usize>,
        lb_lines: &HashMap<String, Vec<Component>>,
        update_npcs: bool,
        update_lbs: bool,
    ) {
        self.unlisting.tick(inst);
        if update_npcs {
            self.refresh_skins(inst);
        }

        if update_npcs {
            for slot in &mut self.npcs {
                let count = *npc_counts.get(&slot.kind).unwrap_or(&0);
                if count != slot.last_count {
                    slot.last_count = count;
                    let text = slot.kind.subtitle_component(count);
                    for viewer in &self.spawned_for {
                        if let Some(v) = inst.player_version(*viewer) {
                            inst.send_packet_to(
                                *viewer,
                                &SetEntityData {
                                    entity_id: slot.count_id,
                                    entries: vec![text_entry(v, &text)],
                                },
                            );
                        }
                    }
                }
            }
        }

        if update_lbs {
            for lb in &mut self.leaderboards {
                let Some(next) = lb_lines.get(&lb.id) else {
                    continue;
                };
                for (i, line) in next.iter().take(LINE_COUNT).enumerate() {
                    if lb.last_lines.get(i) != Some(line) {
                        for viewer in &self.spawned_for {
                            if let Some(v) = inst.player_version(*viewer) {
                                inst.send_packet_to(
                                    *viewer,
                                    &SetEntityData {
                                        entity_id: lb.line_ids[i],
                                        entries: vec![text_entry(v, line)],
                                    },
                                );
                            }
                        }
                    }
                }
                lb.last_lines = next.clone();
            }
        }
    }
}

fn spawn_npc_for_viewer(
    inst: &Instance,
    viewer: Uuid,
    v: ProtocolVersion,
    slot: &NpcEntitySlot,
    body: &NpcBody<'_>,
    count: usize,
    unlisting: &mut Unlisting,
) {
    // 1. Body (`Mannequin` on 1.21.9+, fake `Player` on < 1.21.9).
    let (pos, _) = slot.kind.default_pos();
    if spawn_body(inst, viewer, v, body) {
        unlisting.schedule(inst, viewer, slot.uuid());
    }

    // 2. Title TextDisplay (2.4x scale at +2.50y).
    spawn_text_display(
        inst,
        viewer,
        v,
        slot.title_id,
        [pos[0], pos[1] + 2.50, pos[2]],
        2.4,
        &slot.kind.title(&context(inst).messages),
    );

    // 3. Online count / subtitle TextDisplay (1.0x scale at +2.12y).
    spawn_text_display(
        inst,
        viewer,
        v,
        slot.count_id,
        [pos[0], pos[1] + 2.12, pos[2]],
        1.0,
        &slot.kind.subtitle_component(count),
    );

    // 4. Click box (`minecraft:interaction` 1.0 x 2.0).
    spawn_interaction(inst, viewer, slot.interact_id, pos, 1.0, 2.0);
}

fn spawn_lb_for_viewer(
    inst: &Instance,
    viewer: Uuid,
    v: ProtocolVersion,
    lb: &LeaderboardEntitySlot,
    pos: [f64; 3],
    lines: &[Component],
) {
    let count = LINE_COUNT;
    for (i, &eid) in lb.line_ids.iter().enumerate() {
        let y = pos[1] + LB_BASE_Y_OFFSET + ((count - 1 - i) as f64) * LB_LINE_SPACING;
        let line = lines.get(i).cloned().unwrap_or_else(|| Component::text(""));
        spawn_text_display(inst, viewer, v, eid, [pos[0], y, pos[2]], LB_TEXT_SCALE, &line);
    }
    let height = (LB_BASE_Y_OFFSET - 0.5 + (count as f64) * LB_LINE_SPACING) as f32;
    spawn_interaction(
        inst,
        viewer,
        lb.interact_id,
        [pos[0], pos[1] + 0.5, pos[2]],
        2.2,
        height,
    );
}

fn spawn_text_display(
    inst: &Instance,
    viewer: Uuid,
    v: ProtocolVersion,
    entity_id: i32,
    pos: [f64; 3],
    scale: f32,
    text: &Component,
) {
    let Some(entity_type) = inst.entity_type_id_for(viewer, "minecraft:text_display") else {
        return;
    };
    let uuid = Uuid::from_u128(0x5445_5854_0000_0000_0000_0000_0000_0000u128 | (entity_id as u64 as u128));
    inst.send_packet_to(
        viewer,
        &AddEntity {
            id: entity_id,
            uuid,
            entity_type,
            pos,
            velocity: [0.0; 3],
            pitch: 0,
            yaw: 0,
            head_yaw: 0,
            data: 0,
        },
    );
    let mut entries = vec![
        DataEntry {
            index: 12,
            serializer: entity_data::vector3(v),
            value: DataValue::Vector3([scale, scale, scale]),
        },
        DataEntry {
            index: 15,
            serializer: 0,
            value: DataValue::Byte(3), // Billboard = CENTER
        },
        text_entry(v, text),
        DataEntry {
            index: 24,
            serializer: 1,
            value: DataValue::Int(200),
        },
        DataEntry {
            index: 25,
            serializer: 1,
            value: DataValue::Int(0), // Transparent background
        },
        DataEntry {
            index: 27,
            serializer: 0,
            value: DataValue::Byte(0x01), // Shadowed = true
        },
    ];
    entries.sort_by_key(|e| e.index);
    inst.send_packet_to(viewer, &SetEntityData { entity_id, entries });
}

fn spawn_interaction(inst: &Instance, viewer: Uuid, entity_id: i32, pos: [f64; 3], width: f32, height: f32) {
    let Some(entity_type) = inst.entity_type_id_for(viewer, "minecraft:interaction") else {
        return;
    };
    let uuid = Uuid::from_u128(0x494e_5452_0000_0000_0000_0000_0000_0000u128 | (entity_id as u64 as u128));
    inst.send_packet_to(
        viewer,
        &AddEntity {
            id: entity_id,
            uuid,
            entity_type,
            pos,
            velocity: [0.0; 3],
            pitch: 0,
            yaw: 0,
            head_yaw: 0,
            data: 0,
        },
    );
    inst.send_packet_to(
        viewer,
        &SetEntityData {
            entity_id,
            entries: vec![
                DataEntry {
                    index: 8,
                    serializer: 3,
                    value: DataValue::Float(width),
                },
                DataEntry {
                    index: 9,
                    serializer: 3,
                    value: DataValue::Float(height),
                },
                DataEntry {
                    index: 10,
                    serializer: 8,
                    value: DataValue::Bool(true),
                },
            ],
        },
    );
}

fn text_entry(v: ProtocolVersion, text: &Component) -> DataEntry {
    DataEntry {
        index: 23,
        serializer: 5,
        value: DataValue::Raw({
            let mut buf = Vec::new();
            mc_proto::buf::put_nbt(&mut buf, Some(&text.to_nbt(v.number())));
            buf
        }),
    }
}

pub fn leaderboard_pos(id: &str) -> Option<[f64; 3]> {
    match id {
        "kills" => Some([58.5, 93.0, -51.5]),
        "streak" => Some([58.5, 93.0, -47.5]),
        "category_rating" => Some([-37.5, 93.0, -51.5]),
        "overall_rating" => Some([-37.5, 93.0, -47.5]),
        _ => None,
    }
}

/// Builds the exact 15 MiniMessage lines (`LeaderboardService.java`) for a lobby leaderboard.
pub fn build_leaderboard_lines(inst: &Instance, lb: &PvpLeaderboard, now_ms: i64) -> Vec<Component> {
    let ctx = context(inst);
    let hub = ctx.hub.lock();
    let mut game = ctx.game.lock();

    let kills = match lb.id.as_str() {
        "kills" | "streak" => {
            let days = crate::store::period_days(lb.current_filter());
            game.kill_board(days, lb.id == "streak", 10, now_ms)
        }
        _ => Vec::new(),
    };
    let game = game;
    let name_of = |uuid: Uuid| game.name(&hub, uuid);

    // Name, value, unit and the tier badge of a rating.
    let mut rows: Vec<(String, i64, &str, Option<Component>)> = Vec::new();
    match lb.id.as_str() {
        "kills" | "streak" => {
            let unit = if lb.id == "kills" { "킬" } else { "연킬" };
            for (u, v) in kills {
                rows.push((name_of(u), v as i64, unit, None));
            }
        }
        "category_rating" => {
            let kit = lb.current_filter();
            let ranked = &game.ranked;
            let cfg = &ranked.config;
            let thresholds = ranked.thresholds_for(kit);
            let mut entries: Vec<(Uuid, i64, Component)> = ranked
                .profiles
                .iter()
                .filter_map(|(&u, kits)| {
                    let kr: &KitRating = kits.get(kit)?;
                    if kr.games() == 0 {
                        return None;
                    }
                    let input = TierPolicy::kit_input(kr, cfg);
                    let seat = ranked.seats.get(kit).and_then(|s| s.seat_of(u));
                    let view = TierPolicy::view(
                        &input,
                        &thresholds,
                        cfg.demotion_buffer,
                        cfg.retired_after_days,
                        seat,
                        now_ms,
                    );
                    Some((u, view.rating.round() as i64, tier_badge_component(&view)))
                })
                .collect();
            entries.sort_by_key(|e| (std::cmp::Reverse(e.1), e.0));
            for (u, rating, badge) in entries.into_iter().take(10) {
                rows.push((name_of(u), rating, "", Some(badge)));
            }
        }
        "overall_rating" => {
            let ranked = &game.ranked;
            let cfg = &ranked.config;
            let mut entries: Vec<(Uuid, i64, Component)> = ranked
                .profiles
                .iter()
                .filter_map(|(&u, kits)| {
                    let total_games: i32 = kits.values().map(KitRating::games).sum();
                    if total_games == 0 {
                        return None;
                    }
                    let res = OverallRating::compute(kits, cfg, now_ms);
                    let thresholds = ranked.overall_thresholds_for(kits, now_ms);
                    let input = OverallRating::input(&res, 0, cfg);
                    let view = TierPolicy::view(
                        &input,
                        &thresholds,
                        cfg.demotion_buffer,
                        cfg.retired_after_days,
                        None,
                        now_ms,
                    );
                    Some((u, view.rating.round() as i64, tier_badge_component(&view)))
                })
                .collect();
            entries.sort_by_key(|e| (std::cmp::Reverse(e.1), e.0));
            for (u, rating, badge) in entries.into_iter().take(10) {
                rows.push((name_of(u), rating, "", Some(badge)));
            }
        }
        _ => {}
    }

    let title = match lb.id.as_str() {
        "kills" => "<gradient:#FF5555:#FFAA00><bold>⚔ 킬 수 리더보드 ⚔</bold></gradient>",
        "streak" => "<gradient:#FF4500:#FFD700><bold>🔥 연킬 수 리더보드 🔥</bold></gradient>",
        "category_rating" => "<gradient:#00FFFF:#55FF55><bold>🛡 종목별 레이팅 🛡</bold></gradient>",
        "overall_rating" => "<gradient:#FFAA00:#FF5500><bold>👑 전체 레이팅 👑</bold></gradient>",
        _ => "<white>리더보드</white>",
    };

    let current = lb.current_filter();
    let mut tabs = String::new();
    for (i, f) in lb.filters.iter().enumerate() {
        if i > 0 {
            tabs.push(' ');
        }
        if f == current {
            tabs.push_str("<yellow><bold><u>");
            tabs.push_str(f);
            tabs.push_str("</u></bold></yellow>");
        } else {
            tabs.push_str("<dark_gray>");
            tabs.push_str(f);
            tabs.push_str("</dark_gray>");
        }
    }

    let mut out = Vec::with_capacity(LINE_COUNT);
    out.push(mini(title));
    out.push(mini(&tabs));
    out.push(ctx.messages.get("top.rule", &[]));
    let values: Vec<i64> = rows.iter().map(|r| r.1).collect();
    let table: Vec<Row> = rows
        .iter()
        .zip(places(&values))
        .map(|((name, value, unit, badge), place)| {
            let mut row = Row::new(place, name);
            match badge {
                Some(badge) => {
                    row.values.push(badge.clone());
                    row.rating(&ctx.messages, value)
                }
                None => row.value(&ctx.messages, format!("{value}{unit}")),
            }
        })
        .collect();
    if table.is_empty() {
        out.push(ctx.messages.get("table.empty", &[]));
    } else {
        out.extend(ranking(&ctx.messages, &table, CHAT_WIDTH));
    }
    out.resize(3 + 10, Component::empty());
    out.push(ctx.messages.get("top.rule", &[]));
    let note = if lb.filters.len() > 1 {
        "top.switch"
    } else {
        "top.note"
    };
    out.push(ctx.messages.get(note, &[]));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lobby::{HUB_SPAWN, HUB_YAW, PvpLobbyState};
    use crate::test_support::{attach, spawn_instance};
    use meteus_runtime::Runnable;

    #[test]
    fn golden_npc_texts_and_leaderboards() {
        use mc_text::layout::marked;
        let mut inst = spawn_instance("pvp_lobby", crate::setup_lobby(), (HUB_SPAWN, HUB_YAW));
        let players = ["Hero", "LongestName_1234"].map(|n| attach(&mut inst, n));
        let ctx = context(&inst).clone();
        for (kind, name, from, to, line) in [
            (PvpNpcKind::FieldFight, "난투장", "#55FF55", "#C2FFC2", "<green>5"),
            (PvpNpcKind::Ranked, "랭크전", "#FFAA00", "#FF5500", "<gold>5"),
            (PvpNpcKind::Pot, "POT", "#FF55FF", "#FFC2FF", "<light_purple>5"),
            (PvpNpcKind::Underwater, "수중전", "#3399FF", "#55FFFF", "<aqua>5"),
            (PvpNpcKind::Ffa, "연습장", "#55FFFF", "#C2FFFF", "<aqua>5"),
            (PvpNpcKind::Stats, "내 전적", "#FFF4C2", "#FFA21A", ""),
        ] {
            let title = kind.title(&ctx.messages);
            assert_eq!(title.plain(), name);
            let look = marked(&title);
            assert!(look.starts_with(&format!("<{from}*>")), "{look}");
            let last = name.chars().last().unwrap();
            assert!(look.ends_with(&format!("<{to}*>{last}")), "{look}");
            let below = match line {
                "" => "<gold>▶ <gray>클릭하여 전적 확인".to_owned(),
                count => format!("<white>온라인: {count}"),
            };
            assert_eq!(marked(&kind.subtitle_component(5)), below);
        }

        for (player, kills) in players.into_iter().zip([1200, 7]) {
            ctx.game.lock().stats.entry(player).or_default().kills = kills;
        }
        let board = |id: &str| {
            let st = inst.resource::<PvpLobbyState>().unwrap();
            let lb = st.leaderboards.iter().find(|lb| lb.id == id).unwrap();
            let lines = build_leaderboard_lines(&inst, lb, 0);
            let look: Vec<String> = lines.iter().map(marked).collect();
            println!(
                "{}\n",
                lines.iter().map(Component::plain).collect::<Vec<_>>().join("\n")
            );
            assert_eq!(look.len(), LINE_COUNT);
            (lines, look)
        };
        let (lines, look) = board("kills");
        assert_eq!(lines[0].plain(), "⚔ 킬 수 리더보드 ⚔");
        assert_eq!(lines[1].plain(), "1일 1달 1년 전체");
        assert!(look[1].ends_with("<yellow*>전체"), "{}", look[1]);
        assert_eq!(look[2], "<dark_gray>────────────");
        assert!(
            look[3].contains("<gold>1") && look[3].contains("<yellow>1200킬"),
            "{}",
            look[3]
        );
        assert!(
            look[4].contains("<gray>2") && look[4].contains("<yellow>7킬"),
            "{}",
            look[4]
        );
        let stops = |l: &Component| mc_text::layout::stops(l, '|');
        assert_eq!(stops(&lines[3]), stops(&lines[4]));
        assert_eq!(stops(&lines[3]).len(), 2);
        assert_eq!(look[13], look[2]);
        assert_eq!(look[14], "<gray>클릭하여 분류 변경");
        let (lines, look) = board("overall_rating");
        assert_eq!(lines[3].plain(), "아직 기록이 없습니다.");
        assert_eq!(look[14], "<gray>실시간 자동 갱신");
    }

    #[test]
    fn the_npc_of_the_own_record_looks_like_its_viewer() {
        let mut inst = spawn_instance("pvp_lobby", crate::setup_lobby(), (HUB_SPAWN, HUB_YAW));
        // Two accounts whose skins are known by name stand for two different viewers.
        let a = attach(&mut inst, "des_346");
        let b = attach(&mut inst, "venhit");
        let known = Skins::default();
        let own = |p: &Uuid| inst.resource::<PvpLobbyState>().unwrap().visuals.own[p].clone();
        assert!(own(&a).is_some() && own(&a) != own(&b));
        assert_eq!(own(&a), known.get("des_346"));
        assert_eq!(own(&b), known.get("venhit"));
    }

    #[test]
    fn the_npcs_wear_the_skins_in_order_and_old_clients_forget_their_entries() {
        let mut inst = spawn_instance("pvp_lobby", crate::setup_lobby(), (HUB_SPAWN, HUB_YAW));
        let viewer = attach(&mut inst, "VisViewer");
        let known = Skins::default();
        let st = inst.resource::<PvpLobbyState>().unwrap();
        assert!(st.visuals.spawned_for.contains(&viewer));
        for (place, slot) in st.visuals.npcs.iter().enumerate() {
            assert_eq!(slot.kind, PvpNpcKind::ALL[place]);
            let want = known.cast(place).filter(|_| slot.kind != PvpNpcKind::Stats);
            assert_eq!(slot.skin, want, "{:?}", slot.kind);
        }

        let fake = Uuid::new_v4();
        let pending = |inst: &Instance| inst.resource::<PvpLobbyState>().unwrap().visuals.unlisting.len();
        let before = pending(&inst);
        inst.resource_scope(|inst, st: &mut PvpLobbyState| st.visuals.unlisting.schedule(inst, viewer, fake));
        inst.tick();
        assert_eq!(pending(&inst), before + 1);
        for _ in 0..platform_ui::npc::UNLIST_DELAY_TICKS {
            inst.tick();
        }
        assert_eq!(pending(&inst), 0);
    }
}
