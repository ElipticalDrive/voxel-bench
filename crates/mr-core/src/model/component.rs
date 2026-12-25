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
    /// Its corner cases ([`Cases`]): on a reference, the ones it decides; on a technique, the
    /// mode it keeps of each.
    pub cases: Cases,
    /// Whether it may score below 100 % against its type's reference, and why ([`Loss`]): read
    /// by the guard ([`crate::guard::unstated`]), never searched for in its doc.
    pub loss: Loss,
}

/// What a component states of its scores against its type's reference: a score below 100 % of
/// a component stating [`Loss::None`] is shown loudly when first recorded
/// ([`crate::guard::unstated`]); the others are expected to score lower, one rounding beyond
/// the bound it states said beside its score ([`crate::guard::beyond`]), which fails nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Loss {
    /// Exact: equal to the reference wherever its regions and cases hold.
    #[default]
    None,
    /// Right, but rounding otherwise than the reference does (f32 in another order against a
    /// once-rounded f64): a few rounding steps where the problem is well conditioned, amplified
    /// where it is badly conditioned (a ray grazing a plane, a divisor near zero). It states the
    /// largest difference in steps seen, per device it runs on (device, steps; as a
    /// placement's key names the device): a statement of precision, no line of failure. A later
    /// difference beyond it is said beside the score, as is one on a device it states no bound
    /// for, and fails nothing.
    Rounding(&'static [(&'static str, u64)]),
    /// Lossy by design: a technique giving up exactness (fewer rays, fixed steps, another
    /// filter or pattern than the reference's).
    Design,
}

impl Loss {
    /// The difference in rounding steps it allows on `device` (as a placement's key names it):
    /// the bound stated there; `None` where it states rounding but no bound there, or states
    /// no rounding (exact, both).
    pub fn bound_on(&self, device: &str) -> Option<u64> {
        let Loss::Rounding(bounds) = self else { return None };
        bounds.iter().find(|(d, _)| *d == device).map(|(_, n)| *n)
    }
    /// The most rounding steps it may lose on `device`, as far as it states: its bound there
    /// ([`Loss::bound_on`]); where it states rounding but no bound there, the largest it states
    /// anywhere; 0 where it states no rounding.
    pub(crate) fn rounding_on(&self, device: &str) -> u64 {
        let Loss::Rounding(bounds) = self else { return 0 };
        self.bound_on(device).or_else(|| bounds.iter().map(|(_, n)| *n).max()).unwrap_or(0)
    }
}

/// Corner cases (= edge cases): inputs on which several answers are each right by some policy
/// (a ray starting on a face two cells share, two hits of equal distance). A technique decides
/// its own policy and states it; a reference of its type decides every policy stated, and the
/// checks set it to the technique's ([`crate::check`]).
#[derive(Clone, Debug, Default)]
pub struct Cases {
    /// On a reference: each case it can decide, a knob of its own whose modes are the
    /// policies; the checks do not try them as ordinary modes.
    pub decides: Vec<Case>,
    /// On a reference with a case that has a free mode: which of the allowed answers it gives
    /// where cases are free.
    pub rank: Option<Rank>,
    /// On a technique: the mode it keeps of each case it states, by the case's name.
    pub keeps: Vec<Keeps>,
}

/// A reference's rank: with the cases left free set to their free modes ([`Case::any`]), it
/// gives of each element the answer of this rank among the distinct answers those cases allow
/// (the last of them where there are fewer); with no case free the rank changes nothing.
#[derive(Clone, Copy, Debug)]
pub struct Rank {
    /// The knob of the reference taking the rank: 0, 1, 2, ...
    pub knob: &'static str,
    /// The most distinct answers it gives of one element: at this rank none is new.
    pub most: usize,
}

/// A corner case a reference decides: knob `knob`, its modes the policies.
#[derive(Clone, Copy, Debug)]
pub struct Case {
    /// The knob of the reference deciding the case; its modes are the policies.
    pub knob: &'static str,
    /// Its free mode, if it has one: any of the answers the case allows. A value of the knob
    /// beside its modes (each of which decides the case): the reference gives them by rank
    /// ([`Cases::rank`]); an element equal to one of them is equal.
    pub any: Option<Mode>,
    /// Regions of values that exercise it, each of the type of a value the check makes (an
    /// input of the node, what a probe asks of an open output, or what an input is made from):
    /// the check also samples inside them, by providers and probes stating they can stay inside ([`Port::within`]).
    pub made: &'static [Region],
}

impl Case {
    /// A case stating nothing: no knob, no free mode, no regions (a declaration states what
    /// differs: `..Case::NONE`, or `..Default::default()` outside a constant).
    pub const NONE: Case = Case { knob: "", any: None, made: &[] };

    /// The regions of [`Case::made`] in which `c` is compared with `reference`, which states the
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

/// The mode a technique keeps of a case: the reference's knob `case` set to its mode `mode`
/// when the technique runs on one of `apis` (empty: every API).
#[derive(Clone, Copy, Debug)]
pub struct Keeps {
    /// The case, by the name of the reference's knob.
    pub case: &'static str,
    /// The mode of that case the technique keeps.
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
    /// no cases, no loss. A declaration states what differs from it (`..Component::new(doc, new)`).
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
