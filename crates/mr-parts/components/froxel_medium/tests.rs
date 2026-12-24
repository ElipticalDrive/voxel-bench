use super::*;
use crate::edges::camera::Rays;
use crate::edges::ray_query::Hit;
use crate::edges::the_world::lighting::lights::Light;
use crate::edges::the_world::lighting::media::Medium;
use std::{cell::Cell, sync::Arc};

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

/// Eight slices: slice k holds t from 2 k^2 to 2 (k + 1)^2, exact numbers.
const SLICES: u32 = 8;

/// A medium of density 0.02 holding z from `from` to `to`.
fn slab(from: f32, to: f32) -> Medium {
    Medium { lo: [-100.0, -100.0, from], hi: [100.0, 100.0, to], ..Medium::everywhere(0.02) }
}

/// A medium holding slice `k` alone.
fn slice(k: u32) -> Medium {
    slab((2 * k * k) as f32, (2 * (k + 1) * (k + 1)) as f32)
}

/// The pixels of a view 5 by 3, each looking along +z from its place, seen through `m` in
/// `steps` parts by a node of tiles of side `tile` and [`SLICES`] slices.
fn picture(tile: u32, steps: u32, m: Medium, ls: &[Light], query: &Roof) -> Vec<Rgb> {
    let (cam, extent) = looks();
    let mut node = Node { steps, faintest: 0.0, features: mr_core::Chosen::new(0), boxes: Boxes::new(tile, SLICES) };
    let (ls, ms): (lights::Value, media::Value) = (Arc::new(ls.to_vec()), Arc::new(vec![m]));
    let view = View { w: extent[0], h: extent[1], ..View::EMPTY };
    inject(&mut node, &view, &ls, &cam, query, Some(&ms));
    pixels(extent).map(|px| seen(&node, px, COLOUR, &cam.ray(px, extent), &ms, &ls, query)).collect()
}

/// The same pixels, light `i` seen from a part's middle where `sees(i, light, point)`.
fn asked(steps: u32, m: Medium, ls: &[Light], query: &Roof, sees: impl Fn(usize, &Light, [f32; 3]) -> bool) -> Vec<Rgb> {
    let (cam, extent) = looks();
    let one = |px| medium::seen(COLOUR, &cam.ray(px, extent), &[m], steps, ls, 0.0, query, |i, light, _, p| sees(i, light, p));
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
        let sun = Light::direction(lights::unit([f() - 0.5, f() + 0.1, f() - 0.5]), [f(), f(), f()], 0.0);
        let lamp = Light::point([f() * 5.0, 2.0 + f() * 9.0, f() * 128.0], [f() * 50.0; 3]);
        let ls = [sun, lamp, sun];
        let got = picture(1, 1, slice(k), &ls, &query);
        let want = asked(1, slice(k), &ls, &query, |_, light, p| {
            let sees = medium::sees(&query, light, p);
            answers[usize::from(sees)].update(|n| n + 1);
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
                let want = asked(steps, slice(k), &ls, &query, |i, _, _| i == 1 || k < half);
                assert_eq!(bits(&got), bits(&want), "tile {tile}, slice {k}, {steps} steps");
                let open = asked(steps, slice(k), &ls, &query, |_, _, _| true);
                assert_eq!(bits(&got) == bits(&open), k < half, "slice {k}");
            }
        }
    }
}

/// Beyond the last slice (t 128) every part casts its own ray, whatever the boxes: a roof
/// beginning among them.
#[test]
fn beyond_the_last_slice_a_ray_per_part() {
    let sun = [Light::direction([0.0, 1.0, 0.0], [1.0, 0.5, 0.25], 0.0)];
    let query = Roof { wall: 200.0, from: 160.0, to: 1000.0 };
    let m = slab(128.0, 300.0);
    let got = picture(32, 9, m, &sun, &query);
    assert_eq!(bits(&got), bits(&asked(9, m, &sun, &query, |_, light, p| medium::sees(&query, light, p))));
    for all in [true, false] {
        assert_ne!(bits(&got), bits(&asked(9, m, &sun, &query, |_, _, _| all)), "every part seen: {all}");
    }
}
