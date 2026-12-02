//! Units: consecutive calls on one engine holding words, driven from its device.

use std::collections::HashMap;
use std::sync::Arc;

use crate::{Extent, backend::{Bind, Buf, Calls}, model::{Domain, Out, Write}};
use super::{Held, Program, Slot, failure::refuse, rounds::Keys};

/// A count of items a unit's call wrote on the device, for the unit's later calls: the counter
/// (one word), the room it may not exceed, and which of the unit's emissions it is.
#[derive(Clone)]
struct Counted {
    counter: Buf,
    room: usize,
    emission: usize,
}

impl Program {
    /// Runs `calls` (functions of nodes, none open) on engine `e`, which holds words, as one
    /// unit driven from its device: counts the device wrote stay there, and the checks are made
    /// at the end in one wait. When an emission outgrew its room or a state grew, the unit runs
    /// again: from each state it wrote as it started, except the grown ones, whose own code
    /// moved their contents across.
    pub(super) fn unit(&mut self, e: usize, calls: &[(usize, usize)], rows: [u32; 2]) {
        let mut writers: Vec<usize> = vec![];
        for &(n, f) in calls {
            if self.plan.nodes[n].decl.functions[f].writes_state() && !writers.contains(&n) {
                writers.push(n);
            }
        }
        // Every state the unit binds made current here first, so none crosses from another
        // engine (a wait) between its calls.
        for &(n, f) in calls {
            for b in self.built[&(n, f, e)].1.clone() {
                if let Bind::State(m, _) = b {
                    self.state_on(e, m);
                }
            }
        }
        // A slot the unit reads as it holds a value already and writes (a value fed back to
        // the next round) is read as it was before the unit when the unit runs again.
        let nodes = &self.plan.nodes;
        let mut both: Vec<usize> = calls
            .iter()
            .flat_map(|&(n, f)| {
                (0..nodes[n].slots.len())
                    .filter(move |&p| nodes[n].decl.functions[f].writes_output(p))
                    .map(move |p| nodes[n].slots[p])
            })
            .filter(|&slot| {
                calls.iter().any(|&(m, g)| {
                    let other = &nodes[m];
                    (0..other.bound.len()).any(|i| other.bound[i] == Some(slot) && other.decl.functions[g].reads_input(i))
                })
            })
            .collect();
        both.dedup();
        both.retain(|&s| self.slots[s].native.is_some() || !self.slots[s].held.is_empty());
        let mut fed: Vec<(usize, Vec<Held>)> = vec![];
        for slot in both {
            self.put_on(e, slot);
            fed.push((slot, self.slots[slot].held.clone()));
        }
        loop {
            for (slot, held) in &fed {
                let extent = self.slots[*slot].extent;
                self.slots[*slot] = Slot { native: None, held: held.clone(), extent };
            }
            let start: Vec<Vec<(Buf, usize)>> = writers
                .iter()
                .map(|&n| {
                    self.state_on(e, n);
                    let backend = &self.engines[e].backend;
                    let copy = self.states[n].copies.get_mut(&e).expect("made current");
                    copy.buffers
                        .iter()
                        .map(|(b, w)| {
                            let k = copy
                                .spare
                                .iter()
                                .position(|s| s.1 == *w && Arc::strong_count(&s.0) == 1);
                            let into = k.map(|k| copy.spare.swap_remove(k).0);
                            (backend.copy(b, *w, into), *w)
                        })
                        .collect()
                })
                .collect();
            let mut counted: HashMap<usize, Counted> = HashMap::new();
            let mut emissions: Vec<(usize, Buf)> = vec![];
            for &(n, f) in calls {
                self.words_call(n, f, e, rows, &mut counted, &mut emissions);
                self.mark_extents(n, f);
            }
            // The checks, in one wait: each emission's count and the bindings each state's
            // growth decides on; with them, the values written here that the host reads.
            let mut reads: Vec<(Buf, usize)> =
                emissions.iter().map(|(_, c)| (c.clone(), 1)).collect();
            let mut decides: Vec<(usize, usize)> = vec![];
            for &n in &writers {
                for k in self.dynamic[n].grow_reads() {
                    let (buf, words) = self.states[n].copies[&e].buffers[k].clone();
                    reads.push((buf, words));
                    decides.push((n, k));
                }
            }
            // And the bindings a node's code marks a refusal in.
            let mut refusers: Vec<usize> = vec![];
            for &(n, _) in calls {
                let ks = self.dynamic[n].refusal_reads();
                if ks.is_empty() || refusers.contains(&n) {
                    continue;
                }
                refusers.push(n);
                for k in ks {
                    let (buf, words) = self.states[n].copies[&e].buffers[k].clone();
                    reads.push((buf, words));
                    decides.push((n, k));
                }
            }
            let checks = reads.len();
            let mut hosts: Vec<usize> = vec![];
            for &(n, f) in calls {
                let decl = &self.plan.nodes[n].decl.functions[f];
                for (p, &slot) in self.plan.nodes[n].slots.iter().enumerate() {
                    if decl.writes_output(p)
                        && self.host_reads.contains(&slot)
                        && !counted.contains_key(&slot)
                        && let Some(stored) = self.plan.ports[slot].stored
                        && let Some(h) = self.slots[slot].held.iter().find(|h| h.0 == e)
                    {
                        reads.push((h.1.clone(), h.2 * stored.words));
                        hosts.push(slot);
                    }
                }
            }
            let mut got: Vec<Vec<u32>> = (0..checks).map(|_| vec![]).collect();
            got.extend(hosts.iter().map(|&s| std::mem::take(&mut self.scratch[s])));
            if !reads.is_empty() {
                self.waits += 1;
                let refs: Vec<(&Buf, usize)> = reads.iter().map(|(b, w)| (b, *w)).collect();
                self.engines[e].backend.read(&refs, &mut got);
            }
            let host_words = got.split_off(checks);
            let mut again = false;
            let mut emitted = vec![0; emissions.len()];
            for (j, (slot, _)) in emissions.iter().enumerate() {
                let n = got[j][0] as usize;
                let room = self.emit_room.get_mut(slot).expect("given room");
                again |= n > (*room).max(1);
                *room = n;
                emitted[j] = n;
            }
            let mut cache: HashMap<(usize, usize), Vec<u32>> = decides
                .into_iter()
                .zip(got.drain(emissions.len()..))
                .collect();
            for &n in &refusers {
                let backend = &self.engines[e].backend;
                let copy = &self.states[n].copies[&e];
                let mut read = |k: usize| {
                    cache.get(&(n, k)).cloned().unwrap_or_else(|| {
                        let (buf, words) = &copy.buffers[k];
                        backend.download(buf, *words)
                    })
                };
                self.inside = Some(n);
                if let Some(reason) = self.dynamic[n].refused(&mut read) {
                    refuse(reason);
                }
                self.inside = None;
            }
            let mut grown = vec![];
            for &n in &writers {
                self.states[n].stale = true;
                self.states[n].changes += 1;
                let mut waited = 0;
                let backend = &self.engines[e].backend;
                let copy = &self.states[n].copies[&e];
                let mut read = |k: usize| {
                    cache.remove(&(n, k)).unwrap_or_else(|| {
                        waited += 1;
                        let (buf, words) = &copy.buffers[k];
                        backend.download(buf, *words)
                    })
                };
                self.inside = Some(n);
                let more = self.dynamic[n].grow(&mut read);
                self.inside = None;
                self.waits += waited;
                if let Some(more) = more {
                    let backend = &self.engines[e].backend;
                    self.states[n].copies.get_mut(&e).unwrap().buffers =
                        more.iter().map(|w| (backend.upload(w), w.len())).collect();
                    grown.push(n);
                }
            }
            if !again && grown.is_empty() {
                for (slot, c) in counted {
                    let n = emitted[c.emission];
                    self.slots[slot]
                        .held
                        .iter_mut()
                        .filter(|h| h.0 == e)
                        .for_each(|h| h.2 = n);
                }
                for (slot, words) in hosts.into_iter().zip(host_words) {
                    self.host_value(slot, words);
                }
                for (&n, start) in writers.iter().zip(start) {
                    self.states[n].copies.get_mut(&e).unwrap().spare = start;
                }
                return;
            }
            for (slot, words) in hosts.into_iter().zip(host_words) {
                self.scratch[slot] = words;
            }
            for (&n, start) in writers.iter().zip(start) {
                if !grown.contains(&n) {
                    let copy = self.states[n].copies.get_mut(&e).unwrap();
                    copy.spare = std::mem::replace(&mut copy.buffers, start);
                }
            }
        }
    }

    /// Runs function `f` of node `n`, built for engine `e`, which holds words, as part of a
    /// unit: an items input counted on the device in this unit is read there, and each counter
    /// of what it emits is added to `emissions`.
    #[allow(clippy::too_many_arguments)]
    fn words_call(
        &mut self,
        n: usize,
        f: usize,
        e: usize,
        rows: [u32; 2],
        counted: &mut HashMap<usize, Counted>,
        emissions: &mut Vec<(usize, Buf)>,
    ) {
        let binds = self.built[&(n, f, e)].1.clone();
        let extent = self.known_extent(n, f);
        let rows = [rows[0].min(extent[1]), rows[1].min(extent[1])];
        let decl = &self.plan.nodes[n].decl.functions[f];
        let domain = decl.domain;
        // The slots it scatters into: grids, filled even when nothing lands.
        let scatters: Vec<(usize, Extent)> = decl
            .writes
            .iter()
            .filter_map(|w| match *w {
                Write::Output { port, how: Out::Scatter(_, x) } => Some((self.plan.nodes[n].slots[port], x)),
                _ => None,
            })
            .collect();
        let scattered: Vec<(usize, usize)> = scatters
            .into_iter()
            .map(|(slot, x)| (slot, self.extent_now(n, x).map_or(0, |[w, h]| w as usize * h as usize)))
            .collect();
        let mut on_device = None;
        let count = match domain {
            Domain::Items { input } => {
                let slot = self.plan.nodes[n].bound[input].expect("an items input is needed");
                match counted.get(&slot) {
                    Some(c) => {
                        on_device = Some(c.clone());
                        c.room
                    }
                    None => self.put_on(e, slot),
                }
            }
            Domain::Once => 1,
            Domain::Grid(_) => extent[0] as usize * (rows[1] - rows[0]) as usize,
            Domain::Open => unreachable!("an open function is compiled into its callers"),
        };
        if count == 0 && scattered.is_empty() {
            // Nothing to call: what it emits is no items, what it writes per call none.
            for b in &binds {
                if let Bind::Emit(slot) | Bind::Output(slot) = *b {
                    let buf = self.engines[e].backend.alloc(1);
                    self.slots[slot] = Slot { native: None, held: vec![(e, buf, 0)], extent: None };
                }
            }
            return;
        }
        // Built code binds the slots bound when it was built: an iterated input, rebound to the
        // value fed after the first round, is bound to that value instead of its first one.
        let fed: Vec<(usize, usize)> = self
            .rounds
            .iter()
            .flat_map(|r| &r.fed)
            .filter(|f| f.input.0 == n && self.plan.nodes[n].bound[f.input.1] == Some(f.slot))
            .map(|f| (f.first, f.slot))
            .collect();
        let mut outs = vec![];
        let mut emitted: Vec<(usize, Buf, usize)> = vec![];
        let mut owned: Vec<Option<Buf>> = vec![];
        for b in &binds {
            owned.push(match *b {
                Bind::System => None,
                Bind::State(m, k) => {
                    self.state_on(e, m);
                    Some(
                        self.states[m].copies[&e]
                            .buffers
                            .get(k)
                            .map(|b| b.0.clone())
                            .unwrap_or_else(|| {
                                panic!(
                                    "{} gives no words for its binding {k}",
                                    self.plan.nodes[m].id
                                )
                            }),
                    )
                }
                Bind::Input(slot) => {
                    let slot = fed.iter().find(|f| f.0 == slot).map_or(slot, |f| f.1);
                    self.put_on(e, slot);
                    let h = self.slots[slot].held.iter().find(|h| h.0 == e).unwrap();
                    Some(h.1.clone())
                }
                Bind::Output(slot) => {
                    let stored = self.plan.ports[slot].stored.expect("checked");
                    // A scatter fills its grid; any other output holds one per call.
                    let grid = scattered.iter().find(|s| s.0 == slot).map(|s| s.1);
                    let scatters = grid.is_some();
                    let len = grid.unwrap_or(count);
                    let buf = match self.spare(slot, e, len) {
                        Some(buf) => buf,
                        None => self.engines[e].backend.alloc(len * stored.words),
                    };
                    outs.push((slot, buf.clone(), len, scatters));
                    Some(buf)
                }
                Bind::Emit(slot) => {
                    let words = self.plan.ports[slot].stored.expect("checked").words;
                    let room = (*self.emit_room.entry(slot).or_insert(64)).max(1);
                    let buf = self.engines[e].backend.alloc(room * words);
                    emitted.push((slot, buf.clone(), room));
                    Some(buf)
                }
                Bind::Length(slot) => {
                    let slot = fed.iter().find(|f| f.0 == slot).map_or(slot, |f| f.1);
                    match counted.get(&slot) {
                        Some(c) => Some(c.counter.clone()),
                        None => {
                            let len = self.put_on(e, slot);
                            Some(self.engines[e].backend.upload(&[len as u32]))
                        }
                    }
                }
                Bind::Keys(slot) if self.keyed(slot) => {
                    let len = scattered.iter().find(|s| s.0 == slot).expect("a scatter's keys").1;
                    let buf = self.engines[e].backend.alloc(len.max(1));
                    self.keys.insert(slot, Keys::Held(e, buf.clone(), len));
                    Some(buf)
                }
                Bind::Keys(_) => None,
                Bind::Empty(slot) => Some(self.engines[e].backend.upload(&[self.empty_now.contains(&slot) as u32])),
                Bind::Count(slot) => {
                    let buf = self.engines[e].backend.alloc(1);
                    let (_, items, room) = emitted
                        .iter()
                        .find(|x| x.0 == slot)
                        .expect("emit first")
                        .clone();
                    self.slots[slot] = Slot { native: None, held: vec![(e, items, room)], extent: None };
                    counted.insert(
                        slot,
                        Counted {
                            counter: buf.clone(),
                            room,
                            emission: emissions.len(),
                        },
                    );
                    emissions.push((slot, buf.clone()));
                    Some(buf)
                }
            });
        }
        let refs: Vec<Option<&Buf>> = owned.iter().map(Option::as_ref).collect();
        let calls = match (&on_device, domain) {
            (Some(c), _) => Calls::Counted(&c.counter, c.room),
            (None, Domain::Items { .. }) => Calls::Items(count),
            (None, Domain::Grid(_)) => Calls::Grid { extent, rows },
            (None, _) => Calls::Once,
        };
        self.engines[e]
            .backend
            .run(&self.built[&(n, f, e)].0, &refs, calls, extent);
        for (slot, buf, len, scatters) in outs {
            self.slots[slot] = Slot { native: None, held: vec![(e, buf, len)], extent: None };
            // One output per item: as many as the items counted on the device.
            if let Some(c) = &on_device
                && !scatters
            {
                counted.insert(slot, c.clone());
            }
        }
    }
}
