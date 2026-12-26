//! Elo rules (`kr.meteus.common.rating.Elo`). One-on-one changes use K 32/24/16/10 by the
//! player's own rating and move at least one point. Games with more than two sides use the
//! placement of every side: each pair is scored as a one-on-one result and the changes are
//! averaged over the opponents.

pub const MIN: i32 = 0;
pub const MAX: i32 = 5000;
/// Rating of a player who has not played the mode yet.
pub const START: i32 = 1000;
/// Games before a rating is shown on a board.
pub const PLACEMENT_GAMES: i32 = 10;

pub fn expected_score(rating: i32, opponent: i32) -> f64 {
    let diff = opponent.clamp(MIN, MAX) - rating.clamp(MIN, MAX);
    1.0 / (1.0 + 10f64.powf(f64::from(diff) / 400.0))
}

pub fn k_factor(rating: i32) -> i32 {
    match rating {
        ..1600 => 32,
        1600..2000 => 24,
        2000..2400 => 16,
        _ => 10,
    }
}

/// `Math.round`: halves go up, unlike `f64::round` for negative values.
fn round(v: f64) -> i32 {
    (v + 0.5).floor() as i32
}

/// Change for a one-on-one result; a win always gains and a loss always costs at least a point.
pub fn change(rating: i32, opponent: i32, won: bool) -> i32 {
    let actual = if won { 1.0 } else { 0.0 };
    let change = round(f64::from(k_factor(rating)) * (actual - expected_score(rating, opponent)));
    if won { change.max(1) } else { change.min(-1) }
}

pub fn apply(rating: i32, change: i32) -> i32 {
    rating.saturating_add(change).clamp(MIN, MAX)
}

/// Changes for a game with several sides, given as `(rating, place)`: a team's rating is the
/// average of its players, place 1 is the winner and equal places are a draw between them.
/// Every member of a side gets the side's change.
pub fn placement_changes(sides: &[(i32, i32)]) -> Vec<i32> {
    if sides.len() < 2 {
        return vec![0; sides.len()];
    }
    sides
        .iter()
        .enumerate()
        .map(|(i, &(rating, place))| {
            let others = || {
                sides
                    .iter()
                    .enumerate()
                    .filter(move |&(j, _)| j != i)
                    .map(|(_, s)| s)
            };
            let total: f64 = others()
                .map(|&(opponent, other_place)| {
                    let actual = match place.cmp(&other_place) {
                        std::cmp::Ordering::Less => 1.0,
                        std::cmp::Ordering::Equal => 0.5,
                        std::cmp::Ordering::Greater => 0.0,
                    };
                    f64::from(k_factor(rating)) * (actual - expected_score(rating, opponent))
                })
                .sum();
            let change = round(total / (sides.len() - 1) as f64);
            let best = others().all(|s| s.1 >= place);
            let worst = others().all(|s| s.1 <= place);
            // The sole winner always gains and the sole last place always loses.
            match (best, worst) {
                (true, false) => change.max(1),
                (false, true) => change.min(-1),
                _ => change,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_on_one_follows_the_java_rules() {
        assert_eq!(change(1000, 1000, true), 16);
        assert_eq!(change(1000, 1000, false), -16);
        assert_eq!([1599, 1600, 2000, 2400].map(k_factor), [32, 24, 16, 10]);
        assert_eq!(change(4000, 0, true), 1);
        assert_eq!(change(0, 4000, false), -1);
        assert_eq!((apply(5, -32), apply(4995, 32)), (0, 5000));
        // `Math.round` of a negative half goes up.
        assert_eq!((round(-1.5), round(1.5), round(-1.6)), (-1, 2, -2));
    }

    #[test]
    fn placements_order_the_changes() {
        assert_eq!(
            placement_changes(&[(1200, 1), (1000, 2)]),
            vec![change(1200, 1000, true), change(1000, 1200, false)]
        );
        let c = placement_changes(&[(1000, 1), (1000, 2), (1000, 3), (1000, 4)]);
        assert!(c[0] > c[1] && c[1] > c[2] && c[2] > c[3], "{c:?}");
        assert_eq!(c.iter().sum::<i32>(), 0);
        assert_eq!(placement_changes(&[(1000, 1), (1000, 1)]), vec![0, 0]);
        // A favourite who shares last place is not forced to lose, a sole winner always gains.
        let c = placement_changes(&[(5000, 1), (0, 2), (0, 2)]);
        assert_eq!(c[0], 1);
        assert_eq!(c[1], c[2]);
        assert_eq!(placement_changes(&[(1000, 1)]), vec![0]);
        assert!(placement_changes(&[]).is_empty());
    }
}
