//! The parts of a type its providers give on demand, and the families of element types
//! holding them.
use super::*;

/// A part of a type that providers give on demand ([`Parts`]): something they must do extra
/// work to give.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TypePart {
    /// The part's name, which nodes' `parts` and `reads` use.
    pub name: &'static str,
    /// What the part is and what it costs a provider to give.
    pub doc: &'static str,
    /// The parts of the same value it is computed from, by name: asking it asks them too, on
    /// every edge that holds it ([`Parts::closed`]).
    pub needs: &'static [&'static str],
}

/// The parts a type states its providers give on demand, and the type holding each set of
/// them. An edge's value holds the parts its readers read, traced back through the nodes that
/// carry them ([`crate::parts`]); nothing else holds or computes them. Each set of parts held is
/// a type of its own: its Rust type, its stored form and its declarations per API, so an edge
/// whose readers read none holds the narrow element and no code of a part is built.
#[derive(Clone)]
pub struct Parts {
    /// The parts the type states, in the order of their bits.
    pub parts: &'static [TypePart],
    /// The port of the type holding the parts whose bits are set in `held` (bit k:
    /// `parts[k]`); 0: none, the type as declared. Its name and the facts of the node's port
    /// are taken from the port it replaces.
    pub variant: Variant,
    /// The parts (by name) its input nodes state by their knobs (`input NAME : TYPE PART=1`),
    /// features requested where the value enters the graph, not given on demand: an edge holds
    /// those its input node states, carried forward through the nodes that pass the value on;
    /// a reader reading one only reads it where it is held ([`crate::parts`]).
    pub stated: &'static [&'static str],
    /// Each part is a member: a value of its own, its stored form the variant holding that part
    /// alone ([`crate::members`]). A node reading a part is given only that member, and a member
    /// no node reads is neither fed, stored nor bound.
    pub members: bool,
    /// The knobs an input node of the type holds besides its value, each acting on the member
    /// its path names ([`crate::InputKnob::member`]); a type of members states them here, having
    /// no stored form. Empty: none.
    pub input_knobs: &'static [crate::InputKnob],
}

/// Gives a type's port holding the parts whose bits are set ([`Parts::variant`]).
pub type Variant = std::sync::Arc<dyn Fn(u32) -> Port + Send + Sync>;

/// `f` held as a [`Variant`].
pub fn variant(f: impl Fn(u32) -> Port + Send + Sync + 'static) -> Variant {
    std::sync::Arc::new(f)
}

impl std::fmt::Debug for Parts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Parts").field("parts", &self.parts).finish_non_exhaustive()
    }
}

impl Parts {
    /// The bits of the parts named in `names` (other names ignored); a name `PART.SUB` (a
    /// part of a member, [`Parts::members`]) names its part `PART`.
    pub fn bits<'a>(&self, names: impl IntoIterator<Item = &'a str>) -> u32 {
        let head = |n: &'a str| n.split_once('.').map_or(n, |(h, _)| h);
        names.into_iter().filter_map(|n| self.parts.iter().position(|p| p.name == head(n))).fold(0, |m, k| m | 1 << k)
    }
    /// `bits` with the bits of the parts each part set needs ([`TypePart::needs`]), and those
    /// they need, to the end: what asking the parts of `bits` asks.
    pub fn closed(&self, mut bits: u32) -> u32 {
        loop {
            let needed = self.names(bits).into_iter().filter_map(|n| self.parts.iter().find(|p| p.name == n)).fold(bits, |m, p| m | self.bits(p.needs.iter().copied()));
            if needed == bits {
                return bits;
            }
            bits = needed;
        }
    }
    /// The bits of the parts its input nodes state ([`Parts::stated`](field@Parts::stated)).
    pub fn stated_bits(&self) -> u32 {
        self.bits(self.stated.iter().copied())
    }
    /// The names of the parts whose bits are set in `held`.
    pub fn names(&self, held: u32) -> Vec<&'static str> {
        self.parts.iter().enumerate().filter(|(k, _)| held >> k & 1 == 1).map(|(_, p)| p.name).collect()
    }
}

/// A family of element types stating parts given on demand ([`Parts`]): per set of parts held,
/// the element holding them, put into any container of elements ([`Container`]). So a generic
/// container type (a field of elements) states the parts of the elements it holds without
/// naming them, and they without naming it.
pub trait Family: 'static {
    /// The parts, in the order of their bits.
    const PARTS: &'static [TypePart];
    /// The set of all its parts: the shape the sets of parts held are picked by ([`pick_parts`]).
    type Shape: Set;
    /// The element holding the parts of set `S`.
    type Of<S: Set>: Element;
    /// The port of container `C` of the element holding the parts whose bits are set in `held`.
    fn port<C: Container>(held: u32) -> Port;
    /// Element `e` holding the parts of `A` as one holding those of `B` (the parts both hold
    /// kept).
    fn to<A: Set, B: Set>(e: &Self::Of<A>) -> Self::Of<B>;
}

/// A container type generic over its element ([`Family`]).
pub trait Container {
    /// Its port (unnamed) holding elements `T`.
    fn port<T: Element>() -> Port;
    /// The value `v`, if it is a container of elements `A`, as one of the elements `to` makes of
    /// them, in the same places.
    fn map<A: Element, B: Element>(v: &Value, to: fn(&A) -> B) -> Option<Value>;
}

/// An element of a family ([`Family`]) holding the parts of its set: its own type is the
/// family's element of that set, so code naming neither family nor set converts it ([`family_to`]).
pub trait InFamily: Element {
    /// Its family.
    type Family: Family;
    /// The set of parts it holds.
    type Set: Set;
    /// It as its family's element of its set (itself).
    fn of(&self) -> &<Self::Family as Family>::Of<Self::Set>;
    /// Its family's element of its set as it (itself).
    fn from(e: <Self::Family as Family>::Of<Self::Set>) -> Self;
}

/// Element `e` as the element of the same family holding the parts of `B`'s set, the parts both
/// hold kept ([`Family::to`]): the scalar `to` of any container of a family, both types inferred
/// where its value is pinned.
pub fn family_to<A: InFamily, B: InFamily<Family = A::Family>>(e: &A) -> B {
    B::from(<A::Family as Family>::to::<A::Set, B::Set>(e.of()))
}

/// The value `v` of container `C` of elements of family `F` (holding any set of its parts) as
/// one of the elements holding the parts whose bits are set in `taken`: the scalar `narrow` of
/// any container of a family, for built code whose reader takes fewer parts than the value holds.
pub fn narrow_family<F: Family, C: Container>(v: &Value, taken: u32) -> Value {
    struct Taken<'a, F, C>(&'a Value, std::marker::PhantomData<(F, C)>);
    struct Held<'a, F, C, O>(&'a Value, std::marker::PhantomData<(F, C, O)>);
    impl<F: Family, C: Container> PickParts for Taken<'_, F, C> {
        type Out = Value;
        fn make<O: Set>(self) -> Value {
            let held = (0..1u32 << F::PARTS.len()).find_map(|w| {
                pick_parts::<F::Shape, _>(w, Held::<F, C, O>(self.0, std::marker::PhantomData))
            });
            held.expect("a container of the family's elements")
        }
    }
    impl<F: Family, C: Container, O: Set> PickParts for Held<'_, F, C, O> {
        type Out = Option<Value>;
        fn make<W: Set>(self) -> Option<Value> {
            C::map::<F::Of<W>, F::Of<O>>(self.0, F::to::<W, O>)
        }
    }
    pick_parts::<F::Shape, _>(taken, Taken::<F, C>(v, std::marker::PhantomData))
}
