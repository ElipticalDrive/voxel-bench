//! Placement checked: code for the engine each function runs on, values able to cross.

use std::collections::{BTreeSet, HashMap, HashSet};

use crate::{DynNode, backend::Plan, model::{Access, Domain, Out, Read, Write}};
use super::{
    Call, Node, NodeState,
    bind::open_function,
    engines::Engine,
    failure::{Invalid, invalid},
    nodes::{Given, Object, open_functions},
    rounds::Rounds,
};

/// The open functions whose callable value a native caller reads, with that caller's engine,
/// per shadow the engines holding words code calling it runs on, and what is refused unless
/// its node's object takes words ([`words_refused`]).
type Placed = (HashMap<Call, usize>, HashMap<usize, HashSet<usize>>, Vec<(usize, Invalid)>);

/// The refusals of placement only a node's object can give: each of `wanted` whose node's object
/// does not take words ([`DynNode::takes_words`]). Those objects alone are made for it, and kept
/// in `objects` for the program.
pub(super) fn words_refused(wanted: Vec<(usize, Invalid)>, objects: &mut [Object], nodes: &[Node], given: Given) -> Vec<(usize, Invalid)> {
    let refused = |(n, refusal): (usize, Invalid)| match objects[n].made(&nodes[n], given) {
        Ok(object) => (!object.takes_words()).then_some((n, refusal)),
        Err(e) => Some((n, e)),
    };
    wanted.into_iter().filter_map(refused).collect()
}

/// Checks that every function of `used` (what nothing reads never runs: [`super::fuse::used`]) has
/// code for the engine it runs on, that the engine offers what it does, that every optional function
/// required is offered or given by an adapter there, and that every value read on another engine can
/// cross; returns the open functions whose callable value a native caller reads, with that caller's
/// engine, and the engines shadows are called on, and what it refuses, each with its node. Where only
/// a node's object can say whether it takes words, placement goes on as if it did, the refusal kept
/// for [`words_refused`]. What a node of `unsure` does or runs on is not known: its functions are not
/// placed, nor what it writes.
pub(super) fn place(
    plan: &Plan,
    engines: &[Engine],
    exec: &[Vec<usize>],
    states: &[NodeState],
    unsure: &HashSet<usize>,
    used: &HashSet<Call>,
) -> (Placed, Vec<(usize, Invalid)>) {
    let mut p = Placing {
        plan,
        engines,
        exec,
        states,
        words: vec![],
        todo: vec![],
        native_open: HashMap::new(),
        shadow_engines: HashMap::new(),
        errors: vec![],
        lacking: HashSet::new(),
    };
    for (n, node) in plan.nodes.iter().enumerate().filter(|(n, _)| !unsure.contains(n)) {
        for (f, decl) in node.decl.functions.iter().enumerate() {
            if decl.domain != Domain::Open && used.contains(&(n, f)) {
                p.todo.extend(exec[n].iter().map(|&e| (n, f, e)));
            }
        }
    }
    let mut seen = HashSet::new();
    while let Some((n, f, e)) = p.todo.pop() {
        if seen.insert((n, f, e)) && p.shadow(n, f, e) && p.function(n, f, e) {
            for r in &plan.nodes[n].decl.functions[f].reads {
                if let Read::Input { input, how } = *r {
                    p.read(n, e, input, how);
                }
            }
        }
    }
    given_along(plan, &mut p.shadow_engines);
    let placed = seen.iter().map(|&(n, f, _)| (n, f)).collect();
    p.errors.extend(misread(plan, unsure, used, placed));
    p.errors.extend(unadapted(plan, engines, exec, &seen, used));
    ((p.native_open, p.shadow_engines, p.words), p.errors)
}

/// Why input `input` of node `n`, read as `how` says, is of another kind than what is bound to it:
/// open functions read as a stored value, or a stored value called.
fn other_kind(plan: &Plan, n: usize, input: usize, how: Access) -> Option<Invalid> {
    let node = &plan.nodes[n];
    let slot = node.bound[input]?;
    // (One of an edge refused has none.)
    let &(p, g) = plan.writer.get(&slot)?;
    let callable = plan.out_kind(p, g, plan.writer_port(slot)) == Out::Callable;
    let at = || format!("{}.{}", node.id, node.decl.inputs[input].name);
    match (how, callable) {
        (Access::Calls, false) => Some(invalid(at(), "is called, and what is bound to it is stored, not open")),
        (Access::Calls, true) | (_, false) => None,
        (_, true) => Some(invalid(at(), "is read as stored, and what is bound to it is open")),
    }
}

/// The reads of another kind than what is bound ([`other_kind`]) of the functions not `used`, and of
/// the open functions they call, but those `placed`, whose reads were checked: a structure wired
/// wrongly is refused wherever its nodes stand, whatever reads them.
fn misread(plan: &Plan, unsure: &HashSet<usize>, used: &HashSet<Call>, placed: HashSet<Call>) -> Vec<(usize, Invalid)> {
    let (mut refused, mut seen) = (vec![], placed);
    let mut todo: Vec<Call> = plan
        .nodes
        .iter()
        .enumerate()
        .flat_map(|(n, node)| node.decl.functions.iter().enumerate().map(move |(f, decl)| ((n, f), decl)))
        .filter(|(c, decl)| decl.domain != Domain::Open && !used.contains(c))
        .map(|(c, _)| c)
        .collect();
    while let Some((n, f)) = todo.pop() {
        if unsure.contains(&n) || plan.shadow.contains_key(&n) || !seen.insert((n, f)) {
            continue;
        }
        for r in &plan.nodes[n].decl.functions[f].reads {
            let Read::Input { input, how } = *r else { continue };
            match other_kind(plan, n, input, how) {
                Some(e) => refused.push((n, e)),
                None if how == Access::Calls => {
                    todo.extend(plan.nodes[n].bound[input].and_then(|slot| plan.writer.get(&slot)));
                }
                None => {}
            }
        }
    }
    refused
}

/// Refuses each input requiring an optional function its provider (or its type's empty value,
/// where it holds that in some runs) lacks where its type states no
/// adapter in an API the code calling it runs in, the first such API named: open functions run
/// where their callers run, whatever unit their own node is in (`placed`: each function placed,
/// with its engine); of an input no function placed calls, the APIs of its node's own unit; of a node
/// not `used`, which runs nowhere, any API at all.
fn unadapted(plan: &Plan, engines: &[Engine], exec: &[Vec<usize>], placed: &HashSet<(usize, usize, usize)>, used: &HashSet<Call>) -> Vec<(usize, Invalid)> {
    let mut refused = vec![];
    for (n, node) in plan.nodes.iter().enumerate() {
        let runs = used.iter().any(|c| c.0 == n);
        for (i, inp) in node.decl.inputs.iter().enumerate() {
            let required = plan.adapted(n, i, true);
            if required.is_empty() {
                continue;
            }
            let calls = |f: usize| node.decl.functions[f].reads.contains(&Read::Input { input: i, how: Access::Calls });
            let mut on: BTreeSet<usize> = placed.iter().filter(|x| x.0 == n && calls(x.1)).map(|x| x.2).collect();
            if on.is_empty() {
                on.extend(&exec[n]);
            }
            for f in required {
                let lacks = |e: &&usize| {
                    let engine = &engines[**e];
                    match engine.facts.native {
                        _ if !runs => f.native.is_none() && f.adapter.is_empty(),
                        true => f.native.is_none(),
                        false => !f.adapter.iter().any(|(a, _)| *a == engine.api),
                    }
                };
                if let Some(&e) = on.iter().find(lacks) {
                    let (name, id) = (f.name, &node.id);
                    let who = match node.knobs.offered.contains(&(i, name)) {
                        true => "its type's empty value, held until a value comes,",
                        false => "its provider",
                    };
                    refused.push((n, invalid(
                        id,
                        format!(
                            "requires `{name}` of {id}.{}, which {who} does not offer and its type has no adapter for in {}",
                            inp.name, engines[e].api
                        ),
                    )));
                }
            }
        }
    }
    refused
}

/// [`place`] under way.
struct Placing<'a> {
    plan: &'a Plan,
    engines: &'a [Engine],
    exec: &'a [Vec<usize>],
    states: &'a [NodeState],
    /// Per node whose object must take words, the refusal if it does not.
    words: Vec<(usize, Invalid)>,
    /// (node, function, engine it runs on) still to visit: every non-open function, then the
    /// open functions they call, on their callers' engines.
    todo: Vec<(usize, usize, usize)>,
    native_open: HashMap<Call, usize>,
    shadow_engines: HashMap<usize, HashSet<usize>>,
    errors: Vec<(usize, Invalid)>,
    /// (node, engine) refused for features its code there lacks: refused once, not per function.
    lacking: HashSet<(usize, usize)>,
}

impl Placing<'_> {
    /// What function `f` of node `n` called on engine `e` asks for where `n` is a shadow;
    /// whether it runs there (it is none, or it does itself).
    fn shadow(&mut self, n: usize, f: usize, e: usize) -> bool {
        let (plan, node, native) = (self.plan, &self.plan.nodes[n], self.engines[e].facts.native);
        let Some(&o) = plan.shadow.get(&n) else { return true };
        let decl = &node.decl.functions[f];
        // A shadow called by code holding words: its state is given on the caller's engine, and
        // the empty value's code is compiled in beside it. Called natively, its value is its
        // original's of the run before (a native value of open functions holds the state it
        // was made over), so the original's function runs.
        let empty = (0..node.slots.len())
            .filter(|&p| decl.writes_output(p))
            .find_map(|p| plan.empty.get(&node.slots[p]));
        // A shadow of what arrived from another program is called natively as any node.
        if native && o != n {
            if empty.is_some() {
                self.todo.push((o, open_functions(&plan.nodes[o].decl)[f], e));
            }
            return false;
        }
        let reads_state = node.decl.functions.iter().any(|g| g.reads_state());
        // A state not read is not given. Else its open functions run where their caller runs,
        // over its state in a form its component gives: natively, from those words.
        if native && reads_state {
            let api = self.engines[e].api;
            self.words.push((n, Invalid::unfit(
                plan.name(n, f),
                format!("invalid in {api}: this node's functions are asked to run here, called natively by the node using them, but they arrive from another program together with the node's state, which its component keeps in a layout only the component knows, and the component has no code to rebuild that state here; so this connection is invalid"),
            )));
        }
        if !native {
            self.shadow_engines.entry(n).or_default().insert(e);
            if let Some(&z) = empty {
                self.todo.push((z, 0, e));
            }
        }
        true
    }

    /// Checks that function `f` of node `n` can run on engine `e`: whether what it reads is
    /// left to check.
    fn function(&mut self, n: usize, f: usize, e: usize) -> bool {
        let (plan, node, engine) = (self.plan, &self.plan.nodes[n], &self.engines[e]);
        let decl = &node.decl.functions[f];
        let (api, native) = (engine.api, engine.facts.native);
        if !node.decl.runs_in(f, api, native) {
            self.errors.push((n, Invalid::unfit(plan.name(n, f), format!("runs on `{}` and has no `{api}` code", engine.device))));
            return false;
        }
        let lacks: Vec<&str> = node.decl.lacks(api).into_iter().filter(|f| !node.knobs.without.contains(f)).collect();
        if !lacks.is_empty() && self.lacking.insert((n, e)) {
            self.errors.push((n, Invalid::unfit(
                plan.name(n, f),
                format!(
                    "runs on `{}`, and its component's `{api}` code lacks {} that `{}` is made with: it would run as if without it",
                    engine.device,
                    match lacks.len() {
                        1 => format!("the feature {}", crate::features::named(lacks)),
                        _ => format!("the features {}", crate::features::named(lacks)),
                    },
                    node.id,
                ),
            )));
            return false;
        }
        if decl.domain == Domain::Open {
            if native {
                self.native_open.insert((n, f), e);
            }
            // Called elsewhere than where its state lives: a caller holding words gets the
            // owner's words through the host (see `Program::state_on`), a native caller gets
            // them back as the node's state when the node can take them.
            if let Some(owner) = self.states[n].owner
                && owner != e
                && native
            {
                self.words.push((n, Invalid::unfit(
                    plan.name(n, f),
                    format!(
                        "invalid in {api}: this node's functions are asked to run in {}, called natively by the node using them, but its state lives in {}, kept in a layout only its component knows, and the component has no code to rebuild that state here; so this connection is invalid",
                        engine.on(),
                        self.engines[owner].on()
                    ),
                )));
            }
        } else if !native {
            if let Err(reason) = engine.backend.offers(plan, n, f) {
                self.errors.push((n, Invalid::unfit(plan.name(n, f), reason)));
                return false;
            }
            for w in &decl.writes {
                if let Write::Output { port, .. } = *w {
                    let p = &node.decl.outputs[port];
                    // A port of members is given no value (its members are).
                    if !p.has_members() && p.stored.and_then(|s| s.element(api)).is_none() {
                        self.errors.push((n, Invalid::unfit(
                            plan.name(n, f),
                            format!("its output {} has no stored form in `{api}`", p.category_name()),
                        )));
                    }
                }
            }
        }
        true
    }

    /// Checks that a function of node `n` on engine `e` can read input `input` as `how` says: an
    /// open value called, a stored one read, and able to cross from where it is written.
    fn read(&mut self, n: usize, e: usize, input: usize, how: Access) {
        let (plan, node, engine) = (self.plan, &self.plan.nodes[n], &self.engines[e]);
        // An unconnected input is not read: the node sees it is not there.
        let Some(slot) = node.bound[input] else { return };
        if let Some(e) = other_kind(plan, n, input, how) {
            self.errors.push((n, e));
            return;
        }
        let (p, g) = plan.writer[&slot];
        match how {
            Access::Calls => self.todo.push((p, g, e)),
            // Written nowhere known, whether it crosses is not known.
            _ if self.exec[p].is_empty() => {}
            _ => {
                // Rust values pass between native engines as they are; anything else crosses as
                // words, which code holding words also needs a type for.
                let stored = node.decl.inputs[input].stored;
                let ok = if engine.facts.native {
                    self.exec[p].iter().all(|&x| self.engines[x].facts.native) || stored.is_some()
                } else {
                    stored.and_then(|s| s.element(engine.api)).is_some()
                };
                if !ok {
                    self.errors.push((n, Invalid::unfit(
                        format!("{}.{}", node.id, node.decl.inputs[input].name),
                        format!(
                            "{} is written in {}, read in {}, and has no stored form to cross",
                            node.decl.inputs[input].category_name(),
                            self.engines[self.exec[p][0]].on(),
                            engine.on()
                        ),
                    )));
                }
            }
        }
    }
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

/// Observed open functions: each called on a native engine its node runs on, every run,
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
                // Made again over words given to it, its state known from them alone.
                (Some(e), _)
                    if plan.shadow.get(&n) == Some(&n)
                        && plan.nodes[n].decl.functions.iter().any(|f| f.reads_state())
                        && !dynamic[n].takes_words() =>
                {
                    Err(format!(
                        "`{}` is asked to be called in {}, natively, over a state that crossed to it, kept in a layout only its component knows, and the component has no code to rebuild its state there; so this connection is invalid",
                        plan.name(n, g),
                        engines[e].on()
                    ))
                }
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
#[allow(clippy::too_many_arguments)]
pub(super) fn host_reads(
    plan: &Plan,
    exec: &[Vec<usize>],
    engines: &[Engine],
    schedule: &[(usize, usize)],
    native_open: &HashMap<(usize, usize), usize>,
    outputs: &[(String, usize)],
    rounds: &[Rounds],
    join_on_device: bool,
) -> HashSet<usize> {
    let mut reads: HashSet<usize> = outputs.iter().map(|o| o.1).collect();
    // Joined after each round: through the stored form on the host, unless written on one
    // engine whose back end joins rounds on its device, where the joined value is read only
    // after the rounds, if at all (where the options let rounds join on the device).
    let mut on_device = HashSet::new();
    for &(slot, _) in rounds.iter().flat_map(|r| &r.collect) {
        match exec[plan.writer[&slot].0][..] {
            [e] if join_on_device && !engines[e].facts.native && engines[e].backend.joins() => on_device.insert(slot),
            _ => reads.insert(slot),
        };
    }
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
            reads.extend(decl.extents().filter_map(|e| plan.nodes[n].bound[e.input()?]));
        }
    }
    reads.retain(|s| !on_device.contains(s));
    reads
}
