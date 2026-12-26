//! `/setrank <플레이어> <랭크>` (`RankCommand.java`): the network owner or the server console gives
//! one network title to a player, online or offline.
//!
//! The permission is checked against the live rank when the command arrives and again when an
//! offline lookup returns, and [`HubService::set_rank`] itself refuses any other caller.

use crate::HubService;
use crate::runtime::{SharedHub, now_ms};
use mc_text::Component;
use mc_text::minimessage::Placeholder;
use meteus_sim::commands::{Parser, ROOT};
use meteus_sim::hooks::{CommandFn, Priority, Registry};
use meteus_sim::instance::Instance;
use meteus_sim::perms::OWNER;
use platform_db::profiles::{KnownPlayer, find_player_by_name};
use platform_db::ranks::{Rank, RankGrant, highest_active};
use std::sync::Arc;
use uuid::Uuid;

/// `rank` itself is the ranked-queue alias.
const LABELS: [&str; 5] = ["setrank", "rankadmin", "rankgive", "랭크지급", "랭크설정"];

/// Who runs the command. Only server code with console access may build `Console`.
#[derive(Clone)]
pub enum RankActor {
    Player(Uuid),
    /// Receives the replies.
    Console(Arc<dyn Fn(Component) + Send + Sync>),
}

impl RankActor {
    fn id(&self) -> Option<Uuid> {
        match self {
            Self::Player(p) => Some(*p),
            Self::Console(_) => None,
        }
    }
}

/// Game-specific refresh after an administrative rank change (sidebar, flight), inserted as an
/// instance resource.
pub struct RankRefresh(pub fn(&mut Instance, Uuid, Rank));

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RankError {
    NotAllowed,
    /// The player already has exactly this title.
    Unchanged,
}

impl HubService {
    fn may_set_ranks(&self, actor: &RankActor) -> bool {
        match actor {
            RankActor::Console(_) => true,
            RankActor::Player(p) => {
                self.snapshot.read().players.contains_key(p) && self.rank(*p) == Rank::Owner
            }
        }
    }

    /// Makes `rank` the target's only network title and persists it; returns the previous one.
    /// `stored` are the target's rank rows for a player this process does not know.
    pub fn set_rank(
        &mut self,
        actor: &RankActor,
        target: Uuid,
        name: &str,
        stored: &[RankGrant],
        rank: Rank,
    ) -> Result<Rank, RankError> {
        let now = now_ms();
        if !self.may_set_ranks(actor) {
            return Err(RankError::NotAllowed);
        }
        let actor_name = actor.id().map_or("CONSOLE", |p| self.name(p)).to_owned();
        let source = if actor.id().is_some() { "staff" } else { "console" };
        let previous = self
            .profile(target)
            .map_or_else(|| highest_active(stored, now), |p| p.active_rank(now));
        // A timed grant of the same title is replaced by a permanent one.
        let grants = self.profile(target).map_or(stored, |p| &p.ranks);
        let titles: Vec<_> = grants.iter().filter(|g| g.rank != Rank::Default).collect();
        let settled = if rank == Rank::Default {
            titles.is_empty()
        } else {
            matches!(titles[..], [g] if g.rank == rank && g.expires_at_ms.is_none())
        };
        if settled {
            return Err(RankError::Unchanged);
        }
        if let Some(profile) = self.profile_mut(target) {
            profile.ranks.retain(|g| g.rank == Rank::Default);
            if rank != Rank::Default {
                profile.ranks.push(RankGrant {
                    rank,
                    source: source.into(),
                    granted_by: actor.id(),
                    expires_at_ms: None,
                });
            }
            self.refresh_rank(target, now);
        }
        if let Some(db) = self.stored_change(target) {
            platform_db::profiles::write_rank_set(db.writer(), target, rank, source, actor.id());
        }
        tracing::info!(
            target: "meteus::audit",
            "[랭크] {actor_name} -> {name} ({target}): {} -> {}",
            previous.id(),
            rank.id()
        );
        if self.snapshot.read().players.contains_key(&target) {
            self.rank_changes.insert(target, (previous, rank));
            let line = self
                .messages
                .get("rank.changed", &[("rank", self.rank_label(rank))]);
            self.notify(target, line);
        }
        Ok(previous)
    }

    fn rank_label(&self, rank: Rank) -> Placeholder {
        let style = if rank == Rank::Default {
            "<gray>일반</gray>"
        } else {
            rank.prefix()
        };
        Placeholder::Component(self.messages.parse(style, &[]))
    }

    fn answer(&mut self, actor: &RankActor, key: &str, args: &[(&str, Placeholder)]) {
        let line = self.messages.get(key, args);
        match actor {
            RankActor::Player(p) => self.notify(*p, line),
            RankActor::Console(reply) => reply(line),
        }
    }

    fn rank_ids() -> String {
        Rank::ALL.map(Rank::id).join(", ")
    }

    fn finish(&mut self, actor: &RankActor, target: &KnownPlayer, rank: Rank) {
        let name = Placeholder::Text(target.name.clone());
        let label = self.rank_label(rank);
        match self.set_rank(actor, target.uuid, &target.name, &target.ranks, rank) {
            Ok(_) => self.answer(actor, "rank.command.done", &[("name", name), ("rank", label)]),
            Err(RankError::Unchanged) => {
                self.answer(
                    actor,
                    "rank.command.unchanged",
                    &[("name", name), ("rank", label)],
                );
            }
            Err(RankError::NotAllowed) => self.answer(actor, "rank.command.denied", &[]),
        }
    }

    /// A player this process knows by their real name (never by nickname).
    fn known_player(&self, name: &str) -> Option<KnownPlayer> {
        let online = self.online_id(name);
        let profile = online.and_then(|id| self.profile(id)).or_else(|| {
            // Offline players come from the database when there is one: their name may have moved
            // to another account since they left.
            self.db
                .is_none()
                .then(|| self.profiles.values().find(|p| p.name.eq_ignore_ascii_case(name)))?
        })?;
        Some(KnownPlayer {
            uuid: profile.uuid,
            name: profile.name.clone(),
            ranks: Vec::new(),
        })
    }
}

/// Runs the command line after the label. Replies arrive through the hub mailbox (players) or the
/// console sink; an offline player is looked up in the background first.
pub fn run(shared: &Arc<SharedHub>, actor: &RankActor, args: &str) {
    let mut hub = shared.lock();
    if !hub.may_set_ranks(actor) {
        tracing::warn!(
            target: "meteus::audit",
            "[랭크] 거부됨: {} setrank {args:?}",
            actor.id().map_or("CONSOLE", |p| hub.name(p))
        );
        hub.answer(actor, "rank.command.denied", &[]);
        return;
    }
    let ids = || ("ranks", Placeholder::Text(HubService::rank_ids()));
    let words: Vec<&str> = args.split_whitespace().collect();
    let [name, rank] = words[..] else {
        hub.answer(actor, "rank.command.usage", &[ids()]);
        return;
    };
    let Some(rank) = Rank::parse_alias(rank) else {
        let unknown = Placeholder::Text(rank.to_owned());
        hub.answer(actor, "rank.unknown", &[("rank", unknown), ids()]);
        return;
    };
    if let Some(target) = hub.known_player(name) {
        hub.finish(actor, &target, rank);
        return;
    }
    let Some(db) = hub.db.clone() else {
        let name = Placeholder::Text(name.to_owned());
        hub.answer(actor, "rank.never-joined", &[("name", name)]);
        return;
    };
    drop(hub);
    let (lookup_db, lookup_hub) = (Arc::clone(&db), Arc::clone(shared));
    let (lookup_actor, name) = (actor.clone(), name.to_owned());
    db.spawn(async move {
        let found = lookup_db
            .read(|db| {
                let name = name.clone();
                async move { find_player_by_name(&db, &name).await }
            })
            .await;
        let mut hub = lookup_hub.lock();
        match found {
            Ok(Some(target)) => hub.finish(&lookup_actor, &target, rank),
            Ok(None) => {
                let name = Placeholder::Text(name);
                hub.answer(&lookup_actor, "rank.never-joined", &[("name", name)]);
            }
            Err(e) => {
                tracing::warn!("rank lookup of {name:?} failed: {e}");
                hub.answer(&lookup_actor, "common.storage-unavailable", &[]);
            }
        }
    });
}

/// Applies an administrative change on the instance the player is in.
pub(crate) fn apply_change(inst: &mut Instance, p: Uuid, old: Rank, new: Rank) {
    if new > old {
        inst.sound_to(p, "minecraft:entity.player.levelup", 1.0, 1.2);
    } else {
        inst.sound_to(p, "minecraft:block.note_block.bass", 1.0, 0.8);
    }
    if let Some(refresh) = inst.resource::<RankRefresh>().map(|r| r.0) {
        refresh(inst, p, new);
    }
    show_command(inst, p, new);
    crate::cosmetics::refresh_player(inst, p);
}

/// Only the owner's client knows the command (`canUse`).
fn show_command(inst: &mut Instance, p: Uuid, rank: Rank) {
    let old = inst.perms(p);
    let new = if rank == Rank::Owner {
        old | OWNER
    } else {
        old & !OWNER
    };
    if new != old {
        inst.set_perms(p, new);
    }
}

fn suggest(inst: &Instance, p: Uuid, typed: &str) -> (usize, Vec<String>) {
    let start = typed.rfind(' ').map_or(0, |i| i + 1);
    let Some(shared) = inst.service::<SharedHub>() else {
        return (start, Vec::new());
    };
    let hub = shared.lock();
    if hub.rank(p) != Rank::Owner {
        return (start, Vec::new());
    }
    let prefix = typed[start..].to_lowercase();
    let mut found: Vec<String> = match typed[..start].split_whitespace().count() {
        0 => {
            let online = hub.snapshot.read();
            online.players.values().map(|q| q.name.clone()).collect()
        }
        1 => Rank::ALL.map(|r| r.id().to_owned()).into(),
        _ => Vec::new(),
    };
    found.retain(|s| s.to_lowercase().starts_with(&prefix));
    found.sort_unstable();
    (start, found)
}

pub(crate) fn install(r: &mut Registry) {
    r.hooks.join.add(Priority::Low, false, |inst, ev| {
        if let Some(shared) = inst.service::<SharedHub>() {
            let rank = shared.lock().rank(ev.player);
            show_command(inst, ev.player, rank);
        }
    });
    let handler = CommandFn(|inst, p, args| {
        if let Some(shared) = inst.service::<SharedHub>() {
            run(&shared, &RankActor::Player(p), args.str("args"));
        }
    });
    for label in LABELS {
        let root = r.commands.literal(ROOT, label);
        r.commands.requires(root, OWNER);
        r.commands.executes(root, handler);
        let args = r.commands.argument(root, "args", Parser::Greedy);
        r.commands.executes(args, handler);
        r.commands.ask_server(args);
        r.suggest.insert(args, suggest);
    }
}
