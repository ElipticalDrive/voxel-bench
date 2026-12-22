//! The correctly rounded weighted mean of f32 values, written once for the techniques whose
//! output is a mean (Kuwahara's smoothing, the binomial blur), and their correctly rounded sum
//! for those whose output is a sum (the sun-lit shaders): the exact sum `Σ w x` of the
//! values `x` times whole weights `w`, then one quotient by `Σ w` (by 1 for the sum) rounded to
//! the nearest f32, ties to even ([`Exact`] in Rust, [`exact_wgsl!`] in WGSL, the same words;
//! [`sum`] and `exact_sum2` for a few values). A sum so formed is what an f32 addition gives
//! for two values, but no compiler can fuse it with the products feeding it (as a GPU's
//! `a * b + c` may become one fused multiply-add) nor reorder a longer one. All of it is
//! integer arithmetic on the values' bits, which no compiler rearranges: each finite f32 is its
//! 24-bit significand times a power of two of at least 2^-149, so the sum is a whole number of
//! 2^-149 held in [`LIMBS`] signed digits of 16 bits, each value added to the three digits its
//! shifted significand meets without carrying (the digits stay far inside i32 while the
//! weights add up to at most [`MOST_WEIGHT`]); the mean carries the digits, takes the sign,
//! divides digit by digit from the top (the remainder stays below the divisor) and rounds the
//! quotient to 24 significant bits by the bit below them and whether any bit further below or
//! the remainder is not 0. The mean of finite values is never past the largest of them, so it
//! is finite; an exact 0 is +0. Infinite or not-a-number values are outside its domain (they
//! count as huge finite ones, alike in Rust and WGSL). The references' side: [`rounded`], the
//! same mean by exact f64 expansions ([`grow`], [`sign`], [`rounded_correctly`]).

/// The digits of the sum: 2^-149 to past 2^128 times the largest weight sum, and two to spare.
const LIMBS: usize = 20;

/// The largest sum of weights an [`Exact`] takes: every digit stays below 2^30 in size.
pub(crate) const MOST_WEIGHT: i32 = 1 << 14;

/// An exact weighted sum of f32 values, read as their correctly rounded mean.
#[derive(Clone, Copy)]
pub(crate) struct Exact {
    digits: [i32; LIMBS],
    weight: i32,
}

impl Default for Exact {
    fn default() -> Exact {
        Exact { digits: [0; LIMBS], weight: 0 }
    }
}

impl Exact {
    /// Adds `x` of weight `w` (0 or more; the weights' sum at most [`MOST_WEIGHT`]).
    #[inline]
    pub fn add(&mut self, x: f32, w: i32) {
        debug_assert!(w >= 0 && self.weight + w <= MOST_WEIGHT);
        let b = x.to_bits();
        let e = (b >> 23) & 0xff;
        let m = (b & 0x7f_ffff) | if e > 0 { 0x80_0000 } else { 0 };
        let s = e.clamp(1, 254) - 1;
        let (i, sh) = ((s >> 4) as usize, s & 15);
        let w = if b >> 31 == 1 { -w } else { w };
        self.digits[i] += ((m << sh) & 0xffff) as i32 * w;
        self.digits[i + 1] += (((m << sh) >> 16) & 0xffff) as i32 * w;
        self.digits[i + 2] += ((m >> 16) >> (16 - sh)) as i32 * w;
        self.weight += w.abs();
    }

    /// Adds the product `x y` exactly, as four values of weight 1 (the weights' sum grows by 4):
    /// each factor split at its 12th significant bit by its bits ([`halves`]), each product of
    /// halves has at most 24 significant bits, so it is exact in f32 whatever a compiler makes
    /// of it (a fused multiply-add of an exact product is the same sum). Exact while those
    /// products are whole numbers of 2^-149 and finite: the factors' exponents add to at least
    /// -103 (or a factor is 0) and `|x y|` stays below 2^127; past that each product is
    /// rounded once.
    #[inline]
    pub(crate) fn add_product(&mut self, x: f32, y: f32) {
        let (xs, ys) = (halves(x), halves(y));
        for a in xs {
            for b in ys {
                self.add(a * b, 1);
            }
        }
    }

    /// The sum over the weights' sum, rounded to the nearest f32, ties to even; 0 with no
    /// weight.
    pub fn mean(&self) -> f32 {
        if self.weight == 0 {
            return 0.0;
        }
        self.quotient(self.weight as u32)
    }

    /// The sum itself (each value times its weight), rounded to the nearest f32, ties to even;
    /// past the largest f32 infinite.
    pub fn sum(&self) -> f32 {
        self.quotient(1)
    }

    /// The sum over `d` (1 or more), rounded to the nearest f32, ties to even: a sum of values
    /// of whole weights taken as a share of `d` (the weights' own sum not counted).
    pub fn over(&self, d: u32) -> f32 {
        self.quotient(d)
    }

    fn quotient(&self, d: u32) -> f32 {
        let mut q = [0u32; LIMBS];
        let mut carry = 0i32;
        for (q, &d) in q.iter_mut().zip(&self.digits) {
            let t = d + carry;
            *q = (t & 0xffff) as u32;
            carry = t >> 16;
        }
        let negative = carry < 0;
        if negative {
            let mut c = 1u32;
            for q in &mut q {
                let t = (!*q & 0xffff) + c;
                *q = t & 0xffff;
                c = t >> 16;
            }
        }
        let mut rem = 0u32;
        for q in q.iter_mut().rev() {
            let cur = (rem << 16) | *q;
            *q = cur / d;
            rem = cur % d;
        }
        let top = (0..LIMBS).rev().find(|&i| q[i] != 0).map_or(-1, |i| (16 * i) as i32 + 31 - q[i].leading_zeros() as i32);
        let k = (top - 23).max(0) as u32;
        let (a, sh) = ((k >> 4) as usize, k & 15);
        let mut bits = (k << 23) + (((q[a] >> sh) | (q[a + 1] << (16 - sh)) | ((q[a + 2] << (16 - sh)) << 16)) & 0xff_ffff);
        let up = if k == 0 {
            2 * rem > d || (2 * rem == d && bits & 1 == 1)
        } else {
            let j = k - 1;
            let (b, bsh) = ((j >> 4) as usize, j & 15);
            let guard = (q[b] >> bsh) & 1 == 1;
            let sticky = rem != 0 || q[b] & ((1 << bsh) - 1) != 0 || q[..b].iter().any(|&v| v != 0);
            guard && (sticky || bits & 1 == 1)
        };
        bits = (bits + u32::from(up)).min(0x7f80_0000);
        if negative {
            bits |= 1 << 31;
        }
        f32::from_bits(bits)
    }
}

/// `x` as two f32 of at most 12 significant bits each whose sum is `x` exactly: its bits with
/// the lowest 12 cleared, and the rest (an exact difference).
#[inline]
pub(crate) fn halves(x: f32) -> [f32; 2] {
    let hi = f32::from_bits(x.to_bits() & 0xffff_f000);
    [hi, x - hi]
}

/// The sum of `values` added in any order, correctly rounded: [`Exact::sum`] of each with
/// weight 1.
pub fn sum(values: impl IntoIterator<Item = f32>) -> f32 {
    let mut e = Exact::default();
    values.into_iter().for_each(|x| e.add(x, 1));
    e.sum()
}

/// The WGSL of [`Exact`]: an `array<i32, 21>` (the digits, then the weights' sum; a new `var`
/// is the empty sum), `fn $self.exact_add(a: ptr<function, array<i32, 21>>, x: f32, w: i32)`,
/// `fn $self.exact_mean(a: ptr<function, array<i32, 21>>) -> f32` and
/// `fn $self.exact_sum(a: ptr<function, array<i32, 21>>) -> f32`, statement for statement the
/// Rust; [`Exact::add_product`],
/// `fn $self.exact_add_product(a: ptr<function, array<i32, 21>>, x: f32, y: f32)`; and [`sum`]
/// of two values, `fn $self.exact_sum2(a: f32, b: f32) -> f32`.
macro_rules! exact_wgsl {
    () => {
        "fn $self.exact_add(a: ptr<function, array<i32, 21>>, x: f32, w: i32) {
    let b = bitcast<u32>(x);
    let e = (b >> 23u) & 0xffu;
    var m = b & 0x7fffffu;
    if e > 0u {
        m = m | 0x800000u;
    }
    let s = clamp(e, 1u, 254u) - 1u;
    let i = s >> 4u;
    let sh = s & 15u;
    var v = w;
    if (b >> 31u) == 1u {
        v = -w;
    }
    (*a)[i] += i32((m << sh) & 0xffffu) * v;
    (*a)[i + 1u] += i32(((m << sh) >> 16u) & 0xffffu) * v;
    (*a)[i + 2u] += i32((m >> 16u) >> (16u - sh)) * v;
    (*a)[20] += w;
}

fn $self.exact_add_product(a: ptr<function, array<i32, 21>>, x: f32, y: f32) {
    let xh = bitcast<f32>(bitcast<u32>(x) & 0xfffff000u);
    let yh = bitcast<f32>(bitcast<u32>(y) & 0xfffff000u);
    let xs = array<f32, 2>(xh, x - xh);
    let ys = array<f32, 2>(yh, y - yh);
    for (var i = 0; i < 2; i++) {
        for (var j = 0; j < 2; j++) {
            $self.exact_add(a, xs[i] * ys[j], 1);
        }
    }
}

fn $self.exact_mean(a: ptr<function, array<i32, 21>>) -> f32 {
    if (*a)[20] == 0 {
        return 0.0;
    }
    return $self.exact_quotient(a, u32((*a)[20]));
}

fn $self.exact_sum(a: ptr<function, array<i32, 21>>) -> f32 {
    return $self.exact_quotient(a, 1u);
}

fn $self.exact_sum2(x: f32, y: f32) -> f32 {
    var a: array<i32, 21>;
    $self.exact_add(&a, x, 1);
    $self.exact_add(&a, y, 1);
    return $self.exact_sum(&a);
}

fn $self.exact_quotient(a: ptr<function, array<i32, 21>>, d: u32) -> f32 {
    var q: array<u32, 20>;
    var carry = 0;
    for (var i = 0; i < 20; i++) {
        let t = (*a)[i] + carry;
        q[i] = u32(t & 0xffff);
        carry = t >> 16u;
    }
    let negative = carry < 0;
    if negative {
        var c = 1u;
        for (var i = 0; i < 20; i++) {
            let t = (~q[i] & 0xffffu) + c;
            q[i] = t & 0xffffu;
            c = t >> 16u;
        }
    }
    var rem = 0u;
    for (var i = 19; i >= 0; i--) {
        let cur = (rem << 16u) | q[i];
        q[i] = cur / d;
        rem = cur % d;
    }
    var top = -1;
    for (var i = 19; i >= 0; i--) {
        if q[i] != 0u {
            top = 16 * i + i32(firstLeadingBit(q[i]));
            break;
        }
    }
    let k = u32(max(top - 23, 0));
    let ka = k >> 4u;
    let ksh = k & 15u;
    var bits = (k << 23u) + (((q[ka] >> ksh) | (q[ka + 1u] << (16u - ksh)) | ((q[ka + 2u] << (16u - ksh)) << 16u)) & 0xffffffu);
    var up = false;
    if k == 0u {
        up = 2u * rem > d || (2u * rem == d && (bits & 1u) == 1u);
    } else {
        let j = k - 1u;
        let b = j >> 4u;
        let bsh = j & 15u;
        let guard = ((q[b] >> bsh) & 1u) == 1u;
        var sticky = rem != 0u || (q[b] & ((1u << bsh) - 1u)) != 0u;
        for (var i = 0u; i < b; i++) {
            sticky = sticky || q[i] != 0u;
        }
        up = guard && (sticky || (bits & 1u) == 1u);
    }
    if up {
        bits += 1u;
    }
    bits = min(bits, 0x7f800000u);
    if negative {
        bits = bits | 0x80000000u;
    }
    return bitcast<f32>(bits);
}
"
    };
}
pub(crate) use exact_wgsl;


/// Adds `x` to a non-overlapping f64 expansion exactly (Shewchuk's growing by two-sums).
pub fn grow(e: &mut Vec<f64>, x: f64) {
    let mut q = x;
    let mut out = Vec::with_capacity(e.len() + 1);
    for &v in e.iter() {
        let s = q + v;
        let bv = s - q;
        let err = (q - (s - bv)) + (v - bv);
        if err != 0.0 {
            out.push(err);
        }
        q = s;
    }
    if q != 0.0 {
        out.push(q);
    }
    *e = out;
}

/// The sign of `Σ w x - W t` for a midpoint `t`, by exact f64 expansions (each `w x` exact
/// in f64: 24 bits times at most 15).
pub(crate) fn sign(values: &[(f32, i32)], t: f64) -> f64 {
    let mut e = Vec::new();
    for &(x, w) in values {
        grow(&mut e, f64::from(x) * f64::from(w));
    }
    let total: i32 = values.iter().map(|v| v.1).sum();
    grow(&mut e, -(f64::from(total) * t));
    e.last().map_or(0.0, |v| v.signum())
}

/// `r` is the correctly rounded mean: the exact mean lies between the midpoints to its
/// neighbours, on a midpoint only where `r` is even.
#[cfg(test)]
fn rounded_correctly(values: &[(f32, i32)], r: f32) -> bool {
    nearest(&|t| sign(values, t), r)
}

/// `r` is the f32 nearest to an exact value `v` (ties to even), told by `above(t)`, the sign of
/// `v - t` for a midpoint `t`.
fn nearest(above: &dyn Fn(f64) -> f64, r: f32) -> bool {
    let rd = f64::from(r);
    let lo = (rd + f64::from(r.next_down())) / 2.0;
    let hi = (rd + f64::from(r.next_up())) / 2.0;
    let even = r.to_bits() & 1 == 0;
    let a = if lo.is_finite() { above(lo) } else { 1.0 };
    let b = if hi.is_finite() { above(hi) } else { -1.0 };
    (a > 0.0 || (a == 0.0 && even)) && (b < 0.0 || (b == 0.0 && even))
}

/// The correctly rounded mean of `values` (each a value and its whole weight), found another
/// way than [`Exact`], for the references: the exact sum held as an f64 expansion, its parts
/// added in f64 over the weights' sum a first guess (within a step of the mean), then the
/// neighbour towards the exact mean taken while the expansion says the guess is not the
/// nearest ([`rounded_correctly`]); 0 takes the sign of the sum as [`Exact`] does (an exact 0
/// is +0), no weight 0. Bit for bit [`Exact`]'s mean.
pub fn rounded(values: &[(f32, i32)]) -> f32 {
    let total: f64 = values.iter().map(|v| f64::from(v.1)).sum();
    if total == 0.0 {
        return 0.0;
    }
    let mut e = Vec::new();
    values.iter().for_each(|&(x, w)| grow(&mut e, f64::from(x) * f64::from(w)));
    walk(&|t| sign(values, t), e.iter().sum::<f64>() / total)
}

/// The value of the f64 expansion `e` (any f64 values, their exact sum) rounded once to the
/// nearest f32, ties to even, as [`rounded`] finds it; 0 takes the sign of the sum, an exact 0
/// is +0; past the largest f32 the largest. The references' side of sums of
/// [`Exact::add_product`]s: a product `a b` of f64 enters as `a * b` and its error
/// `a.mul_add(b, -(a * b))`, both exact.
pub(crate) fn rounded_sum(e: &[f64]) -> f32 {
    let mut whole = Vec::new();
    e.iter().for_each(|&x| grow(&mut whole, x));
    let above = |t: f64| {
        let mut d = whole.clone();
        grow(&mut d, -t);
        d.last().map_or(0.0, |v| v.signum())
    };
    walk(&above, whole.iter().sum())
}

/// From a first guess within a step, the f32 nearest to the exact value `above` tells of
/// ([`nearest`]), then the sign of a 0.
fn walk(above: &dyn Fn(f64) -> f64, guess: f64) -> f32 {
    let mut r = (guess as f32).clamp(-f32::MAX, f32::MAX);
    while !nearest(above, r) {
        let below = (f64::from(r) + f64::from(r.next_down())) / 2.0;
        r = if below.is_finite() && above(below) < 0.0 { r.next_down() } else { r.next_up() };
    }
    if r != 0.0 {
        r
    } else if above(0.0) < 0.0 {
        -0.0
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::{grow, rounded, rounded_correctly, rounded_sum, sum, Exact, MOST_WEIGHT};
    use crate::same_bits::Made;

    fn mean(values: &[(f32, i32)]) -> f32 {
        let mut e = Exact::default();
        values.iter().for_each(|&(x, w)| e.add(x, w));
        e.mean()
    }

    /// Random values of every size and sign, cancelling ones, tiny ones beside huge ones,
    /// subnormal ones, counts 1 to 289 and whole weights: each mean is rounded correctly, and
    /// the expansions' mean (`rounded`) is the same to the bit.
    #[test]
    fn the_mean_is_the_exact_one_rounded_to_nearest() {
        let mut m = Made::new(11);
        for round in 0..3000u32 {
            let n = 1 + (round * 7919) % 289;
            let kind = round % 6;
            let mut values: Vec<(f32, i32)> = Vec::new();
            for i in 0..n {
                let w = if round % 3 == 0 { 1 + m.below(4) as i32 } else { 1 };
                let x = match kind {
                    0 => Some(f32::from_bits(m.bits())).filter(|x| !x.is_nan()).map_or(0.0, |x| x.clamp(-f32::MAX, f32::MAX)),
                    1 => m.tie(0.0, 1.0) + f32::from_bits(m.bits() & 0x3fff_ffff) * 1e-7,
                    2 if i % 2 == 1 => -values[i as usize - 1].0,
                    3 => [3.0e38, -3.0e38, 1.0e-45, -1.0e-45, 1.0, 1.0e-30][m.below(6) as usize],
                    4 => f32::from_bits(m.bits() & 0x00ff_ffff | (m.bits() & 0x8000_0000)),
                    _ => f32::from_bits(0x3f00_0000 + m.below(1 << 24)) * if m.chance(1, 2) { -1.0 } else { 1.0 },
                };
                if values.iter().map(|v| v.1).sum::<i32>() + w <= MOST_WEIGHT {
                    values.push((x, w));
                }
            }
            if kind == 2 {
                values.push((f32::from_bits(1 + m.below(100)), 1));
            }
            let r = mean(&values);
            assert!(r.is_finite() && rounded_correctly(&values, r), "round {round}: {r:e} of {values:?}");
            assert_eq!(rounded(&values).to_bits(), r.to_bits(), "round {round}: the expansions' mean");
            let off = f32::from_bits(r.to_bits() + 1);
            assert!(!off.is_finite() || !rounded_correctly(&values, off), "round {round}: {off:e} passes too");
        }
    }

    /// Two values' sum is their f32 addition to the bit (but an exact 0 is +0), past the
    /// largest f32 infinite; up to 32 values within 2^28 of each other in size sum to their
    /// exact sum (an f64 one) rounded once, whatever their order.
    #[test]
    fn the_sum_is_the_exact_one_rounded_to_nearest() {
        let mut m = Made::new(12);
        let finite = |m: &mut Made| Some(f32::from_bits(m.bits())).filter(|x| x.is_finite()).unwrap_or(1.0);
        for round in 0..20000u32 {
            let a = finite(&mut m);
            let b = match round % 4 {
                0 => finite(&mut m),
                1 => -a * m.tie(0.5, 1.0),
                2 => f32::from_bits(m.below(1 << 24)),
                _ => a * m.tie(0.0, 1.0),
            };
            let r = sum([a, b]);
            assert_eq!(r.to_bits(), if a + b == 0.0 { 0 } else { (a + b).to_bits() }, "{a:e} + {b:e}");
        }
        assert_eq!(sum([f32::MAX, f32::MAX]), f32::INFINITY);
        assert_eq!(sum([-f32::MAX, -f32::MAX]), f32::NEG_INFINITY);
        for round in 0..3000u32 {
            let n = 1 + round % 32;
            let scale = f32::from_bits(0x0100_0000 + m.below(0x7000_0000));
            let mut values: Vec<f32> = (0..n).map(|_| scale * m.tie(-1.0, 1.0) * f32::from_bits(0x3f80_0000 - (m.below(28) << 23))).collect();
            let exact = values.iter().map(|&x| f64::from(x)).sum::<f64>() as f32;
            assert_eq!(sum(values.iter().copied()).to_bits(), if exact == 0.0 { 0 } else { exact.to_bits() }, "round {round}");
            values.reverse();
            assert_eq!(sum(values.iter().copied()).to_bits(), if exact == 0.0 { 0 } else { exact.to_bits() }, "round {round} reversed");
        }
    }

    /// Products of f32 of every size and sign, of halves and wholes, cancelling ones, beside a
    /// value: the sum with the products added exactly ([`Exact::add_product`]) is the exact one
    /// (by f64 expansions, each product exact in f64) rounded once, and [`rounded_sum`] of the
    /// same terms agrees to the bit.
    #[test]
    fn products_add_exactly() {
        let mut m = Made::new(13);
        let factor = |m: &mut Made, k: u32| match k % 4 {
            0 => f32::from_bits(0x3000_0000 + m.below(0x1e00_0000)) * if m.chance(1, 2) { -1.0 } else { 1.0 },
            1 => m.tie(-1.0, 1.0),
            2 => [0.25, 0.5, 1.0, 0.0, -0.75][m.below(5) as usize],
            _ => f32::from_bits(0x3f80_0000 + m.below(1 << 23)),
        };
        for round in 0..20000u32 {
            let (v, x, y) = (factor(&mut m, round), factor(&mut m, round / 4), factor(&mut m, round / 16));
            let z = if round % 3 == 0 { -v } else { factor(&mut m, round + 1) };
            let mut e = Exact::default();
            e.add(v, 1);
            e.add_product(x, y);
            e.add_product(-x, z);
            let r = e.sum();
            let terms = [f64::from(v), f64::from(x) * f64::from(y), -f64::from(x) * f64::from(z)];
            let mut whole = Vec::new();
            terms.iter().for_each(|&t| grow(&mut whole, t));
            let exact = rounded_sum(&terms);
            assert_eq!(r.to_bits(), exact.to_bits(), "round {round}: {v:e} + {x:e} ({y:e} - {z:e})");
            let near = |q: f32| (whole.iter().sum::<f64>() - f64::from(q)).abs();
            assert!(near(exact) <= near(exact.next_up()) && near(exact) <= near(exact.next_down()), "round {round}");
        }
        assert_eq!(rounded_sum(&[1.0, 2f64.powi(-24)]), 1.0);
        assert_eq!(rounded_sum(&[1.0, 2f64.powi(-24), 2f64.powi(-60)]), 1.0 + f32::EPSILON);
        assert_eq!(rounded_sum(&[1.0, -1.0]).to_bits(), 0);
        assert_eq!(rounded_sum(&[-1.0e-50]).to_bits(), (-0.0f32).to_bits());
    }

    /// Known means: one value is itself, ties go to the even neighbour, the sum past the
    /// largest f32 still gives its mean, cancelling to 0 gives +0.
    #[test]
    fn known_means() {
        let one = |x: f32| mean(&[(x, 1)]).to_bits() == x.to_bits();
        assert!([0.5, -0.25, 1.0e-45, -3.4e38, 1.0e-40, 0.1].into_iter().all(one));
        let tiny = |k: u32| f32::from_bits(k);
        assert_eq!(mean(&[(tiny(1), 1), (0.0, 1)]).to_bits(), 0);
        assert_eq!(mean(&[(tiny(3), 1), (0.0, 1)]), tiny(2));
        assert_eq!(mean(&[(tiny(5), 1), (0.0, 1)]), tiny(2));
        assert_eq!(mean(&[(tiny(7), 1), (0.0, 1)]), tiny(4));
        assert_eq!(mean(&[(3.0e38, 3)]), 3.0e38);
        assert_eq!(mean(&[(1.0, 1), (-1.0, 1)]).to_bits(), 0);
        assert_eq!(mean(&[(1.0, 1), (0.0, 2)]), 1.0 / 3.0);
        assert_eq!(mean(&[]), 0.0);
    }
}
