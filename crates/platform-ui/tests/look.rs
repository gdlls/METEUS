//! The look every screen of the network shares, written out: text and colours of the main lobby's
//! sidebar, the tab list, the texts over NPCs and a leaderboard.

use mc_text::layout::{marked, split_lines, width};
use mc_text::{Color, Component};
use platform_db::ranks::Rank;
use platform_ui::display::{fit_sidebar, lobby_lines, ranked_name, tab_texts};
use platform_ui::lang::Messages;
use platform_ui::npc::{NpcAction, TITLE_SCALE, label};
use platform_ui::table::{Row, hologram};
use std::path::{Path, PathBuf};

fn content() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content")
}

fn messages() -> Messages {
    Messages::load_dir(&content().join("lang")).unwrap()
}

fn written(lines: &[Component]) -> Vec<String> {
    lines.iter().map(marked).collect()
}

#[test]
fn main_lobby_sidebar() {
    // 2026-12-26 in Korea.
    let now = 1_798_250_000_000;
    let m = messages();
    let lines = lobby_lines(&m, "lobby-1", Rank::Default, 1_234, 12, now);
    println!("{}", written(&lines).join("\n"));
    assert_eq!(
        written(&lines),
        [
            "<white> ",
            "<gray>랭크: 일반",
            "<white>코인 : <gold>1,234",
            "<white>접속자 : <green>12명",
            "<white> ",
            "<gray>2026.12.26 <dark_gray>로비 #1",
            "<gray>meteus.ggm.kr",
            "<white> ",
        ]
    );
    let owner = lobby_lines(&m, "lobby-1", Rank::Owner, 0, 1, now);
    assert_eq!(owner[1].plain(), "랭크: OWNER");
    assert_eq!(fit_sidebar(&lines).len(), lines.len());
}

#[test]
fn tab_list_of_the_main_lobby_and_of_a_game() {
    let m = messages();
    for (instance, place) in [
        ("lobby-1", "GAME NETWORK"),
        ("skywars-lobby", "스카이워즈 로비"),
        ("bw-solo-3", "배드워즈"),
        ("tntrun", "TNT 런"),
    ] {
        let (header, footer) = tab_texts(&m, 7, instance);
        assert_eq!(header.plain(), format!("\nMETEUS | {place}\n"));
        assert!(marked(&header).ends_with(&format!("<dark_gray>|<white> <gray>{place}\n")));
        assert_eq!(footer.plain(), "\n접속자 » 7\nmeteus.ggm.kr\n");
        let footer = marked(&footer);
        assert!(
            footer.starts_with("<white>\n<gray>접속자 <dark_gray>»<gray> <white>7"),
            "{footer}"
        );
        assert!(
            footer.contains("<#FFEB84>m") && footer.contains("<#FFB908>r"),
            "{footer}"
        );
    }
}

#[test]
fn names_carry_their_rank() {
    let m = messages();
    assert_eq!(marked(&ranked_name(&m, Rank::Default, "W4PL")), "<gray>W4PL");
    let admin = marked(&ranked_name(&m, Rank::Admin, "W4PL"));
    assert!(
        admin.starts_with("<#3DB8FF*>A") && admin.ends_with("<white> W4PL"),
        "{admin}"
    );
}

#[test]
fn texts_over_npcs() {
    let m = messages();
    let game = |mode: Option<&str>| NpcAction::Game {
        game: "bedwars".into(),
        mode: mode.map(str::to_owned),
    };
    let (title, line) = label(&m, "<bedwars>", &game(None), Some(21));
    assert_eq!(title.plain(), "배드워즈");
    assert_eq!(marked(&line), "<white>온라인: <#FF5555>21");
    let menu = NpcAction::Menu { menu: "x".into() };
    assert_eq!(
        marked(&label(&m, "<cosmetics>", &menu, None).1),
        "<gold>▶ <gray>클릭하여 열기"
    );
    assert_eq!(
        marked(&label(&m, "<mainlobby>", &NpcAction::Lobby, None).1),
        "<gold>▶ <gray>클릭하여 이동"
    );
}

/// At this size the title of one NPC could reach into the next one.
#[test]
fn titles_of_neighbouring_npcs_do_not_touch() {
    let m = messages();
    for lobby in ["lobby", "skywars", "bridge", "tntrun", "buildbattle", "bedwars"] {
        let json = std::fs::read_to_string(content().join(lobby).join("lobby.json")).unwrap();
        let json: serde_json::Value = serde_json::from_str(&json).unwrap();
        let npcs: Vec<([f64; 3], f64, String)> = json["npcs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| {
                let title = m.parse(n["title"].as_str().unwrap(), &[]);
                assert!(first_rgb(&title).is_some(), "{}: no gradient", title.plain());
                let half = f64::from(width(&title)) * 0.025 * f64::from(TITLE_SCALE) / 2.0;
                let at = |axis: &str| n[axis].as_f64().unwrap();
                ([at("x"), at("y"), at("z")], half, title.plain())
            })
            .collect();
        for (i, (a, half_a, name_a)) in npcs.iter().enumerate() {
            for (b, half_b, name_b) in &npcs[i + 1..] {
                // Not on one height: they pass above each other.
                if (a[1] - b[1]).abs() > 0.8 {
                    continue;
                }
                let apart = (a[0] - b[0]).hypot(a[2] - b[2]);
                assert!(
                    apart > half_a + half_b,
                    "{lobby}: {name_a} and {name_b}: {apart:.2} < {:.2}",
                    half_a + half_b
                );
            }
        }
    }
}

fn first_rgb(c: &Component) -> Option<u32> {
    match c.style.color {
        Some(Color::Rgb(rgb)) => Some(rgb),
        _ => c.extra.iter().find_map(first_rgb),
    }
}

#[test]
fn leaderboard_colours() {
    let m = messages();
    let title = m.parse("<gradient:#FFAA00:#FF5500><bold>👑 최다 승리 👑", &[]);
    let rows = (1..=4)
        .map(|n| Row::new(n, format!("Player{n}")).value(&m, format!("{}승", 50 - n)))
        .collect();
    let lines = hologram(&m, title, rows, 10);
    let look = written(&lines);
    println!("{}", look.join("\n"));
    assert_eq!(look.len(), 14);
    assert_eq!(look[1], "<dark_gray>────────────");
    for (line, color) in look[2..6].iter().zip(["gold", "gray", "yellow", "dark_gray"]) {
        assert!(line.contains(&format!("<{color}>")), "{line}");
        assert!(
            line.contains("<white>Player") && line.contains("<yellow>4"),
            "{line}"
        );
    }
    assert_eq!(look[12], look[1]);
    assert_eq!(look[13], "<gray>실시간 자동 갱신");
}

/// Everything a player reads is one of these files: no line may end up with a raw tag, and no
/// address but the one in `theme.toml` may be left in them.
#[test]
fn one_address_everywhere() {
    let m = messages();
    assert_eq!(m.address(), "meteus.ggm.kr");
    assert_eq!(m.get("theme.site", &[]).plain(), m.address());
    for entry in std::fs::read_dir(content().join("lang")).unwrap() {
        let path = entry.unwrap().path();
        let text = std::fs::read_to_string(&path).unwrap();
        let named = text.matches(".kr").count();
        let expected = usize::from(path.ends_with("theme.toml"));
        assert_eq!(named, expected, "{}", path.display());
    }
    let welcome = m.get_in("lobby", "join.welcome", &[]);
    assert!(
        split_lines(&welcome)
            .iter()
            .any(|l| l.plain().ends_with("meteus.ggm.kr"))
    );
}
