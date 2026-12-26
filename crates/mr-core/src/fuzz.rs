//! Fuzzing the node checks: the checks of [`crate::check`], the same code for every component,
//! fed by the generators with seeds beyond the fixed ones ([`Sampling::default`]), every declared
//! mode and region at every placement. A round is one component checked at one seed; each round
//! takes the component asked whose next seed is lowest (the first asked among equals), so
//! components advance together; one of which the record holds no key counts as at the first seed
//! plus its rounds in the run ([`pick`]). The rounds of a run make one new set of scores per key, judged
//! when the run ends ([`judge`]) against the distribution recorded for the key
//! ([`scores::Distributions`]) and then counted into it, unless judged worse; an output judged
//! better (the same test, the other way, at the same level) has what was recorded of it replaced
//! by the new scores, so that a later fall back to the old ones is found worse. A run stopped
//! before its end judges and records nothing; the next one does its seeds again.
//!
//! Judged, per output of a key:
//! - exact (nothing recorded of it, at the fixed seeds or fuzzed, is below 100 %): any score
//!   below 100 % is a finding;
//! - otherwise, the new scores (of seeds not counted yet) against the recorded ones by the rank
//!   test ([`ranks`], one-sided): worse is a finding; and each kind of difference likewise, by
//!   whether it occurred at a seed: a kind occurring more often than recorded, a new one among
//!   them, is a finding. The level (the chance of any false finding in a run) is the caller's,
//!   shared equally by the tests made. A single score below everything recorded, or a new kind
//!   at too few seeds to be found so, is reported with its seed and is no finding; too few
//!   scores for the test to find anything is reported so; the same test the other way finds the
//!   output better ([`Improved`]), which is no finding; each output's equal share is two tests of
//!   the level's division (worse, better), each kind one;
//! - an output recorded and compared no more is a finding;
//! - a key recorded that a component which ran no longer gives is a finding (gone: record
//!   anew), unless a score of it at the key's placement was not checked
//!   ([`crate::guard::Checked`]); a component not run is not judged;
//! - a score its check could not make is a finding (failed, with the error's text and the seeds
//!   it failed at), unless what it needed cannot be reached on this machine
//!   ([`crate::check::Unscored`]): then it is not checked, said and no finding.
//!
//! A finding is said, and appended to the findings (a file per component in a directory) with
//! what replays it (the component, the seeds, the frames, the key) and the two scores. It stays there until removed by hand;
//! [`replay`] checks each again.
//!
//! Between rounds a run holds while the file named by `MR_PAUSE_FILE` exists, writing
//! `<file>.held` (its process id) meanwhile ([`hold`]): the background queue's way of asking a
//! job to pause.
pub(crate) mod ranks;
pub mod scores;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::Library;
use crate::check::{Sampling, check};
use crate::guard::{Checked, Output, Records, Recorded, component_of, key, line, recorded};
use scores::{Distributions, EQUAL, kind, ranges, summary};

/// The level a run is judged at when none is asked: the chance of a false finding in it.
pub const LEVEL: f64 = 0.01;

/// Where the findings live, from the repository's root: a directory holding a file per
/// component.
pub const FINDINGS: &str = "records/fuzz-findings";

/// The first seed a fuzz run checks: the one after the fixed seeds of the ordinary checks.
pub fn first_seed() -> u32 {
    Sampling::default().seeds.into_iter().max().unwrap_or(0) + 1
}

/// The components fuzzed when none is named: those the node checks check
/// ([`crate::check::checked`]: every technique with a reference of its type, every source whose
/// type declares what checks it).
pub fn checked(lib: &Library) -> Vec<&'static str> {
    let made = lib.made();
    crate::check::checked(lib).into_iter().filter(|n| made.part(n).is_some_and(|p| crate::check::has_reference(lib, &p.component))).collect()
}

/// Scores of one key found worse, with what replays them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    /// The component whose key was found worse, by name.
    pub component: String,
    /// The seeds it was found at: those failing, or the whole set judged worse.
    pub seeds: BTreeSet<u32>,
    /// The frames each run lasted.
    pub frames: usize,
    /// The key of the scores (node check, placement and output it names).
    pub key: String,
    /// What is worse: the output and how.
    pub why: String,
    /// What was recorded for the key's output when found, and what was found.
    pub recorded: String,
    /// What is now found.
    pub now: String,
}

impl Finding {
    /// Its line in the findings file: `COMPONENT SEEDS FRAMES KEY WHY recorded R now N`,
    /// tab-separated.
    pub fn line(&self) -> String {
        let clean = |s: &str| s.replace(['\t', '\n'], " ");
        format!("{}\t{}\t{}\t{}\t{}\trecorded {}\tnow {}", self.component, ranges(&self.seeds), self.frames, clean(&self.key), clean(&self.why), clean(&self.recorded), clean(&self.now))
    }
    /// Reads a finding from its line.
    pub fn parse(l: &str) -> Result<Finding, String> {
        let f: Vec<&str> = l.split('\t').collect();
        let [component, seeds, frames, key, why, recorded, now] = f.as_slice() else { return Err(format!("not seven fields: {l}")) };
        Ok(Finding {
            component: component.to_string(),
            seeds: scores::seeds(seeds).map_err(|e| format!("{e}: {l}"))?,
            frames: frames.parse().map_err(|_| format!("`{frames}` is not a number: {l}"))?,
            key: key.to_string(),
            why: why.to_string(),
            recorded: recorded.strip_prefix("recorded ").unwrap_or(recorded).to_string(),
            now: now.strip_prefix("now ").unwrap_or(now).to_string(),
        })
    }
}

impl std::fmt::Display for Finding {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "finding: {} at seeds {}: {}: worse ({}); recorded {}; now {}", self.component, ranges(&self.seeds), self.key, self.why, self.recorded, self.now)
    }
}

/// The findings at `path`: a file, or a directory whose `.txt` files are read in turn (none
/// there: none).
pub fn findings(path: &Path) -> Result<Vec<Finding>, String> {
    if path.is_dir() {
        let mut all = vec![];
        for file in crate::guard::files(path)? {
            all.extend(findings(&file)?);
        }
        return Ok(all);
    }
    match std::fs::read_to_string(path) {
        Ok(text) => text.lines().filter(|l| !l.trim().is_empty() && !l.starts_with('#')).map(|l| Finding::parse(l).map_err(|e| format!("{}: {e}", path.display()))).collect(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(vec![]),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// Appends `f` to its component's file in the findings directory `dir` (made, with its header,
/// if missing).
fn append(dir: &Path, f: &Finding) -> Result<(), String> {
    use std::io::Write;
    let path = &dir.join(format!("{}.txt", f.component));
    let err = |e: std::io::Error| format!("{}: {e}", path.display());
    let new = !path.exists();
    std::fs::create_dir_all(dir).map_err(err)?;
    let mut file = std::fs::OpenOptions::new().create(true).append(true).open(path).map_err(err)?;
    if new {
        writeln!(file, "# Fuzz findings: node check scores worse than recorded for their key. COMPONENT, SEEDS, FRAMES, KEY, WHY, recorded R, now N, tab-separated.\n# Appended by `multirenderer fuzz`, replayed by `multirenderer fuzz --replay`; removed by hand only.").map_err(err)?;
    }
    writeln!(file, "{}", f.line()).map_err(err)
}

/// One key's scores of a run: the component, and the score at each seed.
#[derive(Clone, Debug, Default)]
pub struct Fuzzed {
    /// The component scored, by name.
    pub component: String,
    /// The scores, each at the seed that gave it.
    pub scores: Vec<(u32, Recorded)>,
}

/// A set of scores to judge, per key.
pub type Set = BTreeMap<String, Fuzzed>;

/// One output of one key whose new scores are better than recorded: they replace it.
#[derive(Clone, Debug, PartialEq)]
pub struct Improved {
    /// The key.
    pub key: String,
    /// The output.
    pub output: String,
    /// The seeds of the new scores.
    pub seeds: BTreeSet<u32>,
    /// The summaries of what was recorded and of what is now.
    pub recorded: String,
    /// What is found now.
    pub now: String,
    /// The chance by the rank test.
    pub chance: f64,
}

impl std::fmt::Display for Improved {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "replaced: {}: {}: recorded {}; now {} (seeds {}); chance {:.2e} by the rank test", self.key, self.output, self.recorded, self.now, ranges(&self.seeds), self.chance)
    }
}

/// A set judged.
#[derive(Clone, Debug, Default)]
pub struct Judgement {
    /// The outputs found worse than recorded.
    pub findings: Vec<Finding>,
    /// Outputs found better than recorded (to replace what is recorded of them).
    pub better: Vec<Improved>,
    /// What is no finding but said: single scores below everything recorded, new kinds, too few
    /// scores to judge.
    pub reported: Vec<String>,
}

/// An output's score in one line without tabs.
fn shown(o: &Output) -> String {
    line(o).replace('\t', " ")
}

/// One output of one key, to be judged by the rank test.
struct Lossy<'a> {
    key: &'a str,
    output: &'a str,
    component: &'a str,
    /// The scores of seeds not counted yet.
    new: Vec<(u32, &'a Output)>,
    /// Every kind of difference recorded or new.
    kinds: BTreeSet<&'a str>,
}

/// Judges `set` (see the module) against the distributions `record` and the scores `fixed`
/// recorded at the fixed seeds, at `level`, and the keys recorded that no score of what ran
/// (`checked`) gives; `frames` is what each finding says it was found with.
pub fn judge(record: &Distributions, fixed: &Records, set: &Set, checked: &Checked, level: f64, frames: usize) -> Judgement {
    let mut j = Judgement::default();
    for (key, measures) in record.keys.iter().filter(|(k, _)| !set.contains_key(*k) && checked.judges(k)) {
        let component = component_of(key);
        let seeds = set.values().filter(|f| f.component == component).flat_map(|f| f.scores.iter().map(|s| s.0)).collect();
        let was = measures.iter().filter(|((_, m), _)| m == EQUAL).map(|((o, _), m)| format!("{o}: {}", summary(&m.values()))).collect::<Vec<_>>().join("; ");
        let why = format!("gone: {component} ran and no longer gives this key: record anew (remove its lines from {component}.txt)");
        j.findings.push(Finding { component: component.into(), seeds, frames, key: key.clone(), why, recorded: was, now: "-".into() });
    }
    let mut lossy: Vec<Lossy> = vec![];
    for (key, fuzzed) in set {
        let fixed_outputs = fixed.scores.get(key).map_or(&[][..], |o| o.as_slice());
        let mut names: BTreeSet<&str> = fuzzed.scores.iter().flat_map(|s| &s.1).map(|o| o.name.as_str()).collect();
        names.extend(fixed_outputs.iter().map(|o| o.name.as_str()));
        names.extend(record.outputs(key).iter().map(|o| o.0));
        for output in names {
            let finding = |seeds: BTreeSet<u32>, why: String, recorded: String, now: String| Finding { component: fuzzed.component.clone(), seeds, frames, key: key.clone(), why: format!("{output}: {why}"), recorded, now };
            let was = record.measure(key, output, EQUAL);
            let at_fixed = fixed_outputs.iter().find(|o| o.name == output);
            let said = || {
                let mut s: Vec<String> = at_fixed.iter().map(|o| format!("{} at the fixed seeds", shown(o))).collect();
                s.extend(was.iter().map(|m| summary(&m.values())));
                s.join("; ")
            };
            let of = |s: &'_ Recorded| s.iter().position(|o| o.name == output);
            let gone: BTreeSet<u32> = fuzzed.scores.iter().filter(|s| of(&s.1).is_none()).map(|s| s.0).collect();
            if !gone.is_empty() && (was.is_some() || at_fixed.is_some()) {
                j.findings.push(finding(gone, "no longer compared".into(), said(), "-".into()));
            }
            let scored: Vec<(u32, &Output)> = fuzzed.scores.iter().filter_map(|(seed, s)| Some((*seed, &s[of(s)?]))).filter(|s| s.1.total > 0).collect();
            let recorded_any = was.is_some() || at_fixed.is_some_and(|o| o.total > 0);
            let recorded_below = at_fixed.is_some_and(|o| o.equal < o.total) || was.is_some_and(|m| m.scores.keys().any(|s| s.equal < s.total));
            if recorded_any && !recorded_below {
                let below: Vec<&(u32, &Output)> = scored.iter().filter(|s| s.1.equal < s.1.total).collect();
                if let Some((seed, o)) = below.first() {
                    let why = format!("recorded exact, below 100 % at {} of {} seeds", below.len(), scored.len());
                    j.findings.push(finding(below.iter().map(|s| s.0).collect(), why, said(), format!("{} at seed {seed}", shown(o))));
                }
                continue;
            }
            let mut new = scored;
            new.retain(|s| was.is_none_or(|m| !m.seeds.contains(&s.0)));
            let mut kinds: BTreeSet<&str> = new.iter().flat_map(|s| &s.1.kinds).map(|k| k.name.as_str()).collect();
            kinds.extend(record.keys.get(key).into_iter().flatten().filter(|((o, _), _)| o == output).filter_map(|((_, m), _)| m.strip_prefix("kind ")));
            lossy.push(Lossy { key, output, component: &fuzzed.component, new, kinds });
        }
    }
    let tests: usize = lossy.iter().filter(|l| record.measure(l.key, l.output, EQUAL).is_some() && !l.new.is_empty()).map(|l| 2 + l.kinds.len()).sum();
    let each = level / tests.max(1) as f64;
    for l in &lossy {
        let name = format!("{}: {}", l.key, l.output);
        if l.new.is_empty() {
            j.reported.push(format!("{name}: no new scores"));
            continue;
        }
        let Some(was) = record.measure(l.key, l.output, EQUAL) else {
            j.reported.push(format!("{name}: nothing recorded to judge {} scores against", l.new.len()));
            continue;
        };
        let values = was.values();
        for (seed, o) in &l.new {
            let share = scores::Share { equal: o.equal, total: o.total };
            if share.value() < values[0] {
                j.reported.push(format!("{name}: seed {seed}: {} is below everything recorded ({})", shown(o), summary(&values)));
            }
        }
        // One score is no failure by itself; and a test that can give no finding judges nothing.
        let few = l.new.len() < 2 || ranks::least(values.len(), l.new.len()) > each;
        if few {
            j.reported.push(format!("{name}: too few scores to judge ({} new, {} recorded)", l.new.len(), values.len()));
        }
        let finding = |p: f64, why: String, recorded: String, now: String| Finding {
            component: l.component.into(),
            seeds: l.new.iter().map(|s| s.0).collect(),
            frames,
            key: l.key.into(),
            why: format!("{}: {why}: chance {p:.2e} by the rank test, level {level} over {tests} tests", l.output),
            recorded,
            now,
        };
        let mut now: Vec<f64> = l.new.iter().map(|(_, o)| scores::Share { equal: o.equal, total: o.total }.value()).collect();
        now.sort_by(f64::total_cmp);
        let p = ranks::worse(&values, &now);
        if !few && p <= each {
            j.findings.push(finding(p, "lower scores than recorded".into(), summary(&values), summary(&now)));
        }
        let p = ranks::better(&values, &now);
        if !few && p <= each {
            let seeds = l.new.iter().map(|s| s.0).collect();
            j.better.push(Improved { key: l.key.into(), output: l.output.into(), seeds, recorded: summary(&values), now: summary(&now), chance: p });
        }
        for k in &l.kinds {
            // Absent is better than present.
            let recorded = record.measure(l.key, l.output, &kind(k));
            let had = recorded.map_or(0, |m| m.seeds.len()).min(values.len());
            let has: Vec<u32> = l.new.iter().filter(|s| s.1.kinds.iter().any(|x| x.name == *k)).map(|s| s.0).collect();
            let sample = |with: usize, of: usize| (0..of).map(|i| if i < with { 0.0 } else { 1.0 }).collect::<Vec<f64>>();
            let p = ranks::worse(&sample(had, values.len()), &sample(has.len(), l.new.len()));
            let share = |with: usize, of: usize| format!("at {with} of {of} seeds");
            if !few && p <= each {
                let new = if recorded.is_none() { "new kind of difference" } else { "more often than recorded" };
                j.findings.push(finding(p, format!("`{k}` {new}"), share(had, values.len()), share(has.len(), l.new.len())));
            } else if recorded.is_none() && !has.is_empty() {
                j.reported.push(format!("{name}: new kind of difference `{k}` {} (seeds {}), no finding by the rank test", share(has.len(), l.new.len()), ranges(&has.into_iter().collect())));
            }
        }
    }
    j
}

/// How long a run goes on: rounds, time, or both (whichever first).
#[derive(Clone, Copy, Debug, Default)]
pub struct Limit {
    /// The most rounds, if limited.
    pub rounds: Option<u64>,
    /// The most seconds, if limited.
    pub seconds: Option<f64>,
}

/// A fuzz run's setting.
pub struct Fuzz<'a> {
    /// The library the components are of.
    pub lib: &'a Library,
    /// The scores recorded at the fixed seeds.
    pub fixed: &'a Records,
    /// The components fuzzed, in the order ties go.
    pub components: Vec<&'static str>,
    /// The directory findings are appended to, a file per component.
    pub findings: PathBuf,
    /// Where the distributions live: a directory, a file per component.
    pub scores: PathBuf,
    /// The seed to start every component at instead of where the record left it.
    pub seed: Option<u32>,
    /// The frames of each run.
    pub frames: usize,
    /// The chance of any false finding in the run ([`judge`]'s `level`).
    pub level: f64,
}

/// What a run did.
#[derive(Clone, Debug, Default)]
pub struct Ran {
    /// Each round: the component and the seed.
    pub rounds: Vec<(String, u32)>,
    /// Every finding (each also appended, unless its key already had one).
    pub findings: Vec<Finding>,
    /// What was reported and is no finding.
    pub reported: Vec<String>,
    /// Outputs found better, whose recorded distribution was replaced.
    pub replaced: Vec<Improved>,
    /// Scores not checked (what they need cannot be reached here), with why.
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

/// The component of the next round: the lowest place, the first among equals. A component's
/// place is its next seed; or, when the record holds no key of it (`bare`: none recorded yet, or
/// its lines removed to be recorded anew), the first seed plus its rounds in this run (`done`),
/// so that it advances from the start with the components fuzzed as long, whatever seed it is
/// checked at.
fn pick(next: &[u32], bare: &[bool], done: &[u32]) -> usize {
    let place = |i: usize| if bare[i] { first_seed().saturating_add(done[i]) } else { next[i] };
    (0..next.len()).min_by_key(|&i| (place(i), i)).expect("components")
}

/// Runs rounds until `limit`, then judges and records their scores, saying each round, what is
/// reported, each finding and each key's distribution by `say`.
pub fn run(f: &Fuzz, limit: Limit, say: &mut dyn FnMut(&str)) -> Result<Ran, String> {
    if f.components.is_empty() {
        return Err("no component to fuzz".into());
    }
    let _keep = crate::Keep::new();
    if limit.rounds.is_none() && limit.seconds.is_none() {
        return Err("no limit: a run's scores are judged and recorded when it ends".into());
    }
    if !(f.level > 0.0 && f.level < 1.0) {
        return Err(format!("a level of {} is no chance", f.level));
    }
    let start = Instant::now();
    let mut record = Distributions::load(&f.scores)?;
    let mut next: Vec<u32> = f.components.iter().map(|c| f.seed.unwrap_or_else(|| record.next.get(*c).copied().unwrap_or(first_seed()))).collect();
    let bare: Vec<bool> = f.components.iter().map(|c| !record.keys.keys().any(|k| component_of(k) == *c)).collect();
    let mut done = vec![0u32; f.components.len()];
    let mut ran = Ran::default();
    let mut set = Set::new();
    let mut checked = Checked::default().knowing(f.lib);
    // Per key, its check refused or failed: a finding, with the seeds it failed at.
    let mut failed: BTreeMap<String, Finding> = BTreeMap::new();
    while limit.rounds.is_none_or(|r| (ran.rounds.len() as u64) < r) && limit.seconds.is_none_or(|s| start.elapsed().as_secs_f64() < s) {
        hold(say);
        let i = pick(&next, &bare, &done);
        let (component, seed) = (f.components[i], next[i]);
        let scores = check(f.lib, component, &Sampling { seeds: vec![seed], frames: f.frames, ways: Sampling::WAYS });
        checked.add(&scores);
        for s in &scores {
            // One with what remains changed where a part was withheld, and one at an end of a
            // knob's range, has no distribution: a failure is a finding, else nothing.
            let ruled = match &s.outcome {
                Ok(i) if !i.withheld.is_empty() => match crate::guard::verdict(None, &s.outcome, s.end).1 {
                    crate::guard::Verdict::Failed(why) => Some(Some(why)),
                    _ => Some(None),
                },
                Ok(_) if s.extreme.is_some() => Some(crate::guard::beyond_loss(f.lib, s)),
                _ => None,
            };
            if let Some(failure) = ruled {
                if let Some(why) = failure {
                    let x = failed.entry(key(s)).or_insert_with(|| Finding { component: component.into(), seeds: BTreeSet::new(), frames: f.frames, key: key(s), why: format!("failed: {why}"), recorded: "-".into(), now: "-".into() });
                    x.seeds.insert(seed);
                }
                continue;
            }
            match &s.outcome {
                Ok(i) => {
                    let of = set.entry(key(s)).or_insert_with(|| Fuzzed { component: component.into(), ..Fuzzed::default() });
                    of.scores.push((seed, recorded(i)));
                }
                Err(e) if e.unreachable => {
                    let line = format!("not checked: {} seed {seed}: {}", key(s), e.why);
                    say(&line);
                    ran.unchecked.push(line);
                }
                Err(e) => {
                    let why = format!("failed: {}", e.why);
                    let x = failed.entry(key(s)).or_insert_with(|| Finding { component: component.into(), seeds: BTreeSet::new(), frames: f.frames, key: key(s), why, recorded: "-".into(), now: "-".into() });
                    x.seeds.insert(seed);
                }
            }
        }
        ran.rounds.push((component.into(), seed));
        next[i] = seed.saturating_add(1);
        done[i] += 1;
        say(&format!("round {}: {component} seed {seed}: {} scores", ran.rounds.len(), scores.len()));
    }
    let Judgement { findings: mut found, reported, better } = judge(&record, f.fixed, &set, &checked, f.level, f.frames);
    found.extend(failed.into_values());
    let mut known: Vec<String> = findings(&f.findings)?.into_iter().map(|x| x.key).collect();
    for r in &reported {
        say(&format!("reported: {r}"));
    }
    for x in &found {
        say(&x.to_string());
        if known.contains(&x.key) {
            say("  (its key already has a finding in the file: not appended)");
        } else {
            append(&f.findings, x)?;
            known.push(x.key.clone());
        }
    }
    let fuzzed: Vec<String> = set.keys().cloned().collect();
    set.retain(|k, _| !found.iter().any(|x| &x.key == k));
    let before = record.clone();
    record.take(&set);
    for b in better.into_iter().filter(|b| set.contains_key(&b.key)) {
        let skip = before.measure(&b.key, &b.output, EQUAL).map(|m| m.seeds.clone()).unwrap_or_default();
        record.replace(&b.key, &b.output, &set[&b.key], &skip);
        say(&b.to_string());
        ran.replaced.push(b);
    }
    for (c, n) in f.components.iter().zip(&next) {
        let p = record.next.entry(c.to_string()).or_insert(first_seed());
        *p = (*p).max(*n);
    }
    if !ran.rounds.is_empty() {
        record.save(&f.scores, Some(&f.components))?;
    }
    for k in &fuzzed {
        for (output, m) in record.outputs(k) {
            say(&format!("{k}: {output}: {}", summary(&m.values())));
        }
    }
    (ran.findings, ran.reported) = (found, reported);
    Ok(ran)
}

/// A finding checked again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Replayed {
    /// Still worse than recorded now, or its check still refused or failed: why.
    Worse(String),
    /// Not found again; what the judgement reported.
    NotWorse(String),
    /// Its key is no longer given by the component's check at those seeds (or the component is
    /// gone).
    Gone,
}

/// Checks each finding again: its component at its seeds and frames, the scores of its key
/// judged as a set at `level`.
pub fn replay(lib: &Library, record: &Distributions, fixed: &Records, found: &[Finding], level: f64) -> Vec<Replayed> {
    let _keep = crate::Keep::new();
    found
        .iter()
        .map(|x| {
            if lib.component(&x.component).is_none() {
                return Replayed::Gone;
            }
            let mut of = Fuzzed { component: x.component.clone(), ..Fuzzed::default() };
            for &seed in &x.seeds {
                let scores = check(lib, &x.component, &Sampling { seeds: vec![seed], frames: x.frames, ways: Sampling::WAYS });
                if let Some(e) = scores.iter().filter(|s| key(s) == x.key).find_map(|s| s.outcome.as_ref().err().filter(|e| !e.unreachable)) {
                    return Replayed::Worse(format!("failed: {}", e.why));
                }
                of.scores.extend(scores.iter().filter(|s| key(s) == x.key).filter_map(|s| Some((seed, recorded(s.outcome.as_ref().ok()?)))));
            }
            if of.scores.is_empty() {
                return Replayed::Gone;
            }
            let j = judge(record, fixed, &Set::from([(x.key.clone(), of)]), &Checked::default(), level, x.frames);
            match j.findings.is_empty() {
                true => Replayed::NotWorse(j.reported.join("; ")),
                false => Replayed::Worse(j.findings.iter().map(|f| f.why.clone()).collect::<Vec<_>>().join(", ")),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Components whose lines were removed keep a high next seed: they are fuzzed first, as from
    /// the first seed, not after every other component has reached that seed; once fuzzed as
    /// long as the others, they advance with them.
    #[test]
    fn a_component_with_no_recorded_key_is_fuzzed_from_the_start() {
        let f = first_seed();
        let mut next = vec![f + 2, f + 366, f + 2, f + 366];
        let bare = [false, true, false, false];
        let mut done = vec![0; 4];
        let mut order = Vec::new();
        for _ in 0..8 {
            let i = pick(&next, &bare, &done);
            order.push(i);
            next[i] += 1;
            done[i] += 1;
        }
        assert_eq!(order, vec![1, 1, 0, 1, 2, 0, 1, 2]);
    }
}
