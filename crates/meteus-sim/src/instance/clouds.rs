//! Area effect clouds (`AreaEffectCloud`): lingering potion clouds, creeper explosion
//! effect clouds, and ender dragon breath clouds (`DragonFireball` / sitting flame).

use super::Instance;
use crate::effects::Effect;
use crate::physics;
use crate::tracker::in_range;
use mc_proto::packets::play::*;
use mc_types::ChunkPos;
use std::collections::{HashMap, HashSet};
use uuid::Uuid;
use vanilla_combat::DamageSource;

const CLOUD_TRACKING_RANGE: i32 = 160;

/// Active `AreaEffectCloud` entity in an instance.
pub struct AreaEffectCloud {
    pub id: i32,
    pub uuid: Uuid,
    pub pos: [f64; 3],
    pub radius: f32,
    pub radius_per_tick: f32,
    pub radius_on_use: f32,
    /// Total active duration in ticks after `wait_time` (`-1` = infinite).
    pub duration: i32,
    pub duration_on_use: i32,
    pub wait_time: i32,
    pub reapplication_delay: i32,
    pub age: i32,
    pub waiting: bool,
    pub owner: Option<Uuid>,
    origin: Option<crate::hooks::CombatScope>,
    pub owner_entity_id: Option<i32>,
    pub owner_type: &'static str,
    pub effects: Vec<Effect>,
    pub potion_duration_scale: f32,
    pub dragon_breath: bool,
    /// Team of the owning out-of-End dragon (METEUS BedWars teams); that team is spared.
    pub team: Option<String>,
    pub victims: HashMap<i32, i32>,
    pub removed: bool,
    pub data_dirty: bool,
    pub seen_by: HashSet<Uuid>,
}

/// Configuration for spawning a generic `AreaEffectCloud`.
pub struct CloudSpec {
    pub pos: [f64; 3],
    pub radius: f32,
    pub radius_per_tick: f32,
    pub radius_on_use: f32,
    pub duration: i32,
    pub duration_on_use: i32,
    pub wait_time: i32,
    pub reapplication_delay: i32,
    pub owner: Option<Uuid>,
    pub owner_entity_id: Option<i32>,
    pub owner_type: &'static str,
    pub effects: Vec<Effect>,
    pub potion_duration_scale: f32,
    pub dragon_breath: bool,
}

impl AreaEffectCloud {
    pub fn bounding_box(&self) -> physics::Aabb {
        let r = self.radius as f64;
        [
            self.pos[0] - r,
            self.pos[1],
            self.pos[2] - r,
            self.pos[0] + r,
            self.pos[1] + 0.5,
            self.pos[2] + r,
        ]
    }
}

impl Instance {
    /// Spawns an `AreaEffectCloud` and returns its entity id.
    pub fn spawn_area_effect_cloud(&mut self, spec: CloudSpec) -> i32 {
        let id = self.globals.allocate_entity_ids(1);
        let uuid = self.next_entity_uuid(id);
        self.clouds.push(AreaEffectCloud {
            id,
            uuid,
            pos: spec.pos,
            radius: spec.radius,
            radius_per_tick: spec.radius_per_tick,
            radius_on_use: spec.radius_on_use,
            duration: spec.duration,
            duration_on_use: spec.duration_on_use,
            wait_time: spec.wait_time,
            reapplication_delay: spec.reapplication_delay,
            age: 0,
            waiting: spec.wait_time > 0,
            owner: spec.owner,
            origin: spec.owner.and_then(|u| self.combat_scope(u)),
            owner_entity_id: spec.owner_entity_id,
            owner_type: spec.owner_type,
            effects: spec.effects,
            potion_duration_scale: spec.potion_duration_scale,
            dragon_breath: spec.dragon_breath,
            team: None,
            victims: HashMap::new(),
            removed: false,
            data_dirty: false,
            seen_by: HashSet::new(),
        });
        id
    }

    /// Spawns a vanilla dragon breath `AreaEffectCloud` matching `DragonFireball.onHit`
    /// (`radius = 3.0 -> 7.0`, `duration = 600`, `INSTANT_DAMAGE` amp `amplifier`,
    /// `potion_duration_scale = 0.25`).
    pub fn spawn_dragon_breath_cloud(
        &mut self,
        pos: [f64; 3],
        owner_entity_id: Option<i32>,
        duration: i32,
        radius: f32,
        radius_per_tick: f32,
        amplifier: i32,
    ) -> i32 {
        let mut effects = Vec::new();
        if let Some(def) = self.globals.effects.get("minecraft:instant_damage") {
            effects.push(Effect::new(def, amplifier, 1));
        }
        // Out-of-End dragons carry a team (BedWars); their breath spares that team.
        let team = owner_entity_id
            .and_then(|id| {
                self.dragons
                    .iter()
                    .find(|d| d.id == id || d.parts.iter().any(|p| p.id == id))
            })
            .and_then(|d| d.team.clone());
        let id = self.spawn_area_effect_cloud(CloudSpec {
            pos,
            radius,
            radius_per_tick,
            radius_on_use: 0.0,
            duration,
            duration_on_use: 0,
            wait_time: 20,
            reapplication_delay: 20,
            owner: None,
            owner_entity_id,
            owner_type: "minecraft:ender_dragon",
            effects,
            potion_duration_scale: 0.25,
            dragon_breath: true,
        });
        if let Some(cloud) = self.clouds.iter_mut().find(|c| c.id == id) {
            cloud.team = team;
        }
        id
    }

    /// `AreaEffectCloud.tick`: ageing, radius change, and periodic effect application.
    pub(super) fn tick_clouds(&mut self) {
        let g = self.globals.clone();
        for k in 0..self.clouds.len() {
            if self.clouds[k].removed {
                continue;
            }
            if !self.valid_origin(self.clouds[k].owner, self.clouds[k].origin) {
                self.clouds[k].removed = true;
                continue;
            }
            self.clouds[k].age += 1;
            let c = &mut self.clouds[k];
            if c.duration != -1 && c.age >= c.wait_time + c.duration {
                c.removed = true;
                continue;
            }
            let now_waiting = c.age < c.wait_time;
            if c.waiting != now_waiting {
                c.waiting = now_waiting;
                c.data_dirty = true;
            }
            if now_waiting {
                continue;
            }
            if c.radius_per_tick != 0.0 {
                c.radius += c.radius_per_tick;
                if c.radius < 0.5 {
                    c.removed = true;
                    continue;
                }
                c.data_dirty = true;
            }
            if c.age % 5 != 0 {
                continue;
            }
            let age = c.age;
            c.victims.retain(|_, &mut next| age < next);
            if c.effects.is_empty() && !c.dragon_breath {
                c.victims.clear();
                continue;
            }
            let area = c.bounding_box();
            let radius = c.radius;
            let cx = c.pos[0];
            let cz = c.pos[2];
            let owner_uuid = c.owner;
            let reapp = c.reapplication_delay;
            let cloud_id = c.id;
            let owner_entity_id = c.owner_entity_id;
            let owner_type = c.owner_type;
            let effects = c.effects.clone();
            let scale = c.potion_duration_scale;
            let dragon_breath = c.dragon_breath;
            let cloud_team = c.team.clone();
            let cloud_pos = c.pos;

            let targets: Vec<Uuid> = self
                .players
                .iter()
                .filter(|p| {
                    if p.game_mode == 3 || p.living.dead {
                        return false;
                    }
                    if cloud_team.as_ref().is_some_and(|t| p.team.as_ref() == Some(t)) {
                        return false;
                    }
                    if !self.can_affect(owner_uuid, self.clouds[k].origin, p.uuid(), false) {
                        return false;
                    }
                    if let Some(ou) = owner_uuid
                        && ou != p.uuid()
                        && p.hidden_from.contains(&ou)
                    {
                        return false;
                    }
                    if self.clouds[k].victims.contains_key(&p.carry.entity_id) {
                        return false;
                    }
                    let bb = physics::entity_box(p.pos, 0.6, p.height());
                    if !physics::intersects(&area, &bb) {
                        return false;
                    }
                    let dx = p.pos[0] - cx;
                    let dz = p.pos[2] - cz;
                    dx * dx + dz * dz <= (radius as f64) * (radius as f64)
                })
                .map(super::Player::uuid)
                .collect();

            for target_uuid in targets {
                let Some(t) = self.index(target_uuid) else {
                    continue;
                };
                let target_eid = self.players[t].carry.entity_id;
                self.clouds[k].victims.insert(target_eid, age + reapp);

                for e in &effects {
                    let Some(t) = self.index(target_uuid) else {
                        break;
                    };
                    let def_name = g.effects.defs[e.def].name.clone();
                    if def_name == "minecraft:instant_damage" {
                        let dmg = (6 << e.amplifier.clamp(0, 10)) as f32 * 0.5;
                        let ty_name = if dragon_breath {
                            "minecraft:dragon_breath"
                        } else if owner_entity_id.is_some() {
                            "minecraft:indirect_magic"
                        } else {
                            "minecraft:magic"
                        };
                        let ty = g.combat.damage.index(ty_name).unwrap_or(0);
                        let causing = owner_entity_id.map(|id| (id, owner_type.to_owned()));
                        self.hurt(
                            t,
                            DamageSource {
                                ty,
                                causing,
                                direct: Some((cloud_id, "minecraft:area_effect_cloud".to_owned())),
                                position: Some(cloud_pos),
                            },
                            dmg,
                        );
                    } else if def_name == "minecraft:instant_health" {
                        let heal = (4 << e.amplifier.clamp(0, 10)) as f32 * 0.5;
                        let a = g.attrs;
                        self.players[t].living.heal(heal, &a);
                    } else if g.effects.defs[e.def].instant {
                        self.add_effect_index(t, e.clone());
                    } else {
                        let mut applied = e.clone();
                        if !applied.infinite() {
                            let scaled = (applied.duration as f32 * scale).round() as i32;
                            applied.duration = scaled.max(1);
                        }
                        self.add_effect_index(t, applied);
                    }
                }

                let c = &mut self.clouds[k];
                if c.radius_on_use != 0.0 {
                    c.radius += c.radius_on_use;
                    c.data_dirty = true;
                    if c.radius < 0.5 {
                        c.removed = true;
                        break;
                    }
                }
                if c.duration_on_use != 0 && c.duration != -1 {
                    c.duration += c.duration_on_use;
                    if c.duration <= 0 {
                        c.removed = true;
                        break;
                    }
                }
            }
        }
    }

    pub(super) fn track_clouds(&mut self) {
        let mut k = 0;
        while k < self.clouds.len() {
            if self.clouds[k].removed {
                let c = self.clouds.swap_remove(k);
                let gone = RemoveEntities(vec![c.id]);
                for o in &self.players {
                    if c.seen_by.contains(&o.uuid()) {
                        o.send(&gone);
                    }
                }
            } else {
                k += 1;
            }
        }
        for k in 0..self.clouds.len() {
            let dirty = std::mem::take(&mut self.clouds[k].data_dirty);
            let waiting = self.clouds[k].waiting;
            let radius = self.clouds[k].radius;
            for vi in 0..self.players.len() {
                let (c, viewer) = (&self.clouds[k], &self.players[vi]);
                let chunk = ChunkPos::new((c.pos[0].floor() as i32) >> 4, (c.pos[2].floor() as i32) >> 4);
                let should = in_range(viewer.pos, c.pos, CLOUD_TRACKING_RANGE, self.view_distance)
                    && viewer.view.sent.contains(&chunk);
                let tracked = c.seen_by.contains(&viewer.uuid());
                let v = viewer.carry.version;
                if should && !tracked {
                    viewer.send(&AddEntity {
                        id: c.id,
                        uuid: c.uuid,
                        entity_type: self.entity_type_id(v, "minecraft:area_effect_cloud"),
                        pos: c.pos,
                        velocity: [0.0; 3],
                        pitch: 0,
                        yaw: 0,
                        head_yaw: 0,
                        data: 0,
                    });
                    viewer.send(&SetEntityData {
                        entity_id: c.id,
                        entries: cloud_data(radius, waiting),
                    });
                    let uuid = viewer.uuid();
                    self.clouds[k].seen_by.insert(uuid);
                } else if !should && tracked {
                    viewer.send(&RemoveEntities(vec![c.id]));
                    let uuid = viewer.uuid();
                    self.clouds[k].seen_by.remove(&uuid);
                } else if should && tracked && dirty {
                    viewer.send(&SetEntityData {
                        entity_id: c.id,
                        entries: cloud_data(radius, waiting),
                    });
                }
            }
        }
    }
}

fn cloud_data(radius: f32, waiting: bool) -> Vec<DataEntry> {
    vec![
        DataEntry {
            index: 8,
            serializer: 3, // Float
            value: DataValue::Float(radius),
        },
        DataEntry {
            index: 9,
            serializer: 8, // Boolean
            value: DataValue::Bool(waiting),
        },
    ]
}

#[cfg(test)]
mod tests {
    use crate::instance::containers::test_support;
    use mc_types::BlockPos;

    #[test]
    fn dragon_breath_cloud_spares_the_owning_dragons_team() {
        let mut inst = test_support::instance();
        let (ally, _ally_out) = test_support::attach(&mut inst, "Red", [0.5, 70.0, 0.5], 0);
        inst.set_player_team(ally, Some("red"));
        let did = inst.spawn_dragon([0.5, 80.0, 0.5], BlockPos::new(0, 75, 0), Some("red"));
        inst.spawn_dragon_breath_cloud([0.5, 70.0, 0.5], Some(did), 600, 3.0, (7.0 - 3.0) / 600.0, 1);
        for _ in 0..25 {
            inst.tick_clouds();
        }
        assert_eq!(
            inst.health(ally),
            Some(20.0),
            "the dragon's own team must not be damaged by its breath"
        );
        assert!(inst.clouds[0].victims.is_empty());

        // A player outside the dragon's team is still damaged once active.
        inst.set_player_team(ally, Some("blue"));
        for _ in 0..5 {
            inst.tick_clouds();
        }
        assert!(
            inst.health(ally).is_some_and(|h| h < 20.0),
            "non-team players are damaged by dragon breath"
        );
    }
}
