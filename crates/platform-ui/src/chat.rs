//! Network chat filter, rate limiting / strike auto-mute, formatting, and word-boundary `@mention`
//! detection.
//!
//! Fixes the Java bug where `"@" + name` matched substrings like `@bobby` for player `Bob`.

use crate::lang::Messages;
use mc_text::minimessage::Placeholder;
use mc_text::{Component, Named};
use platform_db::profiles::PlayerSettings;
use platform_db::ranks::Rank;
use std::collections::{HashMap, VecDeque};
use uuid::Uuid;

pub const MAX_CHAT_LENGTH: usize = 100;
/// Players without a title wait this long between public messages (`ChatService.COOLDOWN_MS`).
pub const COOLDOWN_MS: i64 = 5_000;
/// Private lines (party, friend and team chat, whispers) a player may send within
/// [`PRIVATE_WINDOW_MS`]: a conversation never gets there, a flooding client does at once.
pub const PRIVATE_LIMIT: usize = 6;
pub const PRIVATE_WINDOW_MS: i64 = 5_000;
pub const STRIKE_LIMIT: usize = 3;
pub const STRIKE_WINDOW_MS: i64 = 10 * 60 * 1000;
pub const AUTO_MUTE_DURATION_MS: i64 = 30 * 60 * 1000;

const SUBSTRING_WORDS: &[&str] = &[
    "ㅅㅂ",
    "시발",
    "씨발",
    "병신",
    "ㅂㅅ",
    "애미",
    "느금마",
    "니애미",
    "ㄴㄱㅁ",
    "느금 ㅄ",
    "지랄",
    "ㅈㄹ",
    "개새끼",
    "ㄱㅅㄲ",
    "좆",
    "ㅈㄴ",
    "존나",
    "버러지",
    "앰창",
    "엠창",
    "fuck",
    "shit",
    "bitch",
    "asshole",
    "cunt",
    "retard",
    "stfu",
    "nigger",
    "faggot",
    "suck my",
];

const SHORT_ASCII_WORDS: &[&str] = &["ez"];

const MOTHER_INSULT_TAIL: &[&str] = &[
    "없", "뒤졌", "뒤짐", "뒤져", "죽었", "죽어", "죽은", "디졌", "디짐", "디져",
];

/// Everyday words that contain a banned one.
const EVERYDAY: &[&str] = &[
    "시발점",
    "시발역",
    "동시발생",
    "동시발사",
    "동시발매",
    "동시발표",
    "즉시발급",
    "즉시발송",
    "즉시발사",
    "즉시발동",
    "다시발사",
    "다시발견",
    "다시발생",
    "다시발동",
    "임시발급",
    "임시발행",
    "일시발행",
    "scunthorpe",
    "shitake",
    "shiitake",
];

/// Port of `kr.meteus.core.chat.ChatFilter`.
///
/// Matches banned Korean/English profanity, whole-word short ASCII terms (`ez`), and `ㅇㅁ...`,
/// without blocking everyday words like `"장애물"`. Look-alike spellings are read as what they
/// show: full-width letters, invisible characters, separate jamo code points, and a word spelled
/// out one character at a time (`시.발`, `f u c k`).
#[derive(Clone, Debug, Default)]
pub struct ChatFilter;

impl ChatFilter {
    pub fn find<'a>(&self, message: &'a str) -> Option<&'a str> {
        let mut text = canonical(message);
        for &word in EVERYDAY {
            if text.contains(word) {
                text = text.replace(word, " ");
            }
        }
        find_banned(&text).or_else(|| find_banned(&join_spelled_out(&text)))
    }
}

fn find_banned(text: &str) -> Option<&'static str> {
    if let Some(&word) = SUBSTRING_WORDS.iter().find(|&&w| text.contains(w)) {
        return Some(word);
    }
    if let Some(&word) = SHORT_ASCII_WORDS.iter().find(|&&w| contains_ascii_word(text, w)) {
        return Some(word);
    }
    contains_mother_insult(text).then_some("ㅇㅁ")
}

/// Lower case, with characters that only look different (or not at all) folded.
fn canonical(message: &str) -> String {
    let mut out = String::with_capacity(message.len());
    for ch in message.chars() {
        let ch = match ch {
            // Full-width ASCII.
            '\u{ff01}'..='\u{ff5e}' => char::from_u32(ch as u32 - 0xfee0).unwrap_or(ch),
            // Invisible: soft hyphen, combining marks, Hangul fillers, zero-width and direction
            // marks, variation selectors.
            '\u{ad}'
            | '\u{300}'..='\u{36f}'
            | '\u{115f}'
            | '\u{1160}'
            | '\u{180e}'
            | '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}'
            | '\u{3164}'
            | '\u{fe00}'..='\u{fe0f}'
            | '\u{feff}'
            | '\u{ffa0}' => continue,
            _ => ch,
        };
        match out.chars().next_back().and_then(|last| compose_hangul(last, ch)) {
            Some(syllable) => {
                out.pop();
                out.push(syllable);
            }
            None => out.extend(ch.to_lowercase()),
        }
    }
    out
}

/// Joins conjoining jamo (`U+11xx`), which the client draws like the composed syllable.
fn compose_hangul(last: char, next: char) -> Option<char> {
    let (last, next) = (last as u32, next as u32);
    let syllable = match (last, next) {
        (0x1100..=0x1112, 0x1161..=0x1175) => 0xac00 + ((last - 0x1100) * 21 + (next - 0x1161)) * 28,
        (0xac00..=0xd7a3, 0x11a8..=0x11c2) if (last - 0xac00).is_multiple_of(28) => last + (next - 0x11a7),
        _ => return None,
    };
    char::from_u32(syllable)
}

/// Joins runs of single characters separated by anything that is not a letter (`시.발`,
/// `f u c k`). Longer words keep their boundaries, so `다시 발사` stays two words.
fn join_spelled_out(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut previous_single = false;
    for token in text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
    {
        // Digits separate too (`시1발`), but `10시` is a word of its own.
        let letters = |c: char| c.is_alphabetic();
        let spelled = token.starts_with(letters)
            && token
                .split(|c: char| !c.is_alphabetic())
                .all(|piece| piece.chars().nth(1).is_none());
        if !(spelled && previous_single) {
            out.push(' ');
        }
        if spelled {
            out.extend(token.chars().filter(|c| c.is_alphabetic()));
        } else {
            out.push_str(token);
        }
        previous_single = spelled;
    }
    out
}

fn contains_ascii_word(haystack_lower: &str, word: &str) -> bool {
    let bytes = haystack_lower.as_bytes();
    let wbytes = word.as_bytes();
    let is_word_byte = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let mut start = 0;
    while let Some(pos) = haystack_lower[start..].find(word) {
        let idx = start + pos;
        let end = idx + wbytes.len();
        let left_ok = idx == 0 || !is_word_byte(bytes[idx - 1]);
        let right_ok = end == bytes.len() || !is_word_byte(bytes[end]);
        if left_ok && right_ok {
            return true;
        }
        start = idx + 1;
    }
    false
}

fn contains_mother_insult(message: &str) -> bool {
    let mut start = 0;
    while let Some(pos) = message[start..].find("ㅇㅁ") {
        let after = &message[start + pos + "ㅇㅁ".len()..];
        if MOTHER_INSULT_TAIL.iter().any(|tail| after.starts_with(tail)) {
            return true;
        }
        start += pos + "ㅇㅁ".len();
    }
    false
}

/// Checks if `name` is mentioned via `@name` with word boundaries so `@bobby` does NOT ping `Bob`.
pub fn find_mentions(message: &str, candidates: &[(Uuid, &str)]) -> Vec<Uuid> {
    if !message.contains('@') {
        return Vec::new();
    }
    let is_ident = |ch: char| ch.is_ascii_alphanumeric() || ch == '_';
    let mut tokens: Vec<&str> = Vec::new();
    for (idx, _) in message.match_indices('@') {
        if let Some(prev) = message[..idx].chars().next_back()
            && is_ident(prev)
        {
            continue;
        }
        let rest = &message[idx + 1..];
        let tok_len = rest
            .char_indices()
            .take_while(|&(_, c)| is_ident(c))
            .last()
            .map(|(i, c)| i + c.len_utf8())
            .unwrap_or(0);
        if tok_len > 0 {
            tokens.push(&rest[..tok_len]);
        }
    }
    if tokens.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for &(uuid, name) in candidates {
        if tokens.iter().any(|tok| tok.eq_ignore_ascii_case(name)) {
            out.push(uuid);
        }
    }
    out
}

#[derive(Clone, Debug, PartialEq)]
pub enum ChatCheck {
    Allow {
        formatted: Component,
        mentions: Vec<Uuid>,
    },
    Reject {
        notice: Component,
        auto_mute_ms: Option<i64>,
    },
}

#[derive(Default)]
pub struct ChatGuard {
    filter: ChatFilter,
    strikes: HashMap<Uuid, VecDeque<i64>>,
    last_message: HashMap<Uuid, i64>,
    private_lines: HashMap<Uuid, VecDeque<i64>>,
}

impl ChatGuard {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn remove_player(&mut self, player: Uuid) {
        self.strikes.remove(&player);
        self.last_message.remove(&player);
        self.private_lines.remove(&player);
    }

    /// Counts a private line; `Some(ms)` is how long the player has to wait instead.
    pub fn private_line(&mut self, sender: Uuid, now_ms: i64) -> Option<i64> {
        let lines = self.private_lines.entry(sender).or_default();
        lines.retain(|t| (0..PRIVATE_WINDOW_MS).contains(&(now_ms - t)));
        if lines.len() >= PRIVATE_LIMIT {
            return lines.front().map(|t| PRIVATE_WINDOW_MS - (now_ms - t));
        }
        lines.push_back(now_ms);
        None
    }

    /// Evaluates an incoming chat line against mute state, length, and profanity filter.
    #[allow(clippy::too_many_arguments)]
    pub fn check_and_format(
        &mut self,
        sender: Uuid,
        rank: Rank,
        display_name: &str,
        scope_prefix: Option<&Component>,
        raw_message: &str,
        active_mute_reason: Option<(&str, &str)>,
        online_candidates: &[(Uuid, &str)],
        now_ms: i64,
        messages: &Messages,
    ) -> ChatCheck {
        let raw = raw_message.trim();
        if let Some((remaining, reason)) = active_mute_reason {
            return ChatCheck::Reject {
                notice: messages.get(
                    "chat.muted",
                    &[
                        ("remaining", Placeholder::Text(remaining.to_owned())),
                        ("reason", Placeholder::Text(reason.to_owned())),
                    ],
                ),
                auto_mute_ms: None,
            };
        }

        if raw.is_empty() {
            return ChatCheck::Reject {
                notice: messages.get("chat.empty", &[]),
                auto_mute_ms: None,
            };
        }

        if raw.chars().count() > MAX_CHAT_LENGTH {
            return ChatCheck::Reject {
                notice: messages.get(
                    "chat.too-long",
                    &[("max", Placeholder::Text(MAX_CHAT_LENGTH.to_string()))],
                ),
                auto_mute_ms: None,
            };
        }

        // Party, friend and team chat (with a scope prefix) only stop floods.
        let limited = rank == Rank::Default && scope_prefix.is_none();
        let wait = if limited {
            self.last_message
                .get(&sender)
                .map(|last| COOLDOWN_MS - (now_ms - last))
                .filter(|left| (1..=COOLDOWN_MS).contains(left))
        } else if scope_prefix.is_some() && !rank.is_staff() {
            self.private_line(sender, now_ms)
        } else {
            None
        };
        if let Some(left) = wait {
            return ChatCheck::Reject {
                notice: cooldown_notice(messages, left),
                auto_mute_ms: None,
            };
        }

        if !rank.is_staff() && self.filter.find(raw).is_some() {
            let queue = self.strikes.entry(sender).or_default();
            while let Some(&front) = queue.front() {
                if now_ms - front > STRIKE_WINDOW_MS {
                    queue.pop_front();
                } else {
                    break;
                }
            }
            queue.push_back(now_ms);
            let auto_mute_ms = if queue.len() >= STRIKE_LIMIT {
                queue.clear();
                Some(AUTO_MUTE_DURATION_MS)
            } else {
                None
            };
            return ChatCheck::Reject {
                notice: messages.get("chat.filtered", &[]),
                auto_mute_ms,
            };
        }

        if limited {
            self.last_message.insert(sender, now_ms);
        }
        let line = format_chat_line(rank, display_name, scope_prefix, raw, messages);
        let mentions = find_mentions(raw, online_candidates)
            .into_iter()
            .filter(|&id| id != sender)
            .collect();

        ChatCheck::Allow {
            formatted: line,
            mentions,
        }
    }
}

/// "Wait a moment" with the seconds left.
pub fn cooldown_notice(messages: &Messages, left_ms: i64) -> Component {
    let seconds = format!("{:.1}", left_ms as f64 / 1000.0);
    messages.get("chat.cooldown", &[("seconds", Placeholder::Text(seconds))])
}

/// Formats `[prefix ]name: message` using METEUS chat styling.
pub fn format_chat_line(
    rank: Rank,
    display_name: &str,
    scope_prefix: Option<&Component>,
    message: &str,
    messages: &Messages,
) -> Component {
    let prefix_str = if rank == Rank::Default {
        String::new()
    } else {
        format!("{} ", rank.prefix())
    };
    let prefix_comp = messages.parse(&prefix_str, &[]);
    let name_color = if rank == Rank::Default {
        Named::Gray
    } else {
        Named::White
    };
    let name_comp = Component::text(display_name).color(name_color);
    let core = messages.get(
        "chat.format",
        &[
            ("prefix", Placeholder::Component(prefix_comp)),
            ("name", Placeholder::Component(name_comp)),
            ("message", Placeholder::Text(message.to_owned())),
        ],
    );
    match scope_prefix {
        Some(sp) => Component::empty().append(sp.clone()).append(core),
        None => core,
    }
}

/// Decides whether a receiver hears public chat and whether mention/chat sounds should play.
pub fn should_play_chat_sound(settings: &PlayerSettings, mentioned: bool) -> (bool, bool) {
    let play_mention = mentioned && settings.mention_sound;
    let play_chat = !play_mention && settings.chat_sound;
    (play_mention, play_chat)
}
