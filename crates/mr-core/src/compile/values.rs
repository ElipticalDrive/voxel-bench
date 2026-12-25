//! Values and states: a slot's forms, a node's state, and their way between host and engines.

use std::sync::Arc;

use crate::{DynNode, Value, backend::Buf, scheduler::waiting};
use super::{HostWords, Program, Slot, StateCopy};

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
                let buffers = self.upload_all(o, &words);
                let copy = self.states[n].copies.entry(o).or_default();
                copy.buffers = buffers;
                copy.sent.clear();
                self.states[n].stale = true;
                self.states[n].changes += 1;
            }
            None => self.with_node(n, |d| d.take_words(words)),
        }
    }

    /// Slot `slot`'s value this run in its stored form (read back from a device if held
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
        let stored = self.plan.ports[from].stored.expect("checked: a value given to another slot has a stored form");
        let s = &self.slots[from];
        let native = s.native.as_ref().map(|v| (stored.download)(&(stored.upload)(v), None, stored.held));
        self.slots[to] = Slot { native, held: s.held.clone(), extent: s.extent };
    }

    /// The first `words` words of `buf` on engine `e` (a wait for its device).
    pub(super) fn download(&mut self, e: usize, buf: &Buf, words: usize) -> Vec<u32> {
        let mut out = [vec![]];
        self.read_back(e, &[(buf, words)], &mut out);
        let [out] = out;
        out
    }

    /// Replaces each of `into` by the first words of its buffer of `bufs` on engine `e`, in one
    /// wait for its device ([`crate::Backend::read`]).
    pub(super) fn read_back(&mut self, e: usize, bufs: &[(&Buf, usize)], into: &mut [Vec<u32>]) {
        let limit = self.options.wait_limit();
        waiting(|| self.engines[e].backend.read(bufs, into, limit));
        self.has_read(e, 1, bufs.iter().map(|(_, w)| 4 * w).sum());
    }

    /// Counts `waits` waits for engine `e`'s device, which read `bytes` bytes: after one, all
    /// submitted to it before is finished.
    pub(super) fn has_read(&mut self, e: usize, waits: usize, bytes: usize) {
        self.waits += waits;
        self.downloaded += bytes;
        if waits > 0 {
            self.submitted.retain(|s| s.0 != e);
        }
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

    /// Replaces `words` by slot `slot`'s value in its stored form, each word copied once: from
    /// its Rust value if that is there, else straight from the device holding it (no Rust value
    /// made). `words`' memory is kept where the device's read fills it.
    pub(super) fn read_words(&mut self, slot: usize, words: &mut Vec<u32>) {
        let stored = self.plan.ports[slot].stored.expect("read through its stored form");
        if let Some(native) = &self.slots[slot].native {
            *words = (stored.upload)(native);
            return;
        }
        let (e, buf, count) = self.slots[slot].held.first().cloned().expect("a value was not produced");
        self.read_back(e, &[(&buf, count * stored.words)], std::slice::from_mut(words));
    }

    /// Makes the Rust value of `slot` from its stored form if only that is there.
    pub(super) fn bring_native(&mut self, slot: usize) {
        if self.slots[slot].native.is_some() {
            return;
        }
        if let Some(pieces) = self.pieces.remove(&slot) {
            self.slots[slot].native = Some(self.joined(slot, pieces));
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
        self.read_back(e, &[(&buf, count * stored.words)], std::slice::from_mut(&mut words));
        self.host_value(slot, words);
    }

    /// Sets the Rust value of `slot` from its stored form, read back into `words` (memory kept
    /// for the next read), in the last run's value's memory if nothing else holds it.
    pub(super) fn host_value(&mut self, slot: usize, words: Vec<u32>) {
        let stored = self.plan.ports[slot]
            .stored
            .expect("read back through its stored form");
        let reuse = self.last[slot].native.take();
        self.slots[slot].native = Some((stored.download)(&words, reuse, stored.held));
        self.scratch[slot] = words;
    }

    /// The last run's buffer of `slot` on engine `e` if it held `count` elements and nothing else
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
        // No elements: one of zeros put there all the same (the count says none), since code
        // holding words may bind no less than one element.
        let words = if count == 0 { vec![0; stored.words.max(1)] } else { words };
        let buf = self.cross(e, HostWords::Value(slot), words);
        self.slots[slot].held.push((e, buf, count));
        count
    }

    /// Makes node `m`'s state current as words on engine `e`: from its words when they
    /// changed, or once where `e` owns its state; where another engine owns it, from the
    /// owner's copy through the host (one wait) whenever the owner's functions changed it
    /// since.
    pub(super) fn state_on(&mut self, e: usize, m: usize) {
        // A shadow's state is given at the run's start ([`Program::carry_open`]).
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
            let refs: Vec<(&Buf, usize)> = from.iter().map(|(b, w)| (b, *w)).collect();
            self.read_back(o, &refs, &mut words);
            self.send_state(e, m, words.into_iter().map(Some).collect(), version);
            return;
        }
        let owned = self.states[m].owner == Some(e);
        let version = if owned { 0 } else { self.with_node(m, |d| d.words_version()) };
        let held = self.states[m].copies.get(&e).and_then(|c| c.version);
        if held != Some(version) {
            if owned {
                let words = self.with_node(m, |d| d.words());
                let buffers = self.upload_all(e, &words);
                let copy = self.states[m].copies.entry(e).or_default();
                copy.buffers = buffers;
                copy.version = Some(version);
            } else {
                // Asked only for what changed where the buffers hold what was sent at a version
                // and may be kept.
                let sent = |c: &StateCopy| !c.sent.is_empty() && c.sent.len() == c.buffers.len();
                let since = held.filter(|_| self.options.write_changed && self.states[m].copies.get(&e).is_some_and(sent));
                let words = self.with_node(m, |d| match since {
                    Some(v) => d.words_since(v),
                    None => d.words().into_iter().map(Some).collect(),
                });
                self.send_state(e, m, words, version);
            }
        }
    }

    /// Makes engine `e`'s copy of node `m`'s state (one following words written elsewhere)
    /// hold `words`, of version `version`, each binding sent as [`Program::send`] does over
    /// the words last sent into it; one of `None` unchanged since then, left as it is.
    fn send_state(&mut self, e: usize, m: usize, words: Vec<Option<Vec<u32>>>, version: u64) {
        let copy = self.states[m].copies.entry(e).or_default();
        let buffers = std::mem::take(&mut copy.buffers);
        let sent = std::mem::take(&mut copy.sent);
        let mut kept: Vec<Option<(Buf, Vec<u32>)>> = match buffers.len() == sent.len() {
            true => buffers.into_iter().map(|b| b.0).zip(sent).map(Some).collect(),
            false => vec![],
        };
        kept.resize_with(words.len(), || None);
        let (buffers, sent) = words.into_iter().zip(kept).map(|(w, k)| {
            let (buf, w) = match w {
                Some(w) => self.send(e, k, w),
                None => k.expect("words unchanged since they were sent"),
            };
            ((buf, w.len()), w)
        }).unzip();
        let copy = self.states[m].copies.get_mut(&e).expect("made above");
        copy.buffers = buffers;
        copy.sent = sent;
        copy.version = Some(version);
    }

    /// Puts `words` on engine `e` as `what` (see [`Program::send`]), over the buffer and words
    /// it last sent there; returns the buffer.
    pub(super) fn cross(&mut self, e: usize, what: HostWords, words: Vec<u32>) -> Buf {
        let kept = self.host_words.remove(&(what, e));
        if let (Some((buf, _)), HostWords::Value(slot)) = (&kept, what) {
            // The last run's value no longer holds it: nothing reads that value.
            self.last[slot].held.retain(|h| !Arc::ptr_eq(&h.1, buf));
        }
        let (buf, words) = self.send(e, kept, words);
        self.host_words.insert((what, e), (buf.clone(), words));
        buf
    }

    /// The one way words go from the host to engine `e`: a buffer holding `words`, with the
    /// words it holds kept for the next send. Into `kept` (a buffer and the words last sent
    /// into it) when it is as long and nothing else holds it, only the runs of words differing
    /// from those sent are written, where its back end writes in place (nothing when they are
    /// equal), unless the options say otherwise ([`crate::Options::write_changed`]); else a
    /// buffer is uploaded whole.
    fn send(&mut self, e: usize, kept: Option<(Buf, Vec<u32>)>, words: Vec<u32>) -> (Buf, Vec<u32>) {
        let backend = self.engines[e].backend.clone();
        if let Some((buf, sent)) = kept
            && self.options.write_changed
            && sent.len() == words.len()
            && Arc::strong_count(&buf) == 1
        {
            let runs = differing(&sent, &words);
            // A back end that cannot write in place writes nothing at the first.
            if runs.iter().all(|&(a, b)| backend.write(&buf, a, &words[a..b])) {
                self.uploaded += runs.iter().map(|(a, b)| 4 * (b - a)).sum::<usize>();
                return (buf, words);
            }
        }
        (self.upload(e, &words), words)
    }

    /// A buffer on engine `e` holding `words`, counted as written from the host.
    pub(super) fn upload(&mut self, e: usize, words: &[u32]) -> Buf {
        self.uploaded += 4 * words.len();
        self.engines[e].backend.upload(words)
    }

    /// Each of `words` uploaded to engine `e`, with its length: a state's bindings as a copy
    /// holds them.
    pub(super) fn upload_all(&mut self, e: usize, words: &[Vec<u32>]) -> Vec<(Buf, usize)> {
        words.iter().map(|w| (self.upload(e, w), w.len())).collect()
    }
}

/// Words closer than this between two that differ are written with them: one write of a few
/// more words costs less than two.
const GAP: usize = 16;

/// The runs `[a, b)` of words in which `new` differs from `old` (of its length), runs fewer
/// than [`GAP`] words apart joined.
fn differing(old: &[u32], new: &[u32]) -> Vec<(usize, usize)> {
    let mut runs: Vec<(usize, usize)> = vec![];
    for i in (0..new.len()).filter(|&i| old[i] != new[i]) {
        match runs.last_mut() {
            Some(r) if i - r.1 < GAP => r.1 = i + 1,
            _ => runs.push((i, i + 1)),
        }
    }
    runs
}
