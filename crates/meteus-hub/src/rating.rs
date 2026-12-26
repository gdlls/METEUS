//! The team rating of a match
//! record (`MeteusMatches.onEnd`): a team plays with its members' average, every pair of teams is
//! scored by placement, and each member gains or loses the team's change.

use crate::HubService;
use crate::elo::{apply, placement_changes};
use platform_db::economy::MatchRecord;

impl HubService {
    /// Fills `elo_before`/`elo_after` of a finished team match from the current ratings of its
    /// mode. Participants of one team share its name and placement. A record with fewer than two
    /// teams stays unrated.
    pub fn rate_teams(&self, record: &mut MatchRecord) {
        let mut teams: Vec<(Option<String>, i32, i64, i64)> = Vec::new();
        let mut team_of = Vec::with_capacity(record.participants.len());
        for p in &mut record.participants {
            let before = self.rating(p.uuid, &record.mode);
            p.elo_before = Some(before);
            let ti = teams.iter().position(|t| t.0 == p.team).unwrap_or_else(|| {
                teams.push((p.team.clone(), p.placement, 0, 0));
                teams.len() - 1
            });
            teams[ti].2 += i64::from(before);
            teams[ti].3 += 1;
            team_of.push(ti);
        }
        if teams.len() < 2 {
            for p in &mut record.participants {
                p.elo_before = None;
            }
            return;
        }
        let sides: Vec<(i32, i32)> = teams.iter().map(|t| ((t.2 / t.3) as i32, t.1)).collect();
        let changes = placement_changes(&sides);
        for (p, ti) in record.participants.iter_mut().zip(team_of) {
            p.elo_after = p.elo_before.map(|b| apply(b, changes[ti]));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::elo::{MAX, MIN, START, k_factor};
    use uuid::Uuid;

    #[test]
    fn placement_changes_match_the_java_rules() {
        assert_eq!(placement_changes(&[(1000, 1)]), vec![0]);
        assert_eq!(placement_changes(&[(1000, 1), (1000, 2)]), vec![16, -16]);
        assert_eq!(placement_changes(&[(1000, 1), (1000, 1)]), vec![0, 0]);
        // Four equal sides: 3 wins, 2 wins, 1 win, none.
        assert_eq!(
            placement_changes(&[(1000, 1), (1000, 2), (1000, 3), (1000, 4)]),
            vec![16, 5, -5, -16]
        );
        // The sole winner gains and the sole last loses at least one point.
        assert_eq!(placement_changes(&[(3000, 1), (0, 2)]), vec![1, -1]);
        assert_eq!([1599, 1600, 2000, 2400].map(k_factor), [32, 24, 16, 10]);
        assert_eq!((apply(5, -20), apply(4999, 20)), (MIN, MAX));
    }

    /// Two duos: each team plays with its average, and the next match starts from the result.
    #[test]
    fn team_records_are_rated_and_reach_the_leaderboard_ratings() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content/lang");
        let msgs = platform_ui::lang::Messages::load_dir(&dir).unwrap();
        let mut hub = HubService::new(std::sync::Arc::new(msgs));
        let record = |players: &[(u128, &str, i32)]| MatchRecord {
            match_id: Uuid::new_v4(),
            mode: "bedwars:duo".into(),
            map: None,
            server: "bw-test".into(),
            started_at_ms: 0,
            ended_at_ms: 1,
            data: serde_json::json!({}),
            participants: players
                .iter()
                .map(|&(id, team, placement)| platform_db::economy::MatchParticipant {
                    uuid: Uuid::from_u128(id),
                    team: Some(team.into()),
                    placement,
                    elo_before: None,
                    elo_after: None,
                    won: placement == 1,
                    coins: 0,
                    counters: Vec::new(),
                })
                .collect(),
        };
        let mut first = record(&[(1, "Red", 1), (2, "Red", 1), (3, "Blue", 2), (4, "Blue", 2)]);
        hub.rate_teams(&mut first);
        let elo = |r: &MatchRecord| -> Vec<(Option<i32>, Option<i32>)> {
            r.participants
                .iter()
                .map(|p| (p.elo_before, p.elo_after))
                .collect()
        };
        let (up, down) = ((Some(1000), Some(1016)), (Some(1000), Some(984)));
        assert_eq!(elo(&first), [up, up, down, down]);
        hub.record_match(&first);
        assert_eq!(hub.rating(Uuid::from_u128(1), "bedwars:duo"), 1016);
        assert_eq!(hub.rating(Uuid::from_u128(1), "bedwars:solo"), START);

        // Mixed teams average 1000 again; everyone moves by the same change from their own rating.
        let mut second = record(&[(1, "Red", 2), (3, "Red", 2), (2, "Blue", 1), (4, "Blue", 1)]);
        hub.rate_teams(&mut second);
        assert_eq!(
            elo(&second),
            [
                (Some(1016), Some(1000)),
                (Some(984), Some(968)),
                (Some(1016), Some(1032)),
                (Some(984), Some(1000))
            ]
        );
        let mut alone = record(&[(1, "Red", 1), (2, "Red", 1)]);
        hub.rate_teams(&mut alone);
        assert_eq!(elo(&alone), [(None, None), (None, None)]);
    }
}
