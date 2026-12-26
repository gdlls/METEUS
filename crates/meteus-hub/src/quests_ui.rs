//! Quest screen (`Quests.open`) and completion feedback (`Quests.completed`).
//!
//! Paper dialogs and toasts do not exist in the v7 simulation, so the dialog's text entries are
//! rendered as a 3-row chest display menu (item name = the first line of the localized entry, lore
//! = its other lines). Completion keeps the chat messages (`quest.completed` + `quest.rewards`) and the
//! success sound; the toast itself has no v7 equivalent.

use crate::progress::QuestScreenEntry;
use crate::runtime::{SharedHub, now_ms};
use mc_text::Component;
use mc_text::layout::split_lines;
use mc_text::minimessage::Placeholder;
use meteus_sim::instance::Instance;
use meteus_sim::item::{Comp, ItemStack};
use platform_ui::quests::{QuestDef, challenge_text, challenges_header, entry_text, reward_line};
use uuid::Uuid;

pub const QUEST_ROWS: u8 = 3;

fn icon(inst: &Instance, key: &str) -> ItemStack {
    let id = inst.item_table().get(key).unwrap_or_default();
    ItemStack::new(id, 1)
}

/// An item with the first line of `text` as its name and the others as its lore.
fn text_item(inst: &Instance, key: &str, text: &Component) -> ItemStack {
    let mut lines = split_lines(text).into_iter().map(|l| l.italic(false));
    let name = lines.next().unwrap_or_else(Component::empty);
    let stack = icon(inst, key).with(Comp::ItemName(name));
    let lore: Vec<Component> = lines.collect();
    if lore.is_empty() {
        stack
    } else {
        stack.with(Comp::Lore(lore))
    }
}

/// Opens the quest screen of `game` (`Quests.open(player, game)`).
pub fn open(inst: &mut Instance, player: Uuid, game: &str) {
    let Some(shared) = inst.service::<SharedHub>() else {
        return;
    };
    let (entries, messages) = {
        let hub = shared.lock();
        (hub.quest_screen(player, game, now_ms()), hub.messages.clone())
    };
    if entries.is_empty() {
        return;
    }
    let mut items = vec![ItemStack::EMPTY; usize::from(QUEST_ROWS) * 9];
    let crowded = entries.len() + 8 > items.len();
    let mut slot = 0;
    for entry in &entries {
        let (key, text) = match entry {
            QuestScreenEntry::Quest {
                quest,
                progress,
                completed,
            } => (
                if *completed {
                    "minecraft:lime_dye"
                } else {
                    "minecraft:paper"
                },
                entry_text(quest, *progress, *completed, &messages),
            ),
            QuestScreenEntry::ChallengesHeader { remaining } => {
                // The challenges start on a row of their own.
                if !crowded {
                    slot = usize::next_multiple_of(slot, 9);
                }
                ("minecraft:book", challenges_header(*remaining, &messages))
            }
            QuestScreenEntry::Challenge { quest } => {
                ("minecraft:writable_book", challenge_text(quest, &messages))
            }
        };
        let Some(place) = items.get_mut(slot) else { break };
        *place = text_item(inst, key, &text);
        slot += 1;
    }
    let title = messages.get("quest.title", &[]);
    inst.open_display_menu(player, QUEST_ROWS, title, items);
}

/// `Quests.completed`: completion message, reward line and the success sound. The Java toast has
/// no v7 equivalent and is omitted.
pub fn announce_completion(inst: &mut Instance, player: Uuid, quest: &QuestDef) {
    let Some(shared) = inst.service::<SharedHub>() else {
        return;
    };
    let messages = shared.lock().messages.clone();
    inst.send_message(
        player,
        &messages.get(
            "quest.completed",
            &[("title", Placeholder::Text(quest.title.clone()))],
        ),
    );
    inst.send_message(player, &reward_line(quest, &messages));
    crate::sound::success(inst, player);
}
