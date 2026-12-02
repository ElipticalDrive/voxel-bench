//! Rounds: the cycles iterated edges close, checked while compiling and run in the frame.

use std::collections::{HashMap, HashSet};

use crate::{Library, backend::{Buf, Plan}, model::{Combine, Out, Write}};
use super::{Program, failure::{Invalid, invalid}, order::Block};

/// An edge marked `iterated`, while compiling: the input it binds (node, input) and the slot
/// it carries.
pub(super) struct Iterated {
    pub(super) at: String,
    pub(super) input: (usize, usize),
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

/// A nearest-wins scatter's keys ([`Bind::Keys`]), handed by native code or held on an engine
/// (engine, buffer, words).
pub(super) enum Keys {
    Handed(Vec<u32>),
    Held(usize, Buf, usize),
}

/// An input an iterated edge feeds: (node, input), its first value's slot and the slot fed.
#[derive(Clone, Copy)]
pub(super) struct Fed {
    pub(super) input: (usize, usize),
    pub(super) first: usize,
    pub(super) slot: usize,
    /// The slot whose value `first` is given before the first round ([`Plan::copies`]).
    pub(super) copy: Option<usize>,
}

/// What each block run in rounds feeds and joins after its rounds; an iterated edge carrying
/// other than emitted items is a type mismatch; refuses what it cannot run yet.
pub(super) fn rounds_of(
    lib: &Library,
    plan: &Plan,
    iterated: &[Iterated],
    blocks: Vec<Block>,
    outputs: &[(String, usize)],
) -> Result<Vec<Rounds>, Vec<Invalid>> {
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
            let from = it.at.split(" -> ").next().unwrap_or(&it.at);
            if how_written(wn, wf, p) != Some(Out::Emit) {
                errors.push(invalid(
                    &it.at,
                    format!("mismatched types: an iterated edge carries a set of items, and {from} ({}) is not items emitted", crate::input::type_name(lib, port)),
                ));
            } else if port.stored.is_none() {
                errors.push(invalid(
                    &it.at,
                    format!(
                        "mismatched types: an iterated edge needs the stored form of its items (the system counts, copies and joins them only through it), and {from} ({}) has none",
                        crate::input::type_name(lib, port)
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
            for (g, decl) in node.decl.functions.iter().enumerate() {
                if body.contains(&(m, g)) {
                    continue;
                }
                read_after.extend(
                    node.bound
                        .iter()
                        .enumerate()
                        .filter(|&(i, _)| decl.reads_input(i))
                        .filter_map(|(_, s)| *s),
                );
            }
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
                let gap = match how {
                    // The last round's value is the one the slot holds; open functions run
                    // over their node's state, which is the last round's.
                    Out::One | Out::Callable => continue,
                    Out::Emit | Out::Scatter(..) if plan.ports[slot].stored.is_some() => {
                        collect.push((slot, how));
                        continue;
                    }
                    Out::Emit | Out::Scatter(..) => crate::input::type_name(lib, &plan.ports[slot]),
                };
                errors.push(invalid(
                    format!("{}.{}", plan.nodes[n].id, plan.nodes[n].decl.outputs[p].name),
                    format!(
                        "mismatched types: read after the rounds of {at}, its rounds' values are joined, and the system joins values only through their stored form, of which {gap} has none"
                    ),
                ));
            }
        }
        all.push(Rounds { body, fed, collect });
    }
    if errors.is_empty() { Ok(all) } else { Err(errors) }
}

impl Program {
    /// Runs the block `span` of the schedule, cycles closed by iterated edges, in rounds: each
    /// input fed takes its first value, then what its edge carried the round before, until no
    /// iterated edge carries items; each output read after the rounds joins every round's
    /// value (emitted items one after the other, unique scatters each index from the round
    /// writing it, nearest-wins scatters the nearest by their keys, among equally near ones
    /// the earlier round's), through its stored form; any other holds the last round's.
    pub(super) fn run_rounds(&mut self, k: usize, span: std::ops::Range<usize>) {
        let mut joined: HashMap<usize, Vec<u32>> = HashMap::new();
        // Per nearest-wins scatter: the values joined and the key each index holds.
        let mut nearest: HashMap<usize, (Vec<u32>, Vec<u32>)> = HashMap::new();
        for f in self.rounds[k].fed.clone() {
            if let Some(source) = f.copy {
                self.copy_slot(source, f.first);
            }
        }
        loop {
            self.run_span(span.clone());
            for c in 0..self.rounds[k].collect.len() {
                let (slot, how) = self.rounds[k].collect[c];
                // Read back at the round's end check where held as words (a host read).
                self.bring_native(slot);
                let stored = self.plan.ports[slot].stored.expect("checked: a stored form");
                let size = stored.words;
                let words = (stored.upload)(self.slots[slot].native.as_ref().expect("brought"));
                if let Out::Scatter(Combine::Nearest, _) = how {
                    let mut keys = self.take_keys(slot);
                    keys.resize(words.len() / size, 0);
                    let (acc, best) = nearest.entry(slot).or_insert_with(|| (vec![0; words.len()], vec![0; keys.len()]));
                    assert_eq!(acc.len(), words.len(), "a scatter's grid changed size between rounds");
                    for (i, &k) in keys.iter().enumerate() {
                        // Strictly nearer only: among equally near ones the earlier round's.
                        if k > best[i] {
                            best[i] = k;
                            acc[i * size..(i + 1) * size].copy_from_slice(&words[i * size..(i + 1) * size]);
                        }
                    }
                    continue;
                }
                match (how, joined.entry(slot)) {
                    (Out::Emit, entry) => entry.or_default().extend(words),
                    (_, std::collections::hash_map::Entry::Vacant(v)) => {
                        v.insert(words);
                    }
                    (_, std::collections::hash_map::Entry::Occupied(mut o)) => {
                        let acc = o.get_mut();
                        assert_eq!(acc.len(), words.len(), "a scatter's grid changed size between rounds");
                        for (a, w) in acc.chunks_mut(size).zip(words.chunks(size)) {
                            if a.iter().all(|&x| x == 0) {
                                a.copy_from_slice(w);
                            }
                        }
                    }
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
        for f in self.rounds[k].fed.clone() {
            self.plan.nodes[f.input.0].bound[f.input.1] = Some(f.first);
        }
        joined.extend(nearest.into_iter().map(|(slot, (words, _))| (slot, words)));
        for (slot, words) in joined {
            // The joined value replaces every form of the last round's.
            self.slots[slot].held.clear();
            self.host_value(slot, words);
        }
    }

    /// Whether the rounds ask for the keys of the nearest-wins scatter into `slot`.
    pub(super) fn keyed(&self, slot: usize) -> bool {
        self.rounds.iter().any(|r| r.collect.iter().any(|&(s, how)| s == slot && matches!(how, Out::Scatter(Combine::Nearest, _))))
    }

    /// The keys the last run of `slot`'s writer handed, one per index of its grid.
    fn take_keys(&mut self, slot: usize) -> Vec<u32> {
        let (n, f) = self.plan.writer[&slot];
        match self.keys.remove(&slot) {
            Some(Keys::Handed(keys)) => keys,
            Some(Keys::Held(e, buf, words)) => self.download(e, &buf, words),
            None => panic!("{} handed no keys of its nearest-wins scatter, which rounds join", self.plan.name(n, f)),
        }
    }

    /// Whether the items in `slot` are none: by the count of its value held as words (known
    /// after its unit's end check), else of its Rust value through its stored form.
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
