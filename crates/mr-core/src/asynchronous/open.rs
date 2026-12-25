//! Open functions over an asynchronous edge: the nodes they are made over, as the reading program
//! makes them again.
use std::collections::HashMap;

use crate::{Domain, Port, structure::{BuiltStructure, EdgeSpec, End}, wire};
use super::whole::Whole;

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

impl Gift {
    /// The output whose stored form it is, if it is one.
    pub(crate) fn stored(&self) -> Option<&String> {
        match self {
            Gift::Stored(name) => Some(name),
            Gift::Open(..) => None,
        }
    }
}

/// A node of those open functions handed between programs are made over, as the program
/// reading them makes it again ([`closure`]): its id where it runs, its component and knobs,
/// per input it calls, the node (index among them) and output called, and per input holding a
/// stored value its open functions read, which value (numbered over all the nodes, each value
/// once: [`values`]); and the outputs of it called through a late or asynchronous edge, which
/// hold their type's empty value where that edge has none ([`empties`]).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Called {
    pub(crate) id: String,
    /// The structure's node it is (made again or not).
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
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct HandedClosure {
    /// Their node, then every node they call, at any depth ([`closure`]).
    pub(crate) nodes: Vec<Called>,
    /// The output of the first one (its index) they are the value of.
    pub(crate) output: usize,
}

impl HandedClosure {
    /// What a source hands on for them.
    pub(crate) fn gift(&self) -> Gift {
        Gift::Open(self.nodes.iter().map(|n| n.id.clone()).collect(), values(&self.nodes), empties(&self.nodes))
    }

    /// Itself, the nodes it is made over named as `id` names them where its source holds them.
    pub(crate) fn named(mut self, id: impl Fn(&str) -> String) -> HandedClosure {
        self.nodes.iter_mut().for_each(|n| n.id = id(&n.id));
        self
    }

    /// Itself in a message to another machine, field by field.
    pub(crate) fn put(&self, m: wire::Out) -> wire::Out {
        let pairs = |m: wire::Out, l: &[(usize, usize)]| l.iter().fold(m.u64(l.len() as u64), |m, p| m.u64(p.0 as u64).u64(p.1 as u64));
        let bits = |m: wire::Out, l: &[(&'static str, u32)]| l.iter().fold(m.u64(l.len() as u64), |m, p| m.str(p.0).u32(p.1));
        self.nodes.iter().fold(m.u64(self.output as u64).u64(self.nodes.len() as u64), |m, c| {
            let m = m.str(&c.id).str(&c.origin).str(&c.component);
            let m = c.knobs.iter().fold(m.u64(c.knobs.len() as u64), |m, k| m.str(&k.0).f64(k.1));
            let m = c.without.iter().fold(m.u64(c.without.len() as u64), |m, f| m.str(f));
            let m = c.calls.iter().fold(m.u64(c.calls.len() as u64), |m, x| m.u64(x.0 as u64).u64(x.1 as u64).u64(x.2 as u64));
            let m = pairs(m, &c.reads);
            let m = c.empties.iter().fold(m.u64(c.empties.len() as u64), |m, o| m.u64(*o as u64));
            let m = bits(bits(m, &c.held.inputs), &c.held.outputs);
            c.held.knobs.iter().fold(m.u64(c.held.knobs.len() as u64), |m, k| m.str(k.0).f64(k.1))
        })
    }

    /// What [`HandedClosure::put`] wrote.
    pub(crate) fn take(m: &mut wire::In) -> std::io::Result<HandedClosure> {
        fn list<T>(m: &mut wire::In, one: impl Fn(&mut wire::In) -> std::io::Result<T>) -> std::io::Result<Vec<T>> {
            (0..m.u64()?).map(|_| one(m)).collect()
        }
        let n = |m: &mut wire::In| m.u64().map(|v| v as usize);
        let output = n(m)?;
        let nodes = list(m, |m| {
            Ok(Called {
                id: m.str()?,
                origin: m.str()?,
                component: m.str()?,
                knobs: list(m, |m| Ok((m.str()?, m.f64()?)))?,
                without: list(m, wire::In::name)?,
                calls: list(m, |m| Ok((n(m)?, n(m)?, n(m)?)))?,
                reads: list(m, |m| Ok((n(m)?, n(m)?)))?,
                empties: list(m, n)?,
                held: crate::parts::Held {
                    inputs: list(m, |m| Ok((m.name()?, m.u32()?)))?,
                    outputs: list(m, |m| Ok((m.name()?, m.u32()?)))?,
                    knobs: list(m, |m| Ok((m.name()?, m.f64()?)))?,
                },
            })
        })?;
        Ok(HandedClosure { nodes, output })
    }
}

/// What the open functions output `end` of `structure` gives are made over ([`closure`]), no gate
/// of it stood on its edges yet and nothing arriving: of open functions between machines
/// ([`crate::far`]), which call through plain edges alone.
pub(crate) fn handed(structure: &BuiltStructure, lib: &crate::Library, inputs: &[crate::input::Input], end: &End) -> Result<HandedClosure, String> {
    closure_of(&Whole::new(structure, lib, &[], inputs), &|_| false, end)
}

/// The node of the structure whose output `end` hands on, across any gates, and that output's
/// index.
fn source_of<'a>(whole: &Whole<'a>, mut end: &'a End) -> Result<(usize, usize), String> {
    let structure = whole.structure;
    while let Some(g) = whole.gates.iter().find(|g| g.node == end.node) {
        end = &structure.edges.iter().find(|e| e.to.node == g.node).ok_or(format!("nothing reaches {}", g.node))?.from;
    }
    let n = whole.at(end).ok_or(format!("no node `{}`", end.node))?;
    let decl = whole.component(&structure.nodes[n]).ok_or(format!("no component `{}` in the library", structure.nodes[n].component))?;
    let output = decl.outputs.iter().position(|o| o.name == end.port).ok_or(format!("no output `{}`", end.port))?;
    Ok((n, output))
}

/// What the open functions output `end` gives are made over ([`closure`]).
pub(super) fn closure_of(whole: &Whole, arrives: &dyn Fn(usize) -> bool, end: &End) -> Result<HandedClosure, String> {
    let (_, output) = source_of(whole, end)?;
    let f = whole.at(end).ok_or(format!("no node `{}`", end.node))?;
    Ok(HandedClosure { nodes: closure(whole, arrives, f)?, output })
}

/// The nodes the open functions of node `f` are made over: `f` first, then every
/// node they call, at any depth, each once; or why they cannot be handed between programs.
/// Open functions that crossed a gate are made over the nodes made again on its far side
/// ([`gate::across`]): those of the open functions it carries. Open functions called through
/// a late edge are made over the nodes made again as their source's ended the run before
/// ([`crate::compile::late_id`]); through an asynchronous edge (`arrives`: by its index, one
/// its reader's program takes from another), over the nodes made again as they arrived
/// ([`crate::compile::arrived_id`]); either may hold its type's empty value ([`Called::empties`]).
fn closure(whole: &Whole, arrives: &dyn Fn(usize) -> bool, f: usize) -> Result<Vec<Called>, String> {
    let mut called = vec![];
    visit(whole, arrives, (f, Made::Itself), &mut called, &mut HashMap::new(), &mut vec![])?;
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
fn visit(
    whole: &Whole,
    arrives: &dyn Fn(usize) -> bool,
    (n, how): (usize, Made),
    called: &mut Vec<Called>,
    index: &mut HashMap<(usize, Made), usize>,
    read: &mut Vec<Option<End>>,
) -> Result<usize, String> {
    if let Some(&k) = index.get(&(n, how)) {
        return Ok(k);
    }
    let structure = whole.structure;
    let spec = &structure.nodes[n];
    if how != Made::Itself {
        // The nodes made again over what its program holds for it: the state it ended the
        // run before with, or the state that arrived.
        let made = closure(whole, arrives, n)?;
        let first = match how {
            Made::Late => append(called, read, made, crate::compile::late_id),
            _ => append(called, read, made, crate::compile::arrived_id),
        };
        index.insert((n, how), first);
        return Ok(first);
    }
    if whole.gates.iter().any(|g| g.node == spec.id) {
        // The nodes made again across the gate, over what crossed it: what reached it, made as
        // the edge into it says (an asynchronous one from another program: as they arrived).
        let (j, into) = structure.edges.iter().enumerate().find(|(_, e)| e.to.node == spec.id).ok_or(format!("nothing reaches {}", spec.id))?;
        let source = whole.at(&into.from).ok_or(format!("no node `{}`", into.from.node))?;
        let through = made_through(into, j, arrives);
        let mut made = vec![];
        visit(whole, arrives, (source, through), &mut made, &mut HashMap::new(), &mut vec![])?;
        if through != Made::Itself {
            let (_, port) = source_of(whole, &into.from)?;
            made[0].empties.push(port);
        }
        let first = append(called, read, made, |id| crate::gate::across(id, &spec.id));
        index.insert((n, how), first);
        return Ok(first);
    }
    let decl = whole.component(spec).ok_or(format!("no component `{}` in the library", spec.component))?;
    let (decl, ..) = crate::features::strip(decl, &structure.without(&spec.id));
    let k = called.len();
    index.insert((n, how), k);
    called.push(Called {
        id: spec.id.clone(),
        origin: spec.id.clone(),
        component: spec.component.clone(),
        knobs: spec.knobs.clone(),
        without: structure.without(&spec.id),
        calls: vec![],
        reads: vec![],
        empties: vec![],
        held: structure.held(&spec.id),
    });
    let mut calls: Vec<(usize, usize, usize)> = vec![];
    let mut reads: Vec<(usize, usize)> = vec![];
    for g in decl.functions.iter().filter(|g| g.domain == Domain::Open) {
        for r in &g.reads {
            let crate::Read::Input { input, how } = *r else { continue };
            let name = decl.inputs[input].name;
            let into = |e: &EdgeSpec| e.to.node == spec.id && e.to.port == name && !structure.refused.contains(&e.to);
            let Some((j, e)) = structure.edges.iter().enumerate().find(|(_, e)| into(e)) else { continue };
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
            let Some(p) = whole.at(&e.from) else { continue };
            // Across gates, the output called is their source's.
            let (_, port) = source_of(whole, &e.from)?;
            let made = made_through(e, j, arrives);
            let to = visit(whole, arrives, (p, made), called, index, read)?;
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
