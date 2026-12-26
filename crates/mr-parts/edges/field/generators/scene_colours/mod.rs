//! A generator of fields of colour of a scene, with the truth of each: what a picture of one ray
//! per pixel approximates. The scene, chosen by `seed`, is boxes of flat faces about the origin
//! before a flat ground, seen by the pinhole camera ([`Pinhole`]) in the direction and with the
//! field of view of the camera data, from where they fill the frame; every colour lies in [0.05,
//! 0.9], in linear light. `colour` takes the ray through the middle of each pixel. `truth` is
//! supersampled: the same scene and view by [`SIDE`] squared rays per pixel ([`places`]), brought
//! to the frame's pixels by the filter of Mitchell and Netravali (B = C = 1/3, two pixels to each
//! side, along x times along y), summed in linear light, as light adds up. That filter is the one
//! they found by viewers' judgement to weigh blur, ringing and what is left of the stairs best
//! against each other: the mean over a pixel's own area leaves more stairs, a wider bell blurs
//! more. Its weights are taken over their sum, so a flat field stays flat and beyond the frame's
//! edge nothing is asked. It overshoots beside an edge by a few hundredths of the edge's height,
//! which the range of the colours leaves room for.
use std::sync::Arc;

use crate::edges::{
    camera::{Camera, Pinhole},
    camera_data::{self, View},
    field::{self, Field},
};
use crate::box_tree::slab;
use crate::image::Rgb;
use crate::random::{hash, uniform};
use mr_core::{Access, Component, Domain, DynNode, Extent, FnDecl, Io, KnobDecl, Out, Read, Write};

/// The rays of the truth along each side of a pixel: with twice as many it moves by far less than
/// the techniques differ (the test below).
const SIDE: u32 = 16;

/// The boxes of a scene.
const BOXES: u32 = 14;

/// The colour of a ray meeting no box.
const GROUND: [f32; 3] = [0.35, 0.5, 0.75];

/// The share of its colour a face gives, by the axis it is across.
const FACING: [f32; 3] = [0.6, 1.0, 0.8];

/// A box: its least and greatest corner and its colour.
type Solid = ([f32; 3], [f32; 3], [f32; 3]);

/// What is seen, and from where.
struct Scene {
    camera: Pinhole,
    solids: Vec<Solid>,
}

impl Scene {
    /// The scene of `seed` as `view` looks at it.
    fn new(seed: u32, view: &View) -> Scene {
        let draw = |i: u32, k: u32, lo: f32, hi: f32| uniform(hash(hash(seed) ^ (16 * i + k)), lo, hi);
        let solid = |i: u32| {
            let middle = [0, 1, 2].map(|a| draw(i, a, -3.0, 3.0));
            // One in three is a bar, thinner than a pixel at times.
            let half = |a: u32| if i.is_multiple_of(3) && a != i / 3 % 3 { draw(i, 3 + a, 0.05, 0.2) } else { draw(i, 3 + a, 0.4, 1.6) };
            let colour = [0, 1, 2].map(|k| draw(i, 6 + k, 0.09, 0.9));
            ([0, 1, 2].map(|a| middle[a] - half(a as u32)), [0, 1, 2].map(|a| middle[a] + half(a as u32)), colour)
        };
        let towards = mr_core::math::normalize([0, 1, 2].map(|a| view.target[a] - view.eye[a]));
        // Four from the origin to the frame's upper edge.
        let away = 4.0 / (view.fov.to_radians() / 2.0).tan();
        let camera = Pinhole::looking(towards.map(|d| -away * d), [0.0; 3], view.fov, 0.0);
        Scene { camera, solids: (0..BOXES).map(solid).collect() }
    }

    /// The colour the ray of pixel `px` of a frame `screen` large meets.
    fn seen(&self, px: [u32; 2], screen: [u32; 2]) -> [f32; 3] {
        let ray = self.camera.ray(px, screen);
        let (mut near, mut colour) = (f32::MAX, GROUND);
        for (lo, hi, c) in &self.solids {
            if let Some((t, axis)) = slab(*lo, *hi, ray.origin, ray.dir, near).filter(|(t, _)| *t < near) {
                (near, colour) = (t, c.map(|c| c * axis.map_or(1.0, |a| FACING[a])));
            }
        }
        colour
    }

    /// The truth of a frame `size` large, by `side` rays along each side of a pixel (a power of
    /// two), each asked as the middle of a pixel of a frame `side` squared times the size.
    fn truth(&self, size: [u32; 2], side: u32) -> Vec<Rgb> {
        let (fine, places) = (size.map(|n| n * side * side), places(side));
        let mut sums = vec![([0f64; 3], 0f64); (size[0] * size[1]) as usize];
        for i in 0..size[0] * size[1] {
            let px = [i % size[0], i / size[0]];
            for (at, w) in &places {
                let c = self.seen([0, 1].map(|a| px[a] * side * side + at[a]), fine);
                // The pixels it reaches, of those the frame has.
                for (dy, wy) in (-2..=2).zip(w[1]) {
                    for (dx, wx) in (-2..=2).zip(w[0]) {
                        let [Some(x), Some(y)] = [px[0].checked_add_signed(dx), px[1].checked_add_signed(dy)] else { continue };
                        if x < size[0] && y < size[1] {
                            let (sum, all) = &mut sums[(y * size[0] + x) as usize];
                            (0..3).for_each(|k| sum[k] += wx * wy * f64::from(c[k]));
                            *all += wx * wy;
                        }
                    }
                }
            }
        }
        sums.into_iter().map(|(c, all)| Rgb(c.map(|v| (v / all) as f32))).collect()
    }
}

/// Where the `side` squared rays of a pixel stand in it, in as many parts of its width and height,
/// no two in one column or row of them (so an edge along an axis is met at as many places as
/// one aslant), each with the filter's weights along x and y for the pixels two before to two after.
fn places(side: u32) -> Vec<([u32; 2], [[f64; 5]; 2])> {
    let turned = |i: u32| (i * 2 + 1).reverse_bits() >> (31 - side.ilog2()) & (side - 1);
    let all = side * side;
    (0..all).map(|i| {
        let (x, y) = (i % side, i / side);
        let at = [x * side + turned(y), y * side + turned(x)];
        (at, at.map(|p| [-2.0, -1.0, 0.0, 1.0, 2.0].map(|d| mitchell((f64::from(p) + 0.5) / f64::from(all) - 0.5 - d))))
    }).collect()
}

/// The filter at `d` pixels from its middle, by Mitchell and Netravali with B = C = 1/3.
fn mitchell(d: f64) -> f64 {
    let d = d.abs();
    if d < 1.0 {
        ((7.0 * d - 12.0) * d * d + 16.0 / 3.0) / 6.0
    } else if d < 2.0 {
        (((-7.0 / 3.0 * d + 12.0) * d - 20.0) * d + 32.0 / 3.0) / 6.0
    } else {
        0.0
    }
}

struct Node {
    seed: u32,
}

impl DynNode for Node {
    fn call(&mut self, function: usize, io: &mut Io) {
        let (scene, size) = (Scene::new(self.seed, io.input::<View>(0)), io.extent);
        let out = if function == 0 {
            Field::from_fn(io, |px| Rgb(scene.seen(px, size)))
        } else {
            let truth = scene.truth(size, SIDE);
            Field::from_fn(io, |[x, y]| truth[(y * size[0] + x) as usize])
        };
        io.put::<field::Value<Rgb>>(function, Arc::new(out));
    }
}

pub type Is<'s> = crate::nodes::view_colours::ViewColours<'s>;

pub fn component() -> Component {
    let colour = FnDecl {
        reads: vec![Read::Input { input: 0, how: Access::AtAny }],
        writes: vec![Write::Output { port: 0, how: Out::One }],
        apis: vec!["scalar"],
        ..FnDecl::new("colour", Domain::Grid(Extent { input: 0, shape: &camera_data::PIXELS }))
    };
    Component {
        inputs: vec![camera_data::port("view")],
        outputs: vec![field::port::<Rgb>("colour"), field::port::<Rgb>("truth").truth_of("colour")],
        knobs: vec![KnobDecl { name: "seed", default: Some(1.0), doc: "which scene", step: 1.0, ..Default::default() }],
        functions: field::map::with_truth(colour),
        meta: &[("is", "generator")],
        ..Component::new(
            "Fields of the colours of a scene of boxes, one ray per pixel, with their truth by many rays per pixel.",
            mr_core::node_maker(|k| Box::new(Node { seed: k.get("seed") as u32 })),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: [u32; 2] = [33, 31];

    /// The scenes of a check's seeds, each seen from every pose picked by hand.
    fn scenes() -> Vec<Scene> {
        let views = camera_data::poses::picked(SIZE[0], SIZE[1]);
        (1..=3).flat_map(|seed| views.iter().map(move |(_, v)| Scene::new(seed, v))).collect()
    }

    /// The mean over the pixels of the largest difference of a channel.
    fn apart(a: &[Rgb], b: &[Rgb]) -> f64 {
        let far = |(a, b): (&Rgb, &Rgb)| (0..3).map(|k| f64::from((a[k] - b[k]).abs())).fold(0.0, f64::max);
        a.iter().zip(b).map(far).sum::<f64>() / a.len() as f64
    }

    /// Twice as many rays along each side move the truth by less than a fiftieth of what the
    /// picture of one ray per pixel is from it, and that distance itself by less than a thousandth, over all scenes; and the truth stays in [0, 1].
    #[test]
    fn more_rays_move_the_truth_little() {
        let (mut plain, mut finer, mut moved) = (0.0, 0.0, vec![0.0; 3]);
        for s in scenes() {
            let truth = s.truth(SIZE, SIDE);
            assert!(truth.iter().flat_map(|c| c.0).all(|v| (0.0..=1.0).contains(&v)));
            let one: Vec<Rgb> = (0..SIZE[0] * SIZE[1]).map(|i| Rgb(s.seen([i % SIZE[0], i / SIZE[0]], SIZE))).collect();
            plain += apart(&one, &truth);
            finer += apart(&one, &s.truth(SIZE, 2 * SIDE));
            for (m, side) in moved.iter_mut().zip([SIDE / 4, SIDE / 2, SIDE]) {
                *m += apart(&s.truth(SIZE, side), &s.truth(SIZE, 2 * side));
            }
        }
        println!("one ray {plain:.5}, by twice the rays {finer:.5}, moved by twice the rays from {} per side on {moved:.5?}", SIDE / 4);
        assert!(moved[2] < plain / 50.0, "{moved:?} of {plain}");
        assert!((plain - finer).abs() < plain / 1000.0, "{plain} against {finer}");
    }

    /// The filter's weights are those of its paper at whole distances (8/9, 1/18, 0, by hand), and
    /// add up to one at every place, so it changes no flat field.
    #[test]
    fn the_filter_keeps_a_flat_field() {
        for (d, want) in [(0.0, 8.0 / 9.0), (1.0, 1.0 / 18.0), (-1.0, 1.0 / 18.0), (2.0, 0.0)] {
            assert!((mitchell(d) - want).abs() < 1e-12, "{d}: {}", mitchell(d));
        }
        // As many columns and rows as rays.
        for a in 0..2 {
            let mut met: Vec<u32> = places(16).iter().map(|(at, _)| at[a]).collect();
            met.sort();
            assert!(met.into_iter().eq(0..256));
        }
        for i in 0..10 {
            let all: f64 = (-2..=2).map(|k| mitchell(f64::from(k) + f64::from(i) / 10.0)).sum();
            assert!((all - 1.0).abs() < 1e-12, "{all}");
        }
        let flat = Scene { solids: vec![], ..Scene::new(1, &View { w: SIZE[0], h: SIZE[1], ..View::EMPTY }) };
        assert!(flat.truth(SIZE, 4).iter().all(|c| *c == Rgb(GROUND)));
    }
}
