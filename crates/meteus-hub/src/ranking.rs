//! `/ranking` (SettingsCommand: `/settings`, `/ranking` opens `Leaderboards.open(p, ordered(),
//! 0, null)`). Paper dialogs are not available in the v7 simulation, so the same board content is
//! rendered into a 6-row chest display menu: the board header, the top 10 lines, the viewer's own
//! line, the optional search result and the ◀ / search / ▶ / close buttons. Search input uses the
//! anvil rename screen instead of a dialog text input.

use crate::runtime::SharedHub;
use mc_proto::packets::inventory::ClickType;
use mc_text::Component;
use mc_text::minimessage::Placeholder;
use meteus_sim::commands::ROOT;
use meteus_sim::hooks::{
    AnvilRename, ClientMenuClose, CommandFn, InventoryClick, InventoryClose, Priority, Registry,
};
use meteus_sim::instance::Instance;
use meteus_sim::item::{Comp, ItemStack};
use platform_ui::leaderboards::LeaderboardRow;
use std::collections::HashMap;
use uuid::Uuid;

pub const RANKING_ROWS: u8 = 6;
pub const SLOT_HEADER: usize = 4;
pub const SLOT_TOP_COUNT: usize = 10;
/// The first three places in the middle of a row, the other seven below them.
pub const ENTRY_SLOTS: [usize; SLOT_TOP_COUNT] = [12, 13, 14, 19, 20, 21, 22, 23, 24, 25];
pub const SLOT_MINE: usize = 31;
pub const SLOT_FOUND: usize = 32;
pub const SLOT_PREV: usize = 45;
pub const SLOT_FIND: usize = 48;
pub const SLOT_NEXT: usize = 53;
pub const SLOT_CLOSE: usize = 49;

/// The game whose boards come first on this instance (`Leaderboards.home`).
pub fn home_game(instance: &str) -> &'static str {
    let head = instance
        .split(['-', '_'])
        .next()
        .unwrap_or(instance)
        .to_ascii_lowercase();
    match head.as_str() {
        "bw" | "bwlobby" | "bedwars" => "bedwars",
        "skywars" | "sw" => "skywars",
        _ => "",
    }
}

#[derive(Clone, Debug)]
struct RankingView {
    container: i32,
    game: Option<String>,
    index: i64,
    anvil: Option<i32>,
}

/// Per-instance UI state of the open ranking screens (`meteus-hub` resource).
#[derive(Default)]
pub struct RankingUi {
    views: HashMap<Uuid, RankingView>,
}

impl RankingUi {
    pub fn container_of(&self, player: Uuid) -> Option<i32> {
        self.views.get(&player).map(|v| v.container)
    }
}

fn icon(inst: &Instance, key: &str) -> ItemStack {
    let id = inst.item_table().get(key).unwrap_or_default();
    ItemStack::new(id, 1)
}

/// Opens the ranking screen. `game = None` lists every board (home game first), `Some("parkour")`
/// is the `/parkour leaderboard` list. `index` wraps around the board list.
pub fn open(inst: &mut Instance, player: Uuid, game: Option<&str>, index: i64, search: Option<String>) {
    let Some(shared) = inst.service::<SharedHub>() else {
        return;
    };
    let search = search
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let built = {
        let hub = shared.lock();
        let boards = match game {
            Some(g) => hub.leaderboard_by_game(g),
            None => hub.leaderboard_ordered(home_game(inst.name())),
        };
        if boards.is_empty() {
            return;
        }
        let count = boards.len();
        let idx = index.rem_euclid(count as i64) as usize;
        let board = &boards[idx];
        let rows = hub.leaderboard_rows(board, SLOT_TOP_COUNT);
        let mine = hub.leaderboard_standing(board, player);
        let found: Option<LeaderboardRow> = search
            .as_deref()
            .and_then(|name| hub.leaderboard_find(board, name));
        let messages = hub.messages.clone();
        let mut items = vec![ItemStack::EMPTY; usize::from(RANKING_ROWS) * 9];

        let header = messages.get(
            "leaderboard.board",
            &[
                ("board", Placeholder::Text(board.title.clone())),
                ("index", Placeholder::Text((idx + 1).to_string())),
                ("count", Placeholder::Text(count.to_string())),
            ],
        );
        // The whole ranking as a table in the lore, and a head for each place.
        let table = if rows.is_empty() {
            vec![messages.get("leaderboard.empty", &[])]
        } else {
            let mut table = hub.leaderboard_table(board, &rows);
            for (row, entry) in table.iter_mut().zip(&rows) {
                row.mine = mine.as_ref().is_some_and(|m| m.player_name == entry.player_name);
            }
            platform_ui::table::ranking(&messages, &table, 300)
        };
        items[SLOT_HEADER] = icon(inst, "minecraft:paper")
            .with(Comp::ItemName(header.italic(false)))
            .with(Comp::Lore(table.into_iter().map(|l| l.italic(false)).collect()));

        for (slot, row) in ENTRY_SLOTS.into_iter().zip(&rows) {
            let line = hub.leaderboard_line(board, row);
            items[slot] = icon(inst, "minecraft:player_head").with(Comp::ItemName(line.italic(false)));
        }

        let mine_text = match &mine {
            Some(row) => messages.get(
                "leaderboard.mine",
                &[("line", Placeholder::Component(hub.leaderboard_line(board, row)))],
            ),
            None => messages.get("leaderboard.unranked", &[]),
        };
        items[SLOT_MINE] = icon(inst, "minecraft:player_head").with(Comp::ItemName(mine_text.italic(false)));

        if let Some(name) = &search {
            let found_text = match &found {
                Some(row) => messages.get(
                    "leaderboard.found",
                    &[("line", Placeholder::Component(hub.leaderboard_line(board, row)))],
                ),
                None => messages.get(
                    "leaderboard.not-found",
                    &[("name", Placeholder::Text(name.clone()))],
                ),
            };
            items[SLOT_FOUND] =
                icon(inst, "minecraft:player_head").with(Comp::ItemName(found_text.italic(false)));
        }

        let prev_title = boards[(idx + count - 1) % count].title.clone();
        let next_title = boards[(idx + 1) % count].title.clone();
        items[SLOT_PREV] = icon(inst, "minecraft:arrow").with(Comp::ItemName(
            messages
                .get("leaderboard.prev", &[("board", Placeholder::Text(prev_title))])
                .italic(false),
        ));
        items[SLOT_FIND] = icon(inst, "minecraft:compass").with(Comp::ItemName(
            messages.get("leaderboard.find", &[]).italic(false),
        ));
        items[SLOT_NEXT] = icon(inst, "minecraft:arrow").with(Comp::ItemName(
            messages
                .get("leaderboard.next", &[("board", Placeholder::Text(next_title))])
                .italic(false),
        ));
        items[SLOT_CLOSE] = icon(inst, "minecraft:barrier").with(Comp::ItemName(
            messages.get("leaderboard.close", &[]).italic(false),
        ));

        let title: Component = messages.get("leaderboard.title", &[]);
        (items, title, idx)
    };
    let (items, title, idx) = built;
    let Some(cid) = inst.open_display_menu(player, RANKING_ROWS, title, items) else {
        return;
    };
    if inst.resource::<RankingUi>().is_none() {
        inst.insert_resource(RankingUi::default());
    }
    if let Some(ui) = inst.resource_mut::<RankingUi>() {
        ui.views.insert(
            player,
            RankingView {
                container: cid,
                game: game.map(str::to_owned),
                index: idx as i64,
                anvil: None,
            },
        );
    }
}

fn start_search(inst: &mut Instance, player: Uuid, view: RankingView) {
    let Some(shared) = inst.service::<SharedHub>() else {
        return;
    };
    let messages = shared.lock().messages.clone();
    let prompt = messages.get("leaderboard.search", &[]);
    let input = icon(inst, "minecraft:paper").with(Comp::ItemName(Component::text("")));
    let result = icon(inst, "minecraft:paper").with(Comp::ItemName(Component::text("")));
    if let Some(anvil) = inst.open_input_anvil(player, prompt, input, result) {
        if inst.resource::<RankingUi>().is_none() {
            inst.insert_resource(RankingUi::default());
        }
        if let Some(ui) = inst.resource_mut::<RankingUi>() {
            // Opening the anvil replaced the chest screen, whose close hook dropped the view.
            ui.views.insert(
                player,
                RankingView {
                    anvil: Some(anvil),
                    ..view
                },
            );
        }
    }
}

fn on_click(inst: &mut Instance, ev: &mut InventoryClick) {
    let Some(view) = inst
        .resource::<RankingUi>()
        .and_then(|ui| ui.views.get(&ev.player).cloned())
    else {
        return;
    };
    if ev.container != view.container {
        return;
    }
    ev.cancelled = true;
    if !matches!(ev.click, ClickType::Pickup | ClickType::QuickMove) {
        return;
    }
    match ev.slot as usize {
        SLOT_PREV => open(inst, ev.player, view.game.as_deref(), view.index - 1, None),
        SLOT_NEXT => open(inst, ev.player, view.game.as_deref(), view.index + 1, None),
        SLOT_FIND => start_search(inst, ev.player, view),
        SLOT_CLOSE => {
            inst.close_display(ev.player, ev.container);
            if let Some(ui) = inst.resource_mut::<RankingUi>() {
                ui.views.remove(&ev.player);
            }
        }
        _ => {}
    }
}

fn on_rename(inst: &mut Instance, ev: &mut AnvilRename) {
    let Some(view) = inst
        .resource::<RankingUi>()
        .and_then(|ui| ui.views.get(&ev.player).cloned())
    else {
        return;
    };
    if view.anvil != Some(ev.container) {
        return;
    }
    let name = ev.name.trim().to_owned();
    open(inst, ev.player, view.game.as_deref(), view.index, Some(name));
}

fn close_view(inst: &mut Instance, player: Uuid, container: i32) {
    let Some(ui) = inst.resource_mut::<RankingUi>() else {
        return;
    };
    let matches = ui
        .views
        .get(&player)
        .is_some_and(|v| v.container == container || v.anvil == Some(container));
    if matches {
        ui.views.remove(&player);
    }
}

fn on_close(inst: &mut Instance, ev: &mut InventoryClose) {
    close_view(inst, ev.player, ev.container);
}

fn on_client_close(inst: &mut Instance, ev: &mut ClientMenuClose) {
    close_view(inst, ev.player, ev.container);
}

/// Registers the ranking hooks and the `/ranking` command family (`/ranking`, `/랭킹`,
/// `/leaderboard`, `/순위` — SettingsCommand registers `ranking`, `leaderboard`, `순위` for
/// `/settings`; the lobby runs everything on one server, so all aliases exist here).
pub fn install(r: &mut Registry) {
    r.hooks.inventory_click.add(Priority::Highest, false, on_click);
    r.hooks.inventory_close.add(Priority::Normal, false, on_close);
    r.hooks
        .client_menu_close
        .add(Priority::Normal, false, on_client_close);
    r.hooks.anvil_rename.add(Priority::High, false, on_rename);
    for name in ["ranking", "랭킹", "leaderboard", "순위"] {
        let node = r.commands.literal(ROOT, name);
        r.commands.executes(
            node,
            CommandFn(|inst, player, _| open(inst, player, None, 0, None)),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_game_follows_the_instance_head() {
        for name in ["bw-1", "bw_solo", "bwlobby", "bedwars", "bedwars-12"] {
            assert_eq!(home_game(name), "bedwars", "{name}");
        }
        for name in ["skywars", "skywars-1", "sw-2", "SW_lobby"] {
            assert_eq!(home_game(name), "skywars", "{name}");
        }
        for name in ["lobby-1", "lobby2", "pvp_ffa", "bwlobby2"] {
            assert_eq!(home_game(name), "", "{name}");
        }
    }

    #[test]
    fn ranking_menu_slots_match_the_six_row_layout() {
        assert_eq!(RANKING_ROWS, 6);
        let mut slots = ENTRY_SLOTS.to_vec();
        slots.extend([
            SLOT_HEADER,
            SLOT_MINE,
            SLOT_FOUND,
            SLOT_PREV,
            SLOT_FIND,
            SLOT_NEXT,
            SLOT_CLOSE,
        ]);
        slots.sort_unstable();
        slots.dedup();
        assert_eq!(slots.len(), SLOT_TOP_COUNT + 7, "no slot is used twice");
        assert!(slots.iter().all(|s| *s < usize::from(RANKING_ROWS) * 9));
    }
}
