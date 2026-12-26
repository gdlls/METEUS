//! Workstations: the enchanting table (`EnchantmentMenu`: bookshelves, seeded offers and
//! clues, lapis and levels), the anvil (`AnvilMenu.createResult`: repair with materials or
//! a second item, enchantment merging with anvil costs, renaming, prior-work penalty, "too
//! expensive" at 40, chipping), the grindstone (curses stay, experience back) and the
//! smithing table (netherite upgrades).

use super::Instance;
use crate::item::{Comp, CompKind, ItemStack};
use crate::menu::{MenuKind, MenuSource};
use mc_data::blocks::BlockState;
use mc_proto::packets::play::LevelEvent;
use mc_types::{BlockPos, JavaRandom};

/// CraftBukkit `AnvilMenu.DEFAULT_DENIED_COST` and `maximumRepairCost`.
const DENIED: i32 = -1;
const TOO_EXPENSIVE: i32 = 40;

fn ench_of(s: &ItemStack) -> Vec<(String, i32)> {
    match s
        .get(CompKind::StoredEnchantments)
        .or_else(|| s.get(CompKind::Enchantments))
    {
        Some(Comp::Enchantments(l)) | Some(Comp::StoredEnchantments(l)) => l.clone(),
        _ => Vec::new(),
    }
}

fn damage_of(s: &ItemStack) -> i32 {
    match s.get(CompKind::Damage) {
        Some(Comp::Damage(d)) => *d,
        _ => 0,
    }
}

fn repair_cost_of(s: &ItemStack) -> i32 {
    match s.get(CompKind::RepairCost) {
        Some(Comp::RepairCost(c)) => *c,
        _ => 0,
    }
}

impl Instance {
    /// Opens a workstation's menu; returns false for other blocks.
    pub(super) fn open_station(&mut self, i: usize, pos: BlockPos, name: &str) -> bool {
        let (kind, title) = match name {
            "minecraft:enchanting_table" => (MenuKind::Enchantment, "container.enchant"),
            "minecraft:anvil" | "minecraft:chipped_anvil" | "minecraft:damaged_anvil" => {
                (MenuKind::Anvil, "container.repair")
            }
            "minecraft:grindstone" => (MenuKind::Grindstone, "container.grindstone_title"),
            "minecraft:smithing_table" => (MenuKind::Smithing, "container.upgrade"),
            _ => return false,
        };
        if self.players[i].game_mode != 3 {
            self.open_menu(i, kind, MenuSource::Station(pos), title);
            self.refresh_station(i);
        }
        true
    }

    fn station_pos(&self, i: usize) -> Option<BlockPos> {
        match self.players[i].open_menu.as_ref().map(|m| &m.source) {
            Some(MenuSource::Station(p)) => Some(*p),
            _ => None,
        }
    }

    /// After a click in a workstation: charge for a taken result, then recompute.
    pub(super) fn station_after_click(&mut self, i: usize) {
        let Some(kind) = self.players[i].open_menu.as_ref().map(|m| m.kind) else {
            return;
        };
        if !matches!(
            kind,
            MenuKind::Enchantment | MenuKind::Anvil | MenuKind::Grindstone | MenuKind::Smithing
        ) {
            return;
        }
        let taken = self.players[i]
            .open_menu
            .as_mut()
            .map(|m| std::mem::take(&mut m.station.taken))
            .unwrap_or(false);
        if taken {
            self.station_taken(i, kind);
        }
        if self.players.get(i).is_some() {
            self.refresh_station(i);
        }
    }

    fn station_taken(&mut self, i: usize, kind: MenuKind) {
        let Some(pos) = self.station_pos(i) else { return };
        let uuid = self.players[i].uuid();
        let creative = self.players[i].game_mode == 1;
        match kind {
            MenuKind::Anvil => {
                let cost = self.players[i].open_menu.as_ref().map(|m| m.data[0]).unwrap_or(0);
                if !creative && cost > 0 {
                    self.give_experience_levels(uuid, -cost);
                }
                let s = self.block_at(pos);
                let name = self.maps.blocks.block_of(s).name.clone();
                if !creative && self.rng.next_f32() < 0.12 {
                    let next = match name.as_str() {
                        "minecraft:anvil" => Some(Some("minecraft:chipped_anvil")),
                        "minecraft:chipped_anvil" => Some(Some("minecraft:damaged_anvil")),
                        "minecraft:damaged_anvil" => Some(None),
                        _ => None,
                    };
                    match next {
                        Some(Some(n)) => {
                            let facing = self.st(s).get("facing").unwrap_or("north").to_owned();
                            if let Some(ns) = self.maps.blocks.state(n, &[("facing".into(), facing)]) {
                                self.set_block(pos, ns);
                            }
                            self.level_event(pos, 1030);
                        }
                        Some(None) => {
                            self.set_block(pos, BlockState::AIR);
                            self.level_event(pos, 1029);
                            if let Some(id) = self
                                .players
                                .get(i)
                                .and_then(|p| p.open_menu.as_ref())
                                .map(|m| m.id)
                            {
                                self.players[i].send(&mc_proto::packets::inventory::ContainerCloseOut(id));
                                self.close_menu(i, id);
                            }
                        }
                        None => {
                            if let Some(id) = self
                                .players
                                .get(i)
                                .and_then(|p| p.open_menu.as_ref())
                                .map(|m| m.id)
                            {
                                self.players[i].send(&mc_proto::packets::inventory::ContainerCloseOut(id));
                                self.close_menu(i, id);
                            }
                        }
                    }
                } else {
                    self.level_event(pos, 1030);
                }
            }
            MenuKind::Grindstone => {
                let base = self.players[i]
                    .open_menu
                    .as_ref()
                    .map(|m| m.station.grind_xp)
                    .unwrap_or(0);
                if base > 0 {
                    let half = (base as f64 / 2.0).ceil() as i32;
                    let n = half + self.rng.next_int(half);
                    self.award_experience([pos.x as f64 + 0.5, pos.y as f64 + 0.5, pos.z as f64 + 0.5], n);
                }
                self.level_event(pos, 1042);
            }
            MenuKind::Smithing => self.level_event(pos, 1044),
            _ => {}
        }
    }

    fn level_event(&self, pos: BlockPos, event: i32) {
        let ev = LevelEvent {
            event,
            pos,
            data: 0,
            global: false,
        };
        for o in &self.players {
            let d2: f64 = (0..3)
                .map(|k| (o.pos[k] - [pos.x, pos.y, pos.z][k] as f64).powi(2))
                .sum();
            if d2 < 64.0 * 64.0 {
                o.send(&ev);
            }
        }
    }

    /// Recomputes the open workstation's result and data, and sends the changes.
    pub(super) fn refresh_station(&mut self, i: usize) {
        let Some(kind) = self.players[i].open_menu.as_ref().map(|m| m.kind) else {
            return;
        };
        match kind {
            MenuKind::Enchantment => self.enchant_offers(i),
            MenuKind::Anvil => self.anvil_result(i),
            MenuKind::Grindstone => self.grindstone_result(i),
            MenuKind::Smithing => {
                let g = self.globals.clone();
                if let Some(m) = self.players[i].open_menu.as_mut() {
                    m.boxed[3] = g
                        .recipes
                        .smith(&m.boxed[0], &m.boxed[1], &m.boxed[2])
                        .unwrap_or_default();
                    m.station.pickup_ok = true;
                }
            }
            _ => return,
        }
        let g = self.globals.clone();
        let p = &mut self.players[i];
        let ip = &g.ids[&p.carry.version].items;
        let mut out = Vec::new();
        if let Some(m) = p.open_menu.as_mut() {
            m.broadcast_changes(&p.inventory, ip, &mut out);
        }
        Self::send_syncs(&g, &self.players[i], out);
    }

    // ------------------------------------------------------------ enchanting table

    /// `EnchantingTableBlock.isValidBookShelf` over the 32 spots two blocks out.
    fn bookshelves(&self, pos: BlockPos) -> i32 {
        let mut n = 0;
        for dx in -2i32..=2 {
            for dz in -2i32..=2 {
                if dx.abs() != 2 && dz.abs() != 2 {
                    continue;
                }
                for dy in 0..=1 {
                    let shelf = self.block_at(BlockPos::new(pos.x + dx, pos.y + dy, pos.z + dz));
                    let gap = self.block_at(BlockPos::new(pos.x + dx / 2, pos.y + dy, pos.z + dz / 2));
                    if self.in_tag(shelf, "minecraft:enchantment_power_provider")
                        && self.in_tag(gap, "minecraft:enchantment_power_transmitter")
                    {
                        n += 1;
                    }
                }
            }
        }
        n
    }

    fn enchantable(&self, s: &ItemStack) -> bool {
        !s.is_empty() && self.globals.enchanting.enchantable(s.item) > 0 && ench_of(s).is_empty()
    }

    /// `EnchantmentMenu.slotsChanged`: three costs and clues from the player's seed.
    fn enchant_offers(&mut self, i: usize) {
        let g = self.globals.clone();
        let Some(pos) = self.station_pos(i) else { return };
        let power = self.bookshelves(pos);
        let p = &self.players[i];
        let seed = p.carry.xp.seed;
        let ip = &g.ids[&p.carry.version].items;
        let Some(m) = p.open_menu.as_ref() else { return };
        let item = m.boxed[0].clone();
        let mut data = vec![0, 0, 0, seed & -16, -1, -1, -1, -1, -1, -1];
        if self.enchantable(&item) {
            let e = &g.enchanting;
            let mut r = JavaRandom::new(seed as i64);
            for (k, cost) in data.iter_mut().take(3).enumerate() {
                *cost = e.enchant_cost(&mut r, k as i32, power, item.item);
                if *cost < k as i32 + 1 {
                    *cost = 0;
                }
            }
            for k in 0..3 {
                if data[k] > 0 {
                    let list = e.offer(&mut r, seed, item.item, k as i32, data[k]);
                    if !list.is_empty() {
                        let (key, lvl) = &list[r.next_int_bounded(list.len() as i32) as usize];
                        data[4 + k] = ip.enchantment_id(key).unwrap_or(-1);
                        data[7 + k] = *lvl;
                    }
                }
            }
        }
        if let Some(m) = self.players[i].open_menu.as_mut() {
            m.data = data;
        }
    }

    /// `EnchantmentMenu.clickMenuButton`.
    pub(super) fn enchant_click(&mut self, i: usize, container: i32, button: i32) {
        let g = self.globals.clone();
        let p = &self.players[i];
        let Some(m) = p.open_menu.as_ref() else { return };
        if m.id != container
            || m.kind != MenuKind::Enchantment
            || !(0..3).contains(&button)
            || p.game_mode == 3
            || !self.menu_still_valid(i)
        {
            return;
        }
        let creative = p.game_mode == 1;
        let (item, lapis, cost) = (m.boxed[0].clone(), m.boxed[1].clone(), m.data[button as usize]);
        let levels = button + 1;
        let level = p.carry.xp.level;
        let seed = p.carry.xp.seed;
        if (lapis.is_empty() || lapis.count < levels) && !creative {
            return;
        }
        if cost <= 0 || item.is_empty() || ((level < levels || level < cost) && !creative) {
            return;
        }
        let e = &g.enchanting;
        let mut r = JavaRandom::new(seed as i64);
        let list = e.offer(&mut r, seed, item.item, button, cost);
        if list.is_empty() {
            return;
        }
        // `onEnchantmentPerformed`: levels spent, a new seed.
        {
            let x = &mut self.players[i].carry.xp;
            x.level -= levels;
            if x.level < 0 {
                x.level = 0;
                x.progress = 0.0;
                x.total = 0;
            }
            x.seed = (self.rng.next_f64() * u32::MAX as f64) as u32 as i32;
        }
        self.send_experience(i);
        let mut result = item.clone();
        if item.item == e.book {
            result.item = e.enchanted_book;
            result.set(Comp::StoredEnchantments(list));
        } else {
            let mut all = ench_of(&item);
            all.extend(list);
            result.set(Comp::Enchantments(all));
        }
        let pos = self.station_pos(i);
        if let Some(m) = self.players[i].open_menu.as_mut() {
            m.boxed[0] = result;
            if !creative {
                m.boxed[1].shrink(levels);
                m.boxed[1] = std::mem::take(&mut m.boxed[1]).normalized();
            }
        }
        if let Some(pos) = pos {
            let pitch = self.rng.next_f32() * 0.1 + 0.9;
            let c = [pos.x as f64 + 0.5, pos.y as f64 + 0.5, pos.z as f64 + 0.5];
            self.play_sound(c, "minecraft:block.enchantment_table.use", 4, 1.0, pitch);
        }
        self.refresh_station(i);
    }

    // ------------------------------------------------------------ anvil

    /// `AnvilMenu.setItemName`.
    pub(super) fn anvil_rename(&mut self, i: usize, name: &str) {
        if let Some(menu) = &self.players[i].open_menu
            && menu.kind == MenuKind::Anvil
            && !menu.interactive
        {
            let mut ev = crate::hooks::AnvilRename {
                player: self.players[i].uuid(),
                container: menu.id,
                name: name.into(),
            };
            self.fire(&mut ev);
            return;
        }
        let clean: String = name
            .chars()
            .filter(|c| *c != '\u{a7}' && !c.is_control())
            .take(50)
            .collect();
        let Some(m) = self.players[i].open_menu.as_mut() else {
            return;
        };
        if m.kind != MenuKind::Anvil || m.station.name.as_deref() == Some(clean.as_str()) {
            return;
        }
        m.station.name = Some(clean);
        self.refresh_station(i);
    }

    /// `AnvilMenu.createResult`.
    fn anvil_result(&mut self, i: usize) {
        let g = self.globals.clone();
        let e = &g.enchanting;
        let p = &self.players[i];
        let creative = p.game_mode == 1;
        let level = p.carry.xp.level;
        let Some(m) = p.open_menu.as_ref() else { return };
        let (left, right, name) = (m.boxed[0].clone(), m.boxed[1].clone(), m.station.name.clone());
        let mut cost;
        let mut repair_count = 0;
        let mut only_renaming = false;
        let mut result = ItemStack::EMPTY;
        if !left.is_empty() {
            let mut out = left.clone();
            let mut ench = ench_of(&left);
            let mut i_cost = 0i32;
            let mut rename_cost = 0;
            let base = repair_cost_of(&left) as i64 + repair_cost_of(&right) as i64;
            let max = out.max_damage(&g.items);
            let damageable = max > 0 && out.get(CompKind::Unbreakable).is_none();
            let mut denied = false;
            if !right.is_empty() {
                let stored = right.get(CompKind::StoredEnchantments).is_some();
                if damageable && e.valid_repair(left.item, right.item) {
                    let mut fix = damage_of(&out).min(max / 4);
                    if fix <= 0 {
                        denied = true;
                    } else {
                        let mut n = 0;
                        while fix > 0 && n < right.count {
                            out.set(Comp::Damage(damage_of(&out) - fix));
                            i_cost += 1;
                            fix = damage_of(&out).min(max / 4);
                            n += 1;
                        }
                        repair_count = n;
                    }
                } else if !stored && (out.item != right.item || !damageable) {
                    denied = true;
                } else {
                    if damageable && !stored {
                        let a = max - damage_of(&left);
                        let b = right.max_damage(&g.items) - damage_of(&right);
                        let left_after = a + b + max * 12 / 100;
                        let new_damage = (max - left_after).max(0);
                        if new_damage < damage_of(&out) {
                            out.set(Comp::Damage(new_damage));
                            i_cost += 2;
                        }
                    }
                    let (mut any_ok, mut any_bad) = (false, false);
                    for (key, lvl) in ench_of(&right) {
                        let Some(def) = e.def(&key) else { continue };
                        let cur = ench.iter().find(|(k, _)| *k == key).map(|(_, l)| *l).unwrap_or(0);
                        let mut new = if cur == lvl { lvl + 1 } else { lvl.max(cur) };
                        let mut ok = def.can_enchant(left.item) || creative || left.item == e.enchanted_book;
                        for (other, _) in &ench {
                            if *other != key && !e.compatible(&key, other) {
                                ok = false;
                                i_cost += 1;
                            }
                        }
                        if !ok {
                            any_bad = true;
                            continue;
                        }
                        any_ok = true;
                        new = new.min(def.max_level);
                        match ench.iter_mut().find(|(k, _)| *k == key) {
                            Some(slot) => slot.1 = new,
                            None => ench.push((key.clone(), new)),
                        }
                        let mut anvil = def.anvil_cost;
                        if stored {
                            anvil = (anvil / 2).max(1);
                        }
                        i_cost += anvil * new;
                        if left.count > 1 {
                            i_cost = 40;
                        }
                    }
                    if any_bad && !any_ok {
                        denied = true;
                    }
                }
            }
            if denied {
                cost = DENIED;
            } else {
                let current_name = match left.get(CompKind::CustomName) {
                    Some(Comp::CustomName(c)) => Some(c.plain()),
                    _ => None,
                };
                match name.as_deref() {
                    Some(n) if !n.trim().is_empty() => {
                        if current_name.as_deref() != Some(n) {
                            rename_cost = 1;
                            i_cost += 1;
                            out.set(Comp::CustomName(mc_text::Component::text(n)));
                        }
                    }
                    _ => {
                        if current_name.is_some() {
                            rename_cost = 1;
                            i_cost += 1;
                            out.remove(CompKind::CustomName);
                        }
                    }
                }
                cost = if i_cost <= 0 {
                    0
                } else {
                    (base + i_cost as i64).clamp(0, i32::MAX as i64) as i32
                };
                if i_cost <= 0 {
                    out = ItemStack::EMPTY;
                }
                if rename_cost == i_cost && rename_cost > 0 {
                    if cost >= TOO_EXPENSIVE {
                        cost = TOO_EXPENSIVE - 1;
                    }
                    only_renaming = true;
                }
                if cost >= TOO_EXPENSIVE && !creative {
                    out = ItemStack::EMPTY;
                }
                if !out.is_empty() {
                    let mut rc = repair_cost_of(&out).max(repair_cost_of(&right));
                    if rename_cost != i_cost || rename_cost == 0 {
                        rc = (rc as i64 * 2 + 1).min(i32::MAX as i64) as i32;
                    }
                    out.set(Comp::RepairCost(rc));
                    if out.item == e.enchanted_book {
                        out.set(Comp::StoredEnchantments(ench));
                    } else if !ench.is_empty() {
                        out.set(Comp::Enchantments(ench));
                    }
                }
                result = out;
            }
        } else {
            cost = DENIED;
        }
        if let Some(m) = self.players[i].open_menu.as_mut() {
            m.boxed[2] = result.without_defaults(&g.items);
            m.data[0] = cost;
            m.station.repair_count = repair_count;
            m.station.only_renaming = only_renaming;
            m.station.pickup_ok = (creative || level >= cost) && cost > DENIED && !m.boxed[2].is_empty();
        }
    }

    // ------------------------------------------------------------ grindstone

    /// `GrindstoneMenu.computeResult`.
    fn grindstone_result(&mut self, i: usize) {
        let g = self.globals.clone();
        let e = &g.enchanting;
        let Some(m) = self.players[i].open_menu.as_ref() else {
            return;
        };
        let (a, b) = (m.boxed[0].clone(), m.boxed[1].clone());
        let strip = |mut s: ItemStack| -> ItemStack {
            let curses: Vec<(String, i32)> = ench_of(&s)
                .into_iter()
                .filter(|(k, _)| e.def(k).is_some_and(|d| d.curse))
                .collect();
            s.remove(CompKind::Enchantments);
            s.remove(CompKind::StoredEnchantments);
            if s.item == e.enchanted_book && curses.is_empty() {
                s.item = e.book;
            } else if !curses.is_empty() {
                if s.item == e.enchanted_book {
                    s.set(Comp::StoredEnchantments(curses.clone()));
                } else {
                    s.set(Comp::Enchantments(curses.clone()));
                }
            }
            let mut rc = 0i32;
            for _ in 0..curses.len() {
                rc = rc.saturating_mul(2).saturating_add(1);
            }
            s.set(Comp::RepairCost(rc));
            s
        };
        let result = if (a.is_empty() && b.is_empty()) || a.count > 1 || b.count > 1 {
            ItemStack::EMPTY
        } else if a.is_empty() || b.is_empty() {
            let one = if a.is_empty() { b.clone() } else { a.clone() };
            if ench_of(&one).is_empty() {
                ItemStack::EMPTY
            } else {
                strip(one)
            }
        } else if a.item != b.item {
            ItemStack::EMPTY
        } else {
            let max = a.max_damage(&g.items).max(b.max_damage(&g.items));
            let damageable = a.max_damage(&g.items) > 0;
            if !damageable && (a.max_stack_size(&g.items) < 2 || a != b) {
                ItemStack::EMPTY
            } else {
                let mut out = a.copy_with_count(if damageable { 1 } else { 2 });
                if damageable {
                    let left = (a.max_damage(&g.items) - damage_of(&a))
                        + (b.max_damage(&g.items) - damage_of(&b))
                        + max * 5 / 100;
                    out.set(Comp::MaxDamage(max));
                    out.set(Comp::Damage((max - left).max(0)));
                }
                // Curses of both stay.
                let mut all = ench_of(&a);
                for (k, l) in ench_of(&b) {
                    if !all.iter().any(|(x, _)| *x == k) {
                        all.push((k, l));
                    }
                }
                if out.item == e.enchanted_book {
                    out.set(Comp::StoredEnchantments(all));
                } else if !all.is_empty() {
                    out.set(Comp::Enchantments(all));
                }
                strip(out)
            }
        };
        let xp: i32 = [&a, &b]
            .iter()
            .flat_map(|s| ench_of(s))
            .filter_map(|(k, l)| e.def(&k).filter(|d| !d.curse).map(|d| d.min_cost(l)))
            .sum();
        if let Some(m) = self.players[i].open_menu.as_mut() {
            m.boxed[2] = result.without_defaults(&g.items);
            m.station.grind_xp = xp;
            m.station.pickup_ok = true;
        }
    }
}
