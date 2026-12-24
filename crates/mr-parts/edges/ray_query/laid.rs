//! A field of hits holding a set of parts known at run time: one allocation of words laid out
//! exactly as the built code's `[Hit<S>]` of that set (`Hit` and the sets `#[repr(C)]`, the
//! layout computed from the set, [`layout`]). Native code reads and writes the parts held
//! through their offsets ([`HitField::get`], [`HitField::set`]); built code views the same
//! memory as its own type ([`view`], [`view_mut`]), through [`viewed`], the one function that
//! does so: nothing is copied between the two.
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use mr_core::{Across, Io, Members, Set, Split};

use super::{Full, Held, Hit};

/// An element computed in place as the one holding fewer parts ([`super::to`]).
pub use super::to;

/// The words of a hit before its parts: `t`, the cell, the material (its word's other half the
/// hit's `pad`, zero).
const HEAD: usize = 5;

/// Where a hit holding the parts set in `bits` lies in memory: its size and alignment, and the
/// offset of each declared part (by bit; `None` where not held), in bytes from the hit's start.
#[derive(Debug, PartialEq, Eq)]
pub struct Layout {
    pub bits: u32,
    pub size: usize,
    pub align: usize,
    pub at: Vec<Option<usize>>,
}

/// The layout of the hit holding the parts set in `bits`, computed from the set by the rules
/// of `#[repr(C)]` (the head, then the set: [`mr_core::Set::laid_held`]), made once per set.
pub fn layout(bits: u32) -> &'static Layout {
    static MADE: OnceLock<Mutex<HashMap<u32, &'static Layout>>> = OnceLock::new();
    let mut made = MADE.get_or_init(Mutex::default).lock().unwrap_or_else(|e| e.into_inner());
    made.entry(bits).or_insert_with(|| {
        let parts = Full::laid_held(bits);
        let from = (HEAD * 4).next_multiple_of(parts.align);
        let align = parts.align.max(4);
        let size = (from + parts.size).next_multiple_of(align);
        let at = parts.at.iter().map(|a| a.map(|a| a + from)).collect();
        Box::leak(Box::new(Layout { bits, size, align, at }))
    })
}

/// The layout of `Hit<S>` as the compiler lays it out (`size_of!`, `align_of!`, `offset_of!`):
/// its size, its alignment and the offset of each part it holds.
pub fn real<S: Set>() -> Layout {
    let mut at = vec![];
    S::placed(std::mem::offset_of!(Hit<S>, parts), &mut at);
    Layout { bits: S::BITS, size: size_of::<Hit<S>>(), align: align_of::<Hit<S>>(), at }
}

/// A field of hits, row by row, all holding the parts of one set ([`layout`]).
#[derive(Clone, Debug, PartialEq)]
pub struct HitField {
    layout: &'static Layout,
    words: Vec<u32>,
}

/// What an edge of a field of hits carries.
pub type Value = Arc<HitField>;

impl HitField {
    /// `len` misses holding the parts set in `bits` (every word zero: what a device's cleared
    /// grid reads as).
    pub fn new(bits: u32, len: usize) -> HitField {
        let layout = layout(bits);
        HitField { layout, words: vec![0; len * layout.size / 4] }
    }
    /// What a function over a grid of `extent` writes over `rows`, `f` giving the hit at each
    /// index of those rows, holding the parts of `held` (those it holds but `held` does not
    /// dropped).
    pub fn from_fn<S: Members>(
        held: Held,
        extent: [u32; 2],
        rows: [u32; 2],
        mut f: impl FnMut([u32; 2]) -> Hit<S>,
    ) -> HitField {
        let mut out = HitField::new(held.bits(), extent[0] as usize * (rows[1] - rows[0]) as usize);
        let mut i = 0;
        for y in rows[0]..rows[1] {
            for x in 0..extent[0] {
                out.set(i, &f([x, y]));
                i += 1;
            }
        }
        out
    }
    /// The field of `hits` in order, holding the parts set in `bits`.
    pub fn of<S: Members>(bits: u32, hits: &[Hit<S>]) -> HitField {
        let mut out = HitField::new(bits, hits.len());
        hits.iter().enumerate().for_each(|(i, h)| out.set(i, h));
        out
    }
    /// Its number of hits.
    pub fn len(&self) -> usize {
        self.words.len() * 4 / self.layout.size
    }
    /// Whether it holds no hit.
    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
    }
    /// The parts its hits hold, each at its value of none.
    pub fn held(&self) -> Held {
        Held::new(self.layout.bits)
    }
    /// The words of hit `i`.
    fn hit_words(&self, i: usize) -> &[u32] {
        let n = self.layout.size / 4;
        &self.words[i * n..(i + 1) * n]
    }
    /// Hit `i`, read through the offsets of its parts; a miss past its end.
    pub fn get(&self, i: usize) -> Hit<Held> {
        if i >= self.len() {
            return Hit::miss(self.held());
        }
        let w = self.hit_words(i);
        let [m0, m1, ..] = w[4].to_ne_bytes();
        let cell = [w[1] as i32, w[2] as i32, w[3] as i32];
        let h = Hit::of(self.held(), f32::from_bits(w[0]), cell, u16::from_ne_bytes([m0, m1]));
        Hit { parts: Full::read_held(self.layout.bits, &w[HEAD..], h.parts), ..h }
    }
    /// Hit `i` set to `h`, the parts it holds of those held written through their offsets.
    pub fn set<S: Members>(&mut self, i: usize, h: &Hit<S>) {
        let n = self.layout.size / 4;
        let bits = self.layout.bits;
        let w = &mut self.words[i * n..(i + 1) * n];
        let [m0, m1] = h.material.to_ne_bytes();
        w[0] = h.t.to_bits();
        w[1..4].copy_from_slice(&h.cell.map(|c| c as u32));
        w[4] = u32::from_ne_bytes([m0, m1, 0, 0]);
        let mut parts = Vec::with_capacity(n - HEAD);
        Full::write_held(bits, &h.parts, &mut parts);
        w[HEAD..].copy_from_slice(&parts);
    }
    /// Its hits in order.
    pub fn iter(&self) -> impl Iterator<Item = Hit<Held>> + '_ {
        (0..self.len()).map(|i| self.get(i))
    }
    /// It holding only the parts set in `bits` (of those it holds), every hit copied.
    pub fn narrowed(&self, bits: u32) -> HitField {
        let mut out = HitField::new(bits, self.len());
        (0..self.len()).for_each(|i| out.set(i, &self.get(i)));
        out
    }
    /// Its stored form: per hit `t`, the cell, the parts held in order, the material.
    pub fn stored(&self) -> Vec<u32> {
        let mut out = Vec::with_capacity(self.words.len());
        for i in 0..self.len() {
            let w = self.hit_words(i);
            out.extend_from_slice(&w[..4]);
            out.extend_from_slice(&w[HEAD..]);
            let [m0, m1, ..] = w[4].to_ne_bytes();
            out.push(u16::from_ne_bytes([m0, m1]).into());
        }
        out
    }
    /// The field of hits holding the parts set in `bits` of the stored form `words`.
    pub fn from_stored(bits: u32, words: &[u32]) -> HitField {
        let layout = layout(bits);
        let n = layout.size / 4;
        let mut out = Vec::with_capacity(words.len());
        for w in words.chunks_exact(n) {
            out.extend_from_slice(&w[..4]);
            let [m0, m1] = (w[n - 1] as u16).to_ne_bytes();
            out.push(u32::from_ne_bytes([m0, m1, 0, 0]));
            out.extend_from_slice(&w[4..n - 1]);
        }
        HitField { layout, words: out }
    }
}

/// The run of a function giving a hit per index of its grid: output 0 the field, its hits
/// holding the parts set in `bits`, of `f` at each index of the rows the node is given, called
/// with the index, the grid's size and what its hits hold.
pub fn run<S: Members>(io: &mut Io, bits: u32, mut f: impl FnMut([u32; 2], [u32; 2], Held) -> Hit<S>) {
    let (screen, held) = (io.extent, Held::new(bits));
    let out = HitField::from_fn(held, screen, io.rows, |px| f(px, screen, held));
    io.put::<Value>(0, Arc::new(out));
}

/// Hits as code reading a whole field of them reads them, by index, holding `S`: built code's
/// view (`[Hit<S>]`) and a node's own field ([`HitField`], the set known at run time) alike.
pub trait Indexed<S> {
    /// Its number of hits.
    fn count(&self) -> usize;
    /// Hit `i`; a miss past its end.
    fn hit(&self, i: usize) -> Hit<S>;
    /// A miss holding what its hits hold.
    fn miss(&self) -> Hit<S>;
    /// Its hits in order.
    fn each(&self) -> impl Iterator<Item = Hit<S>> + '_ {
        (0..self.count()).map(|i| self.hit(i))
    }
}

impl<S: Set> Indexed<S> for [Hit<S>] {
    #[inline]
    fn count(&self) -> usize {
        self.len()
    }
    #[inline]
    fn hit(&self, i: usize) -> Hit<S> {
        self.get(i).copied().unwrap_or(Hit::MISS)
    }
    #[inline]
    fn miss(&self) -> Hit<S> {
        Hit::MISS
    }
}

impl Indexed<Held> for HitField {
    #[inline]
    fn count(&self) -> usize {
        self.len()
    }
    #[inline]
    fn hit(&self, i: usize) -> Hit<Held> {
        self.get(i)
    }
    #[inline]
    fn miss(&self) -> Hit<Held> {
        Hit::miss(self.held())
    }
}

/// Words of a field, to be viewed shared or to be written.
enum Words<'a> {
    Shared(&'a [u32]),
    Own(&'a mut [u32]),
}

/// A field viewed as hits, shared or to be written.
enum Viewed<'a, T> {
    Shared(&'a [T]),
    Own(&'a mut [T]),
}

/// The one view of a field's memory as built code's type `[Hit<S>]`: refused unless the field
/// holds the parts of `S` and its layout is `Hit<S>`'s exactly (its size, its alignment, every
/// offset) with no padding (each part its words, every byte of it written), so every hit
/// natively written reads as `S`'s and every one built code writes as the field's.
fn viewed<'a, S: Set>(layout: &Layout, words: Words<'a>) -> Viewed<'a, Hit<S>> {
    let real = real::<S>();
    let bits = S::BITS;
    assert!(layout.bits == bits, "a field of hits holding {:#b} viewed as holding {bits:#b}", layout.bits);
    assert!(*layout == real, "a field of hits laid out as {layout:?}, its type as {real:?}");
    let dense = real.size == 4 * (HEAD + S::WORDS) && real.align <= align_of::<u32>();
    assert!(dense, "a hit holding {bits:#b} not laid as words");
    let n = real.size / 4;
    match words {
        Words::Shared(w) => {
            assert!(w.len() % n == 0);
            // SAFETY: the words hold `w.len() / n` hits of `Hit<S>`'s layout exactly, checked
            // above: of its size, no stricter alignment than a word's, every byte a written word
            // (no padding); `Hit<S>` is valid for every bit pattern its words give (numbers).
            Viewed::Shared(unsafe { std::slice::from_raw_parts(w.as_ptr().cast(), w.len() / n) })
        }
        Words::Own(w) => {
            assert!(w.len() % n == 0);
            let len = w.len() / n;
            // SAFETY: as above; the words borrowed mutably, so the hits are too.
            Viewed::Own(unsafe { std::slice::from_raw_parts_mut(w.as_mut_ptr().cast(), len) })
        }
    }
}

/// A field of `hits`, holding what their type holds (fixtures: known answers, tests).
pub fn of<S: Set>(hits: &[Hit<S>]) -> Value {
    Arc::new(HitField::of(S::BITS, hits))
}

/// The field `v` as built code reads it: its hits as `Hit<S>` ([`viewed`]).
pub fn view<S: Set>(v: &Value) -> &[Hit<S>] {
    match viewed::<S>(v.layout, Words::Shared(&v.words)) {
        Viewed::Shared(h) => h,
        Viewed::Own(_) => unreachable!("viewed shared"),
    }
}

/// The field `f` as built code writes it ([`viewed`]).
pub fn view_mut<S: Set>(f: &mut HitField) -> &mut [Hit<S>] {
    match viewed::<S>(f.layout, Words::Own(&mut f.words)) {
        Viewed::Own(h) => h,
        Viewed::Shared(_) => unreachable!("viewed to be written"),
    }
}

/// The hit at index `i` of a field as built code views it.
#[inline]
pub fn at<S>(v: &[Hit<S>], i: usize) -> &Hit<S> {
    &v[i]
}

/// Its number of hits.
#[inline]
pub fn len<S>(v: &[Hit<S>]) -> usize {
    v.len()
}

/// What a function over a grid of `extent` writes over `rows`, its hit at each index given by
/// `f`, written straight into the field's memory.
#[inline]
pub fn collect<S: Set>(
    extent: [u32; 2],
    rows: [u32; 2],
    mut f: impl FnMut([u32; 2]) -> Hit<S>,
) -> Value {
    let mut out = HitField::new(S::BITS, extent[0] as usize * (rows[1] - rows[0]) as usize);
    let hits = view_mut::<S>(&mut out);
    let mut i = 0;
    for y in rows[0]..rows[1] {
        for x in 0..extent[0] {
            hits[i] = f([x, y]);
            i += 1;
        }
    }
    Arc::new(out)
}

/// A scatter's field over a grid of `extent`: at each index the hit `f` says landed there, else
/// a miss of zero words.
#[inline]
pub fn scattered<S: Set>(extent: [u32; 2], mut f: impl FnMut(u32) -> Option<Hit<S>>) -> Value {
    let mut out = HitField::new(S::BITS, (extent[0] * extent[1]) as usize);
    for (k, h) in view_mut::<S>(&mut out).iter_mut().enumerate() {
        if let Some(landed) = f(k as u32) {
            *h = landed;
        }
    }
    Arc::new(out)
}

/// The field `v` for built code whose reader takes fewer parts than it holds: those set in
/// `taken` ([`HitField::narrowed`]).
pub fn narrow(v: &mr_core::Value, taken: u32) -> mr_core::Value {
    let f = v.downcast_ref::<Value>().expect("a field of hits");
    Box::new(Arc::new(f.narrowed(taken)) as Value)
}

/// How a field of hits divides: into runs of whole rows, as every field does.
impl Split for HitField {
    type Value = Value;
    type Piece = Value;
    const REACH: Across = Across::Anywhere;
    fn count(v: &Value) -> usize {
        v.len()
    }
    fn piece(v: &Value, [first, end]: [u32; 2]) -> Value {
        let n = v.layout.size / 4;
        let words = v.words[first as usize * n..end as usize * n].to_vec();
        Arc::new(HitField { layout: v.layout, words })
    }
    fn join(pieces: Vec<Value>, _: Option<Value>) -> Value {
        let layout = pieces.first().map_or(layout(0), |p| p.layout);
        let mut words = Vec::with_capacity(pieces.iter().map(|p| p.words.len()).sum());
        for piece in pieces {
            assert!(piece.layout == layout, "pieces of one field hold one set");
            match Arc::try_unwrap(piece) {
                Ok(own) => words.extend(own.words),
                Err(held) => words.extend_from_slice(&held.words),
            }
        }
        Arc::new(HitField { layout, words })
    }
}

#[cfg(test)]
mod tests {
    use std::marker::PhantomData;

    use mr_core::{Element, ElementPart, Has, Nil, Not, Set};

    use super::{Arc, HitField, Hit, layout, real, view};
    use crate::edges::ray_query::Full;

    /// What is done with each set tried.
    trait Visit {
        fn visit<S: Set>(&mut self);
    }

    /// A shape of sets: its set holding none, and each set holding one part alone, visited.
    trait Tried: Set {
        type None: Set;
        fn alone<V: Visit>(v: &mut V);
    }

    impl Tried for Nil {
        type None = Nil;
        fn alone<V: Visit>(_: &mut V) {}
    }

    impl<X: ElementPart, R: Tried> Tried for Has<X, R> {
        type None = Not<X, R::None>;
        fn alone<V: Visit>(v: &mut V) {
            v.visit::<Has<X, R::None>>();
            R::alone(&mut Behind::<X, V>(v, PhantomData));
        }
    }

    /// A visit of the sets of the rest of a shape, its first part not held.
    struct Behind<'a, X, V>(&'a mut V, PhantomData<X>);

    impl<X: ElementPart, V: Visit> Visit for Behind<'_, X, V> {
        fn visit<S: Set>(&mut self) {
            self.0.visit::<Not<X, S>>();
        }
    }

    /// Per set: its layout computed from its bits is its type's as the compiler lays it out,
    /// and a hit holding a distinct word in each of its words is kept through a field (written
    /// natively, read natively, viewed as the type, stored and read back from its words).
    struct Laid(Vec<u32>);

    impl Visit for Laid {
        fn visit<S: Set>(&mut self) {
            assert_eq!(*layout(S::BITS), real::<S>(), "holding {:#b}", S::BITS);
            let words: Vec<u32> = (0..Hit::<S>::WORDS as u32).map(|k| 1 + k).collect();
            let hit = Hit::<S>::read(&words);
            let field = HitField::of(S::BITS, &[hit, Hit::MISS]);
            assert_eq!(field.get(0).kept_in(S::NONE), hit, "holding {:#b}", S::BITS);
            assert_eq!(field.stored()[..words.len()], words[..], "holding {:#b}", S::BITS);
            assert_eq!(HitField::from_stored(S::BITS, &field.stored()), field);
            let field = Arc::new(field);
            assert_eq!(view::<S>(&field), [hit, Hit::MISS], "holding {:#b}", S::BITS);
            self.0.push(S::BITS);
        }
    }

    /// The layout computed from a set's bits is its type's, and a field of hits keeps every
    /// part held, for the sets holding none, every and each part alone: 2 + n sets, n the
    /// parts declared.
    #[test]
    fn a_field_of_hits_is_laid_out_as_the_type_of_its_set() {
        let mut laid = Laid(vec![]);
        laid.visit::<<Full as Tried>::None>();
        laid.visit::<Full>();
        Full::alone(&mut laid);
        let n = Full::COUNT;
        let alone: Vec<u32> = (0..n).map(|k| 1 << k).collect();
        assert_eq!(laid.0, [&[0, (1 << n) - 1][..], &alone].concat());
    }
}
