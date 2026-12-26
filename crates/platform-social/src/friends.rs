//! Network-wide friends, friend requests, blocks, and direct messages (`/msg`, `/r`).
//!
//! Fixes the Section 9 bug where the friend list checked server-local online players instead
//! of the network-wide hub snapshot.

use platform_db::profiles::{Audience, PlayerSettings};
use platform_db::ranks::Rank;
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OnlineSummary {
    pub uuid: Uuid,
    pub name: String,
    pub instance: String,
    pub role: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FriendListEntry {
    pub uuid: Uuid,
    pub name: String,
    pub online: Option<OnlineSummary>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FriendRequestResult {
    Sent,
    AcceptedMutual,
    AlreadyFriends,
    AlreadyRequested,
    SelfTarget,
    Disabled,
    Blocked,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DirectMessageResult {
    Delivered {
        sender: Uuid,
        recipient: Uuid,
        text: String,
    },
    RefusedKey(&'static str),
}

#[derive(Debug, Default)]
pub struct FriendService {
    /// Bidirectional friend sets.
    friends: HashMap<Uuid, HashSet<Uuid>>,
    /// Incoming pending requests: `recipient -> Vec<(requester, created_ms)>`.
    requests: HashMap<Uuid, Vec<(Uuid, i64)>>,
    /// Directional blocks: `blocker -> blocked`.
    blocks: HashMap<Uuid, HashSet<Uuid>>,
    /// `/r` reply partner tracking.
    last_partner: HashMap<Uuid, Uuid>,
    /// Known player display names when offline.
    known_names: HashMap<Uuid, String>,
}

impl FriendService {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn remember_name(&mut self, uuid: Uuid, name: impl Into<String>) {
        self.known_names.insert(uuid, name.into());
    }

    pub fn seed_friends(&mut self, a: Uuid, b: Uuid) {
        self.friends.entry(a).or_default().insert(b);
        self.friends.entry(b).or_default().insert(a);
    }

    pub fn are_friends(&self, a: Uuid, b: Uuid) -> bool {
        self.friends.get(&a).is_some_and(|s| s.contains(&b))
    }

    pub fn friend_ids(&self, player: Uuid) -> Vec<Uuid> {
        self.friends
            .get(&player)
            .map(|s| s.iter().copied().collect())
            .unwrap_or_default()
    }

    pub fn blocks(&self, viewer: Uuid, sender: Uuid) -> bool {
        self.blocks.get(&viewer).is_some_and(|ids| ids.contains(&sender))
    }

    pub fn blocked_ids(&self, viewer: Uuid) -> Vec<Uuid> {
        self.blocks.get(&viewer).into_iter().flatten().copied().collect()
    }

    pub fn known_name(&self, id: Uuid) -> Option<&str> {
        self.known_names.get(&id).map(String::as_str)
    }

    pub fn outgoing_requests(&self, sender: Uuid) -> Vec<Uuid> {
        self.requests
            .iter()
            .filter_map(|(&recipient, requests)| {
                requests.iter().any(|&(id, _)| id == sender).then_some(recipient)
            })
            .collect()
    }

    pub fn blocked_either_way(&self, a: Uuid, b: Uuid) -> bool {
        self.blocks(a, b) || self.blocks(b, a)
    }

    pub fn block(&mut self, blocker: Uuid, target: Uuid) -> bool {
        if blocker == target {
            return false;
        }
        let inserted = self.blocks.entry(blocker).or_default().insert(target);
        if inserted {
            // Blocking also terminates friendship and pending friend requests.
            self.remove_friend(blocker, target);
            if let Some(reqs) = self.requests.get_mut(&blocker) {
                reqs.retain(|&(id, _)| id != target);
            }
            if let Some(reqs) = self.requests.get_mut(&target) {
                reqs.retain(|&(id, _)| id != blocker);
            }
        }
        inserted
    }

    pub fn unblock(&mut self, blocker: Uuid, target: Uuid) -> bool {
        self.blocks.get_mut(&blocker).is_some_and(|s| s.remove(&target))
    }

    pub fn send_request(
        &mut self,
        sender: Uuid,
        _sender_rank: Rank,
        target: Uuid,
        target_allows: Audience,
        now_ms: i64,
    ) -> FriendRequestResult {
        if sender == target {
            return FriendRequestResult::SelfTarget;
        }
        if self.blocked_either_way(sender, target) {
            return FriendRequestResult::Blocked;
        }
        if target_allows == Audience::None {
            return FriendRequestResult::Disabled;
        }
        if self.are_friends(sender, target) {
            return FriendRequestResult::AlreadyFriends;
        }
        // Mutual request: auto-accept!
        if self.take_request(sender, target) {
            self.seed_friends(sender, target);
            return FriendRequestResult::AcceptedMutual;
        }
        let inbox = self.requests.entry(target).or_default();
        if inbox.iter().any(|&(id, _)| id == sender) {
            return FriendRequestResult::AlreadyRequested;
        }
        inbox.push((sender, now_ms));
        FriendRequestResult::Sent
    }

    fn take_request(&mut self, recipient: Uuid, requester: Uuid) -> bool {
        let Some(list) = self.requests.get_mut(&recipient) else {
            return false;
        };
        let Some(pos) = list.iter().position(|&(id, _)| id == requester) else {
            return false;
        };
        list.remove(pos);
        true
    }

    pub fn accept_request(&mut self, recipient: Uuid, requester: Option<Uuid>) -> Option<Uuid> {
        let req_id = match requester {
            Some(id) => self.take_request(recipient, id).then_some(id)?,
            None => {
                let list = self.requests.get_mut(&recipient)?;
                list.pop().map(|(id, _)| id)?
            }
        };
        self.seed_friends(recipient, req_id);
        Some(req_id)
    }

    pub fn deny_request(&mut self, recipient: Uuid, requester: Uuid) -> bool {
        self.take_request(recipient, requester)
    }

    pub fn remove_friend(&mut self, a: Uuid, b: Uuid) -> bool {
        let ra = self.friends.get_mut(&a).is_some_and(|s| s.remove(&b));
        let rb = self.friends.get_mut(&b).is_some_and(|s| s.remove(&a));
        ra || rb
    }

    pub fn pending_requests(&self, recipient: Uuid) -> Vec<Uuid> {
        self.requests
            .get(&recipient)
            .map(|v| v.iter().rev().map(|&(id, _)| id).collect())
            .unwrap_or_default()
    }

    /// Lists friends sorted with network-wide online friends first (from the hub snapshot),
    /// fixing the bug where friends on other servers appeared offline.
    pub fn list_friends(
        &self,
        player: Uuid,
        online_lookup: &dyn Fn(Uuid) -> Option<OnlineSummary>,
    ) -> Vec<FriendListEntry> {
        let mut out: Vec<FriendListEntry> = self
            .friend_ids(player)
            .into_iter()
            .map(|id| {
                let online = online_lookup(id);
                let name = online
                    .as_ref()
                    .map(|o| o.name.clone())
                    .or_else(|| self.known_names.get(&id).cloned())
                    .unwrap_or_else(|| id.to_string());
                FriendListEntry {
                    uuid: id,
                    name,
                    online,
                }
            })
            .collect();
        out.sort_by(|a, b| {
            b.online
                .is_some()
                .cmp(&a.online.is_some())
                .then_with(|| a.name.cmp(&b.name))
        });
        out
    }

    pub fn send_direct_message(
        &mut self,
        sender: Uuid,
        sender_rank: Rank,
        sender_muted: bool,
        target: Uuid,
        target_settings: &PlayerSettings,
        text: &str,
    ) -> DirectMessageResult {
        if sender == target {
            return DirectMessageResult::RefusedKey("msg.self");
        }
        if sender_muted {
            return DirectMessageResult::RefusedKey("muted.chat");
        }
        if !sender_rank.is_staff() {
            match target_settings.private_messages {
                Audience::None => return DirectMessageResult::RefusedKey("msg.disabled"),
                Audience::Friends if !self.are_friends(sender, target) => {
                    return DirectMessageResult::RefusedKey("msg.friends-only");
                }
                _ => {}
            }
            if self.blocked_either_way(sender, target) {
                return DirectMessageResult::RefusedKey("msg.blocked");
            }
        }
        self.last_partner.insert(sender, target);
        self.last_partner.insert(target, sender);
        DirectMessageResult::Delivered {
            sender,
            recipient: target,
            text: text.to_owned(),
        }
    }

    pub fn reply_target(&self, sender: Uuid) -> Option<Uuid> {
        self.last_partner.get(&sender).copied()
    }

    pub fn player_disconnected(&mut self, uuid: Uuid) {
        self.last_partner.remove(&uuid);
        self.last_partner.retain(|_, partner| *partner != uuid);
    }
}
