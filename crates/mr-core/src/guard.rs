//! The guard: a score is judged against the last one recorded for the same key, with no fixed
//! floor and no tolerance. A worse one fails nothing: it is said, out of the test that found it
//! ([`tell_worse`]), and may be recorded, the record's diff then saying it. What a check no
//! longer compares fails ([`Verdict::Lost`], [`Verdict::Gone`]) until recorded anew.
//! A key is what was checked: the component, its reference, the API and
//! device it ran on (with the device's own name where results may differ by device in
//! rounding), the mode of each knob declaring modes, the regions sampled, the corner cases the
//! reference was set to (the component's policy, [`crate::Cases`]), the variant of its code
//! that ran (what it lacks of what its ports' types declare: [`crate::check::Score::variant`]); a knob trading quality is therefore another key, and a
//! trade not worse. Nothing of what fed its inputs is in it: a check is its name, its
//! inputs the sequence the check derives from that name and the type's declared inputs
//! ([`crate::check`]), so a provider added, changed or removed renames no key and adds none. It
//! may change a key's score, judged against the record as any change is.
//!
//! A score its check could not make is a failure ([`Verdict::Failed`], with the error's text)
//! unless what it needed cannot be reached on this machine ([`crate::check::Unscored`]: not
//! checked, [`Verdict::Unchecked`]). A recorded key that a component which ran no longer gives
//! is a failure ([`Verdict::Gone`]: record anew), unless a score of it at the key's placement
//! was not checked, or it names a part the library judging states nowhere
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
//! identity may be what the setting means, and but of a reference against itself, which may be
//! the identity by its type's meaning: [`verdict`]). A score at an end of a knob's range
//! ([`crate::check::Score::extreme`]) says the knob's value there, `at=VALUE` after EQUAL/TOTAL
//! (a file holding one says so in its head): one recorded at another value, the range having
//! changed, is no record of it. It fails beyond the loss its component states
//! ([`beyond_loss`]: exact where it states none, no wrong element where it states rounding),
//! and any score fails whose check found what remains changed where a part of an output was
//! withheld ([`crate::check::Ideal::withheld`]), recorded or not. It is written only when asked
//! ([`Records::take`], then [`Records::write`] of the components asked); judging never writes.
//! After an output of a component that needs time to settle comes a line of the same key and
//! output, `settling=N frames` and the means over its ranges of frames
//! ([`crate::check::settling`]): never judged, one other than recorded is said beside the verdict.
//!
//! Worse, per output: fewer elements equal; a kind of difference not recorded; a kind in steps
//! reaching further; or more elements at least so far off, for any distance of one step or
//! more, where a kind without steps (a wrong cell) is further off than any number of steps (a
//! share each, of all elements compared). So an element going from a wrong cell to one
//! rounding step off is better, from one step to three is worse; between kinds without steps
//! no order is made. An output no longer compared, or with fewer elements compared, is lost,
//! whatever its shares. The kind `truth` ([`crate::check::TRUTH`]: the distance from the truth a
//! reference gives beside its contract) is judged by its largest steps alone, and is never a
//! loss beyond a stated bound. After those stands, for an output made to come nearer to an input's
//! truth ([`crate::check::Towards`]), `towards=MEAN from BEFORE of INPUT`: its mean distance from that
//! truth in steps, and the input's own; farther than recorded is worse, whatever is equal to the
//! reference.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crate::check::{Ideal, Score, TRUTH, settling::{self, Settled}};

/// Where the record of node scores lives, from the repository's root: a directory holding a
/// file per component.
pub const NODE_SCORES: &str = "records/node-scores";

/// One output's score as recorded: equal elements of all, and each kind of difference with
/// how many elements differ so and, for a kind in steps, the largest.
#[derive(Clone, Debug, PartialEq)]
pub struct Output {
    /// The output's name.
    pub name: String,
    /// The elements equal to the reference's.
    pub equal: usize,
    /// The elements compared.
    pub total: usize,
    /// Of a score at an end of a knob's range, the knob's value there
    /// ([`crate::check::Score::extreme`]).
    pub at: Option<f64>,
    /// The kinds of difference of the others.
    pub kinds: Vec<Kind>,
    /// Per input of the output's type and item count: (input, elements differing bit for bit
    /// from the input's, elements compared) ([`crate::check::Changed`]).
    pub changed: Vec<(String, usize, usize)>,
    /// Per input whose truth it is made to come nearer to: (input, its own mean distance from it in
    /// steps, the input's) ([`crate::check::Towards`]).
    pub towards: Vec<(String, u64, u64)>,
    /// Of a component that needs time to settle, how it came to it, on a line of its own beside
    /// the output's; a measurement: never judged ([`crate::check::settling`]).
    pub settled: Option<Settled>,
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
    /// Worse in what is said, all compared that was: said, never a failure.
    Worse(String),
    /// An output recorded is compared no more, or fewer of its elements are (what is worse
    /// besides said with it): a failure until recorded anew.
    Lost(String),
    /// Not checked: what it needs cannot be reached on this machine (a device that cannot be
    /// opened or lacks a capability the code declares): reported, not judged.
    Unchecked(String),
    /// Refused (its metadata, its reference, every structure of it) or a run failed, why said: a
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
    /// What the score is, against the record.
    pub verdict: Verdict,
    /// Where it differs by more rounding steps than its component states, that difference,
    /// said with the verdict and never failing it: a test measures ([`beyond`]).
    pub beyond: Option<String>,
    /// The precision its component states for the values it ran at, where that is of rounding
    /// ([`stated`]): said with the verdict.
    pub stated: Option<String>,
    /// The answers its component gives to a corner case otherwise than it states
    /// ([`Score::otherwise`]): said with the verdict and told as a worse score is
    /// ([`tell_worse`]), never failing it.
    pub otherwise: Option<String>,
    /// What else is said with the verdict, no key of its own: the corner cases left untested
    /// ([`Score::untested`]), the inputs not fed inside a region
    /// at its placement ([`Score::unfed`]), the outputs compared with nothing
    /// ([`Score::uncompared`]).
    pub beside: Vec<String>,
}

impl std::fmt::Display for Judged {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let shown = |r: &Option<Recorded>| r.as_ref().map_or("-".to_string(), |r| r.iter().map(|o| line(o).replace('\t', " ")).collect::<Vec<_>>().join("; "));
        let said = match &self.verdict {
            Verdict::New => format!("{}: no record yet; now {}", self.key, shown(&self.now)),
            Verdict::Equal => format!("{}: equal to the record", self.key),
            Verdict::Better(why) => format!("{}: better ({why}); recorded {}; now {}", self.key, shown(&self.was), shown(&self.now)),
            Verdict::Worse(why) => format!("{}: worse ({why}); recorded {}; now {}", self.key, shown(&self.was), shown(&self.now)),
            Verdict::Lost(why) => format!("{}: compares less than recorded ({why}); recorded {}; now {}", self.key, shown(&self.was), shown(&self.now)),
            Verdict::Unchecked(why) => format!("{}: not checked: {why}", self.key),
            Verdict::Failed(why) => format!("{}: failed: {why}", self.key),
            Verdict::Gone => format!("{}: gone: {} ran and no longer gives this key: record anew; recorded {}", self.key, component_of(&self.key), shown(&self.was)),
        };
        write!(f, "{said}")?;
        match (&self.beyond, &self.stated) {
            (Some(why), _) => write!(f, "; measured, not failed: {why}")?,
            (None, Some(stated)) => write!(f, "; {stated}")?,
            (None, None) => {}
        }
        self.otherwise.iter().chain(&self.beside).try_for_each(|what| write!(f, "; {what}"))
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

/// How a part of its type is lacking of a port, as the words of a key say it (`PORT gives no
/// PART`): of an output, not given, or of an input, not held.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Lacking {
    /// An output's value does not give the part.
    NotGiven,
    /// An input's value does not hold it.
    NotHeld,
}

impl Lacking {
    /// Between the port's name and the part's.
    fn between(self) -> &'static str {
        match self {
            Lacking::NotGiven => " gives no ",
            Lacking::NotHeld => " holds no ",
        }
    }
    /// The words for `part` of port `port`.
    pub(crate) fn said(self, port: &str, part: &str) -> String {
        format!("{port}{}{part}", self.between())
    }
    /// How `words` ([`Lacking::said`]) say a part is lacking, and the part; none for other words.
    fn read(words: &str) -> Option<(Lacking, &str)> {
        [Lacking::NotGiven, Lacking::NotHeld].into_iter().find_map(|l| Some((l, words.split_once(l.between())?.1)))
    }
}

/// What a run checked, by which a recorded key no score gives now is judged gone or not one
/// this run could have given.
#[derive(Clone, Debug, Default)]
pub struct Checked {
    /// Each component that ran, with the placements where a score of it was not checked for
    /// what cannot be reached here (`-`: none checked anywhere), which hide what keys it would
    /// have given there (a failed score hides nothing: it is a failure itself).
    pub unchecked: BTreeMap<String, BTreeSet<String>>,
    /// Of each placement, the devices its checked scores ran on (as a key writes them): a key
    /// recorded on another device is not one this run could have given.
    pub devices: BTreeMap<String, BTreeSet<String>>,
    /// The parts the types of the library's ports state, by how a key may say them lacking (of
    /// outputs not given, of inputs not held); `None`: no library known. A key saying another
    /// (`hits gives no mark`: the tests' build states one more) is of another library, not one
    /// this run could have given.
    pub parts: Option<BTreeSet<(Lacking, String)>>,
}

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
            let unchecked = self.unchecked.entry(s.component.clone()).or_default();
            match &s.outcome {
                Err(e) if e.unreachable => {
                    unchecked.insert(s.placement.clone());
                }
                Err(_) => {}
                Ok(i) => {
                    self.devices.entry(s.placement.clone()).or_default().insert(i.devices.iter().map(|d| format!("; {d}")).collect());
                }
            }
        }
    }

    /// Adds that component `name` ran, whether or not it gave a score.
    pub fn ran(&mut self, name: &str) {
        self.unchecked.entry(name.to_string()).or_default();
    }

    /// Knows the parts the types of `lib` state, so a key of another library is told.
    pub(crate) fn knowing(mut self, lib: &crate::Library) -> Checked {
        let mut parts = BTreeSet::new();
        for c in lib.components().iter().filter_map(|(n, _)| lib.component(n)) {
            for (lacking, ports) in [(Lacking::NotGiven, &c.outputs), (Lacking::NotHeld, &c.inputs)] {
                let of = ports.iter().filter_map(|p| p.parts.as_ref()).flat_map(|p| p.parts);
                parts.extend(of.map(|t| (lacking, t.name.to_string())));
            }
        }
        self.parts = Some(parts);
        self
    }

    /// Whether key `key` says a part lacking ([`Lacking`]) that the known library's types do not
    /// state.
    fn of_another_library(&self, key: &str) -> bool {
        let inside = key.split_once(" (").map_or("", |(_, r)| r.strip_suffix(')').unwrap_or(r));
        let mut said = inside.split("; ").filter_map(Lacking::read);
        self.parts.as_ref().is_some_and(|known| said.any(|(l, p)| !known.contains(&(l, p.to_string()))))
    }

    /// Whether recorded key `key`, given by no score now, is judged (gone): of this library,
    /// its component ran, no
    /// score of it at the key's placement went unchecked, and the key was recorded on devices
    /// the placement ran on now (where no score of the placement was checked, on any).
    pub(crate) fn judges(&self, key: &str) -> bool {
        let placement = placement_of(key);
        let here = || {
            let after = key.split_once(" (").map_or("", |(_, r)| &r[placement.len()..]);
            self.devices.get(placement).is_none_or(|ran| ran.iter().any(|d| after.strip_prefix(d.as_str()).is_some_and(|rest| rest.starts_with([';', ')']))))
        };
        self.unchecked.get(component_of(key)).is_some_and(|u| !u.contains("-") && !u.contains(placement)) && here() && !self.of_another_library(key)
    }
}

/// A score's outcome as recorded, if it is recorded, and judged against the record `was`: one
/// that compared no element is no score, not checked (as the fuzz counts it), never recorded;
/// one whose outputs changed where a part was withheld fails ([`Ideal::withheld`]).
/// With `identity` an output that changed none of an input's elements may stand
/// (a score at an end of a knob's range, [`crate::check::Score::end`], where giving the input
/// back may be what the setting means; the reference judges it; or a reference's score against
/// itself, the ideal of whose type may be what it is given).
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

/// Why score `s` fails by the loss its component states against its reference alone, whatever is
/// recorded, if it does (so an end of a knob's range fails, [`crate::check::Score::extreme`]):
/// stating none ([`crate::Loss::None`]), every element is to be equal; stating rounding, none to
/// differ by a kind without steps (a difference beyond its bound is said, never failed:
/// [`beyond`]); lossy by design, none fails. A check failing otherwise fails here too, but that an
/// output may give its input back ([`verdict`]).
pub fn beyond_loss(lib: &crate::Library, s: &Score) -> Option<String> {
    let scored = match verdict(None, &s.outcome, true) {
        (_, Verdict::Failed(why)) => return Some(why),
        (scored, _) => scored?,
    };
    let loss = lib.component(&s.component).map_or(crate::Loss::None, |c| c.loss);
    let (stated, off): (_, Vec<String>) = match loss {
        crate::Loss::None => ("none", scored.iter().filter(|o| o.equal < o.total).map(|o| format!("{} {}/{} equal", o.name, o.equal, o.total)).collect()),
        crate::Loss::Rounding(_) | crate::Loss::RoundingAt(..) => {
            let wrong = |o: &Output| o.kinds.iter().filter(|k| k.name != TRUTH && k.steps.is_none()).map(|k| format!("{} `{}` {}", o.name, k.name, k.count)).collect::<Vec<_>>();
            ("rounding", scored.iter().flat_map(wrong).collect())
        }
        crate::Loss::Design => return None,
    };
    (!off.is_empty()).then(|| format!("beyond its stated loss, {stated}: {}", off.join(", ")))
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

/// An ideal-ness as recorded (at an end of a knob's range, without the value there).
pub fn recorded(i: &Ideal) -> Recorded {
    i.outputs
        .iter()
        .map(|c| Output {
            name: c.output.clone(),
            equal: c.equal,
            total: c.total,
            at: None,
            kinds: c.kinds.iter().map(|k| Kind { name: k.name.to_string(), count: k.count, steps: k.largest.map(|l| (l, k.steps.clone())) }).collect(),
            changed: c.changed.iter().map(|d| (d.input.clone(), d.count, d.total)).collect(),
            towards: c.towards.iter().map(|t| (t.input.clone(), t.means().0, t.means().1)).collect(),
            settled: c.settled.clone(),
        })
        .collect()
}

/// Whether `a` of `n` is a smaller share than `b` of `m` (nothing of nothing is no share).
fn less(a: usize, n: usize, b: usize, m: usize) -> bool {
    (a as u128) * (m.max(1) as u128) < (b as u128) * (n.max(1) as u128)
}

/// Judges score `now` against `was`, the record of its key: fewer elements compared than
/// recorded is lost coverage whatever their shares ([`Verdict::Lost`]).
pub fn judge(was: Option<&Recorded>, now: &Recorded) -> Verdict {
    let Some(was) = was else { return Verdict::New };
    let (mut lost, mut worse, mut better) = (vec![], vec![], vec![]);
    for w in was {
        let Some(n) = now.iter().find(|n| n.name == w.name) else {
            lost.push(format!("{}: no longer compared", w.name));
            continue;
        };
        if n.total < w.total {
            lost.push(format!("{}: {} elements compared, was {}", w.name, n.total, w.total));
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
        for (input, was, _) in &w.towards {
            match n.towards.iter().find(|(i, ..)| i == input) {
                None => lost.push(format!("{}: no longer measured against the truth of `{input}`", w.name)),
                Some((_, now, _)) if now != was => {
                    let said = format!("{}: {now} steps from the truth of `{input}` in the mean, was {was}", w.name);
                    if now > was { worse.push(said) } else { better.push(said) }
                }
                Some(_) => {}
            }
        }
        for (input, ..) in n.towards.iter().filter(|(i, ..)| !w.towards.iter().any(|(j, ..)| i == j)) {
            better.push(format!("{}: newly measured against the truth of `{input}`", w.name));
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
    if !lost.is_empty() {
        return Verdict::Lost([lost, worse].concat().join(", "));
    }
    match (worse.is_empty(), better.is_empty()) {
        (false, _) => Verdict::Worse(worse.join(", ")),
        (true, false) => Verdict::Better(better.join(", ")),
        (true, true) => Verdict::Equal,
    }
}

/// The record: the last score kept per key.
#[derive(Clone, Debug, Default, PartialEq)]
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

/// Reads the record at `path`, a file or a directory of `COMPONENT.txt` files ([`write_per_component`]'s
/// twin): each file is parsed by `parse` and holds lines of the component its stem names alone
/// (`components` of what it parsed), and the files merge by `merge`; none there is an empty record.
pub(crate) fn read_per_component<T: Default>(
    path: &Path,
    parse: fn(&str) -> Result<T, String>,
    components: impl Fn(&T) -> BTreeSet<String>,
    merge: impl Fn(&mut T, T),
) -> Result<T, String> {
    let at = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
    if !path.is_dir() {
        return match std::fs::read_to_string(path) {
            Ok(text) => parse(&text).map_err(|e| format!("{}: {e}", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(T::default()),
            Err(e) => Err(at(path, e)),
        };
    }
    let mut all = T::default();
    for file in files(path)? {
        let text = std::fs::read_to_string(&file).map_err(|e| at(&file, e))?;
        let own = parse(&text).map_err(|e| format!("{}: {e}", file.display()))?;
        let stem = file.file_stem().and_then(|s| s.to_str()).unwrap_or_default();
        if let Some(c) = components(&own).into_iter().find(|c| c != stem) {
            return Err(format!("{}: a line of another component: {c}", file.display()));
        }
        merge(&mut all, own);
    }
    Ok(all)
}

/// An output's line without its key.
pub fn line(o: &Output) -> String {
    let mut s = format!("{}\t{}/{}", o.name, o.equal, o.total);
    if let Some(at) = o.at {
        s += &format!("\t{AT}{at}");
    }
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
    for (input, mean, before) in &o.towards {
        s += &format!("\t{TOWARDS}{mean} from {before} of {input}");
    }
    s
}

/// What starts the field of the value of the knob whose end a score is of ([`Output::at`]).
const AT: &str = "at=";

/// The comment line a record holding a field of [`AT`] adds to its head.
const AT_HEAD: &str = "# at=VALUE: the score of an end of a knob's range (`KNOB lowest`, `KNOB highest` in its key), the knob at VALUE; one at another VALUE is no record of it.\n";

/// What starts a field of the elements changed from an input ([`Output::changed`]).
const CHANGED: &str = "changed=";

/// The comment line a record holding a field of [`CHANGED`] adds to its head.
const CHANGED_HEAD: &str = "# changed=N/TOTAL of INPUT: of TOTAL values of the output, N differ bit for bit from those of its input INPUT (of the output's type and item count; one field per such input); 0 fails the check.\n";

/// What starts a field of the distance from an input's truth ([`Output::towards`]).
const TOWARDS: &str = "towards=";

/// The comment line a record holding a field of [`TOWARDS`] adds to its head.
const TOWARDS_HEAD: &str = "# towards=MEAN from BEFORE of INPUT: the output is made to come nearer to the truth of its input INPUT; its mean distance from that truth in steps, and the input's own (doing nothing: the same; the truth: 0).\n";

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
            if let [key, name, said @ ..] = fields.as_slice()
                && said.first().is_some_and(|s| s.starts_with(settling::SETTLING))
            {
                let of = records.scores.get_mut(*key).and_then(|r| r.iter_mut().rfind(|o| o.name == *name));
                let of = of.ok_or_else(|| bad("how an output settled, without its score before it"))?;
                of.settled = Some(Settled::read(name, said).ok_or_else(|| bad("not how an output settled"))?);
                continue;
            }
            let [key, name, share, kinds @ ..] = fields.as_slice() else { return Err(bad("fewer than three fields")) };
            let (equal, total) = share.split_once('/').ok_or_else(|| bad("no EQUAL/TOTAL"))?;
            let number = |s: &str| s.trim().parse::<usize>().map_err(|_| bad("not a number"));
            let mut out = Output { name: name.to_string(), equal: number(equal)?, total: number(total)?, at: None, kinds: vec![], changed: vec![], towards: vec![], settled: None };
            for k in kinds {
                if let Some(value) = k.strip_prefix(AT) {
                    let value = value.parse::<f64>().ok().filter(|v| v.is_finite());
                    out.at = Some(value.ok_or_else(|| bad("not a knob's value"))?);
                    continue;
                }
                if let Some(rest) = k.strip_prefix(CHANGED) {
                    let (share, input) = rest.split_once(" of ").ok_or_else(|| bad("a change without `of`"))?;
                    let (n, total) = share.split_once('/').ok_or_else(|| bad("a change without N/TOTAL"))?;
                    out.changed.push((input.to_string(), number(n)?, number(total)?));
                    continue;
                }
                if let Some(rest) = k.strip_prefix(TOWARDS) {
                    let (means, input) = rest.split_once(" of ").ok_or_else(|| bad("a distance without `of`"))?;
                    let (mean, before) = means.split_once(" from ").ok_or_else(|| bad("a distance without MEAN from BEFORE"))?;
                    let steps = |s: &str| s.parse::<u64>().map_err(|_| bad("not a number"));
                    out.towards.push((input.to_string(), steps(mean)?, steps(before)?));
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
    /// holding one component's keys); none there is an empty record ([`read_per_component`]).
    pub fn load(path: &std::path::Path) -> Result<Records, String> {
        let components = |r: &Records| r.scores.keys().map(|k| component_of(k).to_string()).collect();
        read_per_component(path, Records::parse, components, |all, own| all.scores.extend(own.scores))
    }

    /// The keys of `component` alone.
    pub fn of(&self, component: &str) -> Records {
        let mine = |k: &String| component_of(k) == component;
        Records { scores: self.scores.iter().filter(|(k, _)| mine(k)).map(|(k, v)| (k.clone(), v.clone())).collect() }
    }

    /// The outputs recorded of `component` with their keys, but for those at the ends of its
    /// knobs' ranges ([`Output::at`]): how far off it is as it is mostly set.
    pub fn but_ends<'a>(&'a self, component: &'a str) -> impl Iterator<Item = (&'a String, &'a Output)> + 'a {
        let mine = self.scores.iter().filter(move |(k, _)| component_of(k) == component);
        mine.flat_map(|(k, r)| r.iter().map(move |o| (k, o))).filter(|(_, o)| o.at.is_none())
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
        let mut s = String::from("# Scores recorded by the guard: KEY, OUTPUT, EQUAL/TOTAL, KIND=COUNT[ largest STEPS by N0,N1,...]..., tab-separated.\n# Written only when asked (`multirenderer scores record`); a later score of a key is judged against it.\n");
        if self.scores.values().flatten().any(|o| o.at.is_some()) {
            s += AT_HEAD;
        }
        if self.scores.values().flatten().any(|o| !o.changed.is_empty()) {
            s += CHANGED_HEAD;
        }
        if self.scores.values().flatten().any(|o| o.settled.is_some()) {
            s += settling::HEAD;
        }
        if self.scores.values().flatten().any(|o| !o.towards.is_empty()) {
            s += TOWARDS_HEAD;
        }
        for (key, outputs) in &self.scores {
            for o in outputs {
                s += &format!("{key}\t{}\n", line(o));
                if let Some(settled) = &o.settled {
                    s += &format!("{key}\t{}\t{settled}\n", o.name);
                }
            }
        }
        s
    }

    /// Judges each score against the record of its key, and each recorded key of a component
    /// that ran and no score gives now: [`Verdict::Gone`] (see [`Checked`]).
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
                // One recorded at another value of the knob is of another range: no record of it.
                let was = self.scores.get(&key).filter(|w| w.iter().all(|o| o.at == s.extreme)).cloned();
                let (now, verdict) = verdict(was.as_ref(), &s.outcome, s.end || s.component == s.reference);
                let now = now.map(|r| r.into_iter().map(|o| Output { at: s.extreme, ..o }).collect());
                let verdict = s.extreme.and_then(|_| beyond_loss(lib, s)).map_or(verdict, Verdict::Failed);
                let unfed = s.unfed.iter().map(|(i, r)| format!("{i} inside {r}")).collect::<Vec<_>>();
                let uncompared = s.uncompared.iter().map(|o| format!("`{o}`")).collect::<Vec<_>>();
                let listed = |what: &str, all: Vec<String>| (!all.is_empty()).then(|| format!("{what}: {}", all.join(", ")));
                let beside = [
                    crate::check::not_fully_tested(&s.untested),
                    listed("not fed here, no way making it having code here", unfed),
                    listed("compared with nothing, the reference not giving it", uncompared),
                ];
                let beside = beside.into_iter().flatten().chain(settled_otherwise(was.as_ref(), now.as_ref())).collect();
                Judged { key, now, was, verdict, beyond: beyond(lib, s), stated: stated(lib, s), otherwise: s.otherwise(), beside }
            })
            .collect();
        let mut checked = Checked::of(scores).knowing(lib);
        for name in ran {
            checked.ran(name);
        }
        let given: BTreeSet<String> = judged.iter().map(|j| j.key.clone()).collect();
        for (key, was) in self.scores.iter().filter(|(k, _)| !given.contains(*k) && checked.judges(k)) {
            judged.push(Judged { key: key.clone(), now: None, was: Some(was.clone()), verdict: Verdict::Gone, beyond: None, stated: None, otherwise: None, beside: vec![] });
        }
        judged
    }

    /// Records what was judged of the components `only` (all when none) into directory `dir`
    /// ([`Records::take`], [`Records::write`]); the keys dropped, gone now. While one judged
    /// failed ([`unrecordable`]) nothing is taken nor written, and those are said.
    pub fn record(&mut self, judged: &[Judged], dir: &Path, only: Option<&[&str]>) -> Result<Vec<String>, String> {
        let refused = unrecordable(judged);
        if !refused.is_empty() {
            return Err(format!("nothing recorded: {} scores failed:\n{}", refused.len(), refused.join("\n")));
        }
        self.take(judged);
        self.write(dir, only)?;
        Ok(judged.iter().filter(|j| j.verdict == Verdict::Gone).map(|j| j.key.clone()).collect())
    }

    /// Records the scores judged, the worse and those comparing less among them; a failed one
    /// leaves its record as it was; a gone key is dropped (recorded anew: its component's keys
    /// now are new); keys not judged now (a device not reached here, a component not run) stay.
    pub fn take(&mut self, judged: &[Judged]) {
        for j in judged {
            match (&j.verdict, &j.now) {
                (Verdict::New | Verdict::Better(_) | Verdict::Equal | Verdict::Worse(_) | Verdict::Lost(_), Some(now)) => {
                    self.scores.insert(j.key.clone(), now.clone());
                }
                (Verdict::Gone, _) => {
                    self.scores.remove(&j.key);
                }
                _ => {}
            }
        }
    }
}

/// How each output of `now` settled, where the record `was` says otherwise or nothing: said beside
/// the verdict, which it never changes.
fn settled_otherwise(was: Option<&Recorded>, now: Option<&Recorded>) -> Vec<String> {
    let said = |s: Option<&Settled>| s.map_or("nothing".to_string(), |s| s.to_string().replace('\t', " "));
    let all = now.into_iter().flatten().filter_map(|o| {
        let recorded = was.and_then(|w| w.iter().find(|w| w.name == o.name)).and_then(|w| w.settled.as_ref());
        (recorded != o.settled.as_ref()).then(|| format!("{} {} (recorded: {})", o.name, said(o.settled.as_ref()), said(recorded)))
    });
    all.collect()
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

/// The device score `s` ran on, as the placement names it ([`crate::check::Place::shown`]:
/// `API on DEVICE`), and what its component states of it there, made as it was
/// ([`crate::Loss::stated_at`]); `None` where it states no rounding.
fn stated_steps<'a>(lib: &crate::Library, s: &'a Score) -> Option<(&'a str, crate::StatedSteps)> {
    let device = s.placement.rsplit_once(" on ").map_or(s.placement.as_str(), |(_, d)| d);
    Some((device, lib.component(&s.component)?.loss.stated_at(device, &s.departs)?))
}

/// The precision a component stating rounding states for the values score `s` ran at, or that it
/// states none there, in words; `None` for any other loss or where no score was made.
pub fn stated(lib: &crate::Library, s: &Score) -> Option<String> {
    s.outcome.as_ref().ok()?;
    let (device, stated) = stated_steps(lib, s)?;
    let at = stated.departs.map_or(String::new(), |d| format!(" {d}"));
    Some(stated.steps.map_or(format!("no bound stated on {device}{at}"), |n| format!("stated {n} on {device}{at}")))
}

/// Where score `s` of a component stating rounding differs by more steps than it states for the
/// device and the values `s` ran at ([`stated`]; none stated there: 0), why, said beside the
/// verdict ([`Judged::beyond`]), never a failure: a test measures; `None` within it, or for any
/// other loss.
pub fn beyond(lib: &crate::Library, s: &Score) -> Option<String> {
    let bound = stated_steps(lib, s)?.1.steps;
    let Ok(ideal) = &s.outcome else { return None };
    // A kind without steps is beyond any bound; [`beyond_loss`] says it apart, a score counts it.
    let far: Vec<String> = ideal
        .outputs
        .iter()
        .flat_map(|o| o.beyond(bound.unwrap_or(0)).filter_map(move |k| Some((&o.output, k.name, k.largest?))))
        .map(|(output, kind, largest)| format!("{output} `{kind}` largest {largest} steps"))
        .collect();
    (!far.is_empty()).then(|| format!("rounding beyond its stated bound ({}): {}", stated(lib, s).unwrap_or_default(), far.join(", ")))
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

/// What among scores judged forbids recording them: each failed one, shown (a record
/// written then would keep a failure unseen, or drop the keys a failed check hides; a gone key
/// and one comparing less are what recording anew is for, and a worse score recorded is said
/// by the record's diff).
pub fn unrecordable(judged: &[Judged]) -> Vec<String> {
    judged.iter().filter(|j| matches!(j.verdict, Verdict::Failed(_))).map(ToString::to_string).collect()
}

/// The failures among scores judged: each failed, gone or comparing less than
/// recorded, shown.
pub fn failures(judged: &[Judged]) -> Vec<String> {
    let failing = |v: &Verdict| matches!(v, Verdict::Lost(_) | Verdict::Failed(_) | Verdict::Gone);
    judged.iter().filter(|j| failing(&j.verdict)).map(ToString::to_string).collect()
}

/// What leads each worse score's line of [`tell_worse`] (`scripts/check.py` gathers them by it).
pub const WORSE: &str = "worse than recorded: ";

/// What leads its line of each score whose component answers a corner case otherwise than it states
/// ([`Judged::otherwise`]), gathered alike.
pub const OTHERWISE: &str = "otherwise than stated: ";

/// The worse among scores judged, a line each: the key, what is worse, the score recorded and
/// the one now. They fail nothing.
pub fn worse(judged: &[Judged]) -> Vec<String> {
    judged.iter().filter(|j| matches!(j.verdict, Verdict::Worse(_))).map(|j| format!("{WORSE}{j}")).collect()
}

/// The scores judged whose component answers a corner case otherwise than it states, a line each.
/// They fail nothing.
pub fn otherwise(judged: &[Judged]) -> Vec<String> {
    judged.iter().filter(|j| j.otherwise.is_some()).map(|j| format!("{OTHERWISE}{j}")).collect()
}

/// Says the worse among scores judged ([`worse`]) and those of a corner case answered otherwise
/// than stated ([`otherwise`]) out of the test that judged them: written to
/// the standard output itself, which the test harness does not capture as it does what `println!`
/// says, so it is seen though the test passes.
pub fn tell_worse(judged: &[Judged]) {
    use std::io::Write;
    let lines = [worse(judged), otherwise(judged)].concat();
    if !lines.is_empty() {
        // From a line of its own: the harness may stand within one.
        let _ = std::io::stdout().lock().write_all(format!("\n{}\n", lines.join("\n")).as_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::{Compared, Ideal, NO_SCORE};

    /// A score that compared no element is no score: not checked, not recorded, not 100 %.
    #[test]
    fn a_score_that_compared_nothing_is_no_score() {
        let stored = crate::Stored::new(1, |_| vec![], |_, _, _| Box::new(()));
        let none = Ideal { outputs: vec![Compared::new("out", &stored)], ..Default::default() };
        let was = vec![Output { name: "out".into(), equal: 3, total: 3, at: None, kinds: vec![], changed: vec![], towards: vec![], settled: None }];
        for w in [None, Some(&was)] {
            let (now, v) = verdict(w, &Ok(none.clone()), false);
            assert!(now.is_none() && matches!(&v, Verdict::Unchecked(why) if why == NO_SCORE), "{v:?}");
        }
        let mut one = Compared::new("out", &stored);
        one.add_any(&[1], &[&[1]]);
        let (now, v) = verdict(None, &Ok(Ideal { equal: 1, total: 1, outputs: vec![one], ..Default::default() }), false);
        assert!(now.is_some() && matches!(v, Verdict::New), "{v:?}");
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

    /// The distance from an input's truth stands on the line and reads back, only a file holding one
    /// having the head line saying what it is; farther than recorded is worse, nearer better, and
    /// one measured no more is lost.
    #[test]
    fn the_distance_from_an_inputs_truth_stands_on_the_line_and_is_judged() {
        let plain = "a vs b (x)\tvalues\t4/4\n";
        let at = |mean: u64| format!("a vs b (x)\tvalues\t4/4\ttowards={mean} from 70 of over\n");
        let read = |text: &str| Records::parse(text).unwrap().scores.into_values().next().unwrap();
        let r = Records::parse(&at(50)).unwrap();
        assert_eq!(read(&at(50))[0].towards, [("over".to_string(), 50, 70)]);
        assert!(r.text().ends_with(&at(50)) && r.text().contains(TOWARDS_HEAD), "{}", r.text());
        assert_eq!(Records::parse(&r.text()).unwrap(), r);
        assert!(!Records::parse(plain).unwrap().text().contains(TOWARDS_HEAD));
        assert_eq!(judge(Some(&read(&at(50))), &read(&at(50))), Verdict::Equal);
        assert!(matches!(judge(Some(&read(&at(50))), &read(&at(51))), Verdict::Worse(why) if why.contains("51 steps from the truth of `over` in the mean, was 50")));
        assert!(matches!(judge(Some(&read(&at(50))), &read(&at(49))), Verdict::Better(_)));
        assert!(matches!(judge(Some(&read(&at(50))), &read(plain)), Verdict::Lost(_)));
    }

    /// The value of a knob at the end of its range stands on the line and reads back, only a file
    /// holding one having the head line saying what it is; one that is no number is refused. Who
    /// asks what a component gives but at its knobs' ends is not told it.
    #[test]
    fn the_value_at_a_knobs_end_stands_on_the_line() {
        let plain = "a vs b (x)\tout\t4/4\n";
        let r = Records::parse(plain).unwrap();
        assert!(r.text().ends_with(plain) && !r.text().contains(AT_HEAD), "{}", r.text());
        let end = "a vs b (x; reach highest)\tout\t3/4\tat=0.1\twrong=1\n";
        let r = Records::parse(&format!("{plain}{end}")).unwrap();
        assert!(r.text().ends_with(&format!("{plain}{end}")) && r.text().contains(AT_HEAD), "{}", r.text());
        assert_eq!(Records::parse(&r.text()).unwrap(), r);
        for refused in ["at=x", "at=", "at=NaN"] {
            assert!(Records::parse(&end.replace("at=0.1", refused)).is_err_and(|e| e.contains("not a knob's value")), "{refused}");
        }
        let told: Vec<(&str, usize)> = r.but_ends("a").map(|(k, o)| (k.as_str(), o.equal)).collect();
        assert_eq!(told, [("a vs b (x)", 4)]);
    }

    /// An output that changed none of an input's elements fails, recorded or not, with what it
    /// means and what to do: the technique and its reference are both the identity there.
    #[test]
    fn a_score_that_changed_nothing_fails() {
        let stored = crate::Stored::new(1, |_| vec![], |_, _, _| Box::new(()));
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

    /// A sample with fewer elements, all of them equal, or without an output recorded, is lost
    /// coverage, which fails where a lower share alone does not, the lower share said with it;
    /// more elements, all equal, are equal to the record.
    #[test]
    fn fewer_elements_compared_than_recorded_fails() {
        let out = |equal, total| vec![Output { name: "out".into(), equal, total, at: None, kinds: vec![], changed: vec![], towards: vec![], settled: None }];
        let v = judge(Some(&out(4, 4)), &out(2, 2));
        assert!(matches!(&v, Verdict::Lost(why) if why.contains("2 elements compared, was 4")), "{v:?}");
        let both = judge(Some(&out(4, 4)), &out(1, 2));
        assert!(matches!(&both, Verdict::Lost(why) if why.contains("2 elements compared, was 4") && why.contains("1 of 2 equal")), "{both:?}");
        let none = judge(Some(&out(4, 4)), &vec![]);
        assert!(matches!(&none, Verdict::Lost(why) if why.contains("out: no longer compared")), "{none:?}");
        let lower = judge(Some(&out(4, 4)), &out(3, 4));
        assert!(matches!(lower, Verdict::Worse(_)), "{lower:?}");
        let failing = |verdict| failures(&[Judged { key: "a vs b (x)".into(), now: None, was: None, verdict, beyond: None, stated: None, otherwise: None, beside: vec![] }]).len();
        assert_eq!([v, both, none, lower].map(failing), [1, 1, 1, 0]);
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
            vec![Output { name: "out".into(), equal: 4, total: 4, at: None, kinds: vec![truth], changed: vec![], towards: vec![], settled: None }]
        };
        assert_eq!(judge(Some(&out(2, 1)), &out(2, 4)), Verdict::Equal);
        assert!(matches!(&judge(Some(&out(2, 4)), &out(3, 4)), Verdict::Worse(why) if why.contains("`truth` largest 3 steps, was 2")));
        assert!(matches!(judge(Some(&out(2, 4)), &out(1, 4)), Verdict::Better(_)));
        assert_eq!(out(5, 4)[0].off(1), 0);
    }
}
