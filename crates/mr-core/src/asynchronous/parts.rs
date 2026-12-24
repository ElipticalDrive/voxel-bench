//! A graph split into its parts at its asynchronous edges, and the parts of one started, or taken
//! over from a running program's.
use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::Arc,
};

use crate::{
    Library, Port,
    compile::{Checked, Invalid, Merge, Options, Program, plan_nodes},
    gate::Gate,
    graph::{EdgeSpec, End, Graph, NodeSpec},
    lockstep::{self, Crossed},
    model::{Out, Write},
};
use super::{
    open::{Gift, HandedClosure, closure_of, gifts},
    producer::{Lines, Paused, Producer, own_nodes, start},
    queue::{PartId, Queue, carries, changes, waiting},
    run::{Arrival, Given, Gives, Shared, given_name},
};

/// A producer's part of the graph, before it is started.
pub(super) struct Part {
    /// Its graph: the sources of the producers it reads replaced by arriving nodes.
    pub(super) graph: Graph,
    /// Per edge of it, its index in the graph split.
    pub(super) edges: Vec<usize>,
    pub(super) arrivals: Vec<Arrival>,
    pub(super) sources: Vec<Given>,
    /// Its nodes read asynchronously within it ([`Producer::inside`]).
    pub(super) inside: Vec<String>,
    pub(super) shared: Arc<Shared>,
    /// It checked in the gathering of the graph's refusals ([`Split::check_parts`]).
    pub(super) checked: Option<Checked>,
}

/// A source node read asynchronously: its id, the outputs read so and how each is written,
/// and the parts reading it (each with how many values may wait for it and whether it is on a
/// cycle with the source's producer).
type Source = (String, Vec<Port>, Vec<Out>, Vec<(PartId, Option<u64>, bool)>, Vec<Option<HandedClosure>>);

/// An asynchronous edge run: its index, the roots of its source's and its reader's parts, its
/// output port, how that output is written, how many values may wait on it, and for open
/// functions what they are made over.
type Crossing = (usize, usize, usize, Port, Option<Out>, Option<u64>, Option<HandedClosure>);

/// Nodes that are one part's; by the name of the joining part joining what they make, if one does.
pub(crate) type Together = (Option<String>, Vec<String>);

/// A graph split at its asynchronous edges.
pub(crate) struct Split {
    /// The graph of the caller's part: the sources of the producers it reads replaced by
    /// arriving nodes.
    pub(crate) callers: Graph,
    /// Per edge of it, its index in the graph split.
    pub(crate) edges: Vec<usize>,
    pub(crate) arrivals: Vec<Arrival>,
    /// What the caller's part gives the producers reading it, if any does.
    pub(crate) gives: Option<Gives>,
    /// Per edge of the graph split, where it is asynchronous between two parts: collapsed, its two
    /// parts run as one, or why not ([`lockstep::apart`]).
    pub(crate) lockstep: Vec<Option<Result<(), String>>>,
    parts: Vec<Part>,
    /// Every queue of the lines, on its line: made where it is not yet there.
    queues: Vec<(Arc<Shared>, (String, PartId), Queue)>,
}

pub(super) fn invalid(at: impl ToString, reason: impl ToString) -> Invalid {
    Invalid::new(at, reason)
}

/// Splits `graph` at its asynchronous edges (see the module's documentation); a graph with
/// none is the caller's part whole. The nodes of each set of `together`
/// ([`crate::gate::Expanded::together`]) are one part's. And what is refused, the checks after it
/// going on: an asynchronous edge refused crosses to no part, its input marked in every one
/// ([`Graph::refused`](field@Graph::refused)).
pub(crate) fn split(
    graph: &Graph,
    lib: &Library,
    gates: &[Gate],
    inputs: &[crate::input::Input],
    lines: &Lines,
    together: &[Together],
    merge: Merge,
) -> (Split, Vec<Invalid>) {
    let unsplit = || Split {
        callers: graph.clone(),
        edges: (0..graph.edges.len()).collect(),
        arrivals: vec![],
        gives: None,
        lockstep: vec![None; graph.edges.len()],
        parts: vec![],
        queues: vec![],
    };
    let index: HashMap<&str, usize> = graph
        .nodes
        .iter()
        .enumerate()
        .rev()
        .map(|(i, n)| (n.id.as_str(), i))
        .collect();
    let at = |e: &End| index.get(e.node.as_str()).copied();
    // Parts: nodes joined by edges that are not asynchronous.
    let mut parent: Vec<usize> = (0..graph.nodes.len()).collect();
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    let is_input = |n: usize| inputs.iter().any(|i| i.node == graph.nodes[n].id);
    let is_gate = |n: usize| gates.iter().any(|g| g.node == graph.nodes[n].id);
    // An input node joins no parts by being read: whoever reads it, at whatever time, reads the
    // value the caller set (the gates of its edge are that edge, so its part).
    let joins = |a: usize, b: usize| !is_input(a) || is_gate(b);
    for e in graph.edges.iter().filter(|e| !e.asynchronous) {
        if let (Some(a), Some(b)) = (at(&e.from), at(&e.to))
            && joins(a, b)
        {
            let (a, b) = (root(&mut parent, a), root(&mut parent, b));
            parent[a] = b;
        }
    }
    for (_, set) in together {
        let nodes: Vec<usize> = set.iter().filter_map(|n| index.get(n.as_str()).copied()).collect();
        for pair in nodes.windows(2) {
            let (a, b) = (root(&mut parent, pair[0]), root(&mut parent, pair[1]));
            parent[a] = b;
        }
    }
    let asked_for: HashSet<usize> = graph
        .outputs
        .iter()
        .filter_map(|(_, e)| at(e))
        .map(|n| root(&mut parent, n))
        .collect();
    // Outputs made by different parts are asynchronous to each other: where two or more parts
    // that run something make outputs, each is a producer of its own and the caller's part takes
    // what each finished. Outputs that must arrive together are one group's, whose makers are
    // one part. A part made only of input nodes runs nothing: the caller sets its values.
    let runs: HashSet<usize> = (0..graph.nodes.len()).filter(|&n| !is_input(n)).map(|n| root(&mut parent, n)).collect();
    let mut apart: Vec<usize> = vec![];
    for n in graph.outputs.iter().filter_map(|(_, e)| at(e)) {
        let r = root(&mut parent, n);
        if runs.contains(&r) && !apart.contains(&r) {
            apart.push(r);
        }
    }
    if apart.len() < 2 {
        apart.clear();
    }
    if !graph.edges.iter().any(|e| e.asynchronous) && apart.is_empty() {
        return (unsplit(), vec![]);
    }
    let mut errors = vec![];
    // A node of an unknown component is refused by the program it falls in.
    let component = |n: &NodeSpec| match (gates.iter().find(|g| g.node == n.id), inputs.iter().find(|i| i.node == n.id)) {
        (Some(g), _) => Some(g.component(lib)),
        (_, Some(i)) => Some(i.component(lib)),
        _ => crate::parts::component(lib, graph, n),
    };
    // Observations are outputs of the caller's part, whatever part reads their edges: one name
    // each. One refused here is made by no part, which would say so again.
    let mut unobserved: HashSet<usize> = HashSet::new();
    for (k, e) in graph.edges.iter().enumerate() {
        if let Some(name) = &e.observe
            && (graph.outputs.iter().any(|(n, _)| n == name) || graph.edges[..k].iter().any(|d| d.observe.as_ref() == Some(name)))
        {
            unobserved.insert(k);
            errors.push(invalid(graph.edge_said(e), format!("observed as `{name}`, a name another output has")));
        }
    }
    let mut taken: Vec<Crossing> = vec![];
    let mut refused_inputs = graph.refused.clone();
    for (i, e) in graph.edges.iter().enumerate().filter(|(_, e)| e.asynchronous && !graph.refused.contains(&e.to)) {
        let shown = graph.edge_said(e);
        let (Some(f), Some(t)) = (at(&e.from), at(&e.to)) else {
            for end in [&e.from, &e.to] {
                if at(end).is_none() {
                    errors.push(invalid(end, format!("no node `{}`", end.node)));
                }
            }
            refused_inputs.push(e.to.clone());
            continue;
        };
        let (Some(fc), Some(tc)) = (component(&graph.nodes[f]), component(&graph.nodes[t])) else {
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
        let (rf, rt) = (root(&mut parent, f), root(&mut parent, t));
        let refused = if out.ty != inp.ty {
            Some(format!(
                "mismatched types: {} carries {}, {} takes {}",
                graph.end_said(&e.from), out.category_name(), e.to, inp.category_name()
            ))
        } else if !inp.asynchronous {
            Some(format!(
                "mismatched types: {} does not take an asynchronous edge",
                e.to
            ))
        } else {
            crate::compile::carried_late(out, how == Some(Out::Callable)).map(|reason| format!("mismatched types: {} carries {reason}", graph.end_said(&e.from)))
        };
        match (refused, waiting(e)) {
            (Some(reason), _) | (None, Err(reason)) => {
                errors.push(invalid(shown, reason));
                refused_inputs.push(e.to.clone());
            }
            (None, Ok(most)) => taken.push((i, rf, rt, out.clone(), how, most, None)),
        }
    }
    // The producer parts (their roots): those making outputs apart, then in the order first
    // read each part not joined to the outputs whose asynchronous edges reach another part. The
    // rest is the caller's part, the producer of what it finishes.
    let mut roots: Vec<usize> = apart;
    for &(_, rf, rt, ..) in &taken {
        if rf != rt && !asked_for.contains(&rf) && !roots.contains(&rf) {
            roots.push(rf);
        }
    }
    let reader = |rt: usize| roots.iter().position(|&r| r == rt);
    // The caller sets one input node at a time, so values it alone makes cannot be one group's.
    for (join, set) in together.iter().filter_map(|(j, set)| Some((j.as_ref()?, set))) {
        let Some(&first) = set.first().and_then(|n| index.get(n.as_str())) else { continue };
        let of = root(&mut parent, first);
        if roots.contains(&of) && (0..graph.nodes.len()).all(|n| root(&mut parent, n) != of || is_input(n)) {
            errors.push(invalid(join, "read asynchronously, and it joins input nodes alone, which the caller sets one at a time: its members cannot be known to arrive together"));
        }
    }
    // An edge whose source's program reads it is a late edge of that program, its value kept
    // across a change of size; it stays in the program's graph.
    taken.retain(|&(_, rf, rt, ..)| reader(rf) != reader(rt));
    let part_of: Vec<PartId> = (0..graph.nodes.len()).map(|n| reader(root(&mut parent, n))).collect();
    // Per node, the parts holding it: its own; an input node read by ordinary edges also every
    // part reading it so, and its own only where it is not alone there (joined, a producer of
    // input nodes) or an output reads it.
    let roots_of: Vec<usize> = (0..graph.nodes.len()).map(|n| root(&mut parent, n)).collect();
    let mut sizes: HashMap<usize, usize> = HashMap::new();
    roots_of.iter().for_each(|&r| *sizes.entry(r).or_default() += 1);
    let mut held_by: Vec<Vec<PartId>> = part_of.iter().map(|&k| vec![k]).collect();
    for e in graph.edges.iter().filter(|e| !e.asynchronous) {
        if let (Some(a), Some(b)) = (at(&e.from), at(&e.to))
            && !joins(a, b)
        {
            held_by[a].push(part_of[b]);
        }
    }
    for (n, by) in held_by.iter_mut().enumerate().filter(|(n, by)| is_input(*n) && by.len() > 1) {
        let alone = sizes[&roots_of[n]] == 1;
        let output = graph.outputs.iter().any(|(_, e)| at(e) == Some(n));
        if alone && !output && !roots.contains(&roots_of[n]) {
            by.remove(0);
        }
        let mut seen = HashSet::new();
        by.retain(|k| seen.insert(*k));
    }
    // An input node a part reads asynchronously and holds, reading it by an ordinary edge too:
    // there its program runs its source itself, so the edge is late in it.
    taken.retain(|t| at(&graph.edges[t.0].from).is_none_or(|f| !(is_input(f) && held_by[f].contains(&reader(t.2)))));
    let crossed: Vec<Crossed> =
        taken.iter().map(|t| Crossed { edge: t.0, from: reader(t.1), to: reader(t.2), waiting: t.5 }).collect();
    // The cores a part runs on: those of its first node that is the program's.
    let home = |k: usize| {
        let mut own = (0..graph.nodes.len()).filter(|&n| part_of[n] == Some(k) && !is_gate(n) && !is_input(n));
        lines.scheduler.group(own.next().and_then(|n| graph.nodes[n].unit.as_deref()))
    };
    let judged = lockstep::Parts {
        graph,
        of: &part_of,
        crossed: &crossed,
        component: &|n| component(&graph.nodes[n]),
        is_gate: &is_gate,
        is_input: &is_input,
        home: &home,
        joined: &|node| together.iter().find_map(|(j, set)| j.clone().filter(|_| set.iter().any(|n| n == node))),
        merge,
    };
    let mut lockstep = vec![None; graph.edges.len()];
    for c in &crossed {
        lockstep[c.edge] = Some(lockstep::apart(&judged, c).map_or(Ok(()), Err));
    }
    // Whether parts are in lockstep needs every asynchronous edge known: with one refused, the
    // parts are checked apart. Any other refusal is found again in the graph collapsed.
    let known = !graph.edges.iter().any(|e| e.asynchronous && refused_inputs.contains(&e.to));
    if known && lockstep.contains(&Some(Ok(()))) {
        return collapsed(graph, lib, gates, inputs, (lines, together), merge, &lockstep);
    }
    // Open functions cross as the nodes they are made over: known once it is known which
    // asynchronous edges arrive from another program (the rest are late in theirs).
    let arriving: HashSet<usize> = taken.iter().map(|t| t.0).collect();
    let arrives = |j: usize| arriving.contains(&j);
    for t in &mut taken {
        if t.4 == Some(Out::Callable) {
            let e = &graph.edges[t.0];
            match closure_of(lib, graph, &component, &at, gates, &arrives, &e.from) {
                Ok(c) => t.6 = Some(c),
                Err(reason) => {
                    errors.push(invalid(graph.edge_said(e), reason));
                    refused_inputs.push(e.to.clone());
                }
            }
        }
    }
    taken.retain(|t| t.4 != Some(Out::Callable) || t.6.is_some());
    // A producer reaching back to itself through the producers reading it.
    let reads: Vec<(usize, usize)> = taken
        .iter()
        .filter_map(|&(_, rf, rt, ..)| Some((reader(rf)?, reader(rt)?)))
        .collect();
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
    // Per producer, its sources: their ports, how each is written, the parts reading them;
    // last the caller's sources read by producers.
    let the_callers = roots.len();
    let mut producers: Vec<Vec<Source>> = (0..=the_callers).map(|_| vec![]).collect();
    for (i, rf, rt, out, how, most, called) in taken {
        let e = &graph.edges[i];
        let in_cycle = match (reader(rf), reader(rt)) {
            (Some(a), Some(b)) => reaches(b, a),
            _ => false,
        };
        let sources = &mut producers[reader(rf).unwrap_or(the_callers)];
        let s = match sources.iter().position(|(n, ..)| *n == e.from.node) {
            Some(s) => s,
            None => {
                sources.push((e.from.node.clone(), vec![], vec![], vec![], vec![]));
                sources.len() - 1
            }
        };
        let (_, ports, outs, readers, closures) = &mut sources[s];
        if !ports.iter().any(|p| p.name == out.name) {
            // A value handed on whole: emitted items stay emitted, open functions open,
            // anything else is one value.
            outs.push(match how {
                Some(o) if o.emits() => o,
                Some(Out::Callable) => Out::Callable,
                _ => Out::One,
            });
            ports.push(out);
            closures.push(called);
        }
        match readers.iter_mut().find(|(r, ..)| *r == reader(rt)) {
            // The edges share the values waiting: the smallest bound holds (`None`: none).
            Some((_, held, _)) => *held = [*held, most].into_iter().flatten().min(),
            None => readers.push((reader(rt), most, in_cycle)),
        }
    }
    let in_part = |e: &End| at(e).and_then(|n| part_of[n]);
    // A producer part made only of gates (the part of an asynchronous gated edge's gates).
    let gates_only = |k: usize| (0..graph.nodes.len()).filter(|&n| part_of[n] == Some(k)).all(is_gate);
    let mut callers = Graph {
        topology: graph.topology.clone(),
        outputs: graph.outputs.clone(),
        without: graph.without.clone(),
        held: graph.held.clone(),
        gated: graph.gated.clone(),
        refused: refused_inputs.clone(),
        ..Graph::default()
    };
    let mut callers_arrivals = vec![];
    let mut queues = vec![];
    let callers_shared = lines.callers.clone().unwrap_or_else(|| Shared::new(&lines.scheduler, lines.scheduler.group(None)));
    let gives = (!producers[the_callers].is_empty()).then(|| Gives {
        shared: callers_shared.clone(),
        sources: producers[the_callers]
            .iter()
            .map(|(n, ports, _, readers, closures)| {
                (
                    n.clone(),
                    gifts(ports, closures, |p| given_name(n, p)),
                    readers.iter().map(|&(r, ..)| r).collect(),
                )
            })
            .collect(),
    });
    let mut parts: Vec<Part> = producers[..the_callers]
        .iter()
        .enumerate()
        .map(|(k, sources)| Part {
            graph: Graph {
                topology: graph.topology.clone(),
                without: graph.without.clone(),
                held: graph.held.clone(),
                gated: graph.gated.clone(),
                refused: refused_inputs.clone(),
                ..Graph::default()
            },
            edges: vec![],
            arrivals: vec![],
            checked: None,
            inside: vec![],
            sources: sources
                .iter()
                .map(|(n, ports, _, readers, closures)| {
                    (
                        n.clone(),
                        gifts(ports, closures, |p| format!("{n}.{p}")),
                        readers.iter().map(|&(r, ..)| r).collect(),
                    )
                })
                .collect(),
            // A running program's line of the producer of the same nodes goes on.
            shared: {
                let own: HashSet<String> = (0..graph.nodes.len()).filter(|&n| part_of[n] == Some(k)).map(|n| graph.nodes[n].id.clone()).collect();
                lines.parts.iter().find(|(nodes, _)| *nodes == own).map_or_else(|| Shared::new(&lines.scheduler, home(k)), |(_, s)| s.clone())
            },
        })
        .collect();
    for (n, spec) in graph.nodes.iter().enumerate() {
        for k in &held_by[n] {
            match k {
                Some(k) => parts[*k].graph.nodes.push(spec.clone()),
                None => callers.nodes.push(spec.clone()),
            }
        }
    }
    for (k, sources) in producers.into_iter().enumerate() {
        let shared = if k == the_callers { callers_shared.clone() } else { parts[k].shared.clone() };
        for (node, ports, outs, readers, closures) in sources {
            for p in ports.iter().zip(&closures).filter(|(_, c)| c.is_none()).map(|(p, _)| p) {
                let end = End {
                    node: node.clone(),
                    port: p.name.into(),
                };
                if k == the_callers {
                    callers.outputs.push((given_name(&node, p.name), end));
                } else {
                    parts[k].graph.outputs.push((format!("{node}.{}", p.name), end));
                }
            }
            for (r, most, in_cycle) in readers {
                let queue = Queue {
                    values: VecDeque::new(),
                    carries: carries(&ports, &closures),
                    changes: changes(&ports, &closures),
                    most,
                    taken: 0,
                    replaced: 0,
            pile: None,
            piled: 0,
                    held: None,
                    in_cycle,
                    started: false,
                    observed: false,
                    drawn: true,
                    shown: graph.gated.iter().find(|(g, _)| *g == node).map_or(node.clone(), |(_, t)| t.source.node.clone()),
                    to_gates: r.is_some_and(gates_only),
                };
                queues.push((shared.clone(), (node.clone(), r), queue));
                let (into, arrivals) = match r {
                    Some(j) => {
                        let part = &mut parts[j];
                        (&mut part.graph, &mut part.arrivals)
                    }
                    None => (&mut callers, &mut callers_arrivals),
                };
                into.nodes.push(NodeSpec {
                    id: node.clone(),
                    component: String::new(),
                    knobs: vec![],
                    unit: None,
                    api: None,
                    on: vec![],
                    places: Default::default(),
                });
                arrivals.push(Arrival {
                    node: node.clone(),
                    ports: ports.clone(),
                    outs: outs.clone(),
                    opened: closures.clone(),
                    shared: shared.clone(),
                    reader: r,
                    observed: None,
                    holds: false,
                });
            }
        }
    }
    // An edge falls in the part of its source, an asynchronous one in the part reading it.
    // An observed edge a producer reads: the producer's program observes it, and each value
    // it finished reaches the caller's part as an asynchronous edge's does, through a node standing
    // for the observation (`observed NAME`), read by an output of that name; open functions
    // as the state words of the nodes they are made over, made again in the caller's part, whose
    // handle the observation hands out.
    let mut in_callers = vec![];
    for (i, e) in graph.edges.iter().enumerate() {
        let e = &EdgeSpec { observe: e.observe.clone().filter(|_| !unobserved.contains(&i)), ..e.clone() };
        // An ordinary edge from an input node falls in the part reading it.
        let from_input = at(&e.from).is_some_and(|a| at(&e.to).is_some_and(|b| !joins(a, b)));
        let end = if e.asynchronous || from_input { &e.to } else { &e.from };
        let Some(k) = in_part(end) else {
            callers.edges.push(e.clone());
            in_callers.push(i);
            continue;
        };
        parts[k].graph.edges.push(e.clone());
        parts[k].edges.push(i);
        let Some(name) = &e.observe else { continue };
        let shown = graph.edge_said(e);
        let source = at(&e.from).and_then(|n| component(&graph.nodes[n]));
        let Some((c, o)) = source.and_then(|c| Some((c.clone(), c.outputs.iter().position(|p| p.name == e.from.port)?))) else {
            continue;
        };
        let port = c.outputs[o].clone();
        let node = format!("observed {name}");
        let (gift, out, opened) = if c.functions.iter().any(|f| f.writes.contains(&Write::Output { port: o, how: Out::Callable })) {
            match closure_of(lib, graph, &component, &at, gates, &arrives, &e.from) {
                Ok(over) => (over.gift(), Out::Callable, Some(over)),
                Err(reason) => {
                    errors.push(invalid(&shown, reason));
                    continue;
                }
            }
        } else if port.stored.is_none() {
            // Refused by the producer's program, which observes it.
            continue;
        } else {
            (Gift::Stored(name.clone()), Out::One, None)
        };
        parts[k].sources.push((node.clone(), vec![gift], vec![None]));
        let queue = Queue {
            values: VecDeque::new(),
            carries: carries(std::slice::from_ref(&port), std::slice::from_ref(&opened)),
            // The caller's view: the last value made.
            changes: vec![None],
            most: Some(1),
            taken: 0,
            replaced: 0,
            pile: None,
            piled: 0,
            held: None,
            in_cycle: false,
            started: false,
            observed: true,
            drawn: false,
            shown: node.clone(),
            to_gates: false,
        };
        queues.push((parts[k].shared.clone(), (node.clone(), None), queue));
        callers.nodes.push(NodeSpec { id: node.clone(), component: String::new(), knobs: vec![], unit: None, api: None, on: vec![], places: Default::default() });
        if out == Out::One {
            callers.outputs.push((name.clone(), End { node: node.clone(), port: port.name.into() }));
        }
        let observed = Some(name.clone());
        callers_arrivals.push(Arrival { node, ports: vec![port], outs: vec![out], opened: vec![opened], shared: parts[k].shared.clone(), reader: None, observed, holds: false });
    }
    // An output a producer makes: its program makes it, and each value it finished reaches the
    // caller's part as an asynchronous edge's does, through a node standing for the output
    // (`output NAME`) that the caller's output of that name reads, holding the last value that
    // arrived in a run in which none did. The producer runs one value ahead, waiting until the
    // caller took it.
    let mut unmade = vec![];
    for (o, (name, end)) in callers.outputs.iter_mut().enumerate() {
        let Some(k) = in_part(end) else { continue };
        parts[k].graph.outputs.push((name.clone(), end.clone()));
        let made = at(end).and_then(|n| component(&graph.nodes[n])).and_then(|c| c.outputs.into_iter().find(|p| p.name == end.port));
        // Refused by the producer's program, which makes it.
        let Some(port) = made.filter(|p| p.stored.is_some()) else {
            unmade.push(o);
            continue;
        };
        let node = format!("output {name}");
        parts[k].sources.push((node.clone(), vec![Gift::Stored(name.clone())], vec![None]));
        let queue = Queue {
            values: VecDeque::new(),
            carries: carries(std::slice::from_ref(&port), &[None]),
            changes: changes(std::slice::from_ref(&port), &[None]),
            most: Some(1),
            taken: 0,
            replaced: 0,
            pile: None,
            piled: 0,
            held: None,
            in_cycle: false,
            started: false,
            observed: false,
            drawn: false,
            shown: node.clone(),
            to_gates: false,
        };
        queues.push((parts[k].shared.clone(), (node.clone(), None), queue));
        callers.nodes.push(NodeSpec { id: node.clone(), component: String::new(), knobs: vec![], unit: None, api: None, on: vec![], places: Default::default() });
        *end = End { node: node.clone(), port: port.name.into() };
        let ports = vec![port];
        callers_arrivals.push(Arrival { node, ports, outs: vec![Out::One], opened: vec![None], shared: parts[k].shared.clone(), reader: None, observed: None, holds: true });
    }
    let mut o = 0;
    callers.outputs.retain(|_| {
        o += 1;
        !unmade.contains(&(o - 1))
    });
    let split = Split {
        callers,
        edges: in_callers,
        arrivals: callers_arrivals,
        gives,
        lockstep,
        parts,
        queues,
    };
    (split, errors)
}

/// `graph` split with the edges `lockstep` lets go made ordinary ones, their parts one.
fn collapsed(
    graph: &Graph,
    lib: &Library,
    gates: &[Gate],
    inputs: &[crate::input::Input],
    (lines, together): (&Lines, &[Together]),
    merge: Merge,
    lockstep: &[Option<Result<(), String>>],
) -> (Split, Vec<Invalid>) {
    let gone: Vec<usize> = (0..lockstep.len()).filter(|&k| lockstep[k] == Some(Ok(()))).collect();
    let mut one = graph.clone();
    for &k in &gone {
        one.edges[k].asynchronous = false;
        // The knobs of an asynchronous edge: an ordinary one has none.
        one.edges[k].knobs.clear();
    }
    let (mut split, refused) = split(&one, lib, gates, inputs, lines, together, merge);
    for k in gone {
        split.lockstep[k] = Some(Ok(()));
        let node = &graph.edges[k].from.node;
        let part = split.parts.iter_mut().find(|p| own_nodes(p).contains(node)).expect("a producer's still");
        if !part.inside.contains(node) {
            part.inside.push(node.clone());
        }
    }
    (split, refused)
}

impl Split {
    /// Makes every queue of the lines not there yet (on a running program's lines, those
    /// there go on as they are).
    pub(crate) fn install(&self) {
        for (shared, key, queue) in &self.queues {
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
            let keys: HashSet<&(String, PartId)> = self.queues.iter().filter(|(s, ..)| Arc::ptr_eq(s, shared)).map(|(_, k, _)| k).collect();
            shared.lock().queues.retain(|k, _| keys.contains(k));
        }
    }

    /// Each of `producers` (a running program's) compiled anew from its part here, where that
    /// observes other edges or ports hold other parts, taking over what it runs;
    /// values waiting that are made of something else than the edges now carry are dropped.
    /// The producers wait until what is returned is dropped. Each is compiled anew and made ready
    /// first: nothing changed where one of them cannot be, or failed until then; then all take
    /// over, the queues not there yet made. Where observing changes how the graph falls into
    /// parts (an observed edge of a type of members holds every member, each its own edge
    /// joining its source to the reader), a part no producer ran is started, and a producer
    /// whose part is gone stops.
    pub(crate) fn remake(
        &mut self,
        producers: &mut Vec<Producer>,
        lib: &Library,
        gates: &[Gate],
        inputs: &[crate::input::Input],
    ) -> Result<Paused, Vec<Invalid>> {
        let paused = Paused::new(producers);
        let other = |(shared, key, queue): &&(Arc<Shared>, (String, PartId), Queue)| shared.lock().queues.get(key).is_some_and(|q| q.carries != queue.carries);
        let changed: Vec<_> = self.queues.iter().filter(other).cloned().collect();
        let mut anew = vec![];
        let mut refused = None;
        let mut gone = vec![];
        for (k, p) in producers.iter_mut().enumerate() {
            let Some(at) = self.parts.iter().position(|part| own_nodes(part) == p.nodes) else {
                gone.push(k);
                continue;
            };
            let sources = changed.iter().filter(|(s, ..)| Arc::ptr_eq(s, &p.shared)).map(|(_, (node, _), _)| node.clone()).collect();
            let engines = self.parts[at].checked.as_ref().map(|c| c.engines.clone());
            match p.remake(self.parts.swap_remove(at), lib, gates, inputs, sources) {
                Ok(made) => {
                    if made.is_some() {
                        p.engines = engines.expect("checked in the gathering");
                    }
                    anew.extend(made.map(|made| (k, made)));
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
        let failed = || anew.iter().find_map(|&(k, _)| producers[k].shared.lock().failed.clone());
        if let Some(e) = refused.or_else(|| failed().map(|f| vec![invalid(&f.at, &f.reason)])) {
            return Err(e);
        }
        self.install();
        for (k, made) in anew {
            producers[k].take_over(made);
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
        Ok(paused)
    }

    /// Every producer's part checked as the caller's part is ([`Program::checked`]), no code
    /// made: what makes each kept in its part, or every refusal found. A part a
    /// running producer of `producers` runs is checked on its engines, which its program
    /// compiled anew runs on.
    pub(crate) fn check_parts(
        &mut self,
        lib: &Library,
        options: Options,
        (gates, inputs): (&[Gate], &[crate::input::Input]),
        producers: &[Producer],
    ) -> Vec<Invalid> {
        let mut refused = vec![];
        for part in &mut self.parts {
            let own = own_nodes(part);
            let reuse = producers.iter().find(|p| p.nodes == own).map_or(&[][..], |p| &p.engines[..]);
            let given = (&part.arrivals[..], gates, inputs);
            let (planned, wrong) = plan_nodes(&part.graph, lib, given);
            refused.extend(wrong);
            match Program::checked(&part.graph, lib, options, given, reuse, &planned, (&part.shared.scheduler, None)) {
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
