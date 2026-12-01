//! Fuzzing the node checks: the checks of [`crate::check`], the same code for every component,
//! fed by the generators with seeds beyond the fixed ones ([`Sampling::default`]), every declared
//! mode and region at every placement, round after round; each score judged by the guard
//! ([`crate::guard`]) against the score recorded for its key. A score worse than recorded is a
//! finding: said, and appended to the findings file with what replays it (the component, the
//! seed, the frames, the key) and the two scores. A finding stays there until removed by hand;
//! [`replay`] checks each again.
//!
//! A round is one component checked at one seed. Each round takes the component asked whose
//! next seed is lowest (the first asked among equals), so components advance together. The
//! progress (per component: the next seed and the rounds done) is written after every round,
//! so a run stopped anywhere continues at the next run where it stopped.
//!
//! Between rounds a run holds while the file named by `MR_PAUSE_FILE` exists, writing
//! `<file>.held` (its process id) meanwhile ([`hold`]): the background queue's way of asking a
//! job to pause.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::Library;
use crate::check::{Sampling, check, reference_of};
use crate::guard::{Records, Recorded, Verdict};

/// Where the findings live, from the repository's root.
pub const FINDINGS: &str = "records/fuzz-findings.txt";

/// The first seed a fuzz run checks: the one after the fixed seeds of the ordinary checks.
pub fn first_seed() -> u32 {
    Sampling::default().seeds.into_iter().max().unwrap_or(0) + 1
}

/// The components fuzzed when none is named: every technique with a reference of its type.
pub fn checked(lib: &Library) -> Vec<&'static str> {
    lib.components
        .iter()
        .filter(|(_, make)| {
            let c = make();
            c.standing == crate::Standing::Technique && reference_of(lib, &c).is_some()
        })
        .map(|(n, _)| *n)
        .collect()
}

/// One score found worse than recorded, with what replays it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub component: String,
    pub seed: u32,
    pub frames: usize,
    pub key: String,
    /// What is worse, as the guard says it.
    pub why: String,
    /// The score recorded for the key when found, and the score found (outputs `; `-joined).
    pub recorded: String,
    pub now: String,
}

fn shown(r: &Option<Recorded>) -> String {
    r.as_ref().map_or("-".into(), |r| r.iter().map(|o| crate::guard::line(o).replace('\t', " ")).collect::<Vec<_>>().join("; "))
}

impl Finding {
    /// Its line in the findings file: `COMPONENT SEED FRAMES KEY WHY recorded R now N`,
    /// tab-separated.
    pub fn line(&self) -> String {
        let clean = |s: &str| s.replace(['\t', '\n'], " ");
        format!("{}\t{}\t{}\t{}\t{}\trecorded {}\tnow {}", self.component, self.seed, self.frames, clean(&self.key), clean(&self.why), clean(&self.recorded), clean(&self.now))
    }
    /// Reads a finding from its line.
    pub fn parse(l: &str) -> Result<Finding, String> {
        let f: Vec<&str> = l.split('\t').collect();
        let [component, seed, frames, key, why, recorded, now] = f.as_slice() else { return Err(format!("not seven fields: {l}")) };
        let number = |s: &str| s.parse::<u64>().map_err(|_| format!("`{s}` is not a number: {l}"));
        Ok(Finding {
            component: component.to_string(),
            seed: number(seed)? as u32,
            frames: number(frames)? as usize,
            key: key.to_string(),
            why: why.to_string(),
            recorded: recorded.strip_prefix("recorded ").unwrap_or(recorded).to_string(),
            now: now.strip_prefix("now ").unwrap_or(now).to_string(),
        })
    }
}

impl std::fmt::Display for Finding {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "finding: {} seed {}: {}: worse ({}); recorded {}; now {}", self.component, self.seed, self.key, self.why, self.recorded, self.now)
    }
}

/// The findings in the file at `path` (none there: none).
pub fn findings(path: &Path) -> Result<Vec<Finding>, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => text.lines().filter(|l| !l.trim().is_empty() && !l.starts_with('#')).map(|l| Finding::parse(l).map_err(|e| format!("{}: {e}", path.display()))).collect(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(vec![]),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// Appends `f` to the findings file at `path` (made, with its header, if missing).
fn append(path: &Path, f: &Finding) -> Result<(), String> {
    use std::io::Write;
    let err = |e: std::io::Error| format!("{}: {e}", path.display());
    let new = !path.exists();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(err)?;
    }
    let mut file = std::fs::OpenOptions::new().create(true).append(true).open(path).map_err(err)?;
    if new {
        writeln!(file, "# Fuzz findings: node check scores worse than recorded. COMPONENT, SEED, FRAMES, KEY, WHY, recorded R, now N, tab-separated.\n# Appended by `multirenderer fuzz`, replayed by `multirenderer fuzz --replay`; removed by hand only.").map_err(err)?;
    }
    writeln!(file, "{}", f.line()).map_err(err)
}

/// Per component: the next seed to check and the rounds done.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Progress(pub BTreeMap<String, (u32, u64)>);

impl Progress {
    /// Reads the progress at `path` (none there: none). Lines `COMPONENT NEXT ROUNDS`.
    pub fn load(path: &Path) -> Result<Progress, String> {
        let text = match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Progress::default()),
            Err(e) => return Err(format!("{}: {e}", path.display())),
        };
        let mut p = Progress::default();
        for l in text.lines().filter(|l| !l.trim().is_empty() && !l.starts_with('#')) {
            let bad = || format!("{}: bad line: {l}", path.display());
            let mut f = l.split('\t');
            let (Some(c), Some(next), Some(rounds)) = (f.next(), f.next(), f.next()) else { return Err(bad()) };
            p.0.insert(c.into(), (next.parse().map_err(|_| bad())?, rounds.parse().map_err(|_| bad())?));
        }
        Ok(p)
    }
    /// Writes it to `path` whole (through a file beside it, so a stop never leaves half).
    pub fn save(&self, path: &Path) -> Result<(), String> {
        let err = |e: std::io::Error| format!("{}: {e}", path.display());
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(err)?;
        }
        let mut s = String::from("# Fuzz progress: COMPONENT, NEXT SEED, ROUNDS DONE, tab-separated.\n");
        for (c, (next, rounds)) in &self.0 {
            s += &format!("{c}\t{next}\t{rounds}\n");
        }
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, s).map_err(err)?;
        std::fs::rename(&tmp, path).map_err(err)
    }
}

/// How long a run goes on: rounds, time, both (whichever first) or neither (until stopped).
#[derive(Clone, Copy, Debug, Default)]
pub struct Limit {
    pub rounds: Option<u64>,
    pub seconds: Option<f64>,
}

/// A fuzz run's setting.
pub struct Fuzz<'a> {
    pub lib: &'a Library,
    /// The scores judged against.
    pub records: &'a Records,
    /// The components fuzzed, in the order ties go.
    pub components: Vec<&'static str>,
    pub findings: PathBuf,
    pub progress: PathBuf,
    /// The seed to start every component at instead of where the progress left it.
    pub seed: Option<u32>,
    pub frames: usize,
}

/// What a run did.
#[derive(Clone, Debug, Default)]
pub struct Ran {
    /// Each round: the component and the seed.
    pub rounds: Vec<(String, u32)>,
    /// Every score found worse (each also appended, unless its key already had a finding).
    pub findings: Vec<Finding>,
    /// Scores not checked (no graph compiled, a run failed), with why.
    pub unchecked: Vec<String>,
}

/// Holds while the file named by `MR_PAUSE_FILE` exists, writing `<file>.held` (this process's
/// id) meanwhile; `say` is told when it holds and resumes.
pub fn hold(say: &mut dyn FnMut(&str)) {
    let Some(pause) = std::env::var_os("MR_PAUSE_FILE").map(PathBuf::from) else { return };
    if !pause.exists() {
        return;
    }
    let mut held = pause.clone().into_os_string();
    held.push(".held");
    let held = PathBuf::from(held);
    let _ = std::fs::write(&held, std::process::id().to_string());
    say("held (pause asked)");
    while pause.exists() {
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
    let _ = std::fs::remove_file(&held);
    say("resumed");
}

/// Runs rounds until `limit`, saying each round and each finding by `say`.
pub fn run(f: &Fuzz, limit: Limit, say: &mut dyn FnMut(&str)) -> Result<Ran, String> {
    if f.components.is_empty() {
        return Err("no component to fuzz".into());
    }
    let start = Instant::now();
    let mut progress = Progress::load(&f.progress)?;
    let mut next: Vec<u32> = f.components.iter().map(|c| f.seed.unwrap_or_else(|| progress.0.get(*c).map_or(first_seed(), |p| p.0))).collect();
    let mut ran = Ran::default();
    let mut known: Vec<String> = findings(&f.findings)?.into_iter().map(|x| x.key).collect();
    loop {
        if limit.rounds.is_some_and(|r| ran.rounds.len() as u64 >= r) || limit.seconds.is_some_and(|s| start.elapsed().as_secs_f64() >= s) {
            return Ok(ran);
        }
        hold(say);
        let i = (0..next.len()).min_by_key(|&i| (next[i], i)).expect("components");
        let (component, seed) = (f.components[i], next[i]);
        let scores = check(f.lib, component, &Sampling { seeds: vec![seed], frames: f.frames });
        let judged = f.records.judge(&scores);
        let mut worse = 0;
        for j in &judged {
            match &j.verdict {
                Verdict::Worse(why) => {
                    worse += 1;
                    let found = Finding { component: component.into(), seed, frames: f.frames, key: j.key.clone(), why: why.clone(), recorded: shown(&j.was), now: shown(&j.now) };
                    say(&found.to_string());
                    if known.contains(&found.key) {
                        say("  (its key already has a finding in the file: not appended)");
                    } else {
                        append(&f.findings, &found)?;
                        known.push(found.key.clone());
                    }
                    ran.findings.push(found);
                }
                Verdict::Unchecked(why) => {
                    let line = format!("not checked: {} seed {seed}: {why}", j.key);
                    say(&line);
                    ran.unchecked.push(line);
                }
                _ => {}
            }
        }
        ran.rounds.push((component.into(), seed));
        next[i] = seed.saturating_add(1);
        let p = progress.0.entry(component.into()).or_insert((first_seed(), 0));
        p.0 = p.0.max(next[i]);
        p.1 += 1;
        progress.save(&f.progress)?;
        say(&format!("round {}: {component} seed {seed}: {} scores, {worse} worse", ran.rounds.len(), judged.len()));
    }
}

/// A finding checked again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Replayed {
    /// Still worse than recorded now: why.
    Worse(String),
    /// No longer worse: the verdict.
    NotWorse(Verdict),
    /// Its key is no longer given by the component's check at that seed (or the component is
    /// gone).
    Gone,
}

/// Checks each finding again: its component at its seed and frames, the score of its key judged
/// against `records`.
pub fn replay(lib: &Library, records: &Records, found: &[Finding]) -> Vec<Replayed> {
    found
        .iter()
        .map(|x| {
            if lib.component(&x.component).is_none() {
                return Replayed::Gone;
            }
            let scores = check(lib, &x.component, &Sampling { seeds: vec![x.seed], frames: x.frames });
            match records.judge(&scores).into_iter().find(|j| j.key == x.key) {
                None => Replayed::Gone,
                Some(j) => match j.verdict {
                    Verdict::Worse(why) => Replayed::Worse(why),
                    v => Replayed::NotWorse(v),
                },
            }
        })
        .collect()
}
