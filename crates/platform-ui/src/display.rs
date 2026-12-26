//! Sidebars (`DefaultBoard`), tab list header/footer, rank-sorted name tags, and fake
//! advancement toasts.

use crate::lang::Messages;
use mc_proto::ProtocolVersion;
use mc_proto::packets::display::{TeamParams, TeamRule};
use mc_text::minimessage::Placeholder;
use mc_text::{Component, Named, layout};
use meteus_sim::display::{Hud, Sidebar};
use platform_db::ranks::Rank;
use std::collections::HashMap;
use uuid::Uuid;

/// What players call an instance: `lobby-1` is `로비 #1`, `bridge-2v2` is `더 브릿지 2v2`.
pub fn instance_label(id: &str) -> String {
    let (head, tail) = id.split_once(['-', '_']).unwrap_or((id, ""));
    let name = match head {
        "lobby" => "로비",
        "pvp" => "PvP",
        "bw" | "bedwars" | "bwlobby" => "배드워즈",
        "skywars" => "스카이워즈",
        "bridge" => "더 브릿지",
        "buildbattle" => "빌드 배틀",
        "tntrun" => "TNT 런",
        "build" => "빌드",
        _ => return "METEUS".to_owned(),
    };
    let place = match (head, tail) {
        ("bwlobby", _) | (_, "lobby") => "로비",
        ("buildbattle", "team") => "듀오",
        (_, "team") => "팀",
        (_, "gtb") => "건축 맞히기",
        (_, "ffa") => "연습장",
        (_, "uhc") => "난투장",
        (_, "pot") => "POT",
        (_, "underwater") => "수중전",
        ("bridge", mode) => mode,
        (_, n) if !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) => return format!("{name} #{n}"),
        _ => "",
    };
    if place.is_empty() {
        name.to_owned()
    } else {
        format!("{name} {place}")
    }
}

/// Lines a sidebar can show.
pub const SIDEBAR_LINES: usize = 15;
/// Widest sidebar line: more would cover the middle of a small screen.
pub const SIDEBAR_WIDTH: u32 = 220;

/// Makes the lines fit into a sidebar: the last blank lines go first when there are too many, then
/// lines from before the footer; lines that are too wide are cut.
pub fn fit_sidebar(lines: &[Component]) -> Vec<Component> {
    let mut lines: Vec<Component> = lines.iter().map(|l| layout::fit(l, SIDEBAR_WIDTH)).collect();
    while lines.len() > SIDEBAR_LINES {
        let at = lines
            .iter()
            .rposition(|l| l.plain().trim().is_empty())
            .unwrap_or(lines.len() - 2);
        lines.remove(at);
    }
    lines
}

/// Formats a UTC Unix timestamp (ms) into `YYYY.MM.DD` in `Asia/Seoul` (UTC+9).
pub fn seoul_date_string(now_ms: i64) -> String {
    let seoul_secs = now_ms.div_euclid(1000) + 9 * 3600;
    let days = seoul_secs.div_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}.{m:02}.{d:02}")
}

/// Howard Hinnant's civil-from-days algorithm (exact Gregorian date without external crates).
pub(crate) fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    let y = y + i64::from(m <= 2);
    (y, m as u32, d as u32)
}

/// Wrapper around `meteus_sim::display::Sidebar` preserving `DefaultBoard` layout and
/// suppressing duplicate packets when content did not change.
#[derive(Clone, Debug)]
pub struct BoardView {
    sidebar: Sidebar,
}

impl BoardView {
    pub fn new(objective: &str) -> Self {
        Self {
            sidebar: Sidebar::new(objective),
        }
    }

    pub fn update_custom(&mut self, hud: &mut Hud<'_>, title: &Component, lines: &[Component]) {
        self.sidebar.update(hud, title, &fit_sidebar(lines));
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_default(
        &mut self,
        hud: &mut Hud<'_>,
        messages: &Messages,
        instance_id: &str,
        rank: Rank,
        coins: i64,
        online: usize,
        now_ms: i64,
    ) {
        let date = seoul_date_string(now_ms);
        let header = messages.get(
            "sidebar.header",
            &[
                ("date", Placeholder::Text(date)),
                ("server", Placeholder::Text(instance_label(instance_id))),
            ],
        );
        let rank_style = if rank == Rank::Default {
            "<gray>일반</gray>"
        } else {
            rank.prefix()
        };
        let rank_line = messages.get(
            "sidebar.rank",
            &[("rank", Placeholder::Component(messages.parse(rank_style, &[])))],
        );
        let coin_line = messages.get(
            "sidebar.coins",
            &[("coins", Placeholder::Text(format_commas(coins)))],
        );
        let online_line = messages.get(
            "sidebar.online",
            &[("online", Placeholder::Text(online.to_string()))],
        );
        let title = messages.get("sidebar.title", &[]);
        let footer = messages.get("sidebar.footer", &[]);
        self.sidebar.update(
            hud,
            &title,
            &[
                header,
                Component::text(""),
                rank_line,
                coin_line,
                Component::text(""),
                online_line,
                Component::text(""),
                footer,
            ],
        );
    }

    pub fn remove(&mut self, hud: &mut Hud<'_>) {
        self.sidebar.remove(hud);
    }
}

pub fn format_commas(n: i64) -> String {
    let neg = n < 0;
    let digits = n.unsigned_abs().to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3 + usize::from(neg));
    if neg {
        out.push('-');
    }
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// Tab list header/footer view with change suppression (`last_total`, `last_server`).
#[derive(Clone, Debug, Default)]
pub struct TabListView {
    last_total: Option<usize>,
    last_server: String,
    header: Option<Component>,
    footer: Option<Component>,
}

impl TabListView {
    pub fn refresh(&mut self, hud: &mut Hud<'_>, messages: &Messages, online: usize, instance_id: &str) {
        let server = instance_label(instance_id);
        if self.last_total != Some(online) || self.last_server != server || self.header.is_none() {
            self.last_total = Some(online);
            self.last_server = server.clone();
            self.header = Some(messages.get("tab.header", &[]));
            self.footer = Some(messages.get(
                "tab.footer",
                &[
                    ("online", Placeholder::Text(online.to_string())),
                    ("server", Placeholder::Text(server)),
                ],
            ));
        }
        if let (Some(h), Some(f)) = (&self.header, &self.footer) {
            hud.tab_list(h, f);
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct NameTagOverride {
    pub prefix: Component,
    pub color: Named,
    pub suffix: Component,
}

/// Manages rank-sorted scoreboard teams (`m<99 - precedence><uuid8>`) per viewer HUD.
#[derive(Clone, Debug, Default)]
pub struct NameTagView {
    active_teams: HashMap<Uuid, String>,
    overrides: HashMap<Uuid, NameTagOverride>,
}

impl NameTagView {
    pub fn team_name(player: Uuid, rank: Rank) -> String {
        let hex = player.simple().to_string();
        format!(
            "m{:02}{}",
            99_usize.saturating_sub(rank.precedence() as usize),
            &hex[..8]
        )
    }

    pub fn set_override(&mut self, player: Uuid, tag: NameTagOverride) {
        self.overrides.insert(player, tag);
    }

    pub fn clear_override(&mut self, player: Uuid) {
        self.overrides.remove(&player);
    }

    pub fn apply(
        &mut self,
        hud: &mut Hud<'_>,
        messages: &Messages,
        target: Uuid,
        target_name: &str,
        rank: Rank,
    ) {
        let next_team = Self::team_name(target, rank);
        if let Some(prev) = self.active_teams.get(&target)
            && prev != &next_team
        {
            hud.remove_team(prev);
        }
        let tag = self.overrides.get(&target).cloned().unwrap_or_else(|| {
            let prefix = if rank == Rank::Default {
                Component::text("")
            } else {
                messages.parse(&format!("{} ", rank.prefix()), &[])
            };
            NameTagOverride {
                prefix,
                color: named_color_for_rank(rank),
                suffix: Component::text(""),
            }
        });
        let proto = hud.protocol();
        hud.team(
            &next_team,
            TeamParams {
                display: Component::text(&next_team).to_nbt(proto),
                options: 0,
                nametag: TeamRule::Always,
                collision: TeamRule::Always,
                color: tag.color as i32,
                prefix: tag.prefix.to_nbt(proto),
                suffix: tag.suffix.to_nbt(proto),
            },
        );
        hud.team_join(&next_team, vec![target_name.to_owned()]);
        self.active_teams.insert(target, next_team);
    }

    pub fn remove_player(&mut self, hud: &mut Hud<'_>, player: Uuid) {
        self.overrides.remove(&player);
        if let Some(team) = self.active_teams.remove(&player) {
            hud.remove_team(&team);
        }
    }
}

pub fn named_color_for_rank(rank: Rank) -> Named {
    let raw = rank.name_color().trim_matches(|c| c == '<' || c == '>');
    Named::from_name(raw).unwrap_or(Named::White)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToastFrame {
    Task = 0,
    Challenge = 1,
    Goal = 2,
}

/// Fake advancement toast popup (`Toasts.java`), encoded cleanly for 1.20.4–26.4.1.
#[derive(Clone, Debug, PartialEq)]
pub struct Toast {
    pub id: String,
    pub icon_item: String,
    pub title: Component,
    pub frame: ToastFrame,
}

impl Toast {
    pub fn new(id_suffix: u64, icon_item: impl Into<String>, title: Component, frame: ToastFrame) -> Self {
        Self {
            id: format!("meteus:toast/{id_suffix}"),
            icon_item: icon_item.into(),
            title,
            frame,
        }
    }

    /// Encodes the packet payload for `PlayClientboundUpdateAdvancements` (without leading packet id)
    /// so it works cleanly across all supported protocols when sent or tested.
    pub fn encode_add_advancement(&self, v: ProtocolVersion, icon_protocol_id: i32) -> Vec<u8> {
        use mc_proto::buf::{Writer, put_nbt};
        let mut out = Vec::with_capacity(128);
        // reset = false
        out.put_bool(false);
        // added count = 1
        out.put_varint(1);
        out.put_string(&self.id);
        // parent = None
        out.put_bool(false);
        // display = Some(...)
        out.put_bool(true);
        put_nbt(&mut out, Some(&self.title.to_nbt(v.number())));
        put_nbt(&mut out, Some(&Component::text("").to_nbt(v.number())));
        // icon ItemStack (1 item with no custom components)
        if v < ProtocolVersion::V766 {
            out.put_bool(true);
            out.put_varint(icon_protocol_id);
            out.put_u8(1);
            put_nbt(&mut out, None);
        } else {
            // A stack is count then id; the item template of 26.1+ is id then count.
            if v >= ProtocolVersion::V775 {
                out.put_varint(icon_protocol_id);
                out.put_varint(1);
            } else {
                out.put_varint(1);
                out.put_varint(icon_protocol_id);
            }
            out.put_varint(0); // added components
            out.put_varint(0); // removed components
        }
        out.put_varint(self.frame as i32);
        // flags: show_toast (0x02) | hidden (0x04) = 0x06
        out.put_i32(0x06);
        // The position on the tab: part of the display until 26.2, after it since 26.3.
        let position = |out: &mut Vec<u8>| {
            out.put_f32(0.0);
            out.put_f32(0.0);
        };
        if v < ProtocolVersion::V777 {
            position(&mut out);
        }
        // requirements: [["done"]]
        out.put_varint(1);
        out.put_varint(1);
        out.put_string("done");
        // telemetry = false
        out.put_bool(false);
        if v >= ProtocolVersion::V777 {
            position(&mut out);
        }
        // removed count = 0
        out.put_varint(0);
        // progress map: 1 entry (id -> "done" granted at 1)
        out.put_varint(1);
        out.put_string(&self.id);
        out.put_varint(1);
        out.put_string("done");
        out.put_bool(true);
        out.put_i64(1);
        // show_advancements = false on 1.21.5+
        if v >= ProtocolVersion::V770 {
            out.put_bool(false);
        }
        out
    }

    pub fn encode_remove_advancement(&self, v: ProtocolVersion) -> Vec<u8> {
        use mc_proto::buf::Writer;
        let mut out = Vec::with_capacity(64);
        out.put_bool(false); // reset
        out.put_varint(0); // added
        out.put_varint(1); // removed
        out.put_string(&self.id);
        out.put_varint(0); // progress
        if v >= ProtocolVersion::V770 {
            out.put_bool(false);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instances_have_names_players_understand() {
        for (id, label) in [
            ("lobby-2", "로비 #2"),
            ("skywars-lobby", "스카이워즈 로비"),
            ("skywars-team", "스카이워즈 팀"),
            ("skywars", "스카이워즈"),
            ("bridge-4v4", "더 브릿지 4v4"),
            ("buildbattle-team", "빌드 배틀 듀오"),
            ("bwlobby", "배드워즈 로비"),
            ("bw-atlantis", "배드워즈"),
            ("pvp_lobby", "PvP 로비"),
            ("pvp_uhc", "PvP 난투장"),
            ("somewhere", "METEUS"),
        ] {
            assert_eq!(instance_label(id), label, "{id}");
        }
    }

    #[test]
    fn a_sidebar_keeps_its_footer_and_loses_blank_lines_first() {
        let mut lines: Vec<Component> = (0..15).map(|i| Component::text(format!("{i}"))).collect();
        lines.insert(3, Component::empty());
        lines.push(Component::text("x".repeat(80)));
        let fitted = fit_sidebar(&lines);
        assert_eq!(fitted.len(), SIDEBAR_LINES);
        assert!(fitted.iter().all(|l| !l.plain().is_empty()));
        assert!(fitted[14].plain().starts_with("xxx") && layout::width(&fitted[14]) <= SIDEBAR_WIDTH);
    }
}
