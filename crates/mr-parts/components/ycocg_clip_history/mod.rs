//! Post-processing: temporal accumulation with the history clamped in YCoCg (Karis, "High
//! Quality Temporal Supersampling", SIGGRAPH 2014). The box (min, max) of the YCoCg of the
//! current frame's 3x3 pixels around the pixel (a pixel beyond the frame's edge taken as the
//! edge's own, one past the field's end black, as bloom) is tighter around the colours than the
//! RGB box; last frame's colour, if its YCoCg lies outside the box on any of the three, is
//! clamped there and taken back to RGB, else kept unchanged (no round trip). Then each channel
//! goes to `h + w (c - h)` with `h` the history and `w` the knob `weight`, rounded once
//! ([`crate::blend::blend`]). Its reference is ycocg_clip_reference (subtype `rejection`
//! `ycocg_clip`), worked in f64; the sums here round in f32. Reads the colours at any index
//! (`Access::AtAny`); the late edge gives `last` (a grid of black in the first frame).

use crate::blend::blend;
use crate::edges::{camera_data, field};
use crate::image::Rgb;
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, Out, Read, Write};

/// The YCoCg of a colour.
#[inline]
fn to_ycocg(c: &Rgb) -> [f32; 3] {
    [c[0] / 4.0 + c[1] / 2.0 + c[2] / 4.0, c[0] / 2.0 - c[2] / 2.0, -c[0] / 4.0 + c[1] / 2.0 - c[2] / 4.0]
}

/// The colour of a YCoCg.
#[inline]
fn from_ycocg(y: [f32; 3]) -> Rgb {
    Rgb([y[0] + y[1] - y[2], y[0] + y[2], y[0] - y[1] - y[2]])
}

/// The pixel `px` of a `size` frame blended with `last` clamped into its 3x3 neighbourhood in
/// YCoCg.
#[inline]
fn clamped(colours: &[Rgb], px: [u32; 2], size: [u32; 2], last: &Rgb, w: f32) -> Rgb {
    let mut lo = [f32::INFINITY; 3];
    let mut hi = [f32::NEG_INFINITY; 3];
    for dy in -1..=1 {
        for dx in -1..=1 {
            let c = to_ycocg(&field::clamped_at(colours, px, [dx, dy], size));
            for k in 0..3 {
                lo[k] = lo[k].min(c[k]);
                hi[k] = hi[k].max(c[k]);
            }
        }
    }
    let own = colours.get((px[1] * size[0] + px[0]) as usize).copied().unwrap_or_default();
    let y = to_ycocg(last);
    let inside = (0..3).all(|k| lo[k] <= y[k] && y[k] <= hi[k]);
    let h = if inside { *last } else { from_ycocg([0, 1, 2].map(|k| y[k].clamp(lo[k], hi[k]))) };
    Rgb([0, 1, 2].map(|k| blend(own[k], h[k], w)))
}

const WGSL: &str = concat!(
    crate::blend::blend_wgsl!(),
    "
fn $self.colour_at(x: u32, y: u32, screen: vec2<u32>) -> vec3<f32> {
    let i = y * screen.x + x;
    if i >= $count.colour { return vec3<f32>(0.0); }
    let c = $any.colour(i);
    return vec3<f32>(c.x, c.y, c.z);
}
fn $self.ycocg(c: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(c.x / 4.0 + c.y / 2.0 + c.z / 4.0, c.x / 2.0 - c.z / 2.0, -c.x / 4.0 + c.y / 2.0 - c.z / 4.0);
}
fn $self.unycocg(y: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(y.x + y.y - y.z, y.x + y.z, y.x - y.y - y.z);
}
fn $self.blended(px: vec2<u32>, screen: vec2<u32>, last: Rgb) -> Rgb {
    let w = f32($knob.weight);
    var lo = vec3<f32>(FAR);
    var hi = vec3<f32>(-FAR);
    for (var j = 0; j < 3; j++) {
        for (var i = 0; i < 3; i++) {
            let q = clamped_px(px, vec2<i32>(i - 1, j - 1), screen);
            let c = $self.ycocg($self.colour_at(q.x, q.y, screen));
            lo = min(lo, c);
            hi = max(hi, c);
        }
    }
    let own = $self.colour_at(px.x, px.y, screen);
    let l = vec3<f32>(last.x, last.y, last.z);
    let yl = $self.ycocg(l);
    var h = l;
    if (!(all(lo <= yl) && all(yl <= hi))) { h = $self.unycocg(clamp(yl, lo, hi)); }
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
        loss: mr_core::Loss::Rounding(&[("cpu", 288), ("gpu", 288)]),
        ..Component::new(
            "Temporal accumulation with the history clamped in YCoCg: last frame's colour clamped into the 3x3 range of the colours' YCoCg, blended in by weight.",
            mr_core::node_maker(|k| Box::new(Node { w: k.get("weight") as f32 })),
        )
    }
}

#[cfg(test)]
mod tests {
    use crate::image::Rgb;
    use super::{clamped, from_ycocg, to_ycocg};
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
        assert_eq!(to_ycocg(&Rgb([1.0, 0.0, 0.0])), [0.25, 0.5, -0.25]);
        assert_eq!(from_ycocg([0.25, 0.5, -0.25]), Rgb([1.0, 0.0, 0.0]));
        let half = vec![Rgb([0.5_f32; 3]); 9];
        assert_eq!(clamped(&half, [1, 1], [3, 3], &Rgb([1.0, 0.0, 0.0]), 0.25), Rgb([0.5; 3]));
        assert_eq!(clamped(&[Rgb([0.5; 3])], [0, 0], [1, 1], &Rgb([1.0; 3]), 0.25), Rgb([0.5; 3]));
    }
}
