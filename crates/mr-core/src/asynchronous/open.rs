//! Open functions over an asynchronous edge: the nodes they are made over, as the reading program
//! makes them again.
use std::collections::HashMap;

use crate::{Component, Domain, Library, Port, gate::Gate, graph::{EdgeSpec, End, Graph, NodeSpec}};

/// What a source hands on for one output read asynchronously: the stored form of one of its
/// program's outputs (by name; an observed edge's: the observation's), or, for open functions,
/// the state words of the nodes they are made over (the source and every node they call, in
/// [`Called`] order, by id), then the stored words of the values they read (node id, input),
/// and the knobs those nodes' state was made with (see [`Program::closure_words`]).
#[derive(Clone)]
pub(crate) enum Gift {
    Stored(String),
    Open(Vec<String>, Vec<(String, usize)>, Vec<(String, usize)>),
}

/// A node of those open functions handed between programs are made over, as the program
/// reading them makes it again ([`closure`]): its id where it runs, its component and knobs,
/// per input it calls, the node (index among them) and output called, and per input holding a
/// stored value its open functions read, which value (numbered over all the nodes, each value
/// once: [`values`]); and the outputs of it called through a late or asynchronous edge, which
/// hold their type's empty value where that edge has none ([`empties`]).
#[derive(Clone)]
pub(crate) struct Called {
    pub(crate) id: String,
    /// The graph's node it is (made again or not).
    pub(crate) origin: String,
    pub(crate) component: String,
    pub(crate) knobs: Vec<(String, f64)>,
    /// The features it is made without.
    pub(crate) without: Vec<&'static str>,
    pub(crate) calls: Vec<(usize, usize, usize)>,
    pub(crate) reads: Vec<(usize, usize)>,
    pub(crate) empties: Vec<usize>,
    /// What its ports hold of their types' parts ([`crate::parts`]).
    pub(crate) held: crate::parts::Held,
}

/// Why open functions (`how`: carried or handed so, `to`: crossing or handed so) cannot read
/// input `port` of node `id`, whose words cross beside their state: it has no stored form.
pub(crate) fn stored_beside(port: &Port, id: &str, (how, to): (&str, &str)) -> Result<(), String> {
    port.stored.map(|_| ()).ok_or_else(|| format!(
        "mismatched types: open functions {how} read {}, which has no stored form to {to} beside their state ({id}.{})",
        port.category_name(), port.name
    ))
}

/// The outputs of the nodes made over `called` that may hold their type's empty value (node
/// id, output): whether each does crosses after the stored values' words.
pub(crate) fn empties(called: &[Called]) -> Vec<(String, usize)> {
    called.iter().flat_map(|c| c.empties.iter().map(|&o| (c.id.clone(), o))).collect()
}

/// The stored values the open functions made over `called` read, each once, as the node (id)
/// and input that read it first: whose words cross after the nodes'.
pub(crate) fn values(called: &[Called]) -> Vec<(String, usize)> {
    let mut out: Vec<Option<(String, usize)>> = vec![];
    for c in called {
        for &(input, v) in &c.reads {
            if out.len() <= v {
                out.resize(v + 1, None);
            }
            out[v].get_or_insert_with(|| (c.id.clone(), input));
        }
    }
    out.into_iter().map(|v| v.expect("every value numbered is read")).collect()
}

/// What open functions handed between programs are made over.
#[derive(Clone)]
pub(crate) struct HandedClosure {
    /// Their node, then every node they call, at any depth ([`closure`]).
    pub(crate) nodes: Vec<Called>,
    /// The output of the first one (its index) they are the value of.
    pub(crate) output: usize,
}

impl HandedClosure {
    /// What a source hands on for them.
    pub(super) fn gift(&self) -> Gift {
        Gift::Open(self.nodes.iter().map(|n| n.id.clone()).collect(), values(&self.nodes), empties(&self.nodes))
    }
}

/// The node of `graph` whose output `end` hands on, across any gates, and that output's index.
fn source_of<'a>(
    graph: &'a Graph,
    component: &dyn Fn(&NodeSpec) -> Option<Component>,
    at: &dyn Fn(&End) -> Option<usize>,
    gates: &[Gate],
    mut end: &'a End,
) -> Result<(usize, usize), String> {
    while let Some(g) = gates.iter().find(|g| g.node == end.node) {
        end = &graph.edges.iter().find(|e| e.to.node == g.node).ok_or(format!("nothing reaches {}", g.node))?.from;
    }
    let n = at(end).ok_or(format!("no node `{}`", end.node))?;
    let decl = component(&graph.nodes[n]).ok_or(format!("no component `{}` in the library", graph.nodes[n].component))?;
    let output = decl.outputs.iter().position(|o| o.name == end.port).ok_or(format!("no output `{}`", end.port))?;
    Ok((n, output))
}

/// What the open functions output `end` gives are made over ([`closure`]).
pub(super) fn closure_of(
    lib: &Library,
    graph: &Graph,
    component: &dyn Fn(&NodeSpec) -> Option<Component>,
    at: &dyn Fn(&End) -> Option<usize>,
    gates: &[Gate],
    arrives: &dyn Fn(usize) -> bool,
    end: &End,
) -> Result<HandedClosure, String> {
    let (_, output) = source_of(graph, component, at, gates, end)?;
    let f = at(end).ok_or(format!("no node `{}`", end.node))?;
    Ok(HandedClosure { nodes: closure(lib, graph, component, at, gates, arrives, f)?, output })
}

/// The nodes the open functions of node `f` of `graph` are made over: `f` first, then every
/// node they call, at any depth, each once; or why they cannot be handed between programs.
/// Open functions that crossed a gate are made over the nodes made again on its far side
/// ([`gate::across`]): those of the open functions it carries. Open functions called through
/// a late edge are made over the nodes made again as their source's ended the run before
/// ([`crate::compile::late_id`]); through an asynchronous edge (`arrives`: by its index, one
/// its reader's program takes from another), over the nodes made again as they arrived
/// ([`crate::compile::arrived_id`]); either may hold its type's empty value ([`Called::empties`]).
fn closure(
    lib: &Library,
    graph: &Graph,
    component: &dyn Fn(&NodeSpec) -> Option<Component>,
    at: &dyn Fn(&End) -> Option<usize>,
    gates: &[Gate],
    arrives: &dyn Fn(usize) -> bool,
    f: usize,
) -> Result<Vec<Called>, String> {
    let mut called = vec![];
    visit(lib, graph, component, at, gates, arrives, (f, Made::Itself), &mut called, &mut HashMap::new(), &mut vec![])?;
    Ok(called)
}

/// Which nodes made over a node's open functions: its own, or those made again as it ended
/// the run before or as it arrived.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Made {
    Itself,
    Late,
    Arrived,
}

/// How the nodes made over open functions coming through edge `e` (index `j`) are made:
/// through a late edge (an asynchronous one within a program is late there), as the program
/// holds them for its source; through one arriving (`arrives`), as they arrived.
fn made_through(e: &EdgeSpec, j: usize, arrives: &dyn Fn(usize) -> bool) -> Made {
    match (e.asynchronous && arrives(j), e.late || e.asynchronous) {
        (true, _) => Made::Arrived,
        (false, true) => Made::Late,
        _ => Made::Itself,
    }
}

/// Appends `made` (a closure of its own) to `called`, each id renamed by `id`, the values it
/// reads each its own (`read`); returns the place of its first node.
fn append(called: &mut Vec<Called>, read: &mut Vec<Option<End>>, made: Vec<Called>, id: impl Fn(&str) -> String) -> usize {
    let (first, before) = (called.len(), read.len());
    read.extend(std::iter::repeat_n(None, values(&made).len()));
    called.extend(made.into_iter().map(|c| Called {
        id: id(&c.id),
        calls: c.calls.iter().map(|&(i, k, o)| (i, first + k, o)).collect(),
        reads: c.reads.iter().map(|&(i, v)| (i, before + v)).collect(),
        ..c
    }));
    first
}

/// Adds node `n.0` (made as `n.1` says) and every node its open functions call to `called`
/// (once each, `index`: per node and how it is made, its place there; `read`: per stored value
/// read so far, the output it comes from, or `None` for one read past a gate or late or as it
/// arrived); returns its place.
#[allow(clippy::too_many_arguments)]
fn visit(
    lib: &Library,
    graph: &Graph,
    component: &dyn Fn(&NodeSpec) -> Option<Component>,
    at: &dyn Fn(&End) -> Option<usize>,
    gates: &[Gate],
    arrives: &dyn Fn(usize) -> bool,
    (n, how): (usize, Made),
    called: &mut Vec<Called>,
    index: &mut HashMap<(usize, Made), usize>,
    read: &mut Vec<Option<End>>,
) -> Result<usize, String> {
    if let Some(&k) = index.get(&(n, how)) {
        return Ok(k);
    }
    let spec = &graph.nodes[n];
    if how != Made::Itself {
        // The nodes made again over what its program holds for it: the state it ended the
        // run before with, or the state that arrived.
        let made = closure(lib, graph, component, at, gates, arrives, n)?;
        let first = match how {
            Made::Late => append(called, read, made, crate::compile::late_id),
            _ => append(called, read, made, crate::compile::arrived_id),
        };
        index.insert((n, how), first);
        return Ok(first);
    }
    if gates.iter().any(|g| g.node == spec.id) {
        // The nodes made again across the gate, over what crossed it: what reached it, made as
        // the edge into it says (an asynchronous one from another program: as they arrived).
        let (j, into) = graph.edges.iter().enumerate().find(|(_, e)| e.to.node == spec.id).ok_or(format!("nothing reaches {}", spec.id))?;
        let source = at(&into.from).ok_or(format!("no node `{}`", into.from.node))?;
        let through = made_through(into, j, arrives);
        let mut made = vec![];
        visit(lib, graph, component, at, gates, arrives, (source, through), &mut made, &mut HashMap::new(), &mut vec![])?;
        if through != Made::Itself {
            let (_, port) = source_of(graph, component, at, gates, &into.from)?;
            made[0].empties.push(port);
        }
        let first = append(called, read, made, |id| crate::gate::across(id, &spec.id));
        index.insert((n, how), first);
        return Ok(first);
    }
    let decl = component(spec).ok_or(format!("no component `{}` in the library", spec.component))?;
    let (decl, ..) = crate::features::strip(decl, &graph.without(&spec.id));
    let k = called.len();
    index.insert((n, how), k);
    called.push(Called {
        id: spec.id.clone(),
        origin: spec.id.clone(),
        component: spec.component.clone(),
        knobs: spec.knobs.clone(),
        without: graph.without(&spec.id),
        calls: vec![],
        reads: vec![],
        empties: vec![],
        held: graph.held(&spec.id),
    });
    let mut calls: Vec<(usize, usize, usize)> = vec![];
    let mut reads: Vec<(usize, usize)> = vec![];
    for g in decl.functions.iter().filter(|g| g.domain == Domain::Open) {
        for r in &g.reads {
            let crate::Read::Input { input, how } = *r else { continue };
            let name = decl.inputs[input].name;
            let into = |e: &EdgeSpec| e.to.node == spec.id && e.to.port == name && !graph.refused.contains(&e.to);
            let Some((j, e)) = graph.edges.iter().enumerate().find(|(_, e)| into(e)) else { continue };
            if how != crate::Access::Calls {
                // A stored value: its words cross beside the nodes', once however many read it.
                stored_beside(&decl.inputs[input], &spec.id, ("handed between programs", "hand"))?;
                if !reads.iter().any(|r| r.0 == input) {
                    let v = read.iter().position(|r| r.as_ref() == Some(&e.from)).unwrap_or_else(|| {
                        read.push(Some(e.from.clone()));
                        read.len() - 1
                    });
                    reads.push((input, v));
                }
                continue;
            }
            let Some(p) = at(&e.from) else { continue };
            // Across gates, the output called is their source's.
            let (_, port) = source_of(graph, component, at, gates, &e.from)?;
            let made = made_through(e, j, arrives);
            let to = visit(lib, graph, component, at, gates, arrives, (p, made), called, index, read)?;
            if made != Made::Itself && !called[to].empties.contains(&port) {
                called[to].empties.push(port);
            }
            if !calls.iter().any(|c| c.0 == input) {
                calls.push((input, to, port));
            }
        }
    }
    called[k].calls = calls;
    called[k].reads = reads;
    Ok(k)
}

/// What a source hands on per output: open functions as the state words of `closures`' nodes,
/// any other output as the program's output `name` gives it its port's name.
pub(super) fn gifts(ports: &[Port], closures: &[Option<HandedClosure>], name: impl Fn(&str) -> String) -> Vec<Gift> {
    ports
        .iter()
        .zip(closures)
        .map(|(p, c)| match c {
            Some(c) => c.gift(),
            None => Gift::Stored(name(p.name)),
        })
        .collect()
}
