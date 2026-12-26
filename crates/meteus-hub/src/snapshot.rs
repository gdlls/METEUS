//! Lock-free readable global online snapshot published by the Hub.

use parking_lot::RwLock;
use platform_db::ranks::Rank;
use platform_social::friends::OnlineSummary;
use std::collections::HashMap;
use std::sync::Arc;
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OnlinePlayer {
    pub uuid: Uuid,
    pub name: String,
    pub instance: String,
    pub role: String,
    pub rank: Rank,
}

#[derive(Clone, Debug, Default)]
pub struct OnlineSnapshot {
    pub players: HashMap<Uuid, OnlinePlayer>,
    pub by_name_lower: HashMap<String, Uuid>,
    pub instance_counts: HashMap<String, usize>,
}

impl OnlineSnapshot {
    pub fn total_online(&self) -> usize {
        self.players.len()
    }

    pub fn lookup_summary(&self, uuid: Uuid) -> Option<OnlineSummary> {
        self.players.get(&uuid).map(|p| OnlineSummary {
            uuid: p.uuid,
            name: p.name.clone(),
            instance: p.instance.clone(),
            role: p.role.clone(),
        })
    }

    pub fn find_by_name(&self, name: &str) -> Option<&OnlinePlayer> {
        self.by_name_lower
            .get(&name.to_ascii_lowercase())
            .and_then(|u| self.players.get(u))
    }

    /// Adds a player, or replaces what is known of them.
    pub fn insert(&mut self, player: OnlinePlayer) {
        self.remove(player.uuid);
        self.by_name_lower
            .insert(player.name.to_ascii_lowercase(), player.uuid);
        *self.instance_counts.entry(player.instance.clone()).or_default() += 1;
        self.players.insert(player.uuid, player);
    }

    pub fn remove(&mut self, uuid: Uuid) {
        let Some(old) = self.players.remove(&uuid) else {
            return;
        };
        self.by_name_lower.remove(&old.name.to_ascii_lowercase());
        if let Some(count) = self.instance_counts.get_mut(&old.instance) {
            *count -= 1;
            if *count == 0 {
                self.instance_counts.remove(&old.instance);
            }
        }
    }

    pub fn count_role(&self, role: &str) -> usize {
        self.players.values().filter(|p| p.role == role).count()
    }
}

/// Shared publish-subscribe handle for instances and social services.
#[derive(Clone, Default)]
pub struct HubSnapshot {
    inner: Arc<RwLock<Arc<OnlineSnapshot>>>,
}

impl HubSnapshot {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn read(&self) -> Arc<OnlineSnapshot> {
        self.inner.read().clone()
    }

    /// Changes the snapshot. It is copied only while a reader still holds the current one, so
    /// that thousands of joins do not each copy everybody who is online.
    pub fn update<R>(&self, change: impl FnOnce(&mut OnlineSnapshot) -> R) -> R {
        change(Arc::make_mut(&mut self.inner.write()))
    }
}
