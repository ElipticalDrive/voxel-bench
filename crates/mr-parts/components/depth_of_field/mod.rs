//! Post-processing: depth of field on one finished image, led by each pixel's distance (the t of
//! its hit) against the knob `focus`. A pixel's reach r is the number of whole k in 1 ..= R with
//! |t - focus| >= k `range`, R the whole part of `reach` held to 0 ..= 4: the same as
//! min(R, floor(|t - focus| / `range`)) for exact numbers, and where `range` is 0 or less (or
//! a pixel is a miss, its material 0) the largest, R. The subtraction, the products k `range`
//! and the comparisons are f32 (each correctly rounded, alike in scalar code and WGSL; no
//! division, which WGSL need not round correctly). The output is per channel the exact mean
//! ([`field::window::square_mean`], [`field::mean::Exact`]) of the (2 r + 1)^2 pixels of the
//! square window centred on the pixel, weights equal, a pixel beyond the frame's edge the
//! edge's own and one past the colours' end black, rounded once to the nearest f32, ties to
//! even; r 0 gives the pixel back bit for bit through the same arithmetic (but -0, given as
//! +0). It is the gather form by the centre's own reach: each pixel blurs by its own distance
//! alone, so a far pixel's blur takes in near pixels beside it and a near one keeps sharp over
//! a blurred far background (near pixels are not kept from bleeding over far ones, nor far ones
//! from bleeding under near ones). Against the reference, which picks r from f64 by a
//! division and a floor, only the choice of r can differ: where |t - focus| lies within
//! rounding steps of a multiple of `range`.
use std::sync::Arc;

use crate::edges::{
    camera_data,
    field::{self, Field},
    ray_query::{self, Hit, Set},
};
use crate::image::Rgb;
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, Out, Read, Write};

pub struct Node {
    /// The knob `focus`, in f32.
    focus: f32,
    /// The knob `range`, in f32.
    range: f32,
    /// The largest reach R, from the knob `reach`.
    reach: u32,
    /// The parts its input's hits hold.
    held: u32,
}

/// The reach of a pixel whose hit is `h`: the k in 1 ..= R with |t - focus| >= k range, all R
/// on a miss or with range 0 or less.
#[inline]
fn reach<S: Set>(node: &Node, h: &Hit<S>) -> u32 {
    if h.material == 0 || node.range <= 0.0 {
        return node.reach;
    }
    let d = (h.t - node.focus).abs();
    (1..=node.reach).filter(|&k| d >= k as f32 * node.range).count() as u32
}

/// The output at pixel `px` of `colours`, a frame `size` large, its hit `h`.
#[inline]
fn blur<S: Set>(node: &Node, colours: &[Rgb], px: [u32; 2], size: [u32; 2], h: &Hit<S>) -> Rgb {
    field::window::square_mean(colours, px, size, reach(node, h))
}

const WGSL: &str = concat!(
    "\n",
    field::window::square_mean_wgsl!("colour"),
    "fn $self.blurred(px: vec2<u32>, screen: vec2<u32>, h: $type.hits) -> Rgb {
    let most = i32(clamp(floor(f32($knob.reach)), 0.0, 4.0));
    let range = f32($knob.range);
    var r = most;
    if h.material != 0u && range > 0.0 {
        let d = abs(h.t - f32($knob.focus));
        r = 0;
        for (var k = 1; k <= most; k++) {
            if d >= f32(k) * range {
                r = k;
            }
        }
    }
    let o = $self.square_mean(px, r, screen);
    return Rgb(o.x, o.y, o.z);
}
"
);

/// `blur` per pixel, for scalar code built together, its hits holding `S`.
#[inline]
pub fn blurred<S: Set>(node: &Node, px: [u32; 2], size: [u32; 2], colours: &field::Value<Rgb>, h: &Hit<S>) -> Rgb {
    blur(node, &colours.values, px, size, h)
}
ray_query::holdings!(blurred<>(node: &Node, px: [u32; 2], size: [u32; 2], colours: &field::Value<Rgb>, h: &Hit<O>)
    -> Rgb);

impl ray_query::Holding for Node {
    fn run<S: Set>(&mut self, io: &mut Io) {
        let colours: field::Value<Rgb> = io.input::<field::Value<Rgb>>(0).clone();
        let hits: field::Value<Hit<S>> = io.input::<field::Value<Hit<S>>>(1).clone();
        let size = io.extent;
        let at = |px: [u32; 2]| hits.values.get((px[1] * size[0] + px[0]) as usize).copied().unwrap_or(Hit::MISS);
        let out = Field::from_fn(size, io.rows, |px| blur(self, &colours.values, px, size, &at(px)));
        io.put::<field::Value<Rgb>>(0, Arc::new(out));
    }
}

impl DynNode for Node {
    fn call(&mut self, _: usize, io: &mut Io) {
        let held = self.held;
        ray_query::run(self, held, io)
    }
}

pub fn component() -> Component {
    Component {
        inputs: vec![field::port::<Rgb>("colour"), field::parted::<ray_query::Hits>("hits"), camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("blurred").carries("colour")],
        knobs: field::focus::KNOBS.to_vec(),
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtAny }, Read::Input { input: 1, how: Access::AtOwn }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar", "wgsl"],
            ..FnDecl::new("blurred", Domain::Grid(Extent { input: 2, shape: camera_data::pixels }))
        }],
        code: vec![("wgsl", WGSL), ("scalar", ray_query::holdings_code!("blurred", "hits"))],
        meta: &[("is", "technique"), ("effect", "defocus")],
        loss: mr_core::Loss::Rounding(&[("cpu", 0), ("gpu", 0)]),
        ..Component::new(
            "Depth of field: each pixel the exact mean of the square window of reach min(reach, floor(|distance - focus| / range)) around it, a miss the largest; the gather form by the pixel's own reach.",
            mr_core::node_maker(|k| {
                Box::new(Node {
                    focus: k.get("focus") as f32,
                    range: k.get("range") as f32,
                    reach: field::window::whole(k.get("reach"), 0, field::focus::MOST),
                    held: ray_query::held_in(k, 1),
                })
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use crate::image::Rgb;
    use super::{Node, blur, reach};
    use crate::edges::field::{self, mean::rounded};
    use crate::edges::ray_query::{Hit, Plain};
    use crate::same_bits::Made;

    /// Over made frames and distances (some on and beside the multiples of `range`) and knob
    /// settings: each pixel is the correctly rounded mean of its (2 r + 1)^2 window, r its
    /// reach; reach 0 or a pixel in focus gives the input bit for bit (but -0); r is the f64
    /// rule min(R, floor(|t - focus| / range)) but where |t - focus| lies within two f32 steps
    /// of a multiple of `range`, which are counted.
    #[test]
    fn each_pixel_is_the_rounded_mean_of_its_window_of_its_own_reach() {
        let mut m = Made::new(29);
        let (mut near, mut wide) = (0, [0; 5]);
        for round in 0..300u32 {
            let size = [1 + m.below(11), 1 + m.below(9)];
            let colour = |m: &mut Made| match round % 3 {
                0 => m.point(-1.0, 3.0),
                1 => [m.tie(0.0, 1.0), m.tie(0.0, 1.0), m.tie(0.0, 1.0)],
                _ => [[0.0; 3], [0.5, 1.0, 0.25]][m.below(2) as usize],
            };
            let n = (size[0] * size[1]) as usize;
            let colours: Vec<Rgb> = (0..n).map(|_| colour(&mut m)).map(Rgb).collect();
            let node = Node {
                focus: [0.0, 16.0, 3.5][m.below(3) as usize],
                range: [8.0, 0.75, 3.0, 0.0][m.below(4) as usize],
                reach: m.below(5),
                held: 0,
            };
            let hits: Vec<Hit<Plain>> = (0..n)
                .map(|_| match m.below(4) {
                    0 => Hit::MISS,
                    1 => Hit::new(node.focus + node.range * m.below(6) as f32, [0; 3], 1),
                    _ => Hit::new(m.point(0.0, 60.0)[0], [0; 3], 1),
                })
                .collect();
            for y in 0..size[1] {
                for x in 0..size[0] {
                    let h = hits[(y * size[0] + x) as usize];
                    let r = reach(&node, &h);
                    wide[r as usize] += 1;
                    if h.material != 0 && node.range > 0.0 {
                        let d = (f64::from(h.t) - f64::from(node.focus)).abs();
                        let want = (d / f64::from(node.range)).floor().min(f64::from(node.reach));
                        if f64::from(r) != want {
                            let k = (d / f64::from(node.range)).round();
                            let step = f64::from(h.t.abs().max(node.focus.abs())) * f64::from(f32::EPSILON);
                            assert!((d - k * f64::from(node.range)).abs() <= 2.0 * step, "{h:?} {r} {want}");
                            near += 1;
                        }
                    } else {
                        assert_eq!(r, node.reach);
                    }
                    let got = blur(&node, &colours, [x, y], size, &h);
                    let c = colours[(y * size[0] + x) as usize];
                    if r == 0 {
                        assert_eq!(got.map(f32::to_bits), c.map(|v| (v + 0.0).to_bits()));
                    }
                    let r = r as i32;
                    let window: Vec<_> = (-r..=r)
                        .flat_map(|dy| (-r..=r).map(move |dx| [dx, dy]))
                        .map(|d| field::clamped_at(&colours, [x, y], d, size))
                        .collect();
                    let want = [0, 1, 2].map(|k| rounded(&window.iter().map(|p| (p[k], 1)).collect::<Vec<_>>()));
                    assert_eq!(got.map(f32::to_bits), want.map(f32::to_bits), "{x}, {y} of {size:?}");
                }
            }
        }
        assert!(wide.iter().all(|&n| n > 100), "{wide:?} pixels by reach");
        assert!(near < 50, "{near} pixels whose reach turned by rounding");
    }
}
