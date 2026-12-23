//! The guard: a score is no worse than the last one recorded for the same key, with no fixed
//! floor and no tolerance. A key is what was checked: the component, its reference, the API and
//! device it ran on (with the device's own name where results may differ by device in
//! rounding), the mode of each knob declaring modes, the regions sampled, the corner cases the
//! reference was set to (the component's policy, [`crate::Cases`]), the variant of its code
//! that ran (what it lacks that another variant checked with it has:
//! [`crate::check::Score::variant`]), and what fed its inputs (the providers' components, the
//! first way that compiles, last: `; fed by A, B (wgsl)`); a knob trading quality is therefore
//! another key, and a trade never a failure. A component added to the library that now feeds
//! a check gives a new key beside the recorded one, which is never judged against it while its
//! providers are components still ([`Verdict::Aside`]): a score measures its feeders'
//! disagreements too, so it is never judged against one fed otherwise. Aside is a failure until
//! recorded anew (which drops the key): the new key is compared to no record, so a change of
//! the technique would pass unseen.
//!
//! A score its check could not make is a failure ([`Verdict::Failed`], with the error's text)
//! unless what it needed cannot be reached on this machine ([`crate::check::Unscored`]: not
//! checked, [`Verdict::Unchecked`]). A recorded key that a component which ran no longer gives
//! is a failure ([`Verdict::Gone`]: record anew), unless a score of it at the key's placement
//! was not checked, or it is aside (a failure of its own), or it names a part the library judging states nowhere
//! ([`Checked`]: the record is written by the tests' build, whose library states one part
//! more, so it holds what the tests compare); a component that did not run is not judged,
//! unless the run was of every component recorded ([`Records::judge_whole`]): one giving no
//! score at all fails.
//!
//! The record is a directory of plain text files, one per component (`COMPONENT.txt`, its
//! keys alone, so checks of different components are recorded apart), one line per key and
//! output, tab-separated:
//! `KEY  OUTPUT  EQUAL/TOTAL  [KIND=COUNT[ largest STEPS by N0,N1,...]]...` (`by`: how many
//! differ by 0 steps, 1, 2-3, 4-7, ...), `#` starting a comment, then for an output shown with
//! an input of its type and item count, per such input, `changed=N/TOTAL of INPUT`: how many of
//! its values differ bit for bit from the input's ([`crate::check::Changed`]; a file holding one
//! says so in a third head line). None changed is a failure ([`unchanged`]): the technique and
//! its reference both did nothing where checked, and the record would read as exact while
//! comparing the identity with the identity (but at an end of a knob's range, where the
//! identity may be what the setting means: [`verdict`]). Two scores are judged by a rule,
//! never against a record: one at an end of a knob's range ([`crate::check::Score::extreme`])
//! by the loss its component states alone ([`within`]: exact where it states none, no wrong
//! element where it states rounding), its key never recorded; and any whose check found what
//! remains changed where a part of an output was withheld ([`crate::check::Ideal::withheld`])
//! fails, recorded or not. It is written only when asked
//! ([`Records::take`], then [`Records::write`] of the components asked); judging never writes.
//!
//! Worse, per output: fewer elements equal; a kind of difference not recorded; a kind in steps
//! reaching further; or more elements at least so far off, for any distance of one step or
//! more, where a kind without steps (a wrong cell) is further off than any number of steps (a
//! share each, of all elements compared). So an element going from a wrong cell to one
//! rounding step off is better, from one step to three is worse; between kinds without steps
//! no order is made. The kind `truth` ([`crate::check::TRUTH`]: the distance from the truth a
//! reference gives beside its contract) is judged by its largest steps alone, and is never a
//! loss beyond a stated bound.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crate::check::{Ideal, Score, TRUTH};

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
    /// Per input of the output's type and item count: (input, elements differing bit for bit
    /// from the input's, elements compared) ([`crate::check::Changed`]).
    pub changed: Vec<(String, usize, usize)>,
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
    /// steps; the distance from the truth ([`TRUTH`]) not among them (it is judged by its
    /// largest steps alone).
    fn off(&self, k: usize) -> usize {
        let contract = self.kinds.iter().filter(|d| d.name != TRUTH);
        contract.map(|d| d.steps.as_ref().map_or(d.count, |(_, by)| by.iter().skip(k).sum())).sum()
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
    /// Judged by the loss its component states alone, within it (a score at an end of a knob's
    /// range, [`within`]): never recorded, a record of its key void.
    Within(String),
    /// Recorded fed by providers that are all components still, and its component's check is
    /// fed by others now (the key apart from its providers given): not judged against the new
    /// key, which no record holds; a failure until recorded anew.
    Aside,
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
            Verdict::Failed(why) => write!(f, "{}: failed: {why}", self.key),
            Verdict::Gone => write!(f, "{}: gone: {} ran and no longer gives this key: record anew; recorded {}", self.key, component_of(&self.key), shown(&self.was)),
            Verdict::Within(why) => write!(f, "{}: within its stated loss ({why}); now {}", self.key, shown(&self.now)),
            Verdict::Aside => write!(f, "{}: aside: its check is fed by other providers now, whose key no record holds: record anew", self.key),
        }
    }
}

/// The component a key is of: its first words, before ` vs ` ([`key`]).
pub(crate) fn component_of(key: &str) -> &str {
    key.split_once(" vs ").map_or(key, |(c, _)| c)
}

/// The placement a key names: its first words in brackets ([`key`]).
pub fn placement_of(key: &str) -> &str {
    key.split_once(" (").map_or("", |(_, r)| r.split([';', ')']).next().unwrap_or(""))
}

/// How a key's providers are written, last inside its brackets.
const FED: &str = "; fed by ";

/// A key split into the key apart from its providers and its providers' components, by name
/// (none for a key of a check fed by nothing).
pub fn split_fed(key: &str) -> (String, Vec<&str>) {
    match (key.find(FED), key.strip_suffix(')')) {
        (Some(at), Some(open)) if at < open.len() => {
            let fed = open[at + FED.len()..].split(", ").map(|p| p.split_once(" (").map_or(p, |(c, _)| c)).collect();
            (format!("{})", &key[..at]), fed)
        }
        _ => (key.to_string(), vec![]),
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
    if let Some(f) = fed(s) {
        k += &format!("{FED}{f}");
    }
    k + ")"
}

/// What a run checked: each component that ran, with the placements where a score of it was
/// not checked for what cannot be reached here (`-`: none checked anywhere), which hide what
/// keys it would have given there (a failed score hides nothing: it is a failure itself);
/// and, of each placement, the devices its checked scores ran on (as a key writes them): a key
/// recorded on another device is not one this run could have given; the keys given apart from
/// their providers ([`split_fed`]); and the library's components and the parts its ports'
/// types state, by name, if known (none known: no key is aside, none of another library). A
/// key naming a part this library's types do not state (`hits gives no mark`: the tests'
/// build states one more) is of another library: not one this run could have given either.
#[derive(Clone, Debug, Default)]
pub struct Checked(pub BTreeMap<String, BTreeSet<String>>, pub BTreeMap<String, BTreeSet<String>>, pub BTreeSet<String>, pub BTreeSet<String>, pub BTreeSet<String>);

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
                    self.2.insert(split_fed(&key(s)).0);
                }
            }
        }
    }

    /// Adds that component `name` ran, whether or not it gave a score.
    pub fn ran(&mut self, name: &str) {
        self.0.entry(name.to_string()).or_default();
    }

    /// Knows the components of `lib`, so a key fed by them alone can be aside, and the parts
    /// its types state, so a key of another library is told.
    pub(crate) fn knowing(mut self, lib: &crate::Library) -> Checked {
        self.3 = lib.components().iter().map(|c| c.0.to_string()).collect();
        for c in lib.components().iter().filter_map(|(n, _)| lib.component(n)) {
            let parts = c.inputs.iter().chain(&c.outputs).filter_map(|p| p.parts.as_ref());
            self.4.extend(parts.flat_map(|p| p.parts.iter().map(|t| t.name.to_string())));
        }
        self
    }

    /// Whether key `key` names a part (`PORT gives no PART`, `PORT holds no PART`) the known
    /// library's types do not state.
    fn of_another_library(&self, key: &str) -> bool {
        let inside = split_fed(key).0;
        let inside = inside.split_once(" (").map_or("", |(_, r)| r.strip_suffix(')').unwrap_or(r));
        let part = |s: &str| s.split_once(" gives no ").or_else(|| s.split_once(" holds no ")).map(|(_, p)| p.to_string());
        !self.3.is_empty() && inside.split("; ").filter_map(part).any(|p| !self.4.contains(&p))
    }

    /// Whether recorded key `key`, given by no score now, is aside: fed by components all of
    /// them still in the library, and given now apart from its providers (fed by others).
    pub(crate) fn aside(&self, key: &str) -> bool {
        let (apart, fed) = split_fed(key);
        !fed.is_empty() && fed.iter().all(|c| self.3.contains(*c)) && self.2.contains(&apart)
    }

    /// Whether recorded key `key`, given by no score now, is judged (gone or aside,
    /// [`Checked::aside`]): of this library, its component ran, no
    /// score of it at the key's placement went unchecked, and the key was recorded on devices
    /// the placement ran on now (where no score of the placement was checked, on any).
    pub(crate) fn judges(&self, key: &str) -> bool {
        let placement = placement_of(key);
        let here = || {
            let after = key.split_once(" (").map_or("", |(_, r)| &r[placement.len()..]);
            self.1.get(placement).is_none_or(|ran| ran.iter().any(|d| after.strip_prefix(d.as_str()).is_some_and(|rest| rest.starts_with([';', ')']))))
        };
        self.0.get(component_of(key)).is_some_and(|u| !u.contains("-") && !u.contains(placement)) && here() && !self.of_another_library(key)
    }
}

/// A score's outcome as recorded, if it is recorded, and judged against the record `was`: one
/// that compared no element is no score, not checked (as the fuzz counts it), never recorded;
/// one whose outputs changed where a part was withheld fails ([`Ideal::withheld`]).
/// With `identity` an output that changed none of an input's elements may stand
/// (a score at an end of a knob's range, [`crate::check::Score::end`], where giving the input
/// back may be what the setting means; the reference judges it).
pub fn verdict(was: Option<&Recorded>, outcome: &Result<Ideal, crate::check::Unscored>, identity: bool) -> (Option<Recorded>, Verdict) {
    match outcome {
        Err(e) if e.unreachable => (None, Verdict::Unchecked(e.why.clone())),
        Err(e) => (None, Verdict::Failed(e.why.clone())),
        Ok(i) if !i.withheld.is_empty() => (None, Verdict::Failed(format!("what remains changed where a part was withheld: {}", i.withheld.join("; ")))),
        Ok(i) if i.compared_none() => (None, Verdict::Unchecked(crate::check::NO_SCORE.into())),
        Ok(i) => {
            let now = recorded(i);
            let verdict = match unchanged(&now).filter(|_| !identity) {
                Some(why) => Verdict::Failed(why),
                None => judge(was, &now),
            };
            (Some(now), verdict)
        }
    }
}

/// Score `s`, at an end of a knob's range ([`crate::check::Score::extreme`]), judged by the loss
/// its component states against its reference at that value alone, as recorded (never kept):
/// stating none ([`crate::Loss::None`]), every element equal; stating rounding, no difference of
/// a kind without steps and none beyond its bound ([`beyond`]); lossy by design, any score.
/// An output giving its input back stands, as at an end ([`verdict`]).
pub fn within(lib: &crate::Library, s: &Score) -> (Option<Recorded>, Verdict) {
    let (now, verdict) = verdict(None, &s.outcome, true);
    let (Some(scored), Verdict::New) = (&now, &verdict) else { return (now, verdict) };
    let loss = lib.component(&s.component).map_or(crate::Loss::None, |c| c.loss);
    let off: Vec<String> = match loss {
        crate::Loss::None => scored.iter().filter(|o| o.equal < o.total).map(|o| format!("{} {}/{} equal", o.name, o.equal, o.total)).collect(),
        crate::Loss::Rounding(_) => scored
            .iter()
            .flat_map(|o| o.kinds.iter().filter(|k| k.name != TRUTH && k.steps.is_none()).map(move |k| format!("{} `{}` {}", o.name, k.name, k.count)))
            .collect(),
        crate::Loss::Design => vec![],
    };
    if let Some(why) = beyond(lib, s) {
        return (now, Verdict::Failed(why));
    }
    let verdict = match (off.is_empty(), loss) {
        (false, crate::Loss::None) => Verdict::Failed(format!("beyond its stated loss, none: {}", off.join(", "))),
        (false, _) => Verdict::Failed(format!("beyond its stated loss, rounding: {}", off.join(", "))),
        (true, crate::Loss::None) => Verdict::Within("none: exact".into()),
        (true, crate::Loss::Rounding(_)) => Verdict::Within("rounding".into()),
        (true, crate::Loss::Design) => Verdict::Within("lossy by design".into()),
    };
    (now, verdict)
}

/// Why score `now` may not stand, if an output of it changed none of an input's elements of
/// its type and item count it was compared with: the node and its reference did nothing to what
/// they were fed, both are the identity there, and a record would read as exact while
/// comparing nothing the technique does.
pub fn unchanged(now: &Recorded) -> Option<String> {
    let said: Vec<String> = now
        .iter()
        .flat_map(|o| o.changed.iter().filter(|(_, n, total)| *n == 0 && *total > 0).map(move |(input, _, total)| (o, input, total)))
        .map(|(o, input, total)| {
            format!(
                "{}: changed=0/{total} of {input}: the technique did nothing on the probe (each value of its output equals \
                 the input's bit for bit), so its record would read as exact while comparing the identity with the identity; \
                 probe it at knob values that do something (its knobs' defaults or the setting its reference is compared at)",
                o.name
            )
        })
        .collect();
    (!said.is_empty()).then(|| said.join("; "))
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
            changed: c.changed.iter().map(|d| (d.input.clone(), d.count, d.total)).collect(),
        })
        .collect()
}

/// Whether `a` of `n` is a smaller share than `b` of `m` (nothing of nothing is no share).
fn less(a: usize, n: usize, b: usize, m: usize) -> bool {
    (a as u128) * (m.max(1) as u128) < (b as u128) * (n.max(1) as u128)
}

/// Judges score `now` against `was`, the record of its key: fewer elements compared than
/// recorded is worse whatever their shares (lost coverage is not equal).
pub fn judge(was: Option<&Recorded>, now: &Recorded) -> Verdict {
    let Some(was) = was else { return Verdict::New };
    let (mut worse, mut better) = (vec![], vec![]);
    for w in was {
        let Some(n) = now.iter().find(|n| n.name == w.name) else {
            worse.push(format!("{}: no longer compared", w.name));
            continue;
        };
        if n.total < w.total {
            worse.push(format!("{}: {} elements compared, was {}", w.name, n.total, w.total));
        }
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
pub struct Records {
    /// Per key, its score.
    pub scores: BTreeMap<String, Recorded>,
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
pub(crate) fn write_per_component(dir: &Path, texts: &BTreeMap<String, String>, only: Option<&[&str]>) -> Result<(), String> {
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
    for (input, n, total) in &o.changed {
        s += &format!("\t{CHANGED}{n}/{total} of {input}");
    }
    s
}

/// What starts a field of the elements changed from an input ([`Output::changed`]).
const CHANGED: &str = "changed=";

/// The comment line a record holding a field of [`CHANGED`] adds to its head.
const CHANGED_HEAD: &str = "# changed=N/TOTAL of INPUT: of TOTAL values of the output, N differ bit for bit from those of its input INPUT (of the output's type and item count; one field per such input); 0 fails the check.\n";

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
            let mut out = Output { name: name.to_string(), equal: number(equal)?, total: number(total)?, kinds: vec![], changed: vec![] };
            for k in kinds {
                if let Some(rest) = k.strip_prefix(CHANGED) {
                    let (share, input) = rest.split_once(" of ").ok_or_else(|| bad("a change without `of`"))?;
                    let (n, total) = share.split_once('/').ok_or_else(|| bad("a change without N/TOTAL"))?;
                    out.changed.push((input.to_string(), number(n)?, number(total)?));
                    continue;
                }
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
            records.scores.entry(key.to_string()).or_default().push(out);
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
        }
        Ok(records)
    }

    /// The keys of `component` alone.
    pub fn of(&self, component: &str) -> Records {
        let mine = |k: &String| component_of(k) == component;
        Records { scores: self.scores.iter().filter(|(k, _)| mine(k)).map(|(k, v)| (k.clone(), v.clone())).collect() }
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
        if self.scores.values().flatten().any(|o| !o.changed.is_empty()) {
            s += CHANGED_HEAD;
        }
        for (key, outputs) in &self.scores {
            for o in outputs {
                s += &format!("{key}\t{}\n", line(o));
            }
        }
        s
    }

    /// Judges each score against the record of its key, and each recorded key of a component
    /// that ran and no score gives now: [`Verdict::Gone`], or [`Verdict::Aside`] where its
    /// providers are components of `lib` still (see [`Checked`]).
    pub fn judge(&self, lib: &crate::Library, scores: &[Score]) -> Vec<Judged> {
        self.judge_of(lib, scores, &[])
    }

    /// [`Records::judge`] of a run of every component recorded: one giving no score at all
    /// (gone from the library, or no longer checked) has each recorded key gone.
    pub fn judge_whole(&self, lib: &crate::Library, scores: &[Score]) -> Vec<Judged> {
        let recorded: BTreeSet<&str> = self.scores.keys().map(|k| component_of(k)).collect();
        self.judge_of(lib, scores, &recorded.into_iter().collect::<Vec<_>>())
    }

    /// [`Records::judge`] where the components `ran` ran besides those giving scores: one of
    /// them giving no score at all has each recorded key gone.
    pub fn judge_of(&self, lib: &crate::Library, scores: &[Score], ran: &[&str]) -> Vec<Judged> {
        let mut judged: Vec<Judged> = scores
            .iter()
            .map(|s| {
                let key = key(s);
                let was = self.scores.get(&key).cloned();
                let (now, verdict) = if s.extreme { within(lib, s) } else { verdict(was.as_ref(), &s.outcome, s.end) };
                let verdict = beyond(lib, s).map_or(verdict, Verdict::Failed);
                Judged { key, now, was, verdict }
            })
            .collect();
        let mut checked = Checked::of(scores).knowing(lib);
        for name in ran {
            checked.ran(name);
        }
        let given: BTreeSet<String> = judged.iter().map(|j| j.key.clone()).collect();
        for (key, was) in self.scores.iter().filter(|(k, _)| !given.contains(*k) && checked.judges(k)) {
            let verdict = if checked.aside(key) { Verdict::Aside } else { Verdict::Gone };
            judged.push(Judged { key: key.clone(), now: None, was: Some(was.clone()), verdict });
        }
        judged
    }

    /// Records the new and the better scores judged; a worse one leaves its record as it was;
    /// a gone or aside key is dropped, as is one judged by its stated loss ([`Verdict::Within`]) (recorded anew: its component's keys now are new); keys
    /// not judged now (a device not reached here, a component not run) stay.
    pub fn take(&mut self, judged: &[Judged]) {
        for j in judged {
            match (&j.verdict, &j.now) {
                (Verdict::New | Verdict::Better(_) | Verdict::Equal, Some(now)) => {
                    self.scores.insert(j.key.clone(), now.clone());
                }
                (Verdict::Gone | Verdict::Aside | Verdict::Within(_), _) => {
                    self.scores.remove(&j.key);
                }
                _ => {}
            }
        }
    }
}

/// Of the components `names` asked to be recorded, those the whole run checks
/// ([`crate::check::checked`], by the meaning their metadata states), and a line for each other
/// (a reference, checked against itself when named: a record of it the whole run would call
/// gone), which gets no record.
pub fn recordable<'a>(lib: &crate::Library, names: &[&'a str]) -> (Vec<&'a str>, Vec<String>) {
    let checked = crate::check::checked(lib);
    let (kept, not): (Vec<&str>, Vec<&str>) = names.iter().partition(|n| checked.contains(n));
    let said = not
        .iter()
        .map(|n| {
            let meaning = lib.component(n).and_then(|c| crate::meta::meaning(lib, &c)).map_or("no meaning".to_string(), |m| format!("{m:?}"));
            format!("{n}: not recorded: its metadata states it {meaning}, which the whole run does not check")
        })
        .collect();
    (kept, said)
}

/// Where score `s` of a component stating [`crate::Loss::Rounding`] differs by more steps than
/// the bound it states for the device `s` ran on (none stated there: 0), why, said: a failure
/// ([`Records::judge`]), recorded or not; `None` within it, or for any other loss.
pub fn beyond(lib: &crate::Library, s: &Score) -> Option<String> {
    let crate::Loss::Rounding(bounds) = lib.component(&s.component)?.loss else { return None };
    let Ok(ideal) = &s.outcome else { return None };
    // The device as the placement names it ([`crate::check::Place::shown`]: `API on DEVICE`).
    let device = s.placement.rsplit_once(" on ").map_or(s.placement.as_str(), |(_, d)| d);
    let bound = bounds.iter().find(|(d, _)| *d == device).map(|(_, n)| *n);
    let far: Vec<String> = ideal
        .outputs
        .iter()
        .flat_map(|o| o.kinds.iter().filter(|k| k.name != TRUTH).filter_map(move |k| Some((&o.output, k.name, k.largest?))))
        .filter(|(_, _, largest)| *largest > bound.unwrap_or(0))
        .map(|(output, kind, largest)| format!("{output} `{kind}` largest {largest} steps"))
        .collect();
    let stated = bound.map_or(format!("no bound stated on {device}"), |b| format!("stated {b} on {device}"));
    (!far.is_empty()).then(|| format!("rounding beyond its stated bound ({stated}): {}", far.join(", ")))
}

/// Each score below 100 % of a component stating no loss ([`crate::Loss::None`]), recorded or
/// new, shown: the guard passes a new key and one equal to its record, so a technique that ought
/// to be exact would be recorded below 100 % unseen, and stay so. A component lossy by design or
/// rounding otherwise than its reference states so in its declaration
/// ([`crate::Component::loss`]).
pub fn unstated(lib: &crate::Library, judged: &[Judged]) -> Vec<String> {
    let below = |r: &Recorded| r.iter().any(|o| o.equal < o.total);
    judged
        .iter()
        .filter(|j| j.now.as_ref().is_some_and(below))
        .filter(|j| lib.component(component_of(&j.key)).is_some_and(|c| c.loss == crate::Loss::None))
        .map(|j| format!("unstated loss: {j}"))
        .collect()
}

/// Each new score whose key, apart from its providers, is that of a key judged aside, judged
/// against the aside key's record ([`judge`]): what recording anew claims, as the new key
/// stated against the one it replaces.
pub fn anew(judged: &[Judged]) -> Vec<(String, Verdict)> {
    let aside: Vec<(String, Vec<&str>, &Recorded)> = judged
        .iter()
        .filter(|j| j.verdict == Verdict::Aside)
        .filter_map(|j| {
            let (apart, fed) = split_fed(&j.key);
            Some((apart, fed, j.was.as_ref()?))
        })
        .collect();
    let new = judged.iter().filter(|j| j.verdict == Verdict::New).filter_map(|j| Some((j, j.now.as_ref()?)));
    new.flat_map(|(j, now)| {
        let (apart, fed) = split_fed(&j.key);
        // Of the aside keys alike apart from the providers, the ones fed by the most of the same
        // providers: a key fed by a provider's sibling (the day's sun, the light mix) is another
        // key of its own, not the one this replaces.
        let alike: Vec<_> = aside.iter().filter(|(a, _, _)| *a == apart).collect();
        let best = alike.iter().map(|(_, f, _)| shared(&fed, f)).max().unwrap_or(0);
        alike
            .into_iter()
            .filter(move |(_, f, _)| shared(&fed, f) == best)
            .map(move |(_, _, was)| (j.key.clone(), judge(Some(was), now)))
            .collect::<Vec<_>>()
    })
    .collect()
}

/// How many of the providers in `a` stand in `b` too (each of `b` once).
fn shared(a: &[&str], b: &[&str]) -> usize {
    let mut rest = b.to_vec();
    a.iter().filter(|p| rest.iter().position(|q| q == *p).map(|i| rest.swap_remove(i)).is_some()).count()
}

/// What among scores judged forbids recording them: each worse or failed one, and each new one
/// worse than the aside key it replaces ([`anew`]), shown (a record written then would keep a
/// failure unseen, or drop the keys a failed check hides; a gone or aside key is what
/// recording anew is for).
pub fn unrecordable(judged: &[Judged]) -> Vec<String> {
    let failed = judged.iter().filter(|j| matches!(j.verdict, Verdict::Worse(_) | Verdict::Failed(_))).map(ToString::to_string);
    let worse = anew(judged).into_iter().filter_map(|(k, v)| match v {
        Verdict::Worse(why) => Some(format!("{k}: worse than the key it replaces, fed otherwise ({why})")),
        _ => None,
    });
    failed.chain(worse).collect()
}

/// The failures among scores judged: each worse, failed, gone or aside one, shown.
pub fn failures(judged: &[Judged]) -> Vec<String> {
    let failing = |v: &Verdict| matches!(v, Verdict::Worse(_) | Verdict::Failed(_) | Verdict::Gone | Verdict::Aside);
    judged.iter().filter(|j| failing(&j.verdict)).map(ToString::to_string).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::{Compared, Ideal, NO_SCORE};

    /// A score that compared no element is no score: not checked, not recorded, not 100 %.
    #[test]
    fn a_score_that_compared_nothing_is_no_score() {
        let stored = crate::Stored::new(1, |_| vec![], |_, _| Box::new(()));
        let none = Ideal { outputs: vec![Compared::new("out", &stored)], ..Default::default() };
        let was = vec![Output { name: "out".into(), equal: 3, total: 3, kinds: vec![], changed: vec![] }];
        for w in [None, Some(&was)] {
            let (now, v) = verdict(w, &Ok(none.clone()), false);
            assert!(now.is_none() && matches!(&v, Verdict::Unchecked(why) if why == NO_SCORE), "{v:?}");
        }
        let mut one = Compared::new("out", &stored);
        one.add_any(&[1], &[&[1]]);
        let (now, v) = verdict(None, &Ok(Ideal { equal: 1, total: 1, outputs: vec![one], ..Default::default() }), false);
        assert!(now.is_some() && matches!(v, Verdict::New), "{v:?}");
    }

    /// A new key is judged against the aside key it shares the most providers with, not against
    /// a key fed by a sibling provider (the day's sun beside the light mix): each of two lights'
    /// keys replaces its own, and a feed added to both changes neither's pairing.
    #[test]
    fn a_new_key_replaces_the_aside_key_with_most_providers_alike() {
        let rec = |equal| vec![Output { name: "o".into(), equal, total: 10, kinds: vec![], changed: vec![] }];
        let j = |k: &str, was: Option<usize>, now: Option<usize>, verdict| Judged {
            key: format!("c vs r (cpu; fed by {k})"),
            was: was.map(rec),
            now: now.map(rec),
            verdict,
        };
        let judged = [
            j("a, sun, b", Some(9), None, Verdict::Aside),
            j("a, mix, b", Some(5), None, Verdict::Aside),
            j("a, sun, b, pics", None, Some(9), Verdict::New),
            j("a, mix, b, pics", None, Some(5), Verdict::New),
        ];
        let verdicts = anew(&judged);
        assert_eq!(verdicts.len(), 2, "{verdicts:?}");
        assert!(verdicts.iter().all(|(_, v)| !matches!(v, Verdict::Worse(_))), "{verdicts:?}");
        assert!(unrecordable(&judged).is_empty());
    }

    /// The elements changed from an input stand on the output's line and read back; a line
    /// without them is as before, byte for byte, and only a file holding one has the head line
    /// saying what it is.
    #[test]
    fn what_changed_stands_on_the_line() {
        let plain = "a vs b (x)\thits\t3/4\tunequal=1\n";
        let r = Records::parse(plain).unwrap();
        assert!(r.text().ends_with(plain) && !r.text().contains(CHANGED_HEAD), "{}", r.text());
        let changed = "a vs b (x)\tvalues\t4/4\tchanged=3/4 of over\tchanged=0/4 of under\n";
        let r = Records::parse(changed).unwrap();
        assert_eq!(r.scores.values().next().unwrap()[0].changed, [("over".to_string(), 3, 4), ("under".to_string(), 0, 4)]);
        assert!(r.text().ends_with(changed) && r.text().contains(CHANGED_HEAD), "{}", r.text());
        assert_eq!(Records::parse(&r.text()).unwrap(), r);
    }

    /// An output that changed none of an input's elements fails, recorded or not, with what it
    /// means and what to do: the technique and its reference are both the identity there.
    #[test]
    fn a_score_that_changed_nothing_fails() {
        let stored = crate::Stored::new(1, |_| vec![], |_, _| Box::new(()));
        let mut out = Compared::new("out", &stored);
        out.add_any(&[1, 2], &[&[1, 2]]);
        out.add_changed("in", &[1, 2], &[1, 2]);
        let ideal = Ideal { equal: 2, total: 2, outputs: vec![out.clone()], ..Default::default() };
        for was in [None, Some(&recorded(&ideal))] {
            let (now, v) = verdict(was, &Ok(ideal.clone()), false);
            assert!(now.is_some() && matches!(&v, Verdict::Failed(why) if why.contains("changed=0/2 of in") && why.contains("did nothing on the probe") && why.contains("knob values that do something")), "{v:?}");
        }
        out.add_changed("in", &[1, 2], &[1, 3]);
        let (_, v) = verdict(None, &Ok(Ideal { equal: 2, total: 2, outputs: vec![out], ..Default::default() }), false);
        assert!(matches!(v, Verdict::New), "{v:?}");
    }

    /// A sample with fewer elements, all of them equal, is worse than the record: lost coverage
    /// is seen; more elements, all equal, are equal to it.
    #[test]
    fn fewer_elements_compared_than_recorded_is_worse() {
        let out = |equal, total| vec![Output { name: "out".into(), equal, total, kinds: vec![], changed: vec![] }];
        let v = judge(Some(&out(4, 4)), &out(2, 2));
        assert!(matches!(&v, Verdict::Worse(why) if why.contains("2 elements compared, was 4")), "{v:?}");
        assert_eq!(judge(Some(&out(4, 4)), &out(4, 4)), Verdict::Equal);
        assert_eq!(judge(Some(&out(4, 4)), &out(8, 8)), Verdict::Equal);
    }

    /// The distance from the truth is judged by its largest steps alone: farther is worse,
    /// nearer better, and its elements are never counted as off from the contract.
    #[test]
    fn the_truth_is_judged_by_its_largest_steps() {
        let out = |largest: u64, count| {
            let mut by = vec![0; (u64::BITS - largest.leading_zeros()) as usize + 1];
            *by.last_mut().unwrap() = count;
            let truth = Kind { name: crate::check::TRUTH.into(), count, steps: Some((largest, by)) };
            vec![Output { name: "out".into(), equal: 4, total: 4, kinds: vec![truth], changed: vec![] }]
        };
        assert_eq!(judge(Some(&out(2, 1)), &out(2, 4)), Verdict::Equal);
        assert!(matches!(&judge(Some(&out(2, 4)), &out(3, 4)), Verdict::Worse(why) if why.contains("`truth` largest 3 steps, was 2")));
        assert!(matches!(judge(Some(&out(2, 4)), &out(1, 4)), Verdict::Better(_)));
        assert_eq!(out(5, 4)[0].off(1), 0);
    }
}
