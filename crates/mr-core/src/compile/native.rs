//! Calls on native engines.

use std::sync::Arc;

use crate::{Backend, DynNode, Extent, FnDecl, Group, Io, Value, backend::{Bind, Plan}, model::{Bound, Out, Write}};
use super::{Call, Program, Slot, rounds::Keys};

impl Program {
    /// Runs the code native engine `e` built for function `f` of node `n` (it has fused reads):
    /// its bindings bound to node objects, slots' Rust values and outputs to write.
    pub(super) fn group_call(&mut self, n: usize, f: usize, e: usize, rows: [u32; 2]) {
        // Built code binds the slots bound when it was built: an iterated input, rebound to the
        // value fed after the first round, is bound to that value instead of its first one.
        let fed: Vec<(usize, usize)> = self
            .rounds
            .iter()
            .flat_map(|r| &r.fed)
            .filter(|f| f.input.0 == n && self.plan.nodes[n].bound[f.input.1] == Some(f.slot))
            .map(|f| (f.first, f.slot))
            .collect();
        let binds: Vec<Bind> = self.built[&(n, f, e)]
            .1
            .iter()
            .map(|b| match *b {
                Bind::Input(slot) => {
                    Bind::Input(fed.iter().find(|f| f.0 == slot).map_or(slot, |f| f.1))
                }
                b => b,
            })
            .collect();
        for b in &binds {
            if let Bind::Input(slot) = *b
                && !self.slots[slot].held.is_empty()
            {
                self.bring_native(slot);
            }
        }
        let extent = self.known_extent(n, f);
        let rows = [rows[0].min(extent[1]), rows[1].min(extent[1])];
        let stated: Vec<Extent> = self.plan.nodes[n].decl.functions[f].extents().collect();
        let extents = stated.into_iter().map(|x| self.extent_now(n, x).unwrap_or([0, 0])).collect();
        let fitted = self.fitted_together(n, f, extent);
        let wanted: Vec<bool> = binds.iter().map(|b| matches!(*b, Bind::Keys(s) if self.keyed(s))).collect();
        // Each node is bound once at most (a build binds what it needs once).
        let mut objects: Vec<Option<&mut Box<dyn DynNode>>> =
            self.dynamic.iter_mut().map(Some).collect();
        let mut group = Group {
            binds: binds
                .iter()
                .enumerate()
                .map(|(k, b)| match *b {
                    // Through the trait object, not the box: the node's own type.
                    Bind::State(m, _) => Bound::Node(crate::AsAny::as_any_mut(
                        &mut **objects[m].take().expect("a node bound once"),
                    )),
                    Bind::Input(slot) => Bound::Input(
                        fitted.iter().find(|x| x.0 == slot).map(|x| &x.1).or(self.slots[slot].native.as_ref()),
                    ),
                    Bind::Output(_) => Bound::Output(None),
                    Bind::Keys(_) => Bound::Keys(wanted[k], None),
                    _ => Bound::Other,
                })
                .collect(),
            extent,
            extents,
            rows,
            probe: false,
            unfit: vec![],
        };
        self.engines[e]
            .backend
            .call_built(&self.built[&(n, f, e)].0, &mut group);
        let mut outs: Vec<(usize, Option<Value>)> = vec![];
        for (b, v) in binds.iter().zip(group.binds) {
            match (*b, v) {
                (Bind::Output(slot), Bound::Output(v)) => outs.push((slot, v)),
                (Bind::Keys(slot), Bound::Keys(true, keys)) => {
                    let keys = keys.unwrap_or_else(|| panic!("{} did not hand the keys of its nearest-wins scatter", self.plan.name(n, f)));
                    self.keys.insert(slot, Keys::Handed(keys));
                }
                _ => {}
            }
        }
        for (slot, v) in outs {
            let v = v.unwrap_or_else(|| panic!("{} did not write slot {slot}", self.plan.name(n, f)));
            if let Some(why) = self.plan.ports[slot].refuses(&v) {
                panic!("{} {why}", self.plan.name(n, f));
            }
            self.slots[slot] = Slot { native: Some(v), ..Slot::default() };
        }
    }

    /// Calls function `f` of node `n` through native engine `e`.
    pub(super) fn native_call(&mut self, n: usize, f: usize, e: usize, rows: [u32; 2]) {
        let extent = self.known_extent(n, f);
        let rows = [rows[0].min(extent[1]), rows[1].min(extent[1])];
        let fitted = self.fitted(n, f, extent);
        let mut io = io_of(&self.plan, &self.slots, (n, f), (extent, rows), &fitted, (&self.counted.open_calls, &self.feeds));
        io.keys_wanted = self.plan.nodes[n].slots.iter().enumerate().map(|(p, &s)| {
            matches!(self.plan.nodes[n].decl.functions[f].writes.iter().find(|w| matches!(w, Write::Output { port, .. } if *port == p)),
                Some(Write::Output { how: Out::Scatter(c, _), .. }) if c.keyed()) && self.keyed(s)
        }).collect();
        let node = &self.plan.nodes[n];
        let own = self.own_fn.get(&(n, f)).copied().unwrap_or(f);
        called(&node.decl.functions[f], own, &*self.engines[e].backend, self.dynamic[n].as_mut(), &mut io);
        // What it wrote on a port of members standing as one member is that member's value.
        for (o, m) in crate::members::standing(&node.knobs.members_out) {
            if io.outputs[m].is_none() {
                io.outputs[m] = io.outputs[o].take();
            }
        }
        let wanted = std::mem::take(&mut io.keys_wanted);
        for (p, keys) in std::mem::take(&mut io.keys).into_iter().enumerate() {
            if wanted[p] {
                let keys = keys.unwrap_or_else(|| panic!("{} did not hand the keys of its nearest-wins scatter `{}`", node.id, node.decl.outputs[p].name));
                self.keys.insert(node.slots[p], Keys::Handed(keys));
            }
        }
        for (p, v) in io.outputs.into_iter().enumerate() {
            if let Some(v) = v {
                let v = self.checked_output((n, f), e, p, v);
                // A value written replaces every form of the slot's last one (a round's).
                self.slots[self.plan.nodes[n].slots[p]] = Slot { native: Some(v), ..Slot::default() };
            }
        }
    }

    /// `v`, what function `f` of node `n` put on output `p` in native engine `e`: of the type the
    /// output carries, in the form of its type where the type states one, by the API's
    /// extension (its lack refused when the node was made), giving the parts its type gives
    /// itself there.
    pub(super) fn checked_output(&self, (n, f): Call, e: usize, p: usize, mut v: Value) -> Value {
        let node = &self.plan.nodes[n];
        assert!(
            node.decl.functions[f].writes_output(p),
            "{} wrote output {p}, which `{}` does not declare",
            node.id,
            node.decl.functions[f].name
        );
        // A split's bundle of a split type of its own holds the whole value split until each
        // member is given its piece ([`crate::split`]).
        let out = &node.decl.outputs[p];
        let bundle = out.splitting.as_ref().is_some_and(|s| s.piece_type() == Some(out.ty));
        if let Some(why) = out.refuses(&v).filter(|_| !bundle) {
            panic!("{} {why}", self.plan.name(n, f));
        }
        if let Some(form) = node.decl.outputs[p].stored.and_then(|s| s.form) {
            let Some(crate::FormCode::Native(code)) = form.in_api(self.engines[e].forms) else {
                panic!("{}: the API's extension holds no native form of `{}`", self.plan.name(n, f), form.name)
            };
            (form.apply)(&mut v, &form.values(&node.knobs), code);
        }
        // The parts its type gives itself there, given ([`crate::Follows`]).
        match (out.follows, node.knobs.given_out(p, out)) {
            (Some(follows), bits) if bits != 0 => (follows.native)(&v, bits),
            _ => v,
        }
    }
}

/// What a call of function `f` of node `n` sees over `rows` of the grid `extent` it knows: the
/// values of `slots`, but those of `given` (input, value) in their place.
pub(super) fn io_of<'a>(
    plan: &'a Plan,
    slots: &'a [Slot],
    (n, f): Call,
    (extent, rows): ([u32; 2], [u32; 2]),
    given: &'a [(usize, Value)],
    (open_calls, newer): (&Arc<crate::OpenCalls>, &'a [crate::asynchronous::Feed]),
) -> Io<'a> {
    let node = &plan.nodes[n];
    let decl = &node.decl.functions[f];
    let value = |(i, s): (usize, &Option<usize>)| {
        given.iter().find(|x| x.0 == i).map(|x| &x.1).or_else(|| s.and_then(|s| slots[s].native.as_ref()))
    };
    let mut io = Io {
        inputs: node.bound.iter().enumerate().map(value).collect(),
        outputs: (0..node.slots.len()).map(|_| None).collect(),
        extent,
        rows,
        keys_wanted: vec![],
        keys: (0..node.slots.len()).map(|_| None).collect(),
        open_calls: open_calls.clone(),
        facts: crate::derive::Facts {
            decl,
            args: crate::derive::arguments(decl, node.bound.len(), &node.knobs.members_in),
            written: crate::derive::written(decl, &node.knobs.members_out),
            inputs: node.bound.iter().map(|s| s.and_then(|s| plan.ports[s].stored.as_ref())).collect(),
            outputs: node.slots.iter().map(|&s| plan.ports[s].stored.as_ref()).collect(),
        },
        newer,
    };
    for (i, m) in crate::members::standing(&node.knobs.members_in) {
        io.inputs[i] = io.inputs[m];
        io.facts.inputs[i] = io.facts.inputs[m];
    }
    for (o, m) in crate::members::standing(&node.knobs.members_out) {
        io.facts.outputs[o] = io.facts.outputs[m];
    }
    io
}

/// Calls the function declared `decl` of `object`, its component's own `own`, through `backend`:
/// its dynamic form made by the system where it has one, else its node's own call.
pub(super) fn called(decl: &FnDecl, own: usize, backend: &dyn Backend, object: &mut dyn DynNode, io: &mut Io) {
    if !decl.dynamic.is_some_and(|run| run(object, io)) {
        backend.call(object, own, io);
    }
}
