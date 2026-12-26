//! Rounds: the cycles iterated edges close, checked while compiling, and run.

use std::collections::{HashMap, HashSet};

use crate::{Value, backend::{Buf, Join, Plan}, model::{Combine, Out, Write}};
use super::{Program, failure::{Invalid, invalid}, order::Block};

/// An edge marked `iterated`, while compiling: the input it binds (node, input), the input of that
/// node it starts as and the slot it carries.
pub(super) struct Iterated {
    pub(super) at: String,
    /// The output it carries, as the structure names it.
    pub(super) from: String,
    pub(super) input: (usize, usize),
    pub(super) start: usize,
    pub(super) slot: usize,
}

/// Cycles closed by iterated edges and sharing functions, run in rounds: their body (functions
/// run as one block of the schedule), the inputs fed from the second round on, and the outputs
/// of the body read after it, with how each joins its rounds.
#[derive(Clone)]
pub(super) struct Rounds {
    pub(super) body: HashSet<(usize, usize)>,
    pub(super) fed: Vec<Fed>,
    pub(super) collect: Vec<(usize, Out)>,
}

/// A nearest-wins scatter's keys (`Bind::Keys`), handed by native code or held on an engine
/// (engine, buffer, words).
pub(super) enum Keys {
    Handed(Vec<u32>),
    Held(usize, Buf, usize),
}

/// The grids of a scatter joined so far, in the output's stored form: their words and, of a
/// keyed combine, the key each index holds.
type Joint = (Vec<u32>, Vec<u32>);

/// A value read after the rounds, joined over them on the device of engine `e`: its buffer, its
/// number of elements and the room for them, and a nearest-wins scatter's keys.
struct OnDevice {
    e: usize,
    buf: Buf,
    len: usize,
    room: usize,
    best: Option<Buf>,
}

/// An input an iterated edge feeds: (node, input), its first value's slot and the slot fed.
#[derive(Clone, Copy)]
pub(super) struct Fed {
    pub(super) input: (usize, usize),
    pub(super) first: usize,
    pub(super) slot: usize,
    /// The slot whose value `first` is given before the first round ([`Plan::copies`]).
    copy: Option<usize>,
}

/// What each block run in rounds feeds and joins after its rounds. An iterated edge carrying
/// other than emitted items with a stored form, or a value read after the rounds without one,
/// is a type mismatch: with them, what is refused so.
pub(super) fn rounds_of(
    plan: &Plan,
    iterated: &[Iterated],
    blocks: Vec<Block>,
    outputs: &[(String, usize)],
) -> (Vec<Rounds>, Vec<Invalid>) {
    let mut errors = vec![];
    let mut all = vec![];
    let how_written = |n: usize, f: usize, p: usize| {
        plan.nodes[n].decl.functions[f].writes.iter().find_map(|w| match *w {
            Write::Output { port, how } if port == p => Some(how),
            _ => None,
        })
    };
    for (body, edges) in blocks {
        let mut fed = vec![];
        for &e in &edges {
            let it = &iterated[e];
            let port = &plan.ports[it.slot];
            let (wn, wf) = plan.writer[&it.slot];
            let p = plan.nodes[wn].slots.iter().position(|&s| s == it.slot).expect("its writer's");
            let from = &it.from;
            let how = how_written(wn, wf, p);
            if !how.is_some_and(Out::emits) {
                errors.push(invalid(
                    &it.at,
                    format!("mismatched types: an iterated edge carries a set of items, and {from} ({}) is not items emitted", port.category_name()),
                ));
            } else if how != Some(Out::Work) {
                errors.push(invalid(
                    &it.at,
                    format!(
                        "mismatched types: an iterated edge carries work that ends when fed back, and {from} ({}) is items emitted without that statement (Out::Work)",
                        port.category_name()
                    ),
                ));
            } else if port.stored.is_none() {
                errors.push(invalid(
                    &it.at,
                    format!(
                        "mismatched types: an iterated edge needs the stored form of its items (the system counts, copies and joins them only through it), and {from} ({}) has none",
                        port.category_name()
                    ),
                ));
            }
            let first = plan.nodes[it.input.0].bound[it.input.1].expect("checked: bound");
            fed.push(Fed { input: it.input, first, slot: it.slot, copy: plan.copies.get(&first).copied() });
        }
        let at = &iterated[edges[0]].at;
        // The body's outputs read after its rounds: by functions outside it, or the system.
        let mut read_after: HashSet<usize> = outputs.iter().map(|o| o.1).collect();
        for (m, node) in plan.nodes.iter().enumerate() {
            let outside = (0..node.decl.functions.len()).filter(|&g| !body.contains(&(m, g)));
            read_after.extend(outside.flat_map(|g| plan.slots_read(m, g)).map(|(_, s)| s));
        }
        let mut collect = vec![];
        let mut written: Vec<&(usize, usize)> = body.iter().collect();
        written.sort();
        for &(n, f) in written {
            for (p, &slot) in plan.nodes[n].slots.iter().enumerate() {
                let Some(how) = how_written(n, f, p) else { continue };
                if !read_after.contains(&slot) {
                    continue;
                }
                let unjoined = match how {
                    // The last round's value is the one the slot holds; open functions run
                    // over their node's state, which is the last round's.
                    Out::One | Out::Whole(_) | Out::Callable => continue,
                    Out::Emit | Out::Work | Out::Scatter(..) if plan.ports[slot].stored.is_some() => {
                        collect.push((slot, how));
                        continue;
                    }
                    Out::Emit | Out::Work | Out::Scatter(..) => plan.ports[slot].category_name(),
                };
                errors.push(invalid(
                    format!("{}.{}", plan.nodes[n].id, plan.nodes[n].decl.outputs[p].name),
                    format!(
                        "mismatched types: read after the rounds of {at}, its rounds' values are joined, and the system joins values only through their stored form, of which {unjoined} has none"
                    ),
                ));
            }
        }
        all.push(Rounds { body, fed, collect });
    }
    (all, errors)
}

impl Program {
    /// Runs the block `span` of the schedule, cycles closed by iterated edges, in rounds: each
    /// input fed takes its first value, then what its edge carried the round before, until no
    /// iterated edge carries items; each output read after the rounds joins every round's
    /// value (emitted items one after the other, scatters each by its combine,
    /// [`Combine::join_words`], the first round's grid the join so far), through its stored
    /// form; any other holds the last round's. A value the host does not read at a round's end
    /// is joined on the device that wrote it, where its back end joins rounds (`Backend::join`),
    /// and stays there.
    pub(super) fn run_rounds(&mut self, k: usize, span: std::ops::Range<usize>) {
        let mut joined: HashMap<usize, Vec<u32>> = HashMap::new();
        let mut on_device: HashMap<usize, OnDevice> = HashMap::new();
        let mut grids: HashMap<usize, Option<Joint>> = HashMap::new();
        for f in self.rounds[k].fed.clone() {
            if let Some(source) = f.copy {
                self.copy_slot(source, f.first);
            }
        }
        self.round = 0;
        loop {
            self.run_span(span.clone());
            self.rounds_run += 1;
            self.round += 1;
            for c in 0..self.rounds[k].collect.len() {
                let (slot, how) = self.rounds[k].collect[c];
                if self.join_on_device(slot, how, &mut on_device) {
                    continue;
                }
                // Read back at the round's end check where held as words (a host read).
                let words = self.host_words(slot);
                match how {
                    Out::Emit | Out::Work => joined.entry(slot).or_default().extend(words),
                    Out::Scatter(combine, _) => {
                        let keys = if combine.keyed() { self.host_keys(slot) } else { vec![] };
                        self.join_grid(slot, combine, grids.entry(slot).or_default(), words, keys);
                    }
                    Out::One | Out::Whole(_) | Out::Callable => unreachable!("not joined"),
                }
            }
            let fed = self.rounds[k].fed.clone();
            if fed.iter().all(|f| self.is_empty(f.slot)) {
                break;
            }
            for f in &fed {
                self.plan.nodes[f.input.0].bound[f.input.1] = Some(f.slot);
            }
        }
        self.round = 0;
        for f in self.rounds[k].fed.clone() {
            self.plan.nodes[f.input.0].bound[f.input.1] = Some(f.first);
        }
        for (slot, d) in on_device {
            // The joined value replaces every form of the last round's.
            let extent = self.slots[slot].extent;
            self.slots[slot] = super::Slot { native: None, held: vec![(d.e, d.buf, d.len)], extent };
        }
        joined.extend(grids.into_iter().filter_map(|(slot, joint)| Some((slot, joint?.0))));
        for (slot, words) in joined {
            // The joined value replaces every form of the last round's.
            self.slots[slot].held.clear();
            self.host_value(slot, words);
        }
    }

    /// Joins the grid `words` a scatter wrote into `slot`, its `keys` where its `combine` is keyed,
    /// into `joint`, the join of the grids before it (none: it is the join so far), by the combine
    /// through the slot's stored form: the one join of a scatter's grids on the host, whether
    /// rounds or the shares of a split wrote them ([`Combine::join_words`]).
    fn join_grid(&self, slot: usize, combine: Combine, joint: &mut Option<Joint>, words: Vec<u32>, mut keys: Vec<u32>) {
        let size = self.plan.ports[slot].stored.expect("checked: a scatter joined has a stored form").words;
        // Handed for fewer indices than the grid has: nothing landed on the rest.
        keys.resize(if combine.keyed() { words.len() / size } else { 0 }, 0);
        let Some((joined, best)) = joint else {
            *joint = Some((words, keys));
            return;
        };
        let stated = (combine == Combine::Stated).then(|| self.native_combine(slot));
        combine.join_words(size, joined, &words, combine.keyed().then_some((&keys[..], &mut best[..])), stated);
    }

    /// `slot` the join of `grids`, the whole grids the shares of its writer scattered into, in
    /// order, each with its keys where they are asked for ([`Program::keyed`]).
    pub(super) fn joined_by_combine(&mut self, slot: usize, combine: Combine, grids: Vec<(Value, Vec<u32>)>) {
        let stored = self.plan.ports[slot].stored.expect("checked: a scatter in shares has a stored form");
        let mut joint = None;
        for (grid, keys) in grids {
            self.join_grid(slot, combine, &mut joint, (stored.upload)(&grid), keys);
        }
        let (words, keys) = joint.expect("a share at least");
        if self.keyed_in_rounds(slot) {
            self.keys.insert(slot, Keys::Handed(keys));
        }
        self.host_value(slot, words);
    }

    /// Joins this round's value of `slot` into `on_device` on the device that holds it, where
    /// the host does not read it at the round's end and its back end joins rounds; whether it
    /// did. Never where the options say otherwise ([`crate::Options::join_on_device`]).
    fn join_on_device(&mut self, slot: usize, how: Out, on_device: &mut HashMap<usize, OnDevice>) -> bool {
        let s = &self.slots[slot];
        let Some((e, from, count)) = s.held.first().cloned() else { return false };
        let backend = self.engines[e].backend.clone();
        if !self.options.join_on_device || self.host_reads.contains(&slot) || s.native.is_some() || !backend.joins() {
            return false;
        }
        let words = self.plan.ports[slot].stored.expect("checked: a stored form").words;
        let keys = match how {
            Out::Scatter(c, _) if c.keyed() => match self.take_keys(slot) {
                Keys::Held(_, buf, _) => Some(buf),
                Keys::Handed(_) => unreachable!("a value held as words has its keys held there"),
            },
            Out::Scatter(..) | Out::Emit | Out::Work | Out::One | Out::Whole(_) | Out::Callable => None,
        };
        let Some(d) = on_device.get_mut(&slot) else {
            let d = match how {
                // Room for the items of rounds to come, beside this round's.
                Out::Emit | Out::Work => {
                    let buf = backend.alloc(count.max(1) * words);
                    if count > 0 {
                        backend.join(Join::Append { from: &from, into: &buf, at: 0, count }, words);
                    }
                    OnDevice { e, buf, len: count, room: count.max(1), best: None }
                }
                // The first round's grid is the join so far.
                Out::Scatter(..) => OnDevice { e, buf: from, len: count, room: count, best: keys },
                Out::One | Out::Whole(_) | Out::Callable => unreachable!("not joined"),
            };
            on_device.insert(slot, d);
            return true;
        };
        assert_eq!(d.e, e, "a value joined over rounds moved between engines");
        match how {
            Out::Emit | Out::Work if count == 0 => {}
            Out::Emit | Out::Work => {
                if d.len + count > d.room {
                    d.room = (d.len + count).max(2 * d.room);
                    let buf = backend.alloc(d.room * words);
                    backend.join(Join::Append { from: &d.buf, into: &buf, at: 0, count: d.len }, words);
                    d.buf = buf;
                }
                backend.join(Join::Append { from: &from, into: &d.buf, at: d.len, count }, words);
                d.len += count;
            }
            Out::Scatter(combine, _) => {
                assert_eq!(d.len, count, "a scatter's grid changed size between rounds");
                let join = match combine {
                    Combine::Nearest => {
                        let (Some(keys), Some(best)) = (&keys, &d.best) else {
                            unreachable!("a nearest-wins scatter joined on its device has its keys there")
                        };
                        Join::Nearest { from: &from, keys, into: &d.buf, best, count }
                    }
                    Combine::Unique => Join::Unique { from: &from, into: &d.buf, count },
                    Combine::Stated => {
                        let c = self.plan.ports[slot].stored.and_then(|s| s.combine);
                        let combine = c.expect("refused when the node was made: its type states a combine").name;
                        Join::Stated { from: &from, into: &d.buf, count, combine }
                    }
                };
                backend.join(join, words);
            }
            Out::One | Out::Whole(_) | Out::Callable => unreachable!("not joined"),
        }
        true
    }

    /// The native code of the combine `slot`'s type states, which its scatter is joined by on
    /// the host: what an engine's extension holds of it ([`crate::ApiDecl::combines`]).
    pub(super) fn native_combine(&self, slot: usize) -> crate::NativeCombine {
        let c = self.plan.ports[slot].stored.and_then(|s| s.combine).expect("refused when the node was made: a stated scatter's type states a combine");
        let code = self.engines.iter().find_map(|e| match c.in_api(e.combines) {
            Some(crate::CombineCode::Native(f)) => Some(f),
            Some(crate::CombineCode::Text(_)) | None => None,
        });
        code.unwrap_or_else(|| panic!("no engine's extension holds native code of the combine `{}`, which the rounds join on the host", c.name))
    }

    /// Whether the keys of the nearest-wins scatter into `slot` are asked for: its grids are
    /// joined, those of the rounds or those of the shares its writer runs in.
    pub(super) fn keyed(&self, slot: usize) -> bool {
        let in_shares = |&(n, f): &(usize, usize)| {
            self.exec[n].len() > 1 && self.scatters(n, f).iter().any(|&(s, c)| s == slot && c.keyed())
        };
        self.keyed_in_rounds(slot) || self.plan.writer.get(&slot).is_some_and(in_shares)
    }

    /// Whether the rounds ask for the keys of the nearest-wins scatter into `slot`.
    fn keyed_in_rounds(&self, slot: usize) -> bool {
        self.rounds.iter().any(|r| r.collect.iter().any(|&(s, how)| s == slot && matches!(how, Out::Scatter(c, _) if c.keyed())))
    }

    /// Per output of node `n`, whether function `f` hands the keys of its nearest-wins scatter
    /// there.
    pub(super) fn keys_wanted(&self, (n, f): (usize, usize)) -> Vec<bool> {
        let asked: Vec<usize> = self.scatters(n, f).into_iter().filter(|&(s, c)| c.keyed() && self.keyed(s)).map(|s| s.0).collect();
        self.plan.nodes[n].slots.iter().map(|s| asked.contains(s)).collect()
    }

    /// The keys a native call of node `n` handed, by slot, of `keys` per output: those `wanted`.
    /// One not handed fails the call.
    pub(super) fn handed(&self, n: usize, wanted: &[bool], keys: Vec<Option<Vec<u32>>>) -> HashMap<usize, Vec<u32>> {
        let node = &self.plan.nodes[n];
        let taken = |(p, keys): (usize, Option<Vec<u32>>)| {
            let keys = keys.unwrap_or_else(|| panic!("{} did not hand the keys of its nearest-wins scatter `{}`", node.id, node.decl.outputs[p].name));
            (node.slots[p], keys)
        };
        keys.into_iter().enumerate().filter(|k| wanted[k.0]).map(taken).collect()
    }

    /// The keys the last run of `slot`'s writer handed or holds, one per index of its grid.
    fn take_keys(&mut self, slot: usize) -> Keys {
        let (n, f) = self.plan.writer[&slot];
        match self.keys.remove(&slot) {
            Some(keys) => keys,
            None => panic!("{} handed no keys of its nearest-wins scatter, whose grids are joined", self.plan.name(n, f)),
        }
    }

    /// The keys the last run of `slot`'s writer handed, as words on the host.
    pub(super) fn host_keys(&mut self, slot: usize) -> Vec<u32> {
        match self.take_keys(slot) {
            Keys::Handed(keys) => keys,
            Keys::Held(e, buf, words) => self.download(e, &buf, words),
        }
    }

    /// Whether the items in `slot` are none: by the count of its value held as words (known
    /// after its batch's end check), else of its Rust value through its stored form.
    pub(super) fn is_empty(&self, slot: usize) -> bool {
        let s = &self.slots[slot];
        match (&s.native, s.held.first()) {
            (Some(v), _) => {
                let stored = self.plan.ports[slot].stored.expect("checked: a stored form");
                (stored.upload)(v).is_empty()
            }
            (None, Some(h)) => h.2 == 0,
            (None, None) => panic!("the iterated value was not produced"),
        }
    }
}
