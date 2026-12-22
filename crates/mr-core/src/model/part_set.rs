//! The parts an element holds as a type ([`Set`]): code generic over it gives and reads each
//! part where held and computes nothing of a part not held, every choice a constant of the type,
//! so no part is a branch while running; [`pick_parts`] makes the one type of given bits.
//!
//! The features a node is made with are a set alike, each feature a member with no words whose
//! value is what it brings (the element of the input existing only with it, or nothing): code
//! generic over it does each feature's work where held ([`Set::get`]) and nothing where not;
//! [`pick_with`] makes the one type of the features a node is made with.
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

/// Which parts of a shape (a list of parts, the first outermost, at bit 0) are held, and their
/// values: [`Has`] a part held, [`Not`] one not held, [`Nil`] the end. Every type of one shape
/// lists the same parts in the same order.
pub trait Set: Copy + Default + Debug + PartialEq + Send + Sync + 'static {
    /// How many parts its shape lists.
    const COUNT: u32;
    /// Bit `i` set where part `i` is held.
    const BITS: u32;
    /// The words of the parts held.
    const WORDS: usize;
    /// Every part held at its value [`ElementPart::NONE`].
    const NONE: Self;
    /// `f`'s value as part `X` where held; nothing computed where not.
    fn with<X: ElementPart>(self, f: impl FnOnce() -> X::Value) -> Self;
    /// Part `X`'s value, where held.
    fn get<X: ElementPart>(&self) -> Option<X::Value>;
    /// `to` with each part both hold set to this one's value.
    fn keep_in<S: Set>(&self, to: S) -> S;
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
    /// `make` made with the set of this shape holding the parts set in `held`.
    fn pick_from<M: PickParts>(held: u32, make: M) -> M::Out;
}

/// The end of a shape.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Nil;

/// Part `X` held, at value `.0`; the parts after it `.1`.
pub struct Has<X: ElementPart, R>(pub X::Value, pub R);

/// Part `X` not held; the parts after it `.1`.
pub struct Not<X, R>(pub PhantomData<X>, pub R);

/// What is made of a set of parts ([`pick_parts`]): code generic over it.
pub trait PickParts {
    /// What it makes.
    type Out;
    /// It, made with the set `S`.
    fn make<S: Set>(self) -> Self::Out;
}

/// `make` made with the set of shape `Shape` holding the parts set in `held`: one instance of
/// its code per set, chosen once here.
pub fn pick_parts<Shape: Set, M: PickParts>(held: u32, make: M) -> M::Out {
    assert!(held >> Shape::COUNT == 0, "parts held beyond the {} its shape lists", Shape::COUNT);
    Shape::pick_from(held, make)
}

/// The bits of the members of shape `Shape` a node is made with, as features by their names
/// ([`Knobs::with`]).
pub(crate) fn with_bits<Shape: Set>(k: &Knobs) -> u32 {
    let mut members = vec![];
    Shape::parts(&mut members);
    members.iter().enumerate().filter(|(_, m)| k.with(m.name)).fold(0, |m, (b, _)| m | 1 << b)
}

/// `make` made with the set of shape `Shape` holding the features (its members, by their names)
/// the node is made with: one instance of its code per set of features, chosen once here.
pub fn pick_with<Shape: Set, M: PickParts>(k: &Knobs, make: M) -> M::Out {
    pick_parts::<Shape, M>(with_bits::<Shape>(k), make)
}

/// Whether the set `S` holds the member `X` (a constant of the types).
#[inline]
pub fn holds<S: Set, X: ElementPart>() -> bool {
    S::NONE.get::<X>().is_some()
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

impl Set for Nil {
    const COUNT: u32 = 0;
    const BITS: u32 = 0;
    const WORDS: usize = 0;
    const NONE: Nil = Nil;
    #[inline]
    fn with<X: ElementPart>(self, _: impl FnOnce() -> X::Value) -> Nil {
        Nil
    }
    #[inline]
    fn get<X: ElementPart>(&self) -> Option<X::Value> {
        None
    }
    #[inline]
    fn keep_in<S: Set>(&self, to: S) -> S {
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
    fn pick_from<M: PickParts>(_: u32, make: M) -> M::Out {
        make.make::<Nil>()
    }
}

/// `M`, made with part `X` held before the parts it is given.
struct WithHas<X, M>(M, PhantomData<X>);

impl<X: ElementPart, M: PickParts> PickParts for WithHas<X, M> {
    type Out = M::Out;
    fn make<S: Set>(self) -> M::Out {
        self.0.make::<Has<X, S>>()
    }
}

/// `M`, made with part `X` not held before the parts it is given.
struct WithNot<X, M>(M, PhantomData<X>);

impl<X: ElementPart, M: PickParts> PickParts for WithNot<X, M> {
    type Out = M::Out;
    fn make<S: Set>(self) -> M::Out {
        self.0.make::<Not<X, S>>()
    }
}

/// The part `X` at bit 0 of `held`, then the parts after it, `R`'s.
fn pick_part<X: ElementPart, R: Set, M: PickParts>(held: u32, make: M) -> M::Out {
    if held & 1 == 1 {
        R::pick_from(held >> 1, WithHas::<X, M>(make, PhantomData))
    } else {
        R::pick_from(held >> 1, WithNot::<X, M>(make, PhantomData))
    }
}

impl<X: ElementPart, R: Set> Set for Has<X, R> {
    const COUNT: u32 = R::COUNT + 1;
    const BITS: u32 = R::BITS << 1 | 1;
    const WORDS: usize = X::FIELDS.len() + R::WORDS;
    const NONE: Self = Has(X::NONE, R::NONE);
    #[inline]
    fn with<Y: ElementPart>(self, f: impl FnOnce() -> Y::Value) -> Self {
        if const { same::<X, Y>() } { Has(cast(f()), self.1) } else { Has(self.0, self.1.with::<Y>(f)) }
    }
    #[inline]
    fn get<Y: ElementPart>(&self) -> Option<Y::Value> {
        if const { same::<X, Y>() } { Some(cast(self.0)) } else { self.1.get::<Y>() }
    }
    #[inline]
    fn keep_in<S: Set>(&self, to: S) -> S {
        let v = self.0;
        self.1.keep_in(to.with::<X>(|| v))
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
    fn pick_from<M: PickParts>(held: u32, make: M) -> M::Out {
        pick_part::<X, R, M>(held, make)
    }
}

impl<X: ElementPart, R: Set> Set for Not<X, R> {
    const COUNT: u32 = R::COUNT + 1;
    const BITS: u32 = R::BITS << 1;
    const WORDS: usize = R::WORDS;
    const NONE: Self = Not(PhantomData, R::NONE);
    #[inline]
    fn with<Y: ElementPart>(self, f: impl FnOnce() -> Y::Value) -> Self {
        Not(PhantomData, self.1.with::<Y>(f))
    }
    #[inline]
    fn get<Y: ElementPart>(&self) -> Option<Y::Value> {
        self.1.get::<Y>()
    }
    #[inline]
    fn keep_in<S: Set>(&self, to: S) -> S {
        self.1.keep_in(to)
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
    fn pick_from<M: PickParts>(held: u32, make: M) -> M::Out {
        pick_part::<X, R, M>(held, make)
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
    use std::any::TypeId;

    struct A;
    struct B;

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

    /// Its bits, words and type.
    struct Seen;

    impl PickParts for Seen {
        type Out = (u32, usize, TypeId);
        fn make<S: Set>(self) -> Self::Out {
            (S::BITS, S::WORDS, TypeId::of::<S>())
        }
    }

    /// Every set of a shape is a type of its own, its bits the parts held.
    #[test]
    fn each_set_is_a_type_of_its_own() {
        let seen: Vec<_> = (0..4).map(|b| pick_parts::<Shape, _>(b, Seen)).collect();
        assert_eq!(seen.iter().map(|s| (s.0, s.1)).collect::<Vec<_>>(), [(0, 0), (1, 1), (2, 2), (3, 3)]);
        let mut types: Vec<TypeId> = seen.iter().map(|s| s.2).collect();
        types.dedup();
        assert_eq!(types.len(), 4);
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
}
