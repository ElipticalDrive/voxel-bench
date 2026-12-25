//! What an edge came out as, and the report of every edge.

use std::collections::HashSet;

use crate::{asynchronous, backend::Plan, structure::{EdgeSpec, BuiltStructure}, model::{Access, Read}};
use super::{Program, Source, engines::Engine, failure::{Invalid, invalid}, fuse::Refusals};

/// How an edge of the structure came out of compilation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EdgeHow {
    /// Its reader computes the value in place, calling the writer compiled in.
    Fused,
    /// Its value is stored and read; `.0` says why it is not fused.
    Stored(String),
    /// An open function, compiled into its caller (the caller's API compiles code together; a
    /// native one where the fusion rule's conditions for open functions hold).
    CompiledIn,
    /// An open function, called through its value at run time (a native caller); `.0` says why
    /// it is not compiled in, where its caller's API could compile it in (none: it cannot).
    Called(Option<String>),
    /// Marked `iterated`: stored, read in the next round of its cycle.
    Iterated,
    /// Marked `late`: stored, read in the next run.
    Late,
    /// Marked `async`: each value its producer (a part of its own) finishes, read in one
    /// run, at most `waiting` of them finished and not yet read (`None`: any number).
    Asynchronous {
        /// The edge's knob `waiting`.
        waiting: Option<u64>,
    },
}

crate::wire::wired! {
    /// An edge of the structure (`from -> to`, as written) and how it came out.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct EdgeShown {
        /// The edge, `A.x -> B.y`.
        pub edge: String,
        /// How it came out.
        pub how: EdgeHow,
        /// The gates on it, each as its knobs say, in the order what crosses passes them.
        pub gates: Vec<String>,
        /// For a gated plain edge when `Options::gates_async` is on: made asynchronous, or
        /// why it could not be.
        pub forced: Option<Result<(), String>>,
        /// An asynchronous edge from the caller's part into a producer: when `waiting` values wait
        /// untaken, the newest replaces the oldest, counted ([`Program::replaced`]).
        pub replaces: bool,
        /// For an asynchronous edge between two parts: how it came out within the one part its two
        /// ends are run as, being in lockstep, or why they run apart; none for any other edge.
        pub lockstep: Option<Result<EdgeHow, String>>,
        /// Observed under this name ([`Program::observe`]).
        pub observed: Option<String>,
        /// Per optional function of its type its reader uses ([`crate::Use`]), how it is given.
        pub functions: Vec<FnGiven>,
        /// The parts of its type its value holds ([`crate::Parts`]), by name.
        pub parts: Vec<&'static str>,
        /// The joining part whose joined value its reader reads by it, by name ([`crate::groups`]).
        pub joined: Option<String>,
    }
}

crate::wire::wired! {
    /// How an optional function of an edge's type is given to its reader.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct FnGiven {
        /// The function's name in its type.
        pub name: &'static str,
        /// How its reader gets it.
        pub how: Given,
    }
}

/// Which code an optional function of an edge's type comes to, chosen at compile time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Given {
    /// The provider offers it: its own, and the reader's code using it.
    Own,
    /// The provider does not offer it: the reader's code without it.
    Without,
    /// The provider does not offer it and the reader requires it: the type's adapter, built
    /// from the type's other functions, which costs (slower than a provider's own).
    Adapter,
}

impl std::fmt::Display for FnGiven {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let name = self.name;
        match self.how {
            Given::Own => write!(f, "`{name}` offered: the provider's own, the reader's code using it"),
            Given::Without => write!(f, "`{name}` not offered: the reader's code without it"),
            Given::Adapter => write!(
                f,
                "`{name}` not offered, required: its type's adapter, from the type's other functions (slower than a provider's own)"
            ),
        }
    }
}

impl std::fmt::Display for EdgeShown {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}: {}", self.edge, self.how)?;
        if self.replaces {
            write!(f, "; {REPLACES}")?;
        }
        if let Some(said) = self.lockstep_said() {
            write!(f, "; {said}")?;
        }
        for g in &self.functions {
            write!(f, "; {g}")?;
        }
        if !self.parts.is_empty() {
            write!(f, "; holds {}", self.parts.join(", "))?;
        }
        if let Some(join) = &self.joined {
            write!(f, "; joined by the {join}")?;
        }
        for g in &self.gates {
            write!(f, "; through {g}")?;
        }
        match &self.forced {
            Some(Ok(())) => write!(f, "; made asynchronous by the option")?,
            Some(Err(why)) => write!(f, "; not made asynchronous: {why}")?,
            None => {}
        }
        match &self.observed {
            Some(name) => write!(f, "; observed as `{name}`"),
            None => Ok(()),
        }
    }
}

/// What an asynchronous edge from the caller's part into a producer does with values left untaken.
pub const REPLACES: &str =
    "from the caller's run: when `waiting` values wait untaken, its newest replaces the oldest, the number replaced counted";

impl EdgeShown {
    /// Whether the two parts an asynchronous edge joins run as one, and how it came out there, or
    /// why not ([`EdgeShown::lockstep`]).
    pub fn lockstep_said(&self) -> Option<String> {
        Some(match self.lockstep.as_ref()? {
            Ok(how) => format!("in lockstep, one part with its writer: {how}"),
            Err(why) => format!("not one part with its writer: {why}"),
        })
    }
}

impl std::fmt::Display for EdgeHow {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            EdgeHow::Fused => write!(f, "fused"),
            EdgeHow::Stored(why) => write!(f, "stored ({why})"),
            EdgeHow::CompiledIn => write!(f, "compiled into its caller"),
            EdgeHow::Called(None) => write!(f, "called at run time"),
            EdgeHow::Called(Some(why)) => write!(f, "called at run time (not compiled in: {why})"),
            EdgeHow::Iterated => write!(f, "iterated, read in the next round"),
            EdgeHow::Late => write!(f, "late, read in the next run"),
            EdgeHow::Asynchronous { waiting } => write!(
                f,
                "asynchronous, each value read in the run it arrives, waiting={}",
                waiting.map_or("inf".into(), |n| n.to_string())
            ),
        }
    }
}

/// An edge of a structure and the input (node, input) it binds.
pub(super) type BoundEdge<'g> = (&'g EdgeSpec, (usize, usize));

/// The edges of `structure` bound, by the input each binds (`ends`).
pub(super) fn bound<'g>(structure: &'g BuiltStructure, ends: &[Option<(usize, usize)>]) -> Vec<BoundEdge<'g>> {
    structure.edges.iter().zip(ends).filter_map(|(e, end)| Some((e, (*end)?))).collect()
}

/// Refuses those of `edges` marked `fuse` or `apart` in vain, by how they came out
/// (`shown`, one per edge); `fuse`: whether fusion is on.
pub(super) fn check_marks(edges: &[BoundEdge], shown: &[EdgeShown], fuse: bool) -> Result<(), Vec<Invalid>> {
    let mut errors = vec![];
    for ((e, _), shown) in edges.iter().zip(shown) {
        match (&shown.how, e.fuse) {
            (EdgeHow::Stored(reason), Some(true)) if fuse => {
                errors.push(invalid(&shown.edge, format!("marked `fuse`, and it cannot be: {reason}")))
            }
            (EdgeHow::CompiledIn | EdgeHow::Called(_), Some(_)) => errors.push(invalid(
                &shown.edge,
                "marked `fuse` or `apart`, and it carries an open function, which always runs where its caller runs",
            )),
            _ => {}
        }
    }
    if errors.is_empty() { Ok(()) } else { Err(errors) }
}

/// How each of `edges` of `structure` came out (see [`EdgeHow`]).
pub(super) fn edge_report(
    plan: &Plan,
    engines: &[Engine],
    exec: &[Vec<usize>],
    structure: &BuiltStructure,
    edges: &[BoundEdge],
    inline: &HashSet<(usize, usize, usize)>,
    why: &Refusals,
) -> Vec<EdgeShown> {
    edges
        .iter()
        .map(|&(e, (n, input))| {
            let edge = structure.edge_said(e);
            let reads = plan.nodes[n].decl.functions.iter().flat_map(|f| &f.reads);
            let calls = reads.clone().any(|r| {
                *r == Read::Input {
                    input,
                    how: Access::Calls,
                }
            });
            let how = if e.iterated {
                EdgeHow::Iterated
            } else if e.late {
                EdgeHow::Late
            } else if e.asynchronous {
                let waiting = asynchronous::waiting(e).expect("checked when the structure was split");
                EdgeHow::Asynchronous { waiting }
            } else if let Some(reason) = why.get(&(n, input)).filter(|_| !calls) {
                EdgeHow::Stored(reason.clone())
            } else if !calls && inline.iter().any(|&(m, _, i)| (m, i) == (n, input)) {
                EdgeHow::Fused
            } else if calls {
                let compiled_in = inline.iter().any(|&(m, _, i)| (m, i) == (n, input));
                if !compiled_in && exec[n].iter().all(|&x| engines[x].facts.native) {
                    EdgeHow::Called(why.get(&(n, input)).cloned())
                } else {
                    EdgeHow::CompiledIn
                }
            } else {
                EdgeHow::Stored(format!(
                    "`{}` reads it other than at its own index",
                    plan.nodes[n].id
                ))
            };
            let port = &plan.nodes[n].decl.inputs[input];
            let offered = |name| plan.nodes[n].knobs.offered(input, name);
            let functions = port
                .uses
                .iter()
                .map(|&(name, how)| FnGiven {
                    name,
                    how: match how {
                        _ if offered(name) => Given::Own,
                        crate::Use::Chooses => Given::Without,
                        crate::Use::Requires => Given::Adapter,
                    },
                })
                .collect();
            let parts = plan.nodes[n].knobs.held_in.iter().filter(|&&(i, _)| i == input).map(|&(_, p)| p).collect();
            EdgeShown {
                edge,
                how,
                gates: vec![],
                forced: None,
                replaces: false,
                lockstep: None,
                observed: e.observe.clone(),
                functions,
                parts,
                joined: None,
            }
        })
        .collect()
}

impl Program {
    /// Every edge of the structure, in the structure's order, and how it came out: fused, stored
    /// (and why), or an open function compiled in or called.
    pub fn edges(&self) -> &[EdgeShown] {
        &self.edges
    }

    /// The edge shown that is made from edge `i` of the structure compiled, none where a feature
    /// its view does not request left it out (an edge of the structure is made at most once; an
    /// edge of a type of members once per member held, the first of them given:
    /// [`crate::members`]).
    pub fn edge_shown(&self, i: usize) -> Option<&EdgeShown> {
        self.edges.iter().zip(&self.edge_of).find(|(_, o)| **o == i).map(|(e, _)| e)
    }

    /// Per edge shown ([`Program::edges`]), the edge of the structure compiled it is made from,
    /// `A.x -> B.y`.
    pub fn made_from(&self) -> Vec<String> {
        let Source::BuiltStructure(structure) = &self.source else { return vec![] };
        let of = |i: &usize| format!("{} -> {}", structure.edges[*i].from, structure.edges[*i].to);
        self.edge_of.iter().map(of).collect()
    }

    /// What it observes: per edge made observed, the name it is observed under and the edge of
    /// the structure compiled it is made from, `A.x -> B.y`.
    pub fn observed(&self) -> Vec<(String, String)> {
        self.edges.iter().zip(self.made_from()).filter_map(|(e, of)| Some((e.observed.clone()?, of))).collect()
    }
}
