//! The caller's side of the frame cap and the requested speed ([`mr_core::requested`]):
//! `--cap=FPS` and `--want=FPS` read from the command line and `time` paced and judged
//! (a window's pacing: [`mr_parts::paced`]); `time --record` and `--judge` against the record of speed
//! ([`mr_core::speed`]).
use mr_core::compile::BuildCost;
use mr_core::requested::{Circumstance, Pacer, Wall};
use mr_core::speed::{self, Entry, Record, Under, What};
use mr_parts::paced::said;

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

/// The seconds a window's judgement covers (`--stretch=SECONDS`), positive, if given.
pub fn stretch() -> Result<Option<f64>, String> {
    match rate("stretch")? {
        Some(s) if s.is_nan() || s < 0.0 => Err(format!("bad `--stretch={s}`")),
        s => Ok(s),
    }
}

/// Times `frame` of `renderer` at `size` after three unmeasured calls: the median and best frame
/// time, and with `--want` the judgements against it. `--want` without `--cap` caps at the rate
/// wanted. Gives each frame's time (seconds) and the circumstance's name.
pub fn time(renderer: &str, size: Option<[u32; 2]>, frames: usize, frame: impl FnMut() -> Result<(), String>) -> Result<(Vec<f64>, String), String> {
    let (cap, want) = rates()?;
    let circumstance = Circumstance { renderer: renderer.into(), size: said(size), name: "the view the program states".into() };
    let mut pacer = Pacer::new(cap.or(want), want, circumstance.clone())?;
    let times = speed::timed(&mut pacer, &mut Wall::new(), 3, frames.max(1), frame)?;
    let mut ms: Vec<f64> = times.iter().map(|t| t * 1e3).collect();
    ms.sort_by(f64::total_cmp);
    let capped = pacer.cap().map(|c| format!(", capped at {c} fps")).unwrap_or_default();
    println!("{renderer}: median {:.3} ms, best {:.3} ms over {} frames{capped}", ms[ms.len() / 2], ms[0], ms.len());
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
    pub structure: &'a mr_core::BuiltStructure,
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
pub fn entries(m: &Measured) -> Result<Vec<Entry>, String> {
    let mut knobs = m.knobs.clone();
    knobs.sort();
    let what = What {
        program: speed::identity(&mr_core::structure::written(m.structure, "", |_| None)?),
        name: m.path.into(),
        knobs: knobs.join(" "),
        sizes: said(m.size),
        devices: m.devices.join(", "),
        placement: m.placement.iter().map(|(n, e)| format!("{n}: {}", e.join(" + "))).collect::<Vec<_>>().join("; "),
        circumstance: m.circumstance.clone(),
        build: String::new(),
    };
    let under = Under { machine: speed::machine(), commit: commit(), options: m.options.clone() };
    Ok(speed::entries(&what, &under, &m.times, m.builds))
}

/// Judges `entries` against the record ([`speed::path`]) and prints each judgement; with
/// `record`, appends those not slower.
pub fn judge(entries: Vec<Entry>, record: bool) -> Result<(), String> {
    let path = speed::path();
    let mut r = Record::load(&path)?;
    let least = speed::least_runs()?;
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
