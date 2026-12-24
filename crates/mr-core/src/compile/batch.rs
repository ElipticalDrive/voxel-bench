//! Batches: consecutive calls on one engine holding words, driven from its device.

use std::collections::HashMap;
use std::sync::Arc;

use crate::{Extent, backend::{Bind, Buf, Calls}, model::{Domain, Out, Write}, scheduler::waiting};
use super::{Held, HostWords, Program, Slot, bind::written, failure::refuse, rounds::Keys};

/// A count of items a batch's call wrote on the device, for the batch's later calls: the counter
/// (one word), the room it may not exceed, and which of the batch's emissions it is.
#[derive(Clone)]
struct Counted {
    counter: Buf,
    room: usize,
    emission: usize,
}

/// What the calls of a batch wrote for its end: the counts its items are read by, and each
/// emission's slot and counter.
#[derive(Default)]
struct Written {
    counted: HashMap<usize, Counted>,
    emissions: Vec<(usize, Buf)>,
}

/// What a call of a batch writes, by slot.
#[derive(Default)]
struct Outs {
    /// Each output's buffer, its number of elements, and whether the call scatters into it.
    values: Vec<(usize, Buf, usize, bool)>,
    /// Each emission's buffer and the room it is given.
    emitted: Vec<(usize, Buf, usize)>,
}

/// What a batch's end reads, in the order read: each emission's counter, the bindings its checks
/// decide on, the values the host reads.
struct EndReads {
    buffers: Vec<(Buf, usize)>,
    /// The bindings decided on (node, binding).
    decides: Vec<(usize, usize)>,
    /// The nodes whose code marks a refusal.
    refusers: Vec<usize>,
    /// The slots the host reads.
    hosts: Vec<usize>,
}

impl Program {
    /// Runs `calls` (functions of nodes, none open) on engine `e`, which holds words, as one
    /// batch driven from its device: counts the device wrote stay there, and the checks are made
    /// at the end in one wait. When an emission outgrew its room or a state grew, the batch runs
    /// again: from each state it wrote as it started, except the grown ones, whose own code
    /// moved their contents across.
    pub(super) fn batch(&mut self, e: usize, calls: &[(usize, usize)], rows: [u32; 2]) {
        let mut writers: Vec<usize> = vec![];
        for &(n, f) in calls {
            if self.plan.nodes[n].decl.functions[f].writes_state() && !writers.contains(&n) {
                writers.push(n);
            }
        }
        // Every state the batch binds made current here first, so none crosses from another
        // engine (a wait) between its calls.
        for &(n, f) in calls {
            for b in self.built[&(n, f, e)].1.clone() {
                if let Bind::State(m, _) = b {
                    self.state_on(e, m);
                }
            }
        }
        let fed = self.fed_to(e, calls);
        loop {
            self.batches_run += 1;
            for (slot, held) in &fed {
                let extent = self.slots[*slot].extent;
                self.slots[*slot] = Slot { native: None, held: held.clone(), extent };
            }
            let start: Vec<Vec<(Buf, usize)>> = writers.iter().map(|&n| self.start_copy(e, n)).collect();
            let mut done = Written::default();
            for &(n, f) in calls {
                self.words_call(n, f, e, rows, &mut done);
                self.mark_extents(n, f);
            }
            // The checks, in one wait, and with them the values written here the host reads.
            let reads = self.end_reads(e, calls, &writers, &done);
            let checks = reads.buffers.len() - reads.hosts.len();
            let mut got: Vec<Vec<u32>> = (0..checks).map(|_| vec![]).collect();
            got.extend(reads.hosts.iter().map(|&s| std::mem::take(&mut self.scratch[s])));
            if !reads.buffers.is_empty() {
                self.waits += 1;
                self.downloaded += reads.buffers.iter().map(|(_, w)| 4 * w).sum::<usize>();
                let refs: Vec<(&Buf, usize)> = reads.buffers.iter().map(|(b, w)| (b, *w)).collect();
                waiting(|| self.engines[e].backend.read(&refs, &mut got));
            }
            let host_words = got.split_off(checks);
            let mut outgrown = false;
            let mut emitted = vec![0; done.emissions.len()];
            for (j, (slot, _)) in done.emissions.iter().enumerate() {
                let n = got[j][0] as usize;
                let room = self.emit_room.get_mut(&(*slot, self.round)).expect("given room");
                outgrown |= n > (*room).max(1);
                *room = n;
                emitted[j] = n;
            }
            let mut read: HashMap<(usize, usize), Vec<u32>> =
                reads.decides.into_iter().zip(got.drain(done.emissions.len()..)).collect();
            self.refusals(e, &reads.refusers, &read);
            let grown = self.growth(e, &writers, &mut read);
            let again = outgrown || !grown.is_empty();
            for (slot, words) in reads.hosts.into_iter().zip(host_words) {
                if again {
                    self.scratch[slot] = words;
                } else {
                    self.host_value(slot, words);
                }
            }
            for (&n, start) in writers.iter().zip(start) {
                let copy = self.states[n].copies.get_mut(&e).expect("made current");
                if !again {
                    copy.spare = start;
                } else if !grown.contains(&n) {
                    copy.spare = std::mem::replace(&mut copy.buffers, start);
                }
            }
            if !again {
                for (slot, c) in done.counted {
                    let n = emitted[c.emission];
                    self.slots[slot].held.iter_mut().filter(|h| h.0 == e).for_each(|h| h.2 = n);
                }
                return;
            }
        }
    }

    /// The slots `calls` read as they hold a value already and write (a value fed back to the
    /// next round), put on engine `e`, with what each holds: read as it was before the batch when
    /// the batch runs again.
    fn fed_to(&mut self, e: usize, calls: &[(usize, usize)]) -> Vec<(usize, Vec<Held>)> {
        let nodes = &self.plan.nodes;
        let mut both: Vec<usize> = calls
            .iter()
            .flat_map(|&(n, f)| written(&nodes[n], f))
            .filter(|&slot| {
                calls.iter().any(|&(m, g)| {
                    let other = &nodes[m];
                    (0..other.bound.len()).any(|i| other.bound[i] == Some(slot) && other.decl.functions[g].reads_input(i))
                })
            })
            .collect();
        both.dedup();
        both.retain(|&s| self.slots[s].native.is_some() || !self.slots[s].held.is_empty());
        let mut fed = vec![];
        for slot in both {
            self.put_on(e, slot);
            fed.push((slot, self.slots[slot].held.clone()));
        }
        fed
    }

    /// A copy of node `n`'s state on engine `e` as it stands, in memory kept where there is some.
    fn start_copy(&mut self, e: usize, n: usize) -> Vec<(Buf, usize)> {
        self.state_on(e, n);
        let backend = &self.engines[e].backend;
        let copy = self.states[n].copies.get_mut(&e).expect("made current");
        copy.buffers
            .iter()
            .map(|(b, w)| {
                let k = copy.spare.iter().position(|s| s.1 == *w && Arc::strong_count(&s.0) == 1);
                let into = k.map(|k| copy.spare.swap_remove(k).0);
                (backend.copy(b, *w, into), *w)
            })
            .collect()
    }

    /// What is read at the end of the batch `calls` on engine `e`: each emission's count, the
    /// bindings each state's growth decides on, those a node's code marks a refusal in; then
    /// the values written here that the host reads.
    fn end_reads(&self, e: usize, calls: &[(usize, usize)], writers: &[usize], done: &Written) -> EndReads {
        let mut buffers: Vec<(Buf, usize)> = done.emissions.iter().map(|(_, c)| (c.clone(), 1)).collect();
        let mut decides: Vec<(usize, usize)> = vec![];
        for &n in writers {
            decides.extend(self.dynamic[n].grow_reads().into_iter().map(|k| (n, k)));
        }
        let mut refusers: Vec<usize> = vec![];
        for &(n, _) in calls {
            let ks = self.dynamic[n].refusal_reads();
            if ks.is_empty() || refusers.contains(&n) {
                continue;
            }
            refusers.push(n);
            decides.extend(ks.into_iter().map(|k| (n, k)));
        }
        buffers.extend(decides.iter().map(|&(n, k)| self.states[n].copies[&e].buffers[k].clone()));
        let mut hosts: Vec<usize> = vec![];
        for &(n, f) in calls {
            for slot in written(&self.plan.nodes[n], f) {
                if self.host_reads.contains(&slot)
                    && !self.unwanted.contains(&slot)
                    && !done.counted.contains_key(&slot)
                    && let Some(stored) = self.plan.ports[slot].stored
                    && let Some(h) = self.slots[slot].held.iter().find(|h| h.0 == e)
                {
                    buffers.push((h.1.clone(), h.2 * stored.words));
                    hosts.push(slot);
                }
            }
        }
        EndReads { buffers, decides, refusers, hosts }
    }

    /// Refuses where the code of one of `refusers` on engine `e` marked so, by the bindings
    /// `read` (node, binding) at the batch's end.
    fn refusals(&mut self, e: usize, refusers: &[usize], read: &HashMap<(usize, usize), Vec<u32>>) {
        for &n in refusers {
            let mut waited = 0;
            let mut bytes = 0;
            let backend = &self.engines[e].backend;
            let copy = &self.states[n].copies[&e];
            let mut words = |k: usize| {
                read.get(&(n, k)).cloned().unwrap_or_else(|| {
                    waited += 1;
                    let (buf, words) = &copy.buffers[k];
                    bytes += 4 * words;
                    waiting(|| backend.download(buf, *words))
                })
            };
            self.inside = Some(n);
            let refused = self.dynamic[n].refused(&mut words);
            self.waits += waited;
            self.downloaded += bytes;
            if let Some(reason) = refused {
                refuse(reason);
            }
            self.inside = None;
        }
    }

    /// After a batch on engine `e` wrote the states of `writers`: lets each grow its own, by the
    /// bindings `read` (node, binding) at the batch's end; returns those that did.
    fn growth(&mut self, e: usize, writers: &[usize], read: &mut HashMap<(usize, usize), Vec<u32>>) -> Vec<usize> {
        let mut grown = vec![];
        for &n in writers {
            self.states[n].stale = true;
            self.states[n].changes += 1;
            let mut waited = 0;
            let mut bytes = 0;
            let backend = &self.engines[e].backend;
            let copy = &self.states[n].copies[&e];
            let mut words = |k: usize| {
                read.remove(&(n, k)).unwrap_or_else(|| {
                    waited += 1;
                    let (buf, words) = &copy.buffers[k];
                    bytes += 4 * words;
                    waiting(|| backend.download(buf, *words))
                })
            };
            self.inside = Some(n);
            let more = self.dynamic[n].grow(&mut words);
            self.inside = None;
            self.waits += waited;
            self.downloaded += bytes;
            if let Some(more) = more {
                let buffers = self.upload_all(e, &more);
                self.states[n].copies.get_mut(&e).expect("made current").buffers = buffers;
                grown.push(n);
            }
        }
        grown
    }

    /// Runs function `f` of node `n`, built for engine `e`, which holds words, as part of a
    /// batch: an items input counted on the device in this batch is read there, and each counter
    /// of what it emits is added to `done`.
    fn words_call(&mut self, n: usize, f: usize, e: usize, rows: [u32; 2], done: &mut Written) {
        let binds = self.built[&(n, f, e)].1.clone();
        let extent = self.known_extent(n, f);
        let rows = [rows[0].min(extent[1]), rows[1].min(extent[1])];
        let scattered = self.scattered(n, f);
        let domain = self.plan.nodes[n].decl.functions[f].domain;
        let mut on_device = None;
        let count = match domain {
            Domain::Items { input } => {
                let slot = self.plan.nodes[n].bound[input].expect("an items input is needed");
                match done.counted.get(&slot) {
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
        let mut outs = Outs::default();
        let mut owned: Vec<Option<Buf>> = vec![];
        for b in &binds {
            let b = match *b {
                Bind::Input(slot) => Bind::Input(fed.iter().find(|f| f.0 == slot).map_or(slot, |f| f.1)),
                Bind::Length(slot) => Bind::Length(fed.iter().find(|f| f.0 == slot).map_or(slot, |f| f.1)),
                b => b,
            };
            owned.push(self.bound_buffer(e, b, count, &scattered, &mut outs, done));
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
        for (slot, buf, len, scatters) in outs.values {
            self.slots[slot] = Slot { native: None, held: vec![(e, buf, len)], extent: None };
            // One output per item: as many as the items counted on the device.
            if let Some(c) = &on_device
                && !scatters
            {
                done.counted.insert(slot, c.clone());
            }
        }
    }

    /// The slots function `f` of node `n` scatters into, each with its grid's number of indices:
    /// filled even when nothing lands.
    fn scattered(&mut self, n: usize, f: usize) -> Vec<(usize, usize)> {
        let node = &self.plan.nodes[n];
        let scatters: Vec<(usize, Extent)> = node.decl.functions[f]
            .writes
            .iter()
            .filter_map(|w| match *w {
                Write::Output { port, how: Out::Scatter(_, x) } => Some((node.slots[port], x)),
                _ => None,
            })
            .collect();
        scatters
            .into_iter()
            .map(|(slot, x)| (slot, self.extent_now(n, x).map_or(0, |[w, h]| w as usize * h as usize)))
            .collect()
    }

    /// The buffer on engine `e` for binding `b` of a call made `count` times, scattering into
    /// the grids `scattered`; none where it binds none.
    fn bound_buffer(
        &mut self,
        e: usize,
        b: Bind,
        count: usize,
        scattered: &[(usize, usize)],
        outs: &mut Outs,
        done: &mut Written,
    ) -> Option<Buf> {
        match b {
            Bind::System => None,
            Bind::State(m, k) => {
                self.state_on(e, m);
                let held = self.states[m].copies[&e].buffers.get(k);
                Some(held.unwrap_or_else(|| panic!("{} gives no words for its binding {k}", self.plan.nodes[m].id)).0.clone())
            }
            Bind::Input(slot) => {
                self.put_on(e, slot);
                let h = self.slots[slot].held.iter().find(|h| h.0 == e).expect("put there");
                Some(h.1.clone())
            }
            Bind::Output(slot) => {
                let stored = self.plan.ports[slot].stored.expect("checked");
                // A scatter fills its grid; any other output holds one per call.
                let grid = scattered.iter().find(|s| s.0 == slot).map(|s| s.1);
                let len = grid.unwrap_or(count);
                let buf = match self.spare(slot, e, len) {
                    Some(buf) => buf,
                    None => self.engines[e].backend.alloc(len * stored.words),
                };
                outs.values.push((slot, buf.clone(), len, grid.is_some()));
                Some(buf)
            }
            Bind::Emit(slot) => {
                let words = self.plan.ports[slot].stored.expect("checked").words;
                let room = (*self.emit_room.entry((slot, self.round)).or_insert(64)).max(1);
                let buf = self.engines[e].backend.alloc(room * words);
                outs.emitted.push((slot, buf.clone(), room));
                Some(buf)
            }
            Bind::Length(slot) => match done.counted.get(&slot) {
                Some(c) => Some(c.counter.clone()),
                None => {
                    let len = self.put_on(e, slot);
                    Some(self.cross(e, HostWords::Length(slot), vec![len as u32]))
                }
            },
            Bind::Keys(slot) if self.keyed(slot) => {
                let len = scattered.iter().find(|s| s.0 == slot).expect("a scatter's keys").1;
                let buf = self.engines[e].backend.alloc(len.max(1));
                self.keys.insert(slot, Keys::Held(e, buf.clone(), len));
                Some(buf)
            }
            Bind::Keys(_) => None,
            Bind::Empty(slot) => {
                let empty = self.empty_now.contains(&slot) as u32;
                Some(self.cross(e, HostWords::Empty(slot), vec![empty]))
            }
            Bind::Count(slot) => {
                let buf = self.engines[e].backend.alloc(1);
                let (_, items, room) = outs.emitted.iter().find(|x| x.0 == slot).expect("emit first").clone();
                self.slots[slot] = Slot { native: None, held: vec![(e, items, room)], extent: None };
                done.counted.insert(slot, Counted { counter: buf.clone(), room, emission: done.emissions.len() });
                done.emissions.push((slot, buf.clone()));
                Some(buf)
            }
        }
    }
}
