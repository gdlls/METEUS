//! Questions answered in chat (`ChatPromptListener`).
use super::*;
use meteus_sim::hooks::{Chat, CommandPreprocess};

/// What the next chat line of a player is for.
#[derive(Clone, Debug)]
pub enum Prompt {
    /// The name of the item in the kit editor.
    ItemName,
    DuelGoal {
        target: Uuid,
        settings: DuelSettings,
    },
    Kit(admin::Question),
}

/// Closes the menu and asks. The answer goes to nobody else.
pub(super) fn ask(inst: &mut Instance, p: Uuid, prompt: Prompt) {
    let (key, args) = match &prompt {
        Prompt::ItemName => ("prompt.item-name", vec![]),
        Prompt::DuelGoal { .. } => ("prompt.duel-goal", vec![]),
        Prompt::Kit(question) => question.text(),
    };
    // First, so that closing the editor knows that it is not over.
    if let Some(state) = inst.resource_mut::<MenuState>() {
        state.prompts.insert(p, prompt);
    }
    close(inst, p);
    say(inst, p, key, &args);
    say(inst, p, "prompt.hint", &[]);
}

fn take(inst: &mut Instance, p: Uuid) -> Option<Prompt> {
    inst.resource_mut::<MenuState>()?.prompts.remove(&p)
}

pub(super) fn chat(inst: &mut Instance, ev: &mut Chat) {
    if ev.cancelled {
        return;
    }
    let Some(prompt) = take(inst, ev.player) else {
        return;
    };
    ev.cancelled = true;
    let text = ev.message.trim();
    let given_up = text.eq_ignore_ascii_case("cancel") || text == "취소";
    if given_up {
        say(inst, ev.player, "prompt.cancelled", &[]);
    }
    answer(inst, ev.player, prompt, (!given_up).then_some(text));
}

/// A command instead of an answer: the question is over.
pub(super) fn command(inst: &mut Instance, ev: &mut CommandPreprocess) {
    if let Some(prompt) = take(inst, ev.player) {
        say(inst, ev.player, "prompt.cancelled", &[]);
        if matches!(prompt, Prompt::ItemName) {
            editor::finish(inst, ev.player);
        }
    }
}

fn answer(inst: &mut Instance, p: Uuid, prompt: Prompt, text: Option<&str>) {
    match prompt {
        Prompt::ItemName => editor::renamed(inst, p, text),
        Prompt::DuelGoal { target, mut settings } => {
            let refused = restriction(inst, p, "대결을 설정할", false).or_else(|| {
                let ctx = context(inst);
                let h = ctx.hub.lock();
                let g = ctx.game.lock();
                g.duel_refusal(&h, p, target).map(str::to_owned)
            });
            if let Some(reason) = refused {
                refuse(inst, p, &reason);
                return;
            }
            match text.map(str::parse::<i32>) {
                Some(Ok(wins @ 1..=10)) => {
                    settings = settings.with_target_wins(wins);
                    say(inst, p, "prompt.duel-goal-set", &[("wins", txt(wins))]);
                    inst.sound_to(p, "minecraft:entity.player.levelup", 1.0, 1.5);
                }
                Some(Ok(_)) => say(inst, p, "prompt.duel-goal-range", &[]),
                Some(Err(_)) => say(inst, p, "prompt.duel-goal-number", &[]),
                None => {}
            }
            let tab = DuelPage::Rounds;
            open(
                inst,
                p,
                Page::Duel {
                    target,
                    settings,
                    tab,
                },
            );
        }
        Prompt::Kit(question) => admin::answer(inst, p, question, text),
    }
}
