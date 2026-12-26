//! HUD state a client keeps across instance moves (scoreboard objectives, teams, boss bars,
//! tab list header/footer, titles) and the helpers that send it.
//!
//! Every HUD packet goes through [`Hud`], which records it in the player's [`ClientMirror`].
//! When the player leaves an instance the mirror clears exactly what the client holds, so the
//! next instance starts from an empty HUD (a respawn does not clear these on the client).

use crate::{PlayerCarry, SessionTx};
use mc_proto::ProtocolVersion;
use mc_proto::packets::display::*;
use mc_text::Component;
use std::collections::BTreeSet;
use uuid::Uuid;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ClientMirror {
    objectives: BTreeSet<String>,
    teams: BTreeSet<String>,
    bossbars: BTreeSet<Uuid>,
    tab_list: bool,
    titles: bool,
}

impl ClientMirror {
    pub fn is_empty(&self) -> bool {
        *self == ClientMirror::default()
    }

    /// Removes everything the client holds.
    pub fn clear(&mut self, tx: &SessionTx, v: ProtocolVersion) {
        for name in std::mem::take(&mut self.objectives) {
            tx.send(&SetObjective {
                name,
                action: ObjectiveAction::Remove,
            });
        }
        for name in std::mem::take(&mut self.teams) {
            tx.send(&SetPlayerTeam {
                name,
                action: TeamAction::Remove,
            });
        }
        for id in std::mem::take(&mut self.bossbars) {
            tx.send(&BossEvent {
                id,
                action: BossAction::Remove,
            });
        }
        if std::mem::take(&mut self.tab_list) {
            let empty = Component::text("").to_nbt(v.number());
            tx.send(&TabList {
                header: empty.clone(),
                footer: empty,
            });
        }
        if std::mem::take(&mut self.titles) {
            tx.send(&ClearTitles { reset: true });
        }
    }
}

/// Sends HUD packets to one player and keeps the mirror in step.
pub struct Hud<'a> {
    carry: &'a mut PlayerCarry,
}

impl<'a> Hud<'a> {
    pub fn new(carry: &'a mut PlayerCarry) -> Self {
        Self { carry }
    }

    /// The player's protocol number (for building components).
    pub fn protocol(&self) -> i32 {
        self.proto()
    }

    fn proto(&self) -> i32 {
        self.carry.version.number()
    }

    pub fn objective(&mut self, name: &str, title: &Component, format: Option<NumberFormat>) {
        let create = self.carry.mirror.objectives.insert(name.to_owned());
        let title = title.to_nbt(self.proto());
        self.carry.tx.send(&SetObjective {
            name: name.to_owned(),
            action: ObjectiveAction::Set {
                create,
                title,
                hearts: false,
                format,
            },
        });
    }

    pub fn remove_objective(&mut self, name: &str) {
        if self.carry.mirror.objectives.remove(name) {
            self.carry.tx.send(&SetObjective {
                name: name.to_owned(),
                action: ObjectiveAction::Remove,
            });
        }
    }

    pub fn display(&mut self, slot: i32, objective: &str) {
        self.carry.tx.send(&SetDisplayObjective {
            slot,
            objective: objective.to_owned(),
        });
    }

    pub fn score(&mut self, owner: &str, objective: &str, value: i32, display: Option<&Component>) {
        let display = display.map(|c| c.to_nbt(self.proto()));
        self.carry.tx.send(&SetScore {
            owner: owner.to_owned(),
            objective: objective.to_owned(),
            value,
            display,
            format: None,
        });
    }

    pub fn reset_score(&mut self, owner: &str, objective: &str) {
        self.carry.tx.send(&ResetScore {
            owner: owner.to_owned(),
            objective: Some(objective.to_owned()),
        });
    }

    /// Creates or updates a team (members are added with [`Hud::team_join`]).
    pub fn team(&mut self, name: &str, params: TeamParams) {
        let action = if self.carry.mirror.teams.insert(name.to_owned()) {
            TeamAction::Add(params, Vec::new())
        } else {
            TeamAction::Update(params)
        };
        self.carry.tx.send(&SetPlayerTeam {
            name: name.to_owned(),
            action,
        });
    }

    pub fn team_join(&mut self, name: &str, members: Vec<String>) {
        if self.carry.mirror.teams.contains(name) {
            self.carry.tx.send(&SetPlayerTeam {
                name: name.to_owned(),
                action: TeamAction::Join(members),
            });
        }
    }

    pub fn team_leave(&mut self, name: &str, members: Vec<String>) {
        if self.carry.mirror.teams.contains(name) {
            self.carry.tx.send(&SetPlayerTeam {
                name: name.to_owned(),
                action: TeamAction::Leave(members),
            });
        }
    }

    pub fn remove_team(&mut self, name: &str) {
        if self.carry.mirror.teams.remove(name) {
            self.carry.tx.send(&SetPlayerTeam {
                name: name.to_owned(),
                action: TeamAction::Remove,
            });
        }
    }

    pub fn tab_list(&mut self, header: &Component, footer: &Component) {
        self.carry.mirror.tab_list = true;
        let p = self.proto();
        self.carry.tx.send(&TabList {
            header: header.to_nbt(p),
            footer: footer.to_nbt(p),
        });
    }

    pub fn boss_bar(&mut self, id: Uuid, title: &Component, progress: f32, color: i32, overlay: i32) {
        let title = title.to_nbt(self.proto());
        if self.carry.mirror.bossbars.insert(id) {
            self.carry.tx.send(&BossEvent {
                id,
                action: BossAction::Add {
                    title,
                    progress,
                    color,
                    overlay,
                    flags: 0,
                },
            });
        } else {
            self.carry.tx.send(&BossEvent {
                id,
                action: BossAction::Title(title),
            });
            self.carry.tx.send(&BossEvent {
                id,
                action: BossAction::Progress(progress),
            });
            self.carry.tx.send(&BossEvent {
                id,
                action: BossAction::Style { color, overlay },
            });
        }
    }

    pub fn boss_progress(&mut self, id: Uuid, progress: f32) {
        if self.carry.mirror.bossbars.contains(&id) {
            self.carry.tx.send(&BossEvent {
                id,
                action: BossAction::Progress(progress),
            });
        }
    }

    pub fn remove_boss_bar(&mut self, id: Uuid) {
        if self.carry.mirror.bossbars.remove(&id) {
            self.carry.tx.send(&BossEvent {
                id,
                action: BossAction::Remove,
            });
        }
    }

    /// Title + subtitle with fade times (ticks).
    pub fn title(&mut self, title: &Component, subtitle: &Component, times: (i32, i32, i32)) {
        self.carry.mirror.titles = true;
        let p = self.proto();
        self.carry.tx.send(&SetTitlesAnimation {
            fade_in: times.0,
            stay: times.1,
            fade_out: times.2,
        });
        self.carry.tx.send(&SetSubtitleText(subtitle.to_nbt(p)));
        self.carry.tx.send(&SetTitleText(title.to_nbt(p)));
    }

    pub fn action_bar(&mut self, text: &Component) {
        self.carry.tx.send(&SetActionBarText(text.to_nbt(self.proto())));
    }
}

/// A sidebar of up to 15 lines drawn with 1.20.3+ score display names and a blank number
/// format. Only changed lines are resent (no duplicate scoreboard packets).
#[derive(Clone, Debug, Default)]
pub struct Sidebar {
    objective: String,
    title: Option<Component>,
    lines: Vec<Component>,
}

impl Sidebar {
    pub fn new(objective: &str) -> Self {
        Self {
            objective: objective.to_owned(),
            title: None,
            lines: Vec::new(),
        }
    }

    /// The title and the lines the client has, or `None` while there is no sidebar.
    pub fn shown(&self) -> Option<(&Component, &[Component])> {
        self.title.as_ref().map(|title| (title, self.lines.as_slice()))
    }

    fn owner(i: usize) -> String {
        format!("#line{i:02}")
    }

    pub fn update(&mut self, hud: &mut Hud<'_>, title: &Component, lines: &[Component]) {
        let lines = &lines[..lines.len().min(15)];
        if self.title.as_ref() != Some(title) {
            let first = self.title.is_none();
            hud.objective(&self.objective, title, Some(NumberFormat::Blank));
            if first {
                hud.display(SLOT_SIDEBAR, &self.objective);
            }
            self.title = Some(title.clone());
        }
        for (i, line) in lines.iter().enumerate() {
            if self.lines.get(i) != Some(line) {
                // Values fall with the line index so the client keeps the order.
                hud.score(&Self::owner(i), &self.objective, -(i as i32), Some(line));
            }
        }
        for i in lines.len()..self.lines.len() {
            hud.reset_score(&Self::owner(i), &self.objective);
        }
        self.lines = lines.to_vec();
    }

    pub fn remove(&mut self, hud: &mut Hud<'_>) {
        if self.title.take().is_some() {
            hud.remove_objective(&self.objective);
        }
        self.lines.clear();
    }
}
