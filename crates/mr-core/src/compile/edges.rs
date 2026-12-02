//! What an edge came out as, and the report of every edge.

use std::collections::{HashMap, HashSet};

use crate::{asynchronous, backend::Plan, graph::{End, Graph}, model::{Access, Read}};
use super::{Program, engines::Engine, failure::{Invalid, invalid}, fuse::Refusals};

/// How an edge of the graph came out of compilation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EdgeHow {
    /// Its reader computes the value in place, calling the writer compiled in.
    Fused,
    /// Its value is stored and read; `.0` says why it is not fused.
    Stored(String),
    /// An open function, compiled into its caller (the caller's API compiles code together).
    CompiledIn,
    /// An open function, called through its value at run time (a native caller).
    Called,
    /// Marked `iterated`: stored, read in the next round of its cycle.
    Iterated,
    /// Marked `late`: stored, read in the next frame.
    Late,
    /// Marked `async`: each value its producer (on a thread of its own) finishes, read in one
    /// frame, at most `waiting` of them finished and not yet read (`None`: any number).
    Asynchronous { waiting: Option<u64> },
}

/// An edge of the graph (`from -> to`, as written) and how it came out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EdgeShown {
    /// The edge, `A.x -> B.y`.
    pub edge: String,
    /// How it came out.
    pub how: EdgeHow,
    /// The gates on it, each as its knobs say, in the order what crosses passes them.
    pub gates: Vec<String>,
    /// For a gated in-frame edge when `Options::gates_async` is on: made asynchronous, or
    /// why it could not be.
    pub forced: Option<Result<(), String>>,
    /// An asynchronous edge from the frame into a producer: when `waiting` values wait
    /// untaken, the frame's newest replaces the oldest, counted ([`Program::replaced`]).
    pub replaces: bool,
    /// Observed under this name ([`Program::observe`]).
    pub observed: Option<String>,
    /// Per optional function of its type its reader uses ([`crate::Use`]), how it is given.
    pub functions: Vec<FnGiven>,
    /// The parts of its type its value holds ([`crate::Parts`]), by name.
    pub parts: Vec<&'static str>,
}

/// How an optional function of an edge's type is given to its reader.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FnGiven {
    /// The function's name in its type.
    pub name: &'static str,
    /// How its reader gets it.
    pub how: Given,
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
        self.how_shown(f)?;
        if self.replaces {
            write!(f, "; {REPLACES}")?;
        }
        for g in &self.functions {
            write!(f, "; {g}")?;
        }
        if !self.parts.is_empty() {
            write!(f, "; holds {}", self.parts.join(", "))?;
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

/// What an asynchronous edge from the frame into a producer does with values left untaken.
pub const REPLACES: &str =
    "from the frame: when `waiting` values wait untaken, its newest replaces the oldest, the number replaced counted";

impl EdgeShown {
    /// The edge and how it came out, without what else is shown of it.
    fn how_shown(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match &self.how {
            EdgeHow::Fused => write!(f, "{}: fused", self.edge),
            EdgeHow::Stored(why) => write!(f, "{}: stored ({why})", self.edge),
            EdgeHow::CompiledIn => write!(f, "{}: compiled into its caller", self.edge),
            EdgeHow::Called => write!(f, "{}: called at run time", self.edge),
            EdgeHow::Iterated => write!(f, "{}: iterated, read in the next round", self.edge),
            EdgeHow::Late => write!(f, "{}: late, read in the next frame", self.edge),
            EdgeHow::Asynchronous { waiting } => write!(
                f,
                "{}: asynchronous, each value read in the frame it arrives, waiting={}",
                self.edge,
                waiting.map_or("inf".into(), |n| n.to_string())
            ),
        }
    }
}

/// Refuses the edges of `graph` marked `fuse` or `apart` in vain, by how they came out
/// (`shown`, one per edge); `fuse`: whether fusion is on.
pub(super) fn check_marks(graph: &Graph, shown: &[EdgeShown], fuse: bool) -> Result<(), Vec<Invalid>> {
    let mut errors = vec![];
    for (e, shown) in graph.edges.iter().zip(shown) {
        match (&shown.how, e.fuse) {
            (EdgeHow::Stored(reason), Some(true)) if fuse => {
                errors.push(invalid(&shown.edge, format!("marked `fuse`, and it cannot be: {reason}")))
            }
            (EdgeHow::CompiledIn | EdgeHow::Called, Some(_)) => errors.push(invalid(
                &shown.edge,
                "marked `fuse` or `apart`, and it carries an open function, which always runs where its caller runs",
            )),
            _ => {}
        }
    }
    if errors.is_empty() { Ok(()) } else { Err(errors) }
}

/// Puts the edges shown, gathered from the parts a graph was split into, in the graph's order.
pub(super) fn in_graph_order(edges: &mut Vec<EdgeShown>, graph: &Graph) {
    let mut gathered = std::mem::take(edges);
    for e in &graph.edges {
        let shown = format!("{} -> {}", e.from, e.to);
        if let Some(k) = gathered.iter().position(|s| s.edge == shown) {
            edges.push(gathered.remove(k));
        }
    }
}

/// Per edge shown, the index of the edge of `graph` it is made from: `featured` is `graph`
/// with its nodes made once per way (`origins` names the node each copy copies).
pub(super) fn edge_origins(shown: &[EdgeShown], graph: &Graph, featured: &Graph, origins: &HashMap<String, String>) -> Vec<Option<usize>> {
    let original = |end: &End| format!("{}.{}", origins.get(&end.node).unwrap_or(&end.node), end.port);
    let text = |e: &crate::graph::EdgeSpec| format!("{} -> {}", e.from, e.to);
    let from: HashMap<String, usize> = featured
        .edges
        .iter()
        .filter_map(|e| {
            let key = format!("{} -> {}", original(&e.from), original(&e.to));
            graph.edges.iter().position(|g| text(g) == key).map(|i| (text(e), i))
        })
        .collect();
    shown.iter().map(|s| from.get(&s.edge).copied()).collect()
}

/// How each edge of `graph` came out (see [`EdgeHow`]); `ends` gives the input each binds.
pub(super) fn edge_report(
    plan: &Plan,
    engines: &[Engine],
    exec: &[Vec<usize>],
    graph: &Graph,
    ends: &[Option<(usize, usize)>],
    inline: &HashSet<(usize, usize, usize)>,
    why: &Refusals,
) -> Vec<EdgeShown> {
    graph
        .edges
        .iter()
        .zip(ends)
        .map(|(e, end)| {
            let edge = format!("{} -> {}", e.from, e.to);
            let (n, input) = end.expect("every edge is bound once the graph compiles this far");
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
                let waiting = asynchronous::waiting(e).expect("checked when the graph was split");
                EdgeHow::Asynchronous { waiting }
            } else if let Some(reason) = why.get(&(n, input)) {
                EdgeHow::Stored(reason.clone())
            } else if inline.iter().any(|&(m, _, i)| (m, i) == (n, input)) {
                EdgeHow::Fused
            } else if calls {
                if exec[n].iter().all(|&x| engines[x].facts.native) {
                    EdgeHow::Called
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
                observed: e.observe.clone(),
                functions,
                parts,
            }
        })
        .collect()
}

impl Program {
    /// Every edge of the graph, in the graph's order, and how it came out: fused, stored (and
    /// why), or an open function compiled in or called.
    pub fn edges(&self) -> &[EdgeShown] {
        &self.edges
    }

    /// The edges shown that are made from edge `i` of the graph compiled: one, one per copy
    /// of its reader when that is made once per way, none when a feature left it out.
    pub fn edges_of(&self, i: usize) -> impl Iterator<Item = &EdgeShown> {
        self.edges.iter().zip(&self.edge_of).filter(move |(_, o)| **o == Some(i)).map(|(e, _)| e)
    }
}
