//! The rating system against the reference plugin's own expectations: Glicko-2, tier states,
//! calibration, seats, overall rating, matchmaking and abuse rules, and a season simulation.
use game_pvp::ranked::*;
use std::collections::HashMap;
use uuid::Uuid;

const DAY: i64 = DAY_MS;

fn cfg() -> RankedConfig {
    RankedConfig::default()
}

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn kit(rating: f64, rd: f64, wins: i32, losses: i32, state: i32, last: i64) -> KitRating {
    KitRating {
        rating,
        rd,
        wins,
        losses,
        tier_state: state,
        last_played_ms: last,
        ..KitRating::initial(&cfg())
    }
}

fn close(a: f64, b: f64, tolerance: f64) {
    assert!((a - b).abs() <= tolerance, "{a} is not {b} ± {tolerance}");
}

#[test]
fn defaults_are_the_bundled_config() {
    let c = cfg();
    assert_eq!(c.official_kits, ["SWORD", "AXE", "UHC", "POT"]);
    assert_eq!(
        c.default_thresholds,
        [1420.0, 1540.0, 1630.0, 1720.0, 1790.0, 1830.0]
    );
    assert_eq!(c.overall_thresholds, c.default_thresholds);
    assert_eq!(c.target_top_share, [0.74, 0.35, 0.139, 0.043, 0.02, 0.015]);
    for (waited, radius) in [(0, 100.0), (10, 175.0), (25, 275.0), (35, 400.0), (999, 600.0)] {
        assert_eq!(c.matchmaking_radius_for(waited), radius);
    }
    let aa = &c.anti_abuse;
    assert_eq!(
        [0, 2, 3, 4, 5, 50].map(|n| aa.pair_multiplier(n)),
        [1.0, 1.0, 0.5, 0.25, 0.0, 0.0]
    );
    assert_eq!(aa.dodge_lockout_seconds, [60, 300, 900]);
    assert!(c.is_official("dpot") && !c.is_official("NPOT"));
    assert_eq!([" ", "dpot", "NPOT"].map(normalize_kit), ["SWORD", "POT", "NPOT"]);
}

#[test]
fn glicko_is_symmetric_and_weighs_uncertainty() {
    let c = cfg();
    let p = &c.glicko;
    let vet = GlickoRating {
        rating: 1600.0,
        rd: 65.0,
        volatility: 0.06,
    };
    let play = |r, other, rd, score, mult| Glicko2::update(r, 0.0, other, rd, score, mult, p).rating - 1600.0;
    let gain = play(vet, 1600.0, 65.0, 1.0, 1.0);
    assert!(gain > 9.0 && gain < 14.0, "{gain}");
    close(gain, -play(vet, 1600.0, 65.0, 0.0, 1.0), 1e-9);
    assert_eq!(Glicko2::update(vet, 0.0, 1600.0, 65.0, 1.0, 1.0, p).rd, 65.0);
    assert!(play(vet, 1600.0, 65.0, 1.0, c.margin_two_zero) > play(vet, 1600.0, 65.0, 1.0, c.margin_two_one));
    assert!(play(vet, 1750.0, 65.0, 1.0, 1.0) > gain);
    let weak = play(vet, 1450.0, 65.0, 1.0, 1.0);
    assert!(gain > weak && weak > 0.0);
    close(play(vet, 1600.0, 65.0, 1.0, 0.0), 0.0, 1e-9);
    assert!(
        play(vet, 1600.0, 350.0, 1.0, 1.0) < gain,
        "an unknown opponent is weak evidence"
    );
    let new = GlickoRating {
        rating: 1500.0,
        rd: 350.0,
        volatility: 0.06,
    };
    let after = Glicko2::update(new, 0.0, 1500.0, 65.0, 1.0, 1.0, p);
    assert!(after.rating > 1620.0 && after.rd > 230.0 && after.rd < 260.0);

    close(Glicko2::current_rd(65.0, 0.06, 60.0, p), 104.0, 1.5);
    close(Glicko2::current_rd(65.0, 0.06, 0.0, p), 65.0, 1e-9);
    assert_eq!(Glicko2::current_rd(65.0, 0.06, 100_000.0, p), 350.0);
    assert_eq!(KitRating::initial(&c).elapsed_days(10 * DAY), 0.0, "never played");
}

#[test]
fn tier_states_resist_small_moves() {
    let t = cfg().default_thresholds;
    for (state, rating, expected) in [
        (-1, 1100.0, 0),
        (-1, 1550.0, 2),
        (-1, 2500.0, 6),
        (2, 1520.0, 2),
        (2, 1500.0, 1),
        (2, 1630.0, 3),
        (2, 1800.0, 5),
        (4, 1500.0, 1),
    ] {
        assert_eq!(
            TierPolicy::resolve_state(state, rating, &t, 30.0),
            expected,
            "{state} {rating}"
        );
    }
    let shifted = [1470.0, 1570.0, 1660.0, 1750.0, 1820.0, 1860.0];
    assert_eq!(TierPolicy::resolve_state(2, 1545.0, &shifted, 30.0), 2);
    assert_eq!(TierPolicy::resolve_state(2, 1535.0, &shifted, 30.0), 1);
}

#[test]
fn views_show_placement_verification_seats_and_dormant_players() {
    let c = cfg();
    let now = 1000 * DAY;
    let view = |k: &KitRating, seat| {
        TierPolicy::view(
            &TierPolicy::kit_input(k, &c),
            &c.default_thresholds,
            30.0,
            60,
            seat,
            now,
        )
    };
    let v = view(&kit(1800.0, 150.0, 2, 1, -1, now), None);
    assert_eq!((v.tier, v.label().as_str()), (Tier::Unranked, "§7[배치 3/5]"));
    assert_eq!(v.progress_line(), "배치 3/5");
    close(v.progress(), 0.6, 1e-9);
    let v = view(&kit(2100.0, 120.0, 8, 2, 6, now), None);
    assert_eq!((v.tier, v.status), (Tier::Lt3, TierStatus::Verifying));
    let verified = kit(2100.0, 80.0, 30, 5, 6, now);
    let v = view(&verified, None);
    assert_eq!((v.tier, v.points_to_next()), (Tier::Lt2, None));
    assert_eq!(v.margin_to_demotion(), Some(2100 - 1800));
    assert_eq!(v.progress_line(), "상위 좌석(HT2+) 도전 가능 · 강등선까지 300");
    let seat = Some(SeatEntry {
        uuid: id(1),
        rating: 2100.0,
        tier: Tier::Ht1,
        rank: 1,
    });
    let v = view(&verified, seat);
    assert_eq!((v.tier, v.seat_rank), (Tier::Ht1, 1));
    assert_eq!(
        v.ui_label_with_rating(),
        "<red><bold>[HT1]</bold></red> <white>2100</white>"
    );
    assert_eq!(
        view(&kit(1650.0, 80.0, 30, 5, 6, now), seat).tier,
        Tier::Ht4,
        "the seat goes with the state"
    );
    let v = view(&kit(1700.0, 80.0, 30, 5, 3, now - 61 * DAY), seat);
    assert_eq!((v.status, v.label().as_str()), (TierStatus::Retired, "§8[RHT4]"));
    let v = view(&kit(1560.0, 80.0, 30, 5, 2, now), None);
    assert_eq!(
        (v.tier, v.points_to_next(), v.margin_to_demotion()),
        (Tier::Lt4, Some(70), Some(50))
    );
    assert!(v.progress() > 0.0 && v.progress() < 1.0);
}

#[test]
fn calibration_moves_slowly_and_keeps_what_it_cannot_measure() {
    let c = cfg();
    let cur = c.default_thresholds;
    let high: Vec<f64> = (0..100).map(|i| 3000.0 + f64::from(i)).collect();
    let run = |own: &[f64], pool: &[f64]| {
        TierCalibrator::calibrate(&cur, own, pool, &c.calibration, &c.target_top_share)
    };
    let r = run(&high, &[]);
    assert_eq!(r.source, CalibrationSource::Kit);
    assert_eq!(r.thresholds, cur.map(|t| t + 15.0));
    assert_eq!(run(&[1500.0], &high).source, CalibrationSource::Pooled);
    let r = run(&[1500.0], &[1500.0]);
    assert_eq!((r.source, r.thresholds), (CalibrationSource::Kept, cur));
    let bands = TierCalibrator::enforce_bands(&[1500.0, 1500.0, 1510.0, 1700.0, 1700.0, 1700.0], 40.0);
    assert!(bands.windows(2).all(|w| w[1] - w[0] >= 40.0));

    let mut rng = Rng(1);
    let sample: Vec<f64> = (0..4000).map(|_| 1450.0 + rng.gauss() * 300.0).collect();
    let targets = TierCalibrator::targets(&sample, &c.target_top_share);
    for (target, share) in targets.iter().zip(c.target_top_share) {
        let above = sample.iter().filter(|s| *s >= target).count() as f64;
        close(above / 4000.0, share, 0.01);
    }
    let mut t = cur;
    for _ in 0..200 {
        t = TierCalibrator::calibrate(&t, &sample, &[], &c.calibration, &c.target_top_share).thresholds;
    }
    for (a, b) in TierCalibrator::enforce_bands(&targets, 40.0).iter().zip(t) {
        close(*a, b, 2.0);
    }
}

#[test]
fn a_kit_gets_its_own_line_only_with_a_sample_of_its_own() {
    let mut s = RankedService::default();
    let now = 400 * DAY;
    for n in 0..40 {
        let kits = s.profiles.entry(id(n)).or_default();
        kits.insert("SWORD".into(), kit(1500.0 + 10.0 * n as f64, 80.0, 6, 4, 0, now));
        if n < 5 {
            kits.insert("AXE".into(), kit(1500.0, 80.0, 6, 4, 0, now));
            kits.insert("BOW".into(), kit(2500.0, 80.0, 6, 4, 0, now));
        }
    }
    let r = s.run_daily_calibration(now);
    assert_eq!(r["SWORD"].source, CalibrationSource::Kit);
    assert_eq!(r["POOLED"].sample_size, 45, "official kits only");
    assert_eq!(r["OVERALL"].sample_size, 40);
    assert_eq!(
        (r["AXE"].source, r["BOW"].source),
        (CalibrationSource::Kept, CalibrationSource::Kept)
    );
    assert!(!s.thresholds.contains_key("AXE") && !s.thresholds.contains_key("BOW"));
    assert_eq!(s.thresholds_for("AXE"), s.thresholds["POOLED"]);
    assert_eq!(
        s.kit_rating(id(39), "SWORD").tier_state,
        6,
        "states follow the new lines"
    );
    assert_eq!(s.overall[&id(39)].state, 6);
}

#[test]
fn seats_go_to_the_best_and_ties_to_the_incumbent() {
    let seats = cfg().seats;
    let c: Vec<_> = (0..12)
        .map(|i| SeatCandidate {
            uuid: id(i),
            rating: 2000.0 + 10.0 * i as f64,
        })
        .collect();
    assert!(SeatTable::compute(&c, 19, &seats, None).ordered().is_empty());
    let t = SeatTable::compute(&c, 1000, &seats, None);
    assert_eq!(t.holder_of(Tier::Ht1), Some(id(11)));
    let count = |tier| t.ordered().iter().filter(|e| e.tier == tier).count();
    assert_eq!([Tier::Lt1, Tier::Ht2, Tier::Lt2].map(count), [1, 2, 8]);
    assert!(t.seat_of(id(0)).is_none());
    let small = SeatTable::compute(&c[..2], 40, &seats, None);
    assert_eq!(
        (small.ordered()[0].tier, small.ordered()[1].tier),
        (Tier::Ht1, Tier::Lt1)
    );
    let pair = |a: f64, b: f64| [(id(1), a), (id(2), b)].map(|(uuid, rating)| SeatCandidate { uuid, rating });
    let prev = SeatTable::compute(&pair(2000.0, 2100.0), 100, &seats, None);
    let tie = SeatTable::compute(&pair(2100.0, 2100.0), 100, &seats, Some(&prev));
    assert_eq!(tie.holder_of(Tier::Ht1), Some(id(2)));
}

#[test]
fn overall_is_the_capped_mean_of_active_official_kits() {
    let c = cfg();
    let now = 500 * DAY;
    let mut kits = HashMap::from([
        ("SWORD".to_owned(), kit(1900.0, 65.0, 30, 20, 4, now)),
        ("AXE".to_owned(), kit(1500.0, 140.0, 3, 2, 1, now)),
        ("VANILLA".to_owned(), kit(2500.0, 65.0, 100, 0, 6, now)),
        ("UHC".to_owned(), kit(1000.0, 300.0, 2, 1, -1, now)),
    ]);
    let mean = (50.0 * 1900.0 + 5.0 * 1500.0) / 55.0;
    let r = OverallRating::compute(&kits, &c, now);
    close(r.rating, mean, 1e-9);
    assert!(r.placed && r.verified && r.kits_counted == 2);
    kits.insert("POT".into(), kit(1200.0, 65.0, 40, 40, 0, now - 61 * DAY));
    close(OverallRating::compute(&kits, &c, now).rating, mean, 1e-9);
}

#[test]
fn matches_move_streaks_states_peaks_and_the_overall_rating() {
    let mut s = RankedService::default();
    let (a, b) = (id(1), id(2));
    for i in 1..=4 {
        // Another opponent each time: no pair limit.
        s.record_match(a, id(10 + i), "SWORD", 2, 0, i as i64 * DAY);
    }
    assert_eq!(s.kit_rating(a, "SWORD").tier_state, -1, "placement is not over");
    let out = s.record_match_with(a, b, "SWORD", [2, 1], 5 * DAY, false);
    assert!(!out.winner.view_before.placed() && out.winner.view.placed());
    let k = &out.winner.after;
    assert_eq!((k.streak, k.wins), (5, 5));
    assert!(k.tier_state >= 0 && k.peak_tier == out.winner.view.tier && k.peak_rating == k.rating);
    assert_eq!(out.loser.after.streak, -1);
    assert_eq!(s.overall[&a].state, k.tier_state);
    let out = s.record_match_with(b, a, "SWORD", [2, 0], 6 * DAY, false);
    assert_eq!((out.winner.after.streak, out.loser.after.streak), (1, -1));
    assert_eq!(out.loser.after.best_streak, 5);
    assert_eq!(out.loser.after.peak_rating, k.rating, "the peak stays");

    // A new kit starts half way to the mean of the others, and less uncertain than a new player.
    let prior = s.kit_rating(a, "AXE");
    close(
        prior.rating,
        1500.0 + 0.5 * (out.loser.after.rating - 1500.0),
        1e-9,
    );
    assert_eq!((prior.rd, prior.games()), (300.0, 0));
    assert_eq!(s.kit_rating(id(99), "AXE").rd, 350.0);
}

#[test]
fn frozen_matches_change_neither_side() {
    let mut s = RankedService::default();
    let (a, b) = (id(1), id(2));
    let out = s.record_match_with(a, b, "SWORD", [2, 0], DAY, true);
    assert_eq!(out.frozen, Some(Frozen::Abnormal));
    assert_eq!((out.winner.after.games(), out.loser.after.games()), (0, 0));
    assert!(s.profiles.is_empty());
    for i in 0..4 {
        assert_eq!(
            s.record_match_with(a, b, "SWORD", [2, 0], DAY + i, false).frozen,
            None
        );
    }
    // The abnormal match counted for the pair.
    let out = s.record_match_with(a, b, "SWORD", [2, 0], DAY + 9, false);
    assert_eq!(out.frozen, Some(Frozen::PairLimit));
    assert_eq!(s.kit_rating(a, "SWORD").wins, 4);

    let aa = cfg().anti_abuse;
    let odd = |fall, secs, rounds, hits| AntiAbuseTracker::is_abnormal_match(fall, secs, rounds, hits, &aa);
    assert!(odd(false, 20.0, 2, Some(0)), "nobody hit anybody");
    assert!(!odd(false, 46.0, 2, Some(0)));
    assert!(odd(false, 10.0, 2, Some(1)), "too fast for two rounds");
    assert!(!odd(false, 10.0, 2, Some(2)));
    assert!(odd(false, 10.0, 2, None) && !odd(false, 20.0, 2, None));
    assert!(odd(true, 0.5, 1, Some(0)) && !odd(true, 0.5, 1, Some(1)));
}

#[test]
fn the_queue_pairs_the_closest_ratings_of_one_kit() {
    let c = cfg();
    let ticket = |n, kit: &str, rating, joined| QueueTicket {
        player: id(n),
        kit: kit.into(),
        rating,
        rd: 65.0,
        joined_at_ms: joined,
    };
    let mut q = RankedQueue::default();
    q.enqueue(ticket(1, "SWORD", 1500.0, 0));
    q.enqueue(ticket(2, "SWORD", 1600.0, 0));
    q.enqueue(ticket(3, "AXE", 1500.0, 0));
    q.enqueue(ticket(4, "SWORD", 1520.0, 0));
    assert!(!q.enqueue(ticket(4, "AXE", 1520.0, 0)), "one ticket per player");
    let (a, b) = q.pop_match(1000, &c).unwrap();
    assert_eq!((a.player, b.player), (id(1), id(4)));
    assert!(q.pop_match(1000, &c).is_none());

    // The one who has waited longer decides how far apart two players may be.
    let mut q = RankedQueue::default();
    q.enqueue(ticket(1, "SWORD", 1500.0, 0));
    q.enqueue(ticket(2, "SWORD", 1800.0, 29_000));
    assert_eq!(q.tickets()[0].search_radius(30_000, &c), 275.0 + 32.5);
    assert!(q.pop_match(15_000, &c).is_none());
    assert!(q.pop_match(30_000, &c).is_some());

    // An immediate rematch waits while a third player is there.
    let mut q = RankedQueue::default();
    q.enqueue(ticket(1, "SWORD", 1500.0, 0));
    q.enqueue(ticket(2, "SWORD", 1500.0, 0));
    let again = |_: Uuid, _: Uuid| true;
    q.enqueue(ticket(3, "AXE", 1500.0, 0));
    assert!(q.pop_allowed(14_000, &c, |_, _| true, again).is_none());
    assert!(q.pop_allowed(15_000, &c, |_, _| true, again).is_some());
}

#[test]
fn boards_list_placed_active_players_by_rating_then_wins() {
    let mut s = RankedService::default();
    let now = 500 * DAY;
    for (n, rating, wins, last) in [
        (1, 1600.0, 5, now),
        (2, 1600.0, 9, now),
        (3, 1900.0, 4, now),
        (4, 2000.0, 9, now - 61 * DAY),
        (5, 1700.0, 9, now - 31 * DAY),
    ] {
        s.profiles
            .entry(id(n))
            .or_default()
            .insert("SWORD".into(), kit(rating, 80.0, wins, 0, 0, last));
    }
    let ids = |rows: Vec<LeaderRow>| rows.iter().map(|r| r.uuid).collect::<Vec<_>>();
    assert_eq!(ids(s.top_kit("SWORD", 10, now)), [id(5), id(2), id(1)]);
    assert_eq!(ids(s.top_overall(2, now)), [id(5), id(2)]);
    assert!(s.top_kit("AXE", 10, now).is_empty());
    let d = s.distribution(Some("SWORD"), now);
    assert_eq!((d.total, d.counts[&Tier::Lt4]), (2, 2), "active within 30 days");
    assert_eq!(s.distribution(None, now).total, 2);
}

#[test]
fn admin_changes_are_clamped_and_resets_forget() {
    let mut s = RankedService::default();
    let p = id(1);
    let k = s.admin_set(p, "dpot", 9999.0, Some(1.0), DAY);
    assert_eq!((k.rating, k.rd, k.tier_state), (4000.0, 65.0, -1));
    assert_eq!(s.kit_rating(p, "POT").rating, 4000.0);
    assert_eq!(
        s.admin_set(p, "SWORD", f64::NAN, Some(f64::NAN), DAY).rating,
        1500.0
    );
    s.admin_reset(p, Some("POT"), DAY);
    assert!(s.profiles[&p].contains_key("SWORD") && !s.profiles[&p].contains_key("POT"));
    s.admin_reset(p, None, DAY);
    assert!(!s.profiles.contains_key(&p));
}

#[test]
fn a_new_first_place_is_announced_once_per_cooldown() {
    let mut s = RankedService::default();
    let now = 500 * DAY;
    let put = |s: &mut RankedService, n: u128, rating: f64| {
        s.profiles
            .entry(id(n))
            .or_default()
            .insert("SWORD".into(), kit(rating, 70.0, 30, 0, 6, now));
    };
    for n in 1..=25 {
        put(&mut s, n, 1900.0 + n as f64);
    }
    let before = s.holders();
    s.refresh_seats(now);
    let new = s.new_holders(&before, now);
    assert_eq!(
        new,
        [("OVERALL".to_owned(), id(25)), ("SWORD".to_owned(), id(25))]
    );
    let before = s.holders();
    put(&mut s, 1, 2500.0);
    s.refresh_seats(now);
    assert!(s.new_holders(&before, now + 60_000).is_empty(), "too soon");
    assert_eq!(s.new_holders(&before, now + 300_000).len(), 2);
}

/// xorshift64*: enough for a simulation, the same on every run.
struct Rng(u64);

impl Rng {
    fn unit(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }

    fn gauss(&mut self) -> f64 {
        (-2.0 * (1.0 - self.unit()).ln()).sqrt() * (std::f64::consts::TAU * self.unit()).cos()
    }
}

struct Sim {
    skill: f64,
    improve: f64,
    per_day: f64,
    end: f64,
    kr: KitRating,
    changes: i32,
    yoyo: i32,
    last: (i32, i32),
}

impl Sim {
    fn new(rng: &mut Rng, shift: f64, day: f64, c: &RankedConfig) -> Self {
        Self {
            skill: shift + rng.gauss() * 350.0,
            improve: rng.unit() * 250.0,
            per_day: (1.8f64.ln() + 0.8 * rng.gauss()).exp().min(12.0),
            end: day - 70.0 * (1.0 - rng.unit()).ln(),
            kr: KitRating::initial(c),
            changes: 0,
            yoyo: 0,
            last: (-99, 0),
        }
    }

    fn theta(&self) -> f64 {
        self.skill + self.improve * (1.0 - (-f64::from(self.kr.games()) / 80.0).exp())
    }

    fn settle(&mut self, thresholds: &[f64; 6]) {
        if self.kr.games() < 5 {
            return;
        }
        let prev = self.kr.tier_state;
        let state = TierPolicy::resolve_state(prev, self.kr.rating, thresholds, 30.0);
        if prev >= 0 && state != prev {
            let dir = (state - prev).signum();
            self.changes += 1;
            self.yoyo += i32::from(self.last.1 == -dir && self.kr.games() - self.last.0 <= 5);
            self.last = (self.kr.games(), dir);
        }
        self.kr.tier_state = state;
    }
}

/// `RankedSimulation`: 150 players and 3 more a day for 150 days end up in the intended shares.
#[test]
fn a_season_settles_into_the_target_distribution() {
    const EPOCH: i64 = 1_700_000_000_000;
    let c = cfg();
    let mut rng = Rng(7);
    let mut players: Vec<Sim> = (0..150).map(|_| Sim::new(&mut rng, 0.0, 0.0, &c)).collect();
    let mut thresholds = c.default_thresholds;
    let mut seats: Option<SeatTable> = None;
    let mut dist: HashMap<Tier, usize> = HashMap::new();
    let (mut shown_total, mut judged, mut exact, mut near) = (0usize, 0, 0, 0);
    let (mut moved, mut vet, mut vet_games) = (0.0, 0.0, 0);
    for day in 0..150 {
        for _ in 0..3 {
            players.push(Sim::new(&mut rng, -50.0, f64::from(day), &c));
        }
        for round in 0..48 {
            let t = f64::from(day) + f64::from(round) / 48.0;
            let now = EPOCH + (t * DAY as f64) as i64;
            let mut queue: Vec<usize> = Vec::new();
            for (i, p) in players.iter().enumerate() {
                if p.end > t && rng.unit() < p.per_day / 48.0 {
                    queue.push(i);
                }
            }
            queue.sort_by(|&a, &b| players[a].kr.rating.total_cmp(&players[b].kr.rating));
            for pair in queue.chunks_exact(2) {
                let [a, b] = [pair[0], pair[1]];
                let p = 1.0 / (1.0 + 10f64.powf((players[b].theta() - players[a].theta()) / 400.0));
                let (mut lo, mut hi) = (0.0, 1.0);
                for _ in 0..40 {
                    let m = (lo + hi) / 2.0;
                    if m * m * (3.0 - 2.0 * m) < p {
                        lo = m
                    } else {
                        hi = m
                    }
                }
                let mut wins = [0, 0];
                while wins[0] < 2 && wins[1] < 2 {
                    wins[usize::from(rng.unit() >= lo)] += 1;
                }
                let margin = if wins.contains(&0) {
                    c.margin_two_zero
                } else {
                    c.margin_two_one
                };
                let old = [players[a].kr.clone(), players[b].kr.clone()];
                let rd = old
                    .each_ref()
                    .map(|k| Glicko2::current_rd(k.rd, k.volatility, k.elapsed_days(now), &c.glicko));
                for (side, i) in [a, b].into_iter().enumerate() {
                    let (me, other) = (&old[side], &old[1 - side]);
                    let won = wins[side] == 2;
                    let score = if won { 1.0 } else { 0.0 };
                    let next = Glicko2::update(
                        me.glicko(),
                        me.elapsed_days(now),
                        other.rating,
                        rd[1 - side],
                        score,
                        margin,
                        &c.glicko,
                    );
                    if side == 0 && me.games() >= 30 {
                        vet += (next.rating - me.rating).abs();
                        vet_games += 1;
                    }
                    players[i].kr = me.after_match(next, won, now);
                    players[i].settle(&thresholds);
                }
            }
        }
        let now = EPOCH + i64::from(day + 1) * DAY;
        let active = |p: &Sim| p.kr.games() >= 5 && now - p.kr.last_played_ms <= 30 * DAY;
        let sample: Vec<f64> = players
            .iter()
            .filter(|p| active(p) && p.kr.rd <= c.calibration.sample_max_rd)
            .map(|p| p.kr.rating)
            .collect();
        let next = TierCalibrator::calibrate(&thresholds, &sample, &[], &c.calibration, &c.target_top_share)
            .thresholds;
        if day >= 75 {
            moved += next
                .iter()
                .zip(thresholds)
                .map(|(a, b)| (a - b).abs())
                .sum::<f64>()
                / 6.0
                / 75.0;
        }
        thresholds = next;
        players.iter_mut().for_each(|p| p.settle(&thresholds));
        if day < 120 {
            continue;
        }
        let present: Vec<usize> = (0..players.len()).filter(|&i| active(&players[i])).collect();
        let candidates: Vec<_> = present
            .iter()
            .filter(|&&i| {
                let k = &players[i].kr;
                TierPolicy::kit_input(k, &c).verified
                    && now - k.last_played_ms <= 14 * DAY
                    && k.tier_state == Tier::MAX_ABSOLUTE_INDEX
            })
            .map(|&i| SeatCandidate {
                uuid: id(i as u128),
                rating: players[i].kr.rating,
            })
            .collect();
        let table = SeatTable::compute(&candidates, present.len(), &c.seats, seats.as_ref());
        let mut skills: Vec<f64> = present.iter().map(|&i| players[i].theta()).collect();
        skills.sort_by(f64::total_cmp);
        for &i in &present {
            let p = &players[i];
            let seat = table.seat_of(id(i as u128));
            let v = TierPolicy::view(
                &TierPolicy::kit_input(&p.kr, &c),
                &thresholds,
                30.0,
                60,
                seat,
                now,
            );
            *dist.entry(v.tier).or_default() += 1;
            shown_total += 1;
            if p.kr.games() >= 30 {
                let below = skills.partition_point(|s| *s < p.theta());
                let top = 1.0 - below as f64 / skills.len() as f64;
                let truth = c.target_top_share.iter().filter(|s| top <= **s).count() as i32;
                let off = (v.tier.index().min(6) - truth).abs();
                judged += 1;
                exact += i32::from(off == 0);
                near += i32::from(off <= 1);
            }
        }
        seats = Some(table);
    }
    let share = |t: Tier| 100.0 * dist.get(&t).copied().unwrap_or(0) as f64 / shown_total as f64;
    for (tier, target, tolerance) in [
        (Tier::Lt5, 26.0, 5.0),
        (Tier::Ht5, 39.0, 6.0),
        (Tier::Lt4, 21.0, 5.0),
        (Tier::Ht4, 9.6, 4.0),
        (Tier::Lt3, 2.3, 2.5),
        (Tier::Ht3, 1.0, 1.5),
    ] {
        close(share(tier), target, tolerance);
    }
    let top: f64 = [Tier::Lt2, Tier::Ht2, Tier::Lt1, Tier::Ht1]
        .map(share)
        .iter()
        .sum();
    assert!(top > 0.3 && top < 2.5, "{top}");
    assert!(share(Tier::Ht1) > 0.0 && share(Tier::Ht1) < 0.6);
    let part = |n: i32| 100.0 * f64::from(n) / f64::from(judged);
    assert!(
        part(near) > 95.0 && part(exact) > 65.0,
        "{} {}",
        part(near),
        part(exact)
    );
    let veterans = || players.iter().filter(|p| p.kr.games() >= 60);
    let games: i32 = veterans().map(|p| p.kr.games()).sum();
    let yoyo: i32 = veterans().map(|p| p.yoyo).sum();
    assert!(100.0 * f64::from(yoyo) / f64::from(games) < 1.0);
    assert!(moved < 6.0, "{moved}");
    let vet = vet / f64::from(vet_games);
    assert!(vet > 7.0 && vet < 16.0, "{vet}");
}
