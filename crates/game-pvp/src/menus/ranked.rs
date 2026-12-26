//! Ranked queues and records (`RankedKitSelectorMenu`, `RankedOtherKitsMenu`, `RankedStatsMenu`,
//! `StatsMenu`, `MatchHistoryMenu`).
use super::*;
use crate::network::Stats;
use crate::ranked::{KitRating, Tier, TierView, normalize_kit};

/// The five kits of a rank profile: slot, icon, queue id.
const CARDS: [(usize, &str, &str); 5] = [
    (19, "diamond_sword", "SWORD"),
    (21, "diamond_axe", "AXE"),
    (22, "netherite_chestplate", "NPOT"),
    (23, "golden_apple", "UHC"),
    (25, "splash_potion:strong_healing", "POT"),
];
const MAIN: [(usize, &str, &str); 4] = [
    (10, "diamond_sword", "SWORD"),
    (12, "diamond_axe", "AXE"),
    (14, "golden_apple", "UHC"),
    (16, "splash_potion:strong_healing", "POT"),
];

/// `12,345`.
pub(super) fn thousands(value: i64) -> String {
    let digits = value.unsigned_abs().to_string();
    let mut out = String::new();
    if value < 0 {
        out.push('-');
    }
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn winrate(wins: i32, losses: i32) -> String {
    match wins + losses {
        0 => "0전".to_owned(),
        n => format!("{:.1}%, {n}전", 100.0 * f64::from(wins) / f64::from(n)),
    }
}

/// `배치 2/5판` or the tier with its rating.
fn standing(view: &TierView) -> [(&'static str, Arg); 7] {
    let mut progress = view.progress_line();
    if !progress.is_empty() {
        progress.insert_str(0, "<dark_gray>");
    }
    [
        ("played", txt(view.placement_played)),
        ("total", txt(view.placement_total)),
        ("left", txt((view.placement_total - view.placement_played).max(0))),
        ("tier", mini(view.ui_label())),
        ("title", txt(view.tier.title())),
        ("rating", txt(view.display_rating())),
        ("progress", mini(progress)),
    ]
}

fn queue_button(
    panel: &mut Panel<'_>,
    g: &PvpNetwork,
    p: Uuid,
    slot: usize,
    icon: &str,
    id: &str,
    other: bool,
) {
    let now = meteus_hub::runtime::now_ms();
    let Some(kit) = g.ranked_kit(id) else {
        return;
    };
    let queued = g.ranked.queue.ticket(p).map(|t| t.kit.as_str());
    let view = g.ranked.kit_view(p, id, now);
    let rating = g.ranked.kit_rating(p, id);
    let state = if queued == Some(normalize_kit(id).as_str()) {
        "<red>▶ 클릭하여 대기열 취소</red>"
    } else if queued.is_some() && !other {
        "<yellow>▶ 클릭하여 종목 변경</yellow>"
    } else {
        "<green>▶ 클릭하여 대기열 등록</green>"
    };
    let streak = if rating.streak > 0 {
        format!("<gray>연승: <gold>{}연승</gold></gray>", rating.streak)
    } else {
        String::new()
    };
    let mut args = standing(&view).to_vec();
    if other {
        // The list of other kits leaves the way to the next tier out.
        args.retain(|(name, _)| *name != "progress");
        args.push(("progress", mini("")));
    }
    args.extend([
        ("name", txt(&kit.display_name)),
        ("id", txt(id)),
        ("wins", txt(rating.wins)),
        ("losses", txt(rating.losses)),
        ("streak", mini(streak)),
        ("waiting", txt(g.ranked.queue.waiting(&normalize_kit(id)))),
        ("state", mini(state)),
    ]);
    let key = if view.placed() {
        "queue.kit"
    } else {
        "queue.kit-placing"
    };
    panel.show(slot, icon, key, &args);
    panel.act(slot, Action::Rank(id.to_owned()));
}

fn queues(panel: &mut Panel<'_>, g: &PvpNetwork, p: Uuid) {
    panel.title("queue.title", &[]);
    panel.fill("gray");
    let cfg = &g.ranked.config;
    panel.show(
        4,
        "nether_star",
        "queue.info",
        &[("count", txt(cfg.placement_matches))],
    );
    for (slot, icon, id) in MAIN {
        queue_button(panel, g, p, slot, icon, id, false);
    }
    panel.show(22, "chest", "queue.others", &[]);
    panel.go(22, Page::RankedOther);
    panel.close(26, "common.close-bold");
}

fn other_queues(panel: &mut Panel<'_>, g: &PvpNetwork, p: Uuid) {
    panel.title("queue.other-title", &[]);
    panel.fill("gray");
    panel.show(4, "nether_star", "queue.other-info", &[]);
    let others = g
        .kits
        .display_kits()
        .into_iter()
        .filter(|k| !MAIN.iter().any(|(_, _, id)| normalize_kit(&k.id) == *id));
    for (slot, kit) in kits::SLOTS.into_iter().zip(others) {
        queue_button(panel, g, p, slot, &kits::symbol(kit), &kit.id, true);
    }
    panel.show(36, "arrow", "queue.back", &[]);
    panel.go(36, Page::Ranked);
    panel.close(44, "common.close-red");
}

fn card(panel: &mut Panel<'_>, g: &PvpNetwork, id: Uuid, slot: usize, icon: &str, kit: &str) {
    let view = g.ranked.kit_view(id, kit, meteus_hub::runtime::now_ms());
    let r: KitRating = g.ranked.kit_rating(id, kit);
    let streak = match r.streak {
        s if s > 0 => format!(
            "<gray>현재 연승 <yellow>{s}</yellow> <dark_gray>(최고 {})</dark_gray>",
            r.best_streak
        ),
        s if s < 0 => format!(
            "<gray>현재 연패 <red>{}</red> <dark_gray>(최고 연승 {})</dark_gray>",
            -s, r.best_streak
        ),
        _ => String::new(),
    };
    let mut args = standing(&view).to_vec();
    args.extend([
        ("name", txt(g.ranked_display(kit))),
        ("id", txt(kit)),
        ("bar", mini(bar(view.progress()))),
        ("percent", txt(percent(view.progress()))),
        ("wins", txt(r.wins)),
        ("losses", txt(r.losses)),
        ("winrate", txt(winrate(r.wins, r.losses))),
        ("streak", mini(streak)),
        ("peak", mini(peak(r.peak_tier, r.peak_rating, "최고"))),
    ]);
    let key = if view.placed() {
        "rank.kit"
    } else {
        "rank.kit-placing"
    };
    panel.show(slot, icon, key, &args);
}

fn peak(tier: Tier, rating: f64, label: &str) -> String {
    if tier.is_ranked() {
        format!("<gray>{label} {} <white>/ {rating:.0}", tier.ui_prefix())
    } else {
        String::new()
    }
}

fn profile(panel: &mut Panel<'_>, h: &HubService, g: &PvpNetwork, p: Uuid, id: Uuid) {
    let name = g.name(h, id);
    let own = p == id;
    panel.title(
        if own { "rank.title-own" } else { "rank.title" },
        &[("name", txt(&name))],
    );
    panel.fill("black");
    let now = meteus_hub::runtime::now_ms();
    let view = g.ranked.overall_view(id, now);
    let (wins, losses) = g.ranked.record(id);
    let best = g.ranked.overall.get(&id).copied().unwrap_or_default();
    let next = match view.points_to_next() {
        Some(points) if points >= 0 => format!("<gray>다음 티어까지 <yellow>+{points}</yellow>"),
        _ => String::new(),
    };
    let mut args = standing(&view).to_vec();
    args.extend([
        ("name", txt(&name)),
        ("bar", mini(bar(view.progress()))),
        ("percent", txt(percent(view.progress()))),
        ("next", mini(next)),
        ("wins", txt(wins)),
        ("losses", txt(losses)),
        ("winrate", txt(winrate(wins, losses))),
        ("peak", mini(peak(best.peak_tier, best.peak_rating, "최고 종합"))),
        ("skin", txt(if own { "내 스킨" } else { "플레이어 스킨" })),
    ]);
    let key = if view.placed() {
        "rank.head"
    } else {
        "rank.head-placing"
    };
    panel.face(4, h, id, &name, key, &args);
    for (slot, icon, kit) in CARDS {
        card(panel, g, id, slot, icon, kit);
    }
    let cfg = &g.ranked.config;
    let s = cfg.target_top_share;
    let share = |a: usize, b: usize| txt(format!("{:.1}%", (s[a] - s[b]) * 100.0));
    panel.show(
        31,
        "nether_star",
        "rank.guide",
        &[
            ("ht5", mini(Tier::Ht5.ui_prefix())),
            ("ht5-title", txt(Tier::Ht5.title())),
            ("ht5-share", share(0, 1)),
            ("ht4", mini(Tier::Ht4.ui_prefix())),
            ("ht4-title", txt(Tier::Ht4.title())),
            ("ht4-share", share(2, 3)),
            ("ht3", mini(Tier::Ht3.ui_prefix())),
            ("ht3-title", txt(Tier::Ht3.title())),
            ("ht3-share", share(4, 5)),
            ("lt1", mini(Tier::Lt1.ui_prefix())),
            ("lt1-title", txt(Tier::Lt1.title())),
            ("ht1", mini(Tier::Ht1.ui_prefix())),
            ("ht1-title", txt(Tier::Ht1.title())),
            ("count", txt(cfg.placement_matches)),
            ("buffer", txt(format!("{:.0}", cfg.demotion_buffer))),
            ("days", txt(cfg.retired_after_days)),
        ],
    );
    panel.show(36, "arrow", "rank.back", &[]);
    panel.go(36, Page::Stats(id));
    panel.show(40, "barrier", "rank.close", &[]);
    panel.act(40, Action::Close);
}

/// `/랭크 전적` in the plugin's order: 1 + how many players have more.
fn place(g: &PvpNetwork, own: u64, of: impl Fn(&Stats) -> u64) -> usize {
    1 + g.stats.values().filter(|s| of(s) > own).count()
}

fn stats(panel: &mut Panel<'_>, h: &HubService, g: &PvpNetwork, id: Uuid) {
    let name = g.name(h, id);
    panel.title("stats.title", &[("name", txt(&name))]);
    panel.fill("gray");
    let now = meteus_hub::runtime::now_ms();
    let view = g.ranked.overall_view(id, now);
    let rating = if view.placed() {
        format!("{} RR", thousands(view.display_rating()))
    } else {
        format!("배치 {}/{}", view.placement_played, view.placement_total)
    };
    let (wins, losses) = g.ranked.record(id);
    let played = wins + losses;
    let mut rate = percent(if played > 0 {
        f64::from(wins) / f64::from(played)
    } else {
        0.0
    });
    if played > 0 {
        rate += &format!(" ({}전)", thousands(played.into()));
    }
    let kit = |kit: &str| {
        let v = g.ranked.kit_view(id, kit, now);
        mini(if v.placed() {
            format!("<#8AB4FF>{} RR</#8AB4FF>", thousands(v.display_rating()))
        } else {
            format!(
                "<yellow>배치 {}/{}판</yellow>",
                v.placement_played, v.placement_total
            )
        })
    };
    panel.show(
        11,
        "nether_star",
        "stats.ranked",
        &[
            ("tier", mini(view.ui_label())),
            ("rating", txt(rating)),
            ("wins", txt(thousands(wins.into()))),
            ("losses", txt(thousands(losses.into()))),
            ("winrate", txt(rate)),
            ("sword", kit("SWORD")),
            ("axe", kit("AXE")),
            ("npot", kit("NPOT")),
            ("uhc", kit("UHC")),
            ("pot", kit("POT")),
        ],
    );
    panel.click(11, Action::Open(Page::History(id, 0)));
    panel.right(11, Action::Open(Page::RankStats(id)));

    let tier = if view.placed() {
        format!("{} <gray>({} RR)</gray>", view.ui_label(), view.display_rating())
    } else {
        view.ui_label()
    };
    let prof = h.profile(id);
    let rank = match h.rank(id).prefix() {
        "" => String::new(),
        title => format!("<white>칭호: {title}"),
    };
    let joined = prof
        .and_then(|prof| prof.first_seen_ms)
        .map_or_else(String::new, |ms| {
            let date = platform_ui::display::seoul_date_string(ms).replace('-', ".");
            format!("<white>최초 접속: <#8AB4FF>{date}</#8AB4FF>")
        });
    panel.face(
        13,
        h,
        id,
        &name,
        "stats.profile",
        &[
            ("name", txt(&name)),
            ("tier", mini(tier)),
            ("rank", mini(rank)),
            ("joined", mini(joined)),
        ],
    );

    let mut s = g.stats.get(&id).cloned().unwrap_or_default();
    s.rollover(now);
    let day = |i: usize| {
        let date = s.day.clone();
        move |o: &Stats| if o.day == date { o.today[i] } else { 0 }
    };
    let month = |i: usize| {
        let date = s.month.clone();
        move |o: &Stats| if o.month == date { o.monthly[i] } else { 0 }
    };
    let row = |value: u64, rank: usize| {
        mini(format!(
            "<#8AB4FF>{}</#8AB4FF> <gray>({}등)</gray>",
            thousands(value as i64),
            thousands(rank as i64)
        ))
    };
    let total = s.kills + s.deaths;
    let streak = if s.streak > 0 {
        format!(
            "<white>현재 연속 킬: <#8AB4FF>{}</#8AB4FF>",
            thousands(s.streak as i64)
        )
    } else {
        String::new()
    };
    panel.show(
        15,
        "diamond_sword",
        "stats.overall",
        &[
            ("day-kills", row(s.today[0], place(g, s.today[0], day(0)))),
            ("month-kills", row(s.monthly[0], place(g, s.monthly[0], month(0)))),
            ("kills", row(s.kills, place(g, s.kills, |o| o.kills))),
            ("day-deaths", row(s.today[1], place(g, s.today[1], day(1)))),
            (
                "month-deaths",
                row(s.monthly[1], place(g, s.monthly[1], month(1))),
            ),
            ("deaths", row(s.deaths, place(g, s.deaths, |o| o.deaths))),
            (
                "winrate",
                txt(percent(if total > 0 {
                    s.kills as f64 / total as f64
                } else {
                    0.0
                })),
            ),
            (
                "best",
                row(s.best_streak, place(g, s.best_streak, |o| o.best_streak)),
            ),
            ("streak", mini(streak)),
        ],
    );
    panel.show(18, "arrow", "stats.menu", &[]);
    panel.go(18, Page::Main);
    main_lobby(panel, 26);
}

fn history(panel: &mut Panel<'_>, h: &HubService, g: &PvpNetwork, id: Uuid, index: usize) {
    let name = g.name(h, id);
    panel.title("history.title", &[("name", txt(&name))]);
    panel.fill("gray");
    let records: Vec<_> = g
        .history
        .iter()
        .rev()
        .filter(|m| m.winner == id || m.loser == id)
        .collect();
    let size = kits::SLOTS.len();
    let index = index.min(records.len().div_ceil(size).max(1) - 1);
    let now = meteus_hub::runtime::now_ms();
    for (slot, m) in kits::SLOTS.into_iter().zip(records.iter().skip(index * size)) {
        let won = m.winner == id;
        let (item, key, other) = if won {
            ("lime_concrete", "history.won", m.loser)
        } else {
            ("red_concrete", "history.lost", m.winner)
        };
        let kit = g.ranked_kit(&m.kit).map_or("일반", |k| k.display_name.as_str());
        let [mine, theirs] = if won { m.score } else { [m.score[1], m.score[0]] };
        panel.show(
            slot,
            item,
            key,
            &[
                ("name", txt(g.name(h, other))),
                ("kit", txt(kit)),
                ("mode", txt(if m.ranked { "랭크전" } else { "듀얼" })),
                ("mine", txt(mine)),
                ("theirs", txt(theirs)),
                ("time", txt(ago(now - m.at))),
            ],
        );
    }
    if records.is_empty() {
        panel.show(22, "paper", "history.empty", &[]);
    }
    panel.show(49, "dark_oak_door", "history.back", &[]);
    panel.go(49, Page::Stats(id));
    if index > 0 {
        panel.turn(45, "common.previous", Page::History(id, index - 1));
    }
    if (index + 1) * size < records.len() {
        panel.turn(53, "common.next", Page::History(id, index + 1));
    }
}

pub(super) fn render(panel: &mut Panel<'_>, h: &HubService, g: &PvpNetwork, p: Uuid, page: &Page) {
    match *page {
        Page::Ranked => queues(panel, g, p),
        Page::RankedOther => other_queues(panel, g, p),
        Page::RankStats(id) => profile(panel, h, g, p, id),
        Page::Stats(id) => stats(panel, h, g, id),
        Page::History(id, index) => history(panel, h, g, id, index),
        _ => {}
    }
}
