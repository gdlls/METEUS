//! BedWars Item Shop: categories, Quick Buy, currency deduction, permanent armor,
//! downgradable pickaxe/axe tools, team-colored blocks, and automatic Sharpness/Protection sync.

use crate::content::{BuyItemDef, ShopContentDef, TeamColor};
use crate::state::{BedWarsGame, MenuKind, quick_buy_index_to_slot, quick_buy_slot_to_index};
use mc_data::items::ItemId;
use mc_text::Component;
use meteus_sim::instance::Instance;
use meteus_sim::item::{Comp, ItemStack};
use uuid::Uuid;

pub fn open_shop_menu(inst: &mut Instance, player: Uuid, category_idx: Option<usize>) {
    let Some(g) = inst.resource::<BedWarsGame>() else {
        return;
    };
    let Some(ps) = g.players.get(&player) else { return };
    let ti = g.team_of.get(&player).copied().unwrap_or(0);
    let team_color = g.teams.get(ti).map_or(TeamColor::Red, |t| t.def.color);
    let mut slots = vec![ItemStack::EMPTY; 54];

    if let Some(id) = inst.item_table().get("minecraft:nether_star") {
        let mut s = ItemStack::new(id, 1);
        s.set(Comp::ItemName(Component::text("빠른 구매")));
        slots[0] = s;
    }
    for cat in &g.shop.categories {
        if cat.slot < 9
            && let Some(id) = inst.item_table().get(&cat.icon)
        {
            let mut s = ItemStack::new(id, 1);
            s.set(Comp::ItemName(Component::text(cat.id.clone())));
            slots[cat.slot] = s;
        }
    }

    match category_idx {
        None => {
            for (idx, path_opt) in ps.quick_buy.iter().enumerate() {
                let slot = quick_buy_index_to_slot(idx);
                if let Some(path) = path_opt
                    && let Some(content) = find_content_by_path(&g.shop.categories, path)
                    && let Some(tier) = next_tier_for(content, ps)
                {
                    slots[slot] = display_item(inst, content, tier, team_color);
                } else if let Some(id) = inst.item_table().get("minecraft:yellow_stained_glass_pane") {
                    let mut s = ItemStack::new(id, 1);
                    s.set(Comp::ItemName(Component::text("빈 슬롯")));
                    slots[slot] = s;
                }
            }
        }
        Some(ci) => {
            if let Some(cat) = g.shop.categories.get(ci) {
                for content in &cat.items {
                    if content.slot < 54
                        && let Some(tier) = next_tier_for(content, ps)
                    {
                        slots[content.slot] = display_item(inst, content, tier, team_color);
                    }
                }
            }
        }
    }
    if inst
        .open_display_menu(player, 6, Component::text("상점"), slots)
        .is_some()
        && let Some(g) = inst.resource_mut::<BedWarsGame>()
        && let Some(ps) = g.players.get_mut(&player)
    {
        ps.active_menu = Some(match category_idx {
            None => MenuKind::ShopMain,
            Some(ci) => MenuKind::ShopCategory(ci),
        });
    }
}

fn find_content_by_path<'a>(
    cats: &'a [crate::content::ShopCategoryDef],
    path: &str,
) -> Option<&'a ShopContentDef> {
    for c in cats {
        for item in &c.items {
            if item.path == path {
                return Some(item);
            }
        }
    }
    None
}

fn next_tier_for<'a>(
    content: &'a ShopContentDef,
    ps: &crate::state::BwPlayerState,
) -> Option<&'a crate::content::ShopTierDef> {
    if content.id == "pickaxe" {
        let idx = (ps.pickaxe_tier as usize).min(content.tiers.len().saturating_sub(1));
        content.tiers.get(idx)
    } else if content.id == "axe" {
        let idx = (ps.axe_tier as usize).min(content.tiers.len().saturating_sub(1));
        content.tiers.get(idx)
    } else {
        content.tiers.first()
    }
}

fn display_item(
    inst: &Instance,
    content: &ShopContentDef,
    tier: &crate::content::ShopTierDef,
    color: TeamColor,
) -> ItemStack {
    let icon = team_colored_material(&tier.icon, color);
    let Some(id) = inst.item_table().get(&icon) else {
        return ItemStack::EMPTY;
    };
    let mut st = ItemStack::new(id, tier.icon_count);
    let name = format!("{} ({:?} {})", content.id, tier.currency, tier.cost);
    st.set(Comp::ItemName(Component::text(name)));
    st
}

pub fn team_colored_material(mat: &str, color: TeamColor) -> String {
    match mat {
        "minecraft:white_wool" => color.wool_block().to_owned(),
        "minecraft:terracotta" | "minecraft:white_terracotta" => color.terracotta_block().to_owned(),
        "minecraft:glass" | "minecraft:white_stained_glass" => color.glass_block().to_owned(),
        other => other.to_owned(),
    }
}

pub fn count_currency(inst: &Instance, player: Uuid, item_id: ItemId) -> i32 {
    inst.inventory(player).map_or(0, |inv| {
        inv.items
            .iter()
            .filter(|s| !s.is_empty() && s.item == item_id)
            .map(|s| s.count)
            .sum()
    })
}

pub fn take_currency(inst: &mut Instance, player: Uuid, item_id: ItemId, amount: i32) -> bool {
    if amount <= 0 {
        return true;
    }
    if count_currency(inst, player, item_id) < amount {
        return false;
    }
    let Some(inv) = inst.inventory_mut(player) else {
        return false;
    };
    let mut rem = amount;
    for slot in &mut inv.items {
        if slot.is_empty() || slot.item != item_id {
            continue;
        }
        if slot.count <= rem {
            rem -= slot.count;
            *slot = ItemStack::EMPTY;
        } else {
            slot.count -= rem;
            rem = 0;
        }
        if rem == 0 {
            break;
        }
    }
    rem == 0
}

pub fn handle_shop_click(inst: &mut Instance, player: Uuid, slot: usize, category_idx: Option<usize>) {
    if slot == 0 {
        open_shop_menu(inst, player, None);
        return;
    }
    if slot < 9 {
        let found = inst
            .resource::<BedWarsGame>()
            .and_then(|g| g.shop.categories.iter().position(|c| c.slot == slot));
        if let Some(ci) = found {
            open_shop_menu(inst, player, Some(ci));
        }
        return;
    }
    let path_opt = inst.resource::<BedWarsGame>().and_then(|g| match category_idx {
        None => {
            let qi = quick_buy_slot_to_index(slot)?;
            g.players.get(&player)?.quick_buy[qi].clone()
        }
        Some(ci) => g
            .shop
            .categories
            .get(ci)?
            .items
            .iter()
            .find(|c| c.slot == slot)
            .map(|c| c.path.clone()),
    });
    if let Some(path) = path_opt {
        buy_by_path(inst, player, &path);
    }
}

pub fn buy_by_path(inst: &mut Instance, player: Uuid, path: &str) -> bool {
    let Some((content, tier, team_color, sharp, prot)) = inst.resource::<BedWarsGame>().and_then(|g| {
        let content = find_content_by_path(&g.shop.categories, path)?.clone();
        let ps = g.players.get(&player)?;
        let tier = next_tier_for(&content, ps)?.clone();
        let ti = g.team_of.get(&player).copied().unwrap_or(0);
        let t = &g.teams[ti];
        Some((content, tier, t.def.color, t.sharpness, t.protection))
    }) else {
        return false;
    };

    // Permanent armor, shears, and maxed tiered tools never re-buy infinitely.
    if content.id == "pickaxe"
        && inst
            .resource::<BedWarsGame>()
            .and_then(|g| g.players.get(&player))
            .is_some_and(|p| p.pickaxe_tier as usize >= content.tiers.len())
    {
        inst.send_message(player, &Component::text("이미 최고 단계 곡괭이를 보유 중입니다!"));
        return false;
    }
    if content.id == "axe"
        && inst
            .resource::<BedWarsGame>()
            .and_then(|g| g.players.get(&player))
            .is_some_and(|p| p.axe_tier as usize >= content.tiers.len())
    {
        inst.send_message(player, &Component::text("이미 최고 단계 도끼를 보유 중입니다!"));
        return false;
    }
    if content.id == "shears"
        && inst
            .resource::<BedWarsGame>()
            .and_then(|g| g.players.get(&player))
            .is_some_and(|p| p.has_shears)
    {
        return false;
    }
    let armor_tier_target = match content.id.as_str() {
        "chainmail" => Some(1u8),
        "iron-armor" => Some(2u8),
        "diamond-armor" => Some(3u8),
        _ => None,
    };
    if let Some(target_tier) = armor_tier_target
        && inst
            .resource::<BedWarsGame>()
            .and_then(|g| g.players.get(&player))
            .is_some_and(|p| p.armor_tier >= target_tier)
    {
        return false;
    }

    let Some(curr_id) = inst.item_table().get(tier.currency.item_id()) else {
        return false;
    };
    if !take_currency(inst, player, curr_id, tier.cost) {
        inst.send_message(player, &Component::text("자원이 부족합니다!"));
        return false;
    }

    if let Some(g) = inst.resource_mut::<BedWarsGame>()
        && let Some(ps) = g.players.get_mut(&player)
    {
        if let Some(t) = armor_tier_target {
            ps.armor_tier = t;
        }
        if content.id == "shears" {
            ps.has_shears = true;
        }
        if content.id == "pickaxe" {
            ps.pickaxe_tier = (ps.pickaxe_tier + 1).min(content.tiers.len() as u8);
        }
        if content.id == "axe" {
            ps.axe_tier = (ps.axe_tier + 1).min(content.tiers.len() as u8);
        }
    }

    // Remove starter wooden sword when buying an upgraded sword; remove lower pickaxe/axe tier.
    let is_sword_upgrade = content.id.ends_with("-sword") && content.id != "wooden-sword";
    if is_sword_upgrade
        && let Some(ws) = inst.item_table().get("minecraft:wooden_sword")
        && let Some(inv) = inst.inventory_mut(player)
    {
        for slot in &mut inv.items {
            if !slot.is_empty() && slot.item == ws {
                *slot = ItemStack::EMPTY;
            }
        }
    }
    if content.id == "pickaxe" || content.id == "axe" {
        let suffix = if content.id == "pickaxe" {
            "_pickaxe"
        } else {
            "_axe"
        };
        let ids: Vec<_> = (0..41)
            .filter_map(|idx| {
                let s = &inst.inventory(player)?.items[idx];
                if !s.is_empty() && inst.item_table().info(s.item).name.ends_with(suffix) {
                    Some(idx)
                } else {
                    None
                }
            })
            .collect();
        if let Some(inv) = inst.inventory_mut(player) {
            for idx in ids {
                inv.items[idx] = ItemStack::EMPTY;
            }
        }
    }

    for bi in &tier.buy_items {
        let stack = build_buy_item(inst, bi, team_color, sharp, prot);
        if bi.auto_equip {
            equip_armor_piece(inst, player, &bi.material, stack);
        } else {
            let overflow = inst.give(player, stack);
            if !overflow.is_empty()
                && let Some(pos) = inst.position(player)
            {
                inst.spawn_item(pos, [0.0; 3], overflow, 10);
            }
        }
    }
    // `MeteusQuests.onBuy`: the content identifier after the last dot, uppercased.
    crate::report_quest_event(
        inst,
        player,
        &format!("bedwars:buy:{}", content.id.to_ascii_uppercase()),
        1,
    );
    true
}

fn build_buy_item(
    inst: &Instance,
    bi: &BuyItemDef,
    color: TeamColor,
    team_sharpness: u8,
    team_prot: u8,
) -> ItemStack {
    let mat = team_colored_material(&bi.material, color);
    let Some(id) = inst.item_table().get(&mat) else {
        return ItemStack::EMPTY;
    };
    let mut st = ItemStack::new(id, bi.count);
    let mut enchants = bi.enchants.clone();
    if mat.ends_with("_sword") && team_sharpness > 0 {
        enchants.push(("minecraft:sharpness".into(), team_sharpness as i32));
    }
    if bi.auto_equip && team_prot > 0 {
        enchants.push(("minecraft:protection".into(), team_prot as i32));
    }
    if !enchants.is_empty() {
        st.set(Comp::Enchantments(enchants));
    }
    if let Some(n) = &bi.name {
        st.set(Comp::ItemName(Component::text(n.clone())));
    }
    if mat.contains("leather_") {
        st.set(Comp::DyedColor(color.rgb()));
    }
    if let Some(potion_key) = map_potion_key(&bi.potion_effects) {
        st.set(Comp::Potion(potion_key));
    }
    st
}

fn map_potion_key(effects: &[(String, i32, i32)]) -> Option<String> {
    if effects.is_empty() {
        return None;
    }
    let has_res = effects.iter().any(|(n, _, _)| n == "minecraft:resistance");
    let has_slow = effects.iter().any(|(n, _, _)| n == "minecraft:slowness");
    if has_res && has_slow {
        return Some("minecraft:turtle_master".into());
    }
    let (name, _dur, amp) = &effects[0];
    let mapped = match name.as_str() {
        "minecraft:speed" => {
            if *amp >= 2 {
                "minecraft:strong_swiftness"
            } else {
                "minecraft:swiftness"
            }
        }
        "minecraft:jump_boost" => {
            if *amp >= 2 {
                "minecraft:strong_leaping"
            } else {
                "minecraft:leaping"
            }
        }
        "minecraft:invisibility" => "minecraft:invisibility",
        "minecraft:slow_falling" => "minecraft:slow_falling",
        other => other,
    };
    Some(mapped.to_owned())
}

fn equip_armor_piece(inst: &mut Instance, player: Uuid, mat: &str, stack: ItemStack) {
    let slot_idx = if mat.ends_with("_boots") {
        36
    } else if mat.ends_with("_leggings") {
        37
    } else if mat.ends_with("_chestplate") {
        38
    } else if mat.ends_with("_helmet") {
        39
    } else {
        let _ = inst.give(player, stack);
        return;
    };
    if let Some(inv) = inst.inventory_mut(player) {
        inv.items[slot_idx] = stack;
    }
}

/// Gives starting / respawn kit with permanent armor, downgraded tools, and active team enchants.
pub fn give_spawn_kit(inst: &mut Instance, player: Uuid) {
    let Some((color, armor_tier, pick_tier, axe_tier, has_shears, sharp, prot, shop)) =
        inst.resource::<BedWarsGame>().and_then(|g| {
            let ti = g.team_of.get(&player).copied()?;
            let t = &g.teams[ti];
            let ps = g.players.get(&player)?;
            Some((
                t.def.color,
                ps.armor_tier,
                ps.pickaxe_tier,
                ps.axe_tier,
                ps.has_shears,
                t.sharpness,
                t.protection,
                g.shop.clone(),
            ))
        })
    else {
        return;
    };
    if let Some(inv) = inst.inventory_mut(player) {
        inv.items.fill(ItemStack::EMPTY);
    }

    // Wooden sword (+ team sharpness)
    if let Some(id) = inst.item_table().get("minecraft:wooden_sword") {
        let mut sword = ItemStack::new(id, 1);
        if sharp > 0 {
            sword.set(Comp::Enchantments(vec![(
                "minecraft:sharpness".into(),
                sharp as i32,
            )]));
        }
        inst.give(player, sword);
    }

    // Leather helmet & chestplate + permanent boots/leggings tier
    let mut set_armor = |slot: usize, name: &str| {
        if let Some(id) = inst.item_table().get(name) {
            let mut st = ItemStack::new(id, 1);
            if name.contains("leather_") {
                st.set(Comp::DyedColor(color.rgb()));
            }
            if prot > 0 {
                st.set(Comp::Enchantments(vec![(
                    "minecraft:protection".into(),
                    prot as i32,
                )]));
            }
            if let Some(inv) = inst.inventory_mut(player) {
                inv.items[slot] = st;
            }
        }
    };
    set_armor(39, "minecraft:leather_helmet");
    set_armor(38, "minecraft:leather_chestplate");
    match armor_tier {
        1 => {
            set_armor(37, "minecraft:chainmail_leggings");
            set_armor(36, "minecraft:chainmail_boots");
        }
        2 => {
            set_armor(37, "minecraft:iron_leggings");
            set_armor(36, "minecraft:iron_boots");
        }
        3 => {
            set_armor(37, "minecraft:diamond_leggings");
            set_armor(36, "minecraft:diamond_boots");
        }
        _ => {
            set_armor(37, "minecraft:leather_leggings");
            set_armor(36, "minecraft:leather_boots");
        }
    }

    if has_shears && let Some(id) = inst.item_table().get("minecraft:shears") {
        inst.give(player, ItemStack::new(id, 1));
    }
    if pick_tier > 0
        && let Some(pick) = find_content_by_path(&shop.categories, "tools-category.category-content.pickaxe")
        && let Some(tier) = pick.tiers.get((pick_tier as usize).saturating_sub(1))
    {
        for bi in &tier.buy_items {
            inst.give(player, build_buy_item(inst, bi, color, sharp, prot));
        }
    }
    if axe_tier > 0
        && let Some(axe) = find_content_by_path(&shop.categories, "tools-category.category-content.axe")
        && let Some(tier) = axe.tiers.get((axe_tier as usize).saturating_sub(1))
    {
        for bi in &tier.buy_items {
            inst.give(player, build_buy_item(inst, bi, color, sharp, prot));
        }
    }
    if let Some(id) = inst.item_table().get("minecraft:compass") {
        let mut comp = ItemStack::new(id, 1);
        comp.set(Comp::ItemName(Component::text("추적 및 소통")));
        if let Some(inv) = inst.inventory_mut(player) {
            inv.items[8] = comp;
        }
    }
}
