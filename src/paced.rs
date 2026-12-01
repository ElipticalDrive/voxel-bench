//! The caller's side of the frame cap and the requested speed ([`mr_core::requested`]):
//! `--cap=FPS` and `--want=FPS` read from the command line, `time` paced and judged, and the
//! caps the window cycles through; `time --record` and `--judge` against the record of speed
//! ([`mr_core::speed`]).
use std::time::Instant;

use mr_core::compile::BuildCost;
use mr_core::requested::{Circumstance, Judgement, Pacer, Wall};
use mr_core::speed::{self, Entry, Record, Under, What};

/// The caps the window's key cycles through (`None`: no cap), the one given added.
pub fn caps(given: Option<f64>) -> Vec<Option<f64>> {
    let mut fps: Vec<f64> = [30.0, 60.0, 120.0].into_iter().chain(given).collect();
    fps.sort_by(f64::total_cmp);
    fps.dedup();
    [None].into_iter().chain(fps.into_iter().map(Some)).collect()
}

/// `--NAME=FPS`, if given.
fn rate(name: &str) -> Result<Option<f64>, String> {
    let prefix = format!("--{name}=");
    std::env::args()
        .find_map(|a| a.strip_prefix(&prefix).map(str::to_string))
        .map(|r| r.parse().map_err(|_| format!("bad `--{name}={r}`")))
        .transpose()
}

/// The cap (`--cap=FPS`) and the rate requested (`--want=FPS`) given.
pub fn rates() -> Result<(Option<f64>, Option<f64>), String> {
    Ok((rate("cap")?, rate("want")?))
}

/// A frame's size as a circumstance names it: `WxH`, or the graph's own.
fn said(size: Option<[u32; 2]>) -> String {
    size.map_or("the graph's own size".into(), |[w, h]| format!("{w}x{h}"))
}

/// Times `frame` of `graph` at `size` after three unmeasured calls: the median and best frame
/// time, and with `--want` the judgements against it. `--want` without `--cap` caps at the rate
/// wanted. Gives each frame's time (seconds) and the circumstance's name.
pub fn time(graph: &str, size: Option<[u32; 2]>, frames: usize, frame: impl FnMut() -> Result<(), String>) -> Result<(Vec<f64>, String), String> {
    let (cap, want) = rates()?;
    let circumstance = Circumstance { graph: graph.into(), size: said(size), name: "the view in the text".into() };
    let mut pacer = Pacer::new(cap.or(want), want, circumstance.clone())?;
    let times = speed::timed(&mut pacer, &mut Wall::new(), 3, frames.max(1), frame)?;
    let mut ms: Vec<f64> = times.iter().map(|t| t * 1e3).collect();
    ms.sort_by(f64::total_cmp);
    let capped = pacer.cap().map(|c| format!(", capped at {c} fps")).unwrap_or_default();
    println!("{graph}: median {:.3} ms, best {:.3} ms over {} frames{capped}", ms[ms.len() / 2], ms[0], ms.len());
    for j in pacer.judge() {
        println!("  {j}");
    }
    Ok((times, circumstance.name))
}

/// Whether `--record` (judge, then record what is not slower) or `--judge` (judge only) was
/// given: `Some(record)`.
pub fn judging() -> Option<bool> {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--record") {
        Some(true)
    } else if args.iter().any(|a| a == "--judge") {
        Some(false)
    } else {
        None
    }
}

/// The commit this program was run at (`git rev-parse`), `+changes` when the tree differs
/// from it; `unknown` where git cannot say.
fn commit() -> String {
    let git = |args: &[&str]| std::process::Command::new("git").args(args).output().ok().filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());
    match git(&["rev-parse", "--short=12", "HEAD"]) {
        Some(c) if git(&["status", "--porcelain", "--untracked-files=no"]).is_some_and(|s| !s.is_empty()) => format!("{c}+changes"),
        Some(c) => c,
        None => "unknown".into(),
    }
}

/// What a `time` run measured, for its entries.
pub struct Measured<'a> {
    pub path: &'a str,
    pub text: &'a str,
    pub knobs: Vec<String>,
    pub size: Option<[u32; 2]>,
    pub devices: Vec<String>,
    pub placement: Vec<(String, Vec<String>)>,
    pub circumstance: String,
    pub options: String,
    pub times: Vec<f64>,
    pub builds: &'a [BuildCost],
}

/// The entries of a run: its frame times, and each build's time and size.
pub fn entries(m: &Measured) -> Vec<Entry> {
    let mut knobs = m.knobs.clone();
    knobs.sort();
    let what = What {
        graph: speed::identity(m.text),
        name: m.path.into(),
        knobs: knobs.join(" "),
        sizes: said(m.size),
        devices: m.devices.join(", "),
        placement: m.placement.iter().map(|(n, e)| format!("{n}: {}", e.join(" + "))).collect::<Vec<_>>().join("; "),
        circumstance: m.circumstance.clone(),
        build: String::new(),
    };
    let under = Under { machine: speed::machine(), commit: commit(), options: m.options.clone() };
    speed::entries(&what, &under, &m.times, m.builds)
}

/// Judges `entries` against the record ([`speed::path`]) and prints each judgement; with
/// `record`, appends those not slower.
pub fn judge(entries: Vec<Entry>, record: bool) -> Result<(), String> {
    let path = speed::path();
    let mut r = Record::load(&path)?;
    let least = speed::least_samples()?;
    let judged: Vec<_> = entries.into_iter().map(|e| r.judge(e, least)).collect();
    for j in &judged {
        println!("  {j}");
    }
    if record {
        let n = r.take(&judged);
        r.save(&path)?;
        println!("  {n} of {} measures recorded in {}", judged.len(), path.display());
    }
    Ok(())
}

/// One renderer's pacing in a window: frames asked for when the cap allows, judged against
/// the rate wanted over the last stretch of a few seconds, the window's flight one
/// circumstance.
pub struct Live {
    pacer: Pacer,
    origin: Instant,
    taken: Instant,
    judged: Option<Judgement>,
}

impl Live {
    /// Seconds a judgement shown covers.
    const STRETCH: f64 = 2.0;

    /// Pacing renderer `graph` at `size` under `cap`, judged against `want` (else the cap).
    pub fn new(graph: &str, size: Option<[u32; 2]>, cap: Option<f64>, want: Option<f64>) -> Result<Live, String> {
        let circumstance = Circumstance { graph: graph.into(), size: said(size), name: "flown".into() };
        let now = Instant::now();
        Ok(Live { pacer: Pacer::new(cap, want.or(cap), circumstance)?, origin: now, taken: now, judged: None })
    }

    fn now(&self) -> f64 {
        self.origin.elapsed().as_secs_f64()
    }

    /// Frames from the next on are of `size`: another circumstance, judged apart.
    pub fn resized(&mut self, size: Option<[u32; 2]>) {
        let mut c = self.pacer.circumstance().clone();
        c.size = said(size);
        self.pacer.under(c);
    }

    /// Whether the next frame may be asked for now.
    pub fn due(&self) -> bool {
        self.pacer.due().is_some_and(|t| t <= self.now())
    }

    /// A frame asked for now.
    pub fn asked(&mut self) {
        self.pacer.requested(self.now());
    }

    /// The frame asked for given (or failed) now.
    pub fn given(&mut self) {
        self.pacer.finished(self.now());
    }

    /// Starts over under `cap`, judged against `want` (else the cap); a frame under way is
    /// not recorded.
    pub fn set(&mut self, cap: Option<f64>, want: Option<f64>) {
        self.pacer.set(cap, want.or(cap)).expect("rates accepted before");
        self.judged = None;
    }

    /// Starts over under the same cap.
    pub fn restart(&mut self) {
        let (cap, want) = (self.pacer.cap(), self.pacer.want());
        self.pacer.set(cap, want).expect("rates accepted before");
    }

    /// The cap and the last stretch's judgement, for a title (judged anew once a stretch is
    /// over).
    pub fn said(&mut self) -> String {
        if self.taken.elapsed().as_secs_f64() >= Self::STRETCH {
            self.taken = Instant::now();
            self.judged = self.pacer.take().pop().or(self.judged.take());
        }
        let cap = self.pacer.cap().map_or("no cap".into(), |c| format!("cap {c} fps"));
        match &self.judged {
            Some(j) => format!(" | {cap} | {}", j.short()),
            None => format!(" | {cap}"),
        }
    }
}
