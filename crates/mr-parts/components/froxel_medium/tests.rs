use super::*;
use crate::edges::camera::Rays;
use crate::edges::ray_query::{Hit, Plain, RayQuery};
use crate::edges::the_world::lighting::lights::Light;
use crate::edges::the_world::lighting::media::Medium;
use crate::image::Rgb;
use std::cell::Cell;

/// A wall across the camera's rays (along +z) at z = `wall`, and a roof at y = 1 over z from
/// `from` to `to`, met by whatever goes up.
struct Roof {
    wall: f32,
    from: f32,
    to: f32,
}

impl RayQuery<Plain> for Roof {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<Plain>> {
        let t = if ray.dir == [0.0, 0.0, 1.0] {
            self.wall - ray.origin[2]
        } else {
            let t = (1.0 - ray.origin[1]) / ray.dir[1];
            let z = ray.origin[2] + ray.dir[2] * t;
            if ray.dir[1] <= 0.0 || z < self.from || z > self.to {
                return None;
            }
            t
        };
        (t <= tmax).then_some(Hit { material: 1, t, ..Hit::MISS })
    }
}

/// The share of each of `ls` one ray through `query` finds, all or nothing.
struct OneRay<'a>(&'a [Light], &'a Roof);

impl Shares for OneRay<'_> {
    fn share<const N: usize>(&self, p: [f32; 3], which: usize, _: [u32; 2]) -> [f32; N] {
        light_share::numbers(medium_stretches::sees(self.1, &self.0[which], p))
    }
}

/// Eight slices: slice k holds t from 2 k^2 to 2 (k + 1)^2, exact numbers.
const SLICES: u32 = 8;

/// The medium of every look: an even one of 0.02.
const MEDIUM: Medium = Medium::everywhere(0.02);

/// The stretch of slice `k` alone: from where, how long.
fn slice(k: u32) -> (f32, f32) {
    ((2 * k * k) as f32, (4 * k + 2) as f32)
}

/// The pixels of a view 5 by 3, each looking along +z from its place, seen through the
/// stretch `over` of the medium in `steps` parts by a node of tiles of side `tile` and [`SLICES`] slices, the lights' shares by one
/// ray each.
fn picture(tile: u32, steps: u32, over: (f32, f32), ls: &[Light], query: &Roof) -> Vec<Rgb> {
    shared(tile, steps, over, ls, &OneRay(ls, query), false)
}

/// The same, the shares as `share` says, per colour where `coloured`.
fn shared(tile: u32, steps: u32, over: (f32, f32), ls: &[Light], share: &impl Shares, coloured: bool) -> Vec<Rgb> {
    let (cam, extent) = looks();
    let boxes = Arc::new(Boxes::new(tile, SLICES, 128.0, coloured));
    let mut node = Node { steps, faintest: 0.0, features: mr_core::Chosen::new(u32::from(coloured)), tile, slices: SLICES, boxes };
    let (ls, ms): (lights::Value, media::Value) = (Arc::new(ls.to_vec()), Arc::new(vec![MEDIUM]));
    let view = View { w: extent[0], h: extent[1], ..View::EMPTY };
    let features = node.features;
    inject(&mut node, &view, &cam, Some(&ls), Some(share), features);
    let made = stretch(&node, &ms, Some(&ls), Some(share));
    pixels(extent).map(|px| Rgb(made.seen(&cam.ray(px, extent), over.0, over.1, 0, px).of(*COLOUR))).collect()
}

/// The same pixels, the share of light `i` seen from a part's middle `sees(i, point)`.
fn asked(steps: u32, over: (f32, f32), ls: &[Light], sees: impl Fn(usize, [f32; 3]) -> [f32; 3]) -> Vec<Rgb> {
    let (cam, extent) = looks();
    let one = |px| Rgb(medium_stretches::through(&MEDIUM, &cam.ray(px, extent), over.0, over.1, steps, ls, 0.0, |i, _, p| sees(i, p)).of(*COLOUR));
    pixels(extent).map(one).collect()
}

const COLOUR: Rgb = Rgb([0.1875, 0.09375, 0.375]);

fn looks() -> (Rays, [u32; 2]) {
    let extent = [5, 3];
    let from = |[x, y]: [u32; 2]| Ray { origin: [x as f32, y as f32 * 0.25, 0.0], dir: [0.0, 0.0, 1.0] };
    (Rays(pixels(extent).map(from).collect()), extent)
}

fn pixels(extent: [u32; 2]) -> impl Iterator<Item = [u32; 2]> {
    (0..extent[0] * extent[1]).map(move |i| [i % extent[0], i / extent[0]])
}

fn bits(p: &[Rgb]) -> Vec<[u32; 3]> {
    p.iter().map(|c| c.map(f32::to_bits)).collect()
}

/// Tiles of one pixel and one part spanning exactly one slice: the box's point is the part's
/// middle, so every pixel is the one whose parts each cast a ray, bit for bit; random roofs and
/// lights (directions and points, two of them the same light), both answers met.
#[test]
fn a_part_filling_a_box_is_a_ray_per_part() {
    let mut s = 7117u64;
    let mut f = move || (mr_seeded::next(&mut s) >> 8) as f32 / 16_777_216.0;
    let far = Roof { wall: 500.0, from: 0.0, to: 0.0 };
    let answers = [Cell::new(0), Cell::new(0)];
    for case in 0..2000 {
        let k = case % SLICES;
        let from = f() * 128.0;
        let query = Roof { from, to: from + f() * 64.0, ..far };
        let light = Light::direction(lights::unit([f() - 0.5, f() + 0.1, f() - 0.5]), [f(), f(), f()], 0.0);
        let lamp = Light::point([f() * 5.0, 2.0 + f() * 9.0, f() * 128.0], [f() * 50.0; 3]);
        let ls = [light, lamp, light];
        let got = picture(1, 1, slice(k), &ls, &query);
        let want = asked(1, slice(k), &ls, |i, p| {
            let sees = medium_stretches::sees(&query, &ls[i], p);
            answers[usize::from(sees == [1.0; 3])].update(|n| n + 1);
            sees
        });
        assert_eq!(bits(&got), bits(&want), "case {case}");
    }
    assert!(answers.iter().all(|n| n.get() > 1000), "not seen, seen: {answers:?}");
}

/// The roof over the farther half of the slices stops the light from above there: those are dark
/// of it and of it alone (the light from below stays), the nearer ones as if there were no roof;
/// whatever the tile.
#[test]
fn a_light_blocked_for_half_the_slices_darkens_only_those() {
    let ls = [Light::direction([0.0, 1.0, 0.0], [1.0, 0.5, 0.25], 0.0), Light::direction([0.0, -1.0, 0.0], [0.25, 0.5, 1.0], 0.0)];
    let half = SLICES / 2;
    let query = Roof { wall: 500.0, from: (2 * half * half) as f32, to: 1000.0 };
    for tile in [1, 2, 4, 32] {
        for k in 0..SLICES {
            for steps in [1, 5] {
                let got = picture(tile, steps, slice(k), &ls, &query);
                let want = asked(steps, slice(k), &ls, |i, _| if i == 1 || k < half { [1.0; 3] } else { [0.0; 3] });
                assert_eq!(bits(&got), bits(&want), "tile {tile}, slice {k}, {steps} steps");
                let open = asked(steps, slice(k), &ls, |_, _| [1.0; 3]);
                assert_eq!(bits(&got) == bits(&open), k < half, "slice {k}");
            }
        }
    }
}

/// Beyond the last slice (t 128) every part asks for its own middle, whatever the boxes: a roof
/// beginning among them.
#[test]
fn beyond_the_last_slice_a_share_per_part() {
    let ls = [Light::direction([0.0, 1.0, 0.0], [1.0, 0.5, 0.25], 0.0)];
    let query = Roof { wall: 200.0, from: 160.0, to: 1000.0 };
    let m = (128.0, 72.0);
    let got = picture(32, 9, m, &ls, &query);
    assert_eq!(bits(&got), bits(&asked(9, m, &ls, |_, p| medium_stretches::sees(&query, &ls[0], p))));
    for all in [1.0, 0.0] {
        assert_ne!(bits(&got), bits(&asked(9, m, &ls, |_, _| [all; 3])), "of every part {all}");
    }
}

/// A box keeps the share of each colour where coloured shadows are asked, else its one number, of
/// each light: the picture is that of the parts told those shares, bit for bit.
#[test]
fn a_box_keeps_a_share_of_each_colour_or_one_number() {
    struct Told;
    impl Shares for Told {
        fn share<const N: usize>(&self, p: [f32; 3], which: usize, _: [u32; 2]) -> [f32; N] {
            light_share::numbers(told(p, which))
        }
    }
    fn told(p: [f32; 3], which: usize) -> [f32; 3] {
        [[0.5, 0.25, 0.75], [p[2] / 128.0, 0.0, 1.0]][which]
    }
    let ls = [Light::direction([0.0, 1.0, 0.0], [1.0, 0.5, 0.25], 0.0), Light::direction([0.0, -1.0, 0.0], [0.25, 0.5, 1.0], 0.0)];
    for k in 0..SLICES {
        let [grey, coloured] = [false, true].map(|coloured| shared(1, 1, slice(k), &ls, &Told, coloured));
        assert_eq!(bits(&coloured), bits(&asked(1, slice(k), &ls, |i, p| told(p, i))), "slice {k}");
        assert_eq!(bits(&grey), bits(&asked(1, slice(k), &ls, |i, p| light_share::numbers::<1>(told(p, i)).map(|s| [s; 3])[0])), "slice {k}");
        assert_ne!(bits(&grey), bits(&coloured), "slice {k}");
    }
}
