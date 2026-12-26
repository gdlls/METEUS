//! Recipes (`RecipeManager`): crafting (shaped, shapeless, transmute, item repair),
//! cooking (smelting, blasting, smoking, campfire), furnace fuel (`FuelValues`), and the
//! items that leave something behind in the grid (`craftingRemainingItem`).
//! Special recipes beyond item repair (dyes, fireworks, banners, maps) are not used here.

use crate::item::{Comp, CompKind, ItemStack};
use mc_data::VersionData;
use mc_data::items::{ItemId, ItemTable};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// Any of these items (`Ingredient`).
#[derive(Clone, Debug, Default)]
pub struct Ingredient(HashSet<ItemId>);

impl Ingredient {
    pub fn test(&self, s: &ItemStack) -> bool {
        !s.is_empty() && self.0.contains(&s.item)
    }
}

#[derive(Clone, Debug)]
enum Crafting {
    Shaped {
        width: usize,
        height: usize,
        cells: Vec<Option<Ingredient>>,
        symmetrical: bool,
        result: (ItemId, i32),
    },
    Shapeless {
        ingredients: Vec<Ingredient>,
        result: (ItemId, i32),
    },
    Transmute {
        input: Ingredient,
        material: Ingredient,
        result: (ItemId, i32),
    },
    RepairItem,
}

/// Furnace-type block that cooks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CookKind {
    Smelting,
    Blasting,
    Smoking,
    Campfire,
}

#[derive(Clone, Debug)]
pub struct Cooking {
    pub ingredient: Ingredient,
    pub result: (ItemId, i32),
    pub time: i32,
    pub experience: f32,
}

#[derive(Default)]
pub struct Recipes {
    crafting: Vec<Crafting>,
    cooking: HashMap<CookKind, Vec<Cooking>>,
    fuel: HashMap<ItemId, i32>,
    max_damage: HashMap<ItemId, i32>,
    remainders: HashMap<ItemId, ItemId>,
    /// `smithing_transform`: template, base, addition -> result (keeps the base's data).
    smithing: Vec<(Ingredient, Ingredient, Ingredient, (ItemId, i32))>,
}

/// `CraftingInput.ofPositioned`: the grid trimmed to its non-empty bounding box.
fn trim(grid: &[ItemStack], w: usize) -> (usize, usize, usize, usize) {
    let h = grid.len() / w.max(1);
    let (mut l, mut t, mut r, mut b) = (w, h, 0, 0);
    for y in 0..h {
        for x in 0..w {
            if !grid[x + y * w].is_empty() {
                l = l.min(x);
                t = t.min(y);
                r = r.max(x + 1);
                b = b.max(y + 1);
            }
        }
    }
    if r == 0 {
        (0, 0, 0, 0)
    } else {
        (l, t, r - l, b - t)
    }
}

/// Item tags (`minecraft:item`) as server item ids.
pub fn item_tags(data_dir: &Path, items: &ItemTable) -> Result<HashMap<String, Vec<ItemId>>, String> {
    let v = VersionData::load(data_dir, mc_data::REFERENCE_PROTOCOL).map_err(|e| e.to_string())?;
    let names: HashMap<i32, String> = v
        .static_ids
        .get("minecraft:item")
        .map(|m| m.iter().map(|(n, id)| (*id, n.clone())).collect())
        .unwrap_or_default();
    Ok(v.tags
        .iter()
        .find(|(r, _)| r == "minecraft:item")
        .map(|(_, t)| {
            t.iter()
                .map(|(n, ids)| {
                    (
                        n.clone(),
                        ids.iter()
                            .filter_map(|i| names.get(i).and_then(|n| items.get(n)))
                            .collect(),
                    )
                })
                .collect()
        })
        .unwrap_or_default())
}

impl Recipes {
    pub fn load(data_dir: &Path, items: &ItemTable) -> Result<Self, String> {
        let tags = item_tags(data_dir, items)?;
        let one = |s: &str| -> Vec<ItemId> {
            match s.strip_prefix('#') {
                Some(t) => tags.get(t).cloned().unwrap_or_default(),
                None => items.get(s).into_iter().collect(),
            }
        };
        let ingredient = |v: &Value| -> Ingredient {
            let mut set = HashSet::new();
            match v {
                Value::String(s) => set.extend(one(s)),
                Value::Array(a) => {
                    for x in a.iter().filter_map(Value::as_str) {
                        set.extend(one(x));
                    }
                }
                _ => {}
            }
            Ingredient(set)
        };
        let result = |v: &Value| -> Option<(ItemId, i32)> {
            Some((
                items.get(v["id"].as_str()?)?,
                v["count"].as_i64().unwrap_or(1) as i32,
            ))
        };
        let dir = mc_data::reference_dir(data_dir).join("data/minecraft/recipe");
        let mut files: Vec<_> = std::fs::read_dir(&dir)
            .map_err(|e| format!("{}: {e}", dir.display()))?
            .flatten()
            .map(|e| e.path())
            .collect();
        files.sort();
        let mut r = Recipes::default();
        for f in files {
            let j: Value = serde_json::from_str(&std::fs::read_to_string(&f).map_err(|e| e.to_string())?)
                .map_err(|e| format!("{}: {e}", f.display()))?;
            let ty = j["type"].as_str().unwrap_or("");
            match ty {
                "minecraft:crafting_shaped" => {
                    let Some(res) = result(&j["result"]) else { continue };
                    let pattern: Vec<Vec<char>> = j["pattern"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|r| r.as_str().map(|s| s.chars().collect()))
                        .collect();
                    let key: HashMap<char, Ingredient> = j["key"]
                        .as_object()
                        .into_iter()
                        .flatten()
                        .filter_map(|(k, v)| Some((k.chars().next()?, ingredient(v))))
                        .collect();
                    // `ShapedRecipePattern.shrink`: drop empty edge rows and columns.
                    let h0 = pattern.len();
                    let w0 = pattern.iter().map(Vec::len).max().unwrap_or(0);
                    let at = |x: usize, y: usize| pattern[y].get(x).copied().unwrap_or(' ');
                    let rows: Vec<usize> = (0..h0).filter(|&y| (0..w0).any(|x| at(x, y) != ' ')).collect();
                    let cols: Vec<usize> = (0..w0).filter(|&x| (0..h0).any(|y| at(x, y) != ' ')).collect();
                    let (Some(&y0), Some(&y1), Some(&x0), Some(&x1)) =
                        (rows.first(), rows.last(), cols.first(), cols.last())
                    else {
                        continue;
                    };
                    let (width, height) = (x1 - x0 + 1, y1 - y0 + 1);
                    let mut cells = Vec::new();
                    let mut chars = Vec::new();
                    for y in y0..=y1 {
                        for x in x0..=x1 {
                            let c = at(x, y);
                            chars.push(c);
                            cells.push(if c == ' ' { None } else { key.get(&c).cloned() });
                        }
                    }
                    let symmetrical = (0..height).all(|y| {
                        (0..width).all(|x| chars[x + y * width] == chars[width - 1 - x + y * width])
                    });
                    r.crafting.push(Crafting::Shaped {
                        width,
                        height,
                        cells,
                        symmetrical,
                        result: res,
                    });
                }
                "minecraft:crafting_shapeless" => {
                    let Some(res) = result(&j["result"]) else { continue };
                    let ingredients = j["ingredients"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(ingredient)
                        .collect();
                    r.crafting.push(Crafting::Shapeless {
                        ingredients,
                        result: res,
                    });
                }
                "minecraft:crafting_transmute" => {
                    let Some(res) = result(&j["result"]) else { continue };
                    r.crafting.push(Crafting::Transmute {
                        input: ingredient(&j["input"]),
                        material: ingredient(&j["material"]),
                        result: res,
                    });
                }
                "minecraft:crafting_special_repairitem" => r.crafting.push(Crafting::RepairItem),
                "minecraft:smithing_transform" => {
                    let Some(res) = result(&j["result"]) else { continue };
                    r.smithing.push((
                        ingredient(&j["template"]),
                        ingredient(&j["base"]),
                        ingredient(&j["addition"]),
                        res,
                    ));
                }
                "minecraft:smelting"
                | "minecraft:blasting"
                | "minecraft:smoking"
                | "minecraft:campfire_cooking" => {
                    let Some(res) = result(&j["result"]) else { continue };
                    let kind = match ty {
                        "minecraft:smelting" => CookKind::Smelting,
                        "minecraft:blasting" => CookKind::Blasting,
                        "minecraft:smoking" => CookKind::Smoking,
                        _ => CookKind::Campfire,
                    };
                    r.cooking.entry(kind).or_default().push(Cooking {
                        ingredient: ingredient(&j["ingredient"]),
                        result: res,
                        // Since 26.3 the file holds the furnace time; blast furnaces and
                        // smokers (`#block/fast_cooking`) take half of it.
                        time: j["cookingtime"].as_i64().unwrap_or(200) as i32
                            / if matches!(kind, CookKind::Blasting | CookKind::Smoking) {
                                2
                            } else {
                                1
                            },
                        experience: j["experience"].as_f64().unwrap_or(0.0) as f32,
                    });
                }
                _ => {}
            }
        }
        // `FuelValues.vanillaBurnTimes(200)`; a later entry overrides an earlier one.
        let t = 200;
        let table: &[(&str, i32)] = &[
            ("minecraft:lava_bucket", t * 100),
            ("minecraft:coal_block", t * 8 * 10),
            ("minecraft:blaze_rod", t * 12),
            ("minecraft:coal", t * 8),
            ("minecraft:charcoal", t * 8),
            ("#minecraft:logs", t * 3 / 2),
            ("#minecraft:bamboo_blocks", t * 3 / 2),
            ("#minecraft:planks", t * 3 / 2),
            ("minecraft:bamboo_mosaic", t * 3 / 2),
            ("#minecraft:wooden_stairs", t * 3 / 2),
            ("minecraft:bamboo_mosaic_stairs", t * 3 / 2),
            ("#minecraft:wooden_slabs", t * 3 / 4),
            ("minecraft:bamboo_mosaic_slab", t * 3 / 4),
            ("#minecraft:wooden_trapdoors", t * 3 / 2),
            ("#minecraft:wooden_pressure_plates", t * 3 / 2),
            ("#minecraft:wooden_shelves", t * 3 / 2),
            ("#minecraft:wooden_fences", t * 3 / 2),
            ("#minecraft:fence_gates", t * 3 / 2),
            ("minecraft:note_block", t * 3 / 2),
            ("minecraft:bookshelf", t * 3 / 2),
            ("minecraft:chiseled_bookshelf", t * 3 / 2),
            ("minecraft:lectern", t * 3 / 2),
            ("minecraft:jukebox", t * 3 / 2),
            ("minecraft:chest", t * 3 / 2),
            ("minecraft:trapped_chest", t * 3 / 2),
            ("minecraft:crafting_table", t * 3 / 2),
            ("minecraft:daylight_detector", t * 3 / 2),
            ("#minecraft:banners", t * 3 / 2),
            ("minecraft:bow", t * 3 / 2),
            ("minecraft:fishing_rod", t * 3 / 2),
            ("minecraft:ladder", t * 3 / 2),
            ("#minecraft:signs", t),
            ("#minecraft:hanging_signs", t * 4),
            ("minecraft:wooden_shovel", t),
            ("minecraft:wooden_sword", t),
            ("minecraft:wooden_spear", t),
            ("minecraft:wooden_hoe", t),
            ("minecraft:wooden_axe", t),
            ("minecraft:wooden_pickaxe", t),
            ("#minecraft:wooden_doors", t),
            ("#minecraft:boats", t * 6),
            ("#minecraft:wool", t / 2),
            ("#minecraft:wool_stairs", t / 2),
            ("#minecraft:wool_slabs", t / 4),
            ("#minecraft:cushions", t / 4),
            ("#minecraft:wooden_buttons", t / 2),
            ("minecraft:stick", t / 2),
            ("#minecraft:saplings", t / 2),
            ("minecraft:bowl", t / 2),
            ("#minecraft:wool_carpets", 1 + t / 3),
            ("minecraft:dried_kelp_block", 1 + t * 20),
            ("minecraft:crossbow", t * 3 / 2),
            ("minecraft:bamboo", t / 4),
            ("minecraft:dead_bush", t / 2),
            ("minecraft:short_dry_grass", t / 2),
            ("minecraft:tall_dry_grass", t / 2),
            ("minecraft:scaffolding", t / 4),
            ("minecraft:loom", t * 3 / 2),
            ("minecraft:barrel", t * 3 / 2),
            ("minecraft:cartography_table", t * 3 / 2),
            ("minecraft:fletching_table", t * 3 / 2),
            ("minecraft:smithing_table", t * 3 / 2),
            ("minecraft:composter", t * 3 / 2),
            ("minecraft:azalea", t / 2),
            ("minecraft:flowering_azalea", t / 2),
            ("minecraft:mangrove_roots", t * 3 / 2),
            ("minecraft:leaf_litter", t / 2),
        ];
        for (k, ticks) in table {
            for id in one(k) {
                r.fuel.insert(id, *ticks);
            }
        }
        for id in one("#minecraft:non_flammable_wood") {
            r.fuel.remove(&id);
        }
        for (i, info) in items.iter() {
            if info.max_damage > 0 {
                r.max_damage.insert(i, info.max_damage);
            }
        }
        for (from, to) in [
            ("minecraft:water_bucket", "minecraft:bucket"),
            ("minecraft:lava_bucket", "minecraft:bucket"),
            ("minecraft:milk_bucket", "minecraft:bucket"),
            ("minecraft:powder_snow_bucket", "minecraft:bucket"),
            ("minecraft:honey_bottle", "minecraft:glass_bottle"),
            ("minecraft:dragon_breath", "minecraft:glass_bottle"),
        ] {
            if let (Some(a), Some(b)) = (items.get(from), items.get(to)) {
                r.remainders.insert(a, b);
            }
        }
        Ok(r)
    }

    /// `SmithingTransformRecipe`: the base turned into the result, keeping its components.
    pub fn smith(&self, template: &ItemStack, base: &ItemStack, addition: &ItemStack) -> Option<ItemStack> {
        let (_, _, _, res) = self
            .smithing
            .iter()
            .find(|(t, b, a, _)| t.test(template) && b.test(base) && a.test(addition))?;
        let mut out = base.clone();
        out.item = res.0;
        out.count = res.1;
        Some(out)
    }

    pub fn fuel(&self, s: &ItemStack) -> i32 {
        if s.is_empty() {
            0
        } else {
            self.fuel.get(&s.item).copied().unwrap_or(0)
        }
    }

    pub fn remainder(&self, item: ItemId) -> Option<ItemId> {
        self.remainders.get(&item).copied()
    }

    pub fn cooking(&self, kind: CookKind, s: &ItemStack) -> Option<&Cooking> {
        self.cooking.get(&kind)?.iter().find(|c| c.ingredient.test(s))
    }

    /// The result of the grid (`width` columns), if a recipe matches.
    pub fn craft(&self, grid: &[ItemStack], width: usize) -> Option<ItemStack> {
        let (l, t, w, h) = trim(grid, width);
        if w == 0 {
            return None;
        }
        let input: Vec<&ItemStack> = (0..h)
            .flat_map(|y| (0..w).map(move |x| (x, y)))
            .map(|(x, y)| &grid[l + x + (t + y) * width])
            .collect();
        let count = input.iter().filter(|s| !s.is_empty()).count();
        for r in &self.crafting {
            if let Some(s) = self.try_recipe(r, &input, w, h, count) {
                return Some(s);
            }
        }
        None
    }

    fn try_recipe(
        &self,
        r: &Crafting,
        input: &[&ItemStack],
        w: usize,
        h: usize,
        count: usize,
    ) -> Option<ItemStack> {
        match r {
            Crafting::Shaped {
                width,
                height,
                cells,
                symmetrical,
                result,
            } => {
                if *width != w || *height != h || cells.iter().filter(|c| c.is_some()).count() != count {
                    return None;
                }
                let fits = |mirror: bool| {
                    (0..h).all(|y| {
                        (0..w).all(|x| {
                            let cell = if mirror {
                                &cells[w - 1 - x + y * w]
                            } else {
                                &cells[x + y * w]
                            };
                            let s = input[x + y * w];
                            match cell {
                                None => s.is_empty(),
                                Some(ing) => ing.test(s),
                            }
                        })
                    })
                };
                ((!symmetrical && fits(true)) || fits(false)).then(|| ItemStack::new(result.0, result.1))
            }
            Crafting::Shapeless { ingredients, result } => {
                if ingredients.len() != count {
                    return None;
                }
                let stacks: Vec<&ItemStack> = input.iter().copied().filter(|s| !s.is_empty()).collect();
                let mut used = vec![false; stacks.len()];
                fn assign(ings: &[Ingredient], stacks: &[&ItemStack], used: &mut [bool], k: usize) -> bool {
                    if k == ings.len() {
                        return true;
                    }
                    for i in 0..stacks.len() {
                        if !used[i] && ings[k].test(stacks[i]) {
                            used[i] = true;
                            if assign(ings, stacks, used, k + 1) {
                                return true;
                            }
                            used[i] = false;
                        }
                    }
                    false
                }
                assign(ingredients, &stacks, &mut used, 0).then(|| ItemStack::new(result.0, result.1))
            }
            Crafting::Transmute {
                input: inp,
                material,
                result,
            } => {
                if count != 2 {
                    return None;
                }
                let (mut found, mut has_mat) = (None, false);
                for s in input.iter().filter(|s| !s.is_empty()) {
                    if inp.test(s) {
                        if found.is_some() || s.item == result.0 {
                            return None;
                        }
                        found = Some(*s);
                    } else if material.test(s) {
                        if has_mat {
                            return None;
                        }
                        has_mat = true;
                    } else {
                        return None;
                    }
                }
                let base = found.filter(|_| has_mat)?;
                let mut out = base.clone();
                out.item = result.0;
                out.count = result.1;
                Some(out)
            }
            Crafting::RepairItem => {
                let stacks: Vec<&ItemStack> = input.iter().copied().filter(|s| !s.is_empty()).collect();
                if stacks.len() != 2
                    || stacks[0].item != stacks[1].item
                    || stacks.iter().any(|s| s.count != 1)
                {
                    return None;
                }
                let max = *self.max_damage.get(&stacks[0].item)?;
                let dmg = |s: &ItemStack| match s.get(CompKind::Damage) {
                    Some(Comp::Damage(d)) => *d,
                    _ => 0,
                };
                let left = (max - dmg(stacks[0])) + (max - dmg(stacks[1])) + max * 5 / 100;
                let mut out = ItemStack::new(stacks[0].item, 1);
                if max > left {
                    out.set(Comp::Damage(max - left));
                }
                // Only curses carry over.
                let curses: Vec<(String, i32)> = stacks
                    .iter()
                    .flat_map(|s| crate::living::enchantments(s).iter().cloned())
                    .filter(|(k, _)| k.ends_with("_curse"))
                    .fold(Vec::new(), |mut acc, (k, l)| {
                        match acc.iter_mut().find(|(ak, _)| *ak == k) {
                            Some(e) => e.1 = e.1.max(l),
                            None => acc.push((k, l)),
                        }
                        acc
                    });
                if !curses.is_empty() {
                    out.set(Comp::Enchantments(curses));
                }
                Some(out)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env() -> (ItemTable, Recipes) {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let items = ItemTable::load(&data).unwrap();
        let r = Recipes::load(&data, &items).unwrap();
        (items, r)
    }

    fn st(items: &ItemTable, name: &str) -> ItemStack {
        ItemStack::new(items.get(name).unwrap(), 1)
    }

    #[test]
    fn crafting_matches_like_vanilla() {
        let (items, r) = env();
        let e = ItemStack::EMPTY;
        // Shapeless with a tag, anywhere in the grid.
        let mut g = vec![e.clone(); 9];
        g[8] = st(&items, "oak_log");
        let out = r.craft(&g, 3).unwrap();
        assert_eq!(
            (items.info(out.item).name.as_str(), out.count),
            ("minecraft:oak_planks", 4)
        );
        // Shaped, shifted down-right in the grid and in the 2x2 inventory grid.
        let mut g = vec![e.clone(); 9];
        g[4] = st(&items, "oak_planks");
        g[7] = st(&items, "oak_planks");
        assert_eq!(items.info(r.craft(&g, 3).unwrap().item).name, "minecraft:stick");
        let g2 = vec![
            e.clone(),
            st(&items, "oak_planks"),
            e.clone(),
            st(&items, "oak_planks"),
        ];
        assert_eq!(items.info(r.craft(&g2, 2).unwrap().item).name, "minecraft:stick");
        // A pickaxe; a broken pattern makes nothing.
        let p = st(&items, "cobblestone");
        let s = st(&items, "stick");
        let g = vec![
            p.clone(),
            p.clone(),
            p.clone(),
            e.clone(),
            s.clone(),
            e.clone(),
            e.clone(),
            s.clone(),
            e.clone(),
        ];
        assert_eq!(
            items.info(r.craft(&g, 3).unwrap().item).name,
            "minecraft:stone_pickaxe"
        );
        let g = vec![
            p.clone(),
            p.clone(),
            e.clone(),
            e.clone(),
            s.clone(),
            e.clone(),
            e.clone(),
            s.clone(),
            e.clone(),
        ];
        assert!(
            r.craft(&g, 3)
                .is_none_or(|o| items.info(o.item).name != "minecraft:stone_pickaxe")
        );
        // Two worn swords repair into one with 5% bonus durability.
        let mut a = st(&items, "iron_sword");
        a.set(Comp::Damage(200));
        let mut b = st(&items, "iron_sword");
        b.set(Comp::Damage(200));
        let mut g = vec![e.clone(); 9];
        g[0] = a;
        g[1] = b;
        let out = r.craft(&g, 3).unwrap();
        let max = items.info(out.item).max_damage;
        assert_eq!(
            out.get(CompKind::Damage),
            Some(&Comp::Damage((max - (2 * (max - 200) + max * 5 / 100)).max(0)))
        );
        // Fuel and smelting.
        assert_eq!(r.fuel(&st(&items, "coal")), 1600);
        assert_eq!(
            r.fuel(&st(&items, "crimson_planks")),
            0,
            "nether wood does not burn"
        );
        let iron = r.cooking(CookKind::Smelting, &st(&items, "raw_iron")).unwrap();
        let blast = r.cooking(CookKind::Blasting, &st(&items, "raw_iron")).unwrap();
        assert_eq!((iron.time, blast.time), (200, 100));
        let smoke = r.cooking(CookKind::Smoking, &st(&items, "beef")).unwrap();
        assert_eq!(smoke.time, 100);
        assert_eq!(
            (items.info(iron.result.0).name.as_str(), iron.time),
            ("minecraft:iron_ingot", 200)
        );
    }
}
