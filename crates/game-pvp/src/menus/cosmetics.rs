use super::*;
use mc_text::minimessage::Placeholder;
use meteus_hub::CosmeticClickOutcome;
use platform_db::profiles::PlayerProfile;
use platform_ui::cosmetics::{
    CosmeticCatalog, CosmeticCategoryMenu, CosmeticMenuPage, MenuNavAction, SLOT_CLOSE, SLOT_COINS,
    format_coins,
};
use std::sync::OnceLock;

/// Catalog loaded once from `content/cosmetics.json` (same lookup order as the language bundle).
fn catalog() -> &'static CosmeticCatalog {
    static CATALOG: OnceLock<CosmeticCatalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        let root = std::env::var("METEUS_CONTENT")
            .ok()
            .map(std::path::PathBuf::from)
            .filter(|dir| dir.join("cosmetics.json").is_file())
            .or_else(|| {
                let direct = std::path::PathBuf::from("content");
                direct.join("cosmetics.json").is_file().then_some(direct)
            })
            .unwrap_or_else(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content"));
        CosmeticCatalog::load_file(&root.join("cosmetics.json")).expect("load cosmetics.json")
    })
}

fn component_icon(inst: &Instance, material: &str, title: &Component, lore: &[Component]) -> ItemStack {
    let items = inst.item_table();
    let key = if material.contains(':') {
        material.to_owned()
    } else {
        format!("minecraft:{}", material.to_ascii_lowercase())
    };
    let id = items
        .get(&key)
        .or_else(|| items.get("minecraft:paper"))
        .expect("paper");
    let mut stack = ItemStack::new(id, 1).with(Comp::CustomName(title.clone().italic(false)));
    if !lore.is_empty() {
        stack.set(Comp::Lore(
            lore.iter().map(|line| line.clone().italic(false)).collect(),
        ));
    }
    stack
}

pub(super) fn render(panel: &mut Panel<'_>, h: &HubService, p: Uuid, page: &Page) {
    let Page::Cosmetics {
        category,
        page: requested,
    } = page
    else {
        return;
    };
    let catalog = catalog();
    let levels = h.game_levels(p);
    let now = meteus_hub::runtime::now_ms();
    let profile = h.profile(p).cloned().unwrap_or_else(|| PlayerProfile::new(p, ""));
    let Some(category) = *category else {
        let menu = CosmeticCategoryMenu::build(catalog, &profile, &levels, now, panel.messages);
        panel.custom_title = Some(menu.title);
        for entry in &menu.entries {
            panel.set(
                entry.slot,
                component_icon(panel.inst, &entry.icon_material, &entry.title, &entry.lore),
            );
            panel.click(
                entry.slot,
                Action::Open(Page::Cosmetics {
                    category: Some(entry.category),
                    page: 0,
                }),
            );
        }
        panel.set(
            menu.close_slot,
            component_icon(panel.inst, "barrier", &menu.close_title, &[]),
        );
        panel.click(menu.close_slot, Action::Close);
        return;
    };

    let menu = CosmeticMenuPage::build(
        catalog,
        category,
        &profile,
        &levels,
        now,
        *requested,
        panel.messages,
    );
    panel.custom_title = Some(menu.title);
    for entry in &menu.entries {
        let mut item = component_icon(panel.inst, &entry.icon_material, &entry.title, &entry.lore);
        if entry.glint {
            item.set(Comp::GlintOverride(true));
        }
        panel.set(entry.slot, item);
        panel.click(entry.slot, Action::Cosmetic(entry.cosmetic_id.clone()));
    }
    for (slot, nav) in &menu.nav_buttons {
        match nav {
            MenuNavAction::PrevPage(page) => panel.link(
                *slot,
                "arrow",
                "control.previous",
                Page::Cosmetics {
                    category: Some(category),
                    page: *page,
                },
            ),
            MenuNavAction::NextPage(page) => panel.link(
                *slot,
                "arrow",
                "control.next",
                Page::Cosmetics {
                    category: Some(category),
                    page: *page,
                },
            ),
            MenuNavAction::BackToCategories => {
                let title = panel.messages.get("cosmetic.menu.back", &[]);
                panel.set(*slot, component_icon(panel.inst, "arrow", &title, &[]));
                panel.click(
                    *slot,
                    Action::Open(Page::Cosmetics {
                        category: None,
                        page: 0,
                    }),
                );
            }
        }
    }
    let coins = panel.messages.get(
        "cosmetic.menu.coins",
        &[("coins", Placeholder::Text(format_coins(profile.coins)))],
    );
    panel.set(SLOT_COINS, component_icon(panel.inst, "gold_nugget", &coins, &[]));
    let close = panel.messages.get("cosmetic.menu.close", &[]);
    panel.set(SLOT_CLOSE, component_icon(panel.inst, "barrier", &close, &[]));
    panel.click(SLOT_CLOSE, Action::Close);
}

pub(super) fn click(inst: &mut Instance, p: Uuid, page: Page, cosmetic_id: &str) {
    let Page::Cosmetics {
        category: Some(category),
        page: requested,
    } = page
    else {
        return;
    };
    let ctx = context(inst);
    let outcome = {
        let mut h = ctx.hub.lock();
        let levels = h.game_levels(p);
        h.click_cosmetic(p, catalog(), cosmetic_id, &levels, meteus_hub::runtime::now_ms())
    };
    meteus_hub::cosmetics::refresh_player(inst, p);
    let messages = &ctx.messages;
    let reopen = |inst: &mut Instance| {
        open(
            inst,
            p,
            Page::Cosmetics {
                category: Some(category),
                page: requested,
            },
        );
    };
    match outcome {
        CosmeticClickOutcome::Unequipped { name } => {
            inst.sound_to(p, "minecraft:ui.button.click", 0.7, 1.0);
            inst.send_message(
                p,
                &messages.get("cosmetic.unequipped", &[("name", Placeholder::Text(name))]),
            );
            reopen(inst);
        }
        CosmeticClickOutcome::Equipped { name } => {
            inst.sound_to(p, "minecraft:ui.button.click", 0.7, 1.0);
            inst.send_message(
                p,
                &messages.get("cosmetic.equipped", &[("name", Placeholder::Text(name))]),
            );
            reopen(inst);
        }
        CosmeticClickOutcome::Bought { name, price } => {
            inst.sound_to(p, "minecraft:entity.player.levelup", 0.9, 1.5);
            inst.send_message(
                p,
                &messages.get(
                    "cosmetic.bought",
                    &[
                        ("name", Placeholder::Text(name)),
                        ("price", Placeholder::Text(price.to_string())),
                    ],
                ),
            );
            reopen(inst);
        }
        // `Cosmetics.choose` refreshes the menu without a message when the purchase was already
        // recorded (ALREADY_OWNED).
        CosmeticClickOutcome::AlreadyOwned => reopen(inst),
        CosmeticClickOutcome::NeedLevel { level } => {
            inst.sound_to(p, "minecraft:entity.villager.no", 0.8, 1.0);
            inst.send_message(
                p,
                &messages.get(
                    "cosmetic.need-level",
                    &[("level", Placeholder::Text(level.to_string()))],
                ),
            );
        }
        CosmeticClickOutcome::NeedRank { rank } => {
            inst.sound_to(p, "minecraft:entity.villager.no", 0.8, 1.0);
            inst.send_message(
                p,
                &messages.get(
                    "cosmetic.need-rank",
                    &[("rank", Placeholder::Component(messages.parse(rank.prefix(), &[])))],
                ),
            );
        }
        CosmeticClickOutcome::NotEnoughCoins { price } => {
            inst.sound_to(p, "minecraft:entity.villager.no", 0.8, 1.0);
            inst.send_message(
                p,
                &messages.get(
                    "cosmetic.no-coins",
                    &[("price", Placeholder::Text(price.to_string()))],
                ),
            );
        }
        CosmeticClickOutcome::StorageUnavailable => {
            inst.send_message(p, &messages.get("common.storage-unavailable", &[]));
        }
    }
}
