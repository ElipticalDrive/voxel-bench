//! The frame cap and the judgements against a requested speed, on a planted clock: frame
//! durations are planted, nothing depends on the machine's speed. A renderer always in time
//! judges perfect; one taking 1.5 periods every frame gets every second period and says so; a
//! jittering one keeps speed but loses consistency; the cap never requests a frame before its
//! period begins and never two in one period; two circumstances are reported apart.
use mr_core::requested::{Circumstance, Clock, Grid, Judgement, Pacer, paced};

/// A clock that moves only when told: waiting jumps to the time waited for.
#[derive(Default)]
struct Planted(f64);

impl Clock for Planted {
    fn now(&mut self) -> f64 {
        self.0
    }

    fn wait_until(&mut self, t: f64) {
        self.0 = self.0.max(t);
    }
}

const FPS: f64 = 60.0;
const P: f64 = 1.0 / FPS;

fn here(name: &str) -> Circumstance {
    Circumstance { graph: "planted.graph".into(), size: "64x48".into(), name: name.into() }
}

/// `durations` (in periods) run under `cap` against 60 fps, starting at `start` seconds.
fn run(cap: Option<f64>, start: f64, durations: &[f64]) -> (Pacer, Judgement) {
    let mut pacer = Pacer::new(cap, Some(FPS), here("still")).unwrap();
    let mut clock = Planted(start);
    let mut i = 0;
    paced(&mut pacer, &mut clock, durations.len(), |c| {
        c.0 += durations[i] * P;
        i += 1;
        Ok(())
    })
    .unwrap();
    let judged = pacer.judge().pop().unwrap();
    (pacer, judged)
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn always_in_time_judges_perfect() {
    let (_, j) = run(Some(FPS), 0.25, &[0.4; 60]);
    eprintln!("{j}");
    assert_eq!((j.served, j.periods, j.frames), (60, 60, 60));
    assert!(near(j.speed(), 1.0));
    assert!(near(j.late_worst, 0.0) && near(j.late_median, 0.0));
    assert!(near(j.interval_median, P), "{}", j.interval_median);
    assert!(j.interval_spread < 1e-9 && j.interval_range < 1e-9);
}

#[test]
fn one_and_a_half_periods_gets_every_second_period() {
    let (pacer, j) = run(Some(FPS), 0.0, &[1.5; 30]);
    eprintln!("{j}");
    assert_eq!((j.served, j.periods), (30, 60));
    assert!(near(j.speed(), 0.5));
    assert!(near(j.late_median, 0.5 * P) && near(j.late_worst, 0.5 * P));
    // Late frames wait for the next period: every request two periods after the last.
    for w in pacer.frames().windows(2) {
        assert!(near(w[1].0 - w[0].0, 2.0 * P));
    }
    assert!(near(j.interval_median, 2.0 * P) && j.interval_spread < 1e-9);
    let said = j.to_string();
    assert!(said.contains("speed 50.0 % (30 of 60 periods"), "{said}");
}

#[test]
fn jitter_keeps_speed_loses_consistency() {
    let durations: Vec<f64> = (0..60).map(|i| if i % 3 == 0 { 0.9 } else { 0.2 }).collect();
    let (_, steady) = run(Some(FPS), 0.0, &[0.5; 60]);
    let (_, j) = run(Some(FPS), 0.0, &durations);
    eprintln!("{j}");
    assert!(near(j.speed(), 1.0) && near(j.late_worst, 0.0));
    assert!(j.interval_spread > steady.interval_spread + 0.1 * P, "{} {}", j.interval_spread, steady.interval_spread);
    assert!(near(j.interval_range, 1.4 * P), "{}", j.interval_range);
}

#[test]
fn uncapped_requests_at_once_and_is_judged_alike() {
    let (pacer, j) = run(None, 0.0, &[1.5; 20]);
    for w in pacer.frames().windows(2) {
        assert_eq!(w[1].0, w[0].1, "requested as the last finished");
    }
    // Ends at 1.5, 3, 4.5, ... periods: two of every three periods get one.
    assert!((j.speed() - 2.0 / 3.0).abs() < 0.05, "{}", j.speed());
}

#[test]
fn the_cap_never_requests_early_nor_twice_in_a_period() {
    // Durations of every kind: far below, just below, at, just above and several periods.
    let durations: Vec<f64> = (0..400).map(|i| [0.0, 0.01, 0.999, 1.0, 1.001, 2.5, 0.3, 3.0][i % 8] * (1.0 + (i % 5) as f64 * 0.1)).collect();
    for start in [0.0, 0.123, 7.0] {
        let (pacer, _) = run(Some(FPS), start, &durations);
        let grid = Grid::new(FPS, pacer.frames()[0].0).unwrap();
        let mut last = None;
        for (i, &(r, _, _)) in pacer.frames().iter().enumerate() {
            let k = grid.period_of(r);
            assert!(near(r, grid.start(k)), "frame {i} requested at {r}, not where its period begins");
            assert!(last.is_none_or(|l| k > l), "frame {i}: a second request in period {k}");
            if i > 0 {
                let prev = pacer.frames()[i - 1].1;
                assert!(r >= prev, "frame {i} requested before the last finished");
                // The first period beginning once the last finished, after the last request's.
                assert!(grid.start(k - 1) < prev || last == Some(k - 1), "frame {i} waited a period too long");
            }
            last = Some(k);
        }
    }
}

#[test]
fn grid_does_not_drift() {
    let g = Grid::new(FPS, 0.0).unwrap();
    let k = 6_000_000;
    assert_eq!(g.period_of(g.start(k)), k);
    assert_eq!(g.next_at(g.start(k)), k);
    assert_eq!(g.next_at(g.start(k) + 1e-6), k + 1);
}

#[test]
fn two_circumstances_are_reported_apart() {
    // A path through two views, in stretches of ten frames: in time in the first, 1.5
    // periods in the second; one cap grid throughout.
    let mut pacer = Pacer::new(Some(FPS), Some(FPS), here("first view")).unwrap();
    let mut clock = Planted::default();
    for i in 0..40 {
        let (name, d) = if (i / 10) % 2 == 0 { ("first view", 0.3) } else { ("second view", 1.5) };
        pacer.under(here(name));
        paced(&mut pacer, &mut clock, 1, |c| {
            c.0 += d * P;
            Ok(())
        })
        .unwrap();
    }
    let all = pacer.take();
    for j in &all {
        eprintln!("{j}");
    }
    assert_eq!(all.len(), 2);
    assert_eq!((all[0].circumstance.name.as_str(), all[1].circumstance.name.as_str()), ("first view", "second view"));
    assert_eq!((all[0].frames, all[1].frames), (20, 20));
    assert_eq!((all[0].served, all[0].periods), (20, 20), "the second view's periods not counted in the first's");
    assert_eq!((all[1].served, all[1].periods), (20, 40));
    assert!(near(all[0].late_worst, 0.0) && near(all[1].late_worst, 0.5 * P));
    assert!(near(all[0].interval_range, 0.0) && near(all[1].interval_range, 0.0), "intervals only within a stretch");
    assert!(all[0].to_string().starts_with("planted.graph at 64x48, first view against 60 fps"));
    assert!(pacer.judge().is_empty(), "taken: the record is empty");
}

#[test]
fn rates_that_cannot_be_requested_are_refused() {
    assert!(Pacer::new(Some(0.0), None, here("x")).is_err());
    assert!(Pacer::new(None, Some(f64::NAN), here("x")).is_err());
    assert!(Pacer::new(None, Some(-1.0), here("x")).is_err());
    let mut p = Pacer::new(None, None, here("unjudged")).unwrap();
    p.requested(0.0);
    p.finished(0.01);
    assert!(p.judge().is_empty(), "no rate requested: nothing judged");
}
