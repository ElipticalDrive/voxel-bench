//! What a run starts from and what crosses: late values, the states of the nodes made again
//! for late, crossing and arriving open functions.

use std::collections::HashMap;
use std::sync::Arc;

use crate::asynchronous::{Gift, Tap};
use super::{Program, Slot, arrived::FarOpen, failure::Failure, over_gates::OverGate};

/// The state words of several nodes ([`Program::closure_of`]) as their layout (per entry its
/// count of bindings and each one's length) and all their words after each other.
fn laid_out(states: &[Vec<Vec<u32>>]) -> (Vec<u32>, Vec<u32>) {
    let (mut layout, mut words) = (vec![], vec![]);
    for bindings in states {
        layout.push(bindings.len() as u32);
        layout.extend(bindings.iter().map(|w| w.len() as u32));
        words.extend(bindings.iter().flatten());
    }
    (layout, words)
}

/// What [`laid_out`] laid out: per entry, its bindings' contents.
fn taken_apart(layout: &[u32], mut words: &[u32]) -> Vec<Vec<Vec<u32>>> {
    let (mut states, mut lengths) = (vec![], layout.iter().map(|&n| n as usize));
    while let Some(bindings) = lengths.next() {
        let binding = |len| {
            let (w, rest) = words.split_at(len);
            words = rest;
            w.to_vec()
        };
        states.push(lengths.by_ref().take(bindings).map(binding).collect());
    }
    states
}

/// The state words of several nodes as one sequence ([`Program::closure_words`]): their
/// layout's length, their layout, their words.
fn encode_states(states: &[Vec<Vec<u32>>]) -> Vec<u32> {
    let (layout, words) = laid_out(states);
    [vec![layout.len() as u32], layout, words].concat()
}

/// What [`encode_states`] made one sequence of.
fn decode_states(words: &[u32]) -> Vec<Vec<Vec<u32>>> {
    let (layout, words) = words[1..].split_at(words[0] as usize);
    taken_apart(layout, words)
}

/// Knob values as words, two each, low first.
fn knob_words(knobs: &[f64]) -> Vec<u32> {
    knobs.iter().flat_map(|k| [k.to_bits() as u32, (k.to_bits() >> 32) as u32]).collect()
}

/// What [`knob_words`] made words of.
fn knobs_of(words: &[u32]) -> Vec<f64> {
    words.as_chunks::<2>().0.iter().map(|w| f64::from_bits(w[0] as u64 | (w[1] as u64) << 32)).collect()
}

impl Program {
    /// Gives each late slot the value its source held at the end of the run before, or the
    /// empty value of its type where it held none (the first run). One whose reader states what
    /// it starts as is given that, and a grid's that changed size is made empty, where it is
    /// read ([`Program::fit_late`]). One whose changes are given again whole holds none
    /// ([`Program::filled_again`]).
    pub(super) fn carry_late(&mut self) {
        self.starting.clear();
        let mut late: Vec<(usize, usize)> = self.plan.late.iter().map(|(&l, &s)| (l, s)).collect();
        late.sort();
        // Per source, the late slot given its value first: another late slot of the same source
        // takes the same value (its stored form shared, its Rust value made again from words).
        let mut given: HashMap<usize, usize> = HashMap::new();
        for (l, source) in late {
            let stored = self.plan.ports[l].stored.expect("checked: a late edge has a stored form");
            let empty = || Slot { native: Some((stored.download)(&[], None, stored.held)), ..Slot::default() };
            if self.emptied.contains(&l) {
                self.slots[l] = empty();
                self.starting.insert(l);
                continue;
            }
            if let Some(&first) = given.get(&source) {
                self.copy_slot(first, l);
                if self.starting.contains(&first) {
                    self.starting.insert(l);
                }
                continue;
            }
            given.insert(source, l);
            let before = std::mem::take(&mut self.last[source]);
            if before.native.is_some() || !before.held.is_empty() {
                self.slots[l] = before;
                continue;
            }
            self.slots[l] = empty();
            self.starting.insert(l);
        }
    }

    /// Gives each slot a late edge carrying open functions binds (`Plan::empty`) the value its
    /// source gave at the end of the run before (natively: that value, which holds the state
    /// it was made over), its type's empty value in the first run or where its source held
    /// that value as the run before ended; and each shadow its
    /// original's state as it stands now, at the run's start, on every engine code calling it
    /// runs on: those words themselves, or a copy where they are written in place before a
    /// caller runs ([`Program::shadow_copy`]).
    pub(super) fn carry_open(&mut self) {
        let first = self.counted.runs_begun == 0;
        self.counted.runs_begun += 1;
        let held_empty = std::mem::take(&mut self.empty_now);
        // Latest made first, as below: each takes its original's knobs and words with its state.
        let mut late: Vec<(usize, usize)> = self.plan.shadow.iter().map(|(&s, &o)| (s, o)).filter(|(s, o)| s != o).collect();
        late.sort_by(|a, b| b.cmp(a));
        for (s, o) in late {
            self.give_knobs(s, self.words_knobs(o));
        }
        let mut kept: Vec<usize> = self.kept_nodes.iter().copied().collect();
        kept.sort_by(|a, b| b.cmp(a));
        for s in kept {
            let words = self.words_now(self.plan.shadow[&s]);
            self.given.insert(s, words);
        }
        let mut slots: Vec<(usize, usize)> = self.plan.empty.iter().map(|(&s, &z)| (s, z)).collect();
        slots.sort();
        for (slot, z) in slots {
            let (s, _) = self.plan.writer[&slot];
            if self.plan.shadow[&s] == s {
                continue;
            }
            let port = self.plan.nodes[s].slots.iter().position(|&x| x == slot).expect("its writer's slot");
            let source = self.plan.nodes[self.plan.shadow[&s]].slots[port];
            let before = std::mem::take(&mut self.last[source]).native;
            let native = match before {
                Some(v) if !first => v,
                _ => self.empty_value(z),
            };
            if first || held_empty.contains(&source) {
                self.empty_now.insert(slot);
            }
            self.slots[slot] = Slot { native: Some(native), ..Slot::default() };
        }
        let mut given: Vec<(usize, usize)> = self.shadow_engines.iter().flat_map(|(&s, es)| es.iter().map(move |&e| (s, e))).collect();
        // Latest made first: a shadow of a shadow (made after it) takes that one's words as
        // they stood the run before, before that one is given this run's.
        given.sort_by(|a, b| b.cmp(a));
        given.retain(|&(s, _)| self.plan.shadow[&s] != s);
        for (s, e) in given {
            let o = self.plan.shadow[&s];
            self.state_on(e, o);
            if !self.states[o].copies.contains_key(&e) {
                // Made again for what crosses or arrives, and given nothing yet: its node's own.
                let words = self.with_node(o, |d| d.words());
                let buffers = self.upload_all(e, &words);
                self.states[o].copies.entry(e).or_default().buffers = buffers;
            }
            let words = self.states[o].copies[&e].buffers.clone();
            let words = if self.shadow_copy.contains(&(s, e)) {
                let backend = &self.engines[e].backend;
                let spare = std::mem::take(&mut self.states[s].copies.entry(e).or_default().buffers);
                words
                    .iter()
                    .map(|(b, w)| {
                        let into = spare.iter().find(|x| x.1 == *w && Arc::strong_count(&x.0) == 1).map(|x| x.0.clone());
                        (backend.copy(b, *w, into), *w)
                    })
                    .collect()
            } else {
                words
            };
            let copy = self.states[s].copies.entry(e).or_default();
            copy.buffers = words;
            copy.version = Some(self.counted.runs_begun);
        }
    }

    /// Gives the nodes made again for open functions that arrive from another program
    /// (`arrived_shadows`) the state words that arrived this run: natively taken by the node
    /// object, on each engine holding words calling them uploaded there. Where none arrived,
    /// the slot holds its type's empty value and they are not called natively.
    pub(super) fn carry_arrived(&mut self) {
        for k in 0..self.arriving.len() {
            let arrived = match &self.arriving[k].tap {
                // Given as the far machine's run ends, within the run (`Program::cross_far`).
                Tap::Run(..) => continue,
                Tap::Input(name) => {
                    let name = name.clone();
                    self.giver(&name).ok().and_then(|g| g.value.as_ref().map(crate::input::SetWords::one)).filter(|w| !w.is_empty())
                }
                tap => tap.take(),
            };
            self.give_arrived(k, arrived.as_deref());
        }
    }

    /// Runs function `f` of the far run `far_open[k]` on engine `e`: given first the state words
    /// of the nodes the open functions entering it are made over, as they stand now; as it ends,
    /// the nodes made again for those leaving it take the words it was given.
    pub(super) fn cross_far(&mut self, k: usize, f: usize, e: usize) {
        let FarOpen { node, gifts, arriving } = self.far_open[k].clone();
        let words = gifts.iter().map(|(_, gift)| match gift {
            Gift::Open(ids, values, empties) => self.closure_state(ids, values, empties),
            Gift::Stored(_) => unreachable!("open functions entering"),
        });
        let words: Vec<Vec<u32>> = words.collect();
        fn run(p: &mut Program, node: usize) -> &mut crate::far::Running {
            p.dynamic[node].as_any_mut().downcast_mut().expect("a far run")
        }
        run(self, node).give_open(words);
        self.run_on(node, f, e, None);
        let left = run(self, node).left_open().to_vec();
        for (words, k) in left.iter().zip(arriving) {
            self.give_arrived(k, Some(words));
        }
    }

    /// Gives the nodes made again for the arriving open functions `arriving[k]` the state words
    /// `arrived`; none: their slot holds its type's empty value.
    fn give_arrived(&mut self, k: usize, arrived: Option<&[u32]>) {
        let (root, shadows) = (self.arriving[k].root, self.arriving[k].shadows.clone());
        let states = arrived.map(decode_states);
        if states.is_none() {
            self.empty_now.insert(root);
            // An observation of a type with no empty value holds no value then.
            let native = self.plan.empty.get(&root).map(|&z| self.empty_value(z));
            self.slots[root] = Slot { native, ..Slot::default() };
        }
        let (carried, empties) = (self.arriving[k].carried.clone(), self.arriving[k].empties.clone());
        if let Some(states) = &states {
            let after = shadows.len() + carried.len() + empties.len();
            for (i, &s) in shadows.iter().enumerate() {
                self.give_knobs(s, knobs_of(&states[after + i][0]));
            }
        }
        self.give_states(&shadows, states.as_deref());
        if let Some(states) = &states {
            self.give_carried(&carried, states, shadows.len());
            self.take_empties(&empties, states, shadows.len() + carried.len());
        }
    }

    /// Gives `shadows`, nodes made again for open functions, the state words that crossed or
    /// arrived for them (per node, in their order): natively taken by the node object, on each
    /// engine holding words calling them uploaded there. Given none, each not given words yet
    /// takes its node object's own where it is called.
    fn give_states(&mut self, shadows: &[usize], states: Option<&[Vec<Vec<u32>>]>) {
        for (i, &s) in shadows.iter().enumerate() {
            let words = match states {
                Some(states) => states[i].clone(),
                None if self.states[s].copies.is_empty() => self.with_node(s, |d| d.words()),
                None => continue,
            };
            if states.is_some() && self.dynamic[s].takes_words() {
                self.with_node(s, |d| d.take_words(words.clone()));
            }
            let engines: Vec<usize> = self.shadow_engines.get(&s).map_or(vec![], |e| e.iter().copied().collect());
            for e in engines {
                let buffers = self.upload_all(e, &words);
                let copy = self.states[s].copies.entry(e).or_default();
                copy.buffers = buffers;
                copy.version = Some(self.counted.runs_begun);
            }
            if states.is_some() {
                self.given.insert(s, words);
            }
        }
    }

    /// Runs function `f` of gate `over_gates[k]` on engine `e`: the state words of the nodes the
    /// open functions it carries are made over, as they stand now, cross it, and the nodes made
    /// again past it take what arrived.
    pub(super) fn cross_closure(&mut self, k: usize, f: usize, e: usize) {
        let OverGate { gate, closure, shadows, values, carried, empties, .. } = self.over_gates[k].clone();
        let (near, far): (Vec<usize>, Vec<usize>) = empties.into_iter().unzip();
        let (layout, words) = laid_out(&self.closure_of(&closure, &values, &near));
        self.with_node(gate, |d| d.take_words(vec![layout, words]));
        self.run_on(gate, f, e, None);
        let states = self.with_node(gate, |d| {
            let [layout, words] = &d.words()[..] else { unreachable!("a gate of open functions") };
            taken_apart(layout, words)
        });
        for (&c, &s) in closure.iter().zip(&shadows) {
            self.give_knobs(s, self.words_knobs(c));
        }
        self.give_states(&shadows, Some(&states));
        self.give_carried(&carried, &states, shadows.len());
        self.take_empties(&far, &states, shadows.len() + carried.len());
    }

    /// Gives each of `carried` (`Carried`) its value's words, the entries of `states` after
    /// the first `after` (the nodes').
    fn give_carried(&mut self, carried: &[usize], states: &[Vec<Vec<u32>>], after: usize) {
        for (j, &c) in carried.iter().enumerate() {
            let words = states[after + j][0].clone();
            self.dynamic[c].take_words(vec![words]);
        }
    }

    /// The state words of nodes `ids`, as they stand after a run, then the stored words of the
    /// values `values` their open functions read (node id, input), then whether each output
    /// `empties` (node id, output) holds its type's empty value, then the knobs each node's
    /// state was made with, in one sequence the program reading them takes apart ([`decode_states`]): how open functions over them cross to
    /// another program.
    pub(crate) fn closure_words(&mut self, ids: &[String], values: &[(String, usize)], empties: &[(String, usize)]) -> Result<Vec<u32>, Failure> {
        self.contained(|p| p.closure_state(ids, values, empties))
    }

    /// [`Program::closure_words`], without containing a crash.
    pub(super) fn closure_state(&mut self, ids: &[String], values: &[(String, usize)], empties: &[(String, usize)]) -> Vec<u32> {
        let at = |id: &str| self.plan.nodes.iter().position(|n| n.id == id).expect("a node of the program");
        let nodes: Vec<usize> = ids.iter().map(|id| at(id)).collect();
        let values: Vec<(usize, usize)> = values.iter().map(|(id, i)| (at(id), *i)).collect();
        let empties: Vec<usize> = empties.iter().map(|(id, o)| self.plan.nodes[at(id)].slots[*o]).collect();
        let mut states = self.closure_of(&nodes, &values, &empties);
        states.extend(nodes.iter().map(|&n| vec![knob_words(&self.words_knobs(n))]));
        encode_states(&states)
    }

    /// The state words of node `m` as they stand now; a node made again for open functions that
    /// crossed or arrived, or as its original ended the run before: the words it was given.
    fn words_now(&mut self, m: usize) -> Vec<Vec<u32>> {
        match self.states[m].owner {
            _ if self.given.contains_key(&m) => self.given[&m].clone(),
            Some(o) => {
                self.state_on(o, m);
                self.copied_back(o, m)
            }
            None => self.with_node(m, |d| d.words()),
        }
    }

    /// The state words of `nodes`, each as [`Program::words_now`] has them. After them, each as
    /// one more entry of one binding, the stored words of the values the inputs `values` (node, input) read this run; then
    /// per slot of `empties`, 1 where it holds its type's empty value, else 0.
    fn closure_of(&mut self, nodes: &[usize], values: &[(usize, usize)], empties: &[usize]) -> Vec<Vec<Vec<u32>>> {
        let mut out = vec![];
        for &m in nodes {
            // Made as its original ended the run before: given those words from the next
            // run on (in this one, the first, it holds the empty value: words unused); one
            // made so itself is kept too, its words of the run before taken from there.
            let mut s = m;
            while let Some(&o) = self.plan.shadow.get(&s).filter(|&&o| o != s) {
                self.kept_nodes.insert(s);
                s = o;
            }
            out.push(self.words_now(m));
        }
        for &(m, i) in values {
            let slot = self.plan.nodes[m].bound[i].expect("a value read is bound");
            out.push(vec![self.words_of(slot)]);
        }
        for slot in empties {
            out.push(vec![vec![self.empty_now.contains(slot) as u32]]);
        }
        out
    }

    /// Gives each slot of `empties` (`Plan::empty`) its type's empty value where the entry of
    /// `states` after the first `after` says it held it where it was sent (one lost is a zero:
    /// it did not), else lets its writer write it.
    fn take_empties(&mut self, empties: &[usize], states: &[Vec<Vec<u32>>], after: usize) {
        for (j, &slot) in empties.iter().enumerate() {
            if states[after + j][0][0] != 0 {
                self.empty_now.insert(slot);
                let empty = self.empty_value(self.plan.empty[&slot]);
                self.slots[slot] = Slot { native: Some(empty), ..Slot::default() };
            } else {
                self.empty_now.remove(&slot);
            }
        }
    }
}
