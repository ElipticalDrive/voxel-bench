//! The parts an element holds as a type ([`Set`]): code generic over it gives and reads each
//! part where held and computes nothing of a part not held, every choice a constant of the type,
//! so no part is a branch while running.
//!
//! The features a node is made with are a set alike, each feature a member with no words whose
//! value is what it brings (the element of the input existing only with it, or nothing): code
//! generic over its members ([`Members`]) does each feature's work where held
//! ([`Members::get`]) and nothing where not. Built code is made with the set as a type, every
//! choice a constant; a node object is made once, with the set known at run time ([`Chosen`],
//! [`made_with`]): one instance of its code however many features its shape lists.
use std::any::Any;
use std::fmt::Debug;
use std::marker::PhantomData;

use super::{Difference, Knobs, Number, TypePart};

/// A part of an element given on demand ([`TypePart`]), as a type: its value and its words.
pub trait ElementPart: Send + Sync + 'static {
    /// Its name (unique among the parts of a type) and what it is.
    const PART: TypePart;
    /// Its value.
    type Value: Copy + Default + Debug + PartialEq + Send + Sync + 'static;
    /// Its value where nothing gave it.
    const NONE: Self::Value;
    /// Its value in a node made with `k` holding it, a feature's that a knob needing recompilation
    /// says more of ([`Knobs::recompiled`]); by default [`ElementPart::NONE`]. In built code: [`Valued`].
    fn made(_: &Knobs) -> Self::Value {
        Self::NONE
    }
    /// Its numbers, each one word, in the order written; by default none (a feature).
    const FIELDS: &'static [(&'static str, Number)] = &[];
    /// Writes its words (as many as its fields); by default none.
    fn write(_: &Self::Value, _: &mut Vec<u32>) {}
    /// Its value from its words; by default [`ElementPart::NONE`].
    fn read(_: &[u32]) -> Self::Value {
        Self::NONE
    }
    /// How two values differ in its own measure; by default a difference of its name where
    /// they are not equal.
    fn differ(a: &Self::Value, b: &Self::Value) -> Option<Difference> {
        (a != b).then_some(Difference { kind: Self::PART.name, steps: None })
    }
}

/// The members a value holds and their values, as code generic over them reads them: a set as a
/// type ([`Set`], each choice a constant of it) or known at run time ([`Chosen`]).
pub trait Members: Copy + Debug + PartialEq + Send + Sync + 'static {
    /// `f`'s value as member `X` where held; nothing computed where not.
    fn with<X: ElementPart>(self, f: impl FnOnce() -> X::Value) -> Self;
    /// Member `X`'s value, where held.
    fn get<X: ElementPart>(&self) -> Option<X::Value>;
    /// Whether it holds member `X` (of a [`Set`], a constant).
    #[inline]
    fn holds<X: ElementPart>(&self) -> bool {
        self.get::<X>().is_some()
    }
    /// The bits of the members it holds (bit `i` member `i` of its shape).
    fn bits(&self) -> u32;
    /// `to` with each member both hold set to this one's value.
    fn keep_in<T: Members>(&self, to: T) -> T;
}

/// Which parts of a shape (a list of parts, the first outermost, at bit 0) are held, and their
/// values: [`Has`] a part held, [`Not`] one not held, [`Nil`] the end. Every type of one shape
/// lists the same parts in the same order.
pub trait Set: Members + Default {
    /// How many parts its shape lists.
    const COUNT: u32;
    /// Bit `i` set where part `i` is held.
    const BITS: u32;
    /// The words of the parts held.
    const WORDS: usize;
    /// Every part held at its value [`ElementPart::NONE`].
    const NONE: Self;
    /// Each part set in `bits` (bit 0 its first) at its value in a node made with `k`
    /// ([`ElementPart::made`]), the others at none: a knob is asked by the parts held alone.
    fn made(bits: u32, k: &Knobs) -> Self;
    /// The bit of part `X` in its shape, if it lists it.
    fn position<X: ElementPart>() -> Option<u32>;
    /// `to` with each part held here whose bit is set in `bits` (bit 0 this one's first) set to
    /// this one's value.
    fn keep_held<T: Members>(&self, bits: u32, to: T) -> T;
    /// Writes the words of the parts held, in order.
    fn write(&self, out: &mut Vec<u32>);
    /// The parts held from their words.
    fn read(words: &[u32]) -> Self;
    /// How the parts held differ from `other`'s, in order.
    fn differ(&self, other: &Self, out: &mut Vec<Difference>);
    /// The parts of its shape, in order.
    fn parts(out: &mut Vec<TypePart>);
    /// The fields of the parts held, in order.
    fn fields(out: &mut Vec<(&'static str, Number)>);
    /// The fields of the parts of this shape set in `bits`, in order: [`Set::fields`] of the
    /// set holding them, for code knowing the set only at run time.
    fn fields_held(bits: u32, out: &mut Vec<(&'static str, Number)>);
    /// Where the parts of the set of this shape holding those set in `bits` (bit 0 its first)
    /// lie in a value of it, by the rules of `#[repr(C)]` (every set type is): computed from the
    /// bits, for code knowing the set only at run time.
    fn laid_held(bits: u32) -> Laid;
    /// The offset of each part, where held, in a value this set lies in at offset `at`: where
    /// the compiler laid them (`offset_of!`), to check [`Set::laid_held`] against.
    fn placed(at: usize, out: &mut Vec<Option<usize>>);
    /// `to` with the parts of this shape set in `bits` read from `words`, their fields in order
    /// (as [`Set::write`] writes those of a set holding them).
    fn read_held<T: Members>(bits: u32, words: &[u32], to: T) -> T;
    /// The words of the parts of this shape set in `bits`, `from`'s values of them, in order.
    fn write_held<T: Members>(bits: u32, from: &T, out: &mut Vec<u32>);
    /// How the parts of this shape set in `bits` differ between `a` and `b`, in order.
    fn differ_held<T: Members>(bits: u32, a: &T, b: &T, out: &mut Vec<Difference>);
}

/// Where the parts of a set lie in a value of it: its size and alignment and the offset of each
/// part of its shape (by bit; `None` where not held), in bytes ([`Set::laid_held`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Laid {
    /// Its size in bytes.
    pub size: usize,
    /// Its alignment in bytes.
    pub align: usize,
    /// The offset of each part from its start, by bit; `None` where not held.
    pub at: Vec<Option<usize>>,
}

impl Laid {
    /// It after part `X` held at its start (`#[repr(C)]`: the rest at the next offset of its
    /// alignment).
    fn after<X: ElementPart>(self) -> Laid {
        let from = size_of::<X::Value>().next_multiple_of(self.align);
        let align = align_of::<X::Value>().max(self.align);
        let at = [Some(0)].into_iter().chain(self.at.into_iter().map(|a| a.map(|a| a + from))).collect();
        Laid { size: (from + self.size).next_multiple_of(align), align, at }
    }
    /// It after a part not held (no room: the rest at its start).
    fn without(self) -> Laid {
        Laid { at: [None].into_iter().chain(self.at).collect(), ..self }
    }
}

/// The end of a shape.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(C)]
pub struct Nil;

/// Part `X` held, at value `.0`; the parts after it `.1`.
#[repr(C)]
pub struct Has<X: ElementPart, R>(pub X::Value, pub R);

/// Part `X`, a whole number, at value `V` where nothing gave it: how built code, which names its set
/// as a type, holds a feature's number a knob says ([`ElementPart::made`]), a constant of the code.
pub struct Valued<X, const V: i64>(PhantomData<fn() -> X>);

impl<X: ElementPart<Value = i64>, const V: i64> ElementPart for Valued<X, V> {
    const PART: TypePart = X::PART;
    type Value = i64;
    const NONE: i64 = V;
}

/// Part `X` not held; the parts after it `.1`.
#[repr(C)]
pub struct Not<X, R>(pub PhantomData<X>, pub R);

/// The bits of the members of shape `Shape` a node is made with, as features by their names
/// ([`Knobs::with`]).
pub(crate) fn with_bits<Shape: Set>(k: &Knobs) -> u32 {
    let mut members = vec![];
    Shape::parts(&mut members);
    members.iter().enumerate().filter(|(_, m)| k.with(m.name)).fold(0, |m, (b, _)| m | 1 << b)
}

/// The members of shape `Shape` held, known at run time: `bits` (bit `i` member `i`) and the
/// values of those held. Code generic over [`Members`] made with it is one instance for every
/// set of the shape, each member's work done where held, nothing where not.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Chosen<Shape> {
    bits: u32,
    values: Shape,
}

impl<Shape: Set> Chosen<Shape> {
    /// The members set in `bits` held, each at its value of none.
    pub fn new(bits: u32) -> Chosen<Shape> {
        assert!(bits >> Shape::COUNT == 0, "members held beyond the {} its shape lists", Shape::COUNT);
        Chosen { bits, values: Shape::NONE }
    }
    #[inline]
    fn held<X: ElementPart>(&self) -> bool {
        Shape::position::<X>().is_some_and(|b| self.bits >> b & 1 == 1)
    }
}

impl<Shape: Set> Members for Chosen<Shape> {
    #[inline]
    fn with<X: ElementPart>(self, f: impl FnOnce() -> X::Value) -> Self {
        if self.held::<X>() { Chosen { values: self.values.with::<X>(f), ..self } } else { self }
    }
    #[inline]
    fn get<X: ElementPart>(&self) -> Option<X::Value> {
        if self.held::<X>() { self.values.get::<X>() } else { None }
    }
    #[inline]
    fn bits(&self) -> u32 {
        self.bits
    }
    #[inline]
    fn keep_in<T: Members>(&self, to: T) -> T {
        self.values.keep_held(self.bits, to)
    }
}

/// The members of shape `Shape` the node is made with, as features by their names
/// ([`Knobs::with`]), each at its value there ([`ElementPart::made`]), known at run time: its node
/// object is one instance of its code for every set of features.
pub fn made_with<Shape: Set>(k: &Knobs) -> Chosen<Shape> {
    let bits = with_bits::<Shape>(k);
    Chosen { bits, values: Shape::made(bits, k) }
}

/// Whether parts `X` and `Y` are one part (their names: a constant).
const fn same<X: ElementPart, Y: ElementPart>() -> bool {
    named(X::PART.name, Y::PART.name)
}

/// Whether two names are one (a constant).
pub const fn named(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

/// `v` as the value of a part found the same as its own ([`same`]).
fn cast<A: Any + Copy, B: Any + Copy>(v: A) -> B {
    *(&v as &dyn Any).downcast_ref::<B>().expect("one part, one value type")
}

impl Members for Nil {
    #[inline]
    fn with<X: ElementPart>(self, _: impl FnOnce() -> X::Value) -> Nil {
        Nil
    }
    #[inline]
    fn get<X: ElementPart>(&self) -> Option<X::Value> {
        None
    }
    #[inline]
    fn bits(&self) -> u32 {
        0
    }
    #[inline]
    fn keep_in<T: Members>(&self, to: T) -> T {
        to
    }
}

impl Set for Nil {
    const COUNT: u32 = 0;
    const BITS: u32 = 0;
    const WORDS: usize = 0;
    const NONE: Nil = Nil;
    fn made(_: u32, _: &Knobs) -> Nil {
        Nil
    }
    #[inline]
    fn position<X: ElementPart>() -> Option<u32> {
        None
    }
    #[inline]
    fn keep_held<T: Members>(&self, _: u32, to: T) -> T {
        to
    }
    #[inline]
    fn write(&self, _: &mut Vec<u32>) {}
    #[inline]
    fn read(_: &[u32]) -> Nil {
        Nil
    }
    fn differ(&self, _: &Nil, _: &mut Vec<Difference>) {}
    fn parts(_: &mut Vec<TypePart>) {}
    fn fields(_: &mut Vec<(&'static str, Number)>) {}
    fn fields_held(_: u32, _: &mut Vec<(&'static str, Number)>) {}
    fn laid_held(_: u32) -> Laid {
        Laid { size: 0, align: 1, at: vec![] }
    }
    fn placed(_: usize, _: &mut Vec<Option<usize>>) {}
    fn read_held<T: Members>(_: u32, _: &[u32], to: T) -> T {
        to
    }
    fn write_held<T: Members>(_: u32, _: &T, _: &mut Vec<u32>) {}
    fn differ_held<T: Members>(_: u32, _: &T, _: &T, _: &mut Vec<Difference>) {}
}

impl<X: ElementPart, R: Set> Members for Has<X, R> {
    #[inline]
    fn with<Y: ElementPart>(self, f: impl FnOnce() -> Y::Value) -> Self {
        if const { same::<X, Y>() } { Has(cast(f()), self.1) } else { Has(self.0, self.1.with::<Y>(f)) }
    }
    #[inline]
    fn get<Y: ElementPart>(&self) -> Option<Y::Value> {
        if const { same::<X, Y>() } { Some(cast(self.0)) } else { self.1.get::<Y>() }
    }
    #[inline]
    fn bits(&self) -> u32 {
        <Self as Set>::BITS
    }
    #[inline]
    fn keep_in<T: Members>(&self, to: T) -> T {
        self.keep_held(u32::MAX, to)
    }
}

impl<X: ElementPart, R: Set> Set for Has<X, R> {
    const COUNT: u32 = R::COUNT + 1;
    const BITS: u32 = R::BITS << 1 | 1;
    const WORDS: usize = X::FIELDS.len() + R::WORDS;
    const NONE: Self = Has(X::NONE, R::NONE);
    fn made(bits: u32, k: &Knobs) -> Self {
        Has(if bits & 1 == 1 { X::made(k) } else { X::NONE }, R::made(bits >> 1, k))
    }
    #[inline]
    fn position<Y: ElementPart>() -> Option<u32> {
        if same::<X, Y>() { Some(0) } else { R::position::<Y>().map(|b| b + 1) }
    }
    #[inline]
    fn keep_held<T: Members>(&self, bits: u32, to: T) -> T {
        let v = self.0;
        let to = if bits & 1 == 1 { to.with::<X>(|| v) } else { to };
        self.1.keep_held(bits >> 1, to)
    }
    #[inline]
    fn write(&self, out: &mut Vec<u32>) {
        X::write(&self.0, out);
        self.1.write(out);
    }
    #[inline]
    fn read(w: &[u32]) -> Self {
        let n = X::FIELDS.len();
        Has(X::read(&w[..n]), R::read(&w[n..]))
    }
    fn differ(&self, other: &Self, out: &mut Vec<Difference>) {
        out.extend(X::differ(&self.0, &other.0));
        self.1.differ(&other.1, out);
    }
    fn parts(out: &mut Vec<TypePart>) {
        out.push(X::PART);
        R::parts(out);
    }
    fn fields(out: &mut Vec<(&'static str, Number)>) {
        out.extend_from_slice(X::FIELDS);
        R::fields(out);
    }
    fn fields_held(bits: u32, out: &mut Vec<(&'static str, Number)>) {
        if bits & 1 == 1 {
            out.extend_from_slice(X::FIELDS);
        }
        R::fields_held(bits >> 1, out);
    }
    fn laid_held(bits: u32) -> Laid {
        let rest = R::laid_held(bits >> 1);
        if bits & 1 == 1 { rest.after::<X>() } else { rest.without() }
    }
    fn placed(at: usize, out: &mut Vec<Option<usize>>) {
        out.push(Some(at + std::mem::offset_of!(Self, 0)));
        R::placed(at + std::mem::offset_of!(Self, 1), out);
    }
    fn read_held<T: Members>(bits: u32, words: &[u32], to: T) -> T {
        if bits & 1 == 0 {
            return R::read_held(bits >> 1, words, to);
        }
        let n = X::FIELDS.len();
        R::read_held(bits >> 1, &words[n..], to.with::<X>(|| X::read(&words[..n])))
    }
    fn write_held<T: Members>(bits: u32, from: &T, out: &mut Vec<u32>) {
        if bits & 1 == 1 {
            X::write(&from.get::<X>().unwrap_or(X::NONE), out);
        }
        R::write_held(bits >> 1, from, out);
    }
    fn differ_held<T: Members>(bits: u32, a: &T, b: &T, out: &mut Vec<Difference>) {
        if bits & 1 == 1 {
            let (a_, b_) = (a.get::<X>().unwrap_or(X::NONE), b.get::<X>().unwrap_or(X::NONE));
            out.extend(X::differ(&a_, &b_));
        }
        R::differ_held(bits >> 1, a, b, out);
    }
}

impl<X: ElementPart, R: Set> Members for Not<X, R> {
    #[inline]
    fn with<Y: ElementPart>(self, f: impl FnOnce() -> Y::Value) -> Self {
        Not(PhantomData, self.1.with::<Y>(f))
    }
    #[inline]
    fn get<Y: ElementPart>(&self) -> Option<Y::Value> {
        self.1.get::<Y>()
    }
    #[inline]
    fn bits(&self) -> u32 {
        <Self as Set>::BITS
    }
    #[inline]
    fn keep_in<T: Members>(&self, to: T) -> T {
        self.keep_held(u32::MAX, to)
    }
}

impl<X: ElementPart, R: Set> Set for Not<X, R> {
    const COUNT: u32 = R::COUNT + 1;
    const BITS: u32 = R::BITS << 1;
    const WORDS: usize = R::WORDS;
    const NONE: Self = Not(PhantomData, R::NONE);
    fn made(bits: u32, k: &Knobs) -> Self {
        Not(PhantomData, R::made(bits >> 1, k))
    }
    #[inline]
    fn position<Y: ElementPart>() -> Option<u32> {
        if same::<X, Y>() { Some(0) } else { R::position::<Y>().map(|b| b + 1) }
    }
    #[inline]
    fn keep_held<T: Members>(&self, bits: u32, to: T) -> T {
        self.1.keep_held(bits >> 1, to)
    }
    #[inline]
    fn write(&self, out: &mut Vec<u32>) {
        self.1.write(out);
    }
    #[inline]
    fn read(w: &[u32]) -> Self {
        Not(PhantomData, R::read(w))
    }
    fn differ(&self, other: &Self, out: &mut Vec<Difference>) {
        self.1.differ(&other.1, out);
    }
    fn parts(out: &mut Vec<TypePart>) {
        out.push(X::PART);
        R::parts(out);
    }
    fn fields(out: &mut Vec<(&'static str, Number)>) {
        R::fields(out);
    }
    fn fields_held(bits: u32, out: &mut Vec<(&'static str, Number)>) {
        R::fields_held(bits >> 1, out);
    }
    fn laid_held(bits: u32) -> Laid {
        R::laid_held(bits >> 1).without()
    }
    fn placed(at: usize, out: &mut Vec<Option<usize>>) {
        out.push(None);
        R::placed(at + std::mem::offset_of!(Self, 1), out);
    }
    fn read_held<T: Members>(bits: u32, words: &[u32], to: T) -> T {
        R::read_held(bits >> 1, words, to)
    }
    fn write_held<T: Members>(bits: u32, from: &T, out: &mut Vec<u32>) {
        R::write_held(bits >> 1, from, out);
    }
    fn differ_held<T: Members>(bits: u32, a: &T, b: &T, out: &mut Vec<Difference>) {
        R::differ_held(bits >> 1, a, b, out);
    }
}

// The traits a set needs, written out: derived ones would ask them of the part's marker type.
impl<X: ElementPart, R: Copy> Clone for Has<X, R> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<X: ElementPart, R: Copy> Copy for Has<X, R> {}
impl<X: ElementPart, R: Default> Default for Has<X, R> {
    fn default() -> Self {
        Has(X::Value::default(), R::default())
    }
}
impl<X: ElementPart, R: PartialEq> PartialEq for Has<X, R> {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0 && self.1 == other.1
    }
}
impl<X: ElementPart, R: Debug> Debug for Has<X, R> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {:?}, {:?}", X::PART.name, self.0, self.1)
    }
}
impl<X, R: Copy> Clone for Not<X, R> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<X, R: Copy> Copy for Not<X, R> {}
impl<X, R: Default> Default for Not<X, R> {
    fn default() -> Self {
        Not(PhantomData, R::default())
    }
}
impl<X, R: PartialEq> PartialEq for Not<X, R> {
    fn eq(&self, other: &Self) -> bool {
        self.1 == other.1
    }
}
impl<X, R: Debug> Debug for Not<X, R> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.1.fmt(f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct A;
    struct B;

    /// A feature whose value the knob `most` says.
    struct Most;

    impl ElementPart for Most {
        const PART: TypePart = TypePart { name: "most", doc: "", needs: &[] };
        type Value = i64;
        const NONE: i64 = 1;
        fn made(k: &Knobs) -> i64 {
            k.recompiled("most").expect("it reaches the node") as i64
        }
    }

    /// A node made with a feature holds the value a knob gives it, built code the same as a
    /// constant of its set; a node made without it asks no knob, so a change leaves it as it is.
    #[test]
    fn a_feature_s_value_is_its_knob_s_where_held() {
        type Shape = Has<B, Has<Most, Nil>>;
        let without = |f| Knobs { without: vec![f], recompiling: vec![("most", 4.0)], ..Knobs::default() };
        let (on, off) = (without("b"), without("most"));
        assert_eq!(made_with::<Shape>(&on).get::<Most>(), Some(4));
        assert_eq!(made_with::<Shape>(&off).get::<Most>(), None);
        assert_eq!((on.asked_recompiling(), off.asked_recompiling()), (vec![("most", 4.0)], vec![]));
        assert_eq!(<Not<B, Has<Valued<Most, 4>, Nil>> as Set>::NONE.get::<Most>(), Some(4));
        assert_eq!(Chosen::<Shape>::new(0b10).get::<Most>(), Some(1));
    }

    impl ElementPart for A {
        const PART: TypePart = TypePart { name: "a", doc: "", needs: &[] };
        type Value = u32;
        const NONE: u32 = 0;
        const FIELDS: &'static [(&'static str, Number)] = &[("a", Number::U32)];
        fn write(v: &u32, out: &mut Vec<u32>) {
            out.push(*v);
        }
        fn read(w: &[u32]) -> u32 {
            w[0]
        }
    }

    impl ElementPart for B {
        const PART: TypePart = TypePart { name: "b", doc: "", needs: &[] };
        type Value = [f32; 2];
        const NONE: [f32; 2] = [0.0; 2];
        const FIELDS: &'static [(&'static str, Number)] = &[("bx", Number::F32), ("by", Number::F32)];
        fn write(v: &[f32; 2], out: &mut Vec<u32>) {
            out.extend(v.map(f32::to_bits));
        }
        fn read(w: &[u32]) -> [f32; 2] {
            [f32::from_bits(w[0]), f32::from_bits(w[1])]
        }
    }

    type Shape = Has<A, Has<B, Nil>>;

    /// A set's bits are the parts it holds, its words theirs.
    #[test]
    fn a_set_knows_its_bits_and_words() {
        fn seen<S: Set>() -> (u32, usize) {
            (S::BITS, S::WORDS)
        }
        let sets = [seen::<Not<A, Not<B, Nil>>>(), seen::<Has<A, Not<B, Nil>>>(), seen::<Not<A, Has<B, Nil>>>(), seen::<Shape>()];
        assert_eq!(sets, [(0, 0), (1, 1), (2, 2), (3, 3)]);
    }

    /// A part is computed only where held; a set kept in another keeps what both hold.
    #[test]
    fn a_part_not_held_is_not_computed() {
        let none = Not::<A, Has<B, Nil>>::NONE.with::<A>(|| panic!("computed")).with::<B>(|| [1.0, 2.0]);
        assert_eq!((none.get::<A>(), none.get::<B>()), (None, Some([1.0, 2.0])));
        let both: Shape = none.keep_in(Shape::NONE.with::<A>(|| 7));
        assert_eq!((both.get::<A>(), both.get::<B>()), (Some(7), Some([1.0, 2.0])));
        let mut words = vec![];
        both.write(&mut words);
        assert_eq!(Shape::read(&words), both);
        assert_eq!(words.len(), Shape::WORDS);
    }

    /// A set known at run time is one type for every set of its shape: it holds the members its
    /// bits say, at the values given, and computes nothing of a member not held.
    #[test]
    fn a_set_chosen_at_run_time_holds_what_its_bits_say() {
        for bits in 0..4 {
            let chosen = Chosen::<Shape>::new(bits).with::<A>(|| 7).with::<B>(|| [1.0, 2.0]);
            assert_eq!(chosen.bits(), bits);
            assert_eq!((chosen.get::<A>(), chosen.get::<B>()), ((bits & 1 == 1).then_some(7), (bits & 2 == 2).then_some([1.0, 2.0])));
            assert_eq!((chosen.holds::<A>(), chosen.holds::<B>()), (bits & 1 == 1, bits & 2 == 2));
        }
        let none = Chosen::<Shape>::new(2).with::<A>(|| panic!("computed"));
        assert_eq!(none.get::<A>(), None);
        assert_eq!((Shape::position::<A>(), Shape::position::<B>(), Nil::position::<A>()), (Some(0), Some(1), None));
    }
}
