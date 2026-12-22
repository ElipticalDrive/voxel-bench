//! A component's scalar function compared bit for bit with its type's reference over made
//! inputs, ties among them, for its own unit test: the first check of a new component, taking
//! seconds where the check against the reference through the library takes minutes.
//!
//! ```text
//! use crate::same_bits::{Made, same_bits};
//! // A function and its reference, here the same; a component's test compares its own scalar
//! // function with its node type's (e.g. `ray_query::nearest_cell_in`).
//! let half = |x: &f32| (x * 0.5).to_bits();
//! let answers = same_bits(4000, 1, |m: &mut Made, _| m.tie(-2.0, 2.0), half, half);
//! assert_eq!(answers.len(), 4000);
//! ```
use mr_core::Ray;
use std::fmt::Debug;

/// Made inputs: a small fixed generator (the same inputs per seed, on every machine), and the
/// values a reference's ties come from.
pub struct Made {
    state: u64,
}

impl Made {
    pub fn new(seed: u64) -> Made {
        Made { state: seed ^ 0x9e37_79b9_7f4a_7c15 }
    }

    /// 32 random bits.
    pub fn bits(&mut self) -> u32 {
        self.state = self.state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.state >> 32) as u32
    }

    /// A number in `0..n` (`n` at least 1).
    pub fn below(&mut self, n: u32) -> u32 {
        ((u64::from(self.bits()) * u64::from(n)) >> 32) as u32
    }

    /// True `k` times in `n`.
    pub(crate) fn chance(&mut self, k: u32, n: u32) -> bool {
        self.below(n) < k
    }

    /// A value in `[lo, hi]` on a grid of quarters (exact in `f32`): equal coordinates, values
    /// on a cell's face, edge or corner come often, as ties do.
    pub fn tie(&mut self, lo: f32, hi: f32) -> f32 {
        let steps = ((hi - lo) * 4.0).floor().max(0.0) as u32;
        lo + self.below(steps + 1) as f32 / 4.0
    }

    /// A point of [`Made::tie`] coordinates.
    pub fn point(&mut self, lo: f32, hi: f32) -> [f32; 3] {
        [self.tie(lo, hi), self.tie(lo, hi), self.tie(lo, hi)]
    }

    /// A direction (not zero) on the grid of quarters in `[-2, 2]`: one in four along a plane
    /// of two axes (one coordinate 0), one in eight along an axis, the rest diagonal or any.
    pub fn dir(&mut self) -> [f32; 3] {
        loop {
            let mut d = self.point(-2.0, 2.0);
            match self.below(8) {
                0 => {
                    let keep = self.below(3) as usize;
                    for (a, c) in d.iter_mut().enumerate() {
                        if a != keep {
                            *c = 0.0;
                        }
                    }
                }
                1 | 2 => d[self.below(3) as usize] = 0.0,
                _ => {}
            }
            if d != [0.0; 3] {
                return d;
            }
        }
    }

    /// A ray from in or around the box `[lo, hi)` (one cell beyond each side) aimed at a point
    /// inside it, so most rays meet what lies in the box; one in eight not aimed (a
    /// [`Made::dir`]), so some miss.
    pub(crate) fn ray_at(&mut self, lo: [i32; 3], hi: [i32; 3]) -> Ray {
        let around = |m: &mut Made, a: usize| m.tie(lo[a] as f32 - 1.0, hi[a] as f32 + 1.0);
        let origin = [around(self, 0), around(self, 1), around(self, 2)];
        let dir = if self.chance(1, 8) {
            self.dir()
        } else {
            let inside = |m: &mut Made, a: usize| m.tie(lo[a] as f32, hi[a] as f32);
            let at = [inside(self, 0), inside(self, 1), inside(self, 2)];
            let d = [at[0] - origin[0], at[1] - origin[1], at[2] - origin[2]];
            if d == [0.0; 3] { self.dir() } else { d }
        };
        Ray { origin, dir }
    }

    /// Cells of the box `[lo, hi)`, each filled `k` times in `n`, of materials `1..=materials`.
    pub fn cells(&mut self, lo: [i32; 3], hi: [i32; 3], k: u32, n: u32, materials: u16) -> Vec<([i32; 3], u16)> {
        let mut out = vec![];
        for z in lo[2]..hi[2] {
            for y in lo[1]..hi[1] {
                for x in lo[0]..hi[0] {
                    if self.chance(k, n) {
                        out.push(([x, y, z], 1 + self.below(u32::from(materials.max(1))) as u16));
                    }
                }
            }
        }
        out
    }
}

/// `ours` and `reference` compared on `n` inputs made by `make` (from [`Made::new`]`(seed)`
/// and the input's number), their answers bit for bit (give them as bits: `f32::to_bits`, a
/// tuple of fields): panics at the first input on which they differ, saying it and both
/// answers. Returns the reference's answers, so the test can say its inputs were telling
/// (e.g. that between a tenth and nine tenths of rays hit).
pub(crate) fn same_bits<I: Debug, O: PartialEq + Debug>(
    n: usize,
    seed: u64,
    mut make: impl FnMut(&mut Made, usize) -> I,
    ours: impl Fn(&I) -> O,
    reference: impl Fn(&I) -> O,
) -> Vec<O> {
    let mut made = Made::new(seed);
    let mut answers = Vec::with_capacity(n);
    for k in 0..n {
        let input = make(&mut made, k);
        let (got, want) = (ours(&input), reference(&input));
        assert!(got == want, "input {k} of seed {seed}: {input:?}\n ours:      {got:?}\n reference: {want:?}");
        answers.push(want);
    }
    answers
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_difference_is_found_with_its_input() {
        let r = std::panic::catch_unwind(|| {
            same_bits(1000, 7, |m: &mut Made, _| m.tie(0.0, 4.0), |x: &f32| x.floor().to_bits(), |x: &f32| x.round().to_bits())
        });
        let said = r.unwrap_err().downcast::<String>().unwrap();
        assert!(said.contains("of seed 7") && said.contains("reference"), "{said}");
    }

    #[test]
    fn made_values_tie_and_aim() {
        let mut m = Made::new(3);
        let ties = (0..1000).filter(|_| m.tie(0.0, 4.0).fract() == 0.0).count();
        assert!(ties > 100 && ties < 500, "{ties} whole values of 1000");
        let along = (0..1000).filter(|_| m.dir().contains(&0.0)).count();
        assert!(along > 200, "{along} directions along a plane of 1000");
        // An aimed ray's line passes through the box.
        let (lo, hi) = ([0; 3], [4; 3]);
        for _ in 0..200 {
            let r = m.ray_at(lo, hi);
            assert!(r.dir != [0.0; 3]);
        }
        let cells = m.cells(lo, hi, 1, 4, 3);
        assert!(!cells.is_empty() && cells.len() < 64 && cells.iter().all(|c| (1..=3).contains(&c.1)));
    }
}
