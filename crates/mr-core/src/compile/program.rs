//! Compiling: a graph and its library made into a program, step by step.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crate::{
    gate, Knobs, Library,
    asynchronous::{self, Arrival},
    backend::Plan,
    graph::Graph,
    model::{Domain, Out, Write},
};
use super::{
    Call, Node, NodeState, Program, Slot,
    arrived::arrived_shadows,
    bind::{find, missing_inputs, writers},
    builds::{BuildWhen, Form, build_timed},
    crossed::crossed_shadows,
    edges::{EdgeHow, edge_origins, edge_report, in_graph_order},
    engines::{Devices, Engine, choose, splits},
    failure::{Invalid, invalid, panic_text},
    fuse::{fusions, needed},
    late::{LateOf, carried_late, shadow_copies, shadows_in_order},
    nodes::check_declaration,
    options::{Builds, Options},
    order::order,
    place::{handles, host_reads, place},
    rounds::{Iterated, rounds_of},
};

impl Program {
    /// Checks `graph` and prepares it to run on the devices the library's APIs reach on this
    /// host, with the default [`Options`]. Every problem found is returned, each on the node or
    /// edge at fault.
    pub fn compile(graph: &Graph, lib: &Library) -> Result<Program, Vec<Invalid>> {
        Program::compile_with(graph, lib, Options::default())
    }

    /// [`Program::compile`] with `options`. A crash while compiling (in the compiler, or in a
    /// part it calls into) is returned as a problem of "the compiler"; the caller lives on.
    pub fn compile_with(
        graph: &Graph,
        lib: &Library,
        options: Options,
    ) -> Result<Program, Vec<Invalid>> {
        Program::compile_from(graph, lib, options, None)
    }

    /// [`Program::compile_with`]; given a running program of the same graph but for what is
    /// observed (`old`), the new one is compiled on its engines and takes over what runs:
    /// its node objects (their state), its slots (late values among them), its producers.
    pub(super) fn compile_from(
        graph: &Graph,
        lib: &Library,
        options: Options,
        old: Option<&mut Program>,
    ) -> Result<Program, Vec<Invalid>> {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let (featured, features, origins) = crate::features::apply_with_origins(graph, lib)?;
            let featured = crate::parts::apply(&featured, lib)?;
            let (expanded, inputs) = &crate::input::expand(&featured, lib)?;
            let gated = gate::expand(expanded, lib, options.gates_async, inputs)?;
            let said = |mut errors: Vec<Invalid>| {
                gated.rename(&mut errors);
                errors
            };
            // Compiled anew, the program goes on with the running one's producers' lines.
            let lines = old.as_ref().map_or_else(Default::default, |o| asynchronous::lines(&o.producers, o.gives.as_ref().map(|g| &g.0)));
            let mut split = asynchronous::split(&gated.graph, lib, &gated.gates, inputs, &lines).map_err(said)?;
            let reuse = old.as_ref().map_or(vec![], |o| o.engines.clone());
            let mut program =
                Program::compile_unguarded(&split.frame, lib, options, &split.arrivals, &gated.gates, inputs, &reuse)
                    .map_err(said)?;
            let gives = split.gives.take();
            let old_gives = match old {
                Some(old) => {
                    // Nothing changed where it cannot take over: then the queues an
                    // observation adds, each producer compiled anew on its thread, what the
                    // frame runs, and the queues no observation needs any more removed.
                    let map = program.mapping(old).map_err(|e| vec![invalid("the program", e)])?;
                    split.install();
                    split.remake(&mut old.producers).map_err(said)?;
                    program.take_over(old, &map);
                    split.prune();
                    program.gives.take()
                }
                None => {
                    program.producers = split.start(lib, options, &gated.gates, inputs).map_err(said)?;
                    None
                }
            };
            for p in &program.producers {
                program.edges.extend(p.edges.iter().cloned());
            }
            if let Some(gives) = gives {
                // Taken over, the old program's queues to its producers go on.
                let gives = old_gives.map_or(gives, |(g, _)| g);
                // The outputs it gives are no outputs of the graph.
                let names: HashSet<&String> = gives.names().collect();
                let (given, outputs) = program.outputs.drain(..).partition(|(n, _)| names.contains(n));
                program.outputs = outputs;
                let given: Vec<(String, usize)> = given;
                let from_frame: HashSet<String> = gated
                    .graph
                    .edges
                    .iter()
                    .filter(|e| {
                        e.asynchronous && gives.gives(&e.from.node) && program.producers.iter().any(|p| p.has(&e.to.node))
                    })
                    .map(|e| format!("{} -> {}", e.from, e.to))
                    .collect();
                for e in program.edges.iter_mut().filter(|e| from_frame.contains(&e.edge)) {
                    e.replaces = true;
                }
                program.gives = Some((gives, given));
            }
            gated.show(&mut program.edges);
            in_graph_order(&mut program.edges, expanded);
            program.edge_of = edge_origins(&program.edges, graph, &featured, &origins);
            program.source = Some((graph.clone(), options));
            program.features = features;
            Ok(program)
        }))
        .unwrap_or_else(|panic| {
            Err(vec![invalid("the compiler", format!("panicked: {}", panic_text(&*panic)))])
        })
    }

    pub(crate) fn compile_unguarded(
        graph: &Graph,
        lib: &Library,
        options: Options,
        arrivals: &[Arrival],
        gates: &[gate::Gate],
        inputs: &[crate::input::Input],
        reuse: &[Engine],
    ) -> Result<Program, Vec<Invalid>> {
        let devices = Devices::of(lib);
        let mut errors = vec![];
        let device_names = || {
            devices
                .slots
                .iter()
                .map(|d| d.name)
                .collect::<Vec<_>>()
                .join(", ")
        };
        // Kernels by name, with their devices; the default kernel has no name.
        let mut kernels: HashMap<Option<&str>, Vec<usize>> = HashMap::new();
        kernels.insert(None, devices.host.into_iter().collect());
        for (name, list) in &graph.kernels {
            let mut ds = vec![];
            for d in list {
                match devices.slots.iter().position(|s| s.name == d) {
                    Some(i) if !ds.contains(&i) => ds.push(i),
                    Some(_) => errors.push(invalid(name, format!("device `{d}` given twice"))),
                    None => errors.push(invalid(
                        name,
                        format!(
                            "no device `{d}` in this run (there are: {})",
                            device_names()
                        ),
                    )),
                }
            }
            if kernels.insert(Some(name), ds).is_some() {
                errors.push(invalid(name, "a second kernel with this name"));
            }
        }
        let mut nodes: Vec<Node> = vec![];
        let mut dynamic = vec![];
        // Per node, whether its component made it (its node object chooses code by what its
        // inputs offer, so it is made again once they are known).
        let mut made = vec![];
        let mut exec = vec![];
        let mut engines: Vec<Engine> = reuse.to_vec();
        let mut slot_count = 0;
        let mut feature_own: Vec<(Call, usize)> = vec![];
        for spec in &graph.nodes {
            if nodes.iter().any(|n| n.id == spec.id) {
                errors.push(invalid(&spec.id, "a second node with this id"));
                continue;
            }
            let arrival = arrivals.iter().find(|a| a.node == spec.id);
            let gate = gates.iter().find(|g| g.node == spec.id);
            let input = inputs.iter().find(|i| i.node == spec.id);
            let Some(decl) = arrival
                .map(|a| a.component(lib))
                .or_else(|| gate.map(|g| g.component(lib)))
                .or_else(|| input.map(|i| i.component(lib)))
                .or_else(|| crate::parts::component(lib, graph, spec))
            else {
                errors.push(invalid(
                    &spec.id,
                    format!("no component `{}` in the library", spec.component),
                ));
                continue;
            };
            if let Err(e) = check_declaration(&decl, lib) {
                errors.push(invalid(
                    &spec.id,
                    format!(
                        "component `{}` declares itself wrongly: {e}",
                        spec.component
                    ),
                ));
                continue;
            }
            // As made without the features traced off for it: its node object is called by
            // its component's own function indices.
            let (decl, own) = crate::features::strip(decl, &graph.without(&spec.id));
            feature_own.extend(own.iter().enumerate().filter(|&(f, &k)| f != k).map(|(f, &k)| ((nodes.len(), f), k)));
            let Some(kernel) = kernels.get(&spec.kernel.as_deref()) else {
                errors.push(invalid(
                    &spec.id,
                    format!("no kernel `{}`", spec.kernel.as_deref().unwrap_or_default()),
                ));
                continue;
            };
            let chosen = match choose(lib, &devices, kernel, spec, &decl) {
                Ok(c) => c,
                Err(e) => {
                    errors.push(invalid(&spec.id, e));
                    continue;
                }
            };
            if chosen.len() > 1
                && let Err(e) = splits(&decl)
            {
                errors.push(invalid(&spec.id, e));
                continue;
            }
            let mut parts = vec![];
            for (device, api) in chosen {
                let (device, (api_name, api)) = (devices.slots[device].name, &lib.apis[api]);
                match engines
                    .iter()
                    .position(|e| e.device == device && e.api == *api_name)
                {
                    Some(e) => parts.push(e),
                    None => match (api.open)(device) {
                        Ok(backend) => {
                            engines.push(Engine {
                                device,
                                api: api_name,
                                facts: api.facts,
                                backend: Arc::from(backend),
                            });
                            parts.push(engines.len() - 1);
                        }
                        Err(err) => errors.push(invalid(
                            device,
                            format!("cannot be opened for `{api_name}`: {err}"),
                        )),
                    },
                }
            }
            if !errors.is_empty() {
                continue;
            }
            let mut knobs = crate::parts::knobs(
                Knobs {
                    values: decl.knobs.iter().map(|k| (k.name, k.default)).collect(),
                    without: graph.without(&spec.id),
                    ..Knobs::default()
                },
                &decl,
                &graph.held(&spec.id),
            );
            for (name, value) in &spec.knobs {
                match knobs.values.iter_mut().find(|(n, _)| n == name) {
                    Some(k) => k.1 = *value,
                    None => errors.push(invalid(
                        &spec.id,
                        format!("`{}` has no knob `{name}`", spec.component),
                    )),
                }
            }
            // As the declaration: an input node a producer reads arrives here as its values.
            dynamic.push(match (arrival, input, gate) {
                (Some(a), _, _) => a.receiver(),
                (_, Some(i), _) => i.giver(),
                (_, _, Some(g)) => match g.crossing() {
                    Ok(node) => node,
                    Err(e) => {
                        errors.push(invalid(&spec.id, e));
                        continue;
                    }
                },
                _ => (decl.new)(&knobs),
            });
            made.push(input.is_none() && arrival.is_none() && gate.is_none());
            exec.push(parts);
            let slots = (slot_count..slot_count + decl.outputs.len()).collect();
            slot_count += decl.outputs.len();
            let bound = vec![None; decl.inputs.len()];
            nodes.push(Node {
                id: spec.id.clone(),
                decl,
                knobs,
                bound,
                slots,
            });
        }
        if !errors.is_empty() {
            return Err(errors);
        }

        // Edges marked `iterated`, bound apart from the rest (see `Iterated`).
        let mut iterated: Vec<Iterated> = vec![];
        // Inputs bound by edges marked `late`, each with its source's slot (a stored value) or
        // its source (an open one): bound once every edge is.
        let mut late_stored: Vec<((usize, usize), LateOf)> = vec![];
        let mut late_open: Vec<((usize, usize), (usize, usize))> = vec![];
        // Per edge of the graph, the input it binds (node, input), once bound.
        let mut ends: Vec<Option<(usize, usize)>> = vec![None; graph.edges.len()];
        for (k, edge) in graph.edges.iter().enumerate() {
            let at = format!("{} -> {}", edge.from, edge.to);
            let declared = edge.declared_knobs();
            for (name, _) in &edge.knobs {
                if !declared.iter().any(|k| k.name == name) {
                    let has: Vec<_> = declared.iter().map(|k| k.name).collect();
                    errors.push(invalid(&at, format!(
                        "the edge has no knob `{name}` (its timing, {}, declares {})",
                        edge.timing(),
                        if has.is_empty() { "none".to_string() } else { has.join(", ") }
                    )));
                }
            }
            let (from, to) = match (
                find(&nodes, &edge.from, true),
                find(&nodes, &edge.to, false),
            ) {
                (Ok(f), Ok(t)) => (f, t),
                (f, t) => {
                    errors.extend([f.err(), t.err()].into_iter().flatten());
                    continue;
                }
            };
            let (out, inp) = (
                &nodes[from.0].decl.outputs[from.1],
                &nodes[to.0].decl.inputs[to.1],
            );
            if out.ty != inp.ty {
                errors.push(invalid(
                    &at,
                    format!(
                        "mismatched types: {} carries {}, {} takes {}",
                        edge.from, crate::input::type_name(lib, out), edge.to, crate::input::type_name(lib, inp)
                    ),
                ));
            } else if edge.iterated {
                if iterated.iter().any(|it: &Iterated| it.input == to) {
                    errors.push(invalid(&at, format!("{} already has an iterated edge", edge.to)));
                } else {
                    iterated.push(Iterated {
                        at,
                        input: to,
                        slot: nodes[from.0].slots[from.1],
                    });
                    ends[k] = Some(to);
                }
            } else if nodes[to.0].bound[to.1].is_some() {
                errors.push(invalid(&at, format!("{} is already bound", edge.to)));
            } else if edge.late
                || (edge.asynchronous && !arrivals.iter().any(|a| a.node == edge.from.node))
            {
                let open = nodes[from.0].decl.functions.iter().any(|f| {
                    f.writes.contains(&Write::Output { port: from.1, how: Out::Callable })
                });
                if let Some(reason) = carried_late(lib, out, open) {
                    errors.push(invalid(&at, format!("mismatched types: {} carries {reason}", edge.from)));
                }
                // Bound once every edge is: an open value to the node of the source's state as
                // it ended the frame before, a stored one to a slot of its own.
                if open {
                    late_open.push((to, from));
                } else {
                    late_stored.push((to, LateOf::Slot(nodes[from.0].slots[from.1])));
                }
                nodes[to.0].bound[to.1] = Some(usize::MAX);
                ends[k] = Some(to);
            } else {
                nodes[to.0].bound[to.1] = Some(nodes[from.0].slots[from.1]);
                ends[k] = Some(to);
            }
        }
        for it in &iterated {
            let (n, i) = it.input;
            if nodes[n].bound[i].is_none() {
                errors.push(invalid(
                    &it.at,
                    format!(
                        "{}.{} has no value for the first round: bind it by an edge that is not iterated too",
                        nodes[n].id, nodes[n].decl.inputs[i].name
                    ),
                ));
            }
        }
        for n in &nodes {
            errors.extend(missing_inputs(n));
        }
        // Per node made again for what arrives, late or across a gate, its original (itself
        // where it is given words); per slot that may hold its type's empty value, the node of
        // that value. What arrived first: open functions crossing a gate may call it; then the
        // gates, making the late edges' nodes their open functions call; then the other late
        // edges'.
        let (mut shadow, mut empty) = (HashMap::new(), HashMap::new());
        let arriving = arrived_shadows(&mut nodes, &mut exec, &mut dynamic, &mut slot_count, arrivals, lib, &mut shadow, &mut empty)
            .unwrap_or_else(|e| {
                errors.extend(e);
                vec![]
            });
        let arrived_own: HashMap<Call, usize> = arriving.iter().flat_map(|a| a.own.iter().copied()).collect();
        let (mut late_of, mut late_done) = (HashMap::new(), vec![false; late_open.len()]);
        let (crossings, crossed_own, crossed_root) = crossed_shadows(
            &mut nodes,
            &mut exec,
            &mut dynamic,
            &mut slot_count,
            gates,
            arrivals,
            &mut late_open,
            &mut late_done,
            &mut late_stored,
            &mut late_of,
            &mut empty,
            &arrived_own,
            lib,
        )
        .unwrap_or_else(|e| {
            errors.extend(e);
            Default::default()
        });
        let rest: Vec<usize> = (0..late_open.len()).filter(|&l| !late_done[l]).collect();
        if let Err(e) = shadows_in_order(
            &mut nodes,
            &mut exec,
            &mut dynamic,
            &mut slot_count,
            &mut late_stored,
            (&late_open, &mut late_done, &rest),
            lib,
            &mut late_of,
            &mut empty,
        ) {
            errors.extend(e);
        }
        shadow.extend(late_of.iter().map(|(&o, &s)| (s, o)));
        for c in &crossings {
            shadow.extend(c.shadows.iter().map(|&s| (s, s)));
        }
        // The nodes the system made for late and asynchronous edges and gates are made by
        // their components too.
        made.resize(nodes.len(), true);
        // Slots of edges marked `late`, after every output's, each with its source's slot (an
        // output's, or another late input's once that has its own).
        let mut late: HashMap<usize, usize> = HashMap::new();
        let mut todo = late_stored.clone();
        while !todo.is_empty() {
            let before = todo.len();
            let mut k = 0;
            while k < todo.len() {
                let ((n, i), of) = todo[k];
                let source = match of {
                    LateOf::Slot(s) => s,
                    LateOf::Input(m, j) => match nodes[m].bound[j].filter(|s| late.contains_key(s)) {
                        Some(s) => s,
                        None => {
                            k += 1;
                            continue;
                        }
                    },
                };
                let slot = slot_count + late.len();
                late.insert(slot, source);
                nodes[n].bound[i] = Some(slot);
                todo.remove(k);
            }
            // One carrying an input an error left unbound binds nothing.
            if todo.len() == before {
                break;
            }
        }
        let mut ports: Vec<crate::Port> = nodes
            .iter()
            .flat_map(|n| n.decl.outputs.iter().cloned())
            .collect();
        let mut writer = writers(&nodes);
        let mut lates: Vec<(usize, usize)> = late.iter().map(|(&l, &s)| (l, s)).collect();
        lates.sort();
        for &(l, source) in &lates {
            ports.push(ports[source].clone());
            writer.insert(l, writer[&source]);
        }
        let mut slot_count = slot_count + late.len();
        // A fed input whose node reads its first value's slot on another input too: a slot of
        // its own, given that value before the first round.
        let mut copies: HashMap<usize, usize> = HashMap::new();
        for it in &iterated {
            let (n, i) = it.input;
            let Some(first) = nodes[n].bound[i].filter(|&s| s < slot_count) else { continue };
            if nodes[n].bound.iter().enumerate().any(|(j, b)| j != i && *b == Some(first)) {
                copies.insert(slot_count, first);
                ports.push(ports[first].clone());
                writer.insert(slot_count, writer[&first]);
                nodes[n].bound[i] = Some(slot_count);
                slot_count += 1;
            }
        }
        // What each input's provider offers of its type's optional functions; a node object
        // made again with it chooses its code (never while running); a reader requiring a
        // function its provider lacks gets the type's adapter, or is refused without one.
        for n in 0..nodes.len() {
            let mut offered = vec![];
            for (i, inp) in nodes[n].decl.inputs.iter().enumerate() {
                // A late edge left unbound by an error found already binds nothing.
                let Some(slot) = nodes[n].bound[i].filter(|&s| s < ports.len()) else { continue };
                let given = &ports[slot].offers;
                offered.extend(given.iter().map(|&name| (i, name)));
                for &(name, how) in &inp.uses {
                    let adapter = inp.type_fn_named(name).is_some_and(|f| !f.adapter.is_empty());
                    if how == crate::Use::Requires && !given.contains(&name) && !adapter {
                        errors.push(invalid(
                            &nodes[n].id,
                            format!(
                                "requires `{name}` of {}.{}, which its provider does not offer and its type has no adapter for",
                                nodes[n].id, inp.name
                            ),
                        ));
                    }
                }
            }
            if !offered.is_empty() {
                nodes[n].knobs.offered = offered;
                if made[n] {
                    dynamic[n] = (nodes[n].decl.new)(&nodes[n].knobs);
                }
            }
        }

        let mut outputs = vec![];
        for (name, e) in &graph.outputs {
            match find(&nodes, e, true) {
                Ok((n, p)) => {
                    let port = &nodes[n].decl.outputs[p];
                    if port.stored.is_none() {
                        errors.push(invalid(e, format!("mismatched types: output `{name}` carries {}, which has no stored form", crate::input::type_name(lib, port))));
                    }
                    outputs.push((name.clone(), nodes[n].slots[p]));
                    for &x in &exec[n] {
                        let engine = &engines[x];
                        if !engine.facts.native && port.stored.is_none() {
                            errors.push(invalid(
                                e,
                                format!(
                                    "output `{name}` is in {} and {} has no stored form to bring it back",
                                    engine.on(),
                                    crate::input::type_name(lib, port)
                                ),
                            ));
                        }
                    }
                }
                Err(err) => errors.push(err),
            }
        }
        // Observed edges: the value their input takes, handed out as an output node's is (an
        // iterated edge's: its source's, joined after the rounds); an open one as a handle.
        let mut open_observed: Vec<(String, (usize, usize), usize)> = vec![];
        for (k, edge) in graph.edges.iter().enumerate() {
            let (Some(name), Some(to)) = (&edge.observe, ends[k]) else {
                continue;
            };
            let at = format!("{} -> {}", edge.from, edge.to);
            if graph.outputs.iter().any(|(n, _)| n == name)
                || graph.edges[..k].iter().any(|e| e.observe.as_ref() == Some(name))
            {
                errors.push(invalid(&at, format!("observed as `{name}`, a name another output has")));
                continue;
            }
            let Ok((n, p)) = find(&nodes, &edge.from, true) else {
                continue;
            };
            // Open functions that crossed a gate: those of the nodes made again past it.
            let (n, p) = crossed_root.get(&n).copied().unwrap_or((n, p));
            let slot = match iterated.iter().find(|it| it.input == to) {
                Some(it) if edge.iterated => it.slot,
                _ => nodes[to.0].bound[to.1].expect("a bound edge"),
            };
            let port = &nodes[n].decl.outputs[p];
            let open = nodes[n].decl.functions.iter().any(|f| f.writes.contains(&Write::Output { port: p, how: Out::Callable }));
            if open {
                open_observed.push((name.clone(), (n, p), slot));
            } else if port.stored.is_none() {
                errors.push(invalid(&at, format!(
                    "observed, and it carries {}, which has no stored form to hand out",
                    crate::input::type_name(lib, port)
                )));
            } else {
                outputs.push((name.clone(), slot));
            }
        }
        // Open functions observed where a producer reads them: those of the nodes made again
        // for what arrived, read from their first node's output.
        for a in arriving.iter().filter(|a| a.observed.is_some()) {
            let first = a.shadows[0];
            let p = nodes[first].slots.iter().position(|&s| s == a.root).expect("the first node's output");
            open_observed.push((a.observed.clone().expect("filtered"), (first, p), a.root));
        }
        if !errors.is_empty() {
            return Err(errors);
        }

        let plan_gates: HashSet<usize> =
            nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| gates.iter().any(|g| g.node == n.id) && !arrivals.iter().any(|a| a.node == n.id))
            .map(|(i, _)| i)
            .collect();
        let mut plan = Plan {
            nodes,
            writer,
            late,
            copies,
            ports,
            shadow,
            empty,
            inline: HashSet::new(),
            for_machine: options.for_machine,
            caches: lib.apis.iter().map(|(_, api)| api.cache).collect(),
        };
        let states: Vec<NodeState> = plan
            .nodes
            .iter()
            .enumerate()
            .map(|(n, node)| NodeState {
                // A node writing state is never split: its one engine.
                owner: (!engines[exec[n][0]].facts.native
                    && node.decl.functions.iter().any(|f| f.writes_state()))
                .then_some(exec[n][0]),
                copies: HashMap::new(),
                stale: false,
                changes: 0,
            })
            .collect();
        let (mut native_open, mut shadow_engines) = place(&plan, &engines, &exec, &states, &dynamic, &mut errors);
        // A shadow of a node made again for what crossed or arrived, or of another shadow,
        // takes its words on the engines it is called on: that node is given them there too
        // (along a chain of shadows, each).
        loop {
            let mut grew = false;
            for (s, es) in shadow_engines.clone() {
                let o = plan.shadow[&s];
                if o != s && plan.shadow.contains_key(&o) {
                    let to = shadow_engines.entry(o).or_default();
                    let before = to.len();
                    to.extend(es);
                    grew |= to.len() > before;
                }
            }
            if !grew {
                break;
            }
        }
        if !errors.is_empty() {
            return Err(errors);
        }
        let handles = handles(&plan, &engines, &exec, &states, &dynamic, &mut native_open, open_observed);
        // A gate carrying open functions runs after the nodes they are made over are written,
        // and what it carries is given to the nodes made again past it before they are called.
        let mut given_after: Vec<(Call, Call)> = vec![];
        for c in &crossings {
            given_after.push(((c.gate, 0), plan.writer[&c.source]));
            for &s in c.shadows.iter().chain(&c.carried) {
                given_after.extend((0..plan.nodes[s].decl.functions.len()).map(|f| ((s, f), (c.gate, 0))));
            }
            // The stored values read cross as they are this frame (a late one: as it was).
            for &(m, i) in &c.values {
                if let Some(slot) = plan.nodes[m].bound[i].filter(|s| !plan.late.contains_key(s))
                    && let Some(&w) = plan.writer.get(&slot)
                {
                    given_after.push(((c.gate, 0), w));
                }
            }
        }
        let (mut schedule, blocks) = order(&plan, &iterated, &given_after)?;
        let rounds = rounds_of(lib, &plan, &iterated, blocks, &outputs)?;
        let marks: HashMap<(usize, usize), bool> = graph
            .edges
            .iter()
            .zip(&ends)
            .filter_map(|(e, end)| Some(((*end)?, e.fuse?)))
            .collect();
        let (inline, why) = fusions(&plan, &engines, &exec, &marks, options.fuse);
        let edges = edge_report(&plan, &engines, &exec, graph, &ends, &inline, &why);
        for (e, shown) in graph.edges.iter().zip(&edges) {
            match (&shown.how, e.fuse) {
                (EdgeHow::Stored(reason), Some(true)) if options.fuse => {
                    errors.push(invalid(&shown.edge, format!("marked `fuse`, and it cannot be: {reason}")))
                }
                (EdgeHow::CompiledIn | EdgeHow::Called, Some(_)) => errors.push(invalid(
                    &shown.edge,
                    "marked `fuse` or `apart`, and it carries an open function, which always runs where its caller runs",
                )),
                _ => {}
            }
        }
        if !errors.is_empty() {
            return Err(errors);
        }
        // The dynamic form: every function run, every output stored.
        let full = schedule.clone();
        let shadow_copy = shadow_copies(&plan, &full, &rounds, &states, &shadow_engines);
        if options.fuse {
            plan.inline = inline.clone();
            let needed = needed(&plan, outputs.iter().map(|o| o.1));
            plan.inline = HashSet::new();
            let fused: HashSet<usize> = inline
                .iter()
                .map(|&(n, _, i)| plan.nodes[n].bound[i].expect("a fused read is bound"))
                .collect();
            // A writer whose every read was fused is not run (the rule made it pure, writing
            // that one output).
            schedule.retain(|&(n, f)| {
                let decl = &plan.nodes[n].decl.functions[f];
                let slots: Vec<usize> = (0..plan.nodes[n].slots.len())
                    .filter(|&p| decl.writes_output(p))
                    .map(|p| plan.nodes[n].slots[p])
                    .collect();
                !(slots.iter().any(|s| fused.contains(s))
                    && slots.iter().all(|s| !needed.contains(s)))
            });
        }
        // What a function needs built on engine `e`: code of an API that is not native, or of
        // one that is, for a function with fused reads.
        let wants = |inline: &HashSet<(usize, usize, usize)>, n: usize, f: usize, e: usize| {
            let fused = inline.iter().any(|&(m, g, _)| (m, g) == (n, f));
            (!engines[e].facts.native || fused)
                && plan.nodes[n].decl.functions[f].domain != Domain::Open
        };
        let keys = |inline: &HashSet<(usize, usize, usize)>,
                    schedule: &[(usize, usize)]|
         -> Vec<(usize, usize, usize)> {
            schedule
                .iter()
                .flat_map(|&(n, f)| exec[n].iter().map(move |&e| (n, f, e)))
                .filter(|&(n, f, e)| wants(inline, n, f, e))
                .collect()
        };
        let reads = |schedule: &[(usize, usize)]| {
            host_reads(&plan, &exec, &engines, schedule, &native_open, &outputs, &rounds)
        };
        let fused_keys: Vec<(usize, usize, usize)> = keys(&inline, &schedule)
            .into_iter()
            .filter(|&(n, f, _)| inline.iter().any(|&(m, g, _)| (m, g) == (n, f)))
            .collect();
        let later = options.builds == Builds::Background && !fused_keys.is_empty();
        let (now, form, pending) = if later {
            // Run at once in the dynamic form; the fused one is built apart.
            let form = Form {
                inline: inline.clone(),
                host_reads: reads(&schedule),
                schedule,
            };
            let pending = (form, fused_keys.clone());
            (
                keys(&HashSet::new(), &full),
                Form {
                    inline: HashSet::new(),
                    host_reads: reads(&full),
                    schedule: full,
                },
                Some(pending),
            )
        } else {
            let inline = if options.fuse { inline } else { HashSet::new() };
            (
                keys(&inline, &schedule),
                Form {
                    host_reads: reads(&schedule),
                    inline,
                    schedule,
                },
                None,
            )
        };
        plan.inline = form.inline.clone();
        let mut built = HashMap::new();
        let mut build_costs = vec![];
        for (n, f, e) in now {
            let engine = &engines[e];
            let (made, cost) =
                build_timed(&*engine.backend, engine.api, &plan, (n, f), BuildWhen::Compile);
            build_costs.push(cost);
            match made {
                Ok(b) => {
                    built.insert((n, f, e), b);
                }
                Err(e) => errors.push(e),
            }
        }
        if !errors.is_empty() {
            return Err(errors);
        }
        let mut program = Program {
            plan,
            dynamic,
            exec,
            engines,
            schedule: form.schedule,
            rounds,
            keys: HashMap::new(),
            native_open,
            shadow_engines,
            shadow_copy,
            frames_run: 0,
            empty_now: HashSet::new(),
            own_fn: arriving.iter().flat_map(|a| a.own.iter().copied()).chain(crossed_own).chain(feature_own).collect(),
            crossings,
            given: HashMap::new(),
            kept: HashSet::new(),
            arrived_root: arriving.iter().flat_map(|a| a.shadows.iter().map(move |&s| (s, a.root))).collect(),
            arriving,
            slots: (0..slot_count).map(|_| Slot::default()).collect(),
            last: (0..slot_count).map(|_| Slot::default()).collect(),
            scratch: vec![vec![]; slot_count],
            host_reads: form.host_reads,
            outputs,
            hands_on: plan_gates,
            handles,
            source: None,
            features: vec![],
            edge_of: vec![],
            built,
            states,
            emit_room: HashMap::new(),
            waits: 0,
            edges,
            pending: None,
            build_failures: vec![],
            build_costs,
            knob_changes: 0,
            checking: None,
            swap_checks: options.swap_checks,
            checks: vec![],
            starts: HashMap::new(),
            running: vec![],
            inside: None,
            failed: None,
            producers: vec![],
            feeds: asynchronous::feeds(arrivals),
            gives: None,
            knobs_set: vec![],
            inputs_set: vec![],
            lib: lib.clone(),
        };
        if let Some((form, keys)) = pending {
            program.build_later(form, keys);
        } else if program.swap_checks > 0 {
            let mut functions: Vec<(usize, usize)> = fused_keys.iter().map(|&(n, f, _)| (n, f)).collect();
            functions.sort();
            functions.dedup();
            program.check_beside(functions, BuildWhen::Compile);
        }
        Ok(program)
    }
}
