//! Player-facing UI and localization for METEUS (`lang` TOML bundles, menus, sidebars,
//! tab lists, nametags, toasts, NPCs, holograms, cosmetics, chat, parkour, quests, and
//! leaderboards).

pub mod chat;
pub mod cosmetics;
pub mod display;
pub mod hologram;
pub mod lang;
pub mod leaderboards;
pub mod menus;
pub mod npc;
pub mod parkour;
pub mod quests;
pub mod skins;
pub mod table;

#[cfg(test)]
mod tests {
    use super::chat::{AUTO_MUTE_DURATION_MS, ChatCheck, ChatFilter, ChatGuard, find_mentions};
    use super::cosmetics::{
        CATEGORY_ROWS, CATEGORY_SLOTS, CosmeticCatalog, CosmeticCategory, CosmeticCategoryMenu,
        CosmeticMenuPage, MenuNavAction, SLOT_CATEGORY_CLOSE, SLOT_NEXT_PAGE, SLOT_PREV_PAGE, format_coins,
        sky_wars_level,
    };
    use super::hologram::HologramRegistry;
    use super::lang::Messages;
    use super::leaderboards::LeaderboardRegistry;
    use super::menus::{SettingField, SettingsMenu};
    use super::parkour::ParkourService;
    use super::quests::QuestCatalog;
    use mc_proto::ProtocolVersion;
    use mc_text::Component;
    use platform_db::profiles::{PlayerProfile, PlayerSettings};
    use platform_db::ranks::Rank;
    use std::collections::HashMap;
    use std::path::PathBuf;
    use uuid::Uuid;

    fn content_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../content")
    }

    fn load_messages() -> Messages {
        Messages::load_dir(&content_dir().join("lang")).expect("load content/lang")
    }

    #[test]
    fn cosmetics_trails_pagination_reaches_all_41_items() {
        let msgs = load_messages();
        let catalog =
            CosmeticCatalog::load_file(&content_dir().join("cosmetics.json")).expect("load cosmetics.json");
        assert!(
            catalog.len() >= 256,
            "expected >= 256 cosmetics, got {}",
            catalog.len()
        );

        let trails = catalog.of(CosmeticCategory::Trail);
        assert_eq!(trails.len(), 41, "expected 41 trails");

        let profile = PlayerProfile::new(Uuid::nil(), "Tester");
        let levels = HashMap::new();

        let page0 =
            CosmeticMenuPage::build(&catalog, CosmeticCategory::Trail, &profile, &levels, 0, 0, &msgs);
        assert_eq!(page0.total_pages, 2);
        assert_eq!(page0.entries.len(), 28);
        assert!(
            page0
                .nav_buttons
                .contains(&(SLOT_NEXT_PAGE, MenuNavAction::NextPage(1)))
        );
        assert!(!page0.nav_buttons.iter().any(|(s, _)| *s == SLOT_PREV_PAGE));

        let page1 =
            CosmeticMenuPage::build(&catalog, CosmeticCategory::Trail, &profile, &levels, 0, 1, &msgs);
        assert_eq!(page1.entries.len(), 13);
        assert!(
            page1
                .nav_buttons
                .contains(&(SLOT_PREV_PAGE, MenuNavAction::PrevPage(0)))
        );
        assert!(!page1.nav_buttons.iter().any(|(s, _)| *s == SLOT_NEXT_PAGE));
        assert_eq!(page0.entries.len() + page1.entries.len(), trails.len());
    }

    #[test]
    fn cosmetics_category_selector_matches_java_layout_and_coin_format() {
        let msgs = load_messages();
        let catalog =
            CosmeticCatalog::load_file(&content_dir().join("cosmetics.json")).expect("load cosmetics.json");
        let profile = PlayerProfile::new(Uuid::nil(), "Tester");
        let levels = HashMap::new();

        assert_eq!(CATEGORY_ROWS, 4);
        assert_eq!(CATEGORY_SLOTS.len(), CosmeticCategory::ALL.len());
        let menu = CosmeticCategoryMenu::build(&catalog, &profile, &levels, 0, &msgs);
        assert_eq!(menu.entries.len(), 14);
        assert_eq!(menu.close_slot, SLOT_CATEGORY_CLOSE);
        assert_eq!(SLOT_CATEGORY_CLOSE, 31);
        assert!(menu.title.plain().contains("치장품"), "{}", menu.title.plain());
        assert!(menu.close_title.plain().contains("닫기"));
        for (i, entry) in menu.entries.iter().enumerate() {
            assert_eq!(entry.slot, CATEGORY_SLOTS[i]);
            assert_eq!(entry.category, CosmeticCategory::ALL[i]);
            assert!(entry.title.plain().contains(entry.category.display_name()));
            assert!(
                entry.slot < usize::from(CATEGORY_ROWS) * 9,
                "category slots fit inside the 4-row menu"
            );
            let lore = entry.lore[0].plain();
            assert!(
                lore.contains(&catalog.of(entry.category).len().to_string()),
                "{lore}"
            );
            assert!(lore.contains("없음"), "{lore}");
        }

        // Equipped cosmetics show up as the category's current selection.
        let mut equipped = PlayerProfile::new(Uuid::nil(), "Tester");
        equipped.owned_cosmetics.insert("trail_hearts".into());
        equipped
            .equipped_cosmetics
            .insert("trail".into(), "trail_hearts".into());
        let menu = CosmeticCategoryMenu::build(&catalog, &equipped, &levels, 0, &msgs);
        let trail = menu
            .entries
            .iter()
            .find(|e| e.category == CosmeticCategory::Trail)
            .expect("trail category entry");
        assert!(
            trail.lore[0].plain().contains("하트"),
            "{}",
            trail.lore[0].plain()
        );

        // `String.format("%,d", coins)` grouping.
        assert_eq!(format_coins(0), "0");
        assert_eq!(format_coins(999), "999");
        assert_eq!(format_coins(1_000), "1,000");
        assert_eq!(format_coins(1_234_567), "1,234,567");
        assert_eq!(format_coins(-1_234), "-1,234");
    }

    #[test]
    fn chat_filter_and_word_boundary_mentions() {
        let msgs = load_messages();
        let filter = ChatFilter;
        assert!(filter.find("장애물이 앞에 있다").is_none());
        assert!(filter.find("easy game").is_none());
        assert!(filter.find("EZ").is_some());
        assert!(filter.find("ㅇㅁ없네").is_some());

        let bob = Uuid::from_u128(1);
        let bobby = Uuid::from_u128(2);
        let alice = Uuid::from_u128(3);
        let online = [(bob, "Bob"), (bobby, "bobby"), (alice, "Alice")];

        // @bobby must NOT ping Bob!
        let m1 = find_mentions("hello @bobby how are you", &online);
        assert_eq!(m1, vec![bobby]);

        let m2 = find_mentions("@Bob! @alice?", &online);
        assert_eq!(m2, vec![bob, alice]);

        // 3 strikes in 10 min triggers 30m auto-mute.
        let mut guard = ChatGuard::new();
        for i in 0..2 {
            match guard.check_and_format(
                alice,
                Rank::Default,
                "Alice",
                None,
                "ez",
                None,
                &online,
                10_000 * (i + 1),
                &msgs,
            ) {
                ChatCheck::Reject {
                    auto_mute_ms: None, ..
                } => {}
                other => panic!("unexpected: {other:?}"),
            }
        }
        match guard.check_and_format(
            alice,
            Rank::Default,
            "Alice",
            None,
            "시발",
            None,
            &online,
            40_000,
            &msgs,
        ) {
            ChatCheck::Reject {
                auto_mute_ms: Some(ms),
                ..
            } => assert_eq!(ms, AUTO_MUTE_DURATION_MS),
            other => panic!("expected auto-mute, got {other:?}"),
        }
    }

    #[test]
    fn hologram_deduplication_and_personal_resync() {
        let msgs = load_messages();
        let mut reg = HologramRegistry::new(50_000);
        let svc = ParkourService::load(&content_dir()).expect("load parkour");

        // Decorating the same world 3 times must keep exact idempotent count (no 3x bug).
        svc.decorate_world("lobby2", &mut reg, &msgs);
        let after_first = reg.count();
        assert!(after_first >= 5);
        svc.decorate_world("lobby2", &mut reg, &msgs);
        svc.decorate_world("lobby2", &mut reg, &msgs);
        assert_eq!(reg.count(), after_first);

        // Personal hologram stays present on every instance resync.
        reg.upsert(
            "wel",
            "lobby2",
            [0.0, 66.0, 0.0],
            vec!["<aqua>환영합니다, <player>님!</aqua>".into()],
            true,
        );
        let player = Uuid::from_u128(99);
        let r1 = reg.resync_player(player, "Steve", "lobby2", &msgs);
        let r2 = reg.resync_player(player, "Steve", "lobby2", &msgs);
        assert_eq!(r1.len(), r2.len());
        let wel = r2
            .iter()
            .find(|h| h.id.0 == "wel")
            .expect("personal welcome hologram");
        assert!(wel.text.plain().contains("Steve"));
    }

    #[test]
    fn parkour_endless_loads_only_valid_worlds() {
        let svc = ParkourService::load(&content_dir()).expect("load parkour + endless");
        let endless = svc.endless.expect("endless config present");
        assert_eq!(endless.areas.len(), 3);
        assert!(
            endless
                .areas
                .iter()
                .all(|a| a.world != "pvplobby" && a.world != "tntlobby")
        );
    }

    #[test]
    fn quests_leaderboards_and_settings_omits_show_guild() {
        let msgs = load_messages();
        let quests = QuestCatalog::load_file(&content_dir().join("quests.json")).expect("quests");
        assert!(!quests.quests.is_empty());

        let boards =
            LeaderboardRegistry::load_file(&content_dir().join("leaderboards.json")).expect("leaderboards");
        assert!(boards.ordered().len() >= 41);

        let settings = PlayerSettings::default();
        let menu = SettingsMenu::build(&settings, ProtocolVersion::V774, &msgs);
        assert!(!menu.fields.iter().any(|f| matches!(
            f,
            SettingField::Toggle {
                key: "show_guild",
                ..
            }
        )));
        assert!(menu.fields.iter().any(|f| matches!(
            f,
            SettingField::Audience {
                key: "duel_requests",
                ..
            }
        )));
        assert!(menu.fields.iter().any(|f| matches!(
            f,
            SettingField::Toggle {
                key: "only_same_kit",
                ..
            }
        )));
        assert!(menu.fields.iter().any(|f| matches!(
            f,
            SettingField::Toggle {
                key: "chat_filter",
                ..
            }
        )));
        assert!(
            !msgs
                .get("settings.chat_filter", &[])
                .plain()
                .contains("chat_filter")
        );
    }

    #[test]
    fn chat_formatting_empty_rejection_and_daily_challenge_cap() {
        let msgs = load_messages();
        let mut guard = ChatGuard::new();
        let u = Uuid::from_u128(55);
        match guard.check_and_format(u, Rank::Default, "Bob", None, "   ", None, &[], 1_000, &msgs) {
            ChatCheck::Reject { .. } => {}
            other => panic!("expected empty chat rejection, got {other:?}"),
        }
        match guard.check_and_format(u, Rank::Default, "Bob", None, "hello", None, &[], 2_000, &msgs) {
            ChatCheck::Allow { formatted, .. } => {
                let p = formatted.plain();
                assert!(
                    !p.contains("<gray>") && !p.contains("</namecolor>"),
                    "literal tag in `{p}`"
                );
            }
            other => panic!("expected allow, got {other:?}"),
        }

        let catalog = QuestCatalog::load_file(&content_dir().join("quests.json")).unwrap();
        let mut progress = HashMap::new();
        for n in 0..12 {
            let mid = format!("m{n}");
            let done = catalog.record_event(&mut progress, "bedwars:buy:MACE", 1, 100_000, Some(&mid));
            if n < catalog.daily_challenges {
                assert_eq!(done.len(), 1);
            } else {
                assert!(done.is_empty(), "daily challenge cap should block #{n}");
            }
        }
    }

    #[test]
    fn chat_filter_reads_disguised_words_but_not_everyday_ones() {
        let filter = ChatFilter;
        for bad in [
            "시발",
            "시 발",
            "시.발 진짜",
            "시1발",
            "시\u{200b}발",
            "시\u{3164}발",
            // Conjoining jamo look exactly like the syllables.
            "\u{1109}\u{1175}\u{1107}\u{1161}\u{11af}",
            "f u c k",
            "ＦＵＣＫ",
            "s.h.i.t",
            "ㅅ ㅂ",
            "e z",
            "동시발생 시발",
        ] {
            assert!(filter.find(bad).is_some(), "{bad:?} slipped through");
        }
        for good in [
            "다시 발사해 주세요",
            "동시발생 이벤트",
            "여기가 시발점이야",
            "10시 발 기차",
            "3시 발표",
            "장애물 조심",
            "easy peasy",
            "a b c d",
            "ㅋㅋㅋ ㅇㅇ",
            "나 이 거 할 래",
        ] {
            assert_eq!(filter.find(good), None, "{good:?}");
        }
    }

    #[test]
    fn public_chat_has_a_cooldown_for_players_without_a_title() {
        let msgs = load_messages();
        let mut guard = ChatGuard::new();
        let (p, staff) = (Uuid::from_u128(1), Uuid::from_u128(2));
        let mut say = |id, rank, scope: Option<&Component>, now| {
            let checked = guard.check_and_format(id, rank, "P", scope, "안녕", None, &[], now, &msgs);
            matches!(checked, ChatCheck::Allow { .. })
        };
        assert!(say(p, Rank::Default, None, 10_000));
        assert!(!say(p, Rank::Default, None, 14_999));
        let party = Component::text("[파티] ");
        assert!(say(p, Rank::Default, Some(&party), 14_999), "party chat is free");
        assert!(
            say(p, Rank::Default, None, 15_000),
            "a refused line does not extend it"
        );
        assert!(say(staff, Rank::Youtuber, None, 10_000));
        assert!(say(staff, Rank::Youtuber, None, 10_001));
    }

    #[test]
    fn stored_rows_of_the_wrong_type_and_levels_are_not_applied() {
        let msgs = load_messages();
        let catalog = CosmeticCatalog::load_file(&content_dir().join("cosmetics.json")).unwrap();
        let mut profile = PlayerProfile::new(Uuid::nil(), "Tester");
        let levels = HashMap::from([("skywars".to_owned(), 1)]);
        profile.owned_cosmetics.insert("kill_heart".into());
        profile
            .equipped_cosmetics
            .insert("trail".into(), "kill_heart".into());
        let equipped = catalog.equipped(&profile, CosmeticCategory::Trail, &levels, 0);
        assert!(equipped.is_none(), "a kill effect is no trail");

        assert_eq!(
            [0, 6, 7, 352, 353, 1507, 1508].map(sky_wars_level),
            [0, 0, 1, 16, 16, 31, 31]
        );
        let page = CosmeticMenuPage::build(
            &catalog,
            CosmeticCategory::GlassColor,
            &profile,
            &levels,
            0,
            0,
            &msgs,
        );
        let last_line = |i: usize| page.entries[i].lore.last().unwrap().plain();
        assert!(last_line(0).contains("장착"));
        assert!(last_line(1).contains("레벨이 부족"), "{}", last_line(1));
    }

    #[test]
    fn names_and_messages_are_never_parsed_as_markup() {
        let msgs = load_messages();
        let evil = "<click:run_command:'/op me'><red>\\<x>";
        let line = crate::chat::format_chat_line(Rank::Owner, evil, None, evil, &msgs);
        assert_eq!(line.plain().matches(evil).count(), 2, "{}", line.plain());
        let mut reg = HologramRegistry::new(1);
        reg.upsert("h", "w", [0.0; 3], vec!["<gold><player></gold>".into()], true);
        let shown = reg.resync_player(Uuid::nil(), evil, "w", &msgs);
        assert_eq!(shown[0].text.plain(), evil);
    }
}
