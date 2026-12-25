//! Known answers, derived by hand from a look given here (not any world's): the sky's light,
//! its colour (0.125, 0.25, 0.5) and the -z side's 0.375, and in some a sun ([`SUN`]) toward -z;
//! materials 1, 2 and 5 white, 3 of colour (0.5, 1, 0.5), 4 of colour (1, 0.5, 0.25); material 2
//! letting through (0.5, 0.25, 0.75) on every side (its number 1 times its texture of one texel
//! named `transmission`), material 3 (0.25, 0.5, 0.5) (0.5 times (0.5, 1, 1)), material 5 0.5 (its
//! number, no texture), materials 1 and 4 nothing (their number 0, whatever 4's texture says); a
//! query meeting the slabs a case lists.
//! Factors are powers of two and their sums, so every step is exact. A bounce ray (reaching
//! t = 8) meets nothing, so with bounces every surface gains its colour times the sky.
use std::sync::Arc;

use crate::edges::{
    camera::{self, Rays},
    camera_data::View,
    field::{self, Field},
    ray_query::{self, Exit, Full, Hit, RayQuery},
    the_world::lighting::{lights::{self, Light}, sky::Lights},
    the_world::materials::{self, Material, pictures::{self, Picture, TRANSMISSION, Textures}, transmission::{self, Transmission}},
};
use crate::image::Rgb;
use mr_core::known::{Expect, Frame, Known, given};
use mr_core::Ray;

/// Meets the first of its slabs (hits stated for rays along +z from z = 0, each from its `t` to
/// its exit) lying ahead of a ray along +z or -z, its distance and exit taken from the ray's
/// origin; nothing past the last.
struct Slabs(Vec<Hit<Full>>);

impl RayQuery<Full> for Slabs {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<Full>> {
        if tmax <= 8.0 {
            return None;
        }
        let z = ray.origin[2];
        if ray.dir[2] < 0.0 {
            // Entered where a ray along +z leaves it.
            let h = self.0.iter().rev().find(|h| h.part::<Exit>() < z)?;
            let met = Hit { t: z - h.part::<Exit>(), ..*h }.with::<Exit>(|| z - h.t);
            return Some(met.orientation(|| [0.0, 0.0, 1.0]));
        }
        let h = self.0.iter().find(|h| h.t > z)?;
        Some(Hit { t: h.t - z, ..*h }.with::<Exit>(|| h.part::<Exit>() - z))
    }
}

/// Toward -z, of no extent.
const SUN: Light = Light::direction([0.0, 0.0, -1.0], [0.5, 0.25, 1.0], 0.0);
const LIGHTS: Lights = Lights { sky: [0.125, 0.25, 0.5], sides: [0.5, 0.25, 1.0, 0.125, 0.75, 0.375] };

/// Pixel `i` looks along +z from (0.5 + i, 0.5, 0).
/// The query meets `slabs`, the world's lights are `lights`.
fn case(name: &'static str, hits: Vec<Hit<Full>>, slabs: Vec<Hit<Full>>, lights: Vec<Light>, colours_out: Vec<Rgb>) -> Known {
    let w = hits.len() as u32;
    let cam: camera::Value = Arc::new(Rays((0..w).map(|i| Ray { origin: [0.5 + i as f32, 0.5, 0.0], dir: [0.0, 0.0, 1.0] }).collect()));
    let query: ray_query::Value = Arc::new(ray_query::Kept(Slabs(slabs)));
    let hits: Vec<Hit<Full>> = hits;
    let hits = crate::edges::ray_query::laid::of(&hits);
    let colours = [[1.0; 3], [1.0; 3], [0.5, 1.0, 0.5], [1.0, 0.5, 0.25], [1.0; 3]];
    let list: materials::Value = Arc::new(colours.map(|colour| Material { colour }).to_vec());
    let shares = [[0.5, 0.25, 0.75], [0.5, 1.0, 1.0]].map(|t| Picture { size: [1, 1], texels: vec![t] });
    let data: &[[Option<u32>; 6]] = &[[None; 6], [Some(0); 6], [Some(1); 6], [Some(0); 6], [None; 6]];
    let numbers: transmission::Value = Arc::new([0.0, 1.0, 0.5, 0.0, 0.5].map(|share| Transmission { share }).to_vec());
    let pics: pictures::Value = Arc::new(Textures::packed_with(&shares, &[[None; 6]; 5], &[(TRANSMISSION, data)]));
    let want: field::Value<Rgb> = Arc::new(Field { values: colours_out });
    let inputs = vec![
        given(hits), given(View { w, h: 1, ..View::EMPTY }), given(list), given(LIGHTS), given(Arc::new(lights) as lights::Value),
        given(cam), given(query), given(pics), None, given(numbers),
    ];
    Known { name, at: vec![], frames: vec![Frame { inputs, expect: vec![Some(Expect::stored(want))] }] }
}

/// The answers of a node made with bounces, or without.
pub fn answers(bounces: bool) -> Vec<Known> {
    let pane = ray_query::axis_hit(1.0, [0, 0, 1], [0, 0, -1], 2).with::<Exit>(|| 2.0);
    let solid = ray_query::axis_hit(1.0, [1, 0, 1], [0, 0, -1], 1);
    // Pixel 0: the pane, white times 0.375 times the share it keeps, plus the sky behind times
    // the share it lets through. Pixel 1: the solid block, white times 0.375. Pixel 2: the sky.
    // Pixel 3: a pane of no texture, white times 0.375 times 0.5 plus the sky times 0.5.
    // With bounces each surface is shaded 0.375 plus the sky, (0.5, 0.625, 0.875).
    let plain = ray_query::axis_hit(1.0, [3, 0, 1], [0, 0, -1], 5).with::<Exit>(|| 2.0);
    let first = case(
        "a pane before the sky, a solid face, the sky, a pane of no texture",
        vec![pane, solid, Hit::MISS, plain],
        vec![],
        vec![],
        match bounces {
            false => vec![Rgb([0.25, 0.34375, 0.46875]), Rgb([0.375; 3]), Rgb([0.125, 0.25, 0.5]), Rgb([0.25, 0.3125, 0.4375])],
            true => vec![Rgb([0.3125, 0.53125, 0.59375]), Rgb([0.5, 0.625, 0.875]), Rgb([0.125, 0.25, 0.5]), Rgb([0.3125, 0.4375, 0.6875])],
        },
    );
    // Pane 2 (z 1 to 2), pane 3 (z 3 to 4), solid 4 (z 5). Shaded: 0.375 times each colour,
    // so pane 2 (0.375, 0.375, 0.375), pane 3 (0.1875, 0.375, 0.1875), the solid
    // (0.375, 0.1875, 0.09375). Back to front, colour times the share kept plus what lies
    // behind times the share let through: pane 3 (0.1875 * 0.75 + 0.375 * 0.25,
    // 0.375 * 0.5 + 0.1875 * 0.5, 0.1875 * 0.5 + 0.09375 * 0.5) = (0.234375, 0.28125, 0.140625);
    // pane 2 (0.375 * 0.5 + 0.234375 * 0.5, 0.375 * 0.75 + 0.28125 * 0.25,
    // 0.375 * 0.25 + 0.140625 * 0.75) = (0.3046875, 0.3515625, 0.19921875). With bounces, shaded:
    // pane 2 (0.5, 0.625, 0.875), pane 3 (0.25, 0.625, 0.4375), the solid (0.5, 0.3125, 0.21875);
    // so pane 3 (0.3125, 0.46875, 0.328125), pane 2 (0.40625, 0.5859375, 0.46484375).
    let back = ray_query::axis_hit(3.0, [0, 0, 3], [0, 0, -1], 3).with::<Exit>(|| 4.0);
    let wall = ray_query::axis_hit(5.0, [0, 0, 5], [0, 0, -1], 4).with::<Exit>(|| 6.0);
    let second = case(
        "two panes of different shares before a coloured solid face",
        vec![pane],
        vec![pane, back, wall],
        vec![],
        vec![Rgb(if bounces { [0.40625, 0.5859375, 0.46484375] } else { [0.3046875, 0.3515625, 0.19921875] })],
    );
    // The sun behind the eye. The pane, nothing before it: 0.375 plus the sun,
    // (0.875, 0.625, 1.375). The solid face at z 5, the sun through the pane: 0.375 plus
    // (0.5, 0.25, 1) times (0.5, 0.25, 0.75), (0.625, 0.4375, 1.125). Seen through the pane:
    // (0.4375 + 0.3125, 0.46875 + 0.109375, 0.34375 + 0.84375). With bounces each gains the sky:
    // (0.5 + 0.375, 0.65625 + 0.171875, 0.46875 + 1.21875).
    let face = |z: f32, m| ray_query::axis_hit(z, [0, 0, z as i32], [0, 0, -1], m).with::<Exit>(|| z + 1.0);
    let third = case(
        "a solid face lit through the pane it is seen through",
        vec![pane],
        vec![pane, face(5.0, 1)],
        vec![SUN],
        vec![Rgb(if bounces { [0.875, 0.828125, 1.6875] } else { [0.75, 0.578125, 1.1875] })],
    );
    // Pixel 0: a solid face, the sun through panes 3 and 2, (0.125, 0.125, 0.375) of it: 0.375
    // plus (0.0625, 0.03125, 0.375). Pixel 1: one behind it, no sun: 0.375. With bounces each
    // gains the sky.
    let fourth = case(
        "a solid face lit through two panes, one in the shadow of a solid block behind them",
        vec![face(5.0, 1), face(7.0, 1)],
        vec![pane, back, face(5.0, 1), face(7.0, 1)],
        vec![SUN],
        match bounces {
            false => vec![Rgb([0.4375, 0.40625, 0.75]), Rgb([0.375; 3])],
            true => vec![Rgb([0.5625, 0.65625, 1.25]), Rgb([0.5, 0.625, 0.875])],
        },
    );
    vec![first, second, third, fourth]
}
