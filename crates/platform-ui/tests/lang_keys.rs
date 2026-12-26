//! Every text the program asks for exists where it is looked for, and every text can be shown:
//! no key, no tag nobody fills in and no legacy colour code reaches a player.
//!
//! The keys are read from the sources of all crates, so a new `get("...")` without a text fails.

use platform_ui::lang::{Messages, parse_toml_kv};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// File name without `.toml` to its keys and texts.
fn bundles() -> BTreeMap<String, BTreeMap<String, String>> {
    let mut all = BTreeMap::new();
    for entry in std::fs::read_dir(root().join("content/lang")).unwrap() {
        let path = entry.unwrap().path();
        let texts = parse_toml_kv(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let name = path.file_stem().unwrap().to_str().unwrap().to_owned();
        all.insert(name, texts.into_iter().collect());
    }
    all
}

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs")
            && !path.file_stem().unwrap().to_str().unwrap().ends_with("tests")
        {
            out.push(path);
        }
    }
}

/// The program code of every crate: (crate, file, text without tests and comments).
fn program() -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    for krate in std::fs::read_dir(root().join("crates")).unwrap() {
        let krate = krate.unwrap().path();
        let mut files = Vec::new();
        sources(&krate.join("src"), &mut files);
        for file in files {
            let text = std::fs::read_to_string(&file).unwrap();
            let code = text.split("#[cfg(test)]\nmod ").next().unwrap();
            let code: Vec<&str> = code
                .lines()
                .filter(|l| !l.trim_start().starts_with("//"))
                .collect();
            let name = krate.file_name().unwrap().to_str().unwrap().to_owned();
            out.push((name, file.display().to_string(), code.join("\n")));
        }
    }
    out
}

/// String literals and where they start.
fn literals(code: &str) -> Vec<(usize, &str)> {
    let bytes = code.as_bytes();
    let (mut out, mut i) = (Vec::new(), 0);
    while i < bytes.len() {
        match bytes[i] {
            // A character literal, not a lifetime.
            b'\'' if bytes.get(i + 2) == Some(&b'\'') => i += 3,
            b'\'' if bytes.get(i + 1) == Some(&b'\\') => {
                i += 3;
                while bytes.get(i).is_some_and(|b| *b != b'\'') {
                    i += 1;
                }
                i += 1;
            }
            b'"' => {
                let start = i + 1;
                i = start;
                while i < bytes.len() && bytes[i] != b'"' {
                    i += if bytes[i] == b'\\' { 2 } else { 1 };
                }
                out.push((start, &code[start..i.min(code.len())]));
                i += 1;
            }
            _ => i += 1,
        }
    }
    out
}

fn is_key(s: &str) -> bool {
    s.contains('.')
        && !s.starts_with('.')
        && !s.ends_with('.')
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-{}".contains(&b))
}

/// Does `pattern`, where `{...}` is anything, stand for at least one of the keys?
fn matches_any<'a>(pattern: &str, mut keys: impl Iterator<Item = &'a String>) -> bool {
    let mut parts = Vec::new();
    let mut rest = pattern;
    while let Some((before, after)) = rest.split_once('{') {
        parts.push(before);
        rest = after.split_once('}').map_or("", |(_, r)| r);
    }
    parts.push(rest);
    keys.any(|key| {
        let Some(mut left) = key.strip_prefix(parts[0]) else {
            return false;
        };
        if parts.len() == 1 {
            return left.is_empty();
        }
        for part in &parts[1..parts.len() - 1] {
            match left.find(part) {
                Some(at) => left = &left[at + part.len()..],
                None => return false,
            }
        }
        left.ends_with(parts[parts.len() - 1])
    })
}

const SHARED: [&str; 4] = ["ko", "core", "proxy", "theme"];
const ACTIONS: &[&str] = &[
    "friend.accept",
    "friend.add",
    "friend.cancel",
    "friend.chat",
    "friend.deny",
    "friend.remove",
    "party.accept",
    "party.create",
    "party.deny",
    "party.disband",
    "party.join",
    "party.kick",
    "party.leave",
    "party.private",
    "party.public",
    "party.toggle",
    "party.transfer",
    "party.warp",
];
const GAME_LOBBIES: [&str; 4] = ["skywars", "bridge", "tntrun", "buildbattle"];

#[test]
fn every_text_the_program_asks_for_exists_where_it_looks() {
    let bundles = bundles();
    let empty = BTreeMap::new();
    let shared: Vec<&String> = SHARED
        .iter()
        .flat_map(|name| bundles.get(*name).unwrap_or(&empty).keys())
        .collect();
    let first_words: BTreeSet<&str> = bundles
        .values()
        .flat_map(|texts| texts.keys())
        .filter_map(|key| key.split('.').next())
        .collect();
    let mut checked = 0;
    let mut wrong = Vec::new();
    for (krate, file, code) in program() {
        // What the minigames share is written in one file of the hub, with texts of its own.
        let own = if file.ends_with("matchflow.rs") {
            Some("minigame")
        } else {
            krate.strip_prefix("game-")
        };
        let found = literals(&code);
        for (i, &(at, key)) in found.iter().enumerate() {
            // `foo.toml`, `java.util.Random` and the like are no keys.
            let first = key.split('.').next().unwrap();
            if !is_key(key) || !first_words.contains(first) || key.ends_with(".json") || key.ends_with(".kr")
            {
                continue;
            }
            // How it is looked up: `get("key"`, `get_in("bundle", "key"` (or a variable), else
            // some helper of the crate, which adds its own bundle.
            let before = code[..at - 1].trim_end().trim_end_matches("&format!(").trim_end();
            let call = |names: &[&str]| names.iter().any(|name| before.ends_with(name));
            let in_named = i > 0 && {
                let (from, bundle) = found[i - 1];
                let between = &code[from + bundle.len() + 1..at - 1];
                between.trim().trim_end_matches("&format!(").trim() == ","
                    && bundles.contains_key(bundle)
                    && ["get_in(", "raw_in(", "has_in("]
                        .iter()
                        .any(|f| code[..from - 1].trim_end().ends_with(f))
            };
            let places: Vec<&str> = if in_named {
                vec![found[i - 1].1]
            } else if call(&["messages.get(", "msgs.get(", ".raw(", "m.get("]) {
                vec![""]
            } else if call(&["get_in(game,", "raw_in(game,", "has_in(game,"]) {
                GAME_LOBBIES.to_vec()
            } else {
                match own {
                    Some(own) if bundles.contains_key(own) => vec![own],
                    _ => vec![""],
                }
            };
            // Names of what a button does (`party.leave`), handed on by the social menus.
            if ACTIONS.contains(&key) && (places != [""] || krate == "meteus-hub") {
                continue;
            }
            // A game's lobby reads that game's texts; `game-lobby` draws every one of them in
            // its own tests.
            if krate == "game-lobby" && (key.starts_with("board.") || key.starts_with("lobby.board")) {
                let anywhere = matches_any(key, shared.iter().copied())
                    || GAME_LOBBIES.iter().any(|g| matches_any(key, bundles[*g].keys()));
                assert!(anywhere, "no game has `{key}`");
                continue;
            }
            for place in places {
                let texts = bundles.get(place).unwrap_or(&empty);
                // The menus and commands of PvP have a file of their own.
                let menus = bundles.get("pvpui").filter(|_| place == "pvp").unwrap_or(&empty);
                checked += 1;
                let texts = texts.keys().chain(menus.keys());
                if !matches_any(key, texts.chain(shared.iter().copied())) {
                    let line = code[..at].lines().count();
                    wrong.push(format!("`{key}` is not in `{place}` ({file}, code line {line})"));
                }
            }
        }
    }
    assert!(checked > 600, "only {checked} keys found: the scan does not work");
    assert!(
        wrong.is_empty(),
        "{} missing texts:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

/// Tags of MiniMessage itself.
const FORMATS: &str = "black dark_blue dark_green dark_aqua dark_red dark_purple gold gray dark_gray \
    blue green aqua red light_purple yellow white bold b italic i em underlined u strikethrough st \
    obfuscated obf reset rainbow gradient click hover newline br";

#[test]
fn every_tag_in_a_text_is_filled_in_and_nothing_else_is_left() {
    let bundles = bundles();
    let tags: BTreeSet<&str> = bundles
        .values()
        .flat_map(|texts| texts.keys())
        .filter_map(|key| key.strip_prefix("tag.").or_else(|| key.strip_prefix("theme.")))
        .chain(["prefix", "brand"])
        .chain(FORMATS.split_whitespace())
        .collect();
    // Names the program passes along with a text, `("name", value)` or `.replace("<name>", ..)`.
    let program = program();
    let mut given = BTreeSet::new();
    for (_, _, code) in &program {
        for (at, name) in literals(code) {
            if code[..at - 1].trim_end().ends_with('(') {
                given.insert(name.trim_matches(['<', '>']));
            }
        }
    }
    // Texts nothing in the program names are never shown.
    let asked: BTreeSet<&str> = program
        .iter()
        .flat_map(|(_, _, code)| literals(code))
        .map(|(_, text)| text)
        .filter(|text| !text.starts_with('{') && !text.is_empty())
        .collect();
    let mut wrong = Vec::new();
    for (bundle, texts) in &bundles {
        for (key, text) in texts {
            if !asked
                .iter()
                .any(|pattern| matches_any(pattern, std::iter::once(key)))
            {
                continue;
            }
            let mut complain = |what: String| wrong.push(format!("{bundle}: `{key}`: {what}"));
            if text.contains('§') || text.contains("&a") || text.contains("&c") {
                complain("legacy colour code".into());
            }
            let mut rest = text.replace("\\<", "");
            while let Some((_, after)) = rest.split_once('<') {
                let Some((tag, left)) = after.split_once('>') else {
                    complain("a `<` that opens nothing".into());
                    break;
                };
                let name = tag.trim_start_matches(['/', '!']).split(':').next().unwrap();
                if !name.starts_with('#') && !tags.contains(name) && !given.contains(name) {
                    complain(format!("nothing fills in <{tag}>"));
                }
                rest = left.to_owned();
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{} odd texts:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

#[test]
fn menus_have_their_texts_on_every_client() {
    use mc_proto::ProtocolVersion;
    use platform_ui::menus::{MenuPresentation, SettingsMenu, build_games_menu, build_main_menu};
    let messages = Messages::load_dir(&root().join("content/lang")).unwrap();
    let mut seen = BTreeSet::new();
    for version in ProtocolVersion::ALL {
        let games = [("skywars".to_owned(), "<aqua>스카이워즈</aqua>".to_owned(), 3)];
        let mut texts = Vec::new();
        for menu in [
            build_main_menu(12, version, &messages),
            build_games_menu(&games, version, &messages),
        ] {
            seen.insert(menu.presentation == MenuPresentation::Dialog);
            texts.extend([menu.title, menu.body]);
            texts.extend(menu.buttons.into_iter().flat_map(|b| [b.label, b.tooltip]));
        }
        let settings = SettingsMenu::build(&Default::default(), version, &messages);
        texts.extend([settings.title, settings.body]);
        for slot in settings.chest_slots {
            texts.push(slot.title);
            texts.extend(slot.lore);
        }
        for text in texts {
            let plain = text.plain();
            let korean = plain.chars().any(|c| ('가'..='힣').contains(&c));
            assert!(
                korean && !plain.contains(['<', '>', '{', '§']),
                "{version:?}: {plain:?}"
            );
        }
    }
    assert_eq!(seen.len(), 2, "both dialogs and chests");
}
