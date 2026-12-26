//! Menu & Dialog specifications (Dialog screen on `1.21.6+` / `>= V771`, 54-slot Chest GUI
//! fallback on `< V771`): Settings menu (omitting dead `show_guild`), Main lobby menu, and
//! Game Selector.

use crate::lang::Messages;
use mc_proto::ProtocolVersion;
use mc_text::Component;
use mc_text::minimessage::Placeholder;
use platform_db::profiles::{Audience, PlayerSettings};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuPresentation {
    /// Native `minecraft:show_dialog` (`>= V771` / 1.21.6+).
    Dialog,
    /// Fallback 54-slot chest container GUI (`< V771`).
    ChestGui,
}

pub fn presentation_for(version: ProtocolVersion) -> MenuPresentation {
    if version >= ProtocolVersion::V771 {
        MenuPresentation::Dialog
    } else {
        MenuPresentation::ChestGui
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum SettingField {
    Audience {
        key: &'static str,
        label: Component,
        options: Vec<(Audience, Component)>,
        current: Audience,
    },
    Toggle {
        key: &'static str,
        label: Component,
        current: bool,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct ChestSlotSpec {
    pub slot: usize,
    pub key: &'static str,
    pub icon_material: &'static str,
    pub title: Component,
    pub lore: Vec<Component>,
}

/// Complete settings UI spec, wiring every live setting (`duel_requests`, `chat_sound`,
/// `show_tier`, `particles`, `only_same_kit`, `chat_filter`, etc.) and omitting dead `show_guild`.
#[derive(Clone, Debug, PartialEq)]
pub struct SettingsMenu {
    pub presentation: MenuPresentation,
    pub title: Component,
    pub body: Component,
    pub fields: Vec<SettingField>,
    pub chest_slots: Vec<ChestSlotSpec>,
}

impl SettingsMenu {
    pub fn build(settings: &PlayerSettings, version: ProtocolVersion, messages: &Messages) -> Self {
        let presentation = presentation_for(version);
        let aud_label = |a: Audience| {
            let suffix = match a {
                Audience::All => "all",
                Audience::Friends => "friends",
                Audience::None => "none",
            };
            messages.get(&format!("settings.audience.{suffix}"), &[])
        };

        let audience_specs: [(&'static str, Audience, &[Audience]); 4] = [
            (
                "private_messages",
                settings.private_messages,
                &[Audience::All, Audience::Friends, Audience::None],
            ),
            (
                "friend_requests",
                settings.friend_requests,
                &[Audience::All, Audience::None],
            ),
            (
                "party_invites",
                settings.party_invites,
                &[Audience::All, Audience::Friends, Audience::None],
            ),
            (
                "duel_requests",
                settings.duel_requests,
                &[Audience::All, Audience::Friends, Audience::None],
            ),
        ];

        let flag_specs: [(&'static str, bool, &'static str); 12] = [
            ("hide_players", settings.hide_players, "GRAY_DYE"),
            ("lobby_fly", settings.lobby_fly, "FEATHER"),
            ("chat_filter", settings.chat_filter, "BARRIER"),
            ("chat_sound", settings.chat_sound, "NOTE_BLOCK"),
            ("mention_sound", settings.mention_sound, "BELL"),
            ("show_tier", settings.show_tier, "NAME_TAG"),
            ("particles", settings.particles, "BLAZE_POWDER"),
            ("only_same_kit", settings.only_same_kit, "IRON_SWORD"),
            ("sound_effects", settings.sound_effects, "JUKEBOX"),
            ("bow_hit_sound", settings.bow_hit_sound, "BOW"),
            ("scoreboard", settings.scoreboard, "PAINTING"),
            ("friend_join_notice", settings.friend_join_notice, "ENDER_PEARL"),
        ];

        let mut fields = Vec::with_capacity(audience_specs.len() + flag_specs.len());
        let mut chest_slots = Vec::with_capacity(audience_specs.len() + flag_specs.len());

        for (idx, &(key, current, opts)) in audience_specs.iter().enumerate() {
            let label = messages.get(&format!("settings.{key}"), &[]);
            fields.push(SettingField::Audience {
                key,
                label: label.clone(),
                options: opts.iter().map(|&a| (a, aud_label(a))).collect(),
                current,
            });
            chest_slots.push(ChestSlotSpec {
                slot: 10 + idx * 2,
                key,
                icon_material: "COMPARATOR",
                title: label,
                lore: vec![aud_label(current)],
            });
        }

        for (idx, &(key, current, icon)) in flag_specs.iter().enumerate() {
            let label = messages.get(&format!("settings.{key}"), &[]);
            fields.push(SettingField::Toggle {
                key,
                label: label.clone(),
                current,
            });
            let row = idx / 7;
            let col = idx % 7;
            let state_text = if current {
                "<green>켜짐</green>"
            } else {
                "<red>꺼짐</red>"
            };
            chest_slots.push(ChestSlotSpec {
                slot: (2 + row) * 9 + 1 + col,
                key,
                icon_material: icon,
                title: label,
                lore: vec![messages.parse(state_text, &[])],
            });
        }

        Self {
            presentation,
            title: messages.get("settings.title", &[]),
            body: messages.get("settings.body", &[]),
            fields,
            chest_slots,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct MenuButton {
    pub id: &'static str,
    pub label: Component,
    pub tooltip: Component,
    pub action: MenuAction,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MenuAction {
    OpenGames,
    OpenLobbies,
    OpenFriends,
    OpenParty,
    OpenSettings,
    OpenCosmetics,
    OpenRanking,
    OpenHelp,
    JoinGame { game: String, mode: Option<String> },
    TransferInstance(String),
    BackMain,
    Close,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GenericDialogMenu {
    pub presentation: MenuPresentation,
    pub title: Component,
    pub body: Component,
    pub columns: u8,
    pub buttons: Vec<MenuButton>,
}

pub fn build_main_menu(online: usize, version: ProtocolVersion, messages: &Messages) -> GenericDialogMenu {
    let buttons = vec![
        MenuButton {
            id: "games",
            label: messages.get_in("lobby", "menu.games", &[]),
            tooltip: messages.get_in("lobby", "menu.games.tip", &[]),
            action: MenuAction::OpenGames,
        },
        MenuButton {
            id: "lobbies",
            label: messages.get_in("lobby", "menu.lobbies", &[]),
            tooltip: messages.get_in("lobby", "menu.lobbies.tip", &[]),
            action: MenuAction::OpenLobbies,
        },
        MenuButton {
            id: "friends",
            label: messages.get_in("lobby", "menu.friends", &[]),
            tooltip: messages.get_in("lobby", "menu.friends.tip", &[]),
            action: MenuAction::OpenFriends,
        },
        MenuButton {
            id: "party",
            label: messages.get_in("lobby", "menu.party", &[]),
            tooltip: messages.get_in("lobby", "menu.party.tip", &[]),
            action: MenuAction::OpenParty,
        },
        MenuButton {
            id: "settings",
            label: messages.get_in("lobby", "menu.settings", &[]),
            tooltip: messages.get_in("lobby", "menu.settings.tip", &[]),
            action: MenuAction::OpenSettings,
        },
        MenuButton {
            id: "cosmetics",
            label: messages.get_in("lobby", "menu.cosmetics", &[]),
            tooltip: messages.get_in("lobby", "menu.cosmetics.tip", &[]),
            action: MenuAction::OpenCosmetics,
        },
        MenuButton {
            id: "ranking",
            label: messages.get_in("lobby", "menu.ranking", &[]),
            tooltip: messages.get_in("lobby", "menu.ranking.tip", &[]),
            action: MenuAction::OpenRanking,
        },
        MenuButton {
            id: "help",
            label: messages.get_in("lobby", "menu.help", &[]),
            tooltip: messages.get_in("lobby", "menu.help.tip", &[]),
            action: MenuAction::OpenHelp,
        },
    ];
    GenericDialogMenu {
        presentation: presentation_for(version),
        title: messages.get_in("lobby", "menu.title", &[]),
        body: messages.get_in(
            "lobby",
            "menu.body",
            &[("online", Placeholder::Text(online.max(1).to_string()))],
        ),
        columns: 2,
        buttons,
    }
}

pub fn build_games_menu(
    counts: &[(String, String, usize)],
    version: ProtocolVersion,
    messages: &Messages,
) -> GenericDialogMenu {
    let buttons = counts
        .iter()
        .map(|(game_id, title_mm, count)| MenuButton {
            id: "game",
            label: messages.parse(title_mm, &[]),
            tooltip: messages.get_in(
                "lobby",
                "games.tip",
                &[("count", Placeholder::Text(count.to_string()))],
            ),
            action: MenuAction::JoinGame {
                game: game_id.clone(),
                mode: None,
            },
        })
        .collect();
    GenericDialogMenu {
        presentation: presentation_for(version),
        title: messages.get_in("lobby", "games.title", &[]),
        body: messages.get_in("lobby", "games.body", &[]),
        columns: 2,
        buttons,
    }
}
