//! A sorted array with gaps, kept by the changes, for storages kept by the changes: entries in
//! order of a key, each gap a copy of the next slot (or past the last entry, [`Slot::END`]), so
//! a search finds an entry at the last slot of its run. A new entry takes the gap it lands on or
//! moves the entries up to the nearest gap within [`REACH`] slots; a removed one turns its run
//! into copies of the next; all is spread afresh (every other slot a gap) where no gap is that
//! near or a run grows longer.

/// An entry of the array: its key, and the slot no entry is (the gaps past the last).
pub(crate) trait Slot: Copy + PartialEq {
    /// The gap past every entry: a key above every entry's.
    const END: Self;
    fn key(&self) -> u64;
}

/// The slots a change may move entries over before all is spread afresh.
pub(crate) const REACH: usize = 64;

/// The array: its slots, the entries held, slots written (for the tests) and times spread
/// afresh.
#[derive(Clone)]
pub(crate) struct Gapped<E> {
    slots: Vec<E>,
    entries: usize,
    touched: u64,
    made: u64,
}

impl<E> Default for Gapped<E> {
    fn default() -> Self {
        Gapped { slots: vec![], entries: 0, touched: 0, made: 0 }
    }
}

impl<E: Slot> Gapped<E> {
    /// Every slot, entries and gaps, in order.
    pub(crate) fn slots(&self) -> &[E] {
        &self.slots
    }
    /// The entries held.
    #[cfg(test)]
    pub fn count(&self) -> usize {
        self.entries
    }
    /// Slots written so far.
    #[cfg(test)]
    pub(crate) fn touched(&self) -> u64 {
        self.touched
    }
    /// Times spread afresh so far.
    #[cfg(test)]
    pub fn made(&self) -> u64 {
        self.made
    }

    /// The entries, without the gaps.
    pub fn entries(&self) -> Vec<E> {
        (0..self.slots.len()).filter(|&i| !self.gap(i)).map(|i| self.slots[i]).collect()
    }

    /// The first slot whose key is not below `k`.
    pub fn find(&self, k: u64) -> usize {
        self.slots.partition_point(|e| e.key() < k)
    }

    /// The entry of key `k`.
    pub fn get(&self, k: u64) -> Option<E> {
        self.slots.get(self.find(k)).copied().filter(|e| *e != E::END && e.key() == k)
    }

    /// The last entry whose key is at or below `k`.
    pub(crate) fn last_at(&self, k: u64) -> Option<E> {
        let i = self.slots.partition_point(|e| e.key() <= k);
        i.checked_sub(1).map(|i| self.slots[i])
    }

    /// Whether slot `i` is a gap.
    fn gap(&self, i: usize) -> bool {
        let s = &self.slots;
        s[i] == E::END || (i + 1 < s.len() && s[i + 1].key() == s[i].key())
    }

    /// The slots spread afresh from `entries` (in order of key, each key once): every other one
    /// a gap.
    pub fn remake(&mut self, entries: Vec<E>) {
        self.made += 1;
        self.entries = entries.len();
        self.slots = entries.iter().flat_map(|&e| [e, e]).collect();
        self.slots.push(E::END);
    }

    /// Key `k` holding `to` from now on (none: no entry), spread afresh where no gap is near
    /// enough.
    pub fn put(&mut self, k: u64, to: Option<E>) {
        if self.set(k, to) {
            return;
        }
        let mut held = self.entries();
        let i = held.partition_point(|e| e.key() < k);
        let present = held.get(i).is_some_and(|e| e.key() == k);
        match (to, present) {
            (None, true) => drop(held.remove(i)),
            (None, false) => {}
            (Some(e), true) => held[i] = e,
            (Some(e), false) => held.insert(i, e),
        }
        self.remake(held);
    }

    /// The slots given key `k` holding `to`; false (nothing done) where no gap is near enough.
    fn set(&mut self, k: u64, to: Option<E>) -> bool {
        let p = self.find(k);
        let mut q = p;
        while q < self.slots.len() && self.slots[q] != E::END && self.slots[q].key() == k {
            q += 1;
        }
        if q > p {
            // Held: its run p..q (gaps, then the entry).
            if q - p > REACH {
                return false;
            }
            let fill = to.unwrap_or_else(|| self.slots.get(q).copied().unwrap_or(E::END));
            self.slots[p..q].fill(fill);
            self.entries -= to.is_none() as usize;
            self.touched += (q - p) as u64;
            return true;
        }
        let Some(e) = to else { return true };
        if p < self.slots.len() && self.gap(p) {
            self.slots[p] = e;
        } else {
            let right = (p..self.slots.len().min(p + REACH)).find(|&k| self.gap(k));
            let left = (p.saturating_sub(REACH)..p).rev().find(|&k| self.gap(k));
            match (left, right) {
                (Some(j), r) if r.is_none_or(|k| p - j < k - p) => {
                    self.slots.copy_within(j + 1..p, j);
                    self.slots[p - 1] = e;
                    self.touched += (p - j) as u64;
                }
                (_, Some(r)) => {
                    self.slots.copy_within(p..r, p + 1);
                    self.slots[p] = e;
                    self.touched += (r - p + 1) as u64;
                }
                _ => return false,
            }
        }
        self.entries += 1;
        self.touched += 1;
        true
    }
}
