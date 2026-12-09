//! Known answers, derived by hand from a look given here (not any world's): no light but the
//! sky's, its colour (0.125, 0.25, 0.5) and the -z side's light 0.375; materials 1 and 2 white,
//! material 2 letting through (0.5, 0.25, 0.75) on every side (a texture of one texel named
//! `transmission`), material 1 nothing; a query behind meeting nothing. Factors are powers of
//! two and their sums, so every step is exact.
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

/// Meets nothing.
struct Nothing;

impl RayQuery<Full> for Nothing {
    fn cast(&self, _: &Ray, _: f32) -> Option<Hit<Full>> {
        None
    }
}

const LIGHTS: Lights = Lights { sky: [0.125, 0.25, 0.5], sides: [0.5, 0.25, 1.0, 0.125, 0.75, 0.375] };

/// Pixel `i` looks along +z from (0.5 + i, 0.5, 0).
fn case(name: &'static str, hits: Vec<Hit<Full>>, colours_out: Vec<Rgb>) -> Known {
    let w = hits.len() as u32;
    let cam: camera::Value = Arc::new(Rays((0..w).map(|i| Ray { origin: [0.5 + i as f32, 0.5, 0.0], dir: [0.0, 0.0, 1.0] }).collect()));
    let query: ray_query::Value<Full> = Arc::new(Nothing);
    let hits: field::Value<Hit<Full>> = Arc::new(Field { values: hits });
    let list: materials::Value = Arc::new(vec![Material { colour: [1.0; 3] }, Material { colour: [1.0; 3] }]);
    let share = Picture { size: [1, 1], texels: vec![[0.5, 0.25, 0.75]] };
    let data: &[[Option<u32>; 6]] = &[[None; 6], [Some(0); 6]];
    let pics: pictures::Value = Arc::new(Textures::packed_with(&[share], &[[None; 6], [None; 6]], &[(TRANSMISSION, data)]));
    let want: field::Value<Rgb> = Arc::new(Field { values: colours_out });
    let inputs = vec![
        given(hits), given(View { w, h: 1, ..View::EMPTY }), given(list), given(LIGHTS), given(Arc::new(vec![]) as lights::Value),
        given(cam), given(query.clone()), given(pics), given(query),
    ];
    Known { name, frames: vec![Frame { inputs, expect: vec![Some(Expect::stored(want))] }] }
}

pub fn answers() -> Vec<Known> {
    let pane = ray_query::axis_hit(1.0, [0, 0, 1], [0, 0, -1], 2).with::<Exit>(|| 2.0);
    let solid = ray_query::axis_hit(1.0, [1, 0, 1], [0, 0, -1], 1);
    // Pixel 0: the pane, white times 0.375 times the share it keeps, plus the sky behind times
    // the share it lets through. Pixel 1: the solid block, white times 0.375. Pixel 2: the sky.
    vec![case(
        "a pane before the sky, a solid face, the sky",
        vec![pane, solid, Hit::MISS],
        vec![Rgb([0.25, 0.34375, 0.46875]), Rgb([0.375; 3]), Rgb([0.125, 0.25, 0.5])],
    )]
}
