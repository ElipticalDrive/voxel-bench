//! Post-processing: temporal accumulation with the history clamped in YCoCg (Karis, "High
//! Quality Temporal Supersampling", SIGGRAPH 2014). The box (min, max) of the YCoCg of the
//! current frame's 3x3 pixels around the pixel (a pixel beyond the frame's edge taken as the
//! edge's own, one past the field's end black, as bloom) is tighter around the colours than the
//! RGB box; last frame's colour, if its YCoCg lies outside the box on any of the three, is
//! clamped there and taken back to RGB, else kept unchanged (no round trip). Each coordinate is
//! the sum of three exact terms (a channel halved or quartered), compared exactly
//! ([`field::sum_at_least_zero`]); the colour back is the sum of the held coordinates' terms
//! rounded once ([`field::mean::Exact`]), so nothing cancels after a rounding. Then each channel
//! goes to `h + w (c - h)` with `h` the history and `w` the knob `weight`, rounded once
//! ([`crate::blend::blend`]). Its reference is ycocg_clip_reference (subtype `rejection`
//! `ycocg_clip`), worked in f64. Reads the colours at any index
//! (`Access::AtAny`); the late edge gives `last` (a grid of black in the first frame).

use crate::blend::blend;
use crate::edges::{camera_data, field};
use crate::image::Rgb;
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, Out, Read, Write};

/// The terms of each of a colour's three YCoCg coordinates, each exact in f32 (a channel
/// halved or quartered): the coordinate is their sum.
#[inline]
fn terms(c: &Rgb) -> [[f32; 3]; 3] {
    let [r, g, b] = c.0;
    [[r / 4.0, g / 2.0, b / 4.0], [r / 2.0, -b / 2.0, 0.0], [-r / 4.0, g / 2.0, -b / 4.0]]
}

/// Whether the coordinate of terms `a` is at most that of terms `b`, decided exactly.
#[inline]
fn at_most(a: &[f32; 3], b: &[f32; 3]) -> bool {
    field::sum_at_least_zero([b[0], b[1], b[2], -a[0], -a[1], -a[2]])
}

/// The pixel `px` of a `size` frame blended with `last` clamped into its 3x3 neighbourhood in
/// YCoCg. Each coordinate is compared exactly by its terms; the one held is that of the least or
/// the greatest neighbour, or of `last`, and the colour back is the sum of their terms rounded
/// once ([`field::mean::Exact`]).
#[inline]
fn clamped(colours: &[Rgb], px: [u32; 2], size: [u32; 2], last: &Rgb, w: f32) -> Rgb {
    let mut near = [[[0.0_f32; 3]; 3]; 9];
    for (n, t) in near.iter_mut().enumerate() {
        *t = terms(&field::clamped_at(colours, px, [n as i32 % 3 - 1, n as i32 / 3 - 1], size));
    }
    let (mut lo, mut hi) = ([0_usize; 3], [0_usize; 3]);
    for (n, t) in near.iter().enumerate() {
        for k in 0..3 {
            if !at_most(&near[lo[k]][k], &t[k]) {
                lo[k] = n;
            }
            if !at_most(&t[k], &near[hi[k]][k]) {
                hi[k] = n;
            }
        }
    }
    let l = terms(last);
    let held = [0, 1, 2].map(|k| {
        if !at_most(&near[lo[k]][k], &l[k]) {
            Some(near[lo[k]][k])
        } else if !at_most(&l[k], &near[hi[k]][k]) {
            Some(near[hi[k]][k])
        } else {
            None
        }
    });
    let own = colours.get((px[1] * size[0] + px[0]) as usize).copied().unwrap_or_default();
    let h = if held.iter().all(Option::is_none) {
        *last
    } else {
        let y = [0, 1, 2].map(|k| held[k].unwrap_or(l[k]));
        Rgb([[1.0, 1.0, -1.0], [1.0, 0.0, 1.0], [1.0, -1.0, -1.0]].map(|sign: [f32; 3]| {
            let mut sum = field::mean::Exact::default();
            for k in 0..3 {
                for t in y[k] {
                    sum.add(sign[k] * t, 1);
                }
            }
            sum.sum()
        }))
    };
    Rgb([0, 1, 2].map(|k| blend(own[k], h[k], w)))
}

const WGSL: &str = concat!(
    crate::blend::blend_wgsl!(),
    field::sum_at_least_zero_wgsl!(),
    "
fn $self.colour_at(x: u32, y: u32, screen: vec2<u32>) -> vec3<f32> {
    let i = y * screen.x + x;
    if i >= $count.colour { return vec3<f32>(0.0); }
    let c = $any.colour(i);
    return vec3<f32>(c.x, c.y, c.z);
}
fn $self.terms(c: vec3<f32>) -> mat3x3<f32> {
    return mat3x3<f32>(
        vec3<f32>(c.x / 4.0, c.y / 2.0, c.z / 4.0),
        vec3<f32>(c.x / 2.0, -c.z / 2.0, 0.0),
        vec3<f32>(-c.x / 4.0, c.y / 2.0, -c.z / 4.0));
}
fn $self.at_most(a: vec3<f32>, b: vec3<f32>) -> bool {
    return $self.sum_at_least_zero(array<f32, 9>(b.x, b.y, b.z, -a.x, -a.y, -a.z, 0.0, 0.0, 0.0));
}
fn $self.blended(px: vec2<u32>, screen: vec2<u32>, last: Rgb) -> Rgb {
    let w = f32($knob.weight);
    var near: array<mat3x3<f32>, 9>;
    for (var n = 0; n < 9; n++) {
        let q = clamped_px(px, vec2<i32>(n % 3 - 1, n / 3 - 1), screen);
        near[n] = $self.terms($self.colour_at(q.x, q.y, screen));
    }
    var lo = vec3<i32>(0);
    var hi = vec3<i32>(0);
    for (var n = 0; n < 9; n++) {
        for (var k = 0; k < 3; k++) {
            if !$self.at_most(near[lo[k]][k], near[n][k]) { lo[k] = n; }
            if !$self.at_most(near[n][k], near[hi[k]][k]) { hi[k] = n; }
        }
    }
    let own = $self.colour_at(px.x, px.y, screen);
    let l = vec3<f32>(last.x, last.y, last.z);
    var y = $self.terms(l);
    var inside = true;
    for (var k = 0; k < 3; k++) {
        if !$self.at_most(near[lo[k]][k], y[k]) {
            y[k] = near[lo[k]][k];
            inside = false;
        } else if !$self.at_most(y[k], near[hi[k]][k]) {
            y[k] = near[hi[k]][k];
            inside = false;
        }
    }
    var h = l;
    if !inside {
        let signs = mat3x3<f32>(vec3<f32>(1.0, 1.0, -1.0), vec3<f32>(1.0, 0.0, 1.0), vec3<f32>(1.0, -1.0, -1.0));
        for (var c = 0; c < 3; c++) {
            var a: array<i32, 21>;
            for (var k = 0; k < 3; k++) {
                for (var t = 0; t < 3; t++) { $self.exact_add(&a, signs[c][k] * y[k][t], 1); }
            }
            h[c] = $self.exact_sum(&a);
        }
    }
    return Rgb($self.blend(own.x, h.x, w), $self.blend(own.y, h.y, w), $self.blend(own.z, h.z, w));
}
"
);

pub struct Node {
    /// The knob `weight`.
    w: f32,
}

/// `blended` per pixel, for scalar code built together.
#[inline]
pub fn blended(node: &Node, px: [u32; 2], size: [u32; 2], colours: &field::Value<Rgb>, last: &Rgb) -> Rgb {
    clamped(&colours.values, px, size, last, node.w)
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        field::history::run(io, |px, c, size, last| clamped(c, px, size, last, self.w));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), field::port::<Rgb>("last"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("blended").carries("colour")],
        knobs: crate::edges::field::knobs::HISTORY.to_vec(),
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtAny }, Read::Input { input: 1, how: Access::AtOwn }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar", "wgsl"],
            ..FnDecl::new("blended", Domain::Grid(Extent { input: 2, shape: camera_data::pixels }))
        }],
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{blended}"))],
        meta: &[("is", "technique"), ("rejection", "ycocg_clip")],
        ..Component::new(
            "Temporal accumulation with the history clamped in YCoCg: last frame's colour clamped into the 3x3 range of the colours' YCoCg, blended in by weight.",
            mr_core::node_maker(|k| Box::new(Node { w: k.get("weight") as f32 })),
        )
    }
}

#[cfg(test)]
mod tests {
    use crate::image::Rgb;
    use super::{clamped, terms};
    use crate::blend::blend;
    use crate::same_bits::{Made, same_bits};

    /// Where `last` is one of the 3x3 colours (its YCoCg then in the box), the box changes nothing: the shared exact blend.
    #[test]
    fn inside_the_box_is_the_blend() {
        let make = |m: &mut Made, _: usize| {
            let cs: Vec<Rgb> = (0..9).map(|_| [m.tie(0.0, 2.0), m.tie(0.0, 2.0), m.tie(0.0, 2.0)]).map(Rgb).collect();
            let last = cs[m.below(9) as usize];
            (cs, last, [0.25_f32, 0.1, 1.0, 0.0][m.below(4) as usize])
        };
        let ours = |(cs, last, w): &(Vec<Rgb>, Rgb, f32)| clamped(cs, [1, 1], [3, 3], last, *w).map(f32::to_bits);
        let reference = |(cs, last, w): &(Vec<Rgb>, Rgb, f32)| [0, 1, 2].map(|k| blend(cs[4][k], last[k], *w).to_bits());
        same_bits(3000, 7, make, ours, reference);
    }

    #[test]
    fn hand_cases() {
        assert_eq!(terms(&Rgb([1.0, 0.0, 0.0])).map(|t| t.iter().sum::<f32>()), [0.25, 0.5, -0.25]);
        let half = vec![Rgb([0.5_f32; 3]); 9];
        assert_eq!(clamped(&half, [1, 1], [3, 3], &Rgb([1.0, 0.0, 0.0]), 0.25), Rgb([0.5; 3]));
        assert_eq!(clamped(&[Rgb([0.5; 3])], [0, 0], [1, 1], &Rgb([1.0; 3]), 0.25), Rgb([0.5; 3]));
    }
}
