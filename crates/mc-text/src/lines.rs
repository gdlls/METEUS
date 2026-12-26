//! Splitting a component at its line breaks: item lore and holograms take one component per
//! line, where a line feed inside of one would show as a broken character.

use crate::{Component, Content, Style};

impl Component {
    /// The lines of this text, each with the styles it had in the whole.
    pub fn lines(&self) -> Vec<Component> {
        let mut lines = vec![Component::empty()];
        collect(self, &Style::default(), &mut lines);
        lines
    }
}

fn collect(from: &Component, outer: &Style, lines: &mut Vec<Component>) {
    let style = inherit(&from.style, outer);
    let mut add = |content: Content, new_line: bool| {
        if new_line {
            lines.push(Component::empty());
        }
        if content != Content::Text(String::new())
            && let Some(line) = lines.last_mut()
        {
            line.extra.push(Component {
                content,
                style: style.clone(),
                extra: Vec::new(),
            });
        }
    };
    match &from.content {
        Content::Text(text) => {
            for (i, part) in text.split('\n').enumerate() {
                add(Content::Text(part.to_owned()), i > 0);
            }
        }
        other => add(other.clone(), false),
    }
    for child in &from.extra {
        collect(child, &style, lines);
    }
}

fn inherit(own: &Style, outer: &Style) -> Style {
    Style {
        color: own.color.or(outer.color),
        shadow: own.shadow.or(outer.shadow),
        bold: own.bold.or(outer.bold),
        italic: own.italic.or(outer.italic),
        underlined: own.underlined.or(outer.underlined),
        strikethrough: own.strikethrough.or(outer.strikethrough),
        obfuscated: own.obfuscated.or(outer.obfuscated),
        click: own.click.clone().or_else(|| outer.click.clone()),
        hover: own.hover.clone().or_else(|| outer.hover.clone()),
        insertion: own.insertion.clone().or_else(|| outer.insertion.clone()),
        font: own.font.clone().or_else(|| outer.font.clone()),
    }
}

#[cfg(test)]
mod tests {
    use crate::{Color, Named, minimessage::parse};

    #[test]
    fn lines_keep_the_styles_around_them() {
        let lines = parse("<gray>하나 <white>둘\n셋</white>\n\n<bold>넷").lines();
        let plain: Vec<String> = lines.iter().map(|l| l.plain()).collect();
        assert_eq!(plain, ["하나 둘", "셋", "", "넷"]);
        let color = |line: usize| lines[line].extra[0].style.color;
        assert_eq!(color(0), Some(Color::Named(Named::Gray)));
        assert_eq!(color(1), Some(Color::Named(Named::White)));
        assert_eq!(color(3), Some(Color::Named(Named::Gray)));
        assert_eq!(lines[3].extra[0].style.bold, Some(true));
        assert_eq!(parse("한 줄").lines().len(), 1);
    }
}
