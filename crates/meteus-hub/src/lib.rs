//! Global network coordinator unifying routing, online snapshots, queues, party/friend/moderation
//! state, live rank-expiry sweeps, and global commands (`/discord`, `/youtube`, `/lobby`, `/rejoin`, etc.).

pub mod cosmetics;
#[cfg(test)]
mod db_tests;
pub mod decor;
pub mod elo;
#[cfg(test)]
mod instance_tests;
pub mod matchflow;
pub mod minigame;
pub mod progress;
pub mod quests_ui;
pub mod queue;
pub mod rank_command;
pub mod ranking;
pub mod rating;
pub mod routing;
pub mod runtime;
pub mod snapshot;
pub mod social;
pub mod sound;
mod staff;

use mc_text::Component;
use mc_text::minimessage::Placeholder;
use platform_db::DbHandle;
use platform_db::economy::{CoinChange, CoinLedger, LedgerOutcome};
use platform_db::profiles::{LoginData, PlayerProfile, PlayerSettings};
use platform_db::ranks::{Rank, RankGrant};
use platform_social::friends::FriendService;
use platform_social::moderation::ModerationService;
use platform_social::party::PartyService;
use platform_ui::cosmetics::CosmeticCatalog;
use platform_ui::lang::Messages;
use queue::MatchQueueService;
use routing::{InstanceRole, Router};
use snapshot::{HubSnapshot, OnlinePlayer, OnlineSnapshot};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RankExpiryUpdate {
    pub player: Uuid,
    pub new_rank: Rank,
    pub can_fly: bool,
    pub is_staff: bool,
    pub pruned_cosmetic_slots: Vec<String>,
}

/// Result of `CosmeticRepository.buy`: the purchase either succeeded, the player already owned
/// it (or the ledger key `(uuid, "cosmetic", cosmetic)` was already recorded), or coins were short.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CosmeticPurchase {
    Ok,
    AlreadyOwned,
    NotEnoughCoins,
}

/// Click outcome of a cosmetic in the menu (`Cosmetics.choose`): unequip, equip, buy, or a
/// refusal with the data needed to render the original message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CosmeticClickOutcome {
    Unequipped {
        name: String,
    },
    Equipped {
        name: String,
    },
    Bought {
        name: String,
        price: i32,
    },
    /// Ledger already held the purchase key; ownership/equip were ensured without a second charge.
    AlreadyOwned,
    NeedLevel {
        level: i32,
    },
    NeedRank {
        rank: Rank,
    },
    NotEnoughCoins {
        price: i32,
    },
    StorageUnavailable,
}

#[derive(Clone, Debug, PartialEq)]
pub enum GlobalCommandOutput {
    Handled {
        reply: Vec<(Uuid, Component)>,
        transfer: Option<(Uuid, String)>,
    },
    NotGlobal,
}

/// Offline players whose state stays in memory while PostgreSQL holds it too (staff commands and
/// quick reconnects use it).
const OFFLINE_KEPT: usize = 2048;

/// Central hub service state owned on the hub actor or behind a single coordinator lock.
pub struct HubService {
    pub router: Router,
    pub snapshot: HubSnapshot,
    pub queues: MatchQueueService,
    pub parties: PartyService,
    pub friends: FriendService,
    pub moderation: ModerationService,
    pub messages: Arc<Messages>,
    profiles: HashMap<Uuid, PlayerProfile>,
    pub mailbox: HashMap<Uuid, Vec<Component>>,
    /// Players mentioned in chat whose sound has not been played yet.
    pub(crate) mentioned: HashSet<Uuid>,
    /// When somebody last asked somebody else for friendship or into a party (the command that
    /// answers it).
    pub(crate) asked: HashMap<(Uuid, Uuid, &'static str), i64>,
    pub channels: HashMap<Uuid, social::Channel>,
    pub chat_guard: platform_ui::chat::ChatGuard,
    last_known_rank: HashMap<Uuid, Rank>,
    /// Administrative rank changes (previous, new) the player's instance has not applied yet.
    pub(crate) rank_changes: HashMap<Uuid, (Rank, Rank)>,
    db: Option<Arc<DbHandle>>,
    /// Stored-state changes per player, so a login that was read before a change is noticed.
    changes: HashMap<Uuid, u64>,
    /// Players whose stored profile could not be read, with the settings last written for them.
    unloaded: HashMap<Uuid, serde_json::Value>,
    /// Offline players in the order they left, and the entry that counts for each.
    offline: VecDeque<(Uuid, u64)>,
    offline_mark: HashMap<Uuid, u64>,
    next_offline_mark: u64,
    /// Disconnects and rank changes waiting for the instance that owns the player.
    kicks: HashMap<Uuid, Component>,
    /// Party members on their way after their leader, and where to.
    pub(crate) follows: HashMap<Uuid, String>,
    rank_updates: HashMap<Uuid, RankExpiryUpdate>,
    cosmetics: Option<Arc<CosmeticCatalog>>,
    last_rank_sweep_ms: i64,
    coin_ledger: CoinLedger,
    /// Quests, parkour bests, stat counters, ratings and leaderboards (in-memory authority).
    pub progress: progress::ProgressStore,
}

impl HubService {
    pub fn new(messages: Arc<Messages>) -> Self {
        Self {
            router: Router::new(messages.address()),
            snapshot: HubSnapshot::new(),
            queues: MatchQueueService::new(),
            parties: PartyService::new(),
            friends: FriendService::new(),
            moderation: ModerationService::new(),
            messages,
            profiles: HashMap::new(),
            mailbox: HashMap::new(),
            mentioned: HashSet::new(),
            asked: HashMap::new(),
            channels: HashMap::new(),
            chat_guard: platform_ui::chat::ChatGuard::new(),
            last_known_rank: HashMap::new(),
            rank_changes: HashMap::new(),
            db: None,
            changes: HashMap::new(),
            unloaded: HashMap::new(),
            offline: VecDeque::new(),
            offline_mark: HashMap::new(),
            next_offline_mark: 0,
            kicks: HashMap::new(),
            follows: HashMap::new(),
            rank_updates: HashMap::new(),
            cosmetics: progress::load_cosmetics(),
            last_rank_sweep_ms: 0,
            coin_ledger: CoinLedger::default(),
            progress: progress::ProgressStore::load_default(),
        }
    }

    /// Attaches the shared PostgreSQL handle; without it the hub stays fully in-memory.
    pub fn set_db(&mut self, db: Arc<DbHandle>) {
        self.db = Some(db);
    }

    /// Fills the leaderboards, ratings and counters from PostgreSQL (once, at startup).
    pub fn restore_boards(&mut self, data: platform_db::progress::BoardData) {
        for (uuid, name) in &data.names {
            self.friends.learn_name(*uuid, name);
        }
        self.progress.restore(data);
    }

    /// Notes a change of the player's stored state; returns the database to queue it on.
    fn stored_change(&mut self, player: Uuid) -> Option<Arc<DbHandle>> {
        let db = self.db.clone()?;
        *self.changes.entry(player).or_insert(0) += 1;
        Some(db)
    }

    /// Taken before a login is read; see [`HubService::cache_login`].
    pub fn login_mark(&self, player: Uuid) -> u64 {
        self.changes.get(&player).copied().unwrap_or(0)
    }

    /// The quest periods to read at login.
    pub fn quest_periods(&self, now_ms: i64) -> Vec<String> {
        self.progress
            .quests
            .as_ref()
            .map(|c| platform_ui::quests::QuestTracker::stored_periods(c, now_ms))
            .unwrap_or_default()
    }

    /// Takes over the state read from PostgreSQL for a login. Returns false when the player's
    /// state changed since `mark` (they are still finishing a match in another session): the data
    /// is stale and has to be read again.
    pub fn cache_login(&mut self, data: LoginData, mark: u64) -> bool {
        let uuid = data.profile.uuid;
        if self.login_mark(uuid) != mark {
            return false;
        }
        if !data.settled && !self.unloaded.contains_key(&uuid) && self.profiles.contains_key(&uuid) {
            // Queued writes have not reached the database yet: memory is newer. Punishments may
            // come from elsewhere, so an active one still counts.
            if let Some(profile) = self.profiles.get_mut(&uuid) {
                let now = runtime::now_ms();
                if !profile.active_ban.as_ref().is_some_and(|b| b.is_active(now)) {
                    profile.active_ban = data.profile.active_ban;
                }
            }
            return true;
        }
        self.unloaded.remove(&uuid);
        self.friends.restore(uuid, &data.relations, &data.blocked_names);
        self.progress.tracker.restore(uuid, &data.quests);
        self.cache_profile(data.profile);
        true
    }

    /// Queues the player's settings after they changed in memory.
    fn store_settings(&mut self, player: Uuid) -> bool {
        let Some(json) = self.profiles.get(&player).map(|p| p.settings.to_json()) else {
            return false;
        };
        let Some(db) = self.stored_change(player) else {
            return false;
        };
        let Some(written) = self.unloaded.get_mut(&player) else {
            db.writer().write(
                platform_db::profiles::UPDATE_SETTINGS_SQL,
                vec![platform_db::Value::Uuid(player), platform_db::Value::Json(json)],
            );
            return true;
        };
        // The stored settings are unknown: write only what changed in this session.
        let changed: serde_json::Map<_, _> = json
            .as_object()
            .into_iter()
            .flatten()
            .filter(|(key, value)| written.get(key.as_str()) != Some(value))
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect();
        *written = json;
        if !changed.is_empty() {
            platform_db::profiles::write_settings_merge(db.writer(), player, changed.into());
        }
        true
    }

    /// Remembers that a player is offline and drops the longest gone ones. Without PostgreSQL
    /// memory is the only copy, so nothing is dropped.
    fn mark_offline(&mut self, player: Uuid) {
        self.next_offline_mark += 1;
        let mark = self.next_offline_mark;
        self.offline_mark.insert(player, mark);
        self.offline.push_back((player, mark));
        if self.db.is_none() {
            self.offline.clear();
            self.offline_mark.clear();
            return;
        }
        while self.offline_mark.len() > OFFLINE_KEPT || self.offline.len() > 4 * OFFLINE_KEPT {
            let Some((old, mark)) = self.offline.pop_front() else {
                return;
            };
            if self.offline_mark.get(&old) != Some(&mark) {
                continue;
            }
            self.offline_mark.remove(&old);
            if self.snapshot.read().players.contains_key(&old) {
                continue;
            }
            self.profiles.remove(&old);
            self.coin_ledger.forget(old);
            self.changes.remove(&old);
            self.unloaded.remove(&old);
            self.progress.tracker.remove_player(old);
            self.friends.forget(old);
        }
    }

    /// Caches a profile loaded from PostgreSQL. `runtime::attach` consumes it on join, so the
    /// in-memory `PlayerProfile::new` fallback only applies when no profile was loaded.
    pub fn cache_profile(&mut self, profile: PlayerProfile) {
        let uuid = profile.uuid;
        self.coin_ledger.set_balance(uuid, profile.coins);
        self.friends.restore_blocks(uuid, profile.blocked.iter().copied());
        self.restore_game_xp(uuid, &profile.game_xp);
        self.friends.learn_name(uuid, &profile.name);
        self.profiles.insert(uuid, profile);
        // Dropped again if the player never arrives.
        if !self.snapshot.read().players.contains_key(&uuid) {
            self.mark_offline(uuid);
        }
    }

    fn refresh_rank(&mut self, player: Uuid, now_ms: i64) {
        let Some(rank) = self.profiles.get(&player).map(|p| p.active_rank(now_ms)) else {
            return;
        };
        self.last_known_rank.insert(player, rank);
        if self
            .snapshot
            .read()
            .players
            .get(&player)
            .is_some_and(|p| p.rank != rank)
        {
            let mut next = (*self.snapshot.read()).clone();
            if let Some(p) = next.players.get_mut(&player) {
                p.rank = rank;
            }
            self.snapshot.publish(next);
        }
    }

    /// Replaces the player's settings and queues `UPDATE_SETTINGS_SQL`.
    pub fn set_settings(&mut self, player: Uuid, settings: PlayerSettings) -> bool {
        let Some(profile) = self.profiles.get_mut(&player) else {
            return false;
        };
        profile.settings = settings;
        self.store_settings(player);
        true
    }

    /// Queues the player's current in-memory settings (for callers that mutated a field
    /// through [`HubService::profile_mut`]).
    pub fn persist_settings(&mut self, player: Uuid) -> bool {
        self.store_settings(player)
    }

    /// Replaces the player's nickname and queues `UPDATE_NICK_SQL`.
    pub fn set_nick(&mut self, player: Uuid, nick: Option<String>) -> bool {
        let Some(profile) = self.profiles.get_mut(&player) else {
            return false;
        };
        profile.nick = nick.clone();
        if let Some(db) = self.stored_change(player) {
            platform_db::profiles::write_nick(db.writer(), player, nick.as_deref());
        }
        true
    }

    /// Marks the rules as agreed (once) and queues `RECORD_RULES_AGREED_SQL`.
    pub fn record_rules_agreed(&mut self, player: Uuid, now_ms: i64) -> bool {
        let Some(profile) = self.profiles.get_mut(&player) else {
            return false;
        };
        if profile.rules_agreed_at_ms.is_some() {
            return false;
        }
        profile.rules_agreed_at_ms = Some(now_ms);
        if let Some(db) = self.stored_change(player) {
            platform_db::profiles::write_rules_agreed(db.writer(), player);
        }
        true
    }

    /// Forgets the rules agreement so the PvP gate asks again; returns whether there was one.
    pub fn clear_rules_agreed(&mut self, player: Uuid) -> bool {
        let Some(profile) = self.profiles.get_mut(&player) else {
            return false;
        };
        let had = profile.rules_agreed_at_ms.take().is_some();
        if had && let Some(db) = &self.db {
            platform_db::profiles::write_rules_cleared(db.writer(), player);
        }
        had
    }

    /// Grants (or replaces) a rank and queues `UPSERT_RANK_SQL`.
    pub fn grant_rank(&mut self, player: Uuid, mut grant: RankGrant, now_ms: i64) -> bool {
        if !matches!(grant.source.as_str(), "purchase" | "console" | "staff" | "grant") {
            grant.source = "grant".into();
        }
        let Some(profile) = self.profiles.get_mut(&player) else {
            return false;
        };
        profile.ranks.retain(|g| g.rank != grant.rank);
        profile.ranks.push(grant.clone());
        if let Some(db) = self.stored_change(player) {
            platform_db::profiles::write_rank_grant(db.writer(), player, &grant);
        }
        self.refresh_rank(player, now_ms);
        true
    }

    /// Revokes a rank and queues `REVOKE_RANK_SQL`.
    pub fn revoke_rank(&mut self, player: Uuid, rank: Rank, now_ms: i64) -> bool {
        let Some(profile) = self.profiles.get_mut(&player) else {
            return false;
        };
        let before = profile.ranks.len();
        profile.ranks.retain(|g| g.rank != rank);
        let removed = profile.ranks.len() != before;
        if let Some(db) = self.stored_change(player) {
            platform_db::profiles::write_rank_revoke(db.writer(), player, rank);
        }
        self.refresh_rank(player, now_ms);
        removed
    }

    /// Applies an idempotent coin change (in-memory ledger + queued wallet/ledger write).
    pub fn apply_coin_change(&mut self, change: CoinChange) -> LedgerOutcome {
        if self.db.is_some() && !self.profiles.contains_key(&change.uuid) {
            // The balance is only in the database (the player left long ago): a reward is added
            // there, spending needs the player.
            if change.delta < 0 {
                return LedgerOutcome::InsufficientFunds;
            }
            if let Some(db) = self.stored_change(change.uuid) {
                platform_db::economy::write_coin_change(db.writer(), &change);
            }
            return LedgerOutcome::Applied(change.delta);
        }
        let outcome = self.coin_ledger.apply(change.clone());
        if let LedgerOutcome::Applied(balance) = outcome {
            if let Some(profile) = self.profiles.get_mut(&change.uuid) {
                profile.coins = balance;
            }
            if let Some(db) = self.stored_change(change.uuid) {
                platform_db::economy::write_coin_change(db.writer(), &change);
            }
        }
        outcome
    }

    /// Persists a completed match (`match_record`, `match_player`, `rating`, `stat_counter`) on
    /// the background writer and projects its rating/counter rows into the in-memory leaderboard
    /// store. The same match id counts once. Returns false without a PostgreSQL handle (in-memory
    /// fallback) or for a match that was already recorded.
    pub fn record_match(&mut self, record: &platform_db::economy::MatchRecord) -> bool {
        let renamed = self.progress.rating_mode(record).map(|mode| {
            let mut r = record.clone();
            r.mode = mode;
            r
        });
        let record = renamed.as_ref().unwrap_or(record);
        if !self.progress.apply_match(record) {
            return false;
        }
        let Some(db) = &self.db else {
            return false;
        };
        platform_db::economy::write_match(db.writer(), record);
        true
    }

    /// Records a cosmetic purchase in memory and queues `INSERT_COSMETIC_OWNED_SQL`.
    pub fn grant_cosmetic(&mut self, player: Uuid, cosmetic: &str, source: &str) -> bool {
        let Some(profile) = self.profiles.get_mut(&player) else {
            return false;
        };
        profile.owned_cosmetics.insert(cosmetic.to_owned());
        if let Some(db) = self.stored_change(player) {
            platform_db::profiles::write_cosmetic_owned(db.writer(), player, cosmetic, source);
        }
        true
    }

    /// Equips a cosmetic in memory and queues `UPSERT_COSMETIC_EQUIPPED_SQL`.
    pub fn equip_cosmetic(&mut self, player: Uuid, kind: &str, cosmetic: &str) -> bool {
        let Some(profile) = self.profiles.get_mut(&player) else {
            return false;
        };
        profile
            .equipped_cosmetics
            .insert(kind.to_owned(), cosmetic.to_owned());
        if let Some(db) = self.stored_change(player) {
            platform_db::profiles::write_cosmetic_equipped(db.writer(), player, kind, cosmetic);
        }
        true
    }

    /// Unequips the cosmetic of `kind` in memory and queues `DELETE_COSMETIC_EQUIPPED_SQL`.
    pub fn unequip_cosmetic(&mut self, player: Uuid, kind: &str) -> bool {
        let Some(profile) = self.profiles.get_mut(&player) else {
            return false;
        };
        let removed = profile.equipped_cosmetics.remove(kind).is_some();
        if let Some(db) = self.stored_change(player) {
            platform_db::profiles::write_cosmetic_unequipped(db.writer(), player, kind);
        }
        removed
    }

    /// Buys and equips a cosmetic (`CosmeticRepository.buy`). The coin ledger is keyed by
    /// `(uuid, "cosmetic", cosmetic_id)`, so the same cosmetic is never paid twice.
    /// Returns `None` when the player has no live profile (in-memory storage unavailable).
    pub fn buy_cosmetic(
        &mut self,
        player: Uuid,
        kind: &str,
        cosmetic_id: &str,
        price: i32,
    ) -> Option<CosmeticPurchase> {
        let already_owned = self.profiles.get(&player)?.owned_cosmetics.contains(cosmetic_id);
        if already_owned {
            return Some(CosmeticPurchase::AlreadyOwned);
        }
        let mut result = CosmeticPurchase::Ok;
        let mut balance = None;
        if price > 0 {
            match self.coin_ledger.apply(CoinChange {
                uuid: player,
                delta: -i64::from(price),
                reason: "cosmetic".into(),
                reference: cosmetic_id.to_owned(),
            }) {
                LedgerOutcome::Applied(left) => balance = Some(left),
                LedgerOutcome::InsufficientFunds => return Some(CosmeticPurchase::NotEnoughCoins),
                // The ledger row exists even though ownership was missing: never charge again,
                // just make sure the owned row and the equipped slot are recorded.
                LedgerOutcome::Duplicate => result = CosmeticPurchase::AlreadyOwned,
            }
        }
        let profile = self.profiles.get_mut(&player)?;
        if let Some(left) = balance {
            profile.coins = left;
        }
        profile.owned_cosmetics.insert(cosmetic_id.to_owned());
        profile
            .equipped_cosmetics
            .insert(kind.to_owned(), cosmetic_id.to_owned());
        // Coins, ownership and the equipped slot go to the database in one transaction.
        if let Some(db) = self.stored_change(player) {
            platform_db::economy::write_cosmetic_purchase(
                db.writer(),
                player,
                kind,
                cosmetic_id,
                i64::from(price),
            );
        }
        Some(result)
    }

    /// A click on a cosmetic entry (`Cosmetics.choose`): unequip when equipped, equip when
    /// owned (including free rank cosmetics), otherwise buy (rank discount + level/rank checks).
    pub fn click_cosmetic(
        &mut self,
        player: Uuid,
        catalog: &CosmeticCatalog,
        cosmetic_id: &str,
        game_levels: &HashMap<String, i32>,
        now_ms: i64,
    ) -> CosmeticClickOutcome {
        let Some(def) = catalog.get(cosmetic_id) else {
            return CosmeticClickOutcome::StorageUnavailable;
        };
        let kind = def.category.key();
        let Some((equipped, rank, owned)) = self.profiles.get(&player).map(|profile| {
            (
                profile.equipped_cosmetics.get(kind).map(String::as_str) == Some(cosmetic_id),
                profile.active_rank(now_ms),
                catalog.owns(profile, def, game_levels, now_ms),
            )
        }) else {
            return CosmeticClickOutcome::StorageUnavailable;
        };
        if equipped {
            self.unequip_cosmetic(player, kind);
            return CosmeticClickOutcome::Unequipped {
                name: def.name.clone(),
            };
        }
        if owned {
            self.equip_cosmetic(player, kind, cosmetic_id);
            return CosmeticClickOutcome::Equipped {
                name: def.name.clone(),
            };
        }
        if !def.level_met(game_levels) {
            return CosmeticClickOutcome::NeedLevel {
                level: def.unlock.as_ref().map_or(0, |u| u.level),
            };
        }
        if !rank.is_at_least(def.min_rank) {
            return CosmeticClickOutcome::NeedRank { rank: def.min_rank };
        }
        let price = def.discounted_price(rank);
        match self.buy_cosmetic(player, kind, cosmetic_id, price) {
            None => CosmeticClickOutcome::StorageUnavailable,
            Some(CosmeticPurchase::NotEnoughCoins) => CosmeticClickOutcome::NotEnoughCoins { price },
            Some(CosmeticPurchase::Ok) => CosmeticClickOutcome::Bought {
                name: def.name.clone(),
                price,
            },
            // `buy_cosmetic` already ensured ownership and equip on the duplicate-ledger path.
            Some(CosmeticPurchase::AlreadyOwned) => CosmeticClickOutcome::AlreadyOwned,
        }
    }

    pub fn profile(&self, player: Uuid) -> Option<&PlayerProfile> {
        self.profiles.get(&player)
    }

    pub fn profile_mut(&mut self, player: Uuid) -> Option<&mut PlayerProfile> {
        self.profiles.get_mut(&player)
    }

    /// Registers or refreshes a player's online location and profile, publishing a new
    /// lock-free `HubSnapshot`.
    pub fn upsert_online_player(
        &mut self,
        profile: PlayerProfile,
        instance: impl Into<String>,
        role: InstanceRole,
        now_ms: i64,
    ) {
        let uuid = profile.uuid;
        let name = profile.name.clone();
        let rank = profile.active_rank(now_ms);
        self.friends.remember_name(uuid, &name);
        self.last_known_rank.insert(uuid, rank);
        self.profiles.insert(uuid, profile);

        let mut next = (*self.snapshot.read()).clone();
        if let Some(previous) = next.players.get(&uuid) {
            next.by_name_lower.remove(&previous.name.to_ascii_lowercase());
        }
        next.players.insert(
            uuid,
            OnlinePlayer {
                uuid,
                name: name.clone(),
                instance: instance.into(),
                role: role.as_str().to_owned(),
                rank,
            },
        );
        next.by_name_lower.insert(name.to_ascii_lowercase(), uuid);
        recompute_instance_counts(&mut next);
        self.snapshot.publish(next);
    }

    pub fn remove_online_player_from(&mut self, uuid: Uuid, instance: &str) {
        if self
            .snapshot
            .read()
            .players
            .get(&uuid)
            .is_some_and(|p| p.instance != instance)
        {
            return;
        }
        self.remove_online_player(uuid);
    }

    pub fn remove_online_player(&mut self, uuid: Uuid) {
        let was_online = self.snapshot.read().players.contains_key(&uuid);
        if was_online {
            self.notify_friends(uuid, "friend.left");
        }
        self.kicks.remove(&uuid);
        self.follows.remove(&uuid);
        self.rank_updates.remove(&uuid);
        self.mailbox.remove(&uuid);
        self.mentioned.remove(&uuid);
        self.channels.remove(&uuid);
        self.rank_changes.remove(&uuid);
        self.chat_guard.remove_player(uuid);
        if let Some(profile) = self.profiles.get_mut(&uuid) {
            profile.is_first_join = false;
        }
        self.last_known_rank.remove(&uuid);
        self.friends.player_disconnected(uuid);
        self.queues.dequeue_all(uuid);
        self.leave_party(uuid);
        self.parties.remove_player(uuid, &|_| Rank::Default);

        let mut next = (*self.snapshot.read()).clone();
        if let Some(removed) = next.players.remove(&uuid) {
            next.by_name_lower.remove(&removed.name.to_ascii_lowercase());
            recompute_instance_counts(&mut next);
            self.snapshot.publish(next);
        }
        if was_online {
            self.mark_offline(uuid);
        }
    }

    /// Tells online friends who want it that a player joined or left.
    fn notify_friends(&mut self, player: Uuid, key: &str) {
        let line = self
            .messages
            .get(key, &[("name", Placeholder::Text(self.name(player).to_owned()))]);
        for friend in self.friends.friend_ids(player) {
            if self
                .profile(friend)
                .is_some_and(|p| p.settings.friend_join_notice)
            {
                self.notify(friend, line.clone());
            }
        }
    }

    /// Removes a player from their party and tells the others, naming a new leader.
    fn leave_party(&mut self, player: Uuid) -> bool {
        let Some(old_leader) = self.parties.party_of(player).map(|p| p.leader) else {
            return false;
        };
        let rank_lookup = |u: Uuid| self.last_known_rank.get(&u).copied().unwrap_or(Rank::Default);
        let left = self.parties.leave(player, &rank_lookup);
        self.leave_party_channel(player);
        let Some(party) = left else {
            return true;
        };
        let line = |h: &Self, key: &str, who: Uuid| {
            h.messages
                .get(key, &[("name", Placeholder::Text(h.name(who).to_owned()))])
        };
        let mut lines = vec![line(self, "party.member-left", player)];
        if party.leader != old_leader {
            lines.push(line(self, "party.transferred", party.leader));
        }
        for member in party.members {
            for line in &lines {
                self.notify(member, line.clone());
            }
        }
        true
    }

    /// Runs [`HubService::sweep_expired_ranks`] at most once a second and hands the changes to the
    /// instances that own the players.
    fn sweep_ranks_if_due(&mut self, now_ms: i64) {
        if (0..1_000).contains(&(now_ms - self.last_rank_sweep_ms)) {
            return;
        }
        self.last_rank_sweep_ms = now_ms;
        let Some(catalog) = self.cosmetics.clone() else {
            return;
        };
        let expired: Vec<Uuid> = self
            .profiles
            .iter()
            .filter(|(u, p)| {
                let known = self.last_known_rank.get(u);
                known.is_some_and(|&rank| p.active_rank(now_ms) != rank)
            })
            .map(|(&u, _)| u)
            .collect();
        if expired.is_empty() {
            return;
        }
        // What a level unlocked stays when a title runs out.
        let levels = expired.into_iter().map(|u| (u, self.game_levels(u))).collect();
        for update in self.sweep_expired_ranks(now_ms, &catalog, &levels) {
            if let Some(db) = self.stored_change(update.player) {
                for kind in &update.pruned_cosmetic_slots {
                    platform_db::profiles::write_cosmetic_unequipped(db.writer(), update.player, kind);
                }
            }
            if self.snapshot.read().players.contains_key(&update.player) {
                self.rank_updates.insert(update.player, update);
            }
        }
    }

    /// Checks every online player for an expired timed rank; immediately updates their effective
    /// rank, prunes rank-gated free cosmetics, refreshes the hub snapshot, and emits updates
    /// so instances can revoke flight/permissions/nametags at once.
    pub fn sweep_expired_ranks(
        &mut self,
        now_ms: i64,
        catalog: &CosmeticCatalog,
        game_levels: &HashMap<Uuid, HashMap<String, i32>>,
    ) -> Vec<RankExpiryUpdate> {
        let mut updates = Vec::new();
        for (&uuid, profile) in &mut self.profiles {
            let live_rank = profile.active_rank(now_ms);
            let prev = self.last_known_rank.get(&uuid).copied().unwrap_or(live_rank);
            if live_rank == prev {
                continue;
            }
            self.last_known_rank.insert(uuid, live_rank);
            let empty_levels = HashMap::new();
            let levels = game_levels.get(&uuid).unwrap_or(&empty_levels);
            let pruned = profile.prune_expired_cosmetics(
                &|cid| {
                    catalog
                        .get(cid)
                        .map(|c| (c.price, c.min_rank, c.level_met(levels)))
                },
                now_ms,
            );
            let can_fly = live_rank.can_fly() && profile.settings.lobby_fly;
            updates.push(RankExpiryUpdate {
                player: uuid,
                new_rank: live_rank,
                can_fly,
                is_staff: live_rank.is_staff(),
                pruned_cosmetic_slots: pruned,
            });
        }
        if !updates.is_empty() {
            let mut next = (*self.snapshot.read()).clone();
            for u in &updates {
                if let Some(p) = next.players.get_mut(&u.player) {
                    p.rank = u.new_rank;
                }
            }
            self.snapshot.publish(next);
        }
        updates
    }

    /// `discord.message` or `youtube.message` with the address `link.<site>` in it.
    fn link_reply(&self, player: Uuid, site: &str) -> GlobalCommandOutput {
        let url = self.messages.raw(&format!("link.{site}")).unwrap_or_default();
        let text = self.messages.raw(&format!("{site}.message")).unwrap_or_default();
        let line = self.messages.parse(&text.replace("{url}", url), &[]);
        GlobalCommandOutput::Handled {
            reply: vec![(player, line)],
            transfer: None,
        }
    }

    /// Authoritative single handler for global commands (`/discord`, `/youtube`, `/lobby`, `/rejoin`, etc.).
    /// `/discord` and `/youtube` exist only here; their addresses are `link.*` in
    /// `content/lang/core.toml`, for the whole network.
    pub fn handle_global_command(&mut self, player: Uuid, line: &str, now_ms: i64) -> GlobalCommandOutput {
        let trimmed = line.trim().trim_start_matches('/');
        let mut parts = trimmed.split_whitespace();
        let Some(cmd) = parts.next() else {
            return GlobalCommandOutput::NotGlobal;
        };
        let cmd_lower = cmd.to_ascii_lowercase();
        match cmd_lower.as_str() {
            "discord" | "디스코드" | "dc" => self.link_reply(player, "discord"),
            "youtube" | "유튜브" | "yt" => self.link_reply(player, "youtube"),
            "lobby" | "hub" | "로비" => {
                let snap = self.snapshot.read();
                let current_role = snap.players.get(&player).map(|p| p.role.as_str());
                if current_role == Some("lobby") {
                    let msg = self.messages.get("lobby.already", &[]);
                    return GlobalCommandOutput::Handled {
                        reply: vec![(player, msg)],
                        transfer: None,
                    };
                }
                match self.router.choose_instance(InstanceRole::Lobby, 1, now_ms) {
                    Some(target) => GlobalCommandOutput::Handled {
                        reply: Vec::new(),
                        transfer: Some((player, target)),
                    },
                    None => GlobalCommandOutput::Handled {
                        reply: vec![(player, self.messages.get("lobby.unavailable", &[]))],
                        transfer: None,
                    },
                }
            }
            "rejoin" | "재접속" => {
                let same_instance = {
                    let snap = self.snapshot.read();
                    let current = snap.players.get(&player).map(|p| p.instance.as_str());
                    current.is_some() && self.router.rejoin_target(player) == current
                };
                if same_instance {
                    return GlobalCommandOutput::Handled {
                        reply: vec![(player, self.messages.get("rejoin.none", &[]))],
                        transfer: None,
                    };
                }
                match self.router.take_rejoin(player, now_ms) {
                    Some(seat) => GlobalCommandOutput::Handled {
                        reply: vec![(
                            player,
                            self.messages
                                .get("rejoin.sending", &[("game", Placeholder::Text(seat.game))]),
                        )],
                        transfer: Some((player, seat.instance_id)),
                    },
                    None => GlobalCommandOutput::Handled {
                        reply: vec![(player, self.messages.get("rejoin.none", &[]))],
                        transfer: None,
                    },
                }
            }
            _ => GlobalCommandOutput::NotGlobal,
        }
    }
}

fn recompute_instance_counts(snap: &mut OnlineSnapshot) {
    snap.instance_counts.clear();
    for p in snap.players.values() {
        *snap.instance_counts.entry(p.instance.clone()).or_insert(0) += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use platform_db::ranks::RankGrant;
    use routing::{DEFAULT_REJOIN_TTL_MS, InstanceMeta, InstanceState};
    use std::path::PathBuf;

    fn load_messages() -> Arc<Messages> {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../content/lang");
        Arc::new(Messages::load_dir(&dir).expect("load lang"))
    }

    #[test]
    fn fill_order_routing_forced_host_and_seat_reservations() {
        let msgs = load_messages();
        let mut hub = HubService::new(msgs);

        hub.router.register_instance(InstanceMeta {
            id: "lobby-1".into(),
            role: InstanceRole::Lobby,
            soft_cap: 120,
            hard_cap: 160,
            state: InstanceState::Open,
            online: 118,
            mspt_ms: 5.0,
            last_heartbeat_ms: 10_000,
        });
        hub.router.register_instance(InstanceMeta {
            id: "lobby-2".into(),
            role: InstanceRole::Lobby,
            soft_cap: 120,
            hard_cap: 160,
            state: InstanceState::Open,
            online: 10,
            mspt_ms: 4.0,
            last_heartbeat_ms: 10_000,
        });

        // Forced host strips port & trailing dot cleanly (D08).
        // The address of the language files, and those the network had before.
        for host in ["PVP.METEUS.GGM.KR:25565.", "pvp.meteus.xgs.kr", "pvp.meteus.kr"] {
            assert_eq!(
                hub.router.initial_role_for_host(host),
                InstanceRole::Pvp,
                "{host}"
            );
        }
        assert_eq!(
            hub.router.initial_role_for_host("meteus.ggm.kr"),
            InstanceRole::Lobby
        );

        // Single seat goes to lobby-1 (fill-to-cap 118 + 1 <= 120).
        assert_eq!(
            hub.router
                .choose_instance(InstanceRole::Lobby, 1, 10_500)
                .as_deref(),
            Some("lobby-1")
        );
        // Reserve 3 seats -> lobby-1 exceeds soft cap (118 + 3 = 121), so picks lobby-2.
        assert_eq!(
            hub.router
                .choose_instance(InstanceRole::Lobby, 3, 10_500)
                .as_deref(),
            Some("lobby-2")
        );

        // Party seat reservation blocks overflow and expires cleanly on TTL.
        let p1 = Uuid::from_u128(1);
        let p2 = Uuid::from_u128(2);
        let p3 = Uuid::from_u128(3);
        let ticket = hub
            .router
            .reserve_seats("lobby-1", vec![p1, p2, p3], 5_000, 10_500)
            .expect("reserve within hard cap");
        // Now lobby-1 effective occupancy = 121 -> even 1 player spills to lobby-2.
        assert_eq!(
            hub.router
                .choose_instance(InstanceRole::Lobby, 1, 11_000)
                .as_deref(),
            Some("lobby-2")
        );
        // Stale heartbeats (>5s) exclude instances cleanly.
        assert_eq!(hub.router.choose_instance(InstanceRole::Lobby, 1, 16_000), None);
        // After heartbeats refresh and reservation TTL expires, lobby-1 returns to 118 and takes the solo player.
        hub.router
            .update_heartbeat("lobby-1", 118, 5.0, InstanceState::Open, 15_500);
        hub.router
            .update_heartbeat("lobby-2", 10, 4.0, InstanceState::Open, 15_500);
        assert_eq!(
            hub.router
                .choose_instance(InstanceRole::Lobby, 1, 16_000)
                .as_deref(),
            Some("lobby-1")
        );
        let _ = hub.router.release_reservation(ticket);
    }

    #[test]
    fn rejoin_and_discord_and_live_rank_expiry() {
        let msgs = load_messages();
        let content_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../content");
        let catalog =
            CosmeticCatalog::load_file(&content_dir.join("cosmetics.json")).expect("load cosmetics");
        let mut hub = HubService::new(msgs);
        hub.router.register_instance(InstanceMeta {
            id: "bedwars-1".into(),
            role: InstanceRole::Bedwars,
            soft_cap: 16,
            hard_cap: 20,
            state: InstanceState::Open,
            online: 4,
            mspt_ms: 8.0,
            last_heartbeat_ms: 1_000,
        });

        let u = Uuid::from_u128(42);
        let mut prof = PlayerProfile::new(u, "RankUser");
        prof.ranks = vec![RankGrant {
            rank: Rank::Youtuber,
            source: "test".into(),
            granted_by: None,
            expires_at_ms: Some(10_000),
        }];
        let free_item = platform_ui::cosmetics::CosmeticCategory::ALL
            .iter()
            .flat_map(|c| catalog.of(*c))
            .find(|c| c.is_free() && c.min_rank > Rank::Default);
        if let Some(item) = free_item {
            prof.equipped_cosmetics
                .insert(item.category.key().into(), item.id.clone());
        }

        hub.upsert_online_player(prof, "lobby-1", InstanceRole::Lobby, 1_000);
        // Rejoin 300s test
        hub.router
            .set_rejoin(u, "bedwars-1", "bedwars", DEFAULT_REJOIN_TTL_MS, 1_000);
        hub.router
            .update_heartbeat("bedwars-1", 4, 8.0, InstanceState::Open, 99_000);
        match hub.handle_global_command(u, "/rejoin", 100_000) {
            GlobalCommandOutput::Handled {
                transfer: Some((_, inst)),
                ..
            } => assert_eq!(inst, "bedwars-1"),
            other => panic!("expected rejoin transfer, got {other:?}"),
        }
        for (command, link) in [
            ("/discord", "https://discord.gg/E4SjTRDRk"),
            ("/dc", "https://discord.gg/E4SjTRDRk"),
            (
                "/유튜브",
                "https://www.youtube.com/@%EC%A7%84%EC%A7%9C%EC%A7%80%EC%9D%B8",
            ),
        ] {
            match hub.handle_global_command(u, command, 100_000) {
                GlobalCommandOutput::Handled { reply, .. } => {
                    let text = reply[0].1.plain();
                    assert!(text.ends_with(link), "missing link in `{text}`");
                }
                other => panic!("expected a link, got {other:?}"),
            }
        }

        // Rank expiry sweep at 12_000 revokes fly and unequips rank-gated cosmetics immediately!
        let levels = HashMap::new();
        let expired = hub.sweep_expired_ranks(12_000, &catalog, &levels);
        assert_eq!(expired.len(), 1);
        assert_eq!(expired[0].new_rank, Rank::Default);
        assert!(!expired[0].can_fly);
        if let Some(item) = free_item {
            assert!(
                expired[0]
                    .pruned_cosmetic_slots
                    .contains(&item.category.key().to_owned())
            );
        }

        // Stale, Draining, and self-instance rejoin checks + BedWars instance roles + queue/duel fixes.
        let mut router = routing::Router::default();
        router.register_instance(InstanceMeta {
            id: "bw-1".into(),
            role: InstanceRole::Bedwars,
            soft_cap: 16,
            hard_cap: 20,
            state: InstanceState::Draining,
            online: 0,
            mspt_ms: 5.0,
            last_heartbeat_ms: 100_000,
        });
        router.set_rejoin(u, "bw-1", "bedwars", DEFAULT_REJOIN_TTL_MS, 100_000);
        assert!(router.take_rejoin(u, 100_500).is_none());

        let mut svc = HubService::new(load_messages());
        assert!(svc.queues.enqueue_game("bedwars:solo", u));
        assert!(!svc.queues.enqueue_game("bedwars:solo", u));
        assert!(svc.queues.enqueue_game("skywars:solo", u));
        assert!(svc.queues.pop_game_batch("bedwars:solo", 1).is_empty());
        svc.queues.send_duel(u, u, "noduff", 1_000);
        assert!(svc.queues.accept_duel(u, u, 1_000).is_none());
    }

    #[test]
    fn loaded_profile_is_used_by_attach_and_writes_fall_back_in_memory() {
        let mut hub = HubService::new(load_messages());
        let u = Uuid::from_u128(77);
        let mut loaded = PlayerProfile::new(u, "Stored");
        loaded.nick = Some("닉네임".into());
        loaded.settings.hide_players = true;
        loaded.coins = 250;
        loaded.ranks.push(RankGrant {
            rank: Rank::Youtuber,
            source: "staff".into(),
            granted_by: None,
            expires_at_ms: None,
        });
        loaded.active_mute = Some(platform_db::profiles::ActivePunishment {
            id: 1,
            kind: "mute".into(),
            reason: "테스트".into(),
            issued_by: None,
            issued_at_ms: 1,
            expires_at_ms: Some(crate::runtime::now_ms() + 60_000),
        });
        hub.cache_profile(loaded);

        // `attach` consumes the restored profile instead of building a blank in-memory one.
        hub.attach(u, "Stored", "lobby-1");
        let attached = hub.profile(u).expect("attached profile");
        assert_eq!(attached.nick.as_deref(), Some("닉네임"));
        assert!(attached.settings.hide_players);
        assert_eq!(attached.coins, 250);
        assert_eq!(attached.active_rank(1_000), Rank::Youtuber);
        assert!(hub.muted(u));

        // Without a PostgreSQL handle every write still updates memory safely.
        assert!(hub.set_settings(u, PlayerSettings::default()));
        assert!(!hub.profile(u).unwrap().settings.hide_players);
        assert!(
            !hub.persist_settings(u),
            "persist_settings is a no-op without a database handle"
        );
        assert!(hub.set_nick(u, Some("새닉".into())));
        assert_eq!(hub.profile(u).unwrap().display_name(), "새닉");
        assert!(hub.record_rules_agreed(u, 5_000));
        assert!(!hub.record_rules_agreed(u, 6_000));
        assert_eq!(hub.profile(u).unwrap().rules_agreed_at_ms, Some(5_000));

        assert!(hub.grant_cosmetic(u, "trail_hearts", "purchase"));
        assert!(hub.profile(u).unwrap().owned_cosmetics.contains("trail_hearts"));
        assert!(hub.equip_cosmetic(u, "trail", "trail_hearts"));
        assert_eq!(
            hub.profile(u)
                .unwrap()
                .equipped_cosmetics
                .get("trail")
                .map(String::as_str),
            Some("trail_hearts")
        );
        assert!(hub.unequip_cosmetic(u, "trail"));
        assert!(!hub.profile(u).unwrap().equipped_cosmetics.contains_key("trail"));
        assert!(
            !hub.record_match(&platform_db::economy::MatchRecord {
                match_id: Uuid::from_u128(900),
                mode: "SWORD".into(),
                map: None,
                server: "pvp_ffa".into(),
                started_at_ms: 1_000,
                ended_at_ms: 2_000,
                data: serde_json::json!({"kit": "SWORD"}),
                participants: Vec::new(),
            }),
            "record_match is a no-op without a database handle"
        );

        assert!(hub.grant_rank(
            u,
            RankGrant {
                rank: Rank::Admin,
                source: "console".into(),
                granted_by: None,
                expires_at_ms: None,
            },
            5_000,
        ));
        assert_eq!(hub.rank(u), Rank::Admin);
        assert!(hub.revoke_rank(u, Rank::Admin, 6_000));
        assert_eq!(hub.rank(u), Rank::Youtuber);

        let change = CoinChange {
            uuid: u,
            delta: 100,
            reason: "match".into(),
            reference: "m1".into(),
        };
        assert_eq!(hub.apply_coin_change(change.clone()), LedgerOutcome::Applied(350));
        assert_eq!(hub.apply_coin_change(change), LedgerOutcome::Duplicate);
        assert_eq!(hub.profile(u).unwrap().coins, 350);
        assert_eq!(
            hub.apply_coin_change(CoinChange {
                uuid: u,
                delta: -1_000,
                reason: "shop".into(),
                reference: "s1".into(),
            }),
            LedgerOutcome::InsufficientFunds
        );
        assert_eq!(hub.profile(u).unwrap().coins, 350);
    }

    fn cosmetic_catalog() -> CosmeticCatalog {
        let content_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../content");
        CosmeticCatalog::load_file(&content_dir.join("cosmetics.json")).expect("load cosmetics")
    }

    fn hub_with_player(uuid: Uuid, coins: i64, ranks: Vec<RankGrant>) -> HubService {
        let mut hub = HubService::new(load_messages());
        let mut profile = PlayerProfile::new(uuid, "CosmeticUser");
        profile.coins = coins;
        profile.ranks = ranks;
        hub.cache_profile(profile);
        hub.attach(uuid, "CosmeticUser", "lobby-1");
        hub
    }

    #[test]
    fn cosmetic_click_buys_once_then_equips_and_unequips_without_database() {
        let catalog = cosmetic_catalog();
        let u = Uuid::from_u128(501);
        // Hub has no PostgreSQL handle: every mutation stays in memory exactly like the old path.
        let mut hub = hub_with_player(u, 1_000, Vec::new());
        let levels = HashMap::new();
        let def = catalog.get("trail_hearts").expect("trail_hearts");
        let price = def.discounted_price(Rank::Default);
        assert_eq!(price, 100);

        // Buy: coins are spent, ownership is recorded, and the cosmetic is equipped at once.
        assert_eq!(
            hub.click_cosmetic(u, &catalog, "trail_hearts", &levels, 1_000),
            CosmeticClickOutcome::Bought {
                name: def.name.clone(),
                price,
            }
        );
        let profile = hub.profile(u).unwrap();
        assert_eq!(profile.coins, 900);
        assert!(profile.owned_cosmetics.contains("trail_hearts"));
        assert_eq!(
            profile.equipped_cosmetics.get("trail").map(String::as_str),
            Some("trail_hearts")
        );
        // The ledger key is `(uuid, "cosmetic", cosmetic_id)`.
        assert_eq!(
            hub.apply_coin_change(CoinChange {
                uuid: u,
                delta: -price as i64,
                reason: "cosmetic".into(),
                reference: "trail_hearts".into(),
            }),
            LedgerOutcome::Duplicate
        );

        // Clicking an equipped cosmetic unequips it.
        assert_eq!(
            hub.click_cosmetic(u, &catalog, "trail_hearts", &levels, 1_000),
            CosmeticClickOutcome::Unequipped {
                name: def.name.clone(),
            }
        );
        assert!(!hub.profile(u).unwrap().equipped_cosmetics.contains_key("trail"));
        assert_eq!(hub.profile(u).unwrap().coins, 900);

        // Clicking an owned cosmetic equips it again without paying twice.
        assert_eq!(
            hub.click_cosmetic(u, &catalog, "trail_hearts", &levels, 1_000),
            CosmeticClickOutcome::Equipped {
                name: def.name.clone(),
            }
        );
        assert_eq!(
            hub.profile(u)
                .unwrap()
                .equipped_cosmetics
                .get("trail")
                .map(String::as_str),
            Some("trail_hearts")
        );
        assert_eq!(hub.profile(u).unwrap().coins, 900);
        assert_eq!(
            hub.buy_cosmetic(u, "trail", "trail_hearts", price),
            Some(CosmeticPurchase::AlreadyOwned)
        );
        assert_eq!(hub.profile(u).unwrap().coins, 900);

        // A duplicate ledger key with no ownership row never charges again.
        let mut stale = hub_with_player(u, 1_000, Vec::new());
        assert_eq!(
            stale.apply_coin_change(CoinChange {
                uuid: u,
                delta: -100,
                reason: "cosmetic".into(),
                reference: "trail_hearts".into(),
            }),
            LedgerOutcome::Applied(900)
        );
        assert_eq!(
            stale.buy_cosmetic(u, "trail", "trail_hearts", 100),
            Some(CosmeticPurchase::AlreadyOwned)
        );
        assert_eq!(stale.profile(u).unwrap().coins, 900);
        assert!(stale.profile(u).unwrap().owned_cosmetics.contains("trail_hearts"));
        assert_eq!(
            stale
                .profile(u)
                .unwrap()
                .equipped_cosmetics
                .get("trail")
                .map(String::as_str),
            Some("trail_hearts")
        );
    }

    #[test]
    fn cosmetic_click_checks_coins_free_ownership_and_skywars_level() {
        let catalog = cosmetic_catalog();
        let levels = HashMap::new();
        let u = Uuid::from_u128(502);
        let mut hub = hub_with_player(u, 50, Vec::new());

        // Insufficient balance: nothing is owned, equipped, charged, or recorded in the ledger.
        assert_eq!(
            hub.click_cosmetic(u, &catalog, "trail_hearts", &levels, 1_000),
            CosmeticClickOutcome::NotEnoughCoins { price: 100 }
        );
        let profile = hub.profile(u).unwrap();
        assert_eq!(profile.coins, 50);
        assert!(!profile.owned_cosmetics.contains("trail_hearts"));
        assert!(!profile.equipped_cosmetics.contains_key("trail"));
        // The failed purchase left the ledger key unused, so a later affordable click succeeds.
        assert_eq!(
            hub.apply_coin_change(CoinChange {
                uuid: u,
                delta: 100,
                reason: "match".into(),
                reference: "m1".into(),
            }),
            LedgerOutcome::Applied(150)
        );
        assert_eq!(
            hub.click_cosmetic(u, &catalog, "trail_hearts", &levels, 1_000),
            CosmeticClickOutcome::Bought {
                name: "하트".into(),
                price: 100,
            }
        );
        assert_eq!(hub.profile(u).unwrap().coins, 50);

        // Free rank cosmetics are owned without a purchase and equip directly.
        let free = catalog.get("kill_message_default").expect("free kill message");
        assert!(free.is_free());
        assert_eq!(
            hub.click_cosmetic(u, &catalog, &free.id, &levels, 1_000),
            CosmeticClickOutcome::Equipped {
                name: free.name.clone(),
            }
        );
        assert_eq!(
            hub.profile(u)
                .unwrap()
                .equipped_cosmetics
                .get("kill_message")
                .map(String::as_str),
            Some("kill_message_default")
        );
        assert_eq!(hub.profile(u).unwrap().coins, 50);

        // SkyWars-level unlocks stay locked until the game level is met.
        let graded = catalog.get("sw_glass_color_white").expect("skywars glass");
        assert_eq!(graded.min_sw_level(), Some(1));
        assert_eq!(
            hub.click_cosmetic(u, &catalog, &graded.id, &levels, 1_000),
            CosmeticClickOutcome::NeedLevel { level: 1 }
        );
        assert!(
            !hub.profile(u)
                .unwrap()
                .equipped_cosmetics
                .contains_key("glass_color")
        );
        let unlocked = HashMap::from([("skywars".to_owned(), 1)]);
        assert_eq!(
            hub.click_cosmetic(u, &catalog, &graded.id, &unlocked, 1_000),
            CosmeticClickOutcome::Equipped {
                name: graded.name.clone(),
            }
        );
        assert_eq!(
            hub.profile(u)
                .unwrap()
                .equipped_cosmetics
                .get("glass_color")
                .map(String::as_str),
            Some(graded.id.as_str())
        );

        // Unknown or unattached players fall back to the storage-unavailable outcome.
        assert_eq!(
            hub.click_cosmetic(Uuid::from_u128(999), &catalog, "trail_hearts", &levels, 1_000),
            CosmeticClickOutcome::StorageUnavailable
        );
        assert_eq!(
            hub.buy_cosmetic(Uuid::from_u128(999), "trail", "trail_hearts", 100),
            None
        );
    }

    #[test]
    fn cosmetic_click_requires_the_cosmetics_minimum_rank() {
        let catalog = CosmeticCatalog::from_json_str(
            r#"{"cosmetics":[{"id":"trail_owner","type":"trail","name":"운영자 흔적","price":500,"rank":"OWNER","icon":"BLAZE_POWDER"}]}"#,
        )
        .expect("test catalog");
        let levels = HashMap::new();
        let u = Uuid::from_u128(503);
        let mut hub = hub_with_player(u, 1_000, Vec::new());
        assert_eq!(
            hub.click_cosmetic(u, &catalog, "trail_owner", &levels, 1_000),
            CosmeticClickOutcome::NeedRank { rank: Rank::Owner }
        );
        assert_eq!(hub.profile(u).unwrap().coins, 1_000);
        assert!(!hub.profile(u).unwrap().owned_cosmetics.contains("trail_owner"));

        let mut privileged = hub_with_player(
            u,
            1_000,
            vec![RankGrant {
                rank: Rank::Owner,
                source: "console".into(),
                granted_by: None,
                expires_at_ms: None,
            }],
        );
        assert_eq!(
            privileged.click_cosmetic(u, &catalog, "trail_owner", &levels, 1_000),
            CosmeticClickOutcome::Bought {
                name: "운영자 흔적".into(),
                price: 500,
            }
        );
        assert_eq!(privileged.profile(u).unwrap().coins, 500);
    }
}
