//! Calls on native engines.

use std::sync::Arc;

use crate::{Access, Cells, DynNode, GridSize, Group, Io, Read, Value, backend::{Bind, Plan}, model::{Bound, Out, Write}};
use super::{Call, Program, Slot, rounds::Keys};

impl Program {
    /// Runs the code native engine `e` built for function `f` of node `n` (it has fused reads, so
    /// it is not split: it covers its whole grid):
    /// its bindings bound to node objects, slots' Rust values and outputs to write.
    pub(super) fn group_call(&mut self, n: usize, f: usize, e: usize) {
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
        let stated: Vec<GridSize> = self.plan.nodes[n].decl.functions[f].extents().collect();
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
    pub(super) fn native_call(&mut self, n: usize, f: usize, e: usize, cells: Option<&Cells>) {
        let extent = self.known_extent(n, f);
        let fitted = self.fitted(n, f, extent);
        let adapted;
        let mut io = io_of(&self.plan, &self.slots, (n, f), (extent, cells), &fitted, (&self.counted.open_calls, &self.feeds));
        io.keys_wanted = self.plan.nodes[n].slots.iter().enumerate().map(|(p, &s)| {
            matches!(self.plan.nodes[n].decl.functions[f].writes.iter().find(|w| matches!(w, Write::Output { port, .. } if *port == p)),
                Some(Write::Output { how: Out::Scatter(c, _), .. }) if c.keyed()) && self.keyed(s)
        }).collect();
        let node = &self.plan.nodes[n];
        adapted = self.adapted((n, f), &io);
        give_adapted(&mut io, node, &adapted);
        let own = self.own_fn.get(&(n, f)).copied().unwrap_or(f);
        self.engines[e].backend.call(self.dynamic[n].as_mut(), own, &mut io);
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
            if let Some(v) = v
                && !self.plan.nodes[n].decl.functions[f].leaves_unread(p)
            {
                let v = self.checked_output((n, f), e, p, v);
                // A value written replaces every form of the slot's last one (a round's).
                self.slots[self.plan.nodes[n].slots[p]] = Slot { native: Some(v), ..Slot::default() };
            }
        }
    }

    /// The values given function `f` of node `n` in `io` for the inputs it calls requiring optional
    /// functions they do not offer ([`Plan::adapted`]), each giving them by its type's adapters,
    /// one around another ([`crate::TypeFn::native`]): (input, value).
    pub(super) fn adapted(&self, (n, f): Call, io: &Io) -> Vec<(usize, Value)> {
        let node = &self.plan.nodes[n];
        let calls = node.decl.functions[f].reads.iter().filter_map(|r| match *r {
            Read::Input { input, how: Access::Calls } => Some(input),
            _ => None,
        });
        let giving = |i: usize| {
            let empty = node.bound[i].is_some_and(|s| self.empty_now.contains(&s));
            let mut value: Option<Value> = None;
            for f in self.plan.adapted(n, i, empty) {
                let native = f.native.expect("refused where it is placed: no native adapter");
                value = Some(native(value.as_ref().or(io.inputs[i])?));
            }
            Some((i, value?))
        };
        calls.filter_map(giving).collect()
    }

    /// `v`, what function `f` of node `n` put on output `p` in native engine `e`: of the type the
    /// output carries, in the form asked of it ([`crate::Port::form_asked`]), by the API's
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
        let bundle = out.splitting().is_some_and(|s| s.piece_type() == Some(out.ty));
        if let Some(why) = out.refuses(&v).filter(|_| !bundle) {
            panic!("{} {why}", self.plan.name(n, f));
        }
        if let Some(form) = out.form_asked() {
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

/// Gives a call of `node` the values `adapted` (input, value: [`Program::adapted`]) in place of
/// those in `io`, and to the ports standing as such an input.
pub(super) fn give_adapted<'a>(io: &mut Io<'a>, node: &crate::PlanNode, adapted: &'a [(usize, Value)]) {
    for (i, v) in adapted {
        io.inputs[*i] = Some(v);
        for (port, _) in crate::members::standing(&node.knobs.members_in).into_iter().filter(|s| s.1 == *i) {
            io.inputs[port] = Some(v);
        }
    }
}

/// What a call of function `f` of node `n` sees over `cells` of the grid `extent` it knows (none:
/// all of it): the values of `slots`, but those of `given` (input, value) in their place.
pub(super) fn io_of<'a>(
    plan: &'a Plan,
    slots: &'a [Slot],
    (n, f): Call,
    (extent, cells): ([u32; 2], Option<&Cells>),
    given: &'a [(usize, Value)],
    (open_calls, newer): (&Arc<crate::OpenCalls>, &'a [crate::asynchronous::Feed]),
) -> Io<'a> {
    let node = &plan.nodes[n];
    let value = |(i, s): (usize, &Option<usize>)| {
        given.iter().find(|x| x.0 == i).map(|x| &x.1).or_else(|| s.and_then(|s| slots[s].native.as_ref()))
    };
    let mut io = Io {
        inputs: node.bound.iter().enumerate().map(value).collect(),
        outputs: (0..node.slots.len()).map(|_| None).collect(),
        extent,
        cells: cells.cloned().unwrap_or_else(|| Cells::whole(extent)),
        share: None,
        unread: (0..node.slots.len()).map(|p| node.decl.functions[f].leaves_unread(p)).collect(),
        keys_wanted: vec![],
        keys: (0..node.slots.len()).map(|_| None).collect(),
        open_calls: open_calls.clone(),
        stored_in: node.bound.iter().map(|s| s.and_then(|s| plan.ports[s].stored.as_ref())).collect(),
        stored_out: node.slots.iter().map(|&s| plan.ports[s].stored.as_ref()).collect(),
        newer,
    };
    for (i, m) in crate::members::standing(&node.knobs.members_in) {
        io.inputs[i] = io.inputs[m];
        io.stored_in[i] = io.stored_in[m];
    }
    for (o, m) in crate::members::standing(&node.knobs.members_out) {
        io.stored_out[o] = io.stored_out[m];
    }
    // A port of members is read where one of its members is; a member's own members stand after it.
    for &(o, _, m) in node.knobs.members_out.iter().rev() {
        io.unread[o] &= io.unread[m];
    }
    io
}
