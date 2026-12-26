//! Party management porting `Parties.java` and fixing all four Section 9 party bugs (+ D43):
//! 1. No double broadcast on accept/join (single authoritative `PartyEvent::Joined`).
//! 2. `deny(player, None)` prunes all expired invites first and denies the *newest* non-expired invite.
//! 3. `invite` checks target reachability (online / not blocked / audience allows) BEFORE creating a party.
//! 4. Leadership changes preserve unlimited membership for every player.

use platform_db::ranks::Rank;
use std::collections::HashMap;
use uuid::Uuid;

pub const INVITE_TTL_MS: i64 = 60_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Party {
    pub id: Uuid,
    pub leader: Uuid,
    pub members: Vec<Uuid>,
    pub max_size: usize,
    pub open: bool,
    pub friendly_fire: bool,
    pub password: Option<String>,
}

impl Party {
    pub fn is_full(&self) -> bool {
        self.members.len() >= self.max_size
    }

    pub fn has_password(&self) -> bool {
        self.password.as_ref().is_some_and(|p| !p.is_empty())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PartyInvite {
    pub inviter: Uuid,
    pub party_id: Uuid,
    pub created_ms: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartyError {
    AlreadyInParty,
    NotInParty,
    NotLeader,
    NotMember,
    SelfAction,
    NoInvite,
    NoParty,
    WrongPassword,
    Closed,
    TargetOffline,
    TargetDisabled,
    Blocked,
    Cooldown,
}

/// Single authoritative event emitted per state transition so callers broadcast exactly once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PartyEvent {
    Joined {
        party_id: Uuid,
        member: Uuid,
        recipients: Vec<Uuid>,
    },
    Denied {
        inviter: Uuid,
        player: Uuid,
    },
    Transferred {
        party_id: Uuid,
        new_leader: Uuid,
        new_max_size: usize,
        recipients: Vec<Uuid>,
    },
}

#[derive(Debug, Default)]
pub struct PartyService {
    by_id: HashMap<Uuid, Party>,
    by_player: HashMap<Uuid, Uuid>,
    /// `invitee -> (inviter -> invite)`
    invites: HashMap<Uuid, HashMap<Uuid, PartyInvite>>,
}

impl PartyService {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn party_of(&self, player: Uuid) -> Option<&Party> {
        self.by_player.get(&player).and_then(|id| self.by_id.get(id))
    }

    pub fn party_by_id(&self, id: Uuid) -> Option<&Party> {
        self.by_id.get(&id)
    }

    pub fn party_count(&self) -> usize {
        self.by_id.len()
    }

    fn create_solo(&mut self, leader: Uuid, rank: Rank) -> Uuid {
        let id = Uuid::new_v4();
        self.by_id.insert(
            id,
            Party {
                id,
                leader,
                members: vec![leader],
                max_size: rank.max_party_members(),
                open: false,
                friendly_fire: false,
                password: None,
            },
        );
        self.by_player.insert(leader, id);
        self.invites.remove(&leader);
        id
    }

    pub fn create(&mut self, leader: Uuid, rank: Rank) -> Result<Uuid, PartyError> {
        if self.by_player.contains_key(&leader) {
            return Err(PartyError::AlreadyInParty);
        }
        self.invites.remove(&leader);
        Ok(self.create_solo(leader, rank))
    }

    pub fn public_parties(&self) -> impl Iterator<Item = &Party> {
        self.by_id
            .values()
            .filter(|party| party.open && !party.has_password())
    }

    /// Invites `target` into `inviter`'s party. Validates target eligibility *before* auto-creating
    /// a party so failed invites to offline/refusing players never leave a ghost solo party behind.
    #[allow(clippy::too_many_arguments)]
    pub fn invite(
        &mut self,
        inviter: Uuid,
        inviter_rank: Rank,
        target: Uuid,
        target_online: bool,
        target_blocked_either_way: bool,
        target_allows_invites: bool,
        now_ms: i64,
    ) -> Result<PartyInvite, PartyError> {
        if inviter == target {
            return Err(PartyError::SelfAction);
        }
        if !target_online {
            return Err(PartyError::TargetOffline);
        }
        if target_blocked_either_way {
            return Err(PartyError::Blocked);
        }
        if !target_allows_invites {
            return Err(PartyError::TargetDisabled);
        }
        if self.by_player.contains_key(&target) {
            return Err(PartyError::AlreadyInParty);
        }

        if let Some(pid) = self.by_player.get(&inviter).copied() {
            let p = self.by_id.get(&pid).ok_or(PartyError::NotInParty)?;
            if p.leader != inviter {
                return Err(PartyError::NotLeader);
            }
        }

        if let Some(mine) = self.invites.get_mut(&target) {
            mine.retain(|_, inv| now_ms - inv.created_ms <= INVITE_TTL_MS);
            // An invite into a party that is gone (disbanded, left) is dead and can be replaced.
            if mine
                .get(&inviter)
                .is_some_and(|prev| self.by_player.get(&inviter) == Some(&prev.party_id))
            {
                return Err(PartyError::Cooldown);
            }
        }

        // Never create a party for an invalid invitation.
        let party_id = self
            .by_player
            .get(&inviter)
            .copied()
            .unwrap_or_else(|| self.create_solo(inviter, inviter_rank));
        let inv = PartyInvite {
            inviter,
            party_id,
            created_ms: now_ms,
        };
        let mine = self.invites.entry(target).or_default();
        mine.insert(inviter, inv);
        Ok(inv)
    }

    pub fn accept(&mut self, player: Uuid, inviter: Uuid, now_ms: i64) -> Result<PartyEvent, PartyError> {
        if self.by_player.contains_key(&player) {
            return Err(PartyError::AlreadyInParty);
        }
        let mine = self.invites.get_mut(&player).ok_or(PartyError::NoInvite)?;
        mine.retain(|_, i| now_ms - i.created_ms <= INVITE_TTL_MS);
        let inv = mine.remove(&inviter).ok_or(PartyError::NoInvite)?;
        if now_ms - inv.created_ms > INVITE_TTL_MS {
            return Err(PartyError::NoInvite);
        }
        let pid = *self.by_player.get(&inviter).ok_or(PartyError::NoParty)?;
        let party = self.by_id.get_mut(&pid).ok_or(PartyError::NoParty)?;
        if inv.party_id != party.id || party.leader != inviter {
            return Err(PartyError::NoInvite);
        }
        party.members.push(player);
        let recipients = party.members.clone();
        self.by_player.insert(player, pid);
        self.invites.remove(&player);
        Ok(PartyEvent::Joined {
            party_id: pid,
            member: player,
            recipients,
        })
    }

    /// Denies an invite (`inviter == None` picks the newest non-expired invite after pruning expired ones).
    pub fn deny(
        &mut self,
        player: Uuid,
        inviter: Option<Uuid>,
        now_ms: i64,
    ) -> Result<PartyEvent, PartyError> {
        let mine = self.invites.get_mut(&player).ok_or(PartyError::NoInvite)?;
        mine.retain(|_, i| now_ms - i.created_ms <= INVITE_TTL_MS);
        let chosen_inviter = match inviter {
            Some(id) => mine.remove(&id).map(|_| id),
            None => {
                let newest = mine
                    .iter()
                    .max_by_key(|(_, inv)| inv.created_ms)
                    .map(|(&id, _)| id);
                if let Some(id) = newest {
                    mine.remove(&id);
                }
                newest
            }
        };
        if mine.is_empty() {
            self.invites.remove(&player);
        }
        let inviter = chosen_inviter.ok_or(PartyError::NoInvite)?;
        Ok(PartyEvent::Denied { inviter, player })
    }

    pub fn has_invite(&self, player: Uuid, now_ms: i64) -> bool {
        self.invites
            .get(&player)
            .is_some_and(|mine| mine.values().any(|i| now_ms - i.created_ms <= INVITE_TTL_MS))
    }

    pub fn invites_of(&mut self, player: Uuid, now_ms: i64) -> Vec<PartyInvite> {
        let Some(mine) = self.invites.get_mut(&player) else {
            return Vec::new();
        };
        mine.retain(|_, i| now_ms - i.created_ms <= INVITE_TTL_MS);
        let mut list: Vec<PartyInvite> = mine.values().copied().collect();
        list.sort_by_key(|b| std::cmp::Reverse(b.created_ms));
        list
    }

    pub fn join_public(
        &mut self,
        player: Uuid,
        leader: Uuid,
        password: Option<&str>,
    ) -> Result<PartyEvent, PartyError> {
        if self.by_player.contains_key(&player) {
            return Err(PartyError::AlreadyInParty);
        }
        let pid = *self.by_player.get(&leader).ok_or(PartyError::NoParty)?;
        let party = self.by_id.get_mut(&pid).ok_or(PartyError::NoParty)?;
        if party.leader != leader {
            return Err(PartyError::NoParty);
        }
        let pass_ok =
            party.has_password() && party.password.as_deref() == Some(password.unwrap_or("").trim());
        if party.has_password() {
            if !pass_ok {
                return Err(PartyError::WrongPassword);
            }
        } else if !party.open {
            return Err(PartyError::Closed);
        }
        party.members.push(player);
        let recipients = party.members.clone();
        self.by_player.insert(player, pid);
        self.invites.remove(&player);
        Ok(PartyEvent::Joined {
            party_id: pid,
            member: player,
            recipients,
        })
    }

    pub fn transfer(
        &mut self,
        leader: Uuid,
        target: Uuid,
        target_rank: Rank,
    ) -> Result<PartyEvent, PartyError> {
        if leader == target {
            return Err(PartyError::SelfAction);
        }
        let pid = *self.by_player.get(&leader).ok_or(PartyError::NotInParty)?;
        let party = self.by_id.get_mut(&pid).ok_or(PartyError::NotInParty)?;
        if party.leader != leader {
            return Err(PartyError::NotLeader);
        }
        if !party.members.contains(&target) {
            return Err(PartyError::NotMember);
        }
        self.invites.retain(|_, mine| {
            mine.remove(&leader);
            !mine.is_empty()
        });
        party.leader = target;
        party.max_size = target_rank.max_party_members();
        Ok(PartyEvent::Transferred {
            party_id: pid,
            new_leader: target,
            new_max_size: party.max_size,
            recipients: party.members.clone(),
        })
    }

    pub fn leave(&mut self, player: Uuid, rank_of: &dyn Fn(Uuid) -> Rank) -> Option<Party> {
        let pid = self.by_player.remove(&player)?;
        self.invites.retain(|_, mine| {
            mine.remove(&player);
            !mine.is_empty()
        });
        let mut remove_party = false;
        let snapshot = if let Some(party) = self.by_id.get_mut(&pid) {
            party.members.retain(|&m| m != player);
            if party.members.is_empty() {
                remove_party = true;
            } else if party.leader == player {
                let next = party.members[0];
                party.leader = next;
                party.max_size = rank_of(next).max_party_members();
            }
            Some(party.clone())
        } else {
            None
        };
        if remove_party {
            self.by_id.remove(&pid);
        }
        snapshot
    }

    pub fn kick(
        &mut self,
        leader: Uuid,
        target: Uuid,
        rank_of: &dyn Fn(Uuid) -> Rank,
    ) -> Result<Option<Party>, PartyError> {
        if leader == target {
            return Err(PartyError::SelfAction);
        }
        let pid = *self.by_player.get(&leader).ok_or(PartyError::NotInParty)?;
        let party = self.by_id.get(&pid).ok_or(PartyError::NotInParty)?;
        if party.leader != leader {
            return Err(PartyError::NotLeader);
        }
        if !party.members.contains(&target) {
            return Err(PartyError::NotMember);
        }
        Ok(self.leave(target, rank_of))
    }

    pub fn disband(&mut self, leader: Uuid) -> Result<Vec<Uuid>, PartyError> {
        let pid = *self.by_player.get(&leader).ok_or(PartyError::NotInParty)?;
        let party = self.by_id.get(&pid).ok_or(PartyError::NotInParty)?;
        if party.leader != leader {
            return Err(PartyError::NotLeader);
        }
        let members = party.members.clone();
        self.by_id.remove(&pid);
        self.invites.retain(|_, mine| {
            mine.remove(&leader);
            !mine.is_empty()
        });
        for m in &members {
            self.by_player.remove(m);
        }
        Ok(members)
    }

    /// Toggles `open` and returns the *new* state (preserving D43 fix).
    pub fn set_open(&mut self, leader: Uuid, open: Option<bool>) -> Result<bool, PartyError> {
        let pid = *self.by_player.get(&leader).ok_or(PartyError::NotInParty)?;
        let party = self.by_id.get_mut(&pid).ok_or(PartyError::NotInParty)?;
        if party.leader != leader {
            return Err(PartyError::NotLeader);
        }
        party.open = open.unwrap_or(!party.open);
        Ok(party.open)
    }

    /// Toggles `friendly_fire` and returns the *new* state (preserving D43 fix).
    pub fn set_friendly_fire(&mut self, leader: Uuid, on: Option<bool>) -> Result<bool, PartyError> {
        let pid = *self.by_player.get(&leader).ok_or(PartyError::NotInParty)?;
        let party = self.by_id.get_mut(&pid).ok_or(PartyError::NotInParty)?;
        if party.leader != leader {
            return Err(PartyError::NotLeader);
        }
        party.friendly_fire = on.unwrap_or(!party.friendly_fire);
        Ok(party.friendly_fire)
    }

    /// Sets or clears the party password for `leader`'s party; returns whether a password is set.
    pub fn set_password(&mut self, leader: Uuid, password: Option<String>) -> Result<bool, PartyError> {
        let pid = *self.by_player.get(&leader).ok_or(PartyError::NotInParty)?;
        let party = self.by_id.get_mut(&pid).ok_or(PartyError::NotInParty)?;
        if party.leader != leader {
            return Err(PartyError::NotLeader);
        }
        party.password = password.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty());
        Ok(party.has_password())
    }

    pub fn remove_player(&mut self, player: Uuid, rank_of: &dyn Fn(Uuid) -> Rank) {
        self.leave(player, rank_of);
        self.invites.remove(&player);
        self.invites.retain(|_, mine| {
            mine.remove(&player);
            !mine.is_empty()
        });
    }
}
