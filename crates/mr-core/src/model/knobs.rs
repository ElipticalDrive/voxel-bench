//! Knobs: a component's declared numbers and the values a node was made with.
#[cfg(doc)]
use super::*;

/// A knob of a component: a number set in the graph, with its default. Its `Default` is
/// [`KnobDecl::NONE`]: a declaration states its name and what differs (`..Default::default()`,
/// in a constant `..KnobDecl::NONE`).
#[derive(Clone, Debug, PartialEq)]
pub struct KnobDecl {
    /// The knob's name in the graph.
    pub name: &'static str,
    /// The value it has when the graph does not set it.
    pub default: f64,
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
    /// The numbers it takes: any, or whole ones only; a value of another kind is refused
    /// before the node is made ([`KnobDecl::refuses`]).
    pub kind: Numbers,
    /// How its range is walked from end to end (by a slider, by whatever picks values within
    /// it): evenly, or evenly in ratio. Only the walk: the value stays the plain number in
    /// code, settings, files and records. A logarithmic range has both ends above 0; a knob
    /// needing 0 as well as orders of magnitude is better stated in stops (a logarithm already,
    /// spaced evenly).
    pub spacing: Spacing,
}

/// The numbers a knob takes ([`KnobDecl::kind`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Numbers {
    /// Any number.
    #[default]
    Any,
    /// A whole number, 0 or more: a count, a size or a weight in whole steps, an index.
    Whole,
}

impl Numbers {
    /// Why `value` is none of this kind; none where it is one.
    pub fn refuses(self, value: f64) -> Option<String> {
        match self {
            Numbers::Whole if !(value >= 0.0 && value.fract() == 0.0) => Some(format!("{value} is no whole number 0 or more")),
            _ => None,
        }
    }

    /// The value of this kind nearest `value` (a whole one rounded, ties away from 0, never
    /// below 0).
    pub fn nearest(self, value: f64) -> f64 {
        match self {
            Numbers::Any => value,
            Numbers::Whole => value.round().max(0.0),
        }
    }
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
    /// A knob stating nothing: no name, 0, no doc, no modes, no range, any number, linear.
    pub const NONE: KnobDecl =
        KnobDecl { name: "", default: 0.0, doc: "", modes: &[], range: None, kind: Numbers::Any, spacing: Spacing::Linear };

    /// Why `value` may not be set: it is none of the knob's kind. A value outside its range is
    /// accepted.
    pub fn refuses(&self, value: f64) -> Option<String> {
        self.kind.refuses(value).map(|why| format!("knob `{}` takes whole numbers 0 or more: {why}", self.name))
    }

    /// The value at `place` (0 to 1) of its range, spaced as it says, then the nearest of its
    /// kind; none without a range.
    pub fn at(&self, place: f64) -> Option<f64> {
        Some(self.kind.nearest(self.spacing.at(self.range?, place)))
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
    /// node bound to it offers ([`Port::offers`]), known once the graph is bound.
    pub offered: Vec<(usize, &'static str)>,
    /// The features (by name) it is made without, as traced from the graph's outputs
    /// ([`crate::features`]); every other is with it. A node object chooses its code by them
    /// when it is made, never while running.
    pub without: Vec<&'static str>,
    /// The reads its declaration lost to the features it is made without, each its function's
    /// name and the input ([`crate::features::strip`]): a back end whose element functions take
    /// every read their code states passes each such input as not given.
    pub left_out: Vec<(&'static str, usize)>,
    /// The parts of their types ([`Parts`]) its inputs' values hold (per input index) and its
    /// outputs' values hold (per output index), as traced from the graph ([`crate::parts`]).
    /// A node object chooses its code by them when it is made, never while running.
    pub held_in: Vec<(usize, &'static str)>,
    /// The parts held by the value on each output (output index, part's name).
    pub held_out: Vec<(usize, &'static str)>,
    /// Per input of a type of members ([`crate::Parts::members`]), each member held: the
    /// input's index, the part's name, and the index of the input its member is.
    pub members_in: Vec<(usize, &'static str, usize)>,
    /// As [`Knobs::members_in`], per output.
    pub members_out: Vec<(usize, &'static str, usize)>,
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
    /// The output that is the member `part` of output `output` (as [`Knobs::member_in`]).
    pub fn member_out(&self, output: usize, part: &str) -> Option<usize> {
        self.output_holds(output, part).then(|| self.members_out.iter().find(|m| m.0 == output && m.1 == part).map(|m| m.2))?
    }
    /// Whether the value written on output `output` holds the part `part` of its type.
    pub fn output_holds(&self, output: usize, part: &str) -> bool {
        self.tested.add(Choice::OutputHolds(output, part.into()));
        self.held_out.contains(&(output, part))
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
        let answer = |c: &Choice| match c {
            Choice::Offered(i, n) => self.offered.iter().any(|&(j, m)| j == *i && m == n),
            Choice::InputHolds(i, p) => self.held_in.iter().any(|&(j, m)| j == *i && m == p),
            Choice::OutputHolds(o, p) => self.held_out.iter().any(|&(j, m)| j == *o && m == p),
            Choice::Recompiled(n) => self.recompiling.iter().any(|(m, _)| m == n),
            Choice::With(f) => !self.without.iter().any(|w| w == f),
        };
        list.into_iter()
            .map(|c| {
                let yes = answer(&c);
                (c, yes)
            })
            .collect()
    }
    /// Why the node's code may not run as `decl`: it asked for a feature none of `decl`'s ports
    /// declares ([`Port::only_with`](crate::Port::only_with)), which [`Knobs::with`] would answer
    /// yes whatever the graph asks. A feature is declared by the ports that exist only with it;
    /// the model has no other declaration, so a feature that only changes code is put on one.
    pub fn undeclared(&self, decl: &crate::Component) -> Option<String> {
        let list = self.tested.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
        let declared: Vec<&str> = decl.inputs.iter().chain(&decl.outputs).flat_map(|p| p.all_features()).map(|f| f.name).collect();
        let asked = list.iter().find_map(|c| match c {
            Choice::With(f) if !declared.contains(&f.as_str()) => Some(f),
            _ => None,
        })?;
        Some(format!(
            "its code asks for feature `{asked}`, which none of its ports declares, so it would be on whatever the graph asks: \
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
    /// geometric mean in ratio) at 1/2, and its inverse the place back; a whole knob is rounded
    /// after the spacing; any value of another kind is refused.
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
        let k = KnobDecl { name: "n", range: Some((1.0, 64.0)), kind: Numbers::Whole, spacing: Spacing::Logarithmic, ..KnobDecl::NONE };
        assert_eq!([0.0, 0.3, 0.5, 1.0].map(|p| k.at(p)), [1.0, 3.0, 8.0, 64.0].map(Some));
        assert_eq!(k.place(8.0), Some(0.5));
        assert_eq!(KnobDecl::NONE.at(0.5), None);
        assert_eq!([0.0, 3.0, 1e9].map(|v| k.refuses(v)), [None, None, None]);
        assert!([0.5, -1.0, f64::NAN, f64::INFINITY].iter().all(|&v| k.refuses(v).is_some()));
        assert!([0.5, -1.0].iter().all(|&v| KnobDecl::NONE.refuses(v).is_none()));
    }
}
