//! Rankings and match results: rows of place, name and values in columns that line up in chat,
//! holograms, sidebars and item lore. Colours, dividers and the result box come from
//! `content/lang/theme.toml`.

use crate::lang::Messages;
use mc_text::layout::{Align, CHAT_WIDTH, blank, center, columns, fit, width};
use mc_text::minimessage::Placeholder;
use mc_text::{Component, layout};

pub use mc_text::layout::places;

/// Pixels between a cell and the divider next to it.
const GAP: u32 = 5;
/// Result boxes stay this much narrower than the chat.
const CHAT_MARGIN: u32 = 8;

/// One row of a ranking.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    /// 0 for a row without a place.
    pub place: usize,
    pub name: String,
    /// Shown as they are, with their unit (`12킬`).
    pub values: Vec<Component>,
    /// The viewer's own row stands out.
    pub mine: bool,
}

impl Row {
    pub fn new(place: usize, name: impl Into<String>) -> Self {
        Self {
            place,
            name: name.into(),
            ..Self::default()
        }
    }

    pub fn value(mut self, messages: &Messages, value: impl ToString) -> Self {
        self.values
            .push(messages.get("table.value", &[("value", Placeholder::text(value))]));
        self
    }

    /// A rating, in its own colour.
    pub fn rating(mut self, messages: &Messages, value: impl ToString) -> Self {
        self.values
            .push(messages.get("table.rating", &[("value", Placeholder::text(value))]));
        self
    }

    pub fn mine(mut self, mine: bool) -> Self {
        self.mine = mine;
        self
    }
}

fn divider(messages: &Messages) -> Component {
    messages.get("table.divider", &[])
}

/// The rows as lines of equal width, at most `max_px` wide: long names are cut.
pub fn ranking(messages: &Messages, rows: &[Row], max_px: u32) -> Vec<Component> {
    let values = rows.iter().map(|r| r.values.len()).max().unwrap_or(0);
    let mut aligns = vec![Align::Right, Align::Left];
    aligns.resize(2 + values, Align::Right);
    let none = messages.get("table.none", &[]);
    let mut cells: Vec<Vec<Component>> = rows
        .iter()
        .map(|r| {
            let place = match r.place {
                0 => Component::empty(),
                n => {
                    let own = format!("table.place.{n}");
                    let key = if n <= 3 { own.as_str() } else { "table.place" };
                    messages.get(key, &[("place", Placeholder::text(n))])
                }
            };
            let name = if r.name.is_empty() {
                none.clone()
            } else {
                let key = if r.mine { "table.name.mine" } else { "table.name" };
                messages.get(key, &[("name", Placeholder::text(&r.name))])
            };
            let mut row = vec![place, name];
            row.extend(r.values.iter().cloned());
            row.resize(2 + values, none.clone());
            row
        })
        .collect();
    let lines = columns(&cells, &aligns, GAP, &divider(messages));
    let over = lines.first().map_or(0, width).saturating_sub(max_px);
    if over == 0 {
        return lines;
    }
    // A column may grow by up to 12 pixels to line up.
    let names = cells.iter().map(|c| width(&c[1])).max().unwrap_or(0);
    let limit = names.saturating_sub(over + 12);
    for row in &mut cells {
        row[1] = fit(&row[1], limit);
    }
    columns(&cells, &aligns, GAP, &divider(messages))
}

/// `label value` lines of a sidebar with the values in one column.
pub fn pairs(rows: Vec<(Component, Component)>) -> Vec<Component> {
    let rows: Vec<Vec<Component>> = rows.into_iter().map(|(a, b)| vec![a, b]).collect();
    columns(&rows, &[Align::Left, Align::Left], GAP, &Component::empty())
}

/// Lines of a leaderboard hologram besides its rows.
pub const HOLOGRAM_FRAME: usize = 4;

/// The lines of a leaderboard hologram: the title, a rule, always `slots` rows (or one line that
/// says that there are none yet), a rule and a note.
pub fn hologram(messages: &Messages, title: Component, mut rows: Vec<Row>, slots: usize) -> Vec<Component> {
    let mut lines = vec![title, messages.get("top.rule", &[])];
    if rows.is_empty() {
        lines.push(messages.get("table.empty", &[]));
        lines.resize(2 + slots, Component::empty());
    } else {
        let next = rows.len() + 1;
        rows.extend((next..=slots).map(|n| Row::new(n, "")));
        lines.extend(ranking(messages, &rows[..slots.min(rows.len())], CHAT_WIDTH));
    }
    lines.push(messages.get("top.rule", &[]));
    lines.push(messages.get("top.note", &[]));
    lines
}

/// The box that ends a match in chat: a rule, the centered head lines, the ranking (its first
/// `top` rows and the viewer's own) and a rule. Never wraps at the default chat width.
pub fn result(messages: &Messages, head: Vec<Component>, rows: &[Row], top: usize) -> Component {
    let inner = CHAT_WIDTH - CHAT_MARGIN;
    let fill = " ".repeat((inner / 4) as usize);
    let rule = messages.get("result.rule", &[("fill", Placeholder::Text(fill))]);
    let mut lines = vec![rule.clone()];
    let head = head.iter().flat_map(layout::split_lines);
    lines.extend(head.map(|h| center(fit(&h, inner), CHAT_WIDTH)));
    let shown: Vec<Row> = rows
        .iter()
        .enumerate()
        .filter(|(i, r)| *i < top || r.mine)
        .map(|(_, r)| r.clone())
        .collect();
    if !shown.is_empty() {
        lines.push(Component::empty());
        let table = ranking(messages, &shown, inner);
        let left = blank((CHAT_WIDTH - table.first().map_or(0, width).min(CHAT_WIDTH)) / 2);
        lines.extend(
            table
                .into_iter()
                .map(|l| Component::empty().append(left.clone()).append(l)),
        );
    }
    lines.push(rule);
    layout::join_lines(lines)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mc_text::layout::split_lines;
    use std::path::Path;

    fn messages() -> Messages {
        Messages::load_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content/lang")).unwrap()
    }

    fn stops(line: &Component) -> Vec<u32> {
        layout::stops(line, '|')
    }

    fn rows(m: &Messages) -> Vec<Row> {
        let list = [
            ("terry_taner", 12_345),
            ("W4PL", 999),
            ("iIl", 999),
            ("WWWWWWWWWWWWWWWW", 1),
        ];
        let places = places(&list.map(|l| l.1));
        list.iter()
            .zip(places)
            .map(|((name, v), place)| {
                Row::new(place, *name)
                    .value(m, format!("{}킬", crate::display::format_commas(*v)))
                    .value(m, format!("{}데스", v % 7))
            })
            .collect()
    }

    #[test]
    fn a_hologram_has_straight_columns_and_equal_lines() {
        let m = messages();
        let lines = hologram(&m, Component::text("최다 처치"), rows(&m), 10);
        assert_eq!(lines.len(), 10 + HOLOGRAM_FRAME);
        for l in &lines[2..12] {
            assert_eq!(stops(l), stops(&lines[2]), "{:?}", l.plain());
            assert_eq!(stops(l).len(), 3);
            assert_eq!(width(l), width(&lines[2]));
        }
        let empty = hologram(&m, Component::text("최다 처치"), Vec::new(), 10);
        assert_eq!(empty[2].plain(), "아직 기록이 없습니다.");
        assert_eq!(empty.len(), 10 + HOLOGRAM_FRAME);
    }

    #[test]
    fn a_result_never_wraps_and_adds_the_viewers_own_row() {
        let m = messages();
        let mut rows = rows(&m);
        rows[3].mine = true;
        let team = "WWWWWWWWWWWWWWWW, ".repeat(4);
        rows[1].name = team.clone();
        for list in [&rows[..], &rows[..1], &[]] {
            let box_ = result(&m, vec![Component::text(team.clone())], list, 3);
            let lines = split_lines(&box_);
            for l in &lines {
                assert!(width(l) <= CHAT_WIDTH, "{} px: {:?}", width(l), l.plain());
            }
            let table: Vec<&Component> = lines.iter().filter(|l| l.plain().contains('|')).collect();
            assert_eq!(table.len(), list.len());
            for l in &table {
                assert_eq!(stops(l), stops(table[0]));
            }
        }
        // Outside the top, others stay hidden.
        assert_eq!(split_lines(&result(&m, Vec::new(), &rows, 1)).len(), 3 + 2);
    }

    #[test]
    fn golden_hologram() {
        let m = messages();
        let text: Vec<String> = hologram(&m, Component::text("최다 처치"), rows(&m), 5)
            .iter()
            .map(Component::plain)
            .collect();
        assert_eq!(text, GOLDEN);
    }
    const GOLDEN: [&str; 9] = [
        "최다 처치",
        "────────────",
        "1 | terry_taner         | 12,345킬 | 4데스",
        "2 | W4PL                   |    999킬 | 5데스",
        "2 | iIl                       |    999킬 | 5데스",
        "4 | WWWWWWWWWWWWWWWW |       1킬 | 1데스",
        "5 | -                       |         - |     -",
        "────────────",
        "실시간 자동 갱신",
    ];
}
