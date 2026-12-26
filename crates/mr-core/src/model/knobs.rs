//! Knobs: a component's declared numbers and the values a node was made with.
#[cfg(doc)]
use super::*;

/// A number a person or program may set, whoever declares it: a component, an edge's timing, a
/// gate, an input node's type ([`crate::InputKnob`]), a world, the compile options. Its `Default` is
/// [`KnobDecl::NONE`]: a declaration states its name, its default, what it does and what differs
/// (`..Default::default()`, in a constant `..KnobDecl::NONE`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KnobDecl {
    /// The knob's name in the structure.
    pub name: &'static str,
    /// The value it has when the structure does not set it; `None`: the declaration states none,
    /// so it is 0 ([`KnobDecl::default_value`]) and warned of ([`unstated`]).
    pub default: Option<f64>,
    /// What it does and what its values mean.
    pub doc: &'static str,
    /// Its distinct modes, if it has any (each a value that picks a different way of working,
    /// as opposed to a magnitude): the checks of components try every one. Empty: tried at
    /// its default only.
    pub modes: &'static [Mode],
    /// Its meaningful range, if declared: the lowest and highest value worth setting (for a
    /// slider over it, and said where the knob is explained). Not a clamp: a value outside it
    /// is accepted unchanged.
    pub range: Option<(f64, f64)>,
    /// The size of its steps, in the knob's own unit (1: whole numbers; 1/128: 128ths), 0 none:
    /// a value is taken to the nearest step before any code reads it, when compiled and when
    /// set live alike ([`KnobDecl::rounded`]); a value between steps is never refused. Code
    /// needing the count of steps takes it by [`in_steps`].
    pub step: f64,
    /// How its range is walked from end to end (by a slider, by whatever picks values within
    /// it): evenly, or evenly in ratio. Only the walk: the value stays the plain number in
    /// code, settings, files and records. A logarithmic range has both ends above 0; a knob
    /// needing 0 as well as orders of magnitude is better stated in stops (a logarithm already,
    /// spaced evenly).
    pub spacing: Spacing,
}

/// The whole number of steps of size `step` a value on its steps is (a knob's value as code
/// reads it, [`KnobDecl::step`]): the one way code turns a stepped value into a count.
pub fn in_steps(value: f64, step: f64) -> i64 {
    (value / step).round() as i64
}

/// How a knob's range is walked ([`KnobDecl::spacing`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Spacing {
    /// Evenly: equal steps add equal amounts.
    #[default]
    Linear,
    /// Evenly in ratio: equal steps multiply by equal factors (sizes, radii, densities, counts
    /// over several powers of two); both ends above 0.
    Logarithmic,
}

impl Spacing {
    /// The value at `place` of `range` (0 its lowest end, 1 its highest, exactly those), spaced
    /// so; [`Spacing::place`] is its inverse. The one formula of a walk over a range.
    pub fn at(self, (low, high): (f64, f64), place: f64) -> f64 {
        match (self, place) {
            (_, 0.0) => low,
            (_, 1.0) => high,
            (Spacing::Linear, _) => low + place * (high - low),
            (Spacing::Logarithmic, _) => (low.ln() + place * (high.ln() - low.ln())).exp(),
        }
    }

    /// The place of `value` in `range` ([`Spacing::at`]'s inverse): 0 at its lowest end, 1 at
    /// its highest, beyond them outside it; 0 where the range is empty.
    pub fn place(self, (low, high): (f64, f64), value: f64) -> f64 {
        let (from, to, v) = match self {
            Spacing::Linear => (low, high, value),
            Spacing::Logarithmic => (low.ln(), high.ln(), value.ln()),
        };
        if to > from { (v - from) / (to - from) } else { 0.0 }
    }
}

impl KnobDecl {
    /// A knob stating nothing: no name, no default, no doc, no modes, no range, no step, linear.
    pub const NONE: KnobDecl =
        KnobDecl { name: "", default: None, doc: "", modes: &[], range: None, step: 0.0, spacing: Spacing::Linear };

    /// The value it has when the structure does not set it: the default stated, else 0.
    pub const fn default_value(&self) -> f64 {
        match self.default {
            Some(value) => value,
            None => 0.0,
        }
    }

    /// `value` taken to the nearest of the knob's steps (ties away from 0), unchanged without
    /// steps or where it is not finite: the one rounding of a knob, applied before any code
    /// reads its value, when compiled and when set live.
    pub fn rounded(&self, value: f64) -> f64 {
        if self.step > 0.0 && value.is_finite() { (value / self.step).round() * self.step } else { value }
    }

    /// The value at `place` (0 to 1) of its range, spaced as it says, then on its steps; none
    /// without a range.
    pub fn at(&self, place: f64) -> Option<f64> {
        Some(self.rounded(self.spacing.at(self.range?, place)))
    }

    /// The place of `value` in its range ([`KnobDecl::at`]'s inverse); none without a range.
    pub fn place(&self, value: f64) -> Option<f64> {
        Some(self.spacing.place(self.range?, value))
    }
}

impl Default for KnobDecl {
    fn default() -> KnobDecl {
        KnobDecl::NONE
    }
}

/// How long one call of a node on a device the host submits to may take, in milliseconds
/// ([`NODE_KNOBS`]); of an open function, the time is its caller's, whose code it is compiled into.
pub const TIME_LIMIT: KnobDecl = KnobDecl {
    name: "time_limit",
    default: Some(10000.0),
    doc: "how many milliseconds a call of this node may take on a device the host submits to before the program fails, naming the calls; 0: no limit. \
        Calls submitted together may take the sum of their limits, and have none if one has none. A call run by the host itself has none, \
        nor has one on a device computed on the processor, slow without being stuck",
    range: Some((1.0, 600000.0)),
    step: 1.0,
    spacing: Spacing::Logarithmic,
    ..KnobDecl::NONE
};

/// The knobs the system itself gives a node, whatever component it runs, beside the component's
/// own ([`Library::node_knobs`]).
pub const NODE_KNOBS: &[KnobDecl] = &[TIME_LIMIT];

/// Why the declaration `of` (what it is of, in words) of the knobs `decls` is refused, if it is:
/// two of them have one name, so the second could never be set.
pub fn declared_twice<'a>(of: &str, decls: impl IntoIterator<Item = &'a KnobDecl>) -> Option<String> {
    named_twice(of, decls.into_iter().map(|k| k.name))
}

/// [`declared_twice`], of the names `names` whatever set by them is declared as.
pub(crate) fn named_twice<'a>(of: &str, names: impl IntoIterator<Item = &'a str>) -> Option<String> {
    let mut seen = vec![];
    let twice = names.into_iter().find(|n| {
        let again = seen.contains(n);
        seen.push(*n);
        again
    })?;
    Some(format!("{of} declares two knobs named `{twice}`: the second could never be set"))
}

/// What is warned of the declaration `of` (what it is of, in words) of the knobs `decls`, none of
/// it refused: a knob stating no default, which is then 0, and one not saying what it does.
pub fn unstated<'a>(of: &str, decls: impl IntoIterator<Item = &'a KnobDecl>) -> Vec<String> {
    let lacks = |k: &KnobDecl| {
        let default = k.default.is_none().then(|| format!("{of}: its knob `{}` states no default, so it is 0", k.name));
        let doc = k.doc.is_empty().then(|| format!("{of}: its knob `{}` does not say what it does (`doc`)", k.name));
        default.into_iter().chain(doc)
    };
    decls.into_iter().flat_map(lacks).collect()
}

/// The value code reads for `value` set to knob `knob` of `decls`: on the knob's steps
/// ([`KnobDecl::rounded`]); as it is for a knob `decls` does not declare. The one place a value
/// set to a knob is taken to its steps, whether compiled or set live.
pub fn as_read(decls: &[KnobDecl], knob: &str, value: f64) -> f64 {
    decls.iter().find(|k| k.name == knob).map_or(value, |k| k.rounded(value))
}

/// The value `word` gives knob `knob` of `decls`: a number, or the name of one of the modes it
/// declares. A knob `decls` does not declare is given numbers only.
pub fn knob_value(decls: &[KnobDecl], knob: &str, word: &str) -> Result<f64, String> {
    if let Ok(v) = word.parse() {
        return Ok(v);
    }
    let modes = decls.iter().find(|k| k.name == knob).map_or(&[][..], |k| k.modes);
    match modes.iter().find(|m| m.name == word) {
        Some(m) => Ok(m.value),
        None if modes.is_empty() => Err(format!("knob `{knob}`: `{word}` is not a number")),
        None => {
            let all: Vec<String> = modes.iter().map(|m| format!("{} = {}", m.name, m.value)).collect();
            Err(format!("knob `{knob}`: `{word}` is neither a number nor one of its modes ({})", all.join(", ")))
        }
    }
}

/// One distinct mode of a knob: the value that picks it and its name, for reports.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mode {
    /// The value that picks the mode.
    pub value: f64,
    /// The mode's name, which a program may give in place of the value.
    pub name: &'static str,
}

/// The knob values a node was made with, in the component's declared order.
#[derive(Clone, Debug, Default)]
pub struct Knobs {
    /// Each knob's name and value, in the component's declared order.
    pub values: Vec<(&'static str, f64)>,
    /// What else it is made with: per input (index), the optional functions of its type the
    /// node bound to it offers ([`Port::offers`]), known once the structure is bound.
    pub offered: Vec<(usize, &'static str)>,
    /// The features (by name) it is made without, as traced from the structure's outputs
    /// ([`crate::features`]); every other is with it. A node object chooses its code by them
    /// when it is made, never while running.
    pub without: Vec<&'static str>,
    /// The reads its declaration lost to the features it is made without, each its function's
    /// name and the input ([`crate::features::strip`]): a back end whose element functions take
    /// every read their code states passes each such input as not given.
    pub left_out: Vec<(&'static str, usize)>,
    /// The parts of their types ([`Parts`]) its inputs' values hold (per input index) and its
    /// outputs' values hold (per output index), as traced from the structure ([`crate::parts`]).
    /// A node object chooses its code by them when it is made, never while running.
    pub held_in: Vec<(usize, &'static str)>,
    /// The parts held by the value on each output (output index, part's name).
    pub held_out: Vec<(usize, &'static str)>,
    /// Per input of a type of members ([`crate::Parts::members`]), each member held: the
    /// input's index, the part's name, and the index of the input its member is.
    pub members_in: Vec<(usize, &'static str, usize)>,
    /// As [`Knobs::members_in`], per output.
    pub members_out: Vec<(usize, &'static str, usize)>,
    /// Per list input with members ([`crate::Port::list`](fn@crate::Port::list)), its index and
    /// the indices of the inputs that are its members ([`Knobs::list_in`]).
    pub lists: Vec<(usize, std::ops::Range<usize>)>,
    /// The knobs needing recompilation ([`crate::InputKnob::recompiles`]) whose values reach
    /// its inputs, each name once with its value, as traced from the input nodes
    /// ([`crate::parts::Held::knobs`]).
    pub recompiling: Vec<(&'static str, f64)>,
    /// What its code asked of it by [`Knobs::offered`], [`Knobs::recompiled`], [`Knobs::input_holds`] and
    /// [`Knobs::output_holds`] (shared by its clones): the choices its code makes, each a
    /// variant a check compares ([`Knobs::choices`]).
    pub tested: Tested,
}

/// One choice a node's code tests ([`Knobs::tested`]).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Choice {
    /// Whether the node bound to the input (index) offers the optional function named.
    Offered(usize, String),
    /// Whether the value on the input (index) holds the part named.
    InputHolds(usize, String),
    /// Whether the value on the output (index) holds the part named.
    OutputHolds(usize, String),
    /// The value of the knob needing recompilation named ([`Knobs::recompiled`]); answered
    /// yes where one reaches the node.
    Recompiled(String),
    /// Whether the node is made with the feature named ([`Knobs::with`]).
    With(String),
}

/// The choices a node's code asked of its knobs, each once, as one record its knobs' clones
/// share.
#[derive(Clone, Debug, Default)]
pub struct Tested(std::sync::Arc<std::sync::Mutex<Vec<Choice>>>);

impl Tested {
    fn add(&self, c: Choice) {
        let mut list = self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if !list.contains(&c) {
            list.push(c);
        }
    }
}

impl Knobs {
    /// What a node of `c` is made with outside a structure: its own knobs at their defaults, and
    /// each knob needing recompilation its inputs' types state at its value in the checks
    /// ([`crate::InputKnob::checked`]).
    pub fn checked(c: &crate::Component) -> Knobs {
        let mut recompiling: Vec<(&'static str, f64)> = vec![];
        for k in c.inputs.iter().flat_map(|p| p.stored.iter().flat_map(|s| s.input_knobs)) {
            if k.recompiles && !recompiling.iter().any(|(n, _)| *n == k.knob.name) {
                recompiling.push((k.knob.name, k.checked()));
            }
        }
        Knobs { values: c.knobs.iter().map(|k| (k.name, k.default_value())).collect(), recompiling, ..Knobs::default() }
    }
    /// The value of the knob needing recompilation `name` reaching the node's inputs
    /// ([`Knobs::recompiling`]); none where none reaches it. A node object chooses its code by
    /// it when it is made: asking it makes the node one a change of the knob recompiles.
    pub fn recompiled(&self, name: &str) -> Option<f64> {
        self.tested.add(Choice::Recompiled(name.into()));
        self.recompiling.iter().find(|(n, _)| *n == name).map(|(_, v)| *v)
    }
    /// The values of the knobs needing recompilation its code asked ([`Knobs::recompiled`]).
    pub(crate) fn asked_recompiling(&self) -> Vec<(&'static str, f64)> {
        let list = self.tested.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
        let asked = |n: &str| list.iter().any(|c| matches!(c, Choice::Recompiled(m) if m == n));
        self.recompiling.iter().copied().filter(|(n, _)| asked(n)).collect()
    }
    /// Whether its code asked whether the value on input `input` holds the part `part`
    /// ([`Knobs::input_holds`]): code not asking takes the value as holding no such part.
    pub fn asked_input(&self, input: usize, part: &str) -> bool {
        let list = self.tested.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        list.iter().any(|c| matches!(c, Choice::InputHolds(i, p) if *i == input && p == part))
    }
    /// Whether the value on input `input` holds the part `part` of its type.
    pub fn input_holds(&self, input: usize, part: &str) -> bool {
        self.tested.add(Choice::InputHolds(input, part.into()));
        self.held_in.contains(&(input, part))
    }
    /// The input that is the member `part` of input `input`, a type of members
    /// ([`crate::Parts::members`]); none where its value does not hold that part.
    pub fn member_in(&self, input: usize, part: &str) -> Option<usize> {
        self.input_holds(input, part).then(|| self.members_in.iter().find(|m| m.0 == input && m.1 == part).map(|m| m.2))?
    }
    /// The inputs that are the members of the list input `input`
    /// ([`crate::Port::list`](fn@crate::Port::list)), in the order of their numbers; empty where it
    /// has none.
    pub fn list_in(&self, input: usize) -> std::ops::Range<usize> {
        self.lists.iter().find(|l| l.0 == input).map_or(0..0, |l| l.1.clone())
    }
    /// The output that is the member `part` of output `output` (as [`Knobs::member_in`]).
    pub fn member_out(&self, output: usize, part: &str) -> Option<usize> {
        self.output_holds(output, part).then(|| self.members_out.iter().find(|m| m.0 == output && m.1 == part).map(|m| m.2))?
    }
    /// Whether the value written on output `output` holds the part `part` of its type.
    pub fn output_holds(&self, output: usize, part: &str) -> bool {
        self.tested.add(Choice::OutputHolds(output, part.into()));
        self.held_out.contains(&(output, part))
    }
    /// The bits of the parts the value on output `output` (its port `port`) holds that its
    /// type gives itself ([`crate::Port::given_bits`]): its code asks nothing for them.
    pub fn given_out(&self, output: usize, port: &crate::Port) -> u32 {
        let held = self.held_out.iter().filter(|h| h.0 == output).map(|h| h.1);
        port.parts.as_ref().map_or(0, |parts| port.given_bits(parts.bits(held)))
    }
    /// Whether the node is made with the feature named `feature`.
    pub fn with(&self, feature: &str) -> bool {
        self.tested.add(Choice::With(feature.into()));
        !self.without.contains(&feature)
    }
    /// Whether the node bound to input `input` offers the optional function `name` and the
    /// input uses it (chooses or requires it, [`crate::Use`]): a node object chooses its code by
    /// it when it is made, never while running; a function it does not use is never offered.
    pub fn offered(&self, input: usize, name: &str) -> bool {
        self.tested.add(Choice::Offered(input, name.into()));
        self.offered.iter().any(|&(i, n)| i == input && n == name)
    }
    /// Each choice its code tested ([`Knobs::tested`]), sorted, with how its knobs answer it
    /// now: the variant of its code it is made in.
    pub(crate) fn choices(&self) -> Vec<(Choice, bool)> {
        let mut list = self.tested.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
        list.sort();
        list.into_iter()
            .map(|c| {
                let yes = self.answers(&c);
                (c, yes)
            })
            .collect()
    }
    /// How its knobs answer the choice `c`.
    fn answers(&self, c: &Choice) -> bool {
        match c {
            Choice::Offered(i, n) => self.offered.iter().any(|&(j, m)| j == *i && m == n),
            Choice::InputHolds(i, p) => self.held_in.iter().any(|&(j, m)| j == *i && m == p),
            Choice::OutputHolds(o, p) => self.held_out.iter().any(|&(j, m)| j == *o && m == p),
            Choice::Recompiled(n) => self.recompiling.iter().any(|(m, _)| m == n),
            Choice::With(f) => !self.without.iter().any(|w| w == f),
        }
    }
    /// Whether `other` (the same node's, compiled again) answers every choice either's code
    /// tested as these do: a node object made with one chose the code one made with the other
    /// chooses.
    pub(crate) fn choose_alike(&self, other: &Knobs) -> bool {
        self.choices().iter().chain(&other.choices()).all(|(c, _)| self.answers(c) == other.answers(c))
    }
    /// Why the node's code may not run as `decl`: it asked for a feature none of `decl`'s ports
    /// declares ([`Port::only_with`](crate::Port::only_with)), which [`Knobs::with`] would answer
    /// yes whatever the structure asks. A feature is declared by the ports that exist only with it;
    /// the model has no other declaration, so a feature that only changes code is put on one.
    pub fn undeclared(&self, decl: &crate::Component) -> Option<String> {
        let list = self.tested.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
        let declared: Vec<&str> = decl.inputs.iter().chain(&decl.outputs).flat_map(|p| p.all_features()).map(|f| f.name).collect();
        let asked = list.iter().find_map(|c| match c {
            Choice::With(f) if !declared.contains(&f.as_str()) => Some(f),
            _ => None,
        })?;
        Some(format!(
            "its code asks for feature `{asked}`, which none of its ports declares, so it would be on whatever the structure asks: \
             a port that exists only with it states it (`only_with`)"
        ))
    }
    /// The value of knob `name`; panics if the component declares none so.
    pub fn get(&self, name: &str) -> f64 {
        self.values
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, v)| *v)
            .unwrap_or_else(|| panic!("knob `{name}` not declared"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A walk over a range gives its ends at 0 and 1, its middle (the arithmetic mean evenly, the
    /// geometric mean in ratio) at 1/2, and its inverse the place back; a stepped knob is taken
    /// to its nearest step after the spacing, and any value to its nearest step by the rounding.
    #[test]
    fn a_walk_gives_its_ends_middle_and_places_back() {
        let r = (2.0, 512.0);
        for s in [Spacing::Linear, Spacing::Logarithmic] {
            assert_eq!((s.at(r, 0.0), s.at(r, 1.0)), r);
            for place in [0.0, 0.1, 0.5, 0.75, 1.0, 1.5] {
                assert!((s.place(r, s.at(r, place)) - place).abs() < 1e-12, "{s:?} at {place}");
            }
        }
        assert_eq!(Spacing::Linear.at(r, 0.5), 257.0);
        assert!((Spacing::Logarithmic.at(r, 0.5) - 32.0).abs() < 1e-12);
        assert!((Spacing::Logarithmic.at(r, 0.25) - 8.0).abs() < 1e-12);
        let k = KnobDecl { name: "n", range: Some((1.0, 64.0)), step: 1.0, spacing: Spacing::Logarithmic, ..KnobDecl::NONE };
        assert_eq!([0.0, 0.3, 0.5, 1.0].map(|p| k.at(p)), [1.0, 3.0, 8.0, 64.0].map(Some));
        assert_eq!(k.place(8.0), Some(0.5));
        assert_eq!(KnobDecl::NONE.at(0.5), None);
        let k = KnobDecl { step: 1.0 / 128.0, ..KnobDecl::NONE };
        assert_eq!([0.5, 0.5 + 0.3 / 128.0, 0.5 - 0.4 / 128.0, 0.5 + 0.6 / 128.0].map(|v| k.rounded(v)), [0.5, 0.5, 0.5, 0.5 + 1.0 / 128.0]);
        assert_eq!(in_steps(k.rounded(0.5 + 0.6 / 128.0), k.step), 65);
        assert!(k.rounded(f64::NAN).is_nan() && KnobDecl::NONE.rounded(0.3) == 0.3);
    }
}
