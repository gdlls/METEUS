//! Korean particles follow the sound before them. A text that ends a value it does not know
//! writes both forms (`<item>을(를)`); here the right one is chosen once the value is in place.

use crate::{Component, Content};

/// Both forms as written, after a final consonant, after a vowel.
const PAIRS: [(&str, &str, &str); 7] = [
    ("을(를)", "을", "를"),
    ("이(가)", "이", "가"),
    ("은(는)", "은", "는"),
    ("과(와)", "과", "와"),
    ("와(과)", "과", "와"),
    ("(으)로", "으로", "로"),
    ("(이)라", "이라", "라"),
];

/// Whether a text still has both forms of a particle in it.
pub fn has_open_particle(text: &str) -> bool {
    PAIRS.iter().any(|(both, _, _)| text.contains(both))
}

#[derive(Clone, Copy, PartialEq)]
enum Ending {
    Vowel,
    Rieul,
    Consonant,
}

fn ending(c: char) -> Ending {
    match c {
        '가'..='힣' => match (c as u32 - '가' as u32) % 28 {
            0 => Ending::Vowel,
            8 => Ending::Rieul,
            _ => Ending::Consonant,
        },
        // 영, 삼, 육 and 일, 칠, 팔.
        '0' | '3' | '6' => Ending::Consonant,
        '1' | '7' | '8' => Ending::Rieul,
        'l' | 'L' => Ending::Rieul,
        'm' | 'M' | 'n' | 'N' => Ending::Consonant,
        _ => Ending::Vowel,
    }
}

/// The text with its open particles settled; `last` is the last letter or digit before it and
/// afterwards the last one in it.
fn settle_text(text: &str, last: &mut Option<char>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if let Some((both, consonant, vowel)) = PAIRS.iter().find(|(both, _, _)| rest.starts_with(both))
            && let Some(before) = *last
        {
            let sound = ending(before);
            let light = sound == Ending::Vowel || (sound == Ending::Rieul && *both == "(으)로");
            let chosen = if light { vowel } else { consonant };
            out.push_str(chosen);
            *last = chosen.chars().last();
            rest = &rest[both.len()..];
            continue;
        }
        if c.is_alphanumeric() {
            *last = Some(c);
        }
        out.push(c);
        rest = &rest[c.len_utf8()..];
    }
    out
}

/// Settles the open particles of a whole text.
pub fn settle(text: &str) -> String {
    settle_text(text, &mut None)
}

fn walk(c: &mut Component, last: &mut Option<char>) {
    match &mut c.content {
        Content::Text(text) => *text = settle_text(text, last),
        // A name only the client knows.
        _ => *last = None,
    }
    for child in &mut c.extra {
        walk(child, last);
    }
}

/// Settles the open particles of a component; the word before one may be a part of its own.
pub fn settle_component(mut component: Component) -> Component {
    walk(&mut component, &mut None);
    component
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn particles_follow_the_word_before_them() {
        for (open, settled) in [
            ("양털을(를) 구매", "양털을 구매"),
            ("사다리을(를) 구매", "사다리를 구매"),
            ("투명화 물약 (30초)을(를)", "투명화 물약 (30초)를"),
            ("금이(가), 다이아몬드이(가)", "금이, 다이아몬드가"),
            (
                "로비 7(으)로, 로비 2(으)로, 로비 3(으)로",
                "로비 7로, 로비 2로, 로비 3으로",
            ),
            (
                "배드워즈(으)로, PvP(으)로, TNT 런(으)로",
                "배드워즈로, PvP로, TNT 런으로",
            ),
            ("1등은(는)", "1등은"),
            ("을(를)", "을(를)"),
        ] {
            assert_eq!(settle(open), settled);
        }
        let split = Component::text("")
            .append(Component::text("매우 좋음").bold(true))
            .append(Component::text("을(를) 줬습니다."));
        assert_eq!(settle_component(split).plain(), "매우 좋음을 줬습니다.");
    }
}
