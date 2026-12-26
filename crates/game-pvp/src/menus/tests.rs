//! Regression tests for the `/cosmetics` entry point and the cosmetic menu click flow.
use super::*;
use crate::setup_lobby;
use crate::test_support::{attach_with_rx, decode_packets, drain_packets, spawn_instance};
use mc_proto::packets::play::{Sound, SystemChat};
use meteus_runtime::Runnable;
use meteus_sim::hooks::InventoryClick;
use meteus_sim::item::CompKind;
use platform_db::economy::{CoinChange, LedgerOutcome};
use platform_db::ranks::Rank;
use platform_ui::cosmetics::{
    CATEGORY_SLOTS, CosmeticCatalog, PAGE_SLOTS, SLOT_BACK_CATEGORIES, SLOT_CLOSE, SLOT_COINS,
};

fn catalog() -> CosmeticCatalog {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content/cosmetics.json");
    CosmeticCatalog::load_file(&path).expect("load content/cosmetics.json")
}

fn entry_slot(category: CosmeticCategory, id: &str) -> usize {
    let catalog = catalog();
    let list = catalog.of(category);
    let idx = list
        .iter()
        .position(|c| c.id == id)
        .unwrap_or_else(|| panic!("`{id}` is listed under {}", category.key()));
    assert!(idx < PAGE_SLOTS.len(), "test cosmetic must sit on page 0");
    PAGE_SLOTS[idx]
}

fn click_slot(inst: &mut Instance, player: Uuid, slot: usize) -> bool {
    let container = inst.menu_id(player).expect("menu open");
    let mut ev = InventoryClick {
        player,
        container,
        slot: slot as i16,
        button: 0,
        click: ClickType::Pickup,
        cancelled: false,
    };
    inst.fire(&mut ev);
    ev.cancelled
}

fn chat_text(pkts: &[(mc_proto::ids::PacketKind, Vec<u8>)]) -> String {
    decode_packets::<SystemChat>(pkts)
        .iter()
        .map(|c| mc_text::tag_to_json(&c.content))
        .collect::<Vec<_>>()
        .join("\n")
}

fn sound_events(pkts: &[(mc_proto::ids::PacketKind, Vec<u8>)]) -> Vec<(f32, f32)> {
    decode_packets::<Sound>(pkts)
        .iter()
        .map(|s| (s.volume, s.pitch))
        .collect()
}

fn has_sound(events: &[(f32, f32)], volume: f32, pitch: f32) -> bool {
    events
        .iter()
        .any(|&(v, p)| (v - volume).abs() < 1e-4 && (p - pitch).abs() < 1e-4)
}

fn profile_of(inst: &Instance, player: Uuid) -> platform_db::profiles::PlayerProfile {
    let ctx = context(inst);
    let h = ctx.hub.lock();
    h.profile(player).expect("profile").clone()
}

#[test]
fn cosmetics_command_buys_equips_and_unequips_from_the_pvp_hub() {
    let mut inst = spawn_instance("pvp_lobby", setup_lobby(), ([0.0; 3], 0.0));
    let (p, mut rx) = attach_with_rx(&mut inst, "CosPvp");
    crate::lobby::accept_rules(&mut inst, p);
    let _ = drain_packets(&mut rx);

    // `/cosmetics` and its aliases open the 4-row category selector (36 slots).
    for command in ["/cosmetics", "치장", "cosmetic"] {
        inst.execute_command(p, command);
        assert!(
            matches!(
                current_page(&inst, p),
                Some(Page::Cosmetics {
                    category: None,
                    page: 0
                })
            ),
            "{command} should open the category selector"
        );
        let items = inst.menu_items(p).expect("menu open");
        assert_eq!(items.len(), 36, "{command}");
        for &slot in &CATEGORY_SLOTS {
            assert!(!items[slot].is_empty(), "category slot {slot} is filled");
        }
        let Some(Comp::CustomName(title)) = items[CATEGORY_SLOTS[0]].get(CompKind::CustomName) else {
            panic!("category entry has a custom name");
        };
        assert!(title.plain().contains("이동 파티클"), "{}", title.plain());
        assert_eq!(inst.item_table().info(items[31].item).name, "minecraft:barrier");
    }

    // Selecting the first category opens the 54-slot page built by the shared 28-slot builder.
    assert!(click_slot(&mut inst, p, CATEGORY_SLOTS[0]));
    inst.tick();
    assert!(matches!(
        current_page(&inst, p),
        Some(Page::Cosmetics {
            category: Some(CosmeticCategory::Trail),
            page: 0
        })
    ));
    let items = inst.menu_items(p).expect("menu open");
    assert_eq!(items.len(), 54);
    assert_eq!(
        inst.item_table().info(items[SLOT_BACK_CATEGORIES].item).name,
        "minecraft:arrow"
    );
    assert_eq!(
        inst.item_table().info(items[SLOT_COINS].item).name,
        "minecraft:gold_nugget"
    );
    assert_eq!(
        inst.item_table().info(items[SLOT_CLOSE].item).name,
        "minecraft:barrier"
    );

    // Fund the player through the same ledger path as gameplay rewards.
    let def = catalog().get("trail_hearts").expect("trail_hearts").clone();
    let price = def.discounted_price(Rank::Default);
    assert_eq!(price, 100);
    let slot = entry_slot(CosmeticCategory::Trail, &def.id);
    let starting = i64::from(price) + 400;
    assert_eq!(
        context(&inst).hub.lock().apply_coin_change(CoinChange {
            uuid: p,
            delta: starting,
            reason: "match".into(),
            reference: "pvp-cosmetics-test".into(),
        }),
        LedgerOutcome::Applied(starting)
    );

    // Buy: coins are spent, ownership is recorded, the cosmetic is equipped, the page refreshes.
    let _ = drain_packets(&mut rx);
    assert!(click_slot(&mut inst, p, slot));
    inst.tick();
    let profile = profile_of(&inst, p);
    assert_eq!(profile.coins, 400);
    assert!(profile.owned_cosmetics.contains(&def.id));
    assert_eq!(
        profile.equipped_cosmetics.get("trail").map(String::as_str),
        Some(def.id.as_str())
    );
    let pkts = drain_packets(&mut rx);
    let chat = chat_text(&pkts);
    assert!(
        chat.contains(&def.name),
        "purchase message names the cosmetic: {chat}"
    );
    assert_eq!(inst.menu_items(p).map(|items| items.len()), Some(54));
    assert!(matches!(
        inst.menu_items(p).unwrap()[slot].get(CompKind::GlintOverride),
        Some(Comp::GlintOverride(true))
    ));
    let events = sound_events(&pkts);
    assert!(
        has_sound(&events, 0.9, 1.5),
        "purchase plays the success sound: {events:?}"
    );

    // Second click unequips the equipped cosmetic without touching coins or ownership.
    let _ = drain_packets(&mut rx);
    assert!(click_slot(&mut inst, p, slot));
    inst.tick();
    let profile = profile_of(&inst, p);
    assert_eq!(profile.coins, 400);
    assert!(profile.owned_cosmetics.contains(&def.id));
    assert!(!profile.equipped_cosmetics.contains_key("trail"));
    let pkts = drain_packets(&mut rx);
    assert!(chat_text(&pkts).contains("해제"));
    assert!(has_sound(&sound_events(&pkts), 0.7, 1.0));

    // Third click equips the owned cosmetic again for free.
    let _ = drain_packets(&mut rx);
    assert!(click_slot(&mut inst, p, slot));
    inst.tick();
    let profile = profile_of(&inst, p);
    assert_eq!(
        profile.coins, 400,
        "equipping an owned cosmetic never charges again"
    );
    assert_eq!(
        profile.equipped_cosmetics.get("trail").map(String::as_str),
        Some(def.id.as_str())
    );
    let pkts = drain_packets(&mut rx);
    assert!(chat_text(&pkts).contains("장착"));
    assert!(has_sound(&sound_events(&pkts), 0.7, 1.0));
}

#[test]
fn cosmetics_click_reports_insufficient_coins_without_charging_in_pvp_hub() {
    let mut inst = spawn_instance("pvp_lobby", setup_lobby(), ([0.0; 3], 0.0));
    let (p, mut rx) = attach_with_rx(&mut inst, "CosPoor");
    crate::lobby::accept_rules(&mut inst, p);
    let _ = drain_packets(&mut rx);
    inst.execute_command(p, "/cosmetics");
    assert!(click_slot(&mut inst, p, CATEGORY_SLOTS[0]));
    inst.tick();

    let def = catalog().get("trail_hearts").expect("trail_hearts").clone();
    let price = def.discounted_price(Rank::Default);
    let slot = entry_slot(CosmeticCategory::Trail, &def.id);
    assert_eq!(
        context(&inst).hub.lock().apply_coin_change(CoinChange {
            uuid: p,
            delta: 50,
            reason: "match".into(),
            reference: "pvp-cosmetics-poor".into(),
        }),
        LedgerOutcome::Applied(50)
    );

    let generation = inst.menu_generation(p);
    let _ = drain_packets(&mut rx);
    assert!(click_slot(&mut inst, p, slot));
    inst.tick();
    let profile = profile_of(&inst, p);
    assert_eq!(profile.coins, 50);
    assert!(!profile.owned_cosmetics.contains(&def.id));
    assert!(!profile.equipped_cosmetics.contains_key("trail"));
    assert_eq!(
        inst.menu_generation(p),
        generation,
        "a failed purchase leaves the page open"
    );
    let pkts = drain_packets(&mut rx);
    let chat = chat_text(&pkts);
    assert!(chat.contains("코인이 부족"), "{chat}");
    assert!(chat.contains(&price.to_string()), "{chat}");
    assert!(has_sound(&sound_events(&pkts), 0.8, 1.0));
}
