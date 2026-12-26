//! Text components (`net.minecraft.network.chat.Component`) with builders and the network
//! NBT form for every supported protocol (1.20.3+ sends components as NBT).
//!
//! Field names follow the protocol: before 1.21.5 (770) `clickEvent`/`hoverEvent` with a
//! `value`/`contents` payload, from 1.21.5 `click_event`/`hover_event` with typed fields.

use mc_nbt::{Compound, List, Tag};

pub mod korean;
pub mod layout;
mod lines;
pub mod minimessage;

/// First protocol with the 1.21.5 component field names.
const SNAKE_CASE_EVENTS: i32 = 770;
/// First protocol with 1.21.9+ `object` player head text components.
const PLAYER_HEAD_OBJECT: i32 = 773;
/// First protocol with a shadow colour in the style (1.21.4).
const SHADOW_COLOR: i32 = 769;

/// The 16 legacy colours, in `ChatFormatting` order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Named {
    Black,
    DarkBlue,
    DarkGreen,
    DarkAqua,
    DarkRed,
    DarkPurple,
    Gold,
    Gray,
    DarkGray,
    Blue,
    Green,
    Aqua,
    Red,
    LightPurple,
    Yellow,
    White,
}

impl Named {
    pub const ALL: [Named; 16] = [
        Named::Black,
        Named::DarkBlue,
        Named::DarkGreen,
        Named::DarkAqua,
        Named::DarkRed,
        Named::DarkPurple,
        Named::Gold,
        Named::Gray,
        Named::DarkGray,
        Named::Blue,
        Named::Green,
        Named::Aqua,
        Named::Red,
        Named::LightPurple,
        Named::Yellow,
        Named::White,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Named::Black => "black",
            Named::DarkBlue => "dark_blue",
            Named::DarkGreen => "dark_green",
            Named::DarkAqua => "dark_aqua",
            Named::DarkRed => "dark_red",
            Named::DarkPurple => "dark_purple",
            Named::Gold => "gold",
            Named::Gray => "gray",
            Named::DarkGray => "dark_gray",
            Named::Blue => "blue",
            Named::Green => "green",
            Named::Aqua => "aqua",
            Named::Red => "red",
            Named::LightPurple => "light_purple",
            Named::Yellow => "yellow",
            Named::White => "white",
        }
    }

    /// RGB value of the colour (`ChatFormatting.getColor`).
    pub fn rgb(self) -> u32 {
        [
            0x000000, 0x0000AA, 0x00AA00, 0x00AAAA, 0xAA0000, 0xAA00AA, 0xFFAA00, 0xAAAAAA, 0x555555,
            0x5555FF, 0x55FF55, 0x55FFFF, 0xFF5555, 0xFF55FF, 0xFFFF55, 0xFFFFFF,
        ][self as usize]
    }

    pub fn from_name(s: &str) -> Option<Named> {
        Named::ALL.into_iter().find(|n| n.name() == s)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Color {
    Named(Named),
    Rgb(u32),
}

impl Color {
    /// Network form: the legacy name, or `#RRGGBB`.
    pub fn serialize(self) -> String {
        match self {
            Color::Named(n) => n.name().to_owned(),
            Color::Rgb(v) => format!("#{:06X}", v & 0xFF_FFFF),
        }
    }
}

impl From<Named> for Color {
    fn from(n: Named) -> Self {
        Color::Named(n)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum ClickEvent {
    OpenUrl(String),
    RunCommand(String),
    SuggestCommand(String),
    ChangePage(i32),
    CopyToClipboard(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum HoverEvent {
    ShowText(Box<Component>),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Style {
    pub color: Option<Color>,
    /// ARGB of the text shadow; clients before 1.21.4 keep the usual one.
    pub shadow: Option<u32>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underlined: Option<bool>,
    pub strikethrough: Option<bool>,
    pub obfuscated: Option<bool>,
    pub click: Option<ClickEvent>,
    pub hover: Option<HoverEvent>,
    pub insertion: Option<String>,
    pub font: Option<String>,
}

impl Style {
    pub fn is_empty(&self) -> bool {
        *self == Style::default()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Content {
    Text(String),
    Translatable {
        key: String,
        fallback: Option<String>,
        with: Vec<Component>,
    },
    /// Player head inline object component (`1.21.9+`, `>= 773`), with text fallback on `< 773`.
    PlayerHead {
        name: Option<String>,
        uuid: Option<[i32; 4]>,
        /// The `textures` profile property (base64), unsigned.
        texture: Option<String>,
        hat: bool,
        fallback: String,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Component {
    pub content: Content,
    pub style: Style,
    pub extra: Vec<Component>,
}

impl Component {
    pub fn text(s: impl Into<String>) -> Self {
        Self {
            content: Content::Text(s.into()),
            style: Style::default(),
            extra: Vec::new(),
        }
    }

    /// `Component.empty()`.
    pub fn empty() -> Self {
        Self::text("")
    }

    pub fn translatable(key: impl Into<String>, with: Vec<Component>) -> Self {
        Self {
            content: Content::Translatable {
                key: key.into(),
                fallback: None,
                with,
            },
            style: Style::default(),
            extra: Vec::new(),
        }
    }

    /// Inline player head component (`1.21.9+` object component, text fallback on `< 773`).
    pub fn player_head(name: impl Into<String>, hat: bool, fallback: impl Into<String>) -> Self {
        Self {
            content: Content::PlayerHead {
                name: Some(name.into()),
                uuid: None,
                texture: None,
                hat,
                fallback: fallback.into(),
            },
            style: Style::default(),
            extra: Vec::new(),
        }
    }

    /// A head that shows a skin texture without a player behind it (nothing on `< 773`).
    pub fn textured_head(texture: impl Into<String>) -> Self {
        Self {
            content: Content::PlayerHead {
                name: None,
                uuid: None,
                texture: Some(texture.into()),
                hat: true,
                fallback: String::new(),
            },
            style: Style::default(),
            extra: Vec::new(),
        }
    }

    pub fn color(mut self, c: impl Into<Color>) -> Self {
        self.style.color = Some(c.into());
        self
    }
    pub fn shadow(mut self, argb: u32) -> Self {
        self.style.shadow = Some(argb);
        self
    }
    pub fn bold(mut self, b: bool) -> Self {
        self.style.bold = Some(b);
        self
    }
    pub fn italic(mut self, b: bool) -> Self {
        self.style.italic = Some(b);
        self
    }
    pub fn underlined(mut self, b: bool) -> Self {
        self.style.underlined = Some(b);
        self
    }
    pub fn strikethrough(mut self, b: bool) -> Self {
        self.style.strikethrough = Some(b);
        self
    }
    pub fn obfuscated(mut self, b: bool) -> Self {
        self.style.obfuscated = Some(b);
        self
    }
    pub fn click(mut self, e: ClickEvent) -> Self {
        self.style.click = Some(e);
        self
    }
    pub fn hover(mut self, text: Component) -> Self {
        self.style.hover = Some(HoverEvent::ShowText(Box::new(text)));
        self
    }
    pub fn append(mut self, c: Component) -> Self {
        self.extra.push(c);
        self
    }

    /// Concatenated literal text (translatable parts as their key), for logs and tests.
    pub fn plain(&self) -> String {
        let mut s = String::new();
        self.plain_into(&mut s);
        s
    }

    fn plain_into(&self, out: &mut String) {
        match &self.content {
            Content::Text(t) => out.push_str(t),
            Content::Translatable { key, .. } => out.push_str(key),
            Content::PlayerHead { fallback, .. } => out.push_str(fallback),
        }
        for e in &self.extra {
            e.plain_into(out);
        }
    }

    /// Network NBT for `protocol`. A plain unstyled text without children is a string tag,
    /// as vanilla writes it.
    pub fn to_nbt(&self, protocol: i32) -> Tag {
        if let Content::Text(t) = &self.content
            && self.style.is_empty()
            && self.extra.is_empty()
        {
            return Tag::String(t.clone());
        }
        Tag::Compound(self.compound(protocol))
    }

    /// Always a compound (list elements must share one tag type).
    fn compound(&self, protocol: i32) -> Compound {
        let mut c = Compound::new();
        match &self.content {
            Content::Text(t) => {
                c.insert("text", t.as_str());
            }
            Content::Translatable { key, fallback, with } => {
                c.insert("translate", key.as_str());
                if let Some(f) = fallback {
                    c.insert("fallback", f.as_str());
                }
                if !with.is_empty() {
                    c.insert("with", compound_list(with, protocol));
                }
            }
            Content::PlayerHead {
                name,
                uuid,
                texture,
                hat,
                fallback,
            } => {
                if protocol >= PLAYER_HEAD_OBJECT {
                    c.insert("type", "object");
                    c.insert("object", "player");
                    let mut player = Compound::new();
                    if let Some(n) = name {
                        player.insert("name", n.as_str());
                    }
                    if let Some(id) = uuid {
                        player.insert("id", Tag::IntArray(id.to_vec()));
                    }
                    if let Some(value) = texture {
                        let mut property = Compound::new();
                        property.insert("name", "textures");
                        property.insert("value", value.as_str());
                        let mut properties = List::new();
                        properties.push(Tag::Compound(property));
                        player.insert("properties", properties);
                    }
                    c.insert("player", player);
                    c.insert("hat", *hat as i8);
                } else {
                    c.insert("text", fallback.as_str());
                }
            }
        }
        let s = &self.style;
        if let Some(col) = s.color {
            c.insert("color", col.serialize());
        }
        if let Some(argb) = s.shadow.filter(|_| protocol >= SHADOW_COLOR) {
            c.insert("shadow_color", argb as i32);
        }
        for (k, v) in [
            ("bold", s.bold),
            ("italic", s.italic),
            ("underlined", s.underlined),
            ("strikethrough", s.strikethrough),
            ("obfuscated", s.obfuscated),
        ] {
            if let Some(b) = v {
                c.insert(k, b as i8);
            }
        }
        let modern = protocol >= SNAKE_CASE_EVENTS;
        if let Some(e) = &s.click {
            let mut ev = Compound::new();
            let (action, field, value): (&str, &str, Tag) = match e {
                ClickEvent::OpenUrl(u) => (
                    "open_url",
                    if modern { "url" } else { "value" },
                    u.as_str().into(),
                ),
                ClickEvent::RunCommand(v) => (
                    "run_command",
                    if modern { "command" } else { "value" },
                    v.as_str().into(),
                ),
                ClickEvent::SuggestCommand(v) => (
                    "suggest_command",
                    if modern { "command" } else { "value" },
                    v.as_str().into(),
                ),
                ClickEvent::ChangePage(p) => {
                    if modern {
                        ("change_page", "page", (*p).into())
                    } else {
                        ("change_page", "value", p.to_string().into())
                    }
                }
                ClickEvent::CopyToClipboard(v) => ("copy_to_clipboard", "value", v.as_str().into()),
            };
            ev.insert("action", action);
            ev.insert(field, value);
            c.insert(if modern { "click_event" } else { "clickEvent" }, ev);
        }
        if let Some(HoverEvent::ShowText(t)) = &s.hover {
            let mut ev = Compound::new();
            ev.insert("action", "show_text");
            ev.insert(if modern { "value" } else { "contents" }, t.to_nbt(protocol));
            c.insert(if modern { "hover_event" } else { "hoverEvent" }, ev);
        }
        if let Some(i) = &s.insertion {
            c.insert("insertion", i.as_str());
        }
        if let Some(f) = &s.font {
            c.insert("font", f.as_str());
        }
        if !self.extra.is_empty() {
            c.insert("extra", compound_list(&self.extra, protocol));
        }
        c
    }
}

/// JSON text (1.20.3/4 item names and lore are JSON strings inside NBT).
pub fn tag_to_json(t: &Tag) -> String {
    let mut out = String::new();
    json_into(t, &mut out);
    out
}

fn json_string(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

fn json_into(t: &Tag, out: &mut String) {
    match t {
        // Text components only use bytes for boolean style flags.
        Tag::Byte(b) => out.push_str(if *b != 0 { "true" } else { "false" }),
        Tag::Short(v) => out.push_str(&v.to_string()),
        Tag::Int(v) => out.push_str(&v.to_string()),
        Tag::Long(v) => out.push_str(&v.to_string()),
        Tag::Float(v) => out.push_str(&v.to_string()),
        Tag::Double(v) => out.push_str(&v.to_string()),
        Tag::String(s) => json_string(s, out),
        Tag::List(l) => {
            out.push('[');
            for (i, e) in l.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                json_into(e, out);
            }
            out.push(']');
        }
        Tag::Compound(c) => {
            out.push('{');
            for (i, (k, v)) in c.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                json_string(k, out);
                out.push(':');
                json_into(v, out);
            }
            out.push('}');
        }
        Tag::ByteArray(a) => {
            out.push('[');
            for (i, v) in a.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&v.to_string());
            }
            out.push(']');
        }
        Tag::IntArray(a) => {
            out.push('[');
            for (i, v) in a.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&v.to_string());
            }
            out.push(']');
        }
        Tag::LongArray(a) => {
            out.push('[');
            for (i, v) in a.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&v.to_string());
            }
            out.push(']');
        }
    }
}

impl Component {
    /// JSON form for `protocol` (same structure as the NBT form).
    pub fn to_json(&self, protocol: i32) -> String {
        tag_to_json(&self.to_nbt(protocol))
    }
}

fn compound_list(items: &[Component], protocol: i32) -> List {
    let mut l = List::new();
    for i in items {
        l.push(Tag::Compound(i.compound(protocol)));
    }
    l
}

impl From<&str> for Component {
    fn from(s: &str) -> Self {
        Component::text(s)
    }
}

impl From<String> for Component {
    fn from(s: String) -> Self {
        Component::text(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_text_is_a_string_tag() {
        assert_eq!(Component::text("hi").to_nbt(774), Tag::String("hi".into()));
    }

    #[test]
    fn click_event_field_names_follow_protocol() {
        let c = Component::text("x").click(ClickEvent::SuggestCommand("/a".into()));
        let old = c.to_nbt(769).to_string();
        let new = c.to_nbt(770).to_string();
        assert!(old.contains("clickEvent") && old.contains("value"), "{old}");
        assert!(new.contains("click_event") && new.contains("command"), "{new}");
    }

    #[test]
    fn json_form() {
        let c = Component::text("a\"b").color(Named::Red).bold(true);
        assert_eq!(c.to_json(765), r#"{"text":"a\"b","color":"red","bold":true}"#);
    }

    #[test]
    fn colors_serialize() {
        assert_eq!(Color::Rgb(0x12ab).serialize(), "#0012AB");
        assert_eq!(Color::Named(Named::DarkGray).serialize(), "dark_gray");
        assert_eq!(Named::from_name("gold"), Some(Named::Gold));
    }

    #[test]
    fn player_head_object_on_773_plus_and_fallback_below() {
        let head = Component::player_head("Notch", true, "[Notch]");
        let modern = head.to_nbt(773).to_string();
        assert!(modern.contains("object") && modern.contains("Notch"), "{modern}");
        let latest = head.to_nbt(774).to_string();
        assert!(latest.contains("object") && latest.contains("Notch"), "{latest}");
        let old = head.to_nbt(772).to_string();
        assert!(old.contains("[Notch]") && !old.contains("object"), "{old}");
        let legacy = head.to_nbt(765).to_string();
        assert!(
            legacy.contains("[Notch]") && !legacy.contains("object"),
            "{legacy}"
        );
    }

    #[test]
    fn a_textured_head_and_shadow_only_go_to_clients_that_know_them() {
        let head = Component::text("")
            .shadow(0xFFFF_FFFF)
            .append(Component::textured_head("e30="));
        assert_eq!(
            head.to_json(773),
            r#"{"text":"","shadow_color":-1,"extra":[{"type":"object","object":"player","player":{"properties":[{"name":"textures","value":"e30="}]},"hat":true}]}"#
        );
        assert_eq!(
            head.to_json(772),
            r#"{"text":"","shadow_color":-1,"extra":[{"text":""}]}"#
        );
        assert_eq!(head.to_json(768), r#"{"text":"","extra":[{"text":""}]}"#);
    }

    #[test]
    fn json_preserves_int_array_values() {
        let mut c = mc_nbt::Compound::new();
        c.insert("id", Tag::IntArray(vec![1, -2, 3]));
        let json = tag_to_json(&Tag::Compound(c));
        assert_eq!(json, r#"{"id":[1,-2,3]}"#);
    }
}
