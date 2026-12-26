//! BedWars Item Shop: categories, Quick Buy, currency deduction, permanent armor,
//! downgradable pickaxe/axe tools, team-colored blocks, and automatic Sharpness/Protection sync.

use crate::content::{BuyItemDef, Currency, ShopContentDef, TeamColor};
use crate::lang::{lang, legacy};
use crate::state::{BedWarsGame, MenuKind, quick_buy_index_to_slot, quick_buy_slot_to_index};
use crate::{sounds, tell};
use mc_data::items::ItemId;
use mc_proto::packets::inventory::ClickType;
use mc_text::Component;
use meteus_hub::runtime::SharedHub;
use meteus_sim::instance::Instance;
use meteus_sim::item::{Comp, CompKind, ItemStack};
use meteus_sim::menu::OFFHAND;
use uuid::Uuid;

/// Left, right and shift clicks buy; double clicks, drags and number keys do not.
pub(crate) fn is_buy_click(click: ClickType) -> bool {
    matches!(click, ClickType::Pickup | ClickType::QuickMove)
}

pub fn open_shop_menu(inst: &mut Instance, player: Uuid, category_idx: Option<usize>) {
    let Some(slots) = shop_slots(inst, player, category_idx) else {
        return;
    };
    let (kind, title) = match category_idx {
        None => (
            MenuKind::ShopMain,
            lang().get("shop-items-messages.inventory-name", &[]),
        ),
        Some(ci) => {
            let id = inst
                .resource::<BedWarsGame>()
                .and_then(|g| Some(g.shop.categories.get(ci)?.id.clone()))
                .unwrap_or_default();
            let key = format!("shop-items-messages.{id}.inventory-name");
            (MenuKind::ShopCategory(ci), lang().get(&key, &[]))
        }
    };
    crate::open_game_menu(inst, player, kind, title, slots);
}

/// Shows new tiers and what is still affordable after a purchase, without reopening the menu.
fn refresh_shop(inst: &mut Instance, player: Uuid, category_idx: Option<usize>) {
    let (Some(slots), Some(id)) = (shop_slots(inst, player, category_idx), inst.menu_id(player)) else {
        return;
    };
    for (slot, item) in slots.into_iter().enumerate() {
        inst.update_display_item(player, id, slot, item);
    }
}

/// The key of a player's quick buy layout among their stored settings.
const QUICK_BUY_SETTING: &str = "bedwars_quick_buy";

/// The stored quick buy layout, if the player ever changed it.
pub(crate) fn saved_quick_buy(inst: &Instance, player: Uuid) -> Option<serde_json::Value> {
    let hub = inst.service::<SharedHub>()?;
    let hub = hub.lock();
    let settings = &hub.profile(player)?.settings;
    settings.extra.get(QUICK_BUY_SETTING).cloned()
}

/// A stored layout: one shop path or null per slot. Items the shop no longer sells leave a gap.
pub(crate) fn read_quick_buy(
    saved: &serde_json::Value,
    shop: &crate::content::ShopConfig,
) -> [Option<String>; 21] {
    std::array::from_fn(|i| {
        let path = saved.get(i)?.as_str()?;
        find_content_by_path(&shop.categories, path).map(|c| c.path.clone())
    })
}

/// Changes the quick buy page of a player and stores it with their settings.
fn edit_quick_buy(inst: &mut Instance, player: Uuid, edit: impl FnOnce(&mut [Option<String>; 21])) {
    let Some(ps) = inst
        .resource_mut::<BedWarsGame>()
        .and_then(|g| g.players.get_mut(&player))
    else {
        return;
    };
    edit(&mut ps.quick_buy);
    let stored = serde_json::json!(ps.quick_buy);
    if let Some(hub) = inst.service::<SharedHub>() {
        let mut hub = hub.lock();
        if let Some(profile) = hub.profile_mut(player) {
            profile.settings.extra.insert(QUICK_BUY_SETTING.into(), stored);
            hub.persist_settings(player);
        }
    }
}

/// Asks for the quick buy slot of a shop entry.
fn open_add_menu(inst: &mut Instance, player: Uuid, path: String) {
    let Some(mut slots) = shop_slots(inst, player, None) else {
        return;
    };
    slots[..9].fill(ItemStack::EMPTY);
    if let Some(ps) = inst
        .resource_mut::<BedWarsGame>()
        .and_then(|g| g.players.get_mut(&player))
    {
        ps.adding = Some(path);
    }
    let title = lang().get("shop-items-messages.quick-buy-add-inventory-name", &[]);
    crate::open_game_menu(inst, player, MenuKind::QuickBuyAdd, title, slots);
}

/// A click while a quick buy slot is chosen: the entry moves there and its old slot is freed.
pub(crate) fn handle_add_click(inst: &mut Instance, player: Uuid, slot: usize) {
    let Some(at) = quick_buy_slot_to_index(slot) else {
        return;
    };
    let path = inst
        .resource_mut::<BedWarsGame>()
        .and_then(|g| g.players.get_mut(&player)?.adding.take());
    if let Some(path) = path {
        edit_quick_buy(inst, player, |page| {
            for old in page.iter_mut().filter(|p| p.as_ref() == Some(&path)) {
                *old = None;
            }
            page[at] = Some(path);
        });
        meteus_hub::sound::click(inst, player);
    }
    open_shop_menu(inst, player, None);
}

fn shop_slots(inst: &Instance, player: Uuid, category_idx: Option<usize>) -> Option<Vec<ItemStack>> {
    let g = inst.resource::<BedWarsGame>()?;
    let ps = g.players.get(&player)?;
    let color = g.teams[*g.team_of.get(&player)?].def.color;
    let named = |item: &str, name: Component| {
        inst.item_table().get(item).map_or(ItemStack::EMPTY, |id| {
            let mut s = ItemStack::new(id, 1);
            s.set(Comp::ItemName(name));
            s
        })
    };
    let mut slots = vec![ItemStack::EMPTY; 54];
    slots[0] = named(
        "minecraft:nether_star",
        lang().get("shop-items-messages.quick-buy-item-name", &[]),
    );
    for cat in g.shop.categories.iter().filter(|c| c.slot < 9) {
        let key = format!("shop-items-messages.{}.category-item-name", cat.id);
        slots[cat.slot] = named(&cat.icon, lang().get(&key, &[]));
    }
    match category_idx {
        None => {
            for (idx, path) in ps.quick_buy.iter().enumerate() {
                let content = path
                    .as_deref()
                    .and_then(|p| find_content_by_path(&g.shop.categories, p));
                slots[quick_buy_index_to_slot(idx)] = match content {
                    Some(c) => display_item(inst, player, c, ps, color, "shop-lore-quick-remove"),
                    None => named(
                        "minecraft:yellow_stained_glass_pane",
                        lang().get("shop-items-messages.quick-buy-empty-item-name", &[]),
                    ),
                };
            }
        }
        Some(ci) => {
            for content in g.shop.categories.get(ci)?.items.iter().filter(|c| c.slot < 54) {
                slots[content.slot] = display_item(inst, player, content, ps, color, "shop-lore-quick-add");
            }
        }
    }
    Some(slots)
}

/// The Korean name of a shop entry; tiered tools name their tier.
fn content_name(content: &ShopContentDef, tier: usize) -> String {
    let category = content.path.split('.').next().unwrap_or("");
    let roman = ["I", "II", "III", "IV"].get(tier).copied().unwrap_or("");
    lang().shop_item(category, &content.id, roman)
}

pub(crate) fn currency_name(c: Currency) -> String {
    let id = c
        .item_id()
        .trim_start_matches("minecraft:")
        .trim_end_matches("_ingot");
    lang().text(&format!("meaning-{id}-singular"), &[])
}

/// Effects `(id, ticks, amplifier)` of a shop potion, which differ from the vanilla potion's.
pub(crate) fn potion_effects(
    shop: &crate::content::ShopConfig,
    stack: &ItemStack,
) -> Option<Vec<(String, i32, i32)>> {
    let Some(Comp::Potion(key)) = stack.get(CompKind::PotionContents) else {
        return None;
    };
    shop.categories
        .iter()
        .flat_map(|c| &c.items)
        .flat_map(|i| &i.tiers)
        .flat_map(|t| &t.buy_items)
        .find(|b| map_potion_key(&b.potion_effects).as_ref() == Some(key))
        .map(|b| b.potion_effects.clone())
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

/// How many tiers of this content the player owns; `None` for things bought again and again.
fn owned_tiers(content: &ShopContentDef, ps: &crate::state::BwPlayerState) -> Option<usize> {
    let armor = |tier: u8| usize::from(ps.armor_tier >= tier);
    Some(match content.id.as_str() {
        "pickaxe" => ps.pickaxe_tier as usize,
        "axe" => ps.axe_tier as usize,
        "shears" => usize::from(ps.has_shears),
        "chainmail" => armor(1),
        "iron-armor" => armor(2),
        "diamond-armor" => armor(3),
        _ => return None,
    })
}

fn display_item(
    inst: &Instance,
    player: Uuid,
    content: &ShopContentDef,
    ps: &crate::state::BwPlayerState,
    color: TeamColor,
    shift_hint: &str,
) -> ItemStack {
    let owned = owned_tiers(content, ps).unwrap_or(0);
    let index = owned.min(content.tiers.len().saturating_sub(1));
    let Some(tier) = content.tiers.get(index) else {
        return ItemStack::EMPTY;
    };
    let Some(id) = inst.item_table().get(&team_colored_material(&tier.icon, color)) else {
        return ItemStack::EMPTY;
    };
    let currency = currency_name(tier.currency);
    let affordable = inst
        .item_table()
        .get(tier.currency.item_id())
        .is_some_and(|c| count_currency(inst, player, c) >= tier.cost);
    let status = if owned >= content.tiers.len() {
        lang().get("shop-lore-status-tier-maxed", &[])
    } else if affordable {
        lang().get("shop-lore-status-can-buy", &[])
    } else {
        lang().get("shop-lore-status-cant-afford", &[("currency", &currency)])
    };
    let mut st = ItemStack::new(id, tier.icon_count);
    let code = if affordable { "&a" } else { "&c" };
    st.set(Comp::CustomName(
        legacy(&format!("{code}{}", content_name(content, index))).italic(false),
    ));
    let price = legacy(&format!("&7가격: &f{} {currency}", tier.cost));
    let mut lore = item_description(content);
    if !lore.is_empty() {
        lore.push(Component::text(""));
    }
    lore.extend([price, lang().get(shift_hint, &[]), status]);
    st.set(Comp::Lore(lore.into_iter().map(|l| l.italic(false)).collect()));
    st
}

/// What an entry does, from its `-lore` text without the price and status lines.
fn item_description(content: &ShopContentDef) -> Vec<Component> {
    let category = content.path.split('.').next().unwrap_or("");
    crate::lang::description(&format!(
        "shop-items-messages.{category}.content-item-{}-lore",
        content.id
    ))
}

pub fn team_colored_material(mat: &str, color: TeamColor) -> String {
    match mat {
        "minecraft:white_wool" => color.wool_block().to_owned(),
        m if m.ends_with("terracotta") && !m.ends_with("glazed_terracotta") => {
            color.terracotta_block().to_owned()
        }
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

/// Takes the price, or says how much is missing.
pub(crate) fn take_payment(
    inst: &mut Instance,
    player: Uuid,
    currency: Currency,
    item: ItemId,
    cost: i32,
) -> bool {
    let missing = cost - count_currency(inst, player, item);
    if missing > 0 {
        tell(
            inst,
            player,
            "shop-insuff-money",
            &[
                ("currency", &currency_name(currency)),
                ("amount", &missing.to_string()),
            ],
        );
        sounds::play(inst, player, "shop-insufficient-money");
        return false;
    }
    take_currency(inst, player, item, cost)
}

pub fn handle_shop_click(
    inst: &mut Instance,
    player: Uuid,
    slot: usize,
    category_idx: Option<usize>,
    shift: bool,
) {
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
    let Some(path) = path_opt else { return };
    match category_idx {
        // Like on other networks, shift-clicks arrange the quick buy page.
        None if shift => {
            edit_quick_buy(inst, player, |page| {
                if let Some(at) = quick_buy_slot_to_index(slot) {
                    page[at] = None;
                }
            });
            meteus_hub::sound::click(inst, player);
            refresh_shop(inst, player, None);
        }
        Some(_) if shift => open_add_menu(inst, player, path),
        _ => {
            if buy_by_path(inst, player, &path) {
                refresh_shop(inst, player, category_idx);
            }
        }
    }
}

pub fn buy_by_path(inst: &mut Instance, player: Uuid, path: &str) -> bool {
    let Some((content, owned, team_color, sharp, prot)) = inst.resource::<BedWarsGame>().and_then(|g| {
        let content = find_content_by_path(&g.shop.categories, path)?.clone();
        let owned = owned_tiers(&content, g.players.get(&player)?).unwrap_or(0);
        let t = &g.teams[*g.team_of.get(&player)?];
        Some((content, owned, t.def.color, t.sharpness, t.protection))
    }) else {
        return false;
    };
    // Permanent armor, shears and the last tool tier are bought once.
    let Some(tier) = content.tiers.get(owned).cloned() else {
        tell(inst, player, "shop-already-bought", &[]);
        sounds::play(inst, player, "shop-insufficient-money");
        return false;
    };
    let armor_tier_target = match content.id.as_str() {
        "chainmail" => Some(1u8),
        "iron-armor" => Some(2u8),
        "diamond-armor" => Some(3u8),
        _ => None,
    };

    let Some(curr_id) = inst.item_table().get(tier.currency.item_id()) else {
        return false;
    };
    if !take_payment(inst, player, tier.currency, curr_id, tier.cost) {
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
    // What replaces them takes over their slot.
    let mut freed = None;
    let is_sword_upgrade = content.id.ends_with("-sword") && content.id != "wooden-sword";
    if is_sword_upgrade
        && let Some(ws) = inst.item_table().get("minecraft:wooden_sword")
        && let Some(inv) = inst.inventory_mut(player)
    {
        for (i, slot) in inv.items.iter_mut().enumerate() {
            if !slot.is_empty() && slot.item == ws {
                *slot = ItemStack::EMPTY;
                freed = freed.or(Some(i));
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
        freed = freed.or(ids.first().copied());
        if let Some(inv) = inst.inventory_mut(player) {
            for idx in ids {
                inv.items[idx] = ItemStack::EMPTY;
            }
        }
    }

    for bi in &tier.buy_items {
        let mut stack = build_buy_item(inst, bi, team_color, sharp, prot);
        if content.is_permanent || content.is_unbreakable {
            stack.set(Comp::Unbreakable);
        }
        if !bi.potion_effects.is_empty() {
            let secs = bi.potion_effects[0].1 / 20;
            stack.set(Comp::CustomName(
                legacy(&format!("&f{}", content_name(&content, 0))).italic(false),
            ));
            stack.set(Comp::Lore(vec![
                legacy(&format!("&7지속 시간: {secs}초")).italic(false),
            ]));
        }
        // Items of newer versions look like something else on older clients: say what they do.
        if bi.name.is_some() && bi.potion_effects.is_empty() {
            let lines = item_description(&content);
            stack.set(Comp::Lore(lines.into_iter().map(|l| l.italic(false)).collect()));
        }
        let offhand_free = inst
            .inventory(player)
            .is_some_and(|inv| inv.items[OFFHAND].is_empty());
        if bi.auto_equip {
            equip_armor_piece(inst, player, &bi.material, stack);
            sounds::play(inst, player, "shop-auto-equip");
        } else if bi.material == "minecraft:shield" && offhand_free {
            if let Some(inv) = inst.inventory_mut(player) {
                inv.items[OFFHAND] = stack;
            }
        } else if let Some(slot) = freed.take()
            && let Some(inv) = inst.inventory_mut(player)
        {
            inv.items[slot] = stack;
        } else {
            let overflow = inst.give(player, stack);
            if !overflow.is_empty()
                && let Some(pos) = inst.position(player)
            {
                inst.spawn_item(pos, [0.0; 3], overflow, 10);
            }
        }
    }
    tell(
        inst,
        player,
        "shop-new-purchase",
        &[("item", &content_name(&content, owned))],
    );
    sounds::play(inst, player, "shop-bought");
    // `MeteusQuests.onBuy`: the content identifier after the last dot, uppercased.
    crate::report_quest_event(
        inst,
        player,
        &format!("bedwars:buy:{}", content.id.to_ascii_uppercase()),
        1,
    );
    true
}

/// The sharpness upgrade covers swords and axes.
pub(crate) fn takes_sharpness(item: &str) -> bool {
    item.ends_with("_sword") || item.ends_with("_axe")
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
    if takes_sharpness(&mat) && team_sharpness > 0 {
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

/// `onDrop`/`onClose` of the default sword: whoever has no sword left gets the wooden one back.
pub fn ensure_sword(inst: &mut Instance, player: Uuid) {
    let armed = inst.inventory(player).is_none_or(|inv| {
        let table = inst.item_table();
        inv.items
            .iter()
            .any(|s| !s.is_empty() && table.info(s.item).name.ends_with("_sword"))
    });
    let Some(id) = inst.item_table().get("minecraft:wooden_sword").filter(|_| !armed) else {
        return;
    };
    let sharpness = inst
        .resource::<BedWarsGame>()
        .and_then(|g| Some(g.teams[*g.team_of.get(&player)?].sharpness))
        .unwrap_or(0);
    let mut sword = ItemStack::new(id, 1);
    sword.set(Comp::Unbreakable);
    if sharpness > 0 {
        sword.set(Comp::Enchantments(vec![(
            "minecraft:sharpness".into(),
            sharpness.into(),
        )]));
    }
    inst.give(player, sword);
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

    ensure_sword(inst, player);

    // Leather helmet & chestplate + permanent boots/leggings tier
    let mut set_armor = |slot: usize, name: &str| {
        if let Some(id) = inst.item_table().get(name) {
            let mut st = ItemStack::new(id, 1);
            st.set(Comp::Unbreakable);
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
        let mut shears = ItemStack::new(id, 1);
        shears.set(Comp::Unbreakable);
        inst.give(player, shears);
    }
    if pick_tier > 0
        && let Some(pick) = find_content_by_path(&shop.categories, "tools-category.category-content.pickaxe")
        && let Some(tier) = pick.tiers.get((pick_tier as usize).saturating_sub(1))
    {
        for bi in &tier.buy_items {
            let mut tool = build_buy_item(inst, bi, color, sharp, prot);
            tool.set(Comp::Unbreakable);
            inst.give(player, tool);
        }
    }
    if axe_tier > 0
        && let Some(axe) = find_content_by_path(&shop.categories, "tools-category.category-content.axe")
        && let Some(tier) = axe.tiers.get((axe_tier as usize).saturating_sub(1))
    {
        for bi in &tier.buy_items {
            let mut tool = build_buy_item(inst, bi, color, sharp, prot);
            tool.set(Comp::Unbreakable);
            inst.give(player, tool);
        }
    }
    if let Some(id) = inst.item_table().get("minecraft:compass") {
        let mut comp = ItemStack::new(id, 1);
        comp.set(Comp::ItemName(
            lang().get("addons.compass.compass-item.display-name", &[]),
        ));
        if let Some(inv) = inst.inventory_mut(player) {
            inv.items[8] = comp;
        }
    }
}
