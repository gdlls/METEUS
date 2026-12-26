//! Quest screen (`Quests.open`) and completion feedback (`Quests.completed`).
//!
//! Paper dialogs and toasts do not exist in the v7 simulation, so the dialog's text entries are
//! rendered as a 3-row chest display menu (item name = the content title, lore = the localized
//! entry line). Completion keeps the chat messages (`quest.completed` + `quest.rewards`) and the
//! success sound; the toast itself has no v7 equivalent.

use crate::progress::QuestScreenEntry;
use crate::runtime::{SharedHub, now_ms};
use mc_text::Component;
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
    let capacity = items.len();
    for (i, entry) in entries.iter().enumerate().take(capacity) {
        items[i] = match entry {
            QuestScreenEntry::Quest {
                quest,
                progress,
                completed,
            } => icon(inst, "minecraft:paper")
                .with(Comp::ItemName(Component::text(quest.title.clone()).italic(false)))
                .with(Comp::Lore(vec![
                    entry_text(quest, *progress, *completed, &messages).italic(false),
                ])),
            QuestScreenEntry::ChallengesHeader { remaining } => icon(inst, "minecraft:book").with(
                Comp::ItemName(challenges_header(*remaining, &messages).italic(false)),
            ),
            QuestScreenEntry::Challenge { quest } => icon(inst, "minecraft:writable_book")
                .with(Comp::ItemName(Component::text(quest.title.clone()).italic(false)))
                .with(Comp::Lore(vec![challenge_text(quest, &messages).italic(false)])),
        };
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
