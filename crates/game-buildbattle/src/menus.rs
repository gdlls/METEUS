//! Build Battle's chest menus: the theme vote, the Guess The Build theme choice and the plot
//! options (floor, time, weather, biomes, particles, heads, reset).

use crate::plot::{PlacedParticle, PlotTime, PlotWeather};
use crate::{BbMatchState, BuildBattleGame, choose_gtb_theme, text};
use mc_proto::packets::login::{GameProfile, Property};
use mc_text::Component;
use meteus_hub::minigame::{self as mg, Button};
use meteus_hub::sound;
use meteus_sim::instance::Instance;
use meteus_sim::item::{Comp, ItemStack};
use uuid::Uuid;

/// Entries on one page of a long list; the last row is for paging and going back.
const PAGE: usize = 45;

fn scoped(inst: &mut Instance, f: impl FnOnce(&mut Instance, &mut BuildBattleGame)) {
    let _ = inst.resource_scope(|inst, g: &mut BuildBattleGame| f(inst, g));
}

pub(crate) fn theme_vote(inst: &mut Instance, player: Uuid) {
    scoped(inst, |inst, g| show_theme_vote(inst, g, player));
}

pub(crate) fn show_theme_vote(inst: &mut Instance, g: &BuildBattleGame, player: Uuid) {
    if g.state != BbMatchState::ThemeVote || !g.everyone.contains(&player) {
        return;
    }
    let mine = g.theme_votes.get(&player).copied();
    let body = g.msg("menu.theme.body", &[("seconds", text(g.timer))]);
    let buttons = g
        .theme_choices
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let votes = g.theme_votes.values().filter(|&&v| v == i).count();
            let (icon, key) = if mine == Some(i) {
                ("lime_dye", "menu.theme.mine")
            } else {
                ("paper", "menu.theme.entry")
            };
            let label = g.msg(key, &[("theme", text(&t.ko)), ("votes", text(votes))]);
            Button::new(icon, label, format!("theme:{i}")).lore(body.clone())
        })
        .collect();
    mg::open_buttons(inst, player, g.msg("menu.theme.title", &[]), buttons);
}

fn vote_theme(inst: &mut Instance, g: &mut BuildBattleGame, player: Uuid, choice: usize) {
    if g.state != BbMatchState::ThemeVote || !g.everyone.contains(&player) {
        return;
    }
    let Some(theme) = g.theme_choices.get(choice).map(|t| t.ko.clone()) else {
        return;
    };
    if g.theme_votes.insert(player, choice) != Some(choice) {
        inst.send_message(player, &g.msg("theme.voted", &[("theme", text(theme))]));
        sound::click(inst, player);
    }
    show_theme_vote(inst, g, player);
}

pub(crate) fn gtb_themes(inst: &mut Instance, player: Uuid) {
    scoped(inst, |inst, g| show_gtb_themes(inst, g, player));
}

pub(crate) fn show_gtb_themes(inst: &mut Instance, g: &BuildBattleGame, player: Uuid) {
    if g.state != BbMatchState::GtbSelect || g.current_builder != Some(player) {
        return;
    }
    let body = g.msg("menu.gtb.body", &[("seconds", text(g.timer))]);
    let buttons = g
        .offered
        .iter()
        .zip([
            ("easy", "lime_dye"),
            ("medium", "orange_dye"),
            ("hard", "red_dye"),
        ])
        .enumerate()
        .map(|(i, (t, (key, icon)))| {
            let label = g.msg(
                &format!("menu.gtb.{key}"),
                &[("theme", text(&t.ko)), ("points", text(i + 1))],
            );
            Button::new(icon, label, format!("gtb:{}", i + 1)).lore(body.clone())
        })
        .collect();
    mg::open_buttons(inst, player, g.msg("menu.gtb.title", &[]), buttons);
}

// ---- plot options -----------------------------------------------------------------------------------

pub(crate) fn options(inst: &mut Instance, player: Uuid) {
    scoped(inst, |inst, g| {
        if g.option_plot(player).is_none() {
            inst.send_message(player, &g.msg("options.not-now", &[]));
            return;
        }
        let entry = |key: &str, icon: &str| {
            Button::new(icon, g.msg(&format!("options.{key}"), &[]), format!("opt:{key}"))
        };
        let buttons = vec![
            entry("floor", "oak_log").lore(g.msg("options.floor.tip", &[])),
            entry("time", "clock"),
            entry("weather", "water_bucket"),
            entry("biomes", "oak_sapling"),
            entry("particles", "blaze_powder"),
            entry("palette", "ice_crystal").lore(g.msg("options.palette.tip", &[])),
            entry("heads", "player_head"),
            entry("reset", "barrier").lore(g.msg("options.reset.tip", &[])),
            Button::new("arrow", g.msg("menu.close", &[]), "close"),
        ];
        mg::open_buttons(inst, player, g.msg("options.title", &[]), buttons);
    });
}

/// A list with a way back, in pages when it is long.
fn open_list(
    inst: &mut Instance,
    g: &BuildBattleGame,
    player: Uuid,
    title: Component,
    entries: Vec<Button>,
    (list, page): (&str, usize),
) {
    let total = entries.len();
    let page = page.min(total.saturating_sub(1) / PAGE);
    let mut buttons: Vec<Button> = entries.into_iter().skip(page * PAGE).take(PAGE).collect();
    let turn =
        |arrow: &str, to: usize| Button::new("arrow", Component::text(arrow), format!("opt:{list}:{to}"));
    if page > 0 {
        buttons.push(turn("◀", page - 1));
    }
    buttons.push(Button::new("oak_door", g.msg("menu.back", &[]), "opt:back"));
    if (page + 1) * PAGE < total {
        buttons.push(turn("▶", page + 1));
    }
    mg::open_buttons(inst, player, title, buttons);
}

fn entry(g: &BuildBattleGame, icon: &str, name: &str, action: String) -> Button {
    Button::new(icon, g.msg("options.entry", &[("name", text(name))]), action)
}

fn open_page(inst: &mut Instance, player: Uuid, list: &str, page: usize) {
    scoped(inst, |inst, g| {
        let Some(plot) = g.option_plot(player) else {
            return;
        };
        let title = g.msg(&format!("options.{list}"), &[]);
        let entries: Vec<Button> = match list {
            "time" => PlotTime::ALL
                .iter()
                .map(|(key, _)| {
                    let name = g.msg(&format!("options.time.{key}"), &[]);
                    Button::new("clock", name, format!("time:{key}"))
                })
                .collect(),
            "weather" => [("clear", "sunflower"), ("downfall", "water_bucket")]
                .iter()
                .map(|(key, icon)| {
                    let name = g.msg(&format!("options.weather.{key}"), &[]);
                    Button::new(icon, name, format!("weather:{key}"))
                })
                .collect(),
            "biomes" => g
                .options
                .biomes
                .iter()
                .enumerate()
                .map(|(i, b)| entry(g, &b.icon, &b.name, format!("biome:{i}")))
                .collect(),
            "particles" => {
                let body = g.msg(
                    "options.particles.body",
                    &[
                        ("count", text(g.plots[plot].particles.len())),
                        ("max", text(g.settings.max_particles)),
                    ],
                );
                let clear = g.msg("options.particles.clear", &[]);
                std::iter::once(Button::new("barrier", clear, "particle:clear"))
                    .chain(
                        g.options
                            .particles
                            .iter()
                            .enumerate()
                            .map(|(i, p)| entry(g, &p.icon, &p.name, format!("particle:{i}"))),
                    )
                    .map(|b| b.lore(body.clone()))
                    .collect()
            }
            "palette" => g
                .options
                .palette
                .iter()
                .enumerate()
                .map(|(i, p)| entry(g, &p.icon, &p.name, format!("palette:{i}")))
                .collect(),
            "heads" => g
                .options
                .heads
                .iter()
                .enumerate()
                .map(|(i, m)| entry(g, "chest", &m.name, format!("heads:{i}")))
                .collect(),
            "reset" => {
                let confirm = g.msg("options.reset.confirm", &[]);
                vec![Button::new("tnt", g.msg("options.reset.yes", &[]), "reset:yes").lore(confirm)]
            }
            _ => return,
        };
        open_list(inst, g, player, title, entries, (list, page));
    });
}

/// One page of new blocks; a press puts the block into the inventory.
fn palette_page(inst: &mut Instance, player: Uuid, page: usize) {
    scoped(inst, |inst, g| {
        let Some(p) = g
            .options
            .palette
            .get(page)
            .filter(|_| g.option_plot(player).is_some())
        else {
            return;
        };
        let entries = p
            .items
            .iter()
            .enumerate()
            .map(|(i, item)| {
                let name = inst.korean_item_name(item).unwrap_or(&p.name).to_owned();
                entry(g, item, &name, format!("pick:{page}:{i}"))
            })
            .collect();
        let title = g.msg("options.entry", &[("name", text(&p.name))]);
        open_list(inst, g, player, title, entries, ("palette", 0));
    });
}

fn head_page(inst: &mut Instance, player: Uuid, menu: usize) {
    scoped(inst, |inst, g| {
        let Some(m) = g
            .options
            .heads
            .get(menu)
            .filter(|_| g.option_plot(player).is_some())
        else {
            return;
        };
        let entries = m
            .heads
            .iter()
            .enumerate()
            .map(|(i, h)| entry(g, "player_head", &h.name, format!("head:{menu}:{i}")))
            .collect();
        let title = g.msg("options.entry", &[("name", text(&m.name))]);
        open_list(inst, g, player, title, entries, ("heads", 0));
    });
}

/// A press in one of the menus above.
pub(crate) fn click(inst: &mut Instance, player: Uuid, container: i32, action: &str) {
    let (kind, arg) = action.split_once(':').unwrap_or((action, ""));
    match kind {
        "theme" => {
            if let Ok(i) = arg.parse() {
                scoped(inst, |inst, g| vote_theme(inst, g, player, i));
            }
        }
        "gtb" => {
            if let Ok(d) = arg.parse() {
                scoped(inst, |inst, g| {
                    if g.current_builder == Some(player) {
                        choose_gtb_theme(inst, g, d);
                    }
                });
            }
        }
        "opt" => match arg {
            "back" => options(inst, player),
            "floor" => floor_from_hand(inst, player),
            _ => {
                let (list, page) = arg.split_once(':').unwrap_or((arg, "0"));
                open_page(inst, player, list, page.parse().unwrap_or(0));
            }
        },
        "palette" => {
            if let Ok(i) = arg.parse() {
                palette_page(inst, player, i);
            }
        }
        "heads" => {
            if let Ok(i) = arg.parse() {
                head_page(inst, player, i);
            }
        }
        "time" | "weather" | "biome" | "particle" | "pick" | "head" | "reset" => {
            scoped(inst, |inst, g| set_option(inst, g, player, kind, arg));
            if kind == "reset" {
                inst.close_display(player, container);
            }
        }
        _ => inst.close_display(player, container),
    }
}

fn set_option(inst: &mut Instance, g: &mut BuildBattleGame, player: Uuid, kind: &str, arg: &str) {
    let Some(plot) = g.option_plot(player) else {
        return;
    };
    let index = arg.parse::<usize>().ok();
    let reply = match kind {
        "time" => {
            if let Some((_, t)) = PlotTime::ALL.iter().find(|(key, _)| *key == arg) {
                g.plots[plot].time = *t;
            }
            None
        }
        "weather" => {
            g.plots[plot].weather = if arg == "downfall" {
                PlotWeather::Rain
            } else {
                PlotWeather::Clear
            };
            None
        }
        "biome" => {
            let Some(b) = index.and_then(|i| g.options.biomes.get(i)).cloned() else {
                return;
            };
            if !g.plots[plot].set_biome(inst, &b.biome) {
                return;
            }
            Some(g.msg("options.biome.done", &[("name", text(b.name))]))
        }
        "particle" if arg == "clear" => {
            g.plots[plot].particles.clear();
            Some(g.msg("options.particles.cleared", &[]))
        }
        "particle" => place_particle(inst, g, player, plot, index),
        "pick" => {
            let picked = arg.split_once(':').and_then(|(page, i)| {
                let page = g.options.palette.get(page.parse::<usize>().ok()?)?;
                inst.item_table().get(&format!(
                    "minecraft:{}",
                    page.items.get(i.parse::<usize>().ok()?)?.to_ascii_lowercase()
                ))
            });
            if let Some(id) = picked {
                inst.give(player, ItemStack::new(id, 1));
            }
            None
        }
        "head" => {
            let mut parts = arg.split(':').map(|p| p.parse::<usize>().ok());
            let (Some(Some(menu)), Some(Some(i))) = (parts.next(), parts.next()) else {
                return;
            };
            if let Some(h) = g.options.heads.get(menu).and_then(|m| m.heads.get(i)) {
                let head = head_item(inst, &h.name, &h.texture);
                inst.give(player, head);
            }
            None
        }
        "reset" => {
            let floor = g.settings.default_floor.clone();
            g.plots[plot].reset(inst, &floor);
            Some(g.msg("options.reset.done", &[]))
        }
        _ => None,
    };
    if let Some(msg) = reply {
        inst.send_message(player, &msg);
    }
    sound::click(inst, player);
}

fn place_particle(
    inst: &Instance,
    g: &mut BuildBattleGame,
    player: Uuid,
    plot: usize,
    index: Option<usize>,
) -> Option<Component> {
    let option = index.and_then(|i| g.options.particles.get(i)).cloned()?;
    let at = inst.position(player)?;
    if !g.plots[plot].contains_with_margin(at, 0.0) {
        return Some(g.msg("options.particles.outside", &[]));
    }
    let max = g.settings.max_particles;
    if g.plots[plot].particles.len() >= max {
        return Some(g.msg("options.particles.max", &[("max", text(max))]));
    }
    g.plots[plot].particles.push(PlacedParticle {
        particle: particle_type(&option.particle),
        pos: [at[0], at[1] + 1.0, at[2]],
    });
    Some(g.msg("options.particles.added", &[("name", text(option.name))]))
}

/// The particle type of a content name. The item particle would need an item with it; the slime
/// ball's own type looks the same.
fn particle_type(name: &str) -> String {
    match name.to_ascii_lowercase().as_str() {
        "item" => "minecraft:item_slime".into(),
        other => format!("minecraft:{other}"),
    }
}

/// A player head with a texture of its own.
fn head_item(inst: &Instance, name: &str, texture: &str) -> ItemStack {
    let id = inst.item_table().get("minecraft:player_head").unwrap_or_default();
    ItemStack::new(id, 1)
        .with(Comp::ItemName(Component::text(name).italic(false)))
        .with(Comp::Profile(Box::new(GameProfile {
            id: Uuid::new_v4(),
            name: String::new(),
            properties: vec![Property {
                name: "textures".into(),
                value: texture.to_owned(),
                signature: None,
            }],
        })))
}

/// The block in hand becomes the plot's floor.
pub(crate) fn floor_from_hand(inst: &mut Instance, player: Uuid) {
    scoped(inst, |inst, g| {
        let Some(plot) = g.option_plot(player) else {
            inst.send_message(player, &g.msg("options.not-now", &[]));
            return;
        };
        let held = crate::held_name(inst, player, 0);
        let block = match held.as_str() {
            "minecraft:water_bucket" | "minecraft:milk_bucket" => "minecraft:water",
            "minecraft:lava_bucket" => "minecraft:lava",
            other => other,
        };
        let done =
            !block.is_empty() && !g.is_blacklisted_floor(block) && g.plots[plot].set_floor(inst, block);
        let key = if done {
            g.plots[plot].touched = true;
            sound::success(inst, player);
            "options.floor.done"
        } else {
            "options.floor.bad"
        };
        inst.send_message(player, &g.msg(key, &[]));
    });
}
