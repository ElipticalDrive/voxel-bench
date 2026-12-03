//! The guard: a score is no worse than the last one recorded for the same key, with no fixed
//! floor and no tolerance. A key is what was checked: the component, its reference, the API and
//! device it ran on (with the device's own name where results may differ by device in
//! rounding), the mode of each knob declaring modes, the regions sampled, the corner cases the
//! reference was set to (the component's policy, [`crate::Cases`]), the variant of its code
//! that ran (what it lacks that another variant checked with it has:
//! [`crate::check::Score::variant`]); a knob trading quality is therefore another key, and a
//! trade never a failure. What fed its inputs (the providers'
//! components, the first way that compiles) is recorded with the key but is not part of it, so
//! a component added to the library feeds a check another way without re-keying it: the score
//! is judged against the record, and the change of providers said.
//!
//! A score its check could not make is a failure ([`Verdict::Failed`], with the error's text)
//! unless what it needed cannot be reached on this machine ([`crate::check::Unscored`]: not
//! checked, [`Verdict::Unchecked`]). A recorded key that a component which ran no longer gives
//! is a failure ([`Verdict::Gone`]: record anew), unless a score of it at the key's placement
//! was not checked ([`Checked`]); a component that did not run is not judged, unless the run
//! was of every component recorded ([`Records::judge_whole`]): one giving no score at all fails.
//!
//! The record is a directory of plain text files, one per component (`COMPONENT.txt`, its
//! keys alone, so checks of different components are recorded apart), one line per key and
//! output, tab-separated:
//! `KEY  OUTPUT  EQUAL/TOTAL  [KIND=COUNT[ largest STEPS by N0,N1,...]]...` (`by`: how many
//! differ by 0 steps, 1, 2-3, 4-7, ...), `#` starting a comment, the key written with its
//! providers last (`; fed by A, B`, [`with_fed`]). It is written only when asked
//! ([`Records::take`], then [`Records::write`] of the components asked); judging never writes.
//!
//! Worse, per output: fewer elements equal; a kind of difference not recorded; a kind in steps
//! reaching further; or more elements at least so far off, for any distance of one step or
//! more, where a kind without steps (a wrong cell) is further off than any number of steps (a
//! share each, of all elements compared). So an element going from a wrong cell to one
//! rounding step off is better, from one step to three is worse; between kinds without steps
//! no order is made.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crate::check::{Ideal, Score};

/// Where the record of node scores lives, from the repository's root: a directory holding a
/// file per component.
pub const NODE_SCORES: &str = "records/node-scores";

/// One output's score as recorded: equal elements of all, and each kind of difference with
/// how many elements differ so and, for a kind in steps, the largest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Output {
    /// The output's name.
    pub name: String,
    /// The elements equal to the reference's.
    pub equal: usize,
    /// The elements compared.
    pub total: usize,
    /// The kinds of difference of the others.
    pub kinds: Vec<Kind>,
}

/// One kind of difference as recorded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kind {
    /// The kind of difference.
    pub name: String,
    /// The elements differing so.
    pub count: usize,
    /// For a kind in steps, the largest, and how many differ by 0 steps, 1, 2-3, 4-7, ...
    pub steps: Option<(u64, Vec<usize>)>,
}

impl Output {
    /// How many elements are at least `2^(k-1)` steps off (`k` from 1), or of a kind without
    /// steps.
    fn off(&self, k: usize) -> usize {
        self.kinds.iter().map(|d| d.steps.as_ref().map_or(d.count, |(_, by)| by.iter().skip(k).sum())).sum()
    }

    /// The largest `k` worth asking [`Output::off`] about.
    fn reach(&self) -> usize {
        self.kinds.iter().filter_map(|d| d.steps.as_ref().map(|(_, by)| by.len())).max().unwrap_or(1).max(2) - 1
    }
}

/// The distance `2^(k-1)` steps, said.
fn distance(k: usize) -> String {
    match k {
        1 => "1 step".into(),
        _ => format!("{} steps", 1u64 << (k - 1)),
    }
}

/// A score as recorded: its outputs, in the order compared.
pub type Recorded = Vec<Output>;

/// What a score is, judged against the record of its key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// No record of the key yet: reported, never a failure.
    New,
    /// The score equals the record's.
    Equal,
    /// Better in what is said and worse in nothing.
    Better(String),
    /// Worse in what is said: a failure.
    Worse(String),
    /// Not checked: what it needs cannot be reached on this machine (a device that cannot be
    /// opened or lacks a capability the code declares): reported, not judged.
    Unchecked(String),
    /// Refused (its metadata, its reference, every graph of it) or a run failed, why said: a
    /// failure.
    Failed(String),
    /// Recorded, and its component ran but no longer gives it: a failure until recorded anew.
    Gone,
}

/// One score judged.
#[derive(Clone, Debug)]
pub struct Judged {
    /// The key of the score.
    pub key: String,
    /// The score, if it ran.
    pub now: Option<Recorded>,
    /// The score recorded for the key, if any.
    pub was: Option<Recorded>,
    /// What fed the check now, and what fed it when recorded ([`fed`]).
    pub fed: (Option<String>, Option<String>),
    /// What the score is, against the record.
    pub verdict: Verdict,
}

impl std::fmt::Display for Judged {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let shown = |r: &Option<Recorded>| r.as_ref().map_or("-".to_string(), |r| r.iter().map(|o| line(o).replace('\t', " ")).collect::<Vec<_>>().join("; "));
        match &self.verdict {
            Verdict::New => write!(f, "{}: no record yet; now {}", self.key, shown(&self.now)),
            Verdict::Equal => write!(f, "{}: equal to the record", self.key),
            Verdict::Better(why) => write!(f, "{}: better ({why}); recorded {}; now {}", self.key, shown(&self.was), shown(&self.now)),
            Verdict::Worse(why) => write!(f, "{}: worse ({why}); recorded {}; now {}", self.key, shown(&self.was), shown(&self.now)),
            Verdict::Unchecked(why) => write!(f, "{}: not checked: {why}", self.key),
            Verdict::Failed(why) => write!(f, "{}: failed: {why}", self.key),
            Verdict::Gone => write!(f, "{}: gone: {} ran and no longer gives this key: record anew; recorded {}", self.key, component_of(&self.key), shown(&self.was)),
        }?;
        match &self.fed {
            (now @ Some(_), was) if was != now && self.was.is_some() => {
                let said = |f: &Option<String>| f.clone().unwrap_or_else(|| "nothing".into());
                write!(f, " (fed by {}, recorded fed by {})", said(now), said(was))
            }
            _ => Ok(()),
        }
    }
}

/// The component a key is of: its first words, before ` vs ` ([`key`]).
pub fn component_of(key: &str) -> &str {
    key.split_once(" vs ").map_or(key, |(c, _)| c)
}

/// The placement a key names: its first words in brackets ([`key`]).
pub fn placement_of(key: &str) -> &str {
    key.split_once(" (").map_or("", |(_, r)| r.split([';', ')']).next().unwrap_or(""))
}

/// How a key's providers are written after it, inside its brackets.
const FED: &str = "; fed by ";

/// Key `key` as written, with what fed it last.
pub fn with_fed(key: &str, fed: Option<&str>) -> String {
    match (fed, key.strip_suffix(')')) {
        (Some(fed), Some(open)) => format!("{open}{FED}{fed})"),
        _ => key.to_string(),
    }
}

/// A key as written, split into the key and what fed it ([`with_fed`]).
pub fn split_fed(written: &str) -> (String, Option<String>) {
    match (written.find(FED), written.strip_suffix(')')) {
        (Some(at), Some(open)) if at < open.len() => (format!("{})", &written[..at]), Some(open[at + FED.len()..].to_string())),
        _ => (written.to_string(), None),
    }
}

/// What fed the check of a score: the providers' components, if any ran.
pub fn fed(s: &Score) -> Option<String> {
    s.outcome.as_ref().ok().filter(|i| !i.fed.is_empty()).map(|i| i.fed.join(", "))
}

/// The key of a score: what was checked, where and how (see the module).
pub fn key(s: &Score) -> String {
    let mut k = format!("{} vs {} ({}", s.component, s.reference, s.placement);
    if let Ok(i) = &s.outcome {
        for d in &i.devices {
            k += &format!("; {d}");
        }
    }
    for (knob, mode) in &s.modes {
        k += &format!("; {knob} {mode}");
    }
    for (input, region) in &s.regions {
        k += &format!("; {input} {region}");
    }
    for (case, mode) in &s.cases {
        k += &format!("; case {case} {mode}");
    }
    for v in &s.variant {
        k += &format!("; {v}");
    }
    k + ")"
}

/// What a run checked: each component that ran, with the placements where a score of it was
/// not checked for what cannot be reached here (`-`: none checked anywhere), which hide what
/// keys it would have given there (a failed score hides nothing: it is a failure itself);
/// and, of each placement, the devices its checked scores ran on (as a key writes them): a key
/// recorded on another device is not one this run could have given.
#[derive(Clone, Debug, Default)]
pub struct Checked(pub BTreeMap<String, BTreeSet<String>>, pub BTreeMap<String, BTreeSet<String>>);

impl Checked {
    /// What `scores` checked.
    pub fn of(scores: &[Score]) -> Checked {
        let mut c = Checked::default();
        c.add(scores);
        c
    }

    /// Adds what `scores` checked.
    pub fn add(&mut self, scores: &[Score]) {
        for s in scores {
            let unchecked = self.0.entry(s.component.clone()).or_default();
            match &s.outcome {
                Err(e) if e.unreachable => {
                    unchecked.insert(s.placement.clone());
                }
                Err(_) => {}
                Ok(i) => {
                    self.1.entry(s.placement.clone()).or_default().insert(i.devices.iter().map(|d| format!("; {d}")).collect());
                }
            }
        }
    }

    /// Adds that component `name` ran, whether or not it gave a score.
    pub fn ran(&mut self, name: &str) {
        self.0.entry(name.to_string()).or_default();
    }

    /// Whether recorded key `key`, given by no score now, is gone: its component ran, no
    /// score of it at the key's placement went unchecked, and the key was recorded on devices
    /// the placement ran on now (where no score of the placement was checked, on any).
    pub fn judges(&self, key: &str) -> bool {
        let placement = placement_of(key);
        let here = || {
            let after = key.split_once(" (").map_or("", |(_, r)| &r[placement.len()..]);
            self.1.get(placement).is_none_or(|ran| ran.iter().any(|d| after.strip_prefix(d.as_str()).is_some_and(|rest| rest.starts_with([';', ')']))))
        };
        self.0.get(component_of(key)).is_some_and(|u| !u.contains("-") && !u.contains(placement)) && here()
    }
}

/// An ideal-ness as recorded.
pub fn recorded(i: &Ideal) -> Recorded {
    i.outputs
        .iter()
        .map(|c| Output {
            name: c.output.clone(),
            equal: c.equal,
            total: c.total,
            kinds: c.kinds.iter().map(|k| Kind { name: k.name.to_string(), count: k.count, steps: k.largest.map(|l| (l, k.steps.clone())) }).collect(),
        })
        .collect()
}

/// Whether `a` of `n` is a smaller share than `b` of `m` (nothing of nothing is no share).
fn less(a: usize, n: usize, b: usize, m: usize) -> bool {
    (a as u128) * (m.max(1) as u128) < (b as u128) * (n.max(1) as u128)
}

/// Judges score `now` against `was`, the record of its key.
pub fn judge(was: Option<&Recorded>, now: &Recorded) -> Verdict {
    let Some(was) = was else { return Verdict::New };
    let (mut worse, mut better) = (vec![], vec![]);
    for w in was {
        let Some(n) = now.iter().find(|n| n.name == w.name) else {
            worse.push(format!("{}: no longer compared", w.name));
            continue;
        };
        if less(n.equal, n.total, w.equal, w.total) {
            worse.push(format!("{}: {} of {} equal, was {} of {}", w.name, n.equal, n.total, w.equal, w.total));
        } else if less(w.equal, w.total, n.equal, n.total) {
            better.push(format!("{}: {} of {} equal, was {} of {}", w.name, n.equal, n.total, w.equal, w.total));
        }
        for d in &n.kinds {
            match w.kinds.iter().find(|k| k.name == d.name) {
                None => worse.push(format!("{}: new kind of difference `{}` ({} of {})", w.name, d.name, d.count, n.total)),
                Some(k) => match (&d.steps, &k.steps) {
                    (Some((a, _)), Some((b, _))) if a > b => worse.push(format!("{}: `{}` largest {a} steps, was {b}", w.name, d.name)),
                    (Some((a, _)), Some((b, _))) if a < b => better.push(format!("{}: `{}` largest {a} steps, was {b}", w.name, d.name)),
                    _ => {}
                },
            }
        }
        for d in w.kinds.iter().filter(|k| !n.kinds.iter().any(|m| m.name == k.name)) {
            better.push(format!("{}: no `{}` left", w.name, d.name));
        }
        for k in 1..=n.reach().max(w.reach()) {
            let (a, b) = (n.off(k), w.off(k));
            let said = || format!("{}: {a} of {} at least {} off (or of a kind without steps), was {b} of {}", w.name, n.total, distance(k), w.total);
            if less(b, w.total, a, n.total) {
                worse.push(said());
            } else if less(a, n.total, b, w.total) {
                better.push(said());
            }
        }
    }
    for n in now.iter().filter(|n| !was.iter().any(|w| w.name == n.name)) {
        better.push(format!("{}: newly compared", n.name));
    }
    match (worse.is_empty(), better.is_empty()) {
        (false, _) => Verdict::Worse(worse.join(", ")),
        (true, false) => Verdict::Better(better.join(", ")),
        (true, true) => Verdict::Equal,
    }
}

/// The record: the last score kept per key, and what fed its check.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Records {
    /// Per key, its score.
    pub scores: BTreeMap<String, Recorded>,
    /// Per key, what fed its check, if anything.
    pub fed: BTreeMap<String, String>,
}

/// The `.txt` files of directory `dir`, sorted.
pub fn files(dir: &Path) -> Result<Vec<std::path::PathBuf>, String> {
    let entries = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut files: Vec<_> = entries.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|x| x == "txt")).collect();
    files.sort();
    Ok(files)
}

/// Writes `texts` (per component, its file's text) into directory `dir`, a file per component
/// (`COMPONENT.txt`, through a file beside it, so a stop never leaves half): of the components
/// in `only` (all when none), only files whose text changed are written, and the file of one
/// with no text is removed.
pub fn write_per_component(dir: &Path, texts: &BTreeMap<String, String>, only: Option<&[&str]>) -> Result<(), String> {
    let at = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
    let asked = |c: &str| only.is_none_or(|o| o.contains(&c));
    std::fs::create_dir_all(dir).map_err(|e| at(dir, e))?;
    for file in files(dir)? {
        let stem = file.file_stem().and_then(|s| s.to_str()).unwrap_or_default();
        if asked(stem) && !texts.contains_key(stem) {
            std::fs::remove_file(&file).map_err(|e| at(&file, e))?;
        }
    }
    for (c, text) in texts.iter().filter(|(c, _)| asked(c)) {
        let file = dir.join(format!("{c}.txt"));
        if std::fs::read_to_string(&file).ok().as_deref() != Some(text.as_str()) {
            let tmp = file.with_extension("tmp");
            std::fs::write(&tmp, text).map_err(|e| at(&tmp, e))?;
            std::fs::rename(&tmp, &file).map_err(|e| at(&file, e))?;
        }
    }
    Ok(())
}

/// An output's line without its key.
pub fn line(o: &Output) -> String {
    let mut s = format!("{}\t{}/{}", o.name, o.equal, o.total);
    for d in &o.kinds {
        s += &format!("\t{}={}", d.name, d.count);
        if let Some((largest, by)) = &d.steps {
            let by: Vec<String> = by.iter().map(ToString::to_string).collect();
            s += &format!(" largest {largest} by {}", by.join(","));
        }
    }
    s
}

impl Records {
    /// Reads a record from its text.
    pub fn parse(text: &str) -> Result<Records, String> {
        let mut records = Records::default();
        for (n, l) in text.lines().enumerate() {
            if l.trim().is_empty() || l.starts_with('#') {
                continue;
            }
            let bad = |what: &str| format!("line {}: {what}: {l}", n + 1);
            let fields: Vec<&str> = l.split('\t').collect();
            let [written, name, share, kinds @ ..] = fields.as_slice() else { return Err(bad("fewer than three fields")) };
            let (key, fed) = split_fed(written);
            let (equal, total) = share.split_once('/').ok_or_else(|| bad("no EQUAL/TOTAL"))?;
            let number = |s: &str| s.trim().parse::<usize>().map_err(|_| bad("not a number"));
            let mut out = Output { name: name.to_string(), equal: number(equal)?, total: number(total)?, kinds: vec![] };
            for k in kinds {
                let (kind, rest) = k.split_once('=').ok_or_else(|| bad("a kind without `=`"))?;
                let (count, steps) = match rest.split_once(" largest ") {
                    Some((c, l)) => {
                        let (l, by) = l.split_once(" by ").ok_or_else(|| bad("steps without `by`"))?;
                        let largest = l.trim().parse::<u64>().map_err(|_| bad("not a number"))?;
                        (number(c)?, Some((largest, by.split(',').map(number).collect::<Result<Vec<_>, _>>()?)))
                    }
                    None => (number(rest)?, None),
                };
                out.kinds.push(Kind { name: kind.to_string(), count, steps });
            }
            if let Some(fed) = fed
                && records.fed.insert(key.clone(), fed.clone()).is_some_and(|f| f != fed)
            {
                return Err(bad("fed otherwise than in an earlier line of its key"));
            }
            records.scores.entry(key).or_default().push(out);
        }
        Ok(records)
    }

    /// Reads the record at `path`: a file, or a directory whose `.txt` files are merged (each
    /// holding one component's keys); none there is an empty record.
    pub fn load(path: &std::path::Path) -> Result<Records, String> {
        let at = |e: std::io::Error| format!("{}: {e}", path.display());
        if !path.is_dir() {
            return match std::fs::read_to_string(path) {
                Ok(text) => Records::parse(&text).map_err(|e| format!("{}: {e}", path.display())),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Records::default()),
                Err(e) => Err(at(e)),
            };
        }
        let mut records = Records::default();
        for file in files(path)? {
            let text = std::fs::read_to_string(&file).map_err(at)?;
            let own = Records::parse(&text).map_err(|e| format!("{}: {e}", file.display()))?;
            let stem = file.file_stem().and_then(|s| s.to_str()).unwrap_or_default();
            for (key, outputs) in own.scores {
                if component_of(&key) != stem {
                    return Err(format!("{}: key of another component: {key}", file.display()));
                }
                records.scores.insert(key, outputs);
            }
            records.fed.extend(own.fed);
        }
        Ok(records)
    }

    /// The keys of `component` alone.
    pub fn of(&self, component: &str) -> Records {
        let mine = |k: &String| component_of(k) == component;
        Records {
            scores: self.scores.iter().filter(|(k, _)| mine(k)).map(|(k, v)| (k.clone(), v.clone())).collect(),
            fed: self.fed.iter().filter(|(k, _)| mine(k)).map(|(k, v)| (k.clone(), v.clone())).collect(),
        }
    }

    /// Writes the record into directory `dir`, a file per component ([`Records::text`] of its
    /// keys), of the components in `only` (all when none; [`write_per_component`]).
    pub fn write(&self, dir: &Path, only: Option<&[&str]>) -> Result<(), String> {
        let components: BTreeSet<&str> = self.scores.keys().map(|k| component_of(k)).collect();
        let texts = components.into_iter().map(|c| (c.to_string(), self.of(c).text())).collect();
        write_per_component(dir, &texts, only)
    }

    /// The record as text, keys sorted.
    pub fn text(&self) -> String {
        let mut s = String::from("# Scores recorded by the guard: KEY, OUTPUT, EQUAL/TOTAL, KIND=COUNT[ largest STEPS by N0,N1,...]..., tab-separated.\n# Written only when asked (`multirenderer scores record`); a later score of a key may not be worse.\n");
        for (key, outputs) in &self.scores {
            let written = with_fed(key, self.fed.get(key).map(String::as_str));
            for o in outputs {
                s += &format!("{written}\t{}\n", line(o));
            }
        }
        s
    }

    /// Judges each score against the record of its key, and each recorded key of a component
    /// that ran and no score gives now: [`Verdict::Gone`] (see [`Checked`]).
    pub fn judge(&self, scores: &[Score]) -> Vec<Judged> {
        self.judge_of(scores, &[])
    }

    /// [`Records::judge`] of a run of every component recorded: one giving no score at all
    /// (gone from the library, or no longer checked) has each recorded key gone.
    pub fn judge_whole(&self, scores: &[Score]) -> Vec<Judged> {
        let recorded: BTreeSet<&str> = self.scores.keys().map(|k| component_of(k)).collect();
        self.judge_of(scores, &recorded.into_iter().collect::<Vec<_>>())
    }

    /// [`Records::judge`] where the components `ran` ran besides those giving scores: one of
    /// them giving no score at all has each recorded key gone.
    pub fn judge_of(&self, scores: &[Score], ran: &[&str]) -> Vec<Judged> {
        let mut judged: Vec<Judged> = scores
            .iter()
            .map(|s| {
                let key = key(s);
                let was = self.scores.get(&key).cloned();
                let fed = (fed(s), self.fed.get(&key).cloned());
                match &s.outcome {
                    Err(e) if e.unreachable => Judged { key, now: None, was, fed, verdict: Verdict::Unchecked(e.why.clone()) },
                    Err(e) => Judged { key, now: None, was, fed, verdict: Verdict::Failed(e.why.clone()) },
                    Ok(i) => {
                        let now = recorded(i);
                        let verdict = judge(was.as_ref(), &now);
                        Judged { key, now: Some(now), was, fed, verdict }
                    }
                }
            })
            .collect();
        let mut checked = Checked::of(scores);
        for name in ran {
            checked.ran(name);
        }
        let given: BTreeSet<String> = judged.iter().map(|j| j.key.clone()).collect();
        for (key, was) in self.scores.iter().filter(|(k, _)| !given.contains(*k) && checked.judges(k)) {
            let fed = (None, self.fed.get(key).cloned());
            judged.push(Judged { key: key.clone(), now: None, was: Some(was.clone()), fed, verdict: Verdict::Gone });
        }
        judged
    }

    /// Records the new and the better scores judged, and what fed them; an equal one keeps its
    /// score and takes what fed it now; a worse one leaves its record as it was; a gone key is
    /// dropped (recorded anew: its component's keys now are new); keys not judged now (a
    /// device not reached here, a component not run) stay.
    pub fn take(&mut self, judged: &[Judged]) {
        for j in judged {
            match (&j.verdict, &j.now) {
                (Verdict::New | Verdict::Better(_) | Verdict::Equal, Some(now)) => {
                    self.scores.insert(j.key.clone(), now.clone());
                    match &j.fed.0 {
                        Some(f) => self.fed.insert(j.key.clone(), f.clone()),
                        None => self.fed.remove(&j.key),
                    };
                }
                (Verdict::Gone, _) => {
                    self.scores.remove(&j.key);
                    self.fed.remove(&j.key);
                }
                _ => {}
            }
        }
    }
}

/// What among scores judged forbids recording them: each worse or failed one, shown (a record
/// written then would keep a failure unseen, or drop the keys a failed check hides; a gone key
/// is what recording anew is for).
pub fn unrecordable(judged: &[Judged]) -> Vec<String> {
    judged.iter().filter(|j| matches!(j.verdict, Verdict::Worse(_) | Verdict::Failed(_))).map(ToString::to_string).collect()
}

/// The failures among scores judged: each worse, failed or gone one, shown.
pub fn failures(judged: &[Judged]) -> Vec<String> {
    judged.iter().filter(|j| matches!(j.verdict, Verdict::Worse(_) | Verdict::Failed(_) | Verdict::Gone)).map(ToString::to_string).collect()
}
