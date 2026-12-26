//! Text layout in pixels of the vanilla default font: measuring, padding with spaces, centering
//! and columns that line up in chat, holograms, sidebars and item tooltips.
//!
//! Widths are kept in half pixels because bold unifont glyphs (Hangul) grow by half a pixel.
//! The widths of ASCII come from the client's bitmap font and those of Hangul from its unifont
//! size overrides (15 px at half scale). Symbols are estimates: columns never depend on them as
//! long as every row carries the same symbols.

use crate::{Component, Content, Style};

/// Width of the chat box at its default setting; longer lines wrap.
pub const CHAT_WIDTH: u32 = 320;

/// Every blank of at least this many pixels can be made of plain (4 px) and bold (5 px) spaces.
const ANY_BLANK: u32 = 12;

/// Advance of a character in half pixels.
fn half_width(c: char, bold: bool) -> u32 {
    let (px, unifont) = match c {
        '\n' => return 0,
        'i' | '!' | ',' | '.' | '\'' | ':' | ';' | '|' => (2, false),
        'l' | '`' => (3, false),
        ' ' | 'I' | 't' | '[' | ']' | '(' | ')' | '{' | '}' | '"' | '*' => (4, false),
        'f' | 'k' | '<' | '>' => (5, false),
        '@' | '~' | '«' | '»' => (7, false),
        '·' => (3, false),
        '…' => (8, false),
        '\u{2500}'..='\u{259F}' => (9, false),
        '\u{0}'..='\u{24F}' => (6, false),
        '▬' => (5, true),
        '\u{AC00}'..='\u{D7AF}' => (8, true),
        '\u{1100}'..='\u{11FF}' | '\u{3001}'..='\u{D7FF}' | '\u{F900}'..='\u{FAFF}' => (9, true),
        '\u{FF01}'..='\u{FF5E}' => (9, true),
        _ => (8, true),
    };
    px * 2 + u32::from(bold) * if unifont { 1 } else { 2 }
}

fn half_str(s: &str, bold: bool) -> u32 {
    s.chars().map(|c| half_width(c, bold)).sum()
}

/// `style` with what it leaves open taken from `parent`.
fn inherit(style: &Style, parent: &Style) -> Style {
    Style {
        color: style.color.or(parent.color),
        shadow: style.shadow.or(parent.shadow),
        bold: style.bold.or(parent.bold),
        italic: style.italic.or(parent.italic),
        underlined: style.underlined.or(parent.underlined),
        strikethrough: style.strikethrough.or(parent.strikethrough),
        obfuscated: style.obfuscated.or(parent.obfuscated),
        click: style.click.clone().or_else(|| parent.click.clone()),
        hover: style.hover.clone().or_else(|| parent.hover.clone()),
        insertion: style.insertion.clone().or_else(|| parent.insertion.clone()),
        font: style.font.clone().or_else(|| parent.font.clone()),
    }
}

/// The component as a flat list of parts without children, each with its whole style.
fn parts(c: &Component, parent: &Style, out: &mut Vec<Component>) {
    let style = inherit(&c.style, parent);
    if c.content != Content::Text(String::new()) {
        out.push(Component {
            content: c.content.clone(),
            style: style.clone(),
            extra: Vec::new(),
        });
    }
    for e in &c.extra {
        parts(e, &style, out);
    }
}

fn half_component(c: &Component) -> u32 {
    let mut flat = Vec::new();
    parts(c, &Style::default(), &mut flat);
    flat.iter()
        .map(|p| half_str(&p.plain(), p.style.bold == Some(true)))
        .sum()
}

/// Pixels a single line takes (translations and heads count as their plain text).
pub fn width(line: &Component) -> u32 {
    half_component(line).div_ceil(2)
}

/// The lines of a component with line breaks, each complete on its own. Item names and lore show
/// a line break as a symbol, so every lore line has to be its own component.
pub fn split_lines(c: &Component) -> Vec<Component> {
    let mut flat = Vec::new();
    parts(c, &Style::default(), &mut flat);
    let mut lines = vec![Component::empty()];
    for part in flat {
        let Content::Text(text) = &part.content else {
            if let Some(line) = lines.last_mut() {
                line.extra.push(part);
            }
            continue;
        };
        for (i, piece) in text.split('\n').enumerate() {
            if i > 0 {
                lines.push(Component::empty());
            }
            if let Some(line) = lines.last_mut().filter(|_| !piece.is_empty()) {
                line.extra.push(Component {
                    content: Content::Text(piece.to_owned()),
                    ..part.clone()
                });
            }
        }
    }
    lines
}

/// The text with its looks written out, for comparing in tests and logs: `<yellow>12<gray*>/16`,
/// where `*` is bold. Neighbours that look the same are one run.
pub fn marked(c: &Component) -> String {
    let mut flat = Vec::new();
    parts(c, &Style::default(), &mut flat);
    let mut out = String::new();
    let mut last = String::new();
    for part in flat {
        let color = part
            .style
            .color
            .map_or("white".to_owned(), crate::Color::serialize);
        let bold = if part.style.bold == Some(true) { "*" } else { "" };
        let look = format!("<{color}{bold}>");
        if look != last {
            out.push_str(&look);
            last = look;
        }
        out.push_str(&part.plain());
    }
    out
}

/// Whether the component has a line break anywhere.
pub fn has_break(c: &Component) -> bool {
    matches!(&c.content, Content::Text(t) if t.contains('\n')) || c.extra.iter().any(has_break)
}

/// One component with a line break between the lines.
pub fn join_lines(lines: impl IntoIterator<Item = Component>) -> Component {
    let mut out = Component::empty();
    for (i, line) in lines.into_iter().enumerate() {
        if i > 0 {
            out = out.append(Component::text("\n"));
        }
        out = out.append(line);
    }
    out
}

/// How many plain and bold spaces make exactly `px`.
fn spaces(px: u32) -> Option<(u32, u32)> {
    (0..4)
        .find(|b| px >= b * 5 && (px - b * 5).is_multiple_of(4))
        .map(|b| ((px - b * 5) / 4, b))
}

/// A blank of `px` pixels; 1, 2, 3, 6, 7 and 11 become the next smaller width there is.
pub fn blank(px: u32) -> Component {
    let (plain, bold) = (0..=px).rev().find_map(spaces).unwrap_or_default();
    let run = |n: u32, bold: bool| {
        let mut c = Component::text(" ".repeat(n as usize)).bold(bold);
        // Struck through or underlined parents must not draw on the blank.
        c.style.strikethrough = Some(false);
        c.style.underlined = Some(false);
        c
    };
    match (plain, bold) {
        (0, 0) => Component::empty(),
        (n, 0) => run(n, false),
        (0, n) => run(n, true),
        (a, b) => Component::empty().append(run(a, false)).append(run(b, true)),
    }
}

/// The line in the middle of `px` pixels.
pub fn center(line: Component, px: u32) -> Component {
    let left = px.saturating_sub(width(&line)) / 2;
    if left == 0 {
        return line;
    }
    Component::empty().append(blank(left)).append(line)
}

/// The line cut to `px` pixels, ending in `..` when something is missing.
pub fn fit(line: &Component, px: u32) -> Component {
    if width(line) <= px {
        return line.clone();
    }
    let mut flat = Vec::new();
    parts(line, &Style::default(), &mut flat);
    let mut out = Component::empty();
    let mut left = px * 2;
    for part in flat {
        let bold = part.style.bold == Some(true);
        let dots = half_str("..", bold);
        let text = part.plain();
        let mut kept = String::new();
        let mut used = 0;
        for c in text.chars() {
            let w = half_width(c, bold);
            if used + w + dots > left {
                kept.push_str("..");
                return out.append(Component {
                    content: Content::Text(kept),
                    ..part
                });
            }
            used += w;
            kept.push(c);
        }
        left -= used;
        out.extra.push(part);
    }
    out
}

/// The side of its column a cell stands on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Right,
}

/// Rows whose cells line up in columns with `divider` between them, `gap` pixels to each side.
/// All rows come out equally wide, so they also line up where the client centers every line
/// (holograms). Missing cells are blank.
pub fn columns(rows: &[Vec<Component>], aligns: &[Align], gap: u32, divider: &Component) -> Vec<Component> {
    let last = aligns.len().saturating_sub(1);
    let cell_width = |row: &Vec<Component>, i: usize| row.get(i).map_or(0, width);
    let widths: Vec<u32> = aligns
        .iter()
        .enumerate()
        .map(|(i, align)| {
            let widest = rows.iter().map(|r| cell_width(r, i)).max().unwrap_or(0);
            // The blank next to a cell also holds the gap, unless it is at the edge of the table.
            let edge = match align {
                Align::Left => i == last,
                Align::Right => i == 0,
            };
            let gap = if edge { 0 } else { gap };
            (widest..=widest + ANY_BLANK)
                .find(|w| rows.iter().all(|r| spaces(w - cell_width(r, i) + gap).is_some()))
                .unwrap_or(widest + ANY_BLANK)
        })
        .collect();
    rows.iter()
        .map(|row| {
            let mut line = Component::empty();
            // Blank not yet written: neighbouring blanks become one.
            let mut open = 0;
            let mut put = |open: &mut u32, c: Component| {
                if *open > 0 {
                    line.extra.push(blank(*open));
                    *open = 0;
                }
                line.extra.push(c);
            };
            for (i, align) in aligns.iter().enumerate() {
                if i > 0 {
                    open += gap;
                    put(&mut open, divider.clone());
                    open += gap;
                }
                let free = widths[i] - cell_width(row, i);
                if *align == Align::Right {
                    open += free;
                }
                if let Some(cell) = row.get(i) {
                    put(&mut open, cell.clone());
                }
                if *align == Align::Left {
                    open += free;
                }
            }
            if open > 0 {
                line.extra.push(blank(open));
            }
            line
        })
        .collect()
}

/// Pixel columns where `mark` stands in a line: equal for all rows of a table.
pub fn stops(line: &Component, mark: char) -> Vec<u32> {
    let mut flat = Vec::new();
    parts(line, &Style::default(), &mut flat);
    let (mut at, mut out) = (0, Vec::new());
    for p in flat {
        for c in p.plain().chars() {
            if c == mark {
                out.push(at / 2);
            }
            at += half_width(c, p.style.bold == Some(true));
        }
    }
    out
}

/// Places for values sorted from best to worst: equal values share a place (1, 1, 3).
pub fn places<T: PartialEq>(values: &[T]) -> Vec<usize> {
    let mut out: Vec<usize> = Vec::with_capacity(values.len());
    for (i, v) in values.iter().enumerate() {
        let place = match out.last() {
            Some(&p) if values[i - 1] == *v => p,
            _ => i + 1,
        };
        out.push(place);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::minimessage::parse;

    #[test]
    fn measures_ascii_hangul_and_inherited_bold() {
        assert_eq!(width(&Component::text("Steve")), 28);
        assert_eq!(width(&Component::text("iIl.|")), 13);
        assert_eq!(width(&Component::text("처치")), 16);
        assert_eq!(width(&Component::text("A b").bold(true)), 19);
        assert_eq!(width(&parse("<bold>처치<red>a")), 17 + 7);
        assert_eq!(width(&parse("<bold>a<!bold>a")), 13);
    }

    #[test]
    fn blanks_are_exact_from_twelve_pixels_on() {
        for px in [0, 4, 5, 8, 9, 10].into_iter().chain(12..400) {
            assert_eq!(width(&blank(px)), px);
        }
        assert_eq!([1, 3, 6, 7, 11].map(|p| width(&blank(p))), [0, 0, 5, 5, 10]);
    }

    #[test]
    fn columns_line_up_for_any_names_and_values() {
        let names = [
            "iii",
            "WWWWWWWWWWWWWWWW",
            "Steve",
            "l_l_l",
            "한글이름",
            "-",
            "A_1i",
        ];
        let values = ["12,345킬", "1킬", "111킬", "-", "0킬", "7킬", "1,111,111킬"];
        for gap in 4..=8 {
            let rows: Vec<Vec<Component>> = (0..12)
                .map(|i| {
                    vec![
                        Component::text(format!("{}.", i + 1)),
                        Component::text(names[i % 7]),
                        Component::text(values[(i * 3) % 7]),
                    ]
                })
                .collect();
            let aligns = [Align::Right, Align::Left, Align::Right];
            let lines = columns(&rows, &aligns, gap, &Component::text("|"));
            for l in &lines {
                assert_eq!(stops(l, '|'), stops(&lines[0], '|'), "gap {gap}: {:?}", l.plain());
                assert_eq!(half_component(l), half_component(&lines[0]));
            }
        }
    }

    #[test]
    fn lines_split_with_their_style_and_long_ones_are_cut() {
        let lines = split_lines(&parse("<red>하나\n<bold>둘</bold>\n\n셋"));
        let plain: Vec<String> = lines.iter().map(Component::plain).collect();
        assert_eq!(plain, ["하나", "둘", "", "셋"]);
        assert_eq!(lines[1].extra[0].style.bold, Some(true));
        assert_eq!(lines[3].extra[0].style.color, Some(crate::Named::Red.into()));
        let cut = fit(&Component::text("a".repeat(100)), 60);
        assert_eq!((cut.plain(), width(&cut)), (format!("{}..", "a".repeat(9)), 58));
        assert!((157..=160).contains(&(width(&center(Component::text("ab"), 320)) - 6)));
    }

    #[test]
    fn equal_values_share_a_place() {
        assert_eq!(places(&[9, 7, 7, 3]), [1, 2, 2, 4]);
        assert_eq!(places(&[5, 5]), [1, 1]);
        assert!(places::<i32>(&[]).is_empty());
    }
}
