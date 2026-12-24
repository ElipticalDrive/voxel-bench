//! Post-processing: temporal accumulation with neighbourhood clamping (Karis, "High Quality
//! Temporal Supersampling", SIGGRAPH 2014; Lottes' TXAA). Last frame's colour is clamped into
//! the box (min, max) of the current frame's 3x3 pixels around the pixel (a pixel beyond the
//! frame's edge taken as the edge's own, one past the field's end black, as bloom), per
//! coordinate of the knob `space` ([`field::space`]), so stale history is cut off; then each
//! channel goes to `h + w (c - h)` with `h` the clamped history and `w` the knob `weight`,
//! rounded once ([`crate::blend::blend`]). In RGB each coordinate is a channel, clamped as it
//! is. In another space each coordinate is the sum of its exact terms, compared exactly
//! ([`field::sum_at_least_zero`]); the history, its coordinates all inside the box, is kept
//! unchanged (no round trip), else the colour back is the sum of the held coordinates' terms
//! rounded once ([`field::mean::Exact`]), so nothing cancels after a rounding. Exact: its
//! reference is clamped_history_reference (subtype `rejection` `clamp`), at the same `space`.
//! Reads the colours at any index (`Access::AtAny`); the late edge gives `last` (a grid of black
//! in the first frame).

use crate::blend::blend;
use crate::edges::field::space::Space;
use crate::edges::{camera_data, field};
use crate::image::Rgb;
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, Out, Read, Write};

/// The pixel `px` of a `size` frame blended with `last` clamped into its 3x3 neighbourhood in
/// `space`.
#[inline]
fn clamped(colours: &[Rgb], px: [u32; 2], size: [u32; 2], last: &Rgb, w: f32, space: Space) -> Rgb {
    if space != Space::Rgb {
        return clamped_in(colours, px, size, last, w, space);
    }
    let mut lo = [f32::INFINITY; 3];
    let mut hi = [f32::NEG_INFINITY; 3];
    for dy in -1..=1 {
        for dx in -1..=1 {
            let c = field::clamped_at(colours, px, [dx, dy], size);
            for k in 0..3 {
                lo[k] = lo[k].min(c[k]);
                hi[k] = hi[k].max(c[k]);
            }
        }
    }
    let own = colours.get((px[1] * size[0] + px[0]) as usize).copied().unwrap_or_default();
    Rgb([0, 1, 2].map(|k| blend(own[k], last[k].clamp(lo[k], hi[k]), w)))
}

/// Whether the coordinate of terms `a` is at most that of terms `b`, decided exactly.
#[inline]
fn at_most(a: &[f32; 3], b: &[f32; 3]) -> bool {
    field::sum_at_least_zero([b[0], b[1], b[2], -a[0], -a[1], -a[2]])
}

/// [`clamped`] in a space of coordinates summed of terms ([`Space::terms`]). Each coordinate is
/// compared exactly by its terms; the one held is that of the least or the greatest neighbour,
/// or of `last`, and the colour back is the sum of their terms by the space's signs rounded once
/// ([`field::mean::Exact`]).
#[inline]
fn clamped_in(colours: &[Rgb], px: [u32; 2], size: [u32; 2], last: &Rgb, w: f32, space: Space) -> Rgb {
    let mut near = [[[0.0_f32; 3]; 3]; 9];
    for (n, t) in near.iter_mut().enumerate() {
        *t = space.terms(&field::clamped_at(colours, px, [n as i32 % 3 - 1, n as i32 / 3 - 1], size));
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
    let l = space.terms(last);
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
        Rgb(space.back().map(|sign: [f32; 3]| {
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
    field::space::space_wgsl!(),
    "
fn $self.colour_at(x: u32, y: u32, screen: vec2<u32>) -> vec3<f32> {
    let i = y * screen.x + x;
    if i >= $count.colour { return vec3<f32>(0.0); }
    let c = $any.colour(i);
    return vec3<f32>(c.x, c.y, c.z);
}
fn $self.at_most(a: vec3<f32>, b: vec3<f32>) -> bool {
    return $self.sum_at_least_zero(array<f32, 9>(b.x, b.y, b.z, -a.x, -a.y, -a.z, 0.0, 0.0, 0.0));
}
fn $self.blended_in(px: vec2<u32>, screen: vec2<u32>, last: Rgb, w: f32, space: f32) -> Rgb {
    var near: array<mat3x3<f32>, 9>;
    for (var n = 0; n < 9; n++) {
        let q = clamped_px(px, vec2<i32>(n % 3 - 1, n / 3 - 1), screen);
        near[n] = $self.space_terms($self.colour_at(q.x, q.y, screen), space);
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
    var y = $self.space_terms(l, space);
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
        let signs = $self.space_back(space);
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
fn $self.blended(px: vec2<u32>, screen: vec2<u32>, last: Rgb) -> Rgb {
    let w = f32($knob.weight);
    let space = f32($knob.space);
    if space == 1.0 { return $self.blended_in(px, screen, last, w, space); }
    var lo = vec3<f32>(FAR);
    var hi = vec3<f32>(-FAR);
    for (var j = 0; j < 3; j++) {
        for (var i = 0; i < 3; i++) {
            let q = clamped_px(px, vec2<i32>(i - 1, j - 1), screen);
            let c = $self.colour_at(q.x, q.y, screen);
            lo = min(lo, c);
            hi = max(hi, c);
        }
    }
    let own = $self.colour_at(px.x, px.y, screen);
    let h = clamp(vec3<f32>(last.x, last.y, last.z), lo, hi);
    return Rgb($self.blend(own.x, h.x, w), $self.blend(own.y, h.y, w), $self.blend(own.z, h.z, w));
}
"
);

pub struct Node {
    /// The knob `weight`.
    w: f32,
    /// The knob `space`.
    space: Space,
}

/// `blended` per pixel, for scalar code built together.
#[inline]
pub fn blended(node: &Node, px: [u32; 2], size: [u32; 2], colours: &field::Value<Rgb>, last: &Rgb) -> Rgb {
    clamped(&colours.values, px, size, last, node.w, node.space)
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        field::history::run(io, |px, c, size, last| clamped(c, px, size, last, self.w, self.space));
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), field::port::<Rgb>("last"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("blended").carries("colour")],
        knobs: [&crate::edges::field::knobs::HISTORY[..], &[field::space::KNOB]].concat(),
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtAny }, Read::Input { input: 1, how: Access::AtOwn }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar", "wgsl"],
            ..FnDecl::new("blended", Domain::Grid(Extent { input: 2, shape: camera_data::pixels }))
        }],
        code: vec![("wgsl", WGSL), ("scalar", concat!(module_path!(), "::{blended}"))],
        meta: &[("is", "technique"), ("rejection", "clamp")],
        ..Component::new(
            "Temporal accumulation with neighbourhood clamping: last frame's colour clamped into the 3x3 range of the colours in the space chosen, blended in by weight.",
            mr_core::node_maker(|k| Box::new(Node { w: k.get("weight") as f32, space: Space::of(k.get("space")) })),
        )
    }
}

#[cfg(test)]
mod tests {
    use crate::edges::field::space::{MODES, Space};
    use crate::image::Rgb;
    use super::clamped;
    use crate::blend::blend;
    use crate::same_bits::{Made, same_bits};

    /// Where `last` is one of the 3x3 colours (in every space then in the box), the box changes
    /// nothing: the shared exact blend.
    #[test]
    fn inside_the_box_is_the_blend() {
        for space in MODES.map(|m| Space::of(m.value)) {
            let make = |m: &mut Made, _: usize| {
                let cs: Vec<Rgb> = (0..9).map(|_| [m.tie(0.0, 2.0), m.tie(0.0, 2.0), m.tie(0.0, 2.0)]).map(Rgb).collect();
                let last = cs[m.below(9) as usize];
                (cs, last, [0.25_f32, 0.1, 1.0, 0.0][m.below(4) as usize])
            };
            let ours = |(cs, last, w): &(Vec<Rgb>, Rgb, f32)| clamped(cs, [1, 1], [3, 3], last, *w, space).map(f32::to_bits);
            let reference = |(cs, last, w): &(Vec<Rgb>, Rgb, f32)| [0, 1, 2].map(|k| blend(cs[4][k], last[k], *w).to_bits());
            same_bits(3000, 7, make, ours, reference);
        }
    }

    /// In RGB a last colour mixed of the 3x3 colours' channels lies in the box too.
    #[test]
    fn inside_the_rgb_box_per_channel_is_the_blend() {
        let make = |m: &mut Made, _: usize| {
            let cs: Vec<Rgb> = (0..9).map(|_| [m.tie(0.0, 2.0), m.tie(0.0, 2.0), m.tie(0.0, 2.0)]).map(Rgb).collect();
            let last = Rgb([0, 1, 2].map(|k| cs[m.below(9) as usize][k]));
            (cs, last, [0.25_f32, 0.1, 1.0, 0.0][m.below(4) as usize])
        };
        let ours = |(cs, last, w): &(Vec<Rgb>, Rgb, f32)| clamped(cs, [1, 1], [3, 3], last, *w, Space::Rgb).map(f32::to_bits);
        let reference = |(cs, last, w): &(Vec<Rgb>, Rgb, f32)| [0, 1, 2].map(|k| blend(cs[4][k], last[k], *w).to_bits());
        same_bits(3000, 7, make, ours, reference);
    }

    #[test]
    fn hand_cases() {
        let half = vec![Rgb([0.5_f32; 3]); 9];
        for space in [Space::Rgb, Space::YCoCg] {
            assert_eq!(clamped(&half, [1, 1], [3, 3], &Rgb([1.0; 3]), 0.25, space), Rgb([0.5; 3]));
            assert_eq!(clamped(&half, [1, 1], [3, 3], &Rgb([1.0, 0.0, 0.0]), 0.25, space), Rgb([0.5; 3]));
            assert_eq!(clamped(&[Rgb([0.5; 3])], [0, 0], [1, 1], &Rgb([1.0; 3]), 0.25, space), Rgb([0.5; 3]));
            assert_eq!(clamped(&[Rgb([1.0; 3])], [0, 0], [1, 1], &Rgb([0.0; 3]), 0.25, space), Rgb([1.0; 3]));
        }
    }
}
