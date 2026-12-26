//! Numbers held exactly, for the references of techniques that decide by comparing lumas: the
//! luma 0.299 r + 0.587 g + 0.114 b of three f32 in thousandths, 299 r + 587 g + 114 b, whose
//! products f64 holds exactly, and what is made of lumas by sums, differences and products with
//! one f64. A comparison of two such numbers is that of the real numbers: worked in rounded f64
//! the luma of full white is a step below 1, so that a tie of the real numbers (of the lumas 0,
//! 1 and 2) fell to either side. Each is an f64 expansion ([`super::mean::grow`]). Finite, and
//! far from f64's smallest and largest numbers, as sums of f32 times knobs are.
use std::cmp::Ordering;
use std::ops::{Add, Sub};

use super::mean::grow;
use crate::image::Rgb;

/// A real number: the sum of its parts, ascending in size, none 0 and none overlapping the next.
#[derive(Clone, Debug, Default)]
pub(crate) struct Exactly(Vec<f64>);

/// A thousand times the luma of colour `c`.
pub(crate) fn luma(c: Rgb) -> Exactly {
    let [r, g, b] = c.map(f64::from);
    Exactly::sum([299.0 * r, 587.0 * g, 114.0 * b])
}

impl Exactly {
    /// The sum of `terms`.
    fn sum(terms: impl IntoIterator<Item = f64>) -> Exactly {
        let mut parts = vec![];
        terms.into_iter().for_each(|t| grow(&mut parts, t));
        Exactly(parts)
    }

    /// It times `by`: each part's product and what rounding took of it.
    pub fn times(&self, by: f64) -> Exactly {
        Exactly::sum(self.0.iter().flat_map(|&p| [p.mul_add(by, -(p * by)), p * by]))
    }

    /// Its size.
    pub fn abs(&self) -> Exactly {
        if self.is_negative() { self.times(-1.0) } else { self.clone() }
    }

    /// Whether it is below 0: its largest part has its sign.
    pub fn is_negative(&self) -> bool {
        self.0.last().is_some_and(|p| *p < 0.0)
    }
}

impl From<f64> for Exactly {
    fn from(x: f64) -> Exactly {
        Exactly::sum([x])
    }
}

impl Add for &Exactly {
    type Output = Exactly;
    fn add(self, other: &Exactly) -> Exactly {
        Exactly::sum(self.0.iter().chain(&other.0).copied())
    }
}

impl Sub for &Exactly {
    type Output = Exactly;
    fn sub(self, other: &Exactly) -> Exactly {
        Exactly::sum(self.0.iter().copied().chain(other.0.iter().map(|p| -p)))
    }
}

impl PartialEq for Exactly {
    fn eq(&self, other: &Exactly) -> bool {
        self.cmp(other).is_eq()
    }
}

impl Eq for Exactly {}

impl PartialOrd for Exactly {
    fn partial_cmp(&self, other: &Exactly) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Exactly {
    fn cmp(&self, other: &Exactly) -> Ordering {
        let less = (self - other).0.last().copied().unwrap_or(0.0);
        less.total_cmp(&0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::{Exactly, luma};
    use crate::image::Rgb;

    /// White's luma is 1000 thousandths, black's nothing; the lumas of greys are as far apart as
    /// the greys, also where they are a last bit apart.
    #[test]
    fn lumas_of_greys_are_the_greys() {
        let grey = |v: f32| luma(Rgb([v; 3]));
        assert_eq!(grey(1.0), Exactly::from(1000.0));
        assert_eq!(grey(0.0), Exactly::default());
        for v in [0.1f32, 0.7, 1.0, 3.3] {
            assert_eq!(grey(v), Exactly::from(f64::from(v)).times(1000.0));
            assert!(grey(v.next_up()) > grey(v));
            assert_eq!(&grey(v) - &grey(2.0 * v), grey(-v));
        }
    }

    /// Against whole numbers: sums, differences, products and their order, on multiples of 2^-40
    /// whose products f64 rounds.
    #[test]
    fn it_is_whole_number_arithmetic() {
        let mut m = crate::same_bits::Made::new(7);
        let one = (1i64 << 40) as f64;
        for _ in 0..2000 {
            let mut whole = || (i64::from(m.below(1 << 30)) << 12 | i64::from(m.below(1 << 12))) - (1 << 41);
            let [a, b, c] = [whole(), whole(), whole()];
            let [x, y, z] = [a, b, c].map(|v| Exactly::from(v as f64 / one));
            let [a, b, c] = [a, b, c].map(i128::from);
            let made = &(&x - &y).times(c as f64 / one) + &z.times(a as f64 / one);
            assert_eq!(made.0.iter().map(|p| (p * one * one) as i128).sum::<i128>(), (a - b) * c + c * a);
            assert_eq!(x.cmp(&y), a.cmp(&b));
            assert_eq!((&x - &z).abs().cmp(&(&y - &z).abs()), (a - c).abs().cmp(&(b - c).abs()));
        }
    }
}
