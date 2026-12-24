//! A reader's choices of code by what its inputs offer ([`Use::Chooses`]): built code is made
//! per combination asked for, every choice a constant in it (a type of them); native code once,
//! reading them at run time ([`AtRun`]).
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

/// No choice.
#[derive(Clone, Copy)]
pub struct No;

/// Choice on, the choices after it `C`.
#[derive(Clone, Copy)]
pub struct On<C>(pub C);

/// Choice off, the choices after it `C`.
#[derive(Clone, Copy)]
pub struct Off<C>(pub C);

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

    /// What `c` answers, asked past the last of three too.
    fn asked(c: impl Choices) -> [bool; 4] {
        [0, 1, 2, 3].map(|i| c.on(i))
    }

    /// Choices known at run time and the type of the same choices answer alike: each choice
    /// what was given, off past the last.
    #[test]
    fn choices_at_run_time_answer_as_their_type() {
        let typed = [
            asked(Off(Off(Off(No)))),
            asked(On(Off(Off(No)))),
            asked(Off(On(Off(No)))),
            asked(On(On(Off(No)))),
            asked(Off(Off(On(No)))),
            asked(On(Off(On(No)))),
            asked(Off(On(On(No)))),
            asked(On(On(On(No)))),
        ];
        for (bits, typed) in typed.into_iter().enumerate() {
            let on = [0, 1, 2].map(|i| bits >> i & 1 == 1);
            assert_eq!(typed[..3], on);
            assert_eq!(asked(on.into_iter().collect::<AtRun>()), typed);
        }
    }
}
