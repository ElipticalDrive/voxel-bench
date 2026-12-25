//! Its known answer, derived by hand from a look given here (not any world's): the light
//! straight above, of strength (0.5, 0.25, 1) and no extent, over a floor at y = 0 with a slab
//! 4 above it where x < 2. The points shaded lie 1 from the slab's edge, a hundred times the
//! side of a texel, so the texels tested around each met all the slab or all the floor. Factors
//! are powers of two and their sums, so every product is exact.
use std::sync::Arc;

use crate::edges::{
    camera::{self, Rays},
    camera_data::View,
    field::{self, Field},
    ray_query::{self, Full, Hit, RayQuery, axis_hit, laid},
    the_world::{lighting::{lights::{self, Light}, sky::Lights}, materials::{self, Material, pictures::{self, Textures}}},
};
use crate::image::Rgb;
use mr_core::{Ray, known::{Expect, Frame, Known, given}};

/// The slab and the floor, met by rays straight down.
struct Slab;

impl RayQuery<Full> for Slab {
    fn cast(&self, ray: &Ray, tmax: f32) -> Option<Hit<Full>> {
        let [x, y, _] = ray.origin;
        let t = y - if x < 2.0 { 4.0 } else { 0.0 };
        (ray.dir == [0.0, -1.0, 0.0] && t <= tmax).then_some(axis_hit(t, [0, 0, 0], [0, 1, 0], 1))
    }
}

const SKY: Lights = Lights { sky: [0.125, 0.25, 0.5], sides: [0.5, 0.25, 1.0, 0.125, 0.75, 0.375] };
const LIGHT: Light = Light::direction([0.0, 1.0, 0.0], [0.5, 0.25, 1.0], 0.0);

/// Three pixels looking down on the floor from between it and the slab, at x = 1, 3 and 5: the
/// first under the slab, the colour times +y's light 1 alone; the second beside it, that plus
/// the colour times the light's strength; the third a miss, the sky.
pub fn answers() -> Vec<Known> {
    let down = |x: f32| Ray { origin: [x, 2.0, 0.5], dir: [0.0, -1.0, 0.0] };
    let on = |x| axis_hit(2.0, [x, -1, 0], [0, 1, 0], 1);
    let want = Field { values: vec![Rgb([0.5, 0.25, 1.0]), Rgb([0.75, 0.3125, 2.0]), Rgb(SKY.sky)] };
    let inputs = vec![
        given(laid::of(&[on(1), on(3), Hit::<Full>::MISS])),
        given(View { w: 3, h: 1, ..View::EMPTY }),
        given(Arc::new(vec![Material { colour: [0.5, 0.25, 1.0] }]) as materials::Value),
        given(SKY),
        given(Arc::new(vec![LIGHT]) as lights::Value),
        given(Arc::new(Rays(vec![down(1.0), down(3.0), down(5.0)])) as camera::Value),
        given(Arc::new(ray_query::Kept(Slab)) as ray_query::Value),
        given(Arc::new(Textures::default()) as pictures::Value),
        None,
    ];
    let expect = vec![Some(Expect::stored(Arc::new(want) as field::Value<Rgb>))];
    vec![Known { name: "under a slab, beside it, the sky", at: vec![], frames: vec![Frame { inputs, expect }] }]
}
