//! TOML localization loader and MiniMessage renderer (`content/lang/*.toml`).
//!
//! Shared bundles (`ko`, `core`, `proxy`, `theme`) form the global message namespace (keys must
//! never collide within or across them); `theme.*` keys are also tags everywhere. Game/module
//! bundles (`lobby`, `minigame`, `bedwars`, `skywars`, `bridge`, ...) hold module-scoped
//! templates alongside access to the shared `<prefix>`, `<brand>`, and `tag.*` colours.

use mc_text::minimessage::{MiniContext, Placeholder};
use mc_text::{Color, Component, Named};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::sync::{LazyLock, Mutex, PoisonError};

const SHARED_BUNDLES: &[&str] = &["ko", "core", "proxy", "theme"];

/// The language files as they were when the program was built (name, text).
const BUILTIN: &[(&str, &str)] = &include!(concat!(env!("OUT_DIR"), "/lang_builtin.rs"));

/// Loaded localization store supporting hot reload.
#[derive(Clone, Debug)]
pub struct Messages {
    shared: HashMap<String, String>,
    bundles: BTreeMap<String, HashMap<String, String>>,
    ctx: MiniContext,
}

impl Messages {
    /// Loads every `*.toml` bundle in `dir` (the shared ones globally, plus every game
    /// bundle under its stem name). Texts the files lack come from [`BUILTIN`]: the directory
    /// next to an executable can be older than it.
    pub fn load_dir(dir: &Path) -> Result<Self, String> {
        let mut shared = HashMap::new();
        let mut bundles: BTreeMap<String, HashMap<String, String>> = BTreeMap::new();

        let entries =
            std::fs::read_dir(dir).map_err(|e| format!("reading lang dir {}: {e}", dir.display()))?;
        let mut paths = Vec::new();
        for entry in entries {
            let p = entry.map_err(|e| e.to_string())?.path();
            if p.extension().and_then(|s| s.to_str()) == Some("toml") {
                paths.push(p);
            }
        }
        paths.sort();

        for path in paths {
            let stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .ok_or_else(|| format!("bad lang filename {}", path.display()))?
                .to_owned();
            let src =
                std::fs::read_to_string(&path).map_err(|e| format!("reading {}: {e}", path.display()))?;
            let kv = parse_toml_kv(&src).map_err(|e| format!("parsing {}: {e}", path.display()))?;

            if SHARED_BUNDLES.contains(&stem.as_str()) {
                for (k, v) in kv {
                    if shared.insert(k.clone(), v).is_some() {
                        return Err(format!("duplicate shared key `{k}` in {}.toml", stem));
                    }
                }
            } else {
                let mut map = HashMap::new();
                for (k, v) in kv {
                    if map.insert(k.clone(), v).is_some() {
                        return Err(format!("duplicate key `{k}` in {}.toml", stem));
                    }
                }
                bundles.insert(stem, map);
            }
        }

        for (stem, src) in BUILTIN {
            let kv = parse_toml_kv(src).map_err(|e| format!("built-in {stem}.toml: {e}"))?;
            let known = if SHARED_BUNDLES.contains(stem) {
                &mut shared
            } else {
                bundles.entry((*stem).to_owned()).or_default()
            };
            for (k, v) in kv {
                known.entry(k).or_insert(v);
            }
        }

        let mut colors = HashMap::new();
        for (k, v) in &shared {
            if let Some(name) = k.strip_prefix("tag.") {
                let color = parse_tag_color(v).ok_or_else(|| format!("invalid colour for `{k}`: `{v}`"))?;
                colors.insert(name.to_owned(), color);
            }
        }

        let mut ctx = MiniContext {
            colors,
            shared: HashMap::new(),
        };
        // First: the other names are written with it.
        if let Some(address) = shared.get("address") {
            ctx.shared
                .insert("address".into(), Placeholder::Text(address.clone()));
        }
        if let Some(prefix_raw) = shared.get("prefix") {
            let prefix_comp = ctx.parse(prefix_raw, &[]);
            ctx.shared
                .insert("prefix".into(), Placeholder::Component(prefix_comp));
        }
        let brand_raw = shared
            .get("brand")
            .map(String::as_str)
            .unwrap_or("<gradient:#FFEB84:#FFB908><bold>METEUS</bold></gradient>");
        let brand_comp = ctx.parse(brand_raw, &[]);
        ctx.shared
            .insert("brand".into(), Placeholder::Component(brand_comp));
        for (k, v) in &shared {
            if let Some(name) = k.strip_prefix("theme.") {
                let comp = ctx.parse(v, &[]);
                ctx.shared.insert(name.to_owned(), Placeholder::Component(comp));
            }
        }

        Ok(Self { shared, bundles, ctx })
    }

    /// What players type to connect, such as `play.example.com`.
    pub fn address(&self) -> &str {
        self.raw("address").unwrap_or_default()
    }

    pub fn shared_count(&self) -> usize {
        self.shared.len()
    }

    pub fn bundle_names(&self) -> Vec<&str> {
        self.bundles.keys().map(String::as_str).collect()
    }

    pub fn has(&self, key: &str) -> bool {
        self.shared.contains_key(key)
    }

    pub fn has_in(&self, bundle: &str, key: &str) -> bool {
        self.bundles.get(bundle).is_some_and(|b| b.contains_key(key)) || self.shared.contains_key(key)
    }

    pub fn raw(&self, key: &str) -> Option<&str> {
        self.shared.get(key).map(String::as_str)
    }

    pub fn raw_in(&self, bundle: &str, key: &str) -> Option<&str> {
        self.bundles
            .get(bundle)
            .and_then(|b| b.get(key))
            .or_else(|| self.shared.get(key))
            .map(String::as_str)
    }

    /// A shared text. One that only exists in a game's bundle is found there too.
    pub fn get(&self, key: &str, args: &[(&str, Placeholder)]) -> Component {
        match self.raw(key).or_else(|| self.elsewhere("", key)) {
            Some(tmpl) => self.ctx.parse(tmpl, args),
            None => missing("", key),
        }
    }

    pub fn get_in(&self, bundle: &str, key: &str, args: &[(&str, Placeholder)]) -> Component {
        match self.raw_in(bundle, key).or_else(|| self.elsewhere(bundle, key)) {
            Some(tmpl) => self.ctx.parse(tmpl, args),
            None => missing(bundle, key),
        }
    }

    /// The text of `key` in another bundle than the caller asked for: right enough to show.
    fn elsewhere(&self, bundle: &str, key: &str) -> Option<&str> {
        let (found, text) = self
            .bundles
            .iter()
            .find_map(|(name, texts)| Some((name, texts.get(key)?)))?;
        if first_report(bundle, key) {
            tracing::warn!("text `{key}` was looked for in `{bundle}` but is in `{found}`");
        }
        Some(text)
    }

    pub fn parse(&self, mini_message: &str, args: &[(&str, Placeholder)]) -> Component {
        self.ctx.parse(mini_message, args)
    }

    /// Checks loaded bundles for orphan keys (spaces or angle brackets in keys) or missing
    /// `brand`/`prefix` tags. Returns a list of problems (empty = clean).
    pub fn validate(&self) -> Vec<String> {
        let mut errs = Vec::new();
        if !self.has("brand") {
            errs.push("missing shared key `brand`".into());
        }
        if !self.has("prefix") {
            errs.push("missing shared key `prefix`".into());
        }
        for k in self.shared.keys() {
            if k.contains(' ') || k.contains('<') {
                errs.push(format!("suspicious shared key `{k}`"));
            }
        }
        for (bname, map) in &self.bundles {
            for k in map.keys() {
                if k.contains(' ') || k.contains('<') {
                    errs.push(format!("suspicious key `{k}` in bundle `{bname}`"));
                }
            }
        }
        errs
    }
}

/// Players never see a key: a text that does not exist is empty, and reported once in the log.
pub fn missing(bundle: &str, key: &str) -> Component {
    if first_report(bundle, key) {
        tracing::error!("missing text `{key}` (bundle `{bundle}`)");
    }
    Component::empty()
}

fn first_report(bundle: &str, key: &str) -> bool {
    static REPORTED: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Mutex::default);
    let mut reported = REPORTED.lock().unwrap_or_else(PoisonError::into_inner);
    reported.insert(format!("{bundle}/{key}"))
}

fn parse_tag_color(s: &str) -> Option<Color> {
    let t = s.trim();
    if let Some(hex) = t.strip_prefix('#')
        && hex.len() == 6
        && let Ok(v) = u32::from_str_radix(hex, 16)
    {
        return Some(Color::Rgb(v));
    }
    Named::from_name(&t.to_ascii_lowercase()).map(Color::Named)
}

/// Minimal, strict pure-Rust TOML key-value parser covering all localization files:
/// - `#` comments and blank lines
/// - Optional `[table]` prefix
/// - `"quoted"`, `'literal'`, or bare `[A-Za-z0-9_.-]` keys
/// - `"basic"`, `'literal'`, `"""multiline basic"""`, and `'''multiline literal'''` values
pub fn parse_toml_kv(input: &str) -> Result<Vec<(String, String)>, String> {
    let mut out = Vec::new();
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    let mut section = String::new();

    let skip_ws_and_comments = |idx: &mut usize| {
        while *idx < chars.len() {
            let c = chars[*idx];
            if c == ' ' || c == '\t' || c == '\r' || c == '\n' {
                *idx += 1;
            } else if c == '#' {
                while *idx < chars.len() && chars[*idx] != '\n' {
                    *idx += 1;
                }
            } else {
                break;
            }
        }
    };

    while {
        skip_ws_and_comments(&mut i);
        i < chars.len()
    } {
        if chars[i] == '[' {
            i += 1;
            let start = i;
            while i < chars.len() && chars[i] != ']' && chars[i] != '\n' {
                i += 1;
            }
            if i >= chars.len() || chars[i] != ']' {
                return Err("unclosed table header".into());
            }
            section = chars[start..i].iter().collect::<String>().trim().to_owned();
            i += 1;
            continue;
        }

        let key = parse_key(&chars, &mut i)?;
        while i < chars.len() && (chars[i] == ' ' || chars[i] == '\t') {
            i += 1;
        }
        if i >= chars.len() || chars[i] != '=' {
            return Err(format!("expected `=` after key `{key}`"));
        }
        i += 1;
        while i < chars.len() && (chars[i] == ' ' || chars[i] == '\t') {
            i += 1;
        }
        let val = parse_value(&chars, &mut i)?;
        let full_key = if section.is_empty() {
            key
        } else {
            format!("{section}.{key}")
        };
        out.push((full_key, val));
    }
    Ok(out)
}

fn parse_key(chars: &[char], i: &mut usize) -> Result<String, String> {
    if *i >= chars.len() {
        return Err("unexpected EOF reading key".into());
    }
    if chars[*i] == '"' {
        parse_basic_string(chars, i)
    } else if chars[*i] == '\'' {
        parse_literal_string(chars, i)
    } else {
        let start = *i;
        while *i < chars.len() && (chars[*i].is_ascii_alphanumeric() || matches!(chars[*i], '_' | '-' | '.'))
        {
            *i += 1;
        }
        if *i == start {
            return Err(format!("unexpected character `{}` reading key", chars[*i]));
        }
        Ok(chars[start..*i].iter().collect())
    }
}

fn parse_value(chars: &[char], i: &mut usize) -> Result<String, String> {
    if *i + 2 < chars.len() && chars[*i] == '"' && chars[*i + 1] == '"' && chars[*i + 2] == '"' {
        *i += 3;
        if *i < chars.len() && chars[*i] == '\r' {
            *i += 1;
        }
        if *i < chars.len() && chars[*i] == '\n' {
            *i += 1;
        }
        let mut s = String::new();
        while *i < chars.len() {
            if *i + 2 < chars.len() && chars[*i] == '"' && chars[*i + 1] == '"' && chars[*i + 2] == '"' {
                *i += 3;
                return Ok(s);
            }
            if chars[*i] == '\\' {
                *i += 1;
                if *i >= chars.len() {
                    return Err("unterminated escape in multiline string".into());
                }
                match chars[*i] {
                    'n' => s.push('\n'),
                    'r' => s.push('\r'),
                    't' => s.push('\t'),
                    '"' => s.push('"'),
                    '\\' => s.push('\\'),
                    '\n' | '\r' => {
                        while *i < chars.len() && matches!(chars[*i], ' ' | '\t' | '\r' | '\n') {
                            *i += 1;
                        }
                        continue;
                    }
                    other => return Err(format!("invalid escape \\{other}")),
                }
                *i += 1;
            } else {
                if chars[*i] != '\r' {
                    s.push(chars[*i]);
                }
                *i += 1;
            }
        }
        Err("unterminated multiline basic string".into())
    } else if *i + 2 < chars.len() && chars[*i] == '\'' && chars[*i + 1] == '\'' && chars[*i + 2] == '\'' {
        *i += 3;
        if *i < chars.len() && chars[*i] == '\r' {
            *i += 1;
        }
        if *i < chars.len() && chars[*i] == '\n' {
            *i += 1;
        }
        let mut s = String::new();
        while *i < chars.len() {
            if *i + 2 < chars.len() && chars[*i] == '\'' && chars[*i + 1] == '\'' && chars[*i + 2] == '\'' {
                *i += 3;
                return Ok(s);
            }
            if chars[*i] != '\r' {
                s.push(chars[*i]);
            }
            *i += 1;
        }
        Err("unterminated multiline literal string".into())
    } else if *i < chars.len() && chars[*i] == '"' {
        parse_basic_string(chars, i)
    } else if *i < chars.len() && chars[*i] == '\'' {
        parse_literal_string(chars, i)
    } else {
        Err("expected string value".into())
    }
}

fn parse_basic_string(chars: &[char], i: &mut usize) -> Result<String, String> {
    *i += 1;
    let mut s = String::new();
    while *i < chars.len() {
        let c = chars[*i];
        if c == '"' {
            *i += 1;
            return Ok(s);
        }
        if c == '\n' {
            return Err("newline inside single-line string".into());
        }
        if c == '\\' {
            *i += 1;
            if *i >= chars.len() {
                return Err("unterminated escape".into());
            }
            match chars[*i] {
                'n' => s.push('\n'),
                'r' => s.push('\r'),
                't' => s.push('\t'),
                '"' => s.push('"'),
                '\\' => s.push('\\'),
                other => return Err(format!("invalid escape \\{other}")),
            }
        } else {
            s.push(c);
        }
        *i += 1;
    }
    Err("unterminated basic string".into())
}

fn parse_literal_string(chars: &[char], i: &mut usize) -> Result<String, String> {
    *i += 1;
    let start = *i;
    while *i < chars.len() {
        if chars[*i] == '\'' {
            let s: String = chars[start..*i].iter().collect();
            *i += 1;
            return Ok(s);
        }
        if chars[*i] == '\n' {
            return Err("newline inside literal string".into());
        }
        *i += 1;
    }
    Err("unterminated literal string".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lang_dir() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content/lang")
    }

    #[test]
    fn loads_all_toml_bundles_cleanly_and_fixes_multiline_keys() {
        let msgs = Messages::load_dir(&lang_dir()).unwrap();
        assert!(msgs.validate().is_empty(), "{:?}", msgs.validate());
        assert!(msgs.shared_count() > 300);
        assert_eq!(
            msgs.bundle_names(),
            vec![
                "bedwars",
                "bridge",
                "buildbattle",
                "lobby",
                "minigame",
                "pvp",
                "pvpui",
                "skywars",
                "tntrun"
            ]
        );

        // Previously truncated multiline keys in Java .properties are now complete.
        let party_none = msgs.raw("party.menu.none").unwrap();
        assert!(party_none.contains("파티에 속해있지 않습니다."));
        assert!(party_none.contains("비밀번호로도 참가할 수 있습니다."));
        assert!(party_none.contains("파티장 이름(과 비밀번호)"));

        let quest_active = msgs.raw("quest.entry.active").unwrap();
        assert!(quest_active.contains("<progress>/<goal>"));
        assert!(quest_active.contains("<rewards>"));

        let help_lobby = msgs.raw_in("lobby", "help.body").unwrap();
        assert!(help_lobby.contains("/cosmetics"));
        assert!(help_lobby.contains("/party"));

        let help_friend = msgs.raw("friend.help").unwrap();
        assert!(help_friend.contains("/친구 차단"));
    }

    #[test]
    fn an_older_language_directory_lacks_no_text_and_keys_are_never_shown() {
        let dir = std::env::temp_dir().join(format!("meteus-old-lang-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("lobby.toml"), "\"menu.games\" = \"<yellow>내 게임\"\n").unwrap();
        let old = Messages::load_dir(&dir).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(old.get_in("lobby", "menu.games", &[]).plain(), "내 게임");
        let new = Messages::load_dir(&lang_dir()).unwrap();
        assert_eq!(
            old.get_in("lobby", "menu.party", &[]),
            new.get_in("lobby", "menu.party", &[])
        );
        assert_eq!(old.get("sidebar.title", &[]), new.get("sidebar.title", &[]));

        // Asked for in the wrong place it is still found; what does not exist is empty.
        assert_eq!(new.get("menu.games", &[]), new.get_in("lobby", "menu.games", &[]));
        assert_eq!(new.get("no.such.key", &[]).plain(), "");
        assert_eq!(new.get_in("lobby", "no.such.key", &[]).plain(), "");
    }

    #[test]
    fn brand_placeholder_renders_in_ban_and_kick_screens_and_args_stay_unparsed() {
        let msgs = Messages::load_dir(&lang_dir()).unwrap();
        let banned = msgs.get(
            "login.banned",
            &[
                ("reason", Placeholder::text("<red>핵 사용")),
                ("remaining", Placeholder::text("7일")),
            ],
        );
        let plain = banned.plain();
        assert!(plain.contains("METEUS"), "expected <brand> substituted: {plain}");
        assert!(!plain.contains("<brand>"), "literal <brand> leaked: {plain}");
        assert!(
            plain.contains("<red>핵 사용"),
            "player reason must remain unparsed: {plain}"
        );

        let kicked = msgs.get("punish.kick-screen", &[("reason", Placeholder::text("테스트"))]);
        assert!(kicked.plain().contains("METEUS"));
        assert!(!kicked.plain().contains("<brand>"));
    }
}
