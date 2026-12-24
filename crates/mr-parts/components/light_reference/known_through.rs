//! Known answers, derived by hand from a look given here (not any world's): no light but the
//! sky's, its colour (0.125, 0.25, 0.5) and the -z side's light 0.375; materials 1 and 2 white,
//! 3 of colour (0.5, 1, 0.5), 4 of colour (1, 0.5, 0.25); material 2 letting through
//! (0.5, 0.25, 0.75) on every side, material 3 (0.25, 0.5, 0.5) (textures of one texel named
//! `transmission`), materials 1 and 4 nothing; a query behind meeting the planes a case lists.
//! Factors are powers of two and their sums, so every step is exact. A bounce ray (reaching
//! t = 8) meets nothing, so with bounces every surface gains its colour times the sky.
use std::sync::Arc;

use crate::edges::{
    camera::{self, Rays},
    camera_data::View,
    field::{self, Field},
    ray_query::{self, Exit, Full, Hit, RayQuery},
    the_world::lighting::{lights, sky::Lights},
    the_world::materials::{self, Material, pictures::{self, Picture, Textures}},
};
use crate::image::Rgb;
use crate::nodes::sunlit_shading::TRANSMISSION;
use mr_core::known::{Expect, Frame, Known, given};
use mr_core::Ray;

/// Meets the first of its hits (stated for rays along +z from z = 0) lying ahead of a ray along
/// +z, its distance and exit taken from the ray's origin; nothing past the last.
struct Planes(Vec<Hit<Full>>);

impl RayQuery<Full> for Planes {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<Full>> {
        if tmax <= 8.0 {
            return None;
        }
        let z = ray.origin[2];
        let h = self.0.iter().find(|h| h.t > z)?;
        Some(Hit { t: h.t - z, ..*h }.with::<Exit>(|| h.part::<Exit>() - z))
    }
}

const LIGHTS: Lights = Lights { sky: [0.125, 0.25, 0.5], sides: [0.5, 0.25, 1.0, 0.125, 0.75, 0.375] };

/// Pixel `i` looks along +z from (0.5 + i, 0.5, 0).
/// Behind each surface the query meets `planes`.
fn case(name: &'static str, hits: Vec<Hit<Full>>, planes: Vec<Hit<Full>>, colours_out: Vec<Rgb>) -> Known {
    let w = hits.len() as u32;
    let cam: camera::Value = Arc::new(Rays((0..w).map(|i| Ray { origin: [0.5 + i as f32, 0.5, 0.0], dir: [0.0, 0.0, 1.0] }).collect()));
    let query: ray_query::Value = Arc::new(ray_query::Kept(Planes(planes)));
    let hits: Vec<Hit<Full>> = hits;
    let hits = crate::edges::ray_query::laid::of(&hits);
    let colours = [[1.0; 3], [1.0; 3], [0.5, 1.0, 0.5], [1.0, 0.5, 0.25]];
    let list: materials::Value = Arc::new(colours.map(|colour| Material { colour }).to_vec());
    let shares = [[0.5, 0.25, 0.75], [0.25, 0.5, 0.5]].map(|t| Picture { size: [1, 1], texels: vec![t] });
    let data: &[[Option<u32>; 6]] = &[[None; 6], [Some(0); 6], [Some(1); 6], [None; 6]];
    let pics: pictures::Value = Arc::new(Textures::packed_with(&shares, &[[None; 6]; 4], &[(TRANSMISSION, data)]));
    let want: field::Value<Rgb> = Arc::new(Field { values: colours_out });
    let inputs = vec![
        given(hits), given(View { w, h: 1, ..View::EMPTY }), given(list), given(LIGHTS), given(Arc::new(vec![]) as lights::Value),
        given(cam), given(query), given(pics), None,
    ];
    Known { name, frames: vec![Frame { inputs, expect: vec![Some(Expect::stored(want))] }] }
}

/// The answers of a node made with bounces, or without.
pub fn answers(bounces: bool) -> Vec<Known> {
    let pane = ray_query::axis_hit(1.0, [0, 0, 1], [0, 0, -1], 2).with::<Exit>(|| 2.0);
    let solid = ray_query::axis_hit(1.0, [1, 0, 1], [0, 0, -1], 1);
    // Pixel 0: the pane, white times 0.375 times the share it keeps, plus the sky behind times
    // the share it lets through. Pixel 1: the solid block, white times 0.375. Pixel 2: the sky.
    // With bounces both are shaded 0.375 plus the sky, (0.5, 0.625, 0.875).
    let first = case(
        "a pane before the sky, a solid face, the sky",
        vec![pane, solid, Hit::MISS],
        vec![],
        match bounces {
            false => vec![Rgb([0.25, 0.34375, 0.46875]), Rgb([0.375; 3]), Rgb([0.125, 0.25, 0.5])],
            true => vec![Rgb([0.3125, 0.53125, 0.59375]), Rgb([0.5, 0.625, 0.875]), Rgb([0.125, 0.25, 0.5])],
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
        vec![Rgb(if bounces { [0.40625, 0.5859375, 0.46484375] } else { [0.3046875, 0.3515625, 0.19921875] })],
    );
    vec![first, second]
}
