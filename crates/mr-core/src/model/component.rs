//! A component's declaration and the corner cases it states a policy for.
use super::*;

/// A component as it declares itself: everything the system knows of it. Its name is its
/// directory's, given by the library. A declaration starts from [`Component::new`] and states
/// only what differs from it.
#[derive(Clone)]
pub struct Component {
    /// What the component is and does.
    pub doc: &'static str,
    /// Its node type, by the type's identity ([`NodeType::is`](field@NodeType::is)): the library's
    /// parts are given it where they are listed ([`component_of`]); none is of no type.
    pub is: Option<TypeId>,
    /// Its inputs, in order: of those its node type names ([`NodeType::inputs`]), the ones it has,
    /// each stating whether it needs it ([`Port::need`]).
    pub inputs: Vec<Port>,
    /// Its outputs, in order: of those its node type names ([`NodeType::outputs`]), the ones it
    /// gives.
    pub outputs: Vec<Port>,
    /// Its knobs, in order.
    pub knobs: Vec<KnobDecl>,
    /// Its functions, in order (a function is named by its index here).
    pub functions: Vec<FnDecl>,
    /// Makes a node in the dynamic form: its state, and its code for a native API.
    pub new: MakeNode,
    /// Per API whose code is text, the code of the functions whose `apis` name it, in the form
    /// that API's part describes.
    pub code: Vec<(&'static str, &'static str)>,
    /// What it is within its node type: its value of the metadata whose form the type
    /// declares ([`NodeType::form`]), as (field, value) pairs, one per field of the form. The
    /// checks read what it is from here ([`crate::meta`]), never from its name.
    pub meta: &'static [(&'static str, &'static str)],
    /// For a probe ([`Meaning::Probe`]): the input (by index) whose value it probes, the others
    /// fed by generators; none for any other component. The checks find a type's probe by it,
    /// never by the order of the library or by its other inputs' types.
    pub probes: Option<usize>,
    /// Hand-checked cases with known answers ([`crate::known`]): a reference is trusted
    /// through them; others give [`crate::known::none`].
    pub known: MakeKnown,
    /// Its corner cases ([`Cases`]): on a reference, the ones it covers; on a technique, the
    /// answer it gives to each.
    pub cases: Cases,
    /// Whether it may score below 100 % against its type's reference, and why ([`Loss`]): read
    /// by the guard ([`crate::guard::unstated`]), never searched for in its doc.
    pub loss: Loss,
    /// Of one that needs time to settle, building up its result from frame to frame: how many
    /// frames that takes at most, a power of two up to [`crate::check::settling::MOST`]. Its score
    /// is then also measured over that many frames of inputs standing still from the second
    /// ([`crate::check::settling`]); none: it is not.
    pub settles: Option<u32>,
}

/// What a component states of its scores against its type's reference: a score below 100 % of
/// a component stating [`Loss::None`] is shown loudly when first recorded
/// ([`crate::guard::unstated`]); the others are expected to score lower. A stated precision is no
/// line of failure: a rounding beyond it is said beside the score
/// ([`crate::guard::Judged::beyond`]).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Loss {
    /// Exact: equal to the reference wherever its regions and cases hold.
    #[default]
    None,
    /// Right, but rounding otherwise than the reference does (f32 in another order against a
    /// once-rounded f64): a few rounding steps where the problem is well conditioned, amplified
    /// where it is badly conditioned (a ray grazing a plane, a divisor near zero). It states the
    /// largest difference in steps seen, per device it runs on.
    Rounding(Steps),
    /// [`Loss::Rounding`] whose precision depends on what the node is made with: the largest
    /// difference seen at the defaults, then at each value departing from one it was seen at,
    /// the rest at their defaults. Made with several, the larger holds; at a value of a knob
    /// named here that is neither its default nor listed, none is stated ([`Loss::stated_at`]).
    RoundingAt(Steps, &'static [(Departs, Steps)]),
    /// Lossy by design: a technique giving up exactness (fewer rays, fixed steps, another
    /// filter or pattern than the reference's, choices by rounded comparisons its reference
    /// decides exactly: where nearly equal numbers turn one, it chooses otherwise, and differs by
    /// what the choices differ by, which no number of rounding steps bounds).
    Design,
}

/// The largest difference seen per device, in rounding steps (device, steps; as a placement's
/// key names the device).
pub type Steps = &'static [(&'static str, u64)];

/// One way a node is made otherwise than by its component's defaults.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Departs {
    /// The knob named, at the value given, not its default.
    Knob(&'static str, f64),
    /// The feature named, left out.
    Without(&'static str),
}

impl Departs {
    /// How a node of `c` departs from its defaults, its knobs set to `values` and made without
    /// the features `without`.
    pub fn of(c: &Component, values: &[(&'static str, f64)], without: &[&'static str]) -> Vec<Departs> {
        let default = |(name, value): &&(&str, f64)| c.knobs.iter().any(|d| d.name == *name && d.default_value() == *value);
        let knobs = values.iter().filter(|v| !default(v)).map(|(name, value)| Departs::Knob(name, *value));
        knobs.chain(without.iter().map(|f| Departs::Without(f))).collect()
    }
    /// Whether both are of one knob, or of one feature.
    fn alike(&self, other: &Departs) -> bool {
        match (self, other) {
            (Departs::Knob(a, _), Departs::Knob(b, _)) | (Departs::Without(a), Departs::Without(b)) => a == b,
            _ => false,
        }
    }
}

impl std::fmt::Display for Departs {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Departs::Knob(name, value) => write!(f, "at `{name}` {value}"),
            Departs::Without(name) => write!(f, "without `{name}`"),
        }
    }
}

/// The precision a component states for one situation ([`Loss::stated_at`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StatedSteps {
    /// The largest difference stated, in rounding steps; `None` where none is stated.
    pub steps: Option<u64>,
    /// What the statement is of, or what none is stated for; `None`: the defaults.
    pub departs: Option<Departs>,
}

impl Loss {
    /// The steps it states, of the defaults first; none where it states no rounding.
    fn all(&self) -> impl Iterator<Item = Steps> + use<> {
        let (own, departing): (Option<Steps>, &'static [(Departs, Steps)]) = match *self {
            Loss::Rounding(own) => (Some(own), &[]),
            Loss::RoundingAt(own, departing) => (Some(own), departing),
            Loss::None | Loss::Design => (None, &[]),
        };
        own.into_iter().chain(departing.iter().map(|(_, s)| *s))
    }
    /// What it states for each value departing from a default ([`Loss::RoundingAt`]).
    pub fn departing(&self) -> &'static [(Departs, Steps)] {
        if let Loss::RoundingAt(_, departing) = *self { departing } else { &[] }
    }
    /// Whether it states rounding.
    pub fn rounds(&self) -> bool {
        matches!(self, Loss::Rounding(_) | Loss::RoundingAt(..))
    }
    /// Every (device, steps) it states, at any value.
    pub fn stated(&self) -> impl Iterator<Item = (&'static str, u64)> + use<> {
        self.all().flatten().copied()
    }
    /// The largest difference in rounding steps it states on `device` (as a placement's key names
    /// it), at any value; `None` where it states none there.
    pub fn bound_on(&self, device: &str) -> Option<u64> {
        self.stated().filter(|(d, _)| *d == device).map(|(_, n)| n).max()
    }
    /// What it states on `device` of a node departing from its defaults by `departs`: of those
    /// whose knob or feature it names, the larger statement, none where one has none; naming none
    /// of them, that of the defaults. `None` where it states no rounding.
    pub fn stated_at(&self, device: &str, departs: &[Departs]) -> Option<StatedSteps> {
        let own = self.all().next()?;
        let on = |s: Steps| s.iter().find(|(d, _)| *d == device).map(|(_, n)| *n);
        let mut held: Option<StatedSteps> = None;
        for d in departs.iter().filter(|d| self.departing().iter().any(|(s, _)| s.alike(d))) {
            let steps = self.departing().iter().find(|(s, _)| s == d).and_then(|(_, s)| on(s));
            // None stated of one is none of them together; else the larger.
            if held.is_none_or(|h| h.steps.is_some() && steps.is_none_or(|n| Some(n) > h.steps)) {
                held = Some(StatedSteps { steps, departs: Some(*d) });
            }
        }
        Some(held.unwrap_or(StatedSteps { steps: on(own), departs: None }))
    }
    /// The most rounding steps a node departing by `departs` may lose on `device`, as far as it
    /// states: what it states of that ([`Loss::stated_at`]); where none, the largest it states
    /// there, then anywhere; 0 where it states no rounding.
    pub(crate) fn rounding_on(&self, device: &str, departs: &[Departs]) -> u64 {
        let here = self.stated_at(device, departs).and_then(|s| s.steps);
        here.or_else(|| self.bound_on(device)).or_else(|| self.stated().map(|(_, n)| n).max()).unwrap_or(0)
    }
    /// Why a statement of it says nothing of component `name` (`c`), if one does: of a knob or a
    /// feature `c` has not, of a knob's default (which the statement of the defaults is of), or
    /// of a value stated before.
    pub(crate) fn misfit(&self, name: &str, c: &Component) -> Option<String> {
        let departing = self.departing();
        departing.iter().enumerate().find_map(|(i, (d, _))| {
            let has = |f: &str| c.inputs.iter().chain(&c.outputs).any(|p| p.features().iter().any(|x| x.name == f));
            let why = match d {
                Departs::Knob(k, value) => match c.knobs.iter().find(|x| x.name == *k) {
                    None => "it declares no such knob",
                    Some(x) if x.default_value() == *value => "the knob's default, which its statement of the defaults is of",
                    Some(_) => "",
                },
                Departs::Without(f) if !has(f) => "no port of it declares the feature",
                Departs::Without(_) => "",
            };
            let twice = departing[..i].iter().any(|(e, _)| e == d);
            let why = if why.is_empty() && twice { "stated twice" } else { why };
            (!why.is_empty()).then(|| format!("component `{name}` states its rounding {d}: {why}"))
        })
    }
}

/// What a component states of the corner cases its node type describes ([`Case`]). A technique
/// decides its own policy and states the answer it gives to each; a reference of its type says
/// which it covers and by which knob, and the checks set it to the technique's answers
/// ([`crate::check`]).
#[derive(Clone, Debug, Default)]
pub struct Cases {
    /// On a reference: each case it covers; the checks do not try their knobs' modes as
    /// ordinary ones.
    pub covers: Vec<Covers>,
    /// On a reference covering a case that can be left free: which of the allowed answers it
    /// gives where cases are free.
    pub rank: Option<Rank>,
    /// On a technique: the answer it gives to each case it states, by the case's name.
    pub keeps: Vec<Keeps>,
    /// Cases of its own for its inputs, one list an input at most: what its check feeds it beside
    /// what its inputs' types list, and no other component's does ([`crate::picked::OwnCases`]).
    pub own: Vec<crate::picked::OwnCases>,
}

/// A reference's rank: with the cases left free set to their free answers ([`Case::any`]), it
/// gives of each element the answer of this rank among the distinct answers those cases allow
/// (the last of them where there are fewer); with no case free the rank changes nothing.
#[derive(Clone, Copy, Debug)]
pub struct Rank {
    /// The knob of the reference taking the rank: 0, 1, 2, ...
    pub knob: &'static str,
    /// The most distinct answers it gives of one element: at this rank none is new.
    pub most: usize,
}

/// A corner case (= edge case) that can arise in a node type, described once by the type
/// ([`crate::NodeType::cases`]): inputs on which several answers are each right by some policy (a
/// ray starting on a face two cells share, two hits of equal distance).
#[derive(Clone, Copy, Debug)]
pub struct Case {
    /// Its name, one to a node type.
    pub name: &'static str,
    /// What it is, and what each of its answers says.
    pub doc: &'static str,
    /// Its possible answers, each a policy deciding it: a mode of the knob of a reference
    /// covering it.
    pub answers: &'static [Mode],
    /// Its free answer, if it may be left free: any of those the case allows. A value of that
    /// knob beside its modes, a reference giving the allowed ones by rank ([`Cases::rank`]); an
    /// element equal to one of them is equal.
    pub any: Option<Mode>,
    /// Regions of values that exercise it, each of the type of a value the check makes (an
    /// input of the node, what a probe asks of an open output, or what an input is made from):
    /// the check also samples inside them, by providers and probes stating they can stay inside ([`Port::within`]).
    pub made: &'static [Region],
}

impl Case {
    /// A case stating nothing: no name, answers or regions (a declaration states what
    /// differs: `..Case::NONE`, or `..Default::default()` outside a constant).
    pub const NONE: Case = Case { name: "", doc: "", answers: &[], any: None, made: &[] };

    /// The knob of a reference covering it, named as it is: its modes the answers, the first the
    /// default.
    pub fn knob(&self) -> KnobDecl {
        KnobDecl { name: self.name, default: self.answers.first().map(|a| a.value), doc: self.doc, modes: self.answers, ..KnobDecl::NONE }
    }

    /// Its answers by name, the free one last.
    pub fn answered(&self) -> impl Iterator<Item = &'static str> {
        self.answers.iter().chain(self.any.as_ref()).map(|a| a.name).collect::<Vec<_>>().into_iter()
    }

    /// The regions of [`Case::made`] in which `c` is compared with `reference`, which covers the
    /// case: all but those of an input the reference takes and `c` does not, there being
    /// no such value.
    pub fn made_for(&self, reference: &Component, c: &Component) -> Vec<Region> {
        let takes = |c: &Component, m: &Region| c.inputs.iter().any(|p| p.typed() == (m.ty)());
        self.made.iter().filter(|m| takes(c, m) || !takes(reference, m)).copied().collect()
    }
}

impl Default for Case {
    fn default() -> Case {
        Case::NONE
    }
}

/// A corner case a reference covers: its knob `knob` decides the case, the modes the answers it
/// gives (of those the case has, all but where the reference lags behind).
#[derive(Clone, Copy, Debug)]
pub struct Covers {
    /// The case, as the node type describes it.
    pub case: Case,
    /// The knob of the reference deciding it.
    pub knob: &'static str,
}

impl Covers {
    /// `case`, covered by the knob of its name ([`Case::knob`]).
    pub fn of(case: Case) -> Covers {
        Covers { case, knob: case.name }
    }
}

/// The answer a technique gives to a case: the reference's knob covering `case` is set to its mode
/// `mode` when the technique runs on one of `apis` (empty: every API). A case, or an answer, its
/// node type does not describe is refused ([`crate::meta::refused`]).
#[derive(Clone, Copy, Debug)]
pub struct Keeps {
    /// The case, by its name.
    pub case: &'static str,
    /// The answer to it the technique gives.
    pub mode: &'static str,
    /// The APIs it keeps that mode on; empty: every API.
    pub apis: &'static [&'static str],
}

impl Keeps {
    /// A kept mode stating nothing: no case or mode, every API (a declaration states what differs:
    /// `..Keeps::NONE`, or `..Default::default()` outside a constant).
    pub const NONE: Keeps = Keeps { case: "", mode: "", apis: &[] };
}

impl Default for Keeps {
    fn default() -> Keeps {
        Keeps::NONE
    }
}

impl Component {
    /// A component described by `doc`, its nodes made by `new`, stating nothing else: no node
    /// type, ports, knobs, functions, code or metadata, no known answers ([`crate::known::none`]),
    /// no cases, no loss, no time to settle. A declaration states what differs from it (`..Component::new(doc, new)`).
    pub fn new(doc: &'static str, new: MakeNode) -> Component {
        Component {
            doc,
            is: None,
            inputs: vec![],
            outputs: vec![],
            knobs: vec![],
            functions: vec![],
            new,
            code: vec![],
            meta: &[],
            probes: None,
            known: crate::known_maker(crate::known::none),
            cases: Cases::default(),
            loss: Loss::None,
            settles: None,
        }
    }
    /// The code the component gives for API `api`, if any.
    pub fn code(&self, api: &str) -> Option<&'static str> {
        self.code.iter().find(|(a, _)| *a == api).map(|(_, c)| *c)
    }

    /// The features its ports declare ([`Port::features`]) that its code for API `api` does not
    /// have, by name, in their declared order: read from its code text there, which has a
    /// feature where a line chooses by it (`$with FEATURE`) or by a part read only with it
    /// (`$holds PORT.PART`, the port reading the part only with the feature). Code choosing by
    /// neither is the same with the feature on and off. None where it gives no text there: a
    /// native API's code is then the node's object, which chooses by [`Knobs::with`].
    pub fn lacks(&self, api: &str) -> Vec<&'static str> {
        let Some(text) = self.code(api) else { return vec![] };
        let port = |name: &str| self.inputs.iter().chain(&self.outputs).find(|p| p.name == name);
        let mut had: Vec<&str> = vec![];
        for line in text.lines().map(str::trim) {
            if let Some(f) = line.strip_prefix("$with ") {
                had.push(f.trim());
            } else if let Some((p, part)) = line.strip_prefix("$holds ").and_then(|c| c.trim().split_once('.')) {
                let Some(p) = port(p) else { continue };
                had.extend(p.reads.iter().filter(|(r, _)| *r == part).filter_map(|(_, f)| f.map(|f| f.name)));
                had.extend(p.members_with(part).iter().map(|f| f.name));
            }
        }
        let mut out: Vec<&'static str> = vec![];
        for f in self.inputs.iter().chain(&self.outputs).flat_map(Port::features).map(|f| f.name) {
            if !had.contains(&f) && !out.contains(&f) {
                out.push(f);
            }
        }
        out
    }

    /// Whether function `f` can run in API `api` (`native`: an API of the host's own code): it
    /// lists the API and, unless native, the component gives code text for it. The compiler
    /// refuses a function running anywhere else; a called function runs where its node is put,
    /// an open one where its callers run.
    pub(crate) fn runs_in(&self, f: usize, api: &str, native: bool) -> bool {
        self.functions[f].apis.contains(&api) && (native || self.code(api).is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn maker() -> MakeNode {
        node_maker(|_| unreachable!())
    }

    /// Made with two values stated, the larger holds, in either order; with a value of a knob
    /// named that has no statement, or none on the device, none does; what no statement names
    /// leaves the statement of the defaults.
    #[test]
    fn of_two_values_stated_the_larger_holds() {
        const FAR: Departs = Departs::Knob("far", 8.0);
        const PLAIN: Departs = Departs::Without("shine");
        let loss = Loss::RoundingAt(&[("cpu", 4)], &[(PLAIN, &[("cpu", 0), ("gpu", 3)]), (FAR, &[("cpu", 6)])]);
        let on = |device, departs: &[Departs]| loss.stated_at(device, departs).unwrap();
        let of = |steps, departs| StatedSteps { steps, departs };
        assert_eq!(on("cpu", &[]), of(Some(4), None));
        assert_eq!(on("cpu", &[Departs::Knob("other", 2.0)]), of(Some(4), None));
        assert_eq!(on("cpu", &[PLAIN]), of(Some(0), Some(PLAIN)));
        assert_eq!(on("cpu", &[PLAIN, FAR]), of(Some(6), Some(FAR)));
        assert_eq!(on("cpu", &[FAR, PLAIN]), of(Some(6), Some(FAR)));
        let unstated = Departs::Knob("far", 7.0);
        for departs in [[unstated, PLAIN], [PLAIN, unstated]] {
            assert_eq!(on("cpu", &departs), of(None, Some(unstated)));
        }
        assert_eq!(on("gpu", &[PLAIN, FAR]), of(None, Some(FAR)));
        // Asked how much it may lose: where nothing is stated, the largest stated.
        assert_eq!(loss.rounding_on("cpu", &[PLAIN]), 0);
        assert_eq!(loss.rounding_on("cpu", &[unstated]), 6);
        assert_eq!(loss.rounding_on("other", &[]), 6);
        assert_eq!((loss.bound_on("cpu"), loss.bound_on("gpu"), loss.bound_on("other")), (Some(6), Some(3), None));
        assert_eq!((Loss::None.stated_at("cpu", &[]), Loss::Design.stated_at("cpu", &[])), (None, None));
    }

    /// A statement of what the component has not, of a knob's default, or made twice is refused.
    #[test]
    fn a_statement_of_no_value_the_component_can_be_made_at_is_refused() {
        let c = Component { knobs: vec![KnobDecl { name: "far", default: Some(4.0), ..KnobDecl::NONE }], ..Component::new("", maker()) };
        let why = |departing| Loss::RoundingAt(&[], departing).misfit("a", &c);
        assert_eq!(why(&[(Departs::Knob("far", 8.0), &[]), (Departs::Knob("far", 2.0), &[])]), None);
        for (departing, said) in [
            (&[(Departs::Knob("near", 8.0), &[] as Steps)][..], "declares no such knob"),
            (&[(Departs::Knob("far", 4.0), &[])], "the knob's default"),
            (&[(Departs::Without("shine"), &[])], "declares the feature"),
            (&[(Departs::Knob("far", 8.0), &[]), (Departs::Knob("far", 8.0), &[])], "stated twice"),
        ] {
            assert!(why(departing).is_some_and(|w| w.contains(said)), "{said}: {:?}", why(departing));
        }
    }
}
