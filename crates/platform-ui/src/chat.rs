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

/// Port of `kr.meteus.core.chat.ChatFilter`.
///
/// Matches banned Korean/English profanity, whole-word short ASCII terms (`ez`), and `ㅇㅁ...`,
/// without blocking everyday words like `"장애물"`.
#[derive(Clone, Debug, Default)]
pub struct ChatFilter;

impl ChatFilter {
    pub fn find<'a>(&self, message: &'a str) -> Option<&'a str> {
        let lower = message.to_lowercase();
        for &word in SUBSTRING_WORDS {
            if lower.contains(word) {
                return Some(word);
            }
        }
        for &word in SHORT_ASCII_WORDS {
            if contains_ascii_word(&lower, word) {
                return Some(word);
            }
        }
        if contains_mother_insult(message) {
            return Some("ㅇㅁ");
        }
        None
    }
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
}

impl ChatGuard {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn remove_player(&mut self, player: Uuid) {
        self.strikes.remove(&player);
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
