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

    pub fn publish(&self, snap: OnlineSnapshot) {
        *self.inner.write() = Arc::new(snap);
    }
}
