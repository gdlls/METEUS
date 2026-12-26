//! Mob effects: definitions (extracted data), an entity's active effects with vanilla's
//! update/hidden-effect rules (`MobEffectInstance`), and which periodic effect applies on a
//! tick. Applying heals and damage is the instance's job.

use std::collections::HashMap;
use std::path::Path;
use vanilla_combat::{Attr, CombatData, Op};

#[derive(Clone, Debug)]
pub struct EffectDef {
    pub name: String,
    pub instant: bool,
    pub beneficial: bool,
    /// Particle colour (RGB).
    pub color: i32,
    /// (attribute, modifier id, amount per level, operation).
    pub attrs: Vec<(Attr, String, f64, Op)>,
}

/// A `potion_contents` made of custom effects and a colour instead of a built-in potion.
pub struct CustomPotion {
    /// Name used in [`crate::item::Comp::Potion`]; never sent to a client.
    pub name: &'static str,
    pub color: i32,
    /// (effect, amplifier, ticks)
    pub effects: &'static [(&'static str, i8, i32)],
}

pub const CUSTOM_POTIONS: [CustomPotion; 1] = [CustomPotion {
    name: "meteus:combo",
    color: 0x48_3D_8B,
    effects: &[
        ("minecraft:weakness", 0, 90 * 20),
        ("minecraft:strength", 0, 300 * 20),
        ("minecraft:speed", 1, 300 * 20),
    ],
}];

impl CustomPotion {
    pub fn find(name: &str) -> Option<&'static Self> {
        CUSTOM_POTIONS.iter().find(|mix| mix.name == name)
    }
}

pub struct EffectTable {
    pub defs: Vec<EffectDef>,
    by_name: HashMap<String, usize>,
    /// Built-in potion -> effects.
    potions: HashMap<String, Vec<Effect>>,
}

impl EffectTable {
    pub fn load(data_dir: &Path, c: &CombatData) -> Result<Self, String> {
        let read = |f: &str| -> Result<serde_json::Value, String> {
            let p = mc_data::reference_dir(data_dir).join("extracted").join(f);
            serde_json::from_str(&std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?)
                .map_err(|e| e.to_string())
        };
        let v = read("mob_effects.json")?;
        let mut defs: Vec<(i64, EffectDef)> = v
            .as_object()
            .into_iter()
            .flatten()
            .filter(|(k, _)| !k.starts_with('_'))
            .map(|(name, e)| {
                let attrs = e["attribute_modifiers"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|m| {
                        Some((
                            c.attrs.get(m["attribute"].as_str()?)?,
                            m["id"].as_str()?.to_owned(),
                            m["amount_at_amplifier_0"].as_f64()?,
                            Op::parse(m["operation"].as_str()?)?,
                        ))
                    })
                    .collect();
                (
                    e["id"].as_i64().unwrap_or(0),
                    EffectDef {
                        name: name.clone(),
                        instant: e["instant"].as_bool().unwrap_or(false),
                        beneficial: e["category"].as_str() == Some("beneficial"),
                        color: e["color"].as_i64().unwrap_or(0) as i32,
                        attrs,
                    },
                )
            })
            .collect();
        defs.sort_by_key(|(id, _)| *id);
        let defs: Vec<EffectDef> = defs.into_iter().map(|(_, d)| d).collect();
        let by_name: HashMap<String, usize> = defs
            .iter()
            .enumerate()
            .map(|(i, d)| (d.name.clone(), i))
            .collect();
        let p = read("potions.json")?;
        let mut potions = HashMap::new();
        for (name, list) in p["potions"].as_object().into_iter().flatten() {
            let effects = list
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|e| {
                    Some(Effect::new(
                        *by_name.get(e["id"].as_str()?)?,
                        e["amplifier"].as_i64()? as i32,
                        e["duration"].as_i64()? as i32,
                    ))
                })
                .collect();
            potions.insert(name.clone(), effects);
        }
        for mix in &CUSTOM_POTIONS {
            let effects = mix
                .effects
                .iter()
                .filter_map(|&(id, amplifier, ticks)| {
                    Some(Effect::new(*by_name.get(id)?, i32::from(amplifier), ticks))
                })
                .collect();
            potions.insert(mix.name.to_owned(), effects);
        }
        Ok(Self {
            defs,
            by_name,
            potions,
        })
    }

    pub fn get(&self, name: &str) -> Option<usize> {
        self.by_name.get(name).copied()
    }

    pub fn potion(&self, name: &str) -> &[Effect] {
        self.potions.get(name).map_or(&[], Vec::as_slice)
    }
}

/// `MobEffectInstance`.
#[derive(Clone, Debug, PartialEq)]
pub struct Effect {
    pub def: usize,
    pub amplifier: i32,
    /// Ticks left; -1 = infinite.
    pub duration: i32,
    pub ambient: bool,
    pub visible: bool,
    pub show_icon: bool,
    hidden: Option<Box<Effect>>,
}

impl Effect {
    pub fn new(def: usize, amplifier: i32, duration: i32) -> Self {
        Self {
            def,
            amplifier,
            duration,
            ambient: false,
            visible: true,
            show_icon: true,
            hidden: None,
        }
    }

    pub fn infinite(&self) -> bool {
        self.duration == -1
    }

    fn shorter_than(&self, o: &Effect) -> bool {
        !self.infinite() && (self.duration < o.duration || o.infinite())
    }

    pub fn flags(&self) -> u8 {
        (self.ambient as u8) | ((self.visible as u8) << 1) | ((self.show_icon as u8) << 2)
    }

    /// `MobEffectInstance.update`: merges a new application; true if the visible state changed.
    pub fn update(&mut self, o: &Effect) -> bool {
        let mut changed = false;
        if o.amplifier > self.amplifier {
            if o.shorter_than(self) {
                let old_hidden = self.hidden.take();
                let mut keep = self.clone();
                keep.hidden = old_hidden;
                self.hidden = Some(Box::new(keep));
            }
            self.amplifier = o.amplifier;
            self.duration = o.duration;
            changed = true;
        } else if self.shorter_than(o) {
            if o.amplifier == self.amplifier {
                self.duration = o.duration;
                changed = true;
            } else {
                match &mut self.hidden {
                    None => {
                        self.hidden = Some(Box::new(Effect {
                            hidden: None,
                            ..o.clone()
                        }))
                    }
                    Some(h) => {
                        h.update(o);
                    }
                }
            }
        }
        if (!o.ambient && self.ambient) || changed {
            self.ambient = o.ambient;
            changed = true;
        }
        if o.visible != self.visible {
            self.visible = o.visible;
            changed = true;
        }
        if o.show_icon != self.show_icon {
            self.show_icon = o.show_icon;
            changed = true;
        }
        changed
    }

    fn tick_duration(&mut self) {
        if let Some(h) = &mut self.hidden {
            h.tick_duration();
        }
        if !self.infinite() {
            self.duration -= 1;
        }
    }

    /// Counts the duration down (hidden effects too); an expired effect falls back to its
    /// hidden one (Paper's MC-259832 fix: skips hidden effects that also ran out).
    /// Returns (still active, fell back to a hidden effect).
    pub fn tick_down(&mut self) -> (bool, bool) {
        self.tick_duration();
        let mut fell_back = false;
        while self.duration == 0 {
            let Some(h) = self.hidden.take() else { break };
            *self = *h;
            fell_back = true;
        }
        (self.infinite() || self.duration > 0, fell_back)
    }
}

/// What a periodic effect does on a tick where it applies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TickAction {
    Heal(f32),
    /// Magic damage only above 1 health (poison).
    Poison(f32),
    Wither(f32),
    Exhaust(f32),
    Saturate(i32),
    /// Keep only while absorption remains.
    KeepWhileAbsorbing,
    InstantHeal(f32),
    InstantHarm(f32),
    None,
}

/// `shouldApplyEffectTickThisTick` + `applyEffectTick` of the effects METEUS uses.
pub fn tick_action(name: &str, amplifier: i32, duration_or_tick: i32) -> TickAction {
    let amp = amplifier.max(0) as u32;
    let every = |base: i32| {
        let i = if amp >= 31 { 0 } else { base >> amp };
        i <= 0 || duration_or_tick % i == 0
    };
    let scaled = |base: u64| -> f32 {
        base.checked_shl(amp)
            .map(|v| v.min(i32::MAX as u64) as f32)
            .unwrap_or(i32::MAX as f32)
    };
    match name {
        "minecraft:regeneration" if every(50) => TickAction::Heal(1.0),
        "minecraft:poison" if every(25) => TickAction::Poison(1.0),
        "minecraft:wither" if every(40) => TickAction::Wither(1.0),
        "minecraft:hunger" => TickAction::Exhaust(0.005 * (amplifier + 1) as f32),
        "minecraft:saturation" => TickAction::Saturate(amplifier + 1),
        "minecraft:absorption" => TickAction::KeepWhileAbsorbing,
        "minecraft:instant_health" => TickAction::InstantHeal(scaled(4)),
        "minecraft:instant_damage" => TickAction::InstantHarm(scaled(6)),
        _ => TickAction::None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_rules_and_hidden_effects() {
        // Speed I for 60s, then Speed II for 10s: II shows, I comes back after.
        let mut e = Effect::new(0, 0, 1200);
        assert!(e.update(&Effect::new(0, 1, 200)));
        assert_eq!((e.amplifier, e.duration), (1, 200));
        for _ in 0..199 {
            assert_eq!(e.tick_down(), (true, false));
        }
        assert_eq!(e.tick_down(), (true, true));
        assert_eq!(e.amplifier, 0);
        assert_eq!(e.duration, 1200 - 200, "hidden effects count down too");
    }

    #[test]
    fn periodic_ticks() {
        assert_eq!(
            tick_action("minecraft:regeneration", 1, 50),
            TickAction::Heal(1.0)
        );
        assert_eq!(tick_action("minecraft:regeneration", 1, 51), TickAction::None);
        assert_eq!(tick_action("minecraft:poison", 0, 25), TickAction::Poison(1.0));
        assert_eq!(
            tick_action("minecraft:instant_damage", 1, 1),
            TickAction::InstantHarm(12.0)
        );
        assert_eq!(
            tick_action("minecraft:instant_damage", 35, 1),
            TickAction::InstantHarm(i32::MAX as f32)
        );
        assert_eq!(
            tick_action("minecraft:regeneration", 35, 1),
            TickAction::Heal(1.0)
        );
    }
}
