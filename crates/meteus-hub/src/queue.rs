//! Global matchmaking queues: PvP ranked queues (Glicko-2), duel requests (60s TTL), and
//! minigame mode queues (`bedwars:solo`, `skywars:solo`, `bridge:1v1`, etc.).

use std::collections::{HashMap, VecDeque};
use uuid::Uuid;

pub const DUEL_REQUEST_TTL_MS: i64 = 60_000;

#[derive(Clone, Debug, PartialEq)]
pub struct RankedQueueEntry {
    pub player: Uuid,
    pub kit: String,
    pub rating: f64,
    pub queued_at_ms: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DuelInvite {
    pub challenger: Uuid,
    pub target: Uuid,
    pub kit: String,
    pub created_at_ms: i64,
}

#[derive(Debug, Default)]
pub struct MatchQueueService {
    ranked: HashMap<String, Vec<RankedQueueEntry>>,
    game_queues: HashMap<String, VecDeque<Uuid>>,
    duels: HashMap<(Uuid, Uuid), DuelInvite>,
}

impl MatchQueueService {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn enqueue_ranked(&mut self, player: Uuid, kit: &str, rating: f64, now_ms: i64) -> bool {
        // One ranked queue entry per player across all kits.
        self.dequeue_all(player);
        self.ranked
            .entry(kit.to_owned())
            .or_default()
            .push(RankedQueueEntry {
                player,
                kit: kit.to_owned(),
                rating,
                queued_at_ms: now_ms,
            });
        true
    }

    pub fn enqueue_game(&mut self, queue_key: &str, player: Uuid) -> bool {
        if self
            .game_queues
            .get(queue_key)
            .is_some_and(|q| q.contains(&player))
        {
            return false;
        }
        self.dequeue_all(player);
        self.game_queues
            .entry(queue_key.to_owned())
            .or_default()
            .push_back(player);
        true
    }

    pub fn pop_ranked_pair(&mut self, kit: &str, max_diff: f64) -> Option<(Uuid, Uuid)> {
        let list = self.ranked.get_mut(kit)?;
        if list.len() < 2 {
            return None;
        }
        let mut best: Option<(usize, usize, f64)> = None;
        for i in 0..list.len() {
            for j in (i + 1)..list.len() {
                let diff = (list[i].rating - list[j].rating).abs();
                if diff <= max_diff && best.is_none_or(|b| diff < b.2) {
                    best = Some((i, j, diff));
                }
            }
        }
        let (i, j, _) = best?;
        let p2 = list.remove(j).player;
        let p1 = list.remove(i).player;
        Some((p1, p2))
    }

    pub fn pop_game_batch(&mut self, queue_key: &str, count: usize) -> Vec<Uuid> {
        let Some(q) = self.game_queues.get_mut(queue_key) else {
            return Vec::new();
        };
        let n = count.min(q.len());
        q.drain(..n).collect()
    }

    pub fn send_duel(&mut self, challenger: Uuid, target: Uuid, kit: &str, now_ms: i64) {
        if challenger == target {
            return;
        }
        self.duels
            .retain(|_, d| now_ms - d.created_at_ms <= DUEL_REQUEST_TTL_MS);
        self.duels.insert(
            (challenger, target),
            DuelInvite {
                challenger,
                target,
                kit: kit.to_owned(),
                created_at_ms: now_ms,
            },
        );
    }

    pub fn accept_duel(&mut self, target: Uuid, challenger: Uuid, now_ms: i64) -> Option<DuelInvite> {
        self.duels
            .retain(|_, d| now_ms - d.created_at_ms <= DUEL_REQUEST_TTL_MS);
        self.duels.remove(&(challenger, target))
    }

    pub fn dequeue_all(&mut self, player: Uuid) {
        for list in self.ranked.values_mut() {
            list.retain(|e| e.player != player);
        }
        for q in self.game_queues.values_mut() {
            q.retain(|&u| u != player);
        }
        self.duels.retain(|&(c, t), _| c != player && t != player);
    }
}
