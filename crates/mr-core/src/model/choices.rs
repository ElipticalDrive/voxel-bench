//! A reader's choices of code by what its inputs offer ([`Use::Chooses`]) as a type, so native
//! code generic over it is built once per combination, every choice a constant in it.
use super::{Knobs, Port, Use};

/// Choices made: as a type ([`No`] for none, [`On`] and [`Off`] around the choices after the
/// first; each choice a constant of it, so none is a branch in code built for it) or known at
/// run time ([`AtRun`]).
pub trait Choices: Copy + Send + Sync + 'static {
    /// Whether choice `i` (the first, outermost, 0) is on; off past the last.
    fn on(&self, i: u32) -> bool;
}

/// Choices known at run time (bit `i` choice `i`), made from each in order: code generic over
/// [`Choices`] made with it is one instance for every combination.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AtRun(u64);

impl FromIterator<bool> for AtRun {
    fn from_iter<I: IntoIterator<Item = bool>>(on: I) -> AtRun {
        AtRun(on.into_iter().enumerate().fold(0, |bits, (i, on)| {
            assert!(i < u64::BITS as usize, "more choices than it holds");
            bits | (on as u64) << i
        }))
    }
}

impl Choices for AtRun {
    #[inline]
    fn on(&self, i: u32) -> bool {
        self.0.checked_shr(i).is_some_and(|bits| bits & 1 == 1)
    }
}

/// Choices made as a type; [`pick`] makes the one type of given choices.
pub trait Typed: Choices {
    /// How many choices it holds.
    const COUNT: u32;
    /// Bit `i` set where choice `i` (the first, outermost, at bit 0) is on.
    const BITS: u64;
    /// Its value, for code taking the choices as an argument to be told its type.
    const VALUE: Self;
    /// `make` made with the choices `on` as a type of this one's shape (its own choices
    /// unread), the first of `on` the outermost.
    fn pick_from<M: Pick>(on: &[bool], make: M) -> M::Out;
}

/// No choice.
#[derive(Clone, Copy)]
pub struct No;

/// Choice on, the choices after it `C`.
#[derive(Clone, Copy)]
pub struct On<C>(pub C);

/// Choice off, the choices after it `C`.
#[derive(Clone, Copy)]
pub struct Off<C>(pub C);

/// What is made of a type of choices ([`pick`]): code generic over it.
pub trait Pick {
    /// What it makes.
    type Out;
    /// It, made with the choices `C`.
    fn make<C: Typed>(self) -> Self::Out;
}

/// `M`, made with a choice `ON` before the choices it is given.
struct Before<M, const ON: bool>(M);

impl<M: Pick> Pick for Before<M, true> {
    type Out = M::Out;
    fn make<C: Typed>(self) -> M::Out {
        self.0.make::<On<C>>()
    }
}

impl<M: Pick> Pick for Before<M, false> {
    type Out = M::Out;
    fn make<C: Typed>(self) -> M::Out {
        self.0.make::<Off<C>>()
    }
}

impl Choices for No {
    #[inline]
    fn on(&self, _: u32) -> bool {
        false
    }
}

impl<C: Choices> Choices for On<C> {
    #[inline]
    fn on(&self, i: u32) -> bool {
        i == 0 || self.0.on(i - 1)
    }
}

impl<C: Choices> Choices for Off<C> {
    #[inline]
    fn on(&self, i: u32) -> bool {
        i != 0 && self.0.on(i - 1)
    }
}

impl Typed for No {
    const COUNT: u32 = 0;
    const BITS: u64 = 0;
    const VALUE: Self = No;
    fn pick_from<M: Pick>(on: &[bool], make: M) -> M::Out {
        assert!(on.is_empty(), "more choices than the shape holds");
        make.make::<No>()
    }
}

/// The choice before `C`, on or off, given `on` and the choices of `C`.
fn pick_before<C: Typed, M: Pick>(on: &[bool], make: M) -> M::Out {
    let (&first, rest) = on.split_first().expect("fewer choices than the shape holds");
    if first {
        C::pick_from(rest, Before::<M, true>(make))
    } else {
        C::pick_from(rest, Before::<M, false>(make))
    }
}

impl<C: Typed> Typed for On<C> {
    const COUNT: u32 = C::COUNT + 1;
    const BITS: u64 = {
        assert!(C::COUNT < u64::BITS, "more choices than a type of them holds");
        C::BITS << 1 | 1
    };
    const VALUE: Self = On(C::VALUE);
    fn pick_from<M: Pick>(on: &[bool], make: M) -> M::Out {
        pick_before::<C, M>(on, make)
    }
}

impl<C: Typed> Typed for Off<C> {
    const COUNT: u32 = C::COUNT + 1;
    const BITS: u64 = {
        assert!(C::COUNT < u64::BITS, "more choices than a type of them holds");
        C::BITS << 1
    };
    const VALUE: Self = Off(C::VALUE);
    fn pick_from<M: Pick>(on: &[bool], make: M) -> M::Out {
        pick_before::<C, M>(on, make)
    }
}

/// Whether choice `i` of `C` is on: a constant of `C` (read it in `const { }`).
pub const fn is_on<C: Typed>(i: u32) -> bool {
    C::BITS >> i & 1 == 1
}

/// `make` made with the choices `on` as a type of the shape `S` (as many choices as `on`; its
/// own choices unread), the first of `on` the outermost: one instance of `make`'s code per
/// combination, chosen once here.
pub fn pick<S: Typed, M: Pick, const N: usize>(on: [bool; N], make: M) -> M::Out {
    const { assert!(S::COUNT as usize == N, "as many choices as the shape holds") };
    S::pick_from(&on, make)
}

/// The choices of a node's code by what its inputs offer: per input in order, per optional
/// function it chooses by ([`Use::Chooses`]) in the order its port states them, whether the
/// node bound to it offers it ([`Knobs::offered`]). The order of a component's [`Choices`].
pub fn offers_chosen(inputs: &[Port], knobs: &Knobs) -> Vec<bool> {
    let chooses = |(i, p): (usize, &Port)| {
        let names = p.uses.iter().filter(|(_, u)| *u == Use::Chooses);
        names.map(move |&(name, _)| knobs.offered(i, name)).collect::<Vec<_>>()
    };
    inputs.iter().enumerate().flat_map(chooses).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::any::TypeId;

    /// Its choices' bits and its type.
    struct Seen;

    impl Pick for Seen {
        type Out = (u64, TypeId);
        fn make<C: Typed>(self) -> (u64, TypeId) {
            (C::BITS, TypeId::of::<C>())
        }
    }

    /// Every combination of three choices is its own type, its bits the choices given.
    #[test]
    fn each_combination_is_a_type_of_its_own() {
        let mut types = vec![];
        for bits in 0..8u64 {
            let on = [0, 1, 2].map(|i| bits >> i & 1 == 1);
            let (got, ty) = pick::<Off<Off<Off<No>>>, _, 3>(on, Seen);
            assert_eq!(got, bits);
            types.push(ty);
        }
        types.sort();
        types.dedup();
        assert_eq!(types.len(), 8);
        assert!(is_on::<On<Off<No>>>(0) && !is_on::<On<Off<No>>>(1));
    }
}
