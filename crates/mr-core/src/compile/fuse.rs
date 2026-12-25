//! The fusion rule, and open functions compiled into native callers.

use std::collections::{BTreeSet, HashMap, HashSet};

use crate::{GridSize, Port, asynchronous::Gift, backend::Plan, model::{Access, Domain, Out, Read, Write}, scheduler::Placed};
use super::{Call, bind::written, engines::Engine};

/// Why functions `a` (the reader) and `b` (the writer; node, function) do not run over the same
/// grid; none where they do: both over a grid stated by the same shape from the same value, or
/// from the knobs of the one node both are of.
fn other_grid(plan: &Plan, a: (usize, usize), b: (usize, usize)) -> Option<String> {
    let grid = |(n, f): (usize, usize)| match plan.nodes[n].decl.functions[f].domain {
        Domain::Grid(e) => Some(e),
        _ => None,
    };
    let why = match (grid(a)?, grid(b)) {
        (GridSize::Extent { input: i, shape: x }, Some(GridSize::Extent { input: j, shape: y })) => {
            let (s, t) = (plan.nodes[a.0].bound[i], plan.nodes[b.0].bound[j]);
            if std::ptr::eq(x, y) && s == t && s.is_some() {
                return None;
            }
            ""
        }
        (GridSize::Knobs(x), Some(GridSize::Knobs(y))) => match (a.0 == b.0, std::ptr::eq(x, y)) {
            (true, true) => return None,
            (true, false) => "",
            (false, _) => ": each node's own knobs size its grid, and two nodes' knobs are apart",
        },
        (GridSize::Extent { .. }, Some(GridSize::Knobs(_))) | (GridSize::Knobs(_), Some(GridSize::Extent { .. })) => {
            ": one's size is stated from a value, the other's from its node's own knobs"
        }
        (_, None) => "",
    };
    Some(format!("the writer `{}` is not over the same grid{why}", plan.name(b.0, b.1)))
}

/// Why read (node, input) is not fused, for a read at its own index the rule refuses.
pub(super) type Refusals = HashMap<(usize, usize), String>;

/// The general fusion rule (module doc): every read (node, function, input) computed in place,
/// and why each other read at its own index of a bound input is not. `marks` are the structure's
/// `fuse` (true) and `apart` (false) per input bound; with `on` false nothing is fused. `full`:
/// every function of a run, in order; `kept`: the slots read beside the functions' reads (the
/// system's outputs, what is observed, what rounds feed back). `places`: where each node's calls
/// run; two on different cores are not fused (each unit runs its own).
pub(super) fn fusions(
    plan: &Plan,
    engines: &[Engine],
    exec: &[Vec<usize>],
    marks: &HashMap<(usize, usize), bool>,
    on: bool,
    (full, kept): (&[Call], &Taken),
    (apart, places): (&HashSet<usize>, &[Option<Placed>]),
) -> (HashSet<(usize, usize, usize)>, Refusals) {
    let mut out = HashSet::new();
    let mut why = Refusals::new();
    for (n, node) in plan.nodes.iter().enumerate() {
        for (f, decl) in node.decl.functions.iter().enumerate() {
            for r in &decl.reads {
                let Read::Input { input, how } = *r else { continue };
                let Some(slot) = node.bound[input] else {
                    continue;
                };
                let writer_apart = plan.writer.get(&slot).is_some_and(|w| apart.contains(&w.0));
                if apart.contains(&n) || writer_apart {
                    if how == Access::AtOwn {
                        why.entry((n, input)).or_insert(unfit_why(plan, n, slot, apart));
                    }
                    continue;
                }
                if how == Access::Calls {
                    match open_compiled_in(plan, engines, exec, marks, on, (n, f, input), slot) {
                        Ok(()) if full.contains(&plan.writer[&slot]) => {
                            out.insert((n, f, input));
                        }
                        Ok(()) => {
                            let (p, g) = plan.writer[&slot];
                            let reason = format!("`{}` is not among the functions run", plan.name(p, g));
                            why.entry((n, input)).or_insert(reason);
                        }
                        Err(None) => {}
                        Err(Some(reason)) => {
                            why.entry((n, input)).or_insert(reason);
                        }
                    }
                    continue;
                }
                if how != Access::AtOwn {
                    continue;
                }
                let refused = refused(plan, engines, exec, marks, on, (n, f, input), slot).or_else(|| {
                    let writer = plan.writer[&slot].0;
                    let one = places[n].as_ref().zip(places[writer].as_ref()).is_none_or(|(a, b)| a.beside(b));
                    (!one).then(|| "reader and writer run on the cores of two units".to_string())
                });
                match refused {
                    None => {
                        out.insert((n, f, input));
                    }
                    Some(reason) => {
                        why.entry((n, input)).or_insert(reason);
                    }
                }
            }
        }
    }
    open_kept(plan, &mut out, &mut why, full, kept);
    (out, why)
}

/// Why a read of `slot` by node `n` is not fused when it or the writer is kept apart.
fn unfit_why(plan: &Plan, n: usize, slot: usize, apart: &HashSet<usize>) -> String {
    let m = if apart.contains(&n) { n } else { plan.writer[&slot].0 };
    format!("the object of `{}` is not of the type its component's code takes", plan.nodes[m].id)
}

/// Whether the calls function `f` of node `n` makes through `input` of the open functions in
/// `slot` are compiled into it (the open read computed in place, as a fused read is): the
/// caller runs on one native back end whose API compiles code together, the writer on the same
/// one, writing only that value of open functions by a pure function, and the API can build
/// the two together. A value the system gives (one that may hold its type's empty value, or
/// one of a node standing for another's state or for what arrived) is called at run time. On
/// an API that is not native an open function is compiled into its caller by the API's own
/// code. Not compiled in: why, where the caller's API compiles code together (none where not;
/// one compiled in here may still be called at run time: [`open_kept`] and a writer not run
/// say why).
fn open_compiled_in(
    plan: &Plan,
    engines: &[Engine],
    exec: &[Vec<usize>],
    marks: &HashMap<(usize, usize), bool>,
    on: bool,
    (n, f, input): (usize, usize, usize),
    slot: usize,
) -> Result<(), Option<String>> {
    let engine = &engines[exec[n][0]];
    if !(exec[n].len() == 1 && engine.facts.native && engine.facts.fuses) {
        return Err(None);
    }
    let Some(&(p, g)) = plan.writer.get(&slot) else {
        return Err(Some("its value is given by the system, made by no function".into()));
    };
    if exec[p] != exec[n] {
        return Err(Some(format!("`{}` does not run on its caller's one back end", plan.name(p, g))));
    }
    let w = &plan.nodes[p].decl.functions[g];
    let made_apart = plan.late.contains_key(&slot)
        || plan.copies.contains_key(&slot)
        || plan.empty.contains_key(&slot)
        || plan.shadow.contains_key(&p);
    if !on {
        Err(Some("fusion is off".into()))
    } else if made_apart || marks.get(&(n, input)) == Some(&false) {
        Err(Some(format!("`{}` is made apart from its caller", plan.name(p, g))))
    } else if !w.pure || w.writes != [Write::Output { port: plan.writer_port(slot), how: Out::Callable }] {
        Err(Some(format!("`{}` is not pure or writes more than its open functions", plan.name(p, g))))
    } else {
        engine.backend.can_fuse(plan, (n, f), (p, g)).map_err(Some)
    }
}

/// Drops from `inline` the open reads of open functions that still run with it (some reader
/// calls them at run time, or the system reads their value), each with why into `why`: an open
/// function runs in place only inside its callers, so one made at run time is made from what it
/// reads, stored.
fn open_kept(
    plan: &Plan,
    inline: &mut HashSet<(usize, usize, usize)>,
    why: &mut Refusals,
    full: &[Call],
    kept: &Taken,
) {
    loop {
        let runs = fused_schedule(plan, inline, full, kept);
        let open = |n: usize, f: usize| plan.nodes[n].decl.functions[f].domain == Domain::Open;
        let dropped: Vec<_> = inline.iter().copied().filter(|&(n, f, _)| open(n, f) && runs.contains(&(n, f))).collect();
        if dropped.is_empty() {
            return;
        }
        for (n, f, input) in dropped {
            inline.remove(&(n, f, input));
            let reason = format!("its caller `{}` is itself made at run time, from what it reads", plan.name(n, f));
            why.entry((n, input)).or_insert(reason);
        }
    }
}

/// Why the fusion rule refuses read (node, function, input) of `slot` at its own index.
fn refused(
    plan: &Plan,
    engines: &[Engine],
    exec: &[Vec<usize>],
    marks: &HashMap<(usize, usize), bool>,
    on: bool,
    (n, f, input): (usize, usize, usize),
    slot: usize,
) -> Option<String> {
    let (p, g) = plan.writer[&slot];
    let w = &plan.nodes[p].decl.functions[g];
    let pointwise =
        w.reads.iter().all(|r| matches!(r, Read::Input { how: Access::AtOwn | Access::Calls, .. }));
    let engine = &engines[exec[n][0]];
    if plan.late.contains_key(&slot) {
        Some("late: its value is the previous run's".to_string())
    } else if plan.copies.contains_key(&slot) {
        Some("fed by an iterated edge: its first value is a copy".to_string())
    } else if !on {
        Some("fusion is off".to_string())
    } else if let Some(i) = (0..plan.nodes[n].bound.len()).find(|&i| plan.start_of(n, i) == Some(slot)) {
        Some(format!("its input `{}`, bound late, starts as this value, which is then stored", plan.nodes[n].decl.inputs[i].name))
    } else if marks.get(&(n, input)) == Some(&false) {
        Some("marked `apart`".to_string())
    } else if !matches!(plan.nodes[n].decl.functions[f].domain, Domain::Grid(_)) {
        Some(format!("`{}` is not a function over a grid", plan.name(n, f)))
    } else if exec[n].len() != 1 || exec[p] != exec[n] {
        Some("reader and writer do not run on the same one back end".to_string())
    } else if !engine.facts.fuses {
        Some(format!("API `{}` cannot compile code together", engine.api))
    } else if let Some(other) = other_grid(plan, (n, f), (p, g)) {
        Some(other)
    } else if !w.pure {
        Some(format!("the writer `{}` is not pure", plan.name(p, g)))
    } else if w.band > 1 {
        Some(format!("the writer `{}` runs its calls in bands of {}, which wait for each other", plan.name(p, g), w.band))
    } else if !pointwise {
        Some(format!("the writer `{}` reads other than at its own index", plan.name(p, g)))
    } else if w.writes != [Write::Output { port: plan.writer_port(slot), how: Out::One }] {
        Some(format!("the writer `{}` writes more than that one value", plan.name(p, g)))
    } else {
        engine.backend.can_fuse(plan, (n, f), (p, g)).err()
    }
}

/// What the system takes of a plan beside what its functions read: the slots it takes the value of
/// (outputs asked for, what is observed, what rounds feed back, the stored values open functions
/// handed on read), and the nodes whose state it takes as words: those open functions handed on are
/// made over, past a gate, to another section or another machine, with no call the plan shows.
#[derive(Clone, Default)]
pub(super) struct Taken {
    pub(super) slots: Vec<usize>,
    states: HashSet<usize>,
}

impl Taken {
    /// With what it takes of open functions made over `nodes`, reading the stored values bound to
    /// the inputs `values` (node, input). The state of a node made as another ended the run before
    /// is that other's.
    pub(super) fn open(&mut self, plan: &Plan, nodes: &[usize], values: &[(usize, usize)]) {
        for &n in nodes {
            let mut at = n;
            while self.states.insert(at)
                && let Some(&o) = plan.shadow.get(&at)
            {
                at = o;
            }
        }
        self.slots.extend(values.iter().filter_map(|&(m, i)| plan.nodes[m].bound[i]));
    }

    /// With what it takes for `gift`, the nodes by id; a stored one is one of the outputs.
    pub(super) fn gift(&mut self, plan: &Plan, gift: &Gift) {
        let Gift::Open(ids, values, _) = gift else { return };
        // (One of an edge refused may not be there.)
        let at = |id: &String| plan.nodes.iter().position(|n| n.id == *id);
        let nodes: Vec<usize> = ids.iter().filter_map(at).collect();
        let values: Vec<(usize, usize)> = values.iter().filter_map(|(id, i)| Some((at(id)?, *i))).collect();
        self.open(plan, &nodes, &values);
    }

    /// With the value of `slots` too.
    pub(super) fn and(&self, slots: impl IntoIterator<Item = usize>) -> Taken {
        let mut with = self.clone();
        with.slots.extend(slots);
        with
    }
}

/// Every function of `plan`.
fn every(plan: &Plan) -> Vec<Call> {
    (0..plan.nodes.len()).flat_map(|n| (0..plan.nodes[n].decl.functions.len()).map(move |f| (n, f))).collect()
}

/// The functions of `plan` that run, or are called by one that does, where the system takes `taken`:
/// what is left when nothing nobody reads is made. What else a structure holds is used by nothing, so
/// it is not asked whether that could run.
pub(super) fn used(plan: &Plan, taken: &Taken) -> HashSet<Call> {
    run_and_read(plan, &HashSet::new(), &every(plan), taken).0.into_iter().collect()
}

/// Per feature some input exists with ([`crate::Port::only_with`]), the nodes [`used`] for it alone:
/// nothing reads them where the inputs existing with it, and the outputs, are not there.
pub(super) fn used_for(plan: &Plan, taken: &Taken) -> Vec<(&'static str, HashSet<usize>)> {
    let nodes = |plan: &Plan| used(plan, taken).into_iter().map(|c| c.0).collect::<HashSet<usize>>();
    let with = nodes(plan);
    let features: BTreeSet<&'static str> =
        plan.nodes.iter().flat_map(|n| &n.decl.inputs).chain(&plan.ports).flat_map(|p| &p.only_with).map(|f| f.name).collect();
    let alone = |feature: &'static str| {
        let of = |p: &Port| !p.exists(|f| f != feature);
        let mut without = plan.clone();
        for node in &mut without.nodes {
            let gone: Vec<bool> =
                node.decl.inputs.iter().zip(&node.bound).map(|(p, b)| of(p) || b.is_some_and(|s| of(&plan.ports[s]))).collect();
            for f in &mut node.decl.functions {
                f.reads.retain(|r| !matches!(r, Read::Input { input, .. } if gone[*input]));
            }
        }
        (feature, &with - &nodes(&without))
    };
    features.into_iter().map(alone).collect()
}

/// The slots some reader reads stored (not fused: not in `inline`) or that the system takes
/// (`taken`), with the sources of late ones: a late slot's, a shadow's original's. A reader
/// `dropped` reads nothing, unless compiled into one that reads (a fused writer).
fn needed(
    plan: &Plan,
    inline: &HashSet<(usize, usize, usize)>,
    taken: &Taken,
    dropped: &HashSet<Call>,
) -> HashSet<usize> {
    let mut needed = HashSet::new();
    // The slot of a shadow's original its own slot stands for (a late edge carrying open
    // functions binds its input to a shadow: natively the original's value of the run before).
    let original = |slot: usize| {
        let &(s, _) = plan.writer.get(&slot)?;
        let o = *plan.shadow.get(&s).filter(|&&o| o != s)?;
        let port = plan.nodes[s].slots.iter().position(|&x| x == slot)?;
        Some(plan.nodes[o].slots[port])
    };
    // A late read needs its source written the run before.
    let mut need = |slot: usize| {
        needed.extend([slot, plan.late_source(slot)]);
        let mut at = slot;
        while let Some(o) = original(at) {
            needed.insert(o);
            at = o;
        }
    };
    taken.slots.iter().for_each(|&s| need(s));
    let mut reads: HashSet<Call> = every(plan).into_iter().filter(|c| !dropped.contains(c)).collect();
    loop {
        let compiled_in: Vec<Call> = inline
            .iter()
            .filter(|&&(n, f, _)| reads.contains(&(n, f)))
            .map(|&(n, _, i)| plan.writer[&plan.nodes[n].bound[i].expect("a fused read is bound")])
            .filter(|c| !reads.contains(c))
            .collect();
        if compiled_in.is_empty() {
            break;
        }
        reads.extend(compiled_in);
    }
    for (n, node) in plan.nodes.iter().enumerate() {
        let counted = |&(f, _): &(usize, _)| reads.contains(&(n, f));
        for (f, decl) in node.decl.functions.iter().enumerate().filter(counted) {
            for (i, slot) in node.bound.iter().enumerate() {
                if let Some(slot) = slot
                    && decl.reads_input(i)
                    && !inline.contains(&(n, f, i))
                {
                    need(*slot);
                }
            }
        }
    }
    needed
}

/// The functions of `full` that run with the reads `inline` fused: a writer whose every read was
/// fused is not run (the rule made it pure, writing that one output), nor a pure function writing
/// only values, open functions among them, of which nothing that runs reads one and none is `kept`, nor
/// one writing beside them its node's state, where no function that runs reads that state for
/// anything read (a feature off, an output not asked for: its store is not kept up, and starts
/// over when read again, [`Program::idle`](super::Program::idle)); until no more are left out,
/// as one left out reads nothing.
pub(super) fn fused_schedule(
    plan: &Plan,
    inline: &HashSet<(usize, usize, usize)>,
    full: &[Call],
    kept: &Taken,
) -> Vec<Call> {
    run_and_read(plan, inline, full, kept).0
}

/// The writes of `plan` nothing reads, of the functions of `full` that run though (each writes
/// something else that is read, or state that is, or has an effect of its own), are marked so
/// ([`Write::Unread`]), in every form alike: with no read fused, a slot nothing reads is read by
/// no fused form either. Open functions stay as they are. Returns the slots read.
pub(super) fn mark_unread(plan: &mut Plan, full: &[Call], kept: &Taken) -> HashSet<usize> {
    let (run, read) = run_and_read(plan, &HashSet::new(), full, kept);
    for (n, f) in run {
        let node = &mut plan.nodes[n];
        for w in &mut node.decl.functions[f].writes {
            if let Write::Output { port, how } = *w
                && how != Out::Callable
                && !read.contains(&node.slots[port])
            {
                *w = Write::Unread { port, how };
            }
        }
    }
    read
}

/// The functions of `full` that run ([`fused_schedule`]), and the slots they and the system read
/// stored ([`needed`]).
fn run_and_read(
    plan: &Plan,
    inline: &HashSet<(usize, usize, usize)>,
    full: &[Call],
    kept: &Taken,
) -> (Vec<Call>, HashSet<usize>) {
    let fused: HashSet<usize> = inline
        .iter()
        .map(|&(n, _, i)| plan.nodes[n].bound[i].expect("a fused read is bound"))
        .collect();
    let values_only = |&(n, f): &Call| {
        let decl = &plan.nodes[n].decl.functions[f];
        decl.pure && !decl.writes.is_empty() && decl.writes.iter().all(|w| w.output().is_some())
    };
    // Whether the state of node `n` is taken, or a function of it that runs reads it for something:
    // one writing only what nothing reads, with no effect of its own, reads it for nothing.
    let state_read = |n: usize, needed: &HashSet<usize>, dropped: &HashSet<Call>| {
        let node = &plan.nodes[n];
        let idle = |f: usize| node.decl.functions[f].pure && written(node, f).iter().all(|s| !needed.contains(s));
        kept.states.contains(&n) || (0..node.decl.functions.len()).any(|f| node.decl.functions[f].reads_state() && !dropped.contains(&(n, f)) && !idle(f))
    };
    let mut dropped = HashSet::new();
    // First with no read fused, where a function left out is one that does not run: there a
    // state nothing reads is not written either, in any form. Then with the reads fused.
    let none = HashSet::new();
    let forms = [(&none, HashSet::new()), (inline, fused)];
    for (inline, fused) in forms.iter().take(if inline.is_empty() { 1 } else { 2 }) {
        loop {
            let needed = needed(plan, inline, kept, &dropped);
            let unread = |c: &Call| {
                let slots = written(&plan.nodes[c.0], c.1);
                let fused_away = slots.iter().any(|s| fused.contains(s));
                let decl = &plan.nodes[c.0].decl.functions[c.1];
                let state_alone = inline.is_empty() && decl.pure && decl.writes_state() && !state_read(c.0, &needed, &dropped);
                slots.iter().all(|s| !needed.contains(s)) && (fused_away || values_only(c) || state_alone)
            };
            let more: Vec<Call> =
                full.iter().copied().filter(|c| !dropped.contains(c) && unread(c)).collect();
            if more.is_empty() {
                break;
            }
            dropped.extend(more);
        }
    }
    let needed = needed(plan, inline, kept, &dropped);
    (full.iter().copied().filter(|c| !dropped.contains(c)).collect(), needed)
}
