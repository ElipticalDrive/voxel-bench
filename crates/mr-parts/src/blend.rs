//! The blend of one colour channel with the last frame's, `last + w (c - last)`, as the family's
//! histories take it: the exact `last + w c - w last` rounded once to the nearest f32, ties to
//! even, `last` and the two products added exactly by [`Exact`] ([`Exact::add_product`]), so no
//! difference, product or sum is rounded on the way, no compiler can fuse or reorder them, and
//! scalar code and WGSL give the same words. Exact while the products are (each factor's
//! exponent and the weight's add to at least -103, see [`Exact::add_product`]); an exact 0 is
//! +0.
use crate::mean::Exact;

/// One channel `c` blended with the last frame's `l` by the new frame's share `w`.
#[inline]
pub fn blend(c: f32, l: f32, w: f32) -> f32 {
    let mut a = Exact::default();
    a.add(l, 1);
    a.add_product(w, c);
    a.add_product(-w, l);
    a.sum()
}

/// The WGSL of [`blend`], `fn $self.blend(c: f32, l: f32, w: f32) -> f32`, statement for
/// statement the Rust, with the exact sum's WGSL it calls ([`crate::mean::exact_wgsl`]).
macro_rules! blend_wgsl {
    () => {
        concat!(
            "\n",
            $crate::mean::exact_wgsl!(),
            "fn $self.blend(c: f32, l: f32, w: f32) -> f32 {
    var a: array<i32, 21>;
    $self.exact_add(&a, l, 1);
    $self.exact_add_product(&a, w, c);
    $self.exact_add_product(&a, -w, l);
    return $self.exact_sum(&a);
}
"
        )
    };
}
pub(crate) use blend_wgsl;

#[cfg(test)]
mod tests {
    use super::blend;
    use crate::mean::rounded_sum;

    /// Over a few thousand pairs (equal ones, black last frames, negatives) and four weights,
    /// the blend is `last + w c - w last` (each product exact in f64) rounded once; equal colours
    /// stay. A pair where two roundings (the difference, then the product and sum) are a step
    /// off: colour 0x1.5ff286p-1, last 0x1.d624aap-3 at weight 1/4 blend to 0x1.604702p-2, not
    /// 0x1.604704p-2.
    #[test]
    fn the_exact_blend_rounded_once() {
        let mut s = 0x2545_f491_u32;
        let mut next = || {
            s ^= s << 13;
            s ^= s >> 17;
            s ^= s << 5;
            (s as f32 / u32::MAX as f32) * 8.0 - 1.0
        };
        for w in [0.25_f32, 0.1, 0.9, 1.0, 0.0] {
            for k in 0..4000 {
                let c = next();
                let l = match k % 4 {
                    0 => c,
                    1 => 0.0,
                    _ => next(),
                };
                let a = blend(c, l, w);
                let (wc, wl) = (f64::from(w) * f64::from(c), f64::from(w) * f64::from(l));
                let want = rounded_sum(&[f64::from(l), wc, -wl]);
                assert_eq!(a.to_bits(), want.to_bits(), "c {c} last {l} weight {w}");
                if k % 4 == 0 && c != 0.0 {
                    assert_eq!(a, c, "equal colours stay");
                }
            }
        }
        assert_eq!(blend(1.0, 0.0, 0.25), 0.25);
        assert_eq!(blend(0.0, 1.0, 0.25), 0.75);
        let (c, l) = (f32::from_bits(0x3f2f_f943), f32::from_bits(0x3e6b_1255));
        assert_eq!(l + 0.25 * (c - l), f32::from_bits(0x3eb0_2382), "two roundings");
        assert_eq!(blend(c, l, 0.25), f32::from_bits(0x3eb0_2381));
    }
}
