//! MiniMessage parser converting Kyori-style markup (`<red>`, `<#FFB908>`, `<bold>`,
//! `<gradient:#A:#B>`, `<click:...>`, `<hover:...>`, custom colour aliases, and safe
//! unparsed/component placeholders) into [`Component`].

use crate::{ClickEvent, Color, Component, Named, Style};
use std::collections::HashMap;

/// Substitution value for `<name>` placeholders inside templates.
#[derive(Clone, Debug)]
pub enum Placeholder {
    /// Unparsed literal string: MiniMessage-like tags inside are never interpreted.
    Text(String),
    /// Pre-built component that inherits surrounding text formatting when unset.
    Component(Component),
}

impl Placeholder {
    pub fn text(s: impl ToString) -> Self {
        Self::Text(s.to_string())
    }

    pub fn comp(c: Component) -> Self {
        Self::Component(c)
    }
}

/// Shared custom styling context (`tag.*` colour names and shared component placeholders).
#[derive(Clone, Debug, Default)]
pub struct MiniContext {
    pub colors: HashMap<String, Color>,
    pub shared: HashMap<String, Placeholder>,
}

impl MiniContext {
    /// Parses a MiniMessage string with `self` shared tags plus per-call `args`.
    pub fn parse(&self, input: &str, args: &[(&str, Placeholder)]) -> Component {
        parse_with(input, self, args)
    }
}

/// Parses MiniMessage with no custom aliases or arguments.
pub fn parse(input: &str) -> Component {
    parse_with(input, &MiniContext::default(), &[])
}

/// Parses MiniMessage using `ctx` and `args`.
pub fn parse_with(input: &str, ctx: &MiniContext, args: &[(&str, Placeholder)]) -> Component {
    let mut stack: Vec<Frame> = Vec::new();
    let mut parts: Vec<Component> = Vec::new();
    let bytes = input.as_bytes();
    let mut i = 0;
    let mut lit_start = 0;

    let flush_lit = |from: usize, to: usize, stack: &mut [Frame], parts: &mut Vec<Component>| {
        if from < to {
            push_text(&input[from..to], stack, parts);
        }
    };

    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 1 < bytes.len() && (bytes[i + 1] == b'<' || bytes[i + 1] == b'\\') {
            flush_lit(lit_start, i, &mut stack, &mut parts);
            let ch = &input[i + 1..i + 2];
            push_text(ch, &mut stack, &mut parts);
            i += 2;
            lit_start = i;
            continue;
        }
        if bytes[i] == b'<'
            && let Some(end) = find_tag_end(input, i + 1)
        {
            let tag = &input[i + 1..end];
            if !tag.is_empty()
                && let Some(handled) =
                    try_apply_tag(tag, &input[lit_start..i], &mut stack, &mut parts, ctx, args)
            {
                if !handled {
                    // Unknown placeholder/tag: leave literal text intact.
                    flush_lit(lit_start, end + 1, &mut stack, &mut parts);
                }
                i = end + 1;
                lit_start = i;
                continue;
            }
        }
        i += 1;
    }
    flush_lit(lit_start, bytes.len(), &mut stack, &mut parts);
    while let Some(frame) = stack.pop() {
        if let FrameKind::Gradient { stops, collected } = frame.kind {
            for gp in apply_gradient(&stops, collected) {
                emit_component(gp, &mut stack, &mut parts);
            }
        }
    }

    collapse(parts)
}

#[derive(Clone, Debug)]
struct Frame {
    tag: String,
    kind: FrameKind,
}

#[derive(Clone, Debug)]
enum FrameKind {
    Style(Style),
    Gradient {
        stops: Vec<Color>,
        collected: Vec<Component>,
    },
}

fn find_tag_end(s: &str, from: usize) -> Option<usize> {
    let mut in_sq = false;
    let mut in_dq = false;
    let bytes = s.as_bytes();
    let mut idx = from;
    while idx < bytes.len() {
        let b = bytes[idx];
        if b == b'\\' && idx + 1 < bytes.len() {
            idx += 2;
            continue;
        }
        if b == b'\'' && !in_dq {
            in_sq = !in_sq;
        } else if b == b'"' && !in_sq {
            in_dq = !in_dq;
        } else if b == b'>' && !in_sq && !in_dq {
            return Some(idx);
        } else if b == b'\n' && !in_sq && !in_dq {
            return None;
        }
        idx += 1;
    }
    None
}

fn current_style(stack: &[Frame]) -> Style {
    let mut out = Style::default();
    for f in stack {
        if let FrameKind::Style(s) = &f.kind {
            merge_style(&mut out, s);
        }
    }
    out
}

fn merge_style(dst: &mut Style, src: &Style) {
    if src.color.is_some() {
        dst.color = src.color;
    }
    if src.bold.is_some() {
        dst.bold = src.bold;
    }
    if src.italic.is_some() {
        dst.italic = src.italic;
    }
    if src.underlined.is_some() {
        dst.underlined = src.underlined;
    }
    if src.strikethrough.is_some() {
        dst.strikethrough = src.strikethrough;
    }
    if src.obfuscated.is_some() {
        dst.obfuscated = src.obfuscated;
    }
    if src.click.is_some() {
        dst.click = src.click.clone();
    }
    if src.hover.is_some() {
        dst.hover = src.hover.clone();
    }
    if src.insertion.is_some() {
        dst.insertion = src.insertion.clone();
    }
    if src.font.is_some() {
        dst.font = src.font.clone();
    }
}

fn emit_component(comp: Component, stack: &mut [Frame], parts: &mut Vec<Component>) {
    // If any outer frame is a Gradient buffer, push into the innermost gradient buffer;
    // otherwise push to `parts`.
    for f in stack.iter_mut().rev() {
        if let FrameKind::Gradient { collected, .. } = &mut f.kind {
            collected.push(comp);
            return;
        }
    }
    parts.push(comp);
}

fn push_text(text: &str, stack: &mut [Frame], parts: &mut Vec<Component>) {
    if text.is_empty() {
        return;
    }
    let style = current_style(stack);
    let c = Component {
        content: crate::Content::Text(text.to_owned()),
        style,
        extra: Vec::new(),
    };
    emit_component(c, stack, parts);
}

/// Returns `Some(true)` if tag was recognized & applied (preceding literal already flushed),
/// or `Some(false)` if unknown tag (caller should emit literal `<tag>`).
fn try_apply_tag(
    tag: &str,
    preceding_lit: &str,
    stack: &mut Vec<Frame>,
    parts: &mut Vec<Component>,
    ctx: &MiniContext,
    args: &[(&str, Placeholder)],
) -> Option<bool> {
    // Check explicit per-call args first, then shared component placeholders, then styling tags.
    let lookup_arg = args
        .iter()
        .rev()
        .find(|(k, _)| *k == tag)
        .map(|(_, v)| v)
        .or_else(|| ctx.shared.get(tag));

    if let Some(ph) = lookup_arg {
        push_text(preceding_lit, stack, parts);
        match ph {
            Placeholder::Text(s) => push_text(s, stack, parts),
            Placeholder::Component(comp) => {
                let mut c = comp.clone();
                let outer = current_style(stack);
                inherit_missing(&mut c.style, &outer);
                emit_component(c, stack, parts);
            }
        }
        return Some(true);
    }

    // Closing tag `</...>`
    if let Some(close) = tag.strip_prefix('/') {
        let close_norm = canonical_tag_name(close);
        if let Some(idx) = stack.iter().rposition(|f| f.tag == close_norm || f.tag == close) {
            push_text(preceding_lit, stack, parts);
            while stack.len() > idx {
                let frame = stack.pop().unwrap();
                if let FrameKind::Gradient { stops, collected } = frame.kind {
                    let grad_parts = apply_gradient(&stops, collected);
                    for gp in grad_parts {
                        emit_component(gp, stack, parts);
                    }
                }
            }
            return Some(true);
        }
        // Unmatched closing tag like `</yellow>` in non-strict templates: ignore tag cleanly.
        push_text(preceding_lit, stack, parts);
        return Some(true);
    }

    let lower = tag.to_ascii_lowercase();
    if lower == "reset" {
        push_text(preceding_lit, stack, parts);
        while let Some(frame) = stack.pop() {
            if let FrameKind::Gradient { stops, collected } = frame.kind {
                for gp in apply_gradient(&stops, collected) {
                    emit_component(gp, stack, parts);
                }
            }
        }
        return Some(true);
    }
    if lower == "newline" || lower == "br" {
        push_text(preceding_lit, stack, parts);
        push_text("\n", stack, parts);
        return Some(true);
    }

    // Hex color `<#RRGGBB>` or `<color:...>`
    if let Some(c) = parse_color(tag, &ctx.colors) {
        push_text(preceding_lit, stack, parts);
        stack.push(Frame {
            tag: canonical_tag_name(tag),
            kind: FrameKind::Style(Style {
                color: Some(c),
                ..Style::default()
            }),
        });
        return Some(true);
    }

    // Gradient `<gradient:#A:#B...>`
    if let Some(rest) = tag
        .strip_prefix("gradient:")
        .or_else(|| tag.strip_prefix("GRADIENT:"))
    {
        let stops: Vec<Color> = rest
            .split(':')
            .filter_map(|s| parse_color(s.trim(), &ctx.colors))
            .collect();
        if stops.len() >= 2 {
            push_text(preceding_lit, stack, parts);
            stack.push(Frame {
                tag: "gradient".into(),
                kind: FrameKind::Gradient {
                    stops,
                    collected: Vec::new(),
                },
            });
            return Some(true);
        }
    }

    // Formatting tags (`bold`, `b`, `!bold`, `bold:false`, etc.)
    if let Some((canon, st)) = parse_decoration(tag) {
        push_text(preceding_lit, stack, parts);
        stack.push(Frame {
            tag: canon,
            kind: FrameKind::Style(st),
        });
        return Some(true);
    }

    // `<click:action:value>`
    if let Some(rest) = tag.strip_prefix("click:")
        && let Some((act, val)) = rest.split_once(':')
    {
        let val = unquote(val);
        let ev = match act.to_ascii_lowercase().as_str() {
            "run_command" => Some(ClickEvent::RunCommand(val)),
            "suggest_command" => Some(ClickEvent::SuggestCommand(val)),
            "open_url" => Some(ClickEvent::OpenUrl(val)),
            "copy_to_clipboard" => Some(ClickEvent::CopyToClipboard(val)),
            "change_page" => val.parse::<i32>().ok().map(ClickEvent::ChangePage),
            _ => None,
        };
        if let Some(ce) = ev {
            push_text(preceding_lit, stack, parts);
            stack.push(Frame {
                tag: "click".into(),
                kind: FrameKind::Style(Style {
                    click: Some(ce),
                    ..Style::default()
                }),
            });
            return Some(true);
        }
    }

    // `<hover:show_text:'...'>`
    if let Some(rest) = tag.strip_prefix("hover:")
        && let Some((act, val)) = rest.split_once(':')
        && act.eq_ignore_ascii_case("show_text")
    {
        let inner = unquote(val);
        let hover_comp = parse_with(&inner, ctx, args);
        push_text(preceding_lit, stack, parts);
        stack.push(Frame {
            tag: "hover".into(),
            kind: FrameKind::Style(Style {
                hover: Some(crate::HoverEvent::ShowText(Box::new(hover_comp))),
                ..Style::default()
            }),
        });
        return Some(true);
    }

    Some(false)
}

fn canonical_tag_name(tag: &str) -> String {
    let base = tag.split(':').next().unwrap_or(tag).to_ascii_lowercase();
    match base.as_str() {
        "b" => "bold".into(),
        "i" => "italic".into(),
        "u" => "underlined".into(),
        "st" => "strikethrough".into(),
        "obf" => "obfuscated".into(),
        "grey" => "gray".into(),
        "dark_grey" => "dark_gray".into(),
        _ => base,
    }
}

fn parse_color(tag: &str, custom: &HashMap<String, Color>) -> Option<Color> {
    let raw = tag.strip_prefix("color:").unwrap_or(tag);
    if let Some(hex) = raw.strip_prefix('#')
        && hex.len() == 6
        && let Ok(v) = u32::from_str_radix(hex, 16)
    {
        return Some(Color::Rgb(v));
    }
    let norm = match raw.to_ascii_lowercase().as_str() {
        "grey" => "gray".to_owned(),
        "dark_grey" => "dark_gray".to_owned(),
        other => other.to_owned(),
    };
    Named::from_name(&norm)
        .map(Color::Named)
        .or_else(|| custom.get(&norm).copied())
}

fn parse_decoration(tag: &str) -> Option<(String, Style)> {
    let (neg, name) = if let Some(s) = tag.strip_prefix('!') {
        (true, s)
    } else if let Some((k, v)) = tag.split_once(':') {
        if v.eq_ignore_ascii_case("false") {
            (true, k)
        } else if v.eq_ignore_ascii_case("true") {
            (false, k)
        } else {
            return None;
        }
    } else {
        (false, tag)
    };
    let val = Some(!neg);
    let mut st = Style::default();
    let canon = match name.to_ascii_lowercase().as_str() {
        "bold" | "b" => {
            st.bold = val;
            "bold"
        }
        "italic" | "i" => {
            st.italic = val;
            "italic"
        }
        "underlined" | "u" => {
            st.underlined = val;
            "underlined"
        }
        "strikethrough" | "st" => {
            st.strikethrough = val;
            "strikethrough"
        }
        "obfuscated" | "obf" => {
            st.obfuscated = val;
            "obfuscated"
        }
        _ => return None,
    };
    Some((canon.into(), st))
}

fn unquote(s: &str) -> String {
    let t = s.trim();
    if (t.starts_with('\'') && t.ends_with('\'') || t.starts_with('"') && t.ends_with('"')) && t.len() >= 2 {
        t[1..t.len() - 1].to_owned()
    } else {
        t.to_owned()
    }
}

fn inherit_missing(child: &mut Style, parent: &Style) {
    if child.color.is_none() {
        child.color = parent.color;
    }
    if child.bold.is_none() {
        child.bold = parent.bold;
    }
    if child.italic.is_none() {
        child.italic = parent.italic;
    }
    if child.underlined.is_none() {
        child.underlined = parent.underlined;
    }
    if child.strikethrough.is_none() {
        child.strikethrough = parent.strikethrough;
    }
    if child.obfuscated.is_none() {
        child.obfuscated = parent.obfuscated;
    }
    if child.click.is_none() {
        child.click = parent.click.clone();
    }
    if child.hover.is_none() {
        child.hover = parent.hover.clone();
    }
}

fn color_rgb(c: Color) -> [u8; 3] {
    let v = match c {
        Color::Rgb(rgb) => rgb,
        Color::Named(n) => n.rgb(),
    };
    [
        ((v >> 16) & 0xFF) as u8,
        ((v >> 8) & 0xFF) as u8,
        (v & 0xFF) as u8,
    ]
}

fn flatten_for_gradient(mut comp: Component, out: &mut Vec<Component>) {
    let extra = std::mem::take(&mut comp.extra);
    let parent_style = comp.style.clone();
    let skip_empty_container =
        matches!(&comp.content, crate::Content::Text(s) if s.is_empty()) && !extra.is_empty();
    if !skip_empty_container {
        out.push(comp);
    }
    for mut child in extra {
        inherit_missing(&mut child.style, &parent_style);
        flatten_for_gradient(child, out);
    }
}

fn apply_gradient(stops: &[Color], collected: Vec<Component>) -> Vec<Component> {
    let mut flat = Vec::with_capacity(collected.len());
    for comp in collected {
        flatten_for_gradient(comp, &mut flat);
    }
    let total_chars: usize = flat
        .iter()
        .map(|c| match &c.content {
            crate::Content::Text(t) => t.chars().count(),
            crate::Content::Translatable { .. } | crate::Content::PlayerHead { .. } => 1,
        })
        .sum();
    if total_chars == 0 || stops.is_empty() {
        return flat;
    }
    let mut out = Vec::new();
    let mut idx = 0usize;
    let segs = stops.len() - 1;
    let sample = |char_idx: usize| -> Color {
        if total_chars <= 1 || segs == 0 {
            return stops[0];
        }
        let pos = (char_idx as f32 / (total_chars - 1) as f32) * segs as f32;
        let seg = (pos.floor() as usize).min(segs - 1);
        let t = pos - seg as f32;
        let a = color_rgb(stops[seg]);
        let b = color_rgb(stops[seg + 1]);
        let lerp = |x: u8, y: u8| -> u32 { (x as f32 + (y as f32 - x as f32) * t).round() as u32 };
        Color::Rgb((lerp(a[0], b[0]) << 16) | (lerp(a[1], b[1]) << 8) | lerp(a[2], b[2]))
    };

    for mut comp in flat {
        if let crate::Content::Text(s) = &comp.content {
            for ch in s.chars() {
                let mut st = comp.style.clone();
                st.color = Some(sample(idx));
                out.push(Component {
                    content: crate::Content::Text(ch.to_string()),
                    style: st,
                    extra: Vec::new(),
                });
                idx += 1;
            }
        } else {
            comp.style.color = Some(sample(idx));
            out.push(comp);
            idx += 1;
        }
    }
    out
}

fn collapse(mut parts: Vec<Component>) -> Component {
    if parts.is_empty() {
        return Component::empty();
    }
    if parts.len() == 1 {
        return parts.pop().unwrap();
    }
    let mut root = Component::empty();
    root.extra = parts;
    root
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gradient_and_nested_bold() {
        let mut ctx = MiniContext::default();
        ctx.colors.insert("error".into(), Color::Named(Named::Red));
        let c = ctx.parse(
            "<gradient:#FFEB84:#FFB908><bold>METEUS</bold></gradient> <error>경고",
            &[],
        );
        assert_eq!(c.plain(), "METEUS 경고");
        assert_eq!(c.extra[0].style.bold, Some(true));
        assert_eq!(c.extra[0].style.color, Some(Color::Rgb(0xFFEB84)));
        assert_eq!(c.extra[5].style.color, Some(Color::Rgb(0xFFB908)));
        assert_eq!(
            c.extra.last().unwrap().style.color,
            Some(Color::Named(Named::Red))
        );
    }

    #[test]
    fn unparsed_placeholder_is_never_interpreted_as_tags() {
        let mut ctx = MiniContext::default();
        ctx.colors.insert("error".into(), Color::Named(Named::Red));
        let c = ctx.parse(
            "<error>사유: <white><reason>",
            &[("reason", Placeholder::text("<green><bold>hack"))],
        );
        assert_eq!(c.plain(), "사유: <green><bold>hack");
        assert_eq!(
            c.extra.last().unwrap().style.color,
            Some(Color::Named(Named::White))
        );
        assert_eq!(c.extra.last().unwrap().style.bold, None);
    }

    #[test]
    fn click_and_hover_events_encode() {
        let c = parse(
            "<click:run_command:/party accept Bob><hover:show_text:'<green>클릭'><green><bold>[수락]</bold></green></hover></click>",
        );
        assert_eq!(c.plain(), "[수락]");
        assert_eq!(
            c.style.click,
            Some(ClickEvent::RunCommand("/party accept Bob".into()))
        );
        let nbt = c.to_nbt(774).to_string();
        assert!(nbt.contains("run_command"));
        assert!(nbt.contains("show_text"));
    }

    #[test]
    fn unclosed_gradient_and_extra_children_are_preserved() {
        let unclosed = parse("<gradient:#FF0000:#00FF00>Hello");
        assert_eq!(unclosed.plain(), "Hello");
        assert_eq!(unclosed.extra[0].style.color, Some(Color::Rgb(0xFF0000)));
        assert_eq!(unclosed.extra[4].style.color, Some(Color::Rgb(0x00FF00)));

        let multi = Component::empty()
            .append(Component::text("A").bold(true))
            .append(Component::text("B"));
        let nested = parse_with(
            "<gradient:#FF0000:#0000FF>Hi <msg></gradient>",
            &MiniContext::default(),
            &[("msg", Placeholder::Component(multi))],
        );
        assert_eq!(nested.plain(), "Hi AB");
        assert_eq!(nested.extra[3].style.bold, Some(true));
        assert_eq!(nested.extra[4].style.color, Some(Color::Rgb(0x0000FF)));
    }
}
