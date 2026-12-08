//! Post-processing: screen-space ambient occlusion on one finished image, taken from the
//! distances alone (the t of each pixel's hit). Of the (2 r + 1)^2 pixels of the square window
//! centred on a pixel, r the whole part of `reach` held to 0 ..= 4 and a pixel beyond the
//! frame's edge the edge's own ([`field::clamped_at`]; one past the hits' end a miss), a
//! neighbour is an occluder when it is a hit (material not 0), its t < t - `bias` and its t >=
//! t - `range`, t the centre's own, both differences f32 (`bias` held to 0 or more): nearer
//! than the centre by more than `bias`, by no more than `range` (a far-off foreground casts no
//! halo). The centre never counts (its t is not below t - `bias`), and a miss at the centre
//! counts none. With n the occluders, m = (2 r + 1)^2 and s `strength` held to 0 ..= 1 and read
//! as a whole number of 128ths ([`field::occlusion::STEPS`], the nearest, ties to even), the
//! output per channel is c (1 - s n / m) correctly rounded once (to the nearest f32, ties to
//! even): the mean of |c| of whole weight 128 m - 128 s n and of 0 of weight 128 s n by
//! [`field::mean::Exact`] ([`field::mean::exact_wgsl!`] in WGSL, integer arithmetic on the
//! bits), given c's sign; scalar code and WGSL agree bit for bit. reach 0 (no neighbour) or
//! strength 0 gives the mean of |c| alone, so the input bit for bit through the same
//! arithmetic (a -0 too); colours not finite are outside its domain. It is the count of nearer
//! pixels in the image plane, not an integral of the open sky over the hemisphere above the
//! surface: the window's size is in pixels whatever the distance, and only depth differences
//! count, not the surface's orientation.
use std::sync::Arc;

use crate::edges::{
    camera_data,
    field::{self, Field, mean::Exact, occlusion::Occlusion},
    ray_query::{self, Hit, Set},
};
use crate::image::Rgb;
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, Out, Read, Write};

pub struct Node {
    /// The knobs, as read.
    knobs: Occlusion,
    /// The parts its input's hits hold.
    held: u32,
}

/// The occluders of pixel `px` among `hits` in a frame `size` large.
#[inline]
fn occluders<S: Set>(o: &Occlusion, hits: &[Hit<S>], px: [u32; 2], size: [u32; 2]) -> u32 {
    let h = field::clamped_at(hits, px, [0, 0], size);
    if h.material == 0 {
        return 0;
    }
    let (near, far) = (h.t - o.bias, h.t - o.range);
    let r = o.reach as i32;
    let mut n = 0;
    for dy in -r..=r {
        for dx in -r..=r {
            let q = field::clamped_at(hits, px, [dx, dy], size);
            n += u32::from(q.material != 0 && q.t < near && q.t >= far);
        }
    }
    n
}

/// The output at pixel `px` of colour `c`, its frame's hits `hits`: per channel the mean of
/// its size and black by [`Occlusion::weights`], given its sign.
#[inline]
fn darken<S: Set>(o: &Occlusion, c: Rgb, hits: &[Hit<S>], px: [u32; 2], size: [u32; 2]) -> Rgb {
    let (keep, dark) = o.weights(occluders(o, hits, px, size));
    Rgb(c.map(|v| {
        let mut a = Exact::default();
        a.add(f32::from_bits(v.to_bits() & 0x7fff_ffff), keep);
        a.add(0.0, dark);
        f32::from_bits(a.mean().to_bits() | (v.to_bits() & 0x8000_0000))
    }))
}

const WGSL: &str = concat!(
    "\n",
    field::mean::exact_wgsl!(),
    "fn $self.hit(px: vec2<u32>, dx: i32, dy: i32, screen: vec2<u32>) -> $type.hits {
    let q = clamped_px(px, vec2<i32>(dx, dy), screen);
    return $any.hits(q.y * screen.x + q.x);
}

fn $self.shade(v: f32, keep: i32, dark: i32) -> f32 {
    var a: array<i32, 21>;
    $self.exact_add(&a, bitcast<f32>(bitcast<u32>(v) & 0x7fffffffu), keep);
    $self.exact_add(&a, 0.0, dark);
    return bitcast<f32>(bitcast<u32>($self.exact_mean(&a)) | (bitcast<u32>(v) & 0x80000000u));
}

fn $self.darkened(px: vec2<u32>, screen: vec2<u32>, c: Rgb) -> Rgb {
    let r = i32(clamp(floor(f32($knob.reach)), 0.0, 4.0));
    let s = i32(round(clamp(f32($knob.strength), 0.0, 1.0) * 128.0));
    let h = $self.hit(px, 0, 0, screen);
    var n = 0;
    if h.material != 0u {
        let near = h.t - max(f32($knob.bias), 0.0);
        let far = h.t - f32($knob.range);
        for (var dy = -r; dy <= r; dy++) {
            for (var dx = -r; dx <= r; dx++) {
                let o = $self.hit(px, dx, dy, screen);
                if o.material != 0u && o.t < near && o.t >= far {
                    n++;
                }
            }
        }
    }
    let dark = s * n;
    let keep = 128 * (2 * r + 1) * (2 * r + 1) - dark;
    return Rgb($self.shade(c.x, keep, dark), $self.shade(c.y, keep, dark), $self.shade(c.z, keep, dark));
}
"
);

/// `darken` per pixel, for scalar code built together, its hits holding `S`.
#[inline]
pub fn darkened<S: Set>(node: &Node, px: [u32; 2], size: [u32; 2], c: &Rgb, hits: &field::Value<Hit<S>>) -> Rgb {
    darken(&node.knobs, *c, &hits.values, px, size)
}
ray_query::holdings!(darkened<>(node: &Node, px: [u32; 2], size: [u32; 2], c: &Rgb, hits: &field::Value<Hit<O>>)
    -> Rgb);

impl ray_query::Holding for Node {
    fn run<S: Set>(&mut self, io: &mut Io) {
        let colours: field::Value<Rgb> = io.input::<field::Value<Rgb>>(0).clone();
        let hits: field::Value<Hit<S>> = io.input::<field::Value<Hit<S>>>(1).clone();
        let size = io.extent;
        let at = |px: [u32; 2]| colours.values.get((px[1] * size[0] + px[0]) as usize).copied().unwrap_or_default();
        let out = Field::from_fn(size, io.rows, |px| darken(&self.knobs, at(px), &hits.values, px, size));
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
        outputs: vec![field::port::<Rgb>("darkened").carries("colour")],
        knobs: field::occlusion::KNOBS.to_vec(),
        functions: vec![FnDecl {
            reads: vec![Read::Input { input: 0, how: Access::AtOwn }, Read::Input { input: 1, how: Access::AtAny }],
            writes: vec![Write::Output { port: 0, how: Out::One }],
            pure: true,
            apis: vec!["scalar", "wgsl"],
            ..FnDecl::new("darkened", Domain::Grid(Extent { input: 2, shape: camera_data::pixels }))
        }],
        code: vec![("wgsl", WGSL), ("scalar", ray_query::holdings_code!("darkened", "hits"))],
        meta: &[("is", "technique"), ("effect", "occlusion")],
        ..Component::new(
            "Screen-space ambient occlusion: each pixel's colour times 1 - strength n / (2 reach + 1)^2 (strength in 128ths), rounded once, n the pixels of its window nearer than it by more than bias and no more than range; a count in the image plane.",
            mr_core::node_maker(|k| Box::new(Node { knobs: Occlusion::of(k), held: ray_query::held_in(k, 1) })),
        )
    }
}

#[cfg(test)]
mod tests {
    use crate::image::Rgb;
    use super::{WGSL, darken, occluders};
    use crate::edges::field::{
        mean::rounded,
        occlusion::{Occlusion, STEPS},
        window::square,
    };
    use crate::edges::ray_query::{Hit, Plain};
    use crate::same_bits::Made;

    /// Over made frames, distances (some on and beside t - bias and t - range) and knobs: the
    /// count is that of the f32 rule over the window gathered by the references' indices; the
    /// output is c (1 - s n / m) correctly rounded, by exact f64 expansions, with c's sign;
    /// reach 0 or strength 0 gives the input bit for bit (a -0 too); a miss is not darkened.
    #[test]
    fn each_pixel_is_darkened_by_the_nearer_pixels_of_its_window() {
        let mut m = Made::new(41);
        let mut by = [0; 3];
        for round in 0..400u32 {
            let size = [1 + m.below(11), 1 + m.below(9)];
            let n = (size[0] * size[1]) as usize;
            let o = Occlusion {
                reach: m.below(5),
                bias: [0.0, 0.25, 1.0][m.below(3) as usize],
                range: [4.0, 0.5, 64.0][m.below(3) as usize],
                strength: [0, 64, STEPS, 38][(round % 4) as usize],
            };
            let base = m.point(1.0, 40.0)[0];
            let hits: Vec<Hit<Plain>> = (0..n)
                .map(|_| match m.below(5) {
                    0 => Hit::MISS,
                    1 => Hit::new(base - o.bias, [0; 3], 1),
                    2 => Hit::new(base - o.range, [0; 3], 1),
                    _ => Hit::new(m.point(0.0, 60.0)[0], [0; 3], 1),
                })
                .collect();
            let colours: Vec<[f32; 3]> = (0..n)
                .map(|_| match m.below(8) {
                    0 => [-0.0, 0.0, f32::from_bits(1 + m.below(9))],
                    _ => m.point(-1.0, 3.0),
                })
                .collect();
            for y in 0..size[1] {
                for x in 0..size[0] {
                    let i = (y * size[0] + x) as usize;
                    let (h, c) = (hits[i], colours[i]);
                    let got_n = occluders(&o, &hits, [x, y], size);
                    let window = square(&hits, [size[0].into(), size[1].into()], x.into(), y.into(), o.reach.into());
                    let want_n = if h.material == 0 {
                        0
                    } else {
                        let (near, far) = (h.t - o.bias, h.t - o.range);
                        window.iter().filter(|q| q.material != 0 && q.t < near && q.t >= far).count() as u32
                    };
                    assert_eq!(got_n, want_n, "{x}, {y} of {size:?}");
                    by[(got_n.min(2)) as usize] += 1;
                    let got = darken(&o, Rgb(c), &hits, [x, y], size);
                    if o.reach == 0 || o.strength == 0 || h.material == 0 {
                        assert_eq!(got.map(f32::to_bits), c.map(f32::to_bits));
                    }
                    let k = (o.strength * got_n) as i32;
                    let w = (STEPS * o.size()) as i32;
                    for (g, v) in got.into_iter().zip(c) {
                        let want = if k == 0 { v } else { rounded(&[(v, w - k), (0.0, k)]) };
                        assert_eq!(g.to_bits(), if want == 0.0 { want.copysign(v) } else { want }.to_bits(), "{c:?} {got_n}");
                    }
                }
            }
        }
        assert!(by.iter().all(|&n| n > 300), "{by:?} pixels by 0, 1, more occluders");
    }

    /// The WGSL reads `strength` in the same steps.
    #[test]
    fn the_wgsl_steps_are_the_knobs() {
        assert!(WGSL.contains(&format!("* {STEPS}.0));")) && WGSL.contains(&format!("{STEPS} * (2 * r + 1)")));
    }
}
