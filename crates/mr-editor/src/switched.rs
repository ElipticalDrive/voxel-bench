//! The features only values nobody sees use, switched off in what runs.
//!
//! What a frame computes is narrowed to the values shown ([`crate::session::Session::show`]), but
//! a value they share with a hidden one still holds what only the hidden one reads. So a feature
//! a view requests that some value a program gives uses and another does not
//! ([`mr_core::features::used`]) is stated switchable ([`mr_core::compile::SWITCHABLE`]) in the
//! structure given to the running program, and switched off there while no value shown uses it: once
//! the program computes the values shown and no other, so one hidden for a moment costs nothing; on
//! again at once when one is shown. A program giving one value states none and pays nothing.
//!
//! This is laid over what is run alone ([`Switched::over`]): the document, and what the user set
//! ([`crate::boundary::Around`]), hold the user's own choice, and a feature not requested is never
//! switched here. A doubt leaves a feature on, and one the program states switchable itself is its
//! own to switch.
use mr_core::{BuiltStructure, Library, Options, Program, compile::SWITCHABLE, features::{self, Supported}, structure::End};

use crate::describe::Described;

/// A feature a view requests: the input node, the feature.
pub type Requested = (String, &'static str);

/// What is laid over the structure run.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Laid {
    /// The features stated switchable.
    pub stated: Vec<Requested>,
    /// Those of them switched off.
    pub off: Vec<Requested>,
}

/// `graph` with the knob of each of `off` at 0.
fn without(graph: &BuiltStructure, off: &[Requested]) -> BuiltStructure {
    let mut g = graph.clone();
    off.iter().for_each(|f| set(&mut g, &f.0, f.1, 0.0));
    g
}

/// Field `field` of input node `input` of `g` is `value`.
fn set(g: &mut BuiltStructure, input: &str, field: &str, value: f64) {
    if let Some(i) = g.inputs.iter_mut().find(|i| i.name == input) {
        i.fields.retain(|f| f.0 != field);
        i.fields.push((field.into(), value));
    }
}

/// The features `graph` states switchable: input node, knob.
pub(crate) fn stated(graph: &BuiltStructure) -> Vec<(&str, &str)> {
    let of = |f: &'_ (String, f64)| f.1 == 1.0 && f.0.starts_with(SWITCHABLE);
    graph.inputs.iter().flat_map(|i| i.fields.iter().filter(|f| of(f)).map(|f| (i.name.as_str(), f.0.as_str()))).collect()
}

impl Laid {
    /// `graph` as it is run.
    pub fn over(&self, graph: &BuiltStructure) -> BuiltStructure {
        let mut g = without(graph, &self.off);
        self.stated.iter().for_each(|f| set(&mut g, &f.0, &format!("{SWITCHABLE}{}", f.1), 1.0));
        g
    }

    /// `graph`, laid over, as the user has it.
    pub(crate) fn under(&self, graph: &BuiltStructure) -> BuiltStructure {
        let mut g = graph.clone();
        self.off.iter().for_each(|f| set(&mut g, &f.0, f.1, 1.0));
        for (input, feature) in &self.stated {
            let i = g.inputs.iter_mut().filter(|i| i.name == *input);
            i.for_each(|i| i.fields.retain(|f| f.0.strip_prefix(SWITCHABLE) != Some(feature)));
        }
        g
    }

    /// Of the features the views feeding output `of` request, those switched off.
    pub fn off<'a>(&'a self, of: &'a Supported) -> impl Iterator<Item = &'a Requested> {
        self.off.iter().filter(|f| of.views.contains(&f.0))
    }

    /// The features output `of` leaves out that its views do not request.
    pub fn left_out(&self, of: &Supported) -> Vec<&'static str> {
        of.left_out.iter().copied().filter(|l| !self.off(of).any(|f| f.1 == *l)).collect()
    }

    /// What there is to tell of the features `of` is made without ([`Supported::notice`]), but
    /// for those stated: the user requests them, whatever ran as this was said.
    pub(crate) fn notice(&self, of: &Supported) -> Option<String> {
        let mine = |l: &&str| self.stated.iter().any(|f| of.views.contains(&f.0) && f.1 == *l);
        let left_out = of.left_out.iter().copied().filter(|l| !mine(l)).collect();
        Supported { left_out, ..of.clone() }.notice()
    }
}

/// What is laid over one program's structure, and what it was found from.
#[derive(Default)]
pub struct Switched {
    pub laid: Laid,
    /// The document's change last looked at.
    version: Option<u64>,
    /// The structure looked at, but for the knobs no feature is, and the options it runs with.
    of: Option<(BuiltStructure, Options)>,
    /// Per value the program gives, where it comes from and the features it uses (`None`:
    /// unknown, so all).
    uses: Vec<(End, Option<Vec<Requested>>)>,
}

impl Switched {
    /// Looks at `graph`, the document's change `version`, with the library it is compiled with
    /// and the options it runs with, and at the values shown (`None`: all). `settled`: the program
    /// computes these and no other. Whether what is run is to be given anew for it.
    pub fn look(&mut self, (version, graph): (u64, &BuiltStructure), (library, lib, options): (&Described, &Library, Options), shown: Option<&[End]>, settled: bool) -> bool {
        let edited = self.version.replace(version) != Some(version);
        if edited || self.of.as_ref().is_some_and(|o| o.1 != options) {
            let mut bare = graph.clone();
            bare.nodes.iter_mut().for_each(|n| n.knobs.clear());
            for i in &mut bare.inputs {
                let features = library.stated(&i.ty);
                i.fields.retain(|f| features.contains(&f.0.strip_prefix(SWITCHABLE).unwrap_or(&f.0)));
            }
            let of = Some((bare, options));
            if self.of != of {
                self.of = of;
                self.uses = uses(graph, lib);
                self.laid.stated = switchable(graph, lib, options, &self.uses);
            }
        }
        let used = |f: &Requested| {
            let uses = |end: &End| self.uses.iter().find(|u| u.0 == *end).and_then(|u| u.1.as_ref()).is_none_or(|u| u.contains(f));
            shown.is_none_or(|s| s.iter().any(uses))
        };
        let keeps = |f: &&Requested| !used(f) && (settled || self.laid.off.contains(f));
        let mut off: Vec<Requested> = self.laid.stated.iter().filter(keeps).cloned().collect();
        let differs = off != self.laid.off;
        // Each program one switch away is compiled too: where one would be refused, all stay on.
        if (differs || edited) && off.len() > 1 && !runs_without(graph, lib, options, &self.laid.stated, &off) {
            off.clear();
        }
        let changed = off != self.laid.off || edited && !self.laid.stated.is_empty();
        self.laid.off = off;
        changed
    }
}

/// Per value `graph` gives (an output, an edge observed) the features it uses, where there are
/// several.
fn uses(graph: &BuiltStructure, lib: &Library) -> Vec<(End, Option<Vec<Requested>>)> {
    let observed = graph.edges.iter().filter(|e| e.observe.is_some()).map(|e| &e.from);
    let mut ends: Vec<&End> = vec![];
    for e in graph.outputs.iter().map(|o| &o.1).chain(observed) {
        if !ends.contains(&e) {
            ends.push(e);
        }
    }
    if ends.len() < 2 {
        return vec![];
    }
    ends.into_iter().map(|e| (e.clone(), features::used(graph, lib, std::slice::from_ref(e)))).collect()
}

/// The features to state switchable: one value uses it, another does not, and `graph` without it
/// is not refused.
fn switchable(graph: &BuiltStructure, lib: &Library, options: Options, uses: &[(End, Option<Vec<Requested>>)]) -> Vec<Requested> {
    let mut out: Vec<Requested> = vec![];
    let own = stated(graph);
    for f in uses.iter().filter_map(|u| u.1.as_ref()).flatten() {
        let spared = uses.iter().any(|u| u.1.as_ref().is_some_and(|u| !u.contains(f)));
        let theirs = own.iter().any(|o| o.0 == f.0 && o.1.strip_prefix(SWITCHABLE) == Some(f.1));
        if spared && !theirs && !out.contains(f) && Program::refused(&without(graph, std::slice::from_ref(f)), lib, options).is_empty() {
            out.push(f.clone());
        }
    }
    out
}

/// Whether `graph` is not refused without `off`, nor with one of `stated` switched from there.
fn runs_without(graph: &BuiltStructure, lib: &Library, options: Options, stated: &[Requested], off: &[Requested]) -> bool {
    let near = stated.iter().map(|f| match off.contains(f) {
        true => off.iter().filter(|o| *o != f).cloned().collect::<Vec<_>>(),
        false => off.iter().chain([f]).cloned().collect(),
    });
    std::iter::once(off.to_vec()).chain(near).all(|off| Program::refused(&without(graph, &off), lib, options).is_empty())
}
