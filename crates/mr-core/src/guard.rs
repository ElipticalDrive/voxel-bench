//! The guard: a score is no worse than the last one recorded for the same key, with no fixed
//! floor and no tolerance. A key is what was checked: the component, its reference, the API and
//! device it ran on (with the device's own name where results may differ by device in
//! rounding), the mode of each knob declaring modes, the regions sampled, the corner cases the
//! reference was set to (the component's policy, [`crate::Cases`]), and what fed its
//! inputs (the providers' components; a component added to the library may feed a check
//! another way, which measures something else); a knob trading quality is therefore another
//! key, and a trade never a failure.
//!
//! The record is a directory of plain text files, one per component (`COMPONENT.txt`, its
//! keys alone, so checks of different components are recorded apart), one line per key and
//! output, tab-separated:
//! `KEY  OUTPUT  EQUAL/TOTAL  [KIND=COUNT[ largest STEPS by N0,N1,...]]...` (`by`: how many
//! differ by 0 steps, 1, 2-3, 4-7, ...), `#` starting a comment. It is written only when asked
//! ([`Records::take`], then [`Records::write`]); judging never writes.
//!
//! Worse, per output: fewer elements equal; a kind of difference not recorded; a kind in steps
//! reaching further; or more elements at least so far off, for any distance of one step or
//! more, where a kind without steps (a wrong cell) is further off than any number of steps (a
//! share each, of all elements compared). So an element going from a wrong cell to one
//! rounding step off is better, from one step to three is worse; between kinds without steps
//! no order is made.

use std::collections::BTreeMap;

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
    /// Not checked (no graph of it compiled, a run failed): reported, not judged.
    Unchecked(String),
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
        }
    }
}

/// The component a key is of: its first words, before ` vs ` ([`key`]).
pub fn component_of(key: &str) -> &str {
    key.split_once(" vs ").map_or(key, |(c, _)| c)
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
    if let Ok(i) = &s.outcome
        && !i.fed.is_empty()
    {
        k += &format!("; fed by {}", i.fed.join(", "));
    }
    k + ")"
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

/// The record: the last score kept per key.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Records(pub BTreeMap<String, Recorded>);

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
            let [key, name, share, kinds @ ..] = fields.as_slice() else { return Err(bad("fewer than three fields")) };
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
            records.0.entry(key.to_string()).or_default().push(out);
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
        for file in Records::files(path)? {
            let text = std::fs::read_to_string(&file).map_err(at)?;
            let own = Records::parse(&text).map_err(|e| format!("{}: {e}", file.display()))?;
            let stem = file.file_stem().and_then(|s| s.to_str()).unwrap_or_default();
            for (key, outputs) in own.0 {
                if component_of(&key) != stem {
                    return Err(format!("{}: key of another component: {key}", file.display()));
                }
                records.0.insert(key, outputs);
            }
        }
        Ok(records)
    }

    /// The `.txt` files of directory `dir`, sorted.
    fn files(dir: &std::path::Path) -> Result<Vec<std::path::PathBuf>, String> {
        let entries = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let mut files: Vec<_> = entries.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|x| x == "txt")).collect();
        files.sort();
        Ok(files)
    }

    /// The keys of `component` alone.
    pub fn of(&self, component: &str) -> Records {
        Records(self.0.iter().filter(|(k, _)| component_of(k) == component).map(|(k, v)| (k.clone(), v.clone())).collect())
    }

    /// Writes the record into directory `dir`, a file per component ([`Records::text`] of its
    /// keys): only files whose text changed are written, and the file of a component with no
    /// key left is removed.
    pub fn write(&self, dir: &std::path::Path) -> Result<(), String> {
        let at = |p: &std::path::Path, e: std::io::Error| format!("{}: {e}", p.display());
        std::fs::create_dir_all(dir).map_err(|e| at(dir, e))?;
        let mut components: Vec<&str> = self.0.keys().map(|k| component_of(k)).collect();
        components.dedup();
        for file in Records::files(dir)? {
            if !file.file_stem().and_then(|s| s.to_str()).is_some_and(|s| components.contains(&s)) {
                std::fs::remove_file(&file).map_err(|e| at(&file, e))?;
            }
        }
        for c in components {
            let file = dir.join(format!("{c}.txt"));
            let text = self.of(c).text();
            if std::fs::read_to_string(&file).ok().as_deref() != Some(text.as_str()) {
                std::fs::write(&file, text).map_err(|e| at(&file, e))?;
            }
        }
        Ok(())
    }

    /// The record as text, keys sorted.
    pub fn text(&self) -> String {
        let mut s = String::from("# Scores recorded by the guard: KEY, OUTPUT, EQUAL/TOTAL, KIND=COUNT[ largest STEPS by N0,N1,...]..., tab-separated.\n# Written only when asked (`multirenderer scores record`); a later score of a key may not be worse.\n");
        for (key, outputs) in &self.0 {
            for o in outputs {
                s += &format!("{key}\t{}\n", line(o));
            }
        }
        s
    }

    /// Judges each score against the record of its key.
    pub fn judge(&self, scores: &[Score]) -> Vec<Judged> {
        scores
            .iter()
            .map(|s| {
                let key = key(s);
                let was = self.0.get(&key).cloned();
                match &s.outcome {
                    Err(e) => Judged { key, now: None, was, verdict: Verdict::Unchecked(e.clone()) },
                    Ok(i) => {
                        let now = recorded(i);
                        let verdict = judge(was.as_ref(), &now);
                        Judged { key, now: Some(now), was, verdict }
                    }
                }
            })
            .collect()
    }

    /// Records the new and the better scores judged; a worse or equal one leaves its record
    /// as it was, and keys not judged now (a device not reached here) stay.
    pub fn take(&mut self, judged: &[Judged]) {
        for j in judged {
            if let (Verdict::New | Verdict::Better(_), Some(now)) = (&j.verdict, &j.now) {
                self.0.insert(j.key.clone(), now.clone());
            }
        }
    }

    /// Drops every record whose key none of `judged` has (no check gives its score any more);
    /// gives the keys dropped.
    pub fn drop_unjudged(&mut self, judged: &[Judged]) -> Vec<String> {
        let gone: Vec<String> = self.0.keys().filter(|k| !judged.iter().any(|j| &j.key == *k)).cloned().collect();
        for k in &gone {
            self.0.remove(k);
        }
        gone
    }
}

/// The failures among scores judged: each worse one, shown.
pub fn failures(judged: &[Judged]) -> Vec<String> {
    judged.iter().filter(|j| matches!(j.verdict, Verdict::Worse(_))).map(ToString::to_string).collect()
}
