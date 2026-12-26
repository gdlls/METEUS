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

// ------------------------------------------------------------------ the plugin's menus

use crate::kits::KitRegistry;
use meteus_sim::hooks::Chat;

/// Every text key the PvP sources name.
fn keys_in_sources() -> Vec<String> {
    let mut keys = Vec::new();
    for source in [
        include_str!("../menus.rs"),
        include_str!("admin.rs"),
        include_str!("commands.rs"),
        include_str!("editor.rs"),
        include_str!("kits.rs"),
        include_str!("matches.rs"),
        include_str!("prompt.rs"),
        include_str!("ranked.rs"),
        include_str!("social.rs"),
        include_str!("../network.rs"),
        include_str!("../lobby.rs"),
    ] {
        let source = source.split("#[cfg(test)]").next().unwrap();
        for text in source.split('"').skip(1).step_by(2) {
            let Some((group, rest)) = text.split_once('.') else {
                continue;
            };
            let word = |s: &str| {
                !s.is_empty()
                    && s.bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            };
            if word(group) && word(rest) {
                keys.push(text.to_owned());
            }
        }
    }
    for (group, names) in [
        ("friends", ["friends", "incoming", "outgoing", "blocks"]),
        ("rules", ["header", "footer", "already", "accepted"]),
    ] {
        for name in names {
            if group == "friends" {
                for part in ["entry", "empty", "page"] {
                    keys.push(format!("friends.{part}-{name}"));
                }
            } else {
                keys.push(format!("{group}.{name}"));
            }
        }
    }
    for kind in ["duel", "battle", "friend", "party", "block"] {
        keys.push(format!("{kind}.ok"));
        keys.push(format!("{kind}.error"));
    }
    keys
}

#[test]
fn every_text_the_menus_name_exists() {
    // Operations of the network's friends and parties look like keys but are none.
    const OPERATIONS: [&str; 10] = [
        "friend.accept",
        "friend.add",
        "friend.cancel",
        "friend.chat",
        "friend.deny",
        "friend.remove",
        "party.join",
        "party.toggle",
        "common.storage-unavailable",
        "cosmetics.json",
    ];
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content/lang");
    let messages = Messages::load_dir(&dir).unwrap();
    let keys = keys_in_sources();
    assert!(keys.len() > 300, "{}", keys.len());
    let missing: Vec<_> = keys
        .iter()
        .filter(|k| !OPERATIONS.contains(&k.as_str()) && !k.starts_with("cosmetic."))
        .filter(|k| !messages.has_in(TEXTS, k))
        .collect();
    assert!(missing.is_empty(), "no text for {missing:?}");
}

fn duo(name: &str) -> (Instance, Uuid, Uuid) {
    let mut inst = spawn_instance("pvp_ffa", crate::setup_ffa(), ([0.5, 65.0, 0.5], 0.0));
    let a = crate::test_support::attach(&mut inst, &format!("{name}A"));
    let b = crate::test_support::attach(&mut inst, &format!("{name}B"));
    (inst, a, b)
}

/// Every line a menu shows: its icons' names and lore.
fn shown(inst: &Instance, p: Uuid) -> Vec<String> {
    let mut out = Vec::new();
    for item in inst.menu_items(p).expect("a menu is open") {
        if let Some(Comp::CustomName(name)) = item.get(CompKind::CustomName) {
            out.push(name.plain());
        }
        if let Some(Comp::Lore(lore)) = item.get(CompKind::Lore) {
            out.extend(lore.iter().map(Component::plain));
        }
    }
    out
}

fn pages(a: Uuid, b: Uuid) -> Vec<Page> {
    let duel = |tab| Page::Duel {
        target: b,
        settings: DuelSettings::from_kit(KitRegistry::new().get("SWORD").unwrap(), 1),
        tab,
    };
    let main = || Box::new(Page::Main);
    let admin = |page| Page::Admin(page);
    let mut all = vec![
        Page::Main,
        Page::Play,
        Page::Ranked,
        Page::RankedOther,
        Page::Stats(a),
        Page::History(a, 0),
        Page::RankStats(a),
        Page::RankStats(b),
        Page::Settings(main()),
        Page::Heads(Request::Duel, main(), 0),
        Page::Anvil(Request::Friend, main()),
        duel(DuelPage::Overview),
        duel(DuelPage::Kits(0)),
        duel(DuelPage::Rules),
        duel(DuelPage::Rounds),
        Page::Kits(0),
        Page::Customize(0),
        Page::Presets,
        Page::Rules,
        Page::Team(TeamPage::Mode),
        Page::Team(TeamPage::Size),
        Page::Team(TeamPage::Kits(BattleMode::League, 2, 0)),
        Page::Party(PartyPage::Home, 0),
        Page::Party(PartyPage::Members, 0),
        Page::Party(PartyPage::Member(b), 0),
        Page::Party(PartyPage::Settings, 0),
        Page::Confirm(Confirm::Withdraw(1), main()),
        admin(admin::AdminPage::List(0)),
        admin(admin::AdminPage::Kit("SWORD".into())),
        admin(admin::AdminPage::Color("SWORD".into())),
    ];
    all.extend((0..4).map(|tab| Page::Friends(tab, 0)));
    all
}

#[test]
fn no_menu_shows_a_tag_a_key_or_an_unfilled_value() {
    let (mut inst, a, b) = duo("Show");
    for party in [false, true] {
        if party {
            let ctx = context(&inst);
            let mut h = ctx.hub.lock();
            h.social_action(a, "party.create", None).unwrap();
            h.social_action(a, "party.invite", Some(b)).unwrap();
            h.social_action(b, "party.accept", Some(a)).unwrap();
            h.social_action(a, "friend.add", Some(b)).unwrap();
            h.social_action(b, "friend.accept", Some(a)).unwrap();
            let mut g = ctx.game.lock();
            // One player with a rating, a history and kills.
            let now = meteus_hub::runtime::now_ms();
            for i in 0..8 {
                g.ranked.record_match(a, b, "SWORD", 2, 0, now + i);
            }
            g.history.push(crate::network::MatchRecord {
                winner: b,
                loser: a,
                kit: "POT".into(),
                score: [2, 1],
                ranked: true,
                at: now,
            });
            g.record(b, Some(a));
        }
        for page in pages(a, b) {
            open(&mut inst, a, page.clone());
            let lines = shown(&inst, a);
            assert!(!lines.is_empty(), "{page:?} is empty");
            for line in lines {
                let odd = line.contains('<') || line.contains('{') || line.contains('§');
                assert!(!odd, "{page:?} shows `{line}`");
            }
        }
    }
    let history = {
        open(&mut inst, a, Page::History(a, 0));
        shown(&inst, a).join("\n")
    };
    assert!(history.contains("패배 | ShowB"), "{history}");
    assert!(
        history.contains("점수: 1 : 2"),
        "one's own rounds first: {history}"
    );
    open(&mut inst, a, Page::Stats(a));
    let stats = shown(&inst, a).join("\n");
    assert!(stats.contains("하루 킬: 1 (1등)"), "{stats}");
    assert!(stats.contains("METEUS 메인 로비"), "the way out of PvP");
}

fn say_in_chat(inst: &mut Instance, player: Uuid, message: &str) -> bool {
    let mut ev = Chat {
        player,
        message: message.into(),
        rendered: None,
        cancelled: false,
    };
    inst.fire(&mut ev);
    ev.cancelled
}

#[test]
fn a_question_takes_the_next_chat_line_and_nothing_more() {
    let (mut inst, a, b) = duo("Ask");
    let page = Page::Duel {
        target: b,
        settings: DuelSettings::from_kit(KitRegistry::new().get("SWORD").unwrap(), 1),
        tab: DuelPage::Rounds,
    };
    let wins = |inst: &Instance| match current_page(inst, a) {
        Some(Page::Duel { settings, .. }) => settings.target_wins,
        other => panic!("{other:?}"),
    };
    for (answer, expected) in [("7", 7), ("11", 7), ("취소", 7), ("셋", 7), (" 2 ", 2)] {
        if answer == "7" {
            open(&mut inst, a, page.clone());
        }
        assert!(click_slot(&mut inst, a, 31));
        inst.tick();
        assert!(
            current_page(&inst, a).is_none(),
            "the menu makes room for the chat"
        );
        assert!(say_in_chat(&mut inst, a, answer), "the answer is nobody else's");
        assert_eq!(wins(&inst), expected, "{answer}");
    }
    close(&mut inst, a);
    assert!(!say_in_chat(&mut inst, a, "2"), "ordinary chat again");
    // A command gives the question up.
    open(&mut inst, a, page);
    click_slot(&mut inst, a, 31);
    inst.tick();
    inst.execute_command(a, "/menu");
    assert!(!say_in_chat(&mut inst, a, "5"));
}

fn inbox(inst: &Instance, p: Uuid) -> String {
    let ctx = context(inst);
    let mut h = ctx.hub.lock();
    let lines = h.mailbox.remove(&p).unwrap_or_default();
    lines.iter().map(Component::plain).collect::<Vec<_>>().join("\n")
}

#[test]
fn korean_commands_do_what_the_english_ones_do() {
    let mut inst = spawn_instance("pvp_ffa", crate::setup_ffa(), ([0.5, 65.0, 0.5], 0.0));
    let (a, mut rx) = attach_with_rx(&mut inst, "CmdA");
    let b = crate::test_support::attach(&mut inst, "CmdB");
    for (command, check) in [
        ("메뉴", (|p| matches!(p, Page::Main)) as fn(&Page) -> bool),
        ("모드", |p| matches!(p, Page::Play)),
        ("킷", |p| matches!(p, Page::Customize(0))),
        ("킷메뉴", |p| matches!(p, Page::Kits(0))),
        ("랭크", |p| matches!(p, Page::Ranked)),
        ("랭크 전적", |p| matches!(p, Page::RankStats(_))),
        ("전적", |p| matches!(p, Page::Stats(_))),
        ("친구", |p| matches!(p, Page::Friends(0, 0))),
        ("f gui", |p| matches!(p, Page::Friends(0, 0))),
        ("차단", |p| matches!(p, Page::Friends(3, 0))),
        ("파티", |p| matches!(p, Page::Party(PartyPage::Home, 0))),
        ("팀전", |p| matches!(p, Page::Team(TeamPage::Mode))),
        ("파티 팀전", |p| matches!(p, Page::Team(TeamPage::Mode))),
        ("킷 소드", |p| matches!(p, Page::Layout)),
        ("킷 바닐라", |p| matches!(p, Page::Presets)),
        ("듀얼 CmdB", |p| matches!(p, Page::Duel { .. })),
    ] {
        close(&mut inst, a);
        inst.execute_command(a, command);
        let page = current_page(&inst, a);
        assert!(page.as_ref().is_some_and(check), "/{command} opened {page:?}");
    }
    let hub = context(&inst).hub;
    // A nickname alone asks; the other side's alias answers.
    inst.execute_command(a, "/친구 CmdB");
    assert_eq!(hub.lock().friends.pending_requests(b), vec![a]);
    assert!(inbox(&inst, a).contains("[친구] CmdB님에게 친구 요청을 보냈습니다."));
    inst.execute_command(b, "/f 승낙");
    assert!(hub.lock().friends.are_friends(a, b));
    // `/파티 name` makes the party first.
    inst.execute_command(a, "/파티 CmdB");
    assert!(hub.lock().parties.party_of(a).is_some());
    inst.execute_command(b, "/p 수락");
    assert_eq!(hub.lock().parties.party_of(b).unwrap().leader, a);
    // Only the leader starts battles.
    let _ = inbox(&inst, b);
    inst.execute_command(b, "/팀전 내전 소드");
    assert!(inbox(&inst, b).contains("파티장만 시작할 수 있습니다"));
    // A typo gets a suggestion and the list.
    let _ = drain_packets(&mut rx);
    inst.execute_command(a, "/파티 초데");
    let chat = chat_text(&drain_packets(&mut rx));
    assert!(chat.contains("알 수 없는 명령어") && chat.contains("초대") && chat.contains("위임"));
    inst.execute_command(a, "/파티 정보");
    let chat = chat_text(&drain_packets(&mut rx));
    assert!(chat.contains("파티 정보") && !chat.contains("<leader>"), "{chat}");
    // Ranked: the queue takes Korean kit names of the plugin, and forgets on the second ask.
    inst.execute_command(a, "/랭크 큐 SWORD");
    assert!(context(&inst).game.lock().ranked.queue.contains(a));
    inst.execute_command(a, "/랭크 취소");
    assert!(!context(&inst).game.lock().ranked.queue.contains(a));
    for command in [
        "/랭크 랭킹",
        "/랭크 티어표",
        "/랭크 도움",
        "/채팅",
        "/듀얼 도움말",
        "/랭크 setrating CmdB SWORD 3000",
    ] {
        let _ = drain_packets(&mut rx);
        inst.execute_command(a, command);
        let chat = chat_text(&drain_packets(&mut rx));
        assert!(chat.len() > 10 && !chat.contains("<"), "{command}: {chat}");
    }
    let rating = context(&inst).game.lock().ranked.kit_rating(b, "SWORD").rating;
    assert!(rating < 3000.0, "only administrators set ratings");
}

#[test]
fn only_administrators_change_kits_and_every_arena_learns_it() {
    let (mut inst, a, b) = duo("Adm");
    let radius = |inst: &Instance| {
        let st = inst.resource::<PvpArenaState>().unwrap();
        st.registry.get("SWORD").unwrap().isolation_radius
    };
    let was = radius(&inst);
    inst.execute_command(a, "/kitadmin setradius SWORD 77");
    // A page left open from before does nothing either.
    open(&mut inst, a, Page::Admin(admin::AdminPage::Kit("SWORD".into())));
    click_slot(&mut inst, a, 28);
    inst.tick();
    assert_eq!(radius(&inst), was);
    assert!(
        !inst
            .resource::<PvpArenaState>()
            .unwrap()
            .registry
            .get("SWORD")
            .unwrap()
            .undying
    );

    let grant = platform_db::ranks::RankGrant {
        rank: Rank::Admin,
        source: "staff".into(),
        granted_by: None,
        expires_at_ms: None,
    };
    context(&inst).hub.lock().grant_rank(b, grant, 0);
    inst.set_perms(b, meteus_sim::perms::STAFF);
    assert!(admin::allowed(&context(&inst).hub.lock(), b));
    inst.execute_command(b, "/kitadmin setradius SWORD 501");
    inst.tick();
    assert_eq!(radius(&inst), was, "out of range");
    inst.execute_command(b, "/kitadmin setradius SWORD 77");
    inst.tick();
    assert_eq!(radius(&inst), 77);
    // The items page copies; the administrator's own things stay.
    let sword = inst.item_table().get("minecraft:stone").unwrap();
    inst.inventory_mut(b).unwrap().items[0] = ItemStack::new(sword, 5);
    let own = inst.inventory(b).unwrap().items.clone();
    inst.execute_command(b, "/kitadmin create 테스트_KIT");
    open(&mut inst, b, Page::Admin(admin::AdminPage::Kit("_KIT".into())));
    click_slot(&mut inst, b, 19);
    inst.tick();
    click_slot(&mut inst, b, 54 + 27);
    click_slot(&mut inst, b, 9);
    click_slot(&mut inst, b, 45);
    inst.tick();
    assert_eq!(inst.inventory(b).unwrap().items, own);
    let ctx = context(&inst);
    let made = ctx.game.lock().kits.get("_KIT").cloned().unwrap();
    assert_eq!(made.items[9].as_ref().map(|i| i.count), Some(5));
    assert!(ctx.game.lock().kits.display_kits().iter().any(|k| k.id == "_KIT"));
    inst.execute_command(b, "/kitadmin delete SWORD");
    inst.execute_command(b, "/kitadmin delete _KIT");
    let g = ctx.game.lock();
    assert!(g.kits.get("SWORD").is_some() && g.kits.get("_KIT").is_none());
}

#[test]
fn the_kit_editor_leaves_the_inventory_alone_and_keeps_what_was_made() {
    let (mut inst, a, _) = duo("Edit");
    let stone = inst.item_table().get("minecraft:stone").unwrap();
    inst.inventory_mut(a).unwrap().items[3] = ItemStack::new(stone, 7);
    let own = inst.inventory(a).unwrap().items.clone();
    open(&mut inst, a, Page::Presets);
    click_slot(&mut inst, a, 13);
    inst.tick();
    assert!(matches!(current_page(&inst, a), Some(Page::Editor(Room::Kit))));
    // The sword of the kit goes to the item room and gets a name.
    let shift = InventoryClick {
        player: a,
        container: inst.menu_id(a).unwrap(),
        slot: 54 + 27,
        button: 0,
        click: ClickType::QuickMove,
        cancelled: false,
    };
    let mut ev = shift;
    inst.fire(&mut ev);
    assert!(ev.cancelled);
    inst.tick();
    assert!(matches!(current_page(&inst, a), Some(Page::Editor(Room::Item))));
    click_slot(&mut inst, a, 13);
    inst.tick();
    assert!(say_in_chat(&mut inst, a, "&c내 검"));
    assert!(matches!(current_page(&inst, a), Some(Page::Editor(Room::Item))));
    click_slot(&mut inst, a, 53);
    inst.tick();
    assert!(matches!(current_page(&inst, a), Some(Page::Editor(Room::Kit))));
    assert_eq!(inst.inventory(a).unwrap().items, own, "the editor shows copies");
    click_slot(&mut inst, a, 53);
    inst.tick();
    assert!(matches!(current_page(&inst, a), Some(Page::Presets)));
    let ctx = context(&inst);
    let g = ctx.game.lock();
    let (index, preset) = g.active_preset(a).expect("the preset is in use");
    assert_eq!(index, 1);
    assert_eq!(preset.items[&0].name.as_deref(), Some("&c내 검"));
}

#[test]
fn completion_offers_names_kits_and_subcommands() {
    let (inst, a, b) = duo("Tab");
    let ask = |command: &str, typed: &str| commands::suggest(&inst, a, command, typed);
    assert_eq!(ask("friend", "추"), (0, vec!["추가".to_owned()]));
    assert_eq!(
        ask("friend", "추가 tab"),
        ("추가 ".len(), vec!["TabB".to_owned()])
    );
    assert_eq!(ask("duel", "TabB sw").1, ["sword"]);
    assert_eq!(ask("ranked", "큐 n").1, ["NPOT"]);
    assert!(ask("ranked", "set").1.is_empty(), "nothing an administrator's");
    assert!(ask("kitadmin", "se").1.is_empty());
    let ctx = context(&inst);
    ctx.hub.lock().social_action(b, "party.create", None).unwrap();
    ctx.hub.lock().social_action(b, "party.public", None).unwrap();
    assert_eq!(ask("party", "참가 ").1, ["TabB"]);
    ctx.hub.lock().social_action(a, "block", Some(b)).unwrap();
    assert!(ask("duel", "Tab").1.is_empty(), "nobody who is blocked");
}
