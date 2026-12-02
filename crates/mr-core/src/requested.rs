//! The frame cap and the judgements of a run against a requested speed.
//!
//! A frame is requested when the previous one has finished; under a frame cap, when the
//! previous one has finished and the next cap period begins. Cap periods are a fixed grid in
//! time from the cap's origin (period `k` begins at `origin + k / fps`, so nothing drifts): a
//! frame finished late waits for the next period's start, and no two frames are requested in
//! one period.
//!
//! What is requested ("60 fps") is set at run time and means one frame exactly every period:
//! the ideal sequence of frame ends is one per period, each frame ending within the period it
//! was requested in. A run is judged against it by numbers with no threshold built in:
//! speed (the share of periods that got a frame end), timing (how late each frame ended after
//! its period's end, zero when in time: median and worst) and consistency (the spread of the
//! intervals between frame ends). A judgement names the circumstance it was measured under;
//! several circumstances are judged apart ([`Pacer::under`]), never merged into one number.
//!
//! Times are seconds on the caller's clock ([`Clock`]): the wall ([`Wall`]) or a planted one.
use std::fmt;
use std::thread::sleep;
use std::time::{Duration, Instant};

/// A grid of periods, `fps` per second, from `origin` (seconds).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    /// Periods per second.
    pub fps: f64,
    /// The start of period 0, in seconds on the clock.
    pub origin: f64,
}

impl Grid {
    /// `fps` periods per second from `origin`; refused unless `fps` is finite and above zero.
    pub fn new(fps: f64, origin: f64) -> Result<Grid, String> {
        if fps.is_finite() && fps > 0.0 {
            Ok(Grid { fps, origin })
        } else {
            Err(format!("a rate of {fps} frames per second cannot be requested"))
        }
    }

    /// When period `k` begins.
    pub fn start(&self, k: u64) -> f64 {
        self.origin + k as f64 / self.fps
    }

    /// The period time `t` falls in (`start(k) <= t < start(k + 1)`; before the origin: 0).
    pub fn period_of(&self, t: f64) -> u64 {
        let k = ((t - self.origin) * self.fps).floor().max(0.0) as u64;
        if self.start(k + 1) <= t {
            k + 1
        } else if k > 0 && self.start(k) > t {
            k - 1
        } else {
            k
        }
    }

    /// The first period beginning at or after `t`.
    pub fn next_at(&self, t: f64) -> u64 {
        let k = self.period_of(t);
        if self.start(k) < t { k + 1 } else { k }
    }
}

/// The record of a run: when each frame was requested and finished and under which
/// circumstance, the cap pacing the requests and the rate requested, if any.
#[derive(Clone, Debug)]
pub struct Pacer {
    /// The cap's rate; its grid begins at the first request after it was set.
    cap: Option<f64>,
    cap_grid: Option<Grid>,
    /// The rate requested; its grid begins at the first request after it was set.
    want: Option<f64>,
    want_grid: Option<Grid>,
    /// The cap period of the last request.
    last_period: Option<u64>,
    last_finish: Option<f64>,
    pending: Option<(f64, usize)>,
    /// Every circumstance met, in order; frames are requested under the last one named.
    circumstances: Vec<Circumstance>,
    current: usize,
    /// Per frame since the record was last taken: requested, finished, circumstance.
    frames: Vec<(f64, f64, usize)>,
}

impl Pacer {
    /// A pacer under cap `cap` judging against `want` (frames per second each), its frames
    /// under `circumstance` until another is named; refused for a rate that cannot be
    /// requested.
    pub fn new(cap: Option<f64>, want: Option<f64>, circumstance: Circumstance) -> Result<Pacer, String> {
        for r in cap.iter().chain(&want) {
            Grid::new(*r, 0.0)?;
        }
        Ok(Pacer {
            cap,
            cap_grid: None,
            want,
            want_grid: None,
            last_period: None,
            last_finish: None,
            pending: None,
            circumstances: vec![circumstance],
            current: 0,
            frames: vec![],
        })
    }

    /// The cap's rate.
    pub fn cap(&self) -> Option<f64> {
        self.cap
    }

    /// The rate judged against.
    pub fn want(&self) -> Option<f64> {
        self.want
    }

    /// The circumstance frames are requested under now.
    pub fn circumstance(&self) -> &Circumstance {
        &self.circumstances[self.current]
    }

    /// Frames from the next request on are under `circumstance` (the cap's grid goes on).
    pub fn under(&mut self, circumstance: Circumstance) {
        self.current = match self.circumstances.iter().position(|c| *c == circumstance) {
            Some(i) => i,
            None => {
                self.circumstances.push(circumstance);
                self.circumstances.len() - 1
            }
        };
    }

    /// Starts over under cap `cap` and against `want`, under the circumstance named last:
    /// grids begin at the next request, the record is emptied, a frame still under way is not
    /// recorded.
    pub fn set(&mut self, cap: Option<f64>, want: Option<f64>) -> Result<(), String> {
        *self = Pacer::new(cap, want, self.circumstance().clone())?;
        Ok(())
    }

    /// When the next frame may be requested: `None` while one is under way; at once (`0`)
    /// before the first; else when the last finished, under a cap the start of the first cap
    /// period beginning then that follows the last request's period.
    pub fn due(&self) -> Option<f64> {
        if self.pending.is_some() {
            return None;
        }
        let Some(finished) = self.last_finish else {
            return Some(0.0);
        };
        Some(match (&self.cap_grid, self.last_period) {
            (Some(g), Some(last)) => g.start(g.next_at(finished).max(last + 1)),
            _ => finished,
        })
    }

    /// A frame requested at `t`.
    pub fn requested(&mut self, t: f64) {
        if let Some(fps) = self.cap {
            let g = *self.cap_grid.get_or_insert(Grid { fps, origin: t });
            self.last_period = Some(g.period_of(t));
        }
        if let Some(fps) = self.want {
            self.want_grid.get_or_insert(Grid { fps, origin: t });
        }
        self.pending = Some((t, self.current));
    }

    /// The frame under way finished at `t` (nothing when none is).
    pub fn finished(&mut self, t: f64) {
        if let Some((r, c)) = self.pending.take() {
            self.frames.push((r, t, c));
            self.last_finish = Some(t);
        }
    }

    /// The frames recorded: requested, finished, and the index of their circumstance.
    pub fn frames(&self) -> &[(f64, f64, usize)] {
        &self.frames
    }

    /// The record judged and emptied (the grids go on), as [`Pacer::judge`].
    pub fn take(&mut self) -> Vec<Judgement> {
        let judged = self.judge();
        self.frames.clear();
        judged
    }

    /// The record judged against the rate requested, per circumstance in the order first met,
    /// each over only the stretches of the run spent under it; empty without a rate requested.
    pub fn judge(&self) -> Vec<Judgement> {
        let Some(g) = self.want_grid else {
            return vec![];
        };
        (0..self.circumstances.len())
            .filter_map(|c| judge(&g, &self.frames, c, &self.circumstances[c]))
            .collect()
    }
}

/// The frames of circumstance `c` judged against `g`, over each stretch of consecutive frames
/// under it; `None` without one.
fn judge(g: &Grid, frames: &[(f64, f64, usize)], c: usize, circumstance: &Circumstance) -> Option<Judgement> {
    let (mut periods, mut served, mut late, mut intervals) = (0, 0, vec![], vec![]);
    for stretch in frames.chunk_by(|a, b| a.2 == b.2).filter(|s| s[0].2 == c) {
        let (first, last) = (stretch[0], stretch[stretch.len() - 1]);
        periods += g.period_of(last.1) - g.period_of(first.0) + 1;
        let mut ends: Vec<u64> = stretch.iter().map(|f| g.period_of(f.1)).collect();
        ends.dedup();
        served += ends.len() as u64;
        late.extend(stretch.iter().map(|&(r, f, _)| (f - g.start(g.period_of(r) + 1)).max(0.0)));
        intervals.extend(stretch.windows(2).map(|w| w[1].1 - w[0].1));
    }
    late.sort_by(f64::total_cmp);
    intervals.sort_by(f64::total_cmp);
    let n = intervals.len().max(1) as f64;
    let mean = intervals.iter().sum::<f64>() / n;
    let spread = (intervals.iter().map(|i| (i - mean).powi(2)).sum::<f64>() / n).sqrt();
    Some(Judgement {
        circumstance: circumstance.clone(),
        want: g.fps,
        frames: late.len(),
        periods,
        served,
        late_median: median(&late),
        late_worst: *late.last()?,
        interval_median: median(&intervals),
        interval_spread: spread,
        interval_range: intervals.last().zip(intervals.first()).map_or(0.0, |(a, b)| a - b),
    })
}

/// The middle of sorted `v` (the mean of the two middle ones when even; 0 when empty).
fn median(v: &[f64]) -> f64 {
    match v.len() {
        0 => 0.0,
        n if n % 2 == 1 => v[n / 2],
        n => (v[n / 2 - 1] + v[n / 2]) / 2.0,
    }
}

/// What a run was measured under: the graph, the frame's size as the caller says it (a size
/// is only an input to the renderer), and the circumstance's name given by the caller (a
/// view, or a path through views).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Circumstance {
    /// The graph's name.
    pub graph: String,
    /// The frame size as the caller wrote it.
    pub size: String,
    /// The caller's name for the circumstance.
    pub name: String,
}

impl fmt::Display for Circumstance {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{} at {}, {}", self.graph, self.size, self.name)
    }
}

/// A run judged against a requested rate under one circumstance. Times in seconds.
#[derive(Clone, Debug, PartialEq)]
pub struct Judgement {
    /// What it was measured under.
    pub circumstance: Circumstance,
    /// The rate requested, frames per second.
    pub want: f64,
    /// The frames the run produced.
    pub frames: usize,
    /// The requested periods spent under the circumstance: per stretch of its frames, from the
    /// first request's period to the last end's.
    pub periods: u64,
    /// Of those, the periods some frame ended in.
    pub served: u64,
    /// How late frames ended after the end of the period they were requested in (0 when in
    /// time).
    pub late_median: f64,
    /// The largest lateness of a frame end, seconds.
    pub late_worst: f64,
    /// The intervals between successive frame ends: median, standard deviation, max - min.
    pub interval_median: f64,
    /// The standard deviation of the intervals, seconds.
    pub interval_spread: f64,
    /// The largest interval minus the smallest, seconds.
    pub interval_range: f64,
}

impl Judgement {
    /// The share of periods that got a frame.
    pub fn speed(&self) -> f64 {
        self.served as f64 / self.periods as f64
    }

    /// The judgement in a few words, for a window's title.
    pub fn short(&self) -> String {
        format!(
            "{} fps wanted: speed {:.0} %, late median {:.1} ms worst {:.1} ms, interval spread {:.1} ms",
            self.want,
            100.0 * self.speed(),
            self.late_median * 1e3,
            self.late_worst * 1e3,
            self.interval_spread * 1e3
        )
    }
}

impl fmt::Display for Judgement {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let ms = |s: f64| s * 1e3;
        write!(
            f,
            "{} against {} fps: speed {:.1} % ({} of {} periods got a frame); timing: late by median {:.3} ms, worst {:.3} ms; \
             consistency: intervals median {:.3} ms, spread {:.3} ms (sd), range {:.3} ms; {} frames",
            self.circumstance,
            self.want,
            100.0 * self.speed(),
            self.served,
            self.periods,
            ms(self.late_median),
            ms(self.late_worst),
            ms(self.interval_median),
            ms(self.interval_spread),
            ms(self.interval_range),
            self.frames
        )
    }
}

/// A clock in seconds a run is paced by.
pub trait Clock {
    /// The time now, seconds on this clock.
    fn now(&mut self) -> f64;
    /// Returns at `t` or later.
    fn wait_until(&mut self, t: f64);
}

/// The wall clock, from when it was made.
pub struct Wall(Instant);

impl Wall {
    /// A wall clock starting now.
    pub fn new() -> Wall {
        Wall(Instant::now())
    }
}

impl Default for Wall {
    fn default() -> Wall {
        Wall::new()
    }
}

impl Clock for Wall {
    fn now(&mut self) -> f64 {
        self.0.elapsed().as_secs_f64()
    }

    fn wait_until(&mut self, t: f64) {
        let left = t - self.now();
        if left > 0.0 {
            sleep(Duration::from_secs_f64(left));
        }
    }
}

/// Runs `frames` frames paced by `pacer` on `clock`: each requested when due, `frame` given the
/// clock (a planted one advances it), its end recorded.
pub fn paced<C: Clock>(
    pacer: &mut Pacer,
    clock: &mut C,
    frames: usize,
    mut frame: impl FnMut(&mut C) -> Result<(), String>,
) -> Result<(), String> {
    for _ in 0..frames {
        let due = pacer.due().expect("no frame under way");
        clock.wait_until(due);
        pacer.requested(clock.now());
        frame(clock)?;
        pacer.finished(clock.now());
    }
    Ok(())
}
