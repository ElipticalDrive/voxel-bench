//! The grids functions run over: their extents from the values or knobs that state them, late values
//! fitted to them.

use crate::{GridSize, Value, model::{Access, Domain, Out, Read, Write}};
use super::{Call, Program, Slot, bind::written};

/// The extent of the grid function `f` writes output `port` over, if it does: its own grid
/// for one value at its own index, the grid stated for a scatter or one written whole.
fn grid_of(f: &crate::FnDecl, port: usize) -> Option<GridSize> {
    f.writes.iter().find_map(|w| match (*w, f.domain) {
        (Write::Output { port: p, how: Out::One }, Domain::Grid(e)) if p == port => Some(e),
        (Write::Output { port: p, how: Out::Scatter(_, e) | Out::Whole(e) }, _) if p == port => Some(e),
        _ => None,
    })
}

impl Program {
    /// Function `f` of node `n` and those compiled into it: the writers of what it, and they,
    /// read fused.
    pub(super) fn compiled_together(&self, n: usize, f: usize) -> Vec<Call> {
        let mut all = vec![(n, f)];
        let mut k = 0;
        while let Some(&(m, g)) = all.get(k) {
            for &(_, _, i) in self.plan.inline.iter().filter(|&&(a, b, _)| (a, b) == (m, g)) {
                let writer = self.plan.writer[&self.plan.nodes[m].bound[i].expect("a fused read is bound")];
                if !all.contains(&writer) {
                    all.push(writer);
                }
            }
            k += 1;
        }
        all
    }

    /// Before function `f` of node `n` runs: each late slot it, or a function compiled into it,
    /// reads which no value came for before, or which holds a grid of another size than its grid
    /// has now, holds this run's value of the input its reader states it starts as
    /// ([`crate::Port::starts_as`](fn@crate::Port::starts_as)); of a reader stating none, the
    /// empty value, a grid's of that size.
    pub(super) fn fit_late(&mut self, n: usize, f: usize) {
        for (m, g) in self.compiled_together(n, f) {
            self.fit_late_of(m, g);
        }
    }

    /// [`Program::fit_late`] for what function `f` of node `n` reads itself.
    fn fit_late_of(&mut self, n: usize, f: usize) {
        // What another starts as is fitted before it.
        let mut inputs: Vec<usize> = (0..self.plan.nodes[n].bound.len()).collect();
        inputs.sort_by_key(|&i| self.plan.start_of(n, i).is_some());
        for i in inputs {
            let Some(l) = self.late_read(n, f, i) else { continue };
            let now = self.late_grid(n, f, i).and_then(|(m, e)| self.extent_now(m, e));
            if self.fits(n, i, l, now) {
                self.slots[l].extent = now.or(self.slots[l].extent);
                continue;
            }
            self.starting.remove(&l);
            if let Some(from) = self.plan.start_of(n, i) {
                if self.pieces.contains_key(&from) {
                    self.bring_native(from);
                }
                self.copy_slot(from, l);
            } else if let Some(now) = now {
                let stored = self.plan.ports[l].stored.expect("checked: a late edge has a stored form");
                let words = vec![0; now[0] as usize * now[1] as usize * stored.words];
                self.slots[l] = Slot { native: Some((stored.download)(&words, None, stored.held)), held: vec![], extent: Some(now) };
            }
        }
    }

    /// The late slot function `f` of node `n` reads on input `i`, if it reads one there.
    fn late_read(&self, n: usize, f: usize, i: usize) -> Option<usize> {
        let node = &self.plan.nodes[n];
        node.bound[i].filter(|l| self.plan.late.contains_key(l) && node.decl.functions[f].reads_input(i))
    }

    /// The grid of the late slot function `f` of node `n` reads on input `i`, as the node and its
    /// extent stating it: the one its writer writes it over (of a value handed on, as a join's,
    /// the one of the value handed), else, read at its own index by a function over a grid, that
    /// function's.
    fn late_grid(&self, n: usize, f: usize, i: usize) -> Option<(usize, GridSize)> {
        let reader = &self.plan.nodes[n].decl.functions[f];
        let own = match reader.domain {
            Domain::Grid(e) if reader.reads.contains(&Read::Input { input: i, how: Access::AtOwn }) => Some((n, e)),
            _ => None,
        };
        let mut source = self.plan.late_source(self.plan.nodes[n].bound[i]?);
        while let Some(&(p, _)) = self.plan.writer.get(&source)
            && self.hands_on.contains(&p)
            && let Some(&Some(from)) = self.plan.nodes[p].bound.first()
            && !self.plan.late.contains_key(&from)
        {
            source = self.plan.late_source(from);
        }
        let written = self.plan.writer.get(&source).and_then(|&(p, g)| {
            let port = self.plan.nodes[p].slots.iter().position(|&s| s == source)?;
            Some((p, grid_of(&self.plan.nodes[p].decl.functions[g], port)?))
        });
        written.or(own)
    }

    /// Whether late slot `l`, read on input `i` of node `n`, holds what it is to hold this run,
    /// its grid being of size `now` (none: it has none, or none is known).
    fn fits(&self, n: usize, i: usize, l: usize, now: Option<[u32; 2]>) -> bool {
        if self.starting.contains(&l) && self.plan.start_of(n, i).is_some() {
            return false;
        }
        let Some(now) = now else { return true };
        let stored = self.plan.ports[l].stored.expect("checked: a late edge has a stored form");
        let count = now[0] as usize * now[1] as usize;
        match (self.slots[l].extent, &self.slots[l].native, self.slots[l].held.first()) {
            (Some(x), ..) => x == now,
            (None, Some(v), _) => (stored.upload)(v).len() == count * stored.words,
            (None, None, Some(h)) => h.2 == count,
            (None, None, None) => false,
        }
    }

    /// Whether function `f` of node `n`, or one compiled into it, reads a late slot starting as a
    /// value one of `calls` writes (or that may: its grid is stated by what one of them writes):
    /// it is given that value before it runs, so it runs in no batch with them.
    pub(super) fn starts_by(&mut self, calls: &[Call], n: usize, f: usize) -> bool {
        self.compiled_together(n, f).into_iter().any(|(m, g)| {
            (0..self.plan.nodes[m].bound.len()).any(|i| {
                let (Some(from), Some(l)) = (self.plan.start_of(m, i), self.late_read(m, g, i)) else { return false };
                let of_calls = |slot: usize| calls.iter().any(|&(p, h)| written(&self.plan.nodes[p], h).contains(&slot));
                if !of_calls(from) {
                    return false;
                }
                let grid = self.late_grid(m, g, i);
                if grid.and_then(|(p, e)| self.plan.nodes[p].bound[e.input()?]).is_some_and(of_calls) {
                    return true;
                }
                let now = grid.and_then(|(p, e)| self.extent_now(p, e));
                !self.fits(m, i, l, now)
            })
        })
    }

    /// The width and height of the grid `e` of node `n` now: from the value bound to its input
    /// (this run's once written, else the last run's; `None` without one), or from the knobs
    /// the node is made of now.
    pub(super) fn extent_now(&mut self, n: usize, e: GridSize) -> Option<[u32; 2]> {
        if let Some(slot) = e.input().and_then(|i| self.plan.nodes[n].bound[i])
            && self.slots[slot].native.is_none()
            && !self.slots[slot].held.is_empty()
        {
            self.bring_native(slot);
        }
        let node = &self.plan.nodes[n];
        e.of(&node.knobs, |i| {
            let (slot, stored) = (node.bound[i]?, node.decl.inputs[i].stored?);
            let v = self.slots[slot].native.as_ref().or(self.last[slot].native.as_ref())?;
            Some((stored.upload)(v))
        })
    }

    /// [`Program::fitted`] for function `f` of node `n` and those compiled into it (over the
    /// same grid): (slot, value).
    pub(super) fn fitted_together(&mut self, n: usize, f: usize, extent: [u32; 2]) -> Vec<(usize, Value)> {
        let mut out = vec![];
        for (m, g) in self.compiled_together(n, f) {
            for (i, v) in self.fitted(m, g, extent) {
                out.extend(self.plan.nodes[m].bound[i].map(|slot| (slot, v)));
            }
        }
        out
    }

    /// The values function `f` of node `n` (over a grid `extent` wide and high) reads at its own
    /// index that hold another number of elements than its grid has indices, fitted to it
    /// through their stored form: an index past a value's end holds the empty element, elements
    /// past the grid's end are not seen. (input, value), to bind in place of the slot's.
    pub(super) fn fitted(&mut self, n: usize, f: usize, extent: [u32; 2]) -> Vec<(usize, Value)> {
        let decl = &self.plan.nodes[n].decl.functions[f];
        if !matches!(decl.domain, Domain::Grid(_)) {
            return vec![];
        }
        let want = extent[0] as usize * extent[1] as usize;
        let own: Vec<usize> = decl
            .reads
            .iter()
            .filter_map(|r| match *r {
                Read::Input { input, how: Access::AtOwn } => Some(input),
                _ => None,
            })
            .collect();
        let mut out = vec![];
        for i in own {
            let Some(slot) = self.plan.nodes[n].bound[i] else { continue };
            let Some(stored) = self.plan.ports[slot].stored else { continue };
            if self.slots[slot].extent.is_some_and(|[w, h]| w as usize * h as usize == want) {
                continue;
            }
            let Some(v) = self.slots[slot].native.as_ref() else { continue };
            let mut words = (stored.upload)(v);
            if words.len() == want * stored.words {
                continue;
            }
            words.resize(want * stored.words, 0);
            out.push((i, (stored.download)(&words, None, stored.held)));
        }
        out
    }

    /// The grid function `f` of node `n` knows (`Io::extent`), `[0, 0]` for none.
    pub(super) fn known_extent(&mut self, n: usize, f: usize) -> [u32; 2] {
        match self.plan.nodes[n].decl.functions[f].known_extent() {
            Some(e) => self.extent_now(n, e).unwrap_or([0, 0]),
            None => [0, 0],
        }
    }

    /// After function `f` of node `n` ran: each slot it wrote a grid into knows that grid; a
    /// value handed on knows the grid it was written over: a gate's its input's (one from a far
    /// machine has none here), an arriving
    /// one what its node says (`DynNode::extents`).
    pub(super) fn mark_extents(&mut self, n: usize, f: usize) {
        if self.hands_on.contains(&n)
            && let (Some(&Some(from)), &[to]) = (self.plan.nodes[n].bound.first(), &self.plan.nodes[n].slots[..])
        {
            self.slots[to].extent = self.slots[from].extent;
        }
        for (port, extent) in self.dynamic[n].extents().into_iter().enumerate() {
            let slot = self.plan.nodes[n].slots[port];
            self.slots[slot].extent = extent;
        }
        for port in 0..self.plan.nodes[n].slots.len() {
            if let Some(e) = grid_of(&self.plan.nodes[n].decl.functions[f], port) {
                let extent = self.extent_now(n, e);
                let slot = self.plan.nodes[n].slots[port];
                self.slots[slot].extent = extent;
            }
        }
    }
}
