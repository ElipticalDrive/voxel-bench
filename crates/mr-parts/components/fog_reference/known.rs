//! Known answers, derived by hand from a look given here (not any world's): the sky
//! (0.1, 0.2, 0.3); pixel i looks along +z from (0.5 + i, 0.5, 0), its colour given
//! (0.1875, 0.09375, 0.375) (the sky's for pixel 2); a query meeting a face at t = 4 along the
//! camera's rays from x < 2 (pixels 0 and 1; pixel 2 a miss). The medium's closed forms in f64,
//! each pixel within 1e-6.
use std::sync::Arc;

use crate::edges::{
    camera::{self, Rays},
    camera_data::View,
    field::{self, Field},
    ray_query::{self, Full, Hit, RayQuery},
    the_world::lighting::lights,
    the_world::lighting::media::{self, Medium},
    the_world::lighting::sky::Lights,
};
use crate::image::Rgb;
use mr_core::known::{Expect, Frame, Known, given};
use mr_core::Ray;

/// Meets the face at t = 4 along +z from x < 2.
struct Face;

const FACE: Hit<Full> = ray_query::axis_hit(4.0, [0, 0, 4], [0, 0, -1], 1);

impl RayQuery<Full> for Face {
    fn cast(&self, ray: &Ray, _: f32) -> Option<Hit<Full>> {
        (ray.origin[0] < 2.0).then_some(FACE)
    }
}

const LIGHTS: Lights = Lights { sky: [0.1, 0.2, 0.3], sides: [0.5, 0.25, 1.0, 0.125, 0.75, 0.375] };
const SURFACE: [f32; 3] = [0.1875, 0.09375, 0.375];

/// `c` through `length` of a medium of extinction `e` and scattering share `q` towards the sky.
fn seen(c: [f32; 3], length: f64, e: f64, q: f64) -> [f64; 3] {
    [0, 1, 2].map(|k| {
        let towards = f64::from(LIGHTS.sky[k]) * q;
        towards + (f64::from(c[k]) - towards) * (-e * length).exp()
    })
}

pub fn answers() -> Vec<Known> {
    let everywhere = [Medium::everywhere(0.02)];
    // A slab holding z 1 to 3 only: 2 of medium. Half scattered: the sky's half.
    let slab = [Medium { lo: [-10.0, -10.0, 1.0], hi: [10.0, 10.0, 3.0], ..Medium::everywhere(0.02) }];
    let dim = [Medium { scattering: [0.5; 3], ..Medium::everywhere(0.02) }];
    // Thinning: the ray stays at height 0.5, 2 above the base -1.5, the halving 2: half the
    // extinction, 0.01.
    let thin = [Medium { halving: 2.0, base: -1.5, ..Medium::everywhere(0.02) }];
    vec![
        case("a face through 4 of medium", &[0], &everywhere, vec![seen(SURFACE, 4.0, 0.02, 1.0)]),
        case("the sky stays the sky through 128", &[2], &everywhere, vec![LIGHTS.sky.map(f64::from)]),
        case("a box holding part of the ray", &[1], &slab, vec![seen(SURFACE, 2.0, 0.02, 1.0)]),
        case("thinning by half over its halving", &[0], &thin, vec![seen(SURFACE, 4.0, 0.01, 1.0)]),
        case("half scattered", &[0], &dim, vec![seen(SURFACE, 4.0, 0.02, 0.5)]),
    ]
}

/// The known answer `want` of the pixels `picked` of the look's three through the media `ms`.
fn case(name: &'static str, picked: &'static [usize], ms: &[Medium], want: Vec<[f64; 3]>) -> Known {
    let colours: Vec<Rgb> = picked.iter().map(|&i| Rgb([SURFACE, SURFACE, LIGHTS.sky][i])).collect();
    let w = colours.len() as u32;
    let cam: camera::Value = Arc::new(Rays(picked.iter().map(|&i| Ray { origin: [0.5 + i as f32, 0.5, 0.0], dir: [0.0, 0.0, 1.0] }).collect()));
    let query: ray_query::Value = Arc::new(ray_query::Kept(Face));
    let expect = Expect::asked(move |got: &field::Value<Rgb>| {
        let far = |i: usize| (0..3).any(|k| (f64::from(got.values[i][k]) - want[i][k]).abs() >= 1.0e-6);
        if got.values.len() != want.len() {
            return vec![format!("{} pixels, not {}", got.values.len(), want.len())];
        }
        (0..want.len()).filter(|&i| far(i)).map(|i| format!("pixel {i}: {:?}, not {:?} within 1e-6", got.values[i], want[i])).collect()
    });
    let colours: field::Value<Rgb> = Arc::new(Field { values: colours });
    let inputs = vec![
        given(colours),
        given(View { w, h: 1, ..View::EMPTY }),
        given(LIGHTS),
        given(Arc::new(Vec::new()) as lights::Value),
        given(cam),
        given(query),
        given(Arc::new(ms.to_vec()) as media::Value),
    ];
    Known { name, at: vec![], frames: vec![Frame { inputs, expect: vec![Some(expect)] }] }
}
