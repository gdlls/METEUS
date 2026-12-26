//! Platform bindings used by the composition root. Only profile snapshots and messages
//! cross instance boundaries. All player/packet operations stay on their owning instance.
use crate::routing::{InstanceMeta, InstanceRole, InstanceState};
use crate::social::Channel;
use crate::{GlobalCommandOutput, HubService};
use mc_text::Component;
use mc_text::minimessage::Placeholder;
use meteus_sim::commands::ROOT;
use meteus_sim::hooks::{CommandFn, CommandPreprocess, LeaveReason, Priority, Registry};
use meteus_sim::instance::Instance;
use parking_lot::Mutex;
use platform_db::profiles::{ActivePunishment, PlayerProfile};
use platform_db::ranks::Rank;
use platform_social::moderation::format_remaining_ms;
use platform_ui::chat::{ChatCheck, should_play_chat_sound};
use platform_ui::lang::Messages;
use std::collections::HashMap;
use std::sync::Arc;
use uuid::Uuid;

pub type SharedHub = Mutex<HubService>;

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

fn role(id: &str) -> InstanceRole {
    let head = id.split(['-', '_']).next().unwrap_or(id);
    if head.eq_ignore_ascii_case("bwlobby") || head.eq_ignore_ascii_case("bw") {
        return InstanceRole::Bedwars;
    }
    InstanceRole::parse(head).unwrap_or(InstanceRole::Dev)
}

/// What a banned player reads instead of the game.
pub fn ban_screen(messages: &Messages, reason: &str, expires_at_ms: Option<i64>, now: i64) -> Component {
    let remaining = format_remaining_ms(expires_at_ms.map(|t| t.saturating_sub(now)));
    let args = [
        ("reason", Placeholder::text(reason)),
        ("remaining", Placeholder::Text(remaining)),
    ];
    messages.get_in("proxy", "login.banned", &args)
}

pub fn build<'a>(messages: Arc<Messages>, names: impl Iterator<Item = &'a str>) -> Arc<SharedHub> {
    let mut hub = HubService::new(messages);
    for name in names {
        hub.router.register_instance(InstanceMeta {
            id: name.into(),
            role: role(name),
            soft_cap: usize::MAX,
            hard_cap: usize::MAX,
            state: InstanceState::Open,
            online: 0,
            mspt_ms: 0.0,
            last_heartbeat_ms: now_ms(),
        });
    }
    Arc::new(Mutex::new(hub))
}

impl HubService {
    /// Attaches a joining player using the profile loaded and cached at login when present,
    /// falling back to a fresh in-memory profile otherwise.
    pub fn attach(&mut self, id: Uuid, name: &str, instance: &str) {
        let mut profile = self.profiles.remove(&id).unwrap_or_else(|| {
            let fresh = PlayerProfile::new(id, name);
            if let Some(db) = &self.db {
                // The stored profile could not be read. Other tables still need the player's row,
                // and the stored settings must not be replaced by these defaults.
                platform_db::profiles::write_player(db.writer(), id, name);
                self.unloaded.insert(id, fresh.settings.to_json());
            }
            fresh
        });
        profile.name = name.to_owned();
        let arrived = !self.snapshot.read().players.contains_key(&id);
        if !arrived {
            profile.is_first_join = false;
        }
        let now = now_ms();
        // Banned between the login check and this join.
        if let Some(ban) = profile.active_ban.as_ref().filter(|b| b.is_active(now)) {
            let screen = ban_screen(&self.messages, &ban.reason, ban.expires_at_ms, now);
            self.kicks.insert(id, screen);
        }
        self.router.seat_taken(id);
        self.upsert_online_player(profile, instance, role(instance), now);
        if arrived {
            self.notify_friends(id, "friend.joined");
        }
        // Back in a lobby while their match goes on: nobody guesses that there is a command.
        self.router.prune_expired_rejoins(now);
        let elsewhere = self.router.rejoin_target(id).is_some_and(|seat| seat != instance);
        if elsewhere && instance.contains("lobby") {
            self.notify(id, self.messages.get("rejoin.offer", &[]));
        }
    }

    pub fn rank(&self, p: Uuid) -> Rank {
        self.profile(p)
            .map_or(Rank::Default, |prof| prof.active_rank(now_ms()))
    }

    pub fn notify(&mut self, recipient: Uuid, msg: Component) {
        if self.snapshot.read().players.contains_key(&recipient) {
            self.mailbox.entry(recipient).or_default().push(msg);
        }
    }
    pub fn tell(&mut self, recipient: Uuid, text: impl Into<String>) {
        self.notify(recipient, Component::text(text));
    }
    pub fn muted(&self, p: Uuid) -> bool {
        self.profile(p)
            .and_then(|prof| prof.active_mute.as_ref())
            .is_some_and(|m| m.is_active(now_ms()))
    }
    pub fn name(&self, p: Uuid) -> &str {
        self.friends.known_name(p).unwrap_or("알 수 없음")
    }

    /// The same moderation and block rules apply to party and ordinary chat.
    pub fn send_chat(
        &mut self,
        p: Uuid,
        raw: &str,
        channel: Channel,
        local: &[Uuid],
        rendered: Option<Component>,
    ) {
        let Some(prof) = self.profiles.get(&p) else {
            return;
        };
        let now = now_ms();
        let rank = prof.active_rank(now);
        let mute = prof.active_mute.as_ref().filter(|m| m.is_active(now));
        let remaining = mute
            .map(|m| format_remaining_ms(m.expires_at_ms.map(|t| t.saturating_sub(now))))
            .unwrap_or_default();
        let recipients = if channel == Channel::Party {
            let Some(group) = self.parties.party_of(p) else {
                self.channels.remove(&p);
                self.tell(p, "파티에 속해 있지 않습니다.");
                return;
            };
            group.members.clone()
        } else if channel == Channel::Friend {
            let mut friends = self.friends.friend_ids(p);
            friends.push(p);
            friends
        } else {
            local.to_vec()
        };
        let names: Vec<_> = recipients
            .iter()
            .filter_map(|&id| self.friends.known_name(id).map(|name| (id, name)))
            .collect();
        let prefix = match channel {
            Channel::Party => Some(Component::text("[파티] ").color(mc_text::Named::Aqua)),
            Channel::Friend => Some(Component::text("[친구] ").color(mc_text::Named::Green)),
            Channel::Global => None,
            // The line of a team chat is made by its game.
            Channel::Team => Some(Component::empty()),
        };
        match self.chat_guard.check_and_format(
            p,
            rank,
            prof.display_name(),
            prefix.as_ref(),
            raw,
            mute.map(|m| (remaining.as_str(), m.reason.as_str())),
            &names,
            now,
            &self.messages,
        ) {
            ChatCheck::Reject { notice, auto_mute_ms } => {
                let mut notice = notice;
                if let Some(ms) = auto_mute_ms {
                    notice = self.messages.get(
                        "chat.auto-muted",
                        &[("remaining", Placeholder::Text(format_remaining_ms(Some(ms))))],
                    );
                    let expires_at_ms = Some(now.saturating_add(ms));
                    if let Some(db) = self.stored_change(p) {
                        platform_db::profiles::write_punishment(
                            db.writer(),
                            p,
                            "mute",
                            "채팅 필터 반복 위반",
                            None,
                            now,
                            expires_at_ms,
                        );
                    }
                    if let Some(profile) = self.profile_mut(p) {
                        profile.active_mute = Some(ActivePunishment {
                            id: 0,
                            kind: "mute".into(),
                            reason: "채팅 필터 반복 위반".into(),
                            issued_by: None,
                            issued_at_ms: now,
                            expires_at_ms,
                        });
                    }
                }
                self.notify(p, notice);
            }
            ChatCheck::Allow { formatted, mentions } => {
                let line = if matches!(channel, Channel::Global | Channel::Team) {
                    rendered.unwrap_or(formatted)
                } else {
                    formatted
                };
                for id in recipients {
                    if !self.friends.blocks(id, p) {
                        let wants = |prof: &PlayerProfile| should_play_chat_sound(&prof.settings, true).0;
                        if mentions.contains(&id) && self.profile(id).is_none_or(wants) {
                            self.mentioned.insert(id);
                        }
                        self.notify(id, line.clone());
                    }
                }
            }
        }
    }
}

fn global(inst: &mut Instance, p: Uuid, command: &str) {
    let Some(shared) = inst.service::<SharedHub>() else {
        return;
    };
    let result = shared.lock().handle_global_command(p, command, now_ms());
    if let GlobalCommandOutput::Handled { reply, transfer } = result {
        for (recipient, msg) in reply {
            inst.send_message(recipient, &msg);
        }
        if let Some((recipient, to)) = transfer {
            inst.transfer(recipient, &to);
        }
    }
}

/// Commands a player may send at once, and per second after that. Menus and people stay far below.
const COMMAND_BURST: f64 = 30.0;
const COMMANDS_PER_SECOND: f64 = 5.0;

/// Commands left per player, refilled over time.
#[derive(Default)]
struct CommandBudget(HashMap<Uuid, (f64, u64)>);

impl CommandBudget {
    fn spend(&mut self, player: Uuid, tick: u64) -> bool {
        let (left, since) = self.0.entry(player).or_insert((COMMAND_BURST, tick));
        let refill = tick.saturating_sub(*since) as f64 / 20.0 * COMMANDS_PER_SECOND;
        *left = (*left + refill).min(COMMAND_BURST);
        *since = tick;
        if *left < 1.0 {
            return false;
        }
        *left -= 1.0;
        true
    }
}

/// Drops the commands of a client that sends them faster than anybody types: each one takes the
/// hub's lock, and some write to other players or read the database.
fn limit_commands(inst: &mut Instance, ev: &mut CommandPreprocess) {
    if inst.resource::<CommandBudget>().is_none() {
        inst.insert_resource(CommandBudget::default());
    }
    let tick = inst.ticks();
    let within = inst
        .resource_mut::<CommandBudget>()
        .is_none_or(|budget| budget.spend(ev.player, tick));
    if !within {
        ev.cancelled = true;
    }
}

pub fn install(r: &mut Registry) {
    r.hooks.command.add(Priority::Lowest, false, limit_commands);
    r.hooks.join.add(Priority::Lowest, false, |inst, ev| {
        if let Some(h) = inst.service::<SharedHub>()
            && let Some(name) = inst.player_name(ev.player)
        {
            let mut hub = h.lock();
            hub.attach(ev.player, name, inst.name());
            if let Some(prop) = inst
                .game_profile(ev.player)
                .and_then(|game| game.properties.iter().find(|prop| prop.name == "textures"))
                && let Some(profile) = hub.profile_mut(ev.player)
            {
                profile.skin_value = Some(prop.value.clone());
                profile.skin_signature = prop.signature.clone();
            }
        }
    });
    r.hooks.leave.add(Priority::Monitor, false, |inst, ev| {
        if let Some(budget) = inst.resource_mut::<CommandBudget>() {
            budget.0.remove(&ev.player);
        }
        if ev.reason == LeaveReason::Disconnect
            && let Some(h) = inst.service::<SharedHub>()
        {
            let mut hub = h.lock();
            hub.remove_online_player_from(ev.player, inst.name());
        }
    });
    r.hooks.chat.add(Priority::Highest, true, |inst, ev| {
        if let Some(shared) = inst.service::<SharedHub>() {
            let mut h = shared.lock();
            let channel = h.channels.get(&ev.player).copied().unwrap_or_default();
            h.send_chat(
                ev.player,
                &ev.message,
                channel,
                &inst.players(),
                ev.rendered.take(),
            );
            ev.cancelled = true;
        }
    });
    r.hooks.tick.add(Priority::Monitor, false, |inst, _| {
        let Some(h) = inst.service::<SharedHub>() else {
            return;
        };
        let heartbeat = inst.ticks().is_multiple_of(20);
        let players = inst.players();
        if players.is_empty() && !heartbeat {
            return;
        }
        let mut hub = h.lock();
        if heartbeat {
            let state = hub
                .router
                .get(inst.name())
                .map(|m| match m.state {
                    InstanceState::Draining | InstanceState::Stopping => m.state,
                    InstanceState::Starting | InstanceState::Open => InstanceState::Open,
                })
                .unwrap_or(InstanceState::Open);
            hub.router.update_heartbeat(
                inst.name(),
                players.len(),
                inst.last_tick_ms() as f32,
                state,
                now_ms(),
            );
            hub.sweep_ranks_if_due(now_ms());
        }
        if hub.mailbox.is_empty()
            && hub.kicks.is_empty()
            && hub.rank_updates.is_empty()
            && hub.rank_changes.is_empty()
            && hub.mentioned.is_empty()
            && hub.follows.is_empty()
        {
            return;
        }
        let mut pending = Vec::new();
        let mut kicks = Vec::new();
        let mut updates = Vec::new();
        let mut ranks = Vec::new();
        let mut mentioned = Vec::new();
        let mut follows = Vec::new();
        for id in players {
            if let Some(lines) = hub.mailbox.remove(&id) {
                pending.push((id, lines));
            }
            kicks.extend(hub.kicks.remove(&id).map(|reason| (id, reason)));
            follows.extend(hub.follows.remove(&id).map(|target| (id, target)));
            updates.extend(hub.rank_updates.remove(&id));
            ranks.extend(hub.rank_changes.remove(&id).map(|change| (id, change)));
            if hub.mentioned.remove(&id) {
                mentioned.push(id);
            }
        }
        drop(hub);
        for update in updates {
            // A title that ran out takes its commands along.
            let rank = h.lock().rank(update.player);
            crate::staff::show_commands(inst, update.player, rank);
            // Only the lobby grants flight by rank; everyone keeps the double jump there.
            if !update.can_fly
                && role(inst.name()) == InstanceRole::Lobby
                && matches!(inst.game_mode(update.player), Some(0 | 2))
            {
                inst.set_flying(update.player, false);
            }
        }
        for (p, reason) in kicks {
            inst.kick_player(p, &reason);
        }
        for (p, lines) in pending {
            for line in lines {
                inst.send_message(p, &line);
            }
        }
        for p in mentioned {
            inst.sound_to(p, "minecraft:entity.experience_orb.pickup", 1.0, 1.4);
        }
        for (p, target) in follows {
            inst.transfer(p, &target);
        }
        for (p, (old, new)) in ranks {
            crate::rank_command::apply_change(inst, p, old, new);
        }
    });
    for name in [
        "discord",
        "디스코드",
        "dc",
        "youtube",
        "유튜브",
        "yt",
        "lobby",
        "hub",
        "로비",
        "rejoin",
        "재접속",
    ] {
        let node = r.commands.literal(ROOT, name);
        let handler = match name {
            "discord" | "디스코드" | "dc" => CommandFn(|inst, p, _| global(inst, p, "discord")),
            "youtube" | "유튜브" | "yt" => CommandFn(|inst, p, _| global(inst, p, "youtube")),
            "rejoin" | "재접속" => CommandFn(|inst, p, _| global(inst, p, "rejoin")),
            _ => CommandFn(|inst, p, _| global(inst, p, "lobby")),
        };
        r.commands.executes(node, handler);
    }
    crate::cosmetics::install(r);
    crate::decor::install(r);
    crate::rank_command::install(r);
    crate::ranking::install(r);
    crate::social::install(r);
    crate::staff::install(r);
}
