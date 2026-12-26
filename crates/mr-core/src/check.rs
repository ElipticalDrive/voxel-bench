//! Checks of components, each against the reference of its type, through the compiler like
//! any structure (so code of every API is checked where it runs), their ports paired by name. For
//! each way of feeding the component the check builds one structure: chains of
//! generators, those the inputs' types list (each where the compiler puts it or at the
//! component's placement), make the inputs, which the component and
//! the reference both read; each stored output of the two is compared
//! element by element, and each open output (or stored one whose type has a probe) is first
//! turned into stored values by a probe of its type, placed with the node it probes; a part on
//! demand the reference gives and the component does not is asked of neither. The result is a degree of ideal-ness: the share
//! of elements equal over sampled seeds and frames and, for the others, their differences in
//! the type's own measure ([`crate::Element::MEASURE`]: kinds such as a wrong cell told apart
//! from rounding steps, how many of each and how far), never pass or fail, no tolerance. A reference is first
//! trusted through its known answers ([`crate::known`]); one with none, or one failing, is
//! untrusted, and nothing is scored against it. It is checked with its knobs' modes as declared
//! by default, then at each other mode ([`crate::KnobDecl::modes`]), one knob at a time
//! ([`mode_sets`]), a reference's knob of the same name declaring a
//! mode of the same name set to it, each input sampled inside the regions it accepts in
//! that mode ([`crate::Port::within`]) by providers stating they stay inside them; alike with
//! and without each feature its ports exist only with ([`crate::features`]: without it, mode
//! `without`, every output of the structure supporting it leaves it out). A part of an output its
//! code tests is also withheld, one at a time (with the parts asking it), from each way run:
//! what remains, of the node and of all the structure shows, is then to equal bit for bit what the
//! same way gives with every part asked, a rule judging it ([`Ideal::withheld`]); no score of its
//! own, so the work grows with the parts, not with the subsets of them. A node
//! whose type lets it be iterated (an output of emitted items of an input's type it runs over
//! as items) runs with that edge closed, it and its reference each to the end of their rounds,
//! and what the rounds leave is compared.
//! A check is its name (the component, its reference, where it runs and its setting); what it is
//! fed is the sequence of inputs this module derives from that name and the type's declared
//! inputs, the same for the same library, every way of one variant of its code counted into one
//! score: the providers are said with the score, never in its key ([`crate::guard::key`]).
//! A knob of numbers the component declares is also checked at each end of its declared range
//! ([`crate::KnobDecl::range`]) that is not its default, one knob at a time from the defaults,
//! the reference set to the same value where it declares the knob, else at its defaults; the
//! score's key names the end (`lowest`, `highest`), and it is recorded with the knob's value
//! there ([`Score::extreme`]), so the records hold how the error depends on the knob.
//! A component stating that it needs time to settle is also measured over a longer run
//! ([`settling`]).
pub mod settling;

use std::any::TypeId;
use std::collections::{HashMap, HashSet};

use crate::feed::Generated;
use crate::guard::Lacking;

use crate::{
    ApiType, Cells, Component, Difference, Domain, Element, Library, Measure, Mode, Need, Out, Region, Options, Program, Stored, Takes, Write, Meaning, Rank, UnitSpec, Value,
    structure::{EdgeSpec, End, BuiltStructure, GateSpec, Kept, NodeSpec},
};

/// What a check samples: each seed is set on every node declaring a knob `seed`, and the
/// structure runs `frames` frames (every value, sizes among them, given by providers); at most
/// `ways` ways of providing one type, and of feeding one provider's inputs, are tried.
#[derive(Clone, Debug)]
pub struct Sampling {
    /// The seeds set on every node declaring a knob `seed`; the structure runs once per seed.
    pub seeds: Vec<u32>,
    /// The frames each run lasts.
    pub frames: usize,
    /// The most ways of providing one type, and of feeding one provider's inputs, tried.
    pub ways: usize,
}

impl Sampling {
    /// The ways tried unless another number is given.
    pub const WAYS: usize = 64;
    /// The frames of a run unless another number is given.
    pub const FRAMES: usize = 4;
}

impl Default for Sampling {
    fn default() -> Sampling {
        Sampling { seeds: vec![1, 2, 3], frames: Sampling::FRAMES, ways: Sampling::WAYS }
    }
}

/// The element of a contract's output (a source type's reference, [`Meaning::Reference`]): one value probed, 0 where it keeps
/// its edge type's contract, else the code of the breach, which the edge type's test states.
/// Its measure has one kind, a breach, whatever the code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Breach(pub u32);

impl Breach {
    fn differ(a: &Breach, b: &Breach) -> Vec<Difference> {
        if a == b { vec![] } else { vec![Difference { kind: "breach", steps: None }] }
    }
}

impl Element for Breach {
    const WORDS: usize = 1;
    const TYPES: &'static [ApiType] = &[];
    /// An unsigned 32-bit integer, which every API holding words has.
    const SHARED: Option<&'static str> = Some("u32");
    const CATEGORY: crate::Category = crate::Category::new(
        "breaches",
        "Codes of the ways a value breaks its type's contract, none where it keeps it.",
    );
    const FIELDS: &'static [crate::Field] = &[crate::Field { name: "breach", word: 0, number: crate::Number::U32 }];
    #[inline]
    fn write(&self, out: &mut Vec<u32>) {
        out.push(self.0);
    }
    #[inline]
    fn read(words: &[u32]) -> Breach {
        Breach(words[0])
    }
    const MEASURE: Option<fn(&Self, &Self) -> Vec<Difference>> = Some(Breach::differ);
}

/// One component checked at one placement.
#[derive(Clone, Debug)]
pub struct Score {
    /// The component checked, by name.
    pub component: String,
    /// The reference it was compared with, by name.
    pub reference: String,
    /// The API and device it ran on.
    pub placement: String,
    /// The mode of each of its knobs declaring modes it ran in (knob, mode); every other knob
    /// at its default.
    pub modes: Vec<(&'static str, &'static str)>,
    /// How it departs from its component's defaults: each of those not at one, by its value.
    pub departs: Vec<crate::Departs>,
    /// The regions its inputs were sampled inside (input, region), as it states for those
    /// modes, and those a corner case of the reference is exercised by (an input, or an open
    /// output whose probe asks inside it, or an input made from values inside it); any other
    /// input sampled anywhere.
    pub regions: Vec<(&'static str, &'static str)>,
    /// The corner case of the reference, by name, whose made values its inputs were sampled
    /// inside ([`crate::Case::made`]); none: sampled as usual.
    pub made: Option<&'static str>,
    /// The corner cases the reference was set to as the component keeps them where it runs
    /// (case, mode), its own statement or its API's ([`crate::Cases`]); every other case of
    /// the reference at its default.
    pub cases: Vec<(&'static str, &'static str)>,
    /// The cases among them left free: an element equal to any answer the case allows is equal.
    pub free: Vec<&'static str>,
    /// The corner cases of the component's node type not tested by the score ([`Untested`]): the
    /// component is not fully tested, said beside the score, neither scored nor failed.
    pub untested: Vec<Untested>,
    /// The inputs not fed inside a region (input, region) where a reference's corner case is
    /// exercised by values made inside it: every way making them has a node without code at its
    /// placement, so no score inside it is made there; said, neither scored nor failed.
    pub unfed: Vec<(&'static str, &'static str)>,
    /// Its outputs that only some components of its type give ([`crate::OutputOf`]) and this
    /// reference does not: compared with nothing; said, neither scored nor failed.
    pub uncompared: Vec<&'static str>,
    /// The variant of its code it ran in, in words: of the choices its code tests, what the way
    /// it was fed and read lacks of what its ports' types declare (a function an input's
    /// provider does not offer, a part an input does not hold or an output does not give), and
    /// of the rest what another variant checked with it has; none where it lacks none.
    pub variant: Vec<String>,
    /// Whether it was made at an end of a knob's declared range ([`crate::KnobDecl::range`],
    /// named among its modes) or leaving out a feature (mode `without`): an output giving its
    /// input back is then no failure, its reference at the same setting judging it.
    pub end: bool,
    /// The knob's value where it was made at an end of its declared range: recorded with the
    /// score, which is judged against a record at that value alone; and it fails beyond the loss
    /// the component states ([`crate::Loss`], [`crate::guard::beyond_loss`]).
    pub extreme: Option<f64>,
    /// Its ideal-ness, or why none was made there ([`Unscored`]).
    pub outcome: Result<Ideal, Unscored>,
}

/// Why a check made no score: what cannot be reached here (not checked), or a refusal or a
/// failed run (a failure), with the error's text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unscored {
    /// The error's text.
    pub why: String,
    /// Whether every structure tried (the structures in order up to the first that compiles, then
    /// each other way of feeding each input with the other inputs fed as in it; once per check) was
    /// refused only for what cannot be reached on this machine (a device that cannot be opened,
    /// or lacks a capability the code declares; [`crate::Invalid::unreachable`]) or as a way
    /// that does not fit ([`crate::Invalid::unfit`]), one at least for the first: not checked,
    /// never a failure. Every structure refused as not fitting, any other refusal, of the
    /// component, its reference or any structure tried, whether or not another way compiled (code
    /// a provider chooses is seen only in its way), and any failed run, is a failure. A fault
    /// arising only from particular providers of two different inputs together is seen only
    /// where that combination is among those tried.
    pub unreachable: bool,
}

impl Unscored {
    /// A refusal or a failed run: a failure.
    pub fn failed(why: impl Into<String>) -> Unscored {
        Unscored { why: why.into(), unreachable: false }
    }
}

impl std::fmt::Display for Unscored {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self.unreachable {
            true => write!(f, "not reachable here: {}", self.why),
            false => write!(f, "failed: {}", self.why),
        }
    }
}

/// How near a component came to its reference.
#[derive(Clone, Debug, Default)]
pub struct Ideal {
    /// The elements equal to the reference's.
    pub equal: usize,
    /// The elements compared.
    pub total: usize,
    /// Where the first difference was: output, seed, frame and element.
    pub first_difference: Option<String>,
    /// Per output: how its elements compared.
    pub outputs: Vec<Compared>,
    /// Only the open functions ran at the placement (the node could not be placed there
    /// whole); its other functions ran where the compiler put them.
    pub open_only: bool,
    /// What fed the inputs, per way counted into the score: the providing nodes' components,
    /// with the API where placed. Information shown with the score, never part of its key nor
    /// recorded ([`crate::guard::key`]).
    pub fed: Vec<Vec<String>>,
    /// The devices with names of their own it ran on ([`Program::device_names`]).
    pub devices: Vec<String>,
    /// Where withholding a part of an output its code tests changed what remains (any output
    /// the structure shows, of the node, its reference's first answer or a provider), against the
    /// same way with every part asked: each such output and part once, with its first element differing.
    /// None is the rule; any is a failure ([`crate::guard::verdict`]).
    pub withheld: Vec<String>,
}

impl Ideal {
    /// Whether it compared no element: no score, neither passing nor failing (as the fuzz
    /// counts it).
    pub(crate) fn compared_none(&self) -> bool {
        self.total == 0
    }

    /// The share of elements equal to the reference's, 1 when nothing was compared.
    pub fn fraction(&self) -> f64 {
        if self.total == 0 { 1.0 } else { self.equal as f64 / self.total as f64 }
    }

    /// How far its unequal elements are from the reference's, as the measures of their types
    /// say: how many differ otherwise than in steps, then the steps the others differ by, each
    /// counted by its number of significant bits (1 step 1, 2 to 3 steps 2, and so on).
    pub fn distance(&self) -> (usize, usize) {
        let kinds = || self.outputs.iter().flat_map(|o| o.kinds.iter().filter(|k| k.name != TRUTH));
        let otherwise = kinds().filter(|k| k.largest.is_none()).map(|k| k.count).sum();
        let steps = kinds().flat_map(|k| k.steps.iter().enumerate()).map(|(bits, n)| bits * n).sum();
        (otherwise, steps)
    }

    /// Counts `other` into it: a further way of the same check and variant (the same key), its
    /// elements, differences and what fed it added, its first difference kept where it has none.
    fn absorb(&mut self, other: Ideal) {
        self.equal += other.equal;
        self.total += other.total;
        self.first_difference = self.first_difference.take().or(other.first_difference);
        for o in other.outputs {
            match self.outputs.iter_mut().find(|c| c.output == o.output) {
                Some(c) => c.absorb(o),
                None => self.outputs.push(o),
            }
        }
        self.open_only &= other.open_only;
        self.fed.extend(other.fed);
        for d in other.devices {
            if !self.devices.contains(&d) {
                self.devices.push(d);
            }
        }
        for w in other.withheld {
            if !self.withheld.contains(&w) {
                self.withheld.push(w);
            }
        }
    }

    /// Whether it is worse than `other`: a smaller share of elements equal, or the same share
    /// and farther ([`Ideal::distance`]), so that a technique rarely exact is told worse too.
    pub fn worse_than(&self, other: &Ideal) -> bool {
        let share = |i: &Ideal| if i.total == 0 { (1, 1) } else { (i.equal as u128, i.total as u128) };
        let ((a, b), (c, d)) = (share(self), share(other));
        a * d < c * b || a * d == c * b && self.distance() > other.distance()
    }
}

/// What a score that compared no element is said to be.
pub(crate) const NO_SCORE: &str = "no score: no element compared";

/// The kind of difference of an element one side has and the other has not.
pub const MISSING: &str = "missing";

/// The kind of difference from the truth a reference gives beside its contract
/// ([`crate::Port::truth_of`](field@crate::Port::truth_of)): elements differing from it, the
/// largest distance in steps. It is no difference from the contract: never counted against the
/// equal elements, held to no stated loss, guarded as recorded like any kind.
pub const TRUTH: &str = "truth";

/// How one output's elements compared with the reference's, over every seed and frame: how
/// many are equal, and the others' differences in the measure its type states. Elements whose
/// words differ but which the measure finds no difference in count as equal; a type stating no
/// measure is compared for equality only.
#[derive(Clone, Debug)]
pub struct Compared {
    /// The output's name.
    pub output: String,
    measure: Option<Measure>,
    /// The parts its elements hold ([`crate::Stored::held`]), handed to its measure.
    held: u32,
    words: usize,
    /// The elements equal to the reference's (the measure finding no difference counts as equal).
    pub equal: usize,
    /// The elements compared, over every seed and frame.
    pub total: usize,
    /// The differences found, per kind in the order first met.
    pub kinds: Vec<Kind>,
    /// Per input of the output's type and item count, how many of the output's elements
    /// differ bit for bit from the input's ([`Changed`]): what the node did to what it was fed.
    pub changed: Vec<Changed>,
    /// Where the output is made to come nearer to an input's truth: how near it came ([`Towards`]).
    pub towards: Vec<Towards>,
    /// Of a component that needs time to settle, how it came to it ([`settling`]).
    pub settled: Option<settling::Settled>,
}

/// How far an output and the input whose truth it is made to come nearer to
/// ([`crate::Port::towards`](field@crate::Port::towards)) each are from that truth, over every
/// element of every run whose generator gives it: each element by its largest difference in the
/// steps of its type's measure. The input's own distance is what the output's is read against: a
/// node doing nothing has the same, one giving the truth 0. A measurement, no line of failure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Towards {
    /// The input's name.
    pub input: String,
    /// The elements measured.
    pub total: usize,
    /// The sum of the output's distances.
    pub output: u64,
    /// The sum of the input's.
    pub before: u64,
}

impl Towards {
    /// The mean distances of the output and of the input, in whole steps.
    pub fn means(&self) -> (u64, u64) {
        let n = self.total.max(1) as u64;
        (self.output / n, self.before / n)
    }
}

/// How many of an output's elements differ bit for bit from those of an input of its type, of
/// all compared (over every seed and frame; an element only one of the two holds differs): none
/// is a node doing nothing to that input where it was checked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Changed {
    /// The input's name.
    pub input: String,
    /// The elements differing.
    pub count: usize,
    /// The elements compared.
    pub total: usize,
}

/// The differences of one kind: how many elements differ so, and for a kind counted in steps
/// how far.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kind {
    /// The kind of difference (for the elements one side lacks, [`MISSING`]).
    pub name: &'static str,
    /// The elements differing so.
    pub count: usize,
    /// For a kind counted in steps, how many differ by a number of steps with `k` significant
    /// bits, at index `k`: 0 steps, 1, 2 to 3, 4 to 7, and so on; empty for other kinds.
    pub steps: Vec<usize>,
    /// The largest difference in steps found; `None` for a kind not counted in steps.
    pub largest: Option<u64>,
}

impl Compared {
    /// Its kinds of difference beyond `steps` rounding steps: one counted in steps whose largest
    /// passes them, and one not counted in steps (a wrong element is within no rounding bound).
    /// The distance from the truth ([`TRUTH`]) is never beyond: it fails no check by itself.
    pub fn beyond(&self, steps: u64) -> impl Iterator<Item = &Kind> {
        self.kinds.iter().filter(move |k| k.name != TRUTH && k.largest.is_none_or(|l| l > steps))
    }

    /// An output of the stored type `stored`, nothing compared yet.
    pub fn new(output: &str, stored: &Stored) -> Compared {
        Compared { output: output.into(), measure: stored.measure, held: stored.held, words: stored.words.max(1), equal: 0, total: 0, kinds: vec![], changed: vec![], towards: vec![], settled: None }
    }

    /// Whether its type states a measure.
    pub fn measured(&self) -> bool {
        self.measure.is_some()
    }

    /// Counts one frame's elements of the output, `ours`, differing bit for bit from those of
    /// input `input`, `fed` ([`Changed`]); where one holds more, each element past the other's
    /// end is one differing.
    pub(crate) fn add_changed(&mut self, input: &str, ours: &[u32], fed: &[u32]) {
        let k = match self.changed.iter().position(|c| c.input == input) {
            Some(k) => k,
            None => {
                self.changed.push(Changed { input: input.into(), count: 0, total: 0 });
                self.changed.len() - 1
            }
        };
        let c = &mut self.changed[k];
        let (n, m) = (ours.len().div_ceil(self.words), fed.len().div_ceil(self.words));
        c.count += ours.chunks(self.words).zip(fed.chunks(self.words)).filter(|(x, y)| x != y).count() + n.abs_diff(m);
        c.total += n.max(m);
    }

    /// Counts one frame's distances from the truth of input `input`, `truth`: those of the output,
    /// `ours`, and of the input as fed, `fed` ([`Towards`]).
    fn add_towards(&mut self, input: &str, ours: &[u32], fed: &[u32], truth: &[u32]) {
        let far = |v: &[u32]| {
            let each = v.chunks(self.words).zip(truth.chunks(self.words)).filter_map(|(x, y)| self.apart(x, y));
            each.fold(0u64, |sum, steps| sum.saturating_add(steps.unwrap_or(u64::MAX)))
        };
        let now = Towards { input: input.into(), total: truth.len().div_ceil(self.words), output: far(ours), before: far(fed) };
        self.join_towards(now);
    }

    /// Counts `t` into the distances kept of its input.
    fn join_towards(&mut self, t: Towards) {
        match self.towards.iter_mut().find(|k| k.input == t.input) {
            Some(k) => {
                k.total += t.total;
                k.output = k.output.saturating_add(t.output);
                k.before = k.before.saturating_add(t.before);
            }
            None => self.towards.push(t),
        }
    }

    /// How far elements `x` and `y` are apart in the type's measure (or in a word, a type stating
    /// none), where they are: the largest steps where every difference is in steps, else none.
    fn apart(&self, x: &[u32], y: &[u32]) -> Option<Option<u64>> {
        let differences = match self.measure {
            _ if x == y => return None,
            Some(m) => m(x, y, self.held),
            None => vec![Difference { kind: TRUTH, steps: None }],
        };
        if differences.is_empty() {
            return None;
        }
        Some(differences.iter().map(|d| d.steps).collect::<Option<Vec<_>>>().and_then(|s| s.into_iter().max()))
    }

    /// The differences of kind `name` found, if any.
    pub fn kind(&self, name: &str) -> Option<&Kind> {
        self.kinds.iter().find(|k| k.name == name)
    }

    /// Compares one frame's elements, `ours` against `theirs`; gives the index of the first
    /// that differs, if any.
    pub fn add(&mut self, ours: &[u32], theirs: &[u32]) -> Option<usize> {
        self.add_any(ours, &[theirs])
    }

    /// Compares one frame's elements, `ours` against each of `theirs` (the answers a free
    /// corner case allows, the first the reference's default): an element equal to its
    /// counterpart in one of them is equal, else measured against the nearest of them (no
    /// difference but steps before any other, then the fewest steps; the first of equally near
    /// ones). Gives the index
    /// of the first that differs, if any.
    pub(crate) fn add_any(&mut self, ours: &[u32], theirs: &[&[u32]]) -> Option<usize> {
        let (a, b) = (ours.chunks(self.words), theirs[0].chunks(self.words));
        let (both, n) = (a.len().min(b.len()), a.len().max(b.len()));
        let mut first = None;
        let mut equal = 0;
        let (measure, words, held) = (self.measure, self.words, self.held);
        let differ = |x: &[u32], y: &[u32]| match measure {
            _ if x == y => vec![],
            Some(m) => m(x, y, held),
            None => vec![Difference { kind: "unequal", steps: None }],
        };
        for (i, (x, y)) in a.zip(b).enumerate() {
            let far = |d: &[Difference]| (d.iter().any(|d| d.steps.is_none()), d.iter().filter_map(|d| d.steps).max());
            let others = theirs[1..].iter().filter_map(|t| t.chunks(words).nth(i)).map(|z| differ(x, z));
            let differences = others.fold(differ(x, y), |near, d| if far(&d) < far(&near) { d } else { near });
            if differences.is_empty() {
                equal += 1;
                continue;
            }
            first.get_or_insert(i);
            for d in differences {
                self.note(d);
            }
        }
        for i in both..n {
            first.get_or_insert(i);
            self.note(Difference { kind: MISSING, steps: None });
        }
        self.equal += equal;
        self.total += n;
        first
    }

    /// Scores one frame's elements, `ours`, against the truth the reference gives, `truth`
    /// ([`TRUTH`]): an element differing in the type's measure (or in a word, a type stating
    /// none) counts once, by its largest steps where every difference is in steps.
    fn add_truth(&mut self, ours: &[u32], truth: &[u32]) {
        for (x, y) in ours.chunks(self.words).zip(truth.chunks(self.words)) {
            if let Some(steps) = self.apart(x, y) {
                self.note(Difference { kind: TRUTH, steps });
            }
        }
    }

    /// Counts `other`, the same output compared in a further way, into it.
    fn absorb(&mut self, other: Compared) {
        self.equal += other.equal;
        self.total += other.total;
        self.settled = self.settled.take().or(other.settled);
        for k in other.kinds {
            match self.kinds.iter_mut().find(|m| m.name == k.name) {
                Some(m) => {
                    m.count += k.count;
                    if m.steps.len() < k.steps.len() {
                        m.steps.resize(k.steps.len(), 0);
                    }
                    for (n, by) in m.steps.iter_mut().zip(&k.steps) {
                        *n += by;
                    }
                    m.largest = m.largest.max(k.largest);
                }
                None => self.kinds.push(k),
            }
        }
        for c in other.changed {
            match self.changed.iter_mut().find(|m| m.input == c.input) {
                Some(m) => {
                    m.count += c.count;
                    m.total += c.total;
                }
                None => self.changed.push(c),
            }
        }
        for t in other.towards {
            self.join_towards(t);
        }
    }

    fn note(&mut self, d: Difference) {
        let k = match self.kinds.iter().position(|k| k.name == d.kind) {
            Some(k) => k,
            None => {
                self.kinds.push(Kind { name: d.kind, count: 0, steps: vec![], largest: None });
                self.kinds.len() - 1
            }
        };
        let kind = &mut self.kinds[k];
        kind.count += 1;
        if let Some(steps) = d.steps {
            let bits = (u64::BITS - steps.leading_zeros()) as usize;
            if kind.steps.len() <= bits {
                kind.steps.resize(bits + 1, 0);
            }
            kind.steps[bits] += 1;
            kind.largest = Some(kind.largest.map_or(steps, |l| l.max(steps)));
        }
    }
}

impl std::fmt::Display for Compared {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}: ", self.output)?;
        if !self.measured() {
            return write!(f, "equality only, {} of {} differ", self.total - self.equal, self.total);
        }
        if self.kinds.is_empty() {
            return write!(f, "all {} equal", self.total);
        }
        let kinds: Vec<String> = self
            .kinds
            .iter()
            .map(|k| {
                let Some(largest) = k.largest else { return format!("{} {}", k.name, k.count) };
                let by: Vec<String> = k
                    .steps
                    .iter()
                    .enumerate()
                    .filter(|(_, n)| **n > 0)
                    .map(|(bits, n)| match bits {
                        0 | 1 => format!("{n} by {bits}"),
                        _ => format!("{n} by {}-{}", 1u64 << (bits - 1), u64::MAX >> (64 - bits)),
                    })
                    .collect();
                format!("{} {} ({} steps; largest {largest})", k.name, k.count, by.join(", "))
            })
            .collect();
        write!(f, "{} of {} differ: {}", self.total - self.equal, self.total, kinds.join(", "))
    }
}

impl Score {
    /// On values made for a corner case the component states an answer to, the answers that one
    /// does not allow (an element differing by a kind without steps), with the case, in words:
    /// said beside the score and with its verdict, never a failure, a score being a measurement.
    pub fn otherwise(&self) -> Option<String> {
        let (case, mode) = self.cases.iter().find(|(c, _)| Some(*c) == self.made)?;
        let outputs = self.outcome.as_ref().ok()?.outputs.iter();
        let other = outputs.flat_map(|o| o.kinds.iter().filter(|k| k.largest.is_none()).map(move |k| format!("{} {} {}", o.output, k.count, k.name)));
        let other: Vec<String> = other.collect();
        (!other.is_empty()).then(|| format!("answers case {case} otherwise than stated ({mode}): {}", other.join(", ")))
    }
}

impl std::fmt::Display for Score {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{} vs {} ({}", self.component, self.reference, self.placement)?;
        for (knob, mode) in &self.modes {
            write!(f, "; {knob} {mode}")?;
        }
        for (input, region) in &self.regions {
            write!(f, "; {input} {region}")?;
        }
        for (case, mode) in &self.cases {
            write!(f, "; case {case} {mode}{}", if self.free.contains(case) { " (left free)" } else { "" })?;
        }
        for v in &self.variant {
            write!(f, "; {v}")?;
        }
        write!(f, "): ")?;
        if let Some(mark) = not_fully_tested(&self.untested) {
            write!(f, "[{mark}] ")?;
        }
        if !self.unfed.is_empty() {
            let u: Vec<String> = self.unfed.iter().map(|(i, r)| format!("{i} inside {r}")).collect();
            write!(f, "[not fed here, no way making it having code here: {}] ", u.join(", "))?;
        }
        if !self.uncompared.is_empty() {
            let u: Vec<String> = self.uncompared.iter().map(|o| format!("`{o}`")).collect();
            write!(f, "[compared with nothing, the reference not giving it: {}] ", u.join(", "))?;
        }
        if let Some(why) = self.otherwise() {
            write!(f, "[{why}] ")?;
        }
        match &self.outcome {
            Ok(i) => {
                if i.open_only {
                    write!(f, "open functions only, ")?;
                }
                if i.compared_none() {
                    write!(f, "{NO_SCORE}")?;
                } else {
                    write!(f, "{:.4} % ({} of {})", 100.0 * i.fraction(), i.equal, i.total)?;
                }
                for c in i.outputs.iter().filter(|c| c.equal < c.total || !c.measured()) {
                    write!(f, "; {c}")?;
                }
                for (c, t) in i.outputs.iter().flat_map(|c| c.towards.iter().map(move |t| (c, t))) {
                    let (output, before) = t.means();
                    write!(f, "; {}: {output} steps from the truth of `{}` in the mean, which is {before} from it itself", c.output, t.input)?;
                }
                if let Some(d) = &i.first_difference {
                    write!(f, "; first difference {d}")?;
                }
                let ways: Vec<String> = i.fed.iter().filter(|w| !w.is_empty()).map(|w| w.join(", ")).collect();
                if ways.is_empty() {
                    write!(f, "; fed by nothing")
                } else {
                    write!(f, "; fed by {}", ways.join(" | "))
                }
            }
            Err(e) => write!(f, "{e}"),
        }
    }
}

/// Whether reference `r` of `c` probes the contract of a source's outputs: `c` has no inputs
/// and `r` takes its outputs (see [`policies`]).
fn probes_contract(c: &Component, r: &Component) -> bool {
    c.inputs.is_empty() && !crate::meta::same_type(c, r)
}

/// The port of `to` that pairs with port `p` of a component of the same node type: the one of its
/// name and edge type, if `to` has it.
fn pairing(p: &crate::Port, to: &[crate::Port]) -> Option<usize> {
    to.iter().position(|q| q.name == p.name && q.typed() == p.typed() && q.truth_of.is_none())
}

/// The input of a contract's reference, among `to`, that takes output `i` of the source `c`, one
/// of those every source of its type gives, `given` ([`crate::meta::given_by_all`]): the k-th of
/// its edge type in both, the source naming what checks it by edge types alone
/// ([`crate::CheckedBy`]).
fn contract_pairing(c: &Component, given: &[usize], i: usize, to: &[crate::Port]) -> Option<usize> {
    let ty = c.outputs[i].typed();
    let k = given.iter().filter(|&&o| o < i && c.outputs[o].typed() == ty).count();
    to.iter().enumerate().filter(|(_, p)| p.typed() == ty).nth(k).map(|(j, _)| j)
}

/// The outputs of `c` compared with nothing where `r` judges it ([`Score::uncompared`]).
fn uncompared(lib: &Library, c: &Component, r: &Component) -> Vec<&'static str> {
    let given = crate::meta::given_by_all(&lib.made(), c);
    let none = |(o, p): &(usize, &crate::Port)| p.truth_of.is_none() && !given.contains(o) && (probes_contract(c, r) || pairing(p, &r.outputs).is_none());
    c.outputs.iter().enumerate().filter(none).map(|(_, p)| p.name).collect()
}

/// Why `name` (`c`) cannot be checked against `reference` (`r`), where it cannot: each output of
/// a source with no input of `r` to take it, where `r` probes the contract of its outputs; and
/// each part an output of `c` leaves to its type ([`crate::Follows`]) that the output paired
/// with it gives itself: what `r` gives is then not what follows, and as `c` gives none the
/// comparison would ask it of neither ([`unasked`]) while the readers of `c` are given another;
/// so too where `c` leaves it to an input it carries and `r`, carrying one as well, does not.
/// A port one of the two lacks is one its type says only some have ([`crate::meta::refused`]): an
/// input is fed to the one having it alone, an output compared with nothing ([`uncompared`]).
fn unpaired(lib: &Library, name: &str, c: &Component, reference: &str, r: &Component) -> Result<(), String> {
    let mut said = vec![];
    if probes_contract(c, r) {
        let given = crate::meta::given_by_all(&lib.made(), c);
        for p in given.iter().filter(|&&o| contract_pairing(c, &given, o, &r.inputs).is_none()).map(|&o| &c.outputs[o]) {
            said.push(format!("its output `{}` ({}) pairs with none of the inputs of its reference `{reference}`", p.name, p.category_name()));
        }
    } else {
        for (p, k) in c.outputs.iter().filter(|p| p.truth_of.is_none()).filter_map(|p| Some((p, pairing(p, &r.outputs)?))) {
            // Where both carry the parts of an input, one the reference gives itself is another
            // than what is carried.
            let carried = !p.carries.is_empty();
            let left = if carried && r.outputs[k].carries.is_empty() { vec![] } else { p.follows.map_or(vec![], |f| f.parts.to_vec()) };
            let gives = if carried { "what it carries is its input's" } else { "its type would give what follows from the rest" };
            said.extend(left.iter().filter(|q| !p.gives.contains(q) && r.outputs[k].gives.contains(q)).map(|q| {
                format!("its output `{}` does not give the part `{q}`, which its reference `{reference}` gives itself: {gives}, which is not the reference's; it gives the part too", p.name)
            }));
        }
    }
    if said.is_empty() { Ok(()) } else { Err(format!("component `{name}`: {}", said.join("; "))) }
}

/// Why a feature `name` (`c`) declares ([`crate::Port::features`]) can never be on, where it
/// cannot: a node is made with a feature only where an input of it, of a type stating that
/// feature ([`crate::Parts::stated`](field@crate::Parts::stated)), reads it
/// ([`crate::Port::reads`]); a feature no input so reads is off in every structure and its check
/// alike ([`left_out`]), so its path never runs and leaving it out scores as the defaults do.
/// One rule over the declarations.
pub fn never_on(name: &str, c: &Component) -> Result<(), String> {
    let reads = |f: &str| c.inputs.iter().any(|p| p.parts.as_ref().is_some_and(|t| t.stated.contains(&f)) && p.reads.iter().any(|(r, _)| *r == f));
    let mut off: Vec<&str> = c.inputs.iter().chain(&c.outputs).flat_map(crate::Port::features).map(|f| f.name).filter(|f| !reads(f)).collect();
    off.sort();
    off.dedup();
    if off.is_empty() {
        return Ok(());
    }
    let off = off.iter().map(|f| format!("`{f}`")).collect::<Vec<_>>().join(", ");
    Err(format!("component `{name}`: the feature {off} it declares is never on: no input of it of a type stating the feature reads it, so its path is never run"))
}

/// The iterated edges `c`'s type lets it close on itself, as (output, input) pairs: an output one
/// of its functions writes as emitted items, bound back to an input of the same carried type
/// that one of its functions runs over as items and that states what it starts as (the k-th such
/// output with the k-th such input of its type). Declared facts alone decide it; a check runs the
/// node with each closed, what the input starts as fed in its stead, to the end of the rounds:
/// such an output is the node's own choice of each round's work and is not compared, its other
/// outputs are compared as the rounds leave them.
fn iterations(c: &Component) -> Vec<(usize, usize)> {
    let emitted = |o: usize| c.functions.iter().any(|f| f.writes.iter().any(|w| matches!(w, Write::Output { port, how: Out::Work } if *port == o)));
    let over = |i: usize| c.inputs[i].starts_as.is_some() && c.functions.iter().any(|f| f.domain == Domain::Items { input: i });
    let mut used = vec![];
    let mut pairs = vec![];
    for o in (0..c.outputs.len()).filter(|&o| emitted(o)) {
        if let Some(i) = (0..c.inputs.len()).find(|&i| c.inputs[i].typed() == c.outputs[o].typed() && over(i) && !used.contains(&i)) {
            used.push(i);
            pairs.push((o, i));
        }
    }
    pairs
}

/// Every component of the library with its name.
pub(crate) fn components(lib: &Library) -> Vec<(&'static str, Component)> {
    lib.made().parts.iter().map(|p| (p.name, p.component.clone())).collect()
}

/// The declaration of component `name`, made once ([`Library::made`]).
fn decl(lib: &Library, name: &str) -> Option<Component> {
    lib.made().part(name).map(|p| p.component.clone())
}

/// The references of `c`'s type in the library's order (a type may have several, for subtypes
/// and policies): the components whose metadata carries [`Meaning::Reference`] and states the
/// subtype `c` states ([`crate::meta::subtype`]; a type without one: all of them). A source (no
/// inputs) has nothing to be compared with: its type's references are those of the node types
/// its type declares ([`crate::NodeType::checked_by`]); it is never compared with another's
/// output.
pub fn references_of(lib: &Library, c: &Component) -> Vec<&'static str> {
    references_in(&lib.made(), c)
}

/// [`references_of`] among the library's declarations made once.
fn references_in(made: &crate::meta::Made, c: &Component) -> Vec<&'static str> {
    let groups = judges(made, c);
    made.parts.iter().map(|p| p.name).filter(|n| groups.iter().any(|g| g.contains(n))).collect()
}

/// The references of `c`, a group per judge: each group gives one reference a check of `c` is
/// judged by ([`policies`]). A source: a group per node type its type declares
/// ([`crate::NodeType::checked_by`]); any other: one, its type's references of its subtype.
fn judges(made: &crate::meta::Made, c: &Component) -> Vec<Vec<&'static str>> {
    if c.inputs.is_empty() {
        return made.type_at(c).map_or(vec![], |t| crate::meta::checks(made, made.types[t].0, &made.types[t].1).0);
    }
    let ours = |p: &&crate::meta::Part| crate::meta::same_type(&p.component, c) && crate::meta::same_subtype(made, c, &p.component);
    let all: Vec<_> = made.parts.iter().filter(|p| p.meaning == Some(Meaning::Reference)).filter(ours).map(|p| p.name).collect();
    if all.is_empty() { vec![] } else { vec![all] }
}

/// Whether some reference judges `c` ([`policies`]); which ones, and how each is set, is
/// [`policies`]' answer, every one judging.
pub fn has_reference(lib: &Library, c: &Component) -> bool {
    !judges(&lib.made(), c).is_empty()
}

/// The corner cases `c` keeps when it runs on `api` (case, mode): those it states for every API
/// or for that one, and for each combine it scatters through there the tie that API states
/// ([`crate::Tie`]) unless it states that case itself. `None`: what it states for every API.
pub fn stated(lib: &Library, c: &Component, api: Option<&str>) -> Vec<(&'static str, &'static str)> {
    let mut out: Vec<(&'static str, &'static str)> = c.cases.keeps.iter().filter(|k| k.apis.is_empty() || api.is_some_and(|a| k.apis.contains(&a))).map(|k| (k.case, k.mode)).collect();
    let Some((api, decl)) = api.and_then(|a| lib.apis().iter().find(|(n, _)| *n == a)) else { return out };
    for f in c.functions.iter().filter(|f| f.apis.contains(api)) {
        for w in &f.writes {
            let Write::Output { how: Out::Scatter(combine, _), .. } = w else { continue };
            for t in decl.facts.ties.iter().filter(|t| t.combine == *combine) {
                if !out.iter().any(|(k, _)| *k == t.case) {
                    out.push((t.case, t.mode));
                }
            }
        }
    }
    out
}

/// What a check of a component sets its reference to: the reference, each case's knob set to
/// the mode kept (its free mode where left free, and the rank giving the answers allowed).
#[derive(Clone, Debug)]
pub struct Policy {
    /// The reference the component is checked against, by name.
    pub reference: &'static str,
    /// The cases kept (case, mode), in the order stated.
    pub kept: Vec<(&'static str, &'static str)>,
    /// Knob settings of the reference: every case kept set.
    pub setting: Vec<(&'static str, f64)>,
    /// The reference's rank, if a case is left free: each gives other answers they allow.
    pub rank: Option<Rank>,
    /// The cases left free: an element equal to any answer the case allows is equal.
    pub free: Vec<&'static str>,
    /// The cases of the component's node type this leaves untested.
    pub untested: Vec<Untested>,
}

/// A corner case that no score of a component tests: its reference does not cover it (or not
/// the answer the component states), or the component says nothing of it, so nothing says that
/// both do the same work there. It marks the component as not fully tested and refuses nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Untested {
    /// The case, by its name.
    pub case: &'static str,
    /// The answer the component states to it; none: it states none.
    pub answer: Option<&'static str>,
    /// Whether the reference covers the case (in another answer than the one stated).
    pub covered: bool,
}

impl std::fmt::Display for Untested {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match (self.covered, self.answer) {
            (false, _) => write!(f, "case {} (its reference does not cover it)", self.case),
            (true, Some(answer)) => write!(f, "case {} (its reference does not give the answer `{answer}`)", self.case),
            (true, None) => write!(f, "case {} (it states no answer)", self.case),
        }
    }
}

/// What marks a component leaving `cases` untested, naming each; none where there is none. The one
/// wording, wherever a score or a description is shown.
pub fn not_fully_tested<T: std::fmt::Display>(cases: &[T]) -> Option<String> {
    (!cases.is_empty()).then(|| format!("not fully tested: {}", cases.iter().map(T::to_string).collect::<Vec<_>>().join(", ")))
}

/// The corner cases of its node type that the checks of component `name` (`c`) leave untested
/// ([`Untested`]), in words, each with the APIs it is so on where not on all `c` runs on: of a
/// technique, by the references judging it, of a reference, those it does not cover. None of
/// any other component.
pub fn untested(lib: &Library, name: &str, c: &Component) -> Vec<String> {
    let mut apis: Vec<&'static str> = c.functions.iter().flat_map(|f| f.apis.iter().copied()).collect();
    apis.sort_unstable();
    apis.dedup();
    let mut found: Vec<(String, Vec<&str>)> = vec![];
    for &api in &apis {
        let policies = match crate::meta::meaning(lib, c) {
            Some(Meaning::Compared) => policies(lib, c, Some(api)),
            Some(Meaning::Reference) => lib.listed(name).and_then(|own| pick(lib, c, Some(api), vec![own.0])).into_iter().collect(),
            _ => vec![],
        };
        for u in policies.into_iter().flat_map(|p| p.untested).map(|u| u.to_string()) {
            match found.iter_mut().find(|(f, _)| *f == u) {
                Some((_, on)) if on.contains(&api) => {}
                Some((_, on)) => on.push(api),
                None => found.push((u, vec![api])),
            }
        }
    }
    let on = |on: &[&str]| if on.len() == apis.len() { String::new() } else { format!(" in {}", on.join(" and ")) };
    found.iter().map(|(u, a)| format!("{u}{}", on(a))).collect()
}

/// How reference `r` covers case `case`, if it does.
fn covering(r: &Component, case: &str) -> Option<crate::Covers> {
    r.cases.covers.iter().find(|d| d.case.name == case).copied()
}

/// How reference `r` covers case `case` and the mode of its knob giving the answer `mode`, if it does.
fn decided(r: &Component, case: &str, mode: &str) -> Option<(crate::Covers, Mode)> {
    let decl = covering(r, case)?;
    let knob = r.knobs.iter().find(|k| k.name == decl.knob)?;
    if let Some(any) = decl.case.any.filter(|a| a.name == mode) {
        return Some((decl, any));
    }
    knob.modes.iter().find(|m| m.name == mode).map(|m| (decl, *m))
}

/// The reference `c` is checked against when it runs on `api` (`None`: what it states for every
/// API), and how it is set: of `c`'s type's references of its subtype ([`references_of`]), the
/// one deciding the most of the cases `c` keeps there (a component two of them judge equally is
/// refused: [`crate::meta::refused`]); what it does not decide marks `c` as not fully tested. A source checked by
/// several node types: the first of [`policies`].
pub fn policy(lib: &Library, c: &Component, api: Option<&str>) -> Option<Policy> {
    policies(lib, c, api).into_iter().next()
}

/// Every reference `c` is checked against when it runs on `api`, each judging alone (a failure
/// of any fails `c`): of each node type checking a source ([`crate::NodeType::checked_by`]), in
/// the order declared, the one [`policy`] would pick among that type's references (a reference
/// picked twice, once); of any other component, its one [`policy`].
pub fn policies(lib: &Library, c: &Component, api: Option<&str>) -> Vec<Policy> {
    let mut out: Vec<Policy> = vec![];
    for group in judges(&lib.made(), c) {
        if let Some(p) = pick(lib, c, api, group)
            && !out.iter().any(|q| q.reference == p.reference)
        {
            out.push(p);
        }
    }
    out
}

/// How many of the cases `kept` each of the references `among` decides.
fn deciding(made: &crate::meta::Made, kept: &[(&'static str, &'static str)], among: &[&'static str]) -> Vec<usize> {
    let decides = |r: &Component| kept.iter().filter(|(k, m)| decided(r, k, m).is_some()).count();
    among.iter().map(|name| decides(&made.part(name).expect("listed").component)).collect()
}

/// Why nothing says which reference judges component `name` (`c`), if so: two of one type decide
/// equally many of the cases it keeps where it runs, and none decides more ([`policy`]).
pub(crate) fn tied(lib: &Library, name: &str, c: &Component) -> Option<String> {
    let made = lib.made();
    let mut apis: Vec<&'static str> = c.functions.iter().flat_map(|f| f.apis.iter().copied()).collect();
    apis.sort();
    apis.dedup();
    judges(&made, c).iter().filter(|g| g.len() > 1).find_map(|among| {
        std::iter::once(None).chain(apis.iter().map(|a| Some(*a))).find_map(|api| {
            let counts = deciding(&made, &stated(lib, c, api), among);
            let most = counts.iter().max()?;
            let mut best = among.iter().zip(&counts).filter(|(_, n)| *n == most).map(|(r, _)| r);
            let (a, b) = (best.next()?, best.next()?);
            Some(format!("component `{name}`: references `{a}` and `{b}` each decide {most} of the cases it keeps: nothing says which judges it"))
        })
    })
}

/// [`policy`] among the references `among`.
fn pick(lib: &Library, c: &Component, api: Option<&str>, among: Vec<&'static str>) -> Option<Policy> {
    let kept = stated(lib, c, api);
    let counts = deciding(&lib.made(), &kept, &among);
    let reference = *among.iter().zip(&counts).rev().max_by_key(|(_, n)| **n)?.0;
    let r = decl(lib, reference).expect("listed");
    let mut setting = vec![];
    let mut free = vec![];
    let mut untested = vec![];
    for &(case, mode) in &kept {
        match decided(&r, case, mode) {
            Some((decl, m)) => {
                setting.push((decl.knob, m.value));
                if decl.case.any == Some(m) {
                    free.push(case);
                }
            }
            None => untested.push(Untested { case, answer: Some(mode), covered: covering(&r, case).is_some() }),
        }
    }
    // Of the others its type describes: one a knob of the component decides, which the reference
    // follows ([`followed`]), is stated by it.
    let of_type = crate::meta::type_of(lib, c).map_or(vec![], |(_, t)| t.cases);
    for case in of_type.iter().map(|k| k.name).filter(|n| !kept.iter().any(|(k, _)| k == n) && covering(c, n).is_none()) {
        let by = covering(&r, case);
        if !by.is_some_and(|d| c.knobs.iter().any(|k| k.name == d.knob && !k.modes.is_empty())) {
            untested.push(Untested { case, answer: None, covered: by.is_some() });
        }
    }
    let kept = kept.into_iter().filter(|(k, _)| !untested.iter().any(|u| u.case == *k)).collect();
    let rank = r.cases.rank.filter(|_| !free.is_empty());
    Some(Policy { reference, kept, setting, rank, free, untested })
}

/// Whether [`check_all`] checks `p`: a technique (compared with a reference of its type), or a
/// source of any meaning to the checks (a generator among them) whose type declares node types
/// checking it ([`crate::NodeType::checked_by`]) with a reference.
fn checked_by_all(made: &crate::meta::Made, p: &crate::meta::Part) -> bool {
    p.meaning == Some(Meaning::Compared) || (p.meaning.is_some() && p.component.inputs.is_empty() && !references_in(made, &p.component).is_empty())
}

/// The components [`check_all`] checks, in the library's order (a technique no reference
/// covers among them).
pub fn checked(lib: &Library) -> Vec<&'static str> {
    let made = lib.made();
    made.parts.iter().filter(|p| checked_by_all(&made, p)).map(|p| p.name).collect()
}

/// Checks every technique of the library whose type has a reference, and every source whose
/// type declares what checks it (generators too: by each of [`policies`]), at every placement
/// its code offers; and lists the techniques no reference covers.
/// The scores in the library's order, as checked one after the other: the components are
/// checked at once by [`each_at_once`].
pub fn check_all(lib: &Library, sampling: &Sampling) -> (Vec<Score>, Vec<&'static str>) {
    let (scores, uncovered, _) = check_all_of(lib, sampling, false);
    (scores, uncovered)
}

/// [`check_all`], and the names of the components it ran: with `divided`, only this share's
/// slice of them ([`my_share`]), the other shares' components not run.
pub fn check_all_of(lib: &Library, sampling: &Sampling, divided: bool) -> (Vec<Score>, Vec<&'static str>, Vec<&'static str>) {
    let made = lib.made();
    let (covered, uncovered): (Vec<_>, Vec<_>) =
        made.parts.iter().filter(|p| checked_by_all(&made, p)).partition(|p| !references_in(&made, &p.component).is_empty());
    let covered = if divided { my_share("check_all components", &covered, |i, _| i) } else { covered };
    let each = |p: &&crate::meta::Part| check(lib, p.name, sampling);
    let scores = in_spans(&covered, |some| each_at_once(some, each)).into_iter().flatten().collect();
    (scores, uncovered.iter().map(|p| p.name).collect(), covered.iter().map(|p| p.name).collect())
}

/// The share `MR_CHECK_PART=I/N` names (CI's machines each run one; `scripts/check.py` says the
/// same of the test processes): `(I, N)`, none when unset (everything is run, as locally).
pub fn part() -> Option<(usize, usize)> {
    let v = std::env::var("MR_CHECK_PART").ok()?;
    let (i, n) = v.split_once('/')?;
    let (i, n): (usize, usize) = (i.parse().ok()?, n.parse().ok()?);
    (n > 0 && i < n).then_some((i, n))
}

/// The indices of the items (item `i` has key `keys[i]`) share `part` runs. The distinct keys
/// are numbered in the order they first appear, and the items of key number g go to share
/// g modulo N, so the items of one key are never split; all of them when `part` is none. The
/// N shares' slices are disjoint and together every index. Keys differing per item (the
/// indices) divide the items one by one.
pub fn slice_of<K: PartialEq>(keys: &[K], part: Option<(usize, usize)>) -> Vec<usize> {
    let mut seen: Vec<&K> = vec![];
    let mut mine = vec![];
    for (i, key) in keys.iter().enumerate() {
        let g = seen.iter().position(|k| *k == key).unwrap_or_else(|| {
            seen.push(key);
            seen.len() - 1
        });
        if part.is_none_or(|(k, n)| g % n == k) {
            mine.push(i);
        }
    }
    mine
}

/// The items of `items` this share runs ([`part`], [`slice_of`]) in their order, the key of
/// item `i` being `key(i, item)` (`|i, _| i`: each item alone); says how many it runs of how
/// many, under `what`. An empty slice is a pass: the caller checks nothing of it. Every test
/// dividing itself over CI's shares uses this (and `scripts/check.py` runs a test that does in
/// every share: its `DIVIDED` list).
pub fn my_share<T: Clone, K: PartialEq>(what: &str, items: &[T], key: impl Fn(usize, &T) -> K) -> Vec<T> {
    let keys: Vec<K> = items.iter().enumerate().map(|(i, t)| key(i, t)).collect();
    let mine: Vec<T> = slice_of(&keys, part()).into_iter().map(|i| items[i].clone()).collect();
    match part() {
        Some((i, n)) => println!("{what}: share {i}/{n} ran {} of {} items", mine.len(), items.len()),
        None => println!("{what}: ran {} of {} items", mine.len(), items.len()),
    }
    mine
}

/// A count a divided test reports whose sum over the whole library must not be zero (something
/// exists somewhere in it): asserted at once when the run is whole; under a share
/// ([`part`]) written as the line `what<TAB>n` into `counts-I-of-N.txt` of the directory
/// `MR_CHECK_COUNTS` names (`scripts/check.py` sets it to its logs; unset, only said), for
/// `scripts/check.py counts` to sum over the N shares and fail naming a count that is zero or
/// a share that did not report it. `what` holds no tab or line break.
pub fn whole_count(what: &str, n: usize) {
    let Some((i, total)) = part() else {
        assert!(n > 0, "{what}: zero over the whole run");
        return;
    };
    println!("{what}: share {i}/{total} counts {n}");
    if let Some(dir) = std::env::var_os("MR_CHECK_COUNTS") {
        use std::io::Write;
        let path = std::path::Path::new(&dir).join(format!("counts-{i}-of-{total}.txt"));
        let mut file = std::fs::OpenOptions::new().create(true).append(true).open(&path).expect("the counts file");
        writeln!(file, "{what}\t{n}").expect("the counts file");
    }
}

/// `f` of `items` in spans, their results in order, the devices programs open kept open
/// ([`crate::Keep`]) through each span. Under `MR_CHECK_SPAN=N` a span is N items, the devices
/// closed after each and the memory freed given back to the system: a software GPU driver
/// (Mesa's lavapipe, CI's) holds host memory per device that only closing the device frees, and
/// glibc's allocator keeps what was freed ([`check_all`] on lavapipe: devices kept, 4 GB
/// resident after 32 components and growing to 15 GB; closed every 4 but not trimmed, 3.8 GB
/// after 35; both, 1 GB after 43). Unset (a real GPU), all of them are one span.
pub fn in_spans<T, R>(items: &[T], mut f: impl FnMut(&[T]) -> Vec<R>) -> Vec<R> {
    let span = std::env::var("MR_CHECK_SPAN").ok().and_then(|n| n.parse().ok()).filter(|&n: &usize| n > 0);
    let mut out = vec![];
    for some in items.chunks(span.unwrap_or(items.len()).max(1)) {
        let keep = crate::Keep::new();
        out.extend(f(some));
        drop(keep);
        if span.is_some() {
            give_back_freed();
        }
    }
    out
}

/// Under `MR_CHECK_SPAN=N`, after every N checks of the process (whoever asks, on whatever
/// threads, however long its keeps live) the devices held open are let go ([`crate::Keep::recycle`])
/// and the memory freed given back, as [`in_spans`] does between its spans: a test calling
/// [`check`] many times is bounded like [`check_all`] without knowing. Unset, nothing happens.
fn recycle_after_span() {
    static DONE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let span = std::env::var("MR_CHECK_SPAN").ok().and_then(|n| n.parse().ok()).filter(|&n: &usize| n > 0);
    if let Some(n) = span
        && (DONE.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1).is_multiple_of(n)
    {
        crate::Keep::recycle();
        give_back_freed();
    }
}

/// Gives the memory freed in the process back to the system (glibc: `malloc_trim`), for
/// [`in_spans`].
fn give_back_freed() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        unsafe extern "C" {
            fn malloc_trim(pad: usize) -> i32;
        }
        // SAFETY: glibc's malloc_trim takes a size and touches only the allocator's own state.
        unsafe { malloc_trim(0) };
    }
}

/// `f` of each of `items`, in their order, computed at once on the cores of the machine
/// ([`crate::cores::Pool::machine`]), those a program's default unit runs on, by their threads and
/// the one calling: each takes the next item not yet taken, so a slow one holds up no other, and
/// holds a [`crate::Keep`] while it works. What is shown is what one thread doing them one
/// after the other would show, sooner. Each item is worked on holding a token of the pool, so all
/// the calls of every process of the user do no more at once than the machine has cores;
/// [`each_at_once_in`] takes them from another pool. A panic of `f` is raised again here.
pub fn each_at_once<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    each_at_once_in(&crate::cores::Pool::machine(), items, f)
}

/// [`each_at_once`] on the cores of `pool`, with its tokens. A call made inside an item is done by
/// the thread doing that item, with those that have nothing else to do; waiting for them it holds
/// neither core nor token, so it ends even where the pool has one.
pub fn each_at_once_in<T: Sync, R: Send>(
    pool: &std::sync::Arc<crate::cores::Pool>,
    items: &[T],
    f: impl Fn(&T) -> R + Sync,
) -> Vec<R> {
    // `MR_CHECK_AT_ONCE=N`: at most N items at once (CI's lavapipe holds ~1 GB of host memory per
    // check at work, which closing devices cannot give back).
    let at_most = std::env::var("MR_CHECK_AT_ONCE").ok().and_then(|n| n.parse().ok()).filter(|&n: &usize| n > 0).unwrap_or(usize::MAX);
    // The devices stay open from item to item, whichever threads do them.
    let _keep = crate::Keep::new();
    let share = crate::scheduler::Share::of(pool.group());
    let work = |item: &T| {
        let _keep = crate::Keep::new();
        pool.run(|| f(item))
    };
    crate::scheduler::at_once(items.iter().map(|i| (share.clone(), i)).collect(), at_most, work)
}

/// One line of the tally ([`crate::tally::line`]) for a check: the component, the library's
/// identity, a key of its lists' content (names, the kind of each maker, so a library rebuilt
/// equal keys alike and a planted wrapper apart; a maker's captured values unseen), the sampling,
/// the asking thread's name (a test's own name under the test harness) and the check's seconds.
fn tally_line(lib: &Library, name: &str, sampling: &Sampling, seconds: f64) {
    let makers: Vec<(&str, usize)> = lib
        .components()
        .iter()
        .map(|(n, m)| {
            type Fat = *const (dyn Fn() -> crate::Component + Send + Sync);
            let fat: Fat = std::sync::Arc::as_ptr(m);
            // SAFETY: a pointer to a trait object is two words, data then vtable; only the
            // vtable's address is kept, as the kind of the maker, never dereferenced.
            let [_, vtable] = unsafe { std::mem::transmute::<Fat, [usize; 2]>(fat) };
            (*n, vtable)
        })
        .collect();
    let content = crate::tally::key(&(
        makers,
        lib.types().iter().map(|(n, t)| (*n, *t as usize)).collect::<Vec<_>>(),
        lib.apis().iter().map(|a| a.0).collect::<Vec<_>>(),
    ));
    let asker = crate::scheduler::asker();
    crate::tally::line(&format!(
        "{name}\t{}\t{content:016x}\t{:?}/{}/{}\t{asker}\t{seconds:.2}",
        lib.identity(),
        sampling.seeds,
        sampling.frames,
        sampling.ways
    ));
}

/// The techniques (compared with a reference of their type) no reference of the library covers:
/// nothing would compare them.
pub fn unreferenced(lib: &Library) -> Vec<&'static str> {
    let made = lib.made();
    made.parts.iter().filter(|p| p.meaning == Some(Meaning::Compared) && references_in(&made, &p.component).is_empty()).map(|p| p.name).collect()
}

/// The components whose metadata fits their type's form and carries no meaning to the checks,
/// the form offering one ([`crate::meta::offers_meaning`]): stated to be unchecked, none of the
/// checks of components compares them.
pub fn unchecked(lib: &Library) -> Vec<&'static str> {
    let made = lib.made();
    let fits = |p: &crate::meta::Part| {
        p.ty.is_some_and(|t| crate::meta::offers_meaning(&made.types[t].1) && crate::meta::fit(&made.types[t].1, p.component.meta).is_ok())
    };
    made.parts.iter().filter(|p| p.meaning.is_none() && fits(p)).map(|p| p.name).collect()
}

/// A value of the type of `port` made by the first generator its type lists giving what it
/// reads.
fn generated(made: &crate::meta::Made, port: &crate::Port) -> Option<Value> {
    /// `within`: the generators whose inputs are being made, none of them taken again.
    fn give(made: &crate::meta::Made, port: &crate::Port, within: &[&str]) -> Option<Value> {
        let free = port.generators.iter().filter(|g| !within.contains(g));
        free.filter_map(|g| Some((g, made.part(g)?))).filter(|(_, p)| p.meaning == Some(Meaning::Generator)).find_map(|(g, p)| {
            let at = p.component.outputs.iter().position(|o| o.typed() == port.typed() && covers(o, port))?;
            let within = [within, &[*g]].concat();
            let own: Vec<Option<Value>> = p.component.inputs.iter().map(|i| give(made, i, &within)).collect();
            let own: Vec<Option<&Value>> = own.iter().map(Option::as_ref).collect();
            crate::known::call(&p.component, &own).ok()?.swap_remove(at)
        })
    }
    give(made, port, &[])
}

/// The probe of edge type `ty` and the input it probes: the one probe stating
/// ([`Component::probes`](field@Component::probes)) an input of that type (a second is
/// refused: [`crate::meta::refused`]).
pub fn probe_of(made: &crate::meta::Made, ty: TypeId) -> Option<(&crate::meta::Part, usize)> {
    let mut probes = made.parts.iter().filter(|p| p.meaning == Some(Meaning::Probe));
    probes.find_map(|p| p.component.probes.filter(|&i| p.component.inputs.get(i).is_some_and(|i| i.typed() == ty)).map(|i| (p, i)))
}

/// A value of open functions of the type of `port` as words: what the probe of its type
/// ([`probe_of`]) gives of it (its stored outputs, one after another), its other
/// inputs made by generators; `None` without such a probe or where it fails.
fn probed(made: &crate::meta::Made, port: &crate::Port, v: &Value) -> Option<Vec<u32>> {
    let (probe, at) = probe_of(made, port.typed())?;
    let pc = &probe.component;
    let others: Vec<Option<Value>> = pc.inputs.iter().enumerate().map(|(k, i)| if k == at { None } else { generated(made, i) }).collect();
    let inputs: Vec<Option<&Value>> = others.iter().enumerate().map(|(k, o)| if k == at { Some(v) } else { o.as_ref() }).collect();
    let outputs = crate::known::call(pc, &inputs).ok()?;
    let words: Vec<u32> = pc.outputs.iter().zip(&outputs).filter_map(|(o, v)| Some((o.stored_form()?.upload)(v.as_ref()?))).flatten().collect();
    Some(words)
}

/// [`crate::known::undeclared_state_reads`] of `c` on its known answers' inputs
/// ([`crate::known::known_reads`]); for a component with inputs and no known answers, on one
/// value of each input made by the first generator its type lists giving it (an input no
/// generator gives left unconnected where it need not be; not covered where it must be). A
/// function without code for a native API is not run ([`crate::known::undeclared_state_reads`]). Its
/// open outputs are seen through a probe of their type ([`probed`]).
pub fn state_reads(lib: &Library, c: &Component) -> Result<crate::known::StateReads, String> {
    let made = lib.made();
    let seen = |port: &crate::Port, v: &Value| probed(&made, port, v);
    let known = crate::known::known_reads(c);
    if !known.is_empty() {
        return crate::known::undeclared_state_reads(lib, c, &known, &seen);
    }
    let c = &*crate::lists::fed(c);
    let mut inputs = vec![];
    for port in &c.inputs {
        if port.list {
            inputs.push(None);
            continue;
        }
        match (generated(&made, port), port.need) {
            (Some(v), _) => inputs.push(Some(v)),
            (None, crate::Need::Always) => {
                return Ok(if crate::known::silent(c).is_empty() {
                    crate::known::StateReads::Declared
                } else {
                    crate::known::StateReads::NotCovered(format!("no known answers, and no generator its type lists gives its input `{}` ({})", port.name, port.category_name()))
                });
            }
            (None, _) => inputs.push(None),
        }
    }
    crate::known::undeclared_state_reads(lib, c, &[inputs], &seen)
}

/// Every component of the library with what the check of undeclared state reads made of it
/// ([`state_reads`]): `Err` where it writes its state and reads it without declaring it.
pub fn undeclared_state_reads(lib: &Library) -> Vec<(&'static str, Result<crate::known::StateReads, String>)> {
    let made = lib.made();
    made.parts.iter().map(|p| (p.name, state_reads(lib, &p.component))).collect()
}

/// A node with the knobs it gets: `seed` where declared.
pub(crate) fn node(id: &str, component: &str, c: &Component, unit: Option<&str>, api: Option<&str>, seed: u32) -> NodeSpec {
    NodeSpec {
        id: id.into(),
        component: component.into(),
        knobs: c.knobs.iter().filter(|k| k.name == "seed").map(|k| (k.name.into(), seed as f64)).collect(),
        unit: unit.map(Into::into),
        api: api.map(Into::into),
        on: vec![],
        by: None,
        of: None,
        places: Default::default(),
    }
}

pub(crate) fn edge(from: (&str, &str), to: (&str, &str)) -> EdgeSpec {
    EdgeSpec {
        from: End { node: from.0.into(), port: from.1.into() },
        to: End { node: to.0.into(), port: to.1.into() },
        fuse: None,
        iterated: false,
        late: false,
        asynchronous: false,
        knobs: vec![],
        gates: vec![],
        observe: None,
        places: Default::default(),
    }
}

/// Where a check puts the component: a unit (`None`: the default one) and an API.
#[derive(Clone)]
pub struct Place {
    /// The unit's name and its one device (`None`: the default unit, on the host).
    pub unit: Option<(String, String)>,
    /// The API it runs in.
    pub api: &'static str,
    /// As a score's key shows it: `API on DEVICE`.
    pub shown: String,
}

/// Every placement `c`'s code offers: each API some function of it runs in and every open
/// function does ([`Component::runs_in`], [`Library::open_in`]), on the first device slot that
/// API reaches: its code is the same on each, so a further slot is nothing more to check. Its
/// open functions run where their callers do, the check's consumers at the place; where the node
/// cannot be put whole ([`Library::has_code`]) only they run there.
pub fn placements(lib: &Library, c: &Component) -> Vec<Place> {
    let mut out = vec![];
    for (name, decl) in lib.apis() {
        let some = (0..c.functions.len()).any(|f| c.runs_in(f, name, decl.facts.native));
        if !some || !lib.open_in(c, name) {
            continue;
        }
        if let Some(reach) = (decl.reaches)().first() {
            let unit = (!reach.host).then(|| (format!("k_{}", reach.device), reach.device.to_string()));
            out.push(Place { unit, api: name, shown: format!("{name} on {}", reach.device) });
        }
    }
    out
}

/// Why `c`'s code offers no placement ([`placements`] empty): of each API its functions list,
/// what keeps it from being one.
pub(crate) fn unplaced(lib: &Library, c: &Component) -> String {
    let mut apis: Vec<&'static str> = vec![];
    for a in c.functions.iter().flat_map(|f| &f.apis) {
        if !apis.contains(a) {
            apis.push(a);
        }
    }
    if apis.is_empty() {
        return "its code offers no placement: none of its functions lists an API to run in".into();
    }
    let why: Vec<String> = apis
        .iter()
        .map(|a| match (lib.apis().iter().find(|(n, _)| n == a), c.functions.iter().find(|f| f.domain == crate::Domain::Open && !f.apis.contains(a))) {
            (None, _) => format!("`{a}`: the library lacks it"),
            (_, Some(f)) => format!("`{a}`: its open function `{}` has no code there", f.name),
            (Some((_, d)), None) if !d.facts.native && c.code(a).is_none() => format!("`{a}`: it gives no code text in it"),
            (Some((_, d)), None) if (d.reaches)().is_empty() => format!("`{a}`: it reaches no device"),
            (Some(_), None) => format!("`{a}`: offered"),
        })
        .collect();
    format!("its code offers no placement: {}", why.join("; "))
}

/// A fragment of structure providing a value: its nodes and edges, and the node and port giving it.
type Way = (Generated, String, &'static str);

/// Per type of the library's ports stating its splits and each split stated of it, once each and
/// found by itself (by the type's name and the split's): how many values its generators gave (as a
/// component's inputs are given theirs) that split into pieces and joined by the join they carry
/// come back word for word, or the first that did not. Each value is split over a few grids among
/// a few member counts, 1 among them and more members than it has elements, as its type divides
/// it and as it does not; the shares are checked to hold together every cell once. A type nothing
/// gives is checked over values its stored form makes of drawn words; one of no stored form to
/// compare by fails, saying so.
pub fn split_round_trips(lib: &Library) -> Vec<(&'static str, &'static str, Result<usize, String>)> {
    let Some(&(api, _)) = lib.apis().iter().find(|(_, a)| a.facts.native) else { return vec![] };
    let place = Place { unit: None, api, shown: String::new() };
    let mut seen: Vec<(TypeId, crate::split::Identity)> = vec![];
    let mut out = vec![];
    for (_, c) in components(lib) {
        let ports = c.inputs.iter().chain(&c.outputs);
        for (port, split) in ports.flat_map(|p| p.splittings.iter().map(move |s| (p, s))).filter(|(_, s)| !s.is_rejoin()) {
            let stated = (port.typed(), split.identity());
            if seen.contains(&stated) {
                continue;
            }
            seen.push(stated);
            // What the type's own code panics of is a finding.
            let tried = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| round_trips(lib, port, split, &place)));
            let tried = tried.unwrap_or_else(|p| Err(format!("its split panicked: {}", crate::compile::panic_text(&*p))));
            out.push((port.ty_name, split.name(), tried));
        }
    }
    out
}

/// [`split_round_trips`] of the type of `port`, splitting as `split`.
fn round_trips(lib: &Library, port: &crate::Port, split: &crate::Splitting, place: &Place) -> Result<usize, String> {
    let (values, of) = values_of(lib, port, place).map_err(|e| format!("it states a split and {e}"))?;
    for (from, form, words) in &values {
        // Of a value holding other parts than the port, that split of the variant holding those.
        let variant = port.holding(form.held);
        let other = variant.splitting_named(split.name()).filter(|_| form.held != port.held);
        back(other.unwrap_or(split), form, words).map_err(|e| format!("{from}, {e}"))?;
    }
    Ok(of)
}

/// A value to check what its type states by: where it is from, its stored form and its words.
type Valued = (String, Stored, Vec<u32>);

/// Values of the type of `port` to check what the type states by, and how many ways of providing
/// one there were. Those the type's generators give (as a component's inputs are given theirs); of
/// a type nothing gives, those its stored form makes of drawn words, as those values hold them.
fn values_of(lib: &Library, port: &crate::Port, place: &Place) -> Result<(Vec<Valued>, usize), String> {
    let stored = port.stored_form().ok_or("no stored form to compare its values by")?;
    let ways = providers(lib, port, &[], &[], place, 0, 4, false);
    let mut out = vec![];
    if ways.is_empty() {
        let drawn = |len: usize| -> Vec<u32> { (0..len * stored.words).map(|i| (i as u32).wrapping_mul(2_654_435_761) % 1000).collect() };
        for len in [0, 1, 5, 37] {
            // As a value holds them: words of no value of the type are made one first.
            let words = (stored.upload)(&(stored.download)(&drawn(len), None, stored.held));
            out.push((format!("{len} elements drawn"), stored, words));
        }
        return Ok((out, 1));
    }
    for (k, ((mut fed, id, given), _)) in ways.into_iter().enumerate() {
        fed.output(lib, "value".into(), crate::structure::End { node: id, port: given.into() });
        let mut p = Program::compile_fed(&fed, lib, Options::default()).map_err(|e| format!("way {k}: {e:?}"))?;
        let outputs = p.next_stored().map_err(|f| format!("way {k}: a run failed: {f}"))?;
        let (_, words, form) = &outputs[0];
        out.push((format!("way {k}"), *form, words.to_vec()));
    }
    let count = out.len();
    Ok((out, count))
}

/// Per stored type of the library's ports and each way it states of becoming a raw stream
/// ([`crate::Way`]; the one its stored form gives among them), found by itself: how many values its
/// generators gave (or its stored form made of drawn words) that written and read again are the
/// value, or within what the way states it loses; or the first that was not, naming the values of
/// the way's knobs. Each value is written at the knobs' defaults, and at each mode of each knob, or
/// each end of its range, the others at theirs.
pub fn way_round_trips(lib: &Library) -> Vec<(String, &'static str, Result<usize, String>)> {
    let Some(&(api, _)) = lib.apis().iter().find(|(_, a)| a.facts.native) else { return vec![] };
    let place = Place { unit: None, api, shown: String::new() };
    let mut out = vec![];
    for (ty, port) in crate::input::stored_types(lib).into_iter().filter(|(_, p)| p.stored.is_some()) {
        let values = values_of(lib, &port, &place);
        for way in port.ways() {
            // What the type's own code panics of is a finding.
            let tried = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let (values, of) = values.as_ref().map_err(String::clone)?;
                values.iter().try_for_each(|(from, form, words)| written_back(&port, way.name(), form, words).map_err(|e| format!("{from}{e}")))?;
                Ok(*of)
            }));
            let tried = tried.unwrap_or_else(|p| Err(format!("its way panicked: {}", crate::compile::panic_text(&*p))));
            out.push((ty.clone(), way.name(), tried));
        }
    }
    out
}

/// Whether the value of `words` (of form `form`) of the type of `port` is read back from the stream
/// the way named `way` writes of it, at each setting of the way's knobs [`way_round_trips`] tries;
/// else why not.
fn written_back(port: &crate::Port, way: &str, form: &Stored, words: &[u32]) -> Result<(), String> {
    // Of a value holding other parts than the port, that way of the variant holding those.
    let port = port.holding(form.held);
    let ways = port.ways();
    let by = ways.iter().find(|w| w.name() == way).ok_or(": the variant of its type holding its parts states no such way")?;
    let defaults: Vec<(&'static str, f64)> = by.knobs().iter().map(|k| (k.name, k.default_value())).collect();
    let mut settings = vec![defaults.clone()];
    for (at, k) in by.knobs().iter().enumerate() {
        let ends = k.range.filter(|_| k.modes.is_empty()).map(|(low, high)| [low, high]);
        for value in k.modes.iter().map(|m| m.value).chain(ends.into_iter().flatten()) {
            let mut set = defaults.clone();
            set[at].1 = k.rounded(value);
            settings.push(set);
        }
    }
    for values in settings {
        let said: String = values.iter().map(|(n, v)| format!(", {n} {v}")).collect();
        let knobs = crate::Knobs { values, ..crate::Knobs::default() };
        let stream = by.write(&port, &(form.download)(words, None, form.held), &knobs);
        let read = by.read(&port, stream.bytes(), &[], &knobs).map_err(|e| format!("{said}: not read back: {e}"))?;
        lost(form, words, &(form.upload)(&read), by.loses()).map_err(|e| format!("{said}: {e}"))?;
    }
    Ok(())
}

/// Whether the elements `read` (of form `form`) are those `written`, or within `loses` rounding
/// steps of them in the type's own measure; else the first that is not.
fn lost(form: &Stored, written: &[u32], read: &[u32], loses: Option<u64>) -> Result<(), String> {
    if written.len() != read.len() {
        return Err(format!("{} elements written, {} read back", written.len() / form.words, read.len() / form.words));
    }
    for (k, (a, b)) in written.chunks(form.words).zip(read.chunks(form.words)).enumerate().filter(|(_, (a, b))| a != b) {
        let differs = form.measure.filter(|_| loses.is_some()).map(|m| m(a, b, form.held));
        let within = |d: &crate::Difference| d.steps.is_some_and(|s| loses.is_some_and(|most| s <= most));
        if !differs.is_some_and(|d| d.iter().all(within)) {
            let states = loses.map_or("nothing".into(), |n| format!("{n} rounding steps"));
            return Err(format!("element {k} is read back as another, and the way states that it loses {states}: {b:?} for {a:?}"));
        }
    }
    Ok(())
}

/// Whether the value of `words` (of form `stored`) split as `split` joins back to it word for
/// word, over a few grids its elements fill (a row, a column, the squarest), each among a few
/// member counts: its shares together every cell once, and its pieces joining as those of a
/// division no type chooses do too (each member every n-th cell); else why not.
fn back(split: &crate::Splitting, stored: &Stored, words: &[u32]) -> Result<(), String> {
    let whole = (stored.download)(words, None, stored.held);
    let count = split.count(&whole) as u32;
    let squarest = (1..=count.isqrt()).rev().find(|w| count.is_multiple_of(*w)).unwrap_or(1);
    let mut grids = vec![[count, 1], [1, count], [squarest, count / squarest]];
    grids.dedup();
    for extent @ [w, h] in grids {
        for members in [1, 2, 3, 7, count as usize + 3] {
            let every_nth = |k: usize| Cells::new((k as u32..count).step_by(members).map(|i| i..i + 1));
            let divisions = [("its shares", split.shares(extent, members)?), ("every n-th cell", (0..members).map(every_nth).collect())];
            for (named, shares) in divisions {
                let pieces = shares.into_iter().map(|cells| (cells.clone(), split.piece(&whole, &cells))).collect();
                if (stored.upload)(&split.join(pieces, None)) != words {
                    return Err(format!("{members} members of {w} by {h} elements ({named}): joined, the pieces are not the value split"));
                }
            }
        }
    }
    Ok(())
}

/// How many generators deep an input is made: what a chain of the types' lists needs (an open
/// function asking another node's, made from a query, from a volume, from a world's changes).
const DEPTH: usize = 5;

/// Every way of providing a value to input `port` inside each of `inside` to a node at `place`,
/// what its generators are fed inside the regions of their types among `made`, in the order to
/// try ([`ways_of`]); with `truth`, by those giving the truth of what they give too.
#[allow(clippy::too_many_arguments)]
fn providers(lib: &Library, port: &crate::Port, inside: &[Region], made: &[Region], place: &Place, seed: u32, cap: usize, truth: bool) -> Vec<Provided> {
    ways_of(lib, port, inside, made, place, DEPTH, seed, cap, truth, &mut HashMap::new())
}

/// A way of providing a value, and whether it is a case of its own (another generator of its
/// type, or such a way of an input of its generator) rather than the first way placed
/// otherwise.
type Provided = (Way, bool);

/// What the ways of an input are found by ([`ways_of`]): its type, the parts it reads, the
/// regions (with their numbers) and the depth.
type Asked = (TypeId, Vec<&'static str>, Vec<(&'static str, Option<u64>)>, usize);

/// The ways found per [`Asked`].
type Found = HashMap<Asked, Vec<Provided>>;

/// Whether output `out` gives every part input `input` reads, a part by its path (`PART.SUB`),
/// those its type gives itself ([`crate::Follows`]) counted, but those its type's input nodes
/// state ([`crate::Parts::stated`]), which no provider gives; one carrying the parts of what it
/// is made from may give any (where that lacks one, the way is refused as it is compiled, naming
/// the part).
pub(crate) fn covers(out: &crate::Port, input: &crate::Port) -> bool {
    let within = |a: &str, b: &str| a.strip_prefix(b).is_some_and(|t| t.starts_with('.'));
    let stated = |r: &str| input.parts.as_ref().is_some_and(|t| t.stated.iter().any(|s| r == *s || within(r, s)));
    let given = |r: &str| out.parts.as_ref().is_some_and(|p| out.given_bits(p.bits([r])) != 0);
    !out.carries.is_empty() || input.reads.iter().all(|(r, _)| stated(r) || given(r) || out.gives.iter().any(|g| r == g || within(r, g) || within(g, r)))
}

/// [`providers`], the ways found kept in `known`. The providers are the generators the input's
/// type lists ([`crate::Port::generators`](field@crate::Port::generators)) giving what it reads
/// and staying inside `inside`, in its order, and no other part of the library: adding one
/// changes no check's inputs. One giving the truth of what it gives too is there for that truth:
/// it is among them only with `truth`, where that is asked.
/// The ways, a sum and never a product: each generator's first way (its inputs at their first
/// ways), left to the compiler, then at `place` where it has code there; then the first
/// generator's inputs' other ways, one input at a time, the others at their first, those of the
/// same data together ([`Together`]). A generator whose first ways of such inputs have no source
/// in common gives none. The first
/// way is the reference generator's; a generator's own inputs are made the same way, inside the
/// regions of their type among `made`, else anywhere.
#[allow(clippy::too_many_arguments)]
fn ways_of(lib: &Library, port: &crate::Port, inside: &[Region], made: &[Region], place: &Place, depth: usize, seed: u32, cap: usize, truth: bool, known: &mut Found) -> Vec<Provided> {
    if depth == 0 {
        return vec![];
    }
    let ty = port.typed();
    let number = |r: &Region| if let Takes::Number(n) = r.takes { Some(n.to_bits()) } else { None };
    let key: Asked = (ty, port.reads.iter().map(|(r, _)| *r).collect(), inside.iter().map(|r| (r.name, number(r))).collect(), depth);
    if let Some(ways) = known.get(&key) {
        return ways.clone();
    }
    let unit = place.unit.as_ref().map(|(k, _)| k.as_str());
    let lib_made = lib.made();
    // Each provider: its part, the output giving the value, the knobs keeping it inside.
    type Giver<'a> = (&'a crate::meta::Part, usize, Vec<(String, f64)>);
    let mut generators: Vec<Giver> = vec![];
    for name in port.generators {
        let Some(p) = lib_made.part(name).filter(|p| p.meaning == Some(Meaning::Generator)) else { continue };
        let Some(o) = p.component.outputs.iter().position(|o| o.typed() == ty && o.truth_of.is_none() && covers(o, port)) else { continue };
        if !truth && truth_given(&p.component, p.component.outputs[o].name).is_some() {
            continue;
        }
        if let Some(stay) = staying(&p.component.outputs[o], inside) {
            generators.push((p, o, stay));
        }
    }
    let mut firsts: Vec<Provided> = vec![];
    let mut rest: Vec<Provided> = vec![];
    for (p, o, stay) in generators {
        let c = &*crate::lists::fed(&p.component);
        let lead = firsts.is_empty();
        // Its inputs, each with its ways; none where one it always needs has none.
        let mut inputs: Vec<(usize, Vec<Provided>)> = vec![];
        let mut fed = true;
        for (i, input) in c.inputs.iter().enumerate().filter(|(_, p)| !p.list) {
            let within: Vec<Region> = made.iter().filter(|m| (m.ty)() == input.typed()).copied().collect();
            let ways = ways_of(lib, input, &within, made, place, depth - 1, seed, cap, false, known);
            if !ways.is_empty() {
                inputs.push((i, ways));
            } else if input.need == Need::Always {
                fed = false;
                break;
            }
        }
        let together = Together::of(&same_data(lib, c), &inputs.iter().map(|(i, ways)| (*i, ways.iter().map(|(w, _)| w).collect())).collect::<Vec<_>>());
        let at_first = vec![0; inputs.len()];
        if !fed || !together.agree(&at_first) {
            continue;
        }
        // At `place` only where it has code there: else no way, refused whatever the device.
        let at_place = lib.has_code(c, place.api).then_some((unit, Some(place.api)));
        for (j, (k, api)) in [(None, None)].into_iter().chain(at_place).enumerate() {
            let fed_by = |picks: &[usize]| -> Way {
                let mut g = Generated::new(check_structure());
                let mut n = node("p", p.name, c, k, api, seed);
                n.knobs.extend(stay.iter().cloned());
                g.node(n, true);
                for ((i, ways), &w) in inputs.iter().zip(picks) {
                    let ((way, id, out), _) = &ways[w];
                    let from = g.splice(lib, way, &way_prefix(*i, w), id);
                    g.edge(lib, edge((&from, out), ("p", c.inputs[*i].name)));
                }
                (g, "p".to_string(), c.outputs[o].name)
            };
            firsts.push((fed_by(&at_first), !lead && j == 0));
            // The other ways of its inputs, one at a time or together: of the lead provider,
            // unplaced.
            if lead && j == 0 {
                let mut others = together.alone(&at_first);
                others.truncate(cap);
                rest.extend(others.into_iter().map(|(f, w, picks)| (fed_by(&picks), inputs[f].1[w].1)));
                for members in together.moves(&at_first) {
                    let mut picks = at_first.clone();
                    members.iter().for_each(|(f, ways)| picks[*f] = ways[0]);
                    rest.push((fed_by(&picks), true));
                }
            }
        }
    }
    firsts.extend(rest);
    firsts.truncate(cap);
    known.insert(key, firsts.clone());
    firsts
}

/// The groups of inputs of `c` its node type states to be of the same data
/// ([`crate::NodeType::same`]), by index, those `c` has of each: two at least.
pub(crate) fn same_data(lib: &Library, c: &Component) -> Vec<Vec<usize>> {
    let made = lib.made();
    let Some(t) = made.type_at(c) else { return vec![] };
    let at = |name: &&str| c.inputs.iter().position(|i| i.name == *name);
    made.types[t].1.same.iter().map(|g| g.iter().filter_map(at).collect::<Vec<_>>()).filter(|g| g.len() > 1).collect()
}

/// The inputs of `c` its node type states to be the value of another of the run before
/// ([`crate::NodeType::before`]), each with that other, by index: those of which `c` has both.
pub(crate) fn before(lib: &Library, c: &Component) -> Vec<(usize, usize)> {
    before_in(&lib.made(), c)
}

/// [`before`] by the types `made` holds.
fn before_in(made: &crate::meta::Made, c: &Component) -> Vec<(usize, usize)> {
    let Some(t) = made.type_at(c) else { return vec![] };
    let at = |name: &str| c.inputs.iter().position(|i| i.name == name);
    made.types[t].1.before.iter().filter_map(|(then, now)| Some((at(then)?, at(now)?))).collect()
}

/// A node a way's value is made from in the end: its component and its knobs, by name.
type Source = (String, Vec<(String, u64)>);

/// The sources of `way`: its nodes reading no other.
fn sources(way: &Way) -> Vec<Source> {
    let joined = way.0.joined();
    let made = joined.nodes.iter().filter(|n| !joined.edges.iter().any(|e| e.to.node == n.id)).map(|n| {
        let mut knobs: Vec<(String, u64)> = n.knobs.iter().map(|(k, v)| (k.clone(), v.to_bits())).collect();
        knobs.sort();
        (n.component.clone(), knobs)
    });
    made.collect()
}

/// The feeds of one node and those among them of the same data: the ways of a group agree where
/// all the sources of one of them ([`sources`]) are sources of every other (a query of a world,
/// and hits made from that world and a camera). Feeds and their ways by index.
struct Together {
    groups: Vec<Vec<usize>>,
    /// Per feed, per way, its sources (of a feed in no group: none said), each source by a number.
    made: Vec<Vec<Vec<usize>>>,
}

impl Together {
    /// Of `feeds`, each the input it feeds and its ways, the inputs of each of `same` one group.
    fn of(same: &[Vec<usize>], feeds: &[(usize, Vec<&Way>)]) -> Together {
        let at = |input: &usize| feeds.iter().position(|(i, _)| i == input);
        let groups: Vec<Vec<usize>> = same.iter().map(|g| g.iter().filter_map(at).collect::<Vec<_>>()).filter(|g| g.len() > 1).collect();
        let mut known: Vec<Source> = vec![];
        let mut number = |s: Source| {
            known.iter().position(|k| *k == s).unwrap_or_else(|| {
                known.push(s);
                known.len() - 1
            })
        };
        let mut made: Vec<Vec<Vec<usize>>> = vec![];
        for (f, (_, ways)) in feeds.iter().enumerate() {
            let grouped = groups.iter().any(|g| g.contains(&f));
            made.push(ways.iter().map(|w| if grouped { sources(w).into_iter().map(&mut number).collect() } else { vec![] }).collect());
        }
        Together { groups, made }
    }

    /// Whether way `w` of feed `f` is made from all of `sources`.
    fn holds(&self, f: usize, w: usize, sources: &[usize]) -> bool {
        sources.iter().all(|s| self.made[f][w].contains(s))
    }

    /// Whether the ways `picks` (one per feed) of every group agree.
    fn agree(&self, picks: &[usize]) -> bool {
        self.groups.iter().all(|g| g.iter().any(|&m| g.iter().all(|&f| self.holds(f, picks[f], &self.made[m][picks[m]]))))
    }

    /// The picks differing from `picks` in one feed alone, each other way of it once, those
    /// that agree: each with the feed and its way.
    fn alone(&self, picks: &[usize]) -> Vec<(usize, usize, Vec<usize>)> {
        let mut found = vec![];
        for (f, ways) in self.made.iter().enumerate() {
            for w in (0..ways.len()).filter(|&w| w != picks[f]) {
                let mut other = picks.to_vec();
                other[f] = w;
                if self.agree(&other) {
                    found.push((f, w, other));
                }
            }
        }
        found
    }

    /// The moves of a group to other data than `picks` hold: per other source (or least set of
    /// them) every member has a way from, each member with its ways from it, one at least; a
    /// member made from it already stays. Those moving one member alone are among
    /// [`Together::alone`]. A sum over the sources, whatever the members' ways are many.
    fn moves(&self, picks: &[usize]) -> Vec<Vec<(usize, Vec<usize>)>> {
        let mut found = vec![];
        for g in &self.groups {
            let from = |sources: &[usize]| -> Vec<(usize, Vec<usize>)> {
                let ways = |f: usize| match self.holds(f, picks[f], sources) {
                    true => vec![picks[f]],
                    false => (0..self.made[f].len()).filter(|&w| self.holds(f, w, sources)).collect(),
                };
                g.iter().map(|&f| (f, ways(f))).collect()
            };
            let mut shared: Vec<&Vec<usize>> = vec![];
            for s in g.iter().flat_map(|&f| &self.made[f]) {
                if !shared.contains(&s) && from(s).iter().all(|(_, ways)| !ways.is_empty()) {
                    shared.push(s);
                }
            }
            let within = |a: &[usize], b: &[usize]| a.iter().all(|s| b.contains(s));
            let least = shared.iter().filter(|s| !shared.iter().any(|t| within(t, s) && !within(s, t)));
            let moved = |members: &Vec<(usize, Vec<usize>)>| members.iter().filter(|(f, ways)| *ways != [picks[*f]]).count() > 1;
            found.extend(least.map(|s| from(s)).filter(moved));
        }
        found
    }
}

/// Whether component `name` is a generator: fed only by generators, feeding a structure from
/// outside ([`Generated`]).
fn generator(lib: &Library, name: &str) -> bool {
    lib.made().part(name).is_some_and(|p| p.meaning == Some(Meaning::Generator))
}

/// The regions among `made` of values `c` itself neither takes nor gives: of what its inputs are
/// made from.
fn deep(c: &Component, made: &[Region]) -> Vec<Region> {
    made.iter().filter(|m| !c.inputs.iter().chain(&c.outputs).any(|p| p.typed() == (m.ty)())).copied().collect()
}

/// Whether the way can feed a node at `place`: what it gives is a stored value, carried there
/// from where it is made, or open functions with code at `place`, as all those they call.
fn runs_at(lib: &Library, way: &Way, place: &Place) -> bool {
    fn at(lib: &Library, way: &Way, place: &Place, id: &str, port: &str) -> bool {
        let joined = way.0.joined();
        let Some(n) = joined.nodes.iter().find(|n| n.id == id) else { return false };
        let made = lib.made();
        let Some(c) = made.part(&n.component).map(|p| &p.component) else { return false };
        // A stored value is made where it can be and carried here.
        if c.outputs.iter().any(|o| o.name == port && o.stored_form().is_some()) {
            return true;
        }
        let open = |e: &&crate::structure::EdgeSpec| e.to.node == id && c.inputs.iter().any(|i| i.name == e.to.port && i.stored_form().is_none());
        lib.has_code(c, place.api) && joined.edges.iter().filter(open).all(|e| at(lib, way, place, &e.from.node, &e.from.port))
    }
    at(lib, way, place, &way.1, way.2)
}

/// Whether the way holds a value of each type `made` has regions of: then they lie inside.
fn makes(lib: &Library, way: &Way, made: &[Region]) -> bool {
    made.iter().all(|m| way.0.joined().nodes.iter().any(|n| lib.made().part(&n.component).is_some_and(|p| p.component.outputs.iter().any(|o| o.typed() == (m.ty)()))))
}

/// The knobs a provider's output `port` is set with to stay inside each of `inside` (their
/// numbers given), or `None` when it states no way to stay inside one of them. A region's number
/// is given to the knob the provider's own statement of it names.
pub(crate) fn staying(port: &crate::Port, inside: &[Region]) -> Option<Vec<(String, f64)>> {
    let mut knobs = vec![];
    for r in inside {
        let w = port.within.iter().find(|w| w.region == *r)?;
        knobs.extend(w.when.iter().map(|(k, v)| (k.to_string(), *v)));
        match (w.region.takes, r.takes) {
            (Takes::Knob(k), Takes::Number(n)) => knobs.push((k.to_string(), n)),
            (own, asked) if own == asked => {}
            _ => return None,
        }
    }
    Some(knobs)
}

/// How a check sets its reference and what it makes: the reference's knob settings and rank
/// ([`Policy`]), how many ranks (one node each), and the regions of a corner case's made values ([`crate::Case::made`]).
#[derive(Clone, Copy)]
struct Setup<'a> {
    setting: &'a [(&'static str, f64)],
    rank: Option<Rank>,
    ranks: usize,
    made: &'a [Region],
}

/// The id of the reference's node of rank `k`: `r`, then `r1`, `r2`, ...
fn ref_id(k: usize) -> String {
    if k == 0 { "r".into() } else { format!("r{k}") }
}

/// The name of reference output `port` of the node of rank `k`.
fn ref_output(port: &str, k: usize) -> String {
    if k == 0 { format!("{port}~reference") } else { format!("{port}~reference~{k}") }
}

/// The inputs among `inputs` of output `port`'s type, by name: those whose values the output's
/// are counted changed from ([`Changed`]); none for most outputs (a storage, a query, a ray).
fn alike_inputs<'a>(port: &'a crate::Port, inputs: &'a [crate::Port]) -> impl Iterator<Item = &'static str> + 'a {
    inputs.iter().filter(|i| i.typed() == port.typed()).map(|i| i.name)
}

/// The name of the structure output showing the truth the reference gives of output `port`.
fn truth_output(port: &str) -> String {
    format!("{port}~truth")
}

/// The name of the structure output showing what input `port` of the checked node was fed.
fn fed_output(port: &str) -> String {
    format!("{port}~fed")
}

/// The output of `c` giving the truth of its output `output`, if one does.
fn truth_given(c: &Component, output: &str) -> Option<&'static str> {
    c.outputs.iter().find(|t| t.truth_of == Some(output)).map(|t| t.name)
}

/// The parts on demand reference output `theirs` gives itself that the checked output `ours`
/// neither gives nor may carry from an input of its (`inputs`) whose type states a part of that
/// name (none of one standing as a member, whose value that part is): a part on demand is asked only where a consumer wants it, and the check wants of a
/// reference no more than the technique answers.
fn unasked(ours: &crate::Port, inputs: &[crate::Port], theirs: &crate::Port) -> Vec<&'static str> {
    let carried = |q: &str| {
        ours.carries.iter().filter_map(|c| inputs.iter().find(|i| i.name == *c)).any(|i| i.parts.as_ref().is_some_and(|t| t.parts.iter().any(|p| p.name == q)))
    };
    if theirs.standing().is_some() {
        return vec![];
    }
    theirs.gives.iter().copied().filter(|q| !ours.gives.contains(q) && !carried(q)).collect()
}

/// The structure every check builds on: one whose values made inside it say their knobs needing
/// recompilation at their values in the checks ([`BuiltStructure::checked`]).
fn check_structure() -> BuiltStructure {
    BuiltStructure { checked: true, ..BuiltStructure::default() }
}

/// The structures comparing `name` (node `c`) with `reference` (nodes `r`, `r1`, ..., one per
/// rank) at `place` for one seed, in the order to try; outputs named `PORT` and
/// `PORT~reference` (`PORT~reference~K` for rank `K`). With `whole` the node is placed there;
/// without, only the probes of its open outputs are (so its open functions run there, compiled
/// into the probes' code) and the node goes where the compiler puts it.
#[allow(clippy::too_many_arguments)]
fn structures(lib: &Library, name: &str, c: &Component, reference: &str, r: &Component, place: &Place, seed: u32, cap: usize, whole: bool, modes: &[(&'static str, Mode)], setup: &Setup) -> Result<Candidates, String> {
    if probes_contract(c, r) {
        let sets = contract_structures(lib, name, c, reference, r, place, seed, whole, modes).into_iter().map(|g| (g, vec![], Together::of(&[], &[]))).collect();
        return Ok(Candidates { sets, shown: vec![], alike: vec![] });
    }
    let unit = place.unit.as_ref().map(|(k, _)| k.as_str());
    let mut base = Generated::new(check_structure());
    if let Some((k, d)) = &place.unit {
        base.structure.topology.units.push(UnitSpec::on(k, &[d]));
    }
    let mut n = if whole { node("c", name, c, unit, Some(place.api), seed) } else { node("c", name, c, None, None, seed) };
    n.knobs.extend(knob_modes(c, modes));
    base.node(n, generator(lib, name));
    let refs: Vec<String> = (0..setup.ranks).map(ref_id).collect();
    for (k, id) in refs.iter().enumerate() {
        let mut n = node(id, reference, r, None, None, seed);
        n.knobs.extend(followed(c, r, modes));
        n.knobs.extend(setup.setting.iter().map(|(knob, v)| (knob.to_string(), *v)));
        n.knobs.extend(setup.rank.map(|rank| (rank.knob.to_string(), k as f64)));
        base.node(n, generator(lib, reference));
    }
    // Each node's own iterated edges closed: run to the end of the rounds, what they leave is
    // compared; the outputs fed back are each round's work, the node's own choice, not compared.
    let (ci, ri) = (iterations(c), iterations(r));
    let nodes: Vec<(&str, &Component, &Pairs)> = std::iter::once(("c", c, &ci)).chain(refs.iter().map(|id| (id.as_str(), r, &ri))).collect();
    for (who, n, pairs) in nodes {
        for &(o, i) in pairs {
            let mut e = edge((who, n.outputs[o].name), (who, n.inputs[i].name));
            e.iterated = true;
            base.edge(lib, e);
        }
    }
    // Outputs: through a probe of their type at each node where the library has one (open
    // ones must have one; a stored type's probe judges what its contract leaves free, such as
    // order), stored ones without a probe directly.
    let mut shown: Vec<(usize, Shown)> = vec![];
    let mut alike = vec![];
    // An input that is another's value of before is shown no feed of its own to count from.
    let now: Vec<crate::Port> = {
        let then = before(lib, c);
        c.inputs.iter().enumerate().filter(|(i, _)| !then.iter().any(|(t, _)| t == i)).map(|(_, p)| p.clone()).collect()
    };
    // Of a port standing as one member, that member alone.
    let parts = |p: &crate::Port| match p.standing() {
        Some(_) => p.gives[..1].to_vec(),
        None => p.parts.as_ref().map_or(vec![], |t| t.parts.iter().map(|q| q.name).collect::<Vec<_>>()),
    };
    // A truth the checked component gives (a reference checked against itself) is no output
    // of its type: nothing pairs with it.
    for (o, port) in c.outputs.iter().enumerate().filter(|(_, p)| p.truth_of.is_none()) {
        // One the reference does not give is compared with nothing ([`uncompared`]).
        let Some(rk) = pairing(port, &r.outputs) else { continue };
        if ci.iter().any(|&(k, _)| k == o) || ri.iter().any(|&(k, _)| k == rk) {
            continue;
        }
        let ro = r.outputs[rk].name;
        // Parts on demand the reference gives that the checked output does not are never asked
        // of either ([`unasked`]): only what both give is compared.
        let unasked = unasked(port, &c.inputs, &r.outputs[rk]);
        let parts = |p: &crate::Port| parts(p).into_iter().filter(|q| !unasked.contains(q)).collect::<Vec<_>>();
        // A probe of the type: one input of it; its other inputs fed by providers.
        let probe = probe_of(&lib.made(), port.typed()).map(|(p, at)| (p.name, p.component.clone(), at));
        if port.stored_form().is_some() && probe.is_none() {
            base.output(lib, port.name.into(), End { node: "c".into(), port: port.name.into() });
            let mut names = vec![(port.name.to_string(), parts(port))];
            for (k, id) in refs.iter().enumerate() {
                base.output(lib, ref_output(port.name, k), End { node: id.clone(), port: ro.into() });
                names.push((ref_output(port.name, k), parts(&r.outputs[rk])));
            }
            if let (Some(truth), Some(id)) = (r.outputs.iter().find(|t| t.truth_of == Some(ro)), refs.first()) {
                base.output(lib, truth_output(port.name), End { node: id.clone(), port: truth.name.into() });
                names.push((truth_output(port.name), parts(truth)));
            }
            if !unasked.is_empty() {
                base.structure.asked.extend(names.iter().cloned().map(|(n, q)| (n, q.into_iter().map(str::to_string).collect())));
            }
            shown.push((o, names));
            alike.extend(alike_inputs(port, &now).map(|i| (port.name, i)));
            continue;
        }
        let (probe, pc, probed) = probe.ok_or(format!("no probe of {}", port.category_name()))?;
        // The probe asks inside the regions of a corner case made of what it asks.
        let made: Vec<Region> = setup.made.iter().filter(|m| (m.ty)() == port.typed()).copied().collect();
        let stay = staying(&pc.inputs[probed], &made).ok_or_else(|| format!("the probe {probe} cannot ask inside {}", made.iter().map(|m| m.name).collect::<Vec<_>>().join(", ")))?;
        // Asked of the checked node, of the reference per rank and, where that gives one, of the
        // truth of its contract (no rank).
        let truth = r.outputs.iter().find(|t| t.truth_of == Some(ro)).zip(refs.first());
        let whos = std::iter::once(("c", port.name, unit, Some(place.api))).chain(refs.iter().map(|id| (id.as_str(), ro, None, None)));
        let whos = whos.enumerate().map(|(k, w)| (Some(k), w)).chain(truth.map(|(t, id)| (None, (id.as_str(), t.name, None, None))));
        let mut names = vec![];
        for (k, (node_id, from, unit, api)) in whos {
            let who = if k.is_some() { node_id.to_string() } else { truth_output(node_id) };
            let id = format!("probe_{who}_{o}");
            let mut n = node(&id, probe, &pc, unit, api, seed);
            n.knobs.extend(stay.iter().cloned());
            base.node(n, generator(lib, probe));
            base.edge(lib, edge((node_id, from), (&id, pc.inputs[probed].name)));
            for (i, input) in pc.inputs.iter().enumerate().filter(|&(i, _)| i != probed) {
                let Some(((way, at, port), _)) = providers(lib, input, &[], &[], place, seed, cap, false).into_iter().next() else {
                    if input.need == Need::Always {
                        return Err(format!("nothing provides {} to the probe {probe}", input.category_name()));
                    }
                    continue;
                };
                let from = base.splice(lib, &way, &format!("q{o}{who}_{i}_"), &at);
                base.edge(lib, edge((&from, port), (&id, input.name)));
            }
            for out in &pc.outputs {
                let name = format!("{}.{}", port.name, out.name);
                let shown = match k {
                    Some(0) => name,
                    Some(k) => ref_output(&name, k - 1),
                    None => truth_output(&name),
                };
                names.push((shown.clone(), parts(out)));
                base.output(lib, shown, End { node: id.clone(), port: out.name.into() });
            }
        }
        if !unasked.is_empty() {
            base.structure.asked.extend(names.iter().cloned().map(|(n, q)| (n, q.into_iter().map(str::to_string).collect())));
        }
        shown.push((o, names));
    }
    // Inputs: each fed once, read by both; every way of feeding them tried.
    // Those the reference needs and the checked node lacks after its own, fed to the reference
    // alone.
    let mut feeds = vec![];
    let deep = deep(c, setup.made);
    let own_inputs = c.inputs.len();
    let lacked = r.inputs.iter().filter(|p| p.need != Need::Optional && pairing(p, &c.inputs).is_none());
    let c = &Component { inputs: c.inputs.iter().chain(lacked).cloned().collect(), ..c.clone() };
    let same = same_data(lib, c);
    let mut before = before(lib, c);
    let group = |i: usize| same.iter().position(|g| g.contains(&i));
    // An input an iterated edge feeds is fed by nothing else, a list by its members.
    let closed = |i: &usize| c.inputs[*i].list || ci.iter().any(|p| p.1 == *i);
    before.retain(|(then, now)| !closed(then) && !closed(now));
    // What feeds input `i` by its ways `ways` (each with whether it is a case of its own), or by the
    // value another input had the run before; the reference's port is none where it lacks it
    // ([`unpaired`]).
    let feed = |i: usize, (ways, own): (Vec<Way>, Vec<bool>), before: Option<usize>| {
        let input = &c.inputs[i];
        let paired = pairing(input, &r.inputs).map(|k| &r.inputs[k]);
        let needed = paired.is_some_and(|p| p.need != Need::Optional);
        // What an input fed from round to round starts as is needed with it.
        let begins = ci.iter().any(|p| c.inputs[p.1].starts_as == Some(input.name));
        // A list is left unconnected whole: by its first member.
        let listed = crate::lists::member(input.name).is_some_and(|m| m.1 > 0);
        Feed {
            input: i,
            member: input.standing().map(|_| input.reads[0].0.to_string()),
            c: input.name,
            refs: paired.map_or(vec![], |p| refs.iter().map(|id| (id.clone(), p.name)).collect()),
            ways,
            own,
            cases: None,
            spare: input.need == Need::Optional && input.exists_with().is_empty() && !needed && !begins && !listed,
            lacked: i >= own_inputs,
            before,
        }
    };
    for (i, input) in c.inputs.iter().enumerate().filter(|(i, _)| !closed(i) && !before.iter().any(|(then, _)| then == i)) {
        // Those that are its value of before read what it is fed too.
        let then: Vec<usize> = before.iter().filter(|(_, now)| *now == i).map(|(then, _)| *then).collect();
        let ri = pairing(input, &r.inputs);
        let mut inside = regions(c, modes, i);
        for region in then.iter().flat_map(|&t| regions(c, modes, t)) {
            if !inside.contains(&region) {
                inside.push(region);
            }
        }
        for m in setup.made.iter().filter(|m| (m.ty)() == input.typed()) {
            if !inside.contains(m) {
                inside.push(*m);
            }
        }
        // Inputs of one type are fed different samples, so that a node telling them apart is seen to.
        // One the reference lacks takes a seed no paired input has, of whatever type. Inputs of
        // the same data take one seed, which no other input of a type among theirs has.
        let like = match (group(i), ri) {
            (Some(g), _) => g,
            (None, Some(_)) => {
                let alike = |k: &usize| c.inputs[*k].typed() == input.typed();
                let taken = if same.iter().flatten().any(alike) { same.len() } else { 0 };
                taken + (0..i).filter(|k| group(*k).is_none() && !closed(k)).filter(alike).count()
            }
            (None, None) => c.inputs.len() + i,
        } as u32;
        let mut asked = reads_kept(c, modes, input);
        for read in then.iter().flat_map(|&t| reads_kept(c, modes, &c.inputs[t]).reads) {
            if !asked.reads.iter().any(|(part, _)| *part == read.0) {
                asked.reads.push(read);
            }
        }
        let mut ways = providers(lib, &asked, &inside, &deep, place, seed.wrapping_add(like.wrapping_mul(0x1_0001)), cap, i < own_inputs && c.outputs.iter().any(|o| o.towards == Some(input.name)));
        // An input made from none of it is sampled as usual.
        if ways.iter().any(|(w, _)| makes(lib, w, &deep)) {
            ways.retain(|(w, _)| makes(lib, w, &deep));
        }
        if ways.is_empty() {
            if input.need == Need::Always {
                let names: Vec<&str> = inside.iter().map(|r| r.name).collect();
                let inside = if names.is_empty() { String::new() } else { format!(" inside {}", names.join(", ")) };
                return Err(format!("nothing provides {}{inside}: no generator its type lists gives it", input.category_name()));
            }
            continue;
        }
        let (mut ways, mut own): (Vec<Way>, Vec<bool>) = ways.into_iter().unzip();
        // The cases it states of its own after its type's, once: not again inside a corner case's
        // regions. Its generators are listed in its own check alone ([`crate::picked::with_own`]).
        let mut cases = None;
        let stated = c.cases.own.iter().filter(|o| i < own_inputs && o.input == input.name && setup.made.is_empty());
        for o in stated.filter(|o| generator(lib, o.name(name))) {
            let giver = lib.component(o.name(name)).expect("listed");
            let Some(stay) = staying(&giver.outputs[0], &inside) else { continue };
            let mut g = Generated::new(check_structure());
            let mut n = node("p", o.name(name), &giver, None, None, seed);
            n.knobs.extend(stay);
            g.node(n, true);
            cases = Some((ways.len(), o.whys.clone()));
            ways.push((g, "p".into(), giver.outputs[0].name));
            own.push(true);
        }
        feeds.push(Feed { cases, ..feed(i, (ways, own), None) });
    }
    for &(then, now) in &before {
        match feeds.iter().find(|f| f.input == now) {
            Some(of) => feeds.push(feed(then, (of.ways[..1].to_vec(), vec![false]), Some(now))),
            None if c.inputs[then].need == Need::Always => {
                return Err(format!("nothing provides `{}`, the value of `{}` of the run before: that one is fed nothing", c.inputs[then].name, c.inputs[now].name));
            }
            None => {}
        }
    }
    // One a feature left out takes away is of no data: the others are fed as if it were not there.
    let off = |f: &str| left_without(c, modes, f);
    let there: Vec<Vec<usize>> = same.iter().map(|g| g.iter().copied().filter(|&i| c.inputs[i].exists(|f| !off(f))).collect()).collect();
    let together = Together::of(&there, &feeds.iter().map(|f| (f.input, f.ways.iter().collect())).collect::<Vec<_>>());
    if !together.agree(&vec![0; feeds.len()]) {
        let named: Vec<String> = there.iter().filter(|g| g.len() > 1).map(|g| g.iter().map(|&i| format!("`{}`", c.inputs[i].name)).collect::<Vec<_>>().join(", ")).collect();
        return Err(format!("its node type states its inputs {} to be of the same data, but the first generators of their types make them from no source in common", named.join(" and ")));
    }
    Ok(Candidates { sets: vec![(base, feeds, together)], shown, alike })
}

/// A node's iterated edges, as [`iterations`] gives them.
type Pairs = Vec<(usize, usize)>;

/// One input's ways of being fed: input `input` of `c` (port `c`), past `c`'s own one its
/// reference alone has (`lacked`).
struct Feed {
    input: usize,
    /// The member the input stands as ([`crate::Port::standing`]), by its path.
    member: Option<String>,
    c: &'static str,
    /// Whether the checked node lacks it: the reference's nodes alone read it.
    lacked: bool,
    /// The reference's nodes reading it, each with its port; none where the reference lacks it.
    refs: Vec<(String, &'static str)>,
    /// Of one that is another's value of before, one that stands for whichever that other is fed by.
    ways: Vec<Way>,
    /// The input whose value of the run before this one is ([`before`]): fed what feeds that one,
    /// a run behind ([`Kept::Behind`]), in the first run the same as that one,
    /// so that run is scored as any other and no case of a list goes unmet.
    before: Option<usize>,
    /// Per way, whether it is a case of its own ([`Provided`]): a run of its own wherever it
    /// compiles, not only where its variant is new.
    own: Vec<bool>,
    /// The way giving the cases the checked component states of its own, the last, and why each
    /// is there.
    cases: Option<(usize, Vec<&'static str>)>,
    /// Whether it may be left unconnected in every structure alike: an optional input of no
    /// feature (one of a feature is left out where that is, [`left_out`]), which the reference does
    /// without too. A member of a list stands for the list, left out whole.
    spare: bool,
}

/// One structure of a check's candidates: the `k`-th, with the feed of index `without` (among
/// its base's) not connected.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct At {
    k: usize,
    without: Option<usize>,
}

impl At {
    /// The `k`-th, every input fed.
    fn fed(k: usize) -> At {
        At { k, without: None }
    }
}

/// The structures of a check in the order to try, made one at a time when asked (every combination
/// of ways of feeding several inputs is too many to hold): per base structure, each combination of
/// its feeds' ways, the last feed's way changing fastest.
struct Candidates {
    sets: Vec<(Generated, Vec<Feed>, Together)>,
    /// Per output of the checked node shown by structure outputs (its index), those outputs
    /// (theirs and the reference's, directly or through a probe), each with the parts its
    /// type states, by name.
    shown: Vec<(usize, Shown)>,
    /// Each output of the checked node shown directly with an input of its type: (output,
    /// input); what the input is fed is shown too ([`fed_output`]), to count what changed.
    alike: Vec<(&'static str, &'static str)>,
}

impl Candidates {
    fn len(&self) -> usize {
        self.sets.iter().map(|(_, feeds, _)| feeds.iter().map(|f| f.ways.len()).product::<usize>()).sum()
    }

    fn extend(&mut self, other: Candidates) {
        self.sets.extend(other.sets);
        for a in other.alike {
            if !self.alike.contains(&a) {
                self.alike.push(a);
            }
        }
        for (o, names) in other.shown {
            match self.shown.iter_mut().find(|(p, _)| *p == o) {
                Some((_, mine)) => mine.extend(names.into_iter().filter(|n| !mine.contains(n)).collect::<Vec<_>>()),
                None => self.shown.push((o, names)),
            }
        }
    }

    /// `outputs` by the names the structure asked them under: the output of a port standing as one
    /// member, asked as `NAME`, is given as that member's, `NAME.PATH` ([`crate::members`]).
    fn as_asked(&self, mut outputs: Vec<crate::compile::StoredOutput>) -> Vec<crate::compile::StoredOutput> {
        let fed: Vec<String> = self.alike.iter().map(|(_, i)| fed_output(i)).flat_map(|n| [truth_output(&n), n]).collect();
        let asked: Vec<&String> = self.shown.iter().flat_map(|(_, names)| names.iter().map(|(n, _)| n)).chain(&fed).collect();
        for (name, ..) in &mut outputs {
            let of = asked.iter().find(|n| name.strip_prefix(n.as_str()).is_some_and(|path| path.starts_with('.')));
            if let Some(n) = of {
                name.truncate(n.len());
            }
        }
        outputs
    }

    /// Where the `k`-th structure is: its base structure and the way of each of its feeds.
    fn locate(&self, mut k: usize) -> (usize, Vec<usize>) {
        for (s, (_, feeds, _)) in self.sets.iter().enumerate() {
            let n: usize = feeds.iter().map(|f| f.ways.len()).product();
            if k >= n {
                k -= n;
                continue;
            }
            let mut picks = vec![0; feeds.len()];
            for (f, feed) in feeds.iter().enumerate().rev() {
                picks[f] = k % feed.ways.len();
                k /= feed.ways.len();
            }
            return (s, picks);
        }
        panic!("no structure {k}")
    }

    /// The index of the structure made of base `s` with the ways `picks`
    /// ([`Candidates::locate`] undone).
    fn index(&self, s: usize, picks: &[usize]) -> usize {
        let before: usize = self.sets[..s].iter().map(|(_, feeds, _)| feeds.iter().map(|f| f.ways.len()).product::<usize>()).sum();
        before + self.sets[s].1.iter().zip(picks).fold(0, |k, (feed, &w)| k * feed.ways.len() + w)
    }

    /// The name of the input `at` leaves unconnected, if it leaves one.
    fn left(&self, at: At) -> Option<&'static str> {
        at.without.map(|f| self.sets[self.locate(at.k).0].1[f].c)
    }

    /// The structures whose inputs of the same data agree ([`Together::agree`]).
    fn agreeing(&self) -> impl Iterator<Item = usize> {
        (0..self.len()).filter(|&k| {
            let (s, picks) = self.locate(k);
            self.sets[s].2.agree(&picks)
        })
    }

    /// The input structure `k` feeds the cases the checked component states of its own for it, if
    /// one, and why each is there.
    fn stated(&self, k: usize) -> Option<(&'static str, &[&'static str])> {
        let (s, picks) = self.locate(k);
        let mut fed = self.sets[s].1.iter().zip(picks);
        fed.find_map(|(f, w)| f.cases.as_ref().filter(|(at, _)| *at == w).map(|(_, whys)| (f.c, &whys[..])))
    }

    /// The base of structure `k` and the ways its inputs are fed by there, each (input, way).
    fn held(&self, k: usize) -> (usize, Vec<(usize, usize)>) {
        let (s, picks) = self.locate(k);
        (s, self.sets[s].1.iter().zip(picks).map(|(f, w)| (f.input, w)).collect())
    }

    /// The structures of the base of structure `k` differing from it in the way of one
    /// feed alone: each other way of each feed once, the other feeds as in `k`, where it agrees
    /// with those of the same data ([`Together::alone`]); each as (feed, its way, the
    /// structure's index).
    fn each_way(&self, k: usize) -> Vec<(usize, usize, usize)> {
        let (s, picks) = self.locate(k);
        self.sets[s].2.alone(&picks).into_iter().map(|(f, w, other)| (f, w, self.index(s, &other))).collect()
    }

    /// The structures of the base of structure `k` differing from it in the data of one group of
    /// feeds of the same data ([`Together::moves`]): per other data, the structures in the order
    /// to try, the first that compiles being that data's one run.
    fn each_move(&self, k: usize) -> Vec<impl Iterator<Item = usize>> {
        let (s, picks) = self.locate(k);
        let tried = |members: Vec<(usize, Vec<usize>)>| {
            let picks = picks.clone();
            (0..members.iter().map(|(_, ways)| ways.len()).product::<usize>()).map(move |mut j| {
                let mut other = picks.clone();
                for (f, ways) in members.iter().rev() {
                    other[*f] = ways[j % ways.len()];
                    j /= ways.len();
                }
                self.index(s, &other)
            })
        };
        self.sets[s].2.moves(&picks).into_iter().map(tried).collect()
    }

    /// The structure `at`, its outputs showing each output of the checked node listed in `leave`
    /// asking every part but those listed with it (none listed: every part).
    fn structure_leaving(&self, lib: &Library, at: At, leave: &[(usize, Vec<&'static str>)]) -> Generated {
        let mut g = self.structure(lib, at);
        for (o, out) in leave {
            for (name, parts) in self.shown.iter().filter(|(p, _)| p == o).flat_map(|(_, n)| n) {
                g.structure.asked.retain(|(n, _)| n != name);
                g.structure.asked.push((name.clone(), parts.iter().filter(|p| !out.contains(p)).map(|p| p.to_string()).collect()));
            }
        }
        g
    }

    /// [`Candidates::structure_leaving`] as compiled and run for checked node `c` (with `modes`):
    /// its structure's inputs requested what `c` reads of them ([`left_out`]).
    fn fed_leaving(&self, lib: &Library, c: &Component, modes: &[(&'static str, Mode)], at: At, leave: &[(usize, Vec<&'static str>)]) -> Generated {
        let mut fed = self.structure_leaving(lib, at, leave);
        fed.structure = left_out(lib, c, modes, fed.structure);
        fed
    }

    /// [`Candidates::fed_leaving`] leaving nothing, input `hides` of the checked node given none
    /// of its provider's optional functions.
    fn fed_hiding(&self, lib: &Library, c: &Component, modes: &[(&'static str, Mode)], at: At, hides: Option<&str>) -> Generated {
        let mut fed = self.fed_leaving(lib, c, modes, at, &[]);
        fed.structure.unoffered.extend(hides.map(|i| End { node: "c".into(), port: i.into() }));
        fed
    }

    /// The structure `at`.
    fn structure(&self, lib: &Library, at: At) -> Generated {
        self.structure_but(lib, at, &[])
    }

    /// The structure `at`, the inputs `unfed` of the checked node (by index), and the reference's
    /// paired with them, fed nothing.
    fn structure_but(&self, lib: &Library, at: At, unfed: &[usize]) -> Generated {
        let (s, picks) = self.locate(at.k);
        let (base, feeds, _) = &self.sets[s];
        let mut g = base.clone();
        let list = |f: usize| crate::lists::member(feeds[f].c).map(|m| m.0);
        let left = |f: usize| at.without.is_some_and(|w| w == f || list(w).is_some() && list(w) == list(f));
        let connected = |f: &usize| !left(*f);
        for (f, (feed, &w)) in feeds.iter().zip(&picks).enumerate().filter(|(_, (f, _))| f.before.is_none() && !unfed.contains(&f.input)) {
            let then: Vec<&Feed> = (0..feeds.len()).filter(connected).map(|t| &feeds[t]).filter(|t| t.before == Some(feed.input)).collect();
            if left(f) && then.is_empty() {
                continue;
            }
            let (way, id, port) = &feed.ways[w];
            let from = g.splice(lib, way, &way_prefix(feed.input, w), id);
            for t in then {
                let own = (!t.lacked).then_some(("c", t.c));
                for to in own.into_iter().chain(t.refs.iter().map(|(id, r)| (id.as_str(), *r))) {
                    g.edge(lib, EdgeSpec { gates: vec![GateSpec::holding(Kept::Behind)], ..edge((&from, port), to) });
                }
            }
            if left(f) {
                continue;
            }
            if !feed.lacked {
                g.edge(lib, edge((&from, port), ("c", feed.c)));
            }
            if self.alike.iter().any(|&(_, i)| i == feed.c) {
                // Asking no part of its own: the feed holds what the nodes read, as without it
                // (of a feed standing as one member, that member).
                g.output(lib, fed_output(feed.c), End { node: from.clone(), port: port.to_string() });
                g.structure.asked.push((fed_output(feed.c), feed.member.iter().cloned().collect()));
                // The truth of it, where what feeds it gives that.
                let made = lib.made();
                let giver = g.joined().nodes.iter().find(|n| n.id == from).and_then(|n| made.part(&n.component));
                if let Some(truth) = giver.and_then(|p| truth_given(&p.component, port)) {
                    g.output(lib, truth_output(&fed_output(feed.c)), End { node: from.clone(), port: truth.to_string() });
                    g.structure.asked.push((truth_output(&fed_output(feed.c)), feed.member.iter().cloned().collect()));
                }
            }
            for (id, r) in &feed.refs {
                g.edge(lib, edge((&from, port), (id, r)));
            }
        }
        g
    }
}

/// The structures probing the contract of source `name` (node `c`, with `modes`) by reference
/// `reference` (node `r`) reading its outputs, at `place`, in the order to try; outputs are
/// `r`'s. With `whole` the source is placed there, `r` with it (as a probe) or where the
/// compiler puts it; without, only `r` is placed there (so open functions run there). A source
/// declaring a knob `seed` (a generator) is set to `seed`, as where it feeds another's check.
#[allow(clippy::too_many_arguments)]
fn contract_structures(lib: &Library, name: &str, c: &Component, reference: &str, r: &Component, place: &Place, seed: u32, whole: bool, modes: &[(&'static str, Mode)]) -> Vec<Generated> {
    let unit = place.unit.as_ref().map(|(k, _)| k.as_str());
    let at = (unit, Some(place.api));
    let ways = if whole { vec![(at, at), (at, (None, None))] } else { vec![((None, None), at)] };
    ways.into_iter()
        .map(|((ck, ca), (rk, ra))| {
            let mut g = Generated::new(check_structure());
            if let Some((k, d)) = &place.unit {
                g.structure.topology.units.push(UnitSpec::on(k, &[d]));
            }
            let mut n = node("c", name, c, ck, ca, seed);
            n.knobs.extend(knob_modes(c, modes));
            g.node(n, generator(lib, name));
            let mut n = node("r", reference, r, rk, ra, 0);
            n.knobs.extend(followed(c, r, modes));
            g.node(n, generator(lib, reference));
            let given = crate::meta::given_by_all(&lib.made(), c);
            for &o in &given {
                let k = contract_pairing(c, &given, o, &r.inputs).expect("every output paired, as `unpaired` found");
                g.edge(lib, edge(("c", c.outputs[o].name), ("r", r.inputs[k].name)));
            }
            for port in &r.outputs {
                g.output(lib, port.name.into(), End { node: "r".into(), port: port.name.into() });
            }
            g
        })
        .collect()
}

/// Checks component `name` against a reference of its type at every placement its code offers
/// (none: one failed score saying why, [`unplaced`]; a check never gives no score)
/// (the one [`policy`] picks for the cases it keeps there, set to them; a source, against each
/// of [`policies`], every one judging), once that reference's
/// known answers passed (else one score saying why it is untrusted). Besides its inputs
/// sampled as usual, once more per corner case of the reference with values made to exercise
/// it ([`crate::Case::made`]).
pub fn check(lib: &Library, name: &str, sampling: &Sampling) -> Vec<Score> {
    let start = std::time::Instant::now();
    let scores = crate::tally::time("check", Some(crate::tally::key(name)), || check_untallied(lib, name, sampling));
    recycle_after_span();
    if crate::tally::on() {
        tally_line(lib, name, sampling, start.elapsed().as_secs_f64());
    }
    scores
}

/// One piece of a check's work: the modes, placement and policy it is scored at, and over how
/// many frames it is measured how the component settles there, if it is ([`settling`]).
type Judged = (Vec<(&'static str, Mode)>, Place, Policy, Option<u32>);

fn check_untallied(lib: &Library, name: &str, sampling: &Sampling) -> Vec<Score> {
    // Made anew: a test may plant what its function gives between checks.
    let c = lib.component(name).unwrap_or_else(|| panic!("no component `{name}`"));
    // Its many programs find their devices open.
    let _keep = crate::Keep::new();
    let unscored = |reference: &str, e: String| Score { component: name.into(), reference: reference.into(), placement: "-".into(), modes: vec![], departs: vec![], regions: vec![], made: None, cases: vec![], free: vec![], untested: vec![], unfed: vec![], uncompared: vec![], variant: vec![], end: false, extreme: None, outcome: Err(Unscored::failed(e)) };
    if let Some(why) = crate::meta::refusal(lib, name, &c) {
        return vec![unscored("-", why)];
    }
    if let Err(why) = state_reads(lib, &c) {
        return vec![unscored("-", format!("component `{name}`: {why}"))];
    }
    if let Err(why) = never_on(name, &c) {
        return vec![unscored("-", why)];
    }
    if references_of(lib, &c).is_empty() {
        return vec![unscored("-", "no reference of its type".into())];
    }
    // Fed the cases it states of its own too, by generators no other check has.
    let own = crate::picked::with_own(lib, name, &c);
    let lib = own.as_ref().unwrap_or(lib);
    let places = placements(lib, &c);
    if places.is_empty() {
        return vec![unscored("-", format!("component `{name}`: {}", unplaced(lib, &c)))];
    }
    // Its lists have members from here on, and its references' ([`crate::lists::fed`]).
    let c = crate::lists::fed(&c).into_owned();
    let probes = lib.made();
    let mut scores = vec![];
    // Nothing is scored against a reference before its known answers passed in this run: each
    // reference is trusted or not where first met, in order; the scores of what it judges are
    // then made at once (each modes, placement and policy a piece of work), kept in order.
    let mut trusted: Vec<(&'static str, bool)> = vec![];
    let mut work: Vec<Result<Score, Judged>> = vec![];
    // A set a placement's code lacks features of runs there with them left out: once.
    let mut placed: HashSet<(String, Vec<(&'static str, &'static str)>)> = HashSet::new();
    // How it settles is measured once per API: where the API first comes, at the defaults (the
    // first modes) at its first placement.
    let mut settling: HashSet<&'static str> = HashSet::new();
    for modes in mode_sets(&c) {
        for (place, policy) in places.iter().flat_map(|p| policies(lib, &c, Some(p.api)).into_iter().map(move |q| (p.clone(), q))) {
            let modes = lacking_left_out(&c, &modes, place.api);
            let key = (format!("{} {}", place.shown, policy.reference), modes.iter().map(|(k, m)| (*k, m.name)).collect());
            if !placed.insert(key) {
                continue;
            }
            let r = decl(lib, policy.reference).expect("listed");
            let ok = match trusted.iter().find(|(n, _)| *n == policy.reference) {
                Some((_, ok)) => *ok,
                None => {
                    let t = match crate::meta::refusal(lib, policy.reference, &r) {
                        Some(why) => Err(why),
                        None => unpaired(lib, name, &c, policy.reference, &r)
                            .and_then(|()| crate::known::trust_reference(&r).map_err(|e| format!("its reference is untrusted: {e}"))),
                    };
                    if let Err(e) = &t {
                        work.push(Ok(unscored(policy.reference, e.clone())));
                    }
                    trusted.push((policy.reference, t.is_ok()));
                    t.is_ok()
                }
            };
            if ok {
                let settles = c.settles.filter(|_| settling.insert(place.api));
                work.push(Err((modes.clone(), place, policy, settles)));
            }
        }
    }
    let ended = work.len();
    // Then each end of a knob's range, at every placement and policy judged.
    for (place, policy) in places.iter().flat_map(|p| policies(lib, &c, Some(p.api)).into_iter().map(move |q| (p.clone(), q))) {
        if trusted.iter().any(|(n, ok)| *n == policy.reference && *ok) {
            let r = decl(lib, policy.reference).expect("listed");
            for set in ends(&c, &r) {
                work.push(Err((lacking_left_out(&c, &set, place.api), place.clone(), policy.clone(), None)));
            }
        }
    }
    let scored = |(i, w): &(usize, Result<Score, Judged>)| -> Vec<Score> {
        let (modes, place, policy, settles) = match w {
            Ok(s) => return vec![s.clone()],
            Err(w) => w,
        };
        // A setting leaving out a feature is judged as a knob's end is: without it the technique
        // may rightly give its input back, its reference at the same setting judging that.
        let at_end = as_an_end(&c, modes, *i >= ended);
        let r = crate::lists::fed(&decl(lib, policy.reference).expect("listed")).into_owned();
        let mut scores: Vec<Score> = vec![];
        {
            let own: Vec<(&'static str, &'static str)> = c.inputs.iter().enumerate().flat_map(|(i, p)| regions(&c, modes, i).into_iter().map(|r| (p.name, r.name))).collect();
            // The regions of its made values, their numbers the reference's own.
            let numbered = |m: &[Region]| m.iter().map(|m| m.at(|k| default(&r, k))).collect::<Vec<_>>();
            let cases = r.cases.covers.iter().map(|d| d.case).filter(|d| !d.made.is_empty()).map(|d| (Some(d.name), numbered(&d.made_for(&r, &c))));
            for (case, made) in std::iter::once((None, vec![])).chain(cases) {
                let mut regions = own.clone();
                for m in &made {
                    let probed = |p: &&crate::Port| probe_of(&probes, p.typed()).is_some();
                    for p in c.inputs.iter().chain(c.outputs.iter().filter(probed)).filter(|p| p.typed() == (m.ty)()) {
                        if !regions.contains(&(p.name, m.name)) {
                            regions.push((p.name, m.name));
                        }
                    }
                }
                // Those of what an input is made from, at each input made from it.
                // Where every way making them has a node without code at the place, the input is
                // not fed inside them there: said beside the scores without them, no key made.
                let deep = deep(&c, &made);
                let mut unfed = vec![];
                for p in c.inputs.iter().filter(|_| !deep.is_empty()) {
                    let ways = providers(lib, p, &[], &deep, place, 0, sampling.ways, false);
                    let making: Vec<&Way> = ways.iter().map(|(w, _)| w).filter(|w| makes(lib, w, &deep)).collect();
                    if making.iter().any(|w| runs_at(lib, w, place)) {
                        regions.extend(deep.iter().map(|m| (p.name, m.name)));
                    } else if !making.is_empty() {
                        unfed.extend(deep.iter().map(|m| (p.name, m.name)));
                    }
                }
                if !unfed.is_empty() {
                    for s in &mut scores {
                        s.unfed.extend(unfed.iter().copied());
                    }
                    continue;
                }
                let setup = Setup { setting: &policy.setting, rank: policy.rank, ranks: 1, made: &made };
                let settles = settles.filter(|_| case.is_none());
                for (variant, outcome) in check_at(lib, name, &c, policy.reference, &r, place, sampling, modes, &setup, settles) {
                    scores.push(Score {
                        component: name.into(),
                        reference: policy.reference.into(),
                        placement: place.shown.clone(),
                        modes: modes.iter().map(|(k, m)| (*k, m.name)).collect(),
                        departs: departing(&c, modes),
                        regions: regions.clone(),
                        made: case,
                        cases: policy.kept.clone(),
                        free: policy.free.clone(),
                        untested: policy.untested.clone(),
                        unfed: vec![],
                        uncompared: uncompared(lib, &c, &r),
                        variant,
                        end: at_end,
                        extreme: at_value(&c, modes).filter(|_| *i >= ended),
                        outcome,
                    });
                }
            }
        }
        scores
    };
    let work: Vec<_> = work.into_iter().enumerate().collect();
    scores.extend(each_at_once(&work, scored).into_iter().flatten());
    if scores.is_empty() {
        scores.push(unscored("-", format!("component `{name}`: no reference was set to judge it at any of its placements")));
    }
    scores
}

/// The default of knob `k` of `c` (none declared so: not a number).
fn default(c: &Component, k: &str) -> f64 {
    c.knobs.iter().find(|d| d.name == k).map_or(f64::NAN, |d| d.default_value())
}

/// The regions input `i` of `c` accepts only values inside, made with `modes` (other knobs at
/// their defaults), their numbers given by its knobs so set.
pub(crate) fn regions(c: &Component, modes: &[(&'static str, Mode)], i: usize) -> Vec<Region> {
    let set: Vec<(&str, f64)> = modes.iter().map(|(k, m)| (*k, m.value)).collect();
    let default = |k: &str| default(c, k);
    let value = |k: &str| set.iter().find(|(n, _)| *n == k).map_or_else(|| default(k), |(_, v)| *v);
    c.inputs[i].within.iter().filter(|w| w.holds(&set, default)).map(|w| w.region.at(value)).collect()
}

/// The sets of modes `c` is checked at, linear in its knobs' modes and its features: first its
/// defaults ([`defaults`]: every feature a port of `c` exists only with kept), then each other
/// mode a knob declares, that knob alone so set, then each such feature left out alone (its
/// name, mode `without`), and so each feature it reads of an input stating it without declaring
/// it (a view's that says what another node does). One knob or feature more adds its own sets, never a product: no two
/// are varied together.
pub fn mode_sets(c: &Component) -> Vec<Vec<(&'static str, Mode)>> {
    let base = defaults(c);
    let mut sets = vec![base.clone()];
    for (i, (k, at)) in base.iter().enumerate() {
        let modes = c.knobs.iter().find(|d| d.name == *k).map_or(&[][..], |d| d.modes);
        for m in modes.iter().filter(|m| m.name != at.name) {
            let mut set = base.clone();
            set[i].1 = *m;
            sets.push(set);
        }
    }
    let mut features: Vec<&'static str> = c.inputs.iter().chain(&c.outputs).flat_map(crate::Port::features).map(|f| f.name).collect();
    let said = |p: &crate::Port| p.parts.as_ref().map_or(&[][..], |t| t.stated).iter().copied().filter(|s| p.reads.iter().any(|(r, _)| r == s)).collect::<Vec<_>>();
    features.extend(c.inputs.iter().flat_map(said));
    features.sort();
    features.dedup();
    for f in features {
        sets.push(base.iter().copied().chain([(f, WITHOUT)]).collect());
    }
    sets
}

/// Whether `modes` leave out feature `f` of `c` (a mode naming no knob of `c`).
fn left_without(c: &Component, modes: &[(&'static str, Mode)], f: &str) -> bool {
    modes.iter().any(|(k, _)| *k == f) && !c.knobs.iter().any(|d| d.name == f)
}

/// `input` of `c` as `modes` leave it: without the reads only a feature they leave out takes
/// ([`left_without`]), so its providers are not asked for what nothing reads.
fn reads_kept(c: &Component, modes: &[(&'static str, Mode)], input: &crate::Port) -> crate::Port {
    let off = |f: &crate::Feature| left_without(c, modes, f.name);
    let mut kept = input.clone();
    kept.reads.retain(|(_, f)| !f.as_ref().is_some_and(off));
    kept
}

/// The mode of a feature left out.
const WITHOUT: Mode = Mode { value: 0.0, name: "without" };

/// `modes` with every feature `c`'s code for `api` lacks ([`Component::lacks`]) left out beside
/// them (mode `without`), where not already: compiled with it, a node there is refused.
fn lacking_left_out(c: &Component, modes: &[(&'static str, Mode)], api: &str) -> Vec<(&'static str, Mode)> {
    let mut out = modes.to_vec();
    for f in c.lacks(api) {
        if !out.iter().any(|(k, _)| *k == f) {
            out.push((f, WITHOUT));
        }
    }
    out
}

/// Each knob of `c` declaring modes but a corner case's (set as a technique keeps it, not
/// swept) at the mode of its default value, else its first, in their declared order.
fn defaults(c: &Component) -> Vec<(&'static str, Mode)> {
    let case = |k: &crate::KnobDecl| c.cases.covers.iter().any(|d| d.knob == k.name);
    let at = |k: &crate::KnobDecl| *k.modes.iter().find(|m| m.value == k.default_value()).unwrap_or(&k.modes[0]);
    c.knobs.iter().filter(|k| !k.modes.is_empty() && !case(k)).map(|k| (k.name, at(k))).collect()
}

/// Whether a score of `c` at `modes` is judged as one at a knob's end (`end`: it is one): so is
/// one leaving out a feature (a mode naming no knob of `c`), where giving the input back may be
/// what leaving it out means, its reference at the same setting judging it.
fn as_an_end(c: &Component, modes: &[(&'static str, Mode)], end: bool) -> bool {
    end || modes.iter().any(|(k, _)| !c.knobs.iter().any(|d| d.name == *k))
}

/// The knob settings among `modes` (the others are features left out).
fn knob_modes(c: &Component, modes: &[(&'static str, Mode)]) -> Vec<(String, f64)> {
    modes.iter().filter(|(k, _)| c.knobs.iter().any(|d| d.name == *k)).map(|(k, m)| (k.to_string(), m.value)).collect()
}

/// How a node of `c` made at `modes` departs from its defaults: its knobs not at theirs, and the
/// features left out.
fn departing(c: &Component, modes: &[(&'static str, Mode)]) -> Vec<crate::Departs> {
    let (knobs, without): (Vec<_>, Vec<_>) = modes.iter().partition(|(k, _)| c.knobs.iter().any(|d| d.name == *k));
    let values: Vec<(&'static str, f64)> = knobs.iter().map(|(k, m)| (*k, m.value)).collect();
    crate::Departs::of(c, &values, &without.iter().map(|(f, _)| *f).collect::<Vec<_>>())
}

/// The knobs of reference `r` following the technique `c`'s `modes`: each knob of the same name
/// declaring a mode of the same name, set to that mode; each knob of numbers both declare
/// (neither with modes), set to the same value.
fn followed(c: &Component, r: &Component, modes: &[(&'static str, Mode)]) -> Vec<(String, f64)> {
    let mode = |k: &str, m: &str| r.knobs.iter().filter(|d| d.name == k).flat_map(|d| d.modes).find(|o| o.name == m).map(|o| (k.to_string(), o.value));
    let numbers = |k: &str| [c, r].iter().all(|x| x.knobs.iter().any(|d| d.name == k && d.modes.is_empty()));
    modes.iter().filter_map(|(k, m)| if numbers(k) { Some((k.to_string(), m.value)) } else { mode(k, m.name) }).collect()
}

/// The names of the ends of a knob's declared range, as a score's key shows them.
const ENDS: [&str; 2] = ["lowest", "highest"];

/// The value of the knob of numbers `modes` sets of `c` ([`ends`]), if they set one.
fn at_value(c: &Component, modes: &[(&'static str, Mode)]) -> Option<f64> {
    let numbers = |k: &str| c.knobs.iter().any(|d| d.name == k && d.modes.is_empty());
    modes.iter().find(|(k, _)| numbers(k)).map(|(_, m)| m.value)
}

/// The settings of the knobs of numbers `c` declares (without modes, no corner case, none its
/// reference `r` declares with modes): each end of its range that is not its default, one knob
/// at a time, every other knob at its default (a knob with modes at the mode of its default
/// value, else its first) and no feature left out.
fn ends(c: &Component, r: &Component) -> Vec<Vec<(&'static str, Mode)>> {
    let case = |k: &crate::KnobDecl| c.cases.covers.iter().any(|d| d.knob == k.name);
    let base = defaults(c);
    let numbers = |k: &&crate::KnobDecl| k.modes.is_empty() && !case(k) && !r.knobs.iter().any(|d| d.name == k.name && !d.modes.is_empty());
    let mut sets = vec![];
    for k in c.knobs.iter().filter(numbers) {
        let Some((lo, hi)) = k.range else { continue };
        for (value, name) in [lo, hi].into_iter().zip(ENDS).filter(|(v, _)| *v != k.default_value()) {
            sets.push(base.iter().copied().chain([(k.name, Mode { value, name })]).collect());
        }
    }
    sets
}

/// `g` with every feature `c` takes from an input stating it
/// ([`crate::Parts::stated`](field@crate::Parts::stated)) requested at each input node of that
/// input's type, but those among `modes` that are no knob of `c` (left out: not requested).
fn left_out(lib: &Library, c: &Component, modes: &[(&'static str, Mode)], mut g: BuiltStructure) -> BuiltStructure {
    let off: Vec<&str> = modes.iter().filter(|(k, _)| !c.knobs.iter().any(|d| d.name == *k)).map(|(k, _)| *k).collect();
    for spec in &mut g.inputs {
        let Ok(port) = crate::input::stored_type(lib, &spec.ty) else { continue };
        let Some(parts) = &port.parts else { continue };
        for &f in parts.stated.iter().filter(|f| !off.contains(f)) {
            let read = c.inputs.iter().any(|p| p.typed() == port.typed() && p.reads.iter().any(|(r, _)| *r == f));
            if read && !spec.fields.iter().any(|(n, _)| n == f) {
                spec.fields.push((f.to_string(), 1.0));
            }
        }
    }
    g
}

/// Whether rank `k` of `answers` (by rank, of one output of elements of `words` words) answers
/// some element as no rank before it does.
fn new_answer(answers: &[&[u32]], k: usize, words: usize) -> bool {
    let Some(of_k) = answers.get(k) else { return false };
    of_k.chunks(words).enumerate().any(|(i, x)| answers[..k].iter().all(|a| a.chunks(words).nth(i) != Some(x)))
}

/// What the walk over a check's candidates found ([`walk`]).
struct Walked<P> {
    first: Option<(usize, P)>,
    built: usize,
    skipped: usize,
    failure: Option<String>,
}

/// The ways refused together ([`walk`]), each set with its base.
type Lacks = Vec<(usize, Vec<(usize, usize)>)>;

/// The first of the candidates `tried` `build` makes (`Err(Some(errors))`: refused for these;
/// `Err(None)`: a fault, ending the walk), `locate` giving each candidate's base
/// and the (input, way) pairs it holds. A refusal concerns the ways its errors name
/// ([`ways_named`]); every later candidate of the same base holding the ways one error names is
/// refused alike and skipped unbuilt, so the walk costs about the sum of the inputs' ways, not
/// their product; an error naming none concerns them all, every later one of its base skipped
/// (a device that cannot be opened is tried once per base, not once per candidate). What is
/// refused is kept in `lacks`, for a later walk over the same candidates. Where
/// nothing was made, every refusal traced and none a fault: the failure, naming what was not
/// given and the ways' inputs ([`without_ways`]).
fn walk<P>(
    tried: impl Iterator<Item = usize>, lacks: &mut Lacks, locate: impl Fn(usize) -> (usize, Vec<(usize, usize)>), mut build: impl FnMut(usize) -> Result<P, Option<Vec<crate::Invalid>>>,
) -> Walked<P> {
    let (mut traced, mut faulted) = (true, false);
    let (mut skipped, mut built) = (0usize, 0usize);
    let mut said: Vec<String> = vec![];
    for k in tried {
        let (s, held) = locate(k);
        if lacks.iter().any(|(t, set)| *t == s && set.iter().all(|w| held.contains(w))) {
            skipped += 1;
            continue;
        }
        built += 1;
        let errors = match build(k) {
            Ok(p) => return Walked { first: Some((k, p)), built, skipped, failure: None },
            Err(None) => {
                faulted = true;
                break;
            }
            Err(Some(errors)) => errors,
        };
        for one in errors.iter().map(|e| without_ways(&e.to_string())) {
            if !said.contains(&one) {
                said.push(one);
            }
        }
        let sets: Vec<Vec<(usize, usize)>> = errors.iter().map(|e| ways_named(e, &held)).collect();
        if sets.is_empty() || sets.iter().any(Vec::is_empty) {
            // Naming no way, it holds for every candidate of the base: each is skipped.
            traced = false;
            lacks.push((s, vec![]));
        } else {
            lacks.extend(sets.into_iter().map(|set| (s, set)));
        }
    }
    let failure = (traced && !faulted && built > 0).then(|| {
        format!("no way of feeding its inputs meets to give what is read (each refusal of the ways named): {}", said.join("; "))
    });
    Walked { first: None, built, skipped, failure }
}

/// What the ids of the nodes of input `input`'s way `way` begin with, spliced into a structure;
/// a node spliced into a way keeps its way's first.
fn way_prefix(input: usize, way: usize) -> String {
    format!("i{input}w{way}_")
}

/// Those of the (input, way) pairs `held` whose nodes error `e` names, where it stands or in
/// what it says: a name beginning as theirs do ([`way_prefix`]).
fn ways_named(e: &crate::Invalid, held: &[(usize, usize)]) -> Vec<(usize, usize)> {
    let names = |text: &str, prefix: &str| text.match_indices(prefix).any(|(at, _)| at == 0 || text[..at].ends_with(['`', ' ']));
    held.iter().copied().filter(|&(input, way)| [&e.at, &e.reason].iter().any(|t| names(t, &way_prefix(input, way)))).collect()
}

/// An error's text with its ways' numbers left out (`i0w3_p` as `i0w*_p`): one per input.
fn without_ways(e: &str) -> String {
    let mut out = String::new();
    let mut rest = e;
    while let Some(at) = rest.find('w') {
        let (head, tail) = rest.split_at(at);
        out.push_str(head);
        let n = tail[1..].bytes().take_while(u8::is_ascii_digit).count();
        let input = head.rsplit(|c: char| !c.is_ascii_alphanumeric()).next().unwrap_or("");
        if n > 0 && tail.as_bytes().get(1 + n) == Some(&b'_') && input.starts_with('i') && input[1..].bytes().all(|c| c.is_ascii_digit()) && input.len() > 1 {
            out.push_str("w*");
            rest = &tail[1 + n..];
        } else {
            out.push('w');
            rest = &tail[1..];
        }
    }
    out.push_str(rest);
    out
}

/// Why one way of a check was refused, by the kinds its errors carry ([`crate::Invalid`]): for a
/// fault where any error is neither unreachable nor unfit; else for what cannot be reached here
/// where any is unreachable; else as not fitting.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Refused {
    Fault,
    Unreachable,
    Unfit,
}

impl Refused {
    fn of(errors: &[crate::Invalid]) -> Refused {
        if errors.is_empty() || errors.iter().any(|e| !e.unreachable && !e.unfit) {
            Refused::Fault
        } else if errors.iter().any(|e| e.unreachable) {
            Refused::Unreachable
        } else {
            Refused::Unfit
        }
    }
}

/// The choices a node's code tested, answered ([`Program::choices_of`]).
type Choices = Vec<(crate::Choice, bool)>;

/// Per output of the checked node (its index), the parts left out of what the structure outputs
/// showing it ask, by name.
type Leave = Vec<(usize, Vec<&'static str>)>;

/// The structure outputs showing one output of the checked node, each with the parts its type
/// states, by name.
type Shown = Vec<(String, Vec<&'static str>)>;

/// The candidates of a check for a seed, set up so, and how many place the node whole.
type Making<'a> = dyn Fn(u32, &Setup) -> Result<(Candidates, usize), Unscored> + 'a;

/// One way of running a check: its structure among the candidates of a seed, every part asked,
/// and the variant of the checked node's code it makes ([`Program::choices_of`]); for the
/// first seed, its program.
struct Run {
    at: At,
    choices: Choices,
    program: Option<Program>,
    /// The same structure with a part withheld, each run beside it and held to what remains
    /// ([`Ideal::withheld`]); for the first seed, its program.
    withheld: Vec<(Leave, Option<Program>)>,
    /// The input of the checked node given none of its provider's optional functions, the
    /// same value with them hidden ([`crate::structure::BuiltStructure::unoffered`]), and the way
    /// (by its index among those run) it is that way's value of: a run counted into that way's
    /// variant, never a key of its own.
    hides: Option<(&'static str, usize)>,
}

/// The failure, or what cannot be reached here, that `refusals` (each one way's errors) say where no
/// way may run: any refusal for a fault is a failure, said by every such refusal (each once);
/// with none, not reachable here where one at least was refused as unreachable, said by
/// those; else (every way unfit, or none) a failure said by every refusal.
fn refused(refusals: &[Vec<crate::Invalid>]) -> Unscored {
    let any = |r: Refused| refusals.iter().any(|e| Refused::of(e) == r);
    let fault = any(Refused::Fault);
    let unreachable = !fault && any(Refused::Unreachable);
    let saying = |r: Refused| if unreachable { r == Refused::Unreachable } else { !fault || r == Refused::Fault };
    let mut said: Vec<String> = vec![];
    for errors in refusals.iter().filter(|e| saying(Refused::of(e))) {
        let why = errors.iter().map(ToString::to_string).collect::<Vec<_>>().join("; ");
        if !said.contains(&why) {
            said.push(why);
        }
    }
    let why = if said.is_empty() { "no structure to try".to_string() } else { said.join(" | ") };
    Unscored { why, unreachable }
}

/// The ways a check runs, chosen for the first seed among `candidates`, in this order: the
/// first structure that compiles, its inputs of the same data agreeing ([`Together`]); each other
/// way of feeding each input once, the other inputs fed as in it, where it agrees with those of the
/// same data (a sum of the inputs' ways, never a product), and those inputs moved together to each
/// other data they all have a way from, once: a case of its own ([`Provided`]) run
/// wherever it compiles, the first way placed otherwise only where it gives a variant of the
/// checked node's code no other gives (the choices its code tested, answered:
/// [`Program::choices_of`]); each optional input of no feature once not connected, the others fed
/// as in the first, a case of its own; and with each of those, each part its code tests on an output shown
/// withheld alone, the structure outputs showing it asking every other part as ever. A
/// refusal for a fault in any structure compiled, such as in code one provider chooses, is a
/// failure whichever compiled; where none compiled, the refusals say why ([`refused`]). A fault
/// arising only from a mix of two inputs' generators is found by adding the case to a type's
/// reference generator, or, where one component alone needs it, to its own
/// ([`crate::Cases::own`]): fed after its input's other ways, once.
fn ways(lib: &Library, c: &Component, modes: &[(&'static str, Mode)], candidates: &Candidates, options: Options) -> Result<Vec<Run>, Unscored> {
    let mut refusals: Vec<Vec<crate::Invalid>> = vec![];
    let mut tried = std::collections::BTreeSet::new();
    // The structures compiled, for `MR_CHECK_WAYS`.
    let compiled = std::cell::Cell::new(0usize);
    // A structure compiled, or its errors, kept too; none of one tried before.
    let mut compile = |at: At, leave: &[(usize, Vec<&'static str>)]| -> Result<Program, Vec<crate::Invalid>> {
        if !tried.insert((at, leave.to_vec())) {
            return Err(vec![]);
        }
        compiled.set(compiled.get() + 1);
        Program::compile_fed(&candidates.fed_leaving(lib, c, modes, at, leave), lib, options).inspect_err(|e| refusals.push(e.clone()))
    };
    let mut kept: Vec<Run> = vec![];
    // A way is kept where its variant is new.
    let keep = |kept: &mut Vec<Run>, k: usize, p: Program| {
        let choices = p.choices_of("c");
        if !kept.iter().any(|w| w.choices == choices) {
            kept.push(Run { at: At::fed(k), choices, program: Some(p), withheld: vec![], hides: None });
        }
    };
    // The first candidate compiling, sought until one is found or a refusal is a fault: a fault
    // refuses the check whatever else compiles (below), and where it is in the node's own code
    // every candidate meets it, so the search would walk the whole product of the inputs' ways.
    // A refusal concerns the ways of the inputs its errors name (the nodes of a way are named
    // `iINPUTwWAY_...`); every candidate holding the ways one error names is refused alike and
    // is skipped unbuilt, so the walk costs about the sum of the inputs' ways, not their product.
    // An error naming no way concerns them all: every later candidate of its base is skipped.
    let mut lacks = vec![];
    let walked = walk(
        candidates.agreeing().filter(|&k| candidates.stated(k).is_none()),
        &mut lacks,
        |k| candidates.held(k),
        |k| compile(At::fed(k), &[]).map_err(|e| (Refused::of(&e) != Refused::Fault).then_some(e)),
    );
    let (built, skipped) = (walked.built, walked.skipped);
    if std::env::var_os("MR_CHECK_WAYS").is_some() && walked.first.is_none() {
        eprintln!("check ways: built {built}, skipped {skipped}, found false, compiled {}, run 0", compiled.get());
    }
    if let Some(why) = walked.failure {
        return Err(Unscored::failed(why));
    }
    let first = walked.first;
    let Some((k0, p0)) = first else {
        return Err(refused(&refusals));
    };
    let (s, _) = candidates.locate(k0);
    let feeds = &candidates.sets[s].1;
    keep(&mut kept, k0, p0);
    // Each input fed each other way once, the other inputs as in the first (inputs add up, never
    // multiply): a case of its own (another generator of its type) is a run
    // of its own, counted into its variant's score; the first way placed otherwise is kept where
    // its variant is new.
    for (f, w, j) in candidates.each_way(k0) {
        let built = compile(At::fed(j), &[]);
        // Cases the component states itself are met, or the check says why not.
        if let (Err(e), Some((input, _))) = (&built, candidates.stated(j)) {
            let Unscored { why, unreachable } = refused(std::slice::from_ref(e));
            return Err(Unscored { why: format!("the cases it states of its own for `{input}` cannot be fed here: {why}"), unreachable });
        }
        if let Ok(p) = built {
            if feeds[f].own[w] {
                let choices = p.choices_of("c");
                kept.push(Run { at: At::fed(j), choices, program: Some(p), withheld: vec![], hides: None });
            } else {
                keep(&mut kept, j, p);
            }
        }
    }
    // The inputs of the same data moved together to each other data, once: a case of its own.
    for tried in candidates.each_move(k0) {
        let moved = walk(tried, &mut lacks, |k| candidates.held(k), |k| compile(At::fed(k), &[]).map_err(|e| (Refused::of(&e) != Refused::Fault).then_some(e)));
        if let Some((k, p)) = moved.first {
            kept.push(Run { at: At::fed(k), choices: p.choices_of("c"), program: Some(p), withheld: vec![], hides: None });
        }
    }
    // Each input that may be left unconnected ([`Feed::spare`]) left so once, the others fed as in
    // the first: a case of its own.
    for f in (0..feeds.len()).filter(|&f| feeds[f].spare) {
        let at = At { k: k0, without: Some(f) };
        if let Ok(p) = compile(at, &[]) {
            kept.push(Run { at, choices: p.choices_of("c"), program: Some(p), withheld: vec![], hides: None });
        }
    }
    // Each input whose code chooses by optional functions of its type, one at a time, fed a
    // way's value with them hidden (as from a provider offering none): of the first way kept
    // where that compiles and gives the node's code a variant no way run gives, counted into
    // that way's variant. So what the node does without them is checked though every provider
    // offers them (as on a device where one generator alone feeds it), and never twice.
    for f in feeds.iter().filter(|f| c.inputs.get(f.input).is_some_and(|i| !i.uses.is_empty())) {
        let ways = kept.len();
        for w in 0..ways {
            compiled.set(compiled.get() + 1);
            let Ok(p) = Program::compile_fed(&candidates.fed_hiding(lib, c, modes, kept[w].at, Some(f.c)), lib, options) else { continue };
            let choices = p.choices_of("c");
            if !kept.iter().any(|r| r.choices == choices) {
                kept.push(Run { at: kept[w].at, choices, program: Some(p), withheld: vec![], hides: Some((f.c, w)) });
                break;
            }
        }
    }
    // The parts its code tests on each output shown, each withheld alone from every way kept:
    // with the parts of that output asking it (asking one asks what it needs, so withheld alone
    // it would be asked again), the rest asked. What remains is held to the way's own
    // ([`run_way`]), so the ways run grow with the parts, not with the subsets of them.
    let mut tested: Vec<(usize, Vec<String>)> = vec![];
    for (choice, _) in kept.iter().flat_map(|w| &w.choices) {
        if let crate::Choice::OutputHolds(o, part) = choice
            && candidates.shown.iter().any(|(p, _)| p == o)
            // The member an output stands as is its value, not a part to withhold.
            && c.outputs.get(*o).is_some_and(|p| p.standing().is_none())
        {
            match tested.iter_mut().find(|(p, _)| p == o) {
                Some((_, parts)) if !parts.contains(part) => parts.push(part.clone()),
                Some(_) => {}
                None => tested.push((*o, vec![part.clone()])),
            }
        }
    }
    let mut leaves: Vec<Leave> = vec![];
    for (o, parts) in &tested {
        // Its parts by the names the structure outputs showing it state.
        let named: Vec<&'static str> = candidates.shown.iter().filter(|(p, _)| p == o).flat_map(|(_, n)| n.iter().flat_map(|(_, q)| q)).copied().filter(|q| parts.iter().any(|p| p == q)).collect();
        let mut names: Vec<&'static str> = vec![];
        for q in named {
            if !names.contains(&q) {
                names.push(q);
            }
        }
        let of = c.outputs.get(*o).and_then(|p| p.parts.as_ref());
        for q in &names {
            let asks = |p: &&'static str| of.map_or(p == q, |t| t.closed(t.bits([*p])) & t.bits([*q]) != 0);
            leaves.push(vec![(*o, names.iter().copied().filter(asks).collect())]);
        }
    }
    for w in kept.iter_mut().filter(|w| w.hides.is_none()) {
        for leave in &leaves {
            if let Ok(p) = compile(w.at, leave) {
                w.withheld.push((leave.clone(), Some(p)));
            }
        }
    }
    // What the check costs: the candidates walked to the first that compiles, every structure
    // compiled, and the structures run per seed (each way kept and each with a part withheld).
    if std::env::var_os("MR_CHECK_WAYS").is_some() {
        let runs: usize = kept.iter().map(|w| 1 + w.withheld.len()).sum();
        eprintln!("check ways: built {built}, skipped {skipped}, found true, compiled {}, run {runs}", compiled.get());
    }
    if refusals.iter().any(|e| Refused::of(e) == Refused::Fault) {
        return Err(refused(&refusals));
    }
    Ok(kept)
}

/// The variant of `c`'s code `choices` say, in words, for its scores' keys. Of what its ports'
/// types declare (an optional function of an input's type, a part of an input's or an output's
/// type), each choice its code tests answered no here: what the type declares and not what
/// the other ways run give, so a provider added, changed or removed renames no key and adds
/// none (one offering what none did adds the variant with it). A part an output's type gives
/// itself ([`crate::Follows`]) is no choice of the code, so a type giving one more renames no
/// key either. Of the rest (a knob reaching it,
/// a feature it is made with), each answered no here and yes in another variant run (`all`), so
/// a choice answered alike in every variant changes no key.
fn variant(c: &Component, choices: &[(crate::Choice, bool)], all: &[&Choices]) -> Vec<String> {
    use crate::Choice::{InputHolds, Offered, OutputHolds, Recompiled, With};
    let input = |i: usize| c.inputs.get(i).map_or("?", |p| p.name);
    let states = |p: Option<&crate::Port>, part: &str| {
        let of = |t: &crate::Parts| t.parts.iter().any(|q| part == q.name || part.strip_prefix(q.name).is_some_and(|r| r.starts_with('.')));
        p.and_then(|p| p.parts.as_ref()).is_some_and(of)
    };
    let follows = |o: usize, part: &str| {
        let of = |p: &crate::Port| p.parts.as_ref().is_some_and(|t| p.given_bits(t.bits([part])) != 0);
        c.outputs.get(o).is_some_and(of)
    };
    let declared = |choice: &crate::Choice| match choice {
        Offered(i, name) => c.inputs.get(*i).is_some_and(|p| p.type_fns.iter().any(|f| f.name == name)),
        InputHolds(i, part) => states(c.inputs.get(*i), part),
        OutputHolds(o, part) => states(c.outputs.get(*o), part) && !follows(*o, part),
        Recompiled(_) | With(_) => false,
    };
    choices
        .iter()
        .filter(|(choice, yes)| !yes && (declared(choice) || all.iter().any(|w| w.contains(&(choice.clone(), true)))))
        .map(|(choice, _)| match choice {
            Offered(i, name) => format!("{} offers no {name}", input(*i)),
            InputHolds(i, part) => Lacking::NotHeld.said(input(*i), part),
            OutputHolds(o, part) => Lacking::NotGiven.said(c.outputs.get(*o).map_or("?", |p| p.name), part),
            Recompiled(knob) => format!("no knob {knob} reaches it"),
            With(feature) => format!("without {feature}"),
        })
        .collect()
}

/// The check of `c` at `place` in `modes`: per variant of its code its ways of being fed and
/// read give ([`ways`]), the variant in words ([`variant`]) and its score over every seed and
/// frame and every way of that variant ([`joined`]); or one score saying why none ran. With
/// `settles`, how `c` settles over that many frames is measured too, fed as in its first way, and
/// said with that way's score.
#[allow(clippy::too_many_arguments)]
fn check_at(lib: &Library, name: &str, c: &Component, reference: &str, r: &Component, place: &Place, sampling: &Sampling, modes: &[(&'static str, Mode)], setup: &Setup, settles: Option<u32>) -> Vec<(Vec<String>, Result<Ideal, Unscored>)> {
    let options = Options { fuse: false, ..Options::default() };
    let compared = |o: &crate::Port| probes_contract(c, r) || pairing(o, &r.outputs).is_some();
    let open = c.outputs.iter().any(|o| o.stored_form().is_none() && compared(o));
    let candidates = |seed: u32, setup: &Setup| -> Result<(Candidates, usize), Unscored> {
        let mut candidates = structures(lib, name, c, reference, r, place, seed, sampling.ways, true, modes, setup).map_err(Unscored::failed)?;
        let whole = candidates.len();
        if open {
            candidates.extend(structures(lib, name, c, reference, r, place, seed, sampling.ways, false, modes, setup).map_err(Unscored::failed)?);
        }
        Ok((candidates, whole))
    };
    let Some(&first_seed) = sampling.seeds.first() else { return vec![] };
    let ranks = setup.rank.map_or(1, |r| (r.most + 1).min(2));
    let chosen = candidates(first_seed, &Setup { ranks, ..*setup }).and_then(|(cs, _)| ways(lib, c, modes, &cs, options));
    match chosen {
        Err(e) => vec![(vec![], Err(e))],
        Ok(ways) => {
            let contract = probes_contract(c, r);
            // A way hiding an input's optional functions counts into the variant of its way.
            let all: Vec<&Choices> = ways.iter().filter(|v| v.hides.is_none()).map(|v| &v.choices).collect();
            let words: Vec<Vec<String>> = ways.iter().map(|w| variant(c, w.hides.map_or(&w.choices, |(_, of)| &ways[of].choices), &all)).collect();
            // Each way run at once: a check's ways are as many as its placements' choices, the
            // longest check of a whole run otherwise its serial tail.
            let at = ways.first().map(|w| w.at);
            let ways: Vec<std::sync::Mutex<Option<Run>>> = ways.into_iter().map(|w| std::sync::Mutex::new(Some(w))).collect();
            let run = |w: &std::sync::Mutex<Option<Run>>| {
                let w = w.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take().expect("each way run once");
                run_way(c, contract, w, sampling, setup, options, lib, modes, &candidates)
            };
            let mut scored = joined(words.into_iter().zip(each_at_once(&ways, run)).collect());
            // The first way's variant is the first score.
            if let (Some(frames), Some(at), Some((_, first))) = (settles, at, scored.first_mut())
                && let Ok(ideal) = first
            {
                let run = settling::Settling { lib, c, r, modes, at, seed: first_seed, frames, options };
                match run.measured(setup, &candidates) {
                    Ok(settled) => ideal.outputs.iter_mut().for_each(|o| o.settled = settled.iter().find(|s| s.output == o.output).cloned()),
                    Err(why) => *first = Err(why),
                }
            }
            scored
        }
    }
}

/// The ways of a check as its scores, one per variant: a check is its name, and the ways it is
/// fed (its inputs' reference generators, each other generator in turn) are its
/// sequence of inputs, never another check, so the ways of one variant are counted into one score
/// ([`Ideal::absorb`]); a way failing fails it, and one not reachable here leaves it not checked.
fn joined(scored: Vec<(Vec<String>, Result<Ideal, Unscored>)>) -> Vec<(Vec<String>, Result<Ideal, Unscored>)> {
    let mut out: Vec<(Vec<String>, Result<Ideal, Unscored>)> = vec![];
    for (words, outcome) in scored {
        let Some((_, was)) = out.iter_mut().find(|(w, _)| *w == words) else {
            out.push((words, outcome));
            continue;
        };
        *was = match (std::mem::replace(was, Ok(Ideal::default())), outcome) {
            (Ok(mut a), Ok(b)) => {
                a.absorb(b);
                Ok(a)
            }
            (Err(a), Err(b)) => Err(if a.unreachable { b } else { a }),
            (Err(e), Ok(_)) | (Ok(_), Err(e)) => Err(e),
        };
    }
    out
}

/// Run `way` of a check of `c` (chosen for the first seed, its program made for it) run for
/// every seed and frame, the structures of each seed by `candidates`.
#[allow(clippy::too_many_arguments)]
fn run_way(c: &Component, contract: bool, mut way: Run, sampling: &Sampling, setup: &Setup, options: Options, lib: &Library, modes: &[(&'static str, Mode)], candidates: &Making) -> Result<Ideal, Unscored> {
    let mut kept = Ideal::default();
    // As many ranks as were needed so far: the last gives no answer that is new.
    let mut ranks = setup.rank.map_or(1, |r| (r.most + 1).min(2));
    let mut seeds = sampling.seeds.iter();
    let mut next = seeds.next();
    'seeds: while let Some(&seed) = next {
        let setup = &Setup { ranks, ..*setup };
        // Kept once the ranks run were enough for every frame.
        let mut ideal = kept.clone();
        let (candidates, whole) = candidates(seed, setup)?;
        if way.at.k >= candidates.len() {
            return Err(refused(&[]));
        }
        let fed = candidates.fed_hiding(lib, c, modes, way.at, way.hides.map(|(i, _)| i));
        let g = &fed.joined();
        let compiled = |fed: &Generated| Program::compile_fed(fed, lib, options).map_err(|e| refused(&[e]));
        let mut p = match way.program.take() {
            Some(p) => p,
            None => compiled(&fed)?,
        };
        // The same structure with a part withheld, each beside it.
        let mut held = vec![];
        for (leave, program) in &mut way.withheld {
            let q = match program.take() {
                Some(q) => q,
                None => compiled(&candidates.fed_leaving(lib, c, modes, way.at, leave))?,
            };
            held.push((withholding(c, leave), q));
        }
        // The reference's answers past its first are each new against those before it in every
        // word it gives, so which they are changes with the parts asked: not held to the rule.
        let alternative = |out: &str| out.rsplit_once("~reference~").is_some_and(|(_, k)| k.parse::<usize>().is_ok());
        // The case of its own a frame feeds, said with what is found there.
        let stated = candidates.stated(way.at.k);
        let case = |frame: usize| {
            stated.map_or(String::new(), |(input, whys)| format!(" (its own case of `{input}`: {})", whys[crate::picked::which(seed, frame as u32, whys.len())]))
        };
        // Providers' ids start with their input's prefix, `i`.
        ideal.fed = vec![
            g.nodes
                .iter()
                .filter(|n| n.id.starts_with('i'))
                .map(|n| match &n.api {
                    Some(api) => format!("{} ({api})", n.component),
                    None => n.component.clone(),
                })
                .chain(way.hides.map(|(i, _)| format!("{i}: offering none")))
                .chain(candidates.left(way.at).map(|i| format!("{i}: not connected")))
                .collect(),
        ];
        ideal.open_only = way.at.k >= whole;
        ideal.devices = p.device_names();
        for frame in 0..sampling.frames {
            let outputs = p
                .next_stored()
                .map_err(|f| Unscored::failed(format!("seed {seed}, frame {frame}{}: a run failed: {f}", case(frame))))?;
            let outputs = candidates.as_asked(outputs);
            // The reference's answers of output `out`, by rank.
            let answers = |out: &str| -> Vec<&[u32]> {
                let of = |k| outputs.iter().find(|(n, ..)| *n == ref_output(out, k)).map(|(_, w, _)| &w[..]);
                (0..ranks).map_while(of).collect()
            };
            // The ranks before the first giving no answer that is new.
            let mut allowed = ranks;
            if let Some(rank) = setup.rank {
                let news = |k: usize| outputs.iter().any(|(out, _, stored)| new_answer(&answers(out), k, stored.words.max(1)));
                match (1..ranks).find(|&k| !news(k)) {
                    Some(k) => allowed = k,
                    None if ranks > rank.most => {
                        return Err(Unscored::failed(format!("its reference gives answers that are new at every rank up to {} of its knob `{}`, the most it declares", rank.most, rank.knob)));
                    }
                    None => {
                        ranks = (2 * ranks).min(rank.most + 1);
                        continue 'seeds;
                    }
                }
            }
            for (out, words, stored) in &outputs {
                // A contract is kept where an element is zero words.
                let zeros;
                let all: Vec<&[u32]> = if contract {
                    zeros = vec![0; words.len()];
                    vec![&zeros]
                } else {
                    answers(out).into_iter().take(allowed).collect()
                };
                let Some(&theirs) = all.first() else { continue };
                let at = match ideal.outputs.iter().position(|c| c.output == *out) {
                    Some(k) => k,
                    None => {
                        ideal.outputs.push(Compared::new(out, stored));
                        ideal.outputs.len() - 1
                    }
                };
                let c = &mut ideal.outputs[at];
                let (equal, total) = (c.equal, c.total);
                let first = c.add_any(words, &all);
                if let Some(i) = first
                    && ideal.first_difference.is_none()
                {
                    let size = stored.words.max(1);
                    let element = |w: &[u32]| w.chunks(size).nth(i).map_or("none".into(), |e| format!("{e:?}"));
                    ideal.first_difference = Some(format!("{out}, seed {seed}, frame {frame}{}, element {i}: {} vs {}", case(frame), element(words), element(theirs)));
                }
                ideal.equal += c.equal - equal;
                ideal.total += c.total - total;
                if let Some((_, truth, _)) = outputs.iter().find(|(n, ..)| *n == truth_output(out)) {
                    c.add_truth(words, truth);
                }
            }
            for (said, q) in &mut held {
                let theirs = q.next_stored().map_err(|f| Unscored::failed(format!("seed {seed}, frame {frame}{}, where {said}: a run failed: {f}", case(frame))))?;
                for (out, words, stored) in candidates.as_asked(theirs).iter().filter(|(n, ..)| !alternative(n)) {
                    let Some((_, full, whole)) = outputs.iter().find(|(n, ..)| n == out) else { continue };
                    let head = format!("{out} differs where {said}");
                    if let Some(why) = remains(words, stored, full, whole)
                        && !ideal.withheld.iter().any(|w| w.starts_with(&format!("{head}:")))
                    {
                        ideal.withheld.push(format!("{head}: seed {seed}, frame {frame}{}, {why}", case(frame)));
                    }
                }
            }
            let words = |name: &str| outputs.iter().find(|(n, ..)| n == name).map(|(_, w, _)| &w[..]);
            for &(out, input) in &candidates.alike {
                let (Some(ours), Some(fed)) = (words(out), words(&fed_output(input))) else { continue };
                let aims = c.outputs.iter().any(|o| o.name == out && o.towards == Some(input));
                if let Some(c) = ideal.outputs.iter_mut().find(|c| c.output == out) {
                    c.add_changed(input, ours, fed);
                    if let Some(truth) = words(&truth_output(&fed_output(input))).filter(|_| aims) {
                        c.add_towards(input, ours, fed, truth);
                    }
                }
            }
        }
        kept = ideal;
        next = seeds.next();
    }
    Ok(kept)
}

/// What `leave` withholds of `c`'s outputs, in words (`OUTPUT gives no PART, PART`).
fn withholding(c: &Component, leave: &Leave) -> String {
    let output = |o: usize| c.outputs.get(o).map_or("?", |p| p.name);
    leave.iter().map(|(o, parts)| Lacking::NotGiven.said(output(*o), &parts.join(", "))).collect::<Vec<_>>().join("; ")
}

/// Why `ours` (an output's words, stored as `held`, of a structure withholding a part) is not what
/// remains of `full` (the same output stored as `whole`, of the structure asking every part): its
/// first element differing in a word they both hold, by the fields its form names (each at the
/// word the full form holds it), or whole where the forms are one; none where it is.
fn remains(ours: &[u32], held: &Stored, full: &[u32], whole: &Stored) -> Option<String> {
    let (n, m) = (held.words.max(1), whole.words.max(1));
    let at: Vec<(usize, usize)> = if !held.fields.is_empty() && !whole.fields.is_empty() {
        let found: Option<Vec<_>> = held.fields.iter().map(|f| whole.fields.iter().find(|g| g.name == f.name).map(|g| (f.word, g.word))).collect();
        let Some(found) = found else { return Some("its form without the part names a field the full one lacks".into()) };
        found
    } else if n == m {
        (0..n).map(|w| (w, w)).collect()
    } else {
        return Some(format!("its form without the part ({n} words) names no fields to find in the full one ({m} words)"));
    };
    if ours.len() / n != full.len() / m {
        return Some(format!("{} elements against {}", ours.len() / n, full.len() / m));
    }
    let i = ours.chunks(n).zip(full.chunks(m)).position(|(a, b)| at.iter().any(|&(i, j)| a.get(i) != b.get(j)))?;
    let (a, b) = (&ours[i * n..(i + 1) * n], &full[i * m..(i + 1) * m]);
    Some(format!("element {i}: {a:?} vs {b:?} of the full case"))
}

/// The structure of the checks of component `name` as its first check makes it (its first modes,
/// placement and policy, the first seed, the node whole, the node `c`), compiled unfused, with
/// the generators feeding its input nodes: the program holds the plan its node is built from. An
/// error says why the component has no such structure (the reasons a check leaves it unscored for).
pub fn check_program(lib: &Library, name: &str) -> Result<crate::Program, String> {
    Ok(first_way(lib, name, false)?.0)
}

/// The plan of the same structure as [`check_program`] makes, compiled fused as a run makes it:
/// the plan its fused functions are built from (an open function of a node inside the build of
/// its caller, whichever node that is). The builds the compile starts are waited for (a build
/// that fails is not this function's failure: the sources of the plan are type checked by
/// [`crate::Backend::type_checked`]), so none runs on after.
pub fn fused_check_plan(lib: &Library, name: &str) -> Result<crate::backend::Plan, String> {
    let (_, fed) = first_way(lib, name, true)?;
    let fed = fed.expect("made for a fused program");
    let mut program = Program::compile_fed(&fed, lib, Options::default()).map_err(|e| e.iter().map(ToString::to_string).collect::<Vec<_>>().join("; "))?;
    let plan = program.fused_plan();
    program.finish_builds();
    Ok(plan)
}

/// The first way of the check of `name` ([`check_program`]) compiled unfused, and where `fed`
/// the structure it was made from.
fn first_way(lib: &Library, name: &str, fed: bool) -> Result<(crate::Program, Option<Generated>), String> {
    let c = lib.component(name).ok_or_else(|| format!("no component `{name}`"))?;
    if let Some(why) = crate::meta::refusal(lib, name, &c) {
        return Err(why);
    }
    let place = placements(lib, &c).into_iter().next().ok_or_else(|| unplaced(lib, &c))?;
    let policy = policies(lib, &c, Some(place.api)).into_iter().next().ok_or("no reference of its type")?;
    let r = crate::lists::fed(&decl(lib, policy.reference).ok_or("its reference is not listed")?).into_owned();
    let c = crate::lists::fed(&c).into_owned();
    let modes = mode_sets(&c).into_iter().next().unwrap_or_default();
    let setup = Setup { setting: &policy.setting, rank: policy.rank, ranks: 1, made: &[] };
    let candidates = structures(lib, name, &c, policy.reference, &r, &place, 0, Sampling::WAYS, true, &modes, &setup)?;
    let _keep = crate::Keep::new();
    let options = Options { fuse: false, ..Options::default() };
    let ways = ways(lib, &c, &modes, &candidates, options).map_err(|u| u.why)?;
    let way = ways.into_iter().find(|w| w.program.is_some()).ok_or_else(|| "no way compiles".to_string())?;
    let made = fed.then(|| candidates.fed_leaving(lib, &c, &modes, way.at, &[]));
    Ok((way.program.expect("found"), made))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Invalid;

    /// What remains of an output where a part is withheld is compared with the full case by the
    /// fields its narrower form names, each at the word the full form holds it; the same form is
    /// compared whole; a form naming no fields to find, or a field the full one lacks, is no
    /// match.
    #[test]
    fn what_remains_is_compared_by_its_fields() {
        const FULL: &[crate::Field] = &[crate::Field { name: "a", word: 0, number: crate::Number::U32 }, crate::Field { name: "p", word: 1, number: crate::Number::U32 }, crate::Field { name: "b", word: 2, number: crate::Number::U32 }];
        const HELD: &[crate::Field] = &[crate::Field { name: "a", word: 0, number: crate::Number::U32 }, crate::Field { name: "b", word: 1, number: crate::Number::U32 }];
        const ODD: &[crate::Field] = &[crate::Field { name: "q", word: 0, number: crate::Number::U32 }];
        let stored = |words, fields| Stored { fields, ..Stored::new(words, |_| vec![], |_, _, _| Box::new(())) };
        let (full, held) = (stored(3, FULL), stored(2, HELD));
        let whole = [1, 9, 2, 3, 8, 4];
        assert_eq!(remains(&[1, 2, 3, 4], &held, &whole, &full), None);
        let said = remains(&[1, 2, 3, 5], &held, &whole, &full).expect("a word changed");
        assert!(said.starts_with("element 1:"), "{said}");
        assert!(remains(&[1, 2], &held, &whole, &full).is_some_and(|w| w.contains("elements")));
        assert!(remains(&[1, 2, 3], &stored(1, ODD), &whole, &full).is_some());
        let plain = stored(3, &[]);
        assert_eq!(remains(&whole, &plain, &whole, &plain), None);
        assert!(remains(&[1, 9, 2, 3, 0, 4], &plain, &whole, &plain).is_some());
        assert!(remains(&[1, 2, 3, 4], &stored(2, &[]), &whole, &full).is_some());
    }

    /// A part given only where two inputs' ways meet is found in few builds, the candidates
    /// holding a way already refused skipped unbuilt; a part no way gives fails once each way was
    /// tried, naming the part and the inputs.
    #[test]
    fn the_walk_skips_what_was_refused_and_names_what_never_meets() {
        let (ways, inputs) = (40usize, [0usize, 6]);
        let locate = |k: usize| (0, vec![(inputs[0], k / ways), (inputs[1], k % ways)]);
        // Input 0 carries the planted part only on way 31, input 6 gives it only on way 17.
        let refusal = |k: usize, carried: usize, given: usize| {
            let (a, b) = (k / ways, k % ways);
            let mut e = vec![];
            if a != carried {
                e.push(Invalid::unfit("c.planted_in", format!("reads the part(s) planted_part, which `i0w{a}_p` does not give on demand")));
            }
            if b != given {
                // A refusal is one whatever its text holds.
                e.push(Invalid::unfit("c.planted_other", format!("reads the part(s) planted_part; it has no other, and `i6w{b}_p` does not give it on demand")));
            }
            e
        };
        let met = walk(0..ways * ways, &mut vec![], locate, |k| match refusal(k, 31, 17) {
            e if e.is_empty() => Ok(k),
            e => Err(Some(e)),
        });
        assert_eq!(met.first.map(|(k, _)| k), Some(31 * ways + 17));
        assert!(met.built <= 2 * ways, "built {}", met.built);
        let never = walk(0..ways * ways, &mut vec![], locate, |k| Err::<usize, _>(Some(refusal(k, ways, ways))));
        assert!(never.first.is_none() && never.built <= 2 * ways, "built {}", never.built);
        let why = never.failure.expect("a failure");
        assert!(why.contains("planted_part") && why.contains("`i0w*_p`") && why.contains("`i6w*_p`"), "{why}");
        let untraced = walk(0..4, &mut vec![], |k| (0, vec![(0, k)]), |_| Err::<usize, _>(Some(vec![Invalid::unfit("c", "runs nowhere")])));
        assert!(untraced.failure.is_none() && untraced.built == 1 && untraced.skipped == 3);
        // Of two bases, each refused naming no way: one built of each, the product never walked.
        let bases = walk(0..ways * ways, &mut vec![], |k| (k / (ways * ways / 2), vec![(0, k / ways), (6, k % ways)]), |_| Err::<usize, _>(Some(vec![Invalid::unreachable("device", "cannot be opened")])));
        assert!(bases.first.is_none() && bases.built == 2, "built {}", bases.built);
    }

    /// A refusal's errors name the ways held they concern by what the names of a way's nodes
    /// begin with, where the error stands or in what it says (a node spliced into a way keeps its
    /// way's first); one naming none concerns all.
    #[test]
    fn a_refusal_names_the_ways_it_concerns() {
        let hits = Invalid::unfit("c.hits", "reads the part(s) planted_part of planted type, which `i0w3_p` does not give on demand");
        let carried = Invalid::unfit("i0w2_p.hits", "carries to a reader the part(s) planted_part, which `i0w2_i6w0_p` does not give on demand");
        let query = Invalid::unfit("r.query", "reads the part(s) planted_part, which `i6w1_p` does not give on demand");
        assert_eq!(ways_named(&hits, &[(0, 3), (6, 0)]), [(0, 3)]);
        assert_eq!(ways_named(&carried, &[(0, 2), (6, 0)]), [(0, 2)]);
        assert_eq!(ways_named(&query, &[(0, 2), (6, 1)]), [(6, 1)]);
        assert_eq!(ways_named(&Invalid::unfit("c", "runs on `cpu` and has no `scalar` code"), &[(0, 0)]), []);
        let (hits, carried) = (hits.to_string(), carried.to_string());
        assert_eq!(without_ways(&hits), without_ways(&hits.replace("i0w3_p", "i0w7_p")));
        assert!(without_ways(&carried).contains("`i0w*_i6w*_p`"), "{}", without_ways(&carried));
    }

    /// A key's variant words are what the ports' types declare and the way lacks, whatever the
    /// other ways run: a function no provider offers is named alone (a provider offering it,
    /// added later, adds its own variant and renames none); a feature answered alike in every
    /// variant names nothing, nor does a part an output's type gives itself.
    #[test]
    fn the_words_of_a_variant_are_of_what_its_type_declares() {
        use crate::Choice::{Offered, With};
        let fns = crate::TypeFn { name: "planted_fn", ..crate::TypeFn::NONE };
        let c = Component { inputs: vec![crate::Port::of::<Vec<u32>>("x").type_fn(fns)], ..Component::new("", crate::node_maker(|_| unreachable!())) };
        let lacking: Choices = vec![(Offered(0, "planted_fn".into()), false), (With("planted_feature".into()), false)];
        let offering: Choices = vec![(Offered(0, "planted_fn".into()), true), (With("planted_feature".into()), false)];
        assert_eq!(variant(&c, &lacking, &[&lacking]), ["x offers no planted_fn"], "run alone");
        assert_eq!(variant(&c, &lacking, &[&lacking, &offering]), ["x offers no planted_fn"], "beside a way offering it");
        assert!(variant(&c, &offering, &[&lacking, &offering]).is_empty());
        let with: Choices = vec![(With("planted_feature".into()), true)];
        assert_eq!(variant(&c, &lacking[1..], &[&lacking[1..].to_vec(), &with]), ["without planted_feature"]);
        const PARTS: &[crate::TypePart] = &[crate::TypePart { name: "near", doc: "", needs: &[] }, crate::TypePart { name: "far", doc: "", needs: &[] }];
        let parts = crate::Parts { parts: PARTS, variant: crate::variant(|_| unreachable!()), stated: &[], members: false, input_knobs: &[] };
        let follows = crate::Follows { parts: &["far"], native: |_, _| unreachable!(), code: &[] };
        let out = crate::Port::of::<Vec<u32>>("out").parts(parts).follows(follows);
        let asked: Choices = ["near", "far"].map(|p| (crate::Choice::OutputHolds(0, p.into()), false)).to_vec();
        let of = |out: crate::Port| variant(&Component { outputs: vec![out], ..Component::new("", crate::node_maker(|_| unreachable!())) }, &asked, &[&asked]);
        assert_eq!(of(out.clone()), ["out gives no near"], "its type gives the other");
        assert_eq!(of(out.gives("far")), ["out gives no near", "out gives no far"], "it gives the other itself");
    }

    /// A setting leaving out a feature is judged as a knob's end: an output giving its input
    /// back passes by its reference there, one worse than its record against the reference
    /// is still told so; a setting of a knob alone is no end.
    #[test]
    fn a_feature_left_out_is_judged_as_an_end() {
        let knob = crate::KnobDecl { name: "level", default: Some(1.0), ..Default::default() };
        let c = Component { knobs: vec![knob], ..Component::new("", crate::node_maker(|_| unreachable!())) };
        const WITHOUT: Mode = Mode { value: 0.0, name: "without" };
        let left_out = [("planted_feature", WITHOUT)];
        assert!(as_an_end(&c, &left_out, false));
        assert!(!as_an_end(&c, &[("level", Mode { value: 2.0, name: "two" })], false));
        assert!(as_an_end(&c, &[("level", Mode { value: 2.0, name: "two" })], true));
        let stored = Stored::new(1, |_| vec![], |_, _, _| Box::new(()));
        let mut out = Compared::new("out", &stored);
        out.add_any(&[1, 2], &[&[1, 2]]);
        out.add_changed("in", &[1, 2], &[1, 2]);
        let identity = Ideal { equal: 2, total: 2, outputs: vec![out], ..Default::default() };
        let (_, v) = crate::guard::verdict(None, &Ok(identity), as_an_end(&c, &left_out, false));
        assert!(matches!(v, crate::guard::Verdict::New), "{v:?}");
        let (was, _) = crate::guard::verdict(None, &Ok(score(100, None)), true);
        let (_, v) = crate::guard::verdict(was.as_ref(), &Ok(score(90, Some(3))), as_an_end(&c, &left_out, false));
        assert!(matches!(v, crate::guard::Verdict::Worse(_)), "{v:?}");
    }

    /// Each end of a knob's range that is not its default is a setting of its own, whether or not
    /// the reference declares the knob, two knobs giving four and never their products; none of
    /// a knob the reference declares with modes, of one with modes, of a corner case's, nor of one
    /// with no range.
    #[test]
    fn each_end_of_a_knobs_range_is_a_setting_of_its_own() {
        const MODES: &[Mode] = &[Mode { value: 0.0, name: "off" }, Mode { value: 1.0, name: "on" }];
        let knob = |name, range| crate::KnobDecl { name, default: Some(1.0), range, ..Default::default() };
        let with = |knobs: Vec<crate::KnobDecl>| Component { knobs, ..Component::new("", crate::node_maker(|_| unreachable!())) };
        let of = |c: &Component, r: &Component| ends(c, r).into_iter().map(|s| (s.last().map(|(k, m)| (*k, m.name, m.value)).unwrap(), at_value(c, &s))).collect::<Vec<_>>();
        let (none, alone) = (with(vec![]), with(vec![knob("reach", Some((0.0, 4.0)))]));
        let both = [(("reach", "lowest", 0.0), Some(0.0)), (("reach", "highest", 4.0), Some(4.0))];
        assert_eq!(of(&alone, &none), both);
        assert_eq!(of(&alone, &alone), both);
        assert_eq!(of(&alone, &with(vec![crate::KnobDecl { modes: MODES, ..knob("reach", None) }])), []);
        assert_eq!(of(&with(vec![knob("reach", Some((1.0, 4.0)))]), &none), [(("reach", "highest", 4.0), Some(4.0))]);
        assert_eq!(of(&with(vec![knob("reach", None)]), &none), []);
        let two = with(vec![crate::KnobDecl { modes: MODES, ..knob("way", None) }, knob("reach", Some((0.0, 4.0))), knob("size", Some((0.0, 2.0)))]);
        assert_eq!(of(&two, &none).len(), 4);
        assert!(ends(&two, &none).iter().all(|s| s.len() == 2 && s[0].0 == "way"), "one knob at a time beside the modes");
    }

    /// A score of `equal` of 100 elements equal, the others differing by `steps` steps each
    /// (by nothing counted in steps where `None`).
    fn score(equal: usize, steps: Option<u64>) -> Ideal {
        let stored = Stored::new(1, |_| vec![], |_, _, _| Box::new(()));
        let mut out = Compared::new("out", &stored);
        let bits = steps.map_or(0, |s| 64 - s.leading_zeros() as usize);
        let mut by = vec![0; bits + 1];
        by[bits] = 100 - equal;
        let kind = match steps {
            Some(s) => Kind { name: "t", count: 100 - equal, steps: by, largest: Some(s) },
            None => Kind { name: "unequal", count: 100 - equal, steps: vec![], largest: None },
        };
        (out.equal, out.total, out.kinds) = (equal, 100, vec![kind]);
        Ideal { equal, total: 100, outputs: vec![out], ..Default::default() }
    }

    /// What changed is counted per element bit for bit (equal, wholly different, one element
    /// different), an element only one of the two holds a change, whichever holds more, and only
    /// from inputs of the output's type: an output of no input's type has no field.
    #[test]
    fn what_an_output_changed_from_an_input_of_its_type_is_counted() {
        let stored = crate::Stored::new(2, |_| vec![], |_, _, _| Box::new(()));
        let mut c = Compared::new("out", &stored);
        c.add_changed("same", &[1, 2, 3, 4], &[1, 2, 3, 4]);
        c.add_changed("other", &[1, 2, 3, 4], &[5, 6, 7, 8]);
        c.add_changed("one", &[1, 2, 3, 4], &[1, 2, 3, 5]);
        c.add_changed("fewer", &[1, 2], &[1, 2, 3, 4]);
        c.add_changed("more", &[1, 2, 3, 4, 5, 6], &[1, 2]);
        let said = |input: &str| c.changed.iter().find(|d| d.input == input).map(|d| (d.count, d.total));
        assert_eq!((said("same"), said("other"), said("one")), (Some((0, 2)), Some((2, 2)), Some((1, 2))));
        assert_eq!((said("fewer"), said("more")), (Some((1, 2)), Some((2, 3))));
        let (out, a, b) = (crate::Port::of::<u32>("out"), crate::Port::of::<u32>("a"), crate::Port::of::<f32>("b"));
        assert_eq!(alike_inputs(&out, &[a.clone(), b.clone(), a]).collect::<Vec<_>>(), ["a", "a"]);
        assert_eq!(alike_inputs(&crate::Port::of::<i64>("out"), &[b]).count(), 0);
    }

    #[test]
    fn a_score_as_often_exact_but_farther_is_worse() {
        // Planted: a technique never exact, its elements one step off, and the same with a bug
        // putting them four steps off, or off otherwise than in steps.
        let (good, far, other) = (score(0, Some(1)), score(0, Some(4)), score(0, None));
        assert!(far.worse_than(&good) && other.worse_than(&good) && other.worse_than(&far));
        assert!(!good.worse_than(&far) && !good.worse_than(&good));
        // A smaller share equal is worse however near the others are.
        assert!(score(10, Some(1)).worse_than(&score(11, None)));
        assert!(!score(11, None).worse_than(&score(10, Some(1))));
    }

    /// Beyond a bound of rounding steps: a kind whose largest passes it, and a kind not counted
    /// in steps (a wrong element) at any bound; never the distance from the truth.
    #[test]
    fn a_kind_without_steps_is_beyond_every_rounding_bound() {
        let beyond = |i: Ideal, steps| i.outputs[0].beyond(steps).count();
        assert_eq!((beyond(score(0, Some(3)), 3), beyond(score(0, Some(4)), 3)), (0, 1));
        assert_eq!(beyond(score(0, None), u64::MAX), 1);
        let mut truth = score(0, None);
        truth.outputs[0].kinds[0].name = TRUTH;
        assert_eq!(beyond(truth, 0), 0);
    }

    /// A difference of as many steps as a u64 holds (a number against none) is said as any other.
    #[test]
    fn the_furthest_difference_is_said() {
        let mut far = score(0, Some(u64::MAX));
        far.outputs[0].measure = Some(|_, _, _| vec![]);
        let said = far.outputs[0].to_string();
        assert!(said.contains(&format!("by {}-{}", 1u64 << 63, u64::MAX)), "{said}");
    }
}
