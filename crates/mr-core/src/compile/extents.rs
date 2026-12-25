//! The grids functions run over: their extents from the values that state them, late values
//! fitted to them.

use crate::{Extent, Value, model::{Access, Domain, Out, Read, Write}};
use super::{Call, Program, Slot};

/// The extent of the grid function `f` writes output `port` over, if it does: its own grid
/// for one value at its own index, the grid stated for a scatter or one written whole.
fn grid_of(f: &crate::FnDecl, port: usize) -> Option<Extent> {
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
    /// reads holding a grid of another size than its grid has now (or none yet) holds the empty
    /// grid of that size. Its grid: the one its writer writes it over (of a value handed on, as a
    /// join's, the one of the value handed), else, read at its own index by a function over a
    /// grid, that function's.
    pub(super) fn fit_late(&mut self, n: usize, f: usize) {
        for (m, g) in self.compiled_together(n, f) {
            self.fit_late_of(m, g);
        }
    }

    /// [`Program::fit_late`] for what function `f` of node `n` reads itself.
    fn fit_late_of(&mut self, n: usize, f: usize) {
        for i in 0..self.plan.nodes[n].bound.len() {
            let Some(l) = self.plan.nodes[n].bound[i] else { continue };
            let Some(&source) = self.plan.late.get(&l) else { continue };
            let reader = &self.plan.nodes[n].decl.functions[f];
            if !reader.reads_input(i) {
                continue;
            }
            let own = match reader.domain {
                Domain::Grid(e) if reader.reads.contains(&Read::Input { input: i, how: Access::AtOwn }) => Some((n, e)),
                _ => None,
            };
            let mut source = self.plan.late_source(source);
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
            let Some((m, e)) = written.or(own) else { continue };
            let Some(now) = self.extent_now(m, e) else { continue };
            let stored = self.plan.ports[l].stored.expect("checked: a late edge has a stored form");
            let fits = match (self.slots[l].extent, &self.slots[l].native, self.slots[l].held.first()) {
                (Some(x), ..) => x == now,
                (None, Some(v), _) => (stored.upload)(v).len() == now[0] as usize * now[1] as usize * stored.words,
                (None, None, Some(h)) => h.2 == now[0] as usize * now[1] as usize,
                (None, None, None) => false,
            };
            if fits {
                self.slots[l].extent = Some(now);
                continue;
            }
            let words = vec![0; now[0] as usize * now[1] as usize * stored.words];
            self.slots[l] = Slot { native: Some((stored.download)(&words, None, stored.held)), held: vec![], extent: Some(now) };
        }
    }

    /// The width and height of the grid extent `e` of node `n` states now, from the value bound
    /// to its input (this run's once written, else the last run's); `None` without one.
    pub(super) fn extent_now(&mut self, n: usize, e: Extent) -> Option<[u32; 2]> {
        let slot = self.plan.nodes[n].bound[e.input]?;
        let stored = self.plan.nodes[n].decl.inputs[e.input].stored?;
        if self.slots[slot].native.is_none() && !self.slots[slot].held.is_empty() {
            self.bring_native(slot);
        }
        let v = self.slots[slot].native.as_ref().or(self.last[slot].native.as_ref())?;
        Some(e.shape.of(&(stored.upload)(v)))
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
