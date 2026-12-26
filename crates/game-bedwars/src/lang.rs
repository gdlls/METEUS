//! Player-facing BedWars texts from `content/bedwars/data/Languages/messages_en.yml` (the Korean
//! BedWars1058 language file) and the shared `content/lang/bedwars.toml` bundle.

use mc_text::{Component, Named};
use meteus_hub::runtime::SharedHub;
use meteus_sim::instance::Instance;
use platform_ui::lang::Messages;
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, OnceLock};

/// Flattened language file: nested keys joined with `.`, list entries joined with newlines.
#[derive(Clone, Debug, Default)]
pub struct Lang {
    map: HashMap<String, String>,
}

impl Lang {
    pub fn load(path: &Path) -> std::io::Result<Self> {
        Ok(Self::parse(&std::fs::read_to_string(path)?))
    }

    /// Reads the YAML forms the file uses: plain, quoted (folded over lines) and `|` block
    /// scalars, nested maps and lists of scalars.
    pub fn parse(input: &str) -> Self {
        let lines: Vec<&str> = input.lines().collect();
        let mut map: HashMap<String, String> = HashMap::new();
        let mut path: Vec<(usize, String)> = Vec::new();
        let mut i = 0;
        while i < lines.len() {
            let line = lines[i];
            i += 1;
            let text = line.trim_start();
            if text.is_empty() || text.starts_with('#') {
                continue;
            }
            let indent = line.len() - text.len();
            if text == "-" || text.starts_with("- ") {
                while path.last().is_some_and(|(at, _)| *at > indent) {
                    path.pop();
                }
                let value = scalar(text[1..].trim_start(), indent, &lines, &mut i);
                let key = joined(&path);
                map.entry(key)
                    .and_modify(|v| {
                        v.push('\n');
                        v.push_str(&value);
                    })
                    .or_insert(value);
                continue;
            }
            let Some((key, rest)) = split_key(text) else {
                continue;
            };
            while path.last().is_some_and(|(at, _)| *at >= indent) {
                path.pop();
            }
            path.push((indent, key.to_owned()));
            if !rest.is_empty() {
                let value = scalar(rest, indent, &lines, &mut i);
                map.insert(joined(&path), value);
            }
        }
        Self { map }
    }

    pub fn raw(&self, key: &str) -> Option<&str> {
        self.map.get(key).map(String::as_str)
    }

    /// The message with `{name}` arguments and `{prefix}` filled in; empty if missing.
    pub fn text(&self, key: &str, args: &[(&str, &str)]) -> String {
        let Some(raw) = self.raw(key) else {
            return platform_ui::lang::missing("bedwars messages_en.yml", key).plain();
        };
        let mut out = raw.to_owned();
        if out.contains("{prefix}") {
            out = out.replace("{prefix}", self.raw("prefix").unwrap_or(""));
        }
        for (name, value) in args {
            out = out.replace(&format!("{{{name}}}"), value);
        }
        out
    }

    pub fn get(&self, key: &str, args: &[(&str, &str)]) -> Component {
        let shown = legacy(&self.text(key, args));
        if self.raw(key).is_some_and(mc_text::korean::has_open_particle) {
            return mc_text::korean::settle_component(shown);
        }
        shown
    }

    /// Shop display name without color placeholders.
    pub fn shop_item(&self, category: &str, content: &str, tier: &str) -> String {
        let key = format!("shop-items-messages.{category}.content-item-{content}-name");
        self.raw(&key)
            .map(|s| s.replace("{color}", "").replace("{tier}", tier))
            .unwrap_or_else(|| content.to_owned())
    }
}

/// The lines of a list entry that hold no placeholders and are not empty.
pub fn description(key: &str) -> Vec<Component> {
    lang()
        .raw(key)
        .unwrap_or("")
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.contains('{'))
        .map(legacy)
        .collect()
}

fn joined(path: &[(usize, String)]) -> String {
    path.iter().map(|(_, k)| k.as_str()).collect::<Vec<_>>().join(".")
}

fn split_key(text: &str) -> Option<(&str, &str)> {
    if let Some(at) = text.find(": ") {
        return Some((unquote_key(&text[..at]), text[at + 2..].trim()));
    }
    text.trim_end().strip_suffix(':').map(|k| (unquote_key(k), ""))
}

fn unquote_key(k: &str) -> &str {
    k.trim_matches(|c| c == '\'' || c == '"')
}

fn scalar(first: &str, indent: usize, lines: &[&str], i: &mut usize) -> String {
    if first.starts_with('|') {
        let mut block: Vec<&str> = Vec::new();
        while *i < lines.len() {
            let line = lines[*i];
            let text = line.trim_start();
            if !text.is_empty() && line.len() - text.len() <= indent {
                break;
            }
            block.push(line);
            *i += 1;
        }
        let strip = block
            .iter()
            .filter(|l| !l.trim().is_empty())
            .map(|l| l.len() - l.trim_start().len())
            .min()
            .unwrap_or(0);
        while block.last().is_some_and(|l| l.trim().is_empty()) {
            block.pop();
        }
        return block
            .iter()
            .map(|l| l.get(strip..).unwrap_or(""))
            .collect::<Vec<_>>()
            .join("\n");
    }
    for quote in ['\'', '"'] {
        if let Some(body) = first.strip_prefix(quote) {
            let mut acc = body.to_owned();
            while !closed(&acc, quote) && *i < lines.len() {
                acc.push(' ');
                acc.push_str(lines[*i].trim());
                *i += 1;
            }
            let acc = acc.trim_end();
            let acc = acc.strip_suffix(quote).unwrap_or(acc);
            return if quote == '\'' {
                acc.replace("''", "'")
            } else {
                acc.replace("\\ ", "").replace("\\n", "\n").replace("\\\"", "\"")
            };
        }
    }
    first.to_owned()
}

/// Whether a quoted scalar (without its opening quote) reached its closing quote.
fn closed(acc: &str, quote: char) -> bool {
    let tail = acc.trim_end().chars().rev();
    if quote == '\'' {
        tail.take_while(|c| *c == '\'').count() % 2 == 1
    } else {
        let mut tail = tail;
        tail.next() == Some('"') && tail.next() != Some('\\')
    }
}

/// Converts legacy `&`/`§` color codes.
pub fn legacy(text: &str) -> Component {
    let mut out = Component::empty();
    let mut color: Option<Named> = None;
    let (mut bold, mut italic) = (false, false);
    let mut run = String::new();
    let flush = |out: &mut Component, run: &mut String, color: Option<Named>, bold: bool, italic: bool| {
        if run.is_empty() {
            return;
        }
        let mut c = Component::text(std::mem::take(run));
        if let Some(color) = color {
            c = c.color(color);
        }
        if bold {
            c = c.bold(true);
        }
        if italic {
            c = c.italic(true);
        }
        *out = std::mem::replace(out, Component::empty()).append(c);
    };
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        let code = (ch == '&' || ch == '§')
            .then(|| chars.peek().map(|c| c.to_ascii_lowercase()))
            .flatten()
            .filter(|c| c.is_ascii_hexdigit() || "klmnor".contains(*c));
        let Some(code) = code else {
            run.push(ch);
            continue;
        };
        chars.next();
        flush(&mut out, &mut run, color, bold, italic);
        match code {
            'l' => bold = true,
            'o' => italic = true,
            'k' | 'm' | 'n' => {}
            'r' => (color, bold, italic) = (None, false, false),
            _ => (color, bold, italic) = (named(code), false, false),
        }
    }
    flush(&mut out, &mut run, color, bold, italic);
    out
}

fn named(code: char) -> Option<Named> {
    let name = match code {
        '0' => "black",
        '1' => "dark_blue",
        '2' => "dark_green",
        '3' => "dark_aqua",
        '4' => "dark_red",
        '5' => "dark_purple",
        '6' => "gold",
        '7' => "gray",
        '8' => "dark_gray",
        '9' => "blue",
        'a' => "green",
        'b' => "aqua",
        'c' => "red",
        'd' => "light_purple",
        'e' => "yellow",
        _ => "white",
    };
    Named::from_name(name)
}

/// The BedWars language file of the loaded content (empty when it cannot be read).
pub fn lang() -> &'static Lang {
    static LANG: OnceLock<Lang> = OnceLock::new();
    LANG.get_or_init(|| {
        let path = crate::content::BedWarsContent::content_root().join("data/Languages/messages_en.yml");
        Lang::load(&path).unwrap_or_else(|e| {
            tracing::warn!("bedwars language file {}: {e}", path.display());
            Lang::default()
        })
    })
}

/// The shared MiniMessage bundles: the hub's, or the content folder's without a hub.
pub fn messages(inst: &Instance) -> Option<Arc<Messages>> {
    if let Some(hub) = inst.service::<SharedHub>() {
        return Some(hub.lock().messages.clone());
    }
    static LOCAL: OnceLock<Option<Arc<Messages>>> = OnceLock::new();
    LOCAL
        .get_or_init(|| {
            let dir = crate::content::BedWarsContent::content_root().join("../lang");
            Messages::load_dir(&dir).ok().map(Arc::new)
        })
        .clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_quoted_folded_block_and_nested_entries() {
        let l = Lang::parse(
            "prefix: '&8[B] '\na: '{prefix}&c하나\n  둘'\nb: |2\n\n  &f셋\n  넷\nc:\n  d:\n  - '&7x'\n  - y\n  e: \"q\\nr\"\nf: 끝\n",
        );
        assert_eq!(l.text("a", &[]), "&8[B] &c하나 둘");
        assert_eq!(l.raw("b"), Some("\n&f셋\n넷"));
        assert_eq!(l.raw("c.d"), Some("&7x\ny"));
        assert_eq!(l.raw("c.e"), Some("q\nr"));
        assert_eq!(l.raw("f"), Some("끝"));
        assert_eq!(l.get("a", &[]).plain(), "[B] 하나 둘");
    }

    #[test]
    fn language_file_covers_every_shop_item_and_used_message() {
        let l = lang();
        let c = crate::content::BedWarsContent::load().unwrap();
        for cat in &c.shop.categories {
            for item in &cat.items {
                let name = l.shop_item(&cat.id, &item.id, "I");
                assert_ne!(name, item.id, "{}", item.path);
                assert!(!name.contains('{'), "{name}");
            }
            assert!(
                l.raw(&format!("shop-items-messages.{}.category-item-name", cat.id))
                    .is_some()
            );
        }
        for key in crate::USED_LANG_KEYS {
            assert!(l.raw(key).is_some(), "missing language key {key}");
        }
    }

    /// Every key next to a `lang()` or `tell(` in the sources, so that a new one cannot be
    /// forgotten.
    #[test]
    fn every_message_named_in_the_sources_exists() {
        let l = lang();
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut checked = 0;
        for file in std::fs::read_dir(dir).unwrap() {
            let source = std::fs::read_to_string(file.unwrap().path()).unwrap();
            let code = source.split("#[cfg(test)]\nmod ").next().unwrap();
            for at in ["lang()", " tell("]
                .iter()
                .flat_map(|call| code.match_indices(call))
            {
                let call = &code[at.0..];
                let call = &call[..call.find(';').unwrap_or(call.len())];
                let key = call.split('"').nth(1).unwrap_or("");
                let is_key = key.contains(['-', '.'])
                    && key
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"-.{}_".contains(&b));
                // Parts in braces are only known at run time.
                if is_key && !key.contains('{') {
                    checked += 1;
                    assert!(l.raw(key).is_some(), "missing language key {key}");
                }
            }
        }
        assert!(checked > 30, "only {checked} keys found");
    }
}
