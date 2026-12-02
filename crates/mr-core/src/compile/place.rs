//! Placement checked: code for the engine each function runs on, values able to cross.

use std::collections::{HashMap, HashSet};

use crate::{DynNode, backend::Plan, model::{Access, Domain, Out, Read, Write}};
use super::{Call, NodeState, bind::open_function, engines::Engine, failure::{Invalid, invalid}, nodes::open_functions, rounds::Rounds};

/// The open functions whose callable value a native caller reads, with that caller's engine,
/// and per shadow the engines holding words code calling it runs on.
type Placed = (HashMap<Call, usize>, HashMap<usize, HashSet<usize>>);

/// Checks that every function has code for the engine it runs on, that the engine offers what
/// it does, and that every value read on another engine can cross; returns the open functions
/// whose callable value a native caller reads, with that caller's engine.
pub(super) fn place(
    plan: &Plan,
    engines: &[Engine],
    exec: &[Vec<usize>],
    states: &[NodeState],
    dynamic: &[Box<dyn DynNode>],
) -> Result<Placed, Vec<Invalid>> {
    let nodes = &plan.nodes;
    let mut errors = vec![];
    let mut native_open = HashMap::new();
    let mut shadow_engines: HashMap<usize, HashSet<usize>> = HashMap::new();
    // (node, function, engine it runs on) still to visit: every non-open function, then the
    // open functions they call, on their callers' engines.
    let mut todo: Vec<(usize, usize, usize)> = vec![];
    for (n, node) in nodes.iter().enumerate() {
        for (f, decl) in node.decl.functions.iter().enumerate() {
            if decl.domain != Domain::Open {
                todo.extend(exec[n].iter().map(|&e| (n, f, e)));
            }
        }
    }
    let mut seen = HashSet::new();
    while let Some((n, f, e)) = todo.pop() {
        if !seen.insert((n, f, e)) {
            continue;
        }
        let node = &nodes[n];
        let decl = &node.decl.functions[f];
        let engine = &engines[e];
        let (api, native) = (engine.api, engine.facts.native);
        if let Some(&o) = plan.shadow.get(&n) {
            // A shadow called by code holding words: its state is given on the caller's
            // engine, and the empty value's code is compiled in beside it. Called natively,
            // its value is its original's of the frame before (a native value of open
            // functions holds the state it was made over), so the original's function runs.
            let empty = (0..node.slots.len())
                .filter(|&p| decl.writes_output(p))
                .find_map(|p| plan.empty.get(&node.slots[p]));
            // A shadow of what arrived from another program is called natively as any node.
            if native && o != n {
                if empty.is_some() {
                    todo.push((o, open_functions(&nodes[o].decl)[f], e));
                }
                continue;
            }
            if native && !node.decl.functions.iter().any(|g| g.reads_state()) {
                // Its state is not read: nothing to give.
            } else if native && !dynamic[n].takes_words() {
                // Its open functions run where their caller runs, over its state in a form its
                // component gives: natively, from those words.
                errors.push(invalid(
                    plan.name(n, f),
                    format!("invalid in {api}: this node's functions are asked to run here, called natively by the node using them, but they arrive from another program together with the node's state, which its component keeps in a layout only the component knows, and the component has no code to rebuild that state here; so this connection is invalid"),
                ));
                continue;
            }
            if !native {
                shadow_engines.entry(n).or_default().insert(e);
            }
            if let Some(&z) = empty.filter(|_| !native) {
                todo.push((z, 0, e));
            }
        }
        if !decl.apis.contains(&api) || (!native && node.decl.code(api).is_none()) {
            errors.push(invalid(
                plan.name(n, f),
                format!("runs on `{}` and has no `{api}` code", engine.device),
            ));
            continue;
        }
        if decl.domain == Domain::Open {
            if native {
                native_open.insert((n, f), e);
            }
            // Called elsewhere than where its state lives: a caller holding words gets the
            // owner's words through the host (see `Program::state_on`), a native caller gets
            // them back as the node's state when the node can take them.
            if let Some(owner) = states[n].owner
                && owner != e
                && native
                && !dynamic[n].takes_words()
            {
                errors.push(invalid(
                    plan.name(n, f),
                    format!(
                        "invalid in {api}: this node's functions are asked to run in {}, called natively by the node using them, but its state lives in {}, kept in a layout only its component knows, and the component has no code to rebuild that state here; so this connection is invalid",
                        engine.on(),
                        engines[owner].on()
                    ),
                ));
                continue;
            }
        } else if !native {
            if let Err(reason) = engine.backend.offers(plan, n, f) {
                errors.push(invalid(plan.name(n, f), reason));
                continue;
            }
            for w in &decl.writes {
                if let Write::Output { port, .. } = *w {
                    let p = &node.decl.outputs[port];
                    if p.stored.and_then(|s| s.element(api)).is_none() {
                        errors.push(invalid(
                            plan.name(n, f),
                            format!("its output {} has no stored form in `{api}`", p.ty_name),
                        ));
                    }
                }
            }
        }
        for r in &decl.reads {
            let Read::Input { input, how } = *r else {
                continue;
            };
            // An unconnected input is not read: the node sees it is not there.
            let Some(slot) = node.bound[input] else {
                continue;
            };
            let (p, g) = plan.writer[&slot];
            let port = plan.writer_port(slot);
            let callable = plan.out_kind(p, g, port) == Out::Callable;
            let at = format!("{}.{}", node.id, node.decl.inputs[input].name);
            match (how, callable) {
                (Access::Calls, true) => todo.push((p, g, e)),
                (Access::Calls, false) => errors.push(invalid(
                    at,
                    "is called, and what is bound to it is stored, not open",
                )),
                (_, true) => errors.push(invalid(
                    at,
                    "is read as stored, and what is bound to it is open",
                )),
                (_, false) => {
                    // Rust values pass between native engines as they are; anything else
                    // crosses as words, which code holding words also needs a type for.
                    let from = &engines[exec[p][0]];
                    let stored = node.decl.inputs[input].stored;
                    let ok = if !native {
                        stored.and_then(|s| s.element(api)).is_some()
                    } else {
                        exec[p].iter().all(|&x| engines[x].facts.native) || stored.is_some()
                    };
                    if !ok {
                        errors.push(invalid(
                            at,
                            format!(
                                "{} is written in {}, read in {}, and has no stored form to cross",
                                node.decl.inputs[input].ty_name,
                                from.on(),
                                engine.on()
                            ),
                        ));
                    }
                }
            }
        }
    }
    given_along(plan, &mut shadow_engines);
    if errors.is_empty() { Ok((native_open, shadow_engines)) } else { Err(errors) }
}

/// A shadow of a node made again for what crossed or arrived, or of another shadow, takes its
/// words on the engines it is called on: that node is given them there too (along a chain of
/// shadows, each).
fn given_along(plan: &Plan, shadow_engines: &mut HashMap<usize, HashSet<usize>>) {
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
            return;
        }
    }
}

/// Observed open functions: each called on a native engine its node runs on, every frame,
/// its callable value handed out; or why it cannot be, from the facts.
pub(super) fn handles(
    plan: &Plan,
    engines: &[Engine],
    exec: &[Vec<usize>],
    states: &[NodeState],
    dynamic: &[Box<dyn DynNode>],
    native_open: &mut HashMap<(usize, usize), usize>,
    observed: Vec<(String, (usize, usize), usize)>,
) -> Vec<(String, Result<usize, String>)> {
    observed
        .into_iter()
        .map(|(name, (n, p), slot)| {
            let g = open_function(&plan.nodes[n], p).expect("an open output has its function");
            let native = exec[n].iter().copied().find(|&e| engines[e].facts.native);
            let handle = match (native, states[n].owner) {
                (None, _) => Err(format!(
                    "`{}` runs in {}, which holds words: there an open function is code compiled into its callers, with no value to hand out",
                    plan.name(n, g),
                    engines[exec[n][0]].on()
                )),
                (Some(e), Some(owner)) if owner != e && !dynamic[n].takes_words() => Err(format!(
                    "`{}` is asked to be called in {}, called natively by the node using it, but its state lives in {}, kept in a layout only its component knows, and the component has no code to rebuild its state there; so this connection is invalid",
                    plan.name(n, g),
                    engines[e].on(),
                    engines[owner].on()
                )),
                (Some(e), _) => {
                    native_open.entry((n, g)).or_insert(e);
                    Ok(slot)
                }
            };
            (name, handle)
        })
        .collect()
}

/// The slots whose value the host reads when `schedule` runs: the outputs, and what native
/// or split functions read stored.
pub(super) fn host_reads(
    plan: &Plan,
    exec: &[Vec<usize>],
    engines: &[Engine],
    schedule: &[(usize, usize)],
    native_open: &HashMap<(usize, usize), usize>,
    outputs: &[(String, usize)],
    rounds: &[Rounds],
) -> HashSet<usize> {
    let mut reads: HashSet<usize> = outputs.iter().map(|o| o.1).collect();
    // Joined after each round through the stored form.
    reads.extend(rounds.iter().flat_map(|r| r.collect.iter().map(|c| c.0)));
    for &(n, f) in schedule.iter().chain(native_open.keys()) {
        if exec[n].len() > 1 || exec[n].iter().any(|&e| engines[e].facts.native) {
            let decl = &plan.nodes[n].decl.functions[f];
            for r in &decl.reads {
                if let Read::Input { input, how } = *r
                    && how != Access::Calls
                    && let Some(slot) = plan.nodes[n].bound[input]
                {
                    reads.insert(slot);
                }
            }
            // The values grids' extents are stated from, read on the host.
            reads.extend(decl.extents().filter_map(|e| plan.nodes[n].bound[e.input]));
        }
    }
    reads
}
