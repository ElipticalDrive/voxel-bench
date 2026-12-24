//! The nodes made again past the gates that open functions cross.

use std::collections::{HashMap, HashSet};

use crate::{asynchronous::{Arrival, stored_beside}, backend::Plan, gate::{self, Gate}, model::{Access, Read}};
use super::{
    Call,
    arrived::{Again, empties_again, remake},
    bind::output_of,
    failure::{Invalid, invalid},
    late::{LATE, Late, called_inputs},
    nodes::{Making, open_functions},
};

/// Open functions carried across a gate, as the program holds them.
#[derive(Clone)]
pub(super) struct Crossed {
    /// The gate's node.
    pub(super) gate: usize,
    /// The slot it is bound to: the open functions on the near side.
    source: usize,
    /// The nodes they are made over on the near side, in the order their words cross.
    pub(super) closure: Vec<usize>,
    /// The nodes made again on the far side, in the same order.
    pub(super) shadows: Vec<usize>,
    /// The stored values their open functions read, each once: (node, input) on the near side,
    /// their words crossing after the nodes'.
    pub(super) values: Vec<(usize, usize)>,
    /// The nodes giving each of them on the far side (`Carried`), in the same order.
    pub(super) carried: Vec<usize>,
    /// The slots of the nodes they are made over that may hold their type's empty value (open
    /// functions called through a late or asynchronous edge): (near side, far side), whether
    /// each does crossing after the values.
    pub(super) empties: Vec<(usize, usize)>,
}

/// The open functions carried across gates, and what was made for them.
#[derive(Default)]
pub(super) struct Crossings {
    pub(super) crossed: Vec<Crossed>,
    /// The functions of the nodes made again with their index among their component's own.
    pub(super) own: HashMap<Call, usize>,
    /// Per gate, the node and output its readers call now.
    pub(super) root: HashMap<usize, (usize, usize)>,
    /// The nodes calling what did not cross, the gate refused or bound to what is: unbound from it.
    pub(super) lost: Vec<usize>,
}

/// What open functions carried across a gate are made over.
struct Closure {
    /// Their node, then every node they call, at any depth.
    nodes: Vec<usize>,
    /// Each as it is made again past the gate.
    again: Vec<Again>,
    /// The stored values those read, each once (per value, the place of the node reading it
    /// first, and its input).
    values: Vec<(usize, usize)>,
    /// The outputs among them that may hold their type's empty value (place, output).
    empties: Vec<(usize, usize)>,
}

/// How far the walk over the nodes open functions carried across a gate are made over came.
enum Walk {
    Ready(Closure),
    /// They call open functions carried across a gate not crossed yet.
    Wait,
    /// They call the open functions of the late edge of this index ([`Late::open`]), not made
    /// yet.
    Late(usize),
}

/// Per gate carrying open functions ([`Gate::open`]): the nodes those functions are made over
/// (their node, then every node they call, at any depth: through a late edge the nodes made as
/// its source ended the run before ([`Late::make_one`], made here when a gate needs them),
/// through an asynchronous one those made as they arrived (`arrived_shadows`)), made again past
/// the gate ([`gate::across`]: the same component and knobs, open functions only, each calling
/// the next as there), their state given whenever the gate has carried their words
/// (`Program::cross_closure`); a stored value they read crosses beside those words, each once,
/// and is given on the far side by a node of its own (`Carried`); an output that may hold its
/// type's empty value is made so past the gate where it held it ([`Crossed::empties`]); every
/// input bound to the gate, in this run or late, bound to the first one's output instead.
/// `arrived_own`: the functions of the nodes made for what arrived with their index among their
/// component's own. With them, what is refused.
pub(super) fn crossed_shadows(
    m: &mut Making,
    gates: &[Gate],
    arrivals: &[Arrival],
    late: &mut Late,
    arrived_own: &HashMap<Call, usize>,
) -> (Crossings, Vec<Invalid>) {
    let is = |id: &String| gates.iter().any(|g| g.open && g.node == *id) && !arrivals.iter().any(|a| a.node == *id);
    let pending = (0..m.nodes.len()).filter(|&n| is(&m.nodes[n].id)).collect();
    let mut crossing = Crossing { m, late, arrived_own, pending, done: Crossings::default() };
    let mut errors = vec![];
    // A gate whose open functions call ones carried across another gate waits for that one.
    while !crossing.pending.is_empty() {
        let before = crossing.pending.len();
        let mut k = 0;
        while k < crossing.pending.len() {
            let g = crossing.pending[k];
            let Some(source) = crossing.m.nodes[g].bound[0].filter(|&s| s != LATE) else {
                crossing.lose(k);
                continue;
            };
            match crossing.walk(source) {
                Ok(Walk::Ready(closure)) => {
                    crossing.pending.remove(k);
                    crossing.cross(g, source, closure);
                }
                Ok(Walk::Wait) => k += 1,
                // Refused already as it was made.
                Ok(Walk::Late(l)) if crossing.late.done[l] => crossing.lose(k),
                Ok(Walk::Late(l)) => {
                    if let Err(e) = crossing.late.make(crossing.m, &[l]) {
                        errors.extend(e);
                        crossing.lose(k);
                    }
                }
                Err(reason) => {
                    errors.push(invalid(&crossing.m.nodes[g].id, reason));
                    crossing.lose(k);
                }
            }
        }
        if crossing.pending.len() == before {
            while let Some(&g) = crossing.pending.first() {
                errors.push(invalid(&crossing.m.nodes[g].id, "its open functions call themselves across gates"));
                crossing.lose(0);
            }
        }
    }
    (crossing.done, errors)
}

/// [`crossed_shadows`] under way.
struct Crossing<'a, 'l> {
    m: &'a mut Making<'l>,
    late: &'a mut Late,
    arrived_own: &'a HashMap<Call, usize>,
    /// The gates not crossed yet.
    pending: Vec<usize>,
    done: Crossings,
}

impl Crossing<'_, '_> {
    /// The open functions of pending gate `k` do not cross: what calls them is bound to nothing.
    fn lose(&mut self, k: usize) {
        let g = self.pending.remove(k);
        let lost = self.m.rebind(self.m.nodes[g].slots[0], None);
        self.done.lost.extend(lost);
        for (l, &((n, i), source)) in self.late.open.iter().enumerate() {
            if source == (g, 0) && !self.late.done[l] {
                self.late.done[l] = true;
                self.m.nodes[n].bound[i] = None;
                self.done.lost.push(n);
            }
        }
    }

    /// Whether the open functions of node `o` call, at any depth, ones not crossed yet.
    fn calls_pending(&self, o: usize) -> bool {
        let (mut seen, mut todo) = (HashSet::from([o]), vec![o]);
        while let Some(n) = todo.pop() {
            if self.pending.contains(&n) {
                return true;
            }
            for input in called_inputs(self.m, n) {
                let Some(slot) = self.m.nodes[n].bound[input].filter(|&s| s != LATE) else { continue };
                let p = output_of(&self.m.nodes, slot).expect("an output's slot").0;
                if seen.insert(p) {
                    todo.push(p);
                }
            }
        }
        false
    }

    /// What the open functions in slot `source` are made over, or why they cannot cross.
    fn walk(&self, source: usize) -> Result<Walk, String> {
        let (nodes, empty) = (&self.m.nodes, &self.m.empty);
        let (first, port) = output_of(nodes, source).expect("an output's slot");
        let mut c = Closure { nodes: vec![], again: vec![], values: vec![], empties: vec![] };
        self.take(&mut c, first);
        if empty.contains_key(&source) {
            c.empties.push((0, port));
        }
        let mut i = 0;
        while i < c.nodes.len() {
            let n = c.nodes[i];
            let decl = &nodes[n].decl;
            for r in open_functions(decl).into_iter().flat_map(|f| &decl.functions[f].reads) {
                let Read::Input { input, how } = *r else { continue };
                let Some(slot) = nodes[n].bound[input] else { continue };
                if how != Access::Calls {
                    stored_beside(&decl.inputs[input], &nodes[n].id, ("carried across a gate", "cross"))?;
                    if !c.again[i].reads.iter().any(|r| r.0 == input) {
                        // Once however many inputs read its slot.
                        let same = |&(k, b): &(usize, usize)| slot != LATE && nodes[c.nodes[k]].bound[b] == Some(slot);
                        let v = c.values.iter().position(same).unwrap_or_else(|| {
                            c.values.push((i, input));
                            c.values.len() - 1
                        });
                        c.again[i].reads.push((input, v));
                    }
                    continue;
                }
                if slot == LATE {
                    // Through a late edge: the nodes made as its source ended the run
                    // before, once what they call has crossed.
                    let l = self.late.open.iter().position(|l| l.0 == (n, input)).expect("a late input of open functions");
                    return Ok(if self.calls_pending(self.late.open[l].1.0) { Walk::Wait } else { Walk::Late(l) });
                }
                let (p, port) = output_of(nodes, slot).expect("an output's slot");
                if self.pending.contains(&p) {
                    return Ok(Walk::Wait);
                }
                let k = c.nodes.iter().position(|&x| x == p).unwrap_or_else(|| self.take(&mut c, p));
                if empty.contains_key(&slot) && !c.empties.contains(&(k, port)) {
                    c.empties.push((k, port));
                }
                c.again[i].calls.push((input, k, port));
            }
            i += 1;
        }
        Ok(Walk::Ready(c))
    }

    /// Adds node `n` to closure `c` as it is made again; returns its place there.
    fn take(&self, c: &mut Closure, n: usize) -> usize {
        let node = &self.m.nodes[n];
        let own = open_functions(&node.decl).into_iter().map(|f| self.own_index(n, f)).collect();
        let (id, decl, knobs) = (node.id.clone(), node.decl.clone(), node.knobs.clone());
        c.again.push(Again { id, decl, knobs, own, calls: vec![], reads: vec![] });
        c.nodes.push(n);
        c.nodes.len() - 1
    }

    /// The index among its component's own of function `f` of node `c` (a node made again as
    /// another ended the run before: that one's).
    fn own_index(&self, mut c: usize, mut f: usize) -> usize {
        loop {
            if let Some(&t) = self.done.own.get(&(c, f)).or(self.arrived_own.get(&(c, f))) {
                return t;
            }
            let Some((&o, _)) = self.late.of.iter().find(|&(_, &s)| s == c) else {
                // Made without a feature, its functions are not all its component's.
                return self.m.feature_own.iter().find(|(call, _)| *call == (c, f)).map_or(f, |&(_, t)| t);
            };
            f = open_functions(&self.m.nodes[o].decl)[f];
            c = o;
        }
    }

    /// Makes what the open functions gate `g` carries (in slot `source`) are made over again
    /// past it.
    fn cross(&mut self, g: usize, source: usize, closure: Closure) {
        let Closure { nodes: list, again, values, empties } = closure;
        let gate = self.m.nodes[g].id.clone();
        let (first, own, carried) = remake(self.m, again, &values, g, &|id| gate::across(id, &gate));
        self.done.own.extend(own);
        let port = self.m.nodes[list[0]].slots.iter().position(|&x| x == source).expect("its output");
        let root = self.m.nodes[first].slots[port];
        self.m.rebind(self.m.nodes[g].slots[0], Some(root));
        for l in self.late.open.iter_mut().filter(|l| l.1 == (g, 0)) {
            l.1 = (first, port);
        }
        self.done.root.insert(g, (first, port));
        // Each output that may hold its type's empty value holds it past the gate where it
        // held it on the near side.
        let slots = empties_again(self.m, empties.iter().map(|&(k, o)| (first + k, o)).collect(), g);
        let near = empties.iter().map(|&(k, o)| self.m.nodes[list[k]].slots[o]);
        let empties = near.zip(slots).collect();
        let values = values.into_iter().map(|(k, i)| (list[k], i)).collect();
        let shadows = (first..first + list.len()).collect();
        self.done.crossed.push(Crossed { gate: g, source, closure: list, shadows, values, carried, empties });
    }
}

/// What must run before what for the gates open functions cross: a gate after the nodes they
/// are made over are written, and before the nodes made again past it are called. Each pair:
/// the later call, the earlier.
pub(super) fn given_after(plan: &Plan, crossings: &[Crossed]) -> Vec<(Call, Call)> {
    let mut given_after: Vec<(Call, Call)> = vec![];
    for c in crossings {
        given_after.push(((c.gate, 0), plan.writer[&c.source]));
        for &s in c.shadows.iter().chain(&c.carried) {
            given_after.extend((0..plan.nodes[s].decl.functions.len()).map(|f| ((s, f), (c.gate, 0))));
        }
        // The stored values read cross as they are this run (a late one: as it was).
        for &(m, i) in &c.values {
            if let Some(slot) = plan.nodes[m].bound[i].filter(|s| !plan.late.contains_key(s))
                && let Some(&w) = plan.writer.get(&slot)
            {
                given_after.push(((c.gate, 0), w));
            }
        }
    }
    given_after
}
