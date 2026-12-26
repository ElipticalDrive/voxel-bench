//! A structure split into its parts at its asynchronous edges, and the parts of one started, or
//! taken over from a running program's.
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    sync::Arc,
};

use crate::{
    Library, Port,
    compile::{Checked, Engine, Invalid, Merge, Options, Program, plan_nodes},
    gate::Gate,
    structure::{EdgeSpec, End, BuiltStructure, NodeSpec},
    lockstep,
    model::{Out, Read, Write},
    source::Places,
};
use super::{
    open::{Gift, HandedClosure, closure_of, gifts},
    producer::{Lines, Paused, Producer, start},
    queue::{PartId, Queue, ReadBy, Reader, waiting},
    run::{Arrival, Given, Gives, Shared},
    whole::Whole,
};

/// A producer's part of the structure, before it is started.
pub(super) struct Part {
    /// Its structure: the sources of the producers it reads replaced by arriving nodes.
    pub(super) structure: BuiltStructure,
    /// Per edge of it, its index in the structure split.
    pub(super) edges: Vec<usize>,
    pub(super) arrivals: Vec<Arrival>,
    pub(super) sources: Vec<Given>,
    /// Its nodes read asynchronously within it ([`Producer::inside`]).
    pub(super) inside: Vec<String>,
    pub(super) shared: Arc<Shared>,
    /// Its nodes, its input nodes too, those other parts hold as well among them; not the
    /// arriving ones standing for the producers it reads. What it is known by, in this program
    /// and those compiled anew: its line is of them, the queues it reads are kept under them
    /// ([`Reader`]).
    pub(super) nodes: Arc<BTreeSet<String>>,
    /// It checked in the gathering of the structure's refusals ([`Split::check_parts`]).
    pub(super) checked: Option<Checked>,
}

/// An asynchronous edge not refused.
pub(crate) struct AsyncEdge {
    /// Its index in the structure.
    edge: usize,
    /// Its source node, by index.
    pub(crate) from: usize,
    /// The node reading it, by index.
    pub(crate) to: usize,
    /// The output it carries, and how that is written.
    port: Port,
    how: Option<Out>,
    /// How many finished values may wait on it (`None`: any number).
    pub(crate) waiting: Option<u64>,
    /// What open functions it carries are made over, once that is known.
    closure: Option<HandedClosure>,
}

/// A source node read asynchronously.
struct Source {
    node: String,
    /// The outputs read so, how each is written and, of open functions, what they are made over.
    ports: Vec<Port>,
    outs: Vec<Out>,
    closures: Vec<Option<HandedClosure>>,
    readers: Vec<SourceReader>,
}

/// A part reading a [`Source`].
struct SourceReader {
    part: PartId,
    /// How many values may wait for it (`None`: any number).
    most: Option<u64>,
    /// It is on a cycle with the source's producer.
    in_cycle: bool,
}

impl Source {
    /// It as the part `part` running it gives it, the producers' nodes `held`.
    fn given(&self, part: PartId, held: &[Arc<BTreeSet<String>>]) -> Given {
        Given {
            node: self.node.clone(),
            of: self.node.clone(),
            gifts: gifts(&self.ports, &self.closures, |port| output_name(part, &self.node, port)),
            readers: self.readers.iter().map(|r| r.part.map(|k| held[k].clone())).collect(),
        }
    }
}

/// The name under which the program of `part` keeps output `port` of its node `node`, read
/// asynchronously; in the caller's no name of the structure's outputs, which are words.
fn output_name(part: PartId, node: &str, port: &str) -> String {
    match part {
        Some(_) => format!("{node}.{port}"),
        None => format!("given {node}.{port}"),
    }
}

/// The producers of a running program, as they took over ([`Split::remake`]): waiting until it is
/// ended.
pub(crate) struct TakenOver {
    _paused: Paused,
    /// The input nodes whose readers' state started over ([`crate::Program::restarted`]).
    pub(crate) restarted: Vec<String>,
    /// The nodes of theirs whose values are made otherwise, by id.
    made: HashSet<String>,
    /// The lines of those compiled anew or started.
    parts: Vec<Arc<Shared>>,
}

impl TakenOver {
    /// The caller's part, `callers`, took over too, at `switch`: what each part made anew reads
    /// that is still to come made otherwise is awaited ([`Program::awaits`]), and the producers run on.
    pub(crate) fn end(mut self, callers: &mut Program, switch: u64) {
        self.made.extend(callers.known().made_by(switch).cloned());
        if self.made.is_empty() {
            return;
        }
        callers.awaits(&self.made, switch);
        for p in &self.parts {
            let _ = p.change(|r| r.program.awaits(&self.made, switch));
        }
    }
}

/// Nodes that are one part's; by the name of the joining part joining what they make, if one does.
pub(crate) type Together = (Option<String>, Vec<String>);

/// A structure split at its asynchronous edges.
pub(crate) struct Split {
    /// The structure of the caller's part: the sources of the producers it reads replaced by
    /// arriving nodes.
    pub(crate) callers: BuiltStructure,
    /// Per edge of it, its index in the structure split.
    pub(crate) edges: Vec<usize>,
    pub(crate) arrivals: Vec<Arrival>,
    /// What the caller's part gives the producers reading it, if any does.
    pub(crate) gives: Option<Gives>,
    /// Per edge of the structure split, where it is asynchronous between two parts: collapsed, its
    /// two parts run as one, or why not ([`lockstep::apart`]).
    pub(crate) lockstep: Vec<Option<Result<(), String>>>,
    parts: Vec<Part>,
    /// Every queue of the lines, on its line: made where it is not yet there.
    queues: Vec<(Arc<Shared>, (String, Reader), Queue)>,
}

pub(super) fn invalid(at: impl ToString, reason: impl ToString) -> Invalid {
    Invalid::new(at, reason)
}

/// Splits `structure` at its asynchronous edges (see the module's documentation); a structure with
/// none is the caller's part whole. The nodes of each set of `together`
/// ([`crate::gate::Expanded::together`]) are one part's. And what is refused, the checks after it
/// going on: an asynchronous edge refused crosses to no part, its input marked in every one
/// ([`BuiltStructure::refused`](field@BuiltStructure::refused)).
pub(crate) fn split(
    structure: &BuiltStructure,
    lib: &Library,
    gates: &[Gate],
    inputs: &[crate::input::Input],
    lines: &Lines,
    together: &[Together],
    merge: Merge,
) -> (Split, Vec<Invalid>) {
    let whole = Whole::new(structure, lib, gates, inputs);
    let roots = joined_nodes(&whole, together);
    let apart = outputs_apart(&whole, &roots);
    if !structure.edges.iter().any(|e| e.asynchronous) && apart.is_empty() {
        let unsplit = Split {
            callers: structure.clone(),
            edges: (0..structure.edges.len()).collect(),
            arrivals: vec![],
            gives: None,
            lockstep: vec![None; structure.edges.len()],
            parts: vec![],
            queues: vec![],
        };
        return (unsplit, vec![]);
    }
    let mut errors = vec![];
    let unobserved = observed_twice(structure, &mut errors);
    let mut refused_inputs = structure.refused.clone();
    let mut edges = asynchronous_edges(&whole, &mut refused_inputs, &mut errors);
    let producers = producers(&whole, &roots, apart, &edges);
    let part_of: Vec<PartId> = roots.iter().map(|root| producers.iter().position(|p| p == root)).collect();
    // The caller sets one input node at a time, so values it alone makes cannot be one group's.
    for (join, set) in together.iter().filter_map(|(j, set)| Some((j.as_ref()?, set))) {
        let Some(first) = set.first().and_then(|n| whole.node(n)) else { continue };
        if part_of[first].is_some() && (0..roots.len()).all(|n| roots[n] != roots[first] || whole.is_input(n)) {
            errors.push(invalid(join, "read asynchronously, and it joins input nodes alone, which the caller sets one at a time: its members cannot be known to arrive together"));
        }
    }
    // An edge whose source's program reads it is a late edge of that program, its value kept
    // across a change of size; it stays in the program's structure.
    edges.retain(|e| part_of[e.from] != part_of[e.to]);
    let held_by = holders(&whole, &roots, &part_of);
    // An input node a part reads asynchronously and holds, reading it by an ordinary edge too:
    // there its program runs its source itself, so the edge is late in it.
    edges.retain(|e| !(whole.is_input(e.from) && held_by[e.from].contains(&part_of[e.to])));
    // The cores a part runs on: those of its first node that is the program's.
    let home = |k: usize| {
        let mut own = (0..structure.nodes.len()).filter(|&n| part_of[n] == Some(k) && !whole.is_gate(n) && !whole.is_input(n));
        lines.scheduler.group(own.next().and_then(|n| structure.nodes[n].unit.as_deref()))
    };
    let judged = lockstep::Parts {
        structure,
        of: &part_of,
        edges: &edges,
        component: &|n| whole.component(&structure.nodes[n]),
        is_gate: &|n| whole.is_gate(n),
        is_input: &|n| whole.is_input(n),
        home: &home,
        joined: &|node| together.iter().find_map(|(j, set)| j.clone().filter(|_| set.iter().any(|n| n == node))),
        merge,
    };
    let mut lockstep = vec![None; structure.edges.len()];
    for e in &edges {
        lockstep[e.edge] = Some(lockstep::apart(&judged, e).map_or(Ok(()), Err));
    }
    // Whether parts are in lockstep needs every asynchronous edge known: with one refused, the
    // parts are checked apart. Any other refusal is found again in the structure collapsed.
    let known = !structure.edges.iter().any(|e| e.asynchronous && refused_inputs.contains(&e.to));
    if known && lockstep.contains(&Some(Ok(()))) {
        return collapsed(structure, lib, gates, inputs, (lines, together), merge, &lockstep);
    }
    // Open functions cross as the nodes they are made over: known once it is known which
    // asynchronous edges arrive from another program (the rest are late in theirs).
    let arriving: HashSet<usize> = edges.iter().map(|e| e.edge).collect();
    let arrives = |j: usize| arriving.contains(&j);
    edges.retain_mut(|a| {
        if a.how == Some(Out::Callable) {
            let e = &structure.edges[a.edge];
            match closure_of(&whole, &arrives, &e.from) {
                Ok(c) => a.closure = Some(c),
                Err(reason) => {
                    errors.push(invalid(structure.edge_said(e), reason));
                    refused_inputs.push(e.to.clone());
                    return false;
                }
            }
        }
        true
    });
    let sources = sources(structure, &part_of, producers.len(), edges);
    // A part's structure before anything is in it.
    let empty = || BuiltStructure {
        topology: structure.topology.clone(),
        without: structure.without.clone(),
        held: structure.held.clone(),
        gated: structure.gated.clone(),
        refused: refused_inputs.clone(),
        ..BuiltStructure::default()
    };
    let held: Vec<Arc<BTreeSet<String>>> = (0..producers.len())
        .map(|k| {
            let held = (0..structure.nodes.len()).filter(|&n| held_by[n].contains(&Some(k)));
            Arc::new(held.map(|n| structure.nodes[n].id.clone()).collect())
        })
        .collect();
    let parts = (0..producers.len()).map(|k| Part {
        structure: empty(),
        edges: vec![],
        arrivals: vec![],
        sources: sources.producers[k].iter().map(|s| s.given(Some(k), &held)).collect(),
        inside: vec![],
        // A running program's line of the producer of the same nodes goes on.
        shared: lines.parts.iter().find(|(nodes, _)| *nodes == held[k]).map_or_else(|| Shared::new(&lines.scheduler, home(k)), |(_, s)| s.clone()),
        nodes: held[k].clone(),
        checked: None,
    });
    let mut split = Split {
        callers: BuiltStructure { outputs: structure.outputs.clone(), ..empty() },
        edges: vec![],
        arrivals: vec![],
        gives: None,
        lockstep,
        parts: parts.collect(),
        queues: vec![],
    };
    for (spec, by) in structure.nodes.iter().zip(&held_by) {
        by.iter().for_each(|&part| split.part(part).0.nodes.push(spec.clone()));
    }
    for (k, own) in sources.producers.into_iter().enumerate() {
        let shared = split.parts[k].shared.clone();
        split.add_sources(&whole, &part_of, Some(k), &shared, own);
    }
    if !sources.callers.is_empty() {
        let shared = lines.callers.clone().unwrap_or_else(|| Shared::new(&lines.scheduler, lines.scheduler.group(None)));
        split.gives = Some(Gives { shared: shared.clone(), sources: sources.callers.iter().map(|s| s.given(None, &held)).collect() });
        split.add_sources(&whole, &part_of, None, &shared, sources.callers);
    }
    split.add_edges(&whole, &part_of, &unobserved, &arrives, &mut errors);
    split.add_outputs(&whole, &part_of);
    split.follow(&whole);
    (split, errors)
}

/// Per node, the node standing for those joined with it: by edges that are not asynchronous, or
/// as one set of `together`.
fn joined_nodes(whole: &Whole, together: &[Together]) -> Vec<usize> {
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    let mut parent: Vec<usize> = (0..whole.structure.nodes.len()).collect();
    let mut join = |a: usize, b: usize| {
        let (a, b) = (root(&mut parent, a), root(&mut parent, b));
        parent[a] = b;
    };
    for e in whole.structure.edges.iter().filter(|e| !e.asynchronous) {
        if let (Some(a), Some(b)) = (whole.at(&e.from), whole.at(&e.to))
            && whole.joins(a, b)
        {
            join(a, b);
        }
    }
    for (_, set) in together {
        let nodes: Vec<usize> = set.iter().filter_map(|n| whole.node(n)).collect();
        nodes.windows(2).for_each(|pair| join(pair[0], pair[1]));
    }
    (0..parent.len()).map(|n| root(&mut parent, n)).collect()
}

/// The parts (their `roots`) making outputs apart. Outputs made by different parts are
/// asynchronous to each other: where two or more parts that run something make outputs, each is a
/// producer of its own and the caller's part takes what each finished. Outputs that must arrive
/// together are one group's, whose makers are one part. A part made only of input nodes runs
/// nothing: the caller sets its values. A far machine's part of a program is asked for all it
/// gives by one run of the rest ([`crate::far`]): its outputs are the caller's part's. So are a
/// check's, which compares those of one run, whatever its nodes share.
fn outputs_apart(whole: &Whole, roots: &[usize]) -> Vec<usize> {
    if whole.structure.given.is_some() || whole.structure.checked {
        return vec![];
    }
    let runs: HashSet<usize> = (0..roots.len()).filter(|&n| !whole.is_input(n)).map(|n| roots[n]).collect();
    let mut apart: Vec<usize> = vec![];
    for n in whole.structure.outputs.iter().filter_map(|(_, e)| whole.at(e)) {
        if runs.contains(&roots[n]) && !apart.contains(&roots[n]) {
            apart.push(roots[n]);
        }
    }
    if apart.len() < 2 { vec![] } else { apart }
}

/// The edges observed by a name another output has, each refused. Observations are outputs of the
/// caller's part, whatever part reads their edges: one name each. One refused here is made by no
/// part, which would say so again.
fn observed_twice(structure: &BuiltStructure, errors: &mut Vec<Invalid>) -> HashSet<usize> {
    let mut unobserved = HashSet::new();
    for (k, e) in structure.edges.iter().enumerate() {
        if let Some(name) = &e.observe
            && (structure.outputs.iter().any(|(n, _)| n == name) || structure.edges[..k].iter().any(|d| d.observe.as_ref() == Some(name)))
        {
            unobserved.insert(k);
            errors.push(invalid(structure.edge_said(e), format!("observed as `{name}`, a name another output has")));
        }
    }
    unobserved
}

/// The asynchronous edges, but those refused: already, or here, their inputs then joining
/// `refused_inputs`.
fn asynchronous_edges(whole: &Whole, refused_inputs: &mut Vec<End>, errors: &mut Vec<Invalid>) -> Vec<AsyncEdge> {
    let structure = whole.structure;
    let mut edges = vec![];
    for (i, e) in structure.edges.iter().enumerate().filter(|(_, e)| e.asynchronous && !structure.refused.contains(&e.to)) {
        let (Some(from), Some(to)) = (whole.at(&e.from), whole.at(&e.to)) else {
            for end in [&e.from, &e.to] {
                if whole.at(end).is_none() {
                    errors.push(invalid(end, format!("no node `{}`", end.node)));
                }
            }
            refused_inputs.push(e.to.clone());
            continue;
        };
        let (Some(fc), Some(tc)) = (whole.component(&structure.nodes[from]), whole.component(&structure.nodes[to])) else {
            continue;
        };
        let (Some(out_i), Some(inp)) = (
            fc.outputs.iter().position(|p| p.name == e.from.port),
            tc.inputs.iter().find(|p| p.name == e.to.port),
        ) else {
            for (end, ports, kind) in [
                (&e.from, &fc.outputs, "output"),
                (&e.to, &tc.inputs, "input"),
            ] {
                if !ports.iter().any(|p| p.name == end.port) {
                    let names: Vec<_> = ports.iter().map(|p| p.name).collect();
                    errors.push(invalid(
                        end,
                        format!("no {kind} `{}` (it has: {})", end.port, names.join(", ")),
                    ));
                }
            }
            refused_inputs.push(e.to.clone());
            continue;
        };
        let out = &fc.outputs[out_i];
        let how = fc.functions.iter().find_map(|g| {
            g.writes.iter().find_map(|w| match w {
                Write::Output { port, how } if *port == out_i => Some(*how),
                _ => None,
            })
        });
        let refused = if out.ty != inp.ty {
            Some(format!(
                "mismatched types: {} carries {}, {} takes {}",
                structure.end_said(&e.from), out.category_name(), e.to, inp.category_name()
            ))
        } else if !inp.asynchronous {
            Some(format!(
                "mismatched types: {} does not take an asynchronous edge",
                e.to
            ))
        } else {
            crate::compile::carried_late(out, how == Some(Out::Callable)).map(|reason| format!("mismatched types: {} carries {reason}", structure.end_said(&e.from)))
        };
        match (refused, waiting(e)) {
            (Some(reason), _) | (None, Err(reason)) => {
                errors.push(invalid(structure.edge_said(e), reason));
                refused_inputs.push(e.to.clone());
            }
            (None, Ok(waiting)) => edges.push(AsyncEdge { edge: i, from, to, port: out.clone(), how, waiting, closure: None }),
        }
    }
    edges
}

/// The producer parts (their `roots`): those making outputs `apart`, then in the order first
/// read each part not joined to the outputs whose asynchronous edges reach another part. The
/// rest is the caller's part, the producer of what it finishes.
fn producers(whole: &Whole, roots: &[usize], apart: Vec<usize>, edges: &[AsyncEdge]) -> Vec<usize> {
    let asked_for: HashSet<usize> = whole.structure.outputs.iter().filter_map(|(_, e)| whole.at(e)).map(|n| roots[n]).collect();
    let mut producers = apart;
    for e in edges {
        let from = roots[e.from];
        if from != roots[e.to] && !asked_for.contains(&from) && !producers.contains(&from) {
            producers.push(from);
        }
    }
    producers
}

/// Per node, the parts holding it: its own; an input node read by ordinary edges also every
/// part reading it so, and its own only where it is not alone there (joined, a producer of
/// input nodes) or an output reads it.
fn holders(whole: &Whole, roots: &[usize], part_of: &[PartId]) -> Vec<Vec<PartId>> {
    let structure = whole.structure;
    let mut sizes: HashMap<usize, usize> = HashMap::new();
    roots.iter().for_each(|&r| *sizes.entry(r).or_default() += 1);
    let mut held_by: Vec<Vec<PartId>> = part_of.iter().map(|&k| vec![k]).collect();
    for e in structure.edges.iter().filter(|e| !e.asynchronous) {
        if let (Some(a), Some(b)) = (whole.at(&e.from), whole.at(&e.to))
            && !whole.joins(a, b)
        {
            held_by[a].push(part_of[b]);
        }
    }
    for (n, by) in held_by.iter_mut().enumerate().filter(|(n, by)| whole.is_input(*n) && by.len() > 1) {
        let alone = sizes[&roots[n]] == 1;
        let output = structure.outputs.iter().any(|(_, e)| whole.at(e) == Some(n));
        if alone && !output && part_of[n].is_none() {
            by.remove(0);
        }
        let mut seen = HashSet::new();
        by.retain(|k| seen.insert(*k));
    }
    held_by
}

/// The sources of the asynchronous edges, by the part running them.
struct Sources {
    /// Per producer.
    producers: Vec<Vec<Source>>,
    callers: Vec<Source>,
}

/// The sources of `edges`, `producers` the number of producers.
fn sources(structure: &BuiltStructure, part_of: &[PartId], producers: usize, edges: Vec<AsyncEdge>) -> Sources {
    // A producer reaching back to itself through the producers reading it.
    let reads: Vec<(usize, usize)> = edges.iter().filter_map(|e| Some((part_of[e.from]?, part_of[e.to]?))).collect();
    let reaches = |from: usize, to: usize| {
        let (mut seen, mut next) = (HashSet::from([from]), vec![from]);
        while let Some(k) = next.pop() {
            for &(a, b) in &reads {
                if a == k && seen.insert(b) {
                    next.push(b);
                }
            }
        }
        seen.contains(&to)
    };
    let mut all = Sources { producers: (0..producers).map(|_| vec![]).collect(), callers: vec![] };
    for AsyncEdge { edge, from, to, port, how, waiting, closure } in edges {
        let (from, to) = (part_of[from], part_of[to]);
        let in_cycle = from.zip(to).is_some_and(|(a, b)| reaches(b, a));
        let node = &structure.edges[edge].from.node;
        let of_part = match from {
            Some(k) => &mut all.producers[k],
            None => &mut all.callers,
        };
        let s = of_part.iter().position(|s| s.node == *node).unwrap_or_else(|| {
            of_part.push(Source { node: node.clone(), ports: vec![], outs: vec![], closures: vec![], readers: vec![] });
            of_part.len() - 1
        });
        let source = &mut of_part[s];
        if !source.ports.iter().any(|p| p.name == port.name) {
            // A value handed on whole: emitted items stay emitted, open functions open,
            // anything else is one value.
            source.outs.push(match how {
                Some(o) if o.emits() || o == Out::Callable => o,
                _ => Out::One,
            });
            source.ports.push(port);
            source.closures.push(closure);
        }
        match source.readers.iter_mut().find(|r| r.part == to) {
            // The edges share the values waiting: the smallest bound holds (`None`: none).
            Some(r) => r.most = [r.most, waiting].into_iter().flatten().min(),
            None => source.readers.push(SourceReader { part: to, most: waiting, in_cycle }),
        }
    }
    all
}

/// `structure` split with the edges `lockstep` lets go made ordinary ones, their parts one.
fn collapsed(
    structure: &BuiltStructure,
    lib: &Library,
    gates: &[Gate],
    inputs: &[crate::input::Input],
    (lines, together): (&Lines, &[Together]),
    merge: Merge,
    lockstep: &[Option<Result<(), String>>],
) -> (Split, Vec<Invalid>) {
    let gone: Vec<usize> = (0..lockstep.len()).filter(|&k| lockstep[k] == Some(Ok(()))).collect();
    let mut one = structure.clone();
    for &k in &gone {
        one.edges[k].asynchronous = false;
        // The knobs of an asynchronous edge: an ordinary one has none.
        one.edges[k].knobs.clear();
    }
    let (mut split, refused) = split(&one, lib, gates, inputs, lines, together, merge);
    for k in gone {
        split.lockstep[k] = Some(Ok(()));
        let node = &structure.edges[k].from.node;
        let part = split.parts.iter_mut().find(|p| p.nodes.contains(node)).expect("a producer's still");
        if !part.inside.contains(node) {
            part.inside.push(node.clone());
        }
    }
    (split, refused)
}

impl Split {
    /// The structure of `part` and what arrives there.
    fn part(&mut self, part: PartId) -> (&mut BuiltStructure, &mut Vec<Arrival>) {
        match part {
            Some(k) => {
                let part = &mut self.parts[k];
                (&mut part.structure, &mut part.arrivals)
            }
            None => (&mut self.callers, &mut self.arrivals),
        }
    }

    /// `arrival` made in the part `to` reading it: its node, and its queue, where `most` values may
    /// wait, reported under `shown`.
    fn arrive(&mut self, to: PartId, arrival: Arrival, most: Option<u64>, shown: String, by: ReadBy) {
        let queue = Queue::new(&arrival.ports, &arrival.opened, most, shown, by);
        self.queues.push((arrival.shared.clone(), (arrival.node.clone(), arrival.reader.clone()), queue));
        let (structure, arrivals) = self.part(to);
        structure.nodes.push(NodeSpec::system(arrival.node.clone(), Places::default()));
        arrivals.push(arrival);
    }

    /// The `sources` of `part`, whose line is `shared`: outputs of its program, arriving in every
    /// part reading them.
    fn add_sources(&mut self, whole: &Whole, part_of: &[PartId], part: PartId, shared: &Arc<Shared>, sources: Vec<Source>) {
        // A producer part made only of gates (the part of an asynchronous gated edge's gates).
        let gates_only = |k: usize| (0..part_of.len()).filter(|&n| part_of[n] == Some(k)).all(|n| whole.is_on_edge(n));
        for Source { node, ports, outs, closures, readers } in sources {
            for (p, _) in ports.iter().zip(&closures).filter(|(_, c)| c.is_none()) {
                let end = End { node: node.clone(), port: p.name.into() };
                self.part(part).0.outputs.push((output_name(part, &node, p.name), end));
            }
            let gated = whole.structure.gated.iter().find(|(gate, _)| *gate == node);
            // What a far machine's run gives is said as its nodes there give it.
            let far = whole.gates.iter().find(|g| g.node == node).and_then(|g| g.far());
            let shown = far.map(|run| run.makers(&ports));
            let shown = shown.as_ref().unwrap_or_else(|| gated.map_or(&node, |(_, through)| &through.source.node));
            for SourceReader { part: reader, most, in_cycle } in readers {
                let arrival = Arrival {
                    node: node.clone(),
                    ports: ports.clone(),
                    outs: outs.clone(),
                    opened: closures.clone(),
                    shared: shared.clone(),
                    reader: reader.map(|k| self.parts[k].nodes.clone()),
                    observed: None,
                    holds: false,
                    back: vec![],
                    behind: vec![],
                    fills: vec![],
                    again: false,
                };
                let by = ReadBy::Edge { to_gates: reader.is_some_and(gates_only), in_cycle };
                self.arrive(reader, arrival, most, shown.clone(), by);
            }
        }
    }

    /// The edges of the structure split, each in the part of its source, an asynchronous one in the
    /// part reading it, as an ordinary one from an input node; but for the observations of those
    /// `unobserved`.
    fn add_edges(&mut self, whole: &Whole, part_of: &[PartId], unobserved: &HashSet<usize>, arrives: &dyn Fn(usize) -> bool, errors: &mut Vec<Invalid>) {
        for (i, e) in whole.structure.edges.iter().enumerate() {
            let e = EdgeSpec { observe: e.observe.clone().filter(|_| !unobserved.contains(&i)), ..e.clone() };
            let from_input = whole.at(&e.from).is_some_and(|a| whole.at(&e.to).is_some_and(|b| !whole.joins(a, b)));
            let end = if e.asynchronous || from_input { &e.to } else { &e.from };
            let Some(k) = whole.at(end).and_then(|n| part_of[n]) else {
                self.callers.edges.push(e);
                self.edges.push(i);
                continue;
            };
            if let Some(name) = &e.observe
                && let Err(reason) = self.observe(whole, arrives, k, &e.from, name)
            {
                errors.push(invalid(whole.structure.edge_said(&e), reason));
            }
            self.parts[k].structure.edges.push(e);
            self.parts[k].edges.push(i);
        }
    }

    /// An edge from `from` that producer `k` reads, observed as `name`: the producer's program
    /// observes it, and each value it finished reaches the caller's part as an asynchronous
    /// edge's does, through a node standing for the observation (`observed NAME`), read by an
    /// output of that name; open functions as the state words of the nodes they are made over,
    /// made again in the caller's part, whose handle the observation hands out. Or why they
    /// cannot cross; what else is wrong is refused by the producer's program.
    fn observe(&mut self, whole: &Whole, arrives: &dyn Fn(usize) -> bool, k: usize, from: &End, name: &str) -> Result<(), String> {
        let Some(c) = whole.at(from).and_then(|n| whole.component(&whole.structure.nodes[n])) else { return Ok(()) };
        let Some(o) = c.outputs.iter().position(|p| p.name == from.port) else { return Ok(()) };
        let port = c.outputs[o].clone();
        let (gift, out, opened) = if c.functions.iter().any(|f| f.writes.contains(&Write::Output { port: o, how: Out::Callable })) {
            let over = closure_of(whole, arrives, from)?;
            (over.gift(), Out::Callable, Some(over))
        } else if port.stored.is_some() {
            (Gift::Stored(name.into()), Out::One, None)
        } else {
            return Ok(());
        };
        let node = format!("observed {name}");
        if out == Out::One {
            self.callers.outputs.push((name.into(), End { node: node.clone(), port: port.name.into() }));
        }
        self.give_caller(k, (gift, from), Arrival {
            node,
            ports: vec![port],
            outs: vec![out],
            opened: vec![opened],
            shared: self.parts[k].shared.clone(),
            reader: None,
            observed: Some(name.into()),
            holds: false,
            back: vec![],
            behind: vec![],
            fills: vec![],
            again: false,
        }, ReadBy::Observation);
        Ok(())
    }

    /// The outputs producers make: each one's program makes it, and each value it finished
    /// reaches the caller's part as an asynchronous edge's does, through a node standing for the
    /// output (`output NAME`) that the caller's output of that name reads, holding the last value
    /// that arrived in a run in which none did.
    fn add_outputs(&mut self, whole: &Whole, part_of: &[PartId]) {
        for (name, end) in std::mem::take(&mut self.callers.outputs) {
            let Some((n, k)) = whole.at(&end).and_then(|n| Some((n, part_of[n]?))) else {
                self.callers.outputs.push((name, end));
                continue;
            };
            let made = whole.component(&whole.structure.nodes[n]).and_then(|c| c.outputs.into_iter().find(|p| p.name == end.port));
            self.parts[k].structure.outputs.push((name.clone(), end.clone()));
            // Refused by the producer's program, which makes it.
            let Some(port) = made.filter(|p| p.stored.is_some()) else { continue };
            let node = format!("output {name}");
            self.callers.outputs.push((name.clone(), End { node: node.clone(), port: port.name.into() }));
            self.give_caller(k, (Gift::Stored(name), &end), Arrival {
                node,
                ports: vec![port],
                outs: vec![Out::One],
                opened: vec![None],
                shared: self.parts[k].shared.clone(),
                reader: None,
                observed: None,
                holds: true,
                back: vec![],
                behind: vec![],
                fills: vec![],
                again: false,
            }, ReadBy::Output);
        }
    }

    /// `gift` of producer `k`, of its output `from`, reaches the caller's part as `arrival`, one
    /// value waiting at most: the producer runs one value ahead until the caller took it (an observation never holds it).
    fn give_caller(&mut self, k: usize, (gift, from): (Gift, &End), arrival: Arrival, by: ReadBy) {
        self.parts[k].sources.push(Given { node: arrival.node.clone(), of: from.node.clone(), gifts: vec![gift], readers: vec![None] });
        let shown = arrival.node.clone();
        self.arrive(None, arrival, Some(1), shown, by);
    }

    /// Says of everything arriving what it is made of through the whole structure
    /// ([`Arrival::back`], [`Arrival::fills`], [`Arrival::again`]).
    fn follow(&mut self, whole: &Whole) {
        let nodes = &whole.structure.nodes;
        // Per node, those it reads; and those its functions read where it holds no state.
        let (mut before, mut handed) = (vec![vec![]; nodes.len()], vec![vec![]; nodes.len()]);
        let components: Vec<_> = nodes.iter().map(|n| whole.component(n)).collect();
        for e in &whole.structure.edges {
            let (Some(a), Some(b)) = (whole.at(&e.from), whole.at(&e.to)) else { continue };
            before[b].push(a);
            let Some(c) = &components[b] else { continue };
            let states = |f: &crate::FnDecl| f.writes.contains(&Write::State) || f.reads.contains(&Read::State);
            let reads = |f: &crate::FnDecl| f.reads.iter().any(|r| matches!(r, Read::Input { input, .. } if c.inputs[*input].name == e.to.port));
            if !c.functions.iter().any(states) && c.functions.iter().any(reads) {
                handed[b].push(a);
            }
        }
        // What node `n` is made of, by what each node reads.
        let behind = |n: usize, reads: &[Vec<usize>]| -> Vec<usize> {
            let (mut seen, mut i) = (vec![n], 0);
            while i < seen.len() {
                for &a in &reads[seen[i]] {
                    if !seen.contains(&a) {
                        seen.push(a);
                    }
                }
                i += 1;
            }
            seen
        };
        let given: Vec<Vec<String>> = self.parts.iter().map(|p| p.sources.iter().map(|s| s.of.clone()).collect()).collect();
        let of_callers = self.gives.iter().flat_map(|g| &g.sources).map(|s| s.of.clone()).collect();
        let arrivals = self.parts.iter_mut().zip(given).map(|(p, given)| (&mut p.arrivals, given));
        for (arrivals, given) in arrivals.chain([(&mut self.arrivals, of_callers)]) {
            for a in arrivals {
                let Some(n) = whole.node(&a.node) else { continue };
                a.behind = behind(n, &before).into_iter().map(|m| nodes[m].id.clone()).collect();
                a.back = given.iter().filter(|s| a.behind.contains(s)).cloned().collect();
                let handed_by = behind(n, &handed);
                a.again = handed_by.iter().all(|&m| whole.is_input(m) || !handed[m].is_empty());
                a.fills = handed_by.into_iter().filter(|&m| whole.is_input(m)).map(|m| nodes[m].id.clone()).collect();
            }
        }
    }

    /// Makes every queue of the lines not there yet (on a running program's lines, those
    /// there go on as they are).
    pub(crate) fn install(&self) {
        self.install_on(|_| true);
    }

    /// [`Split::install`] on the lines `of` alone.
    fn install_on(&self, of: impl Fn(&Arc<Shared>) -> bool) {
        for (shared, key, queue) in self.queues.iter().filter(|(shared, ..)| of(shared)) {
            shared.lock().queues.entry(key.clone()).or_insert_with(|| queue.clone());
        }
    }

    /// Removes from the lines every queue this split has not (an observation no longer made).
    pub(crate) fn prune(&self) {
        let mut done: Vec<&Arc<Shared>> = vec![];
        for (shared, ..) in &self.queues {
            if done.iter().any(|d| Arc::ptr_eq(d, shared)) {
                continue;
            }
            done.push(shared);
            let keys: HashSet<&(String, Reader)> = self.queues.iter().filter(|(s, ..)| Arc::ptr_eq(s, shared)).map(|(_, k, _)| k).collect();
            shared.lock().queues.retain(|k, _| keys.contains(k));
        }
    }

    /// Each of `producers` (a running program's) compiled anew from its part here, where its
    /// program is not what that makes ([`Producer::remake`]), taking over what it runs; every one
    /// gives what it finishes to the parts reading it here;
    /// values waiting that are made of something else than the edges now carry are dropped.
    /// The producers wait until what is returned is ended ([`TakenOver::end`]). Each is compiled
    /// anew and made ready first: nothing changed where one of them cannot be, or failed until
    /// then; then all take over, the queues not there yet made (those of a part to be started before
    /// it is: its start may give them their first value). Where observing changes how the
    /// structure falls into parts (an observed edge of a type of members holds every member, each
    /// its own edge joining its source to the reader), a part no producer ran is started, and a producer
    /// whose part is gone stops. With it, the input nodes whose readers' state started over
    /// ([`crate::Program::restarted`]). `callers`: the program of the caller's part that ran, and
    /// the number of the switch: what is made otherwise is made since it
    /// ([`crate::compile::Since`]).
    pub(crate) fn remake(
        &mut self,
        producers: &mut Vec<Producer>,
        lib: &Library,
        gates: &[Gate],
        inputs: &[crate::input::Input],
        (callers, switch): (&Program, u64),
    ) -> Result<TakenOver, Vec<Invalid>> {
        let paused = Paused::new(producers);
        let other = |(shared, key, queue): &&(Arc<Shared>, (String, Reader), Queue)| shared.lock().queues.get(key).is_some_and(|q| q.carries != queue.carries);
        let changed: Vec<_> = self.queues.iter().filter(other).cloned().collect();
        // By the source alone: a part reading it now may be another than any before.
        let source_changed = |(shared, (node, _), queue): &&(Arc<Shared>, (String, Reader), Queue)| {
            shared.lock().queues.iter().any(|((n, _), q)| n == node && q.carries != queue.carries)
        };
        let sources_changed: Vec<_> = self.queues.iter().filter(source_changed).map(|(s, (node, _), _)| (s.clone(), node.clone())).collect();
        let mut remade = vec![];
        let mut refused = None;
        let mut gone = vec![];
        for (k, p) in producers.iter_mut().enumerate() {
            let Some(at) = self.parts.iter().position(|part| part.nodes == p.nodes) else {
                gone.push(k);
                continue;
            };
            let sources = sources_changed.iter().filter(|(s, _)| Arc::ptr_eq(s, &p.shared)).map(|(_, node)| node.clone()).collect();
            let engines = self.parts[at].checked.as_ref().map(|c| c.engines.clone());
            match p.remake(self.parts.swap_remove(at), lib, gates, inputs, sources) {
                Ok(made) => {
                    if made.anew.is_some() {
                        p.engines = engines.expect("checked in the gathering");
                    }
                    remade.push((k, made));
                }
                Err(e) => {
                    refused = Some(e);
                    break;
                }
            }
        }
        // The parts no producer ran, started (they wait for a part reading them to run).
        let mut started = vec![];
        if refused.is_none() {
            for part in std::mem::take(&mut self.parts) {
                // On its own line, which nothing running has: refused, it goes with the part.
                self.install_on(|line| Arc::ptr_eq(line, &part.shared));
                match start(part, lib, gates, inputs) {
                    Ok(p) => started.push(p),
                    Err(e) => {
                        refused = Some(e);
                        break;
                    }
                }
            }
        }
        // A run under way when they were made to wait may have failed since.
        let failed = || remade.iter().filter(|(_, r)| r.anew.is_some()).find_map(|&(k, _)| producers[k].shared.lock().failed.clone());
        if let Some(e) = refused.or_else(|| failed().map(|f| vec![invalid(&f.at, &f.reason)])) {
            return Err(e);
        }
        self.install();
        let mut taken = TakenOver { _paused: paused, restarted: vec![], made: HashSet::new(), parts: vec![] };
        for p in &started {
            taken.parts.push(p.shared.clone());
            let _ = p.shared.change(|r| {
                let mut changed = r.program.stands_for(callers);
                for old in gone.iter().map(|&k: &usize| &producers[k]) {
                    changed.extend(old.shared.change(|o| r.program.stands_for(&o.program)).unwrap_or_default());
                }
                r.program.stood(changed, switch);
                taken.made.extend(r.program.known().made_by(switch).cloned());
            });
        }
        for (k, made) in remade {
            let anew = made.anew.is_some();
            taken.restarted.extend(producers[k].take_over(made, switch));
            if anew {
                taken.parts.push(producers[k].shared.clone());
                let _ = producers[k].shared.change(|r| taken.made.extend(r.program.known().made_by(switch).cloned()));
            }
        }
        for k in gone.into_iter().rev() {
            producers.remove(k);
        }
        producers.extend(started);
        for (shared, key, queue) in changed {
            let mut line = shared.lock();
            let now = line.queues.get_mut(&key).expect("there");
            (now.carries, now.held) = (queue.carries, None);
            now.clear();
        }
        for p in producers {
            p.hold(inputs);
        }
        Ok(taken)
    }

    /// Every producer's part checked as the caller's part is ([`Program::checked`]), no code
    /// made: what makes each kept in its part, or every refusal found. A part a
    /// running producer of `producers` runs is checked on its engines, which its program
    /// compiled anew runs on.
    pub(crate) fn check_parts(
        &mut self,
        lib: &Library,
        options: Options,
        requests: &Arc<crate::of_system::Requests>,
        (gates, inputs): (&[Gate], &[crate::input::Input]),
        producers: &[(Arc<BTreeSet<String>>, Vec<Engine>)],
    ) -> Vec<Invalid> {
        let mut refused = vec![];
        for part in &mut self.parts {
            let reuse = producers.iter().find(|p| p.0 == part.nodes).map_or(&[][..], |p| &p.1[..]);
            let given = (&part.arrivals[..], gates, inputs);
            let (planned, wrong) = plan_nodes(&part.structure, lib, given);
            refused.extend(wrong);
            let gifts: Vec<Gift> = part.sources.iter().flat_map(|s| &s.gifts).cloned().collect();
            match Program::checked(&part.structure, lib, options, given, reuse, &planned, (&part.shared.scheduler, requests, &gifts, None)) {
                Ok(checked) => part.checked = Some(checked),
                Err(e) => refused.extend(e),
            }
        }
        refused
    }

    /// Compiles every producer's program and hands it to the scheduler; every problem any of
    /// them found if one did not compile.
    pub(crate) fn start(
        self,
        lib: &Library,
        gates: &[Gate],
        inputs: &[crate::input::Input],
    ) -> Result<Vec<Producer>, Vec<Invalid>> {
        self.install();
        let mut producers = vec![];
        let mut errors = vec![];
        for part in self.parts {
            match start(part, lib, gates, inputs) {
                Ok(p) => producers.push(p),
                Err(e) => errors.extend(e),
            }
        }
        if errors.is_empty() {
            Ok(producers)
        } else {
            Err(errors)
        }
    }
}
