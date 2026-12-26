//! Equipped cosmetics in the world (`Cosmetics.java`): trails, cloaks, projectile trails, taunts,
//! kill/death/win effects, kill messages and lobby wearables.
//!
//! [`install`] runs in every instance that has the hub. Games only call [`on_kill`],
//! [`on_death`] and [`on_win`], and insert a [`Policy`] when their rules differ from the default.
//! Everything is attributed to its owner, so per-pair visibility, the viewer's particle/sound
//! settings, spectators and invisible players are handled here.
//!
//! None of these functions may be called while holding the hub lock.

use crate::HubService;
use crate::runtime::{SharedHub, now_ms};
use mc_text::Component;
use mc_text::minimessage::Placeholder;
use meteus_sim::hooks::{self as hk, Priority, Registry};
use meteus_sim::instance::Instance;
use meteus_sim::instance::cosmetic::ParticleBurst;
use meteus_sim::item::{Comp, FireworkExplosion, FireworkShape, Fireworks, ItemStack};
use platform_ui::cosmetics::{CosmeticCatalog, CosmeticCategory, CosmeticDef};
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;
use uuid::Uuid;

/// Ticks between two trail/cloak bursts of one player (`pulseTrails`).
const PULSE_TICKS: u64 = 5;
/// Trail and cloak packets one viewer gets per [`PULSE_TICKS`]; crowds share it in turns.
const VIEWER_BUDGET: u16 = 64;
const REFRESH_TICKS: u64 = 20;
const PROJECTILE_TRAIL_TICKS: u64 = 200;
const MAX_PROJECTILE_TRAILS: usize = 256;
/// Two sneaks within this many ticks are a taunt.
const DOUBLE_SNEAK_TICKS: u64 = 10;
const DEFAULT_COLOR: u32 = 0xFF0000;

type Rule = fn(&Instance, Uuid) -> bool;

/// What a game allows. Inserted as an instance resource; [`Default`] applies otherwise.
#[derive(Clone, Copy)]
pub struct Policy {
    /// Trails and cloaks of this player are shown.
    pub trails: Rule,
    /// The player may taunt (double sneak).
    pub taunts: Rule,
    pub taunt_cooldown_ticks: u64,
    /// Hats, banners and suits are shown (never where players fight).
    pub wearables: Rule,
}

impl Default for Policy {
    fn default() -> Self {
        Self {
            trails: |_, _| true,
            taunts: |_, _| false,
            taunt_cooldown_ticks: 200,
            wearables: |_, _| false,
        }
    }
}

/// A catalog entry with its particle and sound names resolved once.
struct Effect {
    def: &'static CosmeticDef,
    particles: Vec<String>,
    color: u32,
    sound: Option<String>,
}

/// The process-wide catalog (`content/cosmetics.json`); `None` when it cannot be read.
pub fn catalog() -> Option<&'static CosmeticCatalog> {
    static CATALOG: OnceLock<Option<CosmeticCatalog>> = OnceLock::new();
    CATALOG
        .get_or_init(|| {
            let path = crate::progress::find_content_dir().join("cosmetics.json");
            CosmeticCatalog::load_file(&path)
                .map_err(|e| tracing::error!("cosmetics disabled: {e}"))
                .ok()
        })
        .as_ref()
}

fn effects() -> &'static HashMap<&'static str, Effect> {
    static EFFECTS: OnceLock<HashMap<&'static str, Effect>> = OnceLock::new();
    EFFECTS.get_or_init(|| {
        let Some(catalog) = catalog() else {
            return HashMap::new();
        };
        CosmeticCategory::ALL
            .into_iter()
            .flat_map(|c| catalog.of(c))
            .map(|def| {
                let effect = Effect {
                    def,
                    particles: def.particles.iter().map(|p| resource_name(p)).collect(),
                    color: def.color.as_deref().and_then(rgb).unwrap_or(DEFAULT_COLOR),
                    sound: def.sound.as_deref().map(resource_name),
                };
                (def.id.as_str(), effect)
            })
            .collect()
    })
}

fn resource_name(name: &str) -> String {
    format!("minecraft:{}", name.to_ascii_lowercase())
}

fn rgb(hex: &str) -> Option<u32> {
    u32::from_str_radix(hex.strip_prefix('#')?, 16).ok()
}

#[derive(Default)]
struct Loadout {
    equipped: Vec<&'static Effect>,
    last_pos: Option<[f64; 3]>,
}

impl Loadout {
    fn get(&self, category: CosmeticCategory) -> Option<&'static Effect> {
        self.equipped.iter().copied().find(|e| e.def.category == category)
    }
}

struct ProjectileTrail {
    id: i32,
    owner: Uuid,
    effect: &'static Effect,
    until: u64,
    last: Option<[f64; 3]>,
}

#[derive(Default)]
struct State {
    loadouts: HashMap<Uuid, Loadout>,
    /// Viewers who turned particles / sound effects off.
    no_particles: HashSet<Uuid>,
    no_sounds: HashSet<Uuid>,
    budget: Vec<u16>,
    projectiles: Vec<ProjectileTrail>,
    last_sneak: HashMap<Uuid, u64>,
    last_taunt: HashMap<Uuid, u64>,
    /// Celebration rockets: their launch leaves no trail and their blast hurts nobody.
    launching: bool,
    rockets: Vec<i32>,
    blast: Option<(Uuid, u64)>,
}

fn with_state<R>(inst: &mut Instance, f: impl FnOnce(&mut Instance, &mut State) -> R) -> Option<R> {
    if inst.resource::<State>().is_none() {
        inst.service::<SharedHub>()?;
        inst.insert_resource(State::default());
    }
    inst.resource_scope(f)
}

fn policy(inst: &Instance) -> Policy {
    inst.resource::<Policy>().copied().unwrap_or_default()
}

/// Alive, not spectating and not invisible: effects may give the position away.
fn shown(inst: &Instance, p: Uuid) -> bool {
    inst.is_alive(p) && inst.game_mode(p) != Some(3) && !inst.is_invisible(p)
}

// ---- loading -------------------------------------------------------------------------------------

impl State {
    fn load(&mut self, hub: &HubService, p: Uuid, now: i64) {
        let entry = self.loadouts.entry(p).or_default();
        entry.equipped.clear();
        let (Some(profile), Some(catalog)) = (hub.profile(p), catalog()) else {
            return;
        };
        for (set, on) in [
            (&mut self.no_particles, profile.settings.particles),
            (&mut self.no_sounds, profile.settings.sound_effects),
        ] {
            if on {
                set.remove(&p);
            } else {
                set.insert(p);
            }
        }
        if profile.equipped_cosmetics.is_empty() {
            return;
        }
        let levels = hub.game_levels(p);
        entry.equipped.extend(
            CosmeticCategory::ALL
                .into_iter()
                .filter_map(|c| catalog.equipped(profile, c, &levels, now))
                .filter_map(|def| effects().get(def.id.as_str())),
        );
    }

    fn effect(&self, p: Uuid, category: CosmeticCategory) -> Option<&'static Effect> {
        self.loadouts.get(&p)?.get(category)
    }

    fn forget(&mut self, p: Uuid) {
        self.loadouts.remove(&p);
        self.no_particles.remove(&p);
        self.no_sounds.remove(&p);
        self.last_sneak.remove(&p);
        self.last_taunt.remove(&p);
    }

    /// Emits every particle of `effect` for `source`, to everyone who wants particles.
    fn burst(&self, inst: &Instance, source: Uuid, effect: &Effect, b: ParticleBurst<'_>) {
        for name in &effect.particles {
            let b = ParticleBurst {
                name,
                color: effect.color,
                ..b
            };
            inst.cosmetic_particles(source, &b, &mut |_, viewer| !self.no_particles.contains(&viewer));
        }
    }

    fn sound(&self, inst: &Instance, source: Uuid, effect: &Effect, at: [f64; 3]) {
        if let Some(name) = &effect.sound {
            inst.cosmetic_sound(
                source,
                at,
                name,
                effect.def.volume,
                effect.def.pitch,
                &mut |viewer| !self.no_sounds.contains(&viewer),
            );
        }
    }
}

const NO_BURST: ParticleBurst<'static> = ParticleBurst {
    name: "",
    color: DEFAULT_COLOR,
    pos: [0.0; 3],
    offset: [0.0; 3],
    speed: 0.0,
    count: 0,
};

/// Re-reads one player's equipped cosmetics now (after a menu click); otherwise changes show up
/// within a second.
pub fn refresh_player(inst: &mut Instance, p: Uuid) {
    let Some(hub) = inst.service::<SharedHub>() else {
        return;
    };
    with_state(inst, |inst, st| {
        st.load(&hub.lock(), p, now_ms());
        apply_wearables(inst, st, p);
    });
}

fn refresh_all(inst: &mut Instance, st: &mut State, hub: &SharedHub) {
    let players = inst.players();
    let now = now_ms();
    {
        let hub = hub.lock();
        for &p in &players {
            st.load(&hub, p, now);
        }
    }
    for p in players {
        apply_wearables(inst, st, p);
    }
    st.rockets.retain(|&id| inst.is_entity_alive(id));
}

/// `applyWearables`: a banner beats a hat, which beats the suit's helmet.
fn apply_wearables(inst: &mut Instance, st: &State, p: Uuid) {
    use CosmeticCategory::{Banner, Hat, Suit};
    let worn = |c| st.effect(p, c);
    let head = worn(Banner).or_else(|| worn(Hat));
    let suit = worn(Suit);
    if head.is_none() && suit.is_none() || !shown(inst, p) || !(policy(inst).wearables)(inst, p) {
        inst.set_cosmetic_armor(p, None);
        return;
    }
    let items = inst.item_table();
    let item = |name: &str, label: &str| {
        items.get(name).map_or(ItemStack::EMPTY, |id| {
            ItemStack::new(id, 1).with(Comp::ItemName(Component::text(label)))
        })
    };
    let leather = |piece: &str| {
        suit.map_or(ItemStack::EMPTY, |s| {
            item(&format!("minecraft:leather_{piece}"), &s.def.name).with(Comp::DyedColor(s.color as i32))
        })
    };
    let armor = [
        leather("boots"),
        leather("leggings"),
        leather("chestplate"),
        head.map_or_else(
            || leather("helmet"),
            |h| item(&resource_name(&h.def.icon), &h.def.name),
        ),
    ];
    inst.set_cosmetic_armor(p, Some(armor));
}

// ---- trails --------------------------------------------------------------------------------------

fn on_tick(inst: &mut Instance, ev: &mut hk::Tick) {
    if inst.players().is_empty() {
        return;
    }
    let Some(hub) = inst.service::<SharedHub>() else {
        return;
    };
    let tick = ev.tick;
    with_state(inst, |inst, st| {
        if tick.is_multiple_of(REFRESH_TICKS) {
            refresh_all(inst, st, &hub);
        }
        pulse_players(inst, st, tick);
        if tick.is_multiple_of(2) {
            pulse_projectiles(inst, st, tick);
        }
    });
}

/// Each player pulses every [`PULSE_TICKS`], on their own tick so a crowd is spread out.
fn pulse_players(inst: &Instance, st: &mut State, tick: u64) {
    let players = inst.players();
    if tick.is_multiple_of(PULSE_TICKS) || st.budget.len() != players.len() {
        st.budget.clear();
        st.budget.resize(players.len(), VIEWER_BUDGET);
    }
    let rules = policy(inst);
    let start = tick as usize * 7 % players.len();
    for k in 0..players.len() {
        let p = players[(start + k) % players.len()];
        if !(tick + u64::from(p.as_bytes()[15])).is_multiple_of(PULSE_TICKS) {
            continue;
        }
        let Some(loadout) = st.loadouts.get_mut(&p) else {
            continue;
        };
        let trail = loadout.get(CosmeticCategory::Trail);
        let cloak = loadout.get(CosmeticCategory::Cloak);
        if trail.is_none() && cloak.is_none() {
            continue;
        }
        let Some(pos) = inst.position(p) else { continue };
        let moved = loadout
            .last_pos
            .replace(pos)
            .is_some_and(|last| (0..3).any(|a| (last[a] - pos[a]).abs() > 0.01));
        if !shown(inst, p) || !(rules.trails)(inst, p) {
            continue;
        }
        let bursts = [
            (
                trail.filter(|_| moved),
                ParticleBurst {
                    pos: [pos[0], pos[1] + 0.2, pos[2]],
                    offset: [0.1; 3],
                    speed: 0.02,
                    count: 2,
                    ..NO_BURST
                },
            ),
            (
                cloak,
                ParticleBurst {
                    pos: [pos[0], pos[1] + 1.0, pos[2]],
                    offset: [0.35, 0.45, 0.35],
                    speed: 0.02,
                    count: 4,
                    ..NO_BURST
                },
            ),
        ];
        for (effect, burst) in bursts {
            let Some(effect) = effect else { continue };
            for name in &effect.particles {
                let burst = ParticleBurst {
                    name,
                    color: effect.color,
                    ..burst
                };
                inst.cosmetic_particles(p, &burst, &mut |i, viewer| {
                    let left = &mut st.budget[i];
                    if *left == 0 || st.no_particles.contains(&viewer) {
                        return false;
                    }
                    *left -= 1;
                    true
                });
            }
        }
    }
}

fn on_launch(inst: &mut Instance, ev: &mut hk::ProjectileLaunch) {
    let Some(owner) = ev.owner else { return };
    let until = inst.ticks() + PROJECTILE_TRAIL_TICKS;
    let Some(st) = inst.resource_mut::<State>() else {
        return;
    };
    if st.launching || st.projectiles.len() >= MAX_PROJECTILE_TRAILS {
        return;
    }
    if let Some(effect) = st.effect(owner, CosmeticCategory::ProjectileTrail) {
        st.projectiles.push(ProjectileTrail {
            id: ev.projectile,
            owner,
            effect,
            until,
            last: None,
        });
    }
}

fn pulse_projectiles(inst: &Instance, st: &mut State, tick: u64) {
    let mut projectiles = std::mem::take(&mut st.projectiles);
    projectiles.retain_mut(|t| {
        // Gone, landed (it stopped moving), too old, or the shooter became a spectator.
        let Some(pos) = inst.entity_position(t.id) else {
            return false;
        };
        if tick >= t.until || t.last.replace(pos) == Some(pos) || !inst.is_alive(t.owner) {
            return false;
        }
        if !inst.is_invisible(t.owner) {
            st.burst(
                inst,
                t.owner,
                t.effect,
                ParticleBurst {
                    pos,
                    count: 2,
                    ..NO_BURST
                },
            );
        }
        true
    });
    st.projectiles = projectiles;
}

// ---- taunts --------------------------------------------------------------------------------------

fn on_sneak(inst: &mut Instance, ev: &mut hk::Sneak) {
    if !ev.sneaking {
        return;
    }
    let p = ev.player;
    let now = inst.ticks();
    let rules = policy(inst);
    if !shown(inst, p) || !(rules.taunts)(inst, p) {
        return;
    }
    let Some(hub) = inst.service::<SharedHub>() else {
        return;
    };
    with_state(inst, |inst, st| {
        let previous = st.last_sneak.insert(p, now);
        if previous.is_none_or(|t| now - t > DOUBLE_SNEAK_TICKS) {
            return;
        }
        st.last_sneak.remove(&p);
        let (Some(taunt), Some(pos)) = (st.effect(p, CosmeticCategory::Taunt), inst.position(p)) else {
            return;
        };
        let messages = hub.lock().messages.clone();
        let ready = st
            .last_taunt
            .get(&p)
            .map_or(0, |t| t + rules.taunt_cooldown_ticks);
        if now < ready {
            let seconds = (ready - now).div_ceil(20).to_string();
            let line = messages.get(
                "cosmetic.taunt-cooldown",
                &[("seconds", Placeholder::Text(seconds))],
            );
            inst.send_message(p, &line);
            return;
        }
        st.last_taunt.insert(p, now);
        st.sound(inst, p, taunt, pos);
        st.burst(
            inst,
            p,
            taunt,
            ParticleBurst {
                pos: [pos[0], pos[1] + 1.0, pos[2]],
                offset: [1.0; 3],
                count: 24,
                ..NO_BURST
            },
        );
        let Some(text) = taunt.def.message.as_deref().filter(|m| !m.is_empty()) else {
            return;
        };
        let line = messages.get(
            "cosmetic.taunt",
            &[
                (
                    "player",
                    Placeholder::Text(inst.player_name(p).unwrap_or_default().to_owned()),
                ),
                ("message", Placeholder::Text(text.to_owned())),
            ],
        );
        let range = f64::from(taunt.def.volume * 15.0).max(15.0);
        for viewer in inst.players() {
            let near = inst
                .position(viewer)
                .is_some_and(|v| (0..3).map(|a| (v[a] - pos[a]).powi(2)).sum::<f64>() < range * range);
            if near && inst.can_see(viewer, p) {
                inst.send_message(viewer, &line);
            }
        }
    });
}

// ---- kills, deaths, wins -------------------------------------------------------------------------

/// The victim's death effect. Call it before the game moves the victim away.
pub fn on_death(inst: &mut Instance, victim: Uuid) {
    let Some(pos) = inst.position(victim) else { return };
    with_state(inst, |inst, st| {
        if let Some(effect) = st.effect(victim, CosmeticCategory::DeathEffect) {
            st.burst(
                inst,
                victim,
                effect,
                ParticleBurst {
                    pos: [pos[0], pos[1] + 1.0, pos[2]],
                    offset: [0.5, 0.8, 0.5],
                    speed: 0.08,
                    count: 25,
                    ..NO_BURST
                },
            );
        }
    });
}

/// Who reads the killer's kill message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KillLine {
    /// The game writes its own line.
    Silent,
    /// Everyone in the instance; the default style when none is equipped (`Cosmetics.kill`).
    Everyone,
    /// Everyone in the instance, only when a style is equipped.
    Equipped,
    /// The killer and the victim, only when a style is equipped (duels share an instance).
    Between,
}

/// A kill (or a death, without a killer): the victim's death effect plus the killer's kill
/// effect, sound and message. Call it before the game moves the victim away.
pub fn on_kill(inst: &mut Instance, killer: Option<Uuid>, victim: Uuid, line: KillLine) {
    on_death(inst, victim);
    let Some(killer) = killer.filter(|&k| k != victim) else {
        return;
    };
    let text = match line {
        KillLine::Silent => None,
        KillLine::Everyone => kill_message(inst, killer, victim),
        KillLine::Equipped | KillLine::Between => equipped_kill_message(inst, killer, victim),
    };
    if let Some(text) = text {
        if line == KillLine::Between {
            inst.send_message(killer, &text);
            inst.send_message(victim, &text);
        } else {
            inst.broadcast_message(&text);
        }
    }
    let Some(pos) = inst.position(victim) else { return };
    with_state(inst, |inst, st| {
        if let Some(effect) = st.effect(killer, CosmeticCategory::KillEffect) {
            st.burst(
                inst,
                killer,
                effect,
                ParticleBurst {
                    pos: [pos[0], pos[1] + 1.0, pos[2]],
                    offset: [0.5; 3],
                    speed: 0.1,
                    count: 20,
                    ..NO_BURST
                },
            );
        }
        if let Some(effect) = st.effect(killer, CosmeticCategory::KillSound) {
            st.sound(inst, killer, effect, pos);
        }
    });
}

fn kill_style(inst: &mut Instance, killer: Uuid) -> Option<&'static Effect> {
    with_state(inst, |_, st| st.effect(killer, CosmeticCategory::KillMessage))?
}

/// The kill line in the killer's style, or in the default one (`killMessage`).
fn kill_message(inst: &mut Instance, killer: Uuid, victim: Uuid) -> Option<Component> {
    let style = kill_style(inst, killer).or_else(|| effects().get("kill_message_default"))?;
    render_kill(inst, style, killer, victim)
}

/// The kill line when the killer equipped a style; games with their own line replace it.
pub fn equipped_kill_message(inst: &mut Instance, killer: Uuid, victim: Uuid) -> Option<Component> {
    let style = kill_style(inst, killer)?;
    render_kill(inst, style, killer, victim)
}

fn render_kill(inst: &Instance, style: &Effect, killer: Uuid, victim: Uuid) -> Option<Component> {
    let hub = inst.service::<SharedHub>()?;
    let messages = hub.lock().messages.clone();
    let name = |p| Placeholder::Text(inst.player_name(p).unwrap_or("플레이어").to_owned());
    let glyph = inst
        .inventory(killer)
        .map(|inv| inv.selected_item())
        .filter(|s| !s.is_empty())
        .map_or("✦", |s| weapon_glyph(&inst.item_table().info(s.item).name));
    let line = messages.parse(
        style.def.format.as_deref()?,
        &[
            ("killer", name(killer)),
            ("victim", name(victim)),
            ("weapon", Placeholder::Text(glyph.to_owned())),
        ],
    );
    let health = format!("{:.1}", inst.health(killer).unwrap_or(0.0).max(0.0));
    Some(line.append(messages.get("cosmetic.kill-health", &[("health", Placeholder::Text(health))])))
}

fn weapon_glyph(item: &str) -> &'static str {
    let name = item.strip_prefix("minecraft:").unwrap_or(item);
    match name {
        "trident" => "♆",
        "mace" => "⚒",
        _ if name.ends_with("_sword") => "⚔",
        _ if name.ends_with("_spear") => "⇸",
        _ if name.ends_with("_axe") => "⚒",
        _ if name.contains("bow") && name != "bowl" => "➶",
        _ => "✦",
    }
}

/// The winners' win sound and celebration (`celebrate`).
pub fn on_win(inst: &mut Instance, winners: &[Uuid]) {
    for &p in winners {
        let Some(pos) = inst.position(p) else { continue };
        let rocket = with_state(inst, |inst, st| {
            if let Some(effect) = st.effect(p, CosmeticCategory::WinSound) {
                st.sound(inst, p, effect, pos);
            }
            st.effect(p, CosmeticCategory::WinCelebration).is_some()
        });
        if rocket == Some(true) {
            celebrate(inst, p, [pos[0], pos[1] + 1.0, pos[2]]);
        }
    }
}

fn celebrate(inst: &mut Instance, winner: Uuid, pos: [f64; 3]) {
    let Some(rocket) = inst.item_table().get("minecraft:firework_rocket") else {
        return;
    };
    let Ok(fireworks) = Fireworks::new(
        1,
        vec![FireworkExplosion {
            shape: FireworkShape::LargeBall,
            colors: vec![0xFFFF00, 0xFFA500, 0xFF0000],
            fade_colors: vec![0xFFFFFF],
            trail: true,
            twinkle: true,
        }],
    ) else {
        return;
    };
    let item = ItemStack::new(rocket, 1).with(Comp::Fireworks(fireworks));
    let launching = |inst: &mut Instance, on| {
        if let Some(st) = inst.resource_mut::<State>() {
            st.launching = on;
        }
    };
    launching(inst, true);
    let id = inst.spawn_firework(winner, pos, item);
    launching(inst, false);
    if let (Some(id), Some(st)) = (id, inst.resource_mut::<State>()) {
        st.rockets.push(id);
    }
}

fn on_firework(inst: &mut Instance, ev: &mut hk::FireworkExplode) {
    let now = inst.ticks();
    if let Some(st) = inst.resource_mut::<State>()
        && let Some(i) = st.rockets.iter().position(|&id| id == ev.entity)
    {
        st.rockets.swap_remove(i);
        st.blast = ev.owner.map(|o| (o, now));
    }
}

/// A celebration must not hurt anyone, whatever the game's damage rules are at that moment.
fn on_damage(inst: &mut Instance, ev: &mut hk::EntityDamage) {
    if ev.damage_type == "minecraft:fireworks"
        && let Some(st) = inst.resource::<State>()
        && let Some((owner, tick)) = st.blast
        && tick == inst.ticks()
        && ev.attacker.is_none_or(|a| a == owner)
    {
        ev.cancelled = true;
    }
}

/// The equipped SkyWars cage block (`cageMaterial`), e.g. `minecraft:lime_stained_glass`.
pub fn cage_block(inst: &mut Instance, p: Uuid) -> Option<String> {
    refresh_player(inst, p);
    let effect = with_state(inst, |_, st| st.effect(p, CosmeticCategory::GlassColor))??;
    effect.def.block.as_deref().map(resource_name)
}

pub(crate) fn install(r: &mut Registry) {
    r.hooks.join.add(Priority::Monitor, false, |inst, ev| {
        refresh_player(inst, ev.player)
    });
    r.hooks.leave.add(Priority::Monitor, false, |inst, ev| {
        if let Some(st) = inst.resource_mut::<State>() {
            st.forget(ev.player);
        }
    });
    r.hooks.tick.add(Priority::Monitor, false, on_tick);
    r.hooks.sneak.add(Priority::Monitor, true, on_sneak);
    r.hooks.projectile_launch.add(Priority::Monitor, true, on_launch);
    r.hooks.firework_explode.add(Priority::Monitor, true, on_firework);
    r.hooks.damage.add(Priority::Lowest, true, on_damage);
}
