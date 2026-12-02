//! Values and states: a slot's forms, a node's state, and their way between host and engines.

use std::sync::Arc;

use crate::{DynNode, Value, backend::Buf};
use super::{Program, Slot};

impl Program {
    /// Node `n`'s state as words: its owner's copy, or its node object's words when it takes
    /// them back; else why it cannot be copied.
    pub(super) fn state_words(&mut self, n: usize) -> Result<Vec<Vec<u32>>, String> {
        match self.states[n].owner {
            Some(o) => {
                self.state_on(o, n);
                Ok(self.copied_back(o, n))
            }
            None if self.dynamic[n].takes_words() => Ok(self.with_node(n, |d| d.words())),
            None => Err(format!(
                "its state is held in the node object of `{}`, which takes no words, so it cannot be copied",
                self.plan.nodes[n].id
            )),
        }
    }

    /// Makes node `n`'s state `words` (as [`Program::state_words`] gave them).
    pub(super) fn set_state(&mut self, n: usize, words: Vec<Vec<u32>>) {
        match self.states[n].owner {
            Some(o) => {
                let buffers = self.engines[o].upload_all(&words);
                self.states[n].copies.entry(o).or_default().buffers = buffers;
                self.states[n].stale = true;
                self.states[n].changes += 1;
            }
            None => self.with_node(n, |d| d.take_words(words)),
        }
    }

    /// Slot `slot`'s value this frame in its stored form (read back from a device if held
    /// there only).
    pub(super) fn words_of(&mut self, slot: usize) -> Vec<u32> {
        let stored = self.plan.ports[slot].stored.expect("a stored form");
        if let Some(v) = &self.slots[slot].native {
            return (stored.upload)(v);
        }
        let (e, buf, count) = self.slots[slot]
            .held
            .first()
            .cloned()
            .expect("the slot was written");
        self.download(e, &buf, count * stored.words)
    }

    /// Gives slot `to` the value slot `from` holds now: its stored form shared where held as
    /// words, its Rust value made again from words.
    pub(super) fn copy_slot(&mut self, from: usize, to: usize) {
        let stored = self.plan.ports[from].stored.expect("checked: an iterated edge's value has a stored form");
        let s = &self.slots[from];
        let native = s.native.as_ref().map(|v| (stored.download)(&(stored.upload)(v), None));
        self.slots[to] = Slot { native, held: s.held.clone(), extent: s.extent };
    }

    /// The first `words` words of `buf` on engine `e` (a wait for its device).
    pub(super) fn download(&mut self, e: usize, buf: &Buf, words: usize) -> Vec<u32> {
        self.waits += 1;
        self.engines[e].backend.download(buf, words)
    }

    /// Gives node `n` back its state from its owner's words if they changed since (a wait for
    /// the device), so a native call of its open functions sees what the owner wrote.
    pub(super) fn take_back(&mut self, n: usize) {
        let state = &mut self.states[n];
        let Some(owner) = state.owner else {
            return;
        };
        if !state.stale {
            return;
        }
        state.stale = false;
        let words = self.copied_back(owner, n);
        self.with_node(n, |d| d.take_words(words));
    }

    /// The words of engine `e`'s copy of node `n`'s state, read back (a wait per binding).
    pub(super) fn copied_back(&mut self, e: usize, n: usize) -> Vec<Vec<u32>> {
        let buffers = self.states[n].copies[&e].buffers.clone();
        buffers.iter().map(|(buf, w)| self.download(e, buf, *w)).collect()
    }

    /// `work` on node `n`'s object, outside its functions: a crash in it names the node.
    pub(super) fn with_node<T>(&mut self, n: usize, work: impl FnOnce(&mut dyn DynNode) -> T) -> T {
        self.inside = Some(n);
        let out = work(&mut *self.dynamic[n]);
        self.inside = None;
        out
    }

    /// The empty value node `z` ([`Program::plan`]'s `empty`) is made of.
    pub(super) fn empty_value(&self, z: usize) -> Value {
        (self.plan.nodes[z].decl.outputs[0].empty.expect("a type with an empty value").native)()
    }

    /// Slot `slot`'s value in its stored form, its Rust value made if only that is there.
    pub(super) fn host_words(&mut self, slot: usize) -> Vec<u32> {
        self.bring_native(slot);
        let stored = self.plan.ports[slot].stored.expect("brought through its stored form");
        (stored.upload)(self.slots[slot].native.as_ref().expect("brought"))
    }

    /// Makes the Rust value of `slot` from its stored form if only that is there.
    pub(super) fn bring_native(&mut self, slot: usize) {
        if self.slots[slot].native.is_some() {
            return;
        }
        let stored = self.plan.ports[slot]
            .stored
            .expect("placement checked crossings");
        let (e, buf, count) = self.slots[slot]
            .held
            .first()
            .cloned()
            .expect("a value was not produced");
        let mut words = std::mem::take(&mut self.scratch[slot]);
        self.waits += 1;
        self.engines[e].backend.read(
            &[(&buf, count * stored.words)],
            std::slice::from_mut(&mut words),
        );
        self.host_value(slot, words);
    }

    /// Sets the Rust value of `slot` from its stored form, read back into `words` (memory kept
    /// for the next read), in last frame's value's memory if nothing else holds it.
    pub(super) fn host_value(&mut self, slot: usize, words: Vec<u32>) {
        let stored = self.plan.ports[slot]
            .stored
            .expect("read back through its stored form");
        let reuse = self.last[slot].native.take();
        self.slots[slot].native = Some((stored.download)(&words, reuse));
        self.scratch[slot] = words;
    }

    /// Last frame's buffer of `slot` on engine `e` if it held `count` elements and nothing else
    /// holds it.
    pub(super) fn spare(&mut self, slot: usize, e: usize, count: usize) -> Option<Buf> {
        let held = &mut self.last[slot].held;
        let k = held
            .iter()
            .position(|h| h.0 == e && h.2 == count && Arc::strong_count(&h.1) == 1)?;
        Some(held.swap_remove(k).1)
    }

    /// Puts the value in `slot` on engine `e` if it is not there; returns its number of
    /// elements.
    pub(super) fn put_on(&mut self, e: usize, slot: usize) -> usize {
        if let Some(h) = self.slots[slot].held.iter().find(|h| h.0 == e) {
            return h.2;
        }
        let stored = self.plan.ports[slot]
            .stored
            .expect("placement checked crossings");
        let words = match (
            &self.slots[slot].native,
            self.slots[slot].held.first().cloned(),
        ) {
            (Some(value), _) => (stored.upload)(value),
            (None, Some((o, buf, count))) => self.download(o, &buf, count * stored.words),
            (None, None) => panic!("a value was not produced"),
        };
        let count = words.len() / stored.words;
        // No elements: one of zeros uploaded all the same (the count says none), since code
        // holding words may bind no less than one element.
        let buf = if count == 0 {
            self.engines[e].backend.upload(&vec![0; stored.words.max(1)])
        } else {
            self.engines[e].backend.upload(&words)
        };
        self.slots[slot].held.push((e, buf, count));
        count
    }

    /// Makes node `m`'s state current as words on engine `e`: from its words when they
    /// changed, or once where `e` owns its state; where another engine owns it, from the
    /// owner's copy through the host (one wait) whenever the owner's functions changed it
    /// since.
    pub(super) fn state_on(&mut self, e: usize, m: usize) {
        // A shadow's state is given at the frame's start ([`Program::carry_open`]).
        if self.plan.shadow.contains_key(&m) {
            return;
        }
        if let Some(o) = self.states[m].owner
            && o != e
        {
            self.state_on(o, m);
            let version = self.states[m].changes;
            if self.states[m].copies.get(&e).and_then(|c| c.version) == Some(version) {
                return;
            }
            let from = self.states[m].copies[&o].buffers.clone();
            let mut words: Vec<Vec<u32>> = from.iter().map(|_| vec![]).collect();
            self.waits += 1;
            let refs: Vec<(&Buf, usize)> = from.iter().map(|(b, w)| (b, *w)).collect();
            self.engines[o].backend.read(&refs, &mut words);
            let copy = self.states[m].copies.entry(e).or_default();
            copy.buffers = self.engines[e].upload_all(&words);
            copy.version = Some(version);
            return;
        }
        let owned = self.states[m].owner == Some(e);
        let version = if owned { 0 } else { self.with_node(m, |d| d.words_version()) };
        if self.states[m].copies.get(&e).and_then(|c| c.version) != Some(version) {
            let words = self.with_node(m, |d| d.words());
            let copy = self.states[m].copies.entry(e).or_default();
            copy.buffers = self.engines[e].upload_all(&words);
            copy.version = Some(version);
        }
    }
}
